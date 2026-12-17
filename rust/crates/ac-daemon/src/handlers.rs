//! Exhaustive RPC handlers for all 39 `ClientEnvelope` payloads from `proto/androidcode.proto`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ac_agent::{
    scan_skills_with_extra_dirs, GoalConfig, InboxMode, PluginRegistry, PreviewScreenshotRequester,
    PreviewScreenshotResult, RouterLlmClient, SessionActor, SessionActorDeps, SessionConfig,
    SessionHandle, SessionRuntimeOverrides, SlashCommandRegistry, UserCommandHook,
};
use ac_backend::{
    build_kiri_argv, detect_kiri_binary, BackendKind as CoreBackendKind, LineRange, PackInstaller,
    PackManifest,
};
use ac_mcp::{McpServerSpec, McpTransportKind};
use ac_ported_zcode::{resolve_all_templates, ZCodeApiType};
use ac_protocol::v1::{
    client_envelope, server_envelope, AckResponse, ApiFormat, ApprovalDecision, AuthMode,
    BackendKind, CheckpointDiffRequest, CheckpointDiffResponse, CheckpointRollbackRequest,
    CheckpointRollbackResponse, ClientEnvelope, ErrorResponse, FileDiffStat, FileEntry,
    FileReadRequest, FileReadResponse, FileTreeRequest, FileTreeResponse, FileWriteRequest,
    FileWriteResponse, GitCommitRequest, GitCommitResponse, GitDiffRequest, GitDiffResponse,
    GitFileChange, GitStatusRequest, GitStatusResponse, GoalStartRequest, HelloAck, HelloRequest,
    McpServerConfig, McpServerListRequest, McpServerListResponse, McpServerUpsertRequest,
    MemoryEntry, MemoryQueryRequest, MemoryQueryResponse, MemoryUpsertRequest, ModelConfig,
    PackInstallProgress, PackInstallRequest, PackStatusListResponse, PreviewConsoleEvent,
    PreviewScreenshotReply, PreviewScreenshotRequest, PromptEditRequest, PromptSubmitRequest,
    ProviderCatalogResponse, ProviderPreset, ProviderProfile, ProviderProfileDeleteRequest,
    ProviderProfileListResponse, ProviderProfileTestRequest, ProviderProfileTestResponse,
    ProviderProfileUpsertRequest, PtyAttachRequest, PtyAttachedAck, PtyCloseRequest,
    PtyCreateRequest, PtyInfo, PtyResizeRequest, PtySignalRequest, RuntimePackStatus,
    ServerEnvelope, SessionCompactRequest, SessionCreateRequest, SessionInfo, SessionListRequest,
    SessionListResponse, SessionState, SkillInfo, SkillListRequest, SkillListResponse,
    SlashCommandInfo, SlashCommandListRequest, SlashCommandListResponse, TurnCancelRequest,
    WorkspaceCreateRequest, WorkspaceInfo, WorkspaceListResponse,
};
use ac_protocol::{validate_handshake, PROTOCOL_VERSION};
use ac_providers::AuthStrategy;
use ac_sandbox::{ApprovalPolicy, WorkspaceJail};
use ac_storage::{
    McpServerRecord, ProviderProfileRecord, RuntimePackRecord, SessionRecord, Storage,
    WorkspaceRecord,
};
use ac_tools::{
    git_commit, git_diff, git_status, list_workspace_tree, FileDiffStat as ToolFileDiffStat,
    PreviewConsoleEntry,
};
use chrono::Utc;
use sha2::{Digest, Sha256};

use crate::CoreDaemon;

pub fn error_envelope(
    request_id: u64,
    code: &str,
    message: impl Into<String>,
    retryable: bool,
) -> ServerEnvelope {
    let safe_message = ac_sandbox::redact_secrets(&message.into());
    ServerEnvelope {
        request_id,
        payload: Some(server_envelope::Payload::Error(ErrorResponse {
            code: code.to_string(),
            message: safe_message,
            retryable,
        })),
    }
}

pub fn ack_envelope(request_id: u64, ok: bool, detail: impl Into<String>) -> ServerEnvelope {
    ServerEnvelope {
        request_id,
        payload: Some(server_envelope::Payload::Ack(AckResponse {
            ok,
            detail: detail.into(),
        })),
    }
}

fn backend_kind_to_proto(s: &str) -> i32 {
    match s {
        "local_pack" => BackendKind::LocalPack as i32,
        "external_termux" => BackendKind::ExternalTermux as i32,
        "avf_linux" | "local_kiri" => BackendKind::AvfLinux as i32,
        "remote_ssh" => BackendKind::RemoteSsh as i32,
        _ => BackendKind::LocalPack as i32,
    }
}

fn backend_kind_from_proto(v: i32) -> &'static str {
    match BackendKind::try_from(v).unwrap_or(BackendKind::LocalPack) {
        BackendKind::LocalPack | BackendKind::Unspecified => CoreBackendKind::LocalPack.as_str(),
        BackendKind::ExternalTermux => CoreBackendKind::ExternalTermux.as_str(),
        BackendKind::AvfLinux => CoreBackendKind::AvfLinux.as_str(),
        BackendKind::RemoteSsh => CoreBackendKind::RemoteSsh.as_str(),
    }
}

fn api_format_from_zcode(t: ZCodeApiType) -> i32 {
    match t {
        ZCodeApiType::AnthropicMessages => ApiFormat::AnthropicMessages as i32,
        ZCodeApiType::OpenAiChatCompletions => ApiFormat::OpenaiChat as i32,
        ZCodeApiType::OpenAiResponses => ApiFormat::OpenaiResponses as i32,
        ZCodeApiType::GoogleGenerativeAi | ZCodeApiType::GoogleInteractions => {
            ApiFormat::GeminiGenerate as i32
        }
    }
}

fn api_format_str_to_proto(s: &str) -> i32 {
    match s {
        "anthropic_messages" => ApiFormat::AnthropicMessages as i32,
        "openai_chat" => ApiFormat::OpenaiChat as i32,
        "openai_responses" => ApiFormat::OpenaiResponses as i32,
        "gemini_generate" => ApiFormat::GeminiGenerate as i32,
        _ => ApiFormat::OpenaiChat as i32,
    }
}

fn api_format_proto_to_str(v: i32) -> &'static str {
    match ApiFormat::try_from(v).unwrap_or(ApiFormat::OpenaiChat) {
        ApiFormat::AnthropicMessages => "anthropic_messages",
        ApiFormat::OpenaiChat | ApiFormat::Unspecified => "openai_chat",
        ApiFormat::OpenaiResponses => "openai_responses",
        ApiFormat::GeminiGenerate => "gemini_generate",
    }
}

pub(crate) fn api_format_str_to_zcode(s: &str) -> ZCodeApiType {
    match s {
        "anthropic_messages" => ZCodeApiType::AnthropicMessages,
        "openai_responses" => ZCodeApiType::OpenAiResponses,
        "gemini_generate" => ZCodeApiType::GoogleGenerativeAi,
        _ => ZCodeApiType::OpenAiChatCompletions,
    }
}

fn auth_mode_str_to_proto(s: &str) -> i32 {
    match s {
        "api_key" => AuthMode::ApiKey as i32,
        "oauth_pkce" => AuthMode::OauthPkce as i32,
        "custom_header" => AuthMode::CustomHeader as i32,
        _ => AuthMode::ApiKey as i32,
    }
}

fn auth_mode_proto_to_str(v: i32) -> &'static str {
    match AuthMode::try_from(v).unwrap_or(AuthMode::ApiKey) {
        AuthMode::ApiKey | AuthMode::Unspecified => "api_key",
        AuthMode::OauthPkce => "oauth_pkce",
        AuthMode::CustomHeader => "custom_header",
    }
}

pub(crate) fn build_auth_strategy(auth_mode: &str, credential_ref: &str) -> AuthStrategy {
    match auth_mode {
        "oauth_pkce" => AuthStrategy::OAuthPkce {
            credential_ref: credential_ref.to_string(),
            refresh_ref: None,
        },
        "custom_header" => AuthStrategy::CustomHeader {
            header_name: "Authorization".into(),
            credential_ref: credential_ref.to_string(),
        },
        _ => AuthStrategy::ApiKey {
            credential_ref: credential_ref.to_string(),
        },
    }
}

pub(crate) fn infer_provider_kind(preset_id: &str, api_format: &str) -> &'static str {
    let p = preset_id.to_ascii_lowercase();
    if p.contains("zcode") || p.contains("zai") || p.contains("bigmodel") {
        "zcode"
    } else if p.contains("graphrag") {
        "graphrag"
    } else if p.contains("anthropic") || api_format == "anthropic_messages" {
        "anthropic"
    } else if p.contains("google") || p.contains("gemini") || api_format == "gemini_generate" {
        "gemini"
    } else if p == "openai" {
        "openai"
    } else {
        "custom_openai"
    }
}

fn session_state_to_proto(s: &str) -> i32 {
    match s {
        "idle" => SessionState::Idle as i32,
        "streaming" => SessionState::Streaming as i32,
        "waiting_approval" => SessionState::WaitingApproval as i32,
        "executing_tool" => SessionState::ExecutingTool as i32,
        "interrupted" => SessionState::Interrupted as i32,
        "cancelled" => SessionState::Cancelled as i32,
        "error" => SessionState::Error as i32,
        _ => SessionState::Idle as i32,
    }
}

pub fn workspace_record_to_proto(r: WorkspaceRecord) -> WorkspaceInfo {
    WorkspaceInfo {
        id: r.id,
        name: r.name,
        root_path: r.root_path,
        backend_kind: backend_kind_to_proto(&r.backend_kind),
        created_at_ms: r.created_at_ms,
        last_opened_at_ms: r.last_opened_at_ms,
    }
}

pub fn session_record_to_proto(r: SessionRecord) -> SessionInfo {
    SessionInfo {
        id: r.id,
        workspace_id: r.workspace_id,
        provider_profile_id: r.provider_profile_id,
        model_id: r.model_id,
        title: r.title,
        state: session_state_to_proto(&r.state),
        last_seq_id: r.last_seq_id,
        input_tokens_total: r.input_tokens_total,
        output_tokens_total: r.output_tokens_total,
        cached_tokens_total: r.cached_tokens_total,
        saved_tokens_total: r.saved_tokens_total,
        context_window_limit: r.context_window_limit,
        session_auto_approve_shell: r.session_auto_approve_shell,
        updated_at_ms: r.updated_at_ms,
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct StoredModelJson {
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) display_name: String,
    #[serde(default = "default_ctx")]
    pub(crate) context_window: u64,
    #[serde(default = "default_max_out")]
    pub(crate) max_output_tokens: u64,
    #[serde(default)]
    pub(crate) supports_vision: bool,
    #[serde(default = "default_true")]
    pub(crate) supports_tools: bool,
    #[serde(default)]
    pub(crate) supports_reasoning: bool,
    #[serde(default = "default_true")]
    pub(crate) supports_prompt_cache: bool,
    #[serde(default = "default_true")]
    pub(crate) enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) use_recommended_config: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) personal_config: Option<serde_json::Value>,
}

fn default_ctx() -> u64 {
    200_000
}

/// Context window of `model_id` from a profile's stored model list (`models_json`), falling back to
/// the 200K default for an unknown model. Compaction keys off this, so it must follow the real model.
pub fn model_context_window(models_json: &str, model_id: &str) -> u64 {
    serde_json::from_str::<Vec<StoredModelJson>>(models_json)
        .unwrap_or_default()
        .into_iter()
        .find(|m| m.id == model_id.trim())
        .map(|m| m.context_window)
        .filter(|&ctx| ctx > 0)
        .unwrap_or_else(default_ctx)
}
fn default_max_out() -> u64 {
    16_384
}
fn default_true() -> bool {
    true
}

pub(crate) fn slugify(name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        format!("workspace-{}", &Storage::new_id()[..8])
    } else {
        trimmed
    }
}

struct DaemonScreenshotBridge {
    broadcast_tx: tokio::sync::broadcast::Sender<ServerEnvelope>,
    waiters: Arc<
        std::sync::Mutex<
            std::collections::HashMap<String, tokio::sync::oneshot::Sender<PreviewScreenshotReply>>,
        >,
    >,
}

#[async_trait::async_trait]
impl PreviewScreenshotRequester for DaemonScreenshotBridge {
    async fn request_screenshot(
        &self,
        workspace_id: &str,
        max_width_px: u32,
    ) -> Result<PreviewScreenshotResult, String> {
        let req_id = Storage::new_id();
        let (tx, rx) = tokio::sync::oneshot::channel();
        if let Ok(mut guard) = self.waiters.lock() {
            guard.insert(req_id.clone(), tx);
        }
        let _ = self.broadcast_tx.send(ServerEnvelope {
            request_id: 0,
            payload: Some(server_envelope::Payload::PreviewScreenshotRequest(
                PreviewScreenshotRequest {
                    request_id: req_id.clone(),
                    workspace_id: workspace_id.to_string(),
                    max_width_px,
                },
            )),
        });

        let reply = tokio::time::timeout(std::time::Duration::from_secs(10), rx)
            .await
            .map_err(|_| {
                if let Ok(mut guard) = self.waiters.lock() {
                    guard.remove(&req_id);
                }
                "Timed out waiting for WebView preview screenshot from :ui".to_string()
            })?
            .map_err(|_| "Preview screenshot channel closed before reply".to_string())?;

        if !reply.error_message.trim().is_empty() {
            return Err(reply.error_message);
        }
        Ok(PreviewScreenshotResult {
            jpeg_bytes: reply.jpeg_bytes,
            width: reply.width,
            height: reply.height,
        })
    }
}

