use anyhow::{bail, ensure, Result};
use bluetether::{establish, probe, AuthStop, Mode};
use etphonehome_common::{
    protocol::{Disconnect, Message},
    session::{self, SessionEnd},
};
use std::{
    ffi::{c_char, CStr, CString},
    io::Read,
    os::{fd::AsRawFd, unix::net::UnixStream},
    time::Duration,
};
use tokio::io::AsyncReadExt;
#[path = "link.rs"]
mod link;
extern "C" {
    fn bt_choose(address: *mut c_char, n: usize, token: *mut c_char, m: usize) -> i32;
    fn bt_alert(status: *const c_char);
    fn bt_password(token: *mut c_char, n: usize) -> i32;
    fn bt_run(fd: i32, device: *const c_char) -> i32;
}
struct Stop(&'static str);
impl std::fmt::Debug for Stop {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::fmt::Display for Stop {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for Stop {}
fn notice(text: &str) {
    if let Ok(s) = CString::new(text) {
        unsafe { bt_alert(s.as_ptr()) }
    }
}
fn parse_token(buf: &mut [i8]) -> Result<String> {
    let t = unsafe { CStr::from_ptr(buf.as_ptr()) }
        .to_string_lossy()
        .split_whitespace()
        .collect::<String>()
        .to_ascii_uppercase();
    buf.fill(0);
    ensure!(
        t.len() == 20 && t.chars().all(|c| c.is_ascii_alphanumeric()),
        "需要手机端显示的 20 位口令。"
    );
    Ok(t)
}
fn once(device: &CStr, token: String, mode: Mode) -> Result<()> {
    let (a, b) = UnixStream::pair()?;
    b.set_nonblocking(true)?;
    let thread = std::thread::spawn(move || -> Result<()> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        rt.block_on(async move {
            let mut s = tokio::net::UnixStream::from_std(b)?;
            ensure!(
                tokio::time::timeout(Duration::from_secs(34), s.read_u8()).await?? == 0x42,
                "未收到 RFCOMM 就绪信号"
            );
            let mut t = establish(s, token).await?;
            if !bluetether::mode_ok(mode, t.handshake.device_name.as_deref()) {
                return Err(Stop("手机仅允许检测，请先在手机端明确选择获准的出口网络。").into());
            }
            eprintln!("[AUTH] 已认证");
            let mut n = [0u8; 8];
            std::fs::File::open("/dev/urandom")?.read_exact(&mut n)?;
            probe(&mut t, u64::from_ne_bytes(n)).await?;
            eprintln!("[ECHO] 手机中继 IP 应答校验通过；不代表外网已连通");
            if mode == Mode::Probe {
                let _ = session::write_message(
                    &mut *t.write,
                    &Message::Disconnect(Disconnect::new("probe done")),
                )
                .await;
                return Ok(());
            }
            if let Err(e) = link::authorize() {
                eprintln!("授权失败：{e}");
                return Err(Stop("未启用网络模式。").into());
            }
            match link::run(t, mode).await {
                Ok(SessionEnd::Cancelled) => Ok(()),
                Ok(SessionEnd::PeerDisconnected(_)) => Err(Stop("手机已主动断开").into()),
                Ok(SessionEnd::TransportClosed(_)) => bail!("蓝牙传输中断"),
                Ok(SessionEnd::DeviceClosed(_)) | Err(_) => {
                    Err(Stop("临时网络接口未就绪或被关闭，请核对授权、路由冲突和系统策略。").into())
                }
            }
        })
    });
    let rc = unsafe { bt_run(a.as_raw_fd(), device.as_ptr()) };
    drop(a);
    let res = thread
        .join()
        .map_err(|_| anyhow::anyhow!("蓝牙工作线程意外退出"))?;
    if let Err(ref e) = res {
        if e.is::<AuthStop>() || e.is::<Stop>() {
            return res;
        }
    }
    match rc {
        0 => res,
        1 => Err(Stop("未找到唯一的已配对手机，请核对系统权限、地址或同名设备。").into()),
        2 => bail!("SDP 未找到服务。请保持手机端 BlueTether 前台监听。"),
        3 => bail!("RFCOMM 打开失败。请确认蓝牙权限与配对状态。"),
        4 => bail!("RFCOMM 传输失败或缓存已满。"),
        5 if res.is_ok() => res,
        5 => bail!("蓝牙已断开。"),
        _ => bail!("服务发现或打开通道超时。"),
    }
}
pub fn run() -> Result<()> {
    ensure!(
        unsafe { libc::geteuid() } != 0,
        "请以当前登录用户运行蓝牙客户端，不要使用 sudo 启动此应用。"
    );
    // Do not write a client id to the upstream app's configuration, or share a personal host name.
    std::env::set_var("ETPH_CLIENT_ID", etphonehome_common::identity::new_id());
    std::env::set_var("ETPH_CLIENT_NAME", "BlueTether");
    std::env::remove_var("ETPH_ROUTER");
    let mut args = std::env::args()
        .skip(1)
        .filter(|s| !s.starts_with("-psn_"))
        .collect::<Vec<_>>();
    let gui = args.is_empty();
    let mut a = [0i8; 256];
    let mut b = [0i8; 128];
    let mut retries = 0usize;
    let (device, mode) = if gui {
        if unsafe { bt_choose(a.as_mut_ptr(), a.len(), b.as_mut_ptr(), b.len()) } == 0 {
            return Ok(());
        }
        (
            unsafe { CStr::from_ptr(a.as_ptr()) }.to_owned(),
            Mode::Probe,
        )
    } else {
        if args.len() == 1 && matches!(args[0].as_str(), "-h" | "--help") {
            println!("bluetether --device '已配对手机名称或地址' [--probe | --utun | --host 获准的公网IPv4] [--retry]\n默认仅探测。--retry 最多重试 3 次。请勿使用 sudo 启动主程序。");
            return Ok(());
        }
        ensure!(
            args.len() >= 2 && args[0] == "--device" && !args[1].is_empty(),
            "用法见 --help"
        );
        let d = CString::new(args[1].as_str())?;
        args.drain(0..2);
        if args.last().is_some_and(|x| x == "--retry") {
            args.pop();
            retries = 3;
        }
        let mode = Mode::parse(&args.iter().map(String::as_str).collect::<Vec<_>>())?;
        ensure!(
            unsafe { bt_password(b.as_mut_ptr(), b.len()) } != 0,
            "口令只支持交互输入"
        );
        (d, mode)
    };
    let token = match parse_token(&mut b) {
        Ok(t) => t,
        Err(e) => {
            if gui {
                notice(&e.to_string())
            }
            return Err(e);
        }
    };
    for i in 0..=retries {
        if i > 0 {
            eprintln!("[RETRY] 第 {i} 次重新发现");
            std::thread::sleep(Duration::from_secs(1 << i));
        }
        match once(&device, token.clone(), mode) {
            Ok(()) => {
                if gui {
                    notice("已通过蓝牙连接、身份认证与手机中继 IP 往返检测。未测试外网，未修改 Wi-Fi、路由或 DNS。")
                }
                return Ok(());
            }
            Err(e) if i == retries || e.is::<Stop>() || e.is::<AuthStop>() => {
                if gui {
                    notice(&e.to_string())
                }
                return Err(e);
            }
            Err(e) => eprintln!("[LINK] {e}"),
        }
    }
    Ok(())
}
