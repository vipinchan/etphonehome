//! BlueTether POC. Network policy is positive-list and opt-in only.
use anyhow::{bail, ensure, Result};
use etphonehome_common::{
    protocol::{capabilities, IpPacket, Message, ProtocolError},
    session::{self, Transport},
};
use std::{net::Ipv4Addr, time::Duration};
use tokio::io::{AsyncRead, AsyncWrite};

pub const LOCAL: [u8; 4] = [192, 0, 2, 1];
pub const PEER: [u8; 4] = [192, 0, 2, 2];
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Probe,
    PointToPoint,
    Host(Ipv4Addr),
}
impl Mode {
    pub fn parse(args: &[&str]) -> Result<Self> {
        match args {
            [] | ["--probe"] => Ok(Self::Probe),
            ["--utun"] => Ok(Self::PointToPoint),
            ["--host", ip] => Ok(Self::Host(allowed_host(ip)?)),
            _ => bail!("请指定 --probe、--utun 或 --host 一个获准的公网 IPv4"),
        }
    }
}
pub fn allowed_host(s: &str) -> Result<Ipv4Addr> {
    let ip: Ipv4Addr = s.parse()?;
    let [a, b, c, _] = ip.octets();
    ensure!(
        !(matches!(a, 0 | 10 | 127 | 224..=255)
            || a == 100 && (64..=127).contains(&b)
            || a == 169 && b == 254
            || a == 172 && (16..=31).contains(&b)
            || a == 192 && (b == 0 || b == 168 || b == 88 && c == 99)
            || a == 198 && (b == 18 || b == 19 || b == 51 && c == 100)
            || a == 203 && b == 0 && c == 113),
        "拒绝内网、保留或非单播地址"
    );
    Ok(ip)
}
fn sum(buf: &[u8]) -> u16 {
    let mut z = 0u32;
    for w in buf.chunks(2) {
        z += u16::from_be_bytes([w[0], *w.get(1).unwrap_or(&0)]) as u32;
    }
    while z > 65535 {
        z = (z >> 16) + (z & 65535)
    }
    !(z as u16)
}
pub fn probe_packet(nonce: u64) -> Vec<u8> {
    let mut p = vec![0u8; 36];
    p[0] = 0x45;
    p[3] = 36;
    p[8] = 64;
    p[9] = 1;
    p[12..16].copy_from_slice(&LOCAL);
    p[16..20].copy_from_slice(&PEER);
    p[20] = 8;
    p[24..28].copy_from_slice(&[0x42, 0x54, 0, 1]);
    p[28..].copy_from_slice(&nonce.to_be_bytes());
    let s = sum(&p[..20]);
    p[10..12].copy_from_slice(&s.to_be_bytes());
    let s = sum(&p[20..]);
    p[22..24].copy_from_slice(&s.to_be_bytes());
    p
}
pub fn verify_echo(p: &[u8], nonce: u64) -> bool {
    p.len() == 36
        && p[0] == 0x45
        && p[2..4] == [0, 36]
        && p[9] == 1
        && p[6] & 0x3f == 0
        && p[7] == 0
        && p[12..16] == PEER
        && p[16..20] == LOCAL
        && p[20..22] == [0, 0]
        && p[24..28] == [0x42, 0x54, 0, 1]
        && p[28..] == nonce.to_be_bytes()
        && sum(&p[..20]) == 0
        && sum(&p[20..]) == 0
}
#[derive(Debug)]
pub struct AuthStop;
impl std::fmt::Display for AuthStop {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "认证被拒、配对口令不符或服务不兼容")
    }
}
impl std::error::Error for AuthStop {}
pub async fn establish<S: AsyncRead + AsyncWrite + Unpin + Send + 'static>(
    s: S,
    token: String,
) -> Result<Transport> {
    ensure!(
        !token.is_empty() && token.len() <= 128,
        "请输入本次连接口令"
    );
    let t = match session::handshake_stream(
        s,
        capabilities::BLUETOOTH,
        Some(token),
        Duration::from_secs(15),
    )
    .await
    {
        Ok(t) => t,
        Err(e) => {
            if matches!(
                e.downcast_ref::<ProtocolError>(),
                Some(
                    ProtocolError::PeerError { .. }
                        | ProtocolError::VersionMismatch { .. }
                        | ProtocolError::InvalidMagic
                        | ProtocolError::UnexpectedMessage
                )
            ) {
                return Err(AuthStop.into());
            }
            bail!("握手中断或超时")
        }
    };
    if t.handshake.capabilities & capabilities::BLUETOOTH == 0
        || t.handshake.ip_address != u32::from_be_bytes(PEER)
    {
        return Err(AuthStop.into());
    }
    Ok(t)
}
pub async fn probe(t: &mut Transport, nonce: u64) -> Result<()> {
    tokio::time::timeout(Duration::from_secs(8), async {
        session::write_message(
            &mut *t.write,
            &Message::IpPacket(IpPacket::new(probe_packet(nonce))),
        )
        .await?;
        for _ in 0..8 {
            match session::read_message(&mut *t.read).await? {
                Message::IpPacket(p) if verify_echo(&p.data, nonce) => return Ok(()),
                Message::StatsUpdate(_) | Message::Keepalive => {}
                _ => bail!("探测应答不匹配"),
            }
        }
        bail!("未收到 IP 探测应答")
    })
    .await?
}

fn field<'a>(output: &'a str, key: &str) -> Option<&'a str> {
    let mut v = output
        .lines()
        .filter_map(|l| l.trim().split_once(':'))
        .filter(|(k, _)| *k == key)
        .map(|(_, s)| s.trim());
    let first = v.next()?;
    if v.next().is_some() {
        return None;
    }
    Some(first)
}
/// Refuse pre-existing specific (including VPN split), scoped or ambiguous routes.
pub fn natural_path(output: &str) -> Option<&str> {
    if field(output, "destination")? != "default" {
        return None;
    }
    let iface = field(output, "interface")?;
    let index = iface.strip_prefix("en")?;
    if index.is_empty() || !index.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(iface)
}
pub fn owned_host_route(output: &str, dst: &str, ifname: &str) -> bool {
    field(output, "destination") == Some(dst) && field(output, "interface") == Some(ifname)
}
/// No forwarding to LANs, no directed broadcasts or unrequested IPv6/fragment traffic.
pub fn permitted(p: &[u8], mode: Mode, inbound: bool) -> bool {
    if mode == Mode::Probe
        || p.len() < 28
        || p.len() > 1500
        || p[0] != 0x45
        || p[6] & 0xbf != 0
        || p[7] != 0
        || u16::from_be_bytes([p[2], p[3]]) as usize != p.len()
        || sum(&p[..20]) != 0
    {
        return false;
    }
    let (local, remote) = if inbound {
        (&p[16..20], &p[12..16])
    } else {
        (&p[12..16], &p[16..20])
    };
    if local != LOCAL {
        return false;
    }
    if remote == PEER {
        return p[9] == 1 && p[20] == if inbound { 0 } else { 8 };
    }
    matches!(mode,Mode::Host(h) if remote==h.octets() && (p[9]==17||p[9]==6&&p.len()>=40))
}

/// Phone consent is also enforced at socket creation on Android. The label is
/// only a UX guard against installing a route when the phone is probe-only.
pub fn mode_ok(mode: Mode, label: Option<&str>) -> bool {
    !matches!(mode, Mode::Host(_)) || label == Some("BlueTether-Relay")
}
pub fn known_vpn_active(output: &str) -> bool {
    output.lines().any(|s| {
        s.contains("(Connected)") || s.contains("(Connecting)") || s.contains("(Disconnecting)")
    })
}
