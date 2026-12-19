//! Deduplicated per-provider OAuth token refresh & GitHub Copilot short-lived token exchange.
//!
//! Single-use refresh tokens (e.g., Codex, MiniMax Code) are protected by per-token
//! in-flight deduplication so concurrent background quota polls and chat requests
//! never double-spend the same refresh token.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::sync::Arc;

use chrono::Utc;
use reqwest::Client;
use serde_json::{json, Value};
use tokio::sync::Mutex;

use crate::catalog::OAuthProviderSpec;
use crate::crypto_auth::DpopDeviceKey;
use crate::gated::quota_parsers::is_valid_aws_region;
use crate::oauth_flow::{build_kimi_headers, OAuthTokenBundle, TRAE_UA};

pub const DEFAULT_REFRESH_LEAD_MS: i64 = 5 * 60 * 1000;

#[derive(Debug, Clone)]
pub enum RefreshOutcome {
    Refreshed(Box<OAuthTokenBundle>),
    /// Provider uses long-lived credentials with no refresh grant (e.g., Zed, Devin, Muse, Qoder).
    NotSupported,
    /// Permanent auth revocation (`invalid_grant`, `refresh_token_reused`, etc.) — user must re-login.
    Unrecoverable(String),
    /// Transient network or 5xx error — existing token may still be retried.
    TransientError(String),
}

/// Prevents concurrent double-refresh of single-use refresh tokens.
#[derive(Clone, Default)]
pub struct TokenRefreshDeduplicator {
    locks: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>,
}

impl TokenRefreshDeduplicator {
    pub async fn lock_for(&self, connection_id: &str) -> Arc<Mutex<()>> {
        let mut map = self.locks.lock().await;
        Arc::clone(
            map.entry(connection_id.to_string())
                .or_insert_with(|| Arc::new(Mutex::new(()))),
        )
    }
}

pub fn needs_refresh(spec: &OAuthProviderSpec, bundle: &OAuthTokenBundle) -> bool {
    if bundle.auth_type != "oauth" {
        return false;
    }
    if bundle.access_token.is_empty() && bundle.refresh_token.is_some() {
        return true;
    }
    let Some(exp_ms) = bundle.expires_at_ms else {
        return false;
    };
    let lead = spec
        .oauth
        .get("refreshLeadMs")
        .and_then(Value::as_i64)
        .unwrap_or(DEFAULT_REFRESH_LEAD_MS);
    Utc::now().timestamp_millis() + lead >= exp_ms
}

fn is_permanent_oauth_error(status: u16, body: &str) -> bool {
    if status != 400 && status != 401 && status != 403 {
        return false;
    }
    let lower = body.to_ascii_lowercase();
    lower.contains("invalid_grant")
        || lower.contains("refresh_token_reused")
        || lower.contains("refresh_token_expired")
        || lower.contains("refresh_token_invalidated")
        || lower.contains("unauthorized_client")
}

