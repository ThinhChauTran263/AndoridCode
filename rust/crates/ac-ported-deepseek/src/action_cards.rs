//! Pure-Rust port of DeepSeek Harness `action-cards`
//! (`packages/interaction/action-cards/src/{fence,projection,types}.ts`).

#![forbid(unsafe_code)]

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::js;

/// Language of a fenced block that offers an action card.
pub const ACTION_CARD_FENCE: &str = "action-card";

const NON_PLAIN: [&str; 9] = [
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

fn is_js_ws(c: char) -> bool {
    matches!(
        c,
        '\t'..='\r' | ' ' | '\u{00A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}'
            | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}' | '\u{FEFF}'
    )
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
            .is_some_and(|k| NON_PLAIN.contains(&k.as_str()))
        {
            return None;
        }
    }
    Some(map)
}

fn is_nullish(v: &Value) -> bool {
    v.is_null() || js::is_undefined(v)
}

fn is_nonempty_js_string(v: &Value) -> bool {
    match v {
        Value::String(s) => !s.is_empty(),
        _ => js::string_units(v).is_some_and(|u| !u.is_empty()),
    }
}

fn is_zod_json(v: &Value) -> bool {
    match v {
        Value::Null | Value::Bool(_) | Value::String(_) => true,
        Value::Number(n) => n.as_f64().is_some_and(f64::is_finite),
        Value::Array(arr) => arr.iter().all(is_zod_json),
        Value::Object(map) => {
            if map.len() == 1 {
                if let Some(inner) = map.get("$object").and_then(Value::as_object) {
                    return inner.values().all(is_zod_json);
                }
                if (map.contains_key("$utf16") && js::string_units(v).is_some())
                    || map.get("$num").and_then(Value::as_str) == Some("-0")
                {
                    return true;
                }
                if map
                    .keys()
                    .next()
                    .is_some_and(|k| NON_PLAIN.contains(&k.as_str()))
                {
                    return false;
                }
            }
            map.values().all(is_zod_json)
        }
    }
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

fn prop_val(v: &Value, prop: &str) -> Result<Value, String> {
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
            let t = s.trim_matches(is_js_ws);
            if t.is_empty() {
                0.0
            } else {
                t.parse::<f64>().unwrap_or(f64::NAN)
            }
        }
        _ => f64::NAN,
    }
}

fn js_truthy(v: Option<&Value>) -> bool {
    let Some(v) = v else { return false };
    if is_nullish(v) {
        return false;
    }
    if let Some(b) = v.as_bool() {
        return b;
    }
    if let Some(n) = js::as_number(v) {
        return n != 0.0 && !n.is_nan();
    }
    v.as_str().is_none_or(|s| !s.is_empty())
}

fn js_strict_eq(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (
        a.filter(|v| !js::is_undefined(v)),
        b.filter(|v| !js::is_undefined(v)),
    ) {
        (None, None) => true,
        (Some(x), Some(y)) => match (js::as_number(x), js::as_number(y)) {
            (Some(nx), Some(ny)) => nx == ny,
            _ => x == y,
        },
        _ => false,
    }
}

fn js_key(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".into(),
        Value::Bool(b) => if *b { "true" } else { "false" }.into(),
        _ if js::is_undefined(v) => "undefined".into(),
        _ => js::as_number(v)
            .map(js::number_to_string)
            .unwrap_or_else(|| "[object Object]".into()),
    }
}

struct OpenFence {
    ch: u8,
    marker_len: usize,
    closing_indent: usize,
    width: usize,
    content: Option<Vec<String>>,
}

fn opened_fence(line: &str) -> Option<OpenFence> {
    let bytes = line.as_bytes();
    let indent = bytes.iter().take(3).take_while(|&&b| b == b' ').count();
    let (mut pos, mut item_len) = (indent, 0usize);
    if pos < bytes.len() {
        let m_end = if matches!(bytes[pos], b'-' | b'+' | b'*') {
            Some(pos + 1)
        } else if bytes[pos].is_ascii_digit() {
            let d = bytes[pos..]
                .iter()
                .take(9)
                .take_while(|b| b.is_ascii_digit())
                .count();
            (pos + d < bytes.len() && matches!(bytes[pos + d], b'.' | b')')).then_some(pos + d + 1)
        } else {
            None
        };
        if let Some(end) = m_end {
            let sp = bytes[end..]
                .iter()
                .take(4)
                .take_while(|&&b| b == b' ')
                .count();
            if sp >= 1 && end + sp < bytes.len() && matches!(bytes[end + sp], b'`' | b'~') {
                item_len = end + sp - pos;
                pos = end + sp;
            }
        }
    }
    let &ch = bytes.get(pos).filter(|&&b| matches!(b, b'`' | b'~'))?;
    let marker_len = bytes[pos..].iter().take_while(|&&b| b == ch).count();
    if marker_len < 3 {
        return None;
    }
    let info = &line[pos + marker_len..];
    if ch == b'`' && info.contains('`') {
        return None;
    }
    let trimmed = info.trim_matches(is_js_ws);
    let lang_end = trimmed
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
        .unwrap_or(trimmed.len());
    let width = indent + item_len;
    Some(OpenFence {
        ch,
        marker_len,
        closing_indent: (if item_len == 0 { 0 } else { width }) + 3,
        width,
        content: (trimmed[..lang_end].eq_ignore_ascii_case(ACTION_CARD_FENCE)).then(Vec::new),
    })
}

