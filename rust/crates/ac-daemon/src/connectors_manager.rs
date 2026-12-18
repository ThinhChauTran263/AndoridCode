//! Unified App Connectors orchestrator for `CoreDaemon`.
//!
//! Coordinates:
//! - 32 curated connectors (On-Device Android, Google Workspace MCP, Microsoft 365 Graph, Remote MCP)
//! - Custom Remote MCP URLs & live official MCP Registry search (`registry.modelcontextprotocol.io`)
//! - OAuth 2.1 + PKCE + RFC 9728/8414/7591 loopback callback flow (`http://127.0.0.1:<port>/oauth/callback`)
//! - Hardware Keystore token persistence via `DeviceBridge::persist_secret` + automatic token refresh
//! - Redacted SQLite `tool_audit_log` inspection & live tool smoke tests

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use ac_mcp::{
    parse_query_string, refresh_access_token, McpClientManager, McpServerSpec, McpTransportKind,
    OAuthFlowManager, StartOAuthRequest, StoredOAuthCredentials,
};
use ac_providers::{SecretStore, ToolSchema};
use ac_storage::{ConnectorConfigRecord, Storage, ToolAuditRecord};
use ac_tools::{
    builtin_connector_catalog, classify_connector_tool_risk, connector_tool_definitions_for_enabled,
    contains_otp_or_verification_code, execute_google_rest_tool, execute_microsoft_graph_tool,
    execute_social_api_tool, redact_audit_args, sha256_args_hex, tool_produces_untrusted_content,
    ConnectorAuthMode, ConnectorCatalogEntry, ConnectorKind, DeviceBridge, UnavailableDeviceBridge,
};
use ac_zcode_bridge::{OAuthCallbackOutcome, RpcError, OAUTH_CALLBACK_PATH};
use chrono::Utc;
use serde_json::{json, Value};
use tracing::{info, warn};

/// Official Google OAuth 2.0 endpoints (used for Personal Mode / Workspace MCP Custom Tab PKCE).
const GOOGLE_AUTH_ENDPOINT: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN_ENDPOINT: &str = "https://oauth2.googleapis.com/token";

/// Official Microsoft Identity Platform v2.0 common endpoints (personal + work/school accounts).
const MICROSOFT_AUTH_ENDPOINT: &str =
    "https://login.microsoftonline.com/common/oauth2/v2.0/authorize";
const MICROSOFT_TOKEN_ENDPOINT: &str =
    "https://login.microsoftonline.com/common/oauth2/v2.0/token";

/// Official public MCP Registry search endpoint.
const MCP_REGISTRY_API: &str = "https://registry.modelcontextprotocol.io/v0/servers";

pub struct ConnectorsManager {
    storage: Storage,
    secrets: SecretStore,
    mcp_manager: Arc<McpClientManager>,
    oauth: OAuthFlowManager,
    device_bridge: RwLock<Arc<dyn DeviceBridge>>,
    bridge_port: AtomicU16,
    bundle_targets: tokio::sync::RwLock<HashMap<String, Vec<String>>>,
}

impl ConnectorsManager {
    pub fn new(
        storage: Storage,
        secrets: SecretStore,
        mcp_manager: Arc<McpClientManager>,
    ) -> Self {
        Self {
            storage,
            secrets,
            mcp_manager,
            oauth: OAuthFlowManager::new(),
            device_bridge: RwLock::new(Arc::new(UnavailableDeviceBridge)),
            bridge_port: AtomicU16::new(0),
            bundle_targets: tokio::sync::RwLock::new(HashMap::new()),
        }
    }

    pub fn set_device_bridge(&self, bridge: Arc<dyn DeviceBridge>) {
        if let Ok(mut guard) = self.device_bridge.write() {
            *guard = bridge;
        }
    }

    pub fn device_bridge(&self) -> Arc<dyn DeviceBridge> {
        self.device_bridge
            .read()
            .map(|g| Arc::clone(&*g))
            .unwrap_or_else(|_| Arc::new(UnavailableDeviceBridge))
    }

    pub fn set_bridge_port(&self, port: u16) {
        self.bridge_port.store(port, Ordering::Relaxed);
    }

    pub fn oauth_redirect_uri(&self) -> String {
        let port = self.bridge_port.load(Ordering::Relaxed);
        if port > 0 {
            format!("http://127.0.0.1:{port}{OAUTH_CALLBACK_PATH}")
        } else {
            "androidcode://oauth/callback".to_string()
        }
    }

    pub fn credential_ref(connector_id: &str) -> String {
        format!("connector_oauth_{}", connector_id.replace('.', "_"))
    }

    /// Rehydrates all persisted connected Remote MCP / Google Workspace MCP servers into
    /// `McpClientManager` using tokens already decrypted into `SecretStore` from Keystore.
    pub async fn sync_connected_mcp_connectors(&self) {
        let Ok(configs) = self.storage.list_connector_configs() else {
            return;
        };
        let catalog_map: HashMap<String, ConnectorCatalogEntry> = builtin_connector_catalog()
            .into_iter()
            .map(|c| (c.id.clone(), c))
            .collect();

        for cfg in configs {
            if !cfg.enabled || cfg.auth_status != "connected" {
                continue;
            }
            let entry = catalog_map.get(&cfg.connector_id);
            let is_mcp = entry
                .map(|e| {
                    e.kind == ConnectorKind::RemoteMcp
                        || (e.kind == ConnectorKind::GoogleWorkspaceMcp
                            && e.endpoint_url.contains("/mcp/"))
                })
                .unwrap_or_else(|| cfg.connector_id.starts_with("mcp.") || !cfg.endpoint_url.is_empty());
            if !is_mcp {
                continue;
            }
            let endpoint = if !cfg.endpoint_url.trim().is_empty() {
                cfg.endpoint_url.clone()
            } else if let Some(e) = entry {
                e.endpoint_url.clone()
            } else {
                continue;
            };
            if endpoint.trim().is_empty() {
                continue;
            }

            let name = entry
                .map(|e| e.name.clone())
                .unwrap_or_else(|| cfg.connector_id.clone());
            let is_public_mcp = entry
                .map(|e| e.kind == ConnectorKind::RemoteMcp && e.auth_mode == ConnectorAuthMode::None)
                .unwrap_or_else(|| {
                    cfg.connector_id.starts_with("mcp.custom.")
                        && (cfg.account_label == "Public MCP"
                            || self.resolve_cached_access_token(&cfg.connector_id).is_none())
                });

            if is_public_mcp {
                self.register_mcp_server(&cfg.connector_id, &name, &endpoint, None)
                    .await;
            } else if let Some(token) = self.resolve_fresh_access_token(&cfg.connector_id).await {
                self.register_mcp_server(&cfg.connector_id, &name, &endpoint, Some(&token))
                    .await;
            }
        }
    }

    /// Synchronously resolves the current cached Bearer access token for a connector
    /// (suitable for `ConnectorRuntimeBridges::token_resolver`).
    pub fn resolve_cached_access_token(&self, connector_id: &str) -> Option<String> {
        let candidates = [
            Self::credential_ref(connector_id),
            if connector_id.starts_with("google.") {
                Self::credential_ref("google_workspace")
            } else if connector_id.starts_with("microsoft.") {
                Self::credential_ref("microsoft_365")
            } else {
                String::new()
            },
        ];
        for key in candidates.iter().filter(|k| !k.is_empty()) {
            if let Some(raw) = self.secrets.get(key) {
                if let Ok(creds) = serde_json::from_str::<StoredOAuthCredentials>(&raw) {
                    if !creds.access_token.trim().is_empty() {
                        return Some(creds.access_token);
                    }
                } else if !raw.trim().is_empty() {
                    return Some(raw.to_string());
                }
            }
        }
        None
    }

