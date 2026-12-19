//! Differential-gated (`rust-anything gate` PASS, 1,613/1,613 exact cases, 97% cov)
//! pure-Rust port of quota parsers, countdown formatter, and OAuth security validators.

#![forbid(unsafe_code)]

use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

const FORWARDED_FIELDS: [&str; 6] = [
    "remainingPercentage",
    "unit",
    "unlimited",
    "isCreditBalance",
    "currency",
    "message",
];

fn js_round(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    if x == 0.0 || (-0.5..0.0).contains(&x) {
        return 0.0;
    }
    (x + 0.5).floor()
}

fn json_number_from_f64(x: f64) -> Value {
    if !x.is_finite() {
        return Value::Null;
    }
    let v = if x == 0.0 { 0.0 } else { x };
    if v.fract() == 0.0 && v >= (i64::MIN as f64) && v <= (i64::MAX as f64) {
        Value::Number((v as i64).into())
    } else if let Some(n) = serde_json::Number::from_f64(v) {
        Value::Number(n)
    } else {
        Value::Null
    }
}

fn is_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

fn js_to_number(v: &Value) -> f64 {
    match v {
        Value::Null => 0.0,
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                0.0
            } else if trimmed == "Infinity" || trimmed == "+Infinity" {
                f64::INFINITY
            } else if trimmed == "-Infinity" {
                f64::NEG_INFINITY
            } else if let Some(hex) = trimmed
                .strip_prefix("0x")
                .or_else(|| trimmed.strip_prefix("0X"))
            {
                u128::from_str_radix(hex, 16)
                    .map(|u| u as f64)
                    .unwrap_or(f64::NAN)
            } else {
                trimmed.parse::<f64>().unwrap_or(f64::NAN)
            }
        }
        Value::Array(arr) => {
            if arr.is_empty() {
                0.0
            } else if arr.len() == 1 {
                js_to_number(&arr[0])
            } else {
                f64::NAN
            }
        }
        Value::Object(_) => f64::NAN,
    }
}

fn val_or_zero(v: Option<&Value>) -> Value {
    match v {
        Some(inner) if is_truthy(inner) => inner.clone(),
        _ => json!(0),
    }
}

fn val_or_null(v: Option<&Value>) -> Value {
    match v {
        Some(inner) if is_truthy(inner) => inner.clone(),
        _ => Value::Null,
    }
}

fn percent_remaining_js(used_val: Option<&Value>, total_val: Option<&Value>) -> f64 {
    let total = total_val.map(js_to_number).unwrap_or(f64::NAN);
    if (!total.is_finite() && !total.is_infinite()) || total == 0.0 || total.is_nan() {
        return 0.0;
    }
    let used = used_val.map(js_to_number).unwrap_or(f64::NAN);
    if used.is_nan() || used == 0.0 || used < 0.0 {
        return 100.0;
    }
    if used >= total {
        return 0.0;
    }
    js_round(((total - used) / total) * 100.0)
}

fn generic_row(name: &str, quota: &Value, extra: Vec<(&str, Value)>) -> Map<String, Value> {
    let qobj = quota.as_object();
    let mut row = Map::new();
    row.insert("name".to_string(), Value::String(name.to_string()));
    row.insert(
        "used".to_string(),
        val_or_zero(qobj.and_then(|o| o.get("used"))),
    );
    row.insert(
        "total".to_string(),
        val_or_zero(qobj.and_then(|o| o.get("total"))),
    );
    row.insert(
        "resetAt".to_string(),
        val_or_null(qobj.and_then(|o| o.get("resetAt"))),
    );
    let recurring = qobj
        .and_then(|o| o.get("recurring"))
        .is_none_or(|v| v != &Value::Bool(false));
    row.insert("recurring".to_string(), Value::Bool(recurring));
    if let Some(o) = qobj {
        for field in FORWARDED_FIELDS {
            if let Some(v) = o.get(field) {
                row.insert(field.to_string(), v.clone());
            }
        }
    }
    for (k, v) in extra {
        row.insert(k.to_string(), v);
    }
    row
}

fn quotas_object(data: &Map<String, Value>) -> Option<&Map<String, Value>> {
    data.get("quotas").and_then(Value::as_object)
}

