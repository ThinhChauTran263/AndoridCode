//! The Rust port of `packages/shared/src/subagent-profile-frontmatter.ts`.


use std::collections::HashSet;

use serde_json::{Map, Value};

fn is_js_ws(c: char) -> bool {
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

fn is_js_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_ws)
}

fn js_trim_start(s: &str) -> &str {
    s.trim_start_matches(is_js_ws)
}

fn js_trim_end(s: &str) -> &str {
    s.trim_end_matches(is_js_ws)
}

fn split_lines_crlf(s: &str) -> Vec<&str> {
    let mut parts: Vec<&str> = s.split('\n').collect();
    if parts.len() > 1 {
        let last = parts.len() - 1;
        for part in &mut parts[..last] {
            if let Some(stripped) = part.strip_suffix('\r') {
                *part = stripped;
            }
        }
    }
    parts
}

/// Port of `splitMarkdownFrontmatter` (`packages/shared/src/subagent-profile-frontmatter.ts:1`).
pub fn split_markdown_frontmatter(content: String) -> Result<Value, String> {
    let normalized = content.strip_prefix('\u{FEFF}').unwrap_or(&content);
    let mut out = Map::new();
    if !normalized.starts_with("---") {
        out.insert("body".to_string(), Value::String(normalized.to_string()));
        return Ok(Value::Object(out));
    }

    let lines = split_lines_crlf(normalized);
    if lines.first().map(|l| js_trim(l)) != Some("---") {
        out.insert("body".to_string(), Value::String(normalized.to_string()));
        return Ok(Value::Object(out));
    }

    let Some(end_index) = lines
        .iter()
        .enumerate()
        .skip(1)
        .find_map(|(i, line)| (js_trim(line) == "---").then_some(i))
    else {
        out.insert("body".to_string(), Value::String(normalized.to_string()));
        return Ok(Value::Object(out));
    };

    out.insert(
        "frontmatter".to_string(),
        Value::String(lines[1..end_index].join("\n")),
    );
    out.insert(
        "body".to_string(),
        Value::String(lines[end_index + 1..].join("\n")),
    );
    Ok(Value::Object(out))
}

/// Port of `parseAgentFrontmatter` (`packages/shared/src/subagent-profile-frontmatter.ts:26`).
pub fn parse_agent_frontmatter(frontmatter: String) -> Result<Value, String> {
    let (bare_value_keys, invalid_nested_list_keys, mut values) =
        parse_loose_frontmatter(&frontmatter);
    if bare_value_keys.contains("tools") {
        values.shift_remove("tools");
    }

    let mcp_servers = parse_mcp_server_names(
        values.get("mcpServers"),
        values.contains_key("mcpServers"),
        bare_value_keys.contains("mcpServers"),
        invalid_nested_list_keys.contains("mcpServers"),
    );

    let mut out = Map::new();
    out.insert("mcpServers".to_string(), mcp_servers);
    out.insert("values".to_string(), Value::Object(values));
    Ok(Value::Object(out))
}

fn match_list_item(line: &str) -> Option<&str> {
    let after_ws = js_trim_start(line);
    let after_dash = after_ws.strip_prefix('-')?;
    let rest = js_trim_start(after_dash);
    if rest.len() == after_dash.len() || rest.chars().any(is_js_line_terminator) {
        return None;
    }
    Some(rest)
}

