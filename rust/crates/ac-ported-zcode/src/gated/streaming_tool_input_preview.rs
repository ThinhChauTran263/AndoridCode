//! The Rust port of `packages/shared/src/streaming-tool-input-preview.ts`.


use serde_json::{Map, Value};

use crate::gated::{js, utf16};

const EAGER_DELTA_COUNT: f64 = 1.0;
const ACTIVE_MIN_INTERVAL_MS: f64 = 750.0;
const ACTIVE_MIN_RAW_GROWTH: f64 = 8.0 * 1024.0;
const FILE_MIN_INTERVAL_MS: f64 = 1_000.0;

const PARTIAL_KEYS: &str = "file_path filePath path target_path targetPath filename file \
content new_string newString new_text newText old_string oldString old_text oldText command \
description title pattern replacement plan name script";


fn js_now() -> f64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_millis() as f64)
}

fn is_marker(o: &Map<String, Value>) -> bool {
    const M: &str = "$undefined $utf16 $num $bigint $date $bytes $buffer $map $set $object";
    o.len() == 1
        && o.keys()
            .next()
            .is_some_and(|k| M.split(' ').any(|m| m == k))
}

fn as_obj(v: &Value) -> Option<&Map<String, Value>> {
    let o = v.as_object()?;
    if o.len() == 1
        && let Some(inner) = o.get("$object").and_then(Value::as_object)
    {
        return Some(inner);
    }
    (!is_marker(o)).then_some(o)
}

fn is_js_ws(u: u16) -> bool {
    const WS: [u16; 11] = [
        0x20, 0xA0, 0x1680, 0x2028, 0x2029, 0x202F, 0x205F, 0x3000, 0xFEFF, 0x09, 0x0D,
    ];
    (0x0009..=0x000D).contains(&u) || (0x2000..=0x200A).contains(&u) || WS.contains(&u)
}

fn trim_js_ws(u: &[u16]) -> &[u16] {
    let s = u.iter().position(|&c| !is_js_ws(c)).unwrap_or(u.len());
    let e = u.iter().rposition(|&c| !is_js_ws(c)).map_or(s, |i| i + 1);
    &u[s..e]
}

fn hex_val(u: u16) -> Option<u16> {
    match u {
        0x30..=0x39 => Some(u - 0x30),
        0x41..=0x46 => Some(u - 0x41 + 10),
        0x61..=0x66 => Some(u - 0x61 + 10),
        _ => None,
    }
}

fn to_utf16(v: &Value) -> Vec<u16> {
    if let Some(u) = js::string_units(v) {
        return u;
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
                    out.extend(to_utf16(item));
                }
            }
            out
        }
        Value::Object(o)
            if o.len() == 1
                && let Some(s) = o.get("$bigint").and_then(Value::as_str) =>
        {
            s.encode_utf16().collect()
        }
        _ => "[object Object]".encode_utf16().collect(),
    }
}

fn str_to_num(units: &[u16]) -> f64 {
    let trimmed = trim_js_ws(units);
    if trimmed.is_empty() {
        return 0.0;
    }
    if trimmed.iter().any(|&u| u >= 128) {
        return f64::NAN;
    }
    let s: String = trimmed.iter().map(|&u| u as u8 as char).collect();
    let inf = js::number_to_string(f64::INFINITY);
    if s == inf || s.strip_prefix('+') == Some(inf.as_str()) {
        return f64::INFINITY;
    }
    if s.strip_prefix('-') == Some(inf.as_str()) {
        return f64::NEG_INFINITY;
    }
    for (p1, p2, r) in [("0x", "0X", 16), ("0b", "0B", 2), ("0o", "0O", 8)] {
        if let Some(rest) = s.strip_prefix(p1).or_else(|| s.strip_prefix(p2)) {
            return u128::from_str_radix(rest, r).map_or(f64::NAN, |n| n as f64);
        }
    }
    let ok = s
        .bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-'));
    if ok {
        s.parse::<f64>().unwrap_or(f64::NAN)
    } else {
        f64::NAN
    }
}