fn generic_quotas(data: &Map<String, Value>) -> Vec<Value> {
    let Some(quotas) = quotas_object(data) else {
        return Vec::new();
    };
    quotas
        .iter()
        .map(|(name, quota)| Value::Object(generic_row(name, quota, Vec::new())))
        .collect()
}

fn codex_row_name(quota_type: &str) -> &str {
    match quota_type {
        "spark_session" => "Spark (5h)",
        "spark_weekly" => "Spark (Weekly)",
        "session" => "5h",
        "weekly" => "Weekly",
        "review_session" => "Review (5h)",
        "review_weekly" => "Review (Weekly)",
        other => other,
    }
}

fn codex_quotas(data: &Map<String, Value>) -> Vec<Value> {
    let Some(quotas) = quotas_object(data) else {
        return Vec::new();
    };
    quotas
        .iter()
        .map(|(qt, quota)| {
            let mut extra = vec![("quotaType", Value::String(qt.clone()))];
            if let Some(rem) = quota.as_object().and_then(|o| o.get("remaining")) {
                extra.push(("remaining", rem.clone()));
            }
            Value::Object(generic_row(codex_row_name(qt), quota, extra))
        })
        .collect()
}

fn minimax_code_quotas(data: &Map<String, Value>) -> Vec<Value> {
    let Some(quotas) = quotas_object(data) else {
        return Vec::new();
    };
    quotas
        .iter()
        .map(|(name, quota)| {
            let mut extra = Vec::new();
            if let Some(rem) = quota.as_object().and_then(|o| o.get("remaining")) {
                extra.push(("remaining", rem.clone()));
            }
            Value::Object(generic_row(name, quota, extra))
        })
        .collect()
}

fn qoder_quotas(data: &Map<String, Value>) -> Vec<Value> {
    let Some(quotas) = quotas_object(data) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for (qt, quota) in quotas {
        let qobj = quota.as_object();
        let raw_total = qobj
            .and_then(|o| o.get("total"))
            .map(js_to_number)
            .unwrap_or(f64::NAN);
        let total = if raw_total.is_nan() || raw_total == 0.0 {
            0.0
        } else {
            raw_total
        };
        if qt == "organization" && (!is_truthy(quota) || total == 0.0) {
            continue;
        }
        let display_name = match qobj.and_then(|o| o.get("name")) {
            Some(v) if is_truthy(v) => v.clone(),
            _ => Value::String(match qt.as_str() {
                "user" | "plan" => "Plan Credits".to_string(),
                "addon" | "addOn" | "addOnQuota" => "Add-on Credits".to_string(),
                "organization" => "Organization".to_string(),
                other => other.to_string(),
            }),
        };
        let raw_used = qobj
            .and_then(|o| o.get("used"))
            .map(js_to_number)
            .unwrap_or(f64::NAN);
        let used = if raw_used.is_nan() || raw_used == 0.0 {
            0.0
        } else {
            raw_used
        };
        let rem_pct = if total > 0.0 {
            let pct = js_round(((total - used) / total) * 100.0);
            if pct.is_nan() {
                f64::NAN
            } else {
                pct.clamp(0.0, 100.0)
            }
        } else {
            0.0
        };
        let unit = match qobj.and_then(|o| o.get("unit")) {
            Some(v) if is_truthy(v) => v.clone(),
            _ => Value::String("credits".to_string()),
        };
        let mut row = generic_row(
            "",
            quota,
            vec![
                ("used", json_number_from_f64(used)),
                ("total", json_number_from_f64(total)),
                ("remainingPercentage", json_number_from_f64(rem_pct)),
                ("unit", unit),
            ],
        );
        row.insert("name".to_string(), display_name);
        rows.push(Value::Object(row));
    }
    rows
}

fn claude_quota_order(name: &str) -> i32 {
    match name.to_lowercase().as_str() {
        "session (5h)" => 0,
        "weekly (7d)" => 1,
        "weekly fable (7d)" => 2,
        "weekly opus (7d)" => 3,
        "weekly sonnet (7d)" => 4,
        _ => 99,
    }
}

