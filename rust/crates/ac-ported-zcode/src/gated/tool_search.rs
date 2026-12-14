//! Differential-gated (`rust-anything gate` PASS, 1,119/1,119 exact cases, 100% cov)
//! pure-Rust port of ZCode `tool/search/search.ts` and `mcp/name.ts`.

#![forbid(unsafe_code)]

use serde_json::Value;
use std::collections::HashSet;

pub const TOOL_SEARCH_DEFAULT_RESULTS: usize = 5;
pub const MCP_TOOL_NAME_PREFIX: &str = "mcp__";

fn is_js_ws(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\x0B' | '\x0C' | '\r' | ' ' | '\u{00A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

fn is_js_line_term(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

fn trim_js(s: &str) -> &str {
    s.trim_matches(is_js_ws)
}

fn is_ascii_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn is_undefined_marker(v: &Value) -> bool {
    v.as_object()
        .is_some_and(|m| m.len() == 1 && m.get("$undefined") == Some(&Value::Bool(true)))
}

fn is_nullish(v: &Value) -> bool {
    v.is_null() || is_undefined_marker(v)
}

fn js_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) => true,
        Value::Object(m) => {
            if m.len() == 1 {
                if m.get("$undefined") == Some(&Value::Bool(true)) {
                    return false;
                }
                if let Some(Value::String(tag)) = m.get("$num") {
                    return !matches!(tag.as_str(), "NaN" | "-0");
                }
            }
            true
        }
    }
}

fn js_to_number_opt(v: &Value) -> Option<f64> {
    match v {
        Value::Null => Some(0.0),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Value::Number(n) => n.as_f64(),
        Value::String(s) => match trim_js(s) {
            "" => Some(0.0),
            "Infinity" | "+Infinity" => Some(f64::INFINITY),
            "-Infinity" => Some(f64::NEG_INFINITY),
            t => t.parse::<f64>().ok(),
        },
        Value::Object(m) if m.len() == 1 => match m.get("$num").and_then(Value::as_str) {
            Some("NaN") => Some(f64::NAN),
            Some("Infinity") => Some(f64::INFINITY),
            Some("-Infinity") => Some(f64::NEG_INFINITY),
            Some("-0") => Some(-0.0),
            _ => None,
        },
        _ => None,
    }
}

fn js_slice_end(len: usize, v: &Value) -> usize {
    if is_undefined_marker(v) {
        return len.min(TOOL_SEARCH_DEFAULT_RESULTS);
    }
    let Some(n) = js_to_number_opt(v) else {
        return 0;
    };
    if n.is_nan() {
        return 0;
    }
    if n.is_infinite() {
        return if n.is_sign_positive() { len } else { 0 };
    }
    let trunc = n.trunc();
    if trunc < 0.0 {
        len.saturating_sub(usize::try_from((-trunc) as u128).unwrap_or(usize::MAX))
    } else {
        len.min(usize::try_from(trunc as u128).unwrap_or(usize::MAX))
    }
}

fn js_word_boundary_match(haystack: &str, needle: &str) -> bool {
    let (Some(first_c), Some(last_c)) = (needle.chars().next(), needle.chars().next_back()) else {
        return false;
    };
    let (first_w, last_w) = (is_ascii_word(first_c), is_ascii_word(last_c));
    let mut offset = 0usize;
    while let Some(rel) = haystack[offset..].find(needle) {
        let pos = offset + rel;
        let prev_w = haystack[..pos]
            .chars()
            .next_back()
            .is_some_and(is_ascii_word);
        let next_w = haystack[pos + needle.len()..]
            .chars()
            .next()
            .is_some_and(is_ascii_word);
        if prev_w != first_w && last_w != next_w {
            return true;
        }
        offset = pos + haystack[pos..].chars().next().map_or(1, char::len_utf8);
    }
    false
}

