//! Differential-gated (`rust-anything gate` PASS, 1,839/1,839 exact cases, 100% cov) pure-Rust port of ZCode App Usage rollup, KPI totals,
//! active-day streaks, heatmap bucketing, daily model trends, model pie view-model,
//! and Coding Plan chart series.

#![forbid(unsafe_code)]

use crate::gated::{js, utf16};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

const DAY_MS: f64 = 86_400_000.0;
const MAX_HEATMAP_DAYS: i64 = 3660;
const MAX_PIE_SLICES: usize = 6;
const UNKNOWN_MODEL_KEY: &str = "__unknown__";

const CHART_COLORS: [&str; 6] = [
    "var(--color-usage-chart-1)",
    "var(--color-usage-chart-2)",
    "var(--color-usage-chart-3)",
    "var(--color-usage-chart-4)",
    "var(--color-usage-chart-5)",
    "var(--color-usage-chart-6)",
];

const CODING_PLAN_PROVIDER_IDS: [&str; 6] = [
    "account:zai-individual-coding-plan",
    "account:zai-team-coding-plan",
    "account:zai-start-plan",
    "account:bigmodel-individual-coding-plan",
    "account:bigmodel-team-coding-plan",
    "account:bigmodel-start-plan",
];

fn is_js_ws(c: char) -> bool {
    c.is_whitespace() || c == '\u{FEFF}'
}

fn trim_js(s: &str) -> &str {
    s.trim_matches(is_js_ws)
}

fn is_nullish(v: &Value) -> bool {
    v.is_null() || js::is_undefined(v)
}

fn js_to_number(v: Option<&Value>) -> f64 {
    let Some(v) = v else {
        return f64::NAN;
    };
    if let Some(n) = js::as_number(v) {
        return n;
    }
    match v {
        Value::Null => 0.0,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::String(s) => {
            let t = trim_js(s);
            if t.is_empty() {
                0.0
            } else if t == "Infinity" || t == "+Infinity" {
                f64::INFINITY
            } else if t == "-Infinity" {
                f64::NEG_INFINITY
            } else {
                t.parse::<f64>().unwrap_or(f64::NAN)
            }
        }
        Value::Array(a) if a.is_empty() => 0.0,
        Value::Array(a) if a.len() == 1 => {
            if a.first().is_some_and(is_nullish) {
                0.0
            } else {
                js_to_number(a.first())
            }
        }
        _ => f64::NAN,
    }
}

fn js_math_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == 0.0 && b == 0.0 {
        if a.is_sign_positive() || b.is_sign_positive() {
            0.0
        } else {
            -0.0
        }
    } else {
        a.max(b)
    }
}

fn js_json_stringify_into(v: &Value, out: &mut String) {
    if let Some(n) = js::as_number(v) {
        if !n.is_finite() {
            out.push_str("null");
        } else {
            out.push_str(&js::number_to_string(n));
        }
        return;
    }
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::String(s) => {
            if let Ok(q) = serde_json::to_string(s) {
                out.push_str(&q);
            }
        }
        Value::Array(arr) => {
            out.push('[');
            for (i, item) in arr.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                if js::is_undefined(item) {
                    out.push_str("null");
                } else {
                    js_json_stringify_into(item, out);
                }
            }
            out.push(']');
        }
        Value::Object(m) => {
            if js::is_undefined(v) {
                out.push_str("null");
                return;
            }
            out.push('{');
            let mut first = true;
            for (k, val) in m {
                if js::is_undefined(val) {
                    continue;
                }
                if !first {
                    out.push(',');
                }
                first = false;
                if let Ok(qk) = serde_json::to_string(k) {
                    out.push_str(&qk);
                }
                out.push(':');
                js_json_stringify_into(val, out);
            }
            out.push('}');
        }
        Value::Number(_) => {}
    }
}

fn same_value_zero_key(n: f64) -> u64 {
    if n == 0.0 {
        0.0f64.to_bits()
    } else if n.is_nan() {
        f64::NAN.to_bits()
    } else {
        n.to_bits()
    }
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + i64::from(m <= 2), m as u32, d as u32)
}