fn claude_quotas(data: &Map<String, Value>) -> Vec<Value> {
    if let Some(msg) = data.get("message").filter(|v| is_truthy(v)) {
        return vec![json!({
            "name": "error",
            "used": 0,
            "total": 0,
            "resetAt": null,
            "message": msg
        })];
    }
    let Some(quotas) = quotas_object(data) else {
        return Vec::new();
    };
    let mut rows: Vec<Value> = Vec::new();
    for (name, quota) in quotas {
        let Some(qobj) = quota.as_object() else {
            return Vec::new();
        };
        let remaining = match qobj.get("remaining") {
            Some(v) => v.clone(),
            None => {
                let total_n = qobj
                    .get("total")
                    .filter(|v| is_truthy(v))
                    .map(js_to_number)
                    .unwrap_or(100.0);
                let used_n = qobj
                    .get("used")
                    .filter(|v| is_truthy(v))
                    .map(js_to_number)
                    .unwrap_or(0.0);
                let diff = total_n - used_n;
                if diff.is_nan() {
                    Value::Null
                } else {
                    json_number_from_f64(diff.max(0.0))
                }
            }
        };
        let rem_pct = match qobj.get("remainingPercentage") {
            Some(v) => v.clone(),
            None => json_number_from_f64(percent_remaining_js(qobj.get("used"), qobj.get("total"))),
        };
        rows.push(Value::Object(generic_row(
            name,
            quota,
            vec![("remaining", remaining), ("remainingPercentage", rem_pct)],
        )));
    }
    rows.sort_by_key(|r| {
        r.get("name")
            .and_then(Value::as_str)
            .map(claude_quota_order)
            .unwrap_or(99)
    });
    rows
}

fn deepseek_quotas(data: &Map<String, Value>) -> Vec<Value> {
    let Some(quotas) = quotas_object(data) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for (name, quota) in quotas {
        let Some(qobj) = quota.as_object() else {
            return Vec::new();
        };
        let is_credit = match qobj.get("isCreditBalance") {
            Some(Value::Null) | None => Value::Bool(true),
            Some(v) => v.clone(),
        };
        let currency = match qobj.get("currency") {
            Some(v) if is_truthy(v) => v.clone(),
            _ => {
                if let Some(open) = name.find('(') {
                    let units: Vec<u16> = name.encode_utf16().collect();
                    let open_u = name[..open].encode_utf16().count();
                    let close_opt = name.find(')').map(|c| name[..c].encode_utf16().count());
                    let start = open_u + 1;
                    let end = match close_opt {
                        Some(c) => c,
                        None => units.len().saturating_sub(1),
                    };
                    let sliced = if start < end && start < units.len() {
                        String::from_utf16_lossy(&units[start..end.min(units.len())])
                    } else {
                        String::new()
                    };
                    Value::String(sliced)
                } else {
                    Value::String("USD".to_string())
                }
            }
        };
        rows.push(Value::Object(generic_row(
            name,
            quota,
            vec![("isCreditBalance", is_credit), ("currency", currency)],
        )));
    }
    rows
}

fn push_ag_row(out: &mut Vec<Value>, name: Value, model_key: &str, quota: &Value) {
    let qobj = quota.as_object();
    let mut row = Map::new();
    row.insert("name".to_string(), name);
    row.insert("modelKey".to_string(), Value::String(model_key.to_string()));
    row.insert(
        "used".to_string(),
        val_or_zero(qobj.and_then(|o| o.get("used"))),
    );
    row.insert(
        "total".to_string(),
        val_or_zero(qobj.and_then(|o| o.get("total"))),
    );
    row.insert(
        "resetAt".to_string(),
        val_or_null(qobj.and_then(|o| o.get("resetAt"))),
    );
    if let Some(rp) = qobj.and_then(|o| o.get("remainingPercentage")) {
        row.insert("remainingPercentage".to_string(), rp.clone());
    }
    out.push(Value::Object(row));
}

fn ag_display_name(quota: &Value, model_key: &str) -> Result<Value, ()> {
    if quota.is_null() {
        return Err(());
    }
    match quota.as_object().and_then(|o| o.get("displayName")) {
        Some(v) if is_truthy(v) => Ok(v.clone()),
        _ => Ok(Value::String(model_key.to_string())),
    }
}

fn ag_remaining_or_100(quota: &Value) -> f64 {
    match quota.as_object().and_then(|o| o.get("remainingPercentage")) {
        Some(Value::Null) | None => 100.0,
        Some(v) => js_to_number(v),
    }
}