fn match_key_value(line: &str) -> Option<(&str, &str)> {
    let bytes = line.as_bytes();
    if !bytes.first().is_some_and(u8::is_ascii_alphabetic) {
        return None;
    }
    let key_end = bytes
        .iter()
        .position(|b| !(b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-'))
        .unwrap_or(bytes.len());
    let key = &line[..key_end];
    let after_key = js_trim_start(&line[key_end..]);
    let after_colon = after_key.strip_prefix(':')?;
    let value = js_trim_start(after_colon);
    if value.chars().any(is_js_line_terminator) {
        return None;
    }
    Some((key, value))
}

fn parse_loose_frontmatter(
    frontmatter: &str,
) -> (HashSet<String>, HashSet<String>, Map<String, Value>) {
    let mut bare_value_keys = HashSet::new();
    let mut invalid_nested_list_keys = HashSet::new();
    let mut values = Map::new();
    let lines = split_lines_crlf(frontmatter);
    let mut pending_list_key: Option<String> = None;

    for raw_line in lines {
        let line = js_trim_end(raw_line);
        if js_trim(line).is_empty() || js_trim_start(line).starts_with('#') {
            continue;
        }

        if let (Some(raw_list_item), Some(pk)) = (match_list_item(line), pending_list_key.as_ref())
        {
            bare_value_keys.remove(pk);
            if pk == "mcpServers" && is_unquoted_mapping_value(raw_list_item) {
                invalid_nested_list_keys.insert(pk.clone());
            }
            let item = if pk == "mcpServers" {
                parse_mcp_server_list_item(raw_list_item)
            } else {
                parse_scalar_value(raw_list_item, false)
            };
            match values.get_mut(pk) {
                Some(Value::Array(arr)) => arr.push(item),
                _ => {
                    values.insert(pk.clone(), Value::Array(vec![item]));
                }
            }
            continue;
        }

        if let Some(pk) = pending_list_key.as_ref()
            && raw_line.chars().next().is_some_and(is_js_ws)
        {
            invalid_nested_list_keys.insert(pk.clone());
            pending_list_key = None;
            continue;
        }

        pending_list_key = None;
        let Some((key, raw_value)) = match_key_value(line) else {
            continue;
        };
        if js_trim(raw_value).is_empty() {
            values.insert(key.to_string(), Value::Array(Vec::new()));
            bare_value_keys.insert(key.to_string());
            pending_list_key = Some(key.to_string());
            continue;
        }
        if key == "mcpServers" && has_unquoted_inline_mapping_item(raw_value) {
            invalid_nested_list_keys.insert(key.to_string());
        }
        values.insert(
            key.to_string(),
            parse_scalar_value(raw_value, key == "mcpServers"),
        );
    }

    (bare_value_keys, invalid_nested_list_keys, values)
}

fn parse_mcp_server_names(
    value: Option<&Value>,
    is_configured: bool,
    has_bare_value: bool,
    has_invalid_nested_value: bool,
) -> Value {
    if !is_configured {
        return super::js::undefined();
    }
    let Some(Value::Array(items)) = value else {
        return Value::Null;
    };
    if has_bare_value || has_invalid_nested_value {
        return Value::Null;
    }

    let mut names = Vec::with_capacity(items.len());
    for item in items {
        let Some(s) = item.as_str() else {
            return Value::Null;
        };
        let name = js_trim(s);
        if name.is_empty() {
            return Value::Null;
        }
        names.push(Value::String(name.to_string()));
    }
    Value::Array(names)
}

fn has_unquoted_inline_mapping_item(raw_value: &str) -> bool {
    let value = strip_inline_comment(js_trim(raw_value));
    if !(value.starts_with('[') && value.ends_with(']')) {
        return false;
    }
    split_top_level_list(&value[1..value.len() - 1], true, false)
        .iter()
        .any(|item| is_unquoted_mapping_value(item))
}

fn is_quoted(value: &str) -> bool {
    (value.starts_with('"') && value.ends_with('"'))
        || (value.starts_with('\'') && value.ends_with('\''))
}

fn is_unquoted_mapping_value(raw_value: &str) -> bool {
    let value = strip_inline_comment(js_trim(raw_value));
    if is_quoted(&value) {
        return false;
    }
    if value.starts_with('{') && value.ends_with('}') {
        return true;
    }
    value
        .find(':')
        .is_some_and(|i| i > 0 && value[i + 1..].chars().next().is_none_or(is_js_ws))
}

fn is_js_number_literal(s: &str) -> bool {
    let mut b = s.as_bytes();
    if matches!(b.first(), Some(b'+' | b'-')) {
        b = &b[1..];
    }
    let int_digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
    b = &b[int_digits..];
    let frac_digits = if b.first() == Some(&b'.') {
        b = &b[1..];
        let n = b.iter().take_while(|c| c.is_ascii_digit()).count();
        b = &b[n..];
        n
    } else {
        0
    };
    if int_digits == 0 && frac_digits == 0 {
        return false;
    }
    if matches!(b.first(), Some(b'e' | b'E')) {
        b = &b[1..];
        if matches!(b.first(), Some(b'+' | b'-')) {
            b = &b[1..];
        }
        let exp_digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
        if exp_digits == 0 {
            return false;
        }
        b = &b[exp_digits..];
    }
    b.is_empty()
}

fn parse_mcp_server_list_item(raw_value: &str) -> Value {
    let value = strip_inline_comment(js_trim(raw_value));
    if is_quoted(&value) {
        return Value::String(unquote_scalar(&value).to_string());
    }
    if value.starts_with('[') && value.ends_with(']') {
        return Value::Null;
    }
    if value.eq_ignore_ascii_case("null") || value == "~" {
        return Value::Null;
    }
    if value.eq_ignore_ascii_case("true") {
        return Value::Bool(true);
    }
    if value.eq_ignore_ascii_case("false") {
        return Value::Bool(false);
    }
    if is_js_number_literal(&value) {
        let n = value.parse::<f64>().unwrap_or(f64::NAN);
        return super::js::number(n);
    }
    Value::String(value)
}

fn parse_scalar_value(raw_value: &str, parse_inline_item_scalars: bool) -> Value {
    let value = strip_inline_comment(js_trim(raw_value));
    if value == "true" {
        return Value::Bool(true);
    }
    if value == "false" {
        return Value::Bool(false);
    }
    if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) {
        let n = value.parse::<f64>().unwrap_or(f64::NAN);
        return super::js::number(n);
    }
    if value.starts_with('[') && value.ends_with(']') {
        let items = split_top_level_list(
            &value[1..value.len() - 1],
            parse_inline_item_scalars,
            parse_inline_item_scalars,
        )
        .into_iter()
        .map(|item| {
            if parse_inline_item_scalars {
                parse_mcp_server_list_item(&item)
            } else {
                let cleaned = strip_inline_comment(js_trim(&item));
                Value::String(unquote_scalar(&cleaned).to_string())
            }
        })
        .collect();
        return Value::Array(items);
    }
    if value.starts_with('{') && value.ends_with('}') {
        return serde_json::from_str::<Value>(&value).unwrap_or_else(|_| Value::String(value));
    }
    Value::String(unquote_scalar(&value).to_string())
}

fn strip_inline_comment(value: &str) -> String {
    let mut quote: Option<char> = None;
    let mut prev: Option<char> = None;
    for (idx, ch) in value.char_indices() {
        if (ch == '"' || ch == '\'') && prev != Some('\\') {
            quote = if quote == Some(ch) {
                None
            } else {
                quote.or(Some(ch))
            };
        }
        if quote.is_none() && ch == '#' && prev.is_some_and(is_js_ws) {
            return js_trim_end(&value[..idx]).to_string();
        }
        prev = Some(ch);
    }
    value.to_string()
}

fn unquote_scalar(value: &str) -> &str {
    if is_quoted(value) {
        if value.len() >= 2 {
            &value[1..value.len() - 1]
        } else {
            ""
        }
    } else {
        value
    }
}

fn split_top_level_list(
    value: &str,
    track_container_depth: bool,
    preserve_empty_items: bool,
) -> Vec<String> {
    let mut items = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut brace_depth: usize = 0;
    let mut bracket_depth: usize = 0;
    let mut paren_depth: usize = 0;

    for ch in value.chars() {
        if (ch == '"' || ch == '\'') && quote.is_none() {
            quote = Some(ch);
            current.push(ch);
            continue;
        }
        if quote == Some(ch) {
            quote = None;
            current.push(ch);
            continue;
        }
        if quote.is_none() {
            if ch == '(' {
                paren_depth += 1;
            } else if ch == ')' {
                paren_depth = paren_depth.saturating_sub(1);
            }
            if track_container_depth {
                match ch {
                    '{' => brace_depth += 1,
                    '}' => brace_depth = brace_depth.saturating_sub(1),
                    '[' => bracket_depth += 1,
                    ']' => bracket_depth = bracket_depth.saturating_sub(1),
                    _ => {}
                }
            }
            if paren_depth == 0 && brace_depth == 0 && bracket_depth == 0 && ch == ',' {
                let trimmed = js_trim(&current);
                if !trimmed.is_empty() || preserve_empty_items {
                    items.push(trimmed.to_string());
                }
                current.clear();
                continue;
            }
        }
        current.push(ch);
    }

    let trimmed = js_trim(&current);
    if !trimmed.is_empty() {
        items.push(trimmed.to_string());
    }
    items
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn splits_frontmatter_and_handles_bom_crlf() {
        let out = split_markdown_frontmatter("\u{FEFF}---\r\nname: bot\r\n---\r\nhello".into())
            .expect("ok");
        assert_eq!(out, json!({"frontmatter": "name: bot", "body": "hello"}));

        let plain = split_markdown_frontmatter("no frontmatter".into()).expect("ok");
        assert_eq!(plain, json!({"body": "no frontmatter"}));
    }

    #[test]
    fn parses_agent_frontmatter_and_mcp_servers() {
        let fm = "name: reviewer # comment\ntools:\nmcpServers:\n  - github\n  - 'linear'\ncount: 42\nmeta: {\"a\": 1}";
        let out = parse_agent_frontmatter(fm.into()).expect("ok");
        assert_eq!(out["mcpServers"], json!(["github", "linear"]));
        assert!(out["values"].get("tools").is_none());
        assert_eq!(out["values"]["name"], json!("reviewer"));
        assert_eq!(out["values"]["count"], json!(42));
        assert_eq!(out["values"]["meta"], json!({"a": 1}));
    }

    #[test]
    fn rejects_invalid_mcp_servers_structures() {
        let nested = parse_agent_frontmatter("mcpServers:\n  foo: bar".into()).expect("ok");
        assert_eq!(nested["mcpServers"], Value::Null);

        let inline_map = parse_agent_frontmatter("mcpServers: [a, {b: 1}]".into()).expect("ok");
        assert_eq!(inline_map["mcpServers"], Value::Null);

        let unconfigured = parse_agent_frontmatter("name: a".into()).expect("ok");
        assert!(crate::gated::js::is_undefined(&unconfigured["mcpServers"]));
    }

    #[test]
    fn handles_single_quote_char_without_panic() {
        let out = parse_agent_frontmatter("name: \"".into()).expect("ok");
        assert_eq!(out["values"]["name"], json!(""));
    }
}
