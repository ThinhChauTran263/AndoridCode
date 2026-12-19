//! Model OAuth & Quota Tracker orchestrator for `CoreDaemon`.
//!
//! Coordinates:
//! - 32 Model OAuth providers via `ac-ported-graphrag`
//! - Hardware Keystore encrypted credential bundles (`DeviceBridge::persist_secret`) + zeroized `SecretStore`
//! - Ephemeral & fixed-port loopback HTTP OAuth callback servers (RFC 8252 + AWS Quick 2-hop)
//! - Auto-refresh & per-provider dynamic transport auth (`ac_providers::CredentialResolver`)
//! - Automatic `provider_profiles` synchronization for chat model selection
//! - Live quota polling, SQLite cache, hidden quota rows, and bulk Turn-off-Empty / Turn-on-Available

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use ac_ported_graphrag::catalog::{all_providers, find_provider, OAuthProviderSpec};
use ac_ported_graphrag::crypto_auth::{parse_callback_params, DpopDeviceKey};
use ac_ported_graphrag::gated::quota_parsers::{is_quota_depleted, remaining_percentage_of_row};
use ac_ported_graphrag::oauth_flow::{
    build_kimi_headers, exchange_auth_callback, handle_aws_quick_discovery_hop, poll_device_flow,
    start_oauth_flow, validate_direct_credential, OAuthPollOutcome, OAuthStartOptions,
    OAuthTokenBundle, PendingOAuthSession,
};
use ac_ported_graphrag::quota_fetch::{
    fetch_provider_quota, CLAUDE_REFRESH_INTERVAL_MS, DEFAULT_REFRESH_INTERVAL_MS,
    DEPLETED_QUOTA_THRESHOLD,
};
use ac_ported_graphrag::token_refresh::{
    needs_refresh, refresh_copilot_token, refresh_provider_token, RefreshOutcome,
    TokenRefreshDeduplicator,
};
use ac_providers::{CredentialResolver, ProviderError, ResolvedOAuthCredential, SecretStore};
use ac_storage::{
    ModelOAuthConnectionRecord, ModelOAuthQuotaCacheRecord, ProviderProfileRecord, Storage,
};
use ac_tools::{DeviceBridge, UnavailableDeviceBridge};
use ac_zcode_bridge::{OAuthCallbackOutcome, RpcError, OAUTH_CALLBACK_PATH};
use chrono::Utc;
use serde_json::{json, Map, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Mutex, Semaphore};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::handlers::StoredModelJson;

const MAX_PENDING_SESSIONS: usize = 16;
const PENDING_SESSION_TTL_MS: i64 = 15 * 60 * 1000;
const LOOPBACK_READ_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_HTTP_HEADER_BYTES: usize = 16 * 1024;
const BULK_CONCURRENCY: usize = 4;

struct PendingSessionEntry {
    provider_id: String,
    state: String,
    expires_at_ms: i64,
    session: Mutex<PendingOAuthSession>,
    listener_cancel: Option<CancellationToken>,
    completed_connection_id: Mutex<Option<String>>,
    last_error: Mutex<Option<String>>,
    created_at_ms: i64,
}

pub struct ModelOAuthManager {
    storage: Storage,
    secrets: SecretStore,
    http: reqwest::Client,
    device_bridge: RwLock<Arc<dyn DeviceBridge>>,
    bridge_port: AtomicU16,
    refresh_dedup: TokenRefreshDeduplicator,
    pending: Mutex<HashMap<String, Arc<PendingSessionEntry>>>,
}