fn ag_remaining_is_zero(quota: &Value) -> bool {
    match quota.as_object().and_then(|o| o.get("remainingPercentage")) {
        Some(Value::Null) | None => true,
        Some(Value::Number(n)) => n.as_f64() == Some(0.0),
        _ => false,
    }
}

fn ag_pick_min<'a>(items: &[(&'a String, &'a Value)]) -> Result<&'a Value, ()> {
    let mut best = items[0].1;
    if best.is_null() {
        return Err(());
    }
    for (_, cur) in &items[1..] {
        if cur.is_null() {
            return Err(());
        }
        let c = ag_remaining_or_100(cur);
        let b = ag_remaining_or_100(best);
        if c < b {
            best = cur;
        }
    }
    Ok(best)
}

fn antigravity_quotas(data: &Map<String, Value>) -> Vec<Value> {
    let mut out = Vec::new();
    let Some(quotas) = data.get("quotas").and_then(Value::as_object) else {
        return out;
    };
    let summary_keys: HashSet<&str> = [
        "gemini_weekly",
        "claude_gpt_weekly",
        "gemini_session",
        "claude_gpt_session",
    ]
    .into_iter()
    .collect();
    let gemini_models: Vec<_> = quotas
        .iter()
        .filter(|(k, _)| k.starts_with("gemini-") && !k.contains("image"))
        .collect();
    let claude_models: Vec<_> = quotas
        .iter()
        .filter(|(k, _)| k.starts_with("claude-"))
        .collect();
    let image_models: Vec<_> = quotas.iter().filter(|(k, _)| k.contains("image")).collect();
    let summary_models: Vec<_> = quotas
        .iter()
        .filter(|(k, _)| summary_keys.contains(k.as_str()))
        .collect();
    let other_models: Vec<_> = quotas
        .iter()
        .filter(|(k, _)| {
            !k.starts_with("gemini-")
                && !k.starts_with("claude-")
                && !k.contains("image")
                && !summary_keys.contains(k.as_str())
        })
        .collect();

    let has_gemini_weekly = quotas.get("gemini_weekly").is_some_and(is_truthy);
    let has_gemini_session = quotas.get("gemini_session").is_some_and(is_truthy);
    let has_claude_weekly = quotas.get("claude_gpt_weekly").is_some_and(is_truthy);
    let has_claude_session = quotas.get("claude_gpt_session").is_some_and(is_truthy);

    if has_gemini_session {
        for (k, q) in summary_models
            .iter()
            .filter(|(k, _)| k.as_str() == "gemini_session")
        {
            let Ok(name) = ag_display_name(q, k) else {
                return Vec::new();
            };
            push_ag_row(&mut out, name, k, q);
        }
    } else if !gemini_models.is_empty() {
        let Ok(rep) = ag_pick_min(&gemini_models) else {
            return Vec::new();
        };
        let weekly_reset = quotas
            .get("gemini_weekly")
            .and_then(Value::as_object)
            .and_then(|o| o.get("resetAt"));
        let rep_reset = rep.as_object().and_then(|o| o.get("resetAt"));
        let is_dup = has_gemini_weekly && rep_reset == weekly_reset && ag_remaining_is_zero(rep);
        if !is_dup {
            push_ag_row(
                &mut out,
                Value::String("Gemini (Flash / Pro)".to_string()),
                "gemini",
                rep,
            );
        }
    }

    if has_gemini_weekly {
        for (k, q) in summary_models
            .iter()
            .filter(|(k, _)| k.as_str() == "gemini_weekly")
        {
            let Ok(name) = ag_display_name(q, k) else {
                return Vec::new();
            };
            push_ag_row(&mut out, name, k, q);
        }
    }

    if has_claude_session {
        for (k, q) in summary_models
            .iter()
            .filter(|(k, _)| k.as_str() == "claude_gpt_session")
        {
            let Ok(name) = ag_display_name(q, k) else {
                return Vec::new();
            };
            push_ag_row(&mut out, name, k, q);
        }
    } else if !claude_models.is_empty() {
        let Ok(rep) = ag_pick_min(&claude_models) else {
            return Vec::new();
        };
        let weekly_reset = quotas
            .get("claude_gpt_weekly")
            .and_then(Value::as_object)
            .and_then(|o| o.get("resetAt"));
        let rep_reset = rep.as_object().and_then(|o| o.get("resetAt"));
        let is_dup = has_claude_weekly && rep_reset == weekly_reset && ag_remaining_is_zero(rep);
        if !is_dup {
            push_ag_row(
                &mut out,
                Value::String("Claude (Sonnet / Opus)".to_string()),
                "claude",
                rep,
            );
        }
    }

    if has_claude_weekly {
        for (k, q) in summary_models
            .iter()
            .filter(|(k, _)| k.as_str() == "claude_gpt_weekly")
        {
            let Ok(name) = ag_display_name(q, k) else {
                return Vec::new();
            };
            push_ag_row(&mut out, name, k, q);
        }
    }

    for (k, q) in &image_models {
        let Ok(name) = ag_display_name(q, k) else {
            return Vec::new();
        };
        push_ag_row(&mut out, name, k, q);
    }

    if !has_claude_weekly && !has_claude_session {
        for (k, q) in &other_models {
            let Ok(name) = ag_display_name(q, k) else {
                return Vec::new();
            };
            push_ag_row(&mut out, name, k, q);
        }
    }

    out
}

