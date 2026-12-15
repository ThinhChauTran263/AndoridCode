//! Full MCP Authorization (2025-11-25 / 2026-07-28) & OAuth 2.1 + PKCE S256 engine.
//!
//! Supports:
//! - RFC 6750 `WWW-Authenticate` challenge parsing (`resource_metadata`, `scope`, `error`)
//! - RFC 9728 OAuth 2.0 Protected Resource Metadata discovery
//! - RFC 8414 OAuth 2.0 Authorization Server Metadata (+ OIDC discovery fallback)
//! - RFC 7591 Dynamic Client Registration (DCR) AND pre-registered client IDs (Google / Microsoft)
//! - RFC 7636 PKCE (`S256`) + RFC 8707 `resource` parameter binding
//! - Loopback native callback flow manager (`http://127.0.0.1:<port>/oauth/callback`)
//! - Automatic refresh token rotation

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::sync::RwLock;
use uuid::Uuid;

use crate::McpError;

/// Default OAuth HTTP timeout for discovery, DCR, and token exchange.
pub const OAUTH_HTTP_TIMEOUT: Duration = Duration::from_secs(20);

/// Refresh access tokens proactively 90 seconds before nominal expiry.
pub const TOKEN_REFRESH_SKEW_MS: i64 = 90_000;

/// Stored OAuth credentials serialized to JSON and encrypted at rest inside Android Keystore.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoredOAuthCredentials {
    pub access_token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at_ms: Option<i64>,
    #[serde(default = "default_bearer")]
    pub token_type: String,
    #[serde(default)]
    pub scope: String,
    pub client_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
    pub token_endpoint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource: Option<String>,
    #[serde(default)]
    pub account_label: String,
}

fn default_bearer() -> String {
    "Bearer".to_string()
}

impl StoredOAuthCredentials {
    pub fn is_expiring_soon(&self, now_ms: i64) -> bool {
        match self.expires_at_ms {
            Some(exp) => now_ms.saturating_add(TOKEN_REFRESH_SKEW_MS) >= exp,
            None => false,
        }
    }
}

/// Parsed fields from an HTTP `WWW-Authenticate: Bearer ...` challenge header (RFC 6750).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WwwAuthenticateChallenge {
    pub scheme: String,
    pub resource_metadata: Option<String>,
    pub scope: Option<String>,
    pub realm: Option<String>,
    pub error: Option<String>,
    pub error_description: Option<String>,
}

/// RFC 9728 Protected Resource Metadata document.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProtectedResourceMetadata {
    #[serde(default)]
    pub resource: Option<String>,
    #[serde(default)]
    pub authorization_servers: Vec<String>,
    #[serde(default)]
    pub scopes_supported: Vec<String>,
}

/// RFC 8414 / OIDC Authorization Server Metadata document.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AuthorizationServerMetadata {
    #[serde(default)]
    pub issuer: String,
    #[serde(default)]
    pub authorization_endpoint: String,
    #[serde(default)]
    pub token_endpoint: String,
    #[serde(default)]
    pub registration_endpoint: Option<String>,
    #[serde(default)]
    pub revocation_endpoint: Option<String>,
    #[serde(default)]
    pub scopes_supported: Vec<String>,
    #[serde(default)]
    pub code_challenge_methods_supported: Vec<String>,
}

/// RFC 7636 PKCE verifier + `S256` code challenge + CSRF state nonce.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PkcePair {
    pub code_verifier: String,
    pub code_challenge: String,
    pub state: String,
}

/// Parameters required to start an interactive OAuth 2.1 browser flow.
#[derive(Debug, Clone)]
pub struct StartOAuthRequest {
    pub connector_id: String,
    pub server_url: String,
    pub redirect_uri: String,
    pub client_name: String,
    pub scopes: Vec<String>,
    /// Optional pre-registered client ID (e.g. Google Personal Mode or Microsoft Azure App).
    pub pre_registered_client_id: Option<String>,
    pub pre_registered_client_secret: Option<String>,
    /// Optional explicit authorize/token endpoints (used for direct OAuth APIs like Microsoft Graph).
    pub explicit_authorization_endpoint: Option<String>,
    pub explicit_token_endpoint: Option<String>,
    /// Whether to bind RFC 8707 `resource=<server_url>`.
    pub include_resource_param: bool,
    /// Optional extra query params (e.g. `access_type=offline&prompt=consent` for Google).
    pub extra_auth_params: BTreeMap<String, String>,
}

