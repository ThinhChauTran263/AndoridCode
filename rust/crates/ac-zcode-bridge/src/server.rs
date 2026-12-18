//! Authenticated loopback-only WebSocket RPC server (`ZCodeBridgeServer`)
//! implementing `@zcode/rpc` `SocketProtocol` + `ChannelServer` over `ws://127.0.0.1:<port>?token=<secret>`.

use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use anyhow::Context;
use futures::{SinkExt, StreamExt};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::{Response as HttpResponse, StatusCode};
use tokio_tungstenite::tungstenite::Message;
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};
use uuid::Uuid;

use crate::backend::ZCodeBridgeBackend;
use crate::channels::ChannelRouter;
use crate::rpc_codec::{
    decode_rpc_request, encode_rpc_response, normalize_call_args, FrameDecoder, ProtocolMessage,
    ProtocolMessageType, RpcRequest, RpcResponse, MAX_FRAME_PAYLOAD_BYTES,
};

/// Default bounded capacity of the per-connection outgoing WebSocket frame queue.
const OUTGOING_QUEUE_CAPACITY: usize = 512;

/// Path prefix for authenticated loopback HTTP file previews (local HTML/SVG/CSS/JS).
pub const LOCAL_PREVIEW_PATH_PREFIX: &str = "/local-preview/";

/// Loopback RFC 8252 OAuth 2.1 callback path served for Chrome Custom Tabs redirects.
pub const OAUTH_CALLBACK_PATH: &str = "/oauth/callback";

/// Maximum HTTP request header size accepted on the local preview endpoint.
const MAX_HTTP_HEADER_BYTES: usize = 16 * 1024;

/// Timeout for reading a single loopback HTTP preview request header.
const HTTP_HEADER_READ_TIMEOUT: Duration = Duration::from_secs(5);

/// Configuration options for [`ZCodeBridgeServer`].
#[derive(Debug, Clone)]
pub struct BridgeServerConfig {
    /// Local loopback port (`0` selects an OS-assigned ephemeral port).
    pub port: u16,
    /// Optional explicit shared secret token; when `None`, a 256-bit random hex token is generated.
    pub token: Option<String>,
    /// Maximum single frame payload accepted from a client (default: 100 MiB).
    pub max_frame_payload_bytes: usize,
}

impl Default for BridgeServerConfig {
    fn default() -> Self {
        Self {
            port: 0,
            token: None,
            max_frame_payload_bytes: MAX_FRAME_PAYLOAD_BYTES,
        }
    }
}

/// Handle returned after [`ZCodeBridgeServer`] binds to `127.0.0.1`.
#[derive(Debug, Clone)]
pub struct BridgeHandle {
    /// Bound loopback TCP port.
    pub port: u16,
    /// Secret authentication token required in `?token=<secret>` or `Authorization: Bearer <secret>`.
    pub token: String,
    /// Cooperative shutdown token stopping the accept loop and all active connections.
    pub shutdown: CancellationToken,
    /// Origins explicitly rejected by `ws_bridge` (e.g. active Tier 0 `PreviewHost` origins — P1-11).
    blocked_origins: Arc<RwLock<HashSet<String>>>,
}

impl BridgeHandle {
    /// Registers an origin (such as `http://127.0.0.1:<preview-port>`) to be rejected by `ws_bridge`.
    pub fn block_preview_origin(&self, origin: impl Into<String>) {
        let norm = origin
            .into()
            .trim()
            .trim_end_matches('/')
            .to_ascii_lowercase();
        if !norm.is_empty() {
            if let Ok(mut guard) = self.blocked_origins.write() {
                guard.insert(norm);
            }
        }
    }

    /// Removes a previously blocked preview origin.
    pub fn unblock_preview_origin(&self, origin: &str) {
        let norm = origin.trim().trim_end_matches('/').to_ascii_lowercase();
        if let Ok(mut guard) = self.blocked_origins.write() {
            guard.remove(&norm);
        }
    }

    /// Format the authenticated loopback WebSocket URL for `@zcode/client`'s `connectViaWebSocket`.
    pub fn ws_url(&self) -> String {
        format!("ws://127.0.0.1:{}/?token={}", self.port, self.token)
    }

