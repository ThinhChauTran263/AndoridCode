//! MCP JSON-RPC 2.0 client (`stdio` + `streamable_http`) with workspace-jailed config
//! interpolation, offline cached tool lists, and exponential backoff reconnection.

pub mod backoff;
pub mod config;
pub mod oauth;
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
pub use oauth::{
    build_authorize_url, discover_mcp_oauth, exchange_code_for_token, generate_pkce_pair,
    parse_query_string, parse_www_authenticate, percent_decode_query, percent_encode_query,
    pkce_s256_challenge, refresh_access_token, register_dynamic_client,
    AuthorizationServerMetadata, McpOAuthDiscovery, OAuthFlowManager, OAuthFlowPollResult,
    OAuthFlowStatus, PkcePair, ProtectedResourceMetadata, StartOAuthRequest, StartedOAuthFlow,
    StoredOAuthCredentials, WwwAuthenticateChallenge,
};
pub use transport::{
    parse_sse_jsonrpc_response, JsonRpcErrorObj, JsonRpcRequest, JsonRpcResponse, NdJsonRpcIo,
    StdioTransport, StreamableHttpTransport, DEFAULT_RPC_TIMEOUT,
};

pub const MCP_PROTOCOL_VERSION: &str = "2025-11-25";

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
            "streamable_http" | "streamable-http" | "http" | "sse" => Ok(Self::StreamableHttp),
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
pub struct McpResourceTemplate {
    #[serde(rename = "uriTemplate")]
    pub uri_template: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(rename = "mimeType", default)]
    pub mime_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct McpResourceContents {
    pub uri: String,
    #[serde(rename = "mimeType", default)]
    pub mime_type: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub blob: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct McpPromptMessage {
    pub role: String,
    pub content: McpContentBlock,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct McpGetPromptResult {
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub messages: Vec<McpPromptMessage>,
}

impl McpGetPromptResult {
    pub fn render_text(&self) -> String {
        let mut out = Vec::new();
        for msg in &self.messages {
            if let Some(text) = &msg.content.text {
                if !text.trim().is_empty() {
                    out.push(text.clone());
                }
            }
        }
        out.join("\n\n")
    }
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

    pub async fn get_prompt(
        &self,
        name: &str,
        arguments: BTreeMap<String, String>,
    ) -> Result<McpGetPromptResult, McpError> {
        let params = if arguments.is_empty() {
            json!({ "name": name })
        } else {
            json!({ "name": name, "arguments": arguments })
        };
        let result = self.transport.request("prompts/get", Some(params)).await?;
        let description = result
            .get("description")
            .and_then(Value::as_str)
            .map(str::to_string);
        let mut messages = Vec::new();
        if let Some(arr) = result.get("messages").and_then(Value::as_array) {
            for item in arr {
                let role = item
                    .get("role")
                    .and_then(Value::as_str)
                    .unwrap_or("user")
                    .to_string();
                if let Some(content_val) = item.get("content") {
                    if content_val.is_object() {
                        if let Ok(block) = serde_json::from_value::<McpContentBlock>(content_val.clone()) {
                            messages.push(McpPromptMessage { role, content: block });
                        }
                    } else if let Some(blocks) = content_val.as_array() {
                        for b in blocks {
                            if let Ok(block) = serde_json::from_value::<McpContentBlock>(b.clone()) {
                                messages.push(McpPromptMessage {
                                    role: role.clone(),
                                    content: block,
                                });
                            }
                        }
                    } else if let Some(s) = content_val.as_str() {
                        messages.push(McpPromptMessage {
                            role,
                            content: McpContentBlock {
                                kind: "text".to_string(),
                                text: Some(s.to_string()),
                                mime_type: None,
                                data: None,
                            },
                        });
                    }
                }
            }
        }
        Ok(McpGetPromptResult {
            description,
            messages,
        })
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

    pub async fn read_resource(&self, uri: &str) -> Result<Vec<McpResourceContents>, McpError> {
        let result = self
            .transport
            .request("resources/read", Some(json!({ "uri": uri })))
            .await?;
        let contents_val = result
            .get("contents")
            .cloned()
            .unwrap_or_else(|| Value::Array(Vec::new()));
        let contents: Vec<McpResourceContents> = serde_json::from_value(contents_val)?;
        Ok(contents)
    }

    pub async fn list_resource_templates(&self) -> Result<Vec<McpResourceTemplate>, McpError> {
        let result = self
            .transport
            .request("resources/templates/list", Some(json!({})))
            .await?;
        let templates_val = result
            .get("resourceTemplates")
            .cloned()
            .unwrap_or_else(|| Value::Array(Vec::new()));
        let templates: Vec<McpResourceTemplate> = serde_json::from_value(templates_val)?;
        Ok(templates)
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

pub const QUARANTINE_FAILURE_THRESHOLD: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpHealthStatus {
    Connected,
    Degraded,
    Quarantined,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerHealth {
    pub server_id: String,
    pub name: String,
    pub status: McpHealthStatus,
    pub failure_streak: u32,
    pub last_error: Option<String>,
    pub tool_count: usize,
    pub resource_count: usize,
    pub prompt_count: usize,
    pub tools: Vec<String>,
}

struct ManagedServer {
    spec: McpServerSpec,
    client: Option<Arc<McpClient>>,
    cached_tools: Vec<McpTool>,
    cached_resources: Vec<McpResource>,
    cached_prompts: Vec<McpPrompt>,
    backoff: ReconnectBackoff,
    status: McpServerStatus,
    has_ever_connected: bool,
    failure_streak: u32,
    last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct DiskToolCache {
    servers: BTreeMap<String, Vec<McpTool>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerSummary {
    pub id: String,
    pub name: String,
    pub transport: McpTransportKind,
    pub enabled: bool,
    pub status: String,
    pub last_error: Option<String>,
    pub cached_tool_count: usize,
    pub backoff_attempts: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpDiscoveryResult {
    pub server_id: String,
    pub tools_count: usize,
    pub from_cache: bool,
    pub error: Option<String>,
}

fn sanitize_tool_identifier(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "unnamed".to_string()
    } else {
        out
    }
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
                    cached_resources: Vec::new(),
                    cached_prompts: Vec::new(),
                    backoff: ReconnectBackoff::new(BackoffKind::ColdStart),
                    status: McpServerStatus::Disconnected,
                    has_ever_connected: false,
                    failure_streak: 0,
                    last_error: None,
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
        if let Some(existing) = map.get_mut(&spec.id) {
            let same_endpoint = existing.spec.transport == spec.transport
                && existing.spec.command_or_url == spec.command_or_url
                && existing.spec.args == spec.args
                && existing.spec.env == spec.env
                && existing.spec.headers == spec.headers;
            if same_endpoint && existing.spec.enabled == spec.enabled && existing.client.is_some() {
                existing.spec.name = spec.name;
                return;
            }
            let preserve_cache =
                same_endpoint || existing.spec.command_or_url.trim().is_empty();
            let existing_tools = if preserve_cache {
                existing.cached_tools.clone()
            } else {
                Vec::new()
            };
            let existing_resources = if preserve_cache {
                existing.cached_resources.clone()
            } else {
                Vec::new()
            };
            let existing_prompts = if preserve_cache {
                existing.cached_prompts.clone()
            } else {
                Vec::new()
            };
            let status = if spec.enabled {
                McpServerStatus::Disconnected
            } else {
                McpServerStatus::Disabled
            };
            *existing = ManagedServer {
                spec,
                client: None,
                cached_tools: existing_tools,
                cached_resources: existing_resources,
                cached_prompts: existing_prompts,
                backoff: ReconnectBackoff::new(BackoffKind::ColdStart),
                status,
                has_ever_connected: false,
                failure_streak: 0,
                last_error: None,
            };
            return;
        }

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
                cached_tools: Vec::new(),
                cached_resources: Vec::new(),
                cached_prompts: Vec::new(),
                backoff: ReconnectBackoff::new(BackoffKind::ColdStart),
                status,
                has_ever_connected: false,
                failure_streak: 0,
                last_error: None,
            },
        );
    }

    pub async fn unregister_server(&self, id_or_name: &str) -> bool {
        let needle = id_or_name.trim();
        if needle.is_empty() {
            return false;
        }
        let mut map = self.servers.write().await;
        let before = map.len();
        map.retain(|id, entry| {
            !(id.eq_ignore_ascii_case(needle) || entry.spec.name.eq_ignore_ascii_case(needle))
        });
        map.len() < before
    }

    pub async fn set_server_enabled(&self, id_or_name: &str, enabled: bool) -> bool {
        let needle = id_or_name.trim();
        if needle.is_empty() {
            return false;
        }
        let mut map = self.servers.write().await;
        let mut updated = false;
        for (id, entry) in map.iter_mut() {
            if id.eq_ignore_ascii_case(needle) || entry.spec.name.eq_ignore_ascii_case(needle) {
                entry.spec.enabled = enabled;
                if !enabled {
                    entry.client = None;
                    entry.status = McpServerStatus::Disabled;
                } else {
                    entry.backoff.reset();
                    entry.failure_streak = 0;
                    entry.last_error = None;
                    if !matches!(entry.status, McpServerStatus::Connected) {
                        entry.status = McpServerStatus::Disconnected;
                    }
                }
                updated = true;
            }
        }
        updated
    }

    pub async fn last_error(&self, server_id: &str) -> Option<String> {
        let map = self.servers.read().await;
        map.get(server_id).and_then(|entry| match &entry.status {
            McpServerStatus::Degraded { last_error } => Some(last_error.clone()),
            _ => entry.last_error.clone(),
        })
    }

    pub async fn find_server_id_by_name(&self, name: &str) -> Option<String> {
        let needle = name.trim();
        if needle.is_empty() {
            return None;
        }
        let map = self.servers.read().await;
        map.iter()
            .find(|(id, entry)| {
                id.eq_ignore_ascii_case(needle) || entry.spec.name.eq_ignore_ascii_case(needle)
            })
            .map(|(id, _)| id.clone())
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

    pub async fn server_ids(&self) -> Vec<String> {
        self.servers.read().await.keys().cloned().collect()
    }

    pub async fn server_summaries(&self) -> Vec<McpServerSummary> {
        let map = self.servers.read().await;
        map.values()
            .map(|entry| {
                let last_error = match &entry.status {
                    McpServerStatus::Degraded { last_error } => Some(last_error.clone()),
                    _ => entry.last_error.clone(),
                };
                McpServerSummary {
                    id: entry.spec.id.clone(),
                    name: entry.spec.name.clone(),
                    transport: entry.spec.transport,
                    enabled: entry.spec.enabled,
                    status: entry.status.as_str().to_string(),
                    last_error,
                    cached_tool_count: entry.cached_tools.len(),
                    backoff_attempts: entry.backoff.attempts(),
                }
            })
            .collect()
    }

    pub async fn server_health_snapshots(&self) -> Vec<McpServerHealth> {
        let map = self.servers.read().await;
        map.values()
            .map(|entry| {
                let health_status = if entry.failure_streak >= QUARANTINE_FAILURE_THRESHOLD {
                    McpHealthStatus::Quarantined
                } else if matches!(entry.status, McpServerStatus::Connected) {
                    McpHealthStatus::Connected
                } else {
                    McpHealthStatus::Degraded
                };
                let last_error = match &entry.status {
                    McpServerStatus::Degraded { last_error } => Some(last_error.clone()),
                    _ => entry.last_error.clone(),
                };
                McpServerHealth {
                    server_id: entry.spec.id.clone(),
                    name: entry.spec.name.clone(),
                    status: health_status,
                    failure_streak: entry.failure_streak,
                    last_error,
                    tool_count: entry.cached_tools.len(),
                    resource_count: entry.cached_resources.len(),
                    prompt_count: entry.cached_prompts.len(),
                    tools: entry.cached_tools.iter().map(|t| t.name.clone()).collect(),
                }
            })
            .collect()
    }

    pub async fn cached_resources(&self, server_id: &str) -> Vec<McpResource> {
        self.servers
            .read()
            .await
            .get(server_id)
            .map(|s| s.cached_resources.clone())
            .unwrap_or_default()
    }

    pub async fn cached_prompts(&self, server_id: &str) -> Vec<McpPrompt> {
        self.servers
            .read()
            .await
            .get(server_id)
            .map(|s| s.cached_prompts.clone())
            .unwrap_or_default()
    }

    pub async fn reset_quarantine(&self, server_id: &str) {
        let mut map = self.servers.write().await;
        if let Some(entry) = map.get_mut(server_id) {
            entry.failure_streak = 0;
            entry.last_error = None;
            entry.backoff.reset();
            if entry.spec.enabled {
                entry.status = McpServerStatus::Disconnected;
            }
        }
    }

    /// Loads workspace MCP server definitions from `.androidcode/mcp.json` or `.mcp.json`
    /// (supporting both `{"servers": [...]}` and Claude/OpenCode `{"mcpServers": {...}}` shapes).
    pub async fn load_workspace_config(&self, workspace_root: &Path) -> Result<usize, McpError> {
        let candidates = [
            workspace_root.join(".androidcode").join("mcp.json"),
            workspace_root.join(".mcp.json"),
        ];
        let mut loaded = 0usize;
        for path in candidates {
            if !path.is_file() {
                continue;
            }
            let raw = std::fs::read_to_string(&path).map_err(|e| {
                McpError::ConfigInterpolation(format!("read {}: {e}", path.display()))
            })?;
            let val: Value = serde_json::from_str(&raw)?;

            if let Some(arr) = val.get("servers").and_then(Value::as_array) {
                for item in arr {
                    if let Ok(spec) = serde_json::from_value::<McpServerSpec>(item.clone()) {
                        self.register_server(spec).await;
                        loaded += 1;
                    }
                }
            }

            if let Some(obj) = val.get("mcpServers").and_then(Value::as_object) {
                for (key, cfg) in obj {
                    let enabled = cfg.get("enabled").and_then(Value::as_bool).unwrap_or(true);
                    let name = cfg
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or(key.as_str())
                        .to_string();
                    let url = cfg.get("url").and_then(Value::as_str);
                    let command = cfg.get("command").and_then(Value::as_str);
                    let (transport, command_or_url) = if let Some(u) = url {
                        (McpTransportKind::StreamableHttp, u.to_string())
                    } else if let Some(c) = command {
                        (McpTransportKind::Stdio, c.to_string())
                    } else {
                        continue;
                    };
                    let args: Vec<String> = cfg
                        .get("args")
                        .and_then(Value::as_array)
                        .map(|a| {
                            a.iter()
                                .filter_map(Value::as_str)
                                .map(str::to_string)
                                .collect()
                        })
                        .unwrap_or_default();
                    let env: BTreeMap<String, String> = cfg
                        .get("env")
                        .and_then(Value::as_object)
                        .map(|m| {
                            m.iter()
                                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                                .collect()
                        })
                        .unwrap_or_default();
                    let headers: BTreeMap<String, String> = cfg
                        .get("headers")
                        .and_then(Value::as_object)
                        .map(|m| {
                            m.iter()
                                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                                .collect()
                        })
                        .unwrap_or_default();

                    self.register_server(McpServerSpec {
                        id: key.clone(),
                        name,
                        transport,
                        command_or_url,
                        args,
                        env,
                        headers,
                        enabled,
                    })
                    .await;
                    loaded += 1;
                }
            }
        }
        Ok(loaded)
    }

    /// Discovers tools from all enabled registered servers (updating offline cache on success
    /// and falling back to cached tools on failure).
    pub async fn refresh_all_tools(&self, workspace_root: &Path) -> Vec<McpDiscoveryResult> {
        let enabled_ids: Vec<String> = {
            let map = self.servers.read().await;
            map.values()
                .filter(|s| s.spec.enabled && !s.spec.command_or_url.trim().is_empty())
                .map(|s| s.spec.id.clone())
                .collect()
        };

        let mut results = Vec::with_capacity(enabled_ids.len());
        for sid in enabled_ids {
            match self.list_tools_with_fallback(&sid, workspace_root).await {
                Ok((tools, from_cache)) => results.push(McpDiscoveryResult {
                    server_id: sid,
                    tools_count: tools.len(),
                    from_cache,
                    error: None,
                }),
                Err(e) => results.push(McpDiscoveryResult {
                    server_id: sid,
                    tools_count: 0,
                    from_cache: false,
                    error: Some(e.to_string()),
                }),
            }
        }
        results
    }

    /// Lazily discovers tools only for enabled servers that have not yet populated their tool cache
    /// and are currently eligible to connect (not in backoff).
    pub async fn refresh_uninitialized_tools(
        &self,
        workspace_root: &Path,
    ) -> Vec<McpDiscoveryResult> {
        let now = Instant::now();
        let pending_ids: Vec<String> = {
            let map = self.servers.read().await;
            map.values()
                .filter(|s| {
                    s.spec.enabled
                        && !s.spec.command_or_url.trim().is_empty()
                        && s.client.is_none()
                        && s.backoff.can_attempt_now(now)
                })
                .map(|s| s.spec.id.clone())
                .collect()
        };

        let mut results = Vec::with_capacity(pending_ids.len());
        for sid in pending_ids {
            match self.list_tools_with_fallback(&sid, workspace_root).await {
                Ok((tools, from_cache)) => results.push(McpDiscoveryResult {
                    server_id: sid,
                    tools_count: tools.len(),
                    from_cache,
                    error: None,
                }),
                Err(e) => results.push(McpDiscoveryResult {
                    server_id: sid,
                    tools_count: 0,
                    from_cache: false,
                    error: Some(e.to_string()),
                }),
            }
        }
        results
    }

    /// Returns all cached tools across all enabled servers qualified as `mcp__<server_id>__<tool>`.
    pub async fn all_qualified_tools(&self) -> Vec<(String, McpTool)> {
        let map = self.servers.read().await;
        let mut out = Vec::new();
        for (sid, entry) in map.iter() {
            if !entry.spec.enabled {
                continue;
            }
            let safe_sid = sanitize_tool_identifier(sid);
            for tool in &entry.cached_tools {
                let safe_tool = sanitize_tool_identifier(&tool.name);
                let qualified = format!("mcp__{safe_sid}__{safe_tool}");
                out.push((qualified, tool.clone()));
            }
        }
        out
    }

    /// Resolves a qualified tool name (`mcp__<server_id>__<tool_name>`) back to the real
    /// registered `(server_id, remote_tool_name)` even if identifiers were sanitized for provider schemas.
    pub async fn resolve_qualified_tool_name(&self, qualified: &str) -> Option<(String, String)> {
        let map = self.servers.read().await;
        if let Some((sid, tool)) = Self::parse_qualified_tool_name(qualified) {
            if map.contains_key(sid) {
                return Some((sid.to_string(), tool.to_string()));
            }
        }
        for (sid, entry) in map.iter() {
            let safe_sid = sanitize_tool_identifier(sid);
            for tool in &entry.cached_tools {
                let safe_tool = sanitize_tool_identifier(&tool.name);
                if format!("mcp__{safe_sid}__{safe_tool}") == qualified {
                    return Some((sid.clone(), tool.name.clone()));
                }
            }
        }
        Self::parse_qualified_tool_name(qualified).map(|(s, t)| (s.to_string(), t.to_string()))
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
                        entry.failure_streak = 0;
                        entry.last_error = None;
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
            entry.failure_streak = 0;
            entry.last_error = None;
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
        match client.list_prompts().await {
            Ok(prompts) => {
                let mut map = self.servers.write().await;
                if let Some(entry) = map.get_mut(server_id) {
                    entry.cached_prompts = prompts.clone();
                }
                Ok(prompts)
            }
            Err(err) => {
                if matches!(err, McpError::Transport(_) | McpError::Timeout(_)) {
                    self.mark_failure(server_id, err.to_string()).await;
                }
                Err(err)
            }
        }
    }

    pub async fn get_prompt(
        &self,
        server_id: &str,
        name: &str,
        arguments: BTreeMap<String, String>,
        workspace_root: &Path,
    ) -> Result<McpGetPromptResult, McpError> {
        let client = self.ensure_connected(server_id, workspace_root).await?;
        match client.get_prompt(name, arguments).await {
            Ok(res) => Ok(res),
            Err(err) => {
                if matches!(err, McpError::Transport(_) | McpError::Timeout(_)) {
                    self.mark_failure(server_id, err.to_string()).await;
                }
                Err(err)
            }
        }
    }

    pub async fn list_resources(
        &self,
        server_id: &str,
        workspace_root: &Path,
    ) -> Result<Vec<McpResource>, McpError> {
        let client = self.ensure_connected(server_id, workspace_root).await?;
        match client.list_resources().await {
            Ok(resources) => {
                let mut map = self.servers.write().await;
                if let Some(entry) = map.get_mut(server_id) {
                    entry.cached_resources = resources.clone();
                }
                Ok(resources)
            }
            Err(err) => {
                if matches!(err, McpError::Transport(_) | McpError::Timeout(_)) {
                    self.mark_failure(server_id, err.to_string()).await;
                }
                Err(err)
            }
        }
    }

    pub async fn read_resource(
        &self,
        server_id: &str,
        uri: &str,
        workspace_root: &Path,
    ) -> Result<Vec<McpResourceContents>, McpError> {
        let client = self.ensure_connected(server_id, workspace_root).await?;
        match client.read_resource(uri).await {
            Ok(contents) => Ok(contents),
            Err(err) => {
                if matches!(err, McpError::Transport(_) | McpError::Timeout(_)) {
                    self.mark_failure(server_id, err.to_string()).await;
                }
                Err(err)
            }
        }
    }

    pub async fn list_resource_templates(
        &self,
        server_id: &str,
        workspace_root: &Path,
    ) -> Result<Vec<McpResourceTemplate>, McpError> {
        let client = self.ensure_connected(server_id, workspace_root).await?;
        match client.list_resource_templates().await {
            Ok(templates) => Ok(templates),
            Err(err) => {
                if matches!(err, McpError::Transport(_) | McpError::Timeout(_)) {
                    self.mark_failure(server_id, err.to_string()).await;
                }
                Err(err)
            }
        }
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
            entry.failure_streak = entry.failure_streak.saturating_add(1);
            entry.last_error = Some(err_msg.clone());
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