/// Result returned to the UI so Android can launch Chrome Custom Tabs immediately.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartedOAuthFlow {
    pub state: String,
    pub connector_id: String,
    pub auth_url: String,
    pub redirect_uri: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OAuthFlowStatus {
    Pending,
    Succeeded,
    Failed,
    Expired,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OAuthFlowPollResult {
    pub state: String,
    pub connector_id: String,
    pub status: OAuthFlowStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credentials: Option<StoredOAuthCredentials>,
}

#[derive(Debug, Clone)]
struct PendingOAuthFlow {
    connector_id: String,
    redirect_uri: String,
    code_verifier: String,
    client_id: String,
    client_secret: Option<String>,
    token_endpoint: String,
    resource: Option<String>,
    scope: String,
    created_at_ms: i64,
    status: OAuthFlowStatus,
    error: Option<String>,
    credentials: Option<StoredOAuthCredentials>,
}

/// Manages active loopback/Custom Tab OAuth 2.1 flows in memory (no tokens persisted to disk).
#[derive(Debug, Default, Clone)]
pub struct OAuthFlowManager {
    flows: Arc<RwLock<HashMap<String, PendingOAuthFlow>>>,
}

impl OAuthFlowManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn build_http_client() -> Result<reqwest::Client, McpError> {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(12))
            .timeout(OAUTH_HTTP_TIMEOUT)
            .use_rustls_tls()
            .build()
            .map_err(|e| McpError::Transport(format!("build OAuth reqwest client: {e}")))
    }

    /// Discovers OAuth metadata (RFC 6750 → 9728 → 8414 → 7591 DCR) or uses explicit endpoints,
    /// generates PKCE S256 parameters, registers the pending flow, and returns the Chrome Custom Tab URL.
    pub async fn start_flow(&self, req: StartOAuthRequest) -> Result<StartedOAuthFlow, McpError> {
        let client = Self::build_http_client()?;

        let (auth_endpoint, token_endpoint, registration_endpoint, resource, discovered_scopes) =
            if let (Some(auth_ep), Some(tok_ep)) = (
                req.explicit_authorization_endpoint.clone(),
                req.explicit_token_endpoint.clone(),
            ) {
                (
                    auth_ep,
                    tok_ep,
                    None,
                    if req.include_resource_param {
                        Some(req.server_url.clone())
                    } else {
                        None
                    },
                    Vec::new(),
                )
            } else {
                let discovery = discover_mcp_oauth(&client, &req.server_url).await?;
                (
                    discovery.auth_server.authorization_endpoint,
                    discovery.auth_server.token_endpoint,
                    discovery.auth_server.registration_endpoint,
                    discovery
                        .protected_resource
                        .resource
                        .or_else(|| Some(req.server_url.clone())),
                    discovery.scopes,
                )
            };

        if auth_endpoint.trim().is_empty() || token_endpoint.trim().is_empty() {
            return Err(McpError::Protocol(format!(
                "OAuth server for '{}' did not expose authorization_endpoint and token_endpoint",
                req.server_url
            )));
        }

        // Obtain client_id: prefer caller pre-registered ID, otherwise RFC 7591 Dynamic Client Registration.
        let (client_id, client_secret) = if let Some(cid) = req
            .pre_registered_client_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            (
                cid.to_string(),
                req.pre_registered_client_secret
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string),
            )
        } else if let Some(reg_ep) = registration_endpoint
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            register_dynamic_client(&client, reg_ep, &req.redirect_uri, &req.client_name).await?
        } else {
            return Err(McpError::Protocol(format!(
                "OAuth server for '{}' requires a pre-registered Client ID (Dynamic Client Registration not supported)",
                req.connector_id
            )));
        };

        let merged_scopes = if !req.scopes.is_empty() {
            req.scopes.join(" ")
        } else {
            discovered_scopes.join(" ")
        };

        let pkce = generate_pkce_pair();
        let auth_url = build_authorize_url(
            &auth_endpoint,
            &client_id,
            &req.redirect_uri,
            &pkce,
            &merged_scopes,
            if req.include_resource_param {
                resource.as_deref()
            } else {
                None
            },
            &req.extra_auth_params,
        );

        let now_ms = Utc::now().timestamp_millis();
        {
            let mut guard = self.flows.write().await;
            // Prune flows older than 15 minutes
            guard.retain(|_, f| now_ms.saturating_sub(f.created_at_ms) < 15 * 60 * 1000);
            guard.insert(
                pkce.state.clone(),
                PendingOAuthFlow {
                    connector_id: req.connector_id.clone(),
                    redirect_uri: req.redirect_uri.clone(),
                    code_verifier: pkce.code_verifier,
                    client_id,
                    client_secret,
                    token_endpoint,
                    resource: if req.include_resource_param {
                        resource
                    } else {
                        None
                    },
                    scope: merged_scopes,
                    created_at_ms: now_ms,
                    status: OAuthFlowStatus::Pending,
                    error: None,
                    credentials: None,
                },
            );
        }

        Ok(StartedOAuthFlow {
            state: pkce.state,
            connector_id: req.connector_id,
            auth_url,
            redirect_uri: req.redirect_uri,
        })
    }

    /// Completes a pending flow when the loopback redirect receives `?code=...&state=...`
    /// or `?error=...&state=...`.
    pub async fn complete_callback(
        &self,
        query_params: &BTreeMap<String, String>,
    ) -> Result<(String, StoredOAuthCredentials), (Option<String>, String)> {
        let state = query_params
            .get("state")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| (None, "Missing OAuth state parameter".to_string()))?;

        if let Some(err_code) = query_params.get("error").filter(|s| !s.trim().is_empty()) {
            let desc = query_params
                .get("error_description")
                .map(|s| format!("{err_code}: {s}"))
                .unwrap_or_else(|| err_code.clone());
            let mut guard = self.flows.write().await;
            if let Some(flow) = guard.get_mut(&state) {
                flow.status = OAuthFlowStatus::Failed;
                flow.error = Some(desc.clone());
            }
            return Err((Some(state), desc));
        }

        let code = query_params
            .get("code")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| (Some(state.clone()), "Missing OAuth authorization code".to_string()))?;

        let snapshot = {
            let guard = self.flows.read().await;
            guard.get(&state).cloned()
        }
        .ok_or_else(|| (Some(state.clone()), "Unknown or expired OAuth state".to_string()))?;

        let client = Self::build_http_client().map_err(|e| (Some(state.clone()), e.to_string()))?;
        let exchanged = exchange_code_for_token(
            &client,
            &snapshot.token_endpoint,
            &code,
            &snapshot.redirect_uri,
            &snapshot.client_id,
            snapshot.client_secret.as_deref(),
            &snapshot.code_verifier,
            snapshot.resource.as_deref(),
            &snapshot.scope,
        )
        .await;

        match exchanged {
            Ok(creds) => {
                let mut guard = self.flows.write().await;
                if let Some(flow) = guard.get_mut(&state) {
                    flow.status = OAuthFlowStatus::Succeeded;
                    flow.error = None;
                    flow.credentials = Some(creds.clone());
                }
                Ok((snapshot.connector_id, creds))
            }
            Err(err) => {
                let msg = err.to_string();
                let mut guard = self.flows.write().await;
                if let Some(flow) = guard.get_mut(&state) {
                    flow.status = OAuthFlowStatus::Failed;
                    flow.error = Some(msg.clone());
                }
                Err((Some(state), msg))
            }
        }
    }

    pub async fn poll_flow(&self, state: &str) -> Option<OAuthFlowPollResult> {
        let guard = self.flows.read().await;
        let flow = guard.get(state)?;
        Some(OAuthFlowPollResult {
            state: state.to_string(),
            connector_id: flow.connector_id.clone(),
            status: flow.status.clone(),
            error: flow.error.clone(),
            account_label: flow
                .credentials
                .as_ref()
                .map(|c| c.account_label.clone())
                .filter(|s| !s.is_empty()),
            credentials: flow.credentials.clone(),
        })
    }
}

