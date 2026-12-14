//! Pure-Rust port of DeepSeek Harness `session-stats` (`projection.ts`) and
//! `client-ui-stats` (`stats-aggregate.ts`, `stats-format.ts`, `stats-usage.ts`,
//! `stats-totals.ts`, and `toolSpanUnion`/`isCodeMode`/`assistantStreamFirstTokenTime`).

#![forbid(unsafe_code)]

use std::cmp::Ordering;

use crate::js;
use serde_json::{Map, Value, json};

/// Placeholder for a value the event stream did not record.
pub const DASH: &str = "—";
/// Calls listed per step.
pub const CALL_LIMIT: usize = 12;

const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;
const MAX_DATE_MS: f64 = 8_640_000_000_000_000.0;
const NON_PLAIN_MARKERS: [&str; 9] = [
    "$undefined",
    "$utf16",
    "$num",
    "$bigint",
    "$date",
    "$bytes",
    "$buffer",
    "$map",
    "$set",
];

fn is_nullish(v: &Value) -> bool {
    v.is_null() || js::is_undefined(v)
}

fn is_finite_num(v: &Value) -> bool {
    js::as_number(v).is_some_and(f64::is_finite)
}

fn as_plain_object(v: &Value) -> Option<&Map<String, Value>> {
    let map = v.as_object()?;
    if map.len() == 1 {
        if let Some(inner) = map.get("$object").and_then(Value::as_object) {
            return Some(inner);
        }
        if map
            .keys()
            .next()
            .is_some_and(|k| NON_PLAIN_MARKERS.contains(&k.as_str()))
        {
            return None;
        }
    }
    Some(map)
}

fn read_prop<'a>(v: &'a Value, prop: &str) -> Result<Option<&'a Value>, String> {
    if is_nullish(v) {
        return Err(format!(
            "TypeError: Cannot read properties of nullish (reading '{prop}')"
        ));
    }
    if let Value::Array(arr) = v {
        return Ok(prop.parse::<usize>().ok().and_then(|i| arr.get(i)));
    }
    Ok(as_plain_object(v).and_then(|o| o.get(prop)))
}

fn prop_value(v: &Value, prop: &str) -> Result<Value, String> {
    if let Value::Array(arr) = v
        && prop == "length"
    {
        return Ok(js::number(arr.len() as f64));
    }
    if let Some(u) = js::string_units(v)
        && prop == "length"
    {
        return Ok(js::number(u.len() as f64));
    }
    Ok(read_prop(v, prop)?.cloned().unwrap_or_else(js::undefined))
}

fn js_to_f64(v: Option<&Value>) -> f64 {
    let Some(v) = v else { return f64::NAN };
    if let Some(n) = js::as_number(v) {
        return n;
    }
    match v {
        Value::Null => 0.0,
        Value::Bool(b) => f64::from(*b),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                0.0
            } else {
                t.parse::<f64>().unwrap_or(f64::NAN)
            }
        }
        Value::Array(a) if a.is_empty() => 0.0,
        Value::Array(a) if a.len() == 1 => {
            if is_nullish(&a[0]) {
                0.0
            } else {
                js_to_f64(Some(&a[0]))
            }
        }
        _ => f64::NAN,
    }
}

fn js_to_str(v: &Value) -> String {
    if js::is_undefined(v) {
        return "undefined".into();
    }
    if let Some(n) = js::as_number(v) {
        return js::number_to_string(n);
    }
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => if *b { "true" } else { "false" }.into(),
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .map(|x| {
                if is_nullish(x) {
                    String::new()
                } else {
                    js_to_str(x)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        _ => js::string_units(v)
            .map(|u| String::from_utf16_lossy(&u))
            .unwrap_or_else(|| "[object Object]".into()),
    }
}

fn js_truthy(v: &Value) -> bool {
    !is_nullish(v)
        && v.as_bool().unwrap_or(true)
        && js::as_number(v).is_none_or(|n| n != 0.0 && !n.is_nan())
        && js::string_units(v).is_none_or(|u| !u.is_empty())
}

fn js_strict_eq(a: &Value, b: &Value) -> bool {
    if js::is_undefined(a) && js::is_undefined(b) {
        return true;
    }
    if let (Some(na), Some(nb)) = (js::as_number(a), js::as_number(b)) {
        return na == nb;
    }
    if let (Some(ua), Some(ub)) = (js::string_units(a), js::string_units(b)) {
        return ua == ub;
    }
    a == b
}

fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b || (a == 0.0 && b == 0.0 && a.is_sign_positive()) {
        a
    } else {
        b
    }
}

fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b || (a == 0.0 && b == 0.0 && a.is_sign_negative()) {
        a
    } else {
        b
    }
}

fn js_add(a: &Value, b: &Value) -> Value {
    if js::string_units(a).is_some() || js::string_units(b).is_some() {
        Value::String(format!("{}{}", js_to_str(a), js_to_str(b)))
    } else {
        js::number(js_to_f64(Some(a)) + js_to_f64(Some(b)))
    }
}

fn js_to_fixed(x: f64, digits: usize) -> String {
    if !x.is_finite() || x.abs() >= 1e21 {
        return js::number_to_string(x);
    }
    let bits = x.abs().to_bits();
    let (exp, frac) = (((bits >> 52) & 0x7ff) as i32, bits & ((1u64 << 52) - 1));
    let r: u128 = if exp == 0 && frac == 0 {
        0
    } else {
        let (m, e) = if exp == 0 {
            (frac as u128, -1074)
        } else {
            (((1u64 << 52) | frac) as u128, exp - 1075)
        };
        let pow5 = 5u128.pow(digits as u32);
        let sh = e + digits as i32;
        if sh >= 0 {
            (m * pow5) << (sh as u32)
        } else if -sh >= 128 {
            0
        } else {
            let (n, s) = (m * pow5, (-sh) as u32);
            (n >> s) + ((n >> (s - 1)) & 1)
        }
    };
    let s = r.to_string();
    let sign = if x < 0.0 { "-" } else { "" };
    if digits == 0 {
        format!("{sign}{s}")
    } else if s.len() <= digits {
        format!("{sign}0.{}{s}", "0".repeat(digits - s.len()))
    } else {
        let k = s.len() - digits;
        format!("{sign}{}.{}", &s[..k], &s[k..])
    }
}

fn iter_js_items(v: &Value, label: &str) -> Result<Vec<Value>, String> {
    if let Value::Array(arr) = v {
        return Ok(arr.clone());
    }
    if let Some(u) = js::string_units(v) {
        let (mut out, mut i) = (Vec::new(), 0);
        while i < u.len() {
            let pair = (0xD800..=0xDBFF).contains(&u[i])
                && u.get(i + 1).is_some_and(|c| (0xDC00..=0xDFFF).contains(c));
            let step = if pair { 2 } else { 1 };
            out.push(js::utf16_string(&u[i..i + step]));
            i += step;
        }
        return Ok(out);
    }
    Err(format!("TypeError: {label} is not iterable"))
}

