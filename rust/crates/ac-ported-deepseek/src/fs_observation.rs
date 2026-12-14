//! Pure-Rust port of DeepSeek Harness `fs-observation-policy`
//! (3-state read-before-edit & stale-version optimistic concurrency guard).

#![forbid(unsafe_code)]

use crate::js;
use serde_json::{Value, json};
use std::collections::HashMap;

fn is_nullish(v: &Value) -> bool {
    v.is_null() || js::is_undefined(v)
}

fn js_truthy(v: &Value) -> bool {
    if is_nullish(v) {
        return false;
    }
    if let Some(x) = js::as_number(v) {
        return x != 0.0 && !x.is_nan();
    }
    match v {
        Value::Bool(b) => *b,
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn require_present(
    display_path: &str,
    prior: Option<&Value>,
    has_owner: bool,
    verb: &str,
) -> Result<Value, String> {
    let Some(obs) = prior.filter(|v| !is_nullish(v)) else {
        return Err(format!(
            "Error: {verb} requires reading \"{display_path}\" first"
        ));
    };
    if !has_owner {
        return Err(format!(
            "Error: {verb} requires reading \"{display_path}\" first"
        ));
    }
    if obs.get("kind").and_then(Value::as_str) == Some("absent") {
        return Err(format!(
            "Error: cannot {verb} \"{display_path}\": not found"
        ));
    }
    let ver = obs.get("version").cloned().unwrap_or_else(js::undefined);
    Ok(json!({ "version": ver }))
}

pub fn decide_write_intent(prior: Option<Value>) -> Result<Value, String> {
    if let Some(obs) = prior.filter(|v| !is_nullish(v))
        && obs.get("kind").and_then(Value::as_str) == Some("present")
    {
        let ver = obs.get("version").cloned().unwrap_or_else(js::undefined);
        return Ok(json!({ "kind": "replaceIfVersion", "version": ver }));
    }
    Ok(json!({ "kind": "createIfAbsent" }))
}

pub fn decide_edit_intent(
    display_path: String,
    prior: Option<Value>,
    has_owner: bool,
) -> Result<Value, String> {
    require_present(&display_path, prior.as_ref(), has_owner, "edit")
}

pub fn decide_delete_intent(
    display_path: String,
    prior: Option<Value>,
    has_owner: bool,
) -> Result<Value, String> {
    require_present(&display_path, prior.as_ref(), has_owner, "delete")
}

fn field_str<'a>(obj: &'a Value, key: &str) -> Result<Option<&'a str>, String> {
    if is_nullish(obj) {
        return Err("TypeError: Cannot read properties of null or undefined".to_string());
    }
    Ok(obj.get(key).and_then(Value::as_str))
}

