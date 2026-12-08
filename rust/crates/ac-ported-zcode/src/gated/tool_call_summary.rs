//! The Rust port of `packages/shared/src/tool-call-summary.ts`.


use serde_json::{Map, Value};

use crate::gated::js;

const BEFORE_KEYS: [&str; 4] = ["old_string", "oldString", "oldText", "before"];
const AFTER_KEYS: [&str; 5] = ["new_string", "newString", "newText", "after", "content"];
const SUMMARY_KEYS: [&str; 5] = ["command", "path", "file_path", "filePath", "prompt"];

fn is_marker_object(o: &Map<String, Value>) -> bool {
    o.len() == 1
        && o.keys().next().is_some_and(|k| {
            matches!(
                k.as_str(),
                "$undefined"
                    | "$utf16"
                    | "$num"
                    | "$bigint"
                    | "$date"
                    | "$bytes"
                    | "$buffer"
                    | "$map"
                    | "$set"
                    | "$object"
            )
        })
}

fn as_plain_object(v: &Value) -> Option<&Map<String, Value>> {
    v.as_object().filter(|o| !is_marker_object(o))
}

fn is_js_whitespace(u: u16) -> bool {
    matches!(
        u,
        0x0009..=0x000D
            | 0x0020
            | 0x00A0
            | 0x1680
            | 0x2000..=0x200A
            | 0x2028
            | 0x2029
            | 0x202F
            | 0x205F
            | 0x3000
            | 0xFEFF
    )
}

fn normalize_display_text(units: &[u16]) -> Vec<u16> {
    let start = units
        .iter()
        .position(|&u| !is_js_whitespace(u))
        .unwrap_or(units.len());
    let end = units
        .iter()
        .rposition(|&u| !is_js_whitespace(u))
        .map_or(start, |i| i + 1);
    let mut out = Vec::with_capacity(end.saturating_sub(start));
    let mut in_ws = false;
    for &u in &units[start..end] {
        if is_js_whitespace(u) {
            if !in_ws {
                out.push(0x0020);
                in_ws = true;
            }
        } else {
            out.push(u);
            in_ws = false;
        }
    }
    out
}

fn count_lines(units: &[u16]) -> usize {
    if units.is_empty() {
        return 0;
    }
    let mut count = 1 + units.iter().filter(|&&u| u == 10).count();
    if units.last() == Some(&10) {
        count -= 1;
    }
    count
}

fn value_to_utf16(v: &Value) -> Vec<u16> {
    if let Some(units) = js::string_units(v) {
        return units;
    }
    if js::is_undefined(v) {
        return "undefined".encode_utf16().collect();
    }
    if let Some(n) = js::as_number(v) {
        return js::number_to_string(n).encode_utf16().collect();
    }
    match v {
        Value::Null => "null".encode_utf16().collect(),
        Value::Bool(b) => (if *b { "true" } else { "false" }).encode_utf16().collect(),
        Value::Array(items) => {
            let mut out = Vec::new();
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(u16::from(b','));
                }
                if !item.is_null() && !js::is_undefined(item) {
                    out.extend(value_to_utf16(item));
                }
            }
            out
        }
        Value::Object(o) => {
            if o.len() == 1
                && let Some(s) = o.get("$bigint").and_then(Value::as_str)
            {
                return s.encode_utf16().collect();
            }
            "[object Object]".encode_utf16().collect()
        }
        Value::Number(_) | Value::String(_) => Vec::new(),
    }
}

fn is_truthy(v: &Value) -> bool {
    if v.is_null() || js::is_undefined(v) {
        return false;
    }
    if let Some(n) = js::as_number(v) {
        return n != 0.0 && !n.is_nan();
    }
    if let Some(units) = js::string_units(v) {
        return !units.is_empty();
    }
    match v {
        Value::Bool(b) => *b,
        Value::Object(o) => {
            if o.len() == 1
                && let Some(s) = o.get("$bigint").and_then(Value::as_str)
            {
                return s != "0";
            }
            true
        }
        _ => true,
    }
}

fn contains_ascii_ci(haystack: &[u16], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| {
        w.iter()
            .zip(needle)
            .all(|(&u, &b)| u < 128 && (u as u8).to_ascii_lowercase() == b)
    })
}

fn read_first_string_field(obj: &Map<String, Value>, keys: &[&str]) -> Option<Vec<u16>> {
    for key in keys {
        if let Some(units) = obj.get(*key).and_then(js::string_units) {
            return Some(units);
        }
    }
    None
}

