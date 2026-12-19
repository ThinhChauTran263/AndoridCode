//! Real OAuth 2.0 / PKCE / Device Code / RSA / X25519 / DPoP authentication flows
//! for all 32 Model OAuth providers in `ac-ported-graphrag`.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::sync::Mutex;

use base64::engine::general_purpose::{STANDARD as B64_STD, URL_SAFE_NO_PAD as B64_URL};
use base64::Engine;
use chrono::Utc;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use uuid::Uuid;

use crate::catalog::OAuthProviderSpec;
use crate::crypto_auth::{
    encode_query_params, extract_codex_account_info, extract_email_from_jwt, generate_pkce,
    parse_callback_params, random_hex, DpopDeviceKey, XiaomiMimoKeypair, ZedRsaKeypair,
};
use crate::gated::quota_parsers::{is_loopback_redirect_uri, is_valid_aws_region};

pub const ANTIGRAVITY_LOAD_CODE_ASSIST_UA: &str = "google-api-nodejs-client/9.15.1";
pub const TRAE_UA: &str = "Trae/1.0.0 androidcode";
pub const GROK_CLI_PAGER_UA: &str = "grok-pager/1.0.44 grok-shell/1.0.44 (linux; x86_64)";
pub const WINDSURF_UA: &str = "Mozilla/5.0 (Linux; Android 15) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Mobile Safari/537.36";

const TRAE_LOGIN_GUIDANCE_URLS: [&str; 3] = [
    "https://api.marscode.com/cloudide/api/v3/trae/GetLoginGuidance",
    "https://api.trae.ai/cloudide/api/v3/trae/GetLoginGuidance",
    "https://www.trae.ai/cloudide/api/v3/trae/GetLoginGuidance",
];

const TRAE_API_ORIGINS: [&str; 4] = [
    "https://api.marscode.com",
    "https://api.trae.ai",
    "https://www.trae.ai",
    "https://www.marscode.com",
];

/// Non-secret + secret OAuth credential bundle returned upon completing any sign-in or import.
/// Secrets (`access_token`, `refresh_token`, `id_token`, `dpop_key`, `copilot_token`, `client_secret`)
/// are stored exclusively in Android Keystore + zeroized `SecretStore`, NEVER in SQLite.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OAuthTokenBundle {
    pub auth_type: String,
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub id_token: Option<String>,
    #[serde(default)]
    pub expires_at_ms: Option<i64>,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default)]
    pub plan: Option<String>,
    /// Sensitive per-provider fields persisted inside Keystore bundle only (e.g., `dpopKey`,
    /// `clientSecret`, `copilotToken`, `zcodeJwtToken`, `zaiBusinessToken`, `auth1Token`,
    /// `oauthAccessToken`, `firebaseIdToken`, `mimoPassToken`).
    #[serde(default)]
    pub secret_extras: Map<String, Value>,
    /// Non-secret metadata persisted in SQLite `metadata_json` (e.g., `projectId`, `region`,
    /// `authMethod`, `chatgptAccountId`, `userId`, `systemId`, `organizationId`, `tenantUrl`,
    /// `clientId`, `deviceId`, `apiServerUrl`).
    #[serde(default)]
    pub public_metadata: Map<String, Value>,
}

