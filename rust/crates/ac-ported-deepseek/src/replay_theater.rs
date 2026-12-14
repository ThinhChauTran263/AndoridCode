//! Pure-Rust port of DeepSeek Harness `replay-theater.mjs` (`diffLines` + step navigation state machine).

#![forbid(unsafe_code)]

use crate::js;
use serde_json::{Value, json};
use std::collections::HashSet;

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

fn js_to_string(v: Option<&Value>) -> String {
    let Some(val) = v.filter(|x| !is_nullish(x)) else {
        return String::new();
    };
    if let Some(x) = js::as_number(val) {
        return js::number_to_string(x);
    }
    match val {
        Value::String(s) => s.clone(),
        Value::Bool(b) => if *b { "true" } else { "false" }.to_string(),
        Value::Array(a) => a
            .iter()
            .map(|i| {
                if is_nullish(i) {
                    String::new()
                } else {
                    js_to_string(Some(i))
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_string(),
        Value::Null | Value::Number(_) => String::new(),
    }
}

fn js_to_f64(v: Option<&Value>) -> f64 {
    let Some(val) = v else {
        return f64::NAN;
    };
    if let Some(x) = js::as_number(val) {
        return x;
    }
    match val {
        Value::Null => 0.0,
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                0.0
            } else {
                t.parse::<f64>().unwrap_or(f64::NAN)
            }
        }
        _ => f64::NAN,
    }
}

fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b {
        a
    } else if b > a {
        b
    } else if a == 0.0 && b == 0.0 {
        if a.is_sign_positive() || b.is_sign_positive() {
            0.0
        } else {
            -0.0
        }
    } else {
        a
    }
}

fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b {
        a
    } else if b < a {
        b
    } else if a == 0.0 && b == 0.0 {
        if a.is_sign_negative() || b.is_sign_negative() {
            -0.0
        } else {
            0.0
        }
    } else {
        a
    }
}

pub fn is_edit_tool(tool: String) -> Result<bool, String> {
    Ok(matches!(tool.as_str(), "Edit" | "Write"))
}

pub fn diff_lines(before: String, after: String) -> Result<Vec<Value>, String> {
    let old: Vec<&str> = before.split('\n').collect();
    let neu: Vec<&str> = after.split('\n').collect();
    let common: HashSet<&str> = neu.iter().copied().collect();
    let common_old: HashSet<&str> = old.iter().copied().collect();
    let mut out = Vec::new();
    for line in old {
        if !common.contains(line) {
            out.push(json!({ "sign": "-", "line": line }));
        }
    }
    for line in neu {
        if !common_old.contains(line) {
            out.push(json!({ "sign": "+", "line": line }));
        }
    }
    Ok(out)
}

pub fn step_replay_index(index: f64, delta: f64, length: f64) -> Result<f64, String> {
    Ok(js_min(js_max(index + delta, 0.0), length - 1.0))
}

pub fn format_replay_hint(count: f64) -> Result<String, String> {
    let plural = if count == 1.0 { "" } else { "s" };
    Ok(format!(
        "{} edit{plural} this turn — press r or type /replay",
        js::number_to_string(count)
    ))
}

pub fn reduce_replay_theater(events: Value) -> Result<Value, String> {
    let items: Vec<Value> = match events {
        Value::Array(arr) => arr,
        Value::String(s) => s.chars().map(|c| Value::String(c.to_string())).collect(),
        _ => return Err("TypeError: events is not iterable".to_string()),
    };
    let mut pending: Vec<Value> = Vec::new();
    let mut replay: Vec<Value> = Vec::new();
    let mut index: f64 = 0.0;
    let mut open = false;
    let mut placed = false;

    for e in items {
        if is_nullish(&e) {
            return Err("TypeError: Cannot read properties of null or undefined".to_string());
        }
        match e.get("type").and_then(Value::as_str) {
            Some("turn.start") => {
                if !e.get("agentId").is_some_and(js_truthy) {
                    pending.clear();
                }
            }
            Some("tool.call") => {
                let tool = e.get("tool").and_then(Value::as_str).unwrap_or("");
                if matches!(tool, "Edit" | "Write") {
                    let file = js_to_string(e.get("file_path"));
                    let (before, after) = if tool == "Edit" {
                        (
                            js_to_string(e.get("old_string")),
                            js_to_string(e.get("new_string")),
                        )
                    } else {
                        (
                            js_to_string(e.get("existingContent")),
                            js_to_string(e.get("content")),
                        )
                    };
                    pending.push(json!({ "file": file, "before": before, "after": after }));
                }
            }
            Some("turn.complete") => {
                if !e.get("agentId").is_some_and(js_truthy) && !pending.is_empty() {
                    replay = pending.clone();
                }
            }
            Some("open") => {
                if !replay.is_empty() {
                    index = 0.0;
                    open = true;
                    placed = e.get("isPlaced").is_some_and(js_truthy);
                }
            }
            Some("step") => {
                if !replay.is_empty() {
                    index =
                        step_replay_index(index, js_to_f64(e.get("delta")), replay.len() as f64)?;
                }
            }
            Some("close") => {
                open = false;
            }
            _ => {}
        }
    }
    Ok(json!({
        "pending": pending,
        "replay": replay,
        "index": js::number(index),
        "open": open,
        "placed": placed,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diffs_lines_and_steps_state_machine() {
        assert_eq!(is_edit_tool("Edit".into()), Ok(true));
        assert_eq!(is_edit_tool("Bash".into()), Ok(false));
        assert_eq!(
            diff_lines("a\nb\nc".into(), "a\nx\nc\nd".into()),
            Ok(vec![
                json!({"sign":"-","line":"b"}),
                json!({"sign":"+","line":"x"}),
                json!({"sign":"+","line":"d"})
            ])
        );
        assert_eq!(step_replay_index(0.0, -1.0, 3.0), Ok(0.0));
        assert_eq!(step_replay_index(1.0, 5.0, 3.0), Ok(2.0));
        assert_eq!(
            format_replay_hint(1.0),
            Ok("1 edit this turn — press r or type /replay".into())
        );
    }
}