fn v8_sort<T>(items: &mut [T], mut compare: impl FnMut(&T, &T) -> f64) {
    let n = items.len();
    if n < 2 {
        return;
    }
    if n >= 64 {
        items.sort_by(|a, b| compare(a, b).partial_cmp(&0.0).unwrap_or(Ordering::Equal));
        return;
    }
    let run = if n < 8 {
        1
    } else {
        let (mut r, desc) = (2, compare(&items[1], &items[0]) < 0.0);
        while r < n && desc == (compare(&items[r], &items[r - 1]) < 0.0) {
            r += 1;
        }
        if desc {
            items[..r].reverse();
        }
        r
    };
    for start in run..n {
        let (mut lo, mut hi) = (0, start);
        while lo < hi {
            let mid = lo + ((hi - lo) >> 1);
            if compare(&items[start], &items[mid]) < 0.0 {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        items[lo..=start].rotate_right(1);
    }
}

fn is_nonneg_num(v: &Value) -> bool {
    js::as_number(v).is_some_and(|n| n.is_finite() && n >= 0.0)
}

fn is_nonneg_int(v: &Value) -> bool {
    js::as_number(v)
        .is_some_and(|n| n.is_finite() && n >= 0.0 && n.fract() == 0.0 && n <= MAX_SAFE_INTEGER)
}

// ---- assistant-stream first token helpers ----

/// Port of `isTokenDelta` (`assistant-stream.ts:249`).
pub fn is_token_delta(chunk: Value) -> Result<bool, String> {
    match prop_value(&chunk, "type")?.as_str() {
        Some("text-delta" | "reasoning-delta") => {
            Ok(prop_value(&chunk, "text")?.as_str() != Some(""))
        }
        Some("tool-call-delta") => Ok(prop_value(&chunk, "argumentsDelta")?.as_str() != Some("")
            || !js::is_undefined(&prop_value(&chunk, "name")?)),
        _ => Ok(false),
    }
}

/// Port of `runFirstTokenTime` (`assistant-stream.ts:311`).
pub fn run_first_token_time(run: Value) -> Result<Value, String> {
    let rtype = prop_value(&run, "type")?;
    let is_tc = rtype.as_str() == Some("tool-call-chunks");
    if is_tc && !js::is_undefined(&prop_value(&run, "name")?) {
        return prop_value(&run, "time0");
    }
    let frags = prop_value(&run, if is_tc { "args" } else { "texts" })?;
    let len_val = prop_value(&frags, "length")?;
    let len = js_to_f64(Some(&len_val));
    let mut time = prop_value(&run, "time0")?;
    let mut index = 0usize;
    while (index as f64) < len {
        if index > 0 {
            let dt = prop_value(&run, "dt")?;
            let gap = prop_value(&dt, &(index - 1).to_string())?;
            time = js_add(&time, &gap);
        }
        let frag = prop_value(&frags, &index.to_string())?;
        if frag.as_str() != Some("") {
            return Ok(time);
        }
        index += 1;
    }
    Ok(js::undefined())
}

/// Port of `assistantStreamFirstTokenTime` (`assistant-stream.ts:332`).
pub fn assistant_stream_first_token_time(stream: Value) -> Result<Value, String> {
    for record in iter_js_items(&stream, "stream")? {
        let time = if prop_value(&record, "type")?.as_str() == Some("chunk") {
            if is_token_delta(prop_value(&record, "chunk")?)? {
                prop_value(&record, "time")?
            } else {
                js::undefined()
            }
        } else {
            run_first_token_time(record)?
        };
        if !js::is_undefined(&time) {
            return Ok(time);
        }
    }
    Ok(js::undefined())
}

// ---- session-stats projection ----

fn valid_view_fields(obj: &Map<String, Value>) -> bool {
    const INTS: [&str; 3] = ["turns", "steps", "ttftSteps"];
    const NUMS: [&str; 5] = ["llmMs", "toolMs", "ttftMs", "decodeMs", "decodeTokens"];
    INTS.iter().all(|k| obj.get(*k).is_some_and(is_nonneg_int))
        && NUMS.iter().all(|k| obj.get(*k).is_some_and(is_nonneg_num))
}

/// Port of `sessionStatsSchema.safeParse(value).success` (`projection.ts:66`).
pub fn validate_session_stats_view(value: Value) -> Result<bool, String> {
    Ok(as_plain_object(&value).is_some_and(|o| o.len() == 8 && valid_view_fields(o)))
}

/// Port of `sessionStatsStateSchema.safeParse(value).success` (`projection.ts:83`).
pub fn validate_session_stats_state(value: Value) -> Result<bool, String> {
    let Some(obj) = as_plain_object(&value) else {
        return Ok(false);
    };
    if obj.len() != 11 || !valid_view_fields(obj) {
        return Ok(false);
    }
    let ok_last = obj
        .get("lastTurn")
        .is_some_and(|v| v.is_null() || is_nonneg_int(v));
    let ok_open = obj.get("openStep").is_some_and(|v| {
        v.is_null()
            || as_plain_object(v).is_some_and(|os| {
                os.get("turn").is_some_and(is_nonneg_int)
                    && os.get("step").is_some_and(is_nonneg_int)
                    && os.get("startTime").is_some_and(is_nonneg_num)
                    && os
                        .get("firstTokenTime")
                        .is_some_and(|f| f.is_null() || is_nonneg_num(f))
            })
    });
    let ok_pending = obj
        .get("pendingCalls")
        .and_then(as_plain_object)
        .is_some_and(|m| m.values().all(is_nonneg_num));
    Ok(ok_last && ok_open && ok_pending)
}

/// Port of `sessionStatsProjectionDefinition.init` (`projection.ts:111`).
pub fn session_stats_init() -> Result<Value, String> {
    Ok(json!({
        "turns": 0,
        "steps": 0,
        "llmMs": 0,
        "toolMs": 0,
        "ttftMs": 0,
        "ttftSteps": 0,
        "decodeMs": 0,
        "decodeTokens": 0,
        "lastTurn": null,
        "openStep": null,
        "pendingCalls": {},
    }))
}

fn usage_output_tokens(usage: &Value) -> Option<f64> {
    let obj = as_plain_object(usage)?;
    obj.get("outputTokens")
        .and_then(js::as_number)
        .filter(|&n| n.is_finite() && n >= 0.0)
}

/// Port of `sessionStatsProjectionDefinition.apply` (`projection.ts:124`).
pub fn session_stats_apply(state: Value, event: Value) -> Result<Value, String> {
    let etype = prop_value(&event, "type")?;
    match etype.as_str() {
        Some("step/start") => {
            let data = prop_value(&event, "data")?;
            let mut out = as_plain_object(&state).cloned().unwrap_or_default();
            out.insert(
                "openStep".into(),
                json!({
                    "turn": prop_value(&data, "turn")?,
                    "step": prop_value(&data, "step")?,
                    "startTime": prop_value(&event, "time")?,
                    "firstTokenTime": null,
                }),
            );
            Ok(Value::Object(out))
        }
        Some("assistant/attempt") => {
            let open = prop_value(&state, "openStep")?;
            if open.is_null() {
                return Ok(state);
            }
            let data = prop_value(&event, "data")?;
            if !js_strict_eq(&prop_value(&open, "turn")?, &prop_value(&data, "turn")?)
                || !js_strict_eq(&prop_value(&open, "step")?, &prop_value(&data, "step")?)
            {
                return Ok(state);
            }
            let first = assistant_stream_first_token_time(prop_value(&data, "stream")?)?;
            let first = if is_nullish(&first) {
                Value::Null
            } else {
                first
            };
            if !prop_value(&open, "firstTokenTime")?.is_null() || first.is_null() {
                return Ok(state);
            }
            let mut next_open = as_plain_object(&open).cloned().unwrap_or_default();
            next_open.insert("firstTokenTime".into(), first);
            let mut out = as_plain_object(&state).cloned().unwrap_or_default();
            out.insert("openStep".into(), Value::Object(next_open));
            Ok(Value::Object(out))
        }
        Some("assistant/message") => {
            let open = prop_value(&state, "openStep")?;
            if open.is_null() {
                return Ok(state);
            }
            let data = prop_value(&event, "data")?;
            if !js_strict_eq(&prop_value(&open, "turn")?, &prop_value(&data, "turn")?)
                || !js_strict_eq(&prop_value(&open, "step")?, &prop_value(&data, "step")?)
            {
                return Ok(state);
            }
            let open_ft = prop_value(&open, "firstTokenTime")?;
            let first_token = if !is_nullish(&open_ft) {
                open_ft
            } else {
                let f = assistant_stream_first_token_time(prop_value(&data, "stream")?)?;
                if is_nullish(&f) { Value::Null } else { f }
            };
            let ev_time = js_to_f64(Some(&prop_value(&event, "time")?));
            let start_time = js_to_f64(Some(&prop_value(&open, "startTime")?));
            let mut out = as_plain_object(&state).cloned().unwrap_or_default();
            let llm_ms = js_to_f64(out.get("llmMs")) + js_max(0.0, ev_time - start_time);
            out.insert("llmMs".into(), js::number(llm_ms));
            out.insert("openStep".into(), Value::Null);
            if !first_token.is_null() {
                let ft = js_to_f64(Some(&first_token));
                let ttft_ms = js_to_f64(out.get("ttftMs")) + js_max(0.0, ft - start_time);
                let ttft_steps = js_to_f64(out.get("ttftSteps")) + 1.0;
                out.insert("ttftMs".into(), js::number(ttft_ms));
                out.insert("ttftSteps".into(), js::number(ttft_steps));
                if let Some(out_toks) = usage_output_tokens(&prop_value(&data, "usage")?) {
                    let dec_ms = js_to_f64(out.get("decodeMs")) + js_max(0.0, ev_time - ft);
                    let dec_toks = js_to_f64(out.get("decodeTokens")) + out_toks;
                    out.insert("decodeMs".into(), js::number(dec_ms));
                    out.insert("decodeTokens".into(), js::number(dec_toks));
                }
            }
            Ok(Value::Object(out))
        }
        Some("tool/call") => {
            let data = prop_value(&event, "data")?;
            let call_id = js_to_str(&prop_value(&data, "callId")?);
            let mut pending = as_plain_object(&prop_value(&state, "pendingCalls")?)
                .cloned()
                .unwrap_or_default();
            pending.insert(call_id, prop_value(&event, "time")?);
            let mut out = as_plain_object(&state).cloned().unwrap_or_default();
            out.insert("pendingCalls".into(), Value::Object(pending));
            Ok(Value::Object(out))
        }
        Some("tool/result") => {
            let data = prop_value(&event, "data")?;
            let msg = prop_value(&data, "message")?;
            let src = prop_value(&msg, "source")?;
            let call_id = js_to_str(&prop_value(&src, "callId")?);
            let pending_val = prop_value(&state, "pendingCalls")?;
            if is_nullish(&pending_val) {
                return Err("TypeError: Cannot convert undefined or null to object".into());
            }
            let Some(pending_map) = as_plain_object(&pending_val) else {
                return Ok(state);
            };
            let Some(dispatched) = pending_map.get(&call_id).filter(|v| !js::is_undefined(v))
            else {
                return Ok(state);
            };
            let ev_time = js_to_f64(Some(&prop_value(&event, "time")?));
            let delta = js_max(0.0, ev_time - js_to_f64(Some(dispatched)));
            let mut next_pending = Map::new();
            for (k, v) in pending_map {
                if k != &call_id {
                    next_pending.insert(k.clone(), v.clone());
                }
            }
            let mut out = as_plain_object(&state).cloned().unwrap_or_default();
            let tool_ms = js_to_f64(out.get("toolMs")) + delta;
            out.insert("toolMs".into(), js::number(tool_ms));
            out.insert("pendingCalls".into(), Value::Object(next_pending));
            Ok(Value::Object(out))
        }
        Some("step/end") => {
            let data = prop_value(&event, "data")?;
            let turn = prop_value(&data, "turn")?;
            let last_turn = prop_value(&state, "lastTurn")?;
            let cur_turns = prop_value(&state, "turns")?;
            let next_turns = if js_strict_eq(&last_turn, &turn) {
                cur_turns
            } else {
                js_add(&cur_turns, &json!(1))
            };
            let next_steps = js_add(&prop_value(&state, "steps")?, &json!(1));
            let mut out = as_plain_object(&state).cloned().unwrap_or_default();
            out.insert("turns".into(), next_turns);
            out.insert("steps".into(), next_steps);
            out.insert("lastTurn".into(), turn);
            out.insert("openStep".into(), Value::Null);
            Ok(Value::Object(out))
        }
        Some("turn/end") => {
            let pending_val = prop_value(&state, "pendingCalls")?;
            if is_nullish(&pending_val) {
                return Err("TypeError: Cannot convert undefined or null to object".into());
            }
            if as_plain_object(&pending_val).is_none_or(Map::is_empty) {
                return Ok(state);
            }
            let mut out = as_plain_object(&state).cloned().unwrap_or_default();
            out.insert("pendingCalls".into(), Value::Object(Map::new()));
            Ok(Value::Object(out))
        }
        _ => Ok(state),
    }
}

/// Port of `sessionStatsProjectionDefinition.wire.view` (`projection.ts:195`).
pub fn session_stats_view(state: Value) -> Result<Value, String> {
    let mut out = Map::new();
    for k in [
        "turns",
        "steps",
        "llmMs",
        "toolMs",
        "ttftMs",
        "ttftSteps",
        "decodeMs",
        "decodeTokens",
    ] {
        out.insert(k.into(), prop_value(&state, k)?);
    }
    Ok(Value::Object(out))
}

/// Convenience fold over Session events (`projection.ts`).
pub fn session_stats_fold(events: Value) -> Result<Value, String> {
    let mut state = session_stats_init()?;
    for ev in iter_js_items(&events, "events")? {
        state = session_stats_apply(state, ev)?;
    }
    session_stats_view(state)
}

// ---- stats-usage.ts ----

/// Port of `isNumber` (`stats-usage.ts:10`).
pub fn is_number(value: Value) -> Result<bool, String> {
    Ok(is_finite_num(&value))
}

fn usage_reported(usage: &Value) -> Result<bool, String> {
    if usage.is_null() {
        return Ok(false);
    }
    Ok(!js::is_undefined(&prop_value(usage, "inputTokens")?)
        || !js::is_undefined(&prop_value(usage, "outputTokens")?)
        || !js::is_undefined(&prop_value(usage, "cacheReadTokens")?)
        || !js::is_undefined(&prop_value(usage, "cacheWriteTokens")?))
}

/// Port of `contextTokens` (`stats-usage.ts:26`).
pub fn context_tokens(usage: Value) -> Result<Value, String> {
    if !usage_reported(&usage)? {
        return Ok(Value::Null);
    }
    let mut acc = json!(0);
    for k in ["inputTokens", "cacheReadTokens", "cacheWriteTokens"] {
        let v = prop_value(&usage, k)?;
        let term = if is_nullish(&v) { json!(0) } else { v };
        acc = if k == "inputTokens" {
            term
        } else {
            js_add(&acc, &term)
        };
    }
    Ok(acc)
}

/// Port of `outputTokens` (`stats-usage.ts:36`).
pub fn output_tokens(usage: Value) -> Result<Value, String> {
    if !usage_reported(&usage)? {
        return Ok(Value::Null);
    }
    let v = prop_value(&usage, "outputTokens")?;
    Ok(if is_nullish(&v) { Value::Null } else { v })
}

/// Port of `cacheReadTokens` (`stats-usage.ts:45`).
pub fn cache_read_tokens(usage: Value) -> Result<Value, String> {
    if is_nullish(&usage) {
        return Ok(Value::Null);
    }
    let v = prop_value(&usage, "cacheReadTokens")?;
    Ok(if is_nullish(&v) { Value::Null } else { v })
}

/// Port of `cacheWriteTokens` (`stats-usage.ts:54`).
pub fn cache_write_tokens(usage: Value) -> Result<Value, String> {
    if is_nullish(&usage) {
        return Ok(Value::Null);
    }
    let v = prop_value(&usage, "cacheWriteTokens")?;
    Ok(if is_nullish(&v) { Value::Null } else { v })
}

/// Port of `cacheHitRate` (`stats-usage.ts:63`).
pub fn cache_hit_rate(usage: Value) -> Result<Value, String> {
    let ctx_val = context_tokens(usage.clone())?;
    if ctx_val.is_null() {
        return Ok(Value::Null);
    }
    let ctx = js_to_f64(Some(&ctx_val));
    if ctx <= 0.0 {
        return Ok(Value::Null);
    }
    let read_val = cache_read_tokens(usage)?;
    if read_val.is_null() {
        return Ok(Value::Null);
    }
    Ok(js::number(js_min(1.0, js_to_f64(Some(&read_val)) / ctx)))
}

// ---- stats-fold.ts helpers ----

/// Port of `isCodeMode` (`stats-fold.ts:221`).
pub fn is_code_mode(name: Value) -> Result<bool, String> {
    if name.is_null() {
        return Ok(false);
    }
    let s = js_to_str(&name);
    let Some((_, rest)) = s
        .as_bytes()
        .split_at_checked(3)
        .filter(|(p, _)| p.eq_ignore_ascii_case(b"run"))
    else {
        return Ok(false);
    };
    let rest = rest.strip_prefix(b"_").unwrap_or(rest);
    Ok(rest.eq_ignore_ascii_case(b"code"))
}

/// Port of `toolSpanUnion` (`stats-fold.ts:598`).
pub fn tool_span_union(calls: Value) -> Result<Value, String> {
    let arr = calls
        .as_array()
        .ok_or_else(|| "TypeError: calls.filter is not a function".to_string())?;
    let mut intervals: Vec<(f64, f64)> = Vec::new();
    for call in arr {
        let s = prop_value(call, "startedAt")?;
        if !is_finite_num(&s) {
            continue;
        }
        let e = prop_value(call, "endedAt")?;
        if !is_finite_num(&e) {
            continue;
        }
        intervals.push((js_to_f64(Some(&s)), js_to_f64(Some(&e))));
    }
    if intervals.is_empty() {
        return Ok(Value::Null);
    }
    v8_sort(&mut intervals, |a, b| a.0 - b.0);
    let mut total = 0.0;
    let (mut start, mut end) = intervals[0];
    for &(ns, ne) in &intervals[1..] {
        if ns > end {
            total += end - start;
            start = ns;
            end = ne;
        } else if ne > end {
            end = ne;
        }
    }
    Ok(js::number(total + end - start))
}

// ---- stats-aggregate.ts ----

fn trigger_rank(source: &str) -> u8 {
    match source {
        "user" => 4,
        "team-message" => 3,
        "agent-message" | "subagent-settled" => 2,
        "goal" | "schedule" | "webhook" | "tool-jobs" | "cordis-host-runner" => 1,
        _ => 0,
    }
}

fn tally_calls(calls: &[Value]) -> Result<Vec<Value>, String> {
    let mut counts: Vec<(Value, f64)> = Vec::new();
    for call in calls {
        let name = prop_value(call, "name")?;
        if name.is_null() {
            continue;
        }
        if let Some((_, c)) = counts.iter_mut().find(|(k, _)| js_strict_eq(k, &name)) {
            *c += 1.0;
        } else {
            counts.push((name, 1.0));
        }
    }
    v8_sort(&mut counts, |a, b| b.1 - a.1);
    Ok(counts
        .into_iter()
        .map(|(n, c)| json!({ "name": n, "count": js::number(c) }))
        .collect())
}

fn merge_inner_calls(step: Value, inner: &[Value]) -> Result<Value, String> {
    if inner.is_empty() {
        return Ok(step);
    }
    let mut inner_calls: Vec<Value> = Vec::new();
    for contrib in inner {
        let c = prop_value(contrib, "calls")?;
        inner_calls.extend(iter_js_items(&c, "contribution.calls")?);
    }
    let step_calls = prop_value(&step, "calls")?;
    let step_calls_arr = step_calls
        .as_array()
        .ok_or_else(|| "TypeError: step.calls.filter is not a function".to_string())?;
    let mut calls: Vec<Value> = Vec::new();
    for call in step_calls_arr {
        if !is_code_mode(prop_value(call, "name")?)? {
            calls.push(call.clone());
        }
    }
    calls.extend(inner_calls.iter().cloned());
    if calls.len() >= 2 {
        for c in &calls {
            let _ = read_prop(c, "seq")?;
        }
        v8_sort(&mut calls, |a, b| {
            js_to_f64(read_prop(a, "seq").ok().flatten())
                - js_to_f64(read_prop(b, "seq").ok().flatten())
        });
    }
    calls.truncate(CALL_LIMIT);
    let mut chars = 0.0;
    for call in &calls {
        let c = prop_value(call, "chars")?;
        if !is_nullish(&c) {
            chars += js_to_f64(Some(&c));
        }
    }
    let mut inner_err = 0.0;
    for call in &inner_calls {
        if js_truthy(&prop_value(call, "error")?) {
            inner_err += 1.0;
        }
    }
    let mut out = as_plain_object(&step).cloned().unwrap_or_default();
    let tools = tally_calls(&calls)?;
    let tool_wall = tool_span_union(Value::Array(calls.clone()))?;
    let prev_err = js_to_f64(Some(&prop_value(&step, "toolErrors")?));
    out.insert("calls".into(), Value::Array(calls));
    out.insert("tools".into(), Value::Array(tools));
    out.insert("toolOutput".into(), js::number(chars));
    out.insert("toolWall".into(), tool_wall);
    out.insert("toolErrors".into(), js::number(prev_err + inner_err));
    Ok(Value::Object(out))
}

/// Port of `aggregateTurn` (`stats-aggregate.ts:123`).
pub fn aggregate_turn(turn: f64, steps_val: Value) -> Result<Value, String> {
    let steps = iter_js_items(&steps_val, "steps")?;
    let (mut ttft_sum, mut ttft_unk) = (0.0, 0usize);
    let (mut model_sum, mut model_unk) = (0.0, 0usize);
    let (mut decode_sum, mut decode_unk) = (0.0, 0usize);
    let (mut output_sum, mut output_unk) = (0.0, 0usize);
    let (mut tool_sum, mut tool_pairable, mut tool_pending) = (0.0, 0usize, 0.0);
    let (mut tool_wall_sum, mut tool_wall_meas) = (0.0, false);
    let mut tools: Vec<(Value, f64)> = Vec::new();

    for step in &steps {
        for item in iter_js_items(&prop_value(step, "tools")?, "step.tools")? {
            let name = prop_value(&item, "name")?;
            let count = js_to_f64(Some(&prop_value(&item, "count")?));
            if let Some((_, c)) = tools.iter_mut().find(|(k, _)| js_strict_eq(k, &name)) {
                *c += count;
            } else {
                tools.push((name, 0.0 + count));
            }
        }
        let v = prop_value(step, "ttft")?;
        if is_finite_num(&v) {
            ttft_sum += js_to_f64(Some(&v));
        } else {
            ttft_unk += 1;
        }
        let v = prop_value(step, "model")?;
        if is_finite_num(&v) {
            model_sum += js_to_f64(Some(&v));
        } else {
            model_unk += 1;
        }
        let v = prop_value(step, "decode")?;
        if is_finite_num(&v) {
            decode_sum += js_to_f64(Some(&v));
        } else {
            decode_unk += 1;
        }
        let v = prop_value(step, "output")?;
        if is_finite_num(&v) {
            output_sum += js_to_f64(Some(&v));
        } else {
            output_unk += 1;
        }
        let v = prop_value(step, "tool")?;
        if is_finite_num(&v) {
            tool_sum += js_to_f64(Some(&v));
            tool_pairable += 1;
        }
        let v = prop_value(step, "toolWall")?;
        if is_finite_num(&v) {
            tool_wall_sum += js_to_f64(Some(&v));
            tool_wall_meas = true;
        }
        tool_pending += js_to_f64(Some(&prop_value(step, "toolPending")?));
    }

    let first = steps.first();
    let last = steps.last();
    let wall = match (first, last) {
        (Some(f), Some(l)) => {
            let running = js_truthy(&prop_value(l, "running")?);
            let fs = prop_value(f, "startTime")?;
            let le = prop_value(l, "endTime")?;
            if !running && is_finite_num(&fs) && is_finite_num(&le) {
                js::number(js_max(0.0, js_to_f64(Some(&le)) - js_to_f64(Some(&fs))))
            } else {
                Value::Null
            }
        }
        _ => Value::Null,
    };

    let (mut answer, mut retries, mut tool_errors, mut tool_output, mut last_step_wall) =
        (Value::Null, 0.0, 0.0, 0.0, Value::Null);
    let (mut context, mut c_read, mut c_write, mut c_ctx, mut c_meas) =
        (Value::Null, 0.0, 0.0, 0.0, false);
    for step in &steps {
        let a = prop_value(step, "answer")?;
        if !a.is_null() {
            answer = a;
        }
        retries += js_to_f64(Some(&prop_value(step, "retries")?));
        tool_errors += js_to_f64(Some(&prop_value(step, "toolErrors")?));
        let to = prop_value(step, "toolOutput")?;
        if is_finite_num(&to) {
            tool_output += js_to_f64(Some(&to));
        }
        let sw = prop_value(step, "wall")?;
        if is_finite_num(&sw) {
            last_step_wall = sw;
        }
        let sc = prop_value(step, "context")?;
        if is_finite_num(&sc) {
            context = sc.clone();
        }
        let cr = prop_value(step, "cacheRead")?;
        if is_finite_num(&cr) && is_finite_num(&sc) {
            c_read += js_to_f64(Some(&cr));
            let cw = prop_value(step, "cacheWrite")?;
            c_write += if is_nullish(&cw) {
                0.0
            } else {
                js_to_f64(Some(&cw))
            };
            c_ctx += js_to_f64(Some(&sc));
            c_meas = true;
        }
    }

    let all = steps.len();
    v8_sort(&mut tools, |a, b| b.1 - a.1);
    let tool_counts: Vec<Value> = tools
        .into_iter()
        .map(|(n, c)| json!({ "name": n, "count": js::number(c) }))
        .collect();
    let start_time = match first {
        Some(f) => {
            let s = prop_value(f, "startTime")?;
            if is_finite_num(&s) { s } else { Value::Null }
        }
        None => Value::Null,
    };
    let running = match last {
        Some(l) => js_truthy(&prop_value(l, "running")?),
        None => false,
    };
    let mut interrupted = false;
    let mut aborted = false;
    for s in &steps {
        if js_truthy(&prop_value(s, "interrupted")?) {
            interrupted = true;
        }
        if js_truthy(&prop_value(s, "aborted")?) {
            aborted = true;
        }
    }

    Ok(json!({
        "turn": js::number(turn),
        "steps": steps,
        "startTime": start_time,
        "context": context,
        "ttft": if ttft_unk == all { Value::Null } else { js::number(ttft_sum) },
        "ttftPending": if ttft_unk == all { js::number(0.0) } else { js::number(ttft_unk as f64) },
        "model": if model_unk == all { Value::Null } else { js::number(model_sum) },
        "modelPending": js::number(model_unk as f64),
        "decode": if decode_unk == all { Value::Null } else { js::number(decode_sum) },
        "tps": if decode_sum > 0.0 && output_sum > 0.0 { js::number(output_sum / (decode_sum / 1000.0)) } else { Value::Null },
        "output": if output_unk == all { Value::Null } else { js::number(output_sum) },
        "tool": if tool_pairable == 0 { Value::Null } else { js::number(tool_sum) },
        "toolWall": if tool_wall_meas { js::number(tool_wall_sum) } else { Value::Null },
        "toolPending": if tool_pairable == 0 { js::number(0.0) } else { js::number(tool_pending) },
        "tools": tool_counts,
        "cacheHit": if c_meas && c_ctx > 0.0 { js::number(js_min(1.0, c_read / c_ctx)) } else { Value::Null },
        "cacheRead": if c_meas { js::number(c_read) } else { Value::Null },
        "cacheWrite": if c_meas { js::number(c_write) } else { Value::Null },
        "cacheContext": if c_meas { js::number(c_ctx) } else { Value::Null },
        "retries": js::number(retries),
        "toolErrors": js::number(tool_errors),
        "toolOutput": js::number(tool_output),
        "lastStepWall": last_step_wall,
        "running": running,
        "interrupted": interrupted,
        "aborted": aborted,
        "wall": wall,
        "compactions": [],
        "events": [],
        "prompt": null,
        "promptImages": [],
        "promptSource": null,
        "promptSender": null,
        "answer": answer,
    }))
}

fn is_empty_step(step: &Value) -> Result<bool, String> {
    if !prop_value(step, "context")?.is_null()
        || !prop_value(step, "ttft")?.is_null()
        || !prop_value(step, "model")?.is_null()
        || !prop_value(step, "tool")?.is_null()
        || js::as_number(&prop_value(step, "toolPending")?) != Some(0.0)
    {
        return Ok(false);
    }
    let tools = prop_value(step, "tools")?;
    if js::as_number(&prop_value(&tools, "length")?) != Some(0.0) {
        return Ok(false);
    }
    let wall = prop_value(step, "wall")?;
    Ok(wall.is_null() || js::as_number(&wall) == Some(0.0))
}

struct TurnTrigger {
    text: Value,
    images: Value,
    source: Value,
    sender: Value,
}

fn turn_map_get<V>(m: &[(f64, V)], k: f64) -> Option<&V> {
    m.iter()
        .find(|(x, _)| *x == k || (x.is_nan() && k.is_nan()))
        .map(|(_, v)| v)
}

fn turn_map_set<V>(m: &mut Vec<(f64, V)>, k: f64, v: V) {
    if let Some((_, slot)) = m
        .iter_mut()
        .find(|(x, _)| *x == k || (x.is_nan() && k.is_nan()))
    {
        *slot = v;
    } else {
        m.push((k, v));
    }
}

/// Port of `buildTurns` (`stats-aggregate.ts:236`).
pub fn build_turns(nodes: Value) -> Result<Vec<Value>, String> {
    let mut grouped: Vec<(f64, Vec<Value>)> = Vec::new();
    let mut closed_at: Vec<(f64, f64)> = Vec::new();
    let mut closed_kind: Vec<(f64, Value)> = Vec::new();
    let mut prompts: Vec<(f64, TurnTrigger)> = Vec::new();
    let mut inner: Vec<(String, Vec<Value>)> = Vec::new();
    let mut compactions: Vec<(f64, Vec<Value>)> = Vec::new();
    let mut events: Vec<(f64, Vec<Value>)> = Vec::new();

    for node in iter_js_items(&nodes, "nodes")? {
        let data = prop_value(&node, "data")?;
        match prop_value(&data, "kind")?.as_str() {
            Some("prompt") => {
                let turn = js_to_f64(Some(&prop_value(&data, "turn")?));
                let src = prop_value(&data, "source")?;
                let rank = trigger_rank(src.as_str().unwrap_or(""));
                let raw_p = prop_value(&data, "prompt")?;
                let text = if is_nullish(&raw_p) { json!("") } else { raw_p };
                let replace = match turn_map_get(&prompts, turn) {
                    None => true,
                    Some(prev) => {
                        let pr = trigger_rank(prev.source.as_str().unwrap_or(""));
                        rank > pr
                            || (rank == pr
                                && prev.text.as_str() == Some("")
                                && text.as_str() != Some(""))
                    }
                };
                if replace {
                    turn_map_set(
                        &mut prompts,
                        turn,
                        TurnTrigger {
                            text,
                            images: prop_value(&data, "images")?,
                            source: src,
                            sender: prop_value(&data, "sender")?,
                        },
                    );
                }
            }
            Some("end") => {
                let turn = js_to_f64(Some(&prop_value(&data, "turn")?));
                let et = prop_value(&data, "endTime")?;
                if is_finite_num(&et) {
                    turn_map_set(&mut closed_at, turn, js_to_f64(Some(&et)));
                }
                let ck = prop_value(&data, "closeKind")?;
                if !ck.is_null() {
                    turn_map_set(&mut closed_kind, turn, ck);
                }
            }
            Some("event") => {
                let m = prop_value(&data, "metrics")?;
                let tv = prop_value(&m, "turn")?;
                if !is_finite_num(&tv) {
                    continue;
                }
                let t = js_to_f64(Some(&tv));
                if let Some((_, list)) = events.iter_mut().find(|(k, _)| *k == t) {
                    list.push(m);
                } else {
                    events.push((t, vec![m]));
                }
            }
            Some("compaction") => {
                let m = prop_value(&data, "metrics")?;
                let tv = prop_value(&m, "turn")?;
                if !is_finite_num(&tv) {
                    continue;
                }
                let t = js_to_f64(Some(&tv));
                if let Some((_, list)) = compactions.iter_mut().find(|(k, _)| *k == t) {
                    list.push(m);
                } else {
                    compactions.push((t, vec![m]));
                }
            }
            Some("inner") => {
                let key = format!(
                    "{}:{}",
                    js_to_str(&prop_value(&data, "turn")?),
                    js_to_str(&prop_value(&data, "step")?)
                );
                if let Some((_, list)) = inner.iter_mut().find(|(k, _)| k == &key) {
                    list.push(data);
                } else {
                    inner.push((key, vec![data]));
                }
            }
            _ => {
                let m = prop_value(&data, "metrics")?;
                let tv = prop_value(&m, "turn")?;
                if !is_finite_num(&tv) {
                    continue;
                }
                let t = js_to_f64(Some(&tv));
                if let Some((_, b)) = grouped.iter_mut().find(|(k, _)| *k == t) {
                    b.push(m);
                } else {
                    grouped.push((t, vec![m]));
                }
            }
        }
    }

    let mut order: Vec<f64> = grouped.iter().map(|(k, _)| *k).collect();
    v8_sort(&mut order, |a, b| a - b);

    let mut turns = Vec::new();
    for (index, &turn) in order.iter().enumerate() {
        let Some(bucket) = turn_map_get(&grouped, turn) else {
            continue;
        };
        let mut steps = bucket.clone();
        if steps.len() >= 2 {
            for s in &steps {
                let _ = read_prop(s, "step")?;
            }
            v8_sort(&mut steps, |a, b| {
                js_to_f64(read_prop(a, "step").ok().flatten())
                    - js_to_f64(read_prop(b, "step").ok().flatten())
            });
        }
        let mut has_step_boundary = false;
        for s in &steps {
            if !prop_value(s, "startTime")?.is_null()
                || prop_value(s, "mark")?.as_str() == Some("end")
            {
                has_step_boundary = true;
                break;
            }
        }
        if turn_map_get(&prompts, turn).is_none()
            && turn_map_get(&closed_at, turn).is_none()
            && !has_step_boundary
        {
            continue;
        }
        let prev_len = steps.len().saturating_sub(1);
        for step in steps.iter_mut().take(prev_len) {
            if js_truthy(&prop_value(step, "running")?) {
                let mut m = as_plain_object(step).cloned().unwrap_or_default();
                m.insert("running".into(), Value::Bool(false));
                *step = Value::Object(m);
            }
        }
        let at = turn_map_get(&closed_at, turn).copied();
        if at.is_some()
            && steps.len() > 1
            && steps
                .last()
                .is_some_and(|t| is_empty_step(t).unwrap_or(false))
        {
            steps.pop();
        }
        if let (Some(at_ms), Some(last)) = (at, steps.last_mut())
            && prop_value(last, "endTime")?.is_null()
        {
            let st = prop_value(last, "startTime")?;
            let wall = if is_finite_num(&st) {
                js::number(js_max(0.0, at_ms - js_to_f64(Some(&st))))
            } else {
                Value::Null
            };
            let mut m = as_plain_object(last).cloned().unwrap_or_default();
            m.insert("endTime".into(), js::number(at_ms));
            m.insert("wall".into(), wall);
            m.insert("running".into(), Value::Bool(false));
            m.insert("aborted".into(), Value::Bool(true));
            *last = Value::Object(m);
        }

        let mut merged = Vec::with_capacity(steps.len());
        for step in steps {
            let key = format!(
                "{}:{}",
                js::number_to_string(turn),
                js_to_str(&prop_value(&step, "step")?)
            );
            let contrib = inner
                .iter()
                .find(|(k, _)| k == &key)
                .map_or(&[][..], |(_, v)| v.as_slice());
            merged.push(merge_inner_calls(step, contrib)?);
        }
        let mut agg = as_plain_object(&aggregate_turn(turn, Value::Array(merged))?)
            .cloned()
            .unwrap_or_default();
        let mut comps = turn_map_get(&compactions, turn)
            .cloned()
            .unwrap_or_default();
        if comps.len() >= 2 {
            for c in &comps {
                let _ = read_prop(c, "startTime")?;
            }
            v8_sort(&mut comps, |a, b| {
                js_to_f64(read_prop(a, "startTime").ok().flatten())
                    - js_to_f64(read_prop(b, "startTime").ok().flatten())
            });
        }
        let mut evs = turn_map_get(&events, turn).cloned().unwrap_or_default();
        if evs.len() >= 2 {
            for e in &evs {
                let _ = read_prop(e, "time")?;
            }
            v8_sort(&mut evs, |a, b| {
                js_to_f64(read_prop(a, "time").ok().flatten())
                    - js_to_f64(read_prop(b, "time").ok().flatten())
            });
        }
        let agg_running = agg.get("running").and_then(Value::as_bool).unwrap_or(false);
        let agg_interrupted = agg
            .get("interrupted")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let prompt = turn_map_get(&prompts, turn);
        agg.insert("compactions".into(), Value::Array(comps));
        agg.insert("events".into(), Value::Array(evs));
        agg.insert(
            "running".into(),
            Value::Bool(if index < order.len() - 1 || at.is_some() {
                false
            } else {
                agg_running
            }),
        );
        agg.insert(
            "interrupted".into(),
            Value::Bool(
                if turn_map_get(&closed_kind, turn).and_then(Value::as_str) == Some("interrupted") {
                    true
                } else {
                    agg_interrupted
                },
            ),
        );
        agg.insert(
            "prompt".into(),
            match prompt {
                None => Value::Null,
                Some(p) if p.text.as_str() == Some("") => Value::Null,
                Some(p) => p.text.clone(),
            },
        );
        agg.insert(
            "promptImages".into(),
            prompt.map_or_else(|| json!([]), |p| p.images.clone()),
        );
        agg.insert(
            "promptSource".into(),
            prompt.map_or(Value::Null, |p| p.source.clone()),
        );
        agg.insert(
            "promptSender".into(),
            prompt.map_or(Value::Null, |p| p.sender.clone()),
        );
        turns.push(Value::Object(agg));
    }
    Ok(turns)
}

/// Port of `turnContext` (`stats-aggregate.ts:383`).
pub fn turn_context(turn: Value, mode: String) -> Result<Value, String> {
    if mode == "latest" {
        return prop_value(&turn, "context");
    }
    let (mut sum, mut measured) = (0.0, false);
    for step in iter_js_items(&prop_value(&turn, "steps")?, "turn.steps")? {
        let c = prop_value(&step, "context")?;
        if is_finite_num(&c) {
            sum += js_to_f64(Some(&c));
            measured = true;
        }
    }
    Ok(if measured {
        js::number(sum)
    } else {
        Value::Null
    })
}

/// Port of `aggregateTotals` (`stats-aggregate.ts:400`).
pub fn aggregate_totals(turns_val: Value) -> Result<Value, String> {
    let turns = iter_js_items(&turns_val, "turns")?;
    let (mut step_count, mut output_sum, mut output_meas) = (0.0, 0.0, false);
    let (mut read, mut write, mut ctx_sum, mut cache_meas) = (0.0, 0.0, 0.0, false);
    let (mut ttft_sum, mut ttft_meas, mut ttft_pend) = (0.0, false, 0.0);
    let (mut model_sum, mut model_meas, mut model_pend, mut decode_sum) = (0.0, false, 0.0, 0.0);
    let (mut tool_sum, mut tool_meas, mut tool_pend) = (0.0, false, 0.0);
    let (mut tw_sum, mut tw_meas, mut wall_sum, mut wall_meas) = (0.0, false, 0.0, false);

    for turn in &turns {
        let steps = prop_value(turn, "steps")?;
        step_count += js_to_f64(Some(&prop_value(&steps, "length")?));
        let v = prop_value(turn, "output")?;
        if is_finite_num(&v) {
            output_sum += js_to_f64(Some(&v));
            output_meas = true;
        }
        let cr = prop_value(turn, "cacheRead")?;
        let cc = prop_value(turn, "cacheContext")?;
        if is_finite_num(&cr) && is_finite_num(&cc) {
            read += js_to_f64(Some(&cr));
            let cw = prop_value(turn, "cacheWrite")?;
            write += if is_nullish(&cw) {
                0.0
            } else {
                js_to_f64(Some(&cw))
            };
            ctx_sum += js_to_f64(Some(&cc));
            cache_meas = true;
        }
        let v = prop_value(turn, "ttft")?;
        if is_finite_num(&v) {
            ttft_sum += js_to_f64(Some(&v));
            ttft_meas = true;
        }
        ttft_pend += js_to_f64(Some(&prop_value(turn, "ttftPending")?));
        let v = prop_value(turn, "model")?;
        if is_finite_num(&v) {
            model_sum += js_to_f64(Some(&v));
            model_meas = true;
        }
        model_pend += js_to_f64(Some(&prop_value(turn, "modelPending")?));
        let v = prop_value(turn, "decode")?;
        if is_finite_num(&v) {
            decode_sum += js_to_f64(Some(&v));
        }
        let v = prop_value(turn, "tool")?;
        if is_finite_num(&v) {
            tool_sum += js_to_f64(Some(&v));
            tool_meas = true;
        }
        tool_pend += js_to_f64(Some(&prop_value(turn, "toolPending")?));
        let v = prop_value(turn, "toolWall")?;
        if is_finite_num(&v) {
            tw_sum += js_to_f64(Some(&v));
            tw_meas = true;
        }
        let v = prop_value(turn, "wall")?;
        if is_finite_num(&v) {
            wall_sum += js_to_f64(Some(&v));
            wall_meas = true;
        }
    }
    let (mut cumulative, mut cum_meas) = (0.0, false);
    for turn in &turns {
        for step in iter_js_items(&prop_value(turn, "steps")?, "turn.steps")? {
            let c = prop_value(&step, "context")?;
            if is_finite_num(&c) {
                cumulative += js_to_f64(Some(&c));
                cum_meas = true;
            }
        }
    }
    Ok(json!({
        "turnCount": js::number(turns.len() as f64),
        "stepCount": js::number(step_count),
        "context": if cum_meas { js::number(cumulative) } else { Value::Null },
        "output": if output_meas { js::number(output_sum) } else { Value::Null },
        "cacheHit": if cache_meas && ctx_sum > 0.0 { js::number(js_min(1.0, read / ctx_sum)) } else { Value::Null },
        "cacheRead": if cache_meas { js::number(read) } else { Value::Null },
        "cacheWrite": if cache_meas { js::number(write) } else { Value::Null },
        "cacheContext": if cache_meas { js::number(ctx_sum) } else { Value::Null },
        "ttft": if ttft_meas { js::number(ttft_sum) } else { Value::Null },
        "ttftPending": if ttft_meas { js::number(ttft_pend) } else { js::number(0.0) },
        "model": if model_meas { js::number(model_sum) } else { Value::Null },
        "modelPending": js::number(model_pend),
        "tps": if output_meas && decode_sum > 0.0 && output_sum > 0.0 { js::number(output_sum / (decode_sum / 1000.0)) } else { Value::Null },
        "tool": if tool_meas { js::number(tool_sum) } else { Value::Null },
        "toolPending": js::number(tool_pend),
        "toolWall": if tw_meas { js::number(tw_sum) } else { Value::Null },
        "wall": if wall_meas { js::number(wall_sum) } else { Value::Null },
    }))
}

/// Port of `totalsFromProjections` (`stats-totals.ts:13`).
pub fn totals_from_projections(stats: Value, usage: Value) -> Result<Value, String> {
    if js::is_undefined(&stats) || js::is_undefined(&usage) {
        return Ok(Value::Null);
    }
    let uncached = js_to_f64(Some(&prop_value(&usage, "uncachedInputTokens")?));
    let cache_read = js_to_f64(Some(&prop_value(&usage, "cacheReadTokens")?));
    let cache_write = js_to_f64(Some(&prop_value(&usage, "cacheWriteTokens")?));
    let out_toks = prop_value(&usage, "outputTokens")?;
    let context = uncached + cache_read + cache_write;
    let steps_val = prop_value(&stats, "steps")?;
    let steps = js_to_f64(Some(&steps_val));
    let zero_steps = js::as_number(&steps_val) == Some(0.0);
    let llm_ms_val = prop_value(&stats, "llmMs")?;
    let tool_ms_val = prop_value(&stats, "toolMs")?;
    let ttft_steps_val = prop_value(&stats, "ttftSteps")?;
    let ttft_ms_val = prop_value(&stats, "ttftMs")?;
    let dec_ms = js_to_f64(Some(&prop_value(&stats, "decodeMs")?));
    let dec_toks = js_to_f64(Some(&prop_value(&stats, "decodeTokens")?));
    let active = if zero_steps {
        Value::Null
    } else {
        js_add(&llm_ms_val, &tool_ms_val)
    };

    Ok(json!({
        "turnCount": prop_value(&stats, "turns")?,
        "stepCount": steps_val,
        "context": if zero_steps { Value::Null } else { js::number(context) },
        "output": if zero_steps { Value::Null } else { out_toks },
        "cacheHit": if context > 0.0 { js::number(js_min(1.0, cache_read / context)) } else { Value::Null },
        "cacheRead": if zero_steps { Value::Null } else { prop_value(&usage, "cacheReadTokens")? },
        "cacheWrite": if zero_steps { Value::Null } else { prop_value(&usage, "cacheWriteTokens")? },
        "cacheContext": if zero_steps { Value::Null } else { js::number(context) },
        "ttft": if js::as_number(&ttft_steps_val) == Some(0.0) { Value::Null } else { ttft_ms_val },
        "ttftPending": 0,
        "model": if zero_steps { Value::Null } else { llm_ms_val },
        "modelPending": 0,
        "tps": if steps > 0.0 && dec_ms > 0.0 { js::number(dec_toks / (dec_ms / 1_000.0)) } else { Value::Null },
        "tool": if zero_steps { Value::Null } else { tool_ms_val.clone() },
        "toolPending": 0,
        "toolWall": if zero_steps { Value::Null } else { tool_ms_val },
        "wall": active,
    }))
}

// ---- stats-format.ts ----

/// Port of `formatMs` (`stats-format.ts:16`).
pub fn format_ms(value: Option<f64>) -> Result<String, String> {
    let Some(v) = value.filter(|v| v.is_finite()) else {
        return Ok(DASH.into());
    };
    if v >= 60_000.0 {
        Ok(format!("{} min", js_to_fixed(v / 60_000.0, 1)))
    } else if v >= 1_000.0 {
        Ok(format!("{} s", js_to_fixed(v / 1_000.0, 2)))
    } else {
        Ok(format!("{} ms", js::number_to_string(js::math_round(v))))
    }
}

/// Port of `formatTokens` (`stats-format.ts:27`).
pub fn format_tokens(value: Option<f64>) -> Result<String, String> {
    let Some(v) = value.filter(|v| v.is_finite()) else {
        return Ok(DASH.into());
    };
    let s = js::number_to_string(js::math_round(v));
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let run = &bytes[start..i];
            for (offset, &b) in run.iter().enumerate() {
                if offset > 0 && (run.len() - offset).is_multiple_of(3) {
                    out.push(',');
                }
                out.push(b as char);
            }
        } else {
            out.push(bytes[i] as char);
            i += 1;
        }
    }
    Ok(out)
}

