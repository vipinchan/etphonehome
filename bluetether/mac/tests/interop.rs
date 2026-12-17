use bluetether::{establish, probe, AuthStop};
use etphonehome_common::{
    protocol::{Disconnect, Message},
    session,
};
use tokio::net::TcpStream;

#[tokio::test]
#[ignore = "requires the local JVM Standin"]
async fn real_kotlin_session_over_loopback() {
    let port: u16 = std::env::var("BT_TEST_PORT").unwrap().parse().unwrap();
    let dial = || TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port));
    let err = establish(dial().await.unwrap(), "WRONG".to_owned())
        .await
        .err()
        .expect("invalid token accepted");
    assert!(
        err.downcast_ref::<AuthStop>().is_some(),
        "unexpected error {err:?}"
    );
    let mut t = establish(dial().await.unwrap(), "TESTNOTREAL23456789X".to_owned())
        .await
        .unwrap();
    for nonce in [0, 101, 0x85efcafeabbacd15, u64::MAX] {
        probe(&mut t, nonce).await.unwrap();
    }
    session::write_message(
        &mut *t.write,
        &Message::Disconnect(Disconnect::new("test done")),
    )
    .await
    .unwrap();
}
