//! The Rust port of `packages/util/src/session-title-fallback.ts`.


use chrono::DateTime;
use serde_json::{Map, Value};

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null | Value::Bool(false) => false,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Object(m) if m.len() == 1 => {
            !m.contains_key("$undefined")
                && !matches!(m.get("$num").and_then(Value::as_str), Some("NaN" | "-0"))
        }
        _ => true,
    }
}

fn as_obj(v: &Value) -> Result<Option<&Map<String, Value>>, String> {
    if v.is_null() || crate::js::is_undefined(v) {
        return Err("TypeError: null or undefined".into());
    }
    Ok(v.as_object()
        .filter(|m| m.len() != 1 || !m.keys().next().is_some_and(|k| k.starts_with('$'))))
}

fn fallback_label(s: &str) -> Option<&'static str> {
    let (lbl, r) = [
        ("New session", "New session - "),
        ("Child session", "Child session - "),
    ]
    .into_iter()
    .find_map(|(l, p)| s.strip_prefix(p).map(|rest| (l, rest)))?;
    let b = r.as_bytes();
    let tpl = b"0000-00-00T00:00:00.000Z";
    (b.len() == tpl.len()
        && b.iter().zip(tpl).all(|(&c, &t)| {
            if t == b'0' {
                c.is_ascii_digit()
            } else {
                c == t
            }
        }))
    .then_some(lbl)
}

fn fallback_str(parent: bool, time: Option<&Value>) -> Result<String, String> {
    let f = match as_obj(time.ok_or("TypeError: undefined time")?)?.and_then(|t| t.get("created")) {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::String(s)) if s.trim().is_empty() => 0.0,
        Some(Value::String(s)) => s.trim().parse().unwrap_or(f64::NAN),
        Some(v) => crate::js::as_number(v).unwrap_or(f64::NAN),
    };
    if !f.is_finite() || f.abs() > 8_640_000_000_000_000.0 {
        return Err("RangeError: Invalid time value".into());
    }
    let dt = DateTime::from_timestamp_millis(f.trunc() as i64).ok_or("RangeError: Invalid time")?;
    Ok(format!(
        "{} session - {}",
        if parent { "Child" } else { "New" },
        dt.format("%Y-%m-%dT%H:%M:%S%.3fZ")
    ))
}

/// Port of `withTimestampedFallback` (`packages/util/src/session-title-fallback.ts:14`).
pub fn with_timestamped_fallback(info: serde_json::Value) -> Result<serde_json::Value, String> {
    let obj = as_obj(&info)?;
    if let Some(t) = obj
        .and_then(|m| m.get("title"))
        .filter(|t| !t.is_null() && !crate::js::is_undefined(t))
    {
        return Ok(t.clone());
    }
    let p = obj.and_then(|m| m.get("parentID")).is_some_and(truthy);
    Ok(Value::String(fallback_str(
        p,
        obj.and_then(|m| m.get("time")),
    )?))
}

/// Port of `displayLabel` (`packages/util/src/session-title-fallback.ts:19`).
pub fn display_label(info: serde_json::Value) -> Result<serde_json::Value, String> {
    let obj = as_obj(&info)?;
    let title = obj.and_then(|m| m.get("title"));
    if !title.is_some_and(truthy) {
        let p = obj.and_then(|m| m.get("parentID")).is_some_and(truthy);
        return Ok(Value::String(
            if p { "Child session" } else { "New session" }.into(),
        ));
    }
    let Value::String(s) = title.ok_or("TypeError: no title")? else {
        return Err("TypeError: match".into());
    };
    Ok(Value::String(fallback_label(s).unwrap_or(s).to_string()))
}

/// Port of `isFallbackTitle` (`packages/util/src/session-title-fallback.ts:25`).
pub fn is_fallback_title(title: Option<serde_json::Value>) -> Result<serde_json::Value, String> {
    let Some(v) = title.filter(|v| !crate::js::is_undefined(v)) else {
        return Ok(Value::Bool(true));
    };
    Ok(Value::Bool(
        fallback_label(v.as_str().unwrap_or("")).is_some(),
    ))
}

/// Port of `isExactRootFallback` (`packages/util/src/session-title-fallback.ts:30`).
pub fn is_exact_root_fallback(info: serde_json::Value) -> Result<serde_json::Value, String> {
    let obj = as_obj(&info)?;
    let title = obj.and_then(|m| m.get("title"));
    if title.is_none_or(crate::js::is_undefined) {
        return Ok(Value::Bool(true));
    }
    let fb = fallback_str(false, obj.and_then(|m| m.get("time")))?;
    Ok(Value::Bool(
        title.and_then(Value::as_str) == Some(fb.as_str()),
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn test_fallback() {
        let fb = with_timestamped_fallback(json!({"time": {"created": 0}})).unwrap();
        assert_eq!(fb, json!("New session - 1970-01-01T00:00:00.000Z"));
        assert_eq!(
            display_label(json!({"title": fb})).unwrap(),
            json!("New session")
        );
        assert_eq!(is_fallback_title(Some(fb)).unwrap(), json!(true));
    }
}
