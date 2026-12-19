//! Live per-provider quota fetchers ported from `9router/open-sse/services/usage/*.js`
//! and normalized via our `rust-anything`-gated `gated::quota_parsers` module.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::time::Duration;

use chrono::{DateTime, Utc};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use uuid::Uuid;

use crate::catalog::OAuthProviderSpec;
use crate::gated::quota_parsers::{order_quota_rows, parse_provider_quotas};
use crate::oauth_flow::{
    build_kimi_headers, exchange_devin_auth1_token, is_allowed_aws_quick_tenant, OAuthTokenBundle,
    GROK_CLI_PAGER_UA, TRAE_UA, WINDSURF_UA,
};

pub const DEFAULT_REFRESH_INTERVAL_MS: i64 = 60_000;
/// Claude OAuth usage endpoint rate-limits aggressively; poll at most once per 10 minutes unless forced.
pub const CLAUDE_REFRESH_INTERVAL_MS: i64 = 600_000;
pub const DEPLETED_QUOTA_THRESHOLD: f64 = 5.0;

const MINIMAX_SIGN_SECRET: &str = "I*7Cf%WZ#S&%1RlZJ&C2";
const ANTIGRAVITY_HUB_UA: &str = "antigravity/hub/2.32.1 darwin/arm64";
const ANTIGRAVITY_IDE_UA: &str = "antigravity/ide/2.11.0 darwin/arm64";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaFetchResult {
    pub plan: Option<String>,
    /// Normalized quota rows produced by `gated::quota_parsers::parse_provider_quotas`.
    pub quotas: Vec<Value>,
    pub message: Option<String>,
    pub fetched_at_ms: i64,
}

fn parse_reset_time_iso(v: Option<&Value>) -> Option<String> {
    let val = v?;
    if let Some(n) = val.as_f64() {
        if !n.is_finite() || n <= 0.0 {
            return None;
        }
        let ms = if n > 1e12 {
            n as i64
        } else {
            (n * 1000.0) as i64
        };
        return DateTime::from_timestamp_millis(ms).map(|dt| dt.to_rfc3339());
    }
    if let Some(s) = val.as_str() {
        let t = s.trim();
        if t.is_empty() {
            return None;
        }
        if let Ok(n) = t.parse::<f64>() {
            if n.is_finite() && n > 0.0 {
                let ms = if n > 1e12 {
                    n as i64
                } else {
                    (n * 1000.0) as i64
                };
                return DateTime::from_timestamp_millis(ms).map(|dt| dt.to_rfc3339());
            }
        }
        if let Ok(dt) = DateTime::parse_from_rfc3339(t) {
            return Some(dt.with_timezone(&Utc).to_rfc3339());
        }
        if t.len() == 10 {
            if let Ok(dt) = DateTime::parse_from_rfc3339(&format!("{t}T00:00:00Z")) {
                return Some(dt.with_timezone(&Utc).to_rfc3339());
            }
        }
    }
    None
}

fn num_f64(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn normalize_raw_result(spec: &OAuthProviderSpec, raw: Value) -> QuotaFetchResult {
    let plan = raw
        .get("plan")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string);
    let message = raw
        .get("message")
        .or_else(|| raw.get("error"))
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string);
    let parsed = parse_provider_quotas(&spec.id, &raw);
    let ordered = order_quota_rows(&spec.id, parsed, &spec.model_ids());
    QuotaFetchResult {
        plan,
        quotas: ordered,
        message,
        fetched_at_ms: Utc::now().timestamp_millis(),
    }
}

/// Fetches live quota data for a connected OAuth/API-key provider account.
pub async fn fetch_provider_quota(
    client: &Client,
    spec: &OAuthProviderSpec,
    bundle: &OAuthTokenBundle,
) -> QuotaFetchResult {
    let raw = match spec.id.as_str() {
        "github" => fetch_github_usage(client, spec, bundle).await,
        "claude" => fetch_claude_usage(client, spec, bundle).await,
        "codex" => fetch_codex_usage(client, spec, bundle).await,
        "antigravity" => fetch_antigravity_usage(client, spec, bundle).await,
        "gemini-cli" => fetch_gemini_cli_usage(client, spec, bundle).await,
        "kiro" => fetch_kiro_usage(client, spec, bundle).await,
        "qoder" | "qoder-cn" => fetch_qoder_usage(client, spec, bundle).await,
        "glm" => fetch_glm_usage(client, spec, bundle).await,
        "minimax-code" | "minimax-code-global" => {
            fetch_minimax_code_usage(client, spec, bundle).await
        }
        "codebuddy-cn" | "codebuddy-intl" | "workbuddy" => {
            fetch_codebuddy_usage(client, spec, bundle).await
        }
        "grok-cli" => fetch_grok_cli_usage(client, spec, bundle).await,
        "kimi" => fetch_kimi_usage(client, bundle).await,
        "zed" => fetch_zed_usage(client, bundle).await,
        "cursor" => fetch_cursor_usage(client, bundle).await,
        "devin" => fetch_devin_usage(client, bundle).await,
        "trae" => fetch_trae_usage(client, bundle).await,
        "xiaomi-mimo" => fetch_xiaomi_mimo_usage(client, bundle).await,
        "aws-quick" => fetch_aws_quick_usage(client, bundle).await,
        _ => json!({ "message": format!("Quota tracking is not exposed by {}'s API.", spec.name) }),
    };
    normalize_raw_result(spec, raw)
}

async fn fetch_github_usage(
    client: &Client,
    spec: &OAuthProviderSpec,
    bundle: &OAuthTokenBundle,
) -> Value {
    if bundle.access_token.is_empty() {
        return json!({ "message": "No GitHub access token available. Please re-authorize." });
    }
    let url = spec
        .usage_str("url")
        .unwrap_or("https://api.github.com/copilot_internal/user");
    let api_ver = spec.oauth_str("apiVersion").unwrap_or("2025-04-01");
    let ua = spec
        .oauth_str("userAgent")
        .unwrap_or("GitHubCopilotChat/0.38.0");
    let res = match client
        .get(url)
        .timeout(Duration::from_secs(12))
        .header("Authorization", format!("token {}", bundle.access_token))
        .header("Accept", "application/json")
        .header("X-GitHub-Api-Version", api_ver)
        .header("User-Agent", ua)
        .header("Editor-Version", "vscode/1.100.0")
        .header("Editor-Plugin-Version", "copilot-chat/0.26.7")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return json!({ "message": format!("GitHub usage error: {e}") }),
    };
    if !res.status().is_success() {
        return json!({ "message": format!("GitHub API error (HTTP {})", res.status()) });
    }
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    if let Some(snaps) = data.get("quota_snapshots").and_then(Value::as_object) {
        let reset_at = parse_reset_time_iso(data.get("quota_reset_date"));
        let fmt_snap = |q: Option<&Value>| -> Value {
            let Some(o) = q.and_then(Value::as_object) else {
                return json!({ "used": 0, "total": 0, "unlimited": true, "resetAt": reset_at });
            };
            let unlimited = o.get("unlimited").and_then(Value::as_bool).unwrap_or(false);
            let ent = num_f64(o.get("entitlement"));
            let rem = num_f64(o.get("remaining"));
            let used = (ent - rem).max(0.0);
            let mut row = json!({
                "used": used,
                "total": ent,
                "unlimited": unlimited,
                "resetAt": reset_at,
            });
            if unlimited || ent <= 0.0 {
                row["message"] = json!("No finite quota reported");
            }
            row
        };
        return json!({
            "plan": data.get("copilot_plan").and_then(Value::as_str).unwrap_or("copilot"),
            "quotas": {
                "Chat": fmt_snap(snaps.get("chat")),
                "Completions": fmt_snap(snaps.get("completions")),
                "Premium Interactions": fmt_snap(snaps.get("premium_interactions")),
            }
        });
    }
    if data.get("monthly_quotas").is_some() || data.get("limited_user_quotas").is_some() {
        let monthly = data.get("monthly_quotas").unwrap_or(&Value::Null);
        let used = data.get("limited_user_quotas").unwrap_or(&Value::Null);
        let reset_at = parse_reset_time_iso(data.get("limited_user_reset_date"));
        return json!({
            "plan": data.get("copilot_plan").or_else(|| data.get("access_type_sku")).and_then(Value::as_str).unwrap_or("free"),
            "quotas": {
                "Chat": { "used": num_f64(used.get("chat")), "total": num_f64(monthly.get("chat")), "unlimited": false, "resetAt": reset_at },
                "Completions": { "used": num_f64(used.get("completions")), "total": num_f64(monthly.get("completions")), "unlimited": false, "resetAt": reset_at },
            }
        });
    }
    json!({ "message": "GitHub Copilot connected. Unable to parse quota data." })
}