/// Complete discovery output for a remote MCP server.
#[derive(Debug, Clone)]
pub struct McpOAuthDiscovery {
    pub protected_resource: ProtectedResourceMetadata,
    pub auth_server: AuthorizationServerMetadata,
    pub scopes: Vec<String>,
}

/// Runs RFC 6750 → RFC 9728 → RFC 8414 discovery against a remote MCP endpoint.
pub async fn discover_mcp_oauth(
    client: &reqwest::Client,
    mcp_url: &str,
) -> Result<McpOAuthDiscovery, McpError> {
    let trimmed = mcp_url.trim().trim_end_matches('/');
    let mut challenge = WwwAuthenticateChallenge::default();

    // Step 1: Probe MCP server without token to capture 401 WWW-Authenticate (RFC 6750).
    let probe = client
        .post(trimmed)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": { "name": "androidcode", "version": "0.1.0" }
            }
        }))
        .send()
        .await;

    if let Ok(resp) = probe {
        if let Some(hdr) = resp
            .headers()
            .get(reqwest::header::WWW_AUTHENTICATE)
            .and_then(|v| v.to_str().ok())
        {
            challenge = parse_www_authenticate(hdr);
        }
    }

    // Step 2: RFC 9728 Protected Resource Metadata discovery.
    let prm = discover_protected_resource(client, trimmed, challenge.resource_metadata.as_deref())
        .await
        .unwrap_or_default();

    let mut auth_issuers = prm.authorization_servers.clone();
    if auth_issuers.is_empty() {
        if let Some(origin) = extract_origin(trimmed) {
            auth_issuers.push(origin);
        }
    }

    // Step 3: RFC 8414 / OIDC Authorization Server Metadata discovery.
    let mut last_err = None;
    let mut found_as = None;
    for issuer in &auth_issuers {
        match discover_auth_server(client, issuer).await {
            Ok(meta) if !meta.authorization_endpoint.is_empty() && !meta.token_endpoint.is_empty() => {
                found_as = Some(meta);
                break;
            }
            Ok(_) => {
                last_err = Some(McpError::Protocol(format!(
                    "Incomplete OAuth metadata from issuer '{issuer}'"
                )));
            }
            Err(e) => {
                last_err = Some(e);
            }
        }
    }

    let auth_server = found_as.ok_or_else(|| {
        last_err.unwrap_or_else(|| {
            McpError::Protocol(format!(
                "Could not discover OAuth Authorization Server metadata for '{trimmed}'"
            ))
        })
    })?;

    let mut scopes = Vec::new();
    if let Some(sc) = challenge.scope.as_deref() {
        scopes.extend(sc.split_whitespace().map(ToString::to_string));
    }
    if scopes.is_empty() && !prm.scopes_supported.is_empty() {
        scopes.extend(prm.scopes_supported.iter().cloned());
    }

    Ok(McpOAuthDiscovery {
        protected_resource: prm,
        auth_server,
        scopes,
    })
}