fn key_str(obj: &Value, key: &str) -> Result<String, String> {
    if is_nullish(obj) {
        return Err("TypeError: Cannot read properties of null or undefined".to_string());
    }
    Ok(match obj.get(key) {
        None => "undefined".to_string(),
        Some(v) if js::is_undefined(v) => "undefined".to_string(),
        Some(Value::Null) => "null".to_string(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => if *b { "true" } else { "false" }.to_string(),
        Some(v) => js::as_number(v)
            .map(js::number_to_string)
            .unwrap_or_else(|| "[object Object]".to_string()),
    })
}

fn js_prop_err(val: Option<&Value>, prop: &str) -> String {
    let kind = match val {
        Some(Value::Null) => "null",
        _ => "undefined",
    };
    format!("Cannot read properties of {kind} (reading '{prop}')")
}

pub fn replay_observation_gate(ops: Value) -> Result<Vec<Value>, String> {
    let items: Vec<Value> = match ops {
        Value::Array(arr) => arr,
        Value::String(s) => s.chars().map(|c| Value::String(c.to_string())).collect(),
        _ => return Err("TypeError: ops is not iterable".to_string()),
    };
    let mut state: HashMap<String, HashMap<String, Value>> = HashMap::new();
    let mut out = Vec::with_capacity(items.len());
    for step in items {
        if is_nullish(&step) {
            return Err("TypeError: Cannot read properties of null or undefined".to_string());
        }
        let op = field_str(&step, "op")?.unwrap_or("");
        let owner = step
            .get("owner")
            .filter(|v| js_truthy(v))
            .map(|_| key_str(&step, "owner"))
            .transpose()?;
        match op {
            "observe" => {
                let target = step.get("target").unwrap_or(&Value::Null);
                let obs = step
                    .get("observation")
                    .cloned()
                    .unwrap_or_else(js::undefined);
                if let Some(o) = owner {
                    let tkey = key_str(target, "targetKey")?;
                    state.entry(o).or_default().insert(tkey, obs);
                }
                out.push(json!({ "ok": true, "kind": "observed" }));
            }
            "clear" => {
                state.clear();
                out.push(json!({ "ok": true, "kind": "cleared" }));
            }
            "writeIntent" => {
                let target = step.get("target").unwrap_or(&Value::Null);
                let prior = match &owner {
                    Some(o) => {
                        let tkey = key_str(target, "targetKey")?;
                        state.get(o).and_then(|m| m.get(&tkey)).cloned()
                    }
                    None => None,
                };
                out.push(
                    json!({ "ok": true, "kind": "writeIntent", "intent": decide_write_intent(prior)? }),
                );
            }
            _ => {
                let target_opt = step.get("target");
                let verb = if op == "editIntent" { "edit" } else { "delete" };
                let prior = match &owner {
                    Some(o) => match target_opt {
                        Some(t) if !is_nullish(t) => {
                            let tkey = key_str(t, "targetKey")?;
                            state.get(o).and_then(|m| m.get(&tkey))
                        }
                        other => {
                            out.push(json!({
                                "ok": false,
                                "code": js::undefined(),
                                "message": js_prop_err(other, "targetKey"),
                            }));
                            continue;
                        }
                    },
                    None => None,
                };
                if owner.is_none() || prior.is_none() {
                    let display = match target_opt {
                        Some(t) if !is_nullish(t) => key_str(t, "displayPath")?,
                        other => {
                            out.push(json!({
                                "ok": false,
                                "code": js::undefined(),
                                "message": js_prop_err(other, "displayPath"),
                            }));
                            continue;
                        }
                    };
                    out.push(json!({
                        "ok": false,
                        "code": "FS_NOT_OBSERVED",
                        "message": format!("{verb} requires reading \"{display}\" first"),
                    }));
                } else if prior
                    .is_some_and(|p| p.get("kind").and_then(Value::as_str) == Some("absent"))
                {
                    let display = match target_opt {
                        Some(t) if !is_nullish(t) => key_str(t, "displayPath")?,
                        other => {
                            out.push(json!({
                                "ok": false,
                                "code": js::undefined(),
                                "message": js_prop_err(other, "displayPath"),
                            }));
                            continue;
                        }
                    };
                    out.push(json!({
                        "ok": false,
                        "code": "FS_NOT_FOUND",
                        "message": format!("cannot {verb} \"{display}\": not found"),
                    }));
                } else if prior.is_some_and(is_nullish) {
                    out.push(json!({
                        "ok": false,
                        "code": js::undefined(),
                        "message": js_prop_err(prior, "kind"),
                    }));
                } else {
                    let ver = prior
                        .and_then(|p| p.get("version"))
                        .cloned()
                        .unwrap_or_else(js::undefined);
                    out.push(json!({ "ok": true, "kind": "version", "version": ver }));
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_three_state_observation_guard() {
        assert_eq!(
            decide_write_intent(None),
            Ok(json!({"kind":"createIfAbsent"}))
        );
        assert_eq!(
            decide_write_intent(Some(json!({"kind":"absent"}))),
            Ok(json!({"kind":"createIfAbsent"}))
        );
        assert_eq!(
            decide_write_intent(Some(json!({"kind":"present","version":"v1"}))),
            Ok(json!({"kind":"replaceIfVersion","version":"v1"}))
        );
        assert!(decide_edit_intent("a.rs".into(), None, true).is_err());
        assert!(decide_edit_intent("a.rs".into(), Some(json!({"kind":"absent"})), true).is_err());
        assert_eq!(
            decide_edit_intent(
                "a.rs".into(),
                Some(json!({"kind":"present","version":"v1"})),
                true
            ),
            Ok(json!({"version":"v1"}))
        );
    }
}