async fn fetch_claude_usage(
    client: &Client,
    spec: &OAuthProviderSpec,
    bundle: &OAuthTokenBundle,
) -> Value {
    if bundle.access_token.is_empty() {
        return json!({ "message": "No Claude access token available." });
    }
    let url = spec
        .usage_str("oauthUrl")
        .unwrap_or("https://api.anthropic.com/api/oauth/usage");
    let res = match client
        .get(format!("{url}?cedar_ember=1"))
        .timeout(Duration::from_secs(12))
        .header("Authorization", format!("Bearer {}", bundle.access_token))
        .header("anthropic-beta", "oauth-2025-04-20")
        .header("anthropic-version", "2023-06-01")
        .header("User-Agent", "claude-cli/2.1.280 (external, cli)")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return json!({ "message": format!("Claude usage error: {e}") }),
    };
    if res.status().as_u16() == 429 {
        return json!({ "message": "Claude usage API rate-limited (429). Chat still works; retry later." });
    }
    if !res.status().is_success() {
        return json!({ "message": format!("Claude usage API returned HTTP {}", res.status()) });
    }
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    let mut quotas = Map::new();
    let make_win = |win: &Value| -> Option<Value> {
        let util = win.get("utilization")?.as_f64()?;
        let rem = (100.0 - util).clamp(0.0, 100.0);
        Some(json!({
            "used": util,
            "total": 100,
            "remaining": rem,
            "remainingPercentage": rem,
            "resetAt": parse_reset_time_iso(win.get("resets_at")),
            "unlimited": false,
        }))
    };
    if let Some(w) = data.get("five_hour").and_then(make_win) {
        quotas.insert("Session (5h)".into(), w);
    }
    if let Some(w) = data.get("seven_day").and_then(make_win) {
        quotas.insert("Weekly (7d)".into(), w);
    }
    if let Some(obj) = data.as_object() {
        for (k, v) in obj {
            if let Some(model_name) = k.strip_prefix("seven_day_") {
                if let Some(w) = make_win(v) {
                    quotas.insert(format!("Weekly {model_name} (7d)"), w);
                }
            }
        }
    }
    if let Some(limits) = data.get("limits").and_then(Value::as_array) {
        for lim in limits {
            if lim.get("kind").and_then(Value::as_str) != Some("weekly_scoped") {
                continue;
            }
            if let (Some(name), Some(pct)) = (
                lim.pointer("/scope/model/display_name")
                    .and_then(Value::as_str),
                lim.get("percent").and_then(Value::as_f64),
            ) {
                let util = pct.clamp(0.0, 100.0);
                let rem = 100.0 - util;
                quotas.insert(
                    format!("Weekly {} (7d)", name.trim()),
                    json!({
                        "used": util,
                        "total": 100,
                        "remaining": rem,
                        "remainingPercentage": rem,
                        "resetAt": parse_reset_time_iso(lim.get("resets_at")),
                        "unlimited": false,
                    }),
                );
            }
        }
    }
    json!({ "plan": "Claude Code", "quotas": Value::Object(quotas) })
}

async fn fetch_codex_usage(
    client: &Client,
    spec: &OAuthProviderSpec,
    bundle: &OAuthTokenBundle,
) -> Value {
    if bundle.access_token.is_empty() {
        return json!({ "message": "No Codex access token available." });
    }
    let url = spec
        .usage_str("url")
        .unwrap_or("https://chatgpt.com/backend-api/wham/usage");
    let res = match client
        .get(url)
        .timeout(Duration::from_secs(12))
        .header("Authorization", format!("Bearer {}", bundle.access_token))
        .header("Accept", "application/json")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return json!({ "message": format!("Codex usage error: {e}") }),
    };
    if !res.status().is_success() {
        return json!({
            "message": format!("Codex connected. Usage API unavailable ({}).", res.status())
        });
    }
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    let mut quotas = Map::new();
    let fmt_win = |w: &Value| -> Value {
        let used = w
            .get("used_percent")
            .or_else(|| w.get("percent_used"))
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
            .clamp(0.0, 100.0);
        let rem = (100.0 - used).max(0.0);
        json!({
            "used": used,
            "total": 100,
            "remaining": rem,
            "remainingPercentage": rem,
            "resetAt": parse_reset_time_iso(w.get("reset_at").or_else(|| w.get("resets_at")).or_else(|| w.get("resetAt"))),
            "unlimited": false,
        })
    };
    let append_pair = |out: &mut Map<String, Value>, prefix: &str, snap: Option<&Value>| {
        let Some(s) = snap else { return };
        let rl = s.get("rate_limit").filter(|v| v.is_object()).unwrap_or(s);
        if let Some(p) = rl.get("primary_window").or_else(|| rl.get("primary")) {
            let k = if prefix.is_empty() {
                "session".to_string()
            } else {
                format!("{prefix}_session")
            };
            out.insert(k, fmt_win(p));
        }
        if let Some(sec) = rl.get("secondary_window").or_else(|| rl.get("secondary")) {
            let k = if prefix.is_empty() {
                "weekly".to_string()
            } else {
                format!("{prefix}_weekly")
            };
            out.insert(k, fmt_win(sec));
        }
    };

    let normal = data
        .get("rate_limit")
        .or_else(|| data.get("rate_limits"))
        .or_else(|| data.pointer("/rate_limits_by_limit_id/codex"));
    append_pair(&mut quotas, "", normal);
    let review = data
        .get("code_review_rate_limit")
        .or_else(|| data.get("review_rate_limit"))
        .or_else(|| data.pointer("/rate_limits_by_limit_id/code_review"));
    append_pair(&mut quotas, "review", review);
    let spark = data
        .get("spark_rate_limit")
        .or_else(|| data.pointer("/rate_limits_by_limit_id/spark"));
    append_pair(&mut quotas, "spark", spark);

    let plan = data
        .get("plan_type")
        .or_else(|| data.pointer("/summary/plan"))
        .and_then(Value::as_str)
        .unwrap_or("Codex");
    json!({ "plan": plan, "quotas": Value::Object(quotas) })
}