impl OAuthTokenBundle {
    pub fn expires_in_to_ms(expires_in_secs: Option<i64>) -> Option<i64> {
        let secs = expires_in_secs?;
        if secs <= 0 {
            return None;
        }
        Some(Utc::now().timestamp_millis() + secs.saturating_mul(1000))
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthStartOptions {
    #[serde(default)]
    pub region: Option<String>,
    #[serde(default)]
    pub start_url: Option<String>,
    #[serde(default)]
    pub auth_method: Option<String>,
    #[serde(default)]
    pub client_id: Option<String>,
    #[serde(default)]
    pub client_secret: Option<String>,
    #[serde(default)]
    pub stage: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthStartResult {
    pub session_id: String,
    pub state: String,
    pub provider_id: String,
    pub flow_type: String,
    pub auth_url: Option<String>,
    pub verification_uri: Option<String>,
    pub verification_uri_complete: Option<String>,
    pub user_code: Option<String>,
    pub interval_sec: u64,
    pub expires_in_sec: u64,
    pub redirect_uri: Option<String>,
    pub supports_manual_code: bool,
    pub supports_manual_url: bool,
}

#[derive(Debug)]
pub struct PendingOAuthSession {
    pub session_id: String,
    pub provider_id: String,
    pub flow_type: String,
    pub state: String,
    pub code_verifier: String,
    pub code_challenge: String,
    pub redirect_uri: String,
    pub device_code: Option<String>,
    pub interval_sec: u64,
    pub expires_at_ms: i64,
    pub extra: Map<String, Value>,
    pub dpop_key: Option<DpopDeviceKey>,
    pub zed_private_key_b64: Option<String>,
    pub mimo_keypair: Mutex<Option<XiaomiMimoKeypair>>,
}

#[derive(Debug, Clone)]
pub enum OAuthPollOutcome {
    Pending { slow_down: bool },
    Completed(Box<OAuthTokenBundle>),
    Failed(String),
}

impl OAuthPollOutcome {
    pub fn completed(bundle: OAuthTokenBundle) -> Self {
        Self::Completed(Box::new(bundle))
    }
}

pub fn build_kimi_headers(device_id: &str) -> [(&'static str, String); 5] {
    let resolved = if device_id.trim().is_empty() {
        format!("androidcode-{}", Utc::now().timestamp_millis())
    } else {
        device_id.trim().to_string()
    };
    [
        ("X-Msh-Platform", "androidcode".to_string()),
        ("X-Msh-Version", "4.2.0".to_string()),
        ("X-Msh-Device-Name", "android".to_string()),
        ("X-Msh-Device-Model", "Android arm64".to_string()),
        ("X-Msh-Device-Id", resolved),
    ]
}

fn json_str<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a str> {
    for key in keys {
        if let Some(s) = v.get(*key).and_then(Value::as_str) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

fn json_path_str(v: &Value, paths: &[&[&str]]) -> Option<String> {
    for path in paths {
        let mut cur = v;
        let mut ok = true;
        for seg in *path {
            if let Some(next) = cur.get(*seg) {
                cur = next;
            } else {
                ok = false;
                break;
            }
        }
        if ok {
            if let Some(s) = cur.as_str() {
                let t = s.trim();
                if !t.is_empty() {
                    return Some(t.to_string());
                }
            } else if let Some(n) = cur.as_i64() {
                return Some(n.to_string());
            }
        }
    }
    None
}

fn json_i64(v: &Value, keys: &[&str]) -> Option<i64> {
    for key in keys {
        if let Some(n) = v.get(*key).and_then(Value::as_i64) {
            return Some(n);
        }
        if let Some(f) = v.get(*key).and_then(Value::as_f64) {
            if f.is_finite() {
                return Some(f as i64);
            }
        }
        if let Some(s) = v.get(*key).and_then(Value::as_str) {
            if let Ok(n) = s.trim().parse::<i64>() {
                return Some(n);
            }
        }
    }
    None
}

pub fn start_oauth_session_id() -> String {
    format!("moauth_{}", Uuid::new_v4().simple())
}

/// Initiates an OAuth, Device Code, RSA native-app, X25519, or DPoP login session.
pub async fn start_oauth_flow(
    client: &Client,
    spec: &OAuthProviderSpec,
    redirect_uri: &str,
    options: &OAuthStartOptions,
) -> Result<(OAuthStartResult, PendingOAuthSession), String> {
    let session_id = start_oauth_session_id();
    let verifier_bytes = if spec.id == "xai" { 96 } else { 32 };
    let pkce = generate_pkce(verifier_bytes)?;
    let now_ms = Utc::now().timestamp_millis();

    let mut session = PendingOAuthSession {
        session_id: session_id.clone(),
        provider_id: spec.id.clone(),
        flow_type: spec.flow_type.clone(),
        state: pkce.state.clone(),
        code_verifier: pkce.verifier.clone(),
        code_challenge: pkce.challenge.clone(),
        redirect_uri: redirect_uri.to_string(),
        device_code: None,
        interval_sec: 3,
        expires_at_ms: now_ms + 10 * 60 * 1000,
        extra: Map::new(),
        dpop_key: None,
        zed_private_key_b64: None,
        mimo_keypair: Mutex::new(None),
    };

    match spec.id.as_str() {
        "claude" => {
            let client_id = spec
                .oauth_str("clientId")
                .ok_or("Missing Claude clientId")?;
            let authorize_url = spec
                .oauth_str("authorizeUrl")
                .ok_or("Missing Claude authorizeUrl")?;
            let scope = spec.oauth_scopes_joined();
            let q = encode_query_params(&[
                ("code", "true"),
                ("client_id", client_id),
                ("response_type", "code"),
                ("redirect_uri", redirect_uri),
                ("scope", &scope),
                ("code_challenge", &session.code_challenge),
                ("code_challenge_method", "S256"),
                ("state", &session.state),
            ]);
            let url = format!("{authorize_url}?{q}");
            let res = build_browser_start_result(&session, url, true, true);
            Ok((res, session))
        }
        "codex" => {
            if !is_loopback_redirect_uri(redirect_uri) {
                return Err("Codex redirect_uri must be an http:// loopback URL".to_string());
            }
            let client_id = spec.oauth_str("clientId").ok_or("Missing Codex clientId")?;
            let authorize_url = spec
                .oauth_str("authorizeUrl")
                .ok_or("Missing Codex authorizeUrl")?;
            let scope = spec.oauth_scopes_joined();
            let mut params: Vec<(String, String)> = vec![
                ("response_type".into(), "code".into()),
                ("client_id".into(), client_id.into()),
                ("redirect_uri".into(), redirect_uri.into()),
                ("scope".into(), scope),
                ("code_challenge".into(), session.code_challenge.clone()),
                ("code_challenge_method".into(), "S256".into()),
            ];
            if let Some(extra) = spec.oauth.get("extraParams").and_then(Value::as_object) {
                for (k, v) in extra {
                    if let Some(s) = v.as_str() {
                        params.push((k.clone(), s.to_string()));
                    } else if let Some(b) = v.as_bool() {
                        params.push((k.clone(), b.to_string()));
                    }
                }
            }
            params.push(("state".into(), session.state.clone()));
            let pairs: Vec<(&str, &str)> = params
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            let url = format!("{authorize_url}?{}", encode_query_params(&pairs));
            let res = build_browser_start_result(&session, url, true, true);
            Ok((res, session))
        }
        "antigravity" | "gemini-cli" => {
            let client_id = spec
                .oauth_str("clientId")
                .ok_or("Missing Google OAuth clientId")?;
            let authorize_url = spec
                .oauth_str("authorizeUrl")
                .ok_or("Missing Google authorizeUrl")?;
            let scope = spec.oauth_scopes_joined();
            let q = encode_query_params(&[
                ("client_id", client_id),
                ("response_type", "code"),
                ("redirect_uri", redirect_uri),
                ("scope", &scope),
                ("state", &session.state),
                ("access_type", "offline"),
                ("prompt", "consent"),
            ]);
            let url = format!("{authorize_url}?{q}");
            let res = build_browser_start_result(&session, url, true, true);
            Ok((res, session))
        }
        "chatgpt-dynamic" => {
            let authorize_url = spec
                .oauth_str("authorizeUrl")
                .unwrap_or("https://auth.openai.com/oauth/authorize");
            let scope = spec.oauth_scopes_joined();
            let existing_client_id = options
                .client_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let client_id = existing_client_id.unwrap_or("dynamic_agent_client");
            let mut params = vec![
                ("response_type", "code"),
                ("client_id", client_id),
                ("redirect_uri", redirect_uri),
                ("scope", &scope),
                ("code_challenge", &session.code_challenge),
                ("code_challenge_method", "S256"),
                ("state", &session.state),
                ("resource", "https://api.openai.com/v1"),
            ];
            if existing_client_id.is_none() {
                params.push(("agent_name_hint", "AndroidCode"));
            } else {
                session
                    .extra
                    .insert("clientId".into(), Value::String(client_id.to_string()));
            }
            let url = format!("{authorize_url}?{}", encode_query_params(&params));
            let res = build_browser_start_result(&session, url, true, true);
            Ok((res, session))
        }
        "google-ai-plan" => {
            let client_id = options
                .client_id
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| spec.oauth_str("clientId"))
                .ok_or("Missing Google AI Ultra Plan clientId")?;
            let client_secret = options
                .client_secret
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| spec.oauth_str("clientSecret"))
                .unwrap_or("");
            let authorize_url = spec
                .oauth_str("authorizeUrl")
                .unwrap_or("https://accounts.google.com/o/oauth2/v2/auth");
            let scope = spec.oauth_scopes_joined();
            let dpop_key = DpopDeviceKey::generate()?;
            let jkt = dpop_key.thumbprint();
            session.dpop_key = Some(dpop_key);
            session
                .extra
                .insert("clientId".into(), Value::String(client_id.to_string()));
            if !client_secret.is_empty() {
                session.extra.insert(
                    "clientSecret".into(),
                    Value::String(client_secret.to_string()),
                );
            }
            let q = encode_query_params(&[
                ("client_id", client_id),
                ("response_type", "code"),
                ("redirect_uri", redirect_uri),
                ("scope", &scope),
                ("state", &session.state),
                ("code_challenge", &session.code_challenge),
                ("code_challenge_method", "S256"),
                ("access_type", "offline"),
                ("prompt", "consent"),
                ("dpop_jkt", &jkt),
            ]);
            let url = format!("{authorize_url}?{q}");
            let res = build_browser_start_result(&session, url, true, true);
            Ok((res, session))
        }
        "xai" => {
            let client_id = spec.oauth_str("clientId").ok_or("Missing xAI clientId")?;
            let authorize_url = spec
                .oauth_str("authorizeUrl")
                .unwrap_or("https://auth.x.ai/oauth2/authorize");
            let scope = spec.oauth_scopes_joined();
            let nonce = random_hex(16)?;
            let q = encode_query_params(&[
                ("response_type", "code"),
                ("client_id", client_id),
                ("redirect_uri", redirect_uri),
                ("scope", &scope),
                ("code_challenge", &session.code_challenge),
                ("code_challenge_method", "S256"),
                ("state", &session.state),
                ("nonce", &nonce),
                ("plan", "generic"),
                ("referrer", "cli-proxy-api"),
            ]);
            let url = format!("{authorize_url}?{q}");
            let res = build_browser_start_result(&session, url, true, true);
            Ok((res, session))
        }
        "cline" | "clinepass" => {
            let authorize_url = spec
                .oauth_str("authorizeUrl")
                .ok_or("Missing Cline authorizeUrl")?;
            let q = encode_query_params(&[
                ("client_type", "extension"),
                ("callback_url", redirect_uri),
                ("redirect_uri", redirect_uri),
            ]);
            let url = format!("{authorize_url}?{q}");
            let res = build_browser_start_result(&session, url, true, true);
            Ok((res, session))
        }
        "kimchi" => {
            let web_app = spec
                .oauth_str("webAppUrl")
                .unwrap_or("https://app.kimchi.dev")
                .trim_end_matches('/');
            let q = encode_query_params(&[("callback", redirect_uri), ("state", &session.state)]);
            let url = format!("{web_app}/cli-auth?{q}");
            let res = build_browser_start_result(&session, url, true, true);
            Ok((res, session))
        }
        "devin" => {
            let client_id = spec
                .oauth_str("clientId")
                .unwrap_or("3GUryQ7ldAeKEuD2obYnppsnmj58eP5u");
            let q = encode_query_params(&[
                ("response_type", "token"),
                ("client_id", client_id),
                ("redirect_uri", redirect_uri),
                ("state", &session.state),
                ("prompt", "login"),
                ("redirect_parameters_type", "query"),
                ("workflow", "onboarding"),
            ]);
            let url = format!("https://www.windsurf.com/windsurf/signin?{q}");
            let res = build_browser_start_result(&session, url, true, true);
            Ok((res, session))
        }
        "trae" => {
            let trace_id = Uuid::new_v4().to_string();
            session.state = trace_id.clone();
            let login_host = fetch_trae_login_guidance(client, &trace_id).await?;
            let machine_id = Uuid::new_v4().to_string();
            let base = if login_host.starts_with("http") {
                login_host
            } else {
                format!("https://{}", login_host.trim_start_matches('/'))
            };
            let mut parsed =
                url::Url::parse(&base).map_err(|e| format!("Invalid Trae loginHost: {e}"))?;
            parsed.set_path("/authorization");
            let q = encode_query_params(&[
                ("login_version", "1"),
                ("auth_from", "trae"),
                ("login_channel", "native_ide"),
                ("plugin_version", "local"),
                ("auth_type", "local"),
                ("client_id", "ono9krqynydwx5"),
                ("redirect", "0"),
                ("login_trace_id", &trace_id),
                ("auth_callback_url", redirect_uri),
                ("machine_id", &machine_id),
                ("device_id", "0"),
                ("x_device_id", "0"),
                ("x_machine_id", &machine_id),
                ("x_device_brand", "android"),
                ("x_device_type", "mobile"),
                ("x_os_version", "android"),
                ("x_env", ""),
                ("x_app_version", "3.5.54"),
                ("x_app_type", "stable"),
            ]);
            parsed.set_query(Some(&q));
            let res = build_browser_start_result(&session, parsed.to_string(), true, true);
            Ok((res, session))
        }
        "zed" => {
            let port = url::Url::parse(redirect_uri)
                .ok()
                .and_then(|u| u.port())
                .unwrap_or(58443);
            let kp = ZedRsaKeypair::generate()?;
            let system_id = Uuid::new_v4().to_string();
            session.zed_private_key_b64 = Some(kp.private_key_pkcs8_b64);
            session
                .extra
                .insert("systemId".into(), Value::String(system_id.clone()));
            let port_s = port.to_string();
            let q = encode_query_params(&[
                ("native_app_port", &port_s),
                ("native_app_public_key", &kp.public_key_pkcs1_b64url_padded),
                ("system_id", &system_id),
            ]);
            let url = format!("https://zed.dev/native_app_signin?{q}");
            let res = build_browser_start_result(&session, url, false, true);
            Ok((res, session))
        }
        "xiaomi-mimo" => {
            let kp = XiaomiMimoKeypair::generate()?;
            let pk_b64 = kp.public_key_spki_b64.clone();
            if let Ok(mut guard) = session.mimo_keypair.lock() {
                *guard = Some(kp);
            }
            let platform_url = spec
                .oauth_str("platformUrl")
                .unwrap_or("https://platform.xiaomimimo.com")
                .trim_end_matches('/');
            let key_name = format!(
                "androidcode-xmd-{}",
                &Uuid::new_v4().simple().to_string()[..8]
            );
            let q = encode_query_params(&[
                ("pk", &pk_b64),
                ("redirect_uri", redirect_uri),
                ("kn", "mimocode"),
                ("key_name", &key_name),
            ]);
            let url = format!("{platform_url}/authorize?{q}");
            let res = build_browser_start_result(&session, url, false, true);
            Ok((res, session))
        }
        "aws-quick" => {
            let port = url::Url::parse(redirect_uri)
                .ok()
                .and_then(|u| u.port())
                .unwrap_or(18080);
            let nonce = random_hex(16)?;
            let stage = options
                .stage
                .as_deref()
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| matches!(s.as_str(), "prod" | "beta" | "integ" | "dev"))
                .unwrap_or_else(|| "prod".to_string());
            let app_version = spec.oauth_str("appVersion").unwrap_or("1.2.4660");
            let disc_base = if stage == "prod" {
                "https://quick.aws.com/sn"
            } else {
                "https://devtest.quicksuite.aws.dev/sn"
            };
            let surface = format!("desktop:{nonce}:{port}:{app_version}");
            session.extra.insert("nonce".into(), Value::String(nonce));
            session.extra.insert("stage".into(), Value::String(stage));
            session.extra.insert("port".into(), json!(port));
            let q = encode_query_params(&[("qwSurface", &surface)]);
            let url = format!("{disc_base}?{q}");
            let res = build_browser_start_result(&session, url, false, true);
            Ok((res, session))
        }
        "claude-web" | "gemini-web" => {
            let login_url = spec
                .oauth_str("loginUrl")
                .unwrap_or(if spec.id == "claude-web" {
                    "https://claude.ai"
                } else {
                    "https://gemini.google.com"
                });
            let res = OAuthStartResult {
                session_id: session.session_id.clone(),
                state: session.state.clone(),
                provider_id: spec.id.clone(),
                flow_type: "web_cookie".to_string(),
                auth_url: Some(login_url.to_string()),
                verification_uri: Some(login_url.to_string()),
                verification_uri_complete: None,
                user_code: None,
                interval_sec: 0,
                expires_in_sec: 600,
                redirect_uri: None,
                supports_manual_code: true,
                supports_manual_url: false,
            };
            Ok((res, session))
        }
        // ── Device-code / polling flows ───────────────────────────────────
        "github" => start_github_device_flow(client, spec, session).await,
        "kimi" => start_kimi_device_flow(client, spec, session).await,
        "kilocode" => start_kilocode_device_flow(client, spec, session).await,
        "qoder" | "qoder-cn" => start_qoder_device_flow(spec, session),
        "kiro" => start_kiro_device_flow(client, spec, session, options).await,
        "codebuddy-cn" | "codebuddy-intl" | "workbuddy" => {
            start_tencent_buddy_flow(client, spec, session).await
        }
        "minimax-code" | "minimax-code-global" => {
            start_minimax_device_flow(client, spec, session).await
        }
        "muse" => start_muse_device_flow(client, spec, session).await,
        "grok-cli" => start_grok_cli_device_flow(client, spec, session).await,
        "cursor" => start_cursor_device_flow(spec, session),
        "glm" => start_glm_cli_poll_flow(client, spec, session).await,
        other => Err(format!("Unsupported OAuth provider: {other}")),
    }
}

fn build_browser_start_result(
    session: &PendingOAuthSession,
    auth_url: String,
    supports_manual_code: bool,
    supports_manual_url: bool,
) -> OAuthStartResult {
    OAuthStartResult {
        session_id: session.session_id.clone(),
        state: session.state.clone(),
        provider_id: session.provider_id.clone(),
        flow_type: session.flow_type.clone(),
        auth_url: Some(auth_url),
        verification_uri: None,
        verification_uri_complete: None,
        user_code: None,
        interval_sec: 2,
        expires_in_sec: 600,
        redirect_uri: Some(session.redirect_uri.clone()),
        supports_manual_code,
        supports_manual_url,
    }
}

async fn fetch_trae_login_guidance(client: &Client, trace_id: &str) -> Result<String, String> {
    let body = json!({ "loginTraceID": trace_id, "login_trace_id": trace_id });
    let mut last_err = "no successful response".to_string();
    for url in TRAE_LOGIN_GUIDANCE_URLS {
        match client
            .post(url)
            .header("Accept", "application/json")
            .header("User-Agent", TRAE_UA)
            .json(&body)
            .send()
            .await
        {
            Ok(res) if res.status().is_success() => {
                if let Ok(data) = res.json::<Value>().await {
                    if let Some(host) = json_path_str(
                        &data,
                        &[
                            &["Result", "LoginHost"],
                            &["Result", "loginHost"],
                            &["Result", "LoginURL"],
                            &["result", "loginHost"],
                            &["data", "Result", "LoginHost"],
                            &["data", "loginHost"],
                            &["LoginHost"],
                            &["loginHost"],
                        ],
                    ) {
                        return Ok(host);
                    }
                    last_err = format!("{url} missing LoginHost");
                }
            }
            Ok(res) => last_err = format!("{url} HTTP {}", res.status()),
            Err(e) => last_err = format!("{url} {e}"),
        }
    }
    Err(format!("Trae GetLoginGuidance failed: {last_err}"))
}

async fn start_github_device_flow(
    client: &Client,
    spec: &OAuthProviderSpec,
    mut session: PendingOAuthSession,
) -> Result<(OAuthStartResult, PendingOAuthSession), String> {
    let url = spec
        .oauth_str("deviceCodeUrl")
        .unwrap_or("https://github.com/login/device/code");
    let client_id = spec
        .oauth_str("clientId")
        .ok_or("Missing GitHub clientId")?;
    let scopes = spec.oauth_scopes_joined();
    let res = client
        .post(url)
        .header("Accept", "application/json")
        .form(&[("client_id", client_id), ("scope", scopes.as_str())])
        .send()
        .await
        .map_err(|e| format!("GitHub device code request failed: {e}"))?;
    if !res.status().is_success() {
        let t = res.text().await.unwrap_or_default();
        return Err(format!("GitHub device code failed: {t}"));
    }
    let data: Value = res.json().await.map_err(|e| e.to_string())?;
    let device_code = json_str(&data, &["device_code"])
        .ok_or("Missing device_code")?
        .to_string();
    let user_code = json_str(&data, &["user_code"]).map(str::to_string);
    let verification_uri = json_str(&data, &["verification_uri"])
        .unwrap_or("https://github.com/login/device")
        .to_string();
    let interval = json_i64(&data, &["interval"]).unwrap_or(5).max(1) as u64;
    let expires_in = json_i64(&data, &["expires_in"]).unwrap_or(900).max(60) as u64;
    session.device_code = Some(device_code);
    session.interval_sec = interval;
    session.expires_at_ms = Utc::now().timestamp_millis() + (expires_in as i64) * 1000;
    let out = OAuthStartResult {
        session_id: session.session_id.clone(),
        state: session.state.clone(),
        provider_id: spec.id.clone(),
        flow_type: "device_code".to_string(),
        auth_url: Some(verification_uri.clone()),
        verification_uri: Some(verification_uri),
        verification_uri_complete: None,
        user_code,
        interval_sec: interval,
        expires_in_sec: expires_in,
        redirect_uri: None,
        supports_manual_code: false,
        supports_manual_url: false,
    };
    Ok((out, session))
}

async fn start_kimi_device_flow(
    client: &Client,
    spec: &OAuthProviderSpec,
    mut session: PendingOAuthSession,
) -> Result<(OAuthStartResult, PendingOAuthSession), String> {
    let url = spec
        .oauth_str("deviceCodeUrl")
        .unwrap_or("https://auth.kimi.com/api/oauth/device_authorization");
    let client_id = spec
        .oauth_str("clientId")
        .unwrap_or("17e5f671-d194-4dfb-9706-5516cb48c098");
    let device_id = Uuid::new_v4().to_string();
    let mut req = client
        .post(url)
        .header("Accept", "application/json")
        .form(&[("client_id", client_id)]);
    for (k, v) in build_kimi_headers(&device_id) {
        req = req.header(k, v);
    }
    let res = req
        .send()
        .await
        .map_err(|e| format!("Kimi device code failed: {e}"))?;
    if !res.status().is_success() {
        let t = res.text().await.unwrap_or_default();
        return Err(format!("Kimi device code error: {t}"));
    }
    let data: Value = res.json().await.map_err(|e| e.to_string())?;
    let device_code = json_str(&data, &["device_code"])
        .ok_or("Missing Kimi device_code")?
        .to_string();
    let user_code = json_str(&data, &["user_code"]).map(str::to_string);
    let auth_dev_url = spec
        .oauth_str("authorizeDeviceUrl")
        .unwrap_or("https://www.kimi.com/code/authorize_device");
    let verification_uri = json_str(&data, &["verification_uri"])
        .unwrap_or(auth_dev_url)
        .to_string();
    let verification_uri_complete = json_str(&data, &["verification_uri_complete"])
        .map(str::to_string)
        .or_else(|| {
            user_code
                .as_deref()
                .map(|uc| format!("{auth_dev_url}?user_code={uc}"))
        });
    let interval = json_i64(&data, &["interval"]).unwrap_or(5).max(1) as u64;
    let expires_in = json_i64(&data, &["expires_in"]).unwrap_or(600).max(60) as u64;
    session.device_code = Some(device_code);
    session.interval_sec = interval;
    session.expires_at_ms = Utc::now().timestamp_millis() + (expires_in as i64) * 1000;
    session
        .extra
        .insert("kimiDeviceId".into(), Value::String(device_id));
    let out = OAuthStartResult {
        session_id: session.session_id.clone(),
        state: session.state.clone(),
        provider_id: spec.id.clone(),
        flow_type: "device_code".to_string(),
        auth_url: verification_uri_complete
            .clone()
            .or_else(|| Some(verification_uri.clone())),
        verification_uri: Some(verification_uri),
        verification_uri_complete,
        user_code,
        interval_sec: interval,
        expires_in_sec: expires_in,
        redirect_uri: None,
        supports_manual_code: false,
        supports_manual_url: false,
    };
    Ok((out, session))
}

async fn start_kilocode_device_flow(
    client: &Client,
    spec: &OAuthProviderSpec,
    mut session: PendingOAuthSession,
) -> Result<(OAuthStartResult, PendingOAuthSession), String> {
    let url = spec
        .oauth_str("initiateUrl")
        .ok_or("Missing KiloCode initiateUrl")?;
    let res = client
        .post(url)
        .header("Content-Type", "application/json")
        .send()
        .await
        .map_err(|e| format!("KiloCode initiate failed: {e}"))?;
    if res.status().as_u16() == 429 {
        return Err("Too many pending authorization requests. Please try again later.".to_string());
    }
    if !res.status().is_success() {
        let t = res.text().await.unwrap_or_default();
        return Err(format!("KiloCode initiate failed: {t}"));
    }
    let data: Value = res.json().await.map_err(|e| e.to_string())?;
    let code = json_str(&data, &["code"])
        .ok_or("Missing KiloCode code")?
        .to_string();
    let verification_uri = json_str(&data, &["verificationUrl"])
        .ok_or("Missing KiloCode verificationUrl")?
        .to_string();
    let expires_in = json_i64(&data, &["expiresIn"]).unwrap_or(300).max(60) as u64;
    session.device_code = Some(code.clone());
    session.interval_sec = 3;
    session.expires_at_ms = Utc::now().timestamp_millis() + (expires_in as i64) * 1000;
    let out = OAuthStartResult {
        session_id: session.session_id.clone(),
        state: session.state.clone(),
        provider_id: spec.id.clone(),
        flow_type: "device_code".to_string(),
        auth_url: Some(verification_uri.clone()),
        verification_uri: Some(verification_uri.clone()),
        verification_uri_complete: Some(verification_uri),
        user_code: Some(code),
        interval_sec: 3,
        expires_in_sec: expires_in,
        redirect_uri: None,
        supports_manual_code: false,
        supports_manual_url: false,
    };
    Ok((out, session))
}

fn start_qoder_device_flow(
    spec: &OAuthProviderSpec,
    mut session: PendingOAuthSession,
) -> Result<(OAuthStartResult, PendingOAuthSession), String> {
    let login_url = spec
        .oauth_str("loginUrl")
        .unwrap_or("https://qoder.com/device/selectAccounts");
    let nonce = Uuid::new_v4().to_string();
    let machine_id = Uuid::new_v4().to_string();
    let q = encode_query_params(&[
        ("challenge", &session.code_challenge),
        ("challenge_method", "S256"),
        ("machine_id", &machine_id),
        ("nonce", &nonce),
    ]);
    let complete_url = format!("{login_url}?{q}");
    let user_code = nonce
        .chars()
        .take(8)
        .collect::<String>()
        .to_ascii_uppercase();
    session.device_code = Some(nonce);
    session.interval_sec = 2;
    session.expires_at_ms = Utc::now().timestamp_millis() + 300_000;
    session
        .extra
        .insert("qoderMachineId".into(), Value::String(machine_id));
    let out = OAuthStartResult {
        session_id: session.session_id.clone(),
        state: session.state.clone(),
        provider_id: spec.id.clone(),
        flow_type: "device_code".to_string(),
        auth_url: Some(complete_url.clone()),
        verification_uri: Some(login_url.to_string()),
        verification_uri_complete: Some(complete_url),
        user_code: Some(user_code),
        interval_sec: 2,
        expires_in_sec: 300,
        redirect_uri: None,
        supports_manual_code: false,
        supports_manual_url: false,
    };
    Ok((out, session))
}

async fn start_kiro_device_flow(
    client: &Client,
    spec: &OAuthProviderSpec,
    mut session: PendingOAuthSession,
    options: &OAuthStartOptions,
) -> Result<(OAuthStartResult, PendingOAuthSession), String> {
    let region = options
        .region
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("us-east-1");
    if !is_valid_aws_region(region) {
        return Err(format!("Invalid AWS region: {region}"));
    }
    let start_url = options
        .start_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| spec.oauth_str("startUrl"))
        .unwrap_or("https://view.awsapps.com/start");
    let auth_method = if options.auth_method.as_deref() == Some("idc") {
        "idc"
    } else {
        "builder-id"
    };

    let register_url = format!("https://oidc.{region}.amazonaws.com/client/register");
    let reg_body = json!({
        "clientName": spec.oauth_str("clientName").unwrap_or("Kiro IDE"),
        "clientType": spec.oauth_str("clientType").unwrap_or("public"),
        "scopes": spec.oauth.get("scopes").cloned().unwrap_or_else(|| json!([
            "codewhisperer:completions",
            "codewhisperer:analysis",
            "codewhisperer:conversations"
        ])),
        "grantTypes": spec.oauth.get("grantTypes").cloned().unwrap_or_else(|| json!([
            "urn:ietf:params:oauth:grant-type:device_code",
            "refresh_token"
        ])),
        "issuerUrl": spec.oauth_str("issuerUrl").unwrap_or("https://oidc.us-east-1.amazonaws.com"),
    });
    let reg_res = client
        .post(&register_url)
        .header("Accept", "application/json")
        .json(&reg_body)
        .send()
        .await
        .map_err(|e| format!("Kiro client registration failed: {e}"))?;
    if !reg_res.status().is_success() {
        let t = reg_res.text().await.unwrap_or_default();
        return Err(format!("Kiro client registration failed: {t}"));
    }
    let client_info: Value = reg_res.json().await.map_err(|e| e.to_string())?;
    let client_id = json_str(&client_info, &["clientId"])
        .ok_or("Missing Kiro clientId")?
        .to_string();
    let client_secret = json_str(&client_info, &["clientSecret"])
        .ok_or("Missing Kiro clientSecret")?
        .to_string();

    let device_url = format!("https://oidc.{region}.amazonaws.com/device_authorization");
    let dev_res = client
        .post(&device_url)
        .header("Accept", "application/json")
        .json(&json!({
            "clientId": client_id,
            "clientSecret": client_secret,
            "startUrl": start_url,
        }))
        .send()
        .await
        .map_err(|e| format!("Kiro device authorization failed: {e}"))?;
    if !dev_res.status().is_success() {
        let t = dev_res.text().await.unwrap_or_default();
        return Err(format!("Kiro device authorization failed: {t}"));
    }
    let dev_data: Value = dev_res.json().await.map_err(|e| e.to_string())?;
    let device_code = json_str(&dev_data, &["deviceCode"])
        .ok_or("Missing Kiro deviceCode")?
        .to_string();
    let user_code = json_str(&dev_data, &["userCode"]).map(str::to_string);
    let verification_uri = json_str(&dev_data, &["verificationUri"]).map(str::to_string);
    let verification_uri_complete =
        json_str(&dev_data, &["verificationUriComplete"]).map(str::to_string);
    let interval = json_i64(&dev_data, &["interval"]).unwrap_or(5).max(1) as u64;
    let expires_in = json_i64(&dev_data, &["expiresIn"]).unwrap_or(600).max(60) as u64;

    session.device_code = Some(device_code);
    session.interval_sec = interval;
    session.expires_at_ms = Utc::now().timestamp_millis() + (expires_in as i64) * 1000;
    session.extra.insert("clientId".into(), json!(client_id));
    session
        .extra
        .insert("clientSecret".into(), json!(client_secret));
    session.extra.insert("region".into(), json!(region));
    session
        .extra
        .insert("authMethod".into(), json!(auth_method));
    session.extra.insert("startUrl".into(), json!(start_url));

    let out = OAuthStartResult {
        session_id: session.session_id.clone(),
        state: session.state.clone(),
        provider_id: spec.id.clone(),
        flow_type: "device_code".to_string(),
        auth_url: verification_uri_complete
            .clone()
            .or_else(|| verification_uri.clone()),
        verification_uri,
        verification_uri_complete,
        user_code,
        interval_sec: interval,
        expires_in_sec: expires_in,
        redirect_uri: None,
        supports_manual_code: false,
        supports_manual_url: false,
    };
    Ok((out, session))
}

async fn start_tencent_buddy_flow(
    client: &Client,
    spec: &OAuthProviderSpec,
    mut session: PendingOAuthSession,
) -> Result<(OAuthStartResult, PendingOAuthSession), String> {
    let state_url = spec
        .oauth_str("stateUrl")
        .unwrap_or("https://copilot.tencent.com/v2/plugin/auth/state");
    let platform = spec.oauth_str("platform").unwrap_or("cli");
    let ua = spec.oauth_str("userAgent").unwrap_or(WINDSURF_UA);
    let domain = if spec.id == "codebuddy-intl" {
        "www.codebuddy.ai"
    } else {
        "copilot.tencent.com"
    };
    let res = client
        .post(format!("{state_url}?platform={platform}"))
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .header("User-Agent", ua)
        .header("X-Requested-With", "XMLHttpRequest")
        .header("X-Domain", domain)
        .header("X-No-Authorization", "true")
        .header("X-No-User-Id", "true")
        .header("X-Product", "SaaS")
        .body("{}")
        .send()
        .await
        .map_err(|e| format!("{} state request failed: {e}", spec.name))?;
    if !res.status().is_success() {
        let t = res.text().await.unwrap_or_default();
        return Err(format!("{} state request failed: {t}", spec.name));
    }
    let data: Value = res.json().await.map_err(|e| e.to_string())?;
    let code = data.get("code").and_then(Value::as_i64).unwrap_or(-1);
    let state_val = data
        .pointer("/data/state")
        .and_then(Value::as_str)
        .map(str::to_string);
    let auth_url = data
        .pointer("/data/authUrl")
        .and_then(Value::as_str)
        .map(str::to_string);
    if code != 0 || state_val.is_none() || auth_url.is_none() {
        let msg = json_str(&data, &["msg"]).unwrap_or("missing state/authUrl");
        return Err(format!("{} state error: {msg}", spec.name));
    }
    session.device_code = state_val;
    session.interval_sec = 2;
    session.expires_at_ms = Utc::now().timestamp_millis() + 300_000;
    let out = OAuthStartResult {
        session_id: session.session_id.clone(),
        state: session.state.clone(),
        provider_id: spec.id.clone(),
        flow_type: "device_code".to_string(),
        auth_url: auth_url.clone(),
        verification_uri: auth_url,
        verification_uri_complete: None,
        user_code: None,
        interval_sec: 2,
        expires_in_sec: 300,
        redirect_uri: None,
        supports_manual_code: false,
        supports_manual_url: false,
    };
    Ok((out, session))
}

async fn start_minimax_device_flow(
    client: &Client,
    spec: &OAuthProviderSpec,
    mut session: PendingOAuthSession,
) -> Result<(OAuthStartResult, PendingOAuthSession), String> {
    let device_url = spec
        .oauth_str("deviceUrl")
        .unwrap_or(if spec.id == "minimax-code" {
            "https://account.minimax.cn/oauth2/device/code"
        } else {
            "https://account.minimax.io/oauth2/device/code"
        });
    let client_id = spec.oauth_str("clientId").unwrap_or("mcode-public");
    let scope = spec.oauth_str("scope").unwrap_or("agent.default");
    let audience = spec.oauth_str("audience").unwrap_or("agent-backend");
    let res = client
        .post(device_url)
        .header("Accept", "application/json")
        .form(&[
            ("client_id", client_id),
            ("scope", scope),
            ("audience", audience),
            ("code_challenge", &session.code_challenge),
            ("code_challenge_method", "S256"),
        ])
        .send()
        .await
        .map_err(|e| format!("MiniMax device code failed: {e}"))?;
    let status = res.status().as_u16();
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    let user_code = json_str(&data, &["user_code"]).map(str::to_string);
    let device_code = json_str(&data, &["device_code"]).map(str::to_string);
    let uri = json_str(
        &data,
        &[
            "verification_uri_complete",
            "verification_uri",
            "verification_url",
        ],
    )
    .map(str::to_string);
    let (Some(uc), Some(vuri)) = (user_code, uri) else {
        return Err(format!(
            "MiniMax device code response unusable (HTTP {status})"
        ));
    };
    let poll_by_user = device_code.is_none();
    let effective_dc = device_code.unwrap_or_else(|| uc.clone());
    let raw_interval = json_i64(&data, &["interval"]).unwrap_or(5);
    let interval = if poll_by_user && raw_interval >= 60 {
        (raw_interval / 1000).max(1) as u64
    } else {
        raw_interval.max(1) as u64
    };
    let expires_in = json_i64(&data, &["expires_in"])
        .or_else(|| {
            json_i64(&data, &["expired_in"]).map(|v| {
                if v < 1_000_000_000_000 {
                    v
                } else {
                    ((v - Utc::now().timestamp_millis()) / 1000).max(1)
                }
            })
        })
        .unwrap_or(600)
        .max(60) as u64;
    session.device_code = Some(effective_dc);
    session.interval_sec = interval;
    session.expires_at_ms = Utc::now().timestamp_millis() + (expires_in as i64) * 1000;
    session
        .extra
        .insert("minimaxPollByUser".into(), Value::Bool(poll_by_user));
    let out = OAuthStartResult {
        session_id: session.session_id.clone(),
        state: session.state.clone(),
        provider_id: spec.id.clone(),
        flow_type: "device_code".to_string(),
        auth_url: Some(vuri.clone()),
        verification_uri: Some(vuri.clone()),
        verification_uri_complete: Some(vuri),
        user_code: Some(uc),
        interval_sec: interval,
        expires_in_sec: expires_in,
        redirect_uri: None,
        supports_manual_code: false,
        supports_manual_url: false,
    };
    Ok((out, session))
}

async fn start_muse_device_flow(
    client: &Client,
    spec: &OAuthProviderSpec,
    mut session: PendingOAuthSession,
) -> Result<(OAuthStartResult, PendingOAuthSession), String> {
    let url = spec
        .oauth_str("deviceCodeUrl")
        .ok_or("Missing Muse deviceCodeUrl")?;
    let client_id = spec.oauth_str("clientId").ok_or("Missing Muse clientId")?;
    let res = client
        .post(url)
        .header("Accept", "application/json")
        .header("x-api-version", "1.0.0")
        .form(&[("client_id", client_id)])
        .send()
        .await
        .map_err(|e| format!("Muse device code failed: {e}"))?;
    if !res.status().is_success() {
        let t = res.text().await.unwrap_or_default();
        return Err(format!("Muse device code failed: {t}"));
    }
    let data: Value = res.json().await.map_err(|e| e.to_string())?;
    let device_code = json_str(&data, &["device_code"])
        .ok_or("Missing Muse device_code")?
        .to_string();
    let user_code = json_str(&data, &["user_code"]).map(str::to_string);
    let verification_uri = json_str(&data, &["verification_uri"]).map(str::to_string);
    let verification_uri_complete =
        json_str(&data, &["verification_uri_complete"]).map(str::to_string);
    let interval = json_i64(&data, &["interval"]).unwrap_or(5).max(1) as u64;
    let expires_in = json_i64(&data, &["expires_in"]).unwrap_or(600).max(60) as u64;
    session.device_code = Some(device_code);
    session.interval_sec = interval;
    session.expires_at_ms = Utc::now().timestamp_millis() + (expires_in as i64) * 1000;
    let out = OAuthStartResult {
        session_id: session.session_id.clone(),
        state: session.state.clone(),
        provider_id: spec.id.clone(),
        flow_type: "device_code".to_string(),
        auth_url: verification_uri_complete
            .clone()
            .or_else(|| verification_uri.clone()),
        verification_uri,
        verification_uri_complete,
        user_code,
        interval_sec: interval,
        expires_in_sec: expires_in,
        redirect_uri: None,
        supports_manual_code: false,
        supports_manual_url: false,
    };
    Ok((out, session))
}

async fn start_grok_cli_device_flow(
    client: &Client,
    spec: &OAuthProviderSpec,
    mut session: PendingOAuthSession,
) -> Result<(OAuthStartResult, PendingOAuthSession), String> {
    let url = spec
        .oauth_str("deviceCodeUrl")
        .ok_or("Missing Grok CLI deviceCodeUrl")?;
    let client_id = spec
        .oauth_str("clientId")
        .ok_or("Missing Grok CLI clientId")?;
    let scope = spec.oauth_scopes_joined();
    let mut form = vec![("client_id", client_id), ("scope", scope.as_str())];
    if let Some(referrer) = spec.oauth_str("referrer") {
        form.push(("referrer", referrer));
    }
    let res = client
        .post(url)
        .header("Accept", "application/json")
        .header("User-Agent", GROK_CLI_PAGER_UA)
        .form(&form)
        .send()
        .await
        .map_err(|e| format!("Grok CLI device code failed: {e}"))?;
    if !res.status().is_success() {
        let t = res.text().await.unwrap_or_default();
        return Err(format!("Grok CLI device code failed: {t}"));
    }
    let data: Value = res.json().await.map_err(|e| e.to_string())?;
    let device_code = json_str(&data, &["device_code"])
        .ok_or("Missing Grok CLI device_code")?
        .to_string();
    let user_code = json_str(&data, &["user_code"]).map(str::to_string);
    let verification_uri = json_str(&data, &["verification_uri"]).map(str::to_string);
    let verification_uri_complete =
        json_str(&data, &["verification_uri_complete"]).map(str::to_string);
    let interval = json_i64(&data, &["interval"]).unwrap_or(5).max(1) as u64;
    let expires_in = json_i64(&data, &["expires_in"]).unwrap_or(600).max(60) as u64;
    session.device_code = Some(device_code);
    session.interval_sec = interval;
    session.expires_at_ms = Utc::now().timestamp_millis() + (expires_in as i64) * 1000;
    let out = OAuthStartResult {
        session_id: session.session_id.clone(),
        state: session.state.clone(),
        provider_id: spec.id.clone(),
        flow_type: "device_code".to_string(),
        auth_url: verification_uri_complete
            .clone()
            .or_else(|| verification_uri.clone()),
        verification_uri,
        verification_uri_complete,
        user_code,
        interval_sec: interval,
        expires_in_sec: expires_in,
        redirect_uri: None,
        supports_manual_code: false,
        supports_manual_url: false,
    };
    Ok((out, session))
}

fn start_cursor_device_flow(
    spec: &OAuthProviderSpec,
    mut session: PendingOAuthSession,
) -> Result<(OAuthStartResult, PendingOAuthSession), String> {
    let uuid = Uuid::new_v4().to_string();
    let q = encode_query_params(&[
        ("challenge", &session.code_challenge),
        ("uuid", &uuid),
        ("mode", "login"),
    ]);
    let verification_uri = format!("https://cursor.com/loginDeepControl?{q}");
    session.device_code = Some(format!("{uuid}:{}", session.code_verifier));
    session.interval_sec = 2;
    session.expires_at_ms = Utc::now().timestamp_millis() + 300_000;
    session
        .extra
        .insert("cursorUuid".into(), Value::String(uuid));
    let out = OAuthStartResult {
        session_id: session.session_id.clone(),
        state: session.state.clone(),
        provider_id: spec.id.clone(),
        flow_type: "device_code".to_string(),
        auth_url: Some(verification_uri.clone()),
        verification_uri: Some(verification_uri),
        verification_uri_complete: None,
        user_code: None,
        interval_sec: 2,
        expires_in_sec: 300,
        redirect_uri: None,
        supports_manual_code: false,
        supports_manual_url: false,
    };
    Ok((out, session))
}

async fn start_glm_cli_poll_flow(
    client: &Client,
    spec: &OAuthProviderSpec,
    mut session: PendingOAuthSession,
) -> Result<(OAuthStartResult, PendingOAuthSession), String> {
    let init_url = spec
        .oauth_str("cliInitUrl")
        .ok_or("Missing GLM cliInitUrl")?;
    let provider_id = spec.oauth_str("providerId").unwrap_or("zai");
    let poll_token = random_hex(32)?;
    let res = client
        .post(init_url)
        .header("Authorization", format!("Bearer {poll_token}"))
        .json(&json!({ "provider": provider_id }))
        .send()
        .await
        .map_err(|e| format!("Z.ai OAuth init failed: {e}"))?;
    if !res.status().is_success() {
        let t = res.text().await.unwrap_or_default();
        return Err(format!("Z.ai OAuth init failed: {t}"));
    }
    let payload: Value = res.json().await.map_err(|e| e.to_string())?;
    let data = payload.get("data").unwrap_or(&Value::Null);
    let flow_id = json_str(data, &["flow_id"])
        .ok_or("Z.ai OAuth init missing flow_id")?
        .to_string();
    let authorize_url = json_str(data, &["authorize_url"])
        .ok_or("Z.ai OAuth init missing authorize_url")?
        .to_string();
    let interval = json_i64(data, &["poll_interval_sec"]).unwrap_or(3).max(1) as u64;
    session.device_code = Some(flow_id);
    session.interval_sec = interval;
    session.expires_at_ms = Utc::now().timestamp_millis() + 300_000;
    session
        .extra
        .insert("zcodePollToken".into(), Value::String(poll_token));
    let out = OAuthStartResult {
        session_id: session.session_id.clone(),
        state: session.state.clone(),
        provider_id: spec.id.clone(),
        flow_type: "device_code".to_string(),
        auth_url: Some(authorize_url.clone()),
        verification_uri: Some(authorize_url),
        verification_uri_complete: None,
        user_code: None,
        interval_sec: interval,
        expires_in_sec: 300,
        redirect_uri: None,
        supports_manual_code: false,
        supports_manual_url: false,
    };
    Ok((out, session))
}

/// Polls an active device-code / browser-polling OAuth session once.
pub async fn poll_device_flow(
    client: &Client,
    spec: &OAuthProviderSpec,
    session: &PendingOAuthSession,
) -> OAuthPollOutcome {
    if Utc::now().timestamp_millis() > session.expires_at_ms {
        return OAuthPollOutcome::Failed("Authorization session expired".to_string());
    }
    let Some(device_code) = session.device_code.as_deref() else {
        return OAuthPollOutcome::Failed("Missing device_code for polling".to_string());
    };

    match spec.id.as_str() {
        "github" => poll_github(client, spec, device_code).await,
        "kimi" => poll_kimi(client, spec, device_code, session).await,
        "kilocode" => poll_kilocode(client, spec, device_code).await,
        "qoder" | "qoder-cn" => poll_qoder(client, spec, device_code, session).await,
        "kiro" => poll_kiro(client, spec, device_code, session).await,
        "codebuddy-cn" | "codebuddy-intl" | "workbuddy" => {
            poll_tencent_buddy(client, spec, device_code).await
        }
        "minimax-code" | "minimax-code-global" => {
            poll_minimax(client, spec, device_code, session).await
        }
        "muse" => poll_muse(client, spec, device_code).await,
        "grok-cli" => poll_grok_cli(client, spec, device_code).await,
        "cursor" => poll_cursor(client, device_code, session).await,
        "glm" => poll_glm(client, spec, device_code, session).await,
        other => {
            OAuthPollOutcome::Failed(format!("Provider {other} does not support device polling"))
        }
    }
}

async fn poll_github(
    client: &Client,
    spec: &OAuthProviderSpec,
    device_code: &str,
) -> OAuthPollOutcome {
    let token_url = spec
        .oauth_str("tokenUrl")
        .unwrap_or("https://github.com/login/oauth/access_token");
    let client_id = spec.oauth_str("clientId").unwrap_or("");
    let Ok(res) = client
        .post(token_url)
        .header("Accept", "application/json")
        .form(&[
            ("client_id", client_id),
            ("device_code", device_code),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ])
        .send()
        .await
    else {
        return OAuthPollOutcome::Pending { slow_down: false };
    };
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    if let Some(err) = json_str(&data, &["error"]) {
        return classify_device_poll_error(err, json_str(&data, &["error_description"]));
    }
    let Some(access_token) = json_str(&data, &["access_token"]).map(str::to_string) else {
        return OAuthPollOutcome::Pending { slow_down: false };
    };

    let api_ver = spec.oauth_str("apiVersion").unwrap_or("2025-04-01");
    let ua = spec
        .oauth_str("userAgent")
        .unwrap_or("GitHubCopilotChat/0.38.0");
    let copilot_url = spec
        .oauth_str("copilotTokenUrl")
        .unwrap_or("https://api.github.com/copilot_internal/v2/token");
    let user_url = spec
        .oauth_str("userInfoUrl")
        .unwrap_or("https://api.github.com/user");

    let copilot_data = match client
        .get(copilot_url)
        .header("Authorization", format!("token {access_token}"))
        .header("Accept", "application/json")
        .header("X-GitHub-Api-Version", api_ver)
        .header("User-Agent", ua)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r.json::<Value>().await.unwrap_or_else(|_| json!({})),
        _ => json!({}),
    };
    let user_data = match client
        .get(user_url)
        .header("Authorization", format!("Bearer {access_token}"))
        .header("Accept", "application/json")
        .header("X-GitHub-Api-Version", api_ver)
        .header("User-Agent", ua)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r.json::<Value>().await.unwrap_or_else(|_| json!({})),
        _ => json!({}),
    };

