//! The Rust port of `packages/api/gateway/src/stream-protocol.ts`.


use serde::Deserialize;
use serde_json::{Map, Value};

use crate::js;

const NON_PLAIN_MARKERS: [&str; 8] = [
    "$undefined",
    "$num",
    "$bigint",
    "$date",
    "$bytes",
    "$buffer",
    "$map",
    "$set",
];

fn unwrap_plain_object(v: &Value) -> Option<&Map<String, Value>> {
    let o = v.as_object()?;
    if o.len() == 1 {
        if let Some(inner) = o.get("$object").and_then(Value::as_object) {
            return Some(inner);
        }
        if let Some(key) = o.keys().next()
            && (key == "$utf16" || NON_PLAIN_MARKERS.contains(&key.as_str()))
        {
            return None;
        }
    }
    Some(o)
}

fn is_js_string(v: &Value) -> bool {
    v.is_string() || js::string_units(v).is_some()
}

fn is_lossless_number(n: &serde_json::Number) -> bool {
    n.as_f64()
        .is_some_and(|f| f.is_finite() && !(f == 0.0 && f.is_sign_negative()))
}

fn is_remote_json_value(v: &Value) -> bool {
    match v {
        Value::Null | Value::Bool(_) | Value::String(_) => true,
        Value::Number(n) => is_lossless_number(n),
        Value::Array(items) => items.iter().all(is_remote_json_value),
        Value::Object(o) => {
            if o.len() == 1 {
                if let Some(inner) = o.get("$object").and_then(Value::as_object) {
                    return inner.values().all(is_remote_json_value);
                }
                if o.contains_key("$utf16") && js::string_units(v).is_some() {
                    return true;
                }
                if o.keys()
                    .next()
                    .is_some_and(|k| NON_PLAIN_MARKERS.contains(&k.as_str()))
                {
                    return false;
                }
            }
            o.values().all(is_remote_json_value)
        }
    }
}

fn is_parsed_json_lossless(v: &Value) -> bool {
    match v {
        Value::Null | Value::Bool(_) | Value::String(_) => true,
        Value::Number(n) => is_lossless_number(n),
        Value::Array(items) => items.iter().all(is_parsed_json_lossless),
        Value::Object(o) => o.values().all(is_parsed_json_lossless),
    }
}

fn js_to_string_units(v: &Value) -> Vec<u16> {
    if let Some(units) = js::string_units(v) {
        return units;
    }
    match v {
        Value::Null => "null".encode_utf16().collect(),
        Value::Bool(b) => (if *b { "true" } else { "false" }).encode_utf16().collect(),
        Value::Number(n) => js::number_to_string(n.as_f64().unwrap_or(f64::NAN))
            .encode_utf16()
            .collect(),
        Value::Array(items) => {
            let mut out = Vec::new();
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(b',' as u16);
                }
                if !item.is_null() && !js::is_undefined(item) {
                    out.extend(js_to_string_units(item));
                }
            }
            out
        }
        Value::Object(o) if o.len() == 1 => {
            if js::is_undefined(v) {
                "undefined".encode_utf16().collect()
            } else if let Some(f) = js::as_number(v) {
                js::number_to_string(f).encode_utf16().collect()
            } else if let Some(s) = o.get("$bigint").and_then(Value::as_str) {
                s.encode_utf16().collect()
            } else if o.contains_key("$map") {
                object_tag("Map")
            } else if o.contains_key("$set") {
                object_tag("Set")
            } else if let Some(bytes) = o.get("$bytes").and_then(Value::as_array) {
                let text = bytes
                    .iter()
                    .filter_map(Value::as_u64)
                    .map(|b| b.to_string())
                    .collect::<Vec<_>>()
                    .join(",");
                text.encode_utf16().collect()
            } else if let Some(bytes) = o.get("$buffer").and_then(Value::as_array) {
                let raw: Vec<u8> = bytes
                    .iter()
                    .filter_map(|x| x.as_u64().and_then(|n| u8::try_from(n).ok()))
                    .collect();
                String::from_utf8_lossy(&raw).encode_utf16().collect()
            } else if let Some(s) = o.get("$date").and_then(Value::as_str) {
                let text = if s == "Invalid" { "Invalid Date" } else { s };
                text.encode_utf16().collect()
            } else {
                object_tag("Object")
            }
        }
        _ => object_tag("Object"),
    }
}

fn object_tag(tag: &str) -> Vec<u16> {
    format!("[object {tag}]").encode_utf16().collect()
}

fn js_to_string_value(v: &Value) -> Value {
    if is_js_string(v) {
        return v.clone();
    }
    js::utf16_string(&js_to_string_units(v))
}

fn string_property(obj: Option<&Map<String, Value>>, key: &str) -> Option<Value> {
    obj?.get(key).filter(|v| is_js_string(v)).cloned()
}

fn exact_keys(map: &Map<String, Value>, expected: &[&str]) -> bool {
    map.len() == expected.len() && expected.iter().all(|k| map.contains_key(*k))
}

fn valid_id(v: Option<&Value>) -> bool {
    v.and_then(Value::as_str).is_some_and(|s| !s.is_empty())
}

fn parse_json_object(text: &str) -> Result<Map<String, Value>, String> {
    let mut de = serde_json::Deserializer::from_str(text);
    de.disable_recursion_limit();
    let value = Value::deserialize(&mut de)
        .and_then(|v| de.end().map(|()| v))
        .map_err(|_| "api gateway: Remote stream message is not JSON".to_string())?;
    match value {
        Value::Object(map) => Ok(map),
        _ => Err("api gateway: Remote stream message must be an object".into()),
    }
}

/// Port of `projectRemoteEventRejection` (`packages/api/gateway/src/stream-protocol.ts:181`).
pub fn project_remote_event_rejection(reason: Value) -> Result<Value, String> {
    let record = unwrap_plain_object(&reason);
    let name = string_property(record, "name").unwrap_or_else(|| Value::String("Error".into()));
    let message = string_property(record, "message").unwrap_or_else(|| js_to_string_value(&reason));
    let code = string_property(record, "code");
    let details = record
        .and_then(|o| o.get("details"))
        .filter(|d| !js::is_undefined(d) && is_remote_json_value(d))
        .cloned();
    let mut out = Map::new();
    out.insert("name".into(), name);
    out.insert("message".into(), message);
    if let Some(code) = code {
        out.insert("code".into(), code);
    }
    if let Some(details) = details {
        out.insert("details".into(), details);
    }
    Ok(Value::Object(out))
}

/// Port of `restoreRemoteEventRejection` (`packages/api/gateway/src/stream-protocol.ts:200`).
pub fn restore_remote_event_rejection(rejection: Value) -> Result<Value, String> {
    if rejection.is_null() {
        return Err("TypeError: Cannot read properties of null (reading 'message')".into());
    }
    if js::is_undefined(&rejection) {
        return Err("TypeError: Cannot read properties of undefined (reading 'message')".into());
    }
    let message = match unwrap_plain_object(&rejection).and_then(|o| o.get("message")) {
        Some(v) if !js::is_undefined(v) => js_to_string_value(v),
        _ => Value::String(String::new()),
    };
    let mut out = Map::new();
    out.insert("$error".into(), message);
    Ok(Value::Object(out))
}

/// Port of `parseRemoteStreamClientMessage` (`packages/api/gateway/src/stream-protocol.ts:265`).
pub fn parse_remote_stream_client_message(text: String) -> Result<Value, String> {
    let map = parse_json_object(&text)?;
    let kind = map.get("type").and_then(Value::as_str);
    let valid = match kind {
        Some("cancel" | "end") => {
            exact_keys(&map, &["type", "streamId"]) && valid_id(map.get("streamId"))
        }
        Some("item") => {
            (exact_keys(&map, &["type", "streamId"])
                || exact_keys(&map, &["type", "streamId", "value"]))
                && valid_id(map.get("streamId"))
                && map.get("value").is_none_or(is_parsed_json_lossless)
        }
        Some("open") => {
            exact_keys(&map, &["type", "streamId", "endpoint", "payload"])
                && valid_id(map.get("streamId"))
                && valid_id(map.get("endpoint"))
        }
        _ => false,
    };
    if valid {
        Ok(Value::Object(map))
    } else {
        Err("api gateway: invalid Remote stream client message".into())
    }
}

/// Port of `parseRemoteStreamServerMessage` (`packages/api/gateway/src/stream-protocol.ts:294`).
pub fn parse_remote_stream_server_message(text: String) -> Result<Value, String> {
    let map = parse_json_object(&text)?;
    let kind = map.get("type").and_then(Value::as_str);
    let valid = match kind {
        Some("item") => {
            (exact_keys(&map, &["type", "streamId"])
                || exact_keys(&map, &["type", "streamId", "value"]))
                && valid_id(map.get("streamId"))
        }
        Some("end") => exact_keys(&map, &["type", "streamId"]) && valid_id(map.get("streamId")),
        Some("error") => {
            exact_keys(&map, &["type", "streamId", "error"])
                && valid_id(map.get("streamId"))
                && map
                    .get("error")
                    .and_then(Value::as_object)
                    .is_some_and(|e| {
                        exact_keys(e, &["code", "message", "details"])
                            && e.get("code").is_some_and(Value::is_string)
                            && e.get("message").is_some_and(Value::is_string)
                            && e.get("details").is_some_and(Value::is_object)
                    })
        }
        _ => false,
    };
    if valid {
        Ok(Value::Object(map))
    } else {
        Err("api gateway: invalid Remote stream server message".into())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn projects_arbitrary_and_structured_rejections() {
        assert_eq!(
            project_remote_event_rejection(json!(["a", 1])),
            Ok(json!({ "name": "Error", "message": "a,1" }))
        );
        assert_eq!(
            project_remote_event_rejection(js::undefined()),
            Ok(json!({ "name": "Error", "message": "undefined" }))
        );
        assert_eq!(
            project_remote_event_rejection(json!({
                "name": "ApprovalError",
                "message": "declined",
                "code": "DECLINED",
                "details": { "retryable": false }
            })),
            Ok(json!({
                "name": "ApprovalError",
                "message": "declined",
                "code": "DECLINED",
                "details": { "retryable": false }
            }))
        );
        assert_eq!(
            project_remote_event_rejection(json!({
                "name": 1, "message": 2, "code": 3, "details": { "$bigint": "1" }
            })),
            Ok(json!({ "name": "Error", "message": "[object Object]" }))
        );
    }

    #[test]
    fn restores_rejection_error_marker() {
        assert_eq!(
            restore_remote_event_rejection(json!({ "name": "Err", "message": "offline" })),
            Ok(json!({ "$error": "offline" }))
        );
        assert_eq!(
            restore_remote_event_rejection(json!({})),
            Ok(json!({ "$error": "" }))
        );
        assert!(restore_remote_event_rejection(Value::Null).is_err());
    }

    #[test]
    fn parses_client_and_server_stream_messages() {
        assert!(
            parse_remote_stream_client_message(
                r#"{"type":"open","streamId":"s1","endpoint":"feed","payload":{"k":1}}"#.into()
            )
            .is_ok()
        );
        assert!(
            parse_remote_stream_client_message(
                r#"{"type":"item","streamId":"s1","value":-0}"#.into()
            )
            .is_err()
        );
        assert_eq!(
            parse_remote_stream_server_message("not json".into()),
            Err("api gateway: Remote stream message is not JSON".into())
        );
        assert_eq!(
            parse_remote_stream_server_message("[]".into()),
            Err("api gateway: Remote stream message must be an object".into())
        );
        assert!(parse_remote_stream_server_message(
            r#"{"type":"error","streamId":"s1","error":{"code":"x","message":"m","details":{}}}"#
                .into()
        )
        .is_ok());
        assert!(parse_remote_stream_server_message(
            r#"{"type":"error","streamId":"s1","error":{"code":"x","message":"m","details":[]}}"#
                .into()
        )
        .is_err());
    }
}
