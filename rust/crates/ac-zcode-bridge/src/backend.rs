//! Backend trait (`ZCodeBridgeBackend`), RPC error types, and event streaming
//! primitives bridged by `ac-zcode-bridge`.

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::mpsc;

use crate::rpc_codec::{
    proxy_method_not_found_message, RpcErrorPayload, RpcEventErrorPayload, RpcValue,
};
use crate::v4_protocol::{
    ClientHello, CommandAck, CommandAckStatus, CommandKey, CommandQueryItem,
    CommandQueryLookupResult, CommandsQueryResult, ConversationSubscribeAck, HelloMessage,
    SubscribeAck, SubscribeMode, V4ConversationFileChangesResult, V4ConversationResyncResult,
    V4ConversationRowsRangeResult, V4ConversationSubscribeResult, V4SessionsIndexSubscribeResult,
    V4WorkspaceConfigSubscribeResult,
};

/// File payload returned by [`ZCodeBridgeBackend::read_local_preview_file`] for
/// authenticated loopback HTTP preview (`GET /local-preview/<token>/fs/<path>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPreviewFile {
    pub bytes: Vec<u8>,
    pub content_type: &'static str,
}

/// Outcome returned by [`ZCodeBridgeBackend::handle_oauth_callback`] for loopback
/// RFC 8252 OAuth 2.1 redirect (`GET /oauth/callback?code=...&state=...`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OAuthCallbackOutcome {
    pub ok: bool,
    pub state: String,
    pub connector_name: String,
    pub message: String,
}

/// Default bounded capacity for per-subscription event streams.
pub const DEFAULT_EVENT_CHANNEL_CAPACITY: usize = 256;

/// Current wall-clock timestamp in Unix milliseconds.
pub fn current_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Structured RPC error mapped onto `ResponseType::PromiseError` (202) or `EventError` (205).
#[derive(Debug, Clone)]
pub struct RpcError {
    pub payload: Box<RpcErrorPayload>,
}

impl RpcError {
    /// Create a basic `Error` payload.
    pub fn new(name: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            payload: Box::new(RpcErrorPayload {
                message: message.into(),
                name: name.into(),
                stack: None,
                code: None,
                kind: None,
                status: None,
                retry_after_ms: None,
                data: None,
                detail: None,
                details: None,
                task_id: None,
                trace_id: None,
                retryable: None,
                profile_id: None,
            }),
        }
    }

    /// Create an error with a structured `code` field (e.g., `ZCODE_AGENT_RUNTIME_UNAVAILABLE`).
    pub fn with_code(
        name: impl Into<String>,
        message: impl Into<String>,
        code: impl Into<String>,
    ) -> Self {
        let mut err = Self::new(name, message);
        err.payload.code = Some(Value::String(code.into()));
        err
    }

    /// Exact `ProxyChannel` method-not-found error expected by `@zcode/ui` capability probing.
    pub fn method_not_found(command: &str) -> Self {
        Self::new("Error", proxy_method_not_found_message(command))
    }

    /// Exact `ProxyChannel` event-not-found error.
    pub fn event_not_found(event: &str) -> Self {
        Self::new("Error", format!("Event not found: {event}"))
    }

    /// Unknown RPC channel error matching `ChannelServer`.
    pub fn unknown_channel(channel: &str) -> Self {
        Self::new("Unknown channel", format!("Unknown channel: '{channel}'"))
    }

    /// Invalid parameters error.
    pub fn invalid_params(message: impl Into<String>) -> Self {
        Self::with_code("InvalidParams", message, "INVALID_PARAMS")
    }

    /// Internal backend failure error.
    pub fn internal(message: impl Into<String>) -> Self {
        Self::with_code("InternalError", message, "INTERNAL_ERROR")
    }

    /// Convert to `ResponseType::EventError` (205) payload.
    pub fn to_event_error_payload(&self) -> RpcEventErrorPayload {
        RpcEventErrorPayload {
            name: self.payload.name.clone(),
            message: self.payload.message.clone(),
            stack: self.payload.stack.clone(),
        }
    }
}