    let mut secret_extras = Map::new();
    if let Some(ct) = json_str(&copilot_data, &["token"]) {
        secret_extras.insert("copilotToken".into(), Value::String(ct.to_string()));
    }
    if let Some(exp) = json_i64(&copilot_data, &["expires_at"]) {
        secret_extras.insert("copilotTokenExpiresAt".into(), json!(exp));
    }
    let mut public_metadata = Map::new();
    if let Some(login) = json_str(&user_data, &["login"]) {
        public_metadata.insert("githubLogin".into(), Value::String(login.to_string()));
    }

    OAuthPollOutcome::completed(OAuthTokenBundle {
        auth_type: "oauth".into(),
        access_token,
        refresh_token: json_str(&data, &["refresh_token"]).map(str::to_string),
        id_token: None,
        expires_at_ms: OAuthTokenBundle::expires_in_to_ms(json_i64(&data, &["expires_in"])),
        scope: json_str(&data, &["scope"]).map(str::to_string),
        email: json_str(&user_data, &["email"]).map(str::to_string),
        display_name: json_str(&user_data, &["login", "name"]).map(str::to_string),
        account_id: user_data.get("id").map(|v| v.to_string()),
        plan: None,
        secret_extras,
        public_metadata,
    })
}

async fn poll_kimi(
    client: &Client,
    spec: &OAuthProviderSpec,
    device_code: &str,
    session: &PendingOAuthSession,
) -> OAuthPollOutcome {
    let token_url = spec
        .oauth_str("tokenUrl")
        .unwrap_or("https://auth.kimi.com/api/oauth/token");
    let client_id = spec
        .oauth_str("clientId")
        .unwrap_or("17e5f671-d194-4dfb-9706-5516cb48c098");
    let device_id = session
        .extra
        .get("kimiDeviceId")
        .and_then(Value::as_str)
        .unwrap_or("");
    let mut req = client
        .post(token_url)
        .header("Accept", "application/json")
        .form(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("client_id", client_id),
            ("device_code", device_code),
        ]);
    for (k, v) in build_kimi_headers(device_id) {
        req = req.header(k, v);
    }
    let Ok(res) = req.send().await else {
        return OAuthPollOutcome::Pending { slow_down: false };
    };
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    if let Some(err) = json_str(&data, &["error"]) {
        return classify_device_poll_error(err, json_str(&data, &["error_description"]));
    }
    let Some(access_token) = json_str(&data, &["access_token"]).map(str::to_string) else {
        return OAuthPollOutcome::Pending { slow_down: false };
    };
    let mut public_metadata = Map::new();
    public_metadata.insert("authMethod".into(), json!("device_code"));
    if !device_id.is_empty() {
        public_metadata.insert("deviceId".into(), json!(device_id));
    }
    OAuthPollOutcome::completed(OAuthTokenBundle {
        auth_type: "oauth".into(),
        access_token,
        refresh_token: json_str(&data, &["refresh_token"]).map(str::to_string),
        expires_at_ms: OAuthTokenBundle::expires_in_to_ms(json_i64(&data, &["expires_in"])),
        public_metadata,
        ..Default::default()
    })
}