fn read_before_after_pair(obj: &Map<String, Value>) -> Option<(Vec<u16>, Vec<u16>)> {
    let before = read_first_string_field(obj, &BEFORE_KEYS)?;
    let after = read_first_string_field(obj, &AFTER_KEYS)?;
    Some((before, after))
}

fn extract_before_after_text(source: &Value) -> Option<(Vec<u16>, Vec<u16>)> {
    let obj = as_plain_object(source)?;
    if let Some(pair) = read_before_after_pair(obj) {
        return Some(pair);
    }
    if let Some(file_diff) = obj
        .get("metadata")
        .and_then(as_plain_object)
        .and_then(|m| m.get("filediff"))
        .and_then(as_plain_object)
        && let Some(pair) = read_before_after_pair(file_diff)
    {
        return Some(pair);
    }
    if let Some(blocks) = obj.get("content").and_then(Value::as_array) {
        for block in blocks {
            if let Some(block_obj) = as_plain_object(block)
                && let Some(pair) = read_before_after_pair(block_obj)
            {
                return Some(pair);
            }
        }
    }
    None
}

fn get_change_stat(kind: &Value, input: &Value, output: &Value, raw: &Value) -> Value {
    let kind_units = value_to_utf16(kind);
    let matches_kind = contains_ascii_ci(&kind_units, b"edit")
        || contains_ascii_ci(&kind_units, b"patch")
        || contains_ascii_ci(&kind_units, b"replace");
    if !matches_kind {
        return js::undefined();
    }
    let Some((before, after)) = extract_before_after_text(input)
        .or_else(|| extract_before_after_text(output))
        .or_else(|| extract_before_after_text(raw))
    else {
        return js::undefined();
    };
    let removed = count_lines(&before);
    let added = count_lines(&after);
    if added == 0 && removed == 0 {
        return js::undefined();
    }
    let mut stat = Map::new();
    stat.insert("added".into(), js::number(added as f64));
    stat.insert("removed".into(), js::number(removed as f64));
    Value::Object(stat)
}

fn get_input_summary(input: &Value) -> Value {
    if let Some(units) = js::string_units(input) {
        let summary = normalize_display_text(&units);
        return if summary.is_empty() {
            js::undefined()
        } else {
            js::utf16_string(&summary)
        };
    }
    let Some(obj) = as_plain_object(input) else {
        return js::undefined();
    };
    for key in SUMMARY_KEYS {
        let Some(units) = obj.get(key).and_then(js::string_units) else {
            continue;
        };
        let summary = normalize_display_text(&units);
        if !summary.is_empty() {
            return js::utf16_string(&summary);
        }
    }
    js::undefined()
}

/// Port of `isCompactToolCallRunningState` (`packages/shared/src/tool-call-summary.ts:189`).
pub fn is_compact_tool_call_running_state(state: serde_json::Value) -> Result<bool, String> {
    Ok(matches!(
        state.as_str(),
        Some("input-streaming" | "input-available")
    ))
}

/// Port of `isCompactToolCallFinishedState` (`packages/shared/src/tool-call-summary.ts:193`).
pub fn is_compact_tool_call_finished_state(state: serde_json::Value) -> Result<bool, String> {
    Ok(matches!(
        state.as_str(),
        Some("output-available" | "output-error" | "output-denied")
    ))
}

/// Port of `getCompactToolCallStatusMessageId` (`packages/shared/src/tool-call-summary.ts:197`).
pub fn get_compact_tool_call_status_message_id(
    state: serde_json::Value,
    raw_status: serde_json::Value,
) -> Result<String, String> {
    if raw_status.as_str() == Some("stopped") {
        return Ok("chat.toolCall.status.stopped".to_string());
    }
    let key = String::from_utf16_lossy(&value_to_utf16(&state));
    let id = match key.as_str() {
        "input-streaming" => "chat.toolCall.status.pending",
        "input-available" => "chat.toolCall.status.running",
        "output-available" => "chat.toolCall.status.completed",
        "output-error" => "chat.toolCall.status.failed",
        "output-denied" => "chat.toolCall.status.denied",
        _ => "chat.toolCall.status.pending",
    };
    Ok(id.to_string())
}

