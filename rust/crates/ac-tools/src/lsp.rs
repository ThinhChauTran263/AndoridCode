#![forbid(unsafe_code)]
//! Stdio JSON-RPC Language Server Protocol (LSP) client supporting
//! `goToDefinition`, `findReferences`, `hover`, and `diagnostics`
//! against configured or available language servers.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use thiserror::Error;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

/// Maximum single LSP JSON-RPC payload accepted from a language server (8 MiB).
pub const MAX_LSP_FRAME_BYTES: usize = 8 * 1024 * 1024;
/// Default timeout for a single LSP RPC roundtrip (ms).
pub const DEFAULT_LSP_TIMEOUT_MS: u64 = 10_000;

#[derive(Debug, Error)]
pub enum LspError {
    #[error("language server unavailable for '{language_id}' (program '{program}'): {detail}")]
    ServerUnavailable {
        language_id: String,
        program: String,
        detail: String,
    },
    #[error("unsupported language for path: {0}")]
    UnsupportedLanguage(String),
    #[error("LSP protocol error: {0}")]
    Protocol(String),
    #[error("LSP server returned error ({code}): {message}")]
    ServerError { code: i64, message: String },
    #[error("LSP operation '{0}' timed out")]
    Timeout(String),
    #[error("LSP I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Supported built-in LSP operations exposed via the `lsp` tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LspOperation {
    GoToDefinition,
    FindReferences,
    Hover,
    Diagnostics,
}

impl LspOperation {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "gotodefinition" | "go_to_definition" | "definition" => Some(Self::GoToDefinition),
            "findreferences" | "find_references" | "references" => Some(Self::FindReferences),
            "hover" => Some(Self::Hover),
            "diagnostics" | "diagnostic" => Some(Self::Diagnostics),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::GoToDefinition => "goToDefinition",
            Self::FindReferences => "findReferences",
            Self::Hover => "hover",
            Self::Diagnostics => "diagnostics",
        }
    }
}

/// Configuration for launching a stdio language server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LspServerConfig {
    pub language_id: String,
    pub program: String,
    pub args: Vec<String>,
    pub extensions: Vec<String>,
}

/// Returns built-in default stdio language server configs mapped by file extension.
pub fn default_language_server_configs() -> Vec<LspServerConfig> {
    vec![
        LspServerConfig {
            language_id: "rust".into(),
            program: "rust-analyzer".into(),
            args: Vec::new(),
            extensions: vec!["rs".into()],
        },
        LspServerConfig {
            language_id: "typescript".into(),
            program: "typescript-language-server".into(),
            args: vec!["--stdio".into()],
            extensions: vec![
                "ts".into(),
                "tsx".into(),
                "mts".into(),
                "cts".into(),
                "js".into(),
                "jsx".into(),
                "mjs".into(),
                "cjs".into(),
            ],
        },
        LspServerConfig {
            language_id: "python".into(),
            program: "pyright-langserver".into(),
            args: vec!["--stdio".into()],
            extensions: vec!["py".into(), "pyi".into()],
        },
        LspServerConfig {
            language_id: "go".into(),
            program: "gopls".into(),
            args: vec!["serve".into()],
            extensions: vec!["go".into()],
        },
        LspServerConfig {
            language_id: "kotlin".into(),
            program: "kotlin-language-server".into(),
            args: Vec::new(),
            extensions: vec!["kt".into(), "kts".into()],
        },
        LspServerConfig {
            language_id: "cpp".into(),
            program: "clangd".into(),
            args: Vec::new(),
            extensions: vec![
                "c".into(),
                "h".into(),
                "cc".into(),
                "cpp".into(),
                "cxx".into(),
                "hpp".into(),
            ],
        },
        LspServerConfig {
            language_id: "java".into(),
            program: "jdtls".into(),
            args: Vec::new(),
            extensions: vec!["java".into()],
        },
        LspServerConfig {
            language_id: "zig".into(),
            program: "zls".into(),
            args: Vec::new(),
            extensions: vec!["zig".into()],
        },
    ]
}

/// Finds a matching language server configuration for `path` (custom configs override defaults).
pub fn find_server_for_path(
    path: &Path,
    custom_servers: &[LspServerConfig],
) -> Option<LspServerConfig> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())?;
    for cfg in custom_servers {
        if cfg
            .extensions
            .iter()
            .any(|e| e.trim_start_matches('.').eq_ignore_ascii_case(&ext))
        {
            return Some(cfg.clone());
        }
    }
    default_language_server_configs().into_iter().find(|cfg| {
        cfg.extensions
            .iter()
            .any(|e| e.trim_start_matches('.').eq_ignore_ascii_case(&ext))
    })
}