impl ModelOAuthManager {
    pub fn new(storage: Storage, secrets: SecretStore) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .timeout(Duration::from_secs(45))
            .use_rustls_tls()
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            storage,
            secrets,
            http,
            device_bridge: RwLock::new(Arc::new(UnavailableDeviceBridge)),
            bridge_port: AtomicU16::new(0),
            refresh_dedup: TokenRefreshDeduplicator::default(),
            pending: Mutex::new(HashMap::new()),
        }
    }

    pub fn set_device_bridge(&self, bridge: Arc<dyn DeviceBridge>) {
        if let Ok(mut guard) = self.device_bridge.write() {
            *guard = bridge;
        }
    }

    fn device_bridge(&self) -> Arc<dyn DeviceBridge> {
        self.device_bridge
            .read()
            .map(|g| Arc::clone(&*g))
            .unwrap_or_else(|_| Arc::new(UnavailableDeviceBridge))
    }

    pub fn set_bridge_port(&self, port: u16) {
        self.bridge_port.store(port, Ordering::Relaxed);
    }

    pub fn bundle_secret_ref(conn_id: &str) -> String {
        format!("model_oauth_bundle_{conn_id}")
    }

    pub fn token_secret_ref(conn_id: &str) -> String {
        format!("model_oauth_tok_{conn_id}")
    }

    pub fn provider_profile_id(conn_id: &str) -> String {
        format!("oauth_{conn_id}")
    }

    /// Rehydrates persisted Model OAuth connections into `SecretStore` bearer slots and
    /// synchronizes active `provider_profiles` after Android Keystore secrets are loaded.
    pub async fn rehydrate_from_storage(&self) {
        let Ok(conns) = self.storage.list_model_oauth_connections(None) else {
            return;
        };
        for conn in conns {
            if let Some(bundle) = self.load_bundle(&conn.id) {
                if let Some(spec) = find_provider(&conn.provider_id) {
                    let bearer = extract_active_bearer(spec, &bundle);
                    if !bearer.is_empty() {
                        self.secrets.put(&Self::token_secret_ref(&conn.id), bearer);
                    }
                    let _ = self.sync_provider_profile(&conn);
                }
            }
        }
    }

    fn load_bundle(&self, conn_id: &str) -> Option<OAuthTokenBundle> {
        let raw = self.secrets.get(&Self::bundle_secret_ref(conn_id))?;
        serde_json::from_str::<OAuthTokenBundle>(raw.as_str()).ok()
    }

    fn persist_bundle(
        &self,
        spec: &OAuthProviderSpec,
        conn_id: &str,
        bundle: &OAuthTokenBundle,
    ) -> Result<(), RpcError> {
        let bundle_json = serde_json::to_string(bundle)
            .map_err(|e| RpcError::internal(format!("serialize OAuth bundle: {e}")))?;
        let bundle_ref = Self::bundle_secret_ref(conn_id);
        let tok_ref = Self::token_secret_ref(conn_id);
        let active_bearer = extract_active_bearer(spec, bundle);

        self.secrets.put(&bundle_ref, bundle_json.clone());
        if !active_bearer.is_empty() {
            self.secrets.put(&tok_ref, active_bearer.clone());
        }

        let bridge = self.device_bridge();
        if !bridge.persist_secret(&bundle_ref, &bundle_json) {
            warn!(%conn_id, "Keystore persist_secret unavailable for OAuth bundle (kept in RAM)");
        }
        if !active_bearer.is_empty() && !bridge.persist_secret(&tok_ref, &active_bearer) {
            warn!(%conn_id, "Keystore persist_secret unavailable for OAuth bearer (kept in RAM)");
        }
        Ok(())
    }

    fn purge_secrets(&self, conn_id: &str) {
        let bundle_ref = Self::bundle_secret_ref(conn_id);
        let tok_ref = Self::token_secret_ref(conn_id);
        self.secrets.delete(&bundle_ref);
        self.secrets.delete(&tok_ref);
        let bridge = self.device_bridge();
        let _ = bridge.delete_persisted_secret(&bundle_ref);
        let _ = bridge.delete_persisted_secret(&tok_ref);
    }

    fn sync_provider_profile(&self, conn: &ModelOAuthConnectionRecord) -> Result<(), RpcError> {
        let Some(spec) = find_provider(&conn.provider_id) else {
            return Ok(());
        };
        let profile_id = Self::provider_profile_id(&conn.id);
        if !spec.supports_direct_chat_execution() {
            let _ = self.storage.delete_provider_profile(&profile_id);
            return Ok(());
        }

        let label = if !conn.display_name.trim().is_empty() {
            conn.display_name.trim()
        } else if !conn.email.trim().is_empty() {
            conn.email.trim()
        } else {
            spec.name.as_str()
        };
        let full_name = if label.eq_ignore_ascii_case(&spec.name) {
            spec.name.clone()
        } else {
            format!("{} ({label})", spec.name)
        };
        let display_name = truncate_chars(&full_name, 80);

        let api_format = match spec.api_format.as_str() {
            "anthropic_messages" => "anthropic_messages",
            "openai_responses" => "openai_responses",
            "gemini_generate" => "gemini_generate",
            _ => "openai_chat",
        };

        let mut base_url = spec.base_url.clone();
        if let Some(suffix) = spec.url_suffix.as_deref() {
            if !suffix.is_empty() && !base_url.contains(suffix) {
                base_url.push_str(suffix);
            }
        }

        let stored_models: Vec<StoredModelJson> = spec
            .models
            .iter()
            .map(|m| StoredModelJson {
                id: m.id.clone(),
                display_name: m.name.clone(),
                context_window: 200_000,
                max_output_tokens: 16_384,
                supports_vision: true,
                supports_tools: true,
                supports_reasoning: true,
                supports_prompt_cache: true,
                enabled: true,
                use_recommended_config: None,
                personal_config: None,
            })
            .collect();
        let models_json = serde_json::to_string(&stored_models).unwrap_or_else(|_| "[]".into());
        let extra_headers_json =
            serde_json::to_string(&spec.transport_headers).unwrap_or_else(|_| "{}".into());
        let extra_config_json = json!({
            "modelOAuthConnectionId": conn.id,
            "modelOAuthProviderId": conn.provider_id,
            "authType": conn.auth_type,
            "executionMode": spec.execution_mode,
        })
        .to_string();

        let existing_default = self
            .storage
            .list_provider_profiles()
            .ok()
            .and_then(|list| list.into_iter().find(|p| p.id == profile_id))
            .map(|p| p.is_default)
            .unwrap_or(false);

        let rec = ProviderProfileRecord {
            id: profile_id,
            preset_id: format!("oauth_{}", spec.id),
            display_name,
            provider_kind: "graphrag".to_string(),
            api_format: api_format.to_string(),
            base_url,
            auth_mode: "oauth_pkce".to_string(),
            credential_ref: Self::token_secret_ref(&conn.id),
            default_model: truncate_chars(&spec.default_model, 128),
            models_json,
            extra_headers_json,
            extra_config_json,
            enabled: conn.is_active,
            is_default: existing_default,
            updated_at_ms: Utc::now().timestamp_millis(),
        };
        self.storage
            .upsert_provider_profile(&rec)
            .map_err(|e| RpcError::internal(format!("sync OAuth provider profile: {e}")))?;
        Ok(())
    }

    async fn persist_completed_bundle(
        &self,
        spec: &OAuthProviderSpec,
        bundle: OAuthTokenBundle,
        explicit_display_name: Option<&str>,
    ) -> Result<ModelOAuthConnectionRecord, RpcError> {
        let now = Utc::now().timestamp_millis();
        let existing = self
            .storage
            .list_model_oauth_connections(Some(&spec.id))
            .map_err(|e| RpcError::internal(format!("list connections: {e}")))?;

        // Deduplicate by email or account_id if re-authenticating the same account
        let matched_existing = existing.iter().find(|c| {
            if let Some(ref em) = bundle.email {
                if !em.trim().is_empty() && c.email.eq_ignore_ascii_case(em.trim()) {
                    return true;
                }
            }
            if let Some(ref aid) = bundle.account_id {
                if !aid.trim().is_empty() && c.account_id == aid.trim() {
                    return true;
                }
            }
            false
        });

        let (conn_id, created_at_ms, priority) = if let Some(prev) = matched_existing {
            (prev.id.clone(), prev.created_at_ms, prev.priority)
        } else {
            let next_priority = existing
                .iter()
                .map(|c| c.priority)
                .max()
                .unwrap_or(0)
                .saturating_add(1);
            (format!("mo_{}", Uuid::new_v4().simple()), now, next_priority)
        };

        let email = bundle.email.clone().unwrap_or_default();
        let account_id = bundle.account_id.clone().unwrap_or_default();
        let plan = bundle.plan.clone().unwrap_or_default();
        let display_name = explicit_display_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| bundle.display_name.clone().filter(|s| !s.trim().is_empty()))
            .or_else(|| (!email.is_empty()).then(|| email.clone()))
            .or_else(|| {
                matched_existing
                    .map(|p| p.display_name.clone())
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or_else(|| format!("{} Account {}", spec.name, priority));

        let metadata_json =
            serde_json::to_string(&Value::Object(bundle.public_metadata.clone()))
                .unwrap_or_else(|_| "{}".to_string());

        self.persist_bundle(spec, &conn_id, &bundle)?;

        let rec = ModelOAuthConnectionRecord {
            id: conn_id.clone(),
            provider_id: spec.id.clone(),
            auth_type: bundle.auth_type.clone(),
            display_name,
            email,
            account_id,
            plan,
            credential_ref: Self::bundle_secret_ref(&conn_id),
            metadata_json,
            is_active: true,
            priority,
            test_status: "active".to_string(),
            last_error: String::new(),
            last_error_code: String::new(),
            last_error_type: String::new(),
            last_error_at_ms: None,
            expires_at_ms: bundle.expires_at_ms,
            last_tested_at_ms: Some(now),
            created_at_ms,
            updated_at_ms: now,
        };
        self.storage
            .upsert_model_oauth_connection(&rec)
            .map_err(|e| RpcError::internal(format!("save OAuth connection: {e}")))?;
        self.sync_provider_profile(&rec)?;
        info!(provider = %spec.id, conn_id = %rec.id, "Model OAuth connection saved");
        Ok(rec)
    }

    async fn prune_expired_sessions(&self) {
        let now = Utc::now().timestamp_millis();
        let mut map = self.pending.lock().await;
        let expired: Vec<String> = map
            .iter()
            .filter(|(_, e)| now - e.created_at_ms > PENDING_SESSION_TTL_MS || now > e.expires_at_ms)
            .map(|(k, _)| k.clone())
            .collect();
        for key in expired {
            if let Some(entry) = map.remove(&key) {
                if let Some(ref c) = entry.listener_cancel {
                    c.cancel();
                }
            }
        }
        while map.len() >= MAX_PENDING_SESSIONS {
            if let Some(oldest_key) = map
                .iter()
                .min_by_key(|(_, e)| e.created_at_ms)
                .map(|(k, _)| k.clone())
            {
                if let Some(entry) = map.remove(&oldest_key) {
                    if let Some(ref c) = entry.listener_cancel {
                        c.cancel();
                    }
                }
            } else {
                break;
            }
        }
    }

    // ------------------------------------------------------------------------
    // Public RPC Methods (`modelOAuth.*`)
    // ------------------------------------------------------------------------

    pub async fn list_providers(&self) -> Result<Value, RpcError> {
        let conns = self
            .storage
            .list_model_oauth_connections(None)
            .map_err(|e| RpcError::internal(format!("list connections: {e}")))?;
        let mut by_provider: HashMap<&str, Vec<&ModelOAuthConnectionRecord>> = HashMap::new();
        for c in &conns {
            by_provider.entry(c.provider_id.as_str()).or_default().push(c);
        }

        let mut providers_out = Vec::with_capacity(all_providers().len());
        let mut connected_providers_count = 0usize;
        let mut total_connections_count = 0usize;

        for spec in all_providers() {
            let list = by_provider
                .get(spec.id.as_str())
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let total = list.len();
            total_connections_count += total;
            let active = list.iter().filter(|c| c.is_active).count();
            let disabled = total.saturating_sub(active);
            let error_count = list
                .iter()
                .filter(|c| c.is_active && c.test_status == "error")
                .count();
            if active > 0 {
                connected_providers_count += 1;
            }
            let last_error_tag = list
                .iter()
                .find(|c| c.is_active && c.test_status == "error")
                .map(|c| {
                    if !c.last_error_code.is_empty() {
                        c.last_error_code.clone()
                    } else if !c.last_error_type.is_empty() {
                        c.last_error_type.clone()
                    } else {
                        "ERR".to_string()
                    }
                });

            let conn_summaries: Vec<Value> = list.iter().map(|c| self.connection_to_json(c)).collect();

            providers_out.push(json!({
                "id": spec.id,
                "alias": spec.alias,
                "name": spec.name,
                "color": spec.color,
                "textIcon": spec.text_icon,
                "iconFile": spec.icon_file,
                "category": spec.category,
                "priority": spec.priority,
                "flowType": spec.flow_type,
                "fixedPort": spec.fixed_port,
                "callbackPath": spec.callback_path,
                "authModes": spec.auth_modes,
                "hasFree": spec.has_free,
                "usageSupported": spec.usage_supported,
                "executionMode": spec.execution_mode,
                "supportsDirectChat": spec.supports_direct_chat_execution(),
                "apiFormat": spec.api_format,
                "defaultModel": spec.default_model,
                "models": spec.models,
                "totalCount": total,
                "activeCount": active,
                "disabledCount": disabled,
                "errorCount": error_count,
                "hasConnections": total > 0,
                "allDisabled": total > 0 && active == 0,
                "lastErrorTag": last_error_tag,
                "connections": conn_summaries,
            }));
        }

        Ok(json!({
            "totalProviders": providers_out.len(),
            "connectedProviders": connected_providers_count,
            "totalConnections": total_connections_count,
            "providers": providers_out,
        }))
    }

    pub async fn list_connections(&self, provider_id: Option<&str>) -> Result<Value, RpcError> {
        let normalized = provider_id.map(|p| {
            find_provider(p)
                .map(|s| s.id.as_str())
                .unwrap_or(p)
        });
        let conns = self
            .storage
            .list_model_oauth_connections(normalized)
            .map_err(|e| RpcError::internal(format!("list connections: {e}")))?;
        let out: Vec<Value> = conns.iter().map(|c| self.connection_to_json(c)).collect();
        Ok(json!({ "connections": out }))
    }

    pub async fn start_auth(self: &Arc<Self>, params: &Value) -> Result<Value, RpcError> {
        let provider_id = params
            .get("providerId")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::new("InvalidParams", "missing providerId"))?;
        let spec = find_provider(provider_id)
            .ok_or_else(|| RpcError::new("NotFound", format!("Unknown OAuth provider: {provider_id}")))?;

        let options: OAuthStartOptions = params
            .get("options")
            .cloned()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();

        self.prune_expired_sessions().await;

        let needs_loopback = matches!(
            spec.flow_type.as_str(),
            "pkce"
                | "pkce_fixed"
                | "pkce_dpop"
                | "rsa_native"
                | "x25519"
                | "aws_quick"
                | "trae_guidance"
                | "windsurf_firebase"
                | "cline_callback"
                | "kimchi_callback"
        ) && spec.id != "claude";

        let (redirect_uri, listener_opt) = if spec.id == "claude" {
            let fixed = spec
                .oauth_str("redirectUri")
                .unwrap_or("https://console.anthropic.com/oauth/code/callback")
                .to_string();
            (fixed, None)
        } else if needs_loopback {
            let bind_port = spec.fixed_port.unwrap_or(0);
            let listener = match TcpListener::bind(("127.0.0.1", bind_port)).await {
                Ok(l) => l,
                Err(e) if bind_port != 0 => {
                    warn!(provider = %spec.id, port = bind_port, %e, "fixed OAuth callback port busy, falling back to ephemeral loopback port");
                    TcpListener::bind(("127.0.0.1", 0)).await.map_err(|err| {
                        RpcError::internal(format!("bind loopback OAuth callback: {err}"))
                    })?
                }
                Err(e) => {
                    return Err(RpcError::internal(format!(
                        "bind loopback OAuth callback: {e}"
                    )));
                }
            };
            let actual_port = listener
                .local_addr()
                .map_err(|e| RpcError::internal(format!("loopback local_addr: {e}")))?
                .port();
            let host = if spec.id == "codex"
                || spec.id == "chatgpt-dynamic"
                || spec.id == "antigravity"
                || spec.id == "gemini-cli"
                || spec.id == "qoder"
                || spec.id == "qoder-cn"
            {
                "localhost"
            } else {
                "127.0.0.1"
            };
            let path = if spec.callback_path.starts_with('/') {
                spec.callback_path.as_str()
            } else {
                "/callback"
            };
            let uri = format!("http://{host}:{actual_port}{path}");
            (uri, Some(listener))
        } else {
            let port = self.bridge_port.load(Ordering::Relaxed);
            let uri = if port > 0 {
                format!("http://127.0.0.1:{port}{OAUTH_CALLBACK_PATH}")
            } else {
                "http://127.0.0.1:0/oauth/callback".to_string()
            };
            (uri, None)
        };

        let (start_result, pending_session) =
            start_oauth_flow(&self.http, spec, &redirect_uri, &options)
                .await
                .map_err(|e| RpcError::new("OAuthStartError", e))?;

        let session_id = pending_session.session_id.clone();
        let provider_id_entry = pending_session.provider_id.clone();
        let state_entry = pending_session.state.clone();
        let expires_at_entry = pending_session.expires_at_ms;
        let cancel_token = listener_opt.as_ref().map(|_| CancellationToken::new());
        let entry = Arc::new(PendingSessionEntry {
            provider_id: provider_id_entry,
            state: state_entry,
            expires_at_ms: expires_at_entry,
            session: Mutex::new(pending_session),
            listener_cancel: cancel_token.clone(),
            completed_connection_id: Mutex::new(None),
            last_error: Mutex::new(None),
            created_at_ms: Utc::now().timestamp_millis(),
        });

        self.pending
            .lock()
            .await
            .insert(session_id.clone(), Arc::clone(&entry));

        if let (Some(listener), Some(cancel)) = (listener_opt, cancel_token) {
            let mgr = Arc::clone(self);
            let entry_bg = Arc::clone(&entry);
            tokio::spawn(async move {
                mgr.run_loopback_listener(listener, entry_bg, cancel).await;
            });
        }

        serde_json::to_value(&start_result)
            .map_err(|e| RpcError::internal(format!("serialize start_result: {e}")))
    }

    pub async fn poll_auth(&self, session_id: &str) -> Result<Value, RpcError> {
        let entry = {
            let map = self.pending.lock().await;
            map.get(session_id).cloned()
        }
        .ok_or_else(|| RpcError::new("NotFound", "OAuth session not found or expired"))?;

        // 1. Check if temporary loopback callback server already completed the exchange
        if let Some(conn_id) = entry.completed_connection_id.lock().await.clone() {
            self.cleanup_session(session_id).await;
            if let Some(conn) = self
                .storage
                .get_model_oauth_connection(&conn_id)
                .map_err(|e| RpcError::internal(format!("load completed connection: {e}")))?
            {
                return Ok(json!({
                    "status": "completed",
                    "connection": self.connection_to_json(&conn),
                }));
            }
        }

        if let Some(err) = entry.last_error.lock().await.clone() {
            return Ok(json!({
                "status": "failed",
                "error": err,
            }));
        }

        if Utc::now().timestamp_millis() > entry.expires_at_ms {
            self.cleanup_session(session_id).await;
            return Ok(json!({
                "status": "failed",
                "error": "Authorization session expired. Please start again.",
            }));
        }

        // 2. For polling/device-code providers, actively poll the upstream provider
        let Some(spec) = find_provider(&entry.provider_id) else {
            return Err(RpcError::new("NotFound", "Provider no longer in catalog"));
        };
        let is_poll_flow = matches!(
            spec.flow_type.as_str(),
            "device_code"
                | "kiro_device"
                | "kilocode_device"
                | "codebuddy_state"
                | "glm_cli_poll"
                | "grok_cli_session"
                | "muse_poll"
                | "cursor_poll"
        );
        if !is_poll_flow {
            return Ok(json!({ "status": "pending", "slowDown": false }));
        }

        let poll_outcome = {
            let sess = entry.session.lock().await;
            poll_device_flow(&self.http, spec, &sess).await
        };
        match poll_outcome {
            OAuthPollOutcome::Pending { slow_down } => Ok(json!({
                "status": "pending",
                "slowDown": slow_down,
            })),
            OAuthPollOutcome::Completed(bundle) => {
                let conn = self.persist_completed_bundle(spec, *bundle, None).await?;
                self.cleanup_session(session_id).await;
                Ok(json!({
                    "status": "completed",
                    "connection": self.connection_to_json(&conn),
                }))
            }
            OAuthPollOutcome::Failed(err) => {
                self.cleanup_session(session_id).await;
                Ok(json!({
                    "status": "failed",
                    "error": err,
                }))
            }
        }
    }

    pub async fn complete_auth_manual(
        &self,
        session_id: &str,
        raw_input: &str,
    ) -> Result<Value, RpcError> {
        let entry = {
            let map = self.pending.lock().await;
            map.get(session_id).cloned()
        }
        .ok_or_else(|| RpcError::new("NotFound", "OAuth session not found or expired"))?;

        let Some(spec) = find_provider(&entry.provider_id) else {
            return Err(RpcError::new("NotFound", "Unknown OAuth provider"));
        };

        let bundle = {
            let sess = entry.session.lock().await;
            exchange_auth_callback(&self.http, spec, &sess, raw_input)
                .await
                .map_err(|e| RpcError::new("OAuthExchangeError", e))?
        };
        let conn = self.persist_completed_bundle(spec, bundle, None).await?;
        self.cleanup_session(session_id).await;

        Ok(json!({
            "status": "completed",
            "connection": self.connection_to_json(&conn),
        }))
    }

    pub async fn connect_direct(&self, params: &Value) -> Result<Value, RpcError> {
        let provider_id = params
            .get("providerId")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::new("InvalidParams", "missing providerId"))?;
        let spec = find_provider(provider_id)
            .ok_or_else(|| RpcError::new("NotFound", format!("Unknown OAuth provider: {provider_id}")))?;
        let auth_type = params
            .get("authType")
            .and_then(Value::as_str)
            .unwrap_or("apikey");
        let secret = params
            .get("secret")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::new("InvalidParams", "missing secret"))?;
        let display_name = params.get("displayName").and_then(Value::as_str);
        let email = params
            .get("email")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let mut extra_meta = params
            .get("metadata")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        if let Some(em) = email {
            extra_meta
                .entry("email".to_string())
                .or_insert_with(|| Value::String(em.to_string()));
        }

        let mut bundle =
            validate_direct_credential(&self.http, spec, auth_type, secret, &extra_meta)
                .await
                .map_err(|e| RpcError::new("DirectConnectError", e))?;
        if bundle.email.is_none() {
            bundle.email = email.map(str::to_string);
        }

        let conn = self
            .persist_completed_bundle(spec, bundle, display_name)
            .await?;
        Ok(json!({
            "connection": self.connection_to_json(&conn),
        }))
    }

    pub async fn cancel_auth(&self, session_id: &str) -> Result<Value, RpcError> {
        let removed = self.cleanup_session(session_id).await;
        Ok(json!({ "cancelled": removed }))
    }

    async fn cleanup_session(&self, session_id: &str) -> bool {
        let removed = self.pending.lock().await.remove(session_id);
        if let Some(entry) = removed {
            if let Some(ref c) = entry.listener_cancel {
                c.cancel();
            }
            true
        } else {
            false
        }
    }

    pub async fn update_connection(&self, params: &Value) -> Result<Value, RpcError> {
        let conn_id = params
            .get("connectionId")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::new("InvalidParams", "missing connectionId"))?;
        let mut conn = self
            .storage
            .get_model_oauth_connection(conn_id)
            .map_err(|e| RpcError::internal(format!("get connection: {e}")))?
            .ok_or_else(|| RpcError::new("NotFound", format!("Connection '{conn_id}' not found")))?;

        if let Some(name) = params.get("displayName").and_then(Value::as_str) {
            let trimmed = name.trim();
            if !trimmed.is_empty() {
                conn.display_name = truncate_chars(trimmed, 80);
            }
        }
        if let Some(active) = params.get("isActive").and_then(Value::as_bool) {
            conn.is_active = active;
        }
        if let Some(priority) = params.get("priority").and_then(Value::as_i64) {
            conn.priority = priority.max(1);
        }
        conn.updated_at_ms = Utc::now().timestamp_millis();

        self.storage
            .upsert_model_oauth_connection(&conn)
            .map_err(|e| RpcError::internal(format!("update connection: {e}")))?;
        self.sync_provider_profile(&conn)?;

        Ok(json!({ "connection": self.connection_to_json(&conn) }))
    }

    pub async fn toggle_provider(&self, provider_id: &str, active: bool) -> Result<Value, RpcError> {
        let norm = find_provider(provider_id)
            .map(|s| s.id.as_str())
            .unwrap_or(provider_id);
        let updated = self
            .storage
            .set_model_oauth_provider_active(norm, active)
            .map_err(|e| RpcError::internal(format!("toggle provider: {e}")))?;
        let conns = self
            .storage
            .list_model_oauth_connections(Some(norm))
            .map_err(|e| RpcError::internal(format!("list connections: {e}")))?;
        for c in &conns {
            let _ = self.sync_provider_profile(c);
        }
        Ok(json!({
            "providerId": norm,
            "active": active,
            "updatedCount": updated,
        }))
    }

    pub async fn delete_connection(&self, conn_id: &str) -> Result<Value, RpcError> {
        let deleted = self
            .storage
            .delete_model_oauth_connection(conn_id)
            .map_err(|e| RpcError::internal(format!("delete connection: {e}")))?;
        let _ = self
            .storage
            .delete_provider_profile(&Self::provider_profile_id(conn_id));
        self.purge_secrets(conn_id);
        Ok(json!({ "deleted": deleted, "connectionId": conn_id }))
    }

    pub async fn test_connection(&self, conn_id: &str) -> Result<Value, RpcError> {
        let started = Instant::now();
        let conn = self
            .storage
            .get_model_oauth_connection(conn_id)
            .map_err(|e| RpcError::internal(format!("get connection: {e}")))?
            .ok_or_else(|| RpcError::new("NotFound", format!("Connection '{conn_id}' not found")))?;
        let spec = find_provider(&conn.provider_id)
            .ok_or_else(|| RpcError::new("NotFound", "Unknown provider"))?;

        let (ok, message, error_code, error_type) = match self.ensure_fresh_bundle(spec, &conn).await
        {
            Err((msg, code, etype)) => (false, msg, code, etype),
            Ok(bundle) => {
                if spec.usage_supported {
                    let qr = fetch_provider_quota(&self.http, spec, &bundle).await;
                    let is_err_msg = qr.quotas.is_empty()
                        && qr
                            .message
                            .as_deref()
                            .map(|m| {
                                let l = m.to_ascii_lowercase();
                                l.contains("401")
                                    || l.contains("403")
                                    || l.contains("unauthorized")
                                    || l.contains("invalid")
                                    || l.contains("expired")
                                    || l.contains("failed")
                                    || l.contains("error")
                            })
                            .unwrap_or(false);
                    if is_err_msg {
                        let e = qr
                            .message
                            .unwrap_or_else(|| "Quota check failed".to_string());
                        let (code, etype) = classify_error_tag(&e);
                        (false, e, code, etype)
                    } else {
                        let payload_json = serde_json::to_string(&qr.quotas)
                            .unwrap_or_else(|_| "[]".to_string());
                        let interval = if spec.id == "claude" {
                            CLAUDE_REFRESH_INTERVAL_MS
                        } else {
                            DEFAULT_REFRESH_INTERVAL_MS
                        };
                        let _ = self.storage.upsert_model_oauth_quota_cache(
                            &ModelOAuthQuotaCacheRecord {
                                connection_id: conn.id.clone(),
                                provider_id: conn.provider_id.clone(),
                                plan: qr.plan.clone().unwrap_or_else(|| conn.plan.clone()),
                                payload_json,
                                message: qr.message.clone().unwrap_or_default(),
                                fetched_at_ms: qr.fetched_at_ms,
                                next_allowed_at_ms: qr.fetched_at_ms + interval,
                                error_message: String::new(),
                            },
                        );
                        (
                            true,
                            format!("Verified ({} quotas)", qr.quotas.len()),
                            String::new(),
                            String::new(),
                        )
                    }
                } else if let Some(val_url) = spec.validate_url.as_deref().or(spec.models_url.as_deref()) {
                    let bearer = extract_active_bearer(spec, &bundle);
                    match self
                        .http
                        .get(val_url)
                        .header("Authorization", format!("Bearer {bearer}"))
                        .header("Accept", "application/json")
                        .send()
                        .await
                    {
                        Ok(resp) if resp.status().is_success() => {
                            (true, "Connection verified".to_string(), String::new(), String::new())
                        }
                        Ok(resp) => {
                            let st = resp.status().as_u16();
                            (
                                false,
                                format!("HTTP {st} from {}", spec.name),
                                st.to_string(),
                                if st == 401 || st == 403 {
                                    "auth".to_string()
                                } else {
                                    "http".to_string()
                                },
                            )
                        }
                        Err(e) => (false, format!("Network error: {e}"), "NET".into(), "network".into()),
                    }
                } else if !bundle.access_token.trim().is_empty() {
                    (
                        true,
                        "Credential stored in Keystore".to_string(),
                        String::new(),
                        String::new(),
                    )
                } else {
                    (
                        false,
                        "Credential missing from Keystore — please reconnect".to_string(),
                        "MISSING".into(),
                        "auth".into(),
                    )
                }
            }
        };

        let now = Utc::now().timestamp_millis();
        let status = if ok { "active" } else { "error" };
        let last_err = if ok { "" } else { message.as_str() };
        let _ = self.storage.update_model_oauth_test_status(
            conn_id,
            status,
            last_err,
            &error_code,
            &error_type,
            now,
        );
        let updated = self
            .storage
            .get_model_oauth_connection(conn_id)
            .ok()
            .flatten()
            .unwrap_or(conn);

        Ok(json!({
            "ok": ok,
            "connectionId": conn_id,
            "providerId": updated.provider_id,
            "latencyMs": started.elapsed().as_millis() as u64,
            "message": message,
            "connection": self.connection_to_json(&updated),
        }))
    }

    pub async fn test_all(self: &Arc<Self>, provider_id: Option<&str>) -> Result<Value, RpcError> {
        let norm = provider_id.map(|p| {
            find_provider(p)
                .map(|s| s.id.as_str())
                .unwrap_or(p)
        });
        let conns = self
            .storage
            .list_model_oauth_connections(norm)
            .map_err(|e| RpcError::internal(format!("list connections: {e}")))?;
        let active_ids: Vec<String> = conns
            .into_iter()
            .filter(|c| c.is_active)
            .map(|c| c.id)
            .collect();

        let sem = Arc::new(Semaphore::new(BULK_CONCURRENCY));
        let mut handles = Vec::with_capacity(active_ids.len());
        for cid in active_ids {
            let mgr = Arc::clone(self);
            let permit_sem = Arc::clone(&sem);
            handles.push(tokio::spawn(async move {
                let _permit = permit_sem.acquire_owned().await;
                mgr.test_connection(&cid).await
            }));
        }

        let mut results = Vec::new();
        let mut passed = 0usize;
        let mut failed = 0usize;
        for h in handles {
            if let Ok(Ok(val)) = h.await {
                if val.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                    passed += 1;
                } else {
                    failed += 1;
                }
                results.push(val);
            } else {
                failed += 1;
            }
        }
        Ok(json!({
            "total": results.len(),
            "passed": passed,
            "failed": failed,
            "results": results,
        }))
    }

    pub async fn get_quotas(&self) -> Result<Value, RpcError> {
        let conns = self
            .storage
            .list_model_oauth_connections(None)
            .map_err(|e| RpcError::internal(format!("list connections: {e}")))?;
        let caches = self
            .storage
            .list_model_oauth_quota_caches()
            .map_err(|e| RpcError::internal(format!("list quota caches: {e}")))?;
        let hidden_pairs = self
            .storage
            .list_model_oauth_hidden_quotas()
            .map_err(|e| RpcError::internal(format!("list hidden quotas: {e}")))?;
        let prefs = self
            .storage
            .list_model_oauth_prefs()
            .map_err(|e| RpcError::internal(format!("list prefs: {e}")))?;

        let cache_map: HashMap<String, ModelOAuthQuotaCacheRecord> = caches
            .into_iter()
            .map(|c| (c.connection_id.clone(), c))
            .collect();
        let mut hidden_map: HashMap<String, Vec<String>> = HashMap::new();
        for (cid, qk) in hidden_pairs {
            hidden_map.entry(cid).or_default().push(qk);
        }

        let mut cards = Vec::with_capacity(conns.len());
        for conn in &conns {
            let spec = find_provider(&conn.provider_id);
            let cache = cache_map.get(&conn.id);
            let quotas: Vec<Value> = cache
                .and_then(|c| serde_json::from_str::<Vec<Value>>(&c.payload_json).ok())
                .unwrap_or_default();
            let hidden_keys = hidden_map.get(&conn.id).cloned().unwrap_or_default();
            let depleted = !quotas.is_empty() && is_quota_depleted(&quotas, DEPLETED_QUOTA_THRESHOLD);
            let min_remaining = quotas
                .iter()
                .filter(|r| !r.get("unlimited").and_then(Value::as_bool).unwrap_or(false))
                .map(remaining_percentage_of_row)
                .fold(f64::INFINITY, f64::min);

            cards.push(json!({
                "connectionId": conn.id,
                "providerId": conn.provider_id,
                "providerName": spec.map(|s| s.name.as_str()).unwrap_or(&conn.provider_id),
                "providerColor": spec.map(|s| s.color.as_str()).unwrap_or("#64748B"),
                "textIcon": spec.map(|s| s.text_icon.as_str()).unwrap_or("OA"),
                "iconFile": spec.and_then(|s| s.icon_file.as_deref()),
                "usageSupported": spec.map(|s| s.usage_supported).unwrap_or(false),
                "displayName": conn.display_name,
                "email": conn.email,
                "accountId": conn.account_id,
                "plan": cache.map(|c| c.plan.as_str()).filter(|s| !s.is_empty()).unwrap_or(&conn.plan),
                "isActive": conn.is_active,
                "testStatus": conn.test_status,
                "lastError": conn.last_error,
                "quotas": quotas,
                "hiddenQuotaKeys": hidden_keys,
                "message": cache.map(|c| c.message.as_str()).unwrap_or(""),
                "errorMessage": cache.map(|c| c.error_message.as_str()).unwrap_or(""),
                "fetchedAtMs": cache.map(|c| c.fetched_at_ms),
                "nextAllowedAtMs": cache.map(|c| c.next_allowed_at_ms),
                "isDepleted": depleted,
                "minRemainingPct": if min_remaining.is_finite() { Some(min_remaining) } else { None },
            }));
        }

        Ok(json!({
            "cards": cards,
            "prefs": prefs,
            "serverTimeMs": Utc::now().timestamp_millis(),
        }))
    }

    pub async fn refresh_quota(&self, conn_id: &str, force: bool) -> Result<Value, RpcError> {
        let conn = self
            .storage
            .get_model_oauth_connection(conn_id)
            .map_err(|e| RpcError::internal(format!("get connection: {e}")))?
            .ok_or_else(|| RpcError::new("NotFound", format!("Connection '{conn_id}' not found")))?;
        let spec = find_provider(&conn.provider_id)
            .ok_or_else(|| RpcError::new("NotFound", "Unknown provider"))?;

        let now = Utc::now().timestamp_millis();
        if !force {
            if let Ok(Some(cached)) = self.storage.get_model_oauth_quota_cache(conn_id) {
                if cached.next_allowed_at_ms > now && cached.error_message.is_empty() {
                    return Ok(json!({
                        "connectionId": conn_id,
                        "throttled": true,
                        "nextAllowedAtMs": cached.next_allowed_at_ms,
                    }));
                }
            }
        }

        let interval = if spec.id == "claude" {
            CLAUDE_REFRESH_INTERVAL_MS
        } else {
            DEFAULT_REFRESH_INTERVAL_MS
        };

        let bundle = match self.ensure_fresh_bundle(spec, &conn).await {
            Ok(b) => b,
            Err((msg, code, etype)) => {
                let _ = self
                    .storage
                    .update_model_oauth_test_status(conn_id, "error", &msg, &code, &etype, now);
                let _ = self
                    .storage
                    .upsert_model_oauth_quota_cache(&ModelOAuthQuotaCacheRecord {
                        connection_id: conn.id.clone(),
                        provider_id: conn.provider_id.clone(),
                        plan: conn.plan.clone(),
                        payload_json: "[]".to_string(),
                        message: String::new(),
                        fetched_at_ms: now,
                        next_allowed_at_ms: now + 30_000,
                        error_message: msg.clone(),
                    });
                return Ok(json!({ "connectionId": conn_id, "ok": false, "error": msg }));
            }
        };

        let qr = fetch_provider_quota(&self.http, spec, &bundle).await;
        let is_err_msg = qr.quotas.is_empty()
            && qr
                .message
                .as_deref()
                .map(|m| {
                    let l = m.to_ascii_lowercase();
                    l.contains("401")
                        || l.contains("403")
                        || l.contains("unauthorized")
                        || l.contains("expired")
                        || l.contains("failed")
                        || l.contains("error")
                })
                .unwrap_or(false);

        if !is_err_msg {
            let payload_json =
                serde_json::to_string(&qr.quotas).unwrap_or_else(|_| "[]".to_string());
            let resolved_plan = qr.plan.clone().unwrap_or_else(|| conn.plan.clone());
            let _ = self
                .storage
                .upsert_model_oauth_quota_cache(&ModelOAuthQuotaCacheRecord {
                    connection_id: conn.id.clone(),
                    provider_id: conn.provider_id.clone(),
                    plan: resolved_plan.clone(),
                    payload_json,
                    message: qr.message.clone().unwrap_or_default(),
                    fetched_at_ms: qr.fetched_at_ms,
                    next_allowed_at_ms: qr.fetched_at_ms + interval,
                    error_message: String::new(),
                });
            if !resolved_plan.is_empty() && resolved_plan != conn.plan {
                let mut updated = conn.clone();
                updated.plan = resolved_plan;
                updated.updated_at_ms = now;
                let _ = self.storage.upsert_model_oauth_connection(&updated);
            }
            let _ = self
                .storage
                .update_model_oauth_test_status(conn_id, "active", "", "", "", now);
            Ok(json!({
                "connectionId": conn_id,
                "ok": true,
                "plan": qr.plan,
                "quotas": qr.quotas,
                "message": qr.message,
                "fetchedAtMs": qr.fetched_at_ms,
            }))
        } else {
            let err = qr
                .message
                .unwrap_or_else(|| "Quota refresh failed".to_string());
            let (code, etype) = classify_error_tag(&err);
            let _ = self
                .storage
                .update_model_oauth_test_status(conn_id, "error", &err, &code, &etype, now);
            // Preserve existing cached rows if any so the UI doesn't flash empty on transient errors
            let existing_payload = self
                .storage
                .get_model_oauth_quota_cache(conn_id)
                .ok()
                .flatten()
                .map(|c| c.payload_json)
                .unwrap_or_else(|| "[]".to_string());
            let _ = self
                .storage
                .upsert_model_oauth_quota_cache(&ModelOAuthQuotaCacheRecord {
                    connection_id: conn.id.clone(),
                    provider_id: conn.provider_id.clone(),
                    plan: conn.plan.clone(),
                    payload_json: existing_payload,
                    message: String::new(),
                    fetched_at_ms: now,
                    next_allowed_at_ms: now + 30_000,
                    error_message: err.clone(),
                });
            Ok(json!({ "connectionId": conn_id, "ok": false, "error": err }))
        }
    }

    pub async fn refresh_all_quotas(self: &Arc<Self>, force: bool) -> Result<Value, RpcError> {
        let conns = self
            .storage
            .list_model_oauth_connections(None)
            .map_err(|e| RpcError::internal(format!("list connections: {e}")))?;
        let targets: Vec<String> = conns
            .into_iter()
            .filter(|c| {
                c.is_active
                    && find_provider(&c.provider_id)
                        .map(|s| s.usage_supported)
                        .unwrap_or(false)
            })
            .map(|c| c.id)
            .collect();

        let sem = Arc::new(Semaphore::new(BULK_CONCURRENCY));
        let mut handles = Vec::with_capacity(targets.len());
        for cid in targets {
            let mgr = Arc::clone(self);
            let permit_sem = Arc::clone(&sem);
            handles.push(tokio::spawn(async move {
                let _permit = permit_sem.acquire_owned().await;
                let _ = mgr.refresh_quota(&cid, force).await;
            }));
        }
        for h in handles {
            let _ = h.await;
        }
        self.get_quotas().await
    }

    pub async fn set_quota_visibility(
        &self,
        conn_id: &str,
        quota_key: &str,
        hidden: bool,
    ) -> Result<Value, RpcError> {
        self.storage
            .set_model_oauth_quota_hidden(conn_id, quota_key, hidden)
            .map_err(|e| RpcError::internal(format!("set quota visibility: {e}")))?;
        Ok(json!({
            "connectionId": conn_id,
            "quotaKey": quota_key,
            "hidden": hidden,
        }))
    }

    pub async fn bulk_toggle_by_quota(&self, action: &str) -> Result<Value, RpcError> {
        let turn_off_empty = match action {
            "turnOffEmpty" => true,
            "turnOnAvailable" => false,
            _ => {
                return Err(RpcError::new(
                    "InvalidParams",
                    "action must be 'turnOffEmpty' or 'turnOnAvailable'",
                ))
            }
        };

        let conns = self
            .storage
            .list_model_oauth_connections(None)
            .map_err(|e| RpcError::internal(format!("list connections: {e}")))?;
        let caches: HashMap<String, ModelOAuthQuotaCacheRecord> = self
            .storage
            .list_model_oauth_quota_caches()
            .map_err(|e| RpcError::internal(format!("list quota caches: {e}")))?
            .into_iter()
            .map(|c| (c.connection_id.clone(), c))
            .collect();

        let mut updated_ids = Vec::new();
        for mut conn in conns {
            let Some(cache) = caches.get(&conn.id) else {
                continue;
            };
            let rows: Vec<Value> = serde_json::from_str(&cache.payload_json).unwrap_or_default();
            if rows.is_empty() {
                continue;
            }
            let depleted = is_quota_depleted(&rows, DEPLETED_QUOTA_THRESHOLD);
            if turn_off_empty && conn.is_active && depleted {
                conn.is_active = false;
                conn.updated_at_ms = Utc::now().timestamp_millis();
                if self.storage.upsert_model_oauth_connection(&conn).is_ok() {
                    let _ = self.sync_provider_profile(&conn);
                    updated_ids.push(conn.id);
                }
            } else if !turn_off_empty && !conn.is_active && !depleted {
                conn.is_active = true;
                conn.updated_at_ms = Utc::now().timestamp_millis();
                if self.storage.upsert_model_oauth_connection(&conn).is_ok() {
                    let _ = self.sync_provider_profile(&conn);
                    updated_ids.push(conn.id);
                }
            }
        }

        Ok(json!({
            "action": action,
            "updatedCount": updated_ids.len(),
            "connectionIds": updated_ids,
        }))
    }

    pub async fn set_prefs(&self, prefs: &Map<String, Value>) -> Result<Value, RpcError> {
        for (k, v) in prefs {
            let val_str = match v {
                Value::String(s) => s.clone(),
                Value::Bool(b) => b.to_string(),
                Value::Number(n) => n.to_string(),
                _ => v.to_string(),
            };
            self.storage
                .set_model_oauth_pref(k, &val_str)
                .map_err(|e| RpcError::internal(format!("save pref {k}: {e}")))?;
        }
        let all = self
            .storage
            .list_model_oauth_prefs()
            .map_err(|e| RpcError::internal(format!("list prefs: {e}")))?;
        Ok(json!({ "prefs": all }))
    }

    /// Checks whether a callback `state` belongs to a pending Model OAuth session
    /// (used by the shared ZCode bridge `/oauth/callback` endpoint).
    pub async fn has_pending_state(&self, state: &str) -> bool {
        if state.trim().is_empty() {
            return false;
        }
        let map = self.pending.lock().await;
        map.values().any(|e| e.state == state)
    }

    pub async fn handle_bridge_oauth_callback(&self, query: &str) -> OAuthCallbackOutcome {
        let params = parse_callback_params(query);
        let state = params.get("state").cloned().unwrap_or_default();
        let entry_opt = {
            let map = self.pending.lock().await;
            map.values()
                .find(|e| !state.is_empty() && e.state == state)
                .cloned()
        };
        let Some(entry) = entry_opt else {
            return OAuthCallbackOutcome {
                ok: false,
                state,
                connector_name: "Model OAuth".to_string(),
                message: "Authorization session not found or expired.".to_string(),
            };
        };
        self.process_callback_for_entry(&entry, query, &params).await
    }

    // ------------------------------------------------------------------------
    // Loopback HTTP Callback Server & Token Refresh Engine
    // ------------------------------------------------------------------------

    async fn run_loopback_listener(
        self: Arc<Self>,
        listener: TcpListener,
        entry: Arc<PendingSessionEntry>,
        cancel: CancellationToken,
    ) {
        let deadline = tokio::time::sleep(Duration::from_millis(PENDING_SESSION_TTL_MS as u64));
        tokio::pin!(deadline);

        loop {
            let accepted = tokio::select! {
                _ = cancel.cancelled() => break,
                _ = &mut deadline => break,
                res = listener.accept() => match res {
                    Ok((stream, _)) => stream,
                    Err(_) => break,
                }
            };

            let should_stop = self.handle_loopback_connection(accepted, &entry).await;
            if should_stop {
                break;
            }
        }
    }

    async fn handle_loopback_connection(
        &self,
        mut stream: TcpStream,
        entry: &Arc<PendingSessionEntry>,
    ) -> bool {
        let mut raw = Vec::with_capacity(2048);
        let mut chunk = [0u8; 1024];
        loop {
            let n = match tokio::time::timeout(LOOPBACK_READ_TIMEOUT, stream.read(&mut chunk)).await
            {
                Ok(Ok(n)) => n,
                _ => return false,
            };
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
            .unwrap_or("/");
        if target.starts_with("/favicon.ico") {
            let _ = stream
                .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await;
            return false;
        }

        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let params = parse_callback_params(query);

        // AWS Quick 2-hop: first hit arrives on `/callback` with issuer/tenantUrl -> 302 to OIDC authorize
        if entry.provider_id == "aws-quick"
            && path.starts_with("/callback")
            && !params.contains_key("code")
        {
            if let Some(spec) = find_provider("aws-quick") {
                let hop_res = {
                    let mut sess = entry.session.lock().await;
                    let final_redirect = sess
                        .redirect_uri
                        .strip_suffix("/callback")
                        .map(|base| format!("{base}/"))
                        .unwrap_or_else(|| sess.redirect_uri.clone());
                    handle_aws_quick_discovery_hop(&self.http, &mut sess, &params, &final_redirect)
                        .await
                };
                match hop_res {
                    Ok(oidc_auth_url) => {
                        let resp = format!(
                            "HTTP/1.1 302 Found\r\nLocation: {oidc_auth_url}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        );
                        let _ = stream.write_all(resp.as_bytes()).await;
                        return false;
                    }
                    Err(err) => {
                        *entry.last_error.lock().await = Some(err.clone());
                        let outcome = OAuthCallbackOutcome {
                            ok: false,
                            state: entry.state.clone(),
                            connector_name: spec.name.clone(),
                            message: err,
                        };
                        let _ = write_oauth_html_response(&mut stream, &outcome).await;
                        return true;
                    }
                }
            }
        }

        let outcome = self.process_callback_for_entry(entry, target, &params).await;
        let _ = write_oauth_html_response(&mut stream, &outcome).await;
        true
    }

    async fn process_callback_for_entry(
        &self,
        entry: &PendingSessionEntry,
        raw_callback: &str,
        params: &HashMap<String, String>,
    ) -> OAuthCallbackOutcome {
        let spec_opt = find_provider(&entry.provider_id);
        let provider_name = spec_opt
            .map(|s| s.name.clone())
            .unwrap_or_else(|| entry.provider_id.clone());
        let state = entry.state.clone();

        if let Some(err) = params.get("error").filter(|s| !s.is_empty()) {
            let desc = params
                .get("error_description")
                .map(String::as_str)
                .unwrap_or(err.as_str());
            let msg = format!("{provider_name} declined authorization: {desc}");
            *entry.last_error.lock().await = Some(msg.clone());
            return OAuthCallbackOutcome {
                ok: false,
                state,
                connector_name: provider_name,
                message: msg,
            };
        }

        let Some(spec) = spec_opt else {
            return OAuthCallbackOutcome {
                ok: false,
                state,
                connector_name: provider_name,
                message: "Provider not found in catalog.".to_string(),
            };
        };

        let exchange_res = {
            let sess = entry.session.lock().await;
            exchange_auth_callback(&self.http, spec, &sess, raw_callback).await
        };
        match exchange_res {
            Ok(bundle) => match self.persist_completed_bundle(spec, bundle, None).await {
                Ok(conn) => {
                    *entry.completed_connection_id.lock().await = Some(conn.id.clone());
                    let acct = if !conn.email.is_empty() {
                        conn.email
                    } else {
                        conn.display_name
                    };
                    OAuthCallbackOutcome {
                        ok: true,
                        state,
                        connector_name: provider_name,
                        message: format!("Signed in as {acct}. Returning to AndroidCode..."),
                    }
                }
                Err(err) => {
                    let msg = format!("Failed to save credentials: {}", err.payload.message);
                    *entry.last_error.lock().await = Some(msg.clone());
                    OAuthCallbackOutcome {
                        ok: false,
                        state,
                        connector_name: provider_name,
                        message: msg,
                    }
                }
            },
            Err(err) => {
                *entry.last_error.lock().await = Some(err.clone());
                OAuthCallbackOutcome {
                    ok: false,
                    state,
                    connector_name: provider_name,
                    message: err,
                }
            }
        }
    }

    async fn ensure_fresh_bundle(
        &self,
        spec: &OAuthProviderSpec,
        conn: &ModelOAuthConnectionRecord,
    ) -> Result<OAuthTokenBundle, (String, String, String)> {
        let mut bundle = self.load_bundle(&conn.id).ok_or_else(|| {
            (
                "Credential missing from Keystore — please reconnect".to_string(),
                "MISSING".to_string(),
                "auth".to_string(),
            )
        })?;

        if needs_refresh(spec, &bundle) {
            let lock = self.refresh_dedup.lock_for(&conn.id).await;
            let _guard = lock.lock().await;
            // Re-read after acquiring lock in case another task just refreshed it
            if let Some(latest) = self.load_bundle(&conn.id) {
                bundle = latest;
            }
            if needs_refresh(spec, &bundle) {
                match refresh_provider_token(&self.http, spec, &bundle).await {
                    RefreshOutcome::Refreshed(updated) => {
                        let _ = self.persist_bundle(spec, &conn.id, &updated);
                        let mut updated_conn = conn.clone();
                        updated_conn.expires_at_ms = updated.expires_at_ms;
                        updated_conn.updated_at_ms = Utc::now().timestamp_millis();
                        let _ = self.storage.upsert_model_oauth_connection(&updated_conn);
                        bundle = *updated;
                    }
                    RefreshOutcome::Unrecoverable(err) => {
                        return Err((err, "REVOKED".to_string(), "auth".to_string()));
                    }
                    RefreshOutcome::TransientError(err) => {
                        if bundle.access_token.is_empty() {
                            return Err((err, "REFRESH".to_string(), "network".to_string()));
                        }
                    }
                    RefreshOutcome::NotSupported => {}
                }
            }
        }

        // GitHub Copilot short-lived bearer token refresh
        if spec.id == "github" && bundle.auth_type == "oauth" {
            let now_ms = Utc::now().timestamp_millis();
            let copilot_exp_ms = bundle
                .secret_extras
                .get("copilotTokenExpiresAt")
                .and_then(Value::as_i64)
                .unwrap_or(0);
            let missing_copilot = bundle
                .secret_extras
                .get("copilotToken")
                .and_then(Value::as_str)
                .map(|s| s.trim().is_empty())
                .unwrap_or(true);
            if missing_copilot || copilot_exp_ms <= now_ms + 120_000 {
                let lock = self.refresh_dedup.lock_for(&conn.id).await;
                let _guard = lock.lock().await;
                if let Ok((tok, exp_ms)) =
                    refresh_copilot_token(&self.http, spec, &bundle.access_token).await
                {
                    bundle
                        .secret_extras
                        .insert("copilotToken".into(), Value::String(tok));
                    bundle
                        .secret_extras
                        .insert("copilotTokenExpiresAt".into(), json!(exp_ms));
                    let _ = self.persist_bundle(spec, &conn.id, &bundle);
                }
            }
        }

        Ok(bundle)
    }

    fn connection_to_json(&self, c: &ModelOAuthConnectionRecord) -> Value {
        let metadata: Value = serde_json::from_str(&c.metadata_json).unwrap_or_else(|_| json!({}));
        let has_secret = self.secrets.contains(&Self::bundle_secret_ref(&c.id));
        json!({
            "id": c.id,
            "providerId": c.provider_id,
            "authType": c.auth_type,
            "displayName": c.display_name,
            "email": c.email,
            "accountId": c.account_id,
            "plan": c.plan,
            "metadata": metadata,
            "isActive": c.is_active,
            "priority": c.priority,
            "testStatus": c.test_status,
            "lastError": c.last_error,
            "lastErrorCode": c.last_error_code,
            "lastErrorType": c.last_error_type,
            "lastErrorAtMs": c.last_error_at_ms,
            "expiresAtMs": c.expires_at_ms,
            "lastTestedAtMs": c.last_tested_at_ms,
            "createdAtMs": c.created_at_ms,
            "updatedAtMs": c.updated_at_ms,
            "hasSecret": has_secret,
            "providerProfileId": Self::provider_profile_id(&c.id),
        })
    }
}

impl CredentialResolver for ModelOAuthManager {
    fn resolve_oauth_credential<'a>(
        &'a self,
        credential_ref: &'a str,
        target_url: &'a str,
    ) -> Pin<
        Box<
            dyn Future<Output = Result<Option<ResolvedOAuthCredential>, ProviderError>>
                + Send
                + 'a,
        >,
    > {
        Box::pin(async move {
            let Some(conn_id) = credential_ref.strip_prefix("model_oauth_tok_") else {
                return Ok(None);
            };
            let conn = self
                .storage
                .get_model_oauth_connection(conn_id)
                .map_err(|e| ProviderError::Transport(format!("load OAuth connection: {e}")))?
                .ok_or_else(|| ProviderError::MissingCredential(credential_ref.to_string()))?;
            let spec = find_provider(&conn.provider_id)
                .ok_or_else(|| ProviderError::InvalidRequest("Unknown OAuth provider".into()))?;

            let bundle = self
                .ensure_fresh_bundle(spec, &conn)
                .await
                .map_err(|(msg, _, _)| ProviderError::Auth(msg))?;
            let bearer = extract_active_bearer(spec, &bundle);
            if bearer.is_empty() {
                return Err(ProviderError::MissingCredential(credential_ref.to_string()));
            }

            let mut extra_headers = BTreeMap::new();
            match spec.id.as_str() {
                "codex" | "chatgpt-dynamic" => {
                    if let Some(acct) = bundle
                        .public_metadata
                        .get("chatgptAccountId")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                    {
                        extra_headers.insert("chatgpt-account-id".into(), acct.to_string());
                    }
                }
                "antigravity" | "gemini-cli" => {
                    if let Some(pid) = bundle
                        .public_metadata
                        .get("projectId")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                    {
                        extra_headers.insert("x-ac-gcp-project-id".into(), pid.to_string());
                    }
                }
                "google-ai-plan" => {
                    if let Some(dpop_val) = bundle.secret_extras.get("dpopKey") {
                        if let Ok(dpop_key) = serde_json::from_value::<DpopDeviceKey>(dpop_val.clone())
                        {
                            if let Ok(proof) =
                                dpop_key.sign_proof("POST", target_url, None, Some(&bearer))
                            {
                                extra_headers
                                    .insert("authorization".into(), format!("DPoP {bearer}"));
                                extra_headers.insert("dpop".into(), proof);
                            }
                        }
                    }
                }
                "zed" => {
                    if let Some(uid) = bundle
                        .public_metadata
                        .get("userId")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                    {
                        extra_headers.insert("authorization".into(), format!("{uid} {bearer}"));
                    }
                }
                "kimi" => {
                    let dev_id = bundle
                        .public_metadata
                        .get("deviceId")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    for (k, v) in build_kimi_headers(dev_id) {
                        extra_headers.insert(k.to_string(), v);
                    }
                }
                "codebuddy-cn" | "codebuddy-intl" | "workbuddy" => {
                    if let Some(dom) = bundle
                        .public_metadata
                        .get("domain")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                    {
                        extra_headers.insert("x-domain".into(), dom.to_string());
                    }
                }
                _ => {}
            }

            Ok(Some(ResolvedOAuthCredential {
                bearer_token: Zeroizing::new(bearer),
                extra_headers,
                base_url_override: None,
            }))
        })
    }
}

