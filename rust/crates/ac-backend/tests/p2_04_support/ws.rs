//! Remote WebSocket-ish server and local client helpers for P2-04 (no `expect()`; see `mod.rs`).

use std::collections::BTreeMap;
use std::time::Duration;

use ac_backend::{PortDelta, SshCore};
use base64::Engine;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

use super::{Ctx, TestResult};

pub const T: Duration = Duration::from_secs(10);

/// Remote WebSocket-ish server: completes an HTTP Upgrade (RFC 6455 sample accept for the sample
/// key), pushes one "HMR" text frame, then echoes every byte it receives.
const WS_SCRIPT: &str = r#"#!/bin/sh
while IFS= read -r l; do
  l=$(printf '%s' "$l" | tr -d '\r')
  [ -z "$l" ] && break
done
printf 'HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n\r\n'
printf '\201\012hmr-update'
exec cat
"#;

const WS_REQUEST: &str = "GET /hmr HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n";

pub async fn sh(core: &SshCore, cmd: &str) -> TestResult<i32> {
    let out = core
        .exec(
            cmd,
            &BTreeMap::new(),
            Duration::from_secs(30),
            CancellationToken::new(),
        )
        .await
        .ctx("remote exec")?;
    Ok(out.exit_code)
}

pub async fn start_ws_server(core: &SshCore, root: &str, port: u16) -> TestResult {
    let b64 = base64::engine::general_purpose::STANDARD.encode(WS_SCRIPT);
    let cmd = format!(
        "mkdir -p {root} && printf %s '{b64}' | base64 -d > {root}/ws.sh && chmod +x {root}/ws.sh && (nohup busybox nc -lk -p {port} -e \"$PWD/{root}/ws.sh\" >/dev/null 2>&1 </dev/null &); sleep 0.5; true"
    );
    let code = sh(core, &cmd).await?;
    if code != 0 {
        return Err(format!("start remote ws server exited {code}"));
    }
    Ok(())
}

pub async fn kill_ws_server(core: &SshCore, port: u16) -> TestResult {
    let s = port.to_string();
    let (head, last) = s.split_at(s.len() - 1);
    sh(core, &format!("pkill -f 'nc -lk -p {head}[{last}]'; true")).await?;
    Ok(())
}

/// Upgrade handshake + server-pushed HMR frame + client frame echo through the forwarded port.
pub async fn ws_roundtrip(local: u16) -> TestResult {
    let mut s = timeout(T, TcpStream::connect(("127.0.0.1", local)))
        .await
        .ctx("connect timeout")?
        .ctx("connect")?;
    s.write_all(WS_REQUEST.as_bytes())
        .await
        .ctx("send upgrade")?;
    let (mut buf, mut tmp) = (Vec::new(), [0u8; 256]);
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            if buf.len() >= i + 4 + 12 {
                break i + 4;
            }
        }
        let n = timeout(T, s.read(&mut tmp))
            .await
            .ctx("read timeout")?
            .ctx("read")?;
        if n == 0 {
            return Err(format!(
                "closed before upgrade: {:?}",
                String::from_utf8_lossy(&buf)
            ));
        }
        buf.extend_from_slice(&tmp[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    assert!(head.starts_with("HTTP/1.1 101"), "head: {head}");
    assert!(
        head.contains("s3pPLMBiTxaQ9kYGzzhZRbK+xOo="),
        "head: {head}"
    );
    assert_eq!(&buf[head_end..head_end + 12], b"\x81\x0ahmr-update");
    s.write_all(b"ping-hmr!").await.ctx("send frame")?;
    let mut echo = [0u8; 9];
    timeout(T, s.read_exact(&mut echo))
        .await
        .ctx("echo timeout")?
        .ctx("echo")?;
    assert_eq!(&echo, b"ping-hmr!");
    Ok(())
}

pub async fn wait_delta(
    rx: &mut mpsc::UnboundedReceiver<PortDelta>,
    port: u16,
    opened: bool,
) -> TestResult {
    let end = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let left = end.saturating_duration_since(tokio::time::Instant::now());
        let d = timeout(left, rx.recv())
            .await
            .ctx("delta timeout")?
            .ok_or("detector channel closed")?;
        if (opened && d.opened.contains(&port)) || (!opened && d.closed.contains(&port)) {
            return Ok(());
        }
    }
}