fn is_closing_fence(line: &str, f: &OpenFence) -> bool {
    let bytes = line.as_bytes();
    let sp = bytes
        .iter()
        .take(f.closing_indent)
        .take_while(|&&b| b == b' ')
        .count();
    let rest = &bytes[sp..];
    let run = rest.iter().take_while(|&&b| b == f.ch).count();
    run >= f.marker_len && rest[run..].iter().all(|&b| b == b' ' || b == b'\t')
}

/// Port of `actionCardFences` (`fence.ts:51`).
pub fn action_card_fences(text: String) -> Result<Vec<String>, String> {
    let bytes = text.as_bytes();
    let mut lines = Vec::new();
    let mut start = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'\n' {
            let end = if i > start && bytes[i - 1] == b'\r' {
                i - 1
            } else {
                i
            };
            lines.push(&text[start..end]);
            start = i + 1;
        }
    }
    lines.push(&text[start..]);

    let mut found = Vec::new();
    let mut fence: Option<OpenFence> = None;
    for line in lines {
        if let Some(open) = fence.as_mut() {
            if is_closing_fence(line, open) {
                if let Some(c) = open.content.take() {
                    found.push(c.join("\n"));
                }
                fence = None;
            } else if let Some(c) = open.content.as_mut() {
                let drop = line
                    .as_bytes()
                    .iter()
                    .take(open.width)
                    .take_while(|&&b| b == b' ')
                    .count();
                c.push(line[drop..].to_string());
            }
        } else {
            fence = opened_fence(line);
        }
    }
    if let Some(mut open) = fence
        && let Some(c) = open.content.take()
    {
        found.push(c.join("\n"));
    }
    Ok(found)
}

fn parse_card_fields(raw: &str) -> Option<(String, String, String, Value)> {
    let mut de = serde_json::Deserializer::from_str(raw);
    de.disable_recursion_limit();
    let val = Value::deserialize(&mut de)
        .and_then(|v| de.end().map(|()| v))
        .ok()?;
    let obj = val.as_object()?;
    let action = obj.get("action")?.as_str().filter(|s| !s.is_empty())?;
    let title = obj
        .get("title")?
        .as_str()
        .map(|s| s.trim_matches(is_js_ws))
        .filter(|s| !s.is_empty())?;
    let brief = obj
        .get("brief")?
        .as_str()
        .map(|s| s.trim_matches(is_js_ws))
        .filter(|s| !s.is_empty())?;
    let details = obj.get("details").filter(|d| d.is_object())?;
    Some((action.into(), title.into(), brief.into(), details.clone()))
}

