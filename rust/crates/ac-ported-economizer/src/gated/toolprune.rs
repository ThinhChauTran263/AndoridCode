//! The Rust port of `tokeneconomizer/toolprune/codex.py` (`task_hints`, `inspect_usage`, `relay_capabilities`).


use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::sync::OnceLock;

use regex::Regex;
use serde_json::{Map, Value, json};

const AUDIT_CAPABILITIES: [&str; 8] = [
    "collaboration",
    "deferred_wait",
    "goals",
    "image_media",
    "interactive_guidance",
    "request_user_input",
    "skills",
    "web",
];

fn image_hint_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // INFALLIBLE: compile-time constant regex literal
        Regex::new(
            r"(?i)\b(?:screenshot|png|jpe?g|gif|svg|audio|video)\b|\b(?:image|figure)\s+(?:file|output|render|display)\b",
        )
        .unwrap_or_else(|_| unreachable!())
    })
}

fn skill_hint_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // INFALLIBLE: compile-time constant regex literal
        Regex::new(
            r"(?i)\b(?:OpenAI|ChatGPT|Codex|Responses API)\b|\b(?:generate|create|edit|transform)\s+(?:an?\s+)?(?:image|photo|illustration|texture|sprite|mockup)\b|\b(?:create|update|install|scaffold)\s+(?:an?\s+)?(?:Codex\s+)?(?:skill|plugin)\b|\bSKILL\.md\b|\.codex-plugin\b",
        )
        .unwrap_or_else(|_| unreachable!())
    })
}

fn skill_use_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // INFALLIBLE: compile-time constant regex literal
        Regex::new(r"(?i)(?:\bSKILL\.md\b|[/\\]skills[/\\]|\bskills\.read\s*\()")
            .unwrap_or_else(|_| unreachable!()) // INFALLIBLE: constant regex literal
    })
}

fn nested_tool_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // INFALLIBLE: compile-time constant regex literal
        Regex::new(r"\btools\.([A-Za-z_][A-Za-z0-9_]*)\s*\(").unwrap_or_else(|_| unreachable!()) // INFALLIBLE: constant regex literal
    })
}

fn name_to_capability(name: &str) -> Option<&'static str> {
    match name {
        "spawn_agent" | "send_input" | "send_message" | "followup_task" | "resume_agent"
        | "wait_agent" | "close_agent" | "interrupt_agent" | "list_agents" => Some("collaboration"),
        "create_goal" | "get_goal" | "update_goal" => Some("goals"),
        "view_image" | "image" | "audio" | "generated_image" | "image_generation" => {
            Some("image_media")
        }
        "update_plan" | "todo_list" => Some("planning"),
        "web" | "web_search" | "web_fetch" | "web__run" => Some("web"),
        "request_user_input" => Some("request_user_input"),
        _ => None,
    }
}

fn relay_map(cap: &str) -> &'static [&'static str] {
    match cap {
        "web" => &["web"],
        "skills" => &["skills"],
        "request_user_input" => &["request_user_input"],
        "image_media" => &["image_media"],
        "deferred_wait" => &["deferred_wait"],
        _ => &[],
    }
}

fn py_str_or_empty(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::Bool(false)) => String::new(),
        Some(Value::Bool(true)) => "True".to_string(),
        Some(Value::Number(n)) => {
            if n.as_i64() == Some(0) || n.as_f64() == Some(0.0) {
                String::new()
            } else {
                n.to_string()
            }
        }
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) if a.is_empty() => String::new(),
        Some(Value::Object(m)) if m.is_empty() => String::new(),
        Some(other) => other.to_string(),
    }
}

fn py_stringify_for_hints(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(false) => String::new(),
        Value::Bool(true) => "True".to_string(),
        Value::Number(n) => {
            if n.as_i64() == Some(0) || n.as_f64() == Some(0.0) {
                String::new()
            } else {
                n.to_string()
            }
        }
        Value::String(s) => s.clone(),
        Value::Array(a) if a.is_empty() => String::new(),
        Value::Object(m) if m.is_empty() => String::new(),
        Value::Object(m) if m.len() == 1 => {
            if let Some(Value::Array(units)) = m.get("$utf16") {
                let raw: Vec<u16> = units
                    .iter()
                    .filter_map(|u| u.as_u64().and_then(|x| u16::try_from(x).ok()))
                    .collect();
                return String::from_utf16_lossy(&raw);
            }
            if let Some(Value::String(tag)) = m.get("$num") {
                return if tag == "-0" {
                    String::new()
                } else {
                    tag.clone()
                };
            }
            if let Some(Value::String(digits)) = m.get("$int") {
                return if digits == "0" {
                    String::new()
                } else {
                    digits.clone()
                };
            }
            v.to_string()
        }
        other => other.to_string(),
    }
}