/// Resolves the effective `(prompt_text, agent_mode, InboxMode)` for a prompt submission.
///
/// Supports `InboxMode::Steer` when either:
/// - `agent_mode` is `"steer"`, `"<mode>:steer"`, or `"<mode>+steer"`, OR
/// - `text` begins with a steer prefix (`"/steer "` or `"[steer]"`).
pub fn parse_prompt_delivery_and_mode(
    text: String,
    agent_mode: String,
) -> (String, String, InboxMode) {
    let mode_trimmed = agent_mode.trim();
    let mode_lower = mode_trimmed.to_ascii_lowercase();

    if mode_lower == "cancel" {
        return (text, "build".to_string(), InboxMode::Cancel);
    }

    if mode_lower == "steer" {
        return (text, "build".to_string(), InboxMode::Steer);
    }

    if let Some(base) = mode_lower
        .strip_suffix(":steer")
        .or_else(|| mode_lower.strip_suffix("+steer"))
        .or_else(|| mode_lower.strip_suffix("/steer"))
    {
        let resolved_mode = if base.trim().is_empty() {
            "build".to_string()
        } else {
            base.trim().to_string()
        };
        return (text, resolved_mode, InboxMode::Steer);
    }

    let resolved_mode = if mode_trimmed.is_empty() {
        "build".to_string()
    } else {
        mode_trimmed.to_string()
    };

    let text_trimmed = text.trim_start();
    let lower_prefix = text_trimmed.to_ascii_lowercase();
    if lower_prefix.starts_with("/steer ") || lower_prefix.starts_with("/steer\t") {
        let stripped = text_trimmed[6..].trim_start().to_string();
        if !stripped.is_empty() {
            return (stripped, resolved_mode, InboxMode::Steer);
        }
    } else if lower_prefix.starts_with("[steer]") {
        let stripped = text_trimmed[7..].trim_start().to_string();
        if !stripped.is_empty() {
            return (stripped, resolved_mode, InboxMode::Steer);
        }
    }

    (text, resolved_mode, InboxMode::Queue)
}

/// Parses stored `mcp_servers.env_json`, supporting both structured
/// `{ "env": { ... }, "headers": { ... } }` and legacy flat `{ "KEY": "VAL" }` formats.
pub fn parse_mcp_env_and_headers(
    env_json: &str,
) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(env_json) else {
        return (BTreeMap::new(), BTreeMap::new());
    };
    let Some(obj) = val.as_object() else {
        return (BTreeMap::new(), BTreeMap::new());
    };

    let has_structured_env = obj.get("env").is_some_and(serde_json::Value::is_object);
    let has_structured_headers = obj.get("headers").is_some_and(serde_json::Value::is_object);
    if has_structured_env || has_structured_headers {
        let env = obj
            .get("env")
            .and_then(serde_json::Value::as_object)
            .map(|m| {
                m.iter()
                    .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                    .collect()
            })
            .unwrap_or_default();
        let headers = obj
            .get("headers")
            .and_then(serde_json::Value::as_object)
            .map(|m| {
                m.iter()
                    .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                    .collect()
            })
            .unwrap_or_default();
        return (env, headers);
    }

    let flat_env: BTreeMap<String, String> = obj
        .iter()
        .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
        .collect();
    (flat_env, BTreeMap::new())
}

/// Serializes MCP `env` and `headers` into `mcp_servers.env_json`.
pub fn serialize_mcp_env_and_headers(
    env: &BTreeMap<String, String>,
    headers: &BTreeMap<String, String>,
) -> String {
    if env.is_empty() && headers.is_empty() {
        return "{}".to_string();
    }
    serde_json::to_string(&serde_json::json!({
        "env": env,
        "headers": headers,
    }))
    .unwrap_or_else(|_| "{}".to_string())
}

impl CoreDaemon {
    pub(crate) fn forbidden_roots(&self) -> Vec<PathBuf> {
        vec![self.paths.files_dir.join("db"), self.paths.run_dir()]
    }

    pub(crate) fn resolve_workspace_root(&self, workspace_id: &str) -> Result<PathBuf, String> {
        let ws = self
            .storage
            .get_workspace(workspace_id)
            .map_err(|e| format!("storage error: {e}"))?
            .ok_or_else(|| format!("workspace '{workspace_id}' not found"))?;
        Ok(PathBuf::from(ws.root_path))
    }