fn apply_decision(state: Value, data: &Value, seq: Value) -> Result<Value, String> {
    let Some(obj) = as_plain_object(data) else {
        return Ok(state);
    };
    for (k, v) in obj {
        if !matches!(k.as_str(), "cardId" | "action" | "phase" | "data") {
            return Ok(state);
        }
        if k == "data"
            && !js::is_undefined(v)
            && !as_plain_object(v).is_some_and(|m| m.values().all(is_zod_json))
        {
            return Ok(state);
        }
    }
    let (Some(card_id), Some(action), Some(phase)) = (
        obj.get("cardId").filter(|v| is_nonempty_js_string(v)),
        obj.get("action").filter(|v| is_nonempty_js_string(v)),
        obj.get("phase").filter(|v| is_nonempty_js_string(v)),
    ) else {
        return Ok(state);
    };
    let Some(card_key) = card_id.as_str().map(str::to_owned) else {
        return Ok(state);
    };
    let mut dec = Map::new();
    dec.insert("cardId".into(), card_id.clone());
    dec.insert("action".into(), action.clone());
    dec.insert("phase".into(), phase.clone());
    if let Some(d) = obj.get("data") {
        dec.insert(
            "data".into(),
            if js::is_undefined(d) {
                js::undefined()
            } else {
                d.clone()
            },
        );
    }

    let view = prop_val(&state, "view")?;
    let mut view_map = as_plain_object(&view).cloned().unwrap_or_default();
    let decs_val = prop_val(&view, "decisions")?;
    let mut decs = as_plain_object(&decs_val).cloned().unwrap_or_default();
    decs.insert(card_key.clone(), Value::Object(dec));
    view_map.insert("decisions".into(), Value::Object(decs));

    let pending_val = prop_val(&state, "pendingStatus")?;
    let mut pending = as_plain_object(&pending_val).cloned().unwrap_or_default();
    pending.insert(card_key, seq);

    let mut out = as_plain_object(&state).cloned().unwrap_or_default();
    out.insert("view".into(), Value::Object(view_map));
    out.insert("pendingStatus".into(), Value::Object(pending));
    Ok(Value::Object(out))
}

/// Port of `actionCardProjection.init` (`projection.ts:101`).
pub fn action_card_projection_init(
    header: Value,
    inherited_event_count: f64,
) -> Result<Value, String> {
    let offers = read_prop(&header, "origin")?.and_then(Value::as_str) != Some("subagent");
    let mut view = Map::new();
    view.insert("proposals".into(), Value::Object(Map::new()));
    view.insert("decisions".into(), Value::Object(Map::new()));
    let mut out = Map::new();
    out.insert(
        "inheritedEventCount".into(),
        js::number(inherited_event_count),
    );
    out.insert("offers".into(), Value::Bool(offers));
    out.insert("view".into(), Value::Object(view));
    out.insert("admittedTurn".into(), Value::Null);
    out.insert("pendingStatus".into(), Value::Object(Map::new()));
    Ok(Value::Object(out))
}

/// Port of `actionCardProjection.apply` (`projection.ts:104`).
pub fn action_card_projection_apply(state: Value, event: Value) -> Result<Value, String> {
    let seq_val = prop_val(&event, "seq")?;
    if js_to_f64(Some(&seq_val)) < js_to_f64(read_prop(&state, "inheritedEventCount")?) {
        return Ok(state);
    }
    match read_prop(&event, "type")?.and_then(Value::as_str) {
        Some("user/message") => {
            let data = prop_val(&event, "data")?;
            let source = prop_val(&data, "source")?;
            if read_prop(&source, "kind")?.and_then(Value::as_str) != Some("action-cards") {
                return Ok(state);
            }
            let through = js_to_f64(read_prop(&source, "through")?);
            let pending_val = prop_val(&state, "pendingStatus")?;
            if is_nullish(&pending_val) {
                return Err("TypeError: Cannot convert undefined or null to object".into());
            }
            let mut filtered = Map::new();
            if let Some(pmap) = as_plain_object(&pending_val) {
                for (k, v) in pmap {
                    if js_to_f64(Some(v)) > through {
                        filtered.insert(k.clone(), v.clone());
                    }
                }
            }
            let mut out = as_plain_object(&state).cloned().unwrap_or_default();
            out.insert("pendingStatus".into(), Value::Object(filtered));
            Ok(Value::Object(out))
        }
        Some("assistant/message") => {
            let data = prop_val(&event, "data")?;
            let turn = prop_val(&data, "turn")?;
            let message = prop_val(&data, "message")?;
            let interrupted = read_prop(&data, "interrupted")?;
            if !js_truthy(read_prop(&state, "offers")?)
                || interrupted == Some(&Value::Bool(true))
                || js_strict_eq(read_prop(&state, "admittedTurn")?, Some(&turn))
            {
                return Ok(state);
            }
            let content = read_prop(&message, "content")?
                .and_then(Value::as_array)
                .ok_or_else(|| "TypeError: message.content is not iterable".to_string())?;
            let mut found = None;
            'blocks: for block in content {
                if read_prop(block, "type")?.and_then(Value::as_str) != Some("text") {
                    continue;
                }
                let text = match read_prop(block, "text")? {
                    None => "",
                    Some(v) if is_nullish(v) => "",
                    Some(Value::String(s)) => s.as_str(),
                    Some(_) => return Err("TypeError: text.split is not a function".into()),
                };
                for fence in action_card_fences(text.to_string())? {
                    if let Some(fields) = parse_card_fields(&fence) {
                        found = Some(fields);
                        break 'blocks;
                    }
                }
            }
            let Some((action, title, brief, details)) = found else {
                return Ok(state);
            };
            let card_id = prop_val(&message, "id")?;
            let key = js_key(&card_id);
            let mut prop = Map::new();
            prop.insert("cardId".into(), card_id);
            prop.insert("turn".into(), turn.clone());
            prop.insert("action".into(), Value::String(action));
            prop.insert("title".into(), Value::String(title));
            prop.insert("brief".into(), Value::String(brief));
            prop.insert("details".into(), details);

            let view = prop_val(&state, "view")?;
            let mut view_map = as_plain_object(&view).cloned().unwrap_or_default();
            let props_val = prop_val(&view, "proposals")?;
            let mut props = as_plain_object(&props_val).cloned().unwrap_or_default();
            props.insert(key, Value::Object(prop));
            view_map.insert("proposals".into(), Value::Object(props));

            let mut out = as_plain_object(&state).cloned().unwrap_or_default();
            out.insert("admittedTurn".into(), turn);
            out.insert("view".into(), Value::Object(view_map));
            Ok(Value::Object(out))
        }
        Some("action-cards/decision") => {
            let data = prop_val(&event, "data")?;
            apply_decision(state, &data, seq_val)
        }
        Some("plugin:action-cards/decision")
            if read_prop(&event, "ignorable")? == Some(&Value::Bool(true)) =>
        {
            let data = prop_val(&event, "data")?;
            apply_decision(state, &data, seq_val)
        }
        _ => Ok(state),
    }
}