/// Refreshes an OAuth token bundle for the given provider.
pub async fn refresh_provider_token(
    client: &Client,
    spec: &OAuthProviderSpec,
    current: &OAuthTokenBundle,
) -> RefreshOutcome {
    let Some(refresh_token) = current
        .refresh_token
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    else {
        return RefreshOutcome::NotSupported;
    };

    match spec.id.as_str() {
        "claude" => {
            let url = spec
                .oauth_str("tokenUrl")
                .unwrap_or("https://console.anthropic.com/v1/oauth/token");
            let client_id = spec.oauth_str("clientId").unwrap_or("");
            refresh_json_oauth(client, url, client_id, refresh_token, current).await
        }
        "codex" => {
            let url = spec
                .oauth_str("tokenUrl")
                .unwrap_or("https://auth.openai.com/oauth/token");
            let client_id = spec.oauth_str("clientId").unwrap_or("");
            refresh_json_oauth(client, url, client_id, refresh_token, current).await
        }
        "antigravity" | "gemini-cli" => {
            let url = spec
                .oauth_str("tokenUrl")
                .unwrap_or("https://oauth2.googleapis.com/token");
            let client_id = spec.oauth_str("clientId").unwrap_or("");
            let client_secret = spec.oauth_str("clientSecret").unwrap_or("");
            refresh_form_oauth(
                client,
                url,
                &[
                    ("grant_type", "refresh_token"),
                    ("refresh_token", refresh_token),
                    ("client_id", client_id),
                    ("client_secret", client_secret),
                ],
                &[],
                current,
            )
            .await
        }
        "xai" | "grok-cli" => {
            let url = spec
                .oauth_str("refreshUrl")
                .or_else(|| spec.oauth_str("tokenUrl"))
                .unwrap_or("https://auth.x.ai/oauth2/token");
            let client_id = spec.oauth_str("clientId").unwrap_or("");
            refresh_form_oauth(
                client,
                url,
                &[
                    ("grant_type", "refresh_token"),
                    ("refresh_token", refresh_token),
                    ("client_id", client_id),
                ],
                &[],
                current,
            )
            .await
        }
        "kimi" => {
            let url = spec
                .oauth_str("refreshUrl")
                .or_else(|| spec.oauth_str("tokenUrl"))
                .unwrap_or("https://auth.kimi.com/api/oauth/token");
            let client_id = spec
                .oauth_str("clientId")
                .unwrap_or("17e5f671-d194-4dfb-9706-5516cb48c098");
            let dev_id = current
                .public_metadata
                .get("deviceId")
                .and_then(Value::as_str)
                .unwrap_or("");
            let hdrs = build_kimi_headers(dev_id);
            let hdr_refs: Vec<(&str, &str)> = hdrs.iter().map(|(k, v)| (*k, v.as_str())).collect();
            refresh_form_oauth(
                client,
                url,
                &[
                    ("grant_type", "refresh_token"),
                    ("refresh_token", refresh_token),
                    ("client_id", client_id),
                ],
                &hdr_refs,
                current,
            )
            .await
        }
        "github" => {
            let url = spec
                .oauth_str("tokenUrl")
                .unwrap_or("https://github.com/login/oauth/access_token");
            let client_id = spec.oauth_str("clientId").unwrap_or("");
            refresh_form_oauth(
                client,
                url,
                &[
                    ("grant_type", "refresh_token"),
                    ("refresh_token", refresh_token),
                    ("client_id", client_id),
                ],
                &[],
                current,
            )
            .await
        }
        "cline" | "clinepass" => {
            let url = spec
                .oauth_str("refreshUrl")
                .unwrap_or("https://api.cline.bot/api/v1/auth/refresh");
            let res = match client
                .post(url)
                .header("Accept", "application/json")
                .json(&json!({
                    "refreshToken": refresh_token,
                    "grantType": "refresh_token",
                    "clientType": "extension",
                }))
                .send()
                .await
            {
                Ok(r) => r,
                Err(e) => return RefreshOutcome::TransientError(e.to_string()),
            };
            let status = res.status().as_u16();
            let text = res.text().await.unwrap_or_default();
            if !(200..300).contains(&status) {
                if is_permanent_oauth_error(status, &text) {
                    return RefreshOutcome::Unrecoverable(format!("Cline refresh HTTP {status}"));
                }
                return RefreshOutcome::TransientError(format!("Cline refresh HTTP {status}"));
            }
            let body: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
            let d = body.get("data").unwrap_or(&body);
            let Some(at) = d.get("accessToken").and_then(Value::as_str) else {
                return RefreshOutcome::TransientError("Missing accessToken".into());
            };
            let mut updated = current.clone();
            updated.access_token = at.to_string();
            if let Some(rt) = d.get("refreshToken").and_then(Value::as_str) {
                updated.refresh_token = Some(rt.to_string());
            }
            updated.expires_at_ms = OAuthTokenBundle::expires_in_to_ms(
                d.get("expiresIn")
                    .or_else(|| d.get("expires_in"))
                    .and_then(Value::as_i64)
                    .or(Some(3600)),
            );
            RefreshOutcome::Refreshed(Box::new(updated))
        }
        "codebuddy-cn" | "codebuddy-intl" | "workbuddy" => {
            let url = spec
                .oauth_str("refreshUrl")
                .unwrap_or("https://copilot.tencent.com/v2/plugin/auth/token/refresh");
            let domain = if spec.id == "codebuddy-intl" {
                "www.codebuddy.ai"
            } else {
                "copilot.tencent.com"
            };
            let ua = spec.oauth_str("userAgent").unwrap_or("CLI/2.108.1");
            let res = match client
                .post(url)
                .header("Accept", "application/json")
                .header("Content-Type", "application/json")
                .header("User-Agent", ua)
                .header("X-Requested-With", "XMLHttpRequest")
                .header("X-Domain", domain)
                .header("X-Refresh-Token", refresh_token)
                .header("X-Auth-Refresh-Source", "plugin")
                .header("X-Product", "SaaS")
                .body("{}")
                .send()
                .await
            {
                Ok(r) => r,
                Err(e) => return RefreshOutcome::TransientError(e.to_string()),
            };
            if !res.status().is_success() {
                return RefreshOutcome::TransientError(format!(
                    "CodeBuddy refresh HTTP {}",
                    res.status()
                ));
            }
            let body: Value = res.json().await.unwrap_or_else(|_| json!({}));
            if body.get("code").and_then(Value::as_i64) != Some(0) {
                return RefreshOutcome::Unrecoverable("CodeBuddy refresh rejected".into());
            }
            let Some(at) = body.pointer("/data/accessToken").and_then(Value::as_str) else {
                return RefreshOutcome::TransientError("Missing accessToken".into());
            };
            let mut updated = current.clone();
            updated.access_token = at.to_string();
            if let Some(rt) = body
                .pointer("/data/refreshToken")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                updated.refresh_token = Some(rt.to_string());
            }
            updated.expires_at_ms = OAuthTokenBundle::expires_in_to_ms(
                body.pointer("/data/expiresIn").and_then(Value::as_i64),
            );
            RefreshOutcome::Refreshed(Box::new(updated))
        }
        "minimax-code" | "minimax-code-global" => {
            let url = if spec.id == "minimax-code" {
                "https://account.minimax.cn/oauth2/token"
            } else {
                "https://account.minimax.io/oauth2/token"
            };
            refresh_form_oauth(
                client,
                url,
                &[
                    ("grant_type", "refresh_token"),
                    ("refresh_token", refresh_token),
                    ("client_id", "mcode-public"),
                    ("scope", "agent.default"),
                    ("audience", "agent-backend"),
                ],
                &[],
                current,
            )
            .await
        }
        "trae" => {
            let url = spec
                .oauth_str("exchangeTokenUrl")
                .unwrap_or("https://api.marscode.com/cloudide/api/v3/trae/oauth/ExchangeToken");
            let res = match client
                .post(url)
                .header("Accept", "application/json")
                .header("User-Agent", TRAE_UA)
                .json(&json!({
                    "ClientID": "ono9krqynydwx5",
                    "RefreshToken": refresh_token,
                    "ClientSecret": "-",
                    "UserID": ""
                }))
                .send()
                .await
            {
                Ok(r) => r,
                Err(e) => return RefreshOutcome::TransientError(e.to_string()),
            };
            if !res.status().is_success() {
                return RefreshOutcome::TransientError(format!(
                    "Trae refresh HTTP {}",
                    res.status()
                ));
            }
            let body: Value = res.json().await.unwrap_or_else(|_| json!({}));
            let res_obj = body
                .get("Result")
                .or_else(|| body.get("result"))
                .unwrap_or(&body);
            let Some(at) = res_obj
                .get("AccessToken")
                .or_else(|| res_obj.get("accessToken"))
                .and_then(Value::as_str)
            else {
                return RefreshOutcome::TransientError("Trae refresh missing AccessToken".into());
            };
            let mut updated = current.clone();
            updated.access_token = at.to_string();
            if let Some(rt) = res_obj
                .get("RefreshToken")
                .or_else(|| res_obj.get("refreshToken"))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                updated.refresh_token = Some(rt.to_string());
            }
            updated.expires_at_ms = OAuthTokenBundle::expires_in_to_ms(Some(14 * 86400));
            RefreshOutcome::Refreshed(Box::new(updated))
        }
        "kiro" => refresh_kiro(client, spec, refresh_token, current).await,
        "aws-quick" => refresh_aws_quick(client, refresh_token, current).await,
        "chatgpt-dynamic" => {
            let Some(cid) = current
                .public_metadata
                .get("clientId")
                .and_then(Value::as_str)
            else {
                return RefreshOutcome::Unrecoverable("Missing dynamic client_id".into());
            };
            let url = spec
                .oauth_str("tokenUrl")
                .unwrap_or("https://auth.openai.com/api/accounts/oauth/token");
            refresh_form_oauth(
                client,
                url,
                &[
                    ("grant_type", "refresh_token"),
                    ("refresh_token", refresh_token),
                    ("client_id", cid),
                    ("resource", "https://api.openai.com/v1"),
                ],
                &[],
                current,
            )
            .await
        }
        "google-ai-plan" => refresh_google_ai_plan(client, spec, refresh_token, current).await,
        _ => RefreshOutcome::NotSupported,
    }
}