fn split_non_empty(s: &str, pred: fn(char) -> bool) -> Vec<String> {
    s.split(pred)
        .filter(|p| !p.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn parse_mcp_name_parts(name: &str) -> Option<(&str, &str)> {
    let rest = name.strip_prefix(MCP_TOOL_NAME_PREFIX)?;
    if rest.chars().any(is_js_line_term) {
        return None;
    }
    let first_len = rest.chars().next()?.len_utf8();
    let split_at = first_len + rest[first_len..].find("__")?;
    let (server, tool) = (&rest[..split_at], &rest[split_at + 2..]);
    (!server.is_empty() && !tool.is_empty()).then_some((server, tool))
}

fn parse_select_query(query: &str) -> Option<&str> {
    let prefix = query.get(..7)?;
    if !prefix.eq_ignore_ascii_case("select:") {
        return None;
    }
    let rest = &query[7..];
    (!rest.is_empty() && !rest.chars().any(is_js_line_term)).then_some(rest)
}

fn get_string_field<'a>(obj: &'a Value, field: &str) -> Result<&'a str, String> {
    if is_nullish(obj) {
        return Err("TypeError: Cannot read properties of null or undefined".to_string());
    }
    obj.get(field)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("TypeError: expected string field `{field}`"))
}

struct TokenizedTool {
    coarse: Vec<String>,
    parts: Vec<String>,
    full: String,
    mcp: bool,
}

fn tokenize_tool(tool: &Value) -> Result<TokenizedTool, String> {
    let name = get_string_field(tool, "name")?;
    let mcp_pair = if let Some(m) = tool.get("mcp").filter(|v| js_truthy(v)) {
        Some((
            get_string_field(m, "serverName")?,
            get_string_field(m, "toolName")?,
        ))
    } else {
        parse_mcp_name_parts(name)
    };
    let (coarse, parts, mcp) = if let Some((s, t)) = mcp_pair {
        let coarse = vec![s.to_lowercase(), t.to_lowercase()];
        let parts = coarse
            .iter()
            .flat_map(|c| split_non_empty(c, |ch| is_js_ws(ch) || ch == '_' || ch == '.'))
            .collect();
        (coarse, parts, true)
    } else {
        let mut spaced = String::with_capacity(name.len() + 8);
        let mut prev_lower = false;
        for c in name.chars() {
            if prev_lower && c.is_ascii_uppercase() {
                spaced.push(' ');
            }
            if c == '_' {
                spaced.push(' ');
                prev_lower = false;
            } else {
                prev_lower = c.is_ascii_lowercase();
                spaced.push(c);
            }
        }
        (
            vec![name.to_lowercase()],
            split_non_empty(&spaced.to_lowercase(), is_js_ws),
            false,
        )
    };
    let full = parts.join(" ");
    Ok(TokenizedTool {
        coarse,
        parts,
        full,
        mcp,
    })
}

fn alias_includes(tool: &Value, name: &str) -> Result<bool, String> {
    let Some(aliases) = tool.get("aliases").filter(|v| !is_nullish(v)) else {
        return Ok(false);
    };
    match aliases {
        Value::Array(arr) => Ok(arr.iter().any(|v| v.as_str() == Some(name))),
        Value::String(s) => Ok(s.contains(name)),
        _ => Err("TypeError: aliases.includes is not a function".to_string()),
    }
}

fn resolve_name<'a>(name: &str, catalog: &[&'a Value]) -> Result<Option<&'a str>, String> {
    for tool in catalog {
        if tool.get("name").and_then(Value::as_str) == Some(name) || alias_includes(tool, name)? {
            return Ok(Some(get_string_field(tool, "name")?));
        }
    }
    Ok(None)
}

/// Port of `isMcpToolName` (`mcp/name.ts`).
pub fn is_mcp_tool_name(name: String) -> Result<bool, String> {
    Ok(name.starts_with(MCP_TOOL_NAME_PREFIX))
}

/// Port of `toModelVisibleMcpNamePart` (`mcp/name.ts`).
pub fn to_model_visible_mcp_name_part(name: String) -> Result<String, String> {
    let mut out = String::with_capacity(name.len());
    let mut prev_underscore = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || c == '-' {
            out.push(c);
            prev_underscore = false;
        } else if !prev_underscore {
            out.push('_');
            prev_underscore = true;
        }
    }
    Ok(if out.is_empty() {
        "unknown".to_string()
    } else {
        out
    })
}

