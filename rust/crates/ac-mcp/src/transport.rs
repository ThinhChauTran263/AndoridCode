//! MCP JSON-RPC 2.0 transports: `stdio` (newline-delimited) and `streamable_http` (reqwest + rustls).

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;

use crate::McpError;

pub const DEFAULT_RPC_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcErrorObj {
    pub code: i64,
    pub message: String,
    #[serde(default)]
    pub data: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    #[serde(default)]
    pub id: Option<Value>,
    #[serde(default)]
    pub result: Option<Value>,
    #[serde(default)]
    pub error: Option<JsonRpcErrorObj>,
}

fn response_matches_id(resp: &JsonRpcResponse, expected_id: u64) -> bool {
    match &resp.id {
        Some(Value::Number(n)) => n.as_u64() == Some(expected_id),
        Some(Value::String(s)) => s.parse::<u64>().ok() == Some(expected_id),
        _ => false,
    }
}

/// Newline-delimited JSON-RPC 2.0 stream pair (generic for child stdio and duplex tests).
pub struct NdJsonRpcIo<R, W> {
    reader: BufReader<R>,
    writer: W,
}

impl<R, W> NdJsonRpcIo<R, W>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    pub fn from_buf(reader: BufReader<R>, writer: W) -> Self {
        Self { reader, writer }
    }
}

impl<R, W> NdJsonRpcIo<R, W>
where
    R: tokio::io::AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    pub fn new(reader: R, writer: W) -> Self {
        Self {
            reader: BufReader::new(reader),
            writer,
        }
    }

    pub async fn send_notification(&mut self, method: &str, params: Option<Value>) -> Result<(), McpError> {
        let req = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: None,
            method: method.to_string(),
            params,
        };
        let mut line = serde_json::to_string(&req)?;
        line.push('\n');
        self.writer
            .write_all(line.as_bytes())
            .await
            .map_err(|e| McpError::Transport(format!("stdio write notification: {e}")))?;
        self.writer
            .flush()
            .await
            .map_err(|e| McpError::Transport(format!("stdio flush notification: {e}")))?;
        Ok(())
    }

    pub async fn request(
        &mut self,
        id: u64,
        method: &str,
        params: Option<Value>,
        timeout: Duration,
    ) -> Result<Value, McpError> {
        let req = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(id),
            method: method.to_string(),
            params,
        };
        let mut line = serde_json::to_string(&req)?;
        line.push('\n');
        self.writer
            .write_all(line.as_bytes())
            .await
            .map_err(|e| McpError::Transport(format!("stdio write request: {e}")))?;
        self.writer
            .flush()
            .await
            .map_err(|e| McpError::Transport(format!("stdio flush request: {e}")))?;

        let read_fut = async {
            let mut buf = String::new();
            loop {
                buf.clear();
                let n = self
                    .reader
                    .read_line(&mut buf)
                    .await
                    .map_err(|e| McpError::Transport(format!("stdio read response: {e}")))?;
                if n == 0 {
                    return Err(McpError::Transport("stdio MCP server closed stdout".into()));
                }
                let trimmed = buf.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let Ok(resp) = serde_json::from_str::<JsonRpcResponse>(trimmed) else {
                    // Ignore non-JSON diagnostic log lines emitted on stdout
                    continue;
                };
                // Skip server-initiated notifications without an id
                if !response_matches_id(&resp, id) {
                    continue;
                }
                if let Some(err) = resp.error {
                    return Err(McpError::Rpc {
                        code: err.code,
                        message: err.message,
                    });
                }
                return Ok(resp.result.unwrap_or_else(|| json!({})));
            }
        };

        tokio::time::timeout(timeout, read_fut)
            .await
            .map_err(|_| McpError::Timeout(format!("stdio request '{method}' timed out")))?
    }
}

pub struct StdioTransport {
    io: Mutex<NdJsonRpcIo<ChildStdout, ChildStdin>>,
    child: Mutex<Child>,
    next_id: AtomicU64,
    timeout: Duration,
}

impl StdioTransport {
    pub fn spawn(
        program: &str,
        args: &[String],
        cwd: &Path,
        env: &BTreeMap<String, String>,
        timeout: Duration,
    ) -> Result<Self, McpError> {
        let mut cmd = Command::new(program);
        cmd.args(args)
            .current_dir(cwd)
            .envs(env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);

        let mut child = cmd
            .spawn()
            .map_err(|e| McpError::Transport(format!("spawn stdio MCP server '{program}': {e}")))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| McpError::Transport("missing child stdin".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| McpError::Transport("missing child stdout".into()))?;

        Ok(Self {
            io: Mutex::new(NdJsonRpcIo::new(stdout, stdin)),
            child: Mutex::new(child),
            next_id: AtomicU64::new(1),
            timeout,
        })
    }

    pub async fn request(&self, method: &str, params: Option<Value>) -> Result<Value, McpError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut io = self.io.lock().await;
        io.request(id, method, params, self.timeout).await
    }

    pub async fn notify(&self, method: &str, params: Option<Value>) -> Result<(), McpError> {
        let mut io = self.io.lock().await;
        io.send_notification(method, params).await
    }

    pub async fn close(&self) {
        let mut child = self.child.lock().await;
        let _ = child.kill().await;
        let _ = child.wait().await;
    }
}