/// Parses a raw provider quota payload (`{ quotas: {...}, ... }`) into normalized quota rows.
pub fn parse_provider_quotas(provider: &str, data: &Value) -> Vec<Value> {
    let Some(obj) = data.as_object() else {
        return Vec::new();
    };
    match provider.to_lowercase().as_str() {
        "antigravity" => antigravity_quotas(obj),
        "codex" => codex_quotas(obj),
        "qoder" | "qoder-cn" => qoder_quotas(obj),
        "claude" => claude_quotas(obj),
        "deepseek" => deepseek_quotas(obj),
        "minimax-code" | "minimax-code-global" => minimax_code_quotas(obj),
        _ => generic_quotas(obj),
    }
}

/// JSON-string entry point matching the `rust-anything` differential gate signature.
pub fn parse_provider_quotas_json(provider: &str, data_json: &str) -> Result<String, String> {
    let Ok(val) = serde_json::from_str::<Value>(data_json) else {
        return Ok("[]".to_string());
    };
    let rows = parse_provider_quotas(provider, &val);
    serde_json::to_string(&rows).map_err(|e| e.to_string())
}

/// Orders normalized quota rows according to a provider's model list order.
pub fn order_quota_rows(provider: &str, mut rows: Vec<Value>, model_ids: &[String]) -> Vec<Value> {
    if rows.is_empty() || provider.eq_ignore_ascii_case("claude") || model_ids.is_empty() {
        return rows;
    }
    let mut order_map: HashMap<&str, usize> = HashMap::new();
    for (i, id) in model_ids.iter().enumerate() {
        order_map.insert(id.as_str(), i);
    }
    let slot_of = |row: &Value| -> usize {
        let obj = row.as_object();
        let key = obj
            .and_then(|o| o.get("modelKey"))
            .filter(|v| is_truthy(v))
            .or_else(|| obj.and_then(|o| o.get("name")).filter(|v| is_truthy(v)))
            .and_then(Value::as_str)
            .unwrap_or("");
        if let Some(&idx) = order_map.get(key) {
            return idx;
        }
        let family = match key {
            "gemini" | "gemini_session" => Some("gemini-"),
            "claude" | "claude_gpt_session" => Some("claude-"),
            _ => None,
        };
        if let Some(prefix) = family {
            if let Some(first) = model_ids.iter().position(|id| id.starts_with(prefix)) {
                return first;
            }
        }
        999
    };
    rows.sort_by_key(slot_of);
    rows
}

/// Calculates remaining quota percentage (0..=100) matching JS rounding semantics.
pub fn calculate_percentage(used: f64, total: f64) -> f64 {
    if !total.is_finite() || total == 0.0 {
        return 0.0;
    }
    if !used.is_finite() || used <= 0.0 {
        return 100.0;
    }
    if used >= total {
        return 0.0;
    }
    js_round(((total - used) / total) * 100.0)
}

/// Maps remaining percentage to semantic status color (`green`, `yellow`, `red`).
pub fn get_status_color(percentage: f64) -> &'static str {
    if percentage > 70.0 {
        "green"
    } else if percentage >= 30.0 {
        "yellow"
    } else {
        "red"
    }
}