async fn poll_kilocode(
    client: &Client,
    spec: &OAuthProviderSpec,
    device_code: &str,
) -> OAuthPollOutcome {
    let poll_base = spec
        .oauth_str("pollUrlBase")
        .unwrap_or("https://api.kilo.ai/api/device-auth/codes");
    let api_base = spec
        .oauth_str("apiBaseUrl")
        .unwrap_or("https://api.kilo.ai");
    let Ok(res) = client
        .get(format!("{poll_base}/{device_code}"))
        .send()
        .await
    else {
        return OAuthPollOutcome::Pending { slow_down: false };
    };
    match res.status().as_u16() {
        202 => return OAuthPollOutcome::Pending { slow_down: false },
        403 => return OAuthPollOutcome::Failed("Authorization denied by user".to_string()),
        410 => return OAuthPollOutcome::Failed("Authorization code expired".to_string()),
        s if !(200..300).contains(&s) => {
            return OAuthPollOutcome::Failed(format!("KiloCode poll failed (HTTP {s})"));
        }
        _ => {}
    }
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    if json_str(&data, &["status"]) != Some("approved") {
        return OAuthPollOutcome::Pending { slow_down: false };
    }
    let Some(token) = json_str(&data, &["token"]).map(str::to_string) else {
        return OAuthPollOutcome::Pending { slow_down: false };
    };
    let mut public_metadata = Map::new();
    if let Ok(prof_res) = client
        .get(format!("{api_base}/api/profile"))
        .header("Authorization", format!("Bearer {token}"))
        .send()
        .await
    {
        if prof_res.status().is_success() {
            if let Ok(prof) = prof_res.json::<Value>().await {
                if let Some(org_id) = prof.pointer("/organizations/0/id").and_then(Value::as_str) {
                    public_metadata.insert("orgId".into(), json!(org_id));
                }
            }
        }
    }
    OAuthPollOutcome::completed(OAuthTokenBundle {
        auth_type: "oauth".into(),
        access_token: token,
        email: json_str(&data, &["userEmail"]).map(str::to_string),
        public_metadata,
        ..Default::default()
    })
}

async fn poll_qoder(
    client: &Client,
    spec: &OAuthProviderSpec,
    nonce: &str,
    session: &PendingOAuthSession,
) -> OAuthPollOutcome {
    let poll_url = spec
        .oauth_str("deviceTokenUrl")
        .unwrap_or("https://openapi.qoder.sh/api/v1/deviceToken/poll");
    let q = encode_query_params(&[
        ("nonce", nonce),
        ("verifier", &session.code_verifier),
        ("challenge_method", "S256"),
    ]);
    let Ok(res) = client
        .get(format!("{poll_url}?{q}"))
        .header("Accept", "application/json")
        .header("User-Agent", "Go-http-client/2.0")
        .send()
        .await
    else {
        return OAuthPollOutcome::Pending { slow_down: false };
    };
    if res.status().as_u16() == 202 || res.status().as_u16() == 404 {
        return OAuthPollOutcome::Pending { slow_down: false };
    }
    if !res.status().is_success() {
        let status = res.status().as_u16();
        let t = res.text().await.unwrap_or_default();
        return OAuthPollOutcome::Failed(format!(
            "Qoder poll HTTP {status}: {}",
            &t[..t.len().min(180)]
        ));
    }
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    let Some(token) = json_str(&data, &["token"]).map(str::to_string) else {
        return OAuthPollOutcome::Failed("Qoder poll returned 200 without token".to_string());
    };
    let user_id = json_str(&data, &["user_id"]).unwrap_or("").to_string();
    let mut email: Option<String> = None;
    let mut display_name: Option<String> = None;
    let mut org_id = String::new();
    if let Some(ui_url) = spec.oauth_str("userInfoUrl") {
        if let Ok(ui_res) = client
            .get(ui_url)
            .header("Authorization", format!("Bearer {token}"))
            .header("Accept", "application/json")
            .header("User-Agent", "Go-http-client/2.0")
            .send()
            .await
        {
            if ui_res.status().is_success() {
                if let Ok(ui) = ui_res.json::<Value>().await {
                    email = json_str(&ui, &["email"]).map(str::to_string);
                    display_name = json_str(&ui, &["name", "username"]).map(str::to_string);
                    org_id = json_str(&ui, &["organization_id"])
                        .unwrap_or("")
                        .to_string();
                }
            }
        }
    }
    if email.is_none() && !user_id.is_empty() {
        email = Some(format!("qoder-user-{user_id}"));
    }
    let expires_in = json_i64(&data, &["expires_in"])
        .unwrap_or(30 * 86400)
        .max(86400);
    let mut public_metadata = Map::new();
    public_metadata.insert("authMethod".into(), json!("device"));
    public_metadata.insert("userId".into(), json!(user_id));
    public_metadata.insert(
        "machineId".into(),
        session
            .extra
            .get("qoderMachineId")
            .cloned()
            .unwrap_or_else(|| json!("")),
    );
    public_metadata.insert("organizationId".into(), json!(org_id));

    OAuthPollOutcome::completed(OAuthTokenBundle {
        auth_type: "oauth".into(),
        access_token: token,
        refresh_token: json_str(&data, &["refresh_token"]).map(str::to_string),
        expires_at_ms: OAuthTokenBundle::expires_in_to_ms(Some(expires_in)),
        email,
        display_name,
        public_metadata,
        ..Default::default()
    })
}

async fn poll_kiro(
    client: &Client,
    spec: &OAuthProviderSpec,
    device_code: &str,
    session: &PendingOAuthSession,
) -> OAuthPollOutcome {
    let region = session
        .extra
        .get("region")
        .and_then(Value::as_str)
        .unwrap_or("us-east-1");
    if !is_valid_aws_region(region) {
        return OAuthPollOutcome::Failed(format!("Invalid AWS region: {region}"));
    }
    let client_id = session
        .extra
        .get("clientId")
        .and_then(Value::as_str)
        .unwrap_or("");
    let client_secret = session
        .extra
        .get("clientSecret")
        .and_then(Value::as_str)
        .unwrap_or("");
    let token_url = format!("https://oidc.{region}.amazonaws.com/token");
    let Ok(res) = client
        .post(&token_url)
        .header("Accept", "application/json")
        .json(&json!({
            "clientId": client_id,
            "clientSecret": client_secret,
            "deviceCode": device_code,
            "grantType": "urn:ietf:params:oauth:grant-type:device_code",
        }))
        .send()
        .await
    else {
        return OAuthPollOutcome::Pending { slow_down: false };
    };
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    if let Some(access_token) = json_str(&data, &["accessToken"]).map(str::to_string) {
        let email = extract_email_from_jwt(&access_token);
        let mut secret_extras = Map::new();
        secret_extras.insert("clientSecret".into(), json!(client_secret));
        let mut public_metadata = Map::new();
        public_metadata.insert("clientId".into(), json!(client_id));
        public_metadata.insert("region".into(), json!(region));
        public_metadata.insert(
            "authMethod".into(),
            session
                .extra
                .get("authMethod")
                .cloned()
                .unwrap_or_else(|| json!("builder-id")),
        );
        public_metadata.insert(
            "startUrl".into(),
            session
                .extra
                .get("startUrl")
                .cloned()
                .unwrap_or_else(|| json!(spec.oauth_str("startUrl").unwrap_or(""))),
        );
        if let Some(arn) = json_str(&data, &["profileArn"]) {
            public_metadata.insert("profileArn".into(), json!(arn));
        }
        return OAuthPollOutcome::completed(OAuthTokenBundle {
            auth_type: "oauth".into(),
            access_token,
            refresh_token: json_str(&data, &["refreshToken"]).map(str::to_string),
            expires_at_ms: OAuthTokenBundle::expires_in_to_ms(json_i64(&data, &["expiresIn"])),
            email,
            secret_extras,
            public_metadata,
            ..Default::default()
        });
    }
    let err = json_str(&data, &["error"]).unwrap_or("authorization_pending");
    classify_device_poll_error(err, json_str(&data, &["error_description", "message"]))
}