    /// Format the authenticated loopback HTTP preview URL for a local workspace file so
    /// Android Chrome / system browsers and WebView preview can render HTML/SVG with relative assets.
    pub fn local_preview_url(&self, abs_file_path: &str) -> String {
        let trimmed = abs_file_path.replace('\\', "/");
        let trimmed = trimmed.trim_start_matches('/');
        let encoded = trimmed
            .split('/')
            .filter(|seg| !seg.is_empty())
            .map(percent_encode_path_segment)
            .collect::<Vec<_>>()
            .join("/");
        format!(
            "http://127.0.0.1:{}{local_prefix}{}/fs/{encoded}",
            self.port,
            self.token,
            local_prefix = LOCAL_PREVIEW_PATH_PREFIX,
        )
    }

    /// Format the RFC 8252 loopback OAuth 2.1 callback URL for native Chrome Custom Tabs redirects.
    pub fn oauth_callback_url(&self) -> String {
        format!("http://127.0.0.1:{}{}", self.port, OAUTH_CALLBACK_PATH)
    }

    /// Trigger graceful shutdown of the bridge server and all open client connections.
    pub fn stop(&self) {
        self.shutdown.cancel();
    }
}

/// Loopback authenticated WebSocket RPC bridge server.
pub struct ZCodeBridgeServer;

impl ZCodeBridgeServer {
    /// Bind an ephemeral loopback WebSocket server (`127.0.0.1:0`) with an auto-generated
    /// 256-bit random token and start serving `@zcode/rpc` connections in the background.
    pub async fn start(backend: Arc<dyn ZCodeBridgeBackend>) -> anyhow::Result<BridgeHandle> {
        Self::start_with_config(backend, BridgeServerConfig::default()).await
    }

    /// Bind a loopback WebSocket server (`127.0.0.1:<config.port>`) using the provided config.
    pub async fn start_with_config(
        backend: Arc<dyn ZCodeBridgeBackend>,
        config: BridgeServerConfig,
    ) -> anyhow::Result<BridgeHandle> {
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, config.port));
        let listener = TcpListener::bind(addr)
            .await
            .with_context(|| format!("failed to bind loopback WS bridge on {addr}"))?;
        let bound_addr = listener
            .local_addr()
            .context("failed to query bound loopback WS bridge address")?;

        let token = match config.token {
            Some(explicit) if !explicit.is_empty() => explicit,
            _ => generate_secret_token(),
        };
        let shutdown = CancellationToken::new();
        let router = ChannelRouter::new(backend);
        let blocked_origins = Arc::new(RwLock::new(HashSet::new()));

        let accept_token = Arc::new(token.clone());
        let accept_shutdown = shutdown.clone();
        let accept_blocked = Arc::clone(&blocked_origins);
        let max_payload = config.max_frame_payload_bytes;

        tokio::spawn(async move {
            info!(
                port = bound_addr.port(),
                "ac-zcode-bridge WS server listening on 127.0.0.1"
            );
            loop {
                tokio::select! {
                    _ = accept_shutdown.cancelled() => {
                        debug!("ac-zcode-bridge accept loop shutting down");
                        break;
                    }
                    accept_res = listener.accept() => {
                        match accept_res {
                            Ok((stream, peer_addr)) => {
                                if !peer_addr.ip().is_loopback() {
                                    warn!(%peer_addr, "rejected non-loopback peer connection");
                                    continue;
                                }
                                let conn_token = Arc::clone(&accept_token);
                                let conn_router = router.clone();
                                let conn_shutdown = accept_shutdown.child_token();
                                let conn_blocked = Arc::clone(&accept_blocked);
                                tokio::spawn(async move {
                                    if let Err(err) = handle_connection(
                                        stream,
                                        conn_token,
                                        conn_router,
                                        conn_shutdown,
                                        max_payload,
                                        conn_blocked,
                                    ).await {
                                        debug!(%peer_addr, error = %err, "WS bridge connection closed");
                                    }
                                });
                            }
                            Err(err) => {
                                warn!(error = %err, "loopback WS bridge accept error");
                            }
                        }
                    }
                }
            }
        });

        Ok(BridgeHandle {
            port: bound_addr.port(),
            token,
            shutdown,
            blocked_origins,
        })
    }
}