fn day_index_to_date_inner(day_index: f64) -> Result<String, String> {
    let ms = day_index * DAY_MS;
    if !ms.is_finite() || ms.abs() > 8_640_000_000_000_000.0 {
        return Err("RangeError: Invalid time value".into());
    }
    let truncated = ms.trunc();
    let days = (truncated / DAY_MS).floor() as i64;
    let (y, m, d) = civil_from_days(days);
    let iso_date = if (0..=9999).contains(&y) {
        format!("{y:04}-{m:02}-{d:02}")
    } else if y < 0 {
        format!("-{:06}-{m:02}-{d:02}", y.unsigned_abs())
    } else {
        format!("+{y:06}-{m:02}-{d:02}")
    };
    Ok(iso_date.chars().take(10).collect())
}

fn level_for_inner(tokens: f64, max: f64) -> i64 {
    if tokens <= 0.0 || max <= 0.0 {
        return 0;
    }
    let ratio = tokens / max;
    if ratio > 0.75 {
        4
    } else if ratio > 0.5 {
        3
    } else if ratio > 0.25 {
        2
    } else {
        1
    }
}

fn chart_color_inner(index: f64) -> &'static str {
    let rem = index % (CHART_COLORS.len() as f64);
    if rem.is_finite() && rem.fract() == 0.0 && rem >= 0.0 && (rem as usize) < CHART_COLORS.len() {
        CHART_COLORS[rem as usize]
    } else {
        CHART_COLORS[0]
    }
}

fn resolve_label(model_id: Option<&Value>, unknown: &str) -> Result<String, String> {
    match model_id {
        None => Ok(unknown.to_string()),
        Some(v) if is_nullish(v) => Ok(unknown.to_string()),
        Some(Value::String(s)) => {
            let t = trim_js(s);
            Ok(if t.is_empty() {
                unknown.to_string()
            } else {
                t.to_string()
            })
        }
        _ => Err("TypeError: modelId.trim is not a function".into()),
    }
}

fn prop_f64(obj: &Value, key: &str) -> f64 {
    js_to_number(obj.get(key))
}

fn req_obj<'a>(v: &'a Value, name: &str) -> Result<&'a Value, String> {
    if is_nullish(v) {
        return Err(format!(
            "TypeError: Cannot read properties of null or undefined ({name})"
        ));
    }
    Ok(v)
}

/// Port of `isCodingPlanModelProviderId` (`model-provider-types.ts:73`).
pub fn is_coding_plan_model_provider_id(id: String) -> Result<bool, String> {
    Ok(CODING_PLAN_PROVIDER_IDS.contains(&id.as_str()))
}

/// Port of `regularTpsCacheKey` (`usageStatsService.ts:73`).
pub fn regular_tps_cache_key(
    preferred_provider_id: Value,
    account_access: Value,
    time_zone: Value,
) -> Result<String, String> {
    let tz = if is_nullish(&time_zone) {
        Value::Null
    } else {
        time_zone
    };
    let arr = Value::Array(vec![preferred_provider_id, account_access, tz]);
    let mut out = String::new();
    js_json_stringify_into(&arr, &mut out);
    Ok(out)
}

/// Port of `getAppUsageModelChartColor` (`appUsageChartPalette.ts:10`).
pub fn get_app_usage_model_chart_color(index: f64) -> Result<String, String> {
    Ok(chart_color_inner(index).to_string())
}

/// Port of `dayIndexToDate` (`usage-stats-builder.ts:50`).
pub fn day_index_to_date(day_index: f64) -> Result<String, String> {
    day_index_to_date_inner(day_index)
}

/// Port of `levelFor` (`usage-stats-builder.ts:55`).
pub fn heatmap_level_for(tokens: f64, max: f64) -> Result<Value, String> {
    Ok(json!(level_for_inner(tokens, max)))
}

