use bluetether::{allowed_host, probe_packet, verify_echo, Mode};
#[test]
fn default_does_not_install_routes() {
    assert_eq!(Mode::parse(&[]).unwrap(), Mode::Probe);
    assert_eq!(Mode::parse(&["--utun"]).unwrap(), Mode::PointToPoint);
    assert!(Mode::parse(&["--all"]).is_err());
    assert!(Mode::parse(&["--host"]).is_err());
    assert!(Mode::parse(&["--host", "127.0.0.1"]).is_err());
}
#[test]
fn only_one_public_test_host() {
    for a in [
        "",
        "default",
        "0.0.0.0",
        "10.2.3.1",
        "192.168.1.1",
        "172.23.4.5",
        "100.68.0.1",
        "203.0.113.12",
        "192.0.2.1",
        "224.0.0.1",
        "240.0.0.1",
        "169.254.23.3",
        "1.2.3.4/8",
        "1.1.1.1;ls",
        "::1",
        "::ffff:10.0.0.1",
        "198.19.10.5",
    ] {
        assert!(allowed_host(a).is_err(), "{a}");
    }
    assert!(allowed_host("1.1.1.1").is_ok());
}
#[test]
fn reject_corruption_and_replay() {
    let request = probe_packet(0xdecafbad76543210);
    assert!(!verify_echo(&request, 0xdecafbad76543210));
    let mut echo = request.clone();
    echo[12..16].copy_from_slice(&[192, 0, 2, 2]);
    echo[16..20].copy_from_slice(&[192, 0, 2, 1]);
    echo[20] = 0;
    echo[22] = 0;
    echo[23] = 0;
    let mut n = 0u32;
    for w in echo[20..].chunks_exact(2) {
        n += u16::from_be_bytes([w[0], w[1]]) as u32;
    }
    while n > 65535 {
        n = (n & 65535) + (n >> 16);
    }
    echo[22..24].copy_from_slice(&(!(n as u16)).to_be_bytes());
    assert!(verify_echo(&echo, 0xdecafbad76543210));
    assert!(!verify_echo(&echo, 0));
    echo[28] ^= 1;
    assert!(!verify_echo(&echo, 0xdecafbad76543210));
    for n in 0..echo.len() {
        assert!(!verify_echo(&echo[..n], 0));
    }
}
#[test]
fn wire_vectors() {
    use etphonehome_common::protocol::Message;
    let mut count = 0;
    for line in include_str!("../../../protocol/test-vectors.txt")
        .lines()
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
    {
        let (_, s) = line.split_once(' ').unwrap();
        let b = (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect::<Vec<_>>();
        let msg = Message::read_from(&mut &b[..]).unwrap();
        let mut out = vec![];
        msg.write_to(&mut out).unwrap();
        assert_eq!(out, b);
        count += 1;
    }
    assert_eq!(count, 13);
    for b in [&[0u8; 5][..], &[0x45, 0x54, 1, 0, 8, 0][..]] {
        assert!(Message::read_from(&mut &b[..]).is_err())
    }
}
#[test]
fn refuse_routes_not_using_physical_default() {
    use bluetether::{natural_path, owned_host_route};
    let ok = "route to: 1.2.3.4\n destination: default\n interface: en0\n";
    assert_eq!(natural_path(ok), Some("en0"));
    for s in [
        "",
        "destination: default\ninterface: utun2",
        "destination: 10.0.0.0\ninterface: en0",
        "interface: en0",
        "destination: default\ninterface: en0;ls",
    ] {
        assert!(natural_path(s).is_none())
    }
    let owned = "destination: 1.2.3.4\ninterface: utun3\n";
    assert!(owned_host_route(owned, "1.2.3.4", "utun3"));
    assert!(!owned_host_route(owned, "1.2.3.4", "utun4"));
    assert!(!owned_host_route(owned, "1.2.3.5", "utun3"));
}
#[test]
fn packet_filter_scopes_both_directions() {
    use bluetether::permitted;
    let mut p = probe_packet(1);
    assert!(permitted(&p, Mode::PointToPoint, false));
    assert!(!permitted(&p, Mode::PointToPoint, true));
    assert!(!permitted(&p, Mode::Probe, false));
    p[16..20].copy_from_slice(&[8, 8, 8, 8]);
    p[9] = 17;
    p[10] = 0;
    p[11] = 0;
    fn fix(p: &mut [u8]) {
        p[10..12].fill(0);
        let mut n = 0u32;
        for w in p[..20].chunks(2) {
            n += u16::from_be_bytes([w[0], w[1]]) as u32;
        }
        while n > 65535 {
            n = (n & 65535) + (n >> 16);
        }
        p[10..12].copy_from_slice(&(!(n as u16)).to_be_bytes());
    }
    fix(&mut p);
    assert!(!permitted(&p, Mode::PointToPoint, false));
    let mode = Mode::Host("8.8.8.8".parse().unwrap());
    assert!(permitted(&p, mode, false));
    p[12..16].copy_from_slice(&[8, 8, 8, 8]);
    p[16..20].copy_from_slice(&[192, 0, 2, 1]);
    fix(&mut p);
    assert!(permitted(&p, mode, true));
    p[12] = 7;
    fix(&mut p);
    assert!(!permitted(&p, mode, true));
    assert!(!permitted(&[0], mode, true));
}
#[test]
fn forwarding_requires_explicit_phone_consent_and_no_active_vpn() {
    use bluetether::{known_vpn_active, mode_ok};
    let m = Mode::Host("1.2.3.4".parse().unwrap());
    assert!(!mode_ok(m, Some("BlueTether-Probe")));
    assert!(!mode_ok(m, None));
    assert!(mode_ok(m, Some("BlueTether-Relay")));
    assert!(mode_ok(Mode::PointToPoint, Some("BlueTether-Probe")));
    assert!(known_vpn_active("* (Connected) CorpVPN"));
    assert!(known_vpn_active("* (Connecting) Test"));
    assert!(!known_vpn_active("* (Disconnected) CorpVPN"));
}