async fn refresh_json_oauth(
    client: &Client,
    url: &str,
    client_id: &str,
    refresh_token: &str,
    current: &OAuthTokenBundle,
) -> RefreshOutcome {
    let res = match client
        .post(url)
        .header("Accept", "application/json")
        .json(&json!({
            "grant_type": "refresh_token",
            "refresh_token": refresh_token,
            "client_id": client_id,
        }))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return RefreshOutcome::TransientError(e.to_string()),
    };
    parse_standard_refresh_response(res, current).await
}

async fn refresh_form_oauth(
    client: &Client,
    url: &str,
    form: &[(&str, &str)],
    extra_headers: &[(&str, &str)],
    current: &OAuthTokenBundle,
) -> RefreshOutcome {
    let mut req = client
        .post(url)
        .header("Accept", "application/json")
        .form(form);
    for (k, v) in extra_headers {
        req = req.header(*k, *v);
    }
    let res = match req.send().await {
        Ok(r) => r,
        Err(e) => return RefreshOutcome::TransientError(e.to_string()),
    };
    parse_standard_refresh_response(res, current).await
}

async fn parse_standard_refresh_response(
    res: reqwest::Response,
    current: &OAuthTokenBundle,
) -> RefreshOutcome {
    let status = res.status().as_u16();
    let text = res.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        if is_permanent_oauth_error(status, &text) {
            return RefreshOutcome::Unrecoverable(format!("Refresh rejected (HTTP {status})"));
        }
        return RefreshOutcome::TransientError(format!("Refresh failed (HTTP {status})"));
    }
    let data: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
    if let Some(err) = data.get("error").and_then(Value::as_str) {
        if is_permanent_oauth_error(400, err) {
            return RefreshOutcome::Unrecoverable(err.to_string());
        }
        return RefreshOutcome::TransientError(err.to_string());
    }
    let Some(at) = data.get("access_token").and_then(Value::as_str) else {
        return RefreshOutcome::TransientError("Refresh response missing access_token".into());
    };
    let mut updated = current.clone();
    updated.access_token = at.to_string();
    if let Some(rt) = data
        .get("refresh_token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        updated.refresh_token = Some(rt.to_string());
    }
    if let Some(id_tok) = data
        .get("id_token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        updated.id_token = Some(id_tok.to_string());
    }
    if let Some(exp) = data.get("expires_in").and_then(Value::as_i64) {
        updated.expires_at_ms = OAuthTokenBundle::expires_in_to_ms(Some(exp));
    }
    RefreshOutcome::Refreshed(Box::new(updated))
}