/// Converts a filesystem path into a canonical RFC 8089 `file://` URI.
pub fn path_to_file_uri(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let mut encoded = String::with_capacity(raw.len() + 16);
    for byte in raw.as_bytes() {
        match *byte {
            b' ' => encoded.push_str("%20"),
            b'#' => encoded.push_str("%23"),
            b'?' => encoded.push_str("%3F"),
            b'%' => encoded.push_str("%25"),
            _ => encoded.push(*byte as char),
        }
    }
    if encoded.starts_with('/') {
        format!("file://{encoded}")
    } else {
        format!("file:///{encoded}")
    }
}

/// Encodes a JSON-RPC message into an LSP `Content-Length` framed buffer.
pub fn encode_lsp_frame(message: &Value) -> Result<Vec<u8>, LspError> {
    let body = serde_json::to_vec(message)
        .map_err(|e| LspError::Protocol(format!("serialize LSP JSON: {e}")))?;
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    let mut out = Vec::with_capacity(header.len() + body.len());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

/// Reads a single `Content-Length` framed JSON-RPC message from an async buffered reader.
pub async fn read_lsp_frame<R: AsyncBufRead + Unpin>(reader: &mut R) -> Result<Value, LspError> {
    let mut content_length: Option<usize> = None;
    let mut line = String::new();
    let mut header_count = 0usize;

    loop {
        line.clear();
        let n = reader.read_line(&mut line).await?;
        if n == 0 {
            return Err(LspError::Protocol(
                "unexpected EOF while reading LSP frame header".into(),
            ));
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        header_count += 1;
        if header_count > 64 {
            return Err(LspError::Protocol("too many LSP headers".into()));
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                let parsed = v
                    .trim()
                    .parse::<usize>()
                    .map_err(|e| LspError::Protocol(format!("invalid Content-Length: {e}")))?;
                if parsed > MAX_LSP_FRAME_BYTES {
                    return Err(LspError::Protocol(format!(
                        "LSP frame size {parsed} exceeds ceiling {MAX_LSP_FRAME_BYTES}"
                    )));
                }
                content_length = Some(parsed);
            }
        }
    }

    let len = content_length
        .ok_or_else(|| LspError::Protocol("missing Content-Length header".into()))?;
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload).await?;
    serde_json::from_slice(&payload)
        .map_err(|e| LspError::Protocol(format!("invalid LSP JSON payload: {e}")))
}

/// Low-level transport-agnostic LSP JSON-RPC session (works over child stdio OR in-memory streams).
pub struct LspSession<R, W>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    reader: R,
    writer: W,
    next_id: i64,
    timeout: Duration,
    published_diagnostics: BTreeMap<String, Vec<Value>>,
}