fn item_capabilities(item: &Value) -> HashSet<&'static str> {
    let mut found = HashSet::new();
    let Some(map) = item.as_object() else {
        return found;
    };
    for key in ["type", "name", "tool_name"] {
        let val = py_str_or_empty(map.get(key));
        if let Some(cap) = name_to_capability(&val) {
            found.insert(cap);
        }
    }
    let kind = py_str_or_empty(map.get("type"));
    if kind == "collab_tool_call" {
        found.insert("collaboration");
    }
    let name = py_str_or_empty(map.get("name"));
    if matches!(
        kind.as_str(),
        "custom_tool_call" | "function_call" | "tool_call"
    ) || name == "exec"
    {
        for key in ["input", "arguments"] {
            let raw_str = match map.get(key) {
                Some(Value::String(s)) => Some(s.clone()),
                Some(Value::Object(_)) => map.get(key).and_then(|v| serde_json::to_string(v).ok()),
                _ => None,
            };
            if let Some(raw) = raw_str {
                for caps in nested_tool_re().captures_iter(&raw) {
                    if let Some(m) = caps.get(1)
                        && let Some(cap) = name_to_capability(m.as_str())
                    {
                        found.insert(cap);
                    }
                }
            }
        }
    }
    found
}

fn wire_text(item: &Value) -> String {
    let Some(map) = item.as_object() else {
        return String::new();
    };
    let mut values = Vec::new();
    for key in ["input", "arguments", "command", "text"] {
        match map.get(key) {
            Some(Value::String(s)) => values.push(s.clone()),
            Some(Value::Object(_)) => {
                if let Some(s) = map.get(key).and_then(|v| serde_json::to_string(v).ok()) {
                    values.push(s);
                }
            }
            _ => {}
        }
    }
    values.join("\n")
}

fn audit_capabilities(item: &Value) -> HashSet<&'static str> {
    let mut found = item_capabilities(item);
    let Some(map) = item.as_object() else {
        return found;
    };
    let kind = py_str_or_empty(map.get("type"));
    let name = py_str_or_empty(map.get("name").or_else(|| map.get("tool_name")));
    if name == "wait" || kind == "wait" {
        found.insert("deferred_wait");
    }
    if skill_use_re().is_match(&wire_text(item)) {
        found.insert("skills");
    }
    found
}

/// Port of `task_hints` (`tokeneconomizer/toolprune/codex.py:117`).
pub fn task_hints(problem_statement: serde_json::Value) -> Result<serde_json::Value, String> {
    let text = py_stringify_for_hints(&problem_statement);
    let mut protected: Vec<Value> = Vec::new();
    if image_hint_re().is_match(&text) {
        protected.push(Value::String("image_media".into()));
    }
    if skill_hint_re().is_match(&text) {
        protected.push(Value::String("skills".into()));
    }
    Ok(Value::Array(protected))
}