/// Port of `buildAppUsageSnapshot` (`usage-stats-builder.ts:83`).
pub fn build_app_usage_snapshot(result: Value, opts: Value) -> Result<Value, String> {
    let res = req_obj(&result, "result")?;
    let totals = res
        .get("totals")
        .filter(|v| !is_nullish(v))
        .ok_or_else(|| "TypeError: Cannot read properties of undefined (totals)".to_string())?;
    let turn_totals = res
        .get("turnTotals")
        .filter(|v| !is_nullish(v))
        .ok_or_else(|| "TypeError: Cannot read properties of undefined (turnTotals)".to_string())?;
    let tool_totals = res
        .get("toolTotals")
        .filter(|v| !is_nullish(v))
        .ok_or_else(|| "TypeError: Cannot read properties of undefined (toolTotals)".to_string())?;

    let input_tokens = prop_f64(totals, "inputTokens");
    let cache_creation = prop_f64(totals, "cacheCreationTokens");
    let cache_read = prop_f64(totals, "cacheReadTokens");
    let cache_denom = if input_tokens > 0.0 {
        input_tokens
    } else {
        cache_creation + cache_read
    };
    let cache_hit_rate = if cache_denom > 0.0 {
        cache_read / cache_denom
    } else {
        0.0
    };
    let req_count = prop_f64(totals, "modelRequestCount");
    let err_count = prop_f64(totals, "modelErrorCount");
    let model_error_rate = if req_count > 0.0 {
        err_count / req_count
    } else {
        0.0
    };
    let tool_calls = prop_f64(tool_totals, "toolCallCount");
    let tool_errs = prop_f64(tool_totals, "toolErrorCount");
    let tool_error_rate = if tool_calls > 0.0 {
        tool_errs / tool_calls
    } else {
        0.0
    };

    let days_arr = res
        .get("days")
        .and_then(Value::as_array)
        .ok_or_else(|| "TypeError: result.days is not iterable".to_string())?;
    let mut day_map: HashMap<u64, (f64, Value, Value)> = HashMap::new();
    for d in days_arr {
        let di = prop_f64(d, "dayIndex");
        day_map.insert(
            same_value_zero_key(di),
            (
                prop_f64(d, "totalTokens"),
                d.get("turnCount").cloned().unwrap_or(json!(0)),
                d.get("toolCallCount").cloned().unwrap_or(json!(0)),
            ),
        );
    }

    let opts = req_obj(&opts, "opts")?;
    let tz_off = prop_f64(opts, "tzOffsetMs");
    let end_f = ((prop_f64(opts, "until") + tz_off) / DAY_MS).floor();
    let range_str = opts.get("range").and_then(Value::as_str);
    let day_models_arr = res
        .get("dayModels")
        .and_then(Value::as_array)
        .ok_or_else(|| "TypeError: result.dayModels is not iterable".to_string())?;
    let start_f = if range_str != Some("all") {
        ((prop_f64(opts, "since") + tz_off) / DAY_MS).floor()
    } else {
        let mut all_idx: Vec<f64> = Vec::with_capacity(days_arr.len() + day_models_arr.len());
        for d in days_arr {
            all_idx.push(prop_f64(d, "dayIndex"));
        }
        for dm in day_models_arr {
            all_idx.push(prop_f64(dm, "dayIndex"));
        }
        if all_idx.is_empty() {
            end_f
        } else {
            all_idx.into_iter().fold(f64::INFINITY, |a, b| {
                if a.is_nan() || b.is_nan() {
                    f64::NAN
                } else {
                    a.min(b)
                }
            })
        }
    };
    if !start_f.is_finite() || !end_f.is_finite() || (end_f - start_f) > (MAX_HEATMAP_DAYS as f64) {
        return Err("RangeError: Usage date window exceeds maximum span".into());
    }

    let mut active_days = 0i64;
    let mut current_streak = 0i64;
    let mut longest_streak = 0i64;
    let mut running_streak = 0i64;
    let mut streak_broken = false;
    let mut di = end_f;
    while di >= start_f {
        let tokens = day_map.get(&same_value_zero_key(di)).map_or(0.0, |v| v.0);
        if tokens > 0.0 {
            active_days += 1;
            running_streak += 1;
            longest_streak = longest_streak.max(running_streak);
            if !streak_broken {
                current_streak += 1;
            }
        } else {
            streak_broken = true;
            running_streak = 0;
        }
        di -= 1.0;
    }

    let max_tokens = days_arr
        .iter()
        .fold(0.0f64, |m, d| js_math_max(m, prop_f64(d, "totalTokens")));

    let mut weeks: Vec<Value> = Vec::new();
    let mut week: Vec<Value> = Vec::new();
    let mut di = start_f;
    while di <= end_f {
        let (toks, turns, tools_c) = match day_map.get(&same_value_zero_key(di)) {
            Some((t, tu, tc)) => (*t, tu.clone(), tc.clone()),
            None => (0.0, json!(0), json!(0)),
        };
        week.push(json!({
            "date": day_index_to_date_inner(di)?,
            "level": level_for_inner(toks, max_tokens),
            "totalTokens": js::number(toks),
            "turnCount": turns,
            "toolCallCount": tools_c,
        }));
        if week.len() == 7 {
            weeks.push(json!({ "weekIndex": weeks.len(), "days": week }));
            week = Vec::new();
        }
        di += 1.0;
    }
    if !week.is_empty() {
        while week.len() < 7 {
            week.push(Value::Null);
        }
        weeks.push(json!({ "weekIndex": weeks.len(), "days": week }));
    }

    let heatmap = json!({
        "startDate": day_index_to_date_inner(start_f)?,
        "endDate": day_index_to_date_inner(end_f)?,
        "maxTokens": js::number(max_tokens),
        "weeks": weeks,
    });

    let mut daily_map: HashMap<u64, Vec<(Option<String>, f64)>> = HashMap::new();
    for dm in day_models_arr {
        let idx_f = prop_f64(dm, "dayIndex");
        let mid = dm
            .get("modelId")
            .and_then(Value::as_str)
            .map(str::to_string);
        let toks = prop_f64(dm, "totalTokens");
        let list = daily_map.entry(same_value_zero_key(idx_f)).or_default();
        if let Some((_, existing)) = list.iter_mut().find(|(k, _)| *k == mid) {
            *existing += toks;
        } else {
            list.push((mid, 0.0 + toks));
        }
    }
    let mut daily_model_usage: Vec<Value> = Vec::new();
    let mut di = start_f;
    while di <= end_f {
        let models_list: Vec<Value> = match daily_map.get(&same_value_zero_key(di)) {
            Some(list) => list
                .iter()
                .map(|(mid, toks)| json!({ "modelId": mid, "totalTokens": js::number(*toks) }))
                .collect(),
            None => Vec::new(),
        };
        daily_model_usage.push(json!({
            "date": day_index_to_date_inner(di)?,
            "models": models_list,
        }));
        di += 1.0;
    }

    let models_arr = res
        .get("models")
        .and_then(Value::as_array)
        .ok_or_else(|| "TypeError: result.models is not iterable".to_string())?;
    let total_model_tokens: f64 = models_arr
        .iter()
        .fold(0.0f64, |s, m| s + prop_f64(m, "totalTokens"));
    let models: Vec<Value> = models_arr
        .iter()
        .map(|m| {
            let tt = prop_f64(m, "totalTokens");
            let share = if total_model_tokens > 0.0 {
                tt / total_model_tokens
            } else {
                0.0
            };
            json!({
                "modelId": m.get("modelId").cloned().unwrap_or(Value::Null),
                "totalTokens": m.get("totalTokens").cloned().unwrap_or_else(js::undefined),
                "inputTokens": m.get("inputTokens").cloned().unwrap_or_else(js::undefined),
                "outputTokens": m.get("outputTokens").cloned().unwrap_or_else(js::undefined),
                "requestCount": m.get("requestCount").cloned().unwrap_or_else(js::undefined),
                "share": js::number(share),
            })
        })
        .collect();
    let favorite_model = models.first().map_or(Value::Null, |m| {
        json!({
            "modelId": m.get("modelId").cloned().unwrap_or(Value::Null),
            "totalTokens": m.get("totalTokens").cloned().unwrap_or_else(js::undefined),
            "share": m.get("share").cloned().unwrap_or(json!(0)),
        })
    });

    let tools_arr = res
        .get("tools")
        .and_then(Value::as_array)
        .ok_or_else(|| "TypeError: result.tools is not iterable".to_string())?;
    let tools: Vec<Value> = tools_arr
        .iter()
        .map(|t| {
            let cc = prop_f64(t, "callCount");
            let ec = prop_f64(t, "errorCount");
            let er = if cc > 0.0 { ec / cc } else { 0.0 };
            json!({
                "toolName": t.get("toolName").cloned().unwrap_or_else(js::undefined),
                "callCount": t.get("callCount").cloned().unwrap_or_else(js::undefined),
                "errorCount": t.get("errorCount").cloned().unwrap_or_else(js::undefined),
                "errorRate": js::number(er),
                "avgDurationMs": t.get("avgDurationMs").cloned().unwrap_or(Value::Null),
            })
        })
        .collect();

    Ok(json!({
        "range": opts.get("range").cloned().unwrap_or_else(js::undefined),
        "generatedAt": opts.get("generatedAt").cloned().unwrap_or_else(js::undefined),
        "timeZone": opts.get("timeZone").cloned().unwrap_or_else(js::undefined),
        "source": "agent-db",
        "summary": {
            "totalTokens": totals.get("totalTokens").cloned().unwrap_or_else(js::undefined),
            "inputTokens": totals.get("inputTokens").cloned().unwrap_or_else(js::undefined),
            "outputTokens": totals.get("outputTokens").cloned().unwrap_or_else(js::undefined),
            "reasoningTokens": totals.get("reasoningTokens").cloned().unwrap_or_else(js::undefined),
            "cacheCreationTokens": totals.get("cacheCreationTokens").cloned().unwrap_or_else(js::undefined),
            "cacheReadTokens": totals.get("cacheReadTokens").cloned().unwrap_or_else(js::undefined),
            "cacheHitRate": js::number(cache_hit_rate),
            "totalSessions": turn_totals.get("totalSessions").cloned().unwrap_or_else(js::undefined),
            "totalTurns": turn_totals.get("totalTurns").cloned().unwrap_or_else(js::undefined),
            "toolCallCount": tool_totals.get("toolCallCount").cloned().unwrap_or_else(js::undefined),
            "toolErrorRate": js::number(tool_error_rate),
            "modelErrorRate": js::number(model_error_rate),
            "avgTimeToFirstTokenMs": totals.get("avgTimeToFirstTokenMs").cloned().unwrap_or(Value::Null),
            "avgTurnDurationMs": turn_totals.get("avgTurnDurationMs").cloned().unwrap_or(Value::Null),
            "activeDays": active_days,
            "currentStreakDays": current_streak,
            "longestSessionMs": turn_totals.get("longestSessionMs").cloned().unwrap_or_else(js::undefined),
            "longestStreakDays": longest_streak,
            "peakDayTokens": js::number(max_tokens),
            "favoriteModel": favorite_model,
        },
        "heatmap": heatmap,
        "dailyModelUsage": daily_model_usage,
        "models": models,
        "tools": tools,
    }))
}

