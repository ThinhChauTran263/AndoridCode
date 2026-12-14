//! Pure-Rust port of DeepSeek Harness hook-protocol `codec.ts` and `merge.ts`
//! (exit-0 structured JSON stdout / exit-2 blocking stderr decoder and
//! `deny > ask > allow` precedence merge reducer).

#![forbid(unsafe_code)]

use crate::js;
use serde_json::{Map, Value};

const BLOCKING_EXIT_CODE: f64 = 2.0;

fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'..='\u{000D}'
            | '\u{0020}'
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

fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_whitespace)
}

fn normalize_parsed_json(v: Value) -> Value {
    match v {
        Value::Number(n) => {
            if let Some(f) = n.as_f64() {
                js::number(f)
            } else {
                Value::Number(n)
            }
        }
        Value::Array(items) => Value::Array(items.into_iter().map(normalize_parsed_json).collect()),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, val)| (k, normalize_parsed_json(val)))
                .collect(),
        ),
        other => other,
    }
}

fn parse_json_object(text: &str) -> Option<Map<String, Value>> {
    let mut de = serde_json::Deserializer::from_str(text);
    de.disable_recursion_limit();
    let val = <Value as serde::Deserialize>::deserialize(&mut de).ok()?;
    de.end().ok()?;
    match val {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

fn top_level_decision_of(value: Option<&str>) -> Option<&'static str> {
    match value {
        Some("approve") => Some("approve"),
        Some("block") => Some("block"),
        _ => None,
    }
}

fn permission_decision_of(value: Option<&str>) -> Option<&'static str> {
    match value {
        Some("allow") => Some("allow"),
        Some("deny") => Some("deny"),
        Some("ask") => Some("ask"),
        _ => None,
    }
}

fn apply_structured(
    output: &mut Map<String, Value>,
    parsed: &Map<String, Value>,
    expected_event_name: Option<&str>,
) {
    if let Some(cont) = parsed.get("continue").and_then(Value::as_bool) {
        output.insert("continue".to_string(), Value::Bool(cont));
    }
    if let Some(stop_reason) = parsed.get("stopReason").and_then(Value::as_str) {
        output.insert(
            "stopReason".to_string(),
            Value::String(stop_reason.to_string()),
        );
    }
    if let Some(sys_msg) = parsed.get("systemMessage").and_then(Value::as_str) {
        output.insert(
            "systemMessage".to_string(),
            Value::String(sys_msg.to_string()),
        );
    }

    if let Some(top_decision) =
        top_level_decision_of(parsed.get("decision").and_then(Value::as_str))
    {
        output.insert(
            "decision".to_string(),
            Value::String(top_decision.to_string()),
        );
    }
    if let Some(top_reason) = parsed.get("reason").and_then(Value::as_str) {
        output.insert("reason".to_string(), Value::String(top_reason.to_string()));
    }

    if let Some(hso) = parsed.get("hookSpecificOutput").and_then(Value::as_object) {
        let event_name = hso.get("hookEventName").and_then(Value::as_str);
        if let Some(name) = event_name {
            output.insert(
                "hookEventName".to_string(),
                Value::String(name.to_string()),
            );
        }
        if let Some(expected) = expected_event_name
            && event_name != Some(expected)
        {
            return;
        }
        if let Some(permission) =
            permission_decision_of(hso.get("permissionDecision").and_then(Value::as_str))
        {
            output.insert(
                "decision".to_string(),
                Value::String(permission.to_string()),
            );
        }
        if let Some(permission_reason) =
            hso.get("permissionDecisionReason").and_then(Value::as_str)
        {
            output.insert(
                "reason".to_string(),
                Value::String(permission_reason.to_string()),
            );
        }
        if let Some(add_ctx) = hso.get("additionalContext").and_then(Value::as_str) {
            output.insert(
                "additionalContext".to_string(),
                Value::String(add_ctx.to_string()),
            );
        }
        if let Some(updated) = hso.get("updatedInput").and_then(Value::as_object) {
            output.insert(
                "updatedInput".to_string(),
                normalize_parsed_json(Value::Object(updated.clone())),
            );
        }
    }
}