/// Generate a 64-character lowercase hex secret (256 bits of CSPRNG entropy via `Uuid::new_v4`).
pub fn generate_secret_token() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

/// Constant-time byte slice equality check avoiding early-exit timing leaks.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    let max_len = a.len().max(b.len());
    let mut diff: u8 = if a.len() == b.len() { 0 } else { 1 };
    for idx in 0..max_len {
        let ba = a.get(idx).copied().unwrap_or(0);
        let bb = b.get(idx).copied().unwrap_or(0);
        diff |= ba ^ bb;
    }
    diff == 0
}

/// Extract the `token` query parameter from a WebSocket HTTP upgrade URI query string.
pub fn extract_query_token(query: Option<&str>) -> Option<String> {
    let query = query?;
    for pair in query.split('&') {
        let mut parts = pair.splitn(2, '=');
        let key = parts.next()?;
        if key == "token" {
            let raw_val = parts.next().unwrap_or_default();
            return Some(percent_decode(raw_val));
        }
    }
    None
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut idx = 0;
    while idx < bytes.len() {
        if bytes[idx] == b'%' && idx + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[idx + 1]), hex_val(bytes[idx + 2])) {
                out.push((hi << 4) | lo);
                idx += 3;
                continue;
            }
        }
        out.push(bytes[idx]);
        idx += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn percent_encode_path_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for &b in segment.as_bytes() {
        let is_unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if is_unreserved {
            out.push(b as char);
        } else {
            out.push('%');
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0F) as usize] as char);
        }
    }
    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Returns true iff `origin` belongs to an untrusted preview surface (opaque `null`,
/// loopback `http://127.0.0.1:<port>` / `http://[::1]:<port>` preview host, or an explicitly
/// registered blocked origin — Design Doc §1.8, P1-11).
pub fn is_blocked_preview_origin(origin: &str, blocked_origins: &HashSet<String>) -> bool {
    let norm = origin.trim().trim_end_matches('/').to_ascii_lowercase();
    if norm.is_empty() {
        return false;
    }
    if norm == "null" || blocked_origins.contains(&norm) {
        return true;
    }
    norm.starts_with("http://127.0.0.1:")
        || norm == "http://127.0.0.1"
        || norm.starts_with("http://[::1]:")
        || norm == "http://[::1]"
}

fn forbidden_origin_response() -> ErrorResponse {
    let body = "Forbidden Origin".to_string();
    let mut resp = HttpResponse::new(Some(body));
    *resp.status_mut() = StatusCode::FORBIDDEN;
    if let Ok(len) = "16".parse() {
        resp.headers_mut().insert("Content-Length", len);
    }
    if let Ok(close) = "close".parse() {
        resp.headers_mut().insert("Connection", close);
    }
    resp
}

fn unauthorized_response() -> ErrorResponse {
    let body = "Unauthorized".to_string();
    let mut resp = HttpResponse::new(Some(body));
    *resp.status_mut() = StatusCode::UNAUTHORIZED;
    if let Ok(len) = "12".parse() {
        resp.headers_mut().insert("Content-Length", len);
    }
    if let Ok(close) = "close".parse() {
        resp.headers_mut().insert("Connection", close);
    }
    resp
}

struct ConnectionState {
    router: ChannelRouter,
    out_tx: mpsc::Sender<Message>,
    outgoing_msg_id: AtomicU32,
    incoming_ack_id: AtomicU32,
    active_requests: Mutex<HashMap<u64, CancellationToken>>,
    conn_cancel: CancellationToken,
}

impl ConnectionState {
    fn new(
        router: ChannelRouter,
        out_tx: mpsc::Sender<Message>,
        conn_cancel: CancellationToken,
    ) -> Self {
        Self {
            router,
            out_tx,
            outgoing_msg_id: AtomicU32::new(0),
            incoming_ack_id: AtomicU32::new(0),
            active_requests: Mutex::new(HashMap::new()),
            conn_cancel,
        }
    }

    async fn send_rpc_response(&self, response: &RpcResponse) -> bool {
        let payload = match encode_rpc_response(response) {
            Ok(bytes) => bytes,
            Err(err) => {
                warn!(error = %err, "failed to serialize RPC response");
                return false;
            }
        };
        let msg_id = self
            .outgoing_msg_id
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(1);
        let ack = self.incoming_ack_id.load(Ordering::Relaxed);
        let frame = ProtocolMessage::regular(msg_id, ack, payload);
        self.send_protocol_frame(&frame).await
    }

    async fn send_protocol_frame(&self, frame: &ProtocolMessage) -> bool {
        match frame.encode() {
            Ok(encoded) => self.out_tx.send(Message::Binary(encoded)).await.is_ok(),
            Err(err) => {
                warn!(error = %err, "failed to encode protocol frame");
                false
            }
        }
    }

    fn register_active(&self, id: u64) -> CancellationToken {
        let token = self.conn_cancel.child_token();
        if let Ok(mut guard) = self.active_requests.lock() {
            if let Some(prev) = guard.insert(id, token.clone()) {
                prev.cancel();
            }
        }
        token
    }

    fn remove_active(&self, id: u64) {
        if let Ok(mut guard) = self.active_requests.lock() {
            guard.remove(&id);
        }
    }

    fn cancel_active(&self, id: u64) {
        let token = self
            .active_requests
            .lock()
            .ok()
            .and_then(|mut guard| guard.remove(&id));
        if let Some(tok) = token {
            tok.cancel();
        }
    }

    fn cancel_all(&self) {
        self.conn_cancel.cancel();
        if let Ok(mut guard) = self.active_requests.lock() {
            for (_, token) in guard.drain() {
                token.cancel();
            }
        }
    }
}

async fn handle_connection(
    stream: TcpStream,
    expected_token: Arc<String>,
    router: ChannelRouter,
    conn_cancel: CancellationToken,
    max_frame_payload_bytes: usize,
    blocked_origins: Arc<RwLock<HashSet<String>>>,
) -> anyhow::Result<()> {
    let mut peek_buf = [0u8; 40];
    if let Ok(Ok(n)) =
        tokio::time::timeout(HTTP_HEADER_READ_TIMEOUT, stream.peek(&mut peek_buf)).await
    {
        let head = &peek_buf[..n];
        if head.starts_with(b"GET /local-preview/") || head.starts_with(b"HEAD /local-preview/") {
            return handle_local_preview_http(stream, expected_token, router, blocked_origins)
                .await;
        }
        if head.starts_with(b"GET /oauth/callback") {
            return handle_oauth_callback_http(stream, router).await;
        }
        if head.starts_with(b"POST /api/bots/") {
            return handle_bot_webhook_http(stream, router).await;
        }
    }

    let expected = Arc::clone(&expected_token);
    let blocked_for_ws = Arc::clone(&blocked_origins);
    let ws_stream =
        tokio_tungstenite::accept_hdr_async(stream, move |req: &Request, response: Response| {
            if let Some(origin) = req.headers().get("origin").and_then(|v| v.to_str().ok()) {
                let blocked_set = blocked_for_ws.read().map(|g| g.clone()).unwrap_or_default();
                if is_blocked_preview_origin(origin, &blocked_set) {
                    return Err(forbidden_origin_response());
                }
            }

            let bearer_tok = req
                .headers()
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .and_then(|h| {
                    h.strip_prefix("Bearer ")
                        .or_else(|| h.strip_prefix("bearer "))
                })
                .map(|s| s.trim().to_string());
            let provided = bearer_tok.or_else(|| extract_query_token(req.uri().query()));
            match provided {
                Some(ref candidate)
                    if constant_time_eq(candidate.as_bytes(), expected.as_bytes()) =>
                {
                    Ok(response)
                }
                _ => Err(unauthorized_response()),
            }
        })
        .await
        .context("WebSocket upgrade failed or rejected")?;

    let (mut ws_sink, mut ws_rx) = ws_stream.split();
    let (out_tx, mut out_rx) = mpsc::channel::<Message>(OUTGOING_QUEUE_CAPACITY);

    let state = Arc::new(ConnectionState::new(
        router,
        out_tx.clone(),
        conn_cancel.clone(),
    ));

    let writer_cancel = conn_cancel.clone();
    let writer_task = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = writer_cancel.cancelled() => {
                    let _ = ws_sink.close().await;
                    break;
                }
                maybe_msg = out_rx.recv() => {
                    match maybe_msg {
                        Some(msg) => {
                            if ws_sink.send(msg).await.is_err() {
                                break;
                            }
                        }
                        None => {
                            let _ = ws_sink.close().await;
                            break;
                        }
                    }
                }
            }
        }
    });

    // ChannelServer immediately emits ResponseType::Initialize ([200], undefined) on connect.
    if !state.send_rpc_response(&RpcResponse::Initialize).await {
        state.cancel_all();
        let _ = writer_task.await;
        return Ok(());
    }

    let mut decoder = FrameDecoder::with_max_payload_bytes(max_frame_payload_bytes);

    loop {
        tokio::select! {
            _ = conn_cancel.cancelled() => break,
            next = ws_rx.next() => {
                match next {
                    Some(Ok(Message::Binary(data))) => {
                        decoder.accept_chunk(&data);
                        loop {
                            match decoder.next_frame() {
                                Ok(Some(frame)) => {
                                    if !handle_protocol_frame(&state, frame).await {
                                        state.cancel_all();
                                        let _ = writer_task.await;
                                        return Ok(());
                                    }
                                }
                                Ok(None) => break,
                                Err(err) => {
                                    warn!(error = %err, "closing WS bridge connection after invalid frame");
                                    state.cancel_all();
                                    let _ = writer_task.await;
                                    return Err(err.into());
                                }
                            }
                        }
                    }
                    Some(Ok(Message::Ping(payload))) => {
                        let _ = out_tx.send(Message::Pong(payload)).await;
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(_)) => {}
                    Some(Err(err)) => {
                        debug!(error = %err, "WS read error");
                        break;
                    }
                }
            }
        }
    }

    state.cancel_all();
    drop(out_tx);
    let _ = writer_task.await;
    Ok(())
}