/// Port of `buildAppUsageModelPieChartViewModel` (`appUsageModelPieChartViewModel.ts:23`).
pub fn build_app_usage_model_pie_chart_view_model(
    models: Vec<Value>,
    unknown_label: String,
    other_label: String,
) -> Result<Value, String> {
    let mut positive: Vec<(&Value, f64)> = Vec::new();
    for m in &models {
        let _ = req_obj(m, "model")?;
        let t = prop_f64(m, "totalTokens");
        if t > 0.0 {
            positive.push((m, t));
        }
    }
    let total_tokens: f64 = positive.iter().fold(0.0f64, |s, (_, t)| s + *t);
    let merge_other = positive.len() > MAX_PIE_SLICES;
    let limit = if merge_other {
        MAX_PIE_SLICES - 1
    } else {
        MAX_PIE_SLICES
    };
    let mut chart_data: Vec<Value> = Vec::new();
    for (idx, (m, t)) in positive.iter().take(limit).enumerate() {
        let label = resolve_label(m.get("modelId"), &unknown_label)?;
        let share = if total_tokens > 0.0 {
            *t / total_tokens
        } else {
            0.0
        };
        chart_data.push(json!({
            "key": format!("model{idx}"),
            "label": label,
            "color": chart_color_inner(idx as f64),
            "totalTokens": js::number(*t),
            "share": js::number(share),
        }));
    }
    if merge_other {
        let other_total: f64 = positive.iter().skip(limit).fold(0.0f64, |s, (_, t)| s + *t);
        if other_total > 0.0 {
            let share = if total_tokens > 0.0 {
                other_total / total_tokens
            } else {
                0.0
            };
            chart_data.push(json!({
                "key": format!("model{limit}"),
                "label": other_label,
                "color": chart_color_inner(limit as f64),
                "totalTokens": js::number(other_total),
                "share": js::number(share),
            }));
        }
    }
    let mut chart_config = Map::new();
    for slice in &chart_data {
        if let Some(key) = slice.get("key").and_then(Value::as_str) {
            chart_config.insert(
                key.to_string(),
                json!({
                    "label": slice.get("label").cloned().unwrap_or(Value::Null),
                    "color": slice.get("color").cloned().unwrap_or(Value::Null),
                }),
            );
        }
    }
    Ok(json!({
        "chartConfig": Value::Object(chart_config),
        "chartData": chart_data,
        "totalModelTokens": js::number(total_tokens),
    }))
}