/// Port of `formatTokensShort` (`stats-format.ts:37`).
pub fn format_tokens_short(value: Option<f64>) -> Result<String, String> {
    let Some(v) = value.filter(|v| v.is_finite()) else {
        return Ok(DASH.into());
    };
    if v >= 10_000_000.0 {
        Ok(format!("{}M", js_to_fixed(v / 1_000_000.0, 1)))
    } else if v >= 1_000.0 {
        Ok(format!("{}K", js_to_fixed(v / 1_000.0, 1)))
    } else {
        Ok(format!("{}K", js_to_fixed(v / 1_000.0, 2)))
    }
}

/// Port of `formatTokensDelta` (`stats-format.ts:48`).
pub fn format_tokens_delta(value: Option<f64>) -> Result<String, String> {
    let Some(v) = value.filter(|v| v.is_finite()) else {
        return Ok(String::new());
    };
    Ok(format!(
        "{}{}",
        if v >= 0.0 { "+" } else { "−" },
        format_tokens_short(Some(v.abs()))?
    ))
}

/// Port of `formatChars` (`stats-format.ts:58`).
pub fn format_chars(value: Option<f64>) -> Result<String, String> {
    let Some(v) = value.filter(|v| v.is_finite() && *v > 0.0) else {
        return Ok(DASH.into());
    };
    if v >= 1_000.0 {
        Ok(format!("{}K", js_to_fixed(v / 1_000.0, 1)))
    } else {
        Ok(js::number_to_string(js::math_round(v)))
    }
}