async fn refresh_kiro(
    client: &Client,
    spec: &OAuthProviderSpec,
    refresh_token: &str,
    current: &OAuthTokenBundle,
) -> RefreshOutcome {
    let client_id = current
        .public_metadata
        .get("clientId")
        .and_then(Value::as_str);
    let client_secret = current
        .secret_extras
        .get("clientSecret")
        .and_then(Value::as_str);
    if let (Some(cid), Some(csec)) = (client_id, client_secret) {
        let region = current
            .public_metadata
            .get("region")
            .and_then(Value::as_str)
            .unwrap_or("us-east-1");
        if !is_valid_aws_region(region) {
            return RefreshOutcome::Unrecoverable(format!("Invalid AWS region: {region}"));
        }
        let endpoint = format!("https://oidc.{region}.amazonaws.com/token");
        let res = match client
            .post(&endpoint)
            .header("Accept", "application/json")
            .json(&json!({
                "clientId": cid,
                "clientSecret": csec,
                "refreshToken": refresh_token,
                "grantType": "refresh_token",
            }))
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => return RefreshOutcome::TransientError(e.to_string()),
        };
        let status = res.status().as_u16();
        let text = res.text().await.unwrap_or_default();
        if !(200..300).contains(&status) {
            if is_permanent_oauth_error(status, &text) {
                return RefreshOutcome::Unrecoverable(format!("Kiro refresh HTTP {status}"));
            }
            return RefreshOutcome::TransientError(format!("Kiro refresh HTTP {status}"));
        }
        let data: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
        let Some(at) = data.get("accessToken").and_then(Value::as_str) else {
            return RefreshOutcome::TransientError("Kiro refresh missing accessToken".into());
        };
        let mut updated = current.clone();
        updated.access_token = at.to_string();
        if let Some(rt) = data.get("refreshToken").and_then(Value::as_str) {
            updated.refresh_token = Some(rt.to_string());
        }
        updated.expires_at_ms =
            OAuthTokenBundle::expires_in_to_ms(data.get("expiresIn").and_then(Value::as_i64));
        return RefreshOutcome::Refreshed(Box::new(updated));
    }

    let social_url = spec
        .oauth_str("socialRefreshUrl")
        .unwrap_or("https://prod.us-east-1.auth.desktop.kiro.dev/refreshToken");
    let res = match client
        .post(social_url)
        .header("Accept", "application/json")
        .header("User-Agent", "kiro-cli/1.0.0")
        .json(&json!({ "refreshToken": refresh_token }))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return RefreshOutcome::TransientError(e.to_string()),
    };
    if !res.status().is_success() {
        return RefreshOutcome::TransientError(format!(
            "Kiro social refresh HTTP {}",
            res.status()
        ));
    }
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    let Some(at) = data.get("accessToken").and_then(Value::as_str) else {
        return RefreshOutcome::TransientError("Missing accessToken".into());
    };
    let mut updated = current.clone();
    updated.access_token = at.to_string();
    if let Some(rt) = data.get("refreshToken").and_then(Value::as_str) {
        updated.refresh_token = Some(rt.to_string());
    }
    updated.expires_at_ms =
        OAuthTokenBundle::expires_in_to_ms(data.get("expiresIn").and_then(Value::as_i64));
    RefreshOutcome::Refreshed(Box::new(updated))
}