impl<R, W> LspSession<R, W>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    pub fn new(reader: R, writer: W, timeout: Duration) -> Self {
        Self {
            reader,
            writer,
            next_id: 1,
            timeout,
            published_diagnostics: BTreeMap::new(),
        }
    }

    pub fn diagnostics_for_uri(&self, uri: &str) -> Vec<Value> {
        self.published_diagnostics
            .get(uri)
            .cloned()
            .unwrap_or_default()
    }

    async fn send_message(&mut self, msg: &Value) -> Result<(), LspError> {
        let frame = encode_lsp_frame(msg)?;
        tokio::time::timeout(self.timeout, self.writer.write_all(&frame))
            .await
            .map_err(|_| LspError::Timeout("write_frame".into()))??;
        tokio::time::timeout(self.timeout, self.writer.flush())
            .await
            .map_err(|_| LspError::Timeout("flush_frame".into()))??;
        Ok(())
    }

    pub async fn notify(&mut self, method: &str, params: Value) -> Result<(), LspError> {
        let msg = json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params,
        });
        self.send_message(&msg).await
    }

    pub async fn request(&mut self, method: &str, params: Value) -> Result<Value, LspError> {
        let id = self.next_id;
        self.next_id += 1;
        let msg = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        self.send_message(&msg).await?;

        let deadline = tokio::time::Instant::now() + self.timeout;
        loop {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                return Err(LspError::Timeout(method.to_string()));
            }
            let incoming = tokio::time::timeout(remaining, read_lsp_frame(&mut self.reader))
                .await
                .map_err(|_| LspError::Timeout(method.to_string()))??;

            // Capture push diagnostics & respond politely to server->client requests
            if let Some(in_method) = incoming.get("method").and_then(Value::as_str) {
                if in_method == "textDocument/publishDiagnostics" {
                    if let Some(p) = incoming.get("params") {
                        if let Some(uri) = p.get("uri").and_then(Value::as_str) {
                            let diags = p
                                .get("diagnostics")
                                .and_then(Value::as_array)
                                .cloned()
                                .unwrap_or_default();
                            self.published_diagnostics.insert(uri.to_string(), diags);
                        }
                    }
                }
                if let Some(req_id) = incoming.get("id") {
                    let reply = json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": Value::Null,
                    });
                    let _ = self.send_message(&reply).await;
                }
                continue;
            }

            if incoming.get("id").and_then(Value::as_i64) == Some(id) {
                if let Some(err) = incoming.get("error") {
                    let code = err.get("code").and_then(Value::as_i64).unwrap_or(-32603);
                    let message = err
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown LSP error")
                        .to_string();
                    return Err(LspError::ServerError { code, message });
                }
                return Ok(incoming.get("result").cloned().unwrap_or(Value::Null));
            }
        }
    }

    pub async fn initialize(&mut self, root_uri: &str) -> Result<Value, LspError> {
        let res = self
            .request(
                "initialize",
                json!({
                    "processId": std::process::id(),
                    "rootUri": root_uri,
                    "capabilities": {
                        "textDocument": {
                            "hover": { "contentFormat": ["markdown", "plaintext"] },
                            "definition": { "linkSupport": true },
                            "references": {},
                            "publishDiagnostics": { "relatedInformation": true },
                            "diagnostic": { "dynamicRegistration": false }
                        }
                    },
                    "clientInfo": {
                        "name": "androidcode-lsp",
                        "version": "0.1.0"
                    }
                }),
            )
            .await?;
        self.notify("initialized", json!({})).await?;
        Ok(res)
    }

    pub async fn did_open(
        &mut self,
        uri: &str,
        language_id: &str,
        text: &str,
    ) -> Result<(), LspError> {
        self.notify(
            "textDocument/didOpen",
            json!({
                "textDocument": {
                    "uri": uri,
                    "languageId": language_id,
                    "version": 1,
                    "text": text,
                }
            }),
        )
        .await
    }

    pub async fn go_to_definition(
        &mut self,
        uri: &str,
        line0: u32,
        character0: u32,
    ) -> Result<Value, LspError> {
        self.request(
            "textDocument/definition",
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": line0, "character": character0 }
            }),
        )
        .await
    }

    pub async fn find_references(
        &mut self,
        uri: &str,
        line0: u32,
        character0: u32,
        include_declaration: bool,
    ) -> Result<Value, LspError> {
        self.request(
            "textDocument/references",
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": line0, "character": character0 },
                "context": { "includeDeclaration": include_declaration }
            }),
        )
        .await
    }

    pub async fn hover(
        &mut self,
        uri: &str,
        line0: u32,
        character0: u32,
    ) -> Result<Value, LspError> {
        self.request(
            "textDocument/hover",
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": line0, "character": character0 }
            }),
        )
        .await
    }

    /// Requests LSP 3.17 pull diagnostics (`textDocument/diagnostic`) and merges any
    /// pushed `textDocument/publishDiagnostics` notifications received from the server.
    pub async fn diagnostics(&mut self, uri: &str) -> Result<Vec<Value>, LspError> {
        match self
            .request(
                "textDocument/diagnostic",
                json!({ "textDocument": { "uri": uri } }),
            )
            .await
        {
            Ok(val) => {
                let mut out = val
                    .get("items")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                if out.is_empty() {
                    out = self.diagnostics_for_uri(uri);
                }
                Ok(out)
            }
            Err(LspError::ServerError { code: -32601, .. }) => {
                // Server uses push `textDocument/publishDiagnostics` instead of pull diagnostics;
                // briefly drain any immediately arriving notification frames.
                let drain_until = tokio::time::Instant::now() + Duration::from_millis(250);
                while self.diagnostics_for_uri(uri).is_empty() {
                    let rem = drain_until.saturating_duration_since(tokio::time::Instant::now());
                    if rem.is_zero() {
                        break;
                    }
                    match tokio::time::timeout(rem, read_lsp_frame(&mut self.reader)).await {
                        Ok(Ok(msg)) => {
                            if msg.get("method").and_then(Value::as_str)
                                == Some("textDocument/publishDiagnostics")
                            {
                                if let Some(p) = msg.get("params") {
                                    if let Some(u) = p.get("uri").and_then(Value::as_str) {
                                        let diags = p
                                            .get("diagnostics")
                                            .and_then(Value::as_array)
                                            .cloned()
                                            .unwrap_or_default();
                                        self.published_diagnostics.insert(u.to_string(), diags);
                                    }
                                }
                            }
                        }
                        _ => break,
                    }
                }
                Ok(self.diagnostics_for_uri(uri))
            }
            Err(other) => Err(other),
        }
    }

    pub async fn shutdown(&mut self) -> Result<(), LspError> {
        let _ = self.request("shutdown", Value::Null).await;
        let _ = self.notify("exit", Value::Null).await;
        Ok(())
    }
}