fn to_num(v: &Value) -> f64 {
    if v.is_null() {
        0.0
    } else if js::is_undefined(v) {
        f64::NAN
    } else if let Some(n) = js::as_number(v) {
        n
    } else if let Some(u) = js::string_units(v) {
        str_to_num(&u)
    } else if let Some(b) = v.as_bool() {
        f64::from(u8::from(b))
    } else if v.is_array() {
        str_to_num(&to_utf16(v))
    } else {
        f64::NAN
    }
}

fn js_length(v: &Value) -> Result<Value, String> {
    if v.is_null() || js::is_undefined(v) {
        return Err("TypeError: Cannot read properties of nullish (reading 'length')".into());
    }
    if let Some(u) = js::string_units(v) {
        return Ok(js::number(u.len() as f64));
    }
    if let Some(a) = v.as_array() {
        return Ok(js::number(a.len() as f64));
    }
    if let Some(o) = v.as_object()
        && o.len() == 1
        && let Some(a) = o
            .get("$bytes")
            .or_else(|| o.get("$buffer"))
            .and_then(Value::as_array)
    {
        return Ok(js::number(a.len() as f64));
    }
    Ok(as_obj(v)
        .and_then(|p| p.get("length").cloned())
        .unwrap_or_else(js::undefined))
}

fn parse_json_str(units: &[u16]) -> Option<Vec<u16>> {
    if units.first() != Some(&0x22) {
        return None;
    }
    let (mut i, mut out) = (1, Vec::new());
    while let Some(&u) = units.get(i) {
        i += 1;
        if u == 0x22 {
            return (i == units.len()).then_some(out);
        }
        if u < 0x20 {
            return None;
        }
        if u != 0x5C {
            out.push(u);
            continue;
        }
        let esc = *units.get(i)?;
        i += 1;
        let c = match esc {
            0x22 | 0x5C | 0x2F => esc,
            0x62 => 0x08,
            0x66 => 0x0C,
            0x6E => 0x0A,
            0x72 => 0x0D,
            0x74 => 0x09,
            0x75 => {
                let h = |k| hex_val(*units.get(k)?);
                let code = (h(i)? << 12) | (h(i + 1)? << 8) | (h(i + 2)? << 4) | h(i + 3)?;
                i += 4;
                code
            }
            _ => return None,
        };
        out.push(c);
    }
    None
}