impl fmt::Display for RpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.payload.name, self.payload.message)
    }
}

impl std::error::Error for RpcError {}

impl From<anyhow::Error> for RpcError {
    fn from(err: anyhow::Error) -> Self {
        Self::internal(err.to_string())
    }
}

/// Sender half for pushing `EventFire` (204) values to a subscribed RPC client.
#[derive(Debug, Clone)]
pub struct EventSender {
    tx: mpsc::Sender<RpcValue>,
}

impl EventSender {
    /// Push a raw [`RpcValue`] event asynchronously. Returns `false` if the subscriber disconnected.
    pub async fn emit(&self, value: RpcValue) -> bool {
        self.tx.send(value).await.is_ok()
    }

    /// Non-blocking attempt to push an [`RpcValue`] event.
    pub fn try_emit(&self, value: RpcValue) -> bool {
        self.tx.try_send(value).is_ok()
    }

    /// Serialize `value` to JSON and push it as an `RpcValue`.
    pub async fn emit_json<T: Serialize + Sync>(&self, value: &T) -> bool {
        match serde_json::to_value(value) {
            Ok(json_val) => self.emit(RpcValue::from_json(json_val)).await,
            Err(_) => false,
        }
    }

    /// Non-blocking JSON event push.
    pub fn try_emit_json<T: Serialize>(&self, value: &T) -> bool {
        match serde_json::to_value(value) {
            Ok(json_val) => self.try_emit(RpcValue::from_json(json_val)),
            Err(_) => false,
        }
    }

    /// Returns `true` if the client subscription has been disposed or closed.
    pub fn is_closed(&self) -> bool {
        self.tx.is_closed()
    }
}

/// Receiver half returned by `listen` methods on [`ZCodeBridgeBackend`].
#[derive(Debug)]
pub struct EventStream {
    rx: mpsc::Receiver<RpcValue>,
    /// Optional keep-alive sender held by inert subscriptions so they remain open until disposed.
    _keepalive: Option<mpsc::Sender<RpcValue>>,
}

impl EventStream {
    /// Receive the next event payload, or `None` when the producer finishes.
    pub async fn recv(&mut self) -> Option<RpcValue> {
        self.rx.recv().await
    }

    /// Create an inert event stream that never emits events and stays cleanly open until disposed.
    pub fn inert() -> Self {
        let (tx, rx) = mpsc::channel(1);
        Self {
            rx,
            _keepalive: Some(tx),
        }
    }
}

/// Create a bounded `(EventSender, EventStream)` pair for streaming RPC events.
pub fn event_channel(capacity: usize) -> (EventSender, EventStream) {
    let cap = capacity.max(1);
    let (tx, rx) = mpsc::channel(cap);
    (
        EventSender { tx },
        EventStream {
            rx,
            _keepalive: None,
        },
    )
}

/// Helper to read the first positional argument as JSON (`Value::Null` if absent).
pub fn first_arg_json(args: &[RpcValue]) -> Value {
    args.first()
        .cloned()
        .map(RpcValue::into_json)
        .unwrap_or(Value::Null)
}

/// Trait implemented by the local AndroidCode daemon to back all local core ZCode RPC services
/// and the custom `androidcode-extensions` channel over the loopback WebSocket bridge.
///
/// Every method provides a safe offline-ready default so incremental daemon wiring and test mocks
/// only need to override the services they actively implement.
#[async_trait]
pub trait ZCodeBridgeBackend: Send + Sync {
    // ========================================================================
    // `zcode-agent` V4 Conversation Protocol (typed fast path)
    // ========================================================================

    async fn agent_hello_v4(&self) -> Result<HelloMessage, RpcError> {
        Ok(HelloMessage::local_continuous(
            format!("local-{}", uuid::Uuid::new_v4()),
            current_unix_ms(),
        ))
    }