/// Child-process-backed stdio LSP client.
pub struct LspClient {
    child: Child,
    session: LspSession<BufReader<ChildStdout>, ChildStdin>,
    config: LspServerConfig,
}

impl LspClient {
    pub async fn spawn(
        config: LspServerConfig,
        workspace_root: &Path,
        timeout: Duration,
    ) -> Result<Self, LspError> {
        #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): group (a) tracked for P2-03 ExecutionBackend::spawn migration
        let mut cmd = Command::new(&config.program);
        cmd.args(&config.args)
            .current_dir(workspace_root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);

        let mut child = cmd.spawn().map_err(|e| LspError::ServerUnavailable {
            language_id: config.language_id.clone(),
            program: config.program.clone(),
            detail: e.to_string(),
        })?;

        let stdout = child.stdout.take().ok_or_else(|| {
            LspError::Protocol("failed to capture language server stdout".into())
        })?;
        let stdin = child.stdin.take().ok_or_else(|| {
            LspError::Protocol("failed to capture language server stdin".into())
        })?;

        let mut session = LspSession::new(BufReader::new(stdout), stdin, timeout);
        let root_uri = path_to_file_uri(workspace_root);
        session.initialize(&root_uri).await?;

        Ok(Self {
            child,
            session,
            config,
        })
    }

    pub fn config(&self) -> &LspServerConfig {
        &self.config
    }

    pub async fn did_open(&mut self, uri: &str, text: &str) -> Result<(), LspError> {
        self.session
            .did_open(uri, &self.config.language_id, text)
            .await
    }

    pub async fn go_to_definition(
        &mut self,
        uri: &str,
        line0: u32,
        character0: u32,
    ) -> Result<Value, LspError> {
        self.session.go_to_definition(uri, line0, character0).await
    }

    pub async fn find_references(
        &mut self,
        uri: &str,
        line0: u32,
        character0: u32,
        include_declaration: bool,
    ) -> Result<Value, LspError> {
        self.session
            .find_references(uri, line0, character0, include_declaration)
            .await
    }

    pub async fn hover(
        &mut self,
        uri: &str,
        line0: u32,
        character0: u32,
    ) -> Result<Value, LspError> {
        self.session.hover(uri, line0, character0).await
    }

    pub async fn diagnostics(&mut self, uri: &str) -> Result<Vec<Value>, LspError> {
        self.session.diagnostics(uri).await
    }

    pub async fn shutdown(mut self) -> Result<(), LspError> {
        let _ = self.session.shutdown().await;
        let _ = tokio::time::timeout(Duration::from_secs(2), self.child.wait()).await;
        let _ = self.child.kill().await;
        Ok(())
    }
}

/// High-level request for a single `lsp` tool invocation (1-based line/character inputs).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LspRequest {
    pub operation: LspOperation,
    pub file_path: PathBuf,
    pub workspace_root: PathBuf,
    /// 1-based line number (converted to 0-based LSP Position).
    pub line: u32,
    /// 1-based character column (converted to 0-based LSP Position).
    pub character: u32,
    pub timeout_ms: u64,
    pub server_override: Option<LspServerConfig>,
}

/// Structured output returned by [`run_lsp_operation`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LspResult {
    pub operation: String,
    pub language_id: String,
    pub server_program: String,
    pub file_uri: String,
    pub result: Value,
    pub diagnostics: Vec<Value>,
    pub summary: String,
}

