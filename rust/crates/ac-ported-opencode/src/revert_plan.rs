//! Pure-Rust port of OpenCode session revert plan computation (`session/revert.ts`).

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::sync::OnceLock;

use serde_json::{Map, Value};

use crate::js;

fn is_nullish(v: &Value) -> bool {
    v.is_null() || js::is_undefined(v)
}

fn is_truthy(v: &Value) -> bool {
    if is_nullish(v) {
        return false;
    }
    if let Some(b) = v.as_bool() {
        return b;
    }
    if let Some(n) = js::as_number(v) {
        return n != 0.0 && !n.is_nan();
    }
    if let Some(units) = js::string_units(v) {
        return !units.is_empty();
    }
    true
}

fn is_marker(v: &Value) -> bool {
    js::is_undefined(v) || js::as_number(v).is_some() || js::string_units(v).is_some()
}

fn get_prop<'a>(obj: &'a Value, key: &str) -> Result<&'a Value, String> {
    if is_nullish(obj) {
        let kind = if obj.is_null() { "null" } else { "undefined" };
        return Err(format!(
            "TypeError: Cannot read properties of {kind} (reading '{key}')"
        ));
    }
    if let Value::Object(map) = obj
        && !is_marker(obj)
        && let Some(val) = map.get(key)
    {
        return Ok(val);
    }
    static UNDEF: OnceLock<Value> = OnceLock::new();
    Ok(UNDEF.get_or_init(js::undefined))
}

fn js_strict_eq(a: &Value, b: &Value) -> bool {
    (js::is_undefined(a) && js::is_undefined(b))
        || (a.is_null() && b.is_null())
        || matches!((a.as_bool(), b.as_bool()), (Some(x), Some(y)) if x == y)
        || matches!((js::as_number(a), js::as_number(b)), (Some(x), Some(y)) if x == y)
        || matches!((js::string_units(a), js::string_units(b)), (Some(x), Some(y)) if x == y)
}

fn js_to_number(v: &Value) -> f64 {
    if js::is_undefined(v) {
        return f64::NAN;
    }
    if v.is_null() {
        return 0.0;
    }
    if let Some(b) = v.as_bool() {
        return if b { 1.0 } else { 0.0 };
    }
    if let Some(n) = js::as_number(v) {
        return n;
    }
    v.as_str()
        .map(|s| {
            let t = s.trim();
            if t.is_empty() {
                0.0
            } else {
                t.parse::<f64>().unwrap_or(f64::NAN)
            }
        })
        .unwrap_or(f64::NAN)
}

fn js_gt(a: &Value, b: &Value) -> bool {
    if let (Some(au), Some(bu)) = (js::string_units(a), js::string_units(b)) {
        return au > bu;
    }
    js_to_number(a) > js_to_number(b)
}