/// Port of `formatTps` (`stats-format.ts:68`).
pub fn format_tps(value: Option<f64>) -> Result<String, String> {
    Ok(match value.filter(|v| v.is_finite()) {
        Some(v) => format!("{} tok/s", js_to_fixed(v, 1)),
        None => DASH.into(),
    })
}

/// Port of `formatPercent` (`stats-format.ts:77`).
pub fn format_percent(value: Option<f64>) -> Result<String, String> {
    Ok(match value.filter(|v| v.is_finite()) {
        Some(v) => format!("{}%", js_to_fixed(v * 100.0, 2)),
        None => DASH.into(),
    })
}

struct DateParts {
    year: i64,
    month: u64,
    day: u64,
    hour: u64,
    min: u64,
    sec: u64,
    ms: u64,
}

fn decompose_js_date(value: f64, tz_offset_minutes: f64) -> Option<DateParts> {
    let shifted = value + tz_offset_minutes * 60_000.0;
    if !shifted.is_finite() || shifted.abs() > MAX_DATE_MS {
        return None;
    }
    let t = shifted.trunc() as i64;
    let days = t.div_euclid(86_400_000);
    let rem = t.rem_euclid(86_400_000) as u64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);
    Some(DateParts {
        year,
        month,
        day,
        hour: rem / 3_600_000,
        min: (rem / 60_000) % 60,
        sec: (rem / 1_000) % 60,
        ms: rem % 1_000,
    })
}