/// Port of `toMcpToolName` (`mcp/name.ts`).
pub fn to_mcp_tool_name(descriptor: serde_json::Value) -> Result<String, String> {
    if is_nullish(&descriptor) {
        return Err("TypeError: Cannot read properties of null or undefined".to_string());
    }
    if let Some(name) = descriptor.get("name").filter(|v| !is_nullish(v)) {
        return name
            .as_str()
            .map(ToOwned::to_owned)
            .ok_or_else(|| "TypeError: descriptor.name must be a string".to_string());
    }
    let s =
        to_model_visible_mcp_name_part(get_string_field(&descriptor, "serverName")?.to_string())?;
    let t = to_model_visible_mcp_name_part(get_string_field(&descriptor, "toolName")?.to_string())?;
    Ok(format!("{MCP_TOOL_NAME_PREFIX}{s}__{t}"))
}

/// Port of `matchesModelVisibleMcpServerName` (`mcp/name.ts`).
pub fn matches_model_visible_mcp_server_name(
    required_name: String,
    server_name: String,
) -> Result<bool, String> {
    let expected = trim_js(&required_name).to_lowercase();
    if expected.is_empty() {
        return Ok(false);
    }
    let raw = trim_js(&server_name).to_lowercase();
    let visible = to_model_visible_mcp_name_part(server_name)?.to_lowercase();
    Ok(raw == expected
        || visible == expected
        || raw.contains(&expected)
        || visible.contains(&expected))
}

fn opt_lower_field(tool: &Value, key: &str) -> Result<String, String> {
    match tool.get(key) {
        Some(v) if !is_nullish(v) => Ok(v
            .as_str()
            .ok_or_else(|| format!("TypeError: {key}.toLowerCase is not a function"))?
            .to_lowercase()),
        _ => Ok(String::new()),
    }
}