/// Port of `filterDailyModelTooltipPayload` (`AppUsageDailyModelTrendChart.tsx:42`).
pub fn filter_daily_model_tooltip_payload(payload: Value) -> Result<Vec<Value>, String> {
    if is_nullish(&payload) {
        return Ok(Vec::new());
    }
    let Some(arr) = payload.as_array() else {
        return Err("TypeError: payload.filter is not a function".into());
    };
    let mut out = Vec::new();
    for item in arr {
        let _ = req_obj(item, "item")?;
        let val = js_to_number(item.get("value"));
        if val.is_finite() && val > 0.0 {
            out.push(item.clone());
        }
    }
    Ok(out)
}

/// Port of `buildAppUsageDailyModelChartViewModel` pure rollup (`AppUsageDailyModelTrendChart.tsx:117`).
pub fn build_app_usage_daily_model_trend_rollup(
    models: Vec<Value>,
    daily_model_usage: Vec<Value>,
    unknown_label: String,
) -> Result<Value, String> {
    let top_models: Vec<Value> = models.into_iter().take(MAX_PIE_SLICES).collect();
    let mut model_keys: Vec<Value> = Vec::with_capacity(top_models.len());
    let mut key_by_id: HashMap<String, String> = HashMap::new();
    let mut chart_config = Map::new();
    let mut key_names: Vec<String> = Vec::with_capacity(top_models.len());

    for (idx, m) in top_models.iter().enumerate() {
        let _ = req_obj(m, "model")?;
        let key = format!("model{idx}");
        let color = chart_color_inner(idx as f64);
        let label = resolve_label(m.get("modelId"), &unknown_label)?;
        let mid_val = m.get("modelId").cloned().unwrap_or_else(js::undefined);
        let lookup = m
            .get("modelId")
            .filter(|v| !is_nullish(v))
            .and_then(Value::as_str)
            .unwrap_or(UNKNOWN_MODEL_KEY)
            .to_string();
        key_by_id.insert(lookup, key.clone());
        chart_config.insert(key.clone(), json!({ "label": label, "color": color }));
        model_keys.push(json!({
            "modelId": mid_val,
            "key": key,
            "color": color,
            "label": label,
        }));
        key_names.push(key);
    }

    let mut row_order: Vec<String> = Vec::new();
    let mut rows: HashMap<String, Map<String, Value>> = HashMap::new();
    for day in &daily_model_usage {
        let _ = req_obj(day, "day")?;
        let date = day
            .get("date")
            .and_then(Value::as_str)
            .ok_or_else(|| "TypeError: day.date must be a string".to_string())?
            .to_string();
        if !rows.contains_key(&date) {
            row_order.push(date.clone());
            let mut row = Map::new();
            row.insert("date".into(), Value::String(date.clone()));
            row.insert("total".into(), json!(0));
            for k in &key_names {
                row.insert(k.clone(), json!(0));
            }
            rows.insert(date.clone(), row);
        }
        let day_models = day
            .get("models")
            .and_then(Value::as_array)
            .ok_or_else(|| "TypeError: day.models is not iterable".to_string())?;
        if let Some(row) = rows.get_mut(&date) {
            for dm in day_models {
                let _ = req_obj(dm, "dayModel")?;
                let lookup = dm
                    .get("modelId")
                    .filter(|v| !is_nullish(v))
                    .and_then(Value::as_str)
                    .unwrap_or(UNKNOWN_MODEL_KEY);
                let toks = prop_f64(dm, "totalTokens");
                if let Some(k) = key_by_id.get(lookup) {
                    let prev = js_to_number(row.get(k));
                    row.insert(k.clone(), js::number(prev + toks));
                }
                let prev_total = js_to_number(row.get("total"));
                row.insert("total".into(), js::number(prev_total + toks));
            }
        }
    }

    let mut entries: Vec<(String, Map<String, Value>)> = row_order
        .into_iter()
        .filter_map(|d| rows.remove(&d).map(|r| (d, r)))
        .collect();
    js::sort(&mut entries, |l, r| {
        match utf16::units(&l.0).cmp(&utf16::units(&r.0)) {
            std::cmp::Ordering::Less => -1.0,
            std::cmp::Ordering::Greater => 1.0,
            std::cmp::Ordering::Equal => 0.0,
        }
    });

    let mut max_tokens = 0.0f64;
    let mut chart_data = Vec::with_capacity(entries.len());
    for (_, row) in entries {
        for k in &key_names {
            max_tokens = js_math_max(max_tokens, js_to_number(row.get(k)));
        }
        chart_data.push(Value::Object(row));
    }

    Ok(json!({
        "topModels": top_models,
        "modelKeys": model_keys,
        "chartConfig": Value::Object(chart_config),
        "chartData": chart_data,
        "maxTokens": js::number(max_tokens),
    }))
}