/// Decode hook process outcome (`codec.ts: parseHookOutput`).
///
/// Exit 0 may carry structured JSON stdout or plain text; exit 2 blocks with
/// trimmed stderr as the reason; other exit codes are non-blocking.
pub fn parse_hook_output(
    exit_code: Option<f64>,
    stdout: String,
    stderr: String,
    expected_event_name: Option<String>,
) -> Result<Value, String> {
    let trimmed_err = js_trim(&stderr);
    let trimmed_out = js_trim(&stdout);

    let mut output = Map::new();
    output.insert(
        "exitCode".to_string(),
        match exit_code {
            Some(code) => js::number(code),
            None => js::undefined(),
        },
    );
    output.insert("stderr".to_string(), Value::String(trimmed_err.to_string()));
    output.insert("stdout".to_string(), Value::String(trimmed_out.to_string()));

    if exit_code == Some(BLOCKING_EXIT_CODE) {
        output.insert("decision".to_string(), Value::String("block".to_string()));
        if !trimmed_err.is_empty() {
            output.insert("reason".to_string(), Value::String(trimmed_err.to_string()));
        }
    }

    if exit_code == Some(0.0)
        && trimmed_out.starts_with('{')
        && let Some(parsed) = parse_json_object(trimmed_out)
    {
        apply_structured(&mut output, &parsed, expected_event_name.as_deref());
    }

    Ok(Value::Object(output))
}

fn decision_rank(decision: Option<&str>) -> u8 {
    match decision {
        Some("deny" | "block") => 3,
        Some("ask") => 2,
        Some("approve" | "allow") => 1,
        _ => 0,
    }
}

fn decision_for_rank(max_rank: u8) -> &'static str {
    match max_rank {
        3 => "deny",
        2 => "ask",
        1 => "allow",
        _ => "none",
    }
}

fn read_non_empty_string_field(
    obj: &Map<String, Value>,
    key: &str,
) -> Result<Option<String>, String> {
    let Some(val) = obj.get(key) else {
        return Ok(None);
    };
    if js::is_undefined(val) {
        return Ok(None);
    }
    match val {
        Value::Null => Err("TypeError: Cannot read properties of null (reading 'length')".to_string()),
        Value::String(s) => {
            if !s.is_empty() {
                Ok(Some(s.clone()))
            } else {
                Ok(None)
            }
        }
        _ => Ok(None),
    }
}

fn spread_outputs(outputs: Value) -> Result<Vec<Value>, String> {
    match outputs {
        Value::Array(arr) => Ok(arr),
        Value::String(s) => Ok(s.chars().map(|c| Value::String(c.to_string())).collect()),
        _ => Err("TypeError: outputs is not iterable".to_string()),
    }
}