async fn poll_tencent_buddy(
    client: &Client,
    spec: &OAuthProviderSpec,
    state_code: &str,
) -> OAuthPollOutcome {
    let token_url = spec
        .oauth_str("tokenUrl")
        .unwrap_or("https://copilot.tencent.com/v2/plugin/auth/token");
    let ua = spec.oauth_str("userAgent").unwrap_or(WINDSURF_UA);
    let domain = if spec.id == "codebuddy-intl" {
        "www.codebuddy.ai"
    } else {
        "copilot.tencent.com"
    };
    let q = encode_query_params(&[("state", state_code)]);
    let Ok(res) = client
        .get(format!("{token_url}?{q}"))
        .header("Accept", "application/json")
        .header("User-Agent", ua)
        .header("X-Requested-With", "XMLHttpRequest")
        .header("X-Domain", domain)
        .header("X-No-Authorization", "true")
        .header("X-No-User-Id", "true")
        .header("X-No-Enterprise-Id", "true")
        .header("X-No-Department-Info", "true")
        .header("X-Product", "SaaS")
        .send()
        .await
    else {
        return OAuthPollOutcome::Pending { slow_down: false };
    };
    if !res.status().is_success() {
        return OAuthPollOutcome::Pending { slow_down: false };
    }
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    let code = data.get("code").and_then(Value::as_i64).unwrap_or(-1);
    if code == 11217 {
        return OAuthPollOutcome::Pending { slow_down: false };
    }
    if code == 0 {
        if let Some(tok) = data.pointer("/data/accessToken").and_then(Value::as_str) {
            return OAuthPollOutcome::completed(OAuthTokenBundle {
                auth_type: "oauth".into(),
                access_token: tok.to_string(),
                refresh_token: data
                    .pointer("/data/refreshToken")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                expires_at_ms: OAuthTokenBundle::expires_in_to_ms(
                    data.pointer("/data/expiresIn")
                        .and_then(Value::as_i64)
                        .or(Some(86400)),
                ),
                display_name: if spec.id == "workbuddy" {
                    Some("WorkBuddy User".to_string())
                } else {
                    None
                },
                ..Default::default()
            });
        }
    }
    OAuthPollOutcome::Failed(
        json_str(&data, &["msg"])
            .unwrap_or("CodeBuddy/WorkBuddy authorization failed")
            .to_string(),
    )
}

async fn poll_minimax(
    client: &Client,
    spec: &OAuthProviderSpec,
    device_code: &str,
    session: &PendingOAuthSession,
) -> OAuthPollOutcome {
    let token_url = spec
        .oauth_str("tokenUrl")
        .unwrap_or(if spec.id == "minimax-code" {
            "https://account.minimax.cn/oauth2/token"
        } else {
            "https://account.minimax.io/oauth2/token"
        });
    let client_id = spec.oauth_str("clientId").unwrap_or("mcode-public");
    let poll_by_user = session
        .extra
        .get("minimaxPollByUser")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let code_field = if poll_by_user {
        ("user_code", device_code)
    } else {
        ("device_code", device_code)
    };
    let Ok(res) = client
        .post(token_url)
        .header("Accept", "application/json")
        .form(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            code_field,
            ("client_id", client_id),
            ("code_verifier", &session.code_verifier),
        ])
        .send()
        .await
    else {
        return OAuthPollOutcome::Pending { slow_down: false };
    };
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    if let Some(status) = json_str(&data, &["status"]) {
        return match status {
            "pending" => OAuthPollOutcome::Pending { slow_down: false },
            "slow_down" => OAuthPollOutcome::Pending { slow_down: true },
            "denied" | "access_denied" => OAuthPollOutcome::Failed("Access denied".to_string()),
            "expired" | "expired_token" => {
                OAuthPollOutcome::Failed("Device code expired".to_string())
            }
            other => OAuthPollOutcome::Failed(format!("Unexpected MiniMax status: {other}")),
        };
    }
    if let Some(err) = json_str(&data, &["error"]) {
        return classify_device_poll_error(err, json_str(&data, &["error_description"]));
    }
    let Some(access_token) = json_str(&data, &["access_token"]).map(str::to_string) else {
        return OAuthPollOutcome::Pending { slow_down: false };
    };
    OAuthPollOutcome::completed(OAuthTokenBundle {
        auth_type: "oauth".into(),
        access_token,
        refresh_token: json_str(&data, &["refresh_token"]).map(str::to_string),
        expires_at_ms: OAuthTokenBundle::expires_in_to_ms(
            json_i64(&data, &["expires_in"]).or(Some(3600)),
        ),
        ..Default::default()
    })
}

async fn poll_muse(
    client: &Client,
    spec: &OAuthProviderSpec,
    device_code: &str,
) -> OAuthPollOutcome {
    let token_url = spec
        .oauth_str("tokenUrl")
        .unwrap_or("https://auth.meta.com/oauth/token");
    let client_id = spec.oauth_str("clientId").unwrap_or("");
    let Ok(res) = client
        .post(token_url)
        .header("Accept", "application/json")
        .header("x-api-version", "1.0.0")
        .form(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("device_code", device_code),
            ("client_id", client_id),
        ])
        .send()
        .await
    else {
        return OAuthPollOutcome::Pending { slow_down: false };
    };
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    if let Some(err) = json_str(&data, &["error"]) {
        return classify_device_poll_error(err, json_str(&data, &["error_description"]));
    }
    let Some(oauth_access) = json_str(&data, &["access_token"]).map(str::to_string) else {
        return OAuthPollOutcome::Pending { slow_down: false };
    };
    // Mint Muse Model API key
    let key_res = match client
        .post("https://api.meta.ai/muse-code/key")
        .header("Accept", "application/json")
        .header("Authorization", format!("Bearer {oauth_access}"))
        .header("x-api-version", "1.0.0")
        .json(&json!({ "onboard": true }))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return OAuthPollOutcome::Failed(format!("Muse key mint failed: {e}")),
    };
    if !key_res.status().is_success() {
        let t = key_res.text().await.unwrap_or_default();
        return OAuthPollOutcome::Failed(format!(
            "Muse key mint failed: {}",
            &t[..t.len().min(200)]
        ));
    }
    let payload: Value = key_res.json().await.unwrap_or_else(|_| json!({}));
    if payload.get("is_subs_active") == Some(&Value::Bool(false)) {
        return OAuthPollOutcome::Failed(
            "Muse Code subscription is inactive — activate it first".to_string(),
        );
    }
    let Some(api_key) = json_str(&payload, &["api_key"]).map(str::to_string) else {
        return OAuthPollOutcome::Failed("Muse key response missing api_key".to_string());
    };
    let mut secret_extras = Map::new();
    secret_extras.insert("oauthAccessToken".into(), json!(oauth_access));
    let mut public_metadata = Map::new();
    public_metadata.insert("authMethod".into(), json!("device_code"));
    if let Some(tier) = json_str(&payload, &["subs_tier_name"]) {
        public_metadata.insert("subscriptionTier".into(), json!(tier));
    }
    OAuthPollOutcome::completed(OAuthTokenBundle {
        auth_type: "oauth".into(),
        access_token: api_key,
        email: json_str(&payload, &["user_email"]).map(|s| s.to_ascii_lowercase()),
        plan: json_str(&payload, &["subs_tier_name"]).map(str::to_string),
        secret_extras,
        public_metadata,
        ..Default::default()
    })
}

async fn poll_grok_cli(
    client: &Client,
    spec: &OAuthProviderSpec,
    device_code: &str,
) -> OAuthPollOutcome {
    let token_url = spec
        .oauth_str("tokenUrl")
        .unwrap_or("https://auth.x.ai/oauth2/token");
    let client_id = spec.oauth_str("clientId").unwrap_or("");
    let Ok(res) = client
        .post(token_url)
        .header("Accept", "application/json")
        .header("User-Agent", GROK_CLI_PAGER_UA)
        .form(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("device_code", device_code),
            ("client_id", client_id),
        ])
        .send()
        .await
    else {
        return OAuthPollOutcome::Pending { slow_down: false };
    };
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    if let Some(err) = json_str(&data, &["error"]) {
        return classify_device_poll_error(err, json_str(&data, &["error_description"]));
    }
    let Some(access_token) = json_str(&data, &["access_token"]).map(str::to_string) else {
        return OAuthPollOutcome::Pending { slow_down: false };
    };
    let id_token = json_str(&data, &["id_token"]).map(str::to_string);
    let user = match client
        .get("https://cli-chat-proxy.grok.com/v1/user")
        .header("Authorization", format!("Bearer {access_token}"))
        .header("Accept", "application/json")
        .header("User-Agent", GROK_CLI_PAGER_UA)
        .header("x-xai-token-auth", "xai-grok-cli")
        .header("x-grok-client-version", "1.0.44")
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r.json::<Value>().await.unwrap_or_else(|_| json!({})),
        _ => json!({}),
    };
    let email = id_token
        .as_deref()
        .and_then(extract_email_from_jwt)
        .or_else(|| extract_email_from_jwt(&access_token))
        .or_else(|| json_str(&user, &["email"]).map(str::to_string));
    let mut public_metadata = Map::new();
    public_metadata.insert("authMethod".into(), json!("device_code"));
    if let Some(ref em) = email {
        public_metadata.insert("email".into(), json!(em));
    }
    if let Some(uid) = json_str(&user, &["userId", "principalId"]) {
        public_metadata.insert("userId".into(), json!(uid));
    }
    OAuthPollOutcome::completed(OAuthTokenBundle {
        auth_type: "oauth".into(),
        access_token,
        refresh_token: json_str(&data, &["refresh_token"]).map(str::to_string),
        id_token,
        expires_at_ms: OAuthTokenBundle::expires_in_to_ms(json_i64(&data, &["expires_in"])),
        scope: json_str(&data, &["scope"]).map(str::to_string),
        email,
        plan: json_str(&user, &["subscriptionTier"]).map(str::to_string),
        public_metadata,
        ..Default::default()
    })
}

async fn poll_cursor(
    client: &Client,
    device_code: &str,
    session: &PendingOAuthSession,
) -> OAuthPollOutcome {
    let (uuid, verifier) = match device_code.split_once(':') {
        Some((u, v)) => (u, v),
        None => (device_code, session.code_verifier.as_str()),
    };
    let q = encode_query_params(&[("uuid", uuid), ("verifier", verifier)]);
    let Ok(res) = client
        .get(format!("https://api2.cursor.sh/auth/poll?{q}"))
        .header("Accept", "application/json")
        .send()
        .await
    else {
        return OAuthPollOutcome::Pending { slow_down: false };
    };
    if res.status().as_u16() == 404 {
        return OAuthPollOutcome::Pending { slow_down: false };
    }
    if !res.status().is_success() {
        return OAuthPollOutcome::Failed(format!("Cursor poll failed (HTTP {})", res.status()));
    }
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    let Some(access_token) = json_str(&data, &["accessToken", "access_token"]).map(str::to_string)
    else {
        return OAuthPollOutcome::Pending { slow_down: false };
    };
    let mut email = json_str(&data, &["authId", "auth_id"])
        .filter(|s| s.contains('@'))
        .map(str::to_string);
    let mut display_name = None;
    if let Ok(mr) = client
        .post("https://api2.cursor.sh/aiserver.v1.AuthService/GetUserMeta")
        .header("Authorization", format!("Bearer {access_token}"))
        .header("Accept", "application/json")
        .json(&json!({}))
        .send()
        .await
    {
        if mr.status().is_success() {
            if let Ok(meta) = mr.json::<Value>().await {
                if let Some(em) = json_str(&meta, &["email"]) {
                    email = Some(em.to_string());
                }
                display_name = json_str(&meta, &["name"]).map(str::to_string);
            }
        }
    }
    let mut public_metadata = Map::new();
    public_metadata.insert("authMethod".into(), json!("oauth"));
    public_metadata.insert("machineId".into(), json!(uuid));
    OAuthPollOutcome::completed(OAuthTokenBundle {
        auth_type: "oauth".into(),
        access_token,
        refresh_token: json_str(&data, &["refreshToken", "refresh_token"]).map(str::to_string),
        expires_at_ms: OAuthTokenBundle::expires_in_to_ms(Some(86400)),
        email,
        display_name,
        public_metadata,
        ..Default::default()
    })
}

async fn poll_glm(
    client: &Client,
    spec: &OAuthProviderSpec,
    flow_id: &str,
    session: &PendingOAuthSession,
) -> OAuthPollOutcome {
    let poll_url = spec
        .oauth_str("cliPollUrl")
        .unwrap_or("https://zcode.z.ai/api/v1/auth/cli/poll");
    let Some(poll_token) = session.extra.get("zcodePollToken").and_then(Value::as_str) else {
        return OAuthPollOutcome::Failed("Missing Z.ai poll token".to_string());
    };
    let Ok(res) = client
        .get(format!("{poll_url}/{flow_id}"))
        .header("Authorization", format!("Bearer {poll_token}"))
        .send()
        .await
    else {
        return OAuthPollOutcome::Pending { slow_down: false };
    };
    if !res.status().is_success() {
        return OAuthPollOutcome::Failed(format!("Z.ai poll HTTP {}", res.status()));
    }
    let payload: Value = res.json().await.unwrap_or_else(|_| json!({}));
    let data = payload.get("data").unwrap_or(&Value::Null);
    match json_str(data, &["status"]) {
        Some("pending") => return OAuthPollOutcome::Pending { slow_down: false },
        Some("failed") => {
            return OAuthPollOutcome::Failed("Z.ai authorization failed or cancelled".to_string());
        }
        Some("ready") => {}
        _ => return OAuthPollOutcome::Pending { slow_down: false },
    }
    let provider_key = spec.oauth_str("providerId").unwrap_or("zai");
    let nested = data.get(provider_key).unwrap_or(&Value::Null);
    let Some(zai_access) = json_str(nested, &["access_token", "accessToken"])
        .or_else(|| json_str(data, &["accessToken", "access_token"]))
        .map(str::to_string)
    else {
        return OAuthPollOutcome::Failed("Z.ai poll response missing access_token".to_string());
    };

    let (plan_api_key, biz_token) =
        match resolve_glm_coding_plan_key(client, spec, &zai_access).await {
            Ok(pair) => pair,
            Err(e) => return OAuthPollOutcome::Failed(e),
        };
    let user = data.get("user").unwrap_or(&Value::Null);
    let mut secret_extras = Map::new();
    if let Some(jwt) = json_str(data, &["token"]) {
        secret_extras.insert("zcodeJwtToken".into(), json!(jwt));
    }
    secret_extras.insert("zaiBusinessToken".into(), json!(biz_token));
    let mut public_metadata = Map::new();
    public_metadata.insert("authMethod".into(), json!("cli_poll"));
    if let Some(uid) = json_str(user, &["user_id"]) {
        public_metadata.insert("userId".into(), json!(uid));
    }
    OAuthPollOutcome::completed(OAuthTokenBundle {
        auth_type: "oauth".into(),
        access_token: plan_api_key,
        email: json_str(user, &["email"]).map(str::to_string),
        display_name: json_str(user, &["name", "email"]).map(str::to_string),
        secret_extras,
        public_metadata,
        ..Default::default()
    })
}

