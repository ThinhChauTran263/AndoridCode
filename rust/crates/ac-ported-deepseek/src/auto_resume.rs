//! Pure-Rust port of DeepSeek Harness `session-auto-resume`
//! (`packages/experimental/session-auto-resume/src/{domain,index,types}.ts`).

#![forbid(unsafe_code)]

use std::collections::HashSet;

use serde_json::{Map, Value};

use crate::js;

/// Model-visible continuation request delivered to every resumed Session.
pub const CONTINUATION_TEXT: &str = "The Harness was restarted while you were working in this session. The user wants you to continue the previous work. Review the conversation, check the outcome of any interrupted tool calls before repeating them, and continue from where you stopped. Subagents that were running were interrupted too and will not reply on their own; continue them or delegate again if you still need their results.";

/// Error code carried when Session persistence did not acknowledge the continuation message.
pub const UNFLUSHED_CODE: &str = "SESSION_AUTO_RESUME_UNFLUSHED";

/// Default settle interval in milliseconds (60 seconds crash-loop guard).
pub const DEFAULT_SETTLE_MS: u64 = 60_000;
/// Default max concurrent restorations.
pub const DEFAULT_CONCURRENCY: usize = 2;
/// Default max undecided Sessions listed individually in the recovery card.
pub const DEFAULT_SELECTION_LIMIT: usize = 10;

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

fn is_nullish(v: &Value) -> bool {
    v.is_null() || js::is_undefined(v)
}

fn is_js_string(v: &Value) -> bool {
    v.is_string() || js::string_units(v).is_some()
}

fn is_finite_js_number(v: &Value) -> bool {
    js::as_number(v).is_some_and(f64::is_finite)
}

fn read_prop<'a>(v: &'a Value, prop: &str) -> Result<Option<&'a Value>, String> {
    if v.is_null() {
        return Err(format!(
            "TypeError: Cannot read properties of null (reading '{prop}')"
        ));
    }
    if js::is_undefined(v) {
        return Err(format!(
            "TypeError: Cannot read properties of undefined (reading '{prop}')"
        ));
    }
    Ok(as_plain_object(v).and_then(|o| o.get(prop)))
}

fn prop_value(v: &Value, prop: &str) -> Result<Value, String> {
    Ok(read_prop(v, prop)?.cloned().unwrap_or_else(js::undefined))
}

fn js_strict_eq(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (
        a.filter(|v| !js::is_undefined(v)),
        b.filter(|v| !js::is_undefined(v)),
    ) {
        (None, None) => true,
        (Some(x), Some(y)) => {
            if let (Some(nx), Some(ny)) = (js::as_number(x), js::as_number(y)) {
                nx == ny
            } else {
                x == y
            }
        }
        _ => false,
    }
}

fn is_disposed_abort(reason: &Value) -> Result<bool, String> {
    let kind = read_prop(reason, "kind")?.and_then(Value::as_str);
    if kind != Some("aborted") {
        return Ok(false);
    }
    let inner = read_prop(reason, "reason")?;
    let Some(inner) = inner.filter(|v| !is_nullish(v)) else {
        return Ok(false);
    };
    Ok(read_prop(inner, "kind")?.and_then(Value::as_str) == Some("disposed"))
}

fn latest_turn_of(event: &Value) -> Result<Option<&'static str>, String> {
    let etype = read_prop(event, "type")?.and_then(Value::as_str);
    match etype {
        Some("turn/start") => Ok(Some("open")),
        Some("turn/end") => {
            let data = prop_value(event, "data")?;
            let reason = prop_value(&data, "reason")?;
            let kind = read_prop(&reason, "kind")?.and_then(Value::as_str);
            if kind == Some("interrupted") || is_disposed_abort(&reason)? {
                Ok(Some("interrupted"))
            } else {
                Ok(Some("ended"))
            }
        }
        _ => Ok(None),
    }
}

/// Port of `turnProjection.init` (`domain.ts:101`).
pub fn turn_projection_init() -> Result<Value, String> {
    let mut map = Map::new();
    map.insert("latestTurn".into(), Value::String("none".into()));
    map.insert("title".into(), Value::Null);
    Ok(Value::Object(map))
}