/// Formats a concise human/LLM-readable summary for any LSP result payload.
pub fn format_lsp_summary(operation: LspOperation, result: &Value, diagnostics: &[Value]) -> String {
    match operation {
        LspOperation::Diagnostics => {
            if diagnostics.is_empty() {
                "No LSP diagnostics reported.".to_string()
            } else {
                let mut lines = vec![format!("LSP diagnostics ({}):", diagnostics.len())];
                for d in diagnostics.iter().take(40) {
                    let sev = match d.get("severity").and_then(Value::as_u64) {
                        Some(1) => "error",
                        Some(2) => "warning",
                        Some(3) => "info",
                        Some(4) => "hint",
                        _ => "diag",
                    };
                    let ln = d
                        .pointer("/range/start/line")
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                        + 1;
                    let col = d
                        .pointer("/range/start/character")
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                        + 1;
                    let msg = d.get("message").and_then(Value::as_str).unwrap_or("");
                    lines.push(format!("- [{sev}] L{ln}:{col}: {msg}"));
                }
                lines.join("\n")
            }
        }
        LspOperation::Hover => {
            if result.is_null() {
                "No hover information at this position.".to_string()
            } else if let Some(val) = result.pointer("/contents/value").and_then(Value::as_str) {
                val.to_string()
            } else if let Some(s) = result.get("contents").and_then(Value::as_str) {
                s.to_string()
            } else {
                serde_json::to_string_pretty(result).unwrap_or_else(|_| result.to_string())
            }
        }
        LspOperation::GoToDefinition | LspOperation::FindReferences => {
            let items: Vec<&Value> = match result {
                Value::Array(arr) => arr.iter().collect(),
                Value::Object(_) => vec![result],
                _ => Vec::new(),
            };
            if items.is_empty() {
                format!("No {} locations found.", operation.as_str())
            } else {
                let mut lines = vec![format!(
                    "{} ({} location(s)):",
                    operation.as_str(),
                    items.len()
                )];
                for loc in items.iter().take(50) {
                    let uri = loc
                        .get("uri")
                        .or_else(|| loc.get("targetUri"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let range = loc
                        .get("range")
                        .or_else(|| loc.get("targetSelectionRange"))
                        .or_else(|| loc.get("targetRange"));
                    let ln = range
                        .and_then(|r| r.pointer("/start/line"))
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                        + 1;
                    let col = range
                        .and_then(|r| r.pointer("/start/character"))
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                        + 1;
                    lines.push(format!("- {uri}:{ln}:{col}"));
                }
                lines.join("\n")
            }
        }
    }
}

/// Runs a single end-to-end LSP operation over an existing `LspSession` (used by both
/// [`run_lsp_operation`] and deterministic in-memory transport tests).
#[allow(clippy::too_many_arguments)]
pub async fn execute_lsp_on_session<R, W>(
    session: &mut LspSession<R, W>,
    language_id: &str,
    server_program: &str,
    file_uri: &str,
    file_text: &str,
    operation: LspOperation,
    line1: u32,
    character1: u32,
) -> Result<LspResult, LspError>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    session.did_open(file_uri, language_id, file_text).await?;
    let line0 = line1.saturating_sub(1);
    let char0 = character1.saturating_sub(1);

    let (result, diagnostics) = match operation {
        LspOperation::GoToDefinition => {
            let val = session.go_to_definition(file_uri, line0, char0).await?;
            let diags = session.diagnostics_for_uri(file_uri);
            (val, diags)
        }
        LspOperation::FindReferences => {
            let val = session
                .find_references(file_uri, line0, char0, true)
                .await?;
            let diags = session.diagnostics_for_uri(file_uri);
            (val, diags)
        }
        LspOperation::Hover => {
            let val = session.hover(file_uri, line0, char0).await?;
            let diags = session.diagnostics_for_uri(file_uri);
            (val, diags)
        }
        LspOperation::Diagnostics => {
            let diags = session.diagnostics(file_uri).await?;
            (Value::Array(diags.clone()), diags)
        }
    };

    let summary = format_lsp_summary(operation, &result, &diagnostics);
    Ok(LspResult {
        operation: operation.as_str().to_string(),
        language_id: language_id.to_string(),
        server_program: server_program.to_string(),
        file_uri: file_uri.to_string(),
        result,
        diagnostics,
        summary,
    })
}

/// Executes a one-shot LSP request against a configured/available stdio language server.
pub async fn run_lsp_operation(req: &LspRequest) -> Result<LspResult, LspError> {
    let config = match &req.server_override {
        Some(cfg) => cfg.clone(),
        None => find_server_for_path(&req.file_path, &[])
            .ok_or_else(|| LspError::UnsupportedLanguage(req.file_path.display().to_string()))?,
    };
    #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): group (a) tracked for P2-03 WorkspaceFs migration
    let text = tokio::fs::read_to_string(&req.file_path).await?;
    let timeout = Duration::from_millis(req.timeout_ms.clamp(500, 60_000));
    let mut client = LspClient::spawn(config.clone(), &req.workspace_root, timeout).await?;
    let file_uri = path_to_file_uri(&req.file_path);

    let out = execute_lsp_on_session(
        &mut client.session,
        &config.language_id,
        &config.program,
        &file_uri,
        &text,
        req.operation,
        req.line,
        req.character,
    )
    .await;
    let _ = client.shutdown().await;
    out
}