/// Fold matched hook outputs into a single outcome (`merge.ts: mergeHookOutputs`).
///
/// Precedence is `deny > ask > allow > none`; reasons only surface for the winning
/// blocking/ask rank; `continue: false` is sticky on the first halting hook.
pub fn merge_hook_outputs(outputs: Value) -> Result<Value, String> {
    let outputs = spread_outputs(outputs)?;
    let mut max_rank: u8 = 0;
    let mut reasons_rank2: Vec<String> = Vec::new();
    let mut reasons_rank3: Vec<String> = Vec::new();
    let mut stop = false;
    let mut stop_reason: Option<Value> = None;
    let mut additional_context: Vec<Value> = Vec::new();
    let mut system_messages: Vec<Value> = Vec::new();

    for out in &outputs {
        if out.is_null() || js::is_undefined(out) {
            return Err("TypeError: Cannot read properties of null or undefined".to_string());
        }
        let Some(obj) = out.as_object() else {
            continue;
        };
        let r = decision_rank(obj.get("decision").and_then(Value::as_str));
        if r > max_rank {
            max_rank = r;
        }
        if (r == 3 || r == 2)
            && let Some(reason) = read_non_empty_string_field(obj, "reason")?
        {
            if r == 3 {
                reasons_rank3.push(reason);
            } else {
                reasons_rank2.push(reason);
            }
        }
        if obj.get("continue") == Some(&Value::Bool(false)) && !stop {
            stop = true;
            if let Some(sr) = obj.get("stopReason")
                && !js::is_undefined(sr)
            {
                stop_reason = Some(sr.clone());
            }
        }
        if let Some(ctx) = read_non_empty_string_field(obj, "additionalContext")? {
            additional_context.push(Value::String(ctx));
        }
        if let Some(msg) = read_non_empty_string_field(obj, "systemMessage")? {
            system_messages.push(Value::String(msg));
        }
    }

    let reasons = match max_rank {
        3 => &reasons_rank3,
        2 => &reasons_rank2,
        _ => &Vec::new(),
    };

    let mut result = Map::new();
    result.insert(
        "decision".to_string(),
        Value::String(decision_for_rank(max_rank).to_string()),
    );
    if !reasons.is_empty() {
        result.insert("reason".to_string(), Value::String(reasons.join("\n\n")));
    }
    result.insert("stop".to_string(), Value::Bool(stop));
    if let Some(sr) = stop_reason {
        result.insert("stopReason".to_string(), sr);
    }
    result.insert(
        "additionalContext".to_string(),
        Value::Array(additional_context),
    );
    result.insert("systemMessages".to_string(), Value::Array(system_messages));

    Ok(Value::Object(result))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn decodes_exit_codes_and_structured_json() {
        let Ok(block) = parse_hook_output(
            Some(2.0),
            r#"{"decision":"approve"}"#.to_string(),
            "  blocked by policy  ".to_string(),
            None,
        ) else {
            panic!("exit 2 must parse");
        };
        assert_eq!(block["decision"], json!("block"));
        assert_eq!(block["reason"], json!("blocked by policy"));

        let Ok(override_out) = parse_hook_output(
            Some(0.0),
            r#"{"decision":"approve","hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"nope","additionalContext":"ctx"}}"#.to_string(),
            String::new(),
            Some("PreToolUse".to_string()),
        ) else {
            panic!("structured exit 0 must parse");
        };
        assert_eq!(override_out["decision"], json!("deny"));
        assert_eq!(override_out["reason"], json!("nope"));
        assert_eq!(override_out["additionalContext"], json!("ctx"));

        let Ok(mismatched) = parse_hook_output(
            Some(0.0),
            r#"{"decision":"block","reason":"top","hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"allow"}}"#.to_string(),
            String::new(),
            Some("Stop".to_string()),
        ) else {
            panic!("mismatched event must parse");
        };
        assert_eq!(mismatched["hookEventName"], json!("PreToolUse"));
        assert_eq!(mismatched["decision"], json!("block"));
        assert_eq!(mismatched["reason"], json!("top"));
    }

    #[test]
    fn merges_deny_over_ask_over_allow_and_sticky_stop() {
        let Ok(merged) = merge_hook_outputs(json!([
            {"exitCode": 0, "stderr": "", "stdout": "", "decision": "allow", "reason": "ok", "additionalContext": "c1"},
            {"exitCode": 0, "stderr": "", "stdout": "", "decision": "ask", "reason": "confirm?"},
            {"exitCode": 0, "stderr": "", "stdout": "", "decision": "deny", "reason": "r1", "continue": false, "stopReason": "first"},
            {"exitCode": 2, "stderr": "r2", "stdout": "", "decision": "block", "reason": "r2", "continue": false, "stopReason": "second", "systemMessage": "warn"}
        ])) else {
            panic!("merge must succeed");
        };
        assert_eq!(merged["decision"], json!("deny"));
        assert_eq!(merged["reason"], json!("r1\n\nr2"));
        assert_eq!(merged["stop"], json!(true));
        assert_eq!(merged["stopReason"], json!("first"));
        assert_eq!(merged["additionalContext"], json!(["c1"]));
        assert_eq!(merged["systemMessages"], json!(["warn"]));
    }
}