/// Parses `WWW-Authenticate: Bearer realm="...", resource_metadata="...", scope="..."`.
pub fn parse_www_authenticate(header: &str) -> WwwAuthenticateChallenge {
    let trimmed = header.trim();
    let mut out = WwwAuthenticateChallenge::default();
    if trimmed.is_empty() {
        return out;
    }

    let mut parts = trimmed.splitn(2, char::is_whitespace);
    out.scheme = parts.next().unwrap_or("").trim().to_string();
    let rest = parts.next().unwrap_or("").trim();
    if rest.is_empty() {
        return out;
    }

    let bytes = rest.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i] == b',' || bytes[i].is_ascii_whitespace()) {
            i += 1;
        }
        let key_start = i;
        while i < bytes.len() && bytes[i] != b'=' && bytes[i] != b',' {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            break;
        }
        let key = rest[key_start..i].trim().to_ascii_lowercase();
        i += 1; // skip '='
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let val = if i < bytes.len() && bytes[i] == b'"' {
            i += 1;
            let mut s = String::new();
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    s.push(bytes[i + 1] as char);
                    i += 2;
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    s.push(bytes[i] as char);
                    i += 1;
                }
            }
            s
        } else {
            let val_start = i;
            while i < bytes.len() && bytes[i] != b',' {
                i += 1;
            }
            rest[val_start..i].trim().to_string()
        };

        match key.as_str() {
            "resource_metadata" => out.resource_metadata = Some(val),
            "scope" => out.scope = Some(val),
            "realm" => out.realm = Some(val),
            "error" => out.error = Some(val),
            "error_description" => out.error_description = Some(val),
            _ => {}
        }
    }

    out
}