/// Port of `inspect_usage` (`tokeneconomizer/toolprune/codex.py:162`).
pub fn inspect_usage(transcript_path: serde_json::Value) -> Result<serde_json::Value, String> {
    // Match Python `open(transcript_path, ...)` validation semantics.
    let path_str = match &transcript_path {
        Value::String(s) => {
            if s.contains('\0') {
                return Err("ValueError: embedded null byte".into());
            }
            Some(s.clone())
        }
        Value::Object(map) if map.len() == 1 && map.contains_key("$bytes") => {
            if let Some(Value::Array(bytes)) = map.get("$bytes") {
                let raw: Vec<u8> = bytes
                    .iter()
                    .filter_map(|b| b.as_u64().and_then(|x| u8::try_from(x).ok()))
                    .collect();
                if raw.contains(&0) {
                    return Err("ValueError: embedded null byte".into());
                }
                Some(String::from_utf8_lossy(&raw).into_owned())
            } else {
                return Err("TypeError: expected str, bytes or os.PathLike object".into());
            }
        }
        Value::Bool(b) => {
            if *b {
                return Err("OSError: [Errno 9] Bad file descriptor".into());
            }
            None
        }
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                if i < 0 {
                    return Err("ValueError: negative file descriptor".into());
                }
                if i > i64::from(i32::MAX) {
                    return Err("OverflowError: Python int too large to convert to C int".into());
                }
                if i == 1 || i == 2 {
                    return Err("OSError: [Errno 9] Bad file descriptor".into());
                }
                None
            } else {
                return Err(
                    "TypeError: expected str, bytes or os.PathLike object, not float".into(),
                );
            }
        }
        Value::Object(map) if map.len() == 1 && map.contains_key("$int") => {
            if let Some(Value::String(d)) = map.get("$int") {
                if d.starts_with('-') {
                    return Err("ValueError: negative file descriptor".into());
                }
                return Err("OverflowError: Python int too large to convert to C int".into());
            }
            return Err("TypeError: expected str, bytes or os.PathLike object".into());
        }
        Value::Object(map) if map.len() == 1 && map.contains_key("$utf16") => {
            if let Some(Value::Array(units)) = map.get("$utf16")
                && units.iter().any(|u| u.as_u64() == Some(0))
            {
                return Err("ValueError: embedded null byte".into());
            }
            None
        }
        _ => return Err("TypeError: expected str, bytes or os.PathLike object".into()),
    };

    let mut attempted: HashMap<&str, HashSet<String>> = AUDIT_CAPABILITIES
        .iter()
        .map(|&c| (c, HashSet::new()))
        .collect();
    let mut completed: HashMap<&str, HashSet<String>> = AUDIT_CAPABILITIES
        .iter()
        .map(|&c| (c, HashSet::new()))
        .collect();
    let mut failed: HashMap<&str, HashSet<String>> = AUDIT_CAPABILITIES
        .iter()
        .map(|&c| (c, HashSet::new()))
        .collect();
    let mut tools: BTreeMap<String, usize> = BTreeMap::new();
    let mut seen_tools: HashSet<String> = HashSet::new();
    let mut reconnects: usize = 0;

    if let Some(path) = path_str
        && let Ok(bytes) = fs::read(&path)
    {
        let content = String::from_utf8_lossy(&bytes);
        for (idx, line) in content.lines().enumerate() {
            let line_number = idx + 1;
            let Ok(event) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let Some(ev_map) = event.as_object() else {
                continue;
            };
            let phase = py_str_or_empty(ev_map.get("type"));
            if phase == "error" {
                let msg = py_str_or_empty(ev_map.get("message").or_else(|| ev_map.get("error")));
                if msg.to_lowercase().contains("reconnecting") {
                    reconnects += 1;
                }
            }
            if phase != "item.started" && phase != "item.completed" {
                continue;
            }
            let item = ev_map.get("item").cloned().unwrap_or_else(|| json!({}));
            let represented: Vec<&str> = audit_capabilities(&item)
                .into_iter()
                .filter(|c| AUDIT_CAPABILITIES.contains(c))
                .collect();
            if represented.is_empty() {
                continue;
            }
            let item_map = item.as_object();
            let item_id = item_map
                .and_then(|m| {
                    let a = py_str_or_empty(m.get("id"));
                    if !a.is_empty() {
                        Some(a)
                    } else {
                        let b = py_str_or_empty(m.get("call_id"));
                        if !b.is_empty() { Some(b) } else { None }
                    }
                })
                .unwrap_or_else(|| line_number.to_string());
            let status = item_map
                .map(|m| py_str_or_empty(m.get("status")).to_lowercase())
                .unwrap_or_default();
            let label = item_map
                .and_then(|m| {
                    for k in ["name", "tool_name", "tool", "type"] {
                        let v = py_str_or_empty(m.get(k));
                        if !v.is_empty() {
                            return Some(v);
                        }
                    }
                    None
                })
                .unwrap_or_else(|| "unknown".to_string());
            if seen_tools.insert(item_id.clone()) {
                *tools.entry(label).or_insert(0) += 1;
            }
            for cap in represented {
                if let Some(s) = attempted.get_mut(cap) {
                    s.insert(item_id.clone());
                }
                if phase == "item.completed" {
                    if matches!(status.as_str(), "failed" | "error" | "cancelled") {
                        if let Some(s) = failed.get_mut(cap) {
                            s.insert(item_id.clone());
                        }
                    } else if let Some(s) = completed.get_mut(cap) {
                        s.insert(item_id.clone());
                    }
                }
            }
        }
    }

    let mut att_map = Map::new();
    let mut comp_map = Map::new();
    let mut fail_map = Map::new();
    for c in AUDIT_CAPABILITIES {
        att_map.insert(c.into(), json!(attempted.get(c).map_or(0, HashSet::len)));
        comp_map.insert(c.into(), json!(completed.get(c).map_or(0, HashSet::len)));
        fail_map.insert(c.into(), json!(failed.get(c).map_or(0, HashSet::len)));
    }
    let mut tools_map = Map::new();
    for (k, v) in tools {
        tools_map.insert(k, json!(v));
    }

    let mut out = Map::new();
    out.insert("attempted".into(), Value::Object(att_map));
    out.insert("completed".into(), Value::Object(comp_map));
    out.insert("failed".into(), Value::Object(fail_map));
    out.insert("tools".into(), Value::Object(tools_map));
    out.insert("reconnects".into(), json!(reconnects));
    Ok(Value::Object(out))
}