/// Process a single decoded `SocketProtocol` frame. Returns `false` if the connection should close.
async fn handle_protocol_frame(state: &Arc<ConnectionState>, frame: ProtocolMessage) -> bool {
    match frame.msg_type {
        ProtocolMessageType::Regular => {
            if frame.id > 0 {
                state.incoming_ack_id.store(frame.id, Ordering::Relaxed);
            }
            match decode_rpc_request(&frame.data) {
                Ok(Some(req)) => dispatch_rpc_request(state, req),
                Ok(None) => {}
                Err(err) => {
                    warn!(error = %err, "failed to decode incoming RPC request payload");
                }
            }
            true
        }
        ProtocolMessageType::KeepAlive => {
            let ack = state.incoming_ack_id.load(Ordering::Relaxed);
            let _ = state
                .send_protocol_frame(&ProtocolMessage::keep_alive(ack))
                .await;
            true
        }
        ProtocolMessageType::Ack => true,
        ProtocolMessageType::Disconnect => false,
        ProtocolMessageType::None
        | ProtocolMessageType::Control
        | ProtocolMessageType::ReplayRequest
        | ProtocolMessageType::Pause
        | ProtocolMessageType::Resume => true,
    }
}

fn dispatch_rpc_request(state: &Arc<ConnectionState>, request: RpcRequest) {
    match request {
        RpcRequest::Promise {
            id,
            channel_name,
            name,
            arg,
        } => {
            let req_cancel = state.register_active(id);
            let state_clone = Arc::clone(state);
            let args = normalize_call_args(arg);
            tokio::spawn(async move {
                let outcome = tokio::select! {
                    _ = req_cancel.cancelled() => return,
                    res = state_clone.router.call(&channel_name, &name, args) => res,
                };
                state_clone.remove_active(id);
                if req_cancel.is_cancelled() {
                    return;
                }
                match outcome {
                    Ok(data) => {
                        let _ = state_clone
                            .send_rpc_response(&RpcResponse::PromiseSuccess { id, data })
                            .await;
                    }
                    Err(err) => {
                        let _ = state_clone
                            .send_rpc_response(&RpcResponse::PromiseError {
                                id,
                                error: err.payload,
                            })
                            .await;
                    }
                }
            });
        }
        RpcRequest::PromiseCancel { id } | RpcRequest::EventDispose { id } => {
            state.cancel_active(id);
        }
        RpcRequest::EventListen {
            id,
            channel_name,
            name,
            arg,
        } => {
            let sub_cancel = state.register_active(id);
            let state_clone = Arc::clone(state);
            tokio::spawn(async move {
                let stream_result = tokio::select! {
                    _ = sub_cancel.cancelled() => {
                        state_clone.remove_active(id);
                        return;
                    }
                    res = state_clone.router.listen(&channel_name, &name, arg) => res,
                };

                let mut stream = match stream_result {
                    Ok(s) => s,
                    Err(err) => {
                        state_clone.remove_active(id);
                        if !sub_cancel.is_cancelled() {
                            let _ = state_clone
                                .send_rpc_response(&RpcResponse::EventError {
                                    id,
                                    error: err.to_event_error_payload(),
                                })
                                .await;
                        }
                        return;
                    }
                };

                loop {
                    tokio::select! {
                        _ = sub_cancel.cancelled() => break,
                        maybe_event = stream.recv() => {
                            match maybe_event {
                                Some(data) => {
                                    if !state_clone
                                        .send_rpc_response(&RpcResponse::EventFire { id, data })
                                        .await
                                    {
                                        break;
                                    }
                                }
                                None => break,
                            }
                        }
                    }
                }
                state_clone.remove_active(id);
            });
        }
    }
}