async fn discover_protected_resource(
    client: &reqwest::Client,
    mcp_url: &str,
    explicit_metadata_url: Option<&str>,
) -> Result<ProtectedResourceMetadata, McpError> {
    let mut candidates = Vec::new();
    if let Some(u) = explicit_metadata_url.map(str::trim).filter(|s| !s.is_empty()) {
        candidates.push(u.to_string());
    }
    if let Some((origin, path)) = split_origin_and_path(mcp_url) {
        if !path.is_empty() && path != "/" {
            candidates.push(format!(
                "{origin}/.well-known/oauth-protected-resource/{}",
                path.trim_start_matches('/')
            ));
        }
        candidates.push(format!("{origin}/.well-known/oauth-protected-resource"));
    }

    for url in candidates {
        if let Ok(resp) = client.get(&url).header("Accept", "application/json").send().await {
            if resp.status().is_success() {
                if let Ok(meta) = resp.json::<ProtectedResourceMetadata>().await {
                    return Ok(meta);
                }
            }
        }
    }
    Err(McpError::Protocol(format!(
        "No RFC 9728 protected resource metadata found for '{mcp_url}'"
    )))
}

async fn discover_auth_server(
    client: &reqwest::Client,
    issuer: &str,
) -> Result<AuthorizationServerMetadata, McpError> {
    let trimmed = issuer.trim().trim_end_matches('/');
    let mut candidates = Vec::new();
    if let Some((origin, path)) = split_origin_and_path(trimmed) {
        if !path.is_empty() && path != "/" {
            let clean_path = path.trim_start_matches('/');
            candidates.push(format!("{origin}/.well-known/oauth-authorization-server/{clean_path}"));
            candidates.push(format!("{origin}/.well-known/openid-configuration/{clean_path}"));
            candidates.push(format!("{trimmed}/.well-known/oauth-authorization-server"));
            candidates.push(format!("{trimmed}/.well-known/openid-configuration"));
        }
        candidates.push(format!("{origin}/.well-known/oauth-authorization-server"));
        candidates.push(format!("{origin}/.well-known/openid-configuration"));
    } else {
        candidates.push(format!("{trimmed}/.well-known/oauth-authorization-server"));
        candidates.push(format!("{trimmed}/.well-known/openid-configuration"));
    }

    let mut last_status = None;
    for url in candidates {
        if let Ok(resp) = client.get(&url).header("Accept", "application/json").send().await {
            if resp.status().is_success() {
                if let Ok(meta) = resp.json::<AuthorizationServerMetadata>().await {
                    return Ok(meta);
                }
            } else {
                last_status = Some(resp.status().as_u16());
            }
        }
    }
    Err(McpError::Protocol(format!(
        "Failed to discover OAuth Authorization Server metadata for '{trimmed}' (last HTTP status: {:?})",
        last_status
    )))
}

/// RFC 7591 Dynamic Client Registration for native mobile loopback clients.
pub async fn register_dynamic_client(
    client: &reqwest::Client,
    registration_endpoint: &str,
    redirect_uri: &str,
    client_name: &str,
) -> Result<(String, Option<String>), McpError> {
    let body = json!({
        "client_name": client_name,
        "redirect_uris": [redirect_uri],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    });

    let resp = client
        .post(registration_endpoint)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| McpError::Transport(format!("DCR request failed: {e}")))?;

    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| McpError::Transport(format!("read DCR body: {e}")))?;

    if !status.is_success() {
        return Err(McpError::HttpStatus {
            status: status.as_u16(),
            body: text,
        });
    }

    let parsed: Value = serde_json::from_str(&text)?;
    let client_id = parsed
        .get("client_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| McpError::Protocol("DCR response missing client_id".into()))?
        .to_string();
    let client_secret = parsed
        .get("client_secret")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    Ok((client_id, client_secret))
}

/// Generates a 256-bit CSPRNG PKCE verifier, its RFC 7636 `S256` challenge, and state nonce.
pub fn generate_pkce_pair() -> PkcePair {
    let mut verifier_bytes = [0u8; 32];
    let u1 = Uuid::new_v4();
    let u2 = Uuid::new_v4();
    verifier_bytes[..16].copy_from_slice(u1.as_bytes());
    verifier_bytes[16..].copy_from_slice(u2.as_bytes());
    let code_verifier = URL_SAFE_NO_PAD.encode(verifier_bytes);
    let code_challenge = pkce_s256_challenge(&code_verifier);
    let state = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    PkcePair {
        code_verifier,
        code_challenge,
        state,
    }
}

