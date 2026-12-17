// The foreground process keeps the Bluetooth permission and authenticated stream.
// A single-use helper only receives scoped IPv4 datagrams over an inherited socket.
use anyhow::{bail, ensure, Result};
use bluetether::{permitted, Mode};
use etphonehome_common::session::{self, SessionEnd, Transport};
use std::{
    io,
    os::fd::OwnedFd,
    os::unix::{fs::MetadataExt, net::UnixDatagram as StdDatagram},
    path::Path,
    pin::Pin,
    process::Stdio,
    sync::Arc,
    task::{Context, Poll},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::UnixDatagram,
    process::Command,
};

const HELPER: &str = "/Applications/BlueTether.app/Contents/Helpers/BlueTetherLink";
pub fn authorize() -> Result<()> {
    let path = Path::new(HELPER);
    ensure!(
        path.canonicalize()?.as_path() == path,
        "仅支持安装包中的固定路径"
    );
    for p in path
        .ancestors()
        .take_while(|p| *p != Path::new("/Applications"))
    {
        let m = p.symlink_metadata()?;
        ensure!(
            m.uid() == 0 && m.mode() & 0o022 == 0 && !m.is_symlink(),
            "网络辅助程序的权限不安全"
        )
    }
    ensure!(std::fs::metadata(path)?.is_file(), "缺少网络辅助程序");
    eprintln!("将仅为本次连接启用临时 utun。若策略不允许，请取消。");
    let status = std::process::Command::new("/usr/bin/sudo")
        .arg("-v")
        .status()?;
    ensure!(status.success(), "未获管理员授权");
    Ok(())
}
struct Packets(Arc<UnixDatagram>, Mode);
impl AsyncRead for Packets {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        self.0.poll_recv(cx, buf)
    }
}
impl AsyncWrite for Packets {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, p: &[u8]) -> Poll<io::Result<usize>> {
        if !permitted(p, self.1, true) {
            return Poll::Ready(Ok(p.len()));
        }
        self.0.poll_send(cx, p)
    }
    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}
pub async fn run(t: Transport, mode: Mode) -> Result<SessionEnd> {
    let (a, b) = StdDatagram::pair()?;
    a.set_nonblocking(true)?;
    let d = Arc::new(UnixDatagram::from_std(a)?);
    let mut cmd = Command::new("/usr/bin/sudo");
    cmd.args(["-n", "--", HELPER]);
    match mode {
        Mode::Host(h) => {
            cmd.arg("--host").arg(h.to_string());
        }
        Mode::PointToPoint => {
            cmd.arg("--utun");
        }
        _ => bail!("not a link mode"),
    }
    let mut child = cmd
        .stdin(Stdio::from(OwnedFd::from(b)))
        .stdout(Stdio::null())
        .spawn()?;
    let mut ack = [0u8; 4];
    tokio::select! {
       status=child.wait()=>bail!("utun helper refused: {:?}",status?),
       result=tokio::time::timeout(Duration::from_secs(8),d.recv(&mut ack))=>ensure!(result??==1&&ack[0]==0x42,"utun helper not ready"),
    }
    let heartbeat = d.clone();
    let live = tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            if heartbeat.send(&[0]).await.is_err() {
                break;
            }
        }
    });
    let opts = session::ForwardOptions::default();
    let (stopped, mut stop) = tokio::sync::oneshot::channel::<()>();
    let shutdown = async move {
        tokio::select! {_=tokio::signal::ctrl_c()=>{},_=&mut stop=>{}}
    };
    let f = session::forward(t, Packets(d.clone(), mode), opts, shutdown);
    tokio::pin!(f);
    let result = tokio::select! {
      r=&mut f=>r.map(|(e,stats)|{eprintln!("[utun] 发送 {} B，接收 {} B",stats.bytes_sent,stats.bytes_received);e}),
      _=child.wait()=>{let _=stopped.send(());let _=tokio::time::timeout(Duration::from_secs(3),&mut f).await;Ok(SessionEnd::DeviceClosed("helper stopped".into()))}
    };
    live.abort();
    let _ = d.try_send(&[1]);
    match tokio::time::timeout(Duration::from_secs(8), child.wait()).await {
        Ok(Ok(s)) if s.success() => {}
        _ => bail!("辅助进程未确认清理完成，请核查网络状态"),
    }
    result
}