    /// Resolves a Bearer access token, automatically rotating via `refresh_token` if expiring soon.
    pub async fn resolve_fresh_access_token(&self, connector_id: &str) -> Option<String> {
        let keys = [
            Self::credential_ref(connector_id),
            if connector_id.starts_with("google.") {
                Self::credential_ref("google_workspace")
            } else if connector_id.starts_with("microsoft.") {
                Self::credential_ref("microsoft_365")
            } else {
                String::new()
            },
        ];
        let now_ms = Utc::now().timestamp_millis();
        for key in keys.iter().filter(|k| !k.is_empty()) {
            let Some(raw) = self.secrets.get(key) else {
                continue;
            };
            if let Ok(creds) = serde_json::from_str::<StoredOAuthCredentials>(&raw) {
                if creds.is_expiring_soon(now_ms) && creds.refresh_token.is_some() {
                    if let Ok(client) = OAuthFlowManager::build_http_client() {
                        match refresh_access_token(&client, &creds).await {
                            Ok(fresh) => {
                                if let Ok(json_str) = serde_json::to_string(&fresh) {
                                    self.secrets.put(key, json_str.clone());
                                    let _ = self.device_bridge().persist_secret(key, &json_str);
                                }
                                return Some(fresh.access_token);
                            }
                            Err(err) => {
                                warn!(connector = %connector_id, error = %err, "OAuth token refresh failed");
                            }
                        }
                    }
                }
                if !creds.access_token.trim().is_empty() {
                    return Some(creds.access_token);
                }
            } else if !raw.trim().is_empty() {
                return Some(raw.to_string());
            }
        }
        None
    }

    async fn register_mcp_server(
        &self,
        connector_id: &str,
        name: &str,
        endpoint_url: &str,
        bearer_token: Option<&str>,
    ) {
        let mut headers = BTreeMap::new();
        if let Some(tok) = bearer_token.map(str::trim).filter(|s| !s.is_empty()) {
            headers.insert("Authorization".to_string(), format!("Bearer {tok}"));
        }
        let server_id = connector_id.replace('.', "_");
        let spec = McpServerSpec {
            id: server_id.clone(),
            name: name.to_string(),
            transport: McpTransportKind::StreamableHttp,
            command_or_url: endpoint_url.to_string(),
            args: Vec::new(),
            env: BTreeMap::new(),
            headers,
            enabled: true,
        };
        self.mcp_manager.register_server(spec).await;
        // Eagerly discover tools (bounded timeout) so AI agent & UI see live tools right away.
        let _ = tokio::time::timeout(
            Duration::from_secs(12),
            self.mcp_manager
                .list_tools_with_fallback(&server_id, std::path::Path::new(".")),
        )
        .await;
    }

    /// Returns the complete connector catalog enriched with live state, Android permission
    /// checks, flavor availability, discovered tool counts, and summary stats.
    pub async fn list_catalog(&self) -> Value {
        let catalog = builtin_connector_catalog();
        let saved_map: HashMap<String, ConnectorConfigRecord> = self
            .storage
            .list_connector_configs()
            .unwrap_or_default()
            .into_iter()
            .map(|r| (r.connector_id.clone(), r))
            .collect();

        let bridge = self.device_bridge();
        let is_sideload = bridge.is_sideload_build();

        // Batch-check all unique Android permissions in one JNI call
        let mut all_perms: Vec<String> = Vec::new();
        for entry in &catalog {
            for p in &entry.required_android_permissions {
                if !all_perms.contains(p) {
                    all_perms.push(p.clone());
                }
            }
        }
        let perm_status = bridge.check_permissions(&all_perms);

        // Count live discovered MCP tools per connector server ID
        let mcp_tools = self.mcp_manager.all_qualified_tools().await;
        let mut mcp_tool_counts: HashMap<String, usize> = HashMap::new();
        for (qualified, _) in &mcp_tools {
            if let Some(rest) = qualified.strip_prefix("mcp__") {
                if let Some(srv) = rest.split("__").next() {
                    *mcp_tool_counts.entry(srv.to_string()).or_insert(0) += 1;
                }
            }
        }

        let mut items = Vec::with_capacity(catalog.len() + 8);
        let mut connected_count = 0usize;
        let mut seen_ids = std::collections::HashSet::new();

        for entry in &catalog {
            seen_ids.insert(entry.id.clone());
            let saved = saved_map.get(&entry.id);
            let enabled = saved.map(|s| s.enabled).unwrap_or(false);
            let has_token = self.resolve_cached_access_token(&entry.id).is_some();
            let missing_perms: Vec<String> = entry
                .required_android_permissions
                .iter()
                .filter(|p| !perm_status.get(*p).copied().unwrap_or(false))
                .cloned()
                .collect();

            let is_zero_auth =
                entry.kind == ConnectorKind::OnDevice || entry.auth_mode == ConnectorAuthMode::None;
            let auth_status = if is_zero_auth {
                if enabled && missing_perms.is_empty() {
                    "connected"
                } else if enabled {
                    "needs_auth"
                } else {
                    "disconnected"
                }
            } else if let Some(s) = saved {
                if s.auth_status == "connected" && has_token {
                    "connected"
                } else if s.auth_status == "error" {
                    "error"
                } else {
                    "disconnected"
                }
            } else {
                "disconnected"
            };

            if enabled && auth_status == "connected" {
                connected_count += 1;
            }

            let srv_key = entry.id.replace('.', "_");
            let discovered_tools = match entry.kind {
                ConnectorKind::OnDevice
                | ConnectorKind::MicrosoftGraph
                | ConnectorKind::SocialApi => {
                    let mut set = std::collections::HashSet::new();
                    set.insert(entry.id.clone());
                    ac_tools::connector_tool_definitions_for_enabled(&set).len()
                }
                ConnectorKind::GoogleWorkspaceMcp => {
                    let mut set = std::collections::HashSet::new();
                    set.insert(entry.id.clone());
                    let rest_count = ac_tools::connector_tool_definitions_for_enabled(&set).len();
                    let mcp_count = mcp_tool_counts.get(&srv_key).copied().unwrap_or(0);
                    rest_count.max(mcp_count)
                }
                ConnectorKind::RemoteMcp => mcp_tool_counts.get(&srv_key).copied().unwrap_or(0),
            };

            items.push(json!({
                "id": entry.id,
                "name": entry.name,
                "category": entry.category,
                "kind": entry.kind,
                "authMode": entry.auth_mode,
                "descriptionEn": entry.description_en,
                "descriptionVi": entry.description_vi,
                "iconKey": entry.icon_key,
                "accentColor": entry.accent_color,
                "endpointUrl": saved.filter(|s| !s.endpoint_url.is_empty()).map(|s| s.endpoint_url.as_str()).unwrap_or(&entry.endpoint_url),
                "defaultScopes": entry.default_scopes,
                "requiredAndroidPermissions": entry.required_android_permissions,
                "missingAndroidPermissions": missing_perms,
                "defaultRisk": entry.default_risk,
                "sideloadOnly": entry.sideload_only,
                "availableOnBuild": !entry.sideload_only || is_sideload,
                "bundleGroup": entry.bundle_group,
                "featured": entry.featured,
                "enabled": enabled,
                "authStatus": auth_status,
                "accountLabel": saved.map(|s| s.account_label.as_str()).unwrap_or(""),
                "clientId": saved.map(|s| s.client_id.as_str()).unwrap_or(""),
                "hasToken": has_token,
                "toolCount": discovered_tools,
                "custom": false,
            }));
        }

        // Append any user-added custom MCP connectors
        for (cid, saved) in &saved_map {
            if seen_ids.contains(cid) {
                continue;
            }
            let has_token = self.resolve_cached_access_token(cid).is_some();
            let srv_key = cid.replace('.', "_");
            let tool_count = mcp_tool_counts.get(&srv_key).copied().unwrap_or(0);
            if saved.enabled && saved.auth_status == "connected" {
                connected_count += 1;
            }
            let display_name = cid
                .strip_prefix("mcp.custom.")
                .or_else(|| cid.strip_prefix("mcp."))
                .unwrap_or(cid);
            items.push(json!({
                "id": cid,
                "name": display_name,
                "category": "developer",
                "kind": "remote_mcp",
                "authMode": "mcp_oauth",
                "descriptionEn": format!("Custom remote MCP connector ({})", saved.endpoint_url),
                "descriptionVi": format!("Kết nối Remote MCP tùy chỉnh ({})", saved.endpoint_url),
                "iconKey": "mcp",
                "accentColor": "#3B82F6",
                "endpointUrl": saved.endpoint_url,
                "defaultScopes": [],
                "requiredAndroidPermissions": [],
                "missingAndroidPermissions": [],
                "defaultRisk": "write",
                "sideloadOnly": false,
                "availableOnBuild": true,
                "bundleGroup": null,
                "featured": false,
                "enabled": saved.enabled,
                "authStatus": saved.auth_status,
                "accountLabel": saved.account_label,
                "clientId": saved.client_id,
                "hasToken": has_token,
                "toolCount": tool_count,
                "custom": true,
            }));
        }

        let audit_count = self
            .storage
            .list_tool_audit(None, 500)
            .map(|v| v.len())
            .unwrap_or(0);

        json!({
            "connectedCount": connected_count,
            "totalCount": items.len(),
            "auditCount": audit_count,
            "isSideloadBuild": is_sideload,
            "redirectUri": self.oauth_redirect_uri(),
            "connectors": items,
        })
    }