async fn resolve_glm_coding_plan_key(
    client: &Client,
    spec: &OAuthProviderSpec,
    zai_access_token: &str,
) -> Result<(String, String), String> {
    let biz_login_url = spec
        .oauth_str("businessLoginUrl")
        .ok_or("Missing GLM businessLoginUrl")?;
    let api_base = spec
        .oauth_str("apiBaseUrl")
        .ok_or("Missing GLM apiBaseUrl")?
        .trim_end_matches('/');
    let key_name = spec.oauth_str("planApiKeyName").unwrap_or("zcode-api-key");

    let login_res = client
        .post(biz_login_url)
        .json(&json!({ "token": zai_access_token }))
        .send()
        .await
        .map_err(|e| format!("Z.ai business login failed: {e}"))?;
    let login_json: Value = login_res.json().await.map_err(|e| e.to_string())?;
    let login_data = login_json.get("data").unwrap_or(&login_json);
    let biz_token = json_str(login_data, &["access_token", "accessToken"])
        .ok_or("Z.ai business login missing access_token")?
        .to_string();

    let cust_res = client
        .get(format!("{api_base}/api/biz/customer/getCustomerInfo"))
        .header("Authorization", format!("Bearer {biz_token}"))
        .send()
        .await
        .map_err(|e| format!("Z.ai getCustomerInfo failed: {e}"))?;
    let cust_json: Value = cust_res.json().await.map_err(|e| e.to_string())?;
    let cust_data = cust_json.get("data").unwrap_or(&cust_json);
    let orgs = cust_data
        .get("organizations")
        .and_then(Value::as_array)
        .ok_or("Z.ai customer info missing organizations")?;
    let mut picked: Option<(String, String)> = None;
    for org in orgs {
        let Some(org_id) = json_str(org, &["organizationId"]) else {
            continue;
        };
        if let Some(projects) = org.get("projects").and_then(Value::as_array) {
            for proj in projects {
                let ptype = proj
                    .get("projectType")
                    .and_then(|v| {
                        v.as_str()
                            .map(str::to_string)
                            .or_else(|| v.as_i64().map(|n| n.to_string()))
                    })
                    .unwrap_or_default();
                if ptype == "2" {
                    continue;
                }
                if let Some(pid) = json_str(proj, &["projectId"]) {
                    picked = Some((org_id.to_string(), pid.to_string()));
                    break;
                }
            }
        }
        if picked.is_some() {
            break;
        }
    }
    let (org_id, proj_id) = picked.ok_or("Unable to resolve Z.ai organization/project")?;

    let list_url =
        format!("{api_base}/api/biz/v1/organization/{org_id}/projects/{proj_id}/api_keys");
    let keys_res = client
        .get(&list_url)
        .header("Authorization", format!("Bearer {biz_token}"))
        .send()
        .await
        .map_err(|e| format!("Z.ai list api_keys failed: {e}"))?;
    let keys_json: Value = keys_res.json().await.map_err(|e| e.to_string())?;
    let keys_arr = keys_json.get("data").and_then(Value::as_array);
    let mut api_key_id = keys_arr.and_then(|arr| {
        arr.iter()
            .find(|item| json_str(item, &["name"]) == Some(key_name))
            .and_then(|item| json_str(item, &["apiKey"]).map(str::to_string))
    });
    if api_key_id.is_none() {
        let create_res = client
            .post(&list_url)
            .header("Authorization", format!("Bearer {biz_token}"))
            .json(&json!({ "name": key_name }))
            .send()
            .await
            .map_err(|e| format!("Z.ai create api_key failed: {e}"))?;
        let create_json: Value = create_res.json().await.map_err(|e| e.to_string())?;
        let create_data = create_json.get("data").unwrap_or(&create_json);
        api_key_id = json_str(create_data, &["apiKey"]).map(str::to_string);
    }
    let api_key = api_key_id.ok_or("Z.ai api_keys missing apiKey")?;

    let copy_res = client
        .get(format!("{list_url}/copy/{api_key}"))
        .header("Authorization", format!("Bearer {biz_token}"))
        .send()
        .await
        .map_err(|e| format!("Z.ai copy api_key failed: {e}"))?;
    let copy_json: Value = copy_res.json().await.map_err(|e| e.to_string())?;
    let copy_data = copy_json.get("data").unwrap_or(&copy_json);
    let secret_key =
        json_str(copy_data, &["secretKey"]).ok_or("Z.ai api_key copy missing secretKey")?;

    Ok((format!("{api_key}.{secret_key}"), biz_token))
}

fn classify_device_poll_error(err: &str, desc: Option<&str>) -> OAuthPollOutcome {
    match err {
        "authorization_pending" => OAuthPollOutcome::Pending { slow_down: false },
        "slow_down" => OAuthPollOutcome::Pending { slow_down: true },
        "expired_token" => {
            OAuthPollOutcome::Failed("Device code expired; please restart sign-in".into())
        }
        "access_denied" => {
            OAuthPollOutcome::Failed(desc.unwrap_or("Authorization denied by user").to_string())
        }
        other => OAuthPollOutcome::Failed(match desc {
            Some(d) => format!("{other}: {d}"),
            None => other.to_string(),
        }),
    }
}

/// Exchanges a browser callback URL, query string, or pasted authorization code for tokens.
pub async fn exchange_auth_callback(
    client: &Client,
    spec: &OAuthProviderSpec,
    session: &PendingOAuthSession,
    raw_input: &str,
) -> Result<OAuthTokenBundle, String> {
    let trimmed = raw_input.trim();
    if trimmed.is_empty() {
        return Err("Missing authorization callback URL or code".to_string());
    }
    let params = parse_callback_params(trimmed);
    if let Some(err) = params.get("error").filter(|s| !s.is_empty()) {
        let desc = params
            .get("error_description")
            .map(String::as_str)
            .unwrap_or("");
        return Err(if desc.is_empty() {
            format!("Authorization error: {err}")
        } else {
            format!("Authorization error: {err} ({desc})")
        });
    }

    match spec.id.as_str() {
        "claude" => exchange_claude(client, spec, session, trimmed, &params).await,
        "codex" => exchange_codex(client, spec, session, trimmed, &params).await,
        "antigravity" | "gemini-cli" => {
            exchange_google_codeassist(client, spec, session, trimmed, &params).await
        }
        "chatgpt-dynamic" => {
            exchange_chatgpt_dynamic(client, spec, session, trimmed, &params).await
        }
        "google-ai-plan" => exchange_google_ai_plan(client, spec, session, trimmed, &params).await,
        "xai" => exchange_xai(client, spec, session, trimmed, &params).await,
        "cline" | "clinepass" => exchange_cline(client, spec, session, trimmed, &params).await,
        "kimchi" => exchange_kimchi(client, spec, trimmed, &params).await,
        "devin" => exchange_devin(client, spec, session, trimmed, &params).await,
        "trae" => exchange_trae(client, trimmed, &params).await,
        "zed" => exchange_zed(client, session, trimmed, &params).await,
        "xiaomi-mimo" => exchange_xiaomi_mimo(session, trimmed, &params),
        "aws-quick" => exchange_aws_quick(client, session, trimmed, &params).await,
        "claude-web" | "gemini-web" => {
            validate_direct_credential(client, spec, "cookie", trimmed, &Map::new()).await
        }
        other => Err(format!("Callback exchange not supported for {other}")),
    }
}

fn extract_code_or_raw<'a>(raw: &'a str, params: &'a HashMap<String, String>) -> &'a str {
    params
        .get("code")
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(raw)
}

async fn exchange_claude(
    client: &Client,
    spec: &OAuthProviderSpec,
    session: &PendingOAuthSession,
    raw: &str,
    params: &HashMap<String, String>,
) -> Result<OAuthTokenBundle, String> {
    let raw_code = extract_code_or_raw(raw, params);
    let (auth_code, code_state) = match raw_code.split_once('#') {
        Some((c, s)) => (c, s),
        None => (
            raw_code,
            params
                .get("state")
                .map(String::as_str)
                .unwrap_or(session.state.as_str()),
        ),
    };
    let token_url = spec
        .oauth_str("tokenUrl")
        .ok_or("Missing Claude tokenUrl")?;
    let client_id = spec
        .oauth_str("clientId")
        .ok_or("Missing Claude clientId")?;
    let res = client
        .post(token_url)
        .header("Accept", "application/json")
        .json(&json!({
            "code": auth_code,
            "state": if code_state.is_empty() { session.state.as_str() } else { code_state },
            "grant_type": "authorization_code",
            "client_id": client_id,
            "redirect_uri": session.redirect_uri,
            "code_verifier": session.code_verifier,
        }))
        .send()
        .await
        .map_err(|e| format!("Claude token exchange failed: {e}"))?;
    if !res.status().is_success() {
        let t = res.text().await.unwrap_or_default();
        return Err(format!("Claude token exchange failed: {t}"));
    }
    let data: Value = res.json().await.map_err(|e| e.to_string())?;
    let access_token = json_str(&data, &["access_token"])
        .ok_or("Missing access_token in Claude response")?
        .to_string();
    Ok(OAuthTokenBundle {
        auth_type: "oauth".into(),
        access_token,
        refresh_token: json_str(&data, &["refresh_token"]).map(str::to_string),
        expires_at_ms: OAuthTokenBundle::expires_in_to_ms(json_i64(&data, &["expires_in"])),
        scope: json_str(&data, &["scope"]).map(str::to_string),
        plan: Some("Claude Code".into()),
        ..Default::default()
    })
}

async fn exchange_codex(
    client: &Client,
    spec: &OAuthProviderSpec,
    session: &PendingOAuthSession,
    raw: &str,
    params: &HashMap<String, String>,
) -> Result<OAuthTokenBundle, String> {
    let code = extract_code_or_raw(raw, params);
    let token_url = spec.oauth_str("tokenUrl").ok_or("Missing Codex tokenUrl")?;
    let client_id = spec.oauth_str("clientId").ok_or("Missing Codex clientId")?;
    let res = client
        .post(token_url)
        .header("Accept", "application/json")
        .form(&[
            ("grant_type", "authorization_code"),
            ("client_id", client_id),
            ("code", code),
            ("redirect_uri", &session.redirect_uri),
            ("code_verifier", &session.code_verifier),
        ])
        .send()
        .await
        .map_err(|e| format!("Codex token exchange failed: {e}"))?;
    if !res.status().is_success() {
        let t = res.text().await.unwrap_or_default();
        return Err(format!("Codex token exchange failed: {t}"));
    }
    let data: Value = res.json().await.map_err(|e| e.to_string())?;
    let access_token = json_str(&data, &["access_token"])
        .ok_or("Missing access_token in Codex response")?
        .to_string();
    let id_token = json_str(&data, &["id_token"]).map(str::to_string);
    let info = extract_codex_account_info(id_token.as_deref(), &access_token);
    let mut public_metadata = Map::new();
    if let Some(ref aid) = info.chatgpt_account_id {
        public_metadata.insert("chatgptAccountId".into(), json!(aid));
    }
    if let Some(ref pt) = info.chatgpt_plan_type {
        public_metadata.insert("chatgptPlanType".into(), json!(pt));
    }
    Ok(OAuthTokenBundle {
        auth_type: "oauth".into(),
        access_token,
        refresh_token: json_str(&data, &["refresh_token"]).map(str::to_string),
        id_token,
        expires_at_ms: OAuthTokenBundle::expires_in_to_ms(json_i64(&data, &["expires_in"])),
        email: info.email,
        account_id: info.chatgpt_account_id,
        plan: info.chatgpt_plan_type,
        public_metadata,
        ..Default::default()
    })
}

async fn exchange_google_codeassist(
    client: &Client,
    spec: &OAuthProviderSpec,
    session: &PendingOAuthSession,
    raw: &str,
    params: &HashMap<String, String>,
) -> Result<OAuthTokenBundle, String> {
    let code = extract_code_or_raw(raw, params);
    let token_url = spec
        .oauth_str("tokenUrl")
        .unwrap_or("https://oauth2.googleapis.com/token");
    let client_id = spec
        .oauth_str("clientId")
        .ok_or("Missing Google clientId")?;
    let client_secret = spec.oauth_str("clientSecret").unwrap_or("");
    let res = client
        .post(token_url)
        .header("Accept", "application/json")
        .form(&[
            ("grant_type", "authorization_code"),
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("code", code),
            ("redirect_uri", &session.redirect_uri),
        ])
        .send()
        .await
        .map_err(|e| format!("Google token exchange failed: {e}"))?;
    if !res.status().is_success() {
        let t = res.text().await.unwrap_or_default();
        return Err(format!("Google token exchange failed: {t}"));
    }
    let data: Value = res.json().await.map_err(|e| e.to_string())?;
    let access_token = json_str(&data, &["access_token"])
        .ok_or("Missing access_token in Google response")?
        .to_string();

    let userinfo_url = spec
        .oauth_str("userInfoUrl")
        .unwrap_or("https://www.googleapis.com/oauth2/v1/userinfo");
    let email = match client
        .get(format!("{userinfo_url}?alt=json"))
        .header("Authorization", format!("Bearer {access_token}"))
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r
            .json::<Value>()
            .await
            .ok()
            .and_then(|v| json_str(&v, &["email"]).map(str::to_string)),
        _ => None,
    };

    let load_url = spec
        .oauth_str("loadCodeAssistEndpoint")
        .unwrap_or("https://cloudcode-pa.googleapis.com/v1internal:loadCodeAssist");
    let mut project_id = String::new();
    let mut plan: Option<String> = None;
    if let Ok(lr) = client
        .post(load_url)
        .header("Authorization", format!("Bearer {access_token}"))
        .header("User-Agent", ANTIGRAVITY_LOAD_CODE_ASSIST_UA)
        .json(&json!({ "metadata": { "ideType": 9, "platform": 4, "pluginType": 2 }, "mode": 1 }))
        .send()
        .await
    {
        if lr.status().is_success() {
            if let Ok(lv) = lr.json::<Value>().await {
                if let Some(pid) = lv
                    .pointer("/cloudaicompanionProject/id")
                    .or_else(|| lv.get("cloudaicompanionProject"))
                    .and_then(Value::as_str)
                {
                    project_id = pid.trim().to_string();
                }
                plan = lv
                    .pointer("/currentTier/name")
                    .and_then(Value::as_str)
                    .map(str::to_string);
            }
        }
    }

    let mut public_metadata = Map::new();
    if !project_id.is_empty() {
        public_metadata.insert("projectId".into(), json!(project_id));
    }
    Ok(OAuthTokenBundle {
        auth_type: "oauth".into(),
        access_token,
        refresh_token: json_str(&data, &["refresh_token"]).map(str::to_string),
        expires_at_ms: OAuthTokenBundle::expires_in_to_ms(json_i64(&data, &["expires_in"])),
        scope: json_str(&data, &["scope"]).map(str::to_string),
        email,
        plan,
        public_metadata,
        ..Default::default()
    })
}

async fn exchange_chatgpt_dynamic(
    client: &Client,
    spec: &OAuthProviderSpec,
    session: &PendingOAuthSession,
    raw: &str,
    params: &HashMap<String, String>,
) -> Result<OAuthTokenBundle, String> {
    let code = extract_code_or_raw(raw, params);
    let issued_client_id = params
        .get("client_id")
        .map(String::as_str)
        .or_else(|| session.extra.get("clientId").and_then(Value::as_str))
        .filter(|s| !s.trim().is_empty())
        .ok_or("Missing dynamically issued client_id in ChatGPT callback")?;
    let token_url = spec
        .oauth_str("tokenUrl")
        .unwrap_or("https://auth.openai.com/api/accounts/oauth/token");
    let res = client
        .post(token_url)
        .header("Accept", "application/json")
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("client_id", issued_client_id),
            ("redirect_uri", &session.redirect_uri),
            ("code_verifier", &session.code_verifier),
            ("resource", "https://api.openai.com/v1"),
        ])
        .send()
        .await
        .map_err(|e| format!("ChatGPT dynamic token exchange failed: {e}"))?;
    if !res.status().is_success() {
        let t = res.text().await.unwrap_or_default();
        return Err(format!("ChatGPT dynamic token exchange failed: {t}"));
    }
    let data: Value = res.json().await.map_err(|e| e.to_string())?;
    let access_token = json_str(&data, &["access_token"])
        .ok_or("Missing access_token")?
        .to_string();
    let email = extract_email_from_jwt(&access_token);
    let mut public_metadata = Map::new();
    public_metadata.insert("authMethod".into(), json!("dynamic_agent_client"));
    public_metadata.insert("clientId".into(), json!(issued_client_id));
    Ok(OAuthTokenBundle {
        auth_type: "oauth".into(),
        access_token,
        refresh_token: json_str(&data, &["refresh_token"]).map(str::to_string),
        expires_at_ms: OAuthTokenBundle::expires_in_to_ms(json_i64(&data, &["expires_in"])),
        email,
        public_metadata,
        ..Default::default()
    })
}