fn pad_part(val: Option<u64>, width: usize) -> String {
    match val {
        Some(n) => format!("{n:0>width$}"),
        None => js::number_to_string(f64::NAN),
    }
}

fn format_stamp(value: Option<f64>, full_date: bool, millis: bool, tz: Option<f64>) -> String {
    let Some(v) = value.filter(|v| v.is_finite()) else {
        return DASH.into();
    };
    let p = decompose_js_date(v, tz.unwrap_or(0.0));
    let mo = pad_part(p.as_ref().map(|d| d.month), 2);
    let da = pad_part(p.as_ref().map(|d| d.day), 2);
    let day = if full_date {
        let yr = match &p {
            Some(d) => d.year.to_string(),
            None => js::number_to_string(f64::NAN),
        };
        format!("{yr}-{mo}-{da}")
    } else {
        format!("{mo}-{da}")
    };
    let clock = format!(
        "{}:{}:{}",
        pad_part(p.as_ref().map(|d| d.hour), 2),
        pad_part(p.as_ref().map(|d| d.min), 2),
        pad_part(p.as_ref().map(|d| d.sec), 2)
    );
    if millis {
        format!("{day} {clock}.{}", pad_part(p.as_ref().map(|d| d.ms), 3))
    } else {
        format!("{day} {clock}")
    }
}