    pub async fn ensure_session_handle(&self, session_id: &str) -> Result<SessionHandle, String> {
        if let Some(existing) = self.sessions.read().await.get(session_id).cloned() {
            return Ok(existing);
        }

        let rec = self
            .storage
            .get_session(session_id)
            .map_err(|e| format!("get session: {e}"))?
            .ok_or_else(|| format!("session '{session_id}' not found"))?;

        let (ws_rec, routed_backend) = self.resolve_workspace_backend(&rec.workspace_id)?;
        let ws_root = PathBuf::from(&ws_rec.root_path);
        let profiles = self
            .storage
            .list_provider_profiles()
            .map_err(|e| format!("list profiles: {e}"))?;
        let profile = profiles
            .iter()
            .find(|p| !rec.provider_profile_id.is_empty() && p.id == rec.provider_profile_id)
            .or_else(|| profiles.iter().find(|p| p.is_default && p.enabled))
            .or_else(|| profiles.iter().find(|p| p.enabled))
            .cloned()
            .ok_or_else(|| {
                if rec.provider_profile_id.is_empty() {
                    "No active LLM provider configured. Open Settings -> Providers to add one."
                        .to_string()
                } else {
                    format!("provider profile '{}' not found", rec.provider_profile_id)
                }
            })?;

        let mut extra_headers: BTreeMap<String, String> =
            serde_json::from_str(&profile.extra_headers_json).unwrap_or_default();
        let header_reasoning = extra_headers
            .remove("x-androidcode-reasoning-effort")
            .filter(|v| !v.trim().is_empty() && !v.trim().eq_ignore_ascii_case("default"));
        let session_reasoning = self
            .zcode_state
            .load_session_config(session_id)
            .and_then(|c| c.thought)
            .map(|t| t.trim().to_string())
            .filter(|t| {
                !t.is_empty()
                    && !t.eq_ignore_ascii_case("default")
                    && !t.eq_ignore_ascii_case("off")
                    && !t.eq_ignore_ascii_case("none")
            });
        let reasoning_effort = session_reasoning.or(header_reasoning);

        let auth = build_auth_strategy(&profile.auth_mode, &profile.credential_ref);

        let resolved_model = if rec.model_id.trim().is_empty() {
            profile.default_model.clone()
        } else {
            rec.model_id.clone()
        };

        let context_window =
            model_context_window(&profile.models_json, &resolved_model).max(16_384);

        self.sync_persisted_mcp_servers(Some(&rec.workspace_id))
            .await;
        let (extra_skill_dirs, disabled_skills) = self.effective_skill_overrides(&ws_root);

        let cfg = SessionConfig {
            session_id: rec.id.clone(),
            workspace_id: rec.workspace_id.clone(),
            workspace_root: ws_root,
            forbidden_roots: self.forbidden_roots(),
            preset_id: Some(profile.preset_id.clone()),
            api_type: api_format_str_to_zcode(&profile.api_format),
            base_url: profile.base_url.clone(),
            model: resolved_model,
            auth,
            context_window,
            max_output_tokens: Some(16_384),
            reasoning_effort,
            prompt_cache_enabled: true,
            extra_headers,
            max_tool_steps: ac_agent::DEFAULT_MAX_TOOL_STEPS,
            base_system_prompt: self.compose_personalized_system_prompt(),
            extra_skill_dirs,
            disabled_skills,
        };

        let screenshot_bridge: Arc<dyn PreviewScreenshotRequester> =
            Arc::new(DaemonScreenshotBridge {
                broadcast_tx: self.broadcast_tx.clone(),
                waiters: Arc::clone(&self.screenshot_waiters),
            });

        let runtime_overrides = self.effective_runtime_overrides();
        let connectors_ref = Arc::clone(&self.connectors);
        let connector_bridges = ac_agent::ConnectorRuntimeBridges {
            device_bridge: Some(self.connectors.device_bridge()),
            token_resolver: Some(Arc::new(move |cid: &str| {
                connectors_ref.resolve_cached_access_token(cid)
            })),
        };
        let (handle, _recovery) = SessionActor::spawn_with_connectors(
            cfg,
            SessionActorDeps {
                storage: self.storage.clone(),
                backend: routed_backend,
                checkpoint_store: self.checkpoint_store.clone(),
                preview_store: self.preview_store.clone(),
                memory_store: self.memory_store.clone(),
                mcp_manager: Some(self.mcp_manager.clone()),
                sel: Some(self.sel.clone()),
                llm: Arc::new(RouterLlmClient::new(self.router.clone())),
                approval_broker: self.approval_broker.clone(),
                policy: ApprovalPolicy {
                    session_auto_approve_shell: rec.session_auto_approve_shell,
                    read_only_mode: false,
                },
            },
            Some(screenshot_bridge),
            runtime_overrides,
            connector_bridges,
        )?;

        // Double-check under write lock so concurrent callers never leak duplicate SessionActors
        // or spawn duplicate event forwarders; drop lock before any async shutdown.
        let existing_winner = {
            let mut guard = self.sessions.write().await;
            if let Some(existing) = guard.get(session_id).cloned() {
                Some(existing)
            } else {
                guard.insert(session_id.to_string(), handle.clone());
                None
            }
        };

        if let Some(existing) = existing_winner {
            handle.shutdown().await;
            return Ok(existing);
        }

        // Pipe this SessionActor's live SessionEvents and AgentEvents into daemon-wide persistent
        // buses so subscribed clients (both Protobuf IPC and ZCode V4 WS bridge) never lose their
        // stream when actors are evicted/respawned on provider configuration changes.
        let mut actor_rx = handle.subscribe();
        let daemon_events_tx = self.session_events_tx.clone();
        tokio::spawn(async move {
            loop {
                match actor_rx.recv().await {
                    Ok(ev) => {
                        let _ = daemon_events_tx.send(ev);
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        });

        let mut agent_rx = handle.subscribe_agent_events();
        let daemon_agent_tx = self.agent_events_tx.clone();
        let actor_session_id = session_id.to_string();
        tokio::spawn(async move {
            loop {
                match agent_rx.recv().await {
                    Ok(ev) => {
                        let _ = daemon_agent_tx.send((actor_session_id.clone(), ev));
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        });

        Ok(handle)
    }

    pub async fn handle_hello(&self, request_id: u64, req: HelloRequest) -> (ServerEnvelope, bool) {
        if let Err(e) = validate_handshake(req.protocol_version) {
            return (
                error_envelope(request_id, "INCOMPATIBLE_PROTOCOL", e.to_string(), false),
                false,
            );
        }

        let mut active_sessions = Vec::new();
        if let Ok(workspaces) = self.storage.list_workspaces() {
            for ws in workspaces {
                if let Ok(list) = self.storage.list_sessions(&ws.id) {
                    active_sessions.extend(list.into_iter().map(session_record_to_proto));
                }
            }
        }

        (
            ServerEnvelope {
                request_id,
                payload: Some(server_envelope::Payload::HelloAck(HelloAck {
                    protocol_version: PROTOCOL_VERSION,
                    core_pid: std::process::id(),
                    core_version: env!("CARGO_PKG_VERSION").to_string(),
                    active_sessions,
                })),
            },
            true,
        )
    }

    /// Dispatches a `ClientEnvelope` across ALL 39 Protobuf payloads exhaustively.
    /// (`Subscribe` and Unix `SCM_RIGHTS` `PtyAttach` also have connection-level hooks in `server.rs`.)
    pub async fn dispatch_envelope(&self, env: ClientEnvelope) -> ServerEnvelope {
        let req_id = env.request_id;
        let Some(payload) = env.payload else {
            return error_envelope(
                req_id,
                "EMPTY_PAYLOAD",
                "ClientEnvelope payload missing",
                false,
            );
        };

        match payload {
            client_envelope::Payload::Hello(req) => self.handle_hello(req_id, req).await.0,
            client_envelope::Payload::Subscribe(req) => {
                // Connection-level streaming handled in server.rs; direct dispatch confirms session exists
                match self.storage.get_session(&req.session_id) {
                    Ok(Some(_)) => {
                        ack_envelope(req_id, true, format!("subscribed:{}", req.session_id))
                    }
                    Ok(None) => error_envelope(req_id, "NOT_FOUND", "session not found", false),
                    Err(e) => error_envelope(req_id, "STORAGE_ERROR", e.to_string(), false),
                }
            }
            client_envelope::Payload::WorkspaceCreate(req) => {
                self.handle_workspace_create(req_id, req)
            }
            client_envelope::Payload::WorkspaceList(_) => self.handle_workspace_list(req_id),
            client_envelope::Payload::SessionCreate(req) => {
                self.handle_session_create(req_id, req).await
            }
            client_envelope::Payload::SessionList(req) => self.handle_session_list(req_id, req),
            client_envelope::Payload::PromptSubmit(req) => {
                self.handle_prompt_submit(req_id, req).await
            }
            client_envelope::Payload::TurnCancel(req) => self.handle_turn_cancel(req_id, req).await,
            client_envelope::Payload::ApprovalRespond(req) => {
                let decision =
                    ApprovalDecision::try_from(req.decision).unwrap_or(ApprovalDecision::Deny);
                let ok = self.approval_broker.resolve(&req.request_id, decision);
                ack_envelope(
                    req_id,
                    ok,
                    if ok {
                        "approval resolved"
                    } else {
                        "approval request not pending"
                    },
                )
            }
            client_envelope::Payload::QuestionAnswer(req) => {
                let answers =
                    (!req.dismissed).then(|| req.answers.into_iter().map(|a| a.selected).collect());
                let ok = self
                    .approval_broker
                    .answer_question(&req.request_id, answers);
                ack_envelope(
                    req_id,
                    ok,
                    if ok {
                        "question answered"
                    } else {
                        "question not pending"
                    },
                )
            }
            client_envelope::Payload::PromptEdit(req) => self.handle_prompt_edit(req_id, req).await,
            client_envelope::Payload::CheckpointDiff(req) => {
                self.handle_checkpoint_diff(req_id, req)
            }
            client_envelope::Payload::CheckpointRollback(req) => {
                self.handle_checkpoint_rollback(req_id, req)
            }
            client_envelope::Payload::PtyCreate(req) => self.handle_pty_create(req_id, req),
            client_envelope::Payload::PtyAttach(req) => self.handle_pty_attach_basic(req_id, req),
            client_envelope::Payload::PtyResize(req) => self.handle_pty_resize(req_id, req),
            client_envelope::Payload::PtySignal(req) => self.handle_pty_signal(req_id, req),
            client_envelope::Payload::PtyClose(req) => self.handle_pty_close(req_id, req),
            client_envelope::Payload::PackStatusList(_) => self.handle_pack_status_list(req_id),
            client_envelope::Payload::PackInstall(req) => {
                self.handle_pack_install(req_id, req).await
            }
            client_envelope::Payload::ProviderCatalog(_) => self.handle_provider_catalog(req_id),
            client_envelope::Payload::ProviderProfileUpsert(req) => {
                self.handle_provider_profile_upsert(req_id, req).await
            }
            client_envelope::Payload::ProviderProfileList(_) => {
                self.handle_provider_profile_list(req_id)
            }
            client_envelope::Payload::ProviderProfileDelete(req) => {
                self.handle_provider_profile_delete(req_id, req).await
            }
            client_envelope::Payload::ProviderProfileTest(req) => {
                self.handle_provider_profile_test(req_id, req).await
            }
            client_envelope::Payload::GitStatus(req) => self.handle_git_status(req_id, req).await,
            client_envelope::Payload::GitDiff(req) => self.handle_git_diff(req_id, req).await,
            client_envelope::Payload::GitCommit(req) => self.handle_git_commit(req_id, req).await,
            client_envelope::Payload::FileTree(req) => self.handle_file_tree(req_id, req).await,
            client_envelope::Payload::FileRead(req) => self.handle_file_read(req_id, req).await,
            client_envelope::Payload::FileWrite(req) => self.handle_file_write(req_id, req).await,
            client_envelope::Payload::PreviewConsoleEvent(req) => {
                self.handle_preview_console(req_id, req)
            }
            client_envelope::Payload::PreviewScreenshotReply(req) => {
                self.handle_preview_screenshot_reply(req_id, req)
            }
            client_envelope::Payload::SlashCommandList(req) => {
                self.handle_slash_command_list(req_id, req)
            }
            client_envelope::Payload::SkillList(req) => self.handle_skill_list(req_id, req),
            client_envelope::Payload::MemoryQuery(req) => self.handle_memory_query(req_id, req),
            client_envelope::Payload::MemoryUpsert(req) => self.handle_memory_upsert(req_id, req),
            client_envelope::Payload::McpServerList(req) => {
                self.handle_mcp_server_list(req_id, req).await
            }
            client_envelope::Payload::McpServerUpsert(req) => {
                self.handle_mcp_server_upsert(req_id, req).await
            }
            client_envelope::Payload::SessionCompact(req) => {
                self.handle_session_compact(req_id, req).await
            }
            client_envelope::Payload::GoalStart(req) => self.handle_goal_start(req_id, req).await,
            client_envelope::Payload::RuntimeStatus(req) => {
                crate::runtime_settings::handle_runtime_status(self, req_id, req).await
            }
            client_envelope::Payload::StorageUsage(_) => {
                crate::runtime_settings::handle_storage_usage(self, req_id).await
            }
            client_envelope::Payload::StorageClear(req) => {
                crate::runtime_settings::handle_storage_clear(self, req_id, req)
            }
        }
    }

    fn handle_workspace_create(&self, req_id: u64, req: WorkspaceCreateRequest) -> ServerEnvelope {
        let name = req.name.trim();
        if name.is_empty() || name.len() > 120 {
            return error_envelope(
                req_id,
                "INVALID_ARGUMENT",
                "workspace name must be 1..120 characters",
                false,
            );
        }

        let root_path = if req.root_path.trim().is_empty() {
            self.paths.projects_dir().join(slugify(name))
        } else {
            PathBuf::from(req.root_path.trim())
        };

        if let Err(e) = std::fs::create_dir_all(&root_path) {
            return error_envelope(
                req_id,
                "IO_ERROR",
                format!("create workspace dir: {e}"),
                false,
            );
        }

        let now = Utc::now().timestamp_millis();
        let rec = WorkspaceRecord {
            id: Storage::new_id(),
            name: name.to_string(),
            root_path: root_path.display().to_string(),
            backend_kind: backend_kind_from_proto(req.backend_kind).to_string(),
            created_at_ms: now,
            last_opened_at_ms: now,
        };

        if let Err(e) = self.storage.create_workspace(&rec) {
            return error_envelope(req_id, "STORAGE_ERROR", e.to_string(), false);
        }

        ServerEnvelope {
            request_id: req_id,
            payload: Some(server_envelope::Payload::WorkspaceInfo(
                workspace_record_to_proto(rec),
            )),
        }
    }

    fn handle_workspace_list(&self, req_id: u64) -> ServerEnvelope {
        match self.storage.list_workspaces() {
            Ok(list) => ServerEnvelope {
                request_id: req_id,
                payload: Some(server_envelope::Payload::WorkspaceList(
                    WorkspaceListResponse {
                        workspaces: list.into_iter().map(workspace_record_to_proto).collect(),
                    },
                )),
            },
            Err(e) => error_envelope(req_id, "STORAGE_ERROR", e.to_string(), false),
        }
    }

    async fn handle_session_create(
        &self,
        req_id: u64,
        req: SessionCreateRequest,
    ) -> ServerEnvelope {
        if let Err(e) = self.resolve_workspace_root(&req.workspace_id) {
            return error_envelope(req_id, "NOT_FOUND", e, false);
        }

        let profiles = match self.storage.list_provider_profiles() {
            Ok(p) => p,
            Err(e) => return error_envelope(req_id, "STORAGE_ERROR", e.to_string(), false),
        };

        let profile = if req.provider_profile_id.trim().is_empty() {
            profiles.into_iter().next()
        } else {
            profiles
                .into_iter()
                .find(|p| p.id == req.provider_profile_id)
        };

        let Some(profile) = profile else {
            return error_envelope(
                req_id,
                "INVALID_ARGUMENT",
                "provider_profile_id not found; configure a provider profile first",
                false,
            );
        };

        let model_id = if req.model_id.trim().is_empty() {
            profile.default_model.clone()
        } else {
            req.model_id.trim().to_string()
        };
        let title = if req.title.trim().is_empty() {
            "New Session".to_string()
        } else {
            ac_agent::ported_engines::normalize_session_title_with_fallback(
                &req.title,
                200,
                Utc::now().timestamp_millis(),
            )
        };

        let context_window_limit = model_context_window(&profile.models_json, &model_id);
        let rec = SessionRecord {
            id: Storage::new_id(),
            workspace_id: req.workspace_id,
            provider_profile_id: profile.id,
            model_id,
            title,
            state: "idle".to_string(),
            last_seq_id: 0,
            input_tokens_total: 0,
            output_tokens_total: 0,
            cached_tokens_total: 0,
            saved_tokens_total: 0,
            context_window_limit,
            session_auto_approve_shell: false,
            updated_at_ms: Utc::now().timestamp_millis(),
        };

        if let Err(e) = self.storage.create_session(&rec) {
            return error_envelope(req_id, "STORAGE_ERROR", e.to_string(), false);
        }

        if let Err(e) = self.ensure_session_handle(&rec.id).await {
            return error_envelope(req_id, "SESSION_INIT_ERROR", e, false);
        }

        ServerEnvelope {
            request_id: req_id,
            payload: Some(server_envelope::Payload::SessionInfo(
                session_record_to_proto(rec),
            )),
        }
    }

    fn handle_session_list(&self, req_id: u64, req: SessionListRequest) -> ServerEnvelope {
        match self.storage.list_sessions(&req.workspace_id) {
            Ok(list) => ServerEnvelope {
                request_id: req_id,
                payload: Some(server_envelope::Payload::SessionList(SessionListResponse {
                    sessions: list.into_iter().map(session_record_to_proto).collect(),
                })),
            },
            Err(e) => error_envelope(req_id, "STORAGE_ERROR", e.to_string(), false),
        }
    }

    async fn handle_prompt_submit(&self, req_id: u64, req: PromptSubmitRequest) -> ServerEnvelope {
        let handle = match self.ensure_session_handle(&req.session_id).await {
            Ok(h) => h,
            Err(e) => return error_envelope(req_id, "NOT_FOUND", e, false),
        };
        let model_override = if req.model_override.trim().is_empty() {
            None
        } else {
            Some(req.model_override)
        };
        let (prompt_text, agent_mode, delivery) =
            parse_prompt_delivery_and_mode(req.text, req.agent_mode);

        match handle
            .submit_prompt(
                prompt_text,
                model_override,
                agent_mode,
                req.attachments,
                delivery,
            )
            .await
        {
            Ok(()) => ack_envelope(req_id, true, "prompt accepted"),
            Err(e) => error_envelope(req_id, "PROMPT_ERROR", e, true),
        }
    }

    async fn handle_prompt_edit(&self, req_id: u64, req: PromptEditRequest) -> ServerEnvelope {
        let text = req.text.trim().to_string();
        if text.is_empty() || req.user_prompt_index >= req.user_prompt_count {
            return error_envelope(
                req_id,
                "INVALID_ARGUMENT",
                "edited prompt is empty or out of range",
                false,
            );
        }
        let handle = match self.ensure_session_handle(&req.session_id).await {
            Ok(h) => h,
            Err(e) => return error_envelope(req_id, "NOT_FOUND", e, false),
        };
        let agent_mode = if req.agent_mode.trim().is_empty() {
            "build".to_string()
        } else {
            req.agent_mode
        };
        match handle
            .edit_prompt(
                req.user_prompt_index as usize,
                req.user_prompt_count as usize,
                text,
                agent_mode,
            )
            .await
        {
            Ok(()) => ack_envelope(req_id, true, "prompt edit accepted"),
            Err(e) => error_envelope(req_id, "INTERNAL", e, true),
        }
    }

    async fn handle_turn_cancel(&self, req_id: u64, req: TurnCancelRequest) -> ServerEnvelope {
        if let Some(handle) = self.sessions.read().await.get(&req.session_id).cloned() {
            let _ = handle.cancel_turn().await;
            ack_envelope(req_id, true, "turn cancelled")
        } else {
            ack_envelope(req_id, true, "no active turn")
        }
    }

    fn handle_checkpoint_diff(&self, req_id: u64, req: CheckpointDiffRequest) -> ServerEnvelope {
        let rec = match self.storage.get_checkpoint(&req.checkpoint_id) {
            Ok(Some(c)) => c,
            Ok(None) => return error_envelope(req_id, "NOT_FOUND", "checkpoint not found", false),
            Err(e) => return error_envelope(req_id, "STORAGE_ERROR", e.to_string(), false),
        };
        let sess = match self.storage.get_session(&rec.session_id) {
            Ok(Some(s)) => s,
            Ok(None) => return error_envelope(req_id, "NOT_FOUND", "session not found", false),
            Err(e) => return error_envelope(req_id, "STORAGE_ERROR", e.to_string(), false),
        };
        let ws_root = match self.resolve_workspace_root(&sess.workspace_id) {
            Ok(p) => p,
            Err(e) => return error_envelope(req_id, "NOT_FOUND", e, false),
        };

        match self
            .checkpoint_store
            .diff_against_workspace(&req.checkpoint_id, &ws_root)
        {
            Ok(diff) => ServerEnvelope {
                request_id: req_id,
                payload: Some(server_envelope::Payload::CheckpointDiff(
                    CheckpointDiffResponse {
                        checkpoint_id: req.checkpoint_id,
                        unified_diff: diff.unified_diff,
                        files: diff
                            .files
                            .into_iter()
                            .map(|f: ToolFileDiffStat| FileDiffStat {
                                relative_path: f.relative_path,
                                status: f.status,
                                lines_added: f.lines_added,
                                lines_removed: f.lines_removed,
                            })
                            .collect(),
                    },
                )),
            },
            Err(e) => error_envelope(req_id, "CHECKPOINT_ERROR", e.to_string(), false),
        }
    }

    fn handle_checkpoint_rollback(
        &self,
        req_id: u64,
        req: CheckpointRollbackRequest,
    ) -> ServerEnvelope {
        let rec = match self.storage.get_checkpoint(&req.checkpoint_id) {
            Ok(Some(c)) => c,
            Ok(None) => return error_envelope(req_id, "NOT_FOUND", "checkpoint not found", false),
            Err(e) => return error_envelope(req_id, "STORAGE_ERROR", e.to_string(), false),
        };
        let sess = match self.storage.get_session(&rec.session_id) {
            Ok(Some(s)) => s,
            Ok(None) => return error_envelope(req_id, "NOT_FOUND", "session not found", false),
            Err(e) => return error_envelope(req_id, "STORAGE_ERROR", e.to_string(), false),
        };
        let ws_root = match self.resolve_workspace_root(&sess.workspace_id) {
            Ok(p) => p,
            Err(e) => return error_envelope(req_id, "NOT_FOUND", e, false),
        };

        match self.checkpoint_store.rollback(&req.checkpoint_id, &ws_root) {
            Ok(files_restored) => {
                let _ = self
                    .storage
                    .update_checkpoint_status(&req.checkpoint_id, "rolled_back");
                ServerEnvelope {
                    request_id: req_id,
                    payload: Some(server_envelope::Payload::CheckpointRollback(
                        CheckpointRollbackResponse {
                            checkpoint_id: req.checkpoint_id,
                            restored: true,
                            files_restored,
                        },
                    )),
                }
            }
            Err(e) => error_envelope(req_id, "CHECKPOINT_ERROR", e.to_string(), false),
        }
    }

    fn handle_pty_create(&self, req_id: u64, req: PtyCreateRequest) -> ServerEnvelope {
        let (ws_rec, routed_backend) = match self.resolve_workspace_backend(&req.workspace_id) {
            Ok(pair) => pair,
            Err(e) => return error_envelope(req_id, "NOT_FOUND", e, false),
        };
        let ws_root = PathBuf::from(&ws_rec.root_path);

        let unix_shell = || -> String {
            let bash = self.paths.prefix_dir().join("bin").join("bash");
            if bash.exists() {
                bash.display().to_string()
            } else if std::path::Path::new("/system/bin/sh").exists() {
                "/system/bin/sh".to_string()
            } else {
                "/bin/sh".to_string()
            }
        };

        let (mut program, mut args) = if req.command.trim().is_empty() {
            if cfg!(windows) {
                ("cmd".to_string(), vec!["/K".to_string()])
            } else {
                let sh = unix_shell();
                let is_bash = sh.ends_with("/bash");
                (
                    sh,
                    if is_bash {
                        vec!["-l".to_string()]
                    } else {
                        Vec::new()
                    },
                )
            }
        } else if cfg!(windows) {
            (
                "cmd".to_string(),
                vec!["/C".to_string(), req.command.clone()],
            )
        } else {
            (unix_shell(), vec!["-c".to_string(), req.command.clone()])
        };

        #[allow(deprecated)]
        if routed_backend.kind() == CoreBackendKind::LocalKiri {
            if let Some(kiri_cfg) = self.backend_router.local_kiri_config() {
                if let Some(bin) = detect_kiri_binary(Some(&kiri_cfg.binary_path)) {
                    let argv =
                        build_kiri_argv(&kiri_cfg, &ws_root.to_string_lossy(), &program, &args);
                    program = bin.to_string_lossy().into_owned();
                    args = argv.into_iter().skip(1).collect();
                }
            }
        }

        let mut pty_extra = BTreeMap::new();
        pty_extra.insert("PS1".to_string(), "${PWD##*/} $ ".to_string());
        pty_extra.insert("TERM".to_string(), "xterm-256color".to_string());
        pty_extra.insert("COLORTERM".to_string(), "truecolor".to_string());
        let env = routed_backend.build_child_env(&pty_extra);
        let spec = ac_pty::PtySpawnSpec {
            workspace_id: req.workspace_id,
            title: if req.title.trim().is_empty() {
                "Terminal".into()
            } else {
                req.title
            },
            program,
            args,
            cwd: ws_root,
            env,
            cols: req.cols.clamp(20, 500) as u16,
            rows: req.rows.clamp(5, 200) as u16,
            helper_binary: self.paths.pty_helper_path(),
        };

        match self.pty_manager.spawn(spec) {
            Ok(snap) => ServerEnvelope {
                request_id: req_id,
                payload: Some(server_envelope::Payload::PtyInfo(PtyInfo {
                    pty_id: snap.pty_id,
                    workspace_id: snap.workspace_id,
                    title: snap.title,
                    cwd: snap.cwd.display().to_string(),
                    running: snap.running,
                    exit_code: snap.exit_code,
                    suspected_phantom_kill: snap.suspected_phantom_kill,
                })),
            },
            Err(e) => error_envelope(req_id, "PTY_ERROR", e.to_string(), false),
        }
    }

    pub fn handle_pty_attach_basic(&self, req_id: u64, req: PtyAttachRequest) -> ServerEnvelope {
        match self.pty_manager.read_history(&req.pty_id, 64 * 1024) {
            Ok(history_replay) => ServerEnvelope {
                request_id: req_id,
                payload: Some(server_envelope::Payload::PtyAttached(PtyAttachedAck {
                    pty_id: req.pty_id,
                    history_replay,
                    fd_transferred_via_scm_rights: false,
                })),
            },
            Err(e) => error_envelope(req_id, "PTY_NOT_FOUND", e.to_string(), false),
        }
    }

    fn handle_pty_resize(&self, req_id: u64, req: PtyResizeRequest) -> ServerEnvelope {
        match self.pty_manager.resize(
            &req.pty_id,
            req.cols.clamp(10, 500) as u16,
            req.rows.clamp(4, 200) as u16,
        ) {
            Ok(()) => ack_envelope(req_id, true, "resized"),
            Err(e) => error_envelope(req_id, "PTY_ERROR", e.to_string(), false),
        }
    }

    fn handle_pty_signal(&self, req_id: u64, req: PtySignalRequest) -> ServerEnvelope {
        match self.pty_manager.signal(&req.pty_id, req.signal) {
            Ok(()) => ack_envelope(req_id, true, "signalled"),
            Err(e) => error_envelope(req_id, "PTY_ERROR", e.to_string(), false),
        }
    }

    fn handle_pty_close(&self, req_id: u64, req: PtyCloseRequest) -> ServerEnvelope {
        match self.pty_manager.close(&req.pty_id) {
            Ok(()) => ack_envelope(req_id, true, "closed"),
            Err(e) => error_envelope(req_id, "PTY_ERROR", e.to_string(), false),
        }
    }

    fn handle_pack_status_list(&self, req_id: u64) -> ServerEnvelope {
        let existing = match self.storage.list_runtime_packs() {
            Ok(v) => v,
            Err(e) => return error_envelope(req_id, "STORAGE_ERROR", e.to_string(), false),
        };

        let mut by_name: BTreeMap<String, RuntimePackStatus> = BTreeMap::new();
        for default_name in ["base", "node", "python"] {
            by_name.insert(
                default_name.to_string(),
                RuntimePackStatus {
                    pack_name: default_name.to_string(),
                    version: "0.0.0".to_string(),
                    abi: if cfg!(target_arch = "aarch64") {
                        "arm64-v8a".to_string()
                    } else {
                        "x86_64".to_string()
                    },
                    install_state: "not_installed".to_string(),
                    signature_verified: false,
                    installed_bytes: 0,
                },
            );
        }

        for r in existing {
            by_name.insert(
                r.pack_name.clone(),
                RuntimePackStatus {
                    pack_name: r.pack_name,
                    version: r.version,
                    abi: r.abi,
                    install_state: r.install_state,
                    signature_verified: r.signature_verified,
                    installed_bytes: r.installed_bytes,
                },
            );
        }

        ServerEnvelope {
            request_id: req_id,
            payload: Some(server_envelope::Payload::PackStatusList(
                PackStatusListResponse {
                    packs: by_name.into_values().collect(),
                },
            )),
        }
    }

    fn emit_pack_progress(&self, progress: PackInstallProgress) -> ServerEnvelope {
        let env = ServerEnvelope {
            request_id: 0,
            payload: Some(server_envelope::Payload::PackInstallProgress(
                progress.clone(),
            )),
        };
        let _ = self.broadcast_tx.send(env);
        ServerEnvelope {
            request_id: 0,
            payload: Some(server_envelope::Payload::PackInstallProgress(progress)),
        }
    }

    fn resolve_pack_public_key(&self) -> Option<[u8; 32]> {
        let hex_str = std::env::var("ANDROIDCODE_PACK_PUBKEY_HEX")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                std::fs::read_to_string(self.paths.files_dir.join("pack-pubkey.hex")).ok()
            })?;
        let raw = hex::decode(hex_str.trim()).ok()?;
        let arr: [u8; 32] = raw.try_into().ok()?;
        Some(arr)
    }

    async fn handle_pack_install(&self, req_id: u64, req: PackInstallRequest) -> ServerEnvelope {
        const VALID_PACKS: &[&str] = &[
            "base",
            "node",
            "python",
            "lsp-web",
            "lsp-py",
            "go",
            "rust",
            "jdk17-gradle",
        ];
        if !VALID_PACKS.contains(&req.pack_name.as_str()) {
            return error_envelope(
                req_id,
                "INVALID_ARGUMENT",
                format!("unsupported runtime pack '{}'", req.pack_name),
                false,
            );
        }

        let manifest_src = req.manifest_url_override.trim().to_string();
        let health = self.resource_guard.snapshot();
        if !health.network_available && manifest_src.is_empty() {
            return ServerEnvelope {
                request_id: req_id,
                payload: Some(server_envelope::Payload::PackInstallProgress(
                    PackInstallProgress {
                        pack_name: req.pack_name,
                        stage: "failed".into(),
                        bytes_done: 0,
                        bytes_total: 0,
                        error_message:
                            "NETWORK_OFFLINE: cannot download runtime pack while offline".into(),
                    },
                )),
            };
        }

        if manifest_src.is_empty() {
            let p = PackInstallProgress {
                pack_name: req.pack_name,
                stage: "verifying".into(),
                bytes_done: 0,
                bytes_total: 0,
                error_message:
                    "Configure signed pack manifest URL or provide local signed manifest path."
                        .into(),
            };
            let mut env = self.emit_pack_progress(p);
            env.request_id = req_id;
            return env;
        }

        let Some(pubkey) = self.resolve_pack_public_key() else {
            let p = PackInstallProgress {
                pack_name: req.pack_name,
                stage: "failed".into(),
                bytes_done: 0,
                bytes_total: 0,
                error_message:
                    "TRUST_KEY_MISSING: Ed25519 pack verifying key not configured (pack-pubkey.hex)"
                        .into(),
            };
            let mut env = self.emit_pack_progress(p);
            env.request_id = req_id;
            return env;
        };

        let _ = self.emit_pack_progress(PackInstallProgress {
            pack_name: req.pack_name.clone(),
            stage: "downloading".into(),
            bytes_done: 0,
            bytes_total: 0,
            error_message: String::new(),
        });

        // 1. Load signed PackManifest from local path / file:// URI or HTTPS URL
        let manifest_json = if let Some(local_str) = manifest_src.strip_prefix("file://") {
            match std::fs::read_to_string(local_str) {
                Ok(s) => s,
                Err(e) => {
                    let mut env = self.emit_pack_progress(PackInstallProgress {
                        pack_name: req.pack_name,
                        stage: "failed".into(),
                        bytes_done: 0,
                        bytes_total: 0,
                        error_message: format!("read local manifest failed: {e}"),
                    });
                    env.request_id = req_id;
                    return env;
                }
            }
        } else if manifest_src.starts_with("https://") || manifest_src.starts_with("http://") {
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(60))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new());
            match client.get(&manifest_src).send().await {
                Ok(resp) if resp.status().is_success() => match resp.text().await {
                    Ok(t) => t,
                    Err(e) => {
                        let mut env = self.emit_pack_progress(PackInstallProgress {
                            pack_name: req.pack_name,
                            stage: "failed".into(),
                            bytes_done: 0,
                            bytes_total: 0,
                            error_message: format!("manifest body read error: {e}"),
                        });
                        env.request_id = req_id;
                        return env;
                    }
                },
                Ok(resp) => {
                    let mut env = self.emit_pack_progress(PackInstallProgress {
                        pack_name: req.pack_name,
                        stage: "failed".into(),
                        bytes_done: 0,
                        bytes_total: 0,
                        error_message: format!("manifest HTTP {}", resp.status()),
                    });
                    env.request_id = req_id;
                    return env;
                }
                Err(e) => {
                    let mut env = self.emit_pack_progress(PackInstallProgress {
                        pack_name: req.pack_name,
                        stage: "failed".into(),
                        bytes_done: 0,
                        bytes_total: 0,
                        error_message: format!("manifest download error: {e}"),
                    });
                    env.request_id = req_id;
                    return env;
                }
            }
        } else {
            match std::fs::read_to_string(&manifest_src) {
                Ok(s) => s,
                Err(e) => {
                    let mut env = self.emit_pack_progress(PackInstallProgress {
                        pack_name: req.pack_name,
                        stage: "failed".into(),
                        bytes_done: 0,
                        bytes_total: 0,
                        error_message: format!("read manifest path failed: {e}"),
                    });
                    env.request_id = req_id;
                    return env;
                }
            }
        };

        let manifest: PackManifest = match serde_json::from_str(&manifest_json) {
            Ok(m) => m,
            Err(e) => {
                let mut env = self.emit_pack_progress(PackInstallProgress {
                    pack_name: req.pack_name,
                    stage: "failed".into(),
                    bytes_done: 0,
                    bytes_total: 0,
                    error_message: format!("invalid pack manifest JSON: {e}"),
                });
                env.request_id = req_id;
                return env;
            }
        };

        if manifest.pack_name != req.pack_name {
            let mismatch_msg = format!(
                "pack manifest mismatch: requested '{}' but manifest declares '{}'",
                req.pack_name, manifest.pack_name
            );
            let mut env = self.emit_pack_progress(PackInstallProgress {
                pack_name: req.pack_name,
                stage: "failed".into(),
                bytes_done: 0,
                bytes_total: manifest.size_bytes,
                error_message: mismatch_msg,
            });
            env.request_id = req_id;
            return env;
        }

        // 2. Obtain archive into cache staging path (never delete caller's source file if local)
        let staging_root = self.paths.cache_dir.join("packs");
        let _ = std::fs::create_dir_all(&staging_root);
        let staged_archive = staging_root.join(format!(
            "{}-{}.tar.zst",
            manifest.pack_name, manifest.version
        ));

        if let Some(local_arch) = manifest.download_url.strip_prefix("file://") {
            if let Err(e) = std::fs::copy(local_arch, &staged_archive) {
                let mut env = self.emit_pack_progress(PackInstallProgress {
                    pack_name: req.pack_name,
                    stage: "failed".into(),
                    bytes_done: 0,
                    bytes_total: manifest.size_bytes,
                    error_message: format!("stage local pack archive failed: {e}"),
                });
                env.request_id = req_id;
                return env;
            }
        } else if manifest.download_url.starts_with("https://")
            || manifest.download_url.starts_with("http://")
        {
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(120))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new());
            match client.get(&manifest.download_url).send().await {
                Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                    Ok(bytes) => {
                        if let Err(e) = std::fs::write(&staged_archive, &bytes) {
                            let mut env = self.emit_pack_progress(PackInstallProgress {
                                pack_name: req.pack_name,
                                stage: "failed".into(),
                                bytes_done: 0,
                                bytes_total: manifest.size_bytes,
                                error_message: format!("write staged archive failed: {e}"),
                            });
                            env.request_id = req_id;
                            return env;
                        }
                    }
                    Err(e) => {
                        let mut env = self.emit_pack_progress(PackInstallProgress {
                            pack_name: req.pack_name,
                            stage: "failed".into(),
                            bytes_done: 0,
                            bytes_total: manifest.size_bytes,
                            error_message: format!("archive download read error: {e}"),
                        });
                        env.request_id = req_id;
                        return env;
                    }
                },
                Ok(resp) => {
                    let mut env = self.emit_pack_progress(PackInstallProgress {
                        pack_name: req.pack_name,
                        stage: "failed".into(),
                        bytes_done: 0,
                        bytes_total: manifest.size_bytes,
                        error_message: format!("archive HTTP {}", resp.status()),
                    });
                    env.request_id = req_id;
                    return env;
                }
                Err(e) => {
                    let mut env = self.emit_pack_progress(PackInstallProgress {
                        pack_name: req.pack_name,
                        stage: "failed".into(),
                        bytes_done: 0,
                        bytes_total: manifest.size_bytes,
                        error_message: format!("archive download error: {e}"),
                    });
                    env.request_id = req_id;
                    return env;
                }
            }
        } else if let Err(e) = std::fs::copy(&manifest.download_url, &staged_archive) {
            let mut env = self.emit_pack_progress(PackInstallProgress {
                pack_name: req.pack_name,
                stage: "failed".into(),
                bytes_done: 0,
                bytes_total: manifest.size_bytes,
                error_message: format!("stage archive path failed: {e}"),
            });
            env.request_id = req_id;
            return env;
        }