/// Port of `turnProjection.apply` (`domain.ts:102`).
pub fn turn_projection_apply(state: Value, event: Value) -> Result<Value, String> {
    if read_prop(&event, "type")?.and_then(Value::as_str) == Some("session/title") {
        let data = prop_value(&event, "data")?;
        let title = prop_value(&data, "title")?;
        let cur_title = read_prop(&state, "title")?;
        if js_strict_eq(cur_title, Some(&title)) {
            return Ok(state);
        }
        let mut out = as_plain_object(&state).cloned().unwrap_or_default();
        out.insert("title".into(), title);
        return Ok(Value::Object(out));
    }
    let Some(latest) = latest_turn_of(&event)? else {
        return Ok(state);
    };
    let cur = read_prop(&state, "latestTurn")?.and_then(Value::as_str);
    if cur == Some(latest) {
        return Ok(state);
    }
    let mut out = as_plain_object(&state).cloned().unwrap_or_default();
    out.insert("latestTurn".into(), Value::String(latest.into()));
    Ok(Value::Object(out))
}

/// Port of `wasInterrupted` (`domain.ts:114`).
pub fn was_interrupted(state: Value) -> Result<bool, String> {
    let latest = read_prop(&state, "latestTurn")?.and_then(Value::as_str);
    Ok(matches!(latest, Some("open" | "interrupted")))
}

/// Port of settle interval evaluation (`index.ts` `settleMs` crash-loop guard).
pub fn is_run_settled(
    started_at_ms: f64,
    last_restore_at_ms: Option<f64>,
    now_ms: f64,
    settle_ms: f64,
) -> Result<bool, String> {
    let anchor = match last_restore_at_ms {
        None => started_at_ms,
        Some(last) => {
            if started_at_ms.is_nan() || last.is_nan() {
                f64::NAN
            } else if last > started_at_ms {
                last
            } else {
                started_at_ms
            }
        }
    };
    Ok((now_ms - anchor) >= settle_ms)
}

/// Port of startup scan & crash-loop policy selection (`index.ts:254-273`).
pub fn plan_startup_scan(
    previous_settled: bool,
    config: Value,
    markers: Vec<Value>,
    running_in_process: Vec<String>,
) -> Result<Value, String> {
    let previous_run = if previous_settled {
        "settled"
    } else {
        "unsettled"
    };
    let selected = read_prop(
        &config,
        if previous_settled {
            "policy"
        } else {
            "unsettledPolicy"
        },
    )?
    .cloned()
    .unwrap_or_else(js::undefined);
    let selected_str = selected.as_str();
    let active: HashSet<&str> = running_in_process.iter().map(String::as_str).collect();

    let mut items = Vec::new();
    let mut queue = Vec::new();
    let mut next_markers = Vec::new();

    for entry in markers {
        let session_id = prop_value(&entry, "sessionId")?;
        if session_id.as_str().is_some_and(|s| active.contains(s)) {
            next_markers.push(entry);
            continue;
        }
        let marker = prop_value(&entry, "marker")?;
        let awaiting = read_prop(&marker, "awaitingDecision")? == Some(&Value::Bool(true));
        let policy = if awaiting && selected_str == Some("resume") {
            Some("ask")
        } else {
            selected_str
        };
        if policy == Some("off") {
            continue;
        }

        let mut item = Map::new();
        item.insert("sessionId".into(), session_id.clone());
        if let Some(title) = read_prop(&marker, "title")?.filter(|v| !js::is_undefined(v)) {
            item.insert("title".into(), title.clone());
        }
        let status = if policy == Some("ask") {
            "awaiting-decision"
        } else {
            "queued"
        };
        item.insert("status".into(), Value::String(status.into()));
        items.push(Value::Object(item));

        if policy == Some("resume") {
            queue.push(session_id);
            next_markers.push(entry);
        } else {
            let mut next_m = as_plain_object(&marker).cloned().unwrap_or_default();
            next_m.insert("awaitingDecision".into(), Value::Bool(true));
            let mut next_entry = Map::new();
            next_entry.insert("sessionId".into(), session_id);
            next_entry.insert("marker".into(), Value::Object(next_m));
            next_markers.push(Value::Object(next_entry));
        }
    }

    let mut out = Map::new();
    out.insert("previousRun".into(), Value::String(previous_run.into()));
    out.insert("items".into(), Value::Array(items));
    out.insert("queue".into(), Value::Array(queue));
    out.insert("markers".into(), Value::Array(next_markers));
    Ok(Value::Object(out))
}

fn observe_result(marker_action: &str, next_marker: Value, item_action: &str) -> Value {
    let mut out = Map::new();
    out.insert("markerAction".into(), Value::String(marker_action.into()));
    out.insert("nextMarker".into(), next_marker);
    out.insert("itemAction".into(), Value::String(item_action.into()));
    Value::Object(out)
}