/// Port of `formatClock` (`stats-format.ts:86`).
pub fn format_clock(value: Option<f64>, tz_offset_minutes: Option<f64>) -> Result<String, String> {
    let Some(v) = value.filter(|v| v.is_finite()) else {
        return Ok(DASH.into());
    };
    let p = decompose_js_date(v, tz_offset_minutes.unwrap_or(0.0));
    Ok(format!(
        "{}:{}:{}",
        pad_part(p.as_ref().map(|d| d.hour), 2),
        pad_part(p.as_ref().map(|d| d.min), 2),
        pad_part(p.as_ref().map(|d| d.sec), 2)
    ))
}

/// Port of `formatDateTimeShort` (`stats-format.ts:98`).
pub fn format_date_time_short(
    value: Option<f64>,
    tz_offset_minutes: Option<f64>,
) -> Result<String, String> {
    let Some(v) = value.filter(|v| v.is_finite()) else {
        return Ok(DASH.into());
    };
    let p = decompose_js_date(v, tz_offset_minutes.unwrap_or(0.0));
    Ok(format!(
        "{}-{} {}:{}",
        pad_part(p.as_ref().map(|d| d.month), 2),
        pad_part(p.as_ref().map(|d| d.day), 2),
        pad_part(p.as_ref().map(|d| d.hour), 2),
        pad_part(p.as_ref().map(|d| d.min), 2)
    ))
}