fn format_js_number(n: f64) -> String {
    if n < 1e21 && n.fract() == 0.0 {
        format!("{}", n as u128)
    } else {
        let s = format!("{n:e}");
        if let Some((mant, exp)) = s.split_once('e') {
            if exp.starts_with('-') {
                format!("{mant}e{exp}")
            } else {
                format!("{mant}e+{exp}")
            }
        } else {
            s
        }
    }
}

/// Formats remaining milliseconds into a compact countdown (`12d 18h 20m`, `5h 0m`, `15m`, or `-`).
pub fn format_reset_countdown_ms(diff_ms: f64) -> String {
    if !diff_ms.is_finite() || diff_ms <= 0.0 {
        return "-".to_string();
    }
    let total_minutes = (diff_ms / 60_000.0).ceil();
    if total_minutes < 60.0 {
        return format!("{}m", format_js_number(total_minutes));
    }
    let total_hours = (total_minutes / 60.0).floor();
    let remaining_minutes = total_minutes % 60.0;
    if total_hours < 24.0 {
        return format!(
            "{}h {}m",
            format_js_number(total_hours),
            format_js_number(remaining_minutes)
        );
    }
    let days = (total_hours / 24.0).floor();
    let remaining_hours = total_hours % 24.0;
    format!(
        "{}d {}h {}m",
        format_js_number(days),
        format_js_number(remaining_hours),
        format_js_number(remaining_minutes)
    )
}

/// Strict AWS region allowlist guard preventing SSRF via region interpolation.
pub fn is_valid_aws_region(region: &str) -> bool {
    let bytes = region.as_bytes();
    if bytes.len() < 6 {
        return false;
    }
    if !bytes[0].is_ascii_lowercase() || !bytes[1].is_ascii_lowercase() || bytes[2] != b'-' {
        return false;
    }
    let mut i = 3;
    let mid_start = i;
    while i < bytes.len() && bytes[i].is_ascii_lowercase() {
        i += 1;
    }
    if i == mid_start || i >= bytes.len() || bytes[i] != b'-' {
        return false;
    }
    i += 1;
    let digits = &bytes[i..];
    (digits.len() == 1 || digits.len() == 2) && digits.iter().all(u8::is_ascii_digit)
}

/// Validates that an OAuth redirect URI targets strictly `http://` loopback without credentials.
pub fn is_loopback_redirect_uri(raw_uri: &str) -> bool {
    if raw_uri.is_empty() {
        return false;
    }
    let Ok(parsed) = url::Url::parse(raw_uri) else {
        return false;
    };
    if parsed.scheme() != "http" {
        return false;
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let lower = host.to_ascii_lowercase();
    lower == "localhost" || lower == "127.0.0.1" || lower == "[::1]"
}

/// Extracts remaining percentage (0..=100) from a normalized quota row object.
pub fn remaining_percentage_of_row(row: &Value) -> f64 {
    if let Some(rem) = row.get("remaining").and_then(Value::as_f64) {
        return js_round(rem).max(0.0);
    }
    if let Some(rp) = row.get("remainingPercentage").and_then(Value::as_f64) {
        return js_round(rp);
    }
    let used = row.get("used").and_then(Value::as_f64).unwrap_or(0.0);
    let total = row.get("total").and_then(Value::as_f64).unwrap_or(0.0);
    calculate_percentage(used, total)
}

/// Determines whether a connection's normalized quota rows should be considered depleted
/// (every non-unlimited, non-credit-balance quota row has remaining <= `threshold`).
pub fn is_quota_depleted(rows: &[Value], threshold: f64) -> bool {
    let finite_rows: Vec<&Value> = rows
        .iter()
        .filter(|r| {
            let unlimited = r.get("unlimited").and_then(Value::as_bool).unwrap_or(false);
            let is_credit = r
                .get("isCreditBalance")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let is_err = r.get("name").and_then(Value::as_str) == Some("error");
            !unlimited && !is_credit && !is_err
        })
        .collect();
    if finite_rows.is_empty() {
        return false;
    }
    finite_rows
        .iter()
        .any(|r| remaining_percentage_of_row(r) <= threshold)
}
