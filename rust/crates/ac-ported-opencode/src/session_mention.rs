//! The Rust port of `packages/util/src/session-mention.ts`.


use serde_json::{Value, json};

fn is_js_ws(c: char) -> bool {
    (c.is_whitespace() && c != '\u{0085}') || c == '\u{FEFF}'
}

fn is_id(b: &[u8]) -> bool {
    b.len() == 30 && b.starts_with(b"ses_") && b[4..].iter().all(u8::is_ascii_alphanumeric)
}

fn js_str(v: &Value, in_arr: bool) -> String {
    if let Some(x) = crate::js::as_number(v) {
        return crate::js::number_to_string(x);
    }
    match v {
        Value::Null => if in_arr { "" } else { "null" }.into(),
        Value::Bool(b) => b.to_string(),
        Value::String(s) => s.clone(),
        Value::Array(xs) => {
            let parts: Vec<String> = xs.iter().map(|x| js_str(x, true)).collect();
            parts.join(",")
        }
        _ if crate::js::is_undefined(v) => if in_arr { "" } else { "undefined" }.into(),
        Value::Object(o) if o.len() == 1 && o.contains_key("$bigint") => {
            o["$bigint"].as_str().unwrap_or_default().into()
        }
        _ => "[object Object]".into(),
    }
}

/// Port of `sessionMentions` (`packages/util/src/session-mention.ts:6`).
pub fn session_mentions(text: String) -> Result<Value, String> {
    let (b, mut out, mut i, mut prev_b, mut prev_u) = (text.as_bytes(), vec![], 0, 0, 0);
    while i < b.len() {
        let id0 = if i > 0 && (b[i - 1].is_ascii_alphanumeric() || b"_/:@-".contains(&b[i - 1])) {
            None
        } else if b[i..].starts_with(b"@session:ses_") {
            Some(i + 9)
        } else {
            b[i..].starts_with(b"ses_").then_some(i)
        };
        if let Some(id0) = id0
            && b.get(id0..id0 + 30).is_some_and(is_id)
            && b.get(id0 + 30)
                .is_none_or(|c| !(c.is_ascii_alphanumeric() || b"_/-".contains(c)))
        {
            let end = id0 + 30;
            prev_u += crate::utf16::utf16_offset(&text[prev_b..], i - prev_b);
            let end_u = prev_u + (end - i);
            let (id, matched) = (&text[id0..end], &text[i..end]);
            out.push(json!({ "id": id, "text": matched, "start": prev_u, "end": end_u }));
            (prev_b, prev_u, i) = (end, end_u, end);
        } else {
            i += 1;
        }
    }
    Ok(Value::Array(out))
}

/// Port of `parseSessionMention` (`packages/util/src/session-mention.ts:16`).
pub fn parse_session_mention(text: String) -> Result<Option<Value>, String> {
    let id = text.strip_prefix("@session:").unwrap_or(&text);
    Ok(is_id(id.as_bytes()).then(|| json!({ "id": id })))
}

/// Port of `parseSessionID` (`packages/util/src/session-mention.ts:23`).
pub fn parse_session_id(text: String) -> Result<Option<String>, String> {
    let t = text.trim_matches(is_js_ws);
    let id = t.strip_prefix("@session:").unwrap_or(t);
    if is_id(id.as_bytes()) {
        return Ok(Some(id.into()));
    }
    let ok = t.starts_with("ses_") && t.encode_utf16().count() > 20 && !t.chars().any(is_js_ws);
    Ok(ok.then(|| t.into()))
}

/// Port of `serializeSessionMention` (`packages/util/src/session-mention.ts:32`).
pub fn serialize_session_mention(mention: Value) -> Result<Value, String> {
    if mention.is_null() {
        return Err("TypeError: Cannot read properties of null (reading 'id')".into());
    }
    if crate::js::is_undefined(&mention) {
        return Err("TypeError: Cannot read properties of undefined (reading 'id')".into());
    }
    let id = mention.as_object().and_then(|o| o.get("id"));
    if let Some(u) = id.and_then(crate::js::string_units) {
        let mut units: Vec<u16> = "@session:".encode_utf16().collect();
        units.extend(u);
        return Ok(crate::js::utf16_string(&units));
    }
    let s = id.map_or_else(|| "undefined".into(), |v| js_str(v, false));
    Ok(Value::String(format!("@session:{s}")))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    const ID: &str = "ses_0123456789abcdefghijklmnop";

    #[test]
    fn mentions_ids_and_serialize() {
        let full = format!("@session:{ID}");
        let got = session_mentions(format!("😀 {full}, {ID}.")).expect("ok");
        let e0 = json!({ "id": ID, "text": full, "start": 3, "end": 42 });
        let e1 = json!({ "id": ID, "text": ID, "start": 44, "end": 74 });
        assert_eq!((&got[0], &got[1]), (&e0, &e1));
        for bad in ["ses_123", &format!("x{ID}"), &format!("{ID}/p")] {
            assert_eq!(session_mentions(bad.into()), Ok(json!([])));
            assert_eq!(parse_session_mention(bad.into()), Ok(None));
        }
        assert_eq!(
            parse_session_mention(full.clone()),
            Ok(Some(json!({ "id": ID })))
        );
        assert_eq!(
            parse_session_id(format!("\u{FEFF} {ID} ")),
            Ok(Some(ID.into()))
        );
        let raw = "ses_12345678901234567";
        assert_eq!(parse_session_id(raw.into()), Ok(Some(raw.into())));
        assert_eq!(parse_session_id("ses_short".into()), Ok(None));
        assert_eq!(
            serialize_session_mention(json!({ "id": ID })),
            Ok(json!(full))
        );
        let arr = json!({ "id": ["a", null, 1] });
        assert_eq!(serialize_session_mention(arr), Ok(json!("@session:a,,1")));
        assert!(serialize_session_mention(Value::Null).is_err());
    }
}