/// Port of `formatDateTimeMs` (`stats-format.ts:123`).
pub fn format_date_time_ms(
    value: Option<f64>,
    tz_offset_minutes: Option<f64>,
) -> Result<String, String> {
    Ok(format_stamp(value, true, true, tz_offset_minutes))
}

/// Port of `formatStepClock` (`stats-format.ts:132`).
pub fn format_step_clock(
    value: Option<f64>,
    tz_offset_minutes: Option<f64>,
) -> Result<String, String> {
    Ok(format_stamp(value, false, true, tz_offset_minutes))
}

/// Port of `formatDateTime` (`stats-format.ts:141`).
pub fn format_date_time(
    value: Option<f64>,
    tz_offset_minutes: Option<f64>,
) -> Result<String, String> {
    Ok(format_stamp(value, true, false, tz_offset_minutes))
}

/// Port of `barShare` (`stats-format.ts:153`).
pub fn bar_share(total: f64, scale: f64) -> Result<f64, String> {
    if !scale.is_finite() || scale <= 0.0 {
        return Ok(1.0);
    }
    if total <= 0.0 {
        return Ok(0.0);
    }
    Ok(js_min(1.0, (total / scale).sqrt()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assistant_stream_first_token_handles_raw_chunks_and_packed_runs() {
        assert_eq!(
            is_token_delta(json!({"type": "text-delta", "text": ""})),
            Ok(false)
        );
        assert_eq!(
            is_token_delta(json!({"type": "text-delta", "text": "a"})),
            Ok(true)
        );
        assert_eq!(
            is_token_delta(json!({"type": "reasoning-delta", "text": "think"})),
            Ok(true)
        );
        assert_eq!(
            is_token_delta(json!({"type": "tool-call-delta", "argumentsDelta": ""})),
            Ok(false)
        );
        assert_eq!(
            is_token_delta(
                json!({"type": "tool-call-delta", "argumentsDelta": "", "name": "bash"})
            ),
            Ok(true)
        );
        assert_eq!(is_token_delta(json!({"type": "finish"})), Ok(false));

        assert_eq!(
            run_first_token_time(json!({
                "type": "text-chunks",
                "time0": 100,
                "dt": [15, 25],
                "texts": ["", "", "hi"]
            })),
            Ok(json!(140))
        );
        assert_eq!(
            run_first_token_time(json!({
                "type": "tool-call-chunks",
                "time0": 200,
                "name": "read",
                "dt": [10],
                "args": [""]
            })),
            Ok(json!(200))
        );
        assert_eq!(
            run_first_token_time(json!({
                "type": "text-chunks",
                "time0": 100,
                "dt": [5],
                "texts": ["", ""]
            })),
            Ok(js::undefined())
        );

        assert_eq!(
            assistant_stream_first_token_time(json!([
                {"type": "chunk", "time": 10, "chunk": {"type": "text-delta", "index": 0, "text": ""}},
                {"type": "text-chunks", "time0": 50, "index": 0, "dt": [20], "texts": ["", "tok"]},
                {"type": "chunk", "time": 90, "chunk": {"type": "text-delta", "index": 0, "text": "later"}}
            ])),
            Ok(json!(70))
        );
        assert_eq!(
            assistant_stream_first_token_time(json!([
                {"type": "chunk", "time": 99, "chunk": {"type": "finish"}}
            ])),
            Ok(js::undefined())
        );
    }

    #[test]
    fn session_stats_projection_tracks_ttft_retries_cancellation_and_tool_pairing() {
        let Ok(init) = session_stats_init() else {
            panic!("session_stats_init failed");
        };
        assert_eq!(validate_session_stats_state(init.clone()), Ok(true));
        let Ok(init_view) = session_stats_view(init.clone()) else {
            panic!("session_stats_view(init) failed");
        };
        assert_eq!(validate_session_stats_view(init_view), Ok(true));

        // Reject invalid shapes and negative counters.
        assert_eq!(validate_session_stats_view(json!({"turns": -1})), Ok(false));
        assert_eq!(validate_session_stats_state(json!({"turns": 0})), Ok(false));

        let events = json!([
            {"type": "step/start", "time": 1000, "data": {"turn": 1, "step": 1}},
            // First attempt captures TTFT at 1100 (100ms).
            {"type": "assistant/attempt", "time": 1150, "data": {"turn": 1, "step": 1, "stream": [
                {"type": "chunk", "time": 1100, "chunk": {"type": "text-delta", "index": 0, "text": "hi"}}
            ]}},
            // In-step retry must preserve earliest TTFT (1100 - 1000 = 100).
            {"type": "assistant/attempt", "time": 1350, "data": {"turn": 1, "step": 1, "stream": [
                {"type": "chunk", "time": 1300, "chunk": {"type": "text-delta", "index": 0, "text": "retry"}}
            ]}},
            {"type": "assistant/message", "time": 1500, "data": {"turn": 1, "step": 1, "stream": [], "usage": {"outputTokens": 40}}},
            // Out-of-order tool results + prototype-key callIds + orphan pruned at turn/end.
            {"type": "tool/call", "time": 1510, "data": {"callId": "toString"}},
            {"type": "tool/call", "time": 1520, "data": {"callId": "constructor"}},
            {"type": "tool/call", "time": 1530, "data": {"callId": "orphan"}},
            {"type": "tool/result", "time": 1620, "data": {"message": {"source": {"callId": "constructor"}}}},
            {"type": "tool/result", "time": 1660, "data": {"message": {"source": {"callId": "toString"}}}},
            {"type": "step/end", "time": 1700, "data": {"turn": 1, "step": 1}},
            // Step 2 with negative clock skew on assistant/message clamps durations to 0.
            {"type": "step/start", "time": 2000, "data": {"turn": 1, "step": 2}},
            {"type": "assistant/message", "time": 1900, "data": {"turn": 1, "step": 2, "stream": [], "usage": null}},
            {"type": "step/end", "time": 2050, "data": {"turn": 1, "step": 2}},
            {"type": "turn/end", "time": 2100}
        ]);
        let Ok(folded) = session_stats_fold(events.clone()) else {
            panic!("session_stats_fold failed");
        };
        assert_eq!(validate_session_stats_view(folded.clone()), Ok(true));
        assert_eq!(folded["turns"], json!(1));
        assert_eq!(folded["steps"], json!(2));
        assert_eq!(folded["ttftSteps"], json!(1));
        assert_eq!(folded["ttftMs"], json!(100));
        assert_eq!(folded["llmMs"], json!(500));
        assert_eq!(folded["decodeMs"], json!(400));
        assert_eq!(folded["decodeTokens"], json!(40));
        // Paired tools: (1620 - 1520) + (1660 - 1510) = 100 + 150 = 250ms; orphan pruned.
        assert_eq!(folded["toolMs"], json!(250));

        // Step-by-step apply must agree with fold and leave pendingCalls empty after turn/end.
        let mut state = init;
        let Some(ev_list) = events.as_array() else {
            panic!("events must be array");
        };
        for ev in ev_list {
            let Ok(next) = session_stats_apply(state, ev.clone()) else {
                panic!("session_stats_apply failed");
            };
            state = next;
        }
        assert_eq!(validate_session_stats_state(state.clone()), Ok(true));
        assert_eq!(state["pendingCalls"], json!({}));
        assert_eq!(session_stats_view(state), Ok(folded));
    }

    #[test]
    fn usage_helpers_and_tool_span_union_match_spec() {
        assert_eq!(is_number(json!(42)), Ok(true));
        assert_eq!(is_number(js::number(f64::NAN)), Ok(false));
        assert_eq!(is_number(json!("42")), Ok(false));

        let usage = json!({
            "inputTokens": 300,
            "outputTokens": 250,
            "cacheReadTokens": 600,
            "cacheWriteTokens": 100
        });
        assert_eq!(context_tokens(usage.clone()), Ok(json!(1000)));
        assert_eq!(output_tokens(usage.clone()), Ok(json!(250)));
        assert_eq!(cache_read_tokens(usage.clone()), Ok(json!(600)));
        assert_eq!(cache_write_tokens(usage.clone()), Ok(json!(100)));
        assert_eq!(cache_hit_rate(usage), Ok(json!(0.6)));

        assert_eq!(context_tokens(json!({})), Ok(Value::Null));
        assert_eq!(
            cache_hit_rate(json!({"inputTokens": 0, "cacheReadTokens": 0})),
            Ok(Value::Null)
        );
        assert_eq!(
            cache_hit_rate(json!({"inputTokens": 0, "cacheReadTokens": 200})),
            Ok(json!(1))
        );

        assert_eq!(is_code_mode(json!("run_code")), Ok(true));
        assert_eq!(is_code_mode(json!("RUNCODE")), Ok(true));
        assert_eq!(is_code_mode(json!("Run_Code")), Ok(true));
        assert_eq!(is_code_mode(json!("bash")), Ok(false));
        assert_eq!(is_code_mode(Value::Null), Ok(false));

        assert_eq!(tool_span_union(json!([])), Ok(Value::Null));
        assert_eq!(
            tool_span_union(json!([{"startedAt": 10, "endedAt": null}])),
            Ok(Value::Null)
        );
        assert_eq!(
            tool_span_union(json!([
                {"startedAt": 200, "endedAt": 300},
                {"startedAt": 10, "endedAt": 50},
                {"startedAt": 30, "endedAt": 80},
                {"startedAt": 40, "endedAt": 60},
                {"startedAt": 80, "endedAt": 100}
            ])),
            Ok(json!(190))
        );
    }

    #[test]
    fn aggregate_turn_build_turns_and_totals_match_spec() {
        let step1 = json!({
            "turn": 1, "step": 1, "startTime": 1000, "endTime": 1500,
            "context": 1000, "ttft": 100, "model": 400, "decode": 300, "tps": 100,
            "output": 30, "tool": 100, "toolWall": 80,
            "tools": [{"name": "run_code", "count": 1}, {"name": "read", "count": 2}],
            "calls": [
                {"callId": "c1", "seq": 1, "name": "run_code", "chars": 100, "error": false, "startedAt": 1400, "endedAt": 1480},
                {"callId": "c2", "seq": 2, "name": "read", "chars": 400, "error": false, "startedAt": 1410, "endedAt": 1450}
            ],
            "toolOutput": 500, "retries": 1, "toolErrors": 0, "answer": null,
            "cacheRead": 600, "cacheWrite": 100, "cacheHit": 0.6, "wall": 500,
            "toolPending": 0, "running": false, "interrupted": false, "aborted": false,
            "mark": null
        });
        let step2 = json!({
            "turn": 1, "step": 2, "startTime": 1500, "endTime": null,
            "context": 2000, "ttft": 200, "model": 600, "decode": 400, "tps": 125,
            "output": 50, "tool": null, "toolWall": null,
            "tools": [{"name": "read", "count": 1}],
            "calls": [],
            "toolOutput": 0, "retries": 0, "toolErrors": 1, "answer": "Done.",
            "cacheRead": 1400, "cacheWrite": 0, "cacheHit": 0.7, "wall": null,
            "toolPending": 0, "running": true, "interrupted": false, "aborted": false,
            "mark": "end"
        });

        let Ok(agg) = aggregate_turn(1.0, json!([step1.clone(), step2.clone()])) else {
            panic!("aggregate_turn failed");
        };
        assert_eq!(agg["ttft"], json!(300));
        assert_eq!(agg["model"], json!(1000));
        assert_eq!(agg["output"], json!(80));
        assert_eq!(agg["context"], json!(2000));
        assert_eq!(agg["cacheRead"], json!(2000));
        assert_eq!(agg["cacheContext"], json!(3000));
        assert_eq!(agg["tools"][0], json!({"name": "read", "count": 3}));
        assert_eq!(agg["answer"], json!("Done."));

        assert_eq!(turn_context(agg.clone(), "latest".into()), Ok(json!(2000)));
        assert_eq!(turn_context(agg, "cumulative".into()), Ok(json!(3000)));

        let nodes = json!([
            {"data": {"kind": "prompt", "turn": 1, "prompt": "hello", "images": [], "source": "user", "sender": null}},
            {"data": {"kind": "step", "metrics": step1}},
            {"data": {"kind": "step", "metrics": step2}},
            {"data": {"kind": "inner", "turn": 1, "step": 1, "calls": [
                {"callId": "in1", "seq": 1, "name": "grep", "chars": 250, "error": true, "inner": true, "startedAt": 1420, "endedAt": 1440}
            ]}},
            {"data": {"kind": "end", "turn": 1, "endTime": 2100, "closeKind": "interrupted"}}
        ]);
        let Ok(turns) = build_turns(nodes) else {
            panic!("build_turns failed");
        };
        assert_eq!(turns.len(), 1);
        assert_eq!(turns[0]["prompt"], json!("hello"));
        assert_eq!(turns[0]["interrupted"], json!(true));
        assert_eq!(turns[0]["steps"][0]["toolErrors"], json!(1));
        assert_eq!(turns[0]["steps"][0]["toolOutput"], json!(650));
        assert_eq!(turns[0]["steps"][1]["aborted"], json!(true));
        assert_eq!(turns[0]["steps"][1]["wall"], json!(600));
        assert_eq!(turns[0]["wall"], json!(1100));

        let Ok(totals) = aggregate_totals(Value::Array(turns)) else {
            panic!("aggregate_totals failed");
        };
        assert_eq!(totals["turnCount"], json!(1));
        assert_eq!(totals["stepCount"], json!(2));
        assert_eq!(totals["output"], json!(80));

        assert_eq!(
            totals_from_projections(js::undefined(), json!({})),
            Ok(Value::Null)
        );
        let Ok(zero_proj) = totals_from_projections(
            json!({"turns": 0, "steps": 0, "llmMs": 0, "toolMs": 0, "ttftSteps": 0, "ttftMs": 0, "decodeMs": 0, "decodeTokens": 0}),
            json!({"uncachedInputTokens": 0, "cacheReadTokens": 0, "cacheWriteTokens": 0, "outputTokens": 0}),
        ) else {
            panic!("zero_proj failed");
        };
        assert_eq!(zero_proj["context"], Value::Null);
        assert_eq!(zero_proj["wall"], Value::Null);

        let Ok(proj) = totals_from_projections(
            json!({"turns": 2, "steps": 3, "llmMs": 1000, "toolMs": 500, "ttftSteps": 2, "ttftMs": 300, "decodeMs": 500, "decodeTokens": 50}),
            json!({"uncachedInputTokens": 200, "cacheReadTokens": 700, "cacheWriteTokens": 100, "outputTokens": 80}),
        ) else {
            panic!("proj failed");
        };
        assert_eq!(proj["context"], json!(1000));
        assert_eq!(proj["cacheHit"], json!(0.7));
        assert_eq!(proj["tps"], json!(100));
        assert_eq!(proj["wall"], json!(1500));
    }

    #[test]
    fn formatters_and_bar_share_match_spec() {
        assert_eq!(DASH, "—");
        assert_eq!(CALL_LIMIT, 12);

        assert_eq!(format_ms(None), Ok(DASH.into()));
        assert_eq!(format_ms(Some(42.4)), Ok("42 ms".into()));
        assert_eq!(format_ms(Some(1_125.0)), Ok("1.13 s".into()));
        assert_eq!(format_ms(Some(90_000.0)), Ok("1.5 min".into()));

        assert_eq!(format_tokens(None), Ok(DASH.into()));
        assert_eq!(format_tokens(Some(-0.0)), Ok("0".into()));
        assert_eq!(format_tokens(Some(1_234_567.0)), Ok("1,234,567".into()));
        assert_eq!(format_tokens(Some(-12_345.0)), Ok("-12,345".into()));

        assert_eq!(format_tokens_short(Some(500.0)), Ok("0.50K".into()));
        assert_eq!(format_tokens_short(Some(12_500.0)), Ok("12.5K".into()));
        assert_eq!(format_tokens_short(Some(12_500_000.0)), Ok("12.5M".into()));

        assert_eq!(format_tokens_delta(None), Ok(String::new()));
        assert_eq!(format_tokens_delta(Some(1_500.0)), Ok("+1.5K".into()));
        assert_eq!(format_tokens_delta(Some(-1_500.0)), Ok("−1.5K".into()));

        assert_eq!(format_chars(Some(0.0)), Ok(DASH.into()));
        assert_eq!(format_chars(Some(999.0)), Ok("999".into()));
        assert_eq!(format_chars(Some(1_250.0)), Ok("1.3K".into()));

        assert_eq!(format_tps(Some(42.25)), Ok("42.3 tok/s".into()));
        assert_eq!(format_percent(Some(0.125)), Ok("12.50%".into()));

        // 2024-03-15T14:05:09.007Z = 1710511509007 ms
        let ts = 1_710_511_509_007.0;
        assert_eq!(format_clock(Some(ts), None), Ok("14:05:09".into()));
        assert_eq!(format_clock(Some(ts), Some(420.0)), Ok("21:05:09".into()));
        assert_eq!(
            format_date_time_short(Some(ts), None),
            Ok("03-15 14:05".into())
        );
        assert_eq!(
            format_date_time_ms(Some(ts), None),
            Ok("2024-03-15 14:05:09.007".into())
        );
        assert_eq!(
            format_step_clock(Some(ts), None),
            Ok("03-15 14:05:09.007".into())
        );
        assert_eq!(
            format_date_time(Some(ts), Some(-300.0)),
            Ok("2024-03-15 09:05:09".into())
        );
        assert_eq!(format_clock(Some(9e15), None), Ok("NaN:NaN:NaN".into()));
        assert_eq!(format_date_time(None, None), Ok(DASH.into()));

        assert_eq!(bar_share(10.0, 0.0), Ok(1.0));
        assert_eq!(bar_share(-5.0, 100.0), Ok(0.0));
        assert_eq!(bar_share(25.0, 100.0), Ok(0.5));
        assert_eq!(bar_share(400.0, 100.0), Ok(1.0));
    }
}