async fn exchange_google_ai_plan(
    client: &Client,
    spec: &OAuthProviderSpec,
    session: &PendingOAuthSession,
    raw: &str,
    params: &HashMap<String, String>,
) -> Result<OAuthTokenBundle, String> {
    let code = extract_code_or_raw(raw, params);
    let dpop_key = session
        .dpop_key
        .as_ref()
        .ok_or("Missing DPoP device key; restart Google AI Ultra Plan sign-in")?;
    let token_url = spec
        .oauth_str("tokenUrl")
        .unwrap_or("https://oauth2.googleapis.com/token");
    let client_id = session
        .extra
        .get("clientId")
        .and_then(Value::as_str)
        .or_else(|| spec.oauth_str("clientId"))
        .ok_or("Missing clientId")?;
    let client_secret = session
        .extra
        .get("clientSecret")
        .and_then(Value::as_str)
        .or_else(|| spec.oauth_str("clientSecret"))
        .unwrap_or("");

    let mut form_fields = vec![
        ("grant_type", "authorization_code"),
        ("code", code),
        ("client_id", client_id),
        ("redirect_uri", &session.redirect_uri),
        ("code_verifier", &session.code_verifier),
    ];
    if !client_secret.is_empty() {
        form_fields.push(("client_secret", client_secret));
    }

    let mut nonce: Option<String> = None;
    for attempt in 0..2 {
        let proof = dpop_key.sign_proof("POST", token_url, nonce.as_deref(), None)?;
        let res = client
            .post(token_url)
            .header("Accept", "application/json")
            .header("DPoP", proof)
            .form(&form_fields)
            .send()
            .await
            .map_err(|e| format!("Google AI Plan token exchange failed: {e}"))?;
        let next_nonce = res
            .headers()
            .get("dpop-nonce")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let status = res.status();
        let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
        if status.is_success() {
            if let Some(access_token) = json_str(&data, &["access_token"]).map(str::to_string) {
                let mut secret_extras = Map::new();
                if let Ok(kval) = serde_json::to_value(dpop_key) {
                    secret_extras.insert("dpopKey".into(), kval);
                }
                if let Some(n) = next_nonce.or(nonce) {
                    secret_extras.insert("dpopNonce".into(), json!(n));
                }
                if !client_secret.is_empty() {
                    secret_extras.insert("clientSecret".into(), json!(client_secret));
                }
                let mut public_metadata = Map::new();
                public_metadata.insert("clientId".into(), json!(client_id));
                return Ok(OAuthTokenBundle {
                    auth_type: "oauth".into(),
                    access_token,
                    refresh_token: json_str(&data, &["refresh_token"]).map(str::to_string),
                    expires_at_ms: OAuthTokenBundle::expires_in_to_ms(json_i64(
                        &data,
                        &["expires_in"],
                    )),
                    secret_extras,
                    public_metadata,
                    ..Default::default()
                });
            }
        }
        let is_nonce_err = (status.as_u16() == 400 || status.as_u16() == 401)
            && (json_str(&data, &["error"]) == Some("use_dpop_nonce")
                || json_str(&data, &["error_description"])
                    .is_some_and(|s| s.to_ascii_lowercase().contains("use_dpop_nonce")));
        if attempt == 0 && is_nonce_err && next_nonce.is_some() {
            nonce = next_nonce;
            continue;
        }
        let msg = json_str(&data, &["error_description", "error"])
            .unwrap_or("DPoP token exchange failed");
        return Err(format!("Google AI Plan exchange failed ({status}): {msg}"));
    }
    Err("Google AI Plan DPoP exchange exceeded retries".to_string())
}

async fn exchange_xai(
    client: &Client,
    spec: &OAuthProviderSpec,
    session: &PendingOAuthSession,
    raw: &str,
    params: &HashMap<String, String>,
) -> Result<OAuthTokenBundle, String> {
    let code = extract_code_or_raw(raw, params);
    let token_url = spec
        .oauth_str("tokenUrl")
        .unwrap_or("https://auth.x.ai/oauth2/token");
    let client_id = spec.oauth_str("clientId").ok_or("Missing xAI clientId")?;
    let res = client
        .post(token_url)
        .header("Accept", "application/json")
        .form(&[
            ("grant_type", "authorization_code"),
            ("client_id", client_id),
            ("code", code),
            ("redirect_uri", &session.redirect_uri),
            ("code_verifier", &session.code_verifier),
        ])
        .send()
        .await
        .map_err(|e| format!("xAI token exchange failed: {e}"))?;
    if !res.status().is_success() {
        let t = res.text().await.unwrap_or_default();
        return Err(format!("xAI token exchange failed: {t}"));
    }
    let data: Value = res.json().await.map_err(|e| e.to_string())?;
    let access_token = json_str(&data, &["access_token"])
        .ok_or("Missing access_token in xAI response")?
        .to_string();
    let id_token = json_str(&data, &["id_token"]).map(str::to_string);
    let email = id_token.as_deref().and_then(extract_email_from_jwt);
    Ok(OAuthTokenBundle {
        auth_type: "oauth".into(),
        access_token,
        refresh_token: json_str(&data, &["refresh_token"]).map(str::to_string),
        id_token,
        expires_at_ms: OAuthTokenBundle::expires_in_to_ms(json_i64(&data, &["expires_in"])),
        scope: json_str(&data, &["scope"]).map(str::to_string),
        email,
        ..Default::default()
    })
}

async fn exchange_cline(
    client: &Client,
    spec: &OAuthProviderSpec,
    session: &PendingOAuthSession,
    raw: &str,
    params: &HashMap<String, String>,
) -> Result<OAuthTokenBundle, String> {
    let code = extract_code_or_raw(raw, params);
    // Cline may encode token JSON directly in base64 inside `code`.
    let decoded_opt = B64_STD
        .decode(code)
        .or_else(|_| B64_URL.decode(code.trim_end_matches('=')))
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|s| {
            let end = s.rfind('}')?;
            serde_json::from_str::<Value>(&s[..=end]).ok()
        });
    if let Some(tok_data) = decoded_opt {
        if let Some(at) = json_str(&tok_data, &["accessToken", "access_token"]).map(str::to_string)
        {
            return Ok(OAuthTokenBundle {
                auth_type: "oauth".into(),
                access_token: at,
                refresh_token: json_str(&tok_data, &["refreshToken", "refresh_token"])
                    .map(str::to_string),
                email: json_str(&tok_data, &["email"]).map(str::to_string),
                expires_at_ms: tok_data
                    .get("expiresAt")
                    .and_then(Value::as_str)
                    .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                    .map(|dt| dt.timestamp_millis())
                    .or_else(|| OAuthTokenBundle::expires_in_to_ms(Some(3600))),
                ..Default::default()
            });
        }
    }
    let exchange_url = spec
        .oauth_str("tokenExchangeUrl")
        .or_else(|| spec.oauth_str("tokenUrl"))
        .unwrap_or("https://api.cline.bot/api/v1/auth/token");
    let res = client
        .post(exchange_url)
        .header("Accept", "application/json")
        .json(&json!({
            "grant_type": "authorization_code",
            "code": code,
            "client_type": "extension",
            "redirect_uri": session.redirect_uri,
        }))
        .send()
        .await
        .map_err(|e| format!("Cline token exchange failed: {e}"))?;
    if !res.status().is_success() {
        let t = res.text().await.unwrap_or_default();
        return Err(format!("Cline token exchange failed: {t}"));
    }
    let body: Value = res.json().await.map_err(|e| e.to_string())?;
    let data = body.get("data").unwrap_or(&body);
    let access_token = json_str(data, &["accessToken", "access_token"])
        .ok_or("Missing Cline accessToken")?
        .to_string();
    Ok(OAuthTokenBundle {
        auth_type: "oauth".into(),
        access_token,
        refresh_token: json_str(data, &["refreshToken", "refresh_token"]).map(str::to_string),
        email: data
            .pointer("/userInfo/email")
            .and_then(Value::as_str)
            .map(str::to_string),
        expires_at_ms: OAuthTokenBundle::expires_in_to_ms(Some(3600)),
        ..Default::default()
    })
}

async fn exchange_kimchi(
    client: &Client,
    spec: &OAuthProviderSpec,
    raw: &str,
    params: &HashMap<String, String>,
) -> Result<OAuthTokenBundle, String> {
    let token = params
        .get("token")
        .or_else(|| params.get("access_token"))
        .or_else(|| params.get("code"))
        .map(String::as_str)
        .unwrap_or(raw)
        .trim();
    if token.is_empty() {
        return Err("Missing Kimchi token".to_string());
    }
    let val_url = spec
        .oauth_str("validationUrl")
        .unwrap_or("https://api.cast.ai/v1/llm/openai/supported-providers");
    let res = client
        .get(val_url)
        .header("Authorization", format!("Bearer {token}"))
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| format!("Kimchi validation failed: {e}"))?;
    if !res.status().is_success() {
        return Err(format!(
            "Kimchi token validation failed (HTTP {})",
            res.status()
        ));
    }
    let mut email = None;
    let mut display_name = None;
    if let Some(ui_url) = spec.oauth_str("userInfoUrl") {
        if let Ok(ur) = client
            .get(ui_url)
            .header("Authorization", format!("Bearer {token}"))
            .header("Accept", "application/json")
            .send()
            .await
        {
            if ur.status().is_success() {
                if let Ok(u) = ur.json::<Value>().await {
                    email = json_str(&u, &["email"]).map(str::to_string);
                    display_name = json_str(&u, &["name", "username"]).map(str::to_string);
                }
            }
        }
    }
    Ok(OAuthTokenBundle {
        auth_type: "oauth".into(),
        access_token: token.to_string(),
        email,
        display_name,
        ..Default::default()
    })
}

async fn exchange_devin(
    client: &Client,
    spec: &OAuthProviderSpec,
    _session: &PendingOAuthSession,
    raw: &str,
    params: &HashMap<String, String>,
) -> Result<OAuthTokenBundle, String> {
    let token = params
        .get("access_token")
        .or_else(|| params.get("devin_code"))
        .or_else(|| params.get("token"))
        .or_else(|| params.get("code"))
        .map(String::as_str)
        .unwrap_or(raw)
        .trim();
    let clean = token
        .strip_prefix("Bearer ")
        .or_else(|| token.strip_prefix("bearer "))
        .unwrap_or(token)
        .trim();
    if clean.is_empty() {
        return Err("Missing Devin/Windsurf token".to_string());
    }
    let default_server = spec
        .oauth_str("apiServerUrl")
        .unwrap_or("https://server.codeium.com");
    if clean.starts_with("devin-session-token$") || clean.starts_with("sk-ws-") {
        let mut secret_extras = Map::new();
        if clean.starts_with("devin-session-token$") {
            secret_extras.insert("sessionToken".into(), json!(clean));
        }
        let mut public_metadata = Map::new();
        public_metadata.insert("apiServerUrl".into(), json!(default_server));
        public_metadata.insert("authMethod".into(), json!("imported"));
        return Ok(OAuthTokenBundle {
            auth_type: "oauth".into(),
            access_token: clean.to_string(),
            secret_extras,
            public_metadata,
            ..Default::default()
        });
    }
    if clean.starts_with("auth1_") {
        let session_tok = exchange_devin_auth1_token(client, clean).await?;
        let mut secret_extras = Map::new();
        secret_extras.insert("sessionToken".into(), json!(session_tok));
        secret_extras.insert("auth1Token".into(), json!(clean));
        let mut public_metadata = Map::new();
        public_metadata.insert("authMethod".into(), json!("devin_auth1"));
        public_metadata.insert(
            "apiServerUrl".into(),
            json!("https://server.self-serve.windsurf.com"),
        );
        return Ok(OAuthTokenBundle {
            auth_type: "oauth".into(),
            access_token: session_tok,
            refresh_token: Some(clean.to_string()),
            secret_extras,
            public_metadata,
            ..Default::default()
        });
    }
    // Firebase JWT -> RegisterUser
    let reg_res = client
        .post("https://register.windsurf.com/exa.seat_management_pb.SeatManagementService/RegisterUser")
        .header("Accept", "application/json")
        .header("User-Agent", WINDSURF_UA)
        .json(&json!({ "firebase_id_token": clean }))
        .send()
        .await
        .map_err(|e| format!("Devin RegisterUser failed: {e}"))?;
    if !reg_res.status().is_success() {
        let t = reg_res.text().await.unwrap_or_default();
        return Err(format!("Devin RegisterUser failed: {t}"));
    }
    let reg: Value = reg_res.json().await.map_err(|e| e.to_string())?;
    let api_key = json_str(&reg, &["apiKey", "api_key"])
        .ok_or("Devin RegisterUser missing apiKey")?
        .to_string();
    let api_server = json_str(&reg, &["apiServerUrl", "api_server_url"])
        .unwrap_or(default_server)
        .to_string();
    let mut public_metadata = Map::new();
    public_metadata.insert("apiServerUrl".into(), json!(api_server));
    public_metadata.insert("authMethod".into(), json!("oauth"));
    let mut secret_extras = Map::new();
    secret_extras.insert("firebaseIdToken".into(), json!(clean));
    Ok(OAuthTokenBundle {
        auth_type: "oauth".into(),
        access_token: api_key,
        display_name: json_str(&reg, &["name"]).map(str::to_string),
        secret_extras,
        public_metadata,
        ..Default::default()
    })
}