/// Convenience fold over a sequence of Session events (`projection.ts`).
pub fn action_card_projection_fold(
    header: Value,
    inherited_event_count: f64,
    events: Value,
) -> Result<Value, String> {
    let mut state = action_card_projection_init(header, inherited_event_count)?;
    match events {
        Value::Array(arr) => {
            for event in arr {
                state = action_card_projection_apply(state, event)?;
            }
        }
        Value::String(s) => {
            for ch in s.chars() {
                state = action_card_projection_apply(state, Value::String(ch.to_string()))?;
            }
        }
        _ => return Err("TypeError: events is not iterable".into()),
    }
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_fences_with_list_indent_and_nesting() {
        assert_eq!(
            action_card_fences("Answer.\n\n```action-card\n{\"a\":1}\n```\n".into()),
            Ok(vec!["{\"a\":1}".into()])
        );
        assert_eq!(
            action_card_fences("10. ```action-card\n    {\"c\":3}\n       ```\nafter".into()),
            Ok(vec!["{\"c\":3}".into()])
        );
        assert_eq!(
            action_card_fences("````md\n```action-card\n{\"e\":5}\n```\n````".into()),
            Ok(vec![])
        );
    }

    #[test]
    fn folds_proposals_decisions_legacy_and_acks() {
        let events = json!([
            {"type": "assistant/message", "seq": 0, "data": {"turn": 1, "message": {"id": "m1", "content": [{"type": "text", "text": "```action-card\n{\"action\":\"act\",\"title\":\"  Card  \",\"brief\":\"  Desc  \",\"details\":{\"k\":1}}\n```"}]}}},
            {"type": "action-cards/decision", "seq": 2, "data": {"cardId": "m1", "action": "act", "phase": "creating", "data": {"ok": true}}},
            {"type": "plugin:action-cards/decision", "seq": 3, "ignorable": true, "data": {"cardId": "old", "action": "act", "phase": "dismissed"}},
            {"type": "user/message", "seq": 4, "data": {"source": {"kind": "action-cards", "through": 2}}}
        ]);
        let state = action_card_projection_fold(json!({}), 0.0, events);
        assert_eq!(
            state.as_ref().map(|s| &s["pendingStatus"]),
            Ok(&json!({"old": 3}))
        );
        assert_eq!(
            state.map(|s| s["view"]["proposals"]["m1"]["title"].clone()),
            Ok(json!("Card"))
        );
    }

    #[test]
    fn skips_subagent_and_inherited_events() {
        let sub = action_card_projection_fold(
            json!({"origin": "subagent"}),
            0.0,
            json!([{"type": "assistant/message", "seq": 0, "data": {"turn": 1, "message": {"id": "m1", "content": [{"type": "text", "text": "```action-card\n{\"action\":\"a\",\"title\":\"T\",\"brief\":\"B\",\"details\":{}}\n```"}]}}}]),
        );
        assert_eq!(sub.map(|s| s["offers"].clone()), Ok(json!(false)));
    }
}