async fn refresh_aws_quick(
    client: &Client,
    refresh_token: &str,
    current: &OAuthTokenBundle,
) -> RefreshOutcome {
    let region = current
        .public_metadata
        .get("idcRegion")
        .and_then(Value::as_str)
        .unwrap_or("us-east-1");
    if !is_valid_aws_region(region) {
        return RefreshOutcome::Unrecoverable(format!("Invalid AWS region: {region}"));
    }
    let Some(cid) = current
        .public_metadata
        .get("clientId")
        .and_then(Value::as_str)
    else {
        return RefreshOutcome::Unrecoverable("Missing AWS Quick clientId".into());
    };
    let csec = current
        .secret_extras
        .get("clientSecret")
        .and_then(Value::as_str)
        .unwrap_or("");
    let mut body = json!({
        "grantType": "refresh_token",
        "clientId": cid,
        "refreshToken": refresh_token,
    });
    if !csec.is_empty() {
        body["clientSecret"] = json!(csec);
    }
    let res = match client
        .post(format!("https://oidc.{region}.amazonaws.com/token"))
        .header("Accept", "application/json")
        .json(&body)
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return RefreshOutcome::TransientError(e.to_string()),
    };
    let status = res.status().as_u16();
    let text = res.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        if is_permanent_oauth_error(status, &text) {
            return RefreshOutcome::Unrecoverable(format!("AWS Quick refresh HTTP {status}"));
        }
        return RefreshOutcome::TransientError(format!("AWS Quick refresh HTTP {status}"));
    }
    let data: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
    let Some(at) = data
        .get("accessToken")
        .or_else(|| data.get("access_token"))
        .and_then(Value::as_str)
    else {
        return RefreshOutcome::TransientError("Missing accessToken".into());
    };
    let mut updated = current.clone();
    updated.access_token = at.to_string();
    if let Some(rt) = data
        .get("refreshToken")
        .or_else(|| data.get("refresh_token"))
        .and_then(Value::as_str)
    {
        updated.refresh_token = Some(rt.to_string());
    }
    if let Some(it) = data
        .get("idToken")
        .or_else(|| data.get("id_token"))
        .and_then(Value::as_str)
    {
        updated.id_token = Some(it.to_string());
        updated.secret_extras.insert("idToken".into(), json!(it));
    }
    updated.expires_at_ms = OAuthTokenBundle::expires_in_to_ms(
        data.get("expiresIn")
            .or_else(|| data.get("expires_in"))
            .and_then(Value::as_i64),
    );
    RefreshOutcome::Refreshed(Box::new(updated))
}