/// Port of Session event observation (`index.ts:227-247`).
pub fn observe_session_event(
    origin: Option<String>,
    current_marker: Option<Value>,
    current_item_status: Option<String>,
    event: Value,
    projected_title: Option<String>,
) -> Result<Value, String> {
    let cur = current_marker.filter(|v| !is_nullish(v));
    if origin.as_deref() == Some("subagent") {
        return Ok(observe_result("keep", cur.unwrap_or(Value::Null), "keep"));
    }
    let etype = read_prop(&event, "type")?.and_then(Value::as_str);
    match etype {
        Some("turn/start") => {
            let item_action = match current_item_status.as_deref() {
                Some("awaiting-decision" | "queued") => "delete",
                Some("resuming") => "mark-continued",
                _ => "keep",
            };
            let mut next_map = Map::new();
            if let Some(title) = projected_title {
                next_map.insert("title".into(), Value::String(title));
            }
            let next_val = Value::Object(next_map);
            let changed = match &cur {
                None => true,
                Some(m) => {
                    let cur_title = read_prop(m, "title")?;
                    let next_title = read_prop(&next_val, "title")?;
                    let cur_await = read_prop(m, "awaitingDecision")?;
                    !js_strict_eq(cur_title, next_title) || !js_strict_eq(cur_await, None)
                }
            };
            Ok(observe_result(
                if changed { "put" } else { "keep" },
                next_val,
                item_action,
            ))
        }
        Some("turn/end") => {
            let data = prop_value(&event, "data")?;
            let reason = prop_value(&data, "reason")?;
            if !is_disposed_abort(&reason)? {
                let action = if cur.is_some() { "delete" } else { "keep" };
                Ok(observe_result(action, Value::Null, "keep"))
            } else {
                Ok(observe_result("keep", cur.unwrap_or(Value::Null), "keep"))
            }
        }
        Some("session/title") => {
            let Some(m) = cur else {
                return Ok(observe_result("keep", Value::Null, "keep"));
            };
            let data = prop_value(&event, "data")?;
            let title = prop_value(&data, "title")?;
            let cur_title = read_prop(&m, "title")?;
            let changed = !js_strict_eq(cur_title, Some(&title));
            let mut next = as_plain_object(&m).cloned().unwrap_or_default();
            next.insert("title".into(), title);
            Ok(observe_result(
                if changed { "put" } else { "keep" },
                Value::Object(next),
                "keep",
            ))
        }
        _ => Ok(observe_result("keep", cur.unwrap_or(Value::Null), "keep")),
    }
}

fn vec_map_set(entries: &mut Vec<(Value, Value)>, key: Value, val: Value) {
    if let Some(slot) = entries
        .iter_mut()
        .find(|(k, _)| js_strict_eq(Some(k), Some(&key)))
    {
        slot.1 = val;
    } else {
        entries.push((key, val));
    }
}

fn vec_map_delete(entries: &mut Vec<(Value, Value)>, key: &Value) {
    if let Some(pos) = entries
        .iter()
        .position(|(k, _)| js_strict_eq(Some(k), Some(key)))
    {
        entries.remove(pos);
    }
}

fn vec_map_get<'a>(entries: &'a [(Value, Value)], key: &Value) -> Option<&'a Value> {
    entries
        .iter()
        .find(|(k, _)| js_strict_eq(Some(k), Some(key)))
        .map(|(_, v)| v)
}

