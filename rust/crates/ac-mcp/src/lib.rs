//! MCP JSON-RPC 2.0 client (`stdio` + `streamable_http`) with workspace-jailed config
//! interpolation, offline cached tool lists, and exponential backoff reconnection.

pub mod backoff;
pub mod config;
pub mod transport;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use thiserror::Error;
use tokio::sync::RwLock;

pub use backoff::{
    BackoffKind, ReconnectBackoff, COLD_START_INITIAL_SECS, COLD_START_MAX_SECS, DROP_INITIAL_SECS,
    DROP_MAX_SECS,
};
pub use config::{interpolate_config_value, interpolate_server_spec};
pub use transport::{
    parse_sse_jsonrpc_response, JsonRpcErrorObj, JsonRpcRequest, JsonRpcResponse, NdJsonRpcIo,
    StdioTransport, StreamableHttpTransport, DEFAULT_RPC_TIMEOUT,
};

pub const MCP_PROTOCOL_VERSION: &str = "2025-03-26";

#[derive(Debug, Error)]
pub enum McpError {
    #[error("missing environment variable: {0}")]
    MissingEnvVar(String),
    #[error("config interpolation failed: {0}")]
    ConfigInterpolation(String),
    #[error("config path escapes workspace: {0}")]
    WorkspaceEscape(String),
    #[error("transport error: {0}")]
    Transport(String),
    #[error("HTTP status {status}: {body}")]
    HttpStatus { status: u16, body: String },
    #[error("JSON-RPC error {code}: {message}")]
    Rpc { code: i64, message: String },
    #[error("protocol error: {0}")]
    Protocol(String),
    #[error("timeout: {0}")]
    Timeout(String),
    #[error("server not found: {0}")]
    ServerNotFound(String),
    #[error("server disabled: {0}")]
    ServerDisabled(String),
    #[error("backoff active, retry in {remaining_ms}ms")]
    BackoffActive { remaining_ms: u64 },
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpTransportKind {
    Stdio,
    StreamableHttp,
}

impl McpTransportKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stdio => "stdio",
            Self::StreamableHttp => "streamable_http",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, McpError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "stdio" => Ok(Self::Stdio),
            "streamable_http" | "http" | "sse" => Ok(Self::StreamableHttp),
            other => Err(McpError::Protocol(format!("unknown MCP transport '{other}'"))),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerSpec {
    pub id: String,
    pub name: String,
    pub transport: McpTransportKind,
    pub command_or_url: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerInfo {
    pub protocol_version: String,
    pub server_name: String,
    pub server_version: String,
    pub capabilities: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct McpTool {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(rename = "inputSchema", default = "default_object_schema")]
    pub input_schema: Value,
}

fn default_object_schema() -> Value {
    json!({ "type": "object", "properties": {} })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct McpPromptArgument {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct McpPrompt {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub arguments: Vec<McpPromptArgument>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct McpResource {
    pub uri: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(rename = "mimeType", default)]
    pub mime_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct McpContentBlock {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub mime_type: Option<String>,
    #[serde(default)]
    pub data: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct McpToolCallResult {
    #[serde(default)]
    pub content: Vec<McpContentBlock>,
    #[serde(rename = "isError", default)]
    pub is_error: bool,
    #[serde(rename = "structuredContent", default)]
    pub structured_content: Option<Value>,
}

impl McpToolCallResult {
    pub fn text_summary(&self) -> String {
        let mut parts = Vec::new();
        for block in &self.content {
            if let Some(text) = &block.text {
                parts.push(text.clone());
            }
        }
        if parts.is_empty() {
            if let Some(sc) = &self.structured_content {
                return sc.to_string();
            }
        }
        parts.join("\n")
    }
}

enum ActiveTransport {
    Stdio(Box<StdioTransport>),
    StreamableHttp(StreamableHttpTransport),
}

impl ActiveTransport {
    async fn request(&self, method: &str, params: Option<Value>) -> Result<Value, McpError> {
        match self {
            Self::Stdio(t) => t.request(method, params).await,
            Self::StreamableHttp(t) => t.request(method, params).await,
        }
    }

    async fn notify(&self, method: &str, params: Option<Value>) -> Result<(), McpError> {
        match self {
            Self::Stdio(t) => t.notify(method, params).await,
            Self::StreamableHttp(t) => t.notify(method, params).await,
        }
    }

    async fn close(&self) {
        if let Self::Stdio(t) = self {
            t.close().await;
        }
    }
}

/// Single MCP server JSON-RPC 2.0 client supporting `stdio` and `streamable_http`.
pub struct McpClient {
    spec: McpServerSpec,
    transport: ActiveTransport,
    server_info: RwLock<Option<McpServerInfo>>,
}

impl McpClient {
    pub fn connect(
        spec: McpServerSpec,
        workspace_root: &Path,
        timeout: Duration,
    ) -> Result<Self, McpError> {
        if !spec.enabled {
            return Err(McpError::ServerDisabled(spec.name.clone()));
        }
        let resolved = interpolate_server_spec(&spec, workspace_root, |k| std::env::var(k).ok())?;
        let transport = match resolved.transport {
            McpTransportKind::Stdio => {
                let t = StdioTransport::spawn(
                    &resolved.command_or_url,
                    &resolved.args,
                    workspace_root,
                    &resolved.env,
                    timeout,
                )?;
                ActiveTransport::Stdio(Box::new(t))
            }
            McpTransportKind::StreamableHttp => {
                let t = StreamableHttpTransport::new(
                    resolved.command_or_url.clone(),
                    resolved.headers.clone(),
                    timeout,
                )?;
                ActiveTransport::StreamableHttp(t)
            }
        };

        Ok(Self {
            spec: resolved,
            transport,
            server_info: RwLock::new(None),
        })
    }

    pub fn spec(&self) -> &McpServerSpec {
        &self.spec
    }

    pub async fn server_info(&self) -> Option<McpServerInfo> {
        self.server_info.read().await.clone()
    }

    pub async fn initialize(&self) -> Result<McpServerInfo, McpError> {
        let params = json!({
            "protocolVersion": MCP_PROTOCOL_VERSION,
            "capabilities": {
                "roots": { "listChanged": false }
            },
            "clientInfo": {
                "name": "androidcode",
                "version": env!("CARGO_PKG_VERSION")
            }
        });
        let result = self.transport.request("initialize", Some(params)).await?;
        let info = McpServerInfo {
            protocol_version: result
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or(MCP_PROTOCOL_VERSION)
                .to_string(),
            server_name: result
                .get("serverInfo")
                .and_then(|s| s.get("name"))
                .and_then(Value::as_str)
                .unwrap_or(&self.spec.name)
                .to_string(),
            server_version: result
                .get("serverInfo")
                .and_then(|s| s.get("version"))
                .and_then(Value::as_str)
                .unwrap_or("0.0.0")
                .to_string(),
            capabilities: result
                .get("capabilities")
                .cloned()
                .unwrap_or_else(|| json!({})),
        };
        *self.server_info.write().await = Some(info.clone());

        // Best-effort initialized notification per MCP spec
        let _ = self
            .transport
            .notify("notifications/initialized", Some(json!({})))
            .await;

        Ok(info)
    }

    pub async fn list_tools(&self) -> Result<Vec<McpTool>, McpError> {
        let result = self.transport.request("tools/list", Some(json!({}))).await?;
        let tools_val = result
            .get("tools")
            .cloned()
            .unwrap_or_else(|| Value::Array(Vec::new()));
        let tools: Vec<McpTool> = serde_json::from_value(tools_val)?;
        Ok(tools)
    }

    pub async fn call_tool(
        &self,
        name: &str,
        arguments: Value,
    ) -> Result<McpToolCallResult, McpError> {
        let params = json!({
            "name": name,
            "arguments": arguments
        });
        let result = self.transport.request("tools/call", Some(params)).await?;
        let parsed: McpToolCallResult = serde_json::from_value(result)?;
        Ok(parsed)
    }

    pub async fn list_prompts(&self) -> Result<Vec<McpPrompt>, McpError> {
        let result = self.transport.request("prompts/list", Some(json!({}))).await?;
        let prompts_val = result
            .get("prompts")
            .cloned()
            .unwrap_or_else(|| Value::Array(Vec::new()));
        let prompts: Vec<McpPrompt> = serde_json::from_value(prompts_val)?;
        Ok(prompts)
    }

    pub async fn list_resources(&self) -> Result<Vec<McpResource>, McpError> {
        let result = self
            .transport
            .request("resources/list", Some(json!({})))
            .await?;
        let resources_val = result
            .get("resources")
            .cloned()
            .unwrap_or_else(|| Value::Array(Vec::new()));
        let resources: Vec<McpResource> = serde_json::from_value(resources_val)?;
        Ok(resources)
    }

    pub async fn close(&self) {
        self.transport.close().await;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum McpServerStatus {
    Disabled,
    Disconnected,
    Connected,
    Degraded { last_error: String },
}

impl McpServerStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Disconnected => "disconnected",
            Self::Connected => "connected",
            Self::Degraded { .. } => "degraded",
        }
    }
}

struct ManagedServer {
    spec: McpServerSpec,
    client: Option<Arc<McpClient>>,
    cached_tools: Vec<McpTool>,
    backoff: ReconnectBackoff,
    status: McpServerStatus,
    has_ever_connected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct DiskToolCache {
    servers: BTreeMap<String, Vec<McpTool>>,
}

/// Multi-server MCP registry with offline cached tool lists and exponential backoff reconnection.
pub struct McpClientManager {
    servers: RwLock<BTreeMap<String, ManagedServer>>,
    cache_path: Option<PathBuf>,
    timeout: Duration,
}

impl McpClientManager {
    pub fn new(cache_path: Option<PathBuf>) -> Self {
        let mut initial_cache = DiskToolCache::default();
        if let Some(ref p) = cache_path {
            if let Ok(bytes) = std::fs::read(p) {
                if let Ok(parsed) = serde_json::from_slice::<DiskToolCache>(&bytes) {
                    initial_cache = parsed;
                }
            }
        }
        let mut servers = BTreeMap::new();
        for (id, tools) in initial_cache.servers {
            servers.insert(
                id.clone(),
                ManagedServer {
                    spec: McpServerSpec {
                        id: id.clone(),
                        name: id,
                        transport: McpTransportKind::StreamableHttp,
                        command_or_url: String::new(),
                        args: Vec::new(),
                        env: BTreeMap::new(),
                        headers: BTreeMap::new(),
                        enabled: false,
                    },
                    client: None,
                    cached_tools: tools,
                    backoff: ReconnectBackoff::new(BackoffKind::ColdStart),
                    status: McpServerStatus::Disconnected,
                    has_ever_connected: false,
                },
            );
        }

        Self {
            servers: RwLock::new(servers),
            cache_path,
            timeout: DEFAULT_RPC_TIMEOUT,
        }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub async fn register_server(&self, spec: McpServerSpec) {
        let mut map = self.servers.write().await;
        let existing_tools = map
            .get(&spec.id)
            .map(|s| s.cached_tools.clone())
            .unwrap_or_default();
        let status = if spec.enabled {
            McpServerStatus::Disconnected
        } else {
            McpServerStatus::Disabled
        };
        map.insert(
            spec.id.clone(),
            ManagedServer {
                spec,
                client: None,
                cached_tools: existing_tools,
                backoff: ReconnectBackoff::new(BackoffKind::ColdStart),
                status,
                has_ever_connected: false,
            },
        );
    }

    pub async fn status(&self, server_id: &str) -> Option<McpServerStatus> {
        self.servers.read().await.get(server_id).map(|s| s.status.clone())
    }

    pub async fn backoff_attempts(&self, server_id: &str) -> u32 {
        self.servers
            .read()
            .await
            .get(server_id)
            .map(|s| s.backoff.attempts())
            .unwrap_or(0)
    }

    pub async fn cached_tools(&self, server_id: &str) -> Vec<McpTool> {
        self.servers
            .read()
            .await
            .get(server_id)
            .map(|s| s.cached_tools.clone())
            .unwrap_or_default()
    }

    /// Returns all cached tools across all enabled servers qualified as `mcp__<server_id>__<tool>`.
    pub async fn all_qualified_tools(&self) -> Vec<(String, McpTool)> {
        let map = self.servers.read().await;
        let mut out = Vec::new();
        for (sid, entry) in map.iter() {
            if !entry.spec.enabled {
                continue;
            }
            for tool in &entry.cached_tools {
                let qualified = format!("mcp__{sid}__{}", tool.name);
                out.push((qualified, tool.clone()));
            }
        }
        out
    }

    async fn persist_cache(&self) {
        let Some(ref path) = self.cache_path else {
            return;
        };
        let map = self.servers.read().await;
        let mut disk = DiskToolCache::default();
        for (id, entry) in map.iter() {
            if !entry.cached_tools.is_empty() {
                disk.servers.insert(id.clone(), entry.cached_tools.clone());
            }
        }
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(bytes) = serde_json::to_vec_pretty(&disk) {
            let _ = std::fs::write(path, bytes);
        }
    }

    /// Connects (or reuses existing connection) to `server_id`, refreshes `tools/list`,
    /// updates the offline cache, or falls back to cached tools on connection failure.
    pub async fn list_tools_with_fallback(
        &self,
        server_id: &str,
        workspace_root: &Path,
    ) -> Result<(Vec<McpTool>, bool), McpError> {
        let client = match self.ensure_connected(server_id, workspace_root).await {
            Ok(c) => c,
            Err(err) => {
                let cached = self.cached_tools(server_id).await;
                if !cached.is_empty() {
                    return Ok((cached, true));
                }
                return Err(err);
            }
        };

        match client.list_tools().await {
            Ok(tools) => {
                {
                    let mut map = self.servers.write().await;
                    if let Some(entry) = map.get_mut(server_id) {
                        entry.cached_tools = tools.clone();
                        entry.status = McpServerStatus::Connected;
                        entry.backoff.record_success();
                        entry.has_ever_connected = true;
                    }
                }
                self.persist_cache().await;
                Ok((tools, false))
            }
            Err(err) => {
                self.mark_failure(server_id, err.to_string()).await;
                let cached = self.cached_tools(server_id).await;
                if !cached.is_empty() {
                    Ok((cached, true))
                } else {
                    Err(err)
                }
            }
        }
    }

    pub async fn ensure_connected(
        &self,
        server_id: &str,
        workspace_root: &Path,
    ) -> Result<Arc<McpClient>, McpError> {
        let spec = {
            let map = self.servers.read().await;
            let entry = map
                .get(server_id)
                .ok_or_else(|| McpError::ServerNotFound(server_id.to_string()))?;
            if !entry.spec.enabled {
                return Err(McpError::ServerDisabled(entry.spec.name.clone()));
            }
            if let Some(client) = &entry.client {
                return Ok(Arc::clone(client));
            }
            let now = Instant::now();
            if !entry.backoff.can_attempt_now(now) {
                let rem = entry.backoff.remaining_delay(now).as_millis() as u64;
                return Err(McpError::BackoffActive { remaining_ms: rem });
            }
            entry.spec.clone()
        };

        let client = match McpClient::connect(spec, workspace_root, self.timeout) {
            Ok(c) => Arc::new(c),
            Err(err) => {
                self.mark_failure(server_id, err.to_string()).await;
                return Err(err);
            }
        };

        if let Err(err) = client.initialize().await {
            client.close().await;
            self.mark_failure(server_id, err.to_string()).await;
            return Err(err);
        }

        let mut map = self.servers.write().await;
        if let Some(entry) = map.get_mut(server_id) {
            entry.client = Some(Arc::clone(&client));
            entry.status = McpServerStatus::Connected;
            entry.backoff.record_success();
            entry.has_ever_connected = true;
        }
        Ok(client)
    }

    pub async fn call_tool(
        &self,
        server_id: &str,
        tool_name: &str,
        arguments: Value,
        workspace_root: &Path,
    ) -> Result<McpToolCallResult, McpError> {
        let client = self.ensure_connected(server_id, workspace_root).await?;
        match client.call_tool(tool_name, arguments).await {
            Ok(res) => Ok(res),
            Err(err) => {
                if matches!(err, McpError::Transport(_) | McpError::Timeout(_)) {
                    self.mark_failure(server_id, err.to_string()).await;
                }
                Err(err)
            }
        }
    }

    pub async fn list_prompts(
        &self,
        server_id: &str,
        workspace_root: &Path,
    ) -> Result<Vec<McpPrompt>, McpError> {
        let client = self.ensure_connected(server_id, workspace_root).await?;
        client.list_prompts().await
    }

    pub async fn list_resources(
        &self,
        server_id: &str,
        workspace_root: &Path,
    ) -> Result<Vec<McpResource>, McpError> {
        let client = self.ensure_connected(server_id, workspace_root).await?;
        client.list_resources().await
    }

    async fn mark_failure(&self, server_id: &str, err_msg: String) {
        let mut map = self.servers.write().await;
        if let Some(entry) = map.get_mut(server_id) {
            if let Some(old_client) = entry.client.take() {
                tokio::spawn(async move {
                    old_client.close().await;
                });
            }
            if entry.has_ever_connected {
                entry.backoff.set_kind(BackoffKind::ConnectionDrop);
            } else {
                entry.backoff.set_kind(BackoffKind::ColdStart);
            }
            entry.backoff.record_failure(Instant::now());
            entry.status = McpServerStatus::Degraded {
                last_error: err_msg,
            };
        }
    }

    /// Parses a qualified tool name `mcp__<server_id>__<tool_name>` into `(server_id, tool_name)`.
    pub fn parse_qualified_tool_name(qualified: &str) -> Option<(&str, &str)> {
        let rest = qualified.strip_prefix("mcp__")?;
        rest.split_once("__")
    }
}