async fn refresh_google_ai_plan(
    client: &Client,
    spec: &OAuthProviderSpec,
    refresh_token: &str,
    current: &OAuthTokenBundle,
) -> RefreshOutcome {
    let Some(dpop_val) = current.secret_extras.get("dpopKey") else {
        return RefreshOutcome::Unrecoverable("Missing DPoP device key".into());
    };
    let Ok(dpop_key) = serde_json::from_value::<DpopDeviceKey>(dpop_val.clone()) else {
        return RefreshOutcome::Unrecoverable("Corrupt DPoP device key".into());
    };
    let token_url = spec
        .oauth_str("tokenUrl")
        .unwrap_or("https://oauth2.googleapis.com/token");
    let client_id = current
        .public_metadata
        .get("clientId")
        .and_then(Value::as_str)
        .or_else(|| spec.oauth_str("clientId"))
        .unwrap_or("");
    let client_secret = current
        .secret_extras
        .get("clientSecret")
        .and_then(Value::as_str)
        .or_else(|| spec.oauth_str("clientSecret"))
        .unwrap_or("");
    let mut form = vec![
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
        ("client_id", client_id),
    ];
    if !client_secret.is_empty() {
        form.push(("client_secret", client_secret));
    }
    let mut nonce = current
        .secret_extras
        .get("dpopNonce")
        .and_then(Value::as_str)
        .map(str::to_string);
    for attempt in 0..2 {
        let Ok(proof) = dpop_key.sign_proof("POST", token_url, nonce.as_deref(), None) else {
            return RefreshOutcome::Unrecoverable("Failed to sign DPoP proof".into());
        };
        let res = match client
            .post(token_url)
            .header("Accept", "application/json")
            .header("DPoP", proof)
            .form(&form)
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => return RefreshOutcome::TransientError(e.to_string()),
        };
        let next_nonce = res
            .headers()
            .get("dpop-nonce")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let status = res.status().as_u16();
        let text = res.text().await.unwrap_or_default();
        if (200..300).contains(&status) {
            let data: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
            if let Some(at) = data.get("access_token").and_then(Value::as_str) {
                let mut updated = current.clone();
                updated.access_token = at.to_string();
                if let Some(rt) = data.get("refresh_token").and_then(Value::as_str) {
                    updated.refresh_token = Some(rt.to_string());
                }
                if let Some(n) = next_nonce.or(nonce) {
                    updated.secret_extras.insert("dpopNonce".into(), json!(n));
                }
                updated.expires_at_ms = OAuthTokenBundle::expires_in_to_ms(
                    data.get("expires_in").and_then(Value::as_i64),
                );
                return RefreshOutcome::Refreshed(Box::new(updated));
            }
        }
        if attempt == 0
            && next_nonce.is_some()
            && text.to_ascii_lowercase().contains("use_dpop_nonce")
        {
            nonce = next_nonce;
            continue;
        }
        if is_permanent_oauth_error(status, &text) {
            return RefreshOutcome::Unrecoverable(format!("Google AI Plan refresh HTTP {status}"));
        }
        return RefreshOutcome::TransientError(format!("Google AI Plan refresh HTTP {status}"));
    }
    RefreshOutcome::TransientError("DPoP refresh exceeded retries".into())
}

/// Exchanges a long-lived GitHub OAuth token for a short-lived GitHub Copilot inference token.
pub async fn refresh_copilot_token(
    client: &Client,
    spec: &OAuthProviderSpec,
    github_access_token: &str,
) -> Result<(String, i64), String> {
    let url = spec
        .oauth_str("copilotTokenUrl")
        .unwrap_or("https://api.github.com/copilot_internal/v2/token");
    let api_ver = spec.oauth_str("apiVersion").unwrap_or("2025-04-01");
    let ua = spec
        .oauth_str("userAgent")
        .unwrap_or("GitHubCopilotChat/0.38.0");
    let res = client
        .get(url)
        .header("Authorization", format!("token {github_access_token}"))
        .header("Accept", "application/json")
        .header("User-Agent", ua)
        .header("Editor-Version", "vscode/1.110.0")
        .header("Editor-Plugin-Version", "copilot-chat/0.38.0")
        .header("x-github-api-version", api_ver)
        .send()
        .await
        .map_err(|e| format!("Copilot token exchange failed: {e}"))?;
    if !res.status().is_success() {
        let status = res.status();
        let t = res.text().await.unwrap_or_default();
        return Err(format!("Copilot token exchange HTTP {status}: {t}"));
    }
    let data: Value = res.json().await.map_err(|e| e.to_string())?;
    let tok = data
        .get("token")
        .and_then(Value::as_str)
        .ok_or("Copilot token response missing token")?
        .to_string();
    let exp_sec = data
        .get("expires_at")
        .and_then(Value::as_i64)
        .unwrap_or_else(|| Utc::now().timestamp() + 1500);
    Ok((tok, exp_sec))
}
