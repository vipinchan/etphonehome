// Single-use, no listener, no setuid bit, no shell, no persistence.
// A local user must explicitly authorize this through the operating system.
#[cfg(not(target_os = "macos"))]
fn main() {
    std::process::exit(2)
}
#[cfg(target_os = "macos")]
#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    mac::run().await
}
#[cfg(target_os = "macos")]
mod mac {
    use anyhow::{bail, ensure, Result};
    use bluetether::{natural_path, owned_host_route, permitted, Mode};
    use etphonehome_common::bsdtun;
    use std::{
        os::fd::FromRawFd, os::unix::net::UnixDatagram as StdDatagram, process::Command,
        time::Duration,
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::UnixDatagram,
        time::{sleep, timeout, Instant},
    };
    fn route(args: &[&str]) -> Result<String> {
        let o = Command::new("/sbin/route")
            .env_clear()
            .env("LC_ALL", "C")
            .arg("-n")
            .args(args)
            .output()?;
        ensure!(o.status.success(), "路由检查或更改失败；不替换已有路由。");
        Ok(String::from_utf8(o.stdout)?)
    }
    fn get(dst: &str) -> Result<String> {
        route(&["get", "-inet", dst])
    }
    fn base() -> Result<String> {
        let v = Command::new("/usr/sbin/scutil")
            .env_clear()
            .env("LC_ALL", "C")
            .args(["--nc", "list"])
            .output()?;
        ensure!(
            v.status.success()
                && !bluetether::known_vpn_active(&String::from_utf8_lossy(&v.stdout)),
            "已检测到活动 VPN 或无法确认网络策略，停止。"
        );
        let r = get("default")?;
        Ok(natural_path(&r)
            .ok_or_else(|| anyhow::anyhow!("拒绝非物理默认路径"))?
            .to_string())
    }
    fn preflight(mode: Mode) -> Result<String> {
        let iface = base()?;
        let mut addrs = vec!["192.0.2.1".to_string(), "192.0.2.2".to_string()];
        if let Mode::Host(h) = mode {
            addrs.push(h.to_string());
        }
        for dst in addrs {
            let path = get(&dst)?;
            ensure!(
                natural_path(&path) == Some(iface.as_str()),
                "已有更具体的路由、隧道或冲突；停止。"
            )
        }
        Ok(iface)
    }
    struct Added {
        host: String,
        iface: String,
    }
    impl Added {
        fn install(mode: Mode, iface: &str) -> Result<Option<Self>> {
            let Mode::Host(h) = mode else { return Ok(None) };
            let host = h.to_string();
            route(&["add", "-host", &host, "-interface", iface])?;
            let entry = Self {
                host,
                iface: iface.to_string(),
            };
            ensure!(entry.owns(), "未确认路由归属，退出。");
            Ok(Some(entry))
        }
        fn owns(&self) -> bool {
            get(&self.host).is_ok_and(|s| owned_host_route(&s, &self.host, &self.iface))
        }
    }
    impl Drop for Added {
        fn drop(&mut self) {
            if self.owns()
                && route(&["delete", "-host", &self.host, "-interface", &self.iface]).is_err()
            {
                eprintln!("[utun] 未能显式删除本次路由，请核查接口关闭后状态。")
            }
        }
    }
    pub async fn run() -> Result<()> {
        ensure!(unsafe { libc::geteuid() } == 0, "需要显式系统授权");
        std::env::set_var("PATH", "/sbin:/usr/sbin:/usr/bin:/bin");
        std::env::set_var("LC_ALL", "C");
        let args: Vec<_> = std::env::args().skip(1).collect();
        let mode = Mode::parse(&args.iter().map(String::as_str).collect::<Vec<_>>())?;
        ensure!(mode != Mode::Probe, "必须显式选择临时点对点或单目的模式");
        // Own inherited FD 0 only. Refuse a terminal, pipe or TCP stream.
        let mut ty = 0i32;
        let mut n = std::mem::size_of::<i32>() as libc::socklen_t;
        ensure!(
            unsafe {
                libc::getsockopt(
                    0,
                    libc::SOL_SOCKET,
                    libc::SO_TYPE,
                    (&mut ty as *mut i32).cast(),
                    &mut n,
                )
            } == 0
                && ty == libc::SOCK_DGRAM,
            "需要进程间数据报通道"
        );
        let fd = unsafe { StdDatagram::from_raw_fd(0) };
        ensure!(
            fd.local_addr()?.is_unnamed() && fd.peer_addr()?.is_unnamed(),
            "仅允许匿名本机套接字"
        );
        fd.set_nonblocking(true)?;
        let ipc = UnixDatagram::from_std(fd)?;
        let orig = preflight(mode)?;
        let mut tun = bsdtun::create("", "192.0.2.1", "192.0.2.2", "255.255.255.255", 1500)?;
        let name = tun.name().to_string();
        ensure!(
            name.starts_with("utun") && name[4..].chars().all(|c| c.is_ascii_digit()),
            "非法接口名"
        );
        let added = Added::install(mode, &name)?;
        eprintln!("[utun] {name} → 192.0.2.2；未改默认路由或 DNS。按 Ctrl+C 断开。");
        ipc.send(&[0x42]).await?;
        let mut inbuf = [0u8; 65536];
        let mut outbuf = [0u8; 65536];
        let mut last = Instant::now();
        let mut interval = tokio::time::interval(Duration::from_secs(2));
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        loop {
            tokio::select! {
              _=term.recv()=>break,
              _=tokio::signal::ctrl_c()=>break,
              _=interval.tick()=>{
                 if last.elapsed()>Duration::from_secs(5){break}
                 if base().ok().as_ref()!=Some(&orig) || added.as_ref().is_some_and(|a|!a.owns()){
                    bail!("网络策略或路由变化，已停止。")
                 }
              },
              result=ipc.recv(&mut inbuf)=>{
                let p=&inbuf[..result?];
                if p==[1]{break}
                if p==[0]{last=Instant::now();continue}
                if permitted(p,mode,true){timeout(Duration::from_secs(2),tun.write_all(p)).await??;}
              },
              r=tun.read(&mut outbuf)=>{
                let p=&outbuf[..r?]; if p.is_empty(){break}
                if permitted(p,mode,false){timeout(Duration::from_secs(2),ipc.send(p)).await??;}
              }
            }
        }
        drop(added);
        drop(tun);
        if let Mode::Host(h) = mode {
            let dst = h.to_string();
            sleep(Duration::from_millis(100)).await;
            ensure!(
                !get(&dst).is_ok_and(|s| owned_host_route(&s, &dst, &name)),
                "本次新增主机路由仍存在，请核查。"
            )
        }
        eprintln!("[utun] 已释放本次临时接口。");
        Ok(())
    }
}