/// Port of `relay_capabilities` (`tokeneconomizer/toolprune/codex.py:281`).
pub fn relay_capabilities(
    logical_capabilities: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let mut expanded: BTreeSet<&str> = BTreeSet::new();
    match &logical_capabilities {
        Value::Null => {}
        Value::Bool(false) => {}
        Value::Bool(true) => return Err("TypeError: 'bool' object is not iterable".into()),
        Value::Number(n) => {
            if n.as_i64() == Some(0) || n.as_f64() == Some(0.0) {
                return Ok(Value::Array(Vec::new()));
            }
            return Err("TypeError: number object is not iterable".into());
        }
        Value::String(s) => {
            for ch in s.chars() {
                let key = ch.to_string();
                for &r in relay_map(&key) {
                    expanded.insert(r);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                if let Some(s) = item.as_str() {
                    for &r in relay_map(s) {
                        expanded.insert(r);
                    }
                }
            }
        }
        Value::Object(map) => {
            if map.len() == 1 {
                if let Some(Value::String(tag)) = map.get("$num") {
                    if tag == "-0" {
                        return Ok(Value::Array(Vec::new()));
                    }
                    return Err("TypeError: 'float' object is not iterable".into());
                }
                if let Some(Value::String(d)) = map.get("$int") {
                    if d == "0" {
                        return Ok(Value::Array(Vec::new()));
                    }
                    return Err("TypeError: 'int' object is not iterable".into());
                }
                if let Some(Value::Array(items)) = map
                    .get("$tuple")
                    .or_else(|| map.get("$set"))
                    .or_else(|| map.get("$frozenset"))
                {
                    for item in items {
                        if let Some(s) = item.as_str() {
                            for &r in relay_map(s) {
                                expanded.insert(r);
                            }
                        }
                    }
                    return Ok(Value::Array(
                        expanded
                            .into_iter()
                            .map(|s| Value::String(s.to_string()))
                            .collect(),
                    ));
                }
                if map.contains_key("$utf16") || map.contains_key("$bytes") {
                    return Ok(Value::Array(Vec::new()));
                }
                if let Some(Value::Array(pairs)) = map.get("$dict") {
                    for p in pairs {
                        if let Value::Array(kv) = p
                            && kv.len() == 2
                            && let Some(s) = kv[0].as_str()
                        {
                            for &r in relay_map(s) {
                                expanded.insert(r);
                            }
                        }
                    }
                    return Ok(Value::Array(
                        expanded
                            .into_iter()
                            .map(|s| Value::String(s.to_string()))
                            .collect(),
                    ));
                }
            }
            for k in map.keys() {
                for &r in relay_map(k) {
                    expanded.insert(r);
                }
            }
        }
    }
    Ok(Value::Array(
        expanded
            .into_iter()
            .map(|s| Value::String(s.to_string()))
            .collect(),
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn task_hints_detects_image_and_skill_mentions() {
        assert_eq!(
            task_hints(json!("Fix screenshot png output")).ok(),
            Some(json!(["image_media"]))
        );
        assert_eq!(
            task_hints(json!("Update SKILL.md and generate a sprite")).ok(),
            Some(json!(["skills"]))
        );
        assert_eq!(task_hints(json!("Fix unit test")).ok(), Some(json!([])));
    }

    #[test]
    fn relay_capabilities_expands_and_sorts() {
        assert_eq!(
            relay_capabilities(json!(["web", "collaboration", "skills", "web"])).ok(),
            Some(json!(["skills", "web"]))
        );
        assert_eq!(relay_capabilities(Value::Null).ok(), Some(json!([])));
        assert!(relay_capabilities(json!(42)).is_err());
    }
}