/// Port of user decision handling (`index.ts:205-225`).
pub fn apply_auto_resume_decision(state: Value, decision: Value) -> Result<Value, String> {
    let raw_items = read_prop(&state, "items")?
        .and_then(Value::as_array)
        .ok_or_else(|| "TypeError: state.items is not iterable".to_string())?;
    let raw_queue = read_prop(&state, "queue")?
        .and_then(Value::as_array)
        .ok_or_else(|| "TypeError: state.queue is not iterable".to_string())?;
    let raw_markers = read_prop(&state, "markers")?
        .and_then(Value::as_array)
        .ok_or_else(|| "TypeError: state.markers is not iterable".to_string())?;
    let raw_earlier = read_prop(&state, "earlierRuns")?
        .and_then(Value::as_array)
        .ok_or_else(|| "TypeError: state.earlierRuns is not iterable".to_string())?;

    let mut items = Vec::with_capacity(raw_items.len());
    for item in raw_items {
        let sid = prop_value(item, "sessionId")?;
        vec_map_set(&mut items, sid, item.clone());
    }
    let mut queue = raw_queue.clone();
    let mut markers = Vec::with_capacity(raw_markers.len());
    for m in raw_markers {
        let sid = prop_value(m, "sessionId")?;
        let mk = prop_value(m, "marker")?;
        vec_map_set(&mut markers, sid, mk);
    }
    let mut earlier = Vec::with_capacity(raw_earlier.len());
    for r in raw_earlier {
        let rid = prop_value(r, "runId")?;
        vec_map_set(&mut earlier, rid, r.clone());
    }

    if let Some(ack_val) = read_prop(&decision, "acknowledge")?.filter(|v| !is_nullish(v)) {
        let Some(ack_arr) = ack_val.as_array() else {
            return Err("TypeError: decision.acknowledge is not iterable".into());
        };
        for rid in ack_arr {
            vec_map_delete(&mut earlier, rid);
        }
    }
    let resume_arr = read_prop(&decision, "resume")?
        .and_then(Value::as_array)
        .ok_or_else(|| "TypeError: decision.resume is not iterable".to_string())?;
    for sid in resume_arr {
        let Some(item) = vec_map_get(&items, sid) else {
            continue;
        };
        if read_prop(item, "status")?.and_then(Value::as_str) != Some("awaiting-decision") {
            continue;
        }
        let mut next_item = as_plain_object(item).cloned().unwrap_or_default();
        next_item.insert("status".into(), Value::String("queued".into()));
        vec_map_set(&mut items, sid.clone(), Value::Object(next_item));

        let mut next_marker = Map::new();
        if let Some(cur_m) = vec_map_get(&markers, sid).filter(|v| !is_nullish(v))
            && let Some(title) = read_prop(cur_m, "title")?.filter(|v| !js::is_undefined(v))
        {
            next_marker.insert("title".into(), title.clone());
        }
        vec_map_set(&mut markers, sid.clone(), Value::Object(next_marker));
        queue.push(sid.clone());
    }
    let dismiss_arr = read_prop(&decision, "dismiss")?
        .and_then(Value::as_array)
        .ok_or_else(|| "TypeError: decision.dismiss is not iterable".to_string())?;
    for sid in dismiss_arr {
        let status = match vec_map_get(&items, sid) {
            Some(item) => read_prop(item, "status")?
                .and_then(Value::as_str)
                .map(str::to_owned),
            None => None,
        };
        match status.as_deref() {
            Some("awaiting-decision") => {
                vec_map_delete(&mut items, sid);
                vec_map_delete(&mut markers, sid);
            }
            Some("resumed" | "failed") => vec_map_delete(&mut items, sid),
            _ => {}
        }
    }

    let mut earlier_runs: Vec<Value> = earlier.into_iter().map(|(_, v)| v).collect();
    js::sort(&mut earlier_runs, |a, b| {
        let sa = as_plain_object(a)
            .and_then(|o| o.get("startedAt"))
            .and_then(js::as_number)
            .unwrap_or(f64::NAN);
        let sb = as_plain_object(b)
            .and_then(|o| o.get("startedAt"))
            .and_then(js::as_number)
            .unwrap_or(f64::NAN);
        sa - sb
    });

    let marker_entries: Vec<Value> = markers
        .into_iter()
        .map(|(sid, marker)| {
            let mut m = Map::new();
            m.insert("sessionId".into(), sid);
            m.insert("marker".into(), marker);
            Value::Object(m)
        })
        .collect();

    let mut out = Map::new();
    out.insert(
        "items".into(),
        Value::Array(items.into_iter().map(|(_, v)| v).collect()),
    );
    out.insert("queue".into(), Value::Array(queue));
    out.insert("markers".into(), Value::Array(marker_entries));
    out.insert("earlierRuns".into(), Value::Array(earlier_runs));
    Ok(Value::Object(out))
}