    pub async fn toggle_connector(
        &self,
        connector_id: &str,
        enabled: bool,
    ) -> Result<Value, RpcError> {
        let cid = connector_id.trim();
        if cid.is_empty() {
            return Err(RpcError::invalid_params("connectorId is required"));
        }
        let catalog_entry = builtin_connector_catalog().into_iter().find(|c| c.id == cid);
        let existing = self
            .storage
            .get_connector_config(cid)
            .map_err(|e| RpcError::internal(e.to_string()))?;

        let is_zero_auth = catalog_entry
            .as_ref()
            .map(|c| c.kind == ConnectorKind::OnDevice || c.auth_mode == ConnectorAuthMode::None)
            .unwrap_or(false);
        let is_public_mcp = catalog_entry
            .as_ref()
            .map(|c| c.kind == ConnectorKind::RemoteMcp && c.auth_mode == ConnectorAuthMode::None)
            .unwrap_or(false);

        let auth_status = if is_zero_auth {
            if enabled { "connected" } else { "disconnected" }.to_string()
        } else {
            existing
                .as_ref()
                .map(|r| r.auth_status.clone())
                .unwrap_or_else(|| "disconnected".to_string())
        };

        let endpoint_url = existing
            .as_ref()
            .filter(|r| !r.endpoint_url.is_empty())
            .map(|r| r.endpoint_url.clone())
            .or_else(|| catalog_entry.as_ref().map(|c| c.endpoint_url.clone()))
            .unwrap_or_default();

        let rec = ConnectorConfigRecord {
            connector_id: cid.to_string(),
            enabled,
            auth_status,
            account_label: if is_public_mcp && enabled {
                "Public MCP".to_string()
            } else {
                existing.as_ref().map(|r| r.account_label.clone()).unwrap_or_default()
            },
            endpoint_url: endpoint_url.clone(),
            client_id: existing.as_ref().map(|r| r.client_id.clone()).unwrap_or_default(),
            policy_json: existing
                .as_ref()
                .map(|r| r.policy_json.clone())
                .unwrap_or_else(|| "{}".to_string()),
            scopes_json: existing
                .as_ref()
                .map(|r| r.scopes_json.clone())
                .unwrap_or_else(|| "[]".to_string()),
            updated_at_ms: Utc::now().timestamp_millis(),
        };
        self.storage
            .upsert_connector_config(&rec)
            .map_err(|e| RpcError::internal(e.to_string()))?;

        let srv_id = cid.replace('.', "_");
        if !enabled {
            let _ = self.mcp_manager.unregister_server(&srv_id).await;
        } else if is_public_mcp && !endpoint_url.is_empty() {
            let name = catalog_entry
                .as_ref()
                .map(|c| c.name.as_str())
                .unwrap_or(cid);
            self.register_mcp_server(cid, name, &endpoint_url, None)
                .await;
        } else if !is_zero_auth {
            self.sync_connected_mcp_connectors().await;
        }

        Ok(self.list_catalog().await)
    }