        let _ = self.emit_pack_progress(PackInstallProgress {
            pack_name: req.pack_name.clone(),
            stage: "verifying".into(),
            bytes_done: manifest.size_bytes,
            bytes_total: manifest.size_bytes,
            error_message: String::new(),
        });

        // 3. Verify Ed25519 + SHA-256 + safely extract into $PREFIX via PackInstaller
        let installer = match PackInstaller::new(pubkey, self.paths.prefix_dir(), staging_root) {
            Ok(i) => i,
            Err(e) => {
                let mut env = self.emit_pack_progress(PackInstallProgress {
                    pack_name: req.pack_name,
                    stage: "failed".into(),
                    bytes_done: 0,
                    bytes_total: manifest.size_bytes,
                    error_message: e.to_string(),
                });
                env.request_id = req_id;
                return env;
            }
        };

        let manifest_for_install = manifest.clone();
        let staged_for_install = staged_archive.clone();
        let install_res = tokio::task::spawn_blocking(move || {
            installer.install_from_archive(&manifest_for_install, &staged_for_install)
        })
        .await;

        match install_res {
            Ok(Ok(outcome)) => {
                let _ = std::fs::remove_file(&staged_archive);
                let _ = self.storage.upsert_runtime_pack(&RuntimePackRecord {
                    pack_name: outcome.pack_name.clone(),
                    version: outcome.version,
                    abi: manifest.abi,
                    sha256: outcome.sha256,
                    signature_verified: true,
                    install_state: "installed".into(),
                    installed_bytes: outcome.installed_bytes,
                    updated_at_ms: Utc::now().timestamp_millis(),
                });
                let mut env = self.emit_pack_progress(PackInstallProgress {
                    pack_name: outcome.pack_name,
                    stage: "installed".into(),
                    bytes_done: outcome.installed_bytes,
                    bytes_total: outcome.installed_bytes,
                    error_message: String::new(),
                });
                env.request_id = req_id;
                env
            }
            Ok(Err(e)) => {
                let mut env = self.emit_pack_progress(PackInstallProgress {
                    pack_name: req.pack_name,
                    stage: "failed".into(),
                    bytes_done: 0,
                    bytes_total: manifest.size_bytes,
                    error_message: e.to_string(),
                });
                env.request_id = req_id;
                env
            }
            Err(join_err) => {
                let mut env = self.emit_pack_progress(PackInstallProgress {
                    pack_name: req.pack_name,
                    stage: "failed".into(),
                    bytes_done: 0,
                    bytes_total: manifest.size_bytes,
                    error_message: format!("pack installer task failed: {join_err}"),
                });
                env.request_id = req_id;
                env
            }
        }
    }

    fn handle_provider_catalog(&self, req_id: u64) -> ServerEnvelope {
        let templates = resolve_all_templates();
        let presets: Vec<ProviderPreset> = templates
            .into_iter()
            .map(|t| {
                let default_models = t
                    .models
                    .into_iter()
                    .map(|m| ModelConfig {
                        id: m.model_id.clone(),
                        display_name: m.model_id,
                        context_window: m.context_window,
                        max_output_tokens: m.max_output_tokens,
                        supports_vision: m.supports_image,
                        supports_tools: m.supports_tool_call,
                        supports_reasoning: !m.reasoning_levels.is_empty(),
                        supports_prompt_cache: true,
                        enabled: m.enabled,
                    })
                    .collect();

                ProviderPreset {
                    preset_id: t.template_id,
                    display_name: t.display_name,
                    group: t.group,
                    default_base_url: t.base_url,
                    api_format: api_format_from_zcode(t.api_type),
                    auth_mode: AuthMode::ApiKey as i32,
                    docs_url: t.api_key_management_url,
                    icon_key: t.logo_key,
                    default_models,
                    requires_proprietary_server: false,
                }
            })
            .collect();

        ServerEnvelope {
            request_id: req_id,
            payload: Some(server_envelope::Payload::ProviderCatalog(
                ProviderCatalogResponse { presets },
            )),
        }
    }

    async fn handle_provider_profile_upsert(
        &self,
        req_id: u64,
        req: ProviderProfileUpsertRequest,
    ) -> ServerEnvelope {
        let Some(p) = req.profile else {
            return error_envelope(req_id, "INVALID_ARGUMENT", "profile is required", false);
        };

        let id = if p.id.trim().is_empty() {
            Storage::new_id()
        } else {
            p.id.trim().to_string()
        };
        let display_name: String = if p.display_name.trim().is_empty() {
            "Custom Provider".to_string()
        } else {
            p.display_name.trim().chars().take(80).collect()
        };
        let api_format = api_format_proto_to_str(p.api_format).to_string();
        let auth_mode = auth_mode_proto_to_str(p.auth_mode).to_string();
        let preset_id = if p.preset_id.trim().is_empty() {
            "custom".to_string()
        } else {
            p.preset_id.trim().to_string()
        };
        let provider_kind = infer_provider_kind(&preset_id, &api_format).to_string();

        let trimmed_selected = p.selected_model_id.trim();
        let selected_is_enabled = !trimmed_selected.is_empty()
            && (p.models.is_empty()
                || p.models
                    .iter()
                    .any(|m| m.id == trimmed_selected && m.enabled)
                || !p.models.iter().any(|m| m.enabled));
        let default_model: String = if selected_is_enabled {
            trimmed_selected.chars().take(128).collect()
        } else {
            p.models
                .iter()
                .find(|m| m.enabled && !m.id.is_empty())
                .or_else(|| p.models.iter().find(|m| !m.id.is_empty()))
                .map(|m| m.id.clone())
                .unwrap_or_else(|| "default-model".to_string())
        };

        let models_ser: Vec<StoredModelJson> = p
            .models
            .into_iter()
            .map(|m| StoredModelJson {
                id: m.id,
                display_name: m.display_name,
                context_window: m.context_window,
                max_output_tokens: m.max_output_tokens,
                supports_vision: m.supports_vision,
                supports_tools: m.supports_tools,
                supports_reasoning: m.supports_reasoning,
                supports_prompt_cache: m.supports_prompt_cache,
                enabled: m.enabled,
                use_recommended_config: None,
                personal_config: None,
            })
            .collect();

        let models_json = serde_json::to_string(&models_ser).unwrap_or_else(|_| "[]".into());
        let extra_headers_json =
            serde_json::to_string(&p.extra_headers).unwrap_or_else(|_| "{}".into());

        let rec = ProviderProfileRecord {
            id: id.clone(),
            preset_id,
            display_name,
            provider_kind,
            api_format,
            base_url: p.base_url,
            auth_mode,
            credential_ref: p.credential_ref,
            default_model,
            models_json,
            extra_headers_json,
            extra_config_json: "{}".to_string(),
            enabled: p.enabled,
            is_default: p.is_default,
            updated_at_ms: Utc::now().timestamp_millis(),
        };

        match self.storage.upsert_provider_profile(&rec) {
            Ok(()) => {
                // Evict cached SessionActors so updated provider URL/model/reasoning-effort takes effect immediately.
                let evicted: Vec<SessionHandle> = self
                    .sessions
                    .write()
                    .await
                    .drain()
                    .map(|(_, h)| h)
                    .collect();
                for h in evicted {
                    h.shutdown().await;
                }
                ack_envelope(req_id, true, id)
            }
            Err(e) => error_envelope(req_id, "STORAGE_ERROR", e.to_string(), false),
        }
    }

    fn handle_provider_profile_list(&self, req_id: u64) -> ServerEnvelope {
        match self.storage.list_provider_profiles() {
            Ok(records) => {
                let profiles: Vec<ProviderProfile> = records
                    .into_iter()
                    .map(|r| {
                        let stored_models: Vec<StoredModelJson> =
                            serde_json::from_str(&r.models_json).unwrap_or_default();
                        let models = stored_models
                            .into_iter()
                            .map(|m| ModelConfig {
                                id: m.id,
                                display_name: m.display_name,
                                context_window: m.context_window,
                                max_output_tokens: m.max_output_tokens,
                                supports_vision: m.supports_vision,
                                supports_tools: m.supports_tools,
                                supports_reasoning: m.supports_reasoning,
                                supports_prompt_cache: m.supports_prompt_cache,
                                enabled: m.enabled,
                            })
                            .collect();
                        let extra_headers: std::collections::HashMap<String, String> =
                            serde_json::from_str(&r.extra_headers_json).unwrap_or_default();
                        let has_secret_stored = self.secrets.contains(&r.credential_ref);

                        ProviderProfile {
                            id: r.id,
                            preset_id: r.preset_id,
                            display_name: r.display_name,
                            base_url: r.base_url,
                            api_format: api_format_str_to_proto(&r.api_format),
                            auth_mode: auth_mode_str_to_proto(&r.auth_mode),
                            credential_ref: r.credential_ref,
                            selected_model_id: r.default_model,
                            enabled: r.enabled,
                            is_default: r.is_default,
                            models,
                            extra_headers,
                            has_secret_stored,
                        }
                    })
                    .collect();

                ServerEnvelope {
                    request_id: req_id,
                    payload: Some(server_envelope::Payload::ProviderProfileList(
                        ProviderProfileListResponse { profiles },
                    )),
                }
            }
            Err(e) => error_envelope(req_id, "STORAGE_ERROR", e.to_string(), false),
        }
    }

    async fn handle_provider_profile_delete(
        &self,
        req_id: u64,
        req: ProviderProfileDeleteRequest,
    ) -> ServerEnvelope {
        match self.storage.delete_provider_profile(&req.profile_id) {
            Ok(deleted) => {
                if deleted {
                    let evicted: Vec<SessionHandle> = self
                        .sessions
                        .write()
                        .await
                        .drain()
                        .map(|(_, h)| h)
                        .collect();
                    for h in evicted {
                        h.shutdown().await;
                    }
                }
                ack_envelope(
                    req_id,
                    deleted,
                    if deleted { "deleted" } else { "not found" },
                )
            }
            Err(e) => error_envelope(req_id, "STORAGE_ERROR", e.to_string(), false),
        }
    }

    async fn handle_provider_profile_test(
        &self,
        req_id: u64,
        req: ProviderProfileTestRequest,
    ) -> ServerEnvelope {
        let profiles = match self.storage.list_provider_profiles() {
            Ok(p) => p,
            Err(e) => return error_envelope(req_id, "STORAGE_ERROR", e.to_string(), false),
        };
        let Some(prof) = profiles.into_iter().find(|p| p.id == req.profile_id) else {
            return error_envelope(req_id, "NOT_FOUND", "provider profile not found", false);
        };

        let stored_models: Vec<StoredModelJson> =
            serde_json::from_str(&prof.models_json).unwrap_or_default();
        let requested = req.model_id.trim();
        let model = if !requested.is_empty() {
            requested.to_string()
        } else {
            let default_model = prof.default_model.trim();
            let default_is_enabled = !default_model.is_empty()
                && (stored_models.is_empty()
                    || stored_models
                        .iter()
                        .any(|m| m.id == default_model && m.enabled)
                    || !stored_models.iter().any(|m| m.enabled));
            if default_is_enabled {
                default_model.to_string()
            } else {
                stored_models
                    .iter()
                    .find(|m| m.enabled && !m.id.is_empty())
                    .map(|m| m.id.clone())
                    .unwrap_or_else(|| prof.default_model.clone())
            }
        };
        let mut extra_headers: BTreeMap<String, String> =
            serde_json::from_str(&prof.extra_headers_json).unwrap_or_default();
        extra_headers.remove("x-androidcode-reasoning-effort");
        let auth = build_auth_strategy(&prof.auth_mode, &prof.credential_ref);
        let started = std::time::Instant::now();

        match self
            .router
            .test_connectivity(
                Some(prof.preset_id),
                api_format_str_to_zcode(&prof.api_format),
                prof.base_url,
                model.clone(),
                auth,
                extra_headers,
            )
            .await
        {
            Ok((latency_ms, _reply)) => ServerEnvelope {
                request_id: req_id,
                payload: Some(server_envelope::Payload::ProviderProfileTest(
                    ProviderProfileTestResponse {
                        ok: true,
                        latency_ms,
                        resolved_model: model,
                        error_message: String::new(),
                    },
                )),
            },
            Err(e) => ServerEnvelope {
                request_id: req_id,
                payload: Some(server_envelope::Payload::ProviderProfileTest(
                    ProviderProfileTestResponse {
                        ok: false,
                        latency_ms: started.elapsed().as_millis() as u64,
                        resolved_model: model,
                        error_message: ac_sandbox::redact_secrets(&e.to_string()),
                    },
                )),
            },
        }
    }

    async fn handle_git_status(&self, req_id: u64, req: GitStatusRequest) -> ServerEnvelope {
        let (ws_rec, backend) = match self.resolve_workspace_backend(&req.workspace_id) {
            Ok(pair) => pair,
            Err(e) => return error_envelope(req_id, "NOT_FOUND", e, false),
        };
        let ws_root = PathBuf::from(&ws_rec.root_path);
        match git_status(backend.as_ref(), &ws_root).await {
            Ok(st) => ServerEnvelope {
                request_id: req_id,
                payload: Some(server_envelope::Payload::GitStatus(GitStatusResponse {
                    branch: st.branch,
                    is_git_repo: st.is_git_repo,
                    changes: st
                        .changes
                        .into_iter()
                        .map(|c| GitFileChange {
                            relative_path: c.relative_path,
                            index_status: c.index_status,
                            worktree_status: c.worktree_status,
                        })
                        .collect(),
                })),
            },
            Err(e) => error_envelope(req_id, "GIT_ERROR", e, false),
        }
    }

    async fn handle_git_diff(&self, req_id: u64, req: GitDiffRequest) -> ServerEnvelope {
        let (ws_rec, backend) = match self.resolve_workspace_backend(&req.workspace_id) {
            Ok(pair) => pair,
            Err(e) => return error_envelope(req_id, "NOT_FOUND", e, false),
        };
        let ws_root = PathBuf::from(&ws_rec.root_path);
        let rel = if req.relative_path.trim().is_empty() {
            None
        } else {
            Some(req.relative_path.as_str())
        };
        match git_diff(backend.as_ref(), &ws_root, rel, req.staged).await {
            Ok(unified_diff) => ServerEnvelope {
                request_id: req_id,
                payload: Some(server_envelope::Payload::GitDiff(GitDiffResponse {
                    unified_diff,
                })),
            },
            Err(e) => error_envelope(req_id, "GIT_ERROR", e, false),
        }
    }

    async fn handle_git_commit(&self, req_id: u64, req: GitCommitRequest) -> ServerEnvelope {
        let (ws_rec, backend) = match self.resolve_workspace_backend(&req.workspace_id) {
            Ok(pair) => pair,
            Err(e) => return error_envelope(req_id, "NOT_FOUND", e, false),
        };
        let ws_root = PathBuf::from(&ws_rec.root_path);
        if req.message.trim().is_empty() {
            return error_envelope(req_id, "INVALID_ARGUMENT", "commit message required", false);
        }
        match git_commit(backend.as_ref(), &ws_root, &req.message, &req.paths).await {
            Ok((ok, commit_oid, summary)) => ServerEnvelope {
                request_id: req_id,
                payload: Some(server_envelope::Payload::GitCommit(GitCommitResponse {
                    ok,
                    commit_oid,
                    summary,
                })),
            },
            Err(e) => error_envelope(req_id, "GIT_ERROR", e, false),
        }
    }

    async fn handle_file_tree(&self, req_id: u64, req: FileTreeRequest) -> ServerEnvelope {
        let (ws_rec, backend) = match self.resolve_workspace_backend(&req.workspace_id) {
            Ok(pair) => pair,
            Err(e) => return error_envelope(req_id, "NOT_FOUND", e, false),
        };
        let ws_root = PathBuf::from(&ws_rec.root_path);
        let jail = match WorkspaceJail::new(ws_root.clone(), self.forbidden_roots()) {
            Ok(j) => j,
            Err(e) => return error_envelope(req_id, "SANDBOX_ERROR", e.to_string(), false),
        };
        let target_dir = if req.relative_dir.trim().is_empty() {
            ws_root.clone()
        } else {
            match jail.resolve_in_workspace(Path::new(&req.relative_dir)) {
                Ok(p) => p,
                Err(e) => return error_envelope(req_id, "SANDBOX_ERROR", e.to_string(), false),
            }
        };

        let max_depth = (req.max_depth as usize).clamp(1, 16);
        let raw_entries = match list_workspace_tree(&target_dir, max_depth, 2000) {
            Ok(e) => e,
            Err(e) => return error_envelope(req_id, "IO_ERROR", e.to_string(), false),
        };

        let git_map: BTreeMap<String, String> = git_status(backend.as_ref(), &ws_root)
            .await
            .map(|st| {
                st.changes
                    .into_iter()
                    .map(|c| {
                        let code = if c.index_status == "?" && c.worktree_status == "?" {
                            "??".to_string()
                        } else if c.worktree_status != "." {
                            c.worktree_status
                        } else {
                            c.index_status
                        };
                        (c.relative_path, code)
                    })
                    .collect()
            })
            .unwrap_or_default();

        let entries: Vec<FileEntry> = raw_entries
            .into_iter()
            .map(|e| {
                let gs = git_map.get(&e.relative_path).cloned().unwrap_or_default();
                FileEntry {
                    relative_path: e.relative_path,
                    name: e.name,
                    is_dir: e.is_dir,
                    size_bytes: e.size_bytes,
                    git_status: gs,
                }
            })
            .collect();

        ServerEnvelope {
            request_id: req_id,
            payload: Some(server_envelope::Payload::FileTree(FileTreeResponse {
                workspace_id: req.workspace_id,
                entries,
            })),
        }
    }

    async fn handle_file_read(&self, req_id: u64, req: FileReadRequest) -> ServerEnvelope {
        let (ws_rec, backend) = match self.resolve_workspace_backend(&req.workspace_id) {
            Ok(pair) => pair,
            Err(e) => return error_envelope(req_id, "NOT_FOUND", e, false),
        };
        // BUG-3 (I-5): a workspace without LOCAL_FS (RemoteSsh) is served via WorkspaceFs (SFTP),
        // never via the local placeholder disk.
        if !backend
            .capabilities()
            .contains(ac_backend::Capabilities::LOCAL_FS)
        {
            let fs = backend.workspace_fs(&ac_backend::WorkspaceRef::new(
                ws_rec.id.clone(),
                PathBuf::from(&ws_rec.root_path),
            ));
            return Self::file_read_via_workspace_fs(req_id, fs, req).await;
        }
        let ws_root = PathBuf::from(&ws_rec.root_path);
        let jail = match WorkspaceJail::new(ws_root, self.forbidden_roots()) {
            Ok(j) => j,
            Err(e) => return error_envelope(req_id, "SANDBOX_ERROR", e.to_string(), false),
        };
        let canonical = match jail.resolve_in_workspace(Path::new(&req.relative_path)) {
            Ok(p) => p,
            Err(e) => return error_envelope(req_id, "SANDBOX_ERROR", e.to_string(), false),
        };
        let range = if req.start_line > 0 || req.limit_lines > 0 {
            Some(LineRange {
                start_line: (req.start_line as usize).max(1),
                limit_lines: if req.limit_lines == 0 {
                    500
                } else {
                    req.limit_lines as usize
                },
            })
        } else {
            None
        };

        match backend.read_file(&canonical, range).await {
            Ok(slice) => ServerEnvelope {
                request_id: req_id,
                payload: Some(server_envelope::Payload::FileRead(FileReadResponse {
                    relative_path: req.relative_path,
                    content: slice.content,
                    total_lines: slice.total_lines as u32,
                    sha256: slice.sha256,
                })),
            },
            Err(e) => error_envelope(req_id, "IO_ERROR", e.to_string(), false),
        }
    }

    async fn handle_file_write(&self, req_id: u64, req: FileWriteRequest) -> ServerEnvelope {
        let (ws_rec, backend) = match self.resolve_workspace_backend(&req.workspace_id) {
            Ok(pair) => pair,
            Err(e) => return error_envelope(req_id, "NOT_FOUND", e, false),
        };
        // BUG-3 (I-5): a workspace without LOCAL_FS (RemoteSsh) is served via WorkspaceFs (SFTP),
        // never via the local placeholder disk.
        if !backend
            .capabilities()
            .contains(ac_backend::Capabilities::LOCAL_FS)
        {
            let fs = backend.workspace_fs(&ac_backend::WorkspaceRef::new(
                ws_rec.id.clone(),
                PathBuf::from(&ws_rec.root_path),
            ));
            return Self::file_write_via_workspace_fs(req_id, fs, req).await;
        }
        let ws_root = PathBuf::from(&ws_rec.root_path);
        let jail = match WorkspaceJail::new(ws_root, self.forbidden_roots()) {
            Ok(j) => j,
            Err(e) => return error_envelope(req_id, "SANDBOX_ERROR", e.to_string(), false),
        };
        let canonical = match jail.resolve_in_workspace(Path::new(&req.relative_path)) {
            Ok(p) => p,
            Err(e) => return error_envelope(req_id, "SANDBOX_ERROR", e.to_string(), false),
        };

        let bytes = req.content.as_bytes();
        let digest = hex::encode(Sha256::digest(bytes));
        match backend.write_file(&canonical, bytes).await {
            Ok(()) => ServerEnvelope {
                request_id: req_id,
                payload: Some(server_envelope::Payload::FileWrite(FileWriteResponse {
                    relative_path: req.relative_path,
                    bytes_written: bytes.len() as u64,
                    sha256: digest,
                })),
            },
            Err(e) => error_envelope(req_id, "IO_ERROR", e.to_string(), false),
        }
    }

    /// BUG-3 (I-5): `FileRead` for a workspace without LOCAL_FS goes through `WorkspaceFs` (SFTP).
    /// `WsPath::parse` rejects `..` escapes and absolute paths (I-6).
    async fn file_read_via_workspace_fs(
        req_id: u64,
        fs: std::sync::Arc<dyn ac_backend::WorkspaceFs>,
        req: FileReadRequest,
    ) -> ServerEnvelope {
        let wp = match ac_backend::WsPath::parse(&req.relative_path.replace('\\', "/")) {
            Ok(p) => p,
            Err(e) => return error_envelope(req_id, "SANDBOX_ERROR", e.to_string(), false),
        };
        let range = if req.start_line > 0 || req.limit_lines > 0 {
            Some(LineRange {
                start_line: (req.start_line as usize).max(1),
                limit_lines: if req.limit_lines == 0 {
                    500
                } else {
                    req.limit_lines as usize
                },
            })
        } else {
            None
        };
        match fs.read(&wp).await {
            Ok(bytes) => {
                let slice = ac_backend::FileSlice::from_bytes(&bytes, range);
                ServerEnvelope {
                    request_id: req_id,
                    payload: Some(server_envelope::Payload::FileRead(FileReadResponse {
                        relative_path: req.relative_path,
                        content: slice.content,
                        total_lines: slice.total_lines as u32,
                        sha256: slice.sha256,
                    })),
                }
            }
            Err(e) => error_envelope(req_id, "IO_ERROR", e.to_string(), false),
        }
    }

    /// BUG-3 (I-5): `FileWrite` for a workspace without LOCAL_FS goes through `WorkspaceFs` (SFTP).
    async fn file_write_via_workspace_fs(
        req_id: u64,
        fs: std::sync::Arc<dyn ac_backend::WorkspaceFs>,
        req: FileWriteRequest,
    ) -> ServerEnvelope {
        let wp = match ac_backend::WsPath::parse(&req.relative_path.replace('\\', "/")) {
            Ok(p) => p,
            Err(e) => return error_envelope(req_id, "SANDBOX_ERROR", e.to_string(), false),
        };
        let bytes = req.content.as_bytes();
        let digest = hex::encode(Sha256::digest(bytes));
        match fs.write_atomic(&wp, bytes).await {
            Ok(()) => ServerEnvelope {
                request_id: req_id,
                payload: Some(server_envelope::Payload::FileWrite(FileWriteResponse {
                    relative_path: req.relative_path,
                    bytes_written: bytes.len() as u64,
                    sha256: digest,
                })),
            },
            Err(e) => error_envelope(req_id, "IO_ERROR", e.to_string(), false),
        }
    }

    fn handle_preview_console(&self, req_id: u64, req: PreviewConsoleEvent) -> ServerEnvelope {
        self.preview_store.push(
            &req.workspace_id,
            PreviewConsoleEntry {
                level: req.level,
                message: req.message,
                source_url: req.source_url,
                line_number: req.line_number,
                timestamp_ms: req.timestamp_ms,
            },
        );
        ack_envelope(req_id, true, "console event recorded")
    }

    fn handle_preview_screenshot_reply(
        &self,
        req_id: u64,
        req: PreviewScreenshotReply,
    ) -> ServerEnvelope {
        if let Ok(mut waiters) = self.screenshot_waiters.lock() {
            if let Some(tx) = waiters.remove(&req.request_id) {
                let _ = tx.send(req.clone());
            }
        }
        if let Ok(mut cache) = self.last_screenshots.lock() {
            if cache.len() >= 4 {
                cache.clear();
            }
            cache.insert(req.request_id.clone(), req);
        }
        ack_envelope(req_id, true, "screenshot reply accepted")
    }

    fn handle_slash_command_list(
        &self,
        req_id: u64,
        req: SlashCommandListRequest,
    ) -> ServerEnvelope {
        let ws_root = match self.resolve_workspace_root(&req.workspace_id) {
            Ok(p) => p,
            Err(e) => return error_envelope(req_id, "NOT_FOUND", e, false),
        };
        let reg = SlashCommandRegistry::new();
        let commands: Vec<SlashCommandInfo> = reg
            .list_all(&ws_root)
            .into_iter()
            .map(|c| SlashCommandInfo {
                name: c.name,
                description: c.description,
                source: c.source,
            })
            .collect();
        ServerEnvelope {
            request_id: req_id,
            payload: Some(server_envelope::Payload::SlashCommandList(
                SlashCommandListResponse { commands },
            )),
        }
    }

    fn handle_skill_list(&self, req_id: u64, req: SkillListRequest) -> ServerEnvelope {
        let ws_root = match self.resolve_workspace_root(&req.workspace_id) {
            Ok(p) => p,
            Err(e) => return error_envelope(req_id, "NOT_FOUND", e, false),
        };
        let user_root = std::env::var_os("ANDROIDCODE_HOME").map(PathBuf::from);
        let extra_dirs =
            PluginRegistry::discover(&ws_root, user_root.as_deref()).plugin_skill_dirs();
        let skills: Vec<SkillInfo> = scan_skills_with_extra_dirs(&ws_root, &extra_dirs)
            .into_iter()
            .map(|s| SkillInfo {
                name: s.name,
                description: s.description,
                path: s.relative_path,
                active: s.active,
            })
            .collect();
        ServerEnvelope {
            request_id: req_id,
            payload: Some(server_envelope::Payload::SkillList(SkillListResponse {
                skills,
            })),
        }
    }

    fn handle_memory_query(&self, req_id: u64, req: MemoryQueryRequest) -> ServerEnvelope {
        self.memory_store.hydrate_workspace(&req.workspace_id);
        let limit = if req.limit == 0 {
            20
        } else {
            req.limit as usize
        };
        let entries: Vec<MemoryEntry> = self
            .memory_store
            .query(&req.workspace_id, &req.query, limit)
            .into_iter()
            .map(|m| MemoryEntry {
                id: m.id,
                workspace_id: m.workspace_id,
                category: m.category,
                title: m.title,
                content: m.content,
                updated_at_ms: m.updated_at_ms,
            })
            .collect();
        ServerEnvelope {
            request_id: req_id,
            payload: Some(server_envelope::Payload::MemoryQuery(MemoryQueryResponse {
                entries,
            })),
        }
    }

    fn handle_memory_upsert(&self, req_id: u64, req: MemoryUpsertRequest) -> ServerEnvelope {
        let Some(entry) = req.entry else {
            return error_envelope(req_id, "INVALID_ARGUMENT", "memory entry required", false);
        };
        let id = if entry.id.trim().is_empty() {
            None
        } else {
            Some(entry.id)
        };
        let ts = if entry.updated_at_ms == 0 {
            None
        } else {
            Some(entry.updated_at_ms)
        };
        let outcome = self.memory_store.upsert(
            id,
            &entry.workspace_id,
            &entry.category,
            &entry.title,
            &entry.content,
            ts,
        );
        ack_envelope(req_id, true, outcome.item.id)
    }

    async fn handle_mcp_server_list(
        &self,
        req_id: u64,
        req: McpServerListRequest,
    ) -> ServerEnvelope {
        let records = match self.storage.list_mcp_servers(&req.workspace_id) {
            Ok(r) => r,
            Err(e) => return error_envelope(req_id, "STORAGE_ERROR", e.to_string(), false),
        };

        let mut servers = Vec::with_capacity(records.len());
        for r in records {
            let args: Vec<String> = serde_json::from_str(&r.args_json).unwrap_or_default();
            let status = self
                .mcp_manager
                .status(&r.id)
                .await
                .map(|s| s.as_str().to_string())
                .unwrap_or_else(|| {
                    if r.enabled {
                        "disconnected".to_string()
                    } else {
                        "disabled".to_string()
                    }
                });
            servers.push(McpServerConfig {
                id: r.id,
                name: r.name,
                transport: r.transport,
                command_or_url: r.command_or_url,
                args,
                enabled: r.enabled,
                status,
            });
        }

        ServerEnvelope {
            request_id: req_id,
            payload: Some(server_envelope::Payload::McpServerList(
                McpServerListResponse { servers },
            )),
        }
    }

    /// Persists an MCP server record while preserving any existing `env` & `headers` stored in
    /// SQLite unless explicitly overridden, and registers the merged config on `McpClientManager`.
    #[allow(clippy::too_many_arguments)]
    pub async fn upsert_mcp_server_with_env_headers(
        &self,
        workspace_id: &str,
        id: Option<&str>,
        name: String,
        transport: McpTransportKind,
        command_or_url: String,
        args: Vec<String>,
        enabled: bool,
        env_override: Option<BTreeMap<String, String>>,
        headers_override: Option<BTreeMap<String, String>>,
    ) -> Result<String, String> {
        let ws_id = if workspace_id.trim().is_empty() {
            "*".to_string()
        } else {
            workspace_id.trim().to_string()
        };
        let resolved_id = match id.map(str::trim).filter(|s| !s.is_empty()) {
            Some(existing) => existing.to_string(),
            None => self
                .storage
                .list_all_mcp_servers()
                .ok()
                .and_then(|rows| {
                    rows.into_iter()
                        .find(|r| r.name.eq_ignore_ascii_case(name.trim()))
                        .map(|r| r.id)
                })
                .unwrap_or_else(|| {
                    let slug = slugify_mcp_id(&name);
                    if slug.is_empty() {
                        Storage::new_id()
                    } else {
                        slug
                    }
                }),
        };

        // Load existing persisted env & headers so updates never wipe them.
        let (existing_env, existing_headers) = self
            .storage
            .list_mcp_servers(&ws_id)
            .ok()
            .and_then(|rows| rows.into_iter().find(|r| r.id == resolved_id))
            .map(|existing| parse_mcp_env_and_headers(&existing.env_json))
            .unwrap_or_default();

        let final_env = env_override.unwrap_or(existing_env);
        let final_headers = headers_override.unwrap_or(existing_headers);

        let args_json = serde_json::to_string(&args).unwrap_or_else(|_| "[]".into());
        let env_json = serialize_mcp_env_and_headers(&final_env, &final_headers);
        let rec = McpServerRecord {
            id: resolved_id.clone(),
            workspace_id: ws_id,
            name: name.clone(),
            transport: transport.as_str().to_string(),
            command_or_url: command_or_url.clone(),
            args_json,
            env_json,
            enabled,
            updated_at_ms: Utc::now().timestamp_millis(),
        };

        self.storage
            .upsert_mcp_server(&rec)
            .map_err(|e| e.to_string())?;

        self.mcp_manager
            .register_server(McpServerSpec {
                id: resolved_id.clone(),
                name,
                transport,
                command_or_url,
                args,
                env: final_env,
                headers: final_headers,
                enabled,
            })
            .await;

        Ok(resolved_id)
    }

    async fn handle_mcp_server_upsert(
        &self,
        req_id: u64,
        req: McpServerUpsertRequest,
    ) -> ServerEnvelope {
        let Some(srv) = req.server else {
            return error_envelope(req_id, "INVALID_ARGUMENT", "server config required", false);
        };
        let transport = match McpTransportKind::parse(&srv.transport) {
            Ok(t) => t,
            Err(e) => return error_envelope(req_id, "INVALID_ARGUMENT", e.to_string(), false),
        };
        match self
            .upsert_mcp_server_with_env_headers(
                &req.workspace_id,
                Some(srv.id.as_str()),
                srv.name,
                transport,
                srv.command_or_url,
                srv.args,
                srv.enabled,
                None,
                None,
            )
            .await
        {
            Ok(id) => ack_envelope(req_id, true, id),
            Err(e) => error_envelope(req_id, "STORAGE_ERROR", e, false),
        }
    }

    async fn handle_session_compact(
        &self,
        req_id: u64,
        req: SessionCompactRequest,
    ) -> ServerEnvelope {
        let handle = match self.ensure_session_handle(&req.session_id).await {
            Ok(h) => h,
            Err(e) => return error_envelope(req_id, "NOT_FOUND", e, false),
        };
        match handle.compact(req.force).await {
            Ok(()) => ack_envelope(req_id, true, "compaction scheduled"),
            Err(e) => error_envelope(req_id, "COMPACT_ERROR", e, true),
        }
    }

    async fn handle_goal_start(&self, req_id: u64, req: GoalStartRequest) -> ServerEnvelope {
        let handle = match self.ensure_session_handle(&req.session_id).await {
            Ok(h) => h,
            Err(e) => return error_envelope(req_id, "NOT_FOUND", e, false),
        };
        let cfg = GoalConfig {
            objective: req.objective,
            verification_commands: req.verification_commands,
            max_iterations: req.max_iterations,
            max_token_budget: req.max_token_budget,
        };
        match handle.start_goal(cfg).await {
            Ok(()) => ack_envelope(req_id, true, "goal started"),
            Err(e) => error_envelope(req_id, "GOAL_ERROR", e, true),
        }
    }

    /// Gracefully shuts down and evicts all cached `SessionHandle`s so updated plugins, skills,
    /// or MCP server configurations take effect immediately on the next prompt turn.
    pub async fn evict_all_session_handles(&self) {
        let handles: Vec<SessionHandle> = {
            let mut guard = self.sessions.write().await;
            guard.drain().map(|(_, h)| h).collect()
        };
        for handle in handles {
            handle.shutdown().await;
        }
    }

    /// Computes effective extra skill directories (`user_skills_dir` + enabled installed
    /// marketplace plugin skill dirs) and disabled skill names (lowercased, combining
    /// `skills_state.json` + skills belonging to disabled built-in or installed plugins).
    pub(crate) fn effective_skill_overrides(
        &self,
        workspace_root: &Path,
    ) -> (Vec<PathBuf>, BTreeSet<String>) {
        let mut extra_dirs: Vec<PathBuf> = Vec::new();
        let user_skills_dir = self.zcode_state.user_skills_dir();
        if user_skills_dir.is_dir() {
            extra_dirs.push(user_skills_dir);
        }

        let plugins_state_path = self.zcode_state.plugins_state_path();
        let plugin_overrides =
            crate::zcode_bridge_adapter::ZCodeBridgeState::load_bool_map(&plugins_state_path);
        let files_dir = plugins_state_path
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| self.paths.files_dir.clone());
        let store = crate::plugin_marketplace::PluginMarketplaceStore::new(&files_dir);

        for (_rec, dirs) in store.enabled_installed_plugins_with_skill_dirs(&plugin_overrides) {
            for dir in dirs {
                if !extra_dirs.iter().any(|existing| existing == &dir) {
                    extra_dirs.push(dir);
                }
            }
        }

        let mut disabled: BTreeSet<String> = BTreeSet::new();
        let skill_overrides = crate::zcode_bridge_adapter::ZCodeBridgeState::load_bool_map(
            &self.zcode_state.skills_state_path(),
        );
        for (name, enabled) in &skill_overrides {
            if !enabled {
                disabled.insert(name.trim().to_ascii_lowercase());
            }
        }

        let user_root = std::env::var_os("ANDROIDCODE_HOME").map(PathBuf::from);
        let registry = PluginRegistry::discover(workspace_root, user_root.as_deref());
        for plugin in registry.plugins() {
            let slug = crate::plugin_marketplace::builtin_slug(&plugin.id);
            if slug == "safety-core" {
                continue;
            }
            let canonical_id = format!(
                "{slug}@{}",
                crate::plugin_marketplace::OFFICIAL_MARKETPLACE_ID
            );
            let enabled = plugin_overrides
                .get(&canonical_id)
                .or_else(|| plugin_overrides.get(&plugin.id))
                .or_else(|| plugin_overrides.get(slug))
                .copied()
                .unwrap_or(plugin.enabled);
            if !enabled {
                for bundled_skill in &plugin.bundled_skills {
                    disabled.insert(bundled_skill.trim().to_ascii_lowercase());
                }
            }
        }

        for skill_name in store.disabled_installed_plugin_skill_names(&plugin_overrides) {
            disabled.insert(skill_name);
        }

        (extra_dirs, disabled)
    }

    /// Composes the effective base system prompt incorporating `<files_dir>/AGENTS.md`
    /// (`Settings -> Personalization`) and the active `outputStyle`.
    pub fn compose_personalized_system_prompt(&self) -> String {
        let mut parts = vec![SessionConfig::default_system_prompt()];

        let agents_md_path = self.paths.files_dir.join("AGENTS.md");
        if let Ok(raw) = std::fs::read_to_string(&agents_md_path) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                let safe = ac_sandbox::neutralize_prompt_injection_markers(
                    &trimmed.chars().take(32_000).collect::<String>(),
                );
                parts.push(format!("<user_instructions>\n{safe}\n</user_instructions>"));
            }
        }

        let settings = self.zcode_state.load_settings();
        let style_id = settings
            .get("outputStyle")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .unwrap_or("default");
        match style_id {
            "" | "default" => {}
            "explanatory" => {
                parts.push(
                    "<output_style name=\"explanatory\">\n\
                     Provide clear step-by-step rationale, architectural context, and concise \
                     trade-off notes alongside your engineering answers.\n\
                     </output_style>"
                        .to_string(),
                );
            }
            "learning" => {
                parts.push(
                    "<output_style name=\"learning\">\n\
                     Adopt an interactive mentorship style: highlight key concepts, explain why \
                     each step works, and guide the user clearly.\n\
                     </output_style>"
                        .to_string(),
                );
            }
            custom_id => {
                let custom_path = self
                    .paths
                    .files_dir
                    .join("output-styles")
                    .join(format!("{}.md", slugify(custom_id)));
                if let Ok(raw) = std::fs::read_to_string(&custom_path) {
                    let trimmed = raw.trim();
                    if !trimmed.is_empty() {
                        let safe = ac_sandbox::neutralize_prompt_injection_markers(
                            &trimmed.chars().take(8_000).collect::<String>(),
                        );
                        parts.push(format!(
                            "<output_style name=\"{custom_id}\">\n{safe}\n</output_style>"
                        ));
                    }
                }
            }
        }

        parts.join("\n\n")
    }

    /// Computes live `SessionRuntimeOverrides` from persisted user settings for custom commands,
    /// custom/built-in subagents, and user command hooks.
    pub fn effective_runtime_overrides(&self) -> SessionRuntimeOverrides {
        use crate::zcode_bridge_adapter::ZCodeBridgeState;

        let mut extra_command_dirs = Vec::new();
        let user_commands_dir = self.zcode_state.user_commands_dir();
        if user_commands_dir.is_dir() {
            extra_command_dirs.push(user_commands_dir);
        }

        let mut disabled_commands = BTreeSet::new();
        let cmd_overrides =
            ZCodeBridgeState::load_bool_map(&self.zcode_state.commands_state_path());
        for (k, enabled) in cmd_overrides {
            if !enabled {
                let norm = k.trim().trim_start_matches('/').to_ascii_lowercase();
                if !norm.is_empty() {
                    if let Some((_, tail)) = norm.rsplit_once(':') {
                        if !tail.is_empty() {
                            disabled_commands.insert(tail.to_string());
                        }
                    }
                    disabled_commands.insert(norm);
                }
            }
        }

        let mut extra_agent_dirs = Vec::new();
        let user_agents_dir = self.zcode_state.user_agents_dir();
        if user_agents_dir.is_dir() {
            extra_agent_dirs.push(user_agents_dir);
        }

        let mut disabled_subagents = BTreeSet::new();
        let mut subagent_model_overrides = BTreeMap::new();
        let sub_state = ZCodeBridgeState::load_json_file(&self.zcode_state.subagents_state_path());
        if let Some(enabled_map) = sub_state
            .get("enabled")
            .and_then(serde_json::Value::as_object)
        {
            for (k, v) in enabled_map {
                if v.as_bool() == Some(false) {
                    let norm = k.trim().to_ascii_lowercase();
                    if !norm.is_empty() {
                        if let Some((_, tail)) = norm.rsplit_once(':') {
                            if !tail.is_empty() {
                                disabled_subagents.insert(tail.to_string());
                            }
                        }
                        disabled_subagents.insert(norm);
                    }
                }
            }
        }
        let inherit_set: BTreeSet<String> = sub_state
            .get("builtInInheritParent")
            .and_then(serde_json::Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(|s| s.trim().to_ascii_lowercase())
                    .collect()
            })
            .unwrap_or_default();
        if let Some(ov_map) = sub_state
            .get("builtInModelOverrides")
            .and_then(serde_json::Value::as_object)
        {
            for (agent_name, sel) in ov_map {
                let norm = agent_name.trim().to_ascii_lowercase();
                if inherit_set.contains(&norm) {
                    continue;
                }
                if let Some(model_id) = sel
                    .get("modelId")
                    .or_else(|| sel.get("model"))
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    subagent_model_overrides.insert(norm, model_id.to_string());
                }
            }
        }
        if let Some(ov_map) = sub_state
            .get("pluginModelOverrides")
            .and_then(serde_json::Value::as_object)
        {
            for (agent_id, sel) in ov_map {
                if let Some(model_id) = sel
                    .get("modelId")
                    .or_else(|| sel.get("model"))
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let norm = agent_id.trim().to_ascii_lowercase();
                    if let Some((_, tail)) = norm.rsplit_once(':') {
                        if !tail.is_empty() {
                            subagent_model_overrides.insert(tail.to_string(), model_id.to_string());
                        }
                    }
                    subagent_model_overrides.insert(norm, model_id.to_string());
                }
            }
        }

        let hooks_json = ZCodeBridgeState::load_json_file(&self.zcode_state.hooks_state_path());
        let settings_json = self.zcode_state.load_settings();
        let user_hooks_enabled = hooks_json
            .get("hooksEnabled")
            .and_then(serde_json::Value::as_bool)
            .or_else(|| {
                settings_json
                    .get("hooksEnabled")
                    .and_then(serde_json::Value::as_bool)
            })
            .unwrap_or(true);
        let user_command_hooks: Vec<UserCommandHook> = hooks_json
            .get("hooks")
            .and_then(serde_json::Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(UserCommandHook::from_bridge_json)
                    .collect()
            })
            .unwrap_or_default();

        SessionRuntimeOverrides {
            extra_command_dirs,
            disabled_commands,
            extra_agent_dirs,
            disabled_subagents,
            subagent_model_overrides,
            user_hooks_enabled,
            user_command_hooks,
        }
    }

    /// Synchronizes all persisted MCP server definitions from SQLite (`mcp_servers`),
    /// `mcp_state.json`, and enabled installed marketplace plugins into `self.mcp_manager`.
    pub async fn sync_persisted_mcp_servers(&self, workspace_id: Option<&str>) {
        let mcp_state = self.zcode_state.load_mcp_state();

        for deleted in &mcp_state.deleted_names {
            let _ = self.mcp_manager.unregister_server(deleted).await;
            let _ = self.storage.delete_mcp_server(deleted);
        }

        let sql_records = match workspace_id.map(str::trim).filter(|s| !s.is_empty()) {
            Some(ws_id) => self.storage.list_mcp_servers(ws_id).unwrap_or_default(),
            None => self.storage.list_all_mcp_servers().unwrap_or_default(),
        };

        let mut registered_names: BTreeSet<String> = BTreeSet::new();
        for rec in sql_records {
            let norm = rec.name.trim().to_ascii_lowercase();
            if norm.is_empty() || mcp_state.deleted_names.contains(&norm) {
                continue;
            }
            registered_names.insert(norm);
            let persisted = mcp_state
                .servers
                .values()
                .find(|e| e.name.eq_ignore_ascii_case(&rec.name));
            let enabled = persisted.map(|e| e.enabled).unwrap_or(rec.enabled);
            let Ok(transport) = McpTransportKind::parse(&rec.transport) else {
                continue;
            };
            let args: Vec<String> = serde_json::from_str(&rec.args_json).unwrap_or_default();
            let (env, headers) = parse_mcp_env_and_headers(&rec.env_json);
            self.mcp_manager
                .register_server(McpServerSpec {
                    id: rec.id,
                    name: rec.name,
                    transport,
                    command_or_url: rec.command_or_url,
                    args,
                    env,
                    headers,
                    enabled,
                })
                .await;
        }

        let target_ws_id = workspace_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("*");
        for entry in mcp_state.servers.values() {
            let norm = entry.name.trim().to_ascii_lowercase();
            if norm.is_empty()
                || mcp_state.deleted_names.contains(&norm)
                || !registered_names.insert(norm)
            {
                continue;
            }
            let Some(spec) = mcp_spec_from_json_entry(&entry.name, &entry.config, entry.enabled)
            else {
                continue;
            };
            let _ = self
                .upsert_mcp_server_with_env_headers(
                    target_ws_id,
                    Some(&spec.id),
                    spec.name,
                    spec.transport,
                    spec.command_or_url,
                    spec.args,
                    spec.enabled,
                    Some(spec.env),
                    Some(spec.headers),
                )
                .await;
        }

        // Also register MCP servers declared by enabled installed marketplace plugins.
        let plugins_state_path = self.zcode_state.plugins_state_path();
        let plugin_overrides =
            crate::zcode_bridge_adapter::ZCodeBridgeState::load_bool_map(&plugins_state_path);
        let files_dir = plugins_state_path
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| self.paths.files_dir.clone());
        let store = crate::plugin_marketplace::PluginMarketplaceStore::new(&files_dir);
        for (_plugin_id, spec) in store.enabled_installed_plugin_mcp_specs(&plugin_overrides) {
            let norm = spec.name.trim().to_ascii_lowercase();
            if !mcp_state.deleted_names.contains(&norm) && registered_names.insert(norm) {
                self.mcp_manager.register_server(spec).await;
            }
        }
    }
}