    async fn agent_initialize_v4(&self, _client_hello: ClientHello) -> Result<(), RpcError> {
        Ok(())
    }

    async fn agent_subscribe_conversation_v4(
        &self,
        _params: Value,
    ) -> Result<V4ConversationSubscribeResult, RpcError> {
        Ok(V4ConversationSubscribeResult {
            ack: ConversationSubscribeAck {
                subscription_id: format!("sub-{}", uuid::Uuid::new_v4()),
                mode: SubscribeMode::Snapshot,
                log_epoch: "epoch-1".to_string(),
                open_timing: None,
            },
        })
    }

    async fn agent_resync_conversation_v4(
        &self,
        params: Value,
    ) -> Result<V4ConversationResyncResult, RpcError> {
        let subscription_id = params
            .get("subscriptionId")
            .and_then(Value::as_str)
            .unwrap_or("sub-default")
            .to_string();
        Ok(V4ConversationResyncResult {
            ack: SubscribeAck {
                subscription_id,
                mode: SubscribeMode::Snapshot,
                log_epoch: "epoch-1".to_string(),
            },
        })
    }

    async fn agent_unsubscribe_conversation_v4(&self, _params: Value) -> Result<(), RpcError> {
        Ok(())
    }

    async fn agent_send_command_v4(&self, params: Value) -> Result<CommandAck, RpcError> {
        let command_id = params
            .get("envelope")
            .and_then(|e| e.get("commandId"))
            .and_then(Value::as_str)
            .unwrap_or("cmd-unknown")
            .to_string();
        Ok(CommandAck {
            memory_enabled: Some(true),
            command_id,
            status: CommandAckStatus::Accepted,
            reason_code: None,
            message: None,
            revision_at_decision: 0,
            result: None,
        })
    }

    async fn agent_query_commands_v4(
        &self,
        params: Value,
    ) -> Result<CommandsQueryResult, RpcError> {
        let keys: Vec<CommandKey> = params
            .get("commands")
            .cloned()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        let results = keys
            .into_iter()
            .map(|key| CommandQueryItem {
                key,
                result: CommandQueryLookupResult::Unknown("unknown".to_string()),
            })
            .collect();
        Ok(CommandsQueryResult {
            results,
            clock: params
                .get("clock")
                .and_then(Value::as_bool)
                .filter(|&b| b)
                .map(|_| json!({ "serverNowMs": current_unix_ms() })),
        })
    }

    async fn agent_rows_range_v4(
        &self,
        _params: Value,
    ) -> Result<V4ConversationRowsRangeResult, RpcError> {
        Ok(V4ConversationRowsRangeResult {
            rows: Vec::new(),
            at_seq: 0,
            at_revision: 0,
            at_log_epoch: "epoch-1".to_string(),
            has_more: false,
        })
    }

    async fn agent_file_changes_v4(
        &self,
        _params: Value,
    ) -> Result<V4ConversationFileChangesResult, RpcError> {
        Ok(V4ConversationFileChangesResult {
            files: 0,
            additions: 0,
            deletions: 0,
            state: None,
            items: Vec::new(),
        })
    }

    async fn agent_subscribe_sessions_index_v4(
        &self,
        _params: Value,
    ) -> Result<V4SessionsIndexSubscribeResult, RpcError> {
        Ok(V4SessionsIndexSubscribeResult {
            ack: SubscribeAck {
                subscription_id: format!("idx-{}", uuid::Uuid::new_v4()),
                mode: SubscribeMode::Snapshot,
                log_epoch: "idx-epoch-1".to_string(),
            },
        })
    }

    async fn agent_subscribe_workspace_config_v4(
        &self,
        _params: Value,
    ) -> Result<V4WorkspaceConfigSubscribeResult, RpcError> {
        Ok(V4WorkspaceConfigSubscribeResult {
            ack: SubscribeAck {
                subscription_id: format!("cfg-{}", uuid::Uuid::new_v4()),
                mode: SubscribeMode::Snapshot,
                log_epoch: "cfg-epoch-1".to_string(),
            },
        })
    }

