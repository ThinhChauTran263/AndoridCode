//! The Rust port of `command_table.py`.


use serde_json::Value;

fn is_py_space(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\x1c'..='\x1f')
}

fn as_object_attrs(v: &Value) -> Option<(&str, &serde_json::Map<String, Value>)> {
    let m = v.as_object().filter(|m| m.len() == 2)?;
    Some((m.get("$object")?.as_str()?, m.get("attrs")?.as_object()?))
}

fn single_marker(v: &Value) -> Option<(&str, &Value)> {
    let m = v.as_object().filter(|m| m.len() == 1)?;
    let (k, inner) = m.iter().next()?;
    k.starts_with('$').then_some((k.as_str(), inner))
}

fn iter_py(v: &Value) -> Result<Vec<Value>, String> {
    match v {
        Value::Array(items) => Ok(items.clone()),
        Value::String(s) => Ok(s.chars().map(|c| Value::String(c.to_string())).collect()),
        Value::Object(m) if as_object_attrs(v).is_none() => match single_marker(v) {
            Some(("$tuple" | "$set" | "$bytes", Value::Array(items))) => Ok(items.clone()),
            Some(("$dict", Value::Array(pairs))) => Ok(pairs
                .iter()
                .filter_map(|p| p.as_array().and_then(|a| a.first()).cloned())
                .collect()),
            Some(("$utf16", Value::Array(u))) => Ok(u
                .iter()
                .map(|x| serde_json::json!({ "$utf16": [x] }))
                .collect()),
            Some(("$int" | "$num" | "$path", _)) => Err("TypeError: object is not iterable".into()),
            _ => Ok(m.keys().map(|k| Value::String(k.clone())).collect()),
        },
        _ => Err("TypeError: object is not iterable".into()),
    }
}

fn get_attr<'a>(v: &'a Value, attr: &str) -> Result<&'a Value, String> {
    as_object_attrs(v)
        .and_then(|(_, attrs)| attrs.get(attr))
        .ok_or_else(|| format!("AttributeError: object has no attribute '{attr}'"))
}

fn py_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        Value::Number(n) => n.to_string(),
        _ => match single_marker(v) {
            Some(("$int", Value::String(s))) => s.clone(),
            Some(("$num", Value::String(s))) => match s.as_str() {
                "NaN" => "nan",
                "Infinity" => "inf",
                "-Infinity" => "-inf",
                "-0" => "-0.0",
                o => o,
            }
            .into(),
            _ => v.to_string(),
        },
    }
}

fn py_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n
            .as_i64()
            .map_or_else(|| n.as_f64().is_some_and(|f| f != 0.0), |i| i != 0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(m) => match single_marker(v) {
            Some(("$tuple" | "$set" | "$bytes" | "$dict" | "$utf16", Value::Array(a))) => {
                !a.is_empty()
            }
            Some(("$int", Value::String(s))) => s != "0" && s != "-0",
            Some(("$num", Value::String(s))) => s != "-0",
            _ => !m.is_empty(),
        },
    }
}

/// Port of `match_command` (`command_table.py:34`).
pub fn match_command(text: String, specs: Value) -> Result<Option<String>, String> {
    let stripped = text.trim_matches(is_py_space);
    if stripped.is_empty() {
        return Ok(None);
    }
    let lowered = stripped.to_lowercase();
    for spec in iter_py(&specs)? {
        let name = py_str(get_attr(&spec, "name")?);
        if lowered.strip_prefix('/') == Some(name.as_str()) {
            return Ok(Some(name));
        }
        for alias in iter_py(get_attr(&spec, "aliases")?)? {
            if let Some(a) = alias.as_str() {
                if stripped == a || lowered == a.to_lowercase() {
                    return Ok(Some(name));
                }
            } else if !matches!(single_marker(&alias), Some(("$bytes" | "$utf16", _))) {
                return Err("AttributeError: object has no attribute 'lower'".into());
            }
        }
    }
    Ok(None)
}

/// Port of `build_help_text` (`command_table.py:60`).
pub fn build_help_text(header: String, specs: Value, footer: String) -> Result<String, String> {
    let mut lines = vec![header, String::new()];
    for spec in iter_py(&specs)? {
        let name = py_str(get_attr(&spec, "name")?);
        let mut spelled = format!("/{name}");
        let aliases_val = get_attr(&spec, "aliases")?;
        if py_truthy(aliases_val) {
            let parts = iter_py(aliases_val)?
                .into_iter()
                .map(|x| match x {
                    Value::String(s) => Ok(s),
                    _ => Err("TypeError: sequence item: expected str instance".to_string()),
                })
                .collect::<Result<Vec<_>, _>>()?;
            spelled.push_str(&format!(" ({})", parts.join(" / ")));
        }
        lines.push(format!(
            "{spelled} \u{2014} {}",
            py_str(get_attr(&spec, "help_text")?)
        ));
    }
    if !footer.is_empty() {
        lines.push(String::new());
        lines.push(footer);
    }
    Ok(lines.join("\n"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::{build_help_text, match_command};
    use serde_json::{Value, json};

    fn spec(name: &str, help_text: &str, aliases: &[&str]) -> Value {
        json!({"$object": "CommandSpec", "attrs": {"name": name, "help_text": help_text, "aliases": {"$tuple": aliases}}})
    }

    #[test]
    fn matches_commands_and_builds_help() {
        let specs = json!({"$tuple": [spec("new", "Start", &["新对话", "Reset"]), spec("help", "Show", &[])]});
        assert_eq!(
            match_command("  /NEW  ".into(), specs.clone()),
            Ok(Some("new".into()))
        );
        assert_eq!(
            match_command("新对话".into(), specs.clone()),
            Ok(Some("new".into()))
        );
        assert_eq!(
            match_command("reset".into(), specs.clone()),
            Ok(Some("new".into()))
        );
        assert_eq!(match_command("/new extra".into(), specs.clone()), Ok(None));
        assert_eq!(match_command(" \x1f ".into(), json!(0)), Ok(None));
        assert_eq!(
            build_help_text("H".into(), specs, "F".into()),
            Ok("H\n\n/new (新对话 / Reset) \u{2014} Start\n/help \u{2014} Show\n\nF".into())
        );
        assert!(
            matches!(match_command("x".into(), json!(0)), Err(ref e) if e.starts_with("TypeError:"))
        );
        assert!(
            matches!(build_help_text("H".into(), json!({"a": "b"}), "".into()), Err(ref e) if e.starts_with("AttributeError:"))
        );
    }
}