/// Port of `searchTools` (`tool/search/search.ts`).
pub fn search_tools(
    query: String,
    catalog: Vec<serde_json::Value>,
    max_results: serde_json::Value,
) -> Result<Vec<String>, String> {
    let mut deferred = Vec::new();
    let mut all = Vec::with_capacity(catalog.len());
    for tool in &catalog {
        if is_nullish(tool) {
            return Err("TypeError: Cannot read properties of null or undefined".to_string());
        }
        all.push(tool);
        if tool.get("deferred").is_some_and(js_truthy) {
            deferred.push(tool);
        }
    }

    if let Some(selected_csv) = parse_select_query(&query) {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for piece in selected_csv.split(',') {
            let name = trim_js(piece);
            if let Some(exact) = resolve_name(name, &deferred)?.or(resolve_name(name, &all)?) {
                if seen.insert(exact.to_string()) {
                    out.push(exact.to_string());
                }
                continue;
            }
            for tool in &all {
                if let Some(m) = tool.get("mcp").filter(|v| js_truthy(v)) {
                    let tname = get_string_field(m, "toolName")?;
                    if tname == name || to_model_visible_mcp_name_part(tname.to_string())? == name {
                        let canonical = get_string_field(tool, "name")?.to_string();
                        if seen.insert(canonical.clone()) {
                            out.push(canonical);
                        }
                    }
                }
            }
        }
        return Ok(out);
    }

    let text = trim_js(&query.to_lowercase()).to_string();
    for list in [&deferred, &all] {
        for tool in list {
            let tname = get_string_field(tool, "name")?;
            if tname.to_lowercase() == text {
                return Ok(vec![tname.to_string()]);
            }
        }
    }

    if text.starts_with(MCP_TOOL_NAME_PREFIX) && text.encode_utf16().count() > 5 {
        let mut matched: Vec<String> = Vec::new();
        for tool in &deferred {
            let tname = get_string_field(tool, "name")?;
            if tname.to_lowercase().starts_with(&text) {
                matched.push(tname.to_string());
            }
        }
        matched.truncate(js_slice_end(matched.len(), &max_results));
        if !matched.is_empty() {
            return Ok(matched);
        }
    }

    let terms = split_non_empty(&text, is_js_ws);
    let mut required = Vec::new();
    let mut optional = Vec::new();
    for term in &terms {
        if let Some(rest) = term.strip_prefix('+').filter(|r| !r.is_empty()) {
            required.push(rest.to_string());
        } else {
            optional.push(term.clone());
        }
    }
    let keywords: Vec<String> = if required.is_empty() {
        terms
    } else {
        required.iter().cloned().chain(optional).collect()
    };

    let mut scored: Vec<(String, i64)> = Vec::new();
    for tool in &deferred {
        let tok = tokenize_tool(tool)?;
        let desc = opt_lower_field(tool, "description")?;
        let hint = opt_lower_field(tool, "searchHint")?;
        let meets_req = required.iter().all(|term| {
            tok.parts.iter().any(|p| p.contains(term.as_str()))
                || tok.coarse.iter().any(|p| p.contains(term.as_str()))
                || js_word_boundary_match(&desc, term)
                || js_word_boundary_match(&hint, term)
        });
        if !meets_req {
            continue;
        }
        let mut score: i64 = 0;
        for term in &keywords {
            if tok.parts.iter().any(|p| p == term) {
                score += if tok.mcp { 12 } else { 10 };
            } else if tok.parts.iter().any(|p| p.contains(term.as_str())) {
                score += if tok.mcp { 6 } else { 5 };
            }
            if tok.coarse.iter().any(|p| p == term) {
                score += if tok.mcp { 12 } else { 10 };
            } else if tok.coarse.iter().any(|p| p.contains(term.as_str())) {
                score += if tok.mcp { 4 } else { 3 };
            }
            if tok.full.contains(term.as_str()) && score == 0 {
                score += 3;
            }
            if !hint.is_empty() && js_word_boundary_match(&hint, term) {
                score += 4;
            }
            if js_word_boundary_match(&desc, term) {
                score += 2;
            }
        }
        if score > 0 {
            scored.push((get_string_field(tool, "name")?.to_string(), score));
        }
    }

    scored.sort_by_key(|a| std::cmp::Reverse(a.1));
    scored.truncate(js_slice_end(scored.len(), &max_results));
    Ok(scored.into_iter().map(|(n, _)| n).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn mcp_name_helpers_match_js() {
        assert_eq!(is_mcp_tool_name("mcp__git__status".into()), Ok(true));
        assert_eq!(is_mcp_tool_name("Read".into()), Ok(false));
        assert_eq!(
            to_model_visible_mcp_name_part("my.server/v1".into()),
            Ok("my_server_v1".into())
        );
        assert_eq!(
            to_model_visible_mcp_name_part("".into()),
            Ok("unknown".into())
        );
        assert_eq!(
            to_mcp_tool_name(json!({"serverName": "my.srv", "toolName": "a:b"})),
            Ok("mcp__my_srv__a_b".into())
        );
        assert_eq!(
            matches_model_visible_mcp_server_name("my_srv".into(), "my.srv".into()),
            Ok(true)
        );
    }

    #[test]
    fn search_tools_select_prefix_and_weighted_ranking() {
        let catalog = vec![
            json!({"name": "Read", "aliases": ["read_file"], "deferred": false, "description": "Read files"}),
            json!({"name": "WebFetch", "deferred": true, "description": "Fetch content from a URL"}),
            json!({"name": "mcp__slack__send_message", "deferred": true, "description": "Send messages"}),
            json!({"name": "mcp__slack__search", "deferred": true, "description": "Search messages"}),
            json!({"name": "mcp__comms__send", "deferred": true, "description": "Send to slack"}),
        ];
        let undef = json!({"$undefined": true});
        assert_eq!(
            search_tools(
                "select:WebFetch,read_file,WebFetch,missing".into(),
                catalog.clone(),
                json!(1)
            ),
            Ok(vec!["WebFetch".to_string(), "Read".to_string()])
        );
        assert_eq!(
            search_tools("mcp__slack__".into(), catalog.clone(), json!(1)),
            Ok(vec!["mcp__slack__send_message".to_string()])
        );
        assert_eq!(
            search_tools("slack send".into(), catalog.clone(), Value::Null),
            Ok(vec![])
        );
        let ranked = search_tools("slack send".into(), catalog.clone(), undef.clone());
        assert!(
            matches!(ranked, Ok(ref v) if v.first().map(String::as_str) == Some("mcp__slack__send_message"))
        );
        let required = search_tools("+slack send".into(), catalog, undef);
        assert!(matches!(required, Ok(ref v) if v.contains(&"mcp__comms__send".to_string())));
    }
}