fn iter_files(v: &Value) -> Result<Vec<Value>, String> {
    if is_nullish(v) {
        return Ok(Vec::new());
    }
    if let Value::Array(arr) = v {
        return Ok(arr.clone());
    }
    if let Some(units) = js::string_units(v) {
        let mut out = Vec::new();
        let mut i = 0;
        while i < units.len() {
            let step = if (0xD800..=0xDBFF).contains(&units[i])
                && units
                    .get(i + 1)
                    .is_some_and(|u| (0xDC00..=0xDFFF).contains(u))
            {
                2
            } else {
                1
            };
            out.push(js::utf16_string(&units[i..i + step]));
            i += step;
        }
        return Ok(out);
    }
    Err("TypeError: files is not iterable".to_owned())
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum JsKey {
    Undefined,
    Null,
    Bool(bool),
    Num(u64),
    Str(Vec<u16>),
    Other(String),
}

fn js_map_key(v: &Value) -> JsKey {
    if js::is_undefined(v) {
        JsKey::Undefined
    } else if v.is_null() {
        JsKey::Null
    } else if let Some(b) = v.as_bool() {
        JsKey::Bool(b)
    } else if let Some(n) = js::as_number(v) {
        JsKey::Num(if n.is_nan() {
            f64::NAN.to_bits()
        } else if n == 0.0 {
            0.0f64.to_bits()
        } else {
            n.to_bits()
        })
    } else if let Some(units) = js::string_units(v) {
        JsKey::Str(units)
    } else {
        JsKey::Other(serde_json::to_string(v).unwrap_or_default())
    }
}

struct OrderedJsMap {
    indices: HashMap<JsKey, usize>,
    entries: Vec<(Value, Value)>,
}

impl OrderedJsMap {
    fn new() -> Self {
        Self {
            indices: HashMap::new(),
            entries: Vec::new(),
        }
    }

    fn has(&self, key: &Value) -> bool {
        self.indices.contains_key(&js_map_key(key))
    }

    fn set(&mut self, key: Value, value: Value) {
        let k = js_map_key(&key);
        if let Some(&idx) = self.indices.get(&k) {
            self.entries[idx].1 = value;
        } else {
            self.indices.insert(k, self.entries.len());
            self.entries.push((key, value));
        }
    }

    fn into_restore_entries(self) -> Vec<Value> {
        self.entries
            .into_iter()
            .map(|(file, snapshot)| {
                let mut obj = Map::new();
                obj.insert("file".to_owned(), file);
                obj.insert("snapshot".to_owned(), snapshot);
                Value::Object(obj)
            })
            .collect()
    }
}

fn plan_revert_values(
    messages: &[Value],
    session_id: &Value,
    message_id: &Value,
) -> Result<Value, String> {
    let mut boundary: Option<&Value> = None;
    for row in messages {
        if js_strict_eq(get_prop(row, "sessionID")?, session_id)
            && js_strict_eq(get_prop(row, "id")?, message_id)
        {
            boundary = Some(row);
            break;
        }
    }
    let Some(boundary) = boundary else {
        let mut out = Map::new();
        out.insert("ok".to_owned(), Value::Bool(false));
        out.insert(
            "error".to_owned(),
            Value::String("MessageNotFoundError".to_owned()),
        );
        out.insert("sessionID".to_owned(), session_id.clone());
        out.insert("messageID".to_owned(), message_id.clone());
        return Ok(Value::Object(out));
    };

    let boundary_seq = get_prop(boundary, "seq")?;
    let assistant = Value::String("assistant".to_owned());
    let mut rows: Vec<&Value> = Vec::new();
    for row in messages {
        if js_strict_eq(get_prop(row, "sessionID")?, session_id)
            && js_strict_eq(get_prop(row, "type")?, &assistant)
            && js_gt(get_prop(row, "seq")?, boundary_seq)
        {
            rows.push(row);
        }
    }

    let mut sort_err: Option<String> = None;
    js::sort(&mut rows, |a, b| {
        if sort_err.is_some() {
            return 0.0;
        }
        match (get_prop(a, "seq"), get_prop(b, "seq")) {
            (Ok(sa), Ok(sb)) => js_to_number(sa) - js_to_number(sb),
            (Err(e), _) | (_, Err(e)) => {
                sort_err = Some(e);
                0.0
            }
        }
    });
    if let Some(err) = sort_err {
        return Err(err);
    }

    let mut files = OrderedJsMap::new();
    for row in rows {
        if !js_strict_eq(get_prop(row, "type")?, &assistant) {
            continue;
        }
        let snapshot = get_prop(row, "snapshot")?;
        if is_nullish(snapshot) {
            continue;
        }
        let start = get_prop(snapshot, "start")?;
        if !is_truthy(start) {
            continue;
        }
        for file in iter_files(get_prop(snapshot, "files")?)? {
            if !files.has(&file) {
                files.set(file, start.clone());
            }
        }
    }

    let mut out = Map::new();
    out.insert("ok".to_owned(), Value::Bool(true));
    out.insert("boundarySeq".to_owned(), boundary_seq.clone());
    out.insert(
        "files".to_owned(),
        Value::Array(files.into_restore_entries()),
    );
    Ok(Value::Object(out))
}

/// Port of `planRevert` (`revert-plan.ts`).
pub fn plan_revert(
    messages: Vec<serde_json::Value>,
    session_id: String,
    message_id: String,
) -> Result<serde_json::Value, String> {
    plan_revert_values(
        &messages,
        &Value::String(session_id),
        &Value::String(message_id),
    )
}

/// Port of `buildStageRestore` (`revert-plan.ts`).
pub fn build_stage_restore(input: serde_json::Value) -> Result<serde_json::Value, String> {
    let messages_val = get_prop(&input, "messages")?;
    let session_id = get_prop(&input, "sessionID")?;
    let message_id = get_prop(&input, "messageID")?;
    let Value::Array(messages) = messages_val else {
        return Err("TypeError: messages.find is not a function".to_owned());
    };

    let planned = plan_revert_values(messages, session_id, message_id)?;
    if !planned.get("ok").and_then(Value::as_bool).unwrap_or(false) {
        return Ok(planned);
    }

    let prev_revert = get_prop(&input, "previousRevert")?;
    let prev_snap = if is_nullish(prev_revert) {
        None
    } else {
        let s = get_prop(prev_revert, "snapshot")?;
        (!is_nullish(s)).then(|| s.clone())
    };
    let original = prev_snap.unwrap_or_else(|| {
        get_prop(&input, "capturedSnapshot")
            .cloned()
            .unwrap_or_else(|_| js::undefined())
    });

    let mut restore = OrderedJsMap::new();
    if is_truthy(&original) && !is_nullish(prev_revert) {
        for file in iter_files(get_prop(prev_revert, "files")?)? {
            restore.set(file, original.clone());
        }
    }

    let include_files = !js_strict_eq(get_prop(&input, "files")?, &Value::Bool(false));
    let planned_files = planned
        .get("files")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    if include_files {
        for entry in &planned_files {
            let file = entry.get("file").cloned().unwrap_or_else(js::undefined);
            let snap = entry.get("snapshot").cloned().unwrap_or_else(js::undefined);
            restore.set(file, snap);
        }
    }

    let diff_paths: Vec<Value> = if include_files {
        planned_files
            .into_iter()
            .map(|e| e.get("file").cloned().unwrap_or_else(js::undefined))
            .collect()
    } else {
        Vec::new()
    };

    let needs_restore = !restore.entries.is_empty();
    let needs_diff = is_truthy(&original);
    let mut out = Map::new();
    out.insert("ok".to_owned(), Value::Bool(true));
    out.insert(
        "boundarySeq".to_owned(),
        planned
            .get("boundarySeq")
            .cloned()
            .unwrap_or_else(js::undefined),
    );
    if !js::is_undefined(&original) {
        out.insert("original".to_owned(), original);
    }
    out.insert(
        "restore".to_owned(),
        Value::Array(restore.into_restore_entries()),
    );
    out.insert("diffPaths".to_owned(), Value::Array(diff_paths));
    out.insert("needsRestore".to_owned(), Value::Bool(needs_restore));
    out.insert("needsDiff".to_owned(), Value::Bool(needs_diff));
    Ok(Value::Object(out))
}

/// Port of `buildClearRestore` (`revert-plan.ts`).
pub fn build_clear_restore(revert: Option<serde_json::Value>) -> Result<serde_json::Value, String> {
    let Some(revert_val) = revert.filter(is_truthy) else {
        return Ok(clear_result(false, false, Vec::new()));
    };
    let original = get_prop(&revert_val, "snapshot")?;
    if !is_truthy(original) {
        return Ok(clear_result(true, false, Vec::new()));
    }
    let mut map = OrderedJsMap::new();
    for file in iter_files(get_prop(&revert_val, "files")?)? {
        map.set(file, original.clone());
    }
    Ok(clear_result(true, true, map.into_restore_entries()))
}

fn clear_result(active: bool, should_restore: bool, restore: Vec<Value>) -> Value {
    let mut out = Map::new();
    out.insert("active".to_owned(), Value::Bool(active));
    out.insert("shouldRestore".to_owned(), Value::Bool(should_restore));
    out.insert("restore".to_owned(), Value::Array(restore));
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn plan_revert_picks_earliest_assistant_snapshot_strictly_after_boundary() {
        let msgs = vec![
            json!({"sessionID": "ses_1", "id": "msg_1", "seq": 1, "type": "user"}),
            json!({"sessionID": "ses_1", "id": "msg_3", "seq": 10, "type": "assistant", "snapshot": {"start": "snap_late", "files": ["a.rs", "c.rs"]}}),
            json!({"sessionID": "ses_1", "id": "msg_2", "seq": 5, "type": "assistant", "snapshot": {"start": "snap_early", "files": ["a.rs", "b.rs"]}}),
            json!({"sessionID": "ses_2", "id": "msg_4", "seq": 2, "type": "assistant", "snapshot": {"start": "snap_other", "files": ["a.rs"]}}),
            json!({"sessionID": "ses_1", "id": "msg_5", "seq": 3, "type": "user", "snapshot": {"start": "snap_user", "files": ["u.rs"]}}),
        ];
        assert_eq!(
            plan_revert(msgs, "ses_1".into(), "msg_1".into()),
            Ok(json!({
                "ok": true,
                "boundarySeq": 1,
                "files": [
                    {"file": "a.rs", "snapshot": "snap_early"},
                    {"file": "b.rs", "snapshot": "snap_early"},
                    {"file": "c.rs", "snapshot": "snap_late"}
                ]
            }))
        );
    }

    #[test]
    fn plan_revert_reports_message_not_found() {
        let msgs = vec![json!({"sessionID": "ses_1", "id": "msg_1", "seq": 1, "type": "user"})];
        assert_eq!(
            plan_revert(msgs, "ses_1".into(), "msg_missing".into()),
            Ok(json!({
                "ok": false,
                "error": "MessageNotFoundError",
                "sessionID": "ses_1",
                "messageID": "msg_missing"
            }))
        );
    }

    #[test]
    fn stage_restore_merges_previous_revert_with_next_plan_and_honors_files_false() {
        let input = json!({
            "messages": [
                {"sessionID": "ses_1", "id": "msg_1", "seq": 1, "type": "user"},
                {"sessionID": "ses_1", "id": "msg_2", "seq": 2, "type": "assistant", "snapshot": {"start": "snap_1", "files": ["a.rs", "b.rs"]}},
                {"sessionID": "ses_1", "id": "msg_3", "seq": 3, "type": "assistant", "snapshot": {"start": "snap_2", "files": ["c.rs"]}}
            ],
            "sessionID": "ses_1",
            "messageID": "msg_2",
            "previousRevert": {"messageID": "msg_1", "snapshot": "snap_orig", "files": ["a.rs", "b.rs", "c.rs"]},
            "capturedSnapshot": "snap_ignored"
        });
        assert_eq!(
            build_stage_restore(input),
            Ok(json!({
                "ok": true,
                "boundarySeq": 2,
                "original": "snap_orig",
                "restore": [
                    {"file": "a.rs", "snapshot": "snap_orig"},
                    {"file": "b.rs", "snapshot": "snap_orig"},
                    {"file": "c.rs", "snapshot": "snap_2"}
                ],
                "diffPaths": ["c.rs"],
                "needsRestore": true,
                "needsDiff": true
            }))
        );

        let no_files = json!({
            "messages": [
                {"sessionID": "ses_1", "id": "msg_1", "seq": 1, "type": "user"},
                {"sessionID": "ses_1", "id": "msg_2", "seq": 2, "type": "assistant", "snapshot": {"start": "snap_1", "files": ["a.rs"]}}
            ],
            "sessionID": "ses_1",
            "messageID": "msg_1",
            "previousRevert": {"messageID": "msg_0", "snapshot": "snap_prev", "files": ["prev.rs"]},
            "files": false
        });
        assert_eq!(
            build_stage_restore(no_files),
            Ok(json!({
                "ok": true,
                "boundarySeq": 1,
                "original": "snap_prev",
                "restore": [{"file": "prev.rs", "snapshot": "snap_prev"}],
                "diffPaths": [],
                "needsRestore": true,
                "needsDiff": true
            }))
        );
    }

    #[test]
    fn clear_restore_deduplicates_files_and_handles_inactive_reverts() {
        assert_eq!(
            build_clear_restore(None),
            Ok(json!({"active": false, "shouldRestore": false, "restore": []}))
        );
        assert_eq!(
            build_clear_restore(Some(json!({"messageID": "msg_1"}))),
            Ok(json!({"active": true, "shouldRestore": false, "restore": []}))
        );
        assert_eq!(
            build_clear_restore(Some(json!({
                "messageID": "msg_1",
                "snapshot": "snap_orig",
                "files": ["old name.txt", "new name.txt", "old name.txt"]
            }))),
            Ok(json!({
                "active": true,
                "shouldRestore": true,
                "restore": [
                    {"file": "old name.txt", "snapshot": "snap_orig"},
                    {"file": "new name.txt", "snapshot": "snap_orig"}
                ]
            }))
        );
    }
}