    /// Starts an interactive Chrome Custom Tab OAuth 2.1 + PKCE flow for a single connector
    /// OR a multi-app bundle (`google_workspace` / `microsoft_365` just like Grok's Google picker!).
    pub async fn start_oauth(&self, payload: &Value) -> Result<Value, RpcError> {
        let connector_id = payload
            .get("connectorId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| RpcError::invalid_params("connectorId is required"))?;

        let selected_ids: Vec<String> = payload
            .get("selectedConnectorIds")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string)
                    .collect()
            })
            .unwrap_or_default();

        let custom_client_id = payload
            .get("clientId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let custom_client_secret = payload
            .get("clientSecret")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);

        let catalog = builtin_connector_catalog();
        let redirect_uri = self.oauth_redirect_uri();

        // Check if this is a multi-app Google Workspace or Microsoft 365 bundle!
        let is_google_bundle =
            connector_id == "google_workspace" || connector_id.starts_with("google.");
        let is_ms_bundle =
            connector_id == "microsoft_365" || connector_id.starts_with("microsoft.");

        let (flow_req, targets) = if is_google_bundle {
            let targets = if !selected_ids.is_empty() {
                selected_ids
            } else if connector_id == "google_workspace" {
                vec![
                    "google.gmail".into(),
                    "google.calendar".into(),
                    "google.drive".into(),
                ]
            } else {
                vec![connector_id.to_string()]
            };

            let saved_cid = self
                .storage
                .get_connector_config("google_workspace")
                .ok()
                .flatten()
                .map(|r| r.client_id)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    self.storage
                        .get_connector_config(connector_id)
                        .ok()
                        .flatten()
                        .map(|r| r.client_id)
                        .filter(|s| !s.is_empty())
                });
            let cid = custom_client_id.or(saved_cid).ok_or_else(|| {
                RpcError::with_code(
                    "ClientIdRequired",
                    "Google Workspace Personal Mode requires your Google Cloud OAuth Client ID (free, no verification needed). Paste it in the setup box below and tap Authorize again.",
                    "GOOGLE_CLIENT_ID_REQUIRED",
                )
            })?;

            // Persist Client ID so user never has to paste it twice
            let _ = self.storage.upsert_connector_config(&ConnectorConfigRecord {
                connector_id: "google_workspace".into(),
                enabled: false,
                auth_status: "disconnected".into(),
                account_label: String::new(),
                endpoint_url: "https://gmailmcp.googleapis.com/mcp/v1".into(),
                client_id: cid.clone(),
                policy_json: "{}".into(),
                scopes_json: "[]".into(),
                updated_at_ms: Utc::now().timestamp_millis(),
            });

            let mut scopes: Vec<String> = Vec::new();
            for tid in &targets {
                if let Some(e) = catalog.iter().find(|c| &c.id == tid) {
                    for s in &e.default_scopes {
                        if !scopes.contains(s) {
                            scopes.push(s.clone());
                        }
                    }
                }
            }
            let mut extra = BTreeMap::new();
            extra.insert("access_type".into(), "offline".into());
            extra.insert("prompt".into(), "consent".into());
            extra.insert("include_granted_scopes".into(), "true".into());

            (
                StartOAuthRequest {
                    connector_id: "google_workspace".into(),
                    server_url: "https://gmailmcp.googleapis.com/mcp/v1".into(),
                    redirect_uri: redirect_uri.clone(),
                    client_name: "AndroidCode".into(),
                    scopes,
                    pre_registered_client_id: Some(cid),
                    pre_registered_client_secret: custom_client_secret,
                    explicit_authorization_endpoint: Some(GOOGLE_AUTH_ENDPOINT.into()),
                    explicit_token_endpoint: Some(GOOGLE_TOKEN_ENDPOINT.into()),
                    include_resource_param: false,
                    extra_auth_params: extra,
                },
                targets,
            )
        } else if is_ms_bundle {
            let targets = if !selected_ids.is_empty() {
                selected_ids
            } else if connector_id == "microsoft_365" {
                vec![
                    "microsoft.outlook".into(),
                    "microsoft.onedrive".into(),
                    "microsoft.todo".into(),
                ]
            } else {
                vec![connector_id.to_string()]
            };

            let saved_cid = self
                .storage
                .get_connector_config("microsoft_365")
                .ok()
                .flatten()
                .map(|r| r.client_id)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    self.storage
                        .get_connector_config(connector_id)
                        .ok()
                        .flatten()
                        .map(|r| r.client_id)
                        .filter(|s| !s.is_empty())
                });
            let cid = custom_client_id.or(saved_cid).ok_or_else(|| {
                RpcError::with_code(
                    "ClientIdRequired",
                    "Microsoft 365 requires a free Azure App Registration Client ID (supports both personal Outlook and work accounts, no CASA needed). Paste it in the setup box below and tap Authorize.",
                    "MICROSOFT_CLIENT_ID_REQUIRED",
                )
            })?;

            let _ = self.storage.upsert_connector_config(&ConnectorConfigRecord {
                connector_id: "microsoft_365".into(),
                enabled: false,
                auth_status: "disconnected".into(),
                account_label: String::new(),
                endpoint_url: "https://graph.microsoft.com/v1.0".into(),
                client_id: cid.clone(),
                policy_json: "{}".into(),
                scopes_json: "[]".into(),
                updated_at_ms: Utc::now().timestamp_millis(),
            });

            let mut scopes: Vec<String> = Vec::new();
            for tid in &targets {
                if let Some(e) = catalog.iter().find(|c| &c.id == tid) {
                    for s in &e.default_scopes {
                        if !scopes.contains(s) {
                            scopes.push(s.clone());
                        }
                    }
                }
            }
            let mut extra = BTreeMap::new();
            extra.insert("prompt".into(), "select_account".into());

            (
                StartOAuthRequest {
                    connector_id: "microsoft_365".into(),
                    server_url: "https://graph.microsoft.com/v1.0".into(),
                    redirect_uri: redirect_uri.clone(),
                    client_name: "AndroidCode".into(),
                    scopes,
                    pre_registered_client_id: Some(cid),
                    pre_registered_client_secret: custom_client_secret,
                    explicit_authorization_endpoint: Some(MICROSOFT_AUTH_ENDPOINT.into()),
                    explicit_token_endpoint: Some(MICROSOFT_TOKEN_ENDPOINT.into()),
                    include_resource_param: false,
                    extra_auth_params: extra,
                },
                targets,
            )
        } else {
            // Standard 1-Tap MCP OAuth 2.1 + PKCE + RFC 9728/8414/7591 Dynamic Client Registration!
            let saved = self.storage.get_connector_config(connector_id).ok().flatten();
            let entry = catalog.iter().find(|c| c.id == connector_id);
            let endpoint_url = payload
                .get("endpointUrl")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .or_else(|| saved.as_ref().filter(|s| !s.endpoint_url.is_empty()).map(|s| s.endpoint_url.clone()))
                .or_else(|| entry.map(|e| e.endpoint_url.clone()))
                .ok_or_else(|| RpcError::invalid_params("Unknown connector or missing endpointUrl"))?;

            let scopes = entry.map(|e| e.default_scopes.clone()).unwrap_or_default();
            (
                StartOAuthRequest {
                    connector_id: connector_id.to_string(),
                    server_url: endpoint_url,
                    redirect_uri: redirect_uri.clone(),
                    client_name: "AndroidCode".into(),
                    scopes,
                    pre_registered_client_id: custom_client_id,
                    pre_registered_client_secret: custom_client_secret,
                    explicit_authorization_endpoint: None,
                    explicit_token_endpoint: None,
                    include_resource_param: true,
                    extra_auth_params: BTreeMap::new(),
                },
                vec![connector_id.to_string()],
            )
        };

        let started = self
            .oauth
            .start_flow(flow_req)
            .await
            .map_err(|e| RpcError::internal(format!("OAuth discovery/registration failed: {e}")))?;

        self.bundle_targets
            .write()
            .await
            .insert(started.state.clone(), targets);

        Ok(json!({
            "state": started.state,
            "connectorId": started.connector_id,
            "authUrl": started.auth_url,
            "redirectUri": started.redirect_uri,
        }))
    }

    pub async fn poll_oauth(&self, state: &str) -> Value {
        match self.oauth.poll_flow(state).await {
            Some(res) => json!({
                "state": res.state,
                "connectorId": res.connector_id,
                "status": res.status,
                "error": res.error,
                "accountLabel": res.account_label,
            }),
            None => json!({
                "state": state,
                "status": "expired",
                "error": "OAuth session not found or expired",
            }),
        }
    }

    /// Invoked by `ZCodeBridgeServer` when Chrome Custom Tab hits `http://127.0.0.1:<port>/oauth/callback`.
    pub async fn handle_oauth_callback(&self, query: &str) -> OAuthCallbackOutcome {
        let params = parse_query_string(query);
        let state = params.get("state").cloned().unwrap_or_default();
        match self.oauth.complete_callback(&params).await {
            Ok((primary_id, creds)) => {
                let targets = self
                    .bundle_targets
                    .write()
                    .await
                    .remove(&state)
                    .unwrap_or_else(|| vec![primary_id.clone()]);

                if let Ok(json_str) = serde_json::to_string(&creds) {
                    let primary_ref = Self::credential_ref(&primary_id);
                    self.secrets.put(&primary_ref, json_str.clone());
                    let _ = self.device_bridge().persist_secret(&primary_ref, &json_str);
                    for tid in &targets {
                        let tref = Self::credential_ref(tid);
                        self.secrets.put(&tref, json_str.clone());
                        let _ = self.device_bridge().persist_secret(&tref, &json_str);
                    }
                }

                let catalog = builtin_connector_catalog();
                let mut labels = Vec::new();
                for tid in &targets {
                    let entry = catalog.iter().find(|c| &c.id == tid);
                    let existing = self.storage.get_connector_config(tid).ok().flatten();
                    let endpoint = existing
                        .as_ref()
                        .filter(|r| !r.endpoint_url.is_empty())
                        .map(|r| r.endpoint_url.clone())
                        .or_else(|| entry.map(|e| e.endpoint_url.clone()))
                        .unwrap_or_default();
                    let name = entry
                        .map(|e| e.name.clone())
                        .unwrap_or_else(|| tid.clone());
                    labels.push(name.clone());

                    let effective_label = if creds.account_label.trim().is_empty() {
                        "OAuth 2.1".to_string()
                    } else {
                        creds.account_label.clone()
                    };

                    let _ = self.storage.upsert_connector_config(&ConnectorConfigRecord {
                        connector_id: tid.clone(),
                        enabled: true,
                        auth_status: "connected".into(),
                        account_label: effective_label,
                        endpoint_url: endpoint.clone(),
                        client_id: creds.client_id.clone(),
                        policy_json: existing
                            .as_ref()
                            .map(|r| r.policy_json.clone())
                            .unwrap_or_else(|| "{}".into()),
                        scopes_json: serde_json::to_string(
                            &creds.scope.split_whitespace().collect::<Vec<_>>(),
                        )
                        .unwrap_or_else(|_| "[]".into()),
                        updated_at_ms: Utc::now().timestamp_millis(),
                    });

                    let is_mcp = entry
                        .map(|e| {
                            e.kind == ConnectorKind::RemoteMcp
                                || (e.kind == ConnectorKind::GoogleWorkspaceMcp
                                    && endpoint.contains("/mcp/"))
                        })
                        .unwrap_or_else(|| tid.starts_with("mcp."));
                    if is_mcp && !endpoint.is_empty() {
                        self.register_mcp_server(tid, &name, &endpoint, Some(&creds.access_token))
                            .await;
                    }
                }

                info!(connector = %primary_id, targets = ?targets, "OAuth 2.1 connector authorized");
                OAuthCallbackOutcome {
                    ok: true,
                    state,
                    connector_name: labels.join(", "),
                    message: "Authorization saved securely in Android Keystore. Returning to AndroidCode...".to_string(),
                }
            }
            Err((maybe_state, err_msg)) => {
                warn!(error = %err_msg, "OAuth 2.1 callback failed");
                OAuthCallbackOutcome {
                    ok: false,
                    state: maybe_state.unwrap_or(state),
                    connector_name: "AndroidCode".to_string(),
                    message: err_msg,
                }
            }
        }
    }

    /// Connects a connector with a manual Bearer token / API key or custom Client ID.
    pub async fn connect_manual(&self, payload: &Value) -> Result<Value, RpcError> {
        let cid = payload
            .get("connectorId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| RpcError::invalid_params("connectorId is required"))?;
        let token = payload
            .get("token")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let account_label = payload
            .get("accountLabel")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("API Key");
        let endpoint_override = payload
            .get("endpointUrl")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");

        if token.is_empty() {
            return Err(RpcError::invalid_params("API key or Bearer token is required"));
        }

        let catalog = builtin_connector_catalog();
        let entry = catalog.iter().find(|c| c.id == cid);
        let existing = self.storage.get_connector_config(cid).ok().flatten();
        let endpoint = if !endpoint_override.is_empty() {
            endpoint_override.to_string()
        } else if let Some(e) = existing.as_ref().filter(|r| !r.endpoint_url.is_empty()) {
            e.endpoint_url.clone()
        } else if let Some(c) = entry {
            c.endpoint_url.clone()
        } else {
            return Err(RpcError::invalid_params("endpointUrl is required for custom connector"));
        };

        let cref = Self::credential_ref(cid);
        self.secrets.put(&cref, token.to_string());
        let _ = self.device_bridge().persist_secret(&cref, token);

        let rec = ConnectorConfigRecord {
            connector_id: cid.to_string(),
            enabled: true,
            auth_status: "connected".into(),
            account_label: account_label.to_string(),
            endpoint_url: endpoint.clone(),
            client_id: existing.as_ref().map(|r| r.client_id.clone()).unwrap_or_default(),
            policy_json: existing
                .as_ref()
                .map(|r| r.policy_json.clone())
                .unwrap_or_else(|| "{}".into()),
            scopes_json: "[]".into(),
            updated_at_ms: Utc::now().timestamp_millis(),
        };
        self.storage
            .upsert_connector_config(&rec)
            .map_err(|e| RpcError::internal(e.to_string()))?;

        let name = entry.map(|e| e.name.as_str()).unwrap_or(cid);
        let should_register_mcp = entry
            .map(|e| {
                e.kind == ConnectorKind::RemoteMcp
                    || (e.kind == ConnectorKind::GoogleWorkspaceMcp && endpoint.contains("/mcp/"))
            })
            .unwrap_or_else(|| cid.starts_with("mcp."));
        if should_register_mcp && !endpoint.is_empty() {
            self.register_mcp_server(cid, name, &endpoint, Some(token))
                .await;
        }

        Ok(self.list_catalog().await)
    }

    /// Registers a brand-new custom Remote MCP URL (from pasted URL or MCP Registry result).
    pub async fn add_custom_mcp(&self, payload: &Value) -> Result<Value, RpcError> {
        let raw_name = payload
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| RpcError::invalid_params("name is required"))?;
        let url = payload
            .get("endpointUrl")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| s.starts_with("https://") || s.starts_with("http://127.0.0.1"))
            .ok_or_else(|| {
                RpcError::invalid_params("endpointUrl must start with https:// (or http://127.0.0.1 for local dev)")
            })?;
        let token = payload
            .get("token")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");

        let slug: String = raw_name
            .to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let slug = slug.trim_matches('-');
        let cid = format!("mcp.custom.{}", if slug.is_empty() { "server" } else { slug });

        let has_token = !token.is_empty();
        if has_token {
            let cref = Self::credential_ref(&cid);
            self.secrets.put(&cref, token.to_string());
            let _ = self.device_bridge().persist_secret(&cref, token);
        }

        // Probe the Remote MCP endpoint right away:
        // - With Bearer token if provided
        // - Without auth header if blank, so public no-auth Remote MCPs (e.g. docs/search MCPs)
        //   auto-connect immediately instead of getting stuck in "disconnected"!
        let srv_id = cid.replace('.', "_");
        let mut headers = BTreeMap::new();
        if has_token {
            headers.insert("Authorization".to_string(), format!("Bearer {token}"));
        }
        let probe_spec = McpServerSpec {
            id: srv_id.clone(),
            name: raw_name.to_string(),
            transport: McpTransportKind::StreamableHttp,
            command_or_url: url.to_string(),
            args: Vec::new(),
            env: BTreeMap::new(),
            headers,
            enabled: true,
        };
        self.mcp_manager.register_server(probe_spec).await;
        let discovered_tools = match tokio::time::timeout(
            Duration::from_secs(12),
            self.mcp_manager
                .list_tools_with_fallback(&srv_id, std::path::Path::new(".")),
        )
        .await
        {
            Ok(Ok((tools, _))) => tools.len(),
            _ => 0,
        };
        let probed_public_ok = !has_token && discovered_tools > 0;
        let is_connected = has_token || probed_public_ok;
        if !is_connected {
            let _ = self.mcp_manager.unregister_server(&srv_id).await;
        }

        let rec = ConnectorConfigRecord {
            connector_id: cid.clone(),
            enabled: is_connected,
            auth_status: if is_connected { "connected" } else { "disconnected" }.into(),
            account_label: if has_token {
                "Bearer token".into()
            } else if probed_public_ok {
                "Public MCP".into()
            } else {
                String::new()
            },
            endpoint_url: url.to_string(),
            client_id: String::new(),
            policy_json: "{}".into(),
            scopes_json: "[]".into(),
            updated_at_ms: Utc::now().timestamp_millis(),
        };
        self.storage
            .upsert_connector_config(&rec)
            .map_err(|e| RpcError::internal(e.to_string()))?;

        Ok(json!({
            "connectorId": cid,
            "connected": is_connected,
            "probedOk": discovered_tools > 0,
            "discoveredTools": discovered_tools,
            "catalog": self.list_catalog().await,
        }))
    }

    pub async fn disconnect(&self, connector_id: &str) -> Result<Value, RpcError> {
        let cid = connector_id.trim();
        let cref = Self::credential_ref(cid);
        self.secrets.delete(&cref);
        let _ = self.device_bridge().delete_persisted_secret(&cref);

        let srv_id = cid.replace('.', "_");
        let _ = self.mcp_manager.unregister_server(&srv_id).await;

        if cid.starts_with("mcp.custom.") {
            let _ = self.storage.delete_connector_config(cid);
        } else if let Ok(Some(mut existing)) = self.storage.get_connector_config(cid) {
            existing.enabled = false;
            existing.auth_status = "disconnected".into();
            existing.account_label.clear();
            existing.updated_at_ms = Utc::now().timestamp_millis();
            let _ = self.storage.upsert_connector_config(&existing);
        }

        Ok(self.list_catalog().await)
    }

    /// Queries the official public MCP Registry (`registry.modelcontextprotocol.io/v0/servers`)
    /// so users can discover & 1-tap connect hundreds of remote MCP servers.
    pub async fn search_registry(&self, query: &str) -> Result<Value, RpcError> {
        let client = OAuthFlowManager::build_http_client()
            .map_err(|e| RpcError::internal(e.to_string()))?;
        let trimmed = query.trim();
        let mut req = client
            .get(MCP_REGISTRY_API)
            .header("Accept", "application/json")
            .timeout(Duration::from_secs(12));
        if !trimmed.is_empty() {
            req = req.query(&[("search", trimmed), ("limit", "24")]);
        } else {
            req = req.query(&[("limit", "24")]);
        }

        let resp = req
            .send()
            .await
            .map_err(|e| RpcError::internal(format!("MCP Registry unavailable: {e}")))?;
        let status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| RpcError::internal(format!("read MCP Registry response: {e}")))?;
        if !status.is_success() {
            return Err(RpcError::internal(format!(
                "MCP Registry HTTP {status}: {}",
                text.chars().take(200).collect::<String>()
            )));
        }
        let parsed: Value = serde_json::from_str(&text)
            .map_err(|e| RpcError::internal(format!("invalid MCP Registry JSON: {e}")))?;

        let mut results = Vec::new();
        if let Some(arr) = parsed.get("servers").and_then(Value::as_array) {
            for item in arr {
                let srv = item.get("server").unwrap_or(item);
                let name = srv.get("name").and_then(Value::as_str).unwrap_or("").trim();
                let desc = srv.get("description").and_then(Value::as_str).unwrap_or("").trim();
                let remote_url = srv
                    .get("remotes")
                    .and_then(Value::as_array)
                    .and_then(|rems| {
                        rems.iter().find_map(|r| {
                            r.get("url")
                                .and_then(Value::as_str)
                                .filter(|u| u.starts_with("https://"))
                        })
                    });
                if let Some(url) = remote_url {
                    if !name.is_empty() {
                        results.push(json!({
                            "name": name,
                            "description": desc,
                            "endpointUrl": url,
                            "version": srv.get("version").and_then(Value::as_str).unwrap_or(""),
                        }));
                    }
                }
            }
        }
        Ok(json!({ "servers": results, "query": trimmed }))
    }

    pub fn list_audit_log(&self, connector_filter: Option<&str>, limit: u32) -> Value {
        let rows = self
            .storage
            .list_tool_audit(connector_filter, limit)
            .unwrap_or_default();
        json!({ "entries": rows })
    }

    pub fn clear_audit_log(&self) -> Value {
        let removed = self.storage.clear_tool_audit().unwrap_or(0);
        json!({ "ok": true, "removed": removed })
    }

    /// Runs a real read-only live diagnostic check for a connector and writes it to `tool_audit_log`.
    pub async fn test_connector(&self, connector_id: &str) -> Result<Value, RpcError> {
        let cid = connector_id.trim();
        let start = Utc::now().timestamp_millis();
        let (tool_name, args) = match cid {
            "android.calendar" => ("android.calendar.list_events", json!({ "limit": 5 })),
            "android.contacts" => ("android.contacts.search", json!({ "query": "", "limit": 5 })),
            "android.location" => ("android.location.get_current", json!({})),
            "android.device" => ("android.device.status", json!({})),
            "android.clipboard" => ("android.clipboard.read", json!({})),
            "android.notifications" => ("android.notifications.list_recent", json!({ "limit": 5 })),
            "android.whatsapp" => ("android.whatsapp.list_messages", json!({ "limit": 5 })),
            "android.messenger" => ("android.messenger.list_messages", json!({ "limit": 5 })),
            "android.zalo" => ("android.zalo.list_messages", json!({ "limit": 5 })),
            "android.media" => ("android.media.status", json!({})),
            "android.ui" => ("android.ui.snapshot", json!({})),
            "social.telegram" => ("social.telegram.get_me", json!({})),
            "social.discord" => ("social.discord.list_guilds", json!({})),
            "social.reddit" => ("social.reddit.search", json!({ "query": "rust", "limit": 3 })),
            "social.linkedin" => ("social.linkedin.get_profile", json!({})),
            "social.facebook" => ("social.facebook.list_posts", json!({})),
            "social.instagram" => ("social.instagram.list_media", json!({})),
            "social.threads" => ("social.threads.list_posts", json!({})),
            "social.x" => ("social.x.search_recent", json!({ "query": "android", "limit": 10 })),
            "google.docs" => ("google.drive.list_files", json!({ "limit": 5 })),
            "google.sheets" => ("google.drive.list_files", json!({ "limit": 5 })),
            "google.slides" => ("google.drive.list_files", json!({ "limit": 5 })),
            "google.youtube_api" => ("google.youtube.search", json!({ "query": "android", "limit": 3 })),
            "google.search_console" => ("google.search_console.list_sites", json!({})),
            "microsoft.outlook" => ("microsoft.outlook.list_messages", json!({ "limit": 3 })),
            "microsoft.onedrive" => ("microsoft.onedrive.list_files", json!({ "limit": 5 })),
            "microsoft.todo" => ("microsoft.todo.list_tasks", json!({ "limit": 5 })),
            "microsoft.onenote" => ("microsoft.onenote.list_pages", json!({ "limit": 3 })),
            "microsoft.teams" => ("microsoft.teams.list_chats", json!({ "limit": 3 })),
            _ => {
                // For Remote MCP / Public MCP / Google Workspace MCP: register (with or without Bearer), then run LIVE tools/list!
                let srv_id = cid.replace('.', "_");
                let catalog = builtin_connector_catalog();
                let entry = catalog.iter().find(|c| c.id == cid);
                let existing = self.storage.get_connector_config(cid).ok().flatten();
                let endpoint = existing
                    .as_ref()
                    .filter(|r| !r.endpoint_url.is_empty())
                    .map(|r| r.endpoint_url.clone())
                    .or_else(|| entry.map(|e| e.endpoint_url.clone()))
                    .unwrap_or_default();
                let name = entry
                    .map(|e| e.name.clone())
                    .unwrap_or_else(|| cid.to_string());
                let is_public_mcp = entry
                    .map(|e| e.kind == ConnectorKind::RemoteMcp && e.auth_mode == ConnectorAuthMode::None)
                    .unwrap_or_else(|| cid.starts_with("mcp.custom."));

                if !endpoint.is_empty() {
                    let tok = self.resolve_fresh_access_token(cid).await;
                    if tok.is_some() || is_public_mcp {
                        let mut headers = BTreeMap::new();
                        if let Some(t) = tok.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                            headers.insert("Authorization".to_string(), format!("Bearer {t}"));
                        }
                        let spec = McpServerSpec {
                            id: srv_id.clone(),
                            name,
                            transport: McpTransportKind::StreamableHttp,
                            command_or_url: endpoint,
                            args: Vec::new(),
                            env: BTreeMap::new(),
                            headers,
                            enabled: true,
                        };
                        self.mcp_manager.register_server(spec).await;
                    }
                }

                let live_res = tokio::time::timeout(
                    Duration::from_secs(15),
                    self.mcp_manager
                        .list_tools_with_fallback(&srv_id, std::path::Path::new(".")),
                )
                .await;
                let duration_ms = (Utc::now().timestamp_millis() - start).max(0);

                let (is_ok, output_str) = match live_res {
                    Ok(Ok((tools, from_cache))) => {
                        let names: Vec<String> = tools.iter().map(|t| t.name.clone()).collect();
                        (
                            !names.is_empty(),
                            json!({
                                "discoveredTools": names.len(),
                                "fromCache": from_cache,
                                "tools": names.iter().take(12).collect::<Vec<_>>(),
                            })
                            .to_string(),
                        )
                    }
                    Ok(Err(err)) => (false, format!("MCP handshake/list_tools failed: {err}")),
                    Err(_) => (false, "Timed out waiting for Remote MCP server (15s)".to_string()),
                };

                let _ = self.storage.append_tool_audit(&ToolAuditRecord {
                    id: 0,
                    ts_ms: Utc::now().timestamp_millis(),
                    session_id: "diagnostic-test".into(),
                    connector_id: cid.to_string(),
                    tool_name: "mcp.list_tools".into(),
                    risk: "read".into(),
                    tainted: false,
                    args_redacted: "{}".into(),
                    args_sha256: sha256_args_hex("{}"),
                    decision: "auto".into(),
                    result: if is_ok { "ok" } else { "error" }.into(),
                    duration_ms,
                });

                return Ok(json!({
                    "ok": is_ok,
                    "connectorId": cid,
                    "toolName": "mcp.list_tools",
                    "durationMs": duration_ms,
                    "output": output_str,
                }));
            }
        };

        let args_str = serde_json::to_string(&args).unwrap_or_else(|_| "{}".into());
        let outcome: Result<String, String> = if cid.starts_with("android.") {
            let bridge = self.device_bridge();
            let tn = tool_name.to_string();
            let a = args_str.clone();
            tokio::task::spawn_blocking(move || bridge.invoke_device_tool(&tn, &a))
                .await
                .map_err(|e| e.to_string())
                .and_then(|r| r.map_err(|e| e.to_string()))
        } else if cid.starts_with("microsoft.") {
            match self.resolve_fresh_access_token(cid).await {
                Some(tok) => execute_microsoft_graph_tool(tool_name, &args, &tok).await,
                None => Err("Microsoft 365 account not authorized yet".into()),
            }
        } else if cid.starts_with("google.") {
            match self.resolve_fresh_access_token(cid).await {
                Some(tok) => execute_google_rest_tool(tool_name, &args, &tok).await,
                None => Err("Google Workspace account not authorized yet".into()),
            }
        } else if cid.starts_with("social.") {
            let tok = self.resolve_fresh_access_token(cid).await;
            execute_social_api_tool(tool_name, &args, tok.as_deref()).await
        } else {
            Err("No diagnostic probe defined".into())
        };

        let duration_ms = (Utc::now().timestamp_millis() - start).max(0);
        let is_ok = outcome.is_ok();
        let output_str = match outcome {
            Ok(s) => s,
            Err(e) => e,
        };
        let _ = self.storage.append_tool_audit(&ToolAuditRecord {
            id: 0,
            ts_ms: Utc::now().timestamp_millis(),
            session_id: "diagnostic-test".into(),
            connector_id: cid.to_string(),
            tool_name: tool_name.to_string(),
            risk: classify_connector_tool_risk(tool_name).as_str().to_string(),
            tainted: false,
            args_redacted: redact_audit_args(&args),
            args_sha256: sha256_args_hex(&args_str),
            decision: "auto".into(),
            result: if is_ok { "ok" } else { "error" }.into(),
            duration_ms,
        });

        Ok(json!({
            "ok": is_ok,
            "connectorId": cid,
            "toolName": tool_name,
            "durationMs": duration_ms,
            "output": output_str,
        }))
    }

    pub fn bridge_port(&self) -> u16 {
        self.bridge_port.load(Ordering::Relaxed)
    }

    /// Collects live callable `ToolSchema` definitions for ALL globally connected App Connectors,
    /// bound zero-auth MCPs, and zero-auth Android device launchers so every Bot can automate
    /// everything on the user's device and connected accounts.
    /// Returns `(connector_id, original_tool_name, sanitized_llm_tool_name, ToolSchema)`.
    pub async fn collect_bot_tool_schemas(
        &self,
        bound_connector_ids: &[String],
    ) -> Vec<(String, String, String, ToolSchema)> {
        let mut out: Vec<(String, String, String, ToolSchema)> = Vec::new();
        let bound_set: HashSet<String> = bound_connector_ids.iter().cloned().collect();
        let catalog = builtin_connector_catalog();
        let catalog_map: HashMap<String, ConnectorCatalogEntry> =
            catalog.into_iter().map(|e| (e.id.clone(), e)).collect();

        let configs = self.storage.list_connector_configs().unwrap_or_default();
        let mut active_set: HashSet<String> = HashSet::new();
        // 1. ALL globally connected & enabled App Connectors are available to every Bot automatically.
        for cfg in &configs {
            if cfg.enabled && cfg.auth_status == "connected" {
                active_set.insert(cfg.connector_id.clone());
            }
        }
        // 2. Zero-auth Android device launchers & utilities are always ready for Bot automation.
        for zero_auth_android in [
            "android.youtube",
            "android.maps",
            "android.spotify",
            "android.tiktok",
            "android.whatsapp",
            "android.zalo",
            "android.phone",
            "android.alarm",
            "android.clipboard",
            "android.device",
        ] {
            active_set.insert(zero_auth_android.to_string());
        }
        // 3. Public Zero-Auth Remote MCPs bound to the Bot are available immediately.
        for cid in &bound_set {
            if let Some(entry) = catalog_map.get(cid) {
                if entry.kind == ConnectorKind::RemoteMcp && entry.auth_mode == ConnectorAuthMode::None {
                    active_set.insert(cid.clone());
                }
            }
        }

        // 1. Built-in Android / Google REST / Microsoft Graph / Social API tools
        let builtin_defs = connector_tool_definitions_for_enabled(&active_set);
        let mut seen_names: HashSet<String> = HashSet::new();
        for def in builtin_defs {
            let cid = infer_connector_id_for_tool(&def.name, &active_set);
            let llm_name = sanitize_llm_tool_name(&def.name);
            if seen_names.insert(llm_name.clone()) {
                out.push((
                    cid,
                    def.name.clone(),
                    llm_name.clone(),
                    ToolSchema {
                        name: llm_name,
                        description: def.description,
                        input_schema: def.input_schema,
                    },
                ));
            }
        }

        // 2. Live/cached Remote MCP tools from McpClientManager
        for cid in &active_set {
            let entry = catalog_map.get(cid);
            let is_mcp = entry
                .map(|e| {
                    e.kind == ConnectorKind::RemoteMcp
                        || (e.kind == ConnectorKind::GoogleWorkspaceMcp
                            && e.endpoint_url.contains("/mcp/"))
                })
                .unwrap_or_else(|| cid.starts_with("mcp."));
            if !is_mcp {
                continue;
            }
            let srv_id = cid.replace('.', "_");
            if let Ok(Ok((tools, _))) = tokio::time::timeout(
                Duration::from_secs(3),
                self.mcp_manager
                    .list_tools_with_fallback(&srv_id, std::path::Path::new(".")),
            )
            .await
            {
                for t in tools.into_iter().take(12) {
                    let raw_name = format!("mcp:{}:{}", srv_id, t.name);
                    let llm_name = sanitize_llm_tool_name(&format!("mcp__{}__{}", srv_id, t.name));
                    if seen_names.insert(llm_name.clone()) {
                        out.push((
                            cid.clone(),
                            raw_name,
                            llm_name.clone(),
                            ToolSchema {
                                name: llm_name,
                                description: format!(
                                    "[{}] {}",
                                    entry.map(|e| e.name.as_str()).unwrap_or(cid.as_str()),
                                    if t.description.trim().is_empty() {
                                        t.name.clone()
                                    } else {
                                        t.description
                                    }
                                ),
                                input_schema: t.input_schema,
                            },
                        ));
                    }
                }
            }
        }

        // Cap total connector tools sent to the model to keep context lean & fast on mobile
        out.truncate(64);
        out
    }

    /// Executes a single App Connector tool on behalf of a Bot with Hard OTP Blocker
    /// and SQLite redacted audit logging. Returns `(output_text, produces_untrusted)`.
    pub async fn execute_connector_tool_for_bot(
        &self,
        turn_key: &str,
        connector_id: &str,
        raw_tool_name: &str,
        args: &Value,
        is_tainted: bool,
    ) -> Result<(String, bool), String> {
        let start = Utc::now().timestamp_millis();
        let args_str = serde_json::to_string(args).unwrap_or_else(|_| "{}".into());

        // Hard OTP Blocker on outbound arguments
        if contains_otp_or_verification_code(&args_str) {
            return Err("Hard OTP Blocker: refused to pass verification/OTP code to external tool.".into());
        }

        let outcome: Result<String, String> = if let Some(rest) = raw_tool_name.strip_prefix("mcp:") {
            let Some((srv_id, mcp_tool)) = rest.split_once(':') else {
                return Err(format!("Malformed MCP tool identifier: {raw_tool_name}"));
            };
            match tokio::time::timeout(
                Duration::from_secs(20),
                self.mcp_manager
                    .call_tool(srv_id, mcp_tool, args.clone(), std::path::Path::new(".")),
            )
            .await
            {
                Ok(Ok(res)) => Ok(res.text_summary()),
                Ok(Err(e)) => Err(format!("MCP tool error: {e}")),
                Err(_) => Err("Timed out executing Remote MCP tool (20s)".into()),
            }
        } else if connector_id.starts_with("android.") || raw_tool_name.starts_with("android.") {
            let bridge = self.device_bridge();
            let tn = raw_tool_name.to_string();
            let a = args_str.clone();
            tokio::task::spawn_blocking(move || bridge.invoke_device_tool(&tn, &a))
                .await
                .map_err(|e| e.to_string())
                .and_then(|r| r.map_err(|e| e.to_string()))
        } else if connector_id.starts_with("microsoft.") || raw_tool_name.starts_with("microsoft.") {
            match self.resolve_fresh_access_token(connector_id).await {
                Some(tok) => execute_microsoft_graph_tool(raw_tool_name, args, &tok).await,
                None => Err(format!("Connector '{connector_id}' chưa đăng nhập Microsoft 365")),
            }
        } else if connector_id.starts_with("google.") || raw_tool_name.starts_with("google.") {
            match self.resolve_fresh_access_token(connector_id).await {
                Some(tok) => execute_google_rest_tool(raw_tool_name, args, &tok).await,
                None => Err(format!("Connector '{connector_id}' chưa đăng nhập Google Workspace")),
            }
        } else if connector_id.starts_with("social.") || raw_tool_name.starts_with("social.") {
            let tok = self.resolve_fresh_access_token(connector_id).await;
            execute_social_api_tool(raw_tool_name, args, tok.as_deref()).await
        } else {
            Err(format!("Unsupported connector tool '{raw_tool_name}'"))
        };

        let duration_ms = (Utc::now().timestamp_millis() - start).max(0);
        let risk_str = classify_connector_tool_risk(raw_tool_name).as_str().to_string();

        // Hard OTP Blocker on inbound output: redact/refuse if raw OTP code leaked from notifications/SMS/email
        let final_outcome = match outcome {
            Ok(ref text) if contains_otp_or_verification_code(text) => {
                Err("Hard OTP Blocker: tool output contained a sensitive OTP/verification code and was blocked.".into())
            }
            other => other,
        };

        let _ = self.storage.append_tool_audit(&ToolAuditRecord {
            id: 0,
            ts_ms: Utc::now().timestamp_millis(),
            session_id: turn_key.to_string(),
            connector_id: connector_id.to_string(),
            tool_name: raw_tool_name.to_string(),
            risk: risk_str,
            tainted: is_tainted,
            args_redacted: redact_audit_args(args),
            args_sha256: sha256_args_hex(&args_str),
            decision: "bot_live".into(),
            result: if final_outcome.is_ok() { "ok" } else { "error" }.into(),
            duration_ms,
        });

        let untrusted = tool_produces_untrusted_content(raw_tool_name)
            || raw_tool_name.starts_with("mcp:");
        final_outcome.map(|txt| (txt, untrusted))
    }
}

fn sanitize_llm_tool_name(raw: &str) -> String {
    let mut s: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() || !s.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') {
        s.insert(0, 't');
    }
    if s.len() > 64 {
        s.truncate(64);
    }
    s
}

fn infer_connector_id_for_tool(tool_name: &str, active_set: &HashSet<String>) -> String {
    let parts: Vec<&str> = tool_name.split('.').collect();
    if parts.len() >= 2 {
        let prefix = format!("{}.{}", parts[0], parts[1]);
        if active_set.contains(&prefix) {
            return prefix;
        }
    }
    for cid in active_set {
        if tool_name.starts_with(cid) {
            return cid.clone();
        }
    }
    parts.into_iter().take(2).collect::<Vec<_>>().join(".")
}
