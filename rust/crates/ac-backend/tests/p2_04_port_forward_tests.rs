//! P2-04: `PortForwarder` (direct-tcpip to 127.0.0.1, WebSocket/HMR transparent) +
//! `RemotePortDetector` (ss / netstat / lsof parsing, 3 s polling), exercised against a REAL
//! Docker `lscr.io/linuxserver/openssh-server` (see `p2_04_support` for why a throwaway
//! forwarding-enabled sshd is started inside the container).
//!
//! Harness env: `ANDROIDCODE_TEST_SSH_PORT` (presence enables live tests), `ANDROIDCODE_TEST_SSH_KEY`,
//! optional `ANDROIDCODE_TEST_SSH_USER` / `ANDROIDCODE_TEST_SSH_CONTAINER`.
//! `ANDROIDCODE_TEST_SSH_REQUIRED=1` turns a missing harness into a hard failure.
//!
//! Errors are propagated with `?` (no `expect()`), so this file adds nothing to the workspace
//! `clippy::expect_used` set under `-D warnings`.

mod p2_04_support;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use ac_backend::{
    parse_listen_ports, parse_url_ports, PortDelta, PortForwarder, RemotePortDetector, SshCore,
    DETECT_INTERVAL,
};
use p2_04_support::ws::{kill_ws_server, sh, start_ws_server, wait_delta, ws_roundtrip, T};
use p2_04_support::{nanos, Ctx, Live, TestResult};
use tempfile::TempDir;
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

fn set(ports: &[u16]) -> BTreeSet<u16> {
    ports.iter().copied().collect()
}

#[test]
fn parses_ss_output_loopback_and_wildcard_only() {
    let ss = "\
LISTEN 0      4096       127.0.0.1:5173       0.0.0.0:*
LISTEN 0      511          0.0.0.0:3000       0.0.0.0:*
LISTEN 0      128             [::]:22              [::]:*
LISTEN 0      511            [::1]:8080            [::]:*
LISTEN 0      128         10.0.0.5:9000       0.0.0.0:*
LISTEN 0      4096               *:4200               *:*
ESTAB  0      0          127.0.0.1:6000       127.0.0.1:41000
";
    assert_eq!(parse_listen_ports(ss), set(&[22, 3000, 4200, 5173, 8080]));
}

#[test]
fn parses_busybox_netstat_output() {
    let ns = "Active Internet connections (only servers)\n\
Proto Recv-Q Send-Q Local Address           Foreign Address         State\n\
tcp        0      0 0.0.0.0:22304           0.0.0.0:*               LISTEN\n\
tcp        0      0 :::22304                :::*                    LISTEN\n\
tcp        0      0 127.0.0.1:5173          0.0.0.0:*               LISTEN\n\
tcp        0      0 127.0.0.1:2222          127.0.0.1:50000         ESTABLISHED\n";
    assert_eq!(parse_listen_ports(ns), set(&[5173, 22304]));
}

#[test]
fn parses_lsof_output() {
    let l = "COMMAND   PID  USER   FD   TYPE DEVICE SIZE/OFF NODE NAME\n\
node    12345 acdev   23u  IPv6 0x1234      0t0  TCP [::1]:5173 (LISTEN)\n\
node    12345 acdev   24u  IPv4 0x1235      0t0  TCP *:3000 (LISTEN)\n\
sshd       99 root     3u  IPv4 0x1236      0t0  TCP 127.0.0.1:2222->127.0.0.1:50000 (ESTABLISHED)\n";
    assert_eq!(parse_listen_ports(l), set(&[3000, 5173]));
}

#[test]
fn parses_dev_server_urls_from_ansi_output() {
    let out = "  \x1b[32m➜\x1b[39m  \x1b[1mLocal\x1b[22m:   http://localhost:\x1b[1m5173\x1b[22m/\n\
  Network: http://192.168.1.2:5173/\nHMR on ws://127.0.0.1:24678\nListening on http://0.0.0.0:8080\n";
    assert_eq!(parse_url_ports(out), set(&[5173, 8080, 24678]));
}

#[test]
fn delta_reports_opened_and_closed() {
    let d = PortDelta::between(&set(&[1, 2, 3]), &set(&[2, 3, 4]));
    assert_eq!(d.opened, vec![4]);
    assert_eq!(d.closed, vec![1]);
    assert!(PortDelta::between(&set(&[7]), &set(&[7])).is_empty());
    assert_eq!(DETECT_INTERVAL, Duration::from_secs(3));
}

async fn scenario(core: Arc<SshCore>, root: String, port: u16) -> TestResult {
    let mut detector =
        RemotePortDetector::new(Arc::clone(&core)).with_interval(Duration::from_millis(500));
    let first = detector.poll_once().await.ctx("baseline poll")?;
    assert!(first.closed.is_empty() && !detector.ports().contains(&port));
    let (tx, mut rx) = mpsc::unbounded_channel();
    let cancel = CancellationToken::new();
    let watch = detector.spawn(tx, cancel.clone());

    start_ws_server(&core, &root, port).await?;
    wait_delta(&mut rx, port, true).await?;

    let fwd = PortForwarder::new(Arc::clone(&core));
    let info = fwd.forward(port, None).await.ctx("forward")?;
    assert_eq!(info.remote_port, port);
    assert_ne!(info.local_port, 0);
    let again = fwd.forward(port, None).await.ctx("idempotent forward")?;
    assert_eq!(again.local_port, info.local_port);
    ws_roundtrip(info.local_port).await?;
    ws_roundtrip(info.local_port).await?;

    let dead = fwd.forward(port + 1, None).await.ctx("forward dead port")?;
    let mut c = TcpStream::connect(("127.0.0.1", dead.local_port))
        .await
        .ctx("connect dead port")?;
    let mut b = [0u8; 8];
    let r = timeout(T, c.read(&mut b))
        .await
        .ctx("dead port must close, not hang")?;
    assert!(matches!(r, Ok(0) | Err(_)));
    ws_roundtrip(info.local_port).await?;

    assert!(fwd.unforward(port).await);
    assert!(TcpStream::connect(("127.0.0.1", info.local_port))
        .await
        .is_err());
    assert!(!fwd.unforward(port).await);
    assert_eq!(fwd.list().await.len(), 1);
    fwd.shutdown().await;
    assert!(fwd.list().await.is_empty());

    kill_ws_server(&core, port).await?;
    wait_delta(&mut rx, port, false).await?;
    cancel.cancel();
    watch.await.ctx("detector task")?;
    Ok(())
}

#[tokio::test]
async fn live_forward_websocket_hmr_and_detect_remote_ports() -> TestResult {
    let dir = TempDir::new().ctx("tempdir")?;
    let Some(live) = Live::start(&dir).await? else {
        return Ok(());
    };
    assert_ne!(
        live.relay_port, 0,
        "the stdio relay must be bound to a real loopback port"
    );
    let root = format!("ac-p2-04-{}", nanos());
    let port = 30000 + (nanos() % 20000) as u16;
    let res = tokio::spawn(scenario(Arc::clone(&live.core), root.clone(), port)).await;
    let _ = kill_ws_server(&live.core, port).await;
    let _ = sh(&live.core, &format!("rm -rf {root}")).await;
    live.teardown().await;
    res.ctx("scenario task")?
}