fn extract_active_bearer(spec: &OAuthProviderSpec, bundle: &OAuthTokenBundle) -> String {
    if spec.id == "github" && bundle.auth_type == "oauth" {
        if let Some(cop) = bundle
            .secret_extras
            .get("copilotToken")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            return cop.trim().to_string();
        }
    }
    bundle.access_token.trim().to_string()
}

fn classify_error_tag(err: &str) -> (String, String) {
    let lower = err.to_ascii_lowercase();
    if lower.contains("401") || lower.contains("unauthorized") || lower.contains("invalid_grant") {
        ("401".into(), "auth".into())
    } else if lower.contains("403") || lower.contains("forbidden") {
        ("403".into(), "auth".into())
    } else if lower.contains("429") || lower.contains("rate limit") {
        ("429".into(), "rate_limit".into())
    } else if lower.contains("timeout") || lower.contains("network") || lower.contains("dns") {
        ("NET".into(), "network".into())
    } else {
        ("ERR".into(), "error".into())
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    trimmed.chars().take(max_chars).collect()
}

fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn percent_encode_segment(input: &str) -> String {
    url::form_urlencoded::byte_serialize(input.as_bytes()).collect()
}

async fn write_oauth_html_response(
    stream: &mut TcpStream,
    outcome: &OAuthCallbackOutcome,
) -> std::io::Result<()> {
    let status_param = if outcome.ok { "ok" } else { "error" };
    let deep_link = format!(
        "androidcode://oauth/done?state={}&status={}",
        percent_encode_segment(&outcome.state),
        status_param
    );
    let title = if outcome.ok {
        format!("Connected to {}", html_escape(&outcome.connector_name))
    } else {
        "Connection failed".to_string()
    };
    let subtitle = html_escape(&outcome.message);
    let accent = if outcome.ok { "#22c55e" } else { "#ef4444" };
    let badge = if outcome.ok { "&#10003;" } else { "!" };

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

    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{}",
        html.len(),
        html
    );
    stream.write_all(resp.as_bytes()).await
}