/// Handle RFC 8252 loopback OAuth 2.1 callback (`GET /oauth/callback?code=...&state=...`)
/// and return an auto-closing HTML page redirecting back into AndroidCode via deep link.
async fn handle_oauth_callback_http(
    mut stream: TcpStream,
    router: ChannelRouter,
) -> anyhow::Result<()> {
    let mut raw = Vec::with_capacity(2048);
    let mut chunk = [0u8; 1024];
    loop {
        let n = tokio::time::timeout(HTTP_HEADER_READ_TIMEOUT, stream.read(&mut chunk))
            .await
            .context("timed out reading OAuth callback headers")??;
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&chunk[..n]);
        if raw.windows(4).any(|w| w == b"\r\n\r\n") || raw.len() >= MAX_HTTP_HEADER_BYTES {
            break;
        }
    }

    let req_text = String::from_utf8_lossy(&raw);
    let target = req_text
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or("");
    let query = target.split_once('?').map(|(_, q)| q).unwrap_or("");
    let outcome = router.backend().handle_oauth_callback(query).await;

    let status_param = if outcome.ok { "ok" } else { "error" };
    let deep_link = format!(
        "androidcode://oauth/done?state={}&status={}",
        percent_encode_path_segment(&outcome.state),
        status_param
    );
    let title = if outcome.ok {
        format!("Connected to {}", html_escape(&outcome.connector_name))
    } else {
        "Connection failed".to_string()
    };
    let subtitle = html_escape(&outcome.message);
    let accent = if outcome.ok { "#22c55e" } else { "#ef4444" };
    let badge = if outcome.ok { "✓" } else { "!" };

    let html = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{title}</title>\
        <style>body{{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;background:#0f0f12;color:#f4f4f5;font-family:system-ui,-apple-system,sans-serif;padding:24px}}\
        .card{{max-width:360px;width:100%;background:#18181d;border:1px solid #2b2b34;border-radius:20px;padding:28px;text-align:center}}\
        .badge{{width:52px;height:52px;border-radius:999px;background:{accent}22;color:{accent};font-size:26px;font-weight:700;display:flex;align-items:center;justify-content:center;margin:0 auto 16px}}\
        h1{{font-size:19px;margin:0 0 8px}}p{{font-size:14px;color:#a1a1aa;margin:0 0 20px;line-height:1.5}}\
        a.btn{{display:inline-block;padding:12px 22px;border-radius:999px;background:#3b82f6;color:#fff;text-decoration:none;font-weight:600;font-size:14px}}</style></head>\
        <body><div class=\"card\"><div class=\"badge\">{badge}</div><h1>{title}</h1><p>{subtitle}</p>\
        <a class=\"btn\" href=\"{deep_link}\">Return to AndroidCode</a></div>\
        <script>setTimeout(function(){{window.location.href=\"{deep_link}\";}},180);</script></body></html>"
    );

    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{}",
        html.len(),
        html
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
    Ok(())
}

/// Handle loopback HTTP Bot Wake webhook: `POST /api/bots/<bot_id>/wake`.
async fn handle_bot_webhook_http(
    mut stream: TcpStream,
    router: ChannelRouter,
) -> anyhow::Result<()> {
    const MAX_WEBHOOK_BODY_BYTES: usize = 64 * 1024;
    let mut raw = Vec::with_capacity(2048);
    let mut chunk = [0u8; 1024];
    let header_end = loop {
        let n = tokio::time::timeout(HTTP_HEADER_READ_TIMEOUT, stream.read(&mut chunk))
            .await
            .context("timed out reading webhook headers")??;
        if n == 0 {
            return Ok(());
        }
        raw.extend_from_slice(&chunk[..n]);
        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if raw.len() >= MAX_HTTP_HEADER_BYTES {
            write_http_error(&mut stream, 413, "Payload Too Large", "Header too large").await?;
            return Ok(());
        }
    };

    let header_text = String::from_utf8_lossy(&raw[..header_end]).into_owned();
    let request_line = header_text.lines().next().unwrap_or_default();
    let target = request_line.split_whitespace().nth(1).unwrap_or_default();
    let path_only = target.split('?').next().unwrap_or_default();
    let Some(rest) = path_only.strip_prefix("/api/bots/") else {
        write_http_error(&mut stream, 404, "Not Found", "Not Found").await?;
        return Ok(());
    };
    let Some(bot_id) = rest.strip_suffix("/wake").filter(|s| !s.is_empty() && !s.contains('/')) else {
        write_http_error(&mut stream, 404, "Not Found", "Expected /api/bots/<bot_id>/wake").await?;
        return Ok(());
    };

    let mut content_length: usize = 0;
    let mut bearer_token: Option<String> = None;
    for line in header_text.lines().skip(1) {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            if key == "content-length" {
                content_length = val.parse::<usize>().unwrap_or(0).min(MAX_WEBHOOK_BODY_BYTES);
            } else if key == "authorization" {
                if let Some(tok) = val.strip_prefix("Bearer ").or_else(|| val.strip_prefix("bearer ")) {
                    bearer_token = Some(tok.trim().to_string());
                }
            } else if key == "x-bot-wake-token" && bearer_token.is_none() {
                bearer_token = Some(val.to_string());
            }
        }
    }

    let body_start = header_end + 4;
    let mut body = raw[body_start..].to_vec();
    while body.len() < content_length {
        let n = tokio::time::timeout(HTTP_HEADER_READ_TIMEOUT, stream.read(&mut chunk))
            .await
            .context("timed out reading webhook body")??;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
        if body.len() > MAX_WEBHOOK_BODY_BYTES {
            break;
        }
    }
    body.truncate(content_length);

    let body_json: serde_json::Value = if body.is_empty() {
        serde_json::json!({})
    } else {
        serde_json::from_slice(&body).unwrap_or_else(|_| serde_json::json!({}))
    };

    let (status_code, status_text, payload_str) = match router
        .backend()
        .handle_bot_webhook(bot_id, bearer_token.as_deref(), &body_json)
        .await
    {
        Ok(val) => (200u16, "OK", val.to_string()),
        Err((code, msg)) => {
            let label = match code {
                401 => "Unauthorized",
                403 => "Forbidden",
                404 => "Not Found",
                _ => "Internal Server Error",
            };
            (code, label, serde_json::json!({ "ok": false, "error": msg }).to_string())
        }
    };

    let response = format!(
        "HTTP/1.1 {status_code} {status_text}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{}",
        payload_str.len(),
        payload_str
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
    Ok(())
}

fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Serve a workspace-jailed local preview file over authenticated loopback HTTP/1.1:
/// `GET /local-preview/<token>/fs/<percent-encoded-path-segments>`
async fn handle_local_preview_http(
    mut stream: TcpStream,
    expected_token: Arc<String>,
    router: ChannelRouter,
    blocked_origins: Arc<RwLock<HashSet<String>>>,
) -> anyhow::Result<()> {
    let mut raw = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    let header_end = loop {
        let n = tokio::time::timeout(HTTP_HEADER_READ_TIMEOUT, stream.read(&mut chunk))
            .await
            .context("timed out reading local preview HTTP request")?
            .context("failed reading local preview HTTP request")?;
        if n == 0 {
            return Ok(());
        }
        raw.extend_from_slice(&chunk[..n]);
        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if raw.len() >= MAX_HTTP_HEADER_BYTES {
            write_http_error(&mut stream, 413, "Payload Too Large", "Header too large").await?;
            return Ok(());
        }
    };

    let header_text = String::from_utf8_lossy(&raw[..header_end]);
    for line in header_text.lines().skip(1) {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("origin") {
                let blocked_set = blocked_origins
                    .read()
                    .map(|g| g.clone())
                    .unwrap_or_default();
                if is_blocked_preview_origin(v.trim(), &blocked_set) {
                    write_http_error(&mut stream, 403, "Forbidden", "Forbidden Origin").await?;
                    return Ok(());
                }
            }
        }
    }
    let request_line = header_text.lines().next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let raw_target = parts.next().unwrap_or_default();
    let is_head = method.eq_ignore_ascii_case("HEAD");
    if !method.eq_ignore_ascii_case("GET") && !is_head {
        write_http_error(&mut stream, 405, "Method Not Allowed", "Method Not Allowed").await?;
        return Ok(());
    }

    let path_only = raw_target
        .split('#')
        .next()
        .unwrap_or_default()
        .split('?')
        .next()
        .unwrap_or_default();
    let Some(after_prefix) = path_only.strip_prefix(LOCAL_PREVIEW_PATH_PREFIX) else {
        write_http_error(&mut stream, 404, "Not Found", "Not Found").await?;
        return Ok(());
    };
    let Some((candidate_token, rest)) = after_prefix.split_once('/') else {
        write_http_error(&mut stream, 401, "Unauthorized", "Unauthorized").await?;
        return Ok(());
    };
    let decoded_token = percent_decode(candidate_token);
    if !constant_time_eq(decoded_token.as_bytes(), expected_token.as_bytes()) {
        write_http_error(&mut stream, 401, "Unauthorized", "Unauthorized").await?;
        return Ok(());
    }

    let Some(encoded_fs_path) = rest.strip_prefix("fs/") else {
        write_http_error(&mut stream, 404, "Not Found", "Not Found").await?;
        return Ok(());
    };

    let mut clean_segments = Vec::new();
    for raw_seg in encoded_fs_path.split('/') {
        if raw_seg.is_empty() {
            continue;
        }
        let decoded = percent_decode(raw_seg);
        if decoded == "."
            || decoded == ".."
            || decoded.contains('\0')
            || decoded.contains('/')
            || decoded.contains('\\')
        {
            write_http_error(&mut stream, 403, "Forbidden", "Invalid path segment").await?;
            return Ok(());
        }
        clean_segments.push(decoded);
    }
    if clean_segments.is_empty() {
        write_http_error(&mut stream, 404, "Not Found", "Not Found").await?;
        return Ok(());
    }
    let clean_rel_path = clean_segments.join("/");

    match router
        .backend()
        .read_local_preview_file(&clean_rel_path)
        .await
    {
        Ok(Some(file)) => {
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
                file.content_type,
                file.bytes.len()
            );
            stream.write_all(header.as_bytes()).await?;
            if !is_head {
                stream.write_all(&file.bytes).await?;
            }
            stream.flush().await?;
        }
        Ok(None) => {
            write_http_error(&mut stream, 404, "Not Found", "File not found").await?;
        }
        Err(err) => {
            let is_sandbox = err
                .payload
                .code
                .as_ref()
                .and_then(|v| v.as_str())
                .is_some_and(|c| c == "SANDBOX_ERROR");
            if is_sandbox {
                write_http_error(&mut stream, 403, "Forbidden", "Forbidden").await?;
            } else {
                write_http_error(&mut stream, 404, "Not Found", "File not found").await?;
            }
        }
    }
    Ok(())
}

async fn write_http_error(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    body: &str,
) -> anyhow::Result<()> {
    let resp = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(resp.as_bytes()).await?;
    stream.flush().await?;
    Ok(())
}