pub(crate) fn slugify_mcp_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_sep = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if !prev_sep && !out.is_empty() {
            out.push('_');
            prev_sep = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

pub(crate) fn mcp_spec_from_json_entry(
    name: &str,
    cfg: &serde_json::Value,
    enabled: bool,
) -> Option<McpServerSpec> {
    let url = cfg.get("url").and_then(serde_json::Value::as_str);
    let command = cfg.get("command").and_then(serde_json::Value::as_str);
    let explicit_type = cfg
        .get("type")
        .or_else(|| cfg.get("transport"))
        .and_then(serde_json::Value::as_str);
    let transport_str = explicit_type.unwrap_or(if url.is_some() { "http" } else { "stdio" });
    let transport = McpTransportKind::parse(transport_str).ok()?;
    let command_or_url = match transport {
        McpTransportKind::StreamableHttp => url.or(command)?.trim().to_string(),
        McpTransportKind::Stdio => command.or(url)?.trim().to_string(),
    };
    if command_or_url.is_empty() {
        return None;
    }
    let args: Vec<String> = cfg
        .get("args")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(serde_json::Value::as_str)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();
    let env: BTreeMap<String, String> = cfg
        .get("env")
        .and_then(serde_json::Value::as_object)
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()
        })
        .unwrap_or_default();
    let headers: BTreeMap<String, String> = cfg
        .get("headers")
        .and_then(serde_json::Value::as_object)
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()
        })
        .unwrap_or_default();
    let slug = slugify_mcp_id(name);
    let id = if slug.is_empty() {
        name.trim().to_string()
    } else {
        slug
    };
    Some(McpServerSpec {
        id,
        name: name.trim().to_string(),
        transport,
        command_or_url,
        args,
        env,
        headers,
        enabled,
    })
}