fn opt_array_or_empty(obj: &Value, key: &str) -> Value {
    obj.get(key)
        .filter(|v| !is_nullish(v))
        .cloned()
        .unwrap_or_else(|| Value::Array(Vec::new()))
}

/// Port of `buildCodingPlanUsageDetailLineChartSeries` (`codingPlanUsageChartSeries.ts:36`).
pub fn build_coding_plan_usage_detail_line_chart_series(
    metric: String,
    subject: String,
    model_data_list: Value,
    tool_data_list: Value,
) -> Result<Value, String> {
    let is_credits = metric == "credits";
    if subject == "model" {
        let Some(arr) = model_data_list.as_array() else {
            return Err("TypeError: modelDataList.map is not a function".into());
        };
        let mut out = Vec::with_capacity(arr.len());
        for item in arr {
            let _ = req_obj(item, "modelItem")?;
            let values = if is_credits {
                opt_array_or_empty(item, "creditsUsage")
            } else {
                item.get("tokensUsage")
                    .cloned()
                    .unwrap_or_else(js::undefined)
            };
            let cached = opt_array_or_empty(
                item,
                if is_credits {
                    "cachedInputCreditsUsage"
                } else {
                    "cachedInputTokensUsage"
                },
            );
            let uncached = opt_array_or_empty(
                item,
                if is_credits {
                    "uncachedInputCreditsUsage"
                } else {
                    "uncachedInputTokensUsage"
                },
            );
            let output = opt_array_or_empty(
                item,
                if is_credits {
                    "outputCreditsUsage"
                } else {
                    "outputTokensUsage"
                },
            );
            out.push(json!({
                "name": item.get("modelName").cloned().unwrap_or_else(js::undefined),
                "values": values,
                "breakdown": {
                    "cachedInput": cached,
                    "uncachedInput": uncached,
                    "output": output,
                },
            }));
        }
        return Ok(Value::Array(out));
    }
    let Some(arr) = tool_data_list.as_array() else {
        return Err("TypeError: toolDataList.map is not a function".into());
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let _ = req_obj(item, "toolItem")?;
        let values = if is_credits {
            opt_array_or_empty(item, "creditsUsage")
        } else {
            item.get("usageCount")
                .cloned()
                .unwrap_or_else(js::undefined)
        };
        out.push(json!({
            "name": item.get("toolName").cloned().unwrap_or_else(js::undefined),
            "values": values,
        }));
    }
    Ok(Value::Array(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn builds_kpi_summary_streaks_heatmap_and_pie_rollup() {
        let day = 86_400_000i64;
        let until = 7 * day;
        let Ok(snap) = build_app_usage_snapshot(
            json!({
                "totals": {
                    "totalTokens": 1000,
                    "inputTokens": 800,
                    "outputTokens": 200,
                    "reasoningTokens": 0,
                    "cacheCreationTokens": 100,
                    "cacheReadTokens": 600,
                    "modelRequestCount": 10,
                    "modelErrorCount": 2,
                    "avgTimeToFirstTokenMs": 120
                },
                "turnTotals": {
                    "totalSessions": 3,
                    "totalTurns": 12,
                    "avgTurnDurationMs": 1500,
                    "longestSessionMs": 3500
                },
                "toolTotals": { "toolCallCount": 20, "toolErrorCount": 5 },
                "models": [
                    { "modelId": "a", "totalTokens": 800, "inputTokens": 640, "outputTokens": 160, "requestCount": 8 },
                    { "modelId": "b", "totalTokens": 200, "inputTokens": 160, "outputTokens": 40, "requestCount": 2 }
                ],
                "tools": [
                    { "toolName": "Read", "callCount": 12, "errorCount": 2, "avgDurationMs": 50 }
                ],
                "days": [
                    { "dayIndex": 6, "totalTokens": 400, "turnCount": 5, "toolCallCount": 8 },
                    { "dayIndex": 7, "totalTokens": 600, "turnCount": 7, "toolCallCount": 12 }
                ],
                "dayModels": [
                    { "dayIndex": 7, "modelId": "a", "totalTokens": 500 },
                    { "dayIndex": 7, "modelId": "b", "totalTokens": 100 }
                ]
            }),
            json!({
                "range": "7d",
                "timeZone": "UTC",
                "tzOffsetMs": 0,
                "generatedAt": until,
                "since": 0,
                "until": until
            }),
        ) else {
            panic!("build_app_usage_snapshot failed");
        };
        assert_eq!(snap["summary"]["cacheHitRate"], 0.75);
        assert_eq!(snap["summary"]["activeDays"], 2);
        assert_eq!(snap["summary"]["currentStreakDays"], 2);
        assert_eq!(snap["summary"]["longestStreakDays"], 2);
        assert_eq!(snap["summary"]["peakDayTokens"], 600);
        assert_eq!(snap["summary"]["favoriteModel"]["modelId"], "a");

        let Ok(pie) = build_app_usage_model_pie_chart_view_model(
            vec![
                json!({"modelId": "m1", "totalTokens": 700}),
                json!({"modelId": "m2", "totalTokens": 600}),
                json!({"modelId": "m3", "totalTokens": 500}),
                json!({"modelId": "m4", "totalTokens": 400}),
                json!({"modelId": "m5", "totalTokens": 300}),
                json!({"modelId": "m6", "totalTokens": 200}),
                json!({"modelId": "m7", "totalTokens": 100}),
            ],
            "Unknown".into(),
            "Other".into(),
        ) else {
            panic!("pie view model failed");
        };
        assert_eq!(pie["totalModelTokens"], 2800);
        assert_eq!(pie["chartData"].as_array().map(Vec::len), Some(6));
        assert_eq!(pie["chartData"][5]["label"], "Other");
        assert_eq!(pie["chartData"][5]["totalTokens"], 300);
    }
}