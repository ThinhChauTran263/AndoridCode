//! Pure-Rust port of OpenCode form validation engine (`form.ts`).

#![forbid(unsafe_code)]

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use chrono::{DateTime, NaiveDate, NaiveDateTime};
use fancy_regex::Regex;
use serde_json::Value;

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
    if let Some(u) = js::string_units(v) {
        return !u.is_empty();
    }
    true
}

fn is_marker(v: &Value) -> bool {
    js::is_undefined(v) || js::as_number(v).is_some() || js::string_units(v).is_some()
}

fn undef() -> &'static Value {
    static U: OnceLock<Value> = OnceLock::new();
    U.get_or_init(js::undefined)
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
    if let Value::Array(arr) = obj
        && let Ok(idx) = key.parse::<usize>()
        && idx.to_string() == key
        && let Some(val) = arr.get(idx)
    {
        return Ok(val);
    }
    Ok(undef())
}

fn object_keys(obj: &Value) -> Result<Vec<String>, String> {
    if is_nullish(obj) {
        return Err("TypeError: Cannot convert undefined or null to object".to_owned());
    }
    if let Some(units) = js::string_units(obj) {
        return Ok((0..units.len()).map(|i| i.to_string()).collect());
    }
    if let Value::Array(arr) = obj {
        return Ok((0..arr.len()).map(|i| i.to_string()).collect());
    }
    if let Value::Object(map) = obj
        && !is_marker(obj)
    {
        return Ok(map.keys().cloned().collect());
    }
    Ok(Vec::new())
}

fn js_to_string(v: &Value) -> String {
    if js::is_undefined(v) {
        return "undefined".to_owned();
    }
    if v.is_null() {
        return "null".to_owned();
    }
    if let Some(b) = v.as_bool() {
        return if b { "true" } else { "false" }.to_owned();
    }
    if let Some(n) = js::as_number(v) {
        return js::number_to_string(n);
    }
    if let Some(s) = v.as_str() {
        return s.to_owned();
    }
    if let Some(units) = js::string_units(v) {
        return String::from_utf16_lossy(&units);
    }
    if let Value::Array(arr) = v {
        return arr
            .iter()
            .map(|item| {
                if is_nullish(item) {
                    String::new()
                } else {
                    js_to_string(item)
                }
            })
            .collect::<Vec<_>>()
            .join(",");
    }
    "[object Object]".to_owned()
}

fn js_strict_eq(a: &Value, b: &Value) -> bool {
    (js::is_undefined(a) && js::is_undefined(b))
        || (a.is_null() && b.is_null())
        || matches!((a.as_bool(), b.as_bool()), (Some(x), Some(y)) if x == y)
        || matches!((js::as_number(a), js::as_number(b)), (Some(x), Some(y)) if x == y)
        || matches!((js::string_units(a), js::string_units(b)), (Some(x), Some(y)) if x == y)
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

fn js_key(v: &Value) -> JsKey {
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
    } else if let Some(u) = js::string_units(v) {
        JsKey::Str(u)
    } else {
        JsKey::Other(serde_json::to_string(v).unwrap_or_default())
    }
}

fn is_js_ws(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'..='\u{000D}'
            | ' '
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
            | '\u{FEFF}'
    )
}

fn is_email(s: &str) -> bool {
    let Some((local, rest)) = s.split_once('@') else {
        return false;
    };
    if local.is_empty() || local.chars().any(is_js_ws) {
        return false;
    }
    if rest.contains('@') || rest.chars().any(is_js_ws) {
        return false;
    }
    let Some((domain, tld)) = rest.rsplit_once('.') else {
        return false;
    };
    !domain.is_empty() && !tld.is_empty()
}

fn can_parse_url(raw: &str) -> bool {
    let trimmed = raw.trim_matches(|c: char| (c as u32) <= 0x20);
    let cleaned: String = trimmed
        .chars()
        .filter(|&c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let Some((scheme, rest)) = cleaned.split_once(':') else {
        return false;
    };
    let mut sb = scheme.bytes();
    let Some(first) = sb.next() else {
        return false;
    };
    if !first.is_ascii_alphabetic()
        || !sb.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
    {
        return false;
    }
    let lower = scheme.to_ascii_lowercase();
    let special = matches!(
        lower.as_str(),
        "http" | "https" | "ws" | "wss" | "ftp" | "file"
    );
    if lower == "file" {
        let after = rest.trim_start_matches(['/', '\\']);
        if after.is_empty() || rest.starts_with("///") || rest.starts_with("\\\\\\") {
            return true;
        }
        let host = after.split(['/', '\\', '?', '#']).next().unwrap_or("");
        return valid_host(host, true);
    }
    if special {
        let after = rest.trim_start_matches(['/', '\\']);
        let authority = after.split(['/', '\\', '?', '#']).next().unwrap_or("");
        let hostport = authority
            .rsplit_once('@')
            .map(|(_, hp)| hp)
            .unwrap_or(authority);
        return !hostport.is_empty() && valid_hostport(hostport, true);
    }
    if let Some(after) = rest.strip_prefix("//") {
        let authority = after.split(['/', '?', '#']).next().unwrap_or("");
        let hostport = authority
            .rsplit_once('@')
            .map(|(_, hp)| hp)
            .unwrap_or(authority);
        return hostport.is_empty() || valid_hostport(hostport, false);
    }
    true
}

fn valid_hostport(hostport: &str, special: bool) -> bool {
    if hostport.starts_with('[') {
        let Some(end) = hostport.find(']') else {
            return false;
        };
        let host = &hostport[1..end];
        if host.parse::<std::net::Ipv6Addr>().is_err() {
            return false;
        }
        let tail = &hostport[end + 1..];
        return tail.is_empty() || valid_port(tail);
    }
    let (host, port_part) = match hostport.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (hostport, None),
    };
    if let Some(p) = port_part
        && !p.is_empty()
        && (!p.bytes().all(|b| b.is_ascii_digit()) || p.parse::<u16>().is_err())
    {
        return false;
    }
    valid_host(host, special)
}

fn valid_port(tail: &str) -> bool {
    let Some(p) = tail.strip_prefix(':') else {
        return false;
    };
    p.is_empty() || (p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok())
}

fn valid_host(host: &str, special: bool) -> bool {
    if special && host.is_empty() {
        return false;
    }
    let forbidden = if special {
        "\0\t\n\r #%/:<>?@[\\]^|"
    } else {
        "\0\t\n\r #/:<>?@[\\]^|"
    };
    !host.chars().any(|c| forbidden.contains(c))
}

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    if !b[0..4]
        .iter()
        .chain(&b[5..7])
        .chain(&b[8..10])
        .all(u8::is_ascii_digit)
    {
        return false;
    }
    let (Ok(y), Ok(m), Ok(d)) = (
        s[0..4].parse::<i32>(),
        s[5..7].parse::<u32>(),
        s[8..10].parse::<u32>(),
    ) else {
        return false;
    };
    NaiveDate::from_ymd_opt(y, m, d).is_some()
}

fn is_date_time(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() {
        return false;
    }
    if DateTime::parse_from_rfc3339(t).is_ok()
        || DateTime::parse_from_rfc2822(t).is_ok()
        || is_date(t)
    {
        return true;
    }
    if t.len() == 4 && t.bytes().all(|b| b.is_ascii_digit()) {
        return true;
    }
    if t.len() == 7 && t.as_bytes()[4] == b'-' {
        return t[0..4].parse::<i32>().is_ok()
            && t[5..7].parse::<u32>().is_ok_and(|m| (1..=12).contains(&m));
    }
    for fmt in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%d %H:%M",
        "%Y-%m-%d %H:%M:%S%.f %z",
        "%Y-%m-%dT%H:%M:%S%.f%#z",
        "%Y-%m-%dT%H:%M%#z",
    ] {
        if NaiveDateTime::parse_from_str(t, fmt).is_ok() || DateTime::parse_from_str(t, fmt).is_ok()
        {
            return true;
        }
    }
    false
}

fn matches_when(when: &Value, value: &Value) -> Result<bool, String> {
    if js::is_undefined(value) {
        return Ok(false);
    }
    let when_val = get_prop(when, "value")?;
    let hit = if let Value::Array(arr) = value {
        arr.iter().any(|item| js_strict_eq(item, when_val))
    } else {
        js_strict_eq(value, when_val)
    };
    let op = get_prop(when, "op")?;
    Ok(if op.as_str() == Some("eq") { hit } else { !hit })
}

/// Port of `isActive` (`form-engine.ts`).
pub fn is_active(field: serde_json::Value, answer: serde_json::Value) -> Result<bool, String> {
    is_active_ref(&field, &answer)
}

fn is_active_ref(field: &Value, answer: &Value) -> Result<bool, String> {
    let when = get_prop(field, "when")?;
    if !is_truthy(when) {
        return Ok(true);
    }
    let Value::Array(list) = when else {
        return Err("TypeError: field.when.every is not a function".to_owned());
    };
    for item in list {
        let key_val = get_prop(item, "key")?;
        let ans_val = get_prop(answer, &js_to_string(key_val))?;
        if !matches_when(item, ans_val)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn option_matches(options: &Value, needle: &Value) -> Result<bool, String> {
    if is_nullish(options) {
        return Ok(false);
    }
    let Value::Array(arr) = options else {
        return Err("TypeError: options.some is not a function".to_owned());
    };
    for opt in arr {
        if js_strict_eq(get_prop(opt, "value")?, needle) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn validate_when(when: &Value, target: &Value) -> Result<Option<&'static str>, String> {
    let ttype = get_prop(target, "type")?;
    let wval = get_prop(when, "value")?;
    if ttype.as_str() == Some("boolean") {
        return Ok(
            (wval.as_bool().is_none()).then_some("Form field condition value must be a boolean")
        );
    }
    if matches!(ttype.as_str(), Some("number" | "integer")) {
        return Ok((js::as_number(wval).is_none())
            .then_some("Form field condition value must be a number"));
    }
    if js::string_units(wval).is_none() {
        return Ok(Some("Form field condition value must be a string"));
    }
    let custom = is_truthy(get_prop(target, "custom")?);
    let options = get_prop(target, "options")?;
    let closed = if ttype.as_str() == Some("multiselect") {
        !custom
    } else {
        !js::is_undefined(options) && !custom
    };
    if closed && !option_matches(options, wval)? {
        return Ok(Some(
            "Form field condition value must be one of the field's options",
        ));
    }
    Ok(None)
}

/// Port of `validateFields` (`form-engine.ts`).
pub fn validate_fields(fields: serde_json::Value) -> Result<Option<String>, String> {
    if is_nullish(&fields) {
        return Err("TypeError: Cannot read properties of null (reading 'length')".to_owned());
    }
    let items: Vec<Value> = match &fields {
        Value::Array(arr) => {
            if arr.is_empty() {
                return Ok(Some("Form must have at least one field".to_owned()));
            }
            arr.clone()
        }
        _ => {
            if let Some(units) = js::string_units(&fields) {
                if units.is_empty() {
                    return Ok(Some("Form must have at least one field".to_owned()));
                }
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
                out
            } else {
                if get_prop(&fields, "length").ok().and_then(js::as_number) == Some(0.0) {
                    return Ok(Some("Form must have at least one field".to_owned()));
                }
                return Err("TypeError: fields is not iterable".to_owned());
            }
        }
    };
    let mut earlier: HashMap<JsKey, &Value> = HashMap::new();
    let mut keys: HashSet<JsKey> = HashSet::new();
    for field in &items {
        let key_val = get_prop(field, "key")?;
        let k = js_key(key_val);
        let key_str = js_to_string(key_val);
        if keys.contains(&k) {
            return Ok(Some(format!("Duplicate form field key: {key_str}")));
        }
        keys.insert(k.clone());
        if get_prop(field, "type")?.as_str() == Some("external") {
            continue;
        }
        let when_val = get_prop(field, "when")?;
        if !is_nullish(when_val) {
            let Value::Array(when_list) = when_val else {
                return Err("TypeError: field.when is not iterable".to_owned());
            };
            for when in when_list {
                let wkey_val = get_prop(when, "key")?;
                let wk = js_key(wkey_val);
                let wkey_str = js_to_string(wkey_val);
                let Some(&target) = earlier.get(&wk) else {
                    return Ok(Some(format!(
                        "Form field condition must reference an earlier field: {key_str} -> {wkey_str}"
                    )));
                };
                if let Some(msg) = validate_when(when, target)? {
                    return Ok(Some(format!("{msg}: {key_str} -> {wkey_str}")));
                }
            }
        }
        earlier.insert(k, field);
    }
    Ok(None)
}

fn validate_field(field: &Value, value: &Value) -> Result<Option<String>, String> {
    let ftype = get_prop(field, "type")?.as_str().unwrap_or("");
    let key = js_to_string(get_prop(field, "key")?);
    let required = is_truthy(get_prop(field, "required")?);

    match ftype {
        "string" => {
            let Some(units) = js::string_units(value) else {
                return Ok(Some(format!("Expected string for form field: {key}")));
            };
            let len = units.len() as f64;
            if required && units.is_empty() {
                return Ok(Some(format!("Missing required form field: {key}")));
            }
            let min_len = get_prop(field, "minLength")?;
            if !js::is_undefined(min_len) && js::as_number(min_len).is_some_and(|m| len < m) {
                return Ok(Some(format!("Form field is too short: {key}")));
            }
            let max_len = get_prop(field, "maxLength")?;
            if !js::is_undefined(max_len) && js::as_number(max_len).is_some_and(|m| len > m) {
                return Ok(Some(format!("Form field is too long: {key}")));
            }
            let text = String::from_utf16_lossy(&units);
            let pattern = get_prop(field, "pattern")?;
            if !js::is_undefined(pattern) {
                let pat = js_to_string(pattern);
                match Regex::new(&pat) {
                    Ok(re) => {
                        if !re.is_match(&text).unwrap_or(false) {
                            return Ok(Some(format!("Form field does not match pattern: {key}")));
                        }
                    }
                    Err(_) => return Ok(Some(format!("Form field has invalid pattern: {key}"))),
                }
            }
            let format = get_prop(field, "format")?.as_str();
            if format == Some("email") && !is_email(&text) {
                return Ok(Some(format!("Expected email for form field: {key}")));
            }
            if format == Some("uri") && !can_parse_url(&text) {
                return Ok(Some(format!("Expected URI for form field: {key}")));
            }
            if format == Some("date") && !is_date(&text) {
                return Ok(Some(format!("Expected date for form field: {key}")));
            }
            if format == Some("date-time") && !is_date_time(&text) {
                return Ok(Some(format!("Expected date-time for form field: {key}")));
            }
            let options = get_prop(field, "options")?;
            let custom = is_truthy(get_prop(field, "custom")?);
            if is_truthy(options) && !custom && !option_matches(options, value)? {
                return Ok(Some(format!("Invalid option for form field: {key}")));
            }
            Ok(None)
        }
        "number" | "integer" => {
            let Some(n) = js::as_number(value).filter(|x| x.is_finite()) else {
                return Ok(Some(format!("Expected number for form field: {key}")));
            };
            if ftype == "integer" && n.fract() != 0.0 {
                return Ok(Some(format!("Expected integer for form field: {key}")));
            }
            let min = get_prop(field, "minimum")?;
            if !js::is_undefined(min) && js::as_number(min).is_some_and(|m| n < m) {
                return Ok(Some(format!("Form field is too small: {key}")));
            }
            let max = get_prop(field, "maximum")?;
            if !js::is_undefined(max) && js::as_number(max).is_some_and(|m| n > m) {
                return Ok(Some(format!("Form field is too large: {key}")));
            }
            Ok(None)
        }
        "boolean" => Ok(value
            .as_bool()
            .is_none()
            .then(|| format!("Expected boolean for form field: {key}"))),
        "multiselect" => {
            let Value::Array(items) = value else {
                return Ok(Some(format!("Expected string array for form field: {key}")));
            };
            if !items.iter().all(|item| js::string_units(item).is_some()) {
                return Ok(Some(format!("Expected string array for form field: {key}")));
            }
            let len = items.len() as f64;
            if required && items.is_empty() {
                return Ok(Some(format!("Missing required form field: {key}")));
            }
            let min_items = get_prop(field, "minItems")?;
            if !js::is_undefined(min_items) && js::as_number(min_items).is_some_and(|m| len < m) {
                return Ok(Some(format!("Too few selections for form field: {key}")));
            }
            let max_items = get_prop(field, "maxItems")?;
            if !js::is_undefined(max_items) && js::as_number(max_items).is_some_and(|m| len > m) {
                return Ok(Some(format!("Too many selections for form field: {key}")));
            }
            let custom = is_truthy(get_prop(field, "custom")?);
            if !custom {
                let options = get_prop(field, "options")?;
                for item in items {
                    if !option_matches(options, item)? {
                        return Ok(Some(format!("Invalid option for form field: {key}")));
                    }
                }
            }
            Ok(None)
        }
        _ => Ok(None),
    }
}

/// Port of `validateAnswer` (`form-engine.ts`).
pub fn validate_answer(
    form: Vec<serde_json::Value>,
    answer: serde_json::Value,
) -> Result<Option<String>, String> {
    let mut fields: HashMap<JsKey, &Value> = HashMap::new();
    for field in &form {
        let key_val = get_prop(field, "key")?;
        fields.insert(js_key(key_val), field);
    }
    for key in object_keys(&answer)? {
        let k = JsKey::Str(key.encode_utf16().collect());
        if !fields.contains_key(&k) {
            return Ok(Some(format!("Unknown form field: {key}")));
        }
    }
    for field in &form {
        let key_val = get_prop(field, "key")?;
        let key_str = js_to_string(key_val);
        let value = get_prop(&answer, &key_str)?;
        if get_prop(field, "type")?.as_str() == Some("external") {
            if value.as_bool() != Some(true) {
                return Ok(Some(format!(
                    "External form field must be acknowledged: {key_str}"
                )));
            }
            continue;
        }
        let active = is_active_ref(field, &answer)?;
        if js::is_undefined(value) {
            if is_truthy(get_prop(field, "required")?) && active {
                return Ok(Some(format!("Missing required form field: {key_str}")));
            }
            continue;
        }
        if !active {
            return Ok(Some(format!("Form field is not active: {key_str}")));
        }
        if let Some(msg) = validate_field(field, value)? {
            return Ok(Some(msg));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn validate_fields_rejects_empty_duplicate_and_invalid_when_references() {
        assert_eq!(
            validate_fields(json!([])),
            Ok(Some("Form must have at least one field".into()))
        );
        assert_eq!(
            validate_fields(json!([
                {"key": "a", "type": "external", "url": "https://example.com"},
                {"key": "a", "type": "string"}
            ])),
            Ok(Some("Duplicate form field key: a".into()))
        );
        assert_eq!(
            validate_fields(json!([
                {"key": "b", "type": "string", "when": [{"key": "missing", "op": "eq", "value": "x"}]}
            ])),
            Ok(Some(
                "Form field condition must reference an earlier field: b -> missing".into()
            ))
        );
        assert_eq!(
            validate_fields(json!([
                {"key": "a", "type": "boolean"},
                {"key": "b", "type": "string", "when": [{"key": "a", "op": "eq", "value": "yes"}]}
            ])),
            Ok(Some(
                "Form field condition value must be a boolean: b -> a".into()
            ))
        );
        assert_eq!(
            validate_fields(json!([
                {"key": "a", "type": "string", "options": [{"value": "x", "label": "X"}]},
                {"key": "b", "type": "string", "when": [{"key": "a", "op": "eq", "value": "y"}]}
            ])),
            Ok(Some(
                "Form field condition value must be one of the field's options: b -> a".into()
            ))
        );
        assert_eq!(
            validate_fields(json!([
                {"key": "a", "type": "string", "options": [{"value": "x", "label": "X"}], "custom": true},
                {"key": "b", "type": "string", "when": [{"key": "a", "op": "eq", "value": "y"}]}
            ])),
            Ok(None)
        );
    }

    #[test]
    fn validate_answer_enforces_conditional_when_cascades_and_formats() {
        let conditional = vec![
            json!({"key": "confirm", "type": "boolean", "required": true}),
            json!({"key": "reason", "type": "string", "required": true, "when": [{"key": "confirm", "op": "eq", "value": false}]}),
        ];
        assert_eq!(
            validate_answer(conditional.clone(), json!({"confirm": true, "reason": "x"})),
            Ok(Some("Form field is not active: reason".into()))
        );
        assert_eq!(
            validate_answer(conditional.clone(), json!({"confirm": false})),
            Ok(Some("Missing required form field: reason".into()))
        );
        assert_eq!(
            validate_answer(conditional, json!({"confirm": false, "reason": "not ready"})),
            Ok(None)
        );

        let formats = vec![
            json!({"key": "email", "type": "string", "format": "email"}),
            json!({"key": "uri", "type": "string", "format": "uri"}),
            json!({"key": "date", "type": "string", "format": "date"}),
            json!({"key": "dt", "type": "string", "format": "date-time"}),
            json!({"key": "port", "type": "integer", "minimum": 1, "maximum": 65535}),
        ];
        assert_eq!(
            validate_answer(
                formats.clone(),
                json!({
                    "email": "user@example.com",
                    "uri": "mailto:user@example.com",
                    "date": "2024-02-29",
                    "dt": "2024-02-29T12:34:56.789Z",
                    "port": 8080
                })
            ),
            Ok(None)
        );
        assert_eq!(
            validate_answer(formats.clone(), json!({"uri": "relative/path"})),
            Ok(Some("Expected URI for form field: uri".into()))
        );
        assert_eq!(
            validate_answer(formats.clone(), json!({"date": "2023-02-29"})),
            Ok(Some("Expected date for form field: date".into()))
        );
        assert_eq!(
            validate_answer(formats, json!({"port": 1.5})),
            Ok(Some("Expected integer for form field: port".into()))
        );
    }

    #[test]
    fn validate_answer_handles_multiselect_external_and_cascading_inactivity() {
        let fields = vec![
            json!({"key": "setup", "type": "external", "url": "https://example.com/setup"}),
            json!({"key": "langs", "type": "multiselect", "options": [{"value": "go", "label": "Go"}, {"value": "rs", "label": "Rust"}]}),
            json!({"key": "note", "type": "string", "required": true, "when": [{"key": "langs", "op": "neq", "value": "go"}]}),
        ];
        assert_eq!(
            validate_answer(fields.clone(), json!({"langs": ["rs"]})),
            Ok(Some("External form field must be acknowledged: setup".into()))
        );
        assert_eq!(
            validate_answer(fields.clone(), json!({"setup": true, "langs": ["rs"]})),
            Ok(Some("Missing required form field: note".into()))
        );
        assert_eq!(
            validate_answer(fields, json!({"setup": true, "langs": ["go"]})),
            Ok(None)
        );
    }
}