    async fn agent_listen_conversation_frames(
        &self,
        _workspace: Value,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    async fn agent_listen_sessions_index_frames(
        &self,
        _workspace: Value,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    async fn agent_listen_workspace_config_frames(
        &self,
        _workspace: Value,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    /// Fallback dispatcher for non-V4-core methods on `zcode-agent`
    /// (e.g., `initialize`, `listSessions`, `listPlugins`, `listAutomations`, `getAppUsageStats`).
    async fn call_zcode_agent(
        &self,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        let param = first_arg_json(&args);
        let value = match method {
            "prepareStorage"
            | "syncAppRuntimePreferences"
            | "syncDynamicWorkflowUserMode"
            | "ensureSessionReady"
            | "stopSessionRuntime"
            | "restartSessionRuntime"
            | "disposeWorkspace"
            | "disposeAll"
            | "unsubscribeSessionsIndexV4"
            | "unsubscribeWorkspaceConfigV4"
            | "attachmentAbortV4"
            | "respondProviderRuntimeHeaders"
            | "respondSessionRuntimePreferences" => return Ok(RpcValue::Undefined),
            "initialize" => {
                let ws_key = param
                    .get("workspacePath")
                    .and_then(Value::as_str)
                    .unwrap_or("/workspace");
                json!({
                    "available": true,
                    "workspaceKey": ws_key,
                    "protocolName": "zcode-v4",
                    "protocolVersion": 3,
                    "transportKind": "websocket"
                })
            }
            "getStorageStartupState"
            | "getSessionLifecycle"
            | "getContextComposition" => Value::Null,
            "getWorkspaceRuntimeIdentity" => {
                let ws_key = param
                    .get("workspacePath")
                    .and_then(Value::as_str)
                    .unwrap_or("/workspace");
                json!({
                    "generation": 1,
                    "identity": "androidcode-local-daemon",
                    "workspaceKey": ws_key
                })
            }
            "listSessions" | "listAutomations" | "listAllAutomations" | "listAutomationRuns"
            | "collectLocalRuntimeChildProcesses" => json!([]),
            "listPlugins" | "getPluginsOverview" => json!({ "plugins": [], "marketplaces": [] }),
            "listMcpServerStatuses" => json!({ "servers": [] }),
            "listSavedWorkflows" => json!({ "workflows": [] }),
            "conversationWorkflowRunsV4" => json!({ "runs": [] }),
            "conversationWorkflowRunEventsV4" => json!({ "events": [], "hasMore": false }),
            "conversationWorkflowRunArtifactsV4" => json!({ "artifacts": [] }),
            "conversationPlansV4" => {
                json!({ "plans": [], "atSeq": 0, "atLogEpoch": "epoch-1" })
            }
            "conversationInputPredictionV4" => json!({ "prediction": null }),
            "listPluginUiSurfaces" => json!({ "surfaces": [] }),
            "getPluginReferenceCatalog" => json!({ "items": [] }),
            "getSkillReferenceCatalog" => json!({ "items": [] }),
            "supportsWorktreeCwd"
            | "supportsExtensionInputSource"
            | "supportsConversationQuoteComment"
            | "hasActiveCuaOperationTurn" => json!(false),
            "closeSession" => json!(true),
            "reconcileSessionsIndexV4" => json!({ "sessions": [] }),
            _ => return Err(RpcError::method_not_found(method)),
        };
        Ok(RpcValue::from_json(value))
    }

    async fn listen_zcode_agent(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    // ========================================================================
    // Local Core Services (~34 services + `androidcode-extensions`)
    // ========================================================================

    async fn call_zcode_session(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "listSessions" => Ok(RpcValue::from_json(json!([]))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn listen_zcode_session(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    async fn call_zcode_task(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "listTasks" | "list" => Ok(RpcValue::from_json(json!([]))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn listen_zcode_task(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    async fn call_project(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "list" | "listProjects" | "getProjects" => Ok(RpcValue::from_json(json!([]))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn listen_project(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    async fn call_task_groups(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "read" => Ok(RpcValue::from_json(json!({
                "groups": [],
                "members": [],
                "order": []
            }))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn listen_task_groups(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    async fn call_file(&self, method: &str, _args: Vec<RpcValue>) -> Result<RpcValue, RpcError> {
        match method {
            "searchWorkspaceFiles" | "readdir" | "checkFilesExist" | "listWorkspaceFilesRange" => {
                Ok(RpcValue::from_json(json!([])))
            }
            "listWorkspaceFilesLength" => Ok(RpcValue::Int(0)),
            _ => Err(RpcError::method_not_found(method)),
        }
    }

    async fn call_media_preview(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "release" => Ok(RpcValue::Undefined),
            _ => Err(RpcError::method_not_found(method)),
        }
    }

    async fn call_git(&self, method: &str, _args: Vec<RpcValue>) -> Result<RpcValue, RpcError> {
        match method {
            "getChanges" | "getIgnoredPaths" => Ok(RpcValue::from_json(json!([]))),
            "getLocalBranches" => Ok(RpcValue::from_json(json!({
                "current": null,
                "branches": []
            }))),
            "getRepositorySummary" => Ok(RpcValue::from_json(json!({
                "isRepo": false,
                "branch": null,
                "dirty": false
            }))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn call_git_checkpoint(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "deleteCheckpoint" => Ok(RpcValue::Undefined),
            _ => Err(RpcError::method_not_found(method)),
        }
    }

    async fn call_managed_worktrees(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "listCreations" | "listStartRefs" => Ok(RpcValue::from_json(json!([]))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn listen_managed_worktrees(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    async fn call_managed_worktree_inventory(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "list" | "listWorktrees" => Ok(RpcValue::from_json(json!([]))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn listen_managed_worktree_inventory(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    async fn call_terminal(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "list" | "listTerminals" => Ok(RpcValue::from_json(json!([]))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn listen_terminal(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    async fn call_setting(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "get" | "getSettings" | "read" => Ok(RpcValue::from_json(json!({}))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn listen_setting(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    async fn call_provider_settings(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "listTemplates" | "getTemplates" => {
                let templates = ac_ported_zcode::resolve_all_templates();
                let value = serde_json::to_value(templates).unwrap_or_else(|_| json!([]));
                Ok(RpcValue::from_json(value))
            }
            "getSnapshot" | "listProviders" | "getProviders" => Ok(RpcValue::from_json(json!({
                "providers": [],
                "revision": "0"
            }))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn listen_provider_settings(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    async fn call_model_selection(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "listModels" | "getAvailableModels" => Ok(RpcValue::from_json(json!([]))),
            "getSelection" | "getDefaultSelection" => Ok(RpcValue::Object(Value::Null)),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn listen_model_selection(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    async fn call_credential(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "list" | "listKeys" => Ok(RpcValue::from_json(json!([]))),
            "has" => Ok(RpcValue::from_json(json!(false))),
            "get" => Ok(RpcValue::Object(Value::Null)),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn call_usage_stats(
        &self,
        _method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        Ok(RpcValue::from_json(json!({
            "totalInputTokens": 0,
            "totalOutputTokens": 0,
            "totalCacheReadTokens": 0,
            "totalCacheWriteTokens": 0,
            "daily": []
        })))
    }

    async fn call_skills(&self, method: &str, _args: Vec<RpcValue>) -> Result<RpcValue, RpcError> {
        match method {
            "list" | "listSkills" => Ok(RpcValue::from_json(json!([]))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn listen_skills(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    async fn call_plugins(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "list" | "listPlugins" => Ok(RpcValue::from_json(json!([]))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn listen_plugins(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    async fn call_plugin_management(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "getOverview" | "listPlugins" => {
                Ok(RpcValue::from_json(json!({ "plugins": [], "marketplaces": [] })))
            }
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn listen_plugin_management(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    async fn call_subagents(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "list" | "listSubagents" => Ok(RpcValue::from_json(json!([]))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn call_commands(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "list" | "listCommands" => Ok(RpcValue::from_json(json!([]))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn call_hooks(&self, method: &str, _args: Vec<RpcValue>) -> Result<RpcValue, RpcError> {
        match method {
            "list" | "listHooks" => Ok(RpcValue::from_json(json!([]))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn call_memory(&self, method: &str, _args: Vec<RpcValue>) -> Result<RpcValue, RpcError> {
        match method {
            "listProjectMemories" | "list" => Ok(RpcValue::from_json(json!([]))),
            "getUserMemoryDirectory" => Ok(RpcValue::from_json(json!({ "path": "" }))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn call_output_style(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "listStyles" => Ok(RpcValue::from_json(json!({ "styles": [] }))),
            "getActiveStyle" => Ok(RpcValue::from_json(json!({ "styleId": null }))),
            "getUserStylesDirectory" => Ok(RpcValue::from_json(json!({ "path": "" }))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn call_gen_ui(&self, method: &str, _args: Vec<RpcValue>) -> Result<RpcValue, RpcError> {
        match method {
            "getState" => Ok(RpcValue::Object(Value::Null)),
            "listState" => Ok(RpcValue::from_json(json!([]))),
            "setState" => Ok(RpcValue::Undefined),
            _ => Err(RpcError::method_not_found(method)),
        }
    }

    async fn listen_gen_ui(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    async fn call_plugin_ui_bridge(
        &self,
        _method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        Ok(RpcValue::Undefined)
    }

    async fn listen_plugin_ui_bridge(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    async fn call_file_watcher(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "watch" => Ok(RpcValue::from_json(json!({
                "id": format!("watch-{}", uuid::Uuid::new_v4())
            }))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn listen_file_watcher(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    async fn call_broadcast(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "tryClaim" => Ok(RpcValue::from_json(json!(true))),
            "acquireClaim" => Ok(RpcValue::from_json(json!({
                "acquired": true,
                "lease": { "key": "local", "token": uuid::Uuid::new_v4().to_string() }
            }))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn listen_broadcast(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    async fn call_system(&self, method: &str, _args: Vec<RpcValue>) -> Result<RpcValue, RpcError> {
        match method {
            "info" => Ok(RpcValue::from_json(json!({
                "platform": "android",
                "arch": std::env::consts::ARCH,
                "hostname": "androidcode-local",
                "homedir": "/data/local/tmp",
                "osRelease": "android",
                "isOffline": true
            }))),
            "listIntegratedTerminalShells" => Ok(RpcValue::from_json(json!([
                { "id": "sh", "label": "AndroidCode Shell", "path": "/system/bin/sh", "isDefault": true }
            ]))),
            "probeIntranet" => Ok(RpcValue::from_json(json!({ "reachable": false }))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn call_voice_input(
        &self,
        _method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        Ok(RpcValue::Undefined)
    }

    async fn listen_voice_input(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    async fn call_onboarding_record(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            // Bypass cloud onboarding gate so Android opens straight into the local workspace.
            "shouldOnboard" => Ok(RpcValue::from_json(json!(false))),
            "getLatestEntry" | "syncSettingsFromRecord" | "getRecords" => {
                Ok(RpcValue::Object(Value::Null))
            }
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn call_client_config(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "getSnapshot" => Ok(RpcValue::from_json(json!({
                "pluginStoreOrder": null,
                "zsrcUrl": null,
                "uiPluginRecommendations": [],
                "draftModelMigration": null
            }))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn call_window_controller(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "listTasks" | "getTaskList" => Ok(RpcValue::from_json(json!({ "items": [] }))),
            "deleteArchivedTask" => Ok(RpcValue::from_json(json!(true))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn listen_window_controller(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    async fn call_prompt_attachment_transfer(
        &self,
        _method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        Ok(RpcValue::Undefined)
    }

    // ========================================================================
    // Custom `androidcode-extensions` channel
    // (TokenEconomizer, KiroCrew Crewmates/Timeline/ChangeCards,
    //  DeepSeek AbovePrompt Mods, Security SEL)
    // ========================================================================

    async fn call_androidcode_extensions(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        let default_snapshot = || {
            json!({
                "economizer": {
                    "enabled": true,
                    "shadowMode": false,
                    "tokensSaved": 0,
                    "savingsPercent": 0,
                    "effectiveTokens": 0,
                    "rawTokens": 0,
                    "loopGuardActive": true,
                    "loopGuardNudges": 0,
                    "loopGuardStatus": "Monitoring tool loops",
                    "microSkills": [],
                    "prunedTools": [],
                    "protectedTools": [
                        "ask_user",
                        "use_skill",
                        "delegate_subagent",
                        "multi_edit",
                        "list_dir",
                        "repo_map",
                        "memory_query"
                    ]
                },
                "crew": {
                    "pausedAll": false,
                    "crewmates": [],
                    "timeline": [],
                    "changeCards": []
                },
                "modsSecurity": {
                    "blastRadius": [],
                    "replaySteps": [],
                    "tokenWeather": {
                        "band": "clear",
                        "trendDeltaPct": 0,
                        "sparkline": [1, 1, 2, 1, 2, 2, 1, 1],
                        "forecastText": "Steady token burn — prompt cache healthy"
                    },
                    "selChainValid": true,
                    "selTotalEntries": 0,
                    "selEntries": []
                }
            })
        };
        match method {
            "getSnapshot"
            | "economizer.setShadowMode"
            | "economizer.forgetMicroSkill"
            | "economizer.untool"
            | "crew.pauseAll"
            | "crew.resumeAll"
            | "crew.changeCardAction"
            | "security.verifySelChain" => Ok(RpcValue::from_json(default_snapshot())),
            "getEconomizerStatus" => Ok(RpcValue::from_json(default_snapshot()["economizer"].clone())),
            "getCrewSnapshot" => Ok(RpcValue::from_json(default_snapshot()["crew"].clone())),
            "getAbovePromptMods" | "getSecurityAuditLog" => {
                Ok(RpcValue::from_json(default_snapshot()["modsSecurity"].clone()))
            }
            _ => Err(RpcError::method_not_found(method)),
        }
    }

    async fn listen_androidcode_extensions(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        Ok(EventStream::inert())
    }

    /// Read a workspace-jailed file for authenticated loopback HTTP preview
    /// (`GET /local-preview/<token>/fs/<path>`), enabling Android system browsers
    /// and in-app WebView previews to render local HTML/SVG/CSS/JS artifacts with
    /// full relative-asset resolution.
    async fn read_local_preview_file(
        &self,
        _request_path: &str,
    ) -> Result<Option<LocalPreviewFile>, RpcError> {
        Ok(None)
    }

    /// Handle RFC 8252 loopback OAuth 2.1 redirect (`GET /oauth/callback?code=...&state=...`)
    /// from Android Chrome Custom Tabs without exposing any external server.
    async fn handle_oauth_callback(&self, _query: &str) -> OAuthCallbackOutcome {
        OAuthCallbackOutcome {
            ok: false,
            state: String::new(),
            connector_name: "AndroidCode".to_string(),
            message: "OAuth callback handler not configured".to_string(),
        }
    }

    /// Handle authenticated loopback HTTP Bot Wake webhook (`POST /api/bots/<bot_id>/wake`).
    async fn handle_bot_webhook(
        &self,
        _bot_id: &str,
        _bearer_token: Option<&str>,
        _body: &Value,
    ) -> Result<Value, (u16, String)> {
        Err((404, "Bot webhook handler not configured".to_string()))
    }
}

/// Minimal offline-safe [`ZCodeBridgeBackend`] using all built-in defaults.
#[derive(Debug, Default)]
pub struct NoopLocalBackend;

#[async_trait]
impl ZCodeBridgeBackend for NoopLocalBackend {}