/// Computes `BASE64URL-ENCODE(SHA256(ASCII(code_verifier)))` per RFC 7636 §4.2.
pub fn pkce_s256_challenge(code_verifier: &str) -> String {
    let digest = Sha256::digest(code_verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

/// Constructs the OAuth 2.1 authorization URL ready for Chrome Custom Tabs.
pub fn build_authorize_url(
    auth_endpoint: &str,
    client_id: &str,
    redirect_uri: &str,
    pkce: &PkcePair,
    scope: &str,
    resource: Option<&str>,
    extra_params: &BTreeMap<String, String>,
) -> String {
    let mut params: Vec<(&str, String)> = vec![
        ("response_type", "code".to_string()),
        ("client_id", client_id.to_string()),
        ("redirect_uri", redirect_uri.to_string()),
        ("code_challenge", pkce.code_challenge.clone()),
        ("code_challenge_method", "S256".to_string()),
        ("state", pkce.state.clone()),
    ];
    if !scope.trim().is_empty() {
        params.push(("scope", scope.trim().to_string()));
    }
    if let Some(res) = resource.map(str::trim).filter(|s| !s.is_empty()) {
        params.push(("resource", res.to_string()));
    }
    for (k, v) in extra_params {
        if !k.trim().is_empty() && !v.trim().is_empty() {
            params.push((k.as_str(), v.clone()));
        }
    }

    let query = params
        .into_iter()
        .map(|(k, v)| format!("{}={}", percent_encode_query(k), percent_encode_query(&v)))
        .collect::<Vec<_>>()
        .join("&");

    let sep = if auth_endpoint.contains('?') { '&' } else { '?' };
    format!("{auth_endpoint}{sep}{query}")
}

#[allow(clippy::too_many_arguments)]
pub async fn exchange_code_for_token(
    client: &reqwest::Client,
    token_endpoint: &str,
    code: &str,
    redirect_uri: &str,
    client_id: &str,
    client_secret: Option<&str>,
    code_verifier: &str,
    resource: Option<&str>,
    fallback_scope: &str,
) -> Result<StoredOAuthCredentials, McpError> {
    let mut form: Vec<(&str, &str)> = vec![
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", redirect_uri),
        ("client_id", client_id),
        ("code_verifier", code_verifier),
    ];
    if let Some(secret) = client_secret.filter(|s| !s.is_empty()) {
        form.push(("client_secret", secret));
    }
    if let Some(res) = resource.filter(|s| !s.is_empty()) {
        form.push(("resource", res));
    }

    let resp = client
        .post(token_endpoint)
        .header("Accept", "application/json")
        .form(&form)
        .send()
        .await
        .map_err(|e| McpError::Transport(format!("OAuth token exchange failed: {e}")))?;

    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| McpError::Transport(format!("read OAuth token body: {e}")))?;
    if !status.is_success() {
        return Err(McpError::HttpStatus {
            status: status.as_u16(),
            body: text,
        });
    }

    parse_token_response(
        &text,
        client_id,
        client_secret,
        token_endpoint,
        resource,
        fallback_scope,
        None,
    )
}

/// Refreshes an expired OAuth 2.1 access token using `refresh_token`.
pub async fn refresh_access_token(
    client: &reqwest::Client,
    creds: &StoredOAuthCredentials,
) -> Result<StoredOAuthCredentials, McpError> {
    let refresh_token = creds
        .refresh_token
        .as_deref()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| McpError::Protocol("No refresh_token available to renew OAuth session".into()))?;

    let mut form: Vec<(&str, &str)> = vec![
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
        ("client_id", creds.client_id.as_str()),
    ];
    if let Some(secret) = creds.client_secret.as_deref().filter(|s| !s.is_empty()) {
        form.push(("client_secret", secret));
    }
    if let Some(res) = creds.resource.as_deref().filter(|s| !s.is_empty()) {
        form.push(("resource", res));
    }

    let resp = client
        .post(&creds.token_endpoint)
        .header("Accept", "application/json")
        .form(&form)
        .send()
        .await
        .map_err(|e| McpError::Transport(format!("OAuth token refresh failed: {e}")))?;

    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| McpError::Transport(format!("read OAuth refresh body: {e}")))?;
    if !status.is_success() {
        return Err(McpError::HttpStatus {
            status: status.as_u16(),
            body: text,
        });
    }

    parse_token_response(
        &text,
        &creds.client_id,
        creds.client_secret.as_deref(),
        &creds.token_endpoint,
        creds.resource.as_deref(),
        &creds.scope,
        Some(refresh_token),
    )
}