fn validate_marker(v: &Value) -> bool {
    let Some(obj) = as_plain_object(v) else {
        return false;
    };
    for (k, val) in obj {
        match k.as_str() {
            "title" => {
                if !is_js_string(val) {
                    return false;
                }
            }
            "awaitingDecision" => {
                if val != &Value::Bool(true) {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

fn validate_report_item(v: &Value) -> bool {
    let Some(obj) = as_plain_object(v) else {
        return false;
    };
    if !obj.get("sessionId").is_some_and(is_js_string) {
        return false;
    }
    if !matches!(
        obj.get("status").and_then(Value::as_str),
        Some("resumed" | "failed")
    ) {
        return false;
    }
    for (k, val) in obj {
        match k.as_str() {
            "sessionId" | "status" => {}
            "title" | "error" | "errorCode" => {
                if !is_js_string(val) {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

fn validate_run_report(v: &Value) -> bool {
    let Some(obj) = as_plain_object(v) else {
        return false;
    };
    if obj.len() != 2 {
        return false;
    }
    obj.get("startedAt").is_some_and(is_finite_js_number)
        && obj
            .get("items")
            .and_then(Value::as_array)
            .is_some_and(|arr| arr.iter().all(validate_report_item))
}

fn validate_turn_state(v: &Value) -> bool {
    let Some(obj) = as_plain_object(v) else {
        return false;
    };
    if obj.len() != 2 {
        return false;
    }
    let ok_turn = matches!(
        obj.get("latestTurn").and_then(Value::as_str),
        Some("none" | "open" | "interrupted" | "ended")
    );
    let ok_title = obj
        .get("title")
        .is_some_and(|t| t.is_null() || is_js_string(t));
    ok_turn && ok_title
}

/// Port of strict Zod record validation from `domain.ts:39-54, 82-85`.
pub fn validate_auto_resume_record(kind: String, value: Value) -> Result<bool, String> {
    Ok(match kind.as_str() {
        "marker" => validate_marker(&value),
        "runReport" => validate_run_report(&value),
        "turnState" => validate_turn_state(&value),
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn turn_projection_classifies_all_turn_end_reasons() {
        let Ok(init) = turn_projection_init() else {
            panic!("init failed");
        };
        assert_eq!(was_interrupted(init.clone()), Ok(false));
        let Ok(open) =
            turn_projection_apply(init, json!({"type": "turn/start", "data": {"turn": 1}}))
        else {
            panic!("start failed");
        };
        assert_eq!(was_interrupted(open.clone()), Ok(true));
        let Ok(disposed) = turn_projection_apply(
            open.clone(),
            json!({"type": "turn/end", "data": {"reason": {"kind": "aborted", "reason": {"kind": "disposed"}}}}),
        ) else {
            panic!("disposed failed");
        };
        assert_eq!(was_interrupted(disposed), Ok(true));
        let Ok(user_abort) = turn_projection_apply(
            open,
            json!({"type": "turn/end", "data": {"reason": {"kind": "aborted", "reason": {"kind": "user"}}}}),
        ) else {
            panic!("user abort failed");
        };
        assert_eq!(was_interrupted(user_abort), Ok(false));
    }

    #[test]
    fn crash_loop_settle_and_startup_policy_work() {
        assert_eq!(
            is_run_settled(1_000.0, None, 60_999.0, DEFAULT_SETTLE_MS as f64),
            Ok(false)
        );
        assert_eq!(
            is_run_settled(1_000.0, None, 61_000.0, DEFAULT_SETTLE_MS as f64),
            Ok(true)
        );
        assert_eq!(
            is_run_settled(1_000.0, Some(50_000.0), 109_999.0, DEFAULT_SETTLE_MS as f64),
            Ok(false)
        );
        assert_eq!(
            is_run_settled(1_000.0, Some(50_000.0), 110_000.0, DEFAULT_SETTLE_MS as f64),
            Ok(true)
        );

        let scan = plan_startup_scan(
            true,
            json!({"policy": "resume", "unsettledPolicy": "ask"}),
            vec![
                json!({"sessionId": "a", "marker": {"title": "T"}}),
                json!({"sessionId": "b", "marker": {"awaitingDecision": true}}),
                json!({"sessionId": "busy", "marker": {}}),
            ],
            vec!["busy".into()],
        );
        assert_eq!(
            scan,
            Ok(json!({
                "previousRun": "settled",
                "items": [
                    {"sessionId": "a", "title": "T", "status": "queued"},
                    {"sessionId": "b", "status": "awaiting-decision"}
                ],
                "queue": ["a"],
                "markers": [
                    {"sessionId": "a", "marker": {"title": "T"}},
                    {"sessionId": "b", "marker": {"awaitingDecision": true}},
                    {"sessionId": "busy", "marker": {}}
                ]
            }))
        );
    }

    #[test]
    fn validates_strict_schemas_and_decisions() {
        assert_eq!(
            validate_auto_resume_record(
                "marker".into(),
                json!({"title": "A", "awaitingDecision": true})
            ),
            Ok(true)
        );
        assert_eq!(
            validate_auto_resume_record("marker".into(), json!({"awaitingDecision": false})),
            Ok(false)
        );
        assert_eq!(
            validate_auto_resume_record(
                "turnState".into(),
                json!({"latestTurn": "none", "title": null})
            ),
            Ok(true)
        );
        assert!(CONTINUATION_TEXT.contains("Harness was restarted"));
        assert_eq!(UNFLUSHED_CODE, "SESSION_AUTO_RESUME_UNFLUSHED");
    }
}