pub struct StreamableHttpTransport {
    client: reqwest::Client,
    endpoint_url: String,
    headers: BTreeMap<String, String>,
    session_id: Arc<Mutex<Option<String>>>,
    next_id: AtomicU64,
    timeout: Duration,
}

impl StreamableHttpTransport {
    pub fn new(
        endpoint_url: String,
        headers: BTreeMap<String, String>,
        timeout: Duration,
    ) -> Result<Self, McpError> {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(timeout)
            .use_rustls_tls()
            .build()
            .map_err(|e| McpError::Transport(format!("build MCP reqwest client: {e}")))?;

        Ok(Self {
            client,
            endpoint_url,
            headers,
            session_id: Arc::new(Mutex::new(None)),
            next_id: AtomicU64::new(1),
            timeout,
        })
    }

    pub async fn session_id(&self) -> Option<String> {
        self.session_id.lock().await.clone()
    }

    pub async fn request(&self, method: &str, params: Option<Value>) -> Result<Value, McpError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let payload = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(id),
            method: method.to_string(),
            params,
        };

        let mut req = self
            .client
            .post(&self.endpoint_url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .timeout(self.timeout);

        if let Some(sid) = self.session_id.lock().await.clone() {
            req = req.header("Mcp-Session-Id", sid);
        }
        for (k, v) in &self.headers {
            req = req.header(k.as_str(), v.as_str());
        }

        let resp = req
            .json(&payload)
            .send()
            .await
            .map_err(|e| {
                if e.is_timeout() {
                    McpError::Timeout(format!("streamable_http POST '{method}' timed out: {e}"))
                } else {
                    McpError::Transport(format!("streamable_http POST failed: {e}"))
                }
            })?;

        let status = resp.status();
        if let Some(sid_hdr) = resp.headers().get("mcp-session-id") {
            if let Ok(sid_str) = sid_hdr.to_str() {
                if !sid_str.trim().is_empty() {
                    let mut guard = self.session_id.lock().await;
                    *guard = Some(sid_str.trim().to_string());
                }
            }
        }

        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();

        let body_text = resp
            .text()
            .await
            .map_err(|e| {
                if e.is_timeout() {
                    McpError::Timeout(format!("read HTTP body '{method}' timed out: {e}"))
                } else {
                    McpError::Transport(format!("read HTTP body: {e}"))
                }
            })?;

        if !status.is_success() {
            if status.as_u16() == 404 {
                // MCP Streamable HTTP spec: 404 invalidates stale Mcp-Session-Id.
                *self.session_id.lock().await = None;
            }
            return Err(McpError::HttpStatus {
                status: status.as_u16(),
                body: body_text,
            });
        }

        if content_type.contains("text/event-stream") {
            return parse_sse_jsonrpc_response(&body_text, id);
        }

        let rpc: JsonRpcResponse = serde_json::from_str(body_text.trim())
            .map_err(|e| McpError::Protocol(format!("invalid JSON-RPC response: {e}; body={body_text}")))?;
        if let Some(err) = rpc.error {
            return Err(McpError::Rpc {
                code: err.code,
                message: err.message,
            });
        }
        Ok(rpc.result.unwrap_or_else(|| json!({})))
    }

    pub async fn notify(&self, method: &str, params: Option<Value>) -> Result<(), McpError> {
        let payload = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: None,
            method: method.to_string(),
            params,
        };
        let mut req = self
            .client
            .post(&self.endpoint_url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .timeout(self.timeout);

        if let Some(sid) = self.session_id.lock().await.clone() {
            req = req.header("Mcp-Session-Id", sid);
        }
        for (k, v) in &self.headers {
            req = req.header(k.as_str(), v.as_str());
        }

        let resp = req
            .json(&payload)
            .send()
            .await
            .map_err(|e| McpError::Transport(format!("streamable_http notify failed: {e}")))?;

        if !resp.status().is_success() && resp.status().as_u16() != 202 {
            let status = resp.status().as_u16();
            let body = resp.text().await.unwrap_or_default();
            return Err(McpError::HttpStatus { status, body });
        }
        Ok(())
    }
}

/// Parses an MCP Streamable HTTP `text/event-stream` body extracting the JSON-RPC response matching `id`.
pub fn parse_sse_jsonrpc_response(sse_body: &str, expected_id: u64) -> Result<Value, McpError> {
    let mut data_buf = String::new();
    let mut matched: Option<JsonRpcResponse> = None;

    for raw_line in sse_body.lines().chain(std::iter::once("")) {
        let line = raw_line.trim_end_matches('\r');
        if line.is_empty() {
            let trimmed = data_buf.trim();
            if !trimmed.is_empty() {
                if let Ok(resp) = serde_json::from_str::<JsonRpcResponse>(trimmed) {
                    if response_matches_id(&resp, expected_id) {
                        matched = Some(resp);
                        break;
                    }
                }
            }
            data_buf.clear();
            continue;
        }
        if let Some(rest) = line.strip_prefix("data:") {
            if !data_buf.is_empty() {
                data_buf.push('\n');
            }
            data_buf.push_str(rest.trim_start());
        }
    }

    let resp = matched.ok_or_else(|| {
        McpError::Protocol(format!(
            "SSE response did not contain JSON-RPC message with id={expected_id}"
        ))
    })?;
    if let Some(err) = resp.error {
        return Err(McpError::Rpc {
            code: err.code,
            message: err.message,
        });
    }
    Ok(resp.result.unwrap_or_else(|| json!({})))
}