fn parse_complete_json(units: &[u16]) -> Option<Value> {
    let is_ws = |&u: &u16| matches!(u, 0x20 | 0x09 | 0x0A | 0x0D);
    let s = units.iter().position(|u| !is_ws(u)).unwrap_or(units.len());
    let e = units.iter().rposition(|u| !is_ws(u)).map_or(s, |i| i + 1);
    let trimmed = &units[s..e];
    if trimmed.first() == Some(&0x22) {
        return parse_json_str(trimmed).map(|u| js::utf16_string(&u));
    }
    let text = String::from_utf16(trimmed).ok()?;
    if text == "-0" {
        return Some(js::number(-0.0));
    }
    let mut de = serde_json::Deserializer::from_str(&text);
    de.disable_recursion_limit();
    if let Ok(val) = <Value as serde::Deserialize>::deserialize(&mut de)
        && de.end().is_ok()
    {
        return Some(val);
    }
    let b = text.as_bytes();
    let u = b.strip_prefix(b"-").unwrap_or(b);
    let num_ok = matches!(u.first(), Some(b'0'..=b'9'))
        && !(u.first() == Some(&b'0') && u.get(1).is_some_and(u8::is_ascii_digit))
        && !text.ends_with('.')
        && !text.contains(".e")
        && !text.contains(".E")
        && b.iter()
            .all(|c| c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.' | b'e' | b'E'));
    num_ok
        .then(|| text.parse::<f64>().ok().map(js::number))
        .flatten()
}

fn trim_dangling_escape(mut units: Vec<u16>) -> Vec<u16> {
    let hex_tail = units
        .iter()
        .rev()
        .take_while(|&&u| hex_val(u).is_some())
        .count();
    let len = units.len();
    if hex_tail <= 3
        && len >= hex_tail + 2
        && units[len - hex_tail - 2] == 0x5C
        && units[len - hex_tail - 1] == 0x75
    {
        units.truncate(len - hex_tail - 2);
    }
    if units.last() == Some(&0x5C) {
        units.pop();
    }
    units
}

fn replace_esc(units: &[u16], second: u16, rep: u16) -> Vec<u16> {
    let mut out = Vec::with_capacity(units.len());
    let mut i = 0;
    while i < units.len() {
        if units[i] == 0x5C && units.get(i + 1) == Some(&second) {
            out.push(rep);
            i += 2;
        } else {
            out.push(units[i]);
            i += 1;
        }
    }
    out
}

fn decode_segment(encoded: Vec<u16>, closed: bool) -> Value {
    let norm = if closed {
        encoded
    } else {
        trim_dangling_escape(encoded)
    };
    let mut wrapped = Vec::with_capacity(norm.len() + 2);
    wrapped.push(0x22);
    wrapped.extend_from_slice(&norm);
    wrapped.push(0x22);
    if let Some(u) = parse_json_str(&wrapped) {
        return js::utf16_string(&u);
    }
    let mut best = norm;
    for (e, r) in [
        (b'n', b'\n'),
        (b'r', b'\r'),
        (b't', b'\t'),
        (b'"', b'"'),
        (b'\\', b'\\'),
    ] {
        best = replace_esc(&best, u16::from(e), u16::from(r));
    }
    js::utf16_string(&best)
}

fn read_partial_field(raw: &[u16], key: &str) -> Option<Value> {
    let mut pat = Vec::with_capacity(key.len() + 2);
    pat.push(0x22);
    pat.extend(key.bytes().map(u16::from));
    pat.push(0x22);
    let (mut pos, mut start) = (0, None);
    while let Some(idx) = utf16::index_of(raw, &pat, pos) {
        let mut j = idx + pat.len();
        while raw.get(j).is_some_and(|&u| is_js_ws(u)) {
            j += 1;
        }
        if raw.get(j) == Some(&0x3A) {
            j += 1;
            while raw.get(j).is_some_and(|&u| is_js_ws(u)) {
                j += 1;
            }
            if raw.get(j) == Some(&0x22) {
                start = Some(j + 1);
                break;
            }
        }
        pos = idx + 1;
    }
    let (mut encoded, mut escaped, mut closed) = (Vec::new(), false, false);
    for &u in &raw[start?..] {
        if escaped {
            encoded.extend_from_slice(&[0x5C, u]);
            escaped = false;
        } else if u == 0x5C {
            escaped = true;
        } else if u == 0x22 {
            closed = true;
            break;
        } else {
            encoded.push(u);
        }
    }
    if escaped {
        encoded.push(0x5C);
    }
    Some(decode_segment(encoded, closed))
}

fn is_file_tool(tool_name: &Value) -> Result<bool, String> {
    if tool_name.is_null() || js::is_undefined(tool_name) {
        return Ok(false);
    }
    let Some(units) = js::string_units(tool_name) else {
        return Err("TypeError: toolName?.trim is not a function".into());
    };
    let t = trim_js_ws(&units);
    let eq = |s: &[u8]| {
        t.len() == s.len()
            && t.iter()
                .zip(s)
                .all(|(&u, &b)| u < 128 && (u as u8).to_ascii_lowercase() == b)
    };
    Ok(eq(b"write") || eq(b"edit"))
}

fn add_one_js(lhs: &Value) -> Result<Value, String> {
    if lhs.is_null() || js::is_undefined(lhs) {
        return Ok(js::number(1.0));
    }
    if let Some(mut u) = js::string_units(lhs) {
        u.push(u16::from(b'1'));
        return Ok(js::utf16_string(&u));
    }
    if let Some(n) = js::as_number(lhs) {
        return Ok(js::number(n + 1.0));
    }
    if let Some(b) = lhs.as_bool() {
        return Ok(js::number(f64::from(u8::from(b)) + 1.0));
    }
    if lhs
        .as_object()
        .is_some_and(|o| o.len() == 1 && o.contains_key("$bigint"))
    {
        return Err("TypeError: Cannot mix BigInt and other types".into());
    }
    let mut u = to_utf16(lhs);
    u.push(u16::from(b'1'));
    Ok(js::utf16_string(&u))
}

/// Port of `appendZCodeStreamingToolInputDelta` (`packages/shared/src/streaming-tool-input-preview.ts:54`).
pub fn append_z_code_streaming_tool_input_delta(
    state: serde_json::Value,
    delta: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let mut out = Map::new();
    if let Some(plain) = as_obj(&state) {
        out.extend(plain.iter().map(|(k, v)| (k.clone(), v.clone())));
    } else if let Some(items) = state.as_array() {
        out.extend(
            items
                .iter()
                .enumerate()
                .map(|(i, x)| (i.to_string(), x.clone())),
        );
    } else if let Some(units) = js::string_units(&state) {
        out.extend(
            units
                .iter()
                .enumerate()
                .map(|(i, &u)| (i.to_string(), js::utf16_string(&[u]))),
        );
    } else if let Some(o) = state.as_object()
        && o.len() == 1
        && let Some(bytes) = o
            .get("$bytes")
            .or_else(|| o.get("$buffer"))
            .and_then(Value::as_array)
    {
        out.extend(
            bytes
                .iter()
                .enumerate()
                .map(|(i, b)| (i.to_string(), b.clone())),
        );
    }
    let undef = js::undefined();
    let obj = as_obj(&state);
    let delta_count = add_one_js(obj.and_then(|o| o.get("deltaCount")).unwrap_or(&undef))?;
    let prev_raw = obj.and_then(|o| o.get("rawInput")).unwrap_or(&undef);
    let mut raw = if prev_raw.is_null() || js::is_undefined(prev_raw) {
        Vec::new()
    } else {
        to_utf16(prev_raw)
    };
    raw.extend(to_utf16(&delta));
    out.insert("deltaCount".into(), delta_count);
    out.insert("rawInput".into(), js::utf16_string(&raw));
    Ok(Value::Object(out))
}

/// Port of `buildZCodeStreamingToolInputPreview` (`packages/shared/src/streaming-tool-input-preview.ts:65`).
pub fn build_z_code_streaming_tool_input_preview(
    raw_input: serde_json::Value,
    complete_input: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let (complete, input) = if !js::is_undefined(&complete_input) {
        (true, complete_input)
    } else {
        let raw_units = to_utf16(&raw_input);
        match parse_complete_json(&raw_units) {
            Some(parsed) => (true, parsed),
            None => {
                let mut preview = Map::new();
                for key in PARTIAL_KEYS.split(' ') {
                    if let Some(v) = read_partial_field(&raw_units, key) {
                        preview.insert(key.to_string(), v);
                    }
                }
                (false, Value::Object(preview))
            }
        }
    };
    let mut out = Map::new();
    out.insert("complete".into(), Value::Bool(complete));
    out.insert("input".into(), input);
    out.insert("rawInput".into(), raw_input);
    Ok(Value::Object(out))
}

/// Port of `shouldMaterializeZCodeStreamingToolInputPreview` (`packages/shared/src/streaming-tool-input-preview.ts:93`).
pub fn should_materialize_z_code_streaming_tool_input_preview(
    state: serde_json::Value,
    options: serde_json::Value,
) -> Result<bool, String> {
    if options.is_null() {
        return Err("TypeError: Cannot read properties of null (reading 'mode')".into());
    }
    let undef = js::undefined();
    let opt = (!js::is_undefined(&options))
        .then(|| as_obj(&options))
        .flatten();
    let opt_f = |k: &str| opt.and_then(|o| o.get(k)).unwrap_or(&undef);
    if opt_f("mode").as_str() == Some("background-summary") {
        return Ok(false);
    }
    if state.is_null() || js::is_undefined(&state) {
        return Err("TypeError: Cannot read properties of nullish (reading 'deltaCount')".into());
    }
    let st = as_obj(&state);
    let st_num = |k: &str| {
        let v = st.and_then(|o| o.get(k)).unwrap_or(&undef);
        if v.is_null() || js::is_undefined(v) {
            0.0
        } else {
            to_num(v)
        }
    };
    if st_num("deltaCount") <= EAGER_DELTA_COUNT {
        return Ok(true);
    }
    let last_at = st_num("lastPreviewAt");
    let opt_now = opt_f("now");
    let read_now = || {
        if opt_now.is_null() || js::is_undefined(opt_now) {
            js_now()
        } else {
            to_num(opt_now)
        }
    };
    if is_file_tool(opt_f("toolName"))? {
        return Ok(read_now() - last_at >= FILE_MIN_INTERVAL_MS);
    }
    let raw_len = to_num(&js_length(
        st.and_then(|o| o.get("rawInput")).unwrap_or(&undef),
    )?);
    if raw_len - st_num("lastPreviewRawInputLength") >= ACTIVE_MIN_RAW_GROWTH {
        return Ok(true);
    }
    let elapsed = read_now() - last_at >= ACTIVE_MIN_INTERVAL_MS;
    Ok(elapsed && raw_len <= ACTIVE_MIN_RAW_GROWTH)
}

/// Port of `isZCodeFileStreamingToolInputPreviewTool` (`packages/shared/src/streaming-tool-input-preview.ts:133`).
pub fn is_z_code_file_streaming_tool_input_preview_tool(
    tool_name: serde_json::Value,
) -> Result<bool, String> {
    is_file_tool(&tool_name)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn appends_deltas_and_preserves_fields() {
        let s = append_z_code_streaming_tool_input_delta(js::undefined(), json!("{"))
            .unwrap_or(Value::Null);
        assert_eq!(s, json!({ "deltaCount": 1, "rawInput": "{" }));
        let s2 = append_z_code_streaming_tool_input_delta(
            json!({ "rawInput": "a", "lastPreviewAt": 100, "deltaCount": 2 }),
            json!("bc"),
        )
        .unwrap_or(Value::Null);
        assert_eq!(
            s2,
            json!({ "rawInput": "abc", "lastPreviewAt": 100, "deltaCount": 3 })
        );
    }

    #[test]
    fn builds_complete_and_partial_previews() {
        assert_eq!(
            build_z_code_streaming_tool_input_preview(json!("bad"), Value::Null)
                .unwrap_or(Value::Null),
            json!({ "complete": true, "input": null, "rawInput": "bad" })
        );
        assert_eq!(
            build_z_code_streaming_tool_input_preview(json!("-0"), js::undefined())
                .unwrap_or(Value::Null)["input"],
            json!({ "$num": "-0" })
        );
        assert_eq!(
            build_z_code_streaming_tool_input_preview(json!("1e400"), js::undefined())
                .unwrap_or(Value::Null)["input"],
            json!({ "$num": "Infinity" })
        );
        assert_eq!(
            build_z_code_streaming_tool_input_preview(json!("\"\\uD800\""), js::undefined())
                .unwrap_or(Value::Null)["input"],
            json!({ "$utf16": [0xD800] })
        );
        let p = build_z_code_streaming_tool_input_preview(
            json!("{\"path\":\"src/a.ts\",\"content\":\"line1\\nline2\\u00"),
            js::undefined(),
        )
        .unwrap_or(Value::Null);
        assert_eq!(
            p["input"],
            json!({ "path": "src/a.ts", "content": "line1\nline2" })
        );
    }

    #[test]
    fn handles_dangling_and_best_effort_escapes() {
        let p = build_z_code_streaming_tool_input_preview(
            json!("{\"script\":\"a\\nb\\x\\t\\\""),
            js::undefined(),
        )
        .unwrap_or(Value::Null);
        assert_eq!(p["input"]["script"], json!("a\nb\\x\t\""));
        let b = build_z_code_streaming_tool_input_preview(
            json!("{\"plan\":\"hello\\\\"),
            js::undefined(),
        )
        .unwrap_or(Value::Null);
        assert_eq!(b["input"]["plan"], json!("hello\\"));
    }

    #[test]
    fn evaluates_thresholds_and_marks_materialized() {
        assert_eq!(
            should_materialize_z_code_streaming_tool_input_preview(
                json!({ "rawInput": "", "deltaCount": 2, "lastPreviewAt": 1000 }),
                json!({ "toolName": " \u{FEFF}Write ", "now": 1999 })
            ),
            Ok(false)
        );
        assert_eq!(
            should_materialize_z_code_streaming_tool_input_preview(
                json!({ "rawInput": "😀".repeat(4096), "deltaCount": 5, "lastPreviewAt": 1000 }),
                json!({ "now": 1100 })
            ),
            Ok(true)
        );
    }
}