/// Port of `getCompactToolCallSummary` (`packages/shared/src/tool-call-summary.ts:207`).
pub fn get_compact_tool_call_summary(arg0: serde_json::Value) -> Result<serde_json::Value, String> {
    if arg0.is_null() {
        return Err(
            "TypeError: Cannot destructure property 'title' of 'arg0' as it is null.".into(),
        );
    }
    if js::is_undefined(&arg0) {
        return Err(
            "TypeError: Cannot destructure property 'title' of 'arg0' as it is undefined.".into(),
        );
    }
    let undef = js::undefined();
    let obj = as_plain_object(&arg0);
    let field = |k: &str| obj.and_then(|m| m.get(k)).unwrap_or(&undef);
    let title = field("title");
    let kind = field("kind");
    let input = field("input");
    let output = field("output");
    let raw = field("raw");

    let change_stat = get_change_stat(kind, input, output, raw);
    let primary_text = if !is_truthy(title) {
        Value::String("tool".into())
    } else if let Some(units) = js::string_units(title) {
        let normalized = normalize_display_text(&units);
        if normalized.is_empty() {
            Value::String("tool".into())
        } else {
            js::utf16_string(&normalized)
        }
    } else {
        return Err("TypeError: value.trim is not a function".into());
    };
    let secondary_text = get_input_summary(input);

    let mut out = Map::new();
    out.insert("primaryText".into(), primary_text);
    out.insert("secondaryText".into(), secondary_text);
    out.insert("changeStat".into(), change_stat);
    Ok(Value::Object(out))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn running_and_finished_states() {
        assert_eq!(
            is_compact_tool_call_running_state(json!("input-streaming")),
            Ok(true)
        );
        assert_eq!(
            is_compact_tool_call_running_state(json!("input-available")),
            Ok(true)
        );
        assert_eq!(
            is_compact_tool_call_running_state(json!("output-available")),
            Ok(false)
        );
        assert_eq!(
            is_compact_tool_call_finished_state(json!("output-available")),
            Ok(true)
        );
        assert_eq!(
            is_compact_tool_call_finished_state(json!("output-error")),
            Ok(true)
        );
        assert_eq!(
            is_compact_tool_call_finished_state(json!("output-denied")),
            Ok(true)
        );
        assert_eq!(
            is_compact_tool_call_finished_state(json!("input-available")),
            Ok(false)
        );
    }

    #[test]
    fn status_message_ids() {
        assert_eq!(
            get_compact_tool_call_status_message_id(json!("input-available"), json!("stopped")),
            Ok("chat.toolCall.status.stopped".to_string())
        );
        assert_eq!(
            get_compact_tool_call_status_message_id(json!("output-available"), js::undefined()),
            Ok("chat.toolCall.status.completed".to_string())
        );
        assert_eq!(
            get_compact_tool_call_status_message_id(json!("unknown"), js::undefined()),
            Ok("chat.toolCall.status.pending".to_string())
        );
    }

    #[test]
    fn summary_extracts_nested_diff_and_normalizes_whitespace() {
        let res = get_compact_tool_call_summary(json!({
            "title": " \u{FEFF}Edit\t\n File ",
            "kind": "Multi-Edit",
            "input": { "command": "   ", "file_path": "  src/\nmain.rs  " },
            "output": { "metadata": { "filediff": { "before": "a\nb\n", "after": "x\ny\nz" } } }
        }))
        .unwrap_or(Value::Null);
        assert_eq!(res["primaryText"], json!("Edit File"));
        assert_eq!(res["secondaryText"], json!("src/ main.rs"));
        assert_eq!(res["changeStat"], json!({ "added": 3, "removed": 2 }));
    }

    #[test]
    fn summary_preserves_nel_and_counts_content_blocks() {
        let res = get_compact_tool_call_summary(json!({
            "title": "\u{0085}keep\u{0085}",
            "kind": "patch",
            "input": "  hello \u{00A0} world ",
            "raw": { "content": [null, { "oldText": "", "content": "one\n" }] }
        }))
        .unwrap_or(Value::Null);
        assert_eq!(res["primaryText"], json!("\u{0085}keep\u{0085}"));
        assert_eq!(res["secondaryText"], json!("hello world"));
        assert_eq!(res["changeStat"], json!({ "added": 1, "removed": 0 }));
    }

    #[test]
    fn summary_throws_on_null_or_non_string_truthy_title() {
        assert!(get_compact_tool_call_summary(Value::Null).is_err());
        assert!(get_compact_tool_call_summary(js::undefined()).is_err());
        assert!(get_compact_tool_call_summary(json!({ "title": 42, "kind": "read" })).is_err());
        let ok = get_compact_tool_call_summary(json!({ "title": 0, "kind": "read" }))
            .unwrap_or(Value::Null);
        assert_eq!(ok["primaryText"], json!("tool"));
    }
}