pub async fn exchange_devin_auth1_token(
    client: &Client,
    auth1_token: &str,
) -> Result<String, String> {
    let token_bytes = auth1_token.as_bytes();
    let mut body = Vec::with_capacity(token_bytes.len() + 8);
    body.push(0x0a);
    let mut n = token_bytes.len();
    while n > 0x7f {
        body.push(((n & 0x7f) as u8) | 0x80);
        n >>= 7;
    }
    body.push(n as u8);
    body.extend_from_slice(token_bytes);

    let res = client
        .post("https://windsurf.com/_backend/exa.seat_management_pb.SeatManagementService/WindsurfPostAuth")
        .header("Content-Type", "application/proto")
        .header("connect-protocol-version", "1")
        .header("Accept", "application/proto")
        .header("x-devin-auth1-token", auth1_token)
        .header("Origin", "https://windsurf.com")
        .header("Referer", "https://windsurf.com/account/login")
        .header("User-Agent", WINDSURF_UA)
        .body(body)
        .send()
        .await
        .map_err(|e| format!("Devin PostAuth failed: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("Devin PostAuth HTTP {}", res.status()));
    }
    let bytes = res.bytes().await.map_err(|e| e.to_string())?;
    let raw_str = String::from_utf8_lossy(&bytes);
    if let Some(idx) = raw_str.find("devin-session-token$") {
        let rest = &raw_str[idx..];
        let end = rest
            .bytes()
            .take_while(|&b| (0x20..=0x7e).contains(&b))
            .count();
        return Ok(rest[..end].to_string());
    }
    Err("Devin PostAuth response missing devin-session-token".to_string())
}

async fn exchange_trae(
    client: &Client,
    raw: &str,
    params: &HashMap<String, String>,
) -> Result<OAuthTokenBundle, String> {
    let refresh_opt = params
        .get("refreshToken")
        .or_else(|| params.get("refresh_token"))
        .or_else(|| params.get("RefreshToken"))
        .map(String::as_str);
    let cloudide_opt = params
        .get("x-cloudide-token")
        .or_else(|| params.get("accessToken"))
        .or_else(|| params.get("access_token"))
        .map(String::as_str);

    let (access_token, refresh_token, expires_at_ms) = if let Some(rt) = refresh_opt {
        let mut last_err = "no origin succeeded".to_string();
        let mut exchanged = None;
        for origin in TRAE_API_ORIGINS {
            let url = format!("{origin}/cloudide/api/v3/trae/oauth/ExchangeToken");
            let mut req = client
                .post(&url)
                .header("Accept", "application/json")
                .header("User-Agent", TRAE_UA)
                .json(&json!({
                    "ClientID": "ono9krqynydwx5",
                    "RefreshToken": rt,
                    "ClientSecret": "-",
                    "UserID": ""
                }));
            if let Some(ct) = cloudide_opt {
                req = req.header("x-cloudide-token", ct);
            }
            if let Ok(res) = req.send().await {
                if res.status().is_success() {
                    if let Ok(val) = res.json::<Value>().await {
                        if let Some(at) = json_path_str(
                            &val,
                            &[
                                &["Result", "AccessToken"],
                                &["Result", "accessToken"],
                                &["result", "access_token"],
                                &["accessToken"],
                            ],
                        ) {
                            let new_rt = json_path_str(
                                &val,
                                &[
                                    &["Result", "RefreshToken"],
                                    &["result", "refresh_token"],
                                    &["refreshToken"],
                                ],
                            )
                            .unwrap_or_else(|| rt.to_string());
                            exchanged = Some((
                                at,
                                Some(new_rt),
                                OAuthTokenBundle::expires_in_to_ms(Some(14 * 86400)),
                            ));
                            break;
                        }
                    }
                } else {
                    last_err = format!("{url} HTTP {}", res.status());
                }
            }
        }
        exchanged.ok_or_else(|| format!("Trae ExchangeToken failed: {last_err}"))?
    } else {
        let clean = raw
            .trim()
            .strip_prefix("Cloud-IDE-JWT ")
            .or_else(|| raw.trim().strip_prefix("Bearer "))
            .unwrap_or(raw.trim());
        (
            clean.to_string(),
            None,
            OAuthTokenBundle::expires_in_to_ms(Some(14 * 86400)),
        )
    };

    // Best-effort GetUserInfo
    let mut email = None;
    let mut display_name = None;
    for origin in TRAE_API_ORIGINS {
        let url = format!("{origin}/cloudide/api/v3/trae/GetUserInfo");
        if let Ok(res) = client
            .post(&url)
            .header("Accept", "application/json")
            .header("User-Agent", TRAE_UA)
            .header("x-cloudide-token", &access_token)
            .json(&json!({}))
            .send()
            .await
        {
            if res.status().is_success() {
                if let Ok(val) = res.json::<Value>().await {
                    email = json_path_str(
                        &val,
                        &[
                            &["Result", "NonPlainTextEmail"],
                            &["Result", "Email"],
                            &["email"],
                        ],
                    );
                    display_name = json_path_str(
                        &val,
                        &[
                            &["Result", "ScreenName"],
                            &["Result", "Nickname"],
                            &["Result", "Name"],
                        ],
                    );
                    break;
                }
            }
        }
    }

    Ok(OAuthTokenBundle {
        auth_type: "oauth".into(),
        access_token,
        refresh_token,
        expires_at_ms,
        email,
        display_name,
        ..Default::default()
    })
}

async fn exchange_zed(
    client: &Client,
    session: &PendingOAuthSession,
    _raw: &str,
    params: &HashMap<String, String>,
) -> Result<OAuthTokenBundle, String> {
    let user_id = params
        .get("user_id")
        .or_else(|| params.get("userId"))
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .ok_or("Zed callback missing user_id")?;
    let encrypted = params
        .get("access_token")
        .or_else(|| params.get("accessToken"))
        .or_else(|| params.get("token"))
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .ok_or("Zed callback missing access_token")?;
    let priv_b64 = session
        .zed_private_key_b64
        .as_deref()
        .ok_or("Missing Zed private key; restart sign-in")?;
    let access_token = ZedRsaKeypair::decrypt_access_token(priv_b64, encrypted)?;
    let system_id = session
        .extra
        .get("systemId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    let mut email = None;
    let mut display_name = None;
    if let Ok(res) = client
        .get("https://cloud.zed.dev/client/users/me")
        .header("Authorization", format!("{user_id} {access_token}"))
        .header("Accept", "application/json")
        .send()
        .await
    {
        if res.status().is_success() {
            if let Ok(u) = res.json::<Value>().await {
                email = json_str(&u, &["email"]).map(str::to_string);
                display_name = json_str(&u, &["name", "display_name"]).map(str::to_string);
            }
        }
    }

    let mut public_metadata = Map::new();
    public_metadata.insert("userId".into(), json!(user_id));
    public_metadata.insert("systemId".into(), json!(system_id));
    Ok(OAuthTokenBundle {
        auth_type: "oauth".into(),
        access_token,
        email,
        display_name,
        account_id: Some(user_id.to_string()),
        public_metadata,
        ..Default::default()
    })
}

fn exchange_xiaomi_mimo(
    session: &PendingOAuthSession,
    raw: &str,
    params: &HashMap<String, String>,
) -> Result<OAuthTokenBundle, String> {
    let encrypted = params.get("u").map(String::as_str).unwrap_or(raw).trim();
    if encrypted.is_empty() {
        return Err("Missing Xiaomi MiMo encrypted callback parameter `u`".to_string());
    }
    let kp = session
        .mimo_keypair
        .lock()
        .map_err(|_| "mimo keypair lock poisoned".to_string())?
        .take()
        .ok_or("Xiaomi MiMo handshake key already consumed; restart sign-in")?;
    let payload = kp.decrypt_callback(encrypted)?;
    let sk = json_str(&payload, &["sk"])
        .ok_or("Decrypted Xiaomi MiMo payload missing `sk`")?
        .to_string();
    let uid = json_str(&payload, &["uid"]).map(str::to_string);
    let url = json_str(&payload, &["url"]).map(str::to_string);
    let mut public_metadata = Map::new();
    if let Some(ref u) = uid {
        public_metadata.insert("uid".into(), json!(u));
    }
    if let Some(ref u) = url {
        public_metadata.insert("baseUrl".into(), json!(u));
    }
    Ok(OAuthTokenBundle {
        auth_type: "oauth".into(),
        access_token: sk,
        account_id: uid,
        public_metadata,
        ..Default::default()
    })
}

/// Validates AWS Quick host allowlists to prevent SSRF via tampered callbacks.
pub fn is_allowed_aws_quick_issuer(url_str: &str) -> bool {
    let Ok(u) = url::Url::parse(url_str) else {
        return false;
    };
    if u.scheme() != "https" || !u.username().is_empty() || u.password().is_some() {
        return false;
    }
    let Some(host) = u.host_str().map(str::to_ascii_lowercase) else {
        return false;
    };
    host.ends_with(".amazonaws.com")
        || host.ends_with(".awsapps.com")
        || host.ends_with(".aws.com")
        || host.ends_with(".aws.dev")
}

pub fn is_allowed_aws_quick_tenant(url_str: &str) -> bool {
    let normalized = if url_str.starts_with("http://") || url_str.starts_with("https://") {
        url_str.to_string()
    } else {
        format!("https://{url_str}")
    };
    let Ok(u) = url::Url::parse(&normalized) else {
        return false;
    };
    if u.scheme() != "https" || !u.username().is_empty() || u.password().is_some() {
        return false;
    }
    let Some(host) = u.host_str().map(str::to_ascii_lowercase) else {
        return false;
    };
    host.contains(".dp.appintegrations.") && host.ends_with(".plato.ai.aws.dev")
}

/// Handles AWS Quick hop-1 discovery callback (`/callback?nonce=...&issuerUrl=...&tenantUrl=...&idcRegion=...`)
/// by registering a dynamic OIDC client and returning the hop-2 authorize URL to redirect to.
pub async fn handle_aws_quick_discovery_hop(
    client: &Client,
    session: &mut PendingOAuthSession,
    params: &HashMap<String, String>,
    final_redirect_uri: &str,
) -> Result<String, String> {
    let expected_nonce = session
        .extra
        .get("nonce")
        .and_then(Value::as_str)
        .unwrap_or("");
    let got_nonce = params.get("nonce").map(String::as_str).unwrap_or("");
    if !expected_nonce.is_empty() && !got_nonce.is_empty() && expected_nonce != got_nonce {
        return Err("AWS Quick discovery nonce mismatch".to_string());
    }
    let idc_region = params
        .get("idcRegion")
        .or_else(|| params.get("idc_region"))
        .map(String::as_str)
        .unwrap_or("us-east-1");
    if !is_valid_aws_region(idc_region) {
        return Err(format!("Invalid AWS Quick idcRegion: {idc_region}"));
    }
    let issuer_url = params
        .get("issuerUrl")
        .or_else(|| params.get("issuer_url"))
        .map(String::as_str)
        .filter(|s| is_allowed_aws_quick_issuer(s))
        .ok_or("Invalid or disallowed AWS Quick issuerUrl")?;
    let tenant_url = params
        .get("tenantUrl")
        .or_else(|| params.get("tenant_url"))
        .map(String::as_str)
        .filter(|s| is_allowed_aws_quick_tenant(s))
        .ok_or("Invalid or disallowed AWS Quick tenantUrl")?;

    let stage = session
        .extra
        .get("stage")
        .and_then(Value::as_str)
        .unwrap_or("prod");
    let scope = if stage == "prod" {
        "quicksight:read_write"
    } else {
        "quicksight_test:read_write"
    };
    let clean_redirect = final_redirect_uri.trim_end_matches('/');
    let reg_url = format!("https://oidc.{idc_region}.amazonaws.com/client/register");
    let reg_res = client
        .post(&reg_url)
        .header("Accept", "application/json")
        .json(&json!({
            "clientName": "AmazonQuick-Desktop",
            "clientType": "public",
            "scopes": [scope],
            "grantTypes": ["authorization_code", "refresh_token"],
            "redirectUris": [clean_redirect],
            "issuerUrl": issuer_url,
        }))
        .send()
        .await
        .map_err(|e| format!("AWS Quick OIDC client register failed: {e}"))?;
    if !reg_res.status().is_success() {
        let t = reg_res.text().await.unwrap_or_default();
        return Err(format!("AWS Quick client register failed: {t}"));
    }
    let reg: Value = reg_res.json().await.map_err(|e| e.to_string())?;
    let client_id = json_str(&reg, &["clientId", "client_id"])
        .ok_or("AWS Quick register missing clientId")?
        .to_string();
    let client_secret = json_str(&reg, &["clientSecret", "client_secret"])
        .unwrap_or("")
        .to_string();

    session.extra.insert("idcRegion".into(), json!(idc_region));
    session.extra.insert("issuerUrl".into(), json!(issuer_url));
    session.extra.insert("tenantUrl".into(), json!(tenant_url));
    session.extra.insert("clientId".into(), json!(client_id));
    session
        .extra
        .insert("clientSecret".into(), json!(client_secret));
    session.redirect_uri = clean_redirect.to_string();

    let q = encode_query_params(&[
        ("response_type", "code"),
        ("client_id", &client_id),
        ("redirect_uri", clean_redirect),
        ("scope", scope),
        ("state", &session.state),
        ("code_challenge", &session.code_challenge),
        ("code_challenge_method", "S256"),
    ]);
    Ok(format!(
        "https://oidc.{idc_region}.amazonaws.com/authorize?{q}"
    ))
}

async fn exchange_aws_quick(
    client: &Client,
    session: &PendingOAuthSession,
    raw: &str,
    params: &HashMap<String, String>,
) -> Result<OAuthTokenBundle, String> {
    let code = extract_code_or_raw(raw, params);
    let idc_region = session
        .extra
        .get("idcRegion")
        .and_then(Value::as_str)
        .unwrap_or("us-east-1");
    if !is_valid_aws_region(idc_region) {
        return Err(format!("Invalid AWS Quick region: {idc_region}"));
    }
    let client_id = session
        .extra
        .get("clientId")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or("AWS Quick token exchange requires discovery step first")?;
    let client_secret = session
        .extra
        .get("clientSecret")
        .and_then(Value::as_str)
        .unwrap_or("");
    let token_url = format!("https://oidc.{idc_region}.amazonaws.com/token");
    let mut body = json!({
        "grantType": "authorization_code",
        "clientId": client_id,
        "code": code,
        "redirectUri": session.redirect_uri.trim_end_matches('/'),
        "codeVerifier": session.code_verifier,
    });
    if !client_secret.is_empty() {
        body["clientSecret"] = json!(client_secret);
    }
    let res = client
        .post(&token_url)
        .header("Accept", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("AWS Quick token exchange failed: {e}"))?;
    if !res.status().is_success() {
        let t = res.text().await.unwrap_or_default();
        return Err(format!("AWS Quick token exchange failed: {t}"));
    }
    let data: Value = res.json().await.map_err(|e| e.to_string())?;
    let access_token = json_str(&data, &["accessToken", "access_token"])
        .ok_or("Missing accessToken in AWS Quick response")?
        .to_string();
    let id_token = json_str(&data, &["idToken", "id_token"]).map(str::to_string);
    let email = id_token
        .as_deref()
        .and_then(extract_email_from_jwt)
        .or_else(|| extract_email_from_jwt(&access_token));

    let mut secret_extras = Map::new();
    if !client_secret.is_empty() {
        secret_extras.insert("clientSecret".into(), json!(client_secret));
    }
    if let Some(ref it) = id_token {
        secret_extras.insert("idToken".into(), json!(it));
    }
    let mut public_metadata = Map::new();
    public_metadata.insert("idcRegion".into(), json!(idc_region));
    public_metadata.insert("clientId".into(), json!(client_id));
    for k in ["issuerUrl", "tenantUrl", "stage"] {
        if let Some(v) = session.extra.get(k) {
            public_metadata.insert(k.into(), v.clone());
        }
    }
    Ok(OAuthTokenBundle {
        auth_type: "oauth".into(),
        access_token,
        refresh_token: json_str(&data, &["refreshToken", "refresh_token"]).map(str::to_string),
        id_token,
        expires_at_ms: OAuthTokenBundle::expires_in_to_ms(json_i64(
            &data,
            &["expiresIn", "expires_in"],
        )),
        email,
        secret_extras,
        public_metadata,
        ..Default::default()
    })
}

/// Validates and packages a directly-supplied credential (API key, pasted refresh token, or web cookie).
pub async fn validate_direct_credential(
    client: &Client,
    spec: &OAuthProviderSpec,
    auth_type: &str,
    secret_raw: &str,
    extra_meta: &Map<String, Value>,
) -> Result<OAuthTokenBundle, String> {
    let secret = secret_raw.trim();
    if secret.is_empty() {
        return Err("Credential value cannot be empty".to_string());
    }
    let normalized_auth = match auth_type.trim().to_ascii_lowercase().as_str() {
        "cookie" | "web_cookie" => "cookie",
        "apikey" | "api_key" => "apikey",
        "refresh_token" => "oauth",
        _ => {
            if spec.flow_type == "web_cookie" {
                "cookie"
            } else {
                "apikey"
            }
        }
    };

    if normalized_auth == "cookie" {
        if spec.id == "claude-web" && !secret.contains("sessionKey=") {
            return Err(
                "Claude Web cookie must include `sessionKey=...` from claude.ai".to_string(),
            );
        }
        if spec.id == "gemini-web" && !secret.contains("__Secure-1PSID") {
            return Err(
                "Gemini Web cookie must include `__Secure-1PSID=...` from gemini.google.com"
                    .to_string(),
            );
        }
    }

    // Best-effort lightweight validation against `validateUrl` for API keys when available.
    if normalized_auth == "apikey" {
        if let Some(val_url) = spec.validate_url.as_deref() {
            if let Ok(res) = client
                .get(val_url)
                .header("Authorization", format!("Bearer {secret}"))
                .header("Accept", "application/json")
                .send()
                .await
            {
                if res.status().as_u16() == 401 || res.status().as_u16() == 403 {
                    return Err(format!(
                        "{} rejected the API key (HTTP {})",
                        spec.name,
                        res.status()
                    ));
                }
            }
        }
    }

    let mut public_metadata = extra_meta.clone();
    public_metadata.insert("authMethod".into(), json!(normalized_auth));

    if auth_type.eq_ignore_ascii_case("refresh_token") {
        return Ok(OAuthTokenBundle {
            auth_type: "oauth".into(),
            access_token: String::new(),
            refresh_token: Some(secret.to_string()),
            public_metadata,
            ..Default::default()
        });
    }

    Ok(OAuthTokenBundle {
        auth_type: normalized_auth.to_string(),
        access_token: secret.to_string(),
        email: extract_email_from_jwt(secret),
        public_metadata,
        ..Default::default()
    })
}