fn parse_token_response(
    body: &str,
    client_id: &str,
    client_secret: Option<&str>,
    token_endpoint: &str,
    resource: Option<&str>,
    fallback_scope: &str,
    previous_refresh: Option<&str>,
) -> Result<StoredOAuthCredentials, McpError> {
    let parsed: Value = serde_json::from_str(body)?;
    let access_token = parsed
        .get("access_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| McpError::Protocol("OAuth token response missing access_token".into()))?
        .to_string();

    let refresh_token = parsed
        .get("refresh_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| previous_refresh.map(ToString::to_string));

    let expires_at_ms = parsed
        .get("expires_in")
        .and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
        .map(|secs| Utc::now().timestamp_millis().saturating_add(secs.saturating_mul(1000)));

    let token_type = parsed
        .get("token_type")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Bearer")
        .to_string();

    let scope = parsed
        .get("scope")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(fallback_scope)
        .to_string();

    // Best-effort account label from OIDC id_token JWT payload (no network call needed!)
    let account_label = parsed
        .get("id_token")
        .and_then(Value::as_str)
        .and_then(extract_jwt_account_label)
        .unwrap_or_default();

    Ok(StoredOAuthCredentials {
        access_token,
        refresh_token,
        expires_at_ms,
        token_type,
        scope,
        client_id: client_id.to_string(),
        client_secret: client_secret.map(ToString::to_string),
        token_endpoint: token_endpoint.to_string(),
        resource: resource.map(ToString::to_string),
        account_label,
    })
}

fn extract_jwt_account_label(jwt: &str) -> Option<String> {
    let payload_b64 = jwt.split('.').nth(1)?;
    let decoded = URL_SAFE_NO_PAD.decode(payload_b64).ok()?;
    let json: Value = serde_json::from_slice(&decoded).ok()?;
    for key in ["email", "preferred_username", "upn", "name"] {
        if let Some(v) = json.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
            return Some(v.to_string());
        }
    }
    None
}

fn extract_origin(url: &str) -> Option<String> {
    split_origin_and_path(url).map(|(origin, _)| origin)
}

fn split_origin_and_path(url: &str) -> Option<(String, String)> {
    let scheme_end = url.find("://")?;
    let after_scheme = &url[scheme_end + 3..];
    match after_scheme.find('/') {
        Some(idx) => {
            let origin = url[..scheme_end + 3 + idx].to_string();
            let path = after_scheme[idx..]
                .split(['?', '#'])
                .next()
                .unwrap_or("")
                .to_string();
            Some((origin, path))
        }
        None => Some((url.split(['?', '#']).next().unwrap_or(url).to_string(), String::new())),
    }
}

pub fn percent_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub fn parse_query_string(query: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for pair in query.trim_start_matches('?').split('&') {
        if pair.is_empty() {
            continue;
        }
        let mut parts = pair.splitn(2, '=');
        let raw_k = parts.next().unwrap_or("");
        let raw_v = parts.next().unwrap_or("");
        let k = percent_decode_query(raw_k);
        let v = percent_decode_query(raw_v);
        if !k.is_empty() {
            out.insert(k, v);
        }
    }
    out
}

pub fn percent_decode_query(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                    if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                        out.push(val);
                        i += 3;
                        continue;
                    }
                }
                out.push(b'%');
                i += 1;
            }
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn pkce_s256_matches_rfc7636_appendix_b_vector() {
        // RFC 7636 Appendix B test vector
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let expected = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
        assert_eq!(pkce_s256_challenge(verifier), expected);
    }

    #[test]
    fn parse_www_authenticate_extracts_rfc9728_and_scope() {
        let hdr = r#"Bearer realm="mcp", resource_metadata="https://mcp.notion.com/.well-known/oauth-protected-resource", scope="read write", error="invalid_token""#;
        let parsed = parse_www_authenticate(hdr);
        assert_eq!(parsed.scheme, "Bearer");
        assert_eq!(
            parsed.resource_metadata.as_deref(),
            Some("https://mcp.notion.com/.well-known/oauth-protected-resource")
        );
        assert_eq!(parsed.scope.as_deref(), Some("read write"));
        assert_eq!(parsed.error.as_deref(), Some("invalid_token"));
    }

    #[test]
    fn parse_query_string_decodes_code_and_state() {
        let map = parse_query_string("code=abc%2F123+xyz&state=st_99");
        assert_eq!(map.get("code").map(String::as_str), Some("abc/123 xyz"));
        assert_eq!(map.get("state").map(String::as_str), Some("st_99"));
    }

    #[tokio::test]
    async fn full_rfc9728_rfc8414_rfc7591_pkce_exchange_and_refresh_e2e() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind mock oauth");
        let port = listener.local_addr().expect("addr").port();
        let base = format!("http://127.0.0.1:{port}");
        let base_srv = base.clone();

        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let b = base_srv.clone();
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 8192];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let req_str = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req_str.lines().next().unwrap_or("");
                    let path = first_line.split_whitespace().nth(1).unwrap_or("/");
                    let (status, extra_hdr, body) = match path {
                        "/mcp" => (
                            "401 Unauthorized",
                            format!(
                                "WWW-Authenticate: Bearer resource_metadata=\"{b}/.well-known/oauth-protected-resource\", scope=\"read write\"\r\n"
                            ),
                            "{}".to_string(),
                        ),
                        "/.well-known/oauth-protected-resource" => (
                            "200 OK",
                            String::new(),
                            json!({
                                "resource": format!("{b}/mcp"),
                                "authorization_servers": [b],
                                "scopes_supported": ["read", "write"]
                            })
                            .to_string(),
                        ),
                        "/.well-known/oauth-authorization-server" => (
                            "200 OK",
                            String::new(),
                            json!({
                                "issuer": b,
                                "authorization_endpoint": format!("{b}/authorize"),
                                "token_endpoint": format!("{b}/token"),
                                "registration_endpoint": format!("{b}/register"),
                                "code_challenge_methods_supported": ["S256"]
                            })
                            .to_string(),
                        ),
                        "/register" => (
                            "201 Created",
                            String::new(),
                            json!({ "client_id": "dcr_client_123" }).to_string(),
                        ),
                        "/token" => {
                            let is_refresh = req_str.contains("grant_type=refresh_token");
                            let tok = if is_refresh { "tok_refreshed_2" } else { "tok_initial_1" };
                            (
                                "200 OK",
                                String::new(),
                                json!({
                                    "access_token": tok,
                                    "refresh_token": "ref_secret_abc",
                                    "token_type": "Bearer",
                                    "expires_in": 3600,
                                    "scope": "read write"
                                })
                                .to_string(),
                            )
                        }
                        _ => ("404 Not Found", String::new(), "{}".to_string()),
                    };
                    let resp = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n{extra_hdr}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                });
            }
        });

        let mgr = OAuthFlowManager::new();
        let started = mgr
            .start_flow(StartOAuthRequest {
                connector_id: "mcp.notion".into(),
                server_url: format!("{base}/mcp"),
                redirect_uri: "http://127.0.0.1:44444/oauth/callback".into(),
                client_name: "AndroidCode".into(),
                scopes: vec![],
                pre_registered_client_id: None,
                pre_registered_client_secret: None,
                explicit_authorization_endpoint: None,
                explicit_token_endpoint: None,
                include_resource_param: true,
                extra_auth_params: BTreeMap::new(),
            })
            .await
            .expect("start oauth flow");

        assert!(started.auth_url.contains("client_id=dcr_client_123"));
        assert!(started.auth_url.contains("code_challenge_method=S256"));
        assert!(started.auth_url.contains(&format!("state={}", started.state)));

        let cb = parse_query_string(&format!("code=auth_code_777&state={}", started.state));
        let (cid, creds) = mgr.complete_callback(&cb).await.expect("complete callback");
        assert_eq!(cid, "mcp.notion");
        assert_eq!(creds.access_token, "tok_initial_1");
        assert_eq!(creds.refresh_token.as_deref(), Some("ref_secret_abc"));

        let polled = mgr.poll_flow(&started.state).await.expect("polled");
        assert_eq!(polled.status, OAuthFlowStatus::Succeeded);

        let http = OAuthFlowManager::build_http_client().expect("http");
        let refreshed = refresh_access_token(&http, &creds).await.expect("refresh");
        assert_eq!(refreshed.access_token, "tok_refreshed_2");
    }
}