async fn fetch_antigravity_usage(
    client: &Client,
    spec: &OAuthProviderSpec,
    bundle: &OAuthTokenBundle,
) -> Value {
    if bundle.access_token.is_empty() {
        return json!({ "message": "No Antigravity access token available." });
    }
    let load_url = spec
        .usage_str("loadProjectApiUrl")
        .unwrap_or("https://cloudcode-pa.googleapis.com/v1internal:loadCodeAssist");
    let sub_info = match client
        .post(load_url)
        .timeout(Duration::from_secs(10))
        .header("Authorization", format!("Bearer {}", bundle.access_token))
        .header("User-Agent", ANTIGRAVITY_IDE_UA)
        .json(&json!({ "metadata": { "ideType": 9, "platform": 4, "pluginType": 2 }, "mode": 1 }))
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r.json::<Value>().await.ok(),
        _ => None,
    };
    let project_id = sub_info
        .as_ref()
        .and_then(|v| {
            v.pointer("/cloudaicompanionProject/id")
                .or_else(|| v.get("cloudaicompanionProject"))
                .and_then(Value::as_str)
        })
        .or_else(|| {
            bundle
                .public_metadata
                .get("projectId")
                .and_then(Value::as_str)
        })
        .map(str::to_string);
    let plan = sub_info
        .as_ref()
        .and_then(|v| v.pointer("/currentTier/name").and_then(Value::as_str))
        .unwrap_or("Antigravity")
        .to_string();

    let quota_url = spec
        .usage_str("quotaApiUrl")
        .unwrap_or("https://daily-cloudcode-pa.googleapis.com/v1internal:fetchAvailableModels");
    let body = match project_id.as_deref() {
        Some(pid) if !pid.is_empty() => json!({ "project": pid }),
        _ => json!({}),
    };
    let res = match client
        .post(quota_url)
        .timeout(Duration::from_secs(10))
        .header("Authorization", format!("Bearer {}", bundle.access_token))
        .header("User-Agent", ANTIGRAVITY_HUB_UA)
        .header("X-Client-Name", "antigravity")
        .header("X-Client-Version", "2.32.1")
        .json(&body)
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return json!({ "plan": plan, "message": format!("Antigravity error: {e}") }),
    };
    if res.status().as_u16() == 401 || res.status().as_u16() == 403 {
        return json!({ "plan": plan, "message": "Antigravity quota API unauthorized. Chat may still work." });
    }
    let mut quotas = Map::new();
    if res.status().is_success() {
        if let Ok(data) = res.json::<Value>().await {
            if let Some(models) = data.get("models").and_then(Value::as_object) {
                for (mk, info) in models {
                    if info.get("isInternal") == Some(&Value::Bool(true)) {
                        continue;
                    }
                    let Some(qi) = info.get("quotaInfo") else {
                        continue;
                    };
                    let frac = qi
                        .get("remainingFraction")
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0);
                    let pct = (frac * 100.0).clamp(0.0, 100.0);
                    let total = 1000.0;
                    let rem = (total * frac).round();
                    let used = (total - rem).max(0.0);
                    let dname = info
                        .get("displayName")
                        .and_then(Value::as_str)
                        .unwrap_or(mk);
                    quotas.insert(
                        mk.clone(),
                        json!({
                            "used": used,
                            "total": total,
                            "resetAt": parse_reset_time_iso(qi.get("resetTime")),
                            "remainingPercentage": pct,
                            "displayName": dname,
                        }),
                    );
                }
            }
        }
    }

    // Best-effort weekly/session summary overlay (`retrieveUserQuotaSummary`)
    let summary_url = spec
        .usage_str("quotaSummaryApiUrl")
        .unwrap_or("https://daily-cloudcode-pa.googleapis.com/v1internal:retrieveUserQuotaSummary");
    if let Ok(sr) = client
        .post(summary_url)
        .timeout(Duration::from_secs(10))
        .header("Authorization", format!("Bearer {}", bundle.access_token))
        .header("User-Agent", ANTIGRAVITY_IDE_UA)
        .header("X-Client-Name", "antigravity")
        .header("X-Client-Version", "2.11.0")
        .json(&body)
        .send()
        .await
    {
        if sr.status().is_success() {
            if let Ok(sdata) = sr.json::<Value>().await {
                if let Some(groups) = sdata
                    .get("groups")
                    .or_else(|| sdata.pointer("/quotaSummary/groups"))
                    .and_then(Value::as_array)
                {
                    for g in groups {
                        let gname = g
                            .get("displayName")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        let is_gem = gname.contains("gemini");
                        let is_cg = gname.contains("claude") || gname.contains("gpt");
                        if !is_gem && !is_cg {
                            continue;
                        }
                        if let Some(buckets) = g.get("buckets").and_then(Value::as_array) {
                            for b in buckets {
                                let w = b
                                    .get("window")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_ascii_lowercase();
                                let btxt = format!(
                                    "{} {}",
                                    b.get("bucketId").and_then(Value::as_str).unwrap_or(""),
                                    b.get("displayName").and_then(Value::as_str).unwrap_or("")
                                )
                                .to_ascii_lowercase();
                                let is_weekly = w == "weekly" || btxt.contains("weekly");
                                let is_session = w == "5h"
                                    || w == "daily"
                                    || btxt.contains("5h")
                                    || btxt.contains("five hour");
                                if !is_weekly && !is_session {
                                    continue;
                                }
                                let disabled =
                                    b.get("disabled").and_then(Value::as_bool).unwrap_or(false);
                                if disabled && is_weekly {
                                    continue;
                                }
                                let frac = if disabled {
                                    0.0
                                } else {
                                    match b.get("remainingFraction").and_then(Value::as_f64) {
                                        Some(f) if f.is_finite() => f,
                                        _ => continue,
                                    }
                                };
                                let (key, dname) = match (is_gem, is_weekly) {
                                    (true, true) => ("gemini_weekly", "Gemini (Weekly)"),
                                    (true, false) => ("gemini_session", "Gemini (5h)"),
                                    (false, true) => ("claude_gpt_weekly", "Claude & GPT (Weekly)"),
                                    (false, false) => ("claude_gpt_session", "Claude & GPT (5h)"),
                                };
                                if quotas.contains_key(key) {
                                    continue;
                                }
                                let total = 1000.0;
                                let used = (total - (total * frac).round()).max(0.0);
                                quotas.insert(
                                    key.to_string(),
                                    json!({
                                        "used": used,
                                        "total": total,
                                        "resetAt": parse_reset_time_iso(b.get("resetTime")),
                                        "remainingPercentage": (frac * 100.0).clamp(0.0, 100.0),
                                        "displayName": dname,
                                    }),
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    json!({ "plan": plan, "quotas": Value::Object(quotas) })
}

async fn fetch_gemini_cli_usage(
    client: &Client,
    spec: &OAuthProviderSpec,
    bundle: &OAuthTokenBundle,
) -> Value {
    if bundle.access_token.is_empty() {
        return json!({ "plan": "Free", "message": "Gemini CLI access token not available." });
    }
    let mut project_id = bundle
        .public_metadata
        .get("projectId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut plan = "Free".to_string();
    if project_id.is_empty() {
        let load_url = spec
            .usage_str("loadCodeAssistUrl")
            .unwrap_or("https://cloudcode-pa.googleapis.com/v1internal:loadCodeAssist");
        if let Ok(r) = client
            .post(load_url)
            .timeout(Duration::from_secs(10))
            .header("Authorization", format!("Bearer {}", bundle.access_token))
            .json(&json!({ "metadata": { "ideType": 9, "platform": 4, "pluginType": 2 } }))
            .send()
            .await
        {
            if r.status().is_success() {
                if let Ok(v) = r.json::<Value>().await {
                    if let Some(pid) = v
                        .pointer("/cloudaicompanionProject/id")
                        .or_else(|| v.get("cloudaicompanionProject"))
                        .and_then(Value::as_str)
                    {
                        project_id = pid.trim().to_string();
                    }
                    if let Some(p) = v.pointer("/currentTier/name").and_then(Value::as_str) {
                        plan = p.to_string();
                    }
                }
            }
        }
    }
    if project_id.is_empty() {
        return json!({
            "plan": plan,
            "message": "Gemini CLI project ID not available. Reconnect Gemini CLI to detect project."
        });
    }
    let quota_url = spec
        .usage_str("quotaUrl")
        .unwrap_or("https://cloudcode-pa.googleapis.com/v1internal:retrieveUserQuota");
    let res = match client
        .post(quota_url)
        .timeout(Duration::from_secs(10))
        .header("Authorization", format!("Bearer {}", bundle.access_token))
        .json(&json!({ "project": project_id }))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return json!({ "plan": plan, "message": format!("Gemini CLI error: {e}") }),
    };
    if !res.status().is_success() {
        return json!({ "plan": plan, "message": format!("Gemini CLI quota error ({}).", res.status()) });
    }
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    let mut quotas = Map::new();
    if let Some(buckets) = data.get("buckets").and_then(Value::as_array) {
        for b in buckets {
            if let (Some(mid), Some(frac)) = (
                b.get("modelId").and_then(Value::as_str),
                b.get("remainingFraction").and_then(Value::as_f64),
            ) {
                let total = 1000.0;
                let used = (total - (total * frac).round()).max(0.0);
                quotas.insert(
                    mid.to_string(),
                    json!({
                        "used": used,
                        "total": total,
                        "resetAt": parse_reset_time_iso(b.get("resetTime")),
                        "remainingPercentage": (frac * 100.0).clamp(0.0, 100.0),
                        "unlimited": false,
                    }),
                );
            }
        }
    }
    json!({ "plan": plan, "quotas": Value::Object(quotas) })
}

async fn fetch_kiro_usage(
    client: &Client,
    spec: &OAuthProviderSpec,
    bundle: &OAuthTokenBundle,
) -> Value {
    if bundle.access_token.is_empty() {
        return json!({ "message": "Kiro access token not available." });
    }
    let cw_host = spec
        .usage_str("cwHost")
        .unwrap_or("https://codewhisperer.us-east-1.amazonaws.com");
    let limits_path = spec.usage_str("limitsPath").unwrap_or("/getUsageLimits");
    let auth_method = bundle
        .public_metadata
        .get("authMethod")
        .and_then(Value::as_str)
        .unwrap_or("builder-id");
    let url = format!(
        "{cw_host}{limits_path}?isEmailRequired=true&origin=AI_EDITOR&resourceType=AGENTIC_REQUEST"
    );
    let mut req = client
        .get(&url)
        .timeout(Duration::from_secs(12))
        .header("Authorization", format!("Bearer {}", bundle.access_token))
        .header("Accept", "application/json");
    if auth_method == "api_key" {
        req = req.header("tokentype", "API_KEY");
    }
    let res = match req.send().await {
        Ok(r) => r,
        Err(e) => return json!({ "message": format!("Kiro usage error: {e}") }),
    };
    if !res.status().is_success() {
        return json!({
            "message": format!("Kiro quota API returned HTTP {}. Chat may still work.", res.status())
        });
    }
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    let reset_at =
        parse_reset_time_iso(data.get("nextDateReset").or_else(|| data.get("resetDate")));
    let mut quotas = Map::new();
    if let Some(list) = data.get("usageBreakdownList").and_then(Value::as_array) {
        for item in list {
            let rtype = item
                .get("resourceType")
                .and_then(Value::as_str)
                .unwrap_or("credits")
                .to_ascii_lowercase();
            let used = num_f64(item.get("currentUsageWithPrecision"));
            let total = num_f64(item.get("usageLimitWithPrecision"));
            quotas.insert(
                rtype.clone(),
                json!({ "used": used, "total": total, "resetAt": reset_at, "unlimited": false }),
            );
            if let Some(ft) = item.get("freeTrialInfo") {
                let fu = num_f64(ft.get("currentUsageWithPrecision"));
                let ftotal = num_f64(ft.get("usageLimitWithPrecision"));
                quotas.insert(
                    format!("{rtype}_freetrial"),
                    json!({
                        "used": fu,
                        "total": ftotal,
                        "resetAt": parse_reset_time_iso(ft.get("freeTrialExpiry")).or_else(|| reset_at.clone()),
                        "unlimited": false,
                    }),
                );
            }
        }
    }
    let plan = data
        .pointer("/subscriptionInfo/subscriptionTitle")
        .and_then(Value::as_str)
        .unwrap_or("Kiro");
    json!({ "plan": plan, "quotas": Value::Object(quotas) })
}

async fn fetch_qoder_usage(
    client: &Client,
    spec: &OAuthProviderSpec,
    bundle: &OAuthTokenBundle,
) -> Value {
    if bundle.access_token.is_empty() {
        return json!({ "message": "Qoder usage unavailable: no access token." });
    }
    let url = spec
        .usage_str("url")
        .or_else(|| spec.oauth_str("quotaUsageUrl"))
        .unwrap_or("https://openapi.qoder.sh/api/v2/quota/usage");
    let res = match client
        .get(url)
        .timeout(Duration::from_secs(12))
        .header("Authorization", format!("Bearer {}", bundle.access_token))
        .header("Accept", "application/json")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return json!({ "message": format!("Qoder usage error: {e}") }),
    };
    if !res.status().is_success() {
        return json!({ "message": format!("Qoder usage API returned HTTP {}", res.status()) });
    }
    let body: Value = res.json().await.unwrap_or_else(|_| json!({}));
    let user_q = body
        .get("userQuota")
        .or_else(|| body.get("planQuota"))
        .unwrap_or(&Value::Null);
    let addon_q = body.get("addOnQuota").unwrap_or(&Value::Null);
    let org_q = body
        .get("orgResourcePackage")
        .or_else(|| body.get("orgQuota"))
        .unwrap_or(&Value::Null);
    let reset_at = body
        .get("expiresAt")
        .and_then(Value::as_i64)
        .and_then(|ms| {
            if ms > 0 && ms < 4_102_444_800_000 {
                DateTime::from_timestamp_millis(ms).map(|dt| dt.to_rfc3339())
            } else {
                None
            }
        });
    let mut quotas = Map::new();
    quotas.insert(
        "plan".into(),
        json!({
            "name": "Plan Credits",
            "used": num_f64(user_q.get("used")),
            "total": num_f64(user_q.get("total")),
            "unit": user_q.get("unit").and_then(Value::as_str).unwrap_or("credits"),
            "resetAt": reset_at,
        }),
    );
    if body.get("addOnQuota").is_some()
        || num_f64(addon_q.get("total")) > 0.0
        || num_f64(addon_q.get("used")) > 0.0
    {
        quotas.insert(
            "addon".into(),
            json!({
                "name": "Add-on Credits",
                "used": num_f64(addon_q.get("used")),
                "total": num_f64(addon_q.get("total")),
                "unit": addon_q.get("unit").and_then(Value::as_str).unwrap_or("credits"),
                "resetAt": null,
            }),
        );
    }
    if num_f64(org_q.get("total")) > 0.0 {
        quotas.insert(
            "organization".into(),
            json!({
                "name": "Organization",
                "used": num_f64(org_q.get("used")),
                "total": num_f64(org_q.get("total")),
                "unit": org_q.get("unit").and_then(Value::as_str).unwrap_or("credits"),
                "resetAt": reset_at,
            }),
        );
    }
    json!({ "quotas": Value::Object(quotas) })
}

async fn fetch_glm_usage(
    client: &Client,
    spec: &OAuthProviderSpec,
    bundle: &OAuthTokenBundle,
) -> Value {
    if bundle.access_token.is_empty() {
        return json!({ "message": "GLM credential not available." });
    }
    let url = spec
        .usage_str("url")
        .unwrap_or("https://api.z.ai/api/monitor/usage/quota/limit");
    let res = match client
        .get(url)
        .timeout(Duration::from_secs(12))
        .header("Authorization", format!("Bearer {}", bundle.access_token))
        .header("Accept", "application/json")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return json!({ "message": format!("GLM usage error: {e}") }),
    };
    if res.status().as_u16() == 401 {
        return json!({ "message": "GLM credential invalid or expired." });
    }
    if !res.status().is_success() {
        return json!({ "message": format!("GLM quota API error ({}).", res.status()) });
    }
    let payload: Value = res.json().await.unwrap_or_else(|_| json!({}));
    let data = payload.get("data").unwrap_or(&Value::Null);
    let mut quotas = Map::new();
    if let Some(limits) = data.get("limits").and_then(Value::as_array) {
        for lim in limits {
            let ltype = lim.get("type").and_then(Value::as_str).unwrap_or("");
            if ltype != "TOKENS_LIMIT" && ltype != "CREDIT_LIMIT" {
                continue;
            }
            let used_pct = num_f64(lim.get("percentage"));
            let rem = (100.0 - used_pct).clamp(0.0, 100.0);
            let unit = lim.get("unit").and_then(Value::as_i64).unwrap_or(0);
            let number = lim.get("number").and_then(Value::as_i64).unwrap_or(0);
            let key = if unit == 3 {
                format!("Session ({number}h)")
            } else if unit == 6 {
                "Weekly (7d)".to_string()
            } else if ltype == "TOKENS_LIMIT" {
                "Tokens".to_string()
            } else {
                format!("Limit ({number})")
            };
            quotas.insert(
                key,
                json!({
                    "used": used_pct,
                    "total": 100,
                    "remaining": rem,
                    "remainingPercentage": rem,
                    "resetAt": parse_reset_time_iso(lim.get("nextResetTime")),
                    "unlimited": false,
                }),
            );
        }
    }
    let plan = data
        .get("level")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or("Coding Plan");
    json!({ "plan": plan, "quotas": Value::Object(quotas) })
}

fn md5_hex(s: &str) -> String {
    format!("{:x}", md5::compute(s.as_bytes()))
}

/// Builds MiniMax Code signed request headers (`yy` and `x-signature` MD5 digests).
pub fn build_minimax_signed_url_and_headers(
    agent_base: &str,
    lang: &str,
    path: &str,
    user_id: &str,
    body_json: Option<&str>,
    now_ms: i64,
) -> (String, Vec<(&'static str, String)>) {
    let uid = if user_id.trim().is_empty() {
        "0"
    } else {
        user_id.trim()
    };
    let now_str = now_ms.to_string();
    let ts_str = (now_ms / 1000).to_string();
    let query = crate::crypto_auth::encode_query_params(&[
        ("device_platform", "mcode"),
        ("biz_id", "3"),
        ("app_id", "3001"),
        ("version_code", "22201"),
        ("unix", &now_str),
        ("timezone_offset", "0"),
        ("sys_language", lang),
        ("lang", lang),
        ("device_id", "0"),
        ("os_name", "android"),
        ("browser_name", "mcode"),
        ("user_id", uid),
        ("client", "mcode"),
    ]);
    let at = format!("{path}?{query}");
    let encoded_at: String = url::form_urlencoded::byte_serialize(at.as_bytes())
        .collect::<String>()
        .replace('+', "%20");
    let now_md5 = md5_hex(&now_str);
    let body_for_yy = body_json.unwrap_or("{}");
    let yy = md5_hex(&format!("{encoded_at}_{body_for_yy}{now_md5}ooui"));
    let x_sig = match body_json {
        Some(b) => md5_hex(&format!("{ts_str}{MINIMAX_SIGN_SECRET}{b}")),
        None => md5_hex(&format!("{ts_str}{MINIMAX_SIGN_SECRET}")),
    };
    let full_url = format!("{}{at}", agent_base.trim_end_matches('/'));
    let headers = vec![
        ("Accept", "application/json".to_string()),
        ("Content-Type", "application/json".to_string()),
        ("User-Agent", "MiniMaxCode".to_string()),
        ("yy", yy),
        ("x-timestamp", ts_str),
        ("x-signature", x_sig),
    ];
    (full_url, headers)
}

async fn fetch_minimax_code_usage(
    client: &Client,
    spec: &OAuthProviderSpec,
    bundle: &OAuthTokenBundle,
) -> Value {
    if bundle.access_token.is_empty() {
        return json!({ "message": "MiniMax Code access token not available." });
    }
    let (agent_base, platform_base, lang) = if spec.id == "minimax-code" {
        (
            "https://agent.minimaxi.com",
            "https://www.minimaxi.com",
            "zh",
        )
    } else {
        (
            "https://agent.minimax.io",
            "https://platform.minimax.io",
            "en",
        )
    };
    let now_ms = Utc::now().timestamp_millis();
    let mut user_id = bundle
        .public_metadata
        .get("realUserID")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    if user_id.is_empty() {
        let (url, hdrs) = build_minimax_signed_url_and_headers(
            agent_base,
            lang,
            "/v1/api/user/info",
            "0",
            None,
            now_ms,
        );
        let mut req = client
            .get(&url)
            .timeout(Duration::from_secs(12))
            .header("Authorization", format!("Bearer {}", bundle.access_token));
        for (k, v) in hdrs {
            req = req.header(k, v);
        }
        if let Ok(r) = req.send().await {
            if r.status().as_u16() == 401 || r.status().as_u16() == 403 {
                return json!({ "message": "MiniMax Code sign-in expired — please re-authorize." });
            }
            if let Ok(v) = r.json::<Value>().await {
                if let Some(id) = v
                    .pointer("/data/userInfo/realUserID")
                    .or_else(|| v.pointer("/data/user_info/real_user_id"))
                    .and_then(Value::as_str)
                {
                    user_id = id.to_string();
                }
            }
        }
    }

    let (m_url, m_hdrs) = build_minimax_signed_url_and_headers(
        agent_base,
        lang,
        "/matrix/api/v1/commerce/get_membership_info",
        &user_id,
        Some("{}"),
        Utc::now().timestamp_millis(),
    );
    let mut m_req = client
        .post(&m_url)
        .timeout(Duration::from_secs(12))
        .header("Authorization", format!("Bearer {}", bundle.access_token))
        .body("{}");
    for (k, v) in m_hdrs {
        m_req = m_req.header(k, v);
    }
    let mem = match m_req.send().await {
        Ok(r) if r.status().is_success() => r.json::<Value>().await.unwrap_or_else(|_| json!({})),
        Ok(r) if r.status().as_u16() == 401 || r.status().as_u16() == 403 => {
            return json!({ "message": "MiniMax Code sign-in expired — please re-authorize." });
        }
        _ => json!({}),
    };
    let d = mem.get("data").unwrap_or(&mem);
    let mut quotas = Map::new();
    let bal_val = d
        .pointer("/op_credit_summary/total_remaining_amount")
        .or_else(|| d.get("opcredit_balance"));
    if let Some(b) = bal_val {
        quotas.insert(
            "Credits".into(),
            json!({
                "used": 0,
                "total": num_f64(Some(b)),
                "isCreditBalance": true,
                "currency": "credits",
            }),
        );
    }
    let has_plan = d
        .get("has_token_plan")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let group_id = d.get("op_group_id").and_then(Value::as_str);
    if has_plan {
        let mut p_req = client
            .get(format!(
                "{platform_base}/v1/api/openplatform/coding_plan/remains"
            ))
            .timeout(Duration::from_secs(12))
            .header("Accept", "application/json")
            .header("Authorization", format!("Bearer {}", bundle.access_token));
        if let Some(g) = group_id {
            p_req = p_req.header("X-Group-Id", g);
        }
        if let Ok(pr) = p_req.send().await {
            if pr.status().is_success() {
                if let Ok(pv) = pr.json::<Value>().await {
                    if let Some(remains) = pv.get("model_remains").and_then(Value::as_array) {
                        for k in remains {
                            let mname = k
                                .get("model_name")
                                .and_then(Value::as_str)
                                .unwrap_or("Plan")
                                .trim();
                            if let Some(left) = k
                                .get("current_interval_remaining_percent")
                                .and_then(Value::as_f64)
                            {
                                let left_c = left.clamp(0.0, 100.0);
                                quotas.insert(
                                    format!("{mname} (Session)"),
                                    json!({
                                        "used": 100.0 - left_c,
                                        "total": 100,
                                        "remaining": left_c,
                                        "remainingPercentage": left_c,
                                        "resetAt": parse_reset_time_iso(k.get("end_time")),
                                    }),
                                );
                            }
                            if let Some(wleft) = k
                                .get("current_weekly_remaining_percent")
                                .and_then(Value::as_f64)
                            {
                                let left_c = wleft.clamp(0.0, 100.0);
                                quotas.insert(
                                    format!("{mname} (Weekly)"),
                                    json!({
                                        "used": 100.0 - left_c,
                                        "total": 100,
                                        "remaining": left_c,
                                        "remainingPercentage": left_c,
                                        "resetAt": parse_reset_time_iso(k.get("weekly_end_time")),
                                    }),
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    let tier = d.get("token_plan_tier").and_then(Value::as_str);
    let plan = if has_plan {
        tier.map(|t| format!("M Plan {t}"))
            .unwrap_or_else(|| "M Plan".to_string())
    } else {
        "Free".to_string()
    };
    json!({ "plan": plan, "quotas": Value::Object(quotas) })
}

async fn fetch_codebuddy_usage(
    client: &Client,
    spec: &OAuthProviderSpec,
    bundle: &OAuthTokenBundle,
) -> Value {
    if bundle.access_token.is_empty() {
        return json!({ "message": format!("{} credential not available.", spec.name) });
    }
    let url = spec
        .usage_str("url")
        .unwrap_or("https://copilot.tencent.com/v2/billing/meter/get-user-resource");
    let mut req = client
        .post(url)
        .timeout(Duration::from_secs(12))
        .header("Authorization", format!("Bearer {}", bundle.access_token))
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .body("{}");
    for (k, v) in &spec.transport_headers {
        req = req.header(k, v);
    }
    let res = match req.send().await {
        Ok(r) => r,
        Err(e) => return json!({ "message": format!("{} usage error: {e}", spec.name) }),
    };
    if !res.status().is_success() {
        return json!({ "message": format!("{} quota API error ({}).", spec.name, res.status()) });
    }
    let payload: Value = res.json().await.unwrap_or_else(|_| json!({}));
    if payload.get("code").and_then(Value::as_i64) != Some(0) {
        return json!({ "message": format!("{} quota error.", spec.name) });
    }
    let accounts = payload
        .pointer("/data/Response/Data/Accounts")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if accounts.is_empty() {
        return json!({ "message": format!("{} connected. No credit package found.", spec.name) });
    }
    let mut quotas = Map::new();
    let mut bonus_idx = 0usize;
    let mut refill_idx = 0usize;
    for acc in &accounts {
        let cycle_end = parse_reset_time_iso(acc.get("CycleEndTime"));
        let ce_ms = cycle_end
            .as_deref()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|d| d.timestamp_millis());
        let ded_ms = num_f64(acc.get("DeductionEndTime")) as i64;
        let is_refill = ce_ms.is_some_and(|ce| ded_ms - ce > 2 * 86_400_000);
        if is_refill {
            refill_idx += 1;
            let name = if refill_idx == 1 {
                "Monthly".to_string()
            } else {
                format!("Monthly {refill_idx}")
            };
            quotas.insert(
                name,
                json!({
                    "used": num_f64(acc.get("CycleCapacityUsedPrecise").or_else(|| acc.get("CycleCapacityUsed"))),
                    "total": num_f64(acc.get("CycleCapacitySizePrecise").or_else(|| acc.get("CycleCapacitySize"))),
                    "resetAt": cycle_end,
                    "unlimited": false,
                    "recurring": true,
                }),
            );
        } else {
            bonus_idx += 1;
            quotas.insert(
                format!("Bonus Pack {bonus_idx}"),
                json!({
                    "used": num_f64(acc.get("CapacityUsedPrecise").or_else(|| acc.get("CapacityUsed"))),
                    "total": num_f64(acc.get("CapacitySizePrecise").or_else(|| acc.get("CapacitySize"))),
                    "resetAt": cycle_end,
                    "unlimited": false,
                    "recurring": false,
                }),
            );
        }
    }
    let plan = accounts
        .first()
        .and_then(|a| a.get("PackageName").or_else(|| a.get("SubProductName")))
        .and_then(Value::as_str)
        .unwrap_or(&spec.name);
    json!({ "plan": plan, "quotas": Value::Object(quotas) })
}

async fn fetch_grok_cli_usage(
    client: &Client,
    spec: &OAuthProviderSpec,
    bundle: &OAuthTokenBundle,
) -> Value {
    if bundle.access_token.is_empty() {
        return json!({ "message": "Grok CLI access token not available." });
    }
    let url = spec
        .usage_str("url")
        .unwrap_or("https://cli-chat-proxy.grok.com/v1/billing?format=credits");
    let res = match client
        .get(url)
        .timeout(Duration::from_secs(12))
        .header("Authorization", format!("Bearer {}", bundle.access_token))
        .header("Accept", "application/json")
        .header("User-Agent", GROK_CLI_PAGER_UA)
        .header("x-xai-token-auth", "xai-grok-cli")
        .header("x-grok-client-version", "1.0.44")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return json!({ "message": format!("Grok CLI usage error: {e}") }),
    };
    if res.status().as_u16() == 401 || res.status().as_u16() == 403 {
        return json!({ "message": "Grok CLI authentication expired. Please re-authorize." });
    }
    if !res.status().is_success() {
        return json!({ "message": format!("Grok CLI billing API error ({}).", res.status()) });
    }
    let billing: Value = res.json().await.unwrap_or_else(|_| json!({}));
    let mut quotas = Map::new();
    let cap = num_f64(
        billing
            .get("monthlyCap")
            .or_else(|| billing.get("spendingLimit"))
            .or_else(|| billing.pointer("/credits/total")),
    );
    let spent = num_f64(
        billing
            .get("currentSpend")
            .or_else(|| billing.get("used"))
            .or_else(|| billing.pointer("/credits/used")),
    );
    let reset_at = parse_reset_time_iso(
        billing
            .get("periodEnd")
            .or_else(|| billing.get("resetAt"))
            .or_else(|| billing.get("resetsAt")),
    );
    if cap > 0.0 {
        quotas.insert(
            "Credits".into(),
            json!({ "used": spent, "total": cap, "resetAt": reset_at, "unlimited": false }),
        );
    }
    if quotas.is_empty() {
        return json!({
            "plan": "Grok Build",
            "message": "Grok Build connected. No numeric credit cap reported."
        });
    }
    json!({ "plan": "Grok Build", "quotas": Value::Object(quotas) })
}

async fn fetch_kimi_usage(client: &Client, bundle: &OAuthTokenBundle) -> Value {
    if bundle.access_token.is_empty() {
        return json!({ "message": "Kimi credential not available." });
    }
    let mut req = client
        .get("https://api.kimi.com/coding/v1/usages")
        .timeout(Duration::from_secs(12))
        .header("Accept", "application/json")
        .header("Content-Type", "application/json");
    if bundle.auth_type == "apikey" {
        req = req.header("x-api-key", &bundle.access_token);
    } else {
        req = req.header("Authorization", format!("Bearer {}", bundle.access_token));
        let dev_id = bundle
            .public_metadata
            .get("deviceId")
            .and_then(Value::as_str)
            .unwrap_or("");
        for (k, v) in build_kimi_headers(dev_id) {
            req = req.header(k, v);
        }
    }
    let res = match req.send().await {
        Ok(r) => r,
        Err(e) => return json!({ "message": format!("Kimi usage error: {e}") }),
    };
    if res.status().as_u16() == 401 {
        return json!({ "plan": "Kimi Coding", "message": "Kimi authentication expired. Please re-authorize." });
    }
    if res.status().as_u16() == 403 {
        return json!({
            "plan": "Kimi Coding",
            "message": "Kimi connected, but this account has no permission to view usage."
        });
    }
    if !res.status().is_success() {
        return json!({ "plan": "Kimi Coding", "message": format!("Kimi API error ({}).", res.status()) });
    }
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    let mut quotas = Map::new();
    let u = data.get("usage").unwrap_or(&Value::Null);
    let u_lim = num_f64(u.get("limit").or_else(|| u.get("Limit")));
    let u_used = num_f64(u.get("used").or_else(|| u.get("Used")));
    if u_lim > 0.0 {
        let rem_pct = ((u_lim - u_used).max(0.0) / u_lim) * 100.0;
        quotas.insert(
            "Weekly".into(),
            json!({
                "used": u_used,
                "total": u_lim,
                "remainingPercentage": rem_pct,
                "resetAt": parse_reset_time_iso(u.get("resetTime").or_else(|| u.get("reset_at")).or_else(|| u.get("resetAt"))),
                "unlimited": false,
            }),
        );
    }
    if let Some(limits) = data.get("limits").and_then(Value::as_array) {
        for item in limits {
            let det = item.get("detail").unwrap_or(&Value::Null);
            let lim = num_f64(det.get("limit").or_else(|| det.get("Limit")));
            if lim > 0.0 {
                let rem = det
                    .get("remaining")
                    .or_else(|| det.get("Remaining"))
                    .and_then(Value::as_f64)
                    .unwrap_or(lim)
                    .max(0.0);
                let used = (lim - rem).max(0.0);
                quotas.insert(
                    "Ratelimit".into(),
                    json!({
                        "used": used,
                        "total": lim,
                        "remainingPercentage": (rem / lim) * 100.0,
                        "resetAt": parse_reset_time_iso(det.get("resetTime").or_else(|| det.get("reset_at"))),
                        "unlimited": false,
                    }),
                );
            }
        }
    }
    let level = data
        .pointer("/user/membership/level")
        .and_then(Value::as_str)
        .unwrap_or("");
    let plan = match level {
        "LEVEL_BASIC" => "Moderato",
        "LEVEL_INTERMEDIATE" => "Allegretto",
        "LEVEL_ADVANCED" => "Allegro",
        "LEVEL_STANDARD" => "Vivace",
        _ => "Kimi Coding",
    };
    json!({ "plan": plan, "quotas": Value::Object(quotas) })
}

async fn fetch_zed_usage(client: &Client, bundle: &OAuthTokenBundle) -> Value {
    let uid = bundle
        .public_metadata
        .get("userId")
        .and_then(Value::as_str)
        .or(bundle.account_id.as_deref())
        .unwrap_or("");
    if uid.is_empty() || bundle.access_token.is_empty() {
        return json!({ "message": "Zed credentials missing userId or token." });
    }
    let res = match client
        .get("https://cloud.zed.dev/client/users/me")
        .timeout(Duration::from_secs(12))
        .header("Authorization", format!("{uid} {}", bundle.access_token))
        .header("Accept", "application/json")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return json!({ "message": format!("Zed usage error: {e}") }),
    };
    if !res.status().is_success() {
        return json!({ "message": format!("Zed API returned HTTP {}", res.status()) });
    }
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    let plan_obj = data.get("plan").unwrap_or(&Value::Null);
    let raw_plan = plan_obj
        .get("plan_v3")
        .or_else(|| plan_obj.get("plan_v2"))
        .or_else(|| plan_obj.get("plan"))
        .and_then(Value::as_str)
        .unwrap_or("zed");
    let plan = match raw_plan.to_ascii_lowercase().as_str() {
        "zed_free" => "Zed Free",
        "zed_pro" => "Zed Pro",
        "zed_pro_trial" => "Zed Pro Trial",
        "zed_student" => "Zed Student",
        "zed_business" => "Zed Business",
        _ => "Zed",
    };
    let reset_at = parse_reset_time_iso(plan_obj.pointer("/subscription_period/ended_at"));
    let mut quotas = Map::new();
    let parse_lim = |v: Option<&Value>| -> (bool, f64) {
        match v {
            Some(Value::String(s)) if s.trim() == "unlimited" => (true, 0.0),
            Some(Value::Object(o)) if o.get("unlimited") == Some(&Value::Bool(true)) => (true, 0.0),
            Some(Value::Object(o)) => (
                false,
                num_f64(o.get("limited").or_else(|| o.get("Limited"))).max(0.0),
            ),
            other => (false, num_f64(other).max(0.0)),
        }
    };
    let usage = plan_obj.get("usage").unwrap_or(&Value::Null);
    if let Some(ep) = usage
        .get("edit_predictions")
        .or_else(|| usage.get("editPredictions"))
    {
        let used = num_f64(ep.get("used")).max(0.0);
        let (unlim, total) = parse_lim(ep.get("limit"));
        quotas.insert(
            "Edit Predictions".into(),
            json!({
                "used": used,
                "total": total,
                "unlimited": unlim,
                "resetAt": reset_at,
            }),
        );
    }
    if let Some(mr) = usage
        .get("model_requests")
        .or_else(|| usage.get("modelRequests"))
    {
        let used = num_f64(mr.get("used")).max(0.0);
        let (unlim, total) = parse_lim(mr.get("limit"));
        if unlim || total > 0.0 {
            quotas.insert(
                "Hosted Model Requests".into(),
                json!({
                    "used": used,
                    "total": total,
                    "unlimited": unlim,
                    "resetAt": reset_at,
                }),
            );
        }
    }
    json!({ "plan": plan, "quotas": Value::Object(quotas) })
}

async fn fetch_cursor_usage(client: &Client, bundle: &OAuthTokenBundle) -> Value {
    if bundle.access_token.is_empty() {
        return json!({ "message": "Cursor access token not available." });
    }
    let call_dash = |method: &'static str| async move {
        client
            .post(format!(
                "https://api2.cursor.sh/aiserver.v1.DashboardService/{method}"
            ))
            .timeout(Duration::from_secs(8))
            .header("Authorization", format!("Bearer {}", bundle.access_token))
            .header("Content-Type", "application/json")
            .header("Connect-Protocol-Version", "1")
            .body("{}")
            .send()
            .await
            .ok()
    };
    let period = match call_dash("GetCurrentPeriodUsage").await {
        Some(r) if r.status().is_success() => r.json::<Value>().await.ok(),
        _ => None,
    };
    let info = match call_dash("GetPlanInfo").await {
        Some(r) if r.status().is_success() => r.json::<Value>().await.ok(),
        _ => None,
    };
    let Some(usage) = period.as_ref().and_then(|p| p.get("planUsage")) else {
        return json!({ "message": "Cursor usage is unavailable right now." });
    };
    let mut max_pct =
        num_f64(usage.get("totalPercentUsed")).max(num_f64(usage.get("autoPercentUsed")));
    let spend = num_f64(usage.get("totalSpend"));
    let limit = num_f64(usage.get("limit"));
    if limit > 0.0 {
        max_pct = max_pct.max((spend / limit) * 100.0);
    }
    let used = (max_pct * 10.0).round() / 10.0;
    let used = used.clamp(0.0, 100.0);
    let plan = info
        .as_ref()
        .and_then(|i| i.pointer("/planInfo/planName").and_then(Value::as_str))
        .unwrap_or("premium");
    let reset_at = info
        .as_ref()
        .and_then(|i| parse_reset_time_iso(i.pointer("/planInfo/includedUsageResetsAt")))
        .or_else(|| {
            period
                .as_ref()
                .and_then(|p| parse_reset_time_iso(p.get("billingCycleEnd")))
        });
    json!({
        "plan": plan,
        "quotas": {
            "Included Usage": {
                "used": used,
                "total": 100,
                "remainingPercentage": (100.0 - used).max(0.0),
                "resetAt": reset_at,
                "unlimited": false,
            }
        }
    })
}

/// Minimal raw protobuf wire decoder for Devin/Windsurf `GetPlanStatus` response.
pub enum ProtoVal {
    Varint(u64),
    Fixed64(f64),
    Bytes(Vec<u8>),
}

fn read_varint(buf: &[u8], mut pos: usize) -> Option<(u64, usize)> {
    let mut res: u64 = 0;
    let mut shift: u32 = 0;
    while pos < buf.len() {
        let b = buf[pos];
        pos += 1;
        if shift < 64 {
            res |= u64::from(b & 0x7f) << shift;
        }
        if b & 0x80 == 0 {
            return Some((res, pos));
        }
        shift = shift.saturating_add(7);
    }
    Some((res, pos))
}

fn encode_varint(mut v: u64, out: &mut Vec<u8>) {
    while v >= 0x80 {
        out.push(((v & 0x7f) as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

pub fn parse_proto_fields(buf: &[u8]) -> HashMap<u32, Vec<ProtoVal>> {
    let mut fields: HashMap<u32, Vec<ProtoVal>> = HashMap::new();
    let mut pos = 0;
    while pos < buf.len() {
        let Some((tag, next)) = read_varint(buf, pos) else {
            break;
        };
        if tag == 0 {
            break;
        }
        let field_no = (tag >> 3) as u32;
        let wire = tag & 0x07;
        match wire {
            0 => {
                let Some((val, npos)) = read_varint(buf, next) else {
                    break;
                };
                fields
                    .entry(field_no)
                    .or_default()
                    .push(ProtoVal::Varint(val));
                pos = npos;
            }
            1 => {
                if next + 8 > buf.len() {
                    break;
                }
                let mut arr = [0u8; 8];
                arr.copy_from_slice(&buf[next..next + 8]);
                fields
                    .entry(field_no)
                    .or_default()
                    .push(ProtoVal::Fixed64(f64::from_le_bytes(arr)));
                pos = next + 8;
            }
            2 => {
                let Some((len, cpos)) = read_varint(buf, next) else {
                    break;
                };
                let len = len as usize;
                if cpos.saturating_add(len) > buf.len() {
                    break;
                }
                fields
                    .entry(field_no)
                    .or_default()
                    .push(ProtoVal::Bytes(buf[cpos..cpos + len].to_vec()));
                pos = cpos + len;
            }
            5 => {
                if next + 4 > buf.len() {
                    break;
                }
                pos = next + 4;
            }
            _ => break,
        }
    }
    fields
}

fn proto_varint(fields: &HashMap<u32, Vec<ProtoVal>>, no: u32) -> Option<u64> {
    fields.get(&no)?.iter().find_map(|v| match v {
        ProtoVal::Varint(n) => Some(*n),
        _ => None,
    })
}

fn proto_bytes(fields: &HashMap<u32, Vec<ProtoVal>>, no: u32) -> Option<&[u8]> {
    fields.get(&no)?.iter().find_map(|v| match v {
        ProtoVal::Bytes(b) => Some(b.as_slice()),
        _ => None,
    })
}

fn proto_f64(fields: &HashMap<u32, Vec<ProtoVal>>, no: u32) -> Option<f64> {
    fields.get(&no)?.iter().find_map(|v| match v {
        ProtoVal::Fixed64(f) if f.is_finite() => Some(*f),
        _ => None,
    })
}

/// Parses Devin/Windsurf `GetPlanStatus` protobuf bytes into normalized raw quota JSON.
pub fn parse_devin_plan_status_proto(bytes: &[u8]) -> Result<Value, String> {
    let root = parse_proto_fields(bytes);
    let ps_bytes = proto_bytes(&root, 1).ok_or("Missing planStatus field 1")?;
    let sf = parse_proto_fields(ps_bytes);
    let mut plan_name = "Devin".to_string();
    let mut monthly_prompt = None;
    let mut monthly_flow = None;
    if let Some(pi_bytes) = proto_bytes(&sf, 1) {
        let pif = parse_proto_fields(pi_bytes);
        if let Some(raw_name) = proto_bytes(&pif, 2).and_then(|b| std::str::from_utf8(b).ok()) {
            let t = raw_name.trim();
            if !t.is_empty() {
                plan_name = t.to_string();
            }
        }
        monthly_prompt = proto_varint(&pif, 12);
        monthly_flow = proto_varint(&pif, 13);
    }
    let plan_end_iso = proto_bytes(&sf, 3)
        .and_then(|b| proto_varint(&parse_proto_fields(b), 1))
        .and_then(|sec| DateTime::from_timestamp(sec as i64, 0).map(|d| d.to_rfc3339()));
    let avail_prompt = proto_varint(&sf, 8);
    let avail_flow = proto_varint(&sf, 9);
    let used_prompt = proto_varint(&sf, 6);
    let used_flow = proto_varint(&sf, 5);
    let daily_rem = proto_varint(&sf, 14);
    let weekly_rem = proto_varint(&sf, 15);
    let daily_reset = proto_varint(&sf, 17)
        .and_then(|s| DateTime::from_timestamp(s as i64, 0).map(|d| d.to_rfc3339()))
        .or_else(|| plan_end_iso.clone());
    let weekly_reset = proto_varint(&sf, 18)
        .and_then(|s| DateTime::from_timestamp(s as i64, 0).map(|d| d.to_rfc3339()))
        .or_else(|| plan_end_iso.clone());

    let mut quotas = Map::new();
    if monthly_prompt.is_some() || avail_prompt.is_some() {
        let total = monthly_prompt.or(avail_prompt).unwrap_or(0) as f64;
        let avail = avail_prompt.unwrap_or(total as u64) as f64;
        let used = used_prompt
            .map(|u| u as f64)
            .unwrap_or_else(|| (total - avail).max(0.0));
        quotas.insert(
            "Prompt Credits".into(),
            json!({
                "used": used,
                "total": total,
                "remainingPercentage": if total > 0.0 { ((avail / total) * 100.0).round().clamp(0.0, 100.0) } else { 100.0 },
                "resetAt": plan_end_iso,
            }),
        );
    }
    if monthly_flow.is_some() || avail_flow.is_some() {
        let total = monthly_flow.or(avail_flow).unwrap_or(0) as f64;
        let avail = avail_flow.unwrap_or(total as u64) as f64;
        let used = used_flow
            .map(|u| u as f64)
            .unwrap_or_else(|| (total - avail).max(0.0));
        quotas.insert(
            "Flow Credits".into(),
            json!({
                "used": used,
                "total": total,
                "remainingPercentage": if total > 0.0 { ((avail / total) * 100.0).round().clamp(0.0, 100.0) } else { 100.0 },
                "resetAt": plan_end_iso,
            }),
        );
    }
    if let Some(dr) = daily_rem {
        let pct = (dr as f64).clamp(0.0, 100.0);
        quotas.insert(
            "Daily Quota".into(),
            json!({
                "used": 100.0 - pct,
                "total": 100,
                "remainingPercentage": pct,
                "resetAt": daily_reset,
            }),
        );
    }
    if let Some(wr) = weekly_rem {
        let pct = (wr as f64).clamp(0.0, 100.0);
        quotas.insert(
            "Weekly Quota".into(),
            json!({
                "used": 100.0 - pct,
                "total": 100,
                "remainingPercentage": pct,
                "resetAt": weekly_reset,
            }),
        );
    }
    if let (Some(acu_used), Some(acu_lim)) = (proto_f64(&sf, 19), proto_f64(&sf, 20)) {
        if acu_lim > 0.0 {
            quotas.insert(
                "ACU".into(),
                json!({
                    "used": acu_used,
                    "total": acu_lim,
                    "resetAt": plan_end_iso,
                }),
            );
        }
    }
    Ok(json!({ "plan": plan_name, "quotas": Value::Object(quotas) }))
}

async fn fetch_devin_usage(client: &Client, bundle: &OAuthTokenBundle) -> Value {
    let mut session_token = bundle
        .secret_extras
        .get("sessionToken")
        .and_then(Value::as_str)
        .filter(|s| s.starts_with("devin-session-token$"))
        .or_else(|| {
            bundle
                .access_token
                .starts_with("devin-session-token$")
                .then_some(bundle.access_token.as_str())
        })
        .map(str::to_string);

    if session_token.is_none() {
        let auth1 = bundle
            .secret_extras
            .get("auth1Token")
            .and_then(Value::as_str)
            .or(bundle.refresh_token.as_deref())
            .filter(|s| s.starts_with("auth1_"));
        if let Some(a1) = auth1 {
            if let Ok(st) = exchange_devin_auth1_token(client, a1).await {
                session_token = Some(st);
            }
        }
    }

    if let Some(st) = session_token {
        let mut body = Vec::new();
        body.push(0x0a);
        encode_varint(st.len() as u64, &mut body);
        body.extend_from_slice(st.as_bytes());
        body.push(0x10);
        body.push(0x01);
        let res = match client
            .post("https://windsurf.com/_backend/exa.seat_management_pb.SeatManagementService/GetPlanStatus")
            .timeout(Duration::from_secs(12))
            .header("Content-Type", "application/proto")
            .header("Connect-Protocol-Version", "1")
            .header("X-Auth-Token", &st)
            .header("Origin", "https://windsurf.com")
            .header("Referer", "https://windsurf.com/")
            .header("User-Agent", WINDSURF_UA)
            .body(body)
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => return json!({ "plan": "Devin", "message": format!("Devin usage error: {e}") }),
        };
        if !res.status().is_success() {
            return json!({ "plan": "Devin", "message": format!("Devin GetPlanStatus HTTP {}", res.status()) });
        }
        let bytes = res.bytes().await.unwrap_or_default();
        return match parse_devin_plan_status_proto(&bytes) {
            Ok(v) => v,
            Err(e) => json!({ "plan": "Devin", "message": format!("Devin parse error: {e}") }),
        };
    }

    // Fallback: sk-ws-* API key via GetUserStatus JSON
    if bundle.access_token.starts_with("sk-ws-") {
        let base = bundle
            .public_metadata
            .get("apiServerUrl")
            .and_then(Value::as_str)
            .unwrap_or("https://server.codeium.com")
            .trim_end_matches('/');
        let res = match client
            .post(format!(
                "{base}/exa.seat_management_pb.SeatManagementService/GetUserStatus"
            ))
            .timeout(Duration::from_secs(12))
            .header("Accept", "application/json")
            .header("User-Agent", WINDSURF_UA)
            .json(&json!({
                "metadata": {
                    "apiKey": bundle.access_token,
                    "ideName": "Windsurf",
                    "ideVersion": "1.0.0",
                    "extensionName": "codeium.windsurf",
                    "extensionVersion": "1.0.0",
                    "locale": "en",
                    "os": "linux",
                }
            }))
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => return json!({ "plan": "Devin", "message": format!("Devin error: {e}") }),
        };
        if !res.status().is_success() {
            return json!({ "plan": "Devin", "message": format!("Devin GetUserStatus HTTP {}", res.status()) });
        }
        let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
        let ps = data
            .pointer("/userStatus/planStatus")
            .or_else(|| data.get("planStatus"))
            .unwrap_or(&Value::Null);
        let pi = ps
            .get("planInfo")
            .or_else(|| data.get("planInfo"))
            .unwrap_or(&Value::Null);
        let plan = pi.get("planName").and_then(Value::as_str).unwrap_or("Free");
        let mut quotas = Map::new();
        let mp = num_f64(pi.get("monthlyPromptCredits"));
        let ap = num_f64(ps.get("availablePromptCredits"));
        if mp > 0.0 || ap > 0.0 {
            quotas.insert(
                "Prompt Credits".into(),
                json!({ "used": (mp - ap).max(0.0), "total": mp.max(ap) }),
            );
        }
        let mf = num_f64(pi.get("monthlyFlowCredits"));
        let af = num_f64(ps.get("availableFlowCredits"));
        if mf > 0.0 || af > 0.0 {
            quotas.insert(
                "Flow Credits".into(),
                json!({ "used": (mf - af).max(0.0), "total": mf.max(af) }),
            );
        }
        if let Some(dr) = ps.get("dailyQuotaRemainingPercent").and_then(Value::as_f64) {
            quotas.insert(
                "Daily Quota".into(),
                json!({
                    "used": (100.0 - dr).clamp(0.0, 100.0),
                    "total": 100,
                    "remainingPercentage": dr.clamp(0.0, 100.0),
                    "resetAt": parse_reset_time_iso(ps.get("dailyQuotaResetAtUnix")),
                }),
            );
        }
        if let Some(wr) = ps
            .get("weeklyQuotaRemainingPercent")
            .and_then(Value::as_f64)
        {
            quotas.insert(
                "Weekly Quota".into(),
                json!({
                    "used": (100.0 - wr).clamp(0.0, 100.0),
                    "total": 100,
                    "remainingPercentage": wr.clamp(0.0, 100.0),
                    "resetAt": parse_reset_time_iso(ps.get("weeklyQuotaResetAtUnix")),
                }),
            );
        }
        return json!({ "plan": plan, "quotas": Value::Object(quotas) });
    }

    json!({ "plan": "Devin", "message": "Devin credentials missing or invalid. Please re-login." })
}

async fn fetch_trae_usage(client: &Client, bundle: &OAuthTokenBundle) -> Value {
    if bundle.access_token.is_empty() {
        return json!({ "message": "Trae access token not available." });
    }
    let res = match client
        .post("https://api.marscode.com/cloudide/api/v3/trae/GetUserInfo")
        .timeout(Duration::from_secs(12))
        .header("Accept", "application/json")
        .header("User-Agent", TRAE_UA)
        .header("x-cloudide-token", &bundle.access_token)
        .json(&json!({}))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return json!({ "message": format!("Trae usage error: {e}") }),
    };
    if !res.status().is_success() {
        return json!({ "message": format!("Trae API returned HTTP {}", res.status()) });
    }
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    let plan = data
        .pointer("/Result/UserIdentity")
        .or_else(|| data.pointer("/Result/PlanName"))
        .and_then(Value::as_str)
        .unwrap_or("Trae");
    let mut quotas = Map::new();
    let total = num_f64(
        data.pointer("/Result/QuotaTotal")
            .or_else(|| data.pointer("/Result/TotalQuota")),
    );
    let used = num_f64(
        data.pointer("/Result/QuotaUsed")
            .or_else(|| data.pointer("/Result/UsedQuota")),
    );
    if total > 0.0 {
        quotas.insert("Quota".into(), json!({ "used": used, "total": total }));
    }
    json!({ "plan": plan, "quotas": Value::Object(quotas) })
}

async fn fetch_xiaomi_mimo_usage(client: &Client, bundle: &OAuthTokenBundle) -> Value {
    if bundle.access_token.is_empty() {
        return json!({ "message": "Xiaomi MiMo credential not available." });
    }
    let res = match client
        .get("https://aistudio.xiaomimimo.com/open-apis/v1/user/usage")
        .timeout(Duration::from_secs(10))
        .header("Authorization", format!("Bearer {}", bundle.access_token))
        .header("X-Mimo-Source", "mimocode-cli")
        .header("Accept", "application/json")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return json!({ "message": format!("Xiaomi MiMo usage error: {e}") }),
    };
    if res.status().as_u16() == 401 {
        return json!({
            "plan": "Xiaomi MiMo",
            "message": "Weekly quota requires Xiaomi account session. API key alone is insufficient."
        });
    }
    if !res.status().is_success() {
        return json!({ "plan": "Xiaomi MiMo", "message": format!("Usage API error ({}).", res.status()) });
    }
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    if let Some(pct) = data.pointer("/data/percent").and_then(Value::as_f64) {
        let rem = pct.round().clamp(0.0, 100.0);
        return json!({
            "plan": "Xiaomi MiMo",
            "quotas": {
                "Weekly": {
                    "used": 100.0 - rem,
                    "total": 100,
                    "remainingPercentage": rem,
                    "resetAt": parse_reset_time_iso(data.pointer("/data/resetDate")),
                    "unlimited": false,
                }
            }
        });
    }
    json!({ "plan": "Xiaomi MiMo", "message": "Xiaomi MiMo usage data unavailable." })
}

async fn fetch_aws_quick_usage(client: &Client, bundle: &OAuthTokenBundle) -> Value {
    let bearer = bundle
        .secret_extras
        .get("idToken")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .or(bundle.id_token.as_deref())
        .unwrap_or(bundle.access_token.as_str());
    if bearer.is_empty() {
        return json!({ "message": "Missing AWS Quick token." });
    }
    let tenant = bundle
        .public_metadata
        .get("tenantUrl")
        .and_then(Value::as_str)
        .unwrap_or("https://cell001.dp.appintegrations.us-east-1.prod.plato.ai.aws.dev");
    if !is_allowed_aws_quick_tenant(tenant) {
        return json!({ "message": "Disallowed AWS Quick tenant URL." });
    }
    let url = format!(
        "{}/integration/quick-work/qbs-event",
        tenant.trim_end_matches('/')
    );
    let res = match client
        .post(&url)
        .timeout(Duration::from_secs(12))
        .header("Authorization", format!("Bearer {bearer}"))
        .header("Accept", "application/json")
        .header("x-amzn-qs-internal-trace-id", Uuid::new_v4().to_string())
        .json(&json!({
            "eventType": "getAvailableEntitlementUnits",
            "eventBody": {
                "getAvailableEntitlementUnits": {
                    "awsAccountId": bundle.public_metadata.get("awsAccountId").and_then(Value::as_str).unwrap_or("")
                }
            }
        }))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return json!({ "message": format!("AWS Quick usage error: {e}") }),
    };
    if res.status().as_u16() == 401 || res.status().as_u16() == 403 {
        return json!({ "message": "AWS Quick session expired; please reconnect." });
    }
    if !res.status().is_success() {
        return json!({ "message": format!("AWS Quick usage HTTP {}", res.status()) });
    }
    let data: Value = res.json().await.unwrap_or_else(|_| json!({}));
    let ent_data = data
        .pointer("/eventResponse/getAvailableEntitlementUnitsResponse")
        .or_else(|| data.get("getAvailableEntitlementUnitsResponse"))
        .unwrap_or(&data);
    let mut quotas = Map::new();
    if let Some(list) = ent_data.get("entitlements").and_then(Value::as_array) {
        for ent in list {
            let prov = num_f64(ent.get("numMinsProvisioned"));
            if prov <= 0.0 {
                continue;
            }
            let avail = num_f64(ent.get("numMinsAvailable")).max(0.0);
            let used = (prov - avail).max(0.0);
            let utype = ent
                .get("unitType")
                .and_then(Value::as_str)
                .unwrap_or("monthly")
                .to_ascii_lowercase();
            let key = if utype == "agent_time" || utype == "agent_minutes" {
                "Agent Minutes".to_string()
            } else {
                utype
            };
            quotas.insert(
                key,
                json!({
                    "used": used,
                    "total": prov,
                    "remainingPercentage": (avail / prov) * 100.0,
                    "resetAt": parse_reset_time_iso(ent_data.pointer("/subscriptionMetadata/freeTrialMetadata/expiryDate")),
                }),
            );
        }
    }
    let plan = ent_data
        .pointer("/subscriptionMetadata/subscriptionType")
        .and_then(Value::as_str)
        .unwrap_or("AWS Quick");
    json!({ "plan": plan, "quotas": Value::Object(quotas) })
}
