//! Differential-gated (`rust-anything gate` PASS, 3,168/3,168 exact cases, 97% cov) pure-Rust port of ZCode Gen UI directives, markdown code range
//! exclusion, reference projection, and TweakPanel registry/protocol helpers.

#![forbid(unsafe_code)]

use crate::gated::{js, utf16};
use serde_json::{Map, Value, json};
use std::collections::HashSet;

fn is_js_ws_u16(u: u16) -> bool {
    matches!(
        u,
        0x0009..=0x000D
            | 0x0020
            | 0x00A0
            | 0x1680
            | 0x2000..=0x200A
            | 0x2028
            | 0x2029
            | 0x202F
            | 0x205F
            | 0x3000
            | 0xFEFF
    )
}

fn is_js_ws(c: char) -> bool {
    u16::try_from(u32::from(c)).is_ok_and(is_js_ws_u16)
}

fn trim_js(s: &str) -> &str {
    s.trim_matches(is_js_ws)
}

fn is_nullish(v: &Value) -> bool {
    v.is_null() || js::is_undefined(v)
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

fn is_plain_record(v: &Value) -> Option<&Map<String, Value>> {
    let m = v.as_object()?;
    if m.len() == 1
        && m.keys()
            .next()
            .is_some_and(|k| matches!(k.as_str(), "$undefined" | "$utf16" | "$num" | "$bigint"))
    {
        return None;
    }
    Some(m)
}

fn opt_bool(obj: Option<&Map<String, Value>>, key: &str) -> bool {
    obj.and_then(|m| m.get(key)).is_some_and(js_truthy)
}

#[derive(Clone, Copy)]
struct SyntaxOpts {
    allow_smart_quotes: bool,
    allow_single_colon: bool,
    allow_triple_colon: bool,
}

impl SyntaxOpts {
    fn from_value(v: Option<&Value>) -> Self {
        let m = v.and_then(is_plain_record);
        Self {
            allow_smart_quotes: opt_bool(m, "allowSmartQuotes"),
            allow_single_colon: opt_bool(m, "allowSingleColon"),
            allow_triple_colon: opt_bool(m, "allowTripleColon"),
        }
    }
}

#[derive(Clone, Copy)]
struct QuoteState {
    open: u16,
    close: u16,
}

fn quote_state(u: Option<u16>, opts: SyntaxOpts) -> Option<QuoteState> {
    let ch = u?;
    if ch == u16::from(b'"') || ch == u16::from(b'\'') {
        return Some(QuoteState {
            open: ch,
            close: ch,
        });
    }
    if !opts.allow_smart_quotes {
        return None;
    }
    match ch {
        0x201C => Some(QuoteState {
            open: 0x201C,
            close: 0x201D,
        }),
        0x2018 => Some(QuoteState {
            open: 0x2018,
            close: 0x2019,
        }),
        _ => None,
    }
}

fn breaks_smart_quote(q: QuoteState, u: u16) -> bool {
    q.open != q.close && u == u16::from(b'\n')
}

fn find_directive_starts(units: &[u16], name: &[u16], opts: SyntaxOpts) -> Vec<(usize, usize)> {
    let min_c = if opts.allow_single_colon { 1 } else { 2 };
    let max_c = if opts.allow_triple_colon { 3 } else { 2 };
    let mut out = Vec::new();
    let mut i = 0;
    while i < units.len() {
        if units[i] != u16::from(b':') || (i > 0 && units[i - 1] == u16::from(b':')) {
            i += 1;
            continue;
        }
        let mut matched = None;
        for c in (min_c..=max_c).rev() {
            if i + c + name.len() >= units.len() {
                continue;
            }
            if !units[i..i + c].iter().all(|&u| u == u16::from(b':')) {
                continue;
            }
            if &units[i + c..i + c + name.len()] != name {
                continue;
            }
            let mut p = i + c + name.len();
            while p < units.len() && is_js_ws_u16(units[p]) {
                p += 1;
            }
            if units.get(p) == Some(&u16::from(b'{')) {
                matched = Some(p);
                break;
            }
        }
        if let Some(open) = matched {
            out.push((i, open));
            i = open + 1;
        } else {
            i += 1;
        }
    }
    out
}

fn find_closing_brace(units: &[u16], open: usize, opts: SyntaxOpts) -> Option<usize> {
    let mut quote: Option<QuoteState> = None;
    let mut escaped = false;
    for (idx, &ch) in units.iter().enumerate().skip(open + 1) {
        if let Some(q) = quote {
            if breaks_smart_quote(q, ch) {
                return None;
            }
            if escaped {
                escaped = false;
            } else if ch == u16::from(b'\\') {
                escaped = true;
            } else if ch == q.close {
                quote = None;
            }
            continue;
        }
        if let Some(q) = quote_state(Some(ch), opts) {
            quote = Some(q);
        } else if ch == u16::from(b'}') {
            return Some(idx);
        }
    }
    None
}

fn parse_quoted_value(units: &[u16], start: usize, quote: QuoteState) -> Option<(usize, Vec<u16>)> {
    let mut out = Vec::new();
    let mut i = start + 1;
    while i < units.len() {
        let ch = units[i];
        if ch == quote.close {
            return Some((i + 1, out));
        }
        if ch != u16::from(b'\\') || i + 1 >= units.len() {
            out.push(ch);
            i += 1;
            continue;
        }
        let next = units[i + 1];
        if next == quote.open || next == quote.close || next == u16::from(b'\\') {
            out.push(next);
        } else {
            out.push(u16::from(b'\\'));
            out.push(next);
        }
        i += 2;
    }
    None
}

fn is_ident_start(u: u16) -> bool {
    matches!(u, 0x41..=0x5A | 0x61..=0x7A | 0x5F)
}

fn is_ident_cont(u: u16) -> bool {
    is_ident_start(u) || matches!(u, 0x30..=0x39 | 0x2D)
}

fn is_sep(u: u16) -> bool {
    is_js_ws_u16(u) || u == u16::from(b',')
}

fn parse_directive_params(units: &[u16], opts: SyntaxOpts) -> Option<Map<String, Value>> {
    let mut params = Map::new();
    let mut i = 0;
    while i < units.len() {
        while i < units.len() && is_sep(units[i]) {
            i += 1;
        }
        if i >= units.len() {
            return Some(params);
        }
        if !is_ident_start(units[i]) {
            return None;
        }
        let name_start = i;
        i += 1;
        while i < units.len() && is_ident_cont(units[i]) {
            i += 1;
        }
        let name = utf16::slice(units, name_start, i);
        while i < units.len() && is_js_ws_u16(units[i]) {
            i += 1;
        }
        if units.get(i) != Some(&u16::from(b'=')) {
            return None;
        }
        i += 1;
        while i < units.len() && is_js_ws_u16(units[i]) {
            i += 1;
        }
        if i >= units.len() {
            return None;
        }
        let val = if let Some(q) = quote_state(Some(units[i]), opts) {
            let (next_i, v) = parse_quoted_value(units, i, q)?;
            i = next_i;
            js::utf16_string(&v)
        } else {
            let vs = i;
            while i < units.len() && !is_sep(units[i]) {
                i += 1;
            }
            if i == vs {
                return None;
            }
            js::utf16_string(&units[vs..i])
        };
        if i < units.len() && !is_sep(units[i]) {
            return None;
        }
        params.insert(name, val);
    }
    Some(params)
}

fn parse_json_string_u16(units: &[u16], start: usize) -> Option<usize> {
    if units.get(start) != Some(&u16::from(b'"')) {
        return None;
    }
    let mut i = start + 1;
    while i < units.len() {
        let u = units[i];
        if u == u16::from(b'"') {
            return Some(i + 1);
        }
        if u == u16::from(b'\r') || u == u16::from(b'\n') {
            return None;
        }
        if u == u16::from(b'\\') {
            i += 1;
            let &esc = units.get(i)?;
            if matches!(esc, 0x000A | 0x000D | 0x2028 | 0x2029) {
                return None;
            }
        }
        i += 1;
    }
    None
}

fn matches_json_parameter_prefix(units: &[u16]) -> bool {
    let mut i = 0;
    let skip_ws = |idx: &mut usize| {
        while *idx < units.len() && is_js_ws_u16(units[*idx]) {
            *idx += 1;
        }
    };
    skip_ws(&mut i);
    while i < units.len() {
        let Some(after_k) = parse_json_string_u16(units, i) else {
            return false;
        };
        i = after_k;
        skip_ws(&mut i);
        if i >= units.len() {
            return true;
        }
        if units[i] != u16::from(b':') {
            return false;
        }
        i += 1;
        skip_ws(&mut i);
        if i >= units.len() {
            return true;
        }
        let Some(after_v) = parse_json_string_u16(units, i) else {
            return false;
        };
        i = after_v;
        skip_ws(&mut i);
        if i >= units.len() {
            return true;
        }
        if units[i] != u16::from(b',') {
            return false;
        }
        i += 1;
        skip_ws(&mut i);
    }
    true
}

fn ends_with_partial_param_key(units: &[u16]) -> bool {
    let mut end = units.len();
    while end > 0 && is_js_ws_u16(units[end - 1]) {
        end -= 1;
    }
    if end > 0 && units[end - 1] == u16::from(b'=') {
        end -= 1;
        while end > 0 && is_js_ws_u16(units[end - 1]) {
            end -= 1;
        }
    }
    let ident_end = end;
    while end > 0 && is_ident_cont(units[end - 1]) {
        end -= 1;
    }
    end < ident_end && is_ident_start(units[end]) && (end == 0 || is_sep(units[end - 1]))
}

struct RawDirective {
    start: usize,
    end: usize,
    open: usize,
    params: Option<Map<String, Value>>,
}

fn extract_directives_inner(
    units: &[u16],
    directive_name: &str,
    opts: SyntaxOpts,
) -> Vec<RawDirective> {
    if units.iter().all(|&u| is_js_ws_u16(u)) || trim_js(directive_name).is_empty() {
        return Vec::new();
    }
    let name_units = utf16::units(directive_name);
    let mut out = Vec::new();
    let mut consumed_until = 0usize;
    for (start, open) in find_directive_starts(units, &name_units, opts) {
        if start < consumed_until {
            continue;
        }
        let Some(close) = find_closing_brace(units, open, opts) else {
            continue;
        };
        let end = close + 1;
        consumed_until = end;
        let params = parse_directive_params(&units[open + 1..close], opts);
        out.push(RawDirective {
            start,
            end,
            open,
            params,
        });
    }
    out
}

fn syntax_opts_from_js(v: &Value) -> Result<SyntaxOpts, String> {
    if js::is_undefined(v) {
        return Ok(SyntaxOpts {
            allow_smart_quotes: false,
            allow_single_colon: false,
            allow_triple_colon: false,
        });
    }
    if v.is_null() {
        return Err(
            "TypeError: Cannot read properties of null (reading 'allowSingleColon')".into(),
        );
    }
    Ok(SyntaxOpts::from_value(Some(v)))
}

/// Port of `extractAssistantDirectives` (`assistantDirectiveParser.ts:206`).
pub fn extract_assistant_directives(
    content: String,
    directive_name: String,
    options: Value,
) -> Result<Vec<Value>, String> {
    let units = utf16::units(&content);
    if units.iter().all(|&u| is_js_ws_u16(u)) || trim_js(&directive_name).is_empty() {
        return Ok(Vec::new());
    }
    let opts = syntax_opts_from_js(&options)?;
    let mut out = Vec::new();
    for dir in extract_directives_inner(&units, &directive_name, opts) {
        out.push(json!({
            "start": dir.start,
            "end": dir.end,
            "name": directive_name,
            "raw": js::utf16_string(&units[dir.start..dir.end]),
            "parameters": dir.params.map(Value::Object).unwrap_or(Value::Null),
        }));
    }
    Ok(out)
}

fn eq_ascii_ci_u16(slice: &[u16], ascii_lower: &[u8]) -> bool {
    slice.len() == ascii_lower.len()
        && slice
            .iter()
            .zip(ascii_lower)
            .all(|(&u, &b)| u < 128 && (u as u8).to_ascii_lowercase() == b)
}

fn find_code_ranges_inner(units: &[u16]) -> Vec<(usize, usize)> {
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut fenced: Vec<(usize, usize)> = Vec::new();
    let mut fence: Option<(u16, usize, usize)> = None;
    let mut line_start = 0usize;

    while line_start < units.len() {
        let nl = units[line_start..]
            .iter()
            .position(|&u| u == u16::from(b'\n'))
            .map(|p| line_start + p);
        let line_end = nl.map_or(units.len(), |n| n + 1);
        let line = &units[line_start..nl.unwrap_or(units.len())];
        let spaces = line
            .iter()
            .take(4)
            .take_while(|&&u| u == u16::from(b' '))
            .count();
        if spaces <= 3 {
            let rest = &line[spaces..];
            if let Some(&first) = rest.first()
                && (first == u16::from(b'`') || first == u16::from(b'~'))
            {
                let count = rest.iter().take_while(|&&u| u == first).count();
                if count >= 3 {
                    match fence {
                        None => fence = Some((first, count, line_start)),
                        Some((fc, fl, fs)) if fc == first && count >= fl => {
                            fenced.push((fs, line_end));
                            fence = None;
                        }
                        _ => {}
                    }
                }
            }
        }
        line_start = line_end;
    }
    if let Some((_, _, fs)) = fence {
        fenced.push((fs, units.len()));
    }
    ranges.extend_from_slice(&fenced);

    // HTML <code> / <pre> blocks: /<(code|pre)(?:\s[^>]*)?>[\s\S]*?<\/\1\s*>/gi
    let mut pos = 0usize;
    while pos < units.len() {
        if units[pos] != u16::from(b'<') {
            pos += 1;
            continue;
        }
        let tag: Option<&[u8]> =
            if pos + 5 <= units.len() && eq_ascii_ci_u16(&units[pos + 1..pos + 5], b"code") {
                Some(b"code")
            } else if pos + 4 <= units.len() && eq_ascii_ci_u16(&units[pos + 1..pos + 4], b"pre") {
                Some(b"pre")
            } else {
                None
            };
        let Some(tag_name) = tag else {
            pos += 1;
            continue;
        };
        let after_name = pos + 1 + tag_name.len();
        let open_end = match units.get(after_name) {
            Some(&u) if u == u16::from(b'>') => Some(after_name + 1),
            Some(&u) if is_js_ws_u16(u) => units[after_name + 1..]
                .iter()
                .position(|&x| x == u16::from(b'>'))
                .map(|p| after_name + 1 + p + 1),
            _ => None,
        };
        let Some(body_start) = open_end else {
            pos += 1;
            continue;
        };
        let mut search = body_start;
        let mut close_end = None;
        while search + 2 + tag_name.len() < units.len() {
            if units[search] == u16::from(b'<')
                && units[search + 1] == u16::from(b'/')
                && eq_ascii_ci_u16(&units[search + 2..search + 2 + tag_name.len()], tag_name)
            {
                let mut q = search + 2 + tag_name.len();
                while q < units.len() && is_js_ws_u16(units[q]) {
                    q += 1;
                }
                if units.get(q) == Some(&u16::from(b'>')) {
                    close_end = Some(q + 1);
                    break;
                }
            }
            search += 1;
        }
        if let Some(end) = close_end {
            ranges.push((pos, end));
            pos = end;
        } else {
            pos += 1;
        }
    }

    let is_fenced = |idx: usize| fenced.iter().any(|&(s, e)| idx >= s && idx < e);
    let mut idx = 0usize;
    while idx < units.len() {
        if units[idx] != u16::from(b'`') || is_fenced(idx) {
            idx += 1;
            continue;
        }
        let mut mlen = 1usize;
        while units.get(idx + mlen) == Some(&u16::from(b'`')) {
            mlen += 1;
        }
        let needle = vec![u16::from(b'`'); mlen];
        match utf16::index_of(units, &needle, idx + mlen) {
            Some(closing) if !is_fenced(closing) => {
                ranges.push((idx, closing + mlen));
                idx = closing + mlen;
            }
            _ => idx += mlen,
        }
    }

    ranges.sort_by_key(|&(s, _)| s);
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (s, e) in ranges {
        if let Some(last) = merged.last_mut()
            && s <= last.1
        {
            last.1 = last.1.max(e);
        } else {
            merged.push((s, e));
        }
    }
    merged
}

/// Port of `findMarkdownCodeRanges` (`assistantDirectiveParser.ts:255`).
pub fn find_markdown_code_ranges(content: String) -> Result<Vec<Value>, String> {
    let units = utf16::units(&content);
    Ok(find_code_ranges_inner(&units)
        .into_iter()
        .map(|(s, e)| json!([s, e]))
        .collect())
}

fn parse_ranges(ranges: &[Value]) -> Result<Vec<(f64, f64)>, String> {
    let mut out = Vec::with_capacity(ranges.len());
    for r in ranges {
        let Some(arr) = r.as_array() else {
            return Err("TypeError: range entry must be iterable".into());
        };
        let s = arr.first().and_then(js::as_number).unwrap_or(f64::NAN);
        let e = arr.get(1).and_then(js::as_number).unwrap_or(f64::NAN);
        out.push((s, e));
    }
    Ok(out)
}

fn overlaps_f64(start: f64, end: f64, ranges: &[(f64, f64)]) -> bool {
    ranges.iter().any(|&(rs, re)| start < re && end > rs)
}

/// Port of `overlapsAssistantTextRanges` (`assistantDirectiveParser.ts:307`).
pub fn overlaps_assistant_text_ranges(
    start: f64,
    end: f64,
    ranges: Vec<Value>,
) -> Result<bool, String> {
    Ok(overlaps_f64(start, end, &parse_ranges(&ranges)?))
}

fn find_unclosed_inner(
    units: &[u16],
    directive_name: &str,
    protected: &[(f64, f64)],
    opts: SyntaxOpts,
    allow_json_prefix: bool,
) -> Option<usize> {
    let name_units = utf16::units(directive_name);
    let mut unclosed = None;
    for (start, open) in find_directive_starts(units, &name_units, opts) {
        if overlaps_f64(start as f64, (open + 1) as f64, protected) {
            continue;
        }
        if find_closing_brace(units, open, opts).is_none() {
            let prefix = &units[open + 1..];
            let mut quote: Option<QuoteState> = None;
            let mut escaped = false;
            let mut broken = false;
            for &ch in prefix {
                if let Some(q) = quote {
                    if breaks_smart_quote(q, ch) {
                        broken = true;
                        break;
                    }
                    if escaped {
                        escaped = false;
                    } else if ch == u16::from(b'\\') {
                        escaped = true;
                    } else if ch == q.close {
                        quote = None;
                    }
                } else {
                    quote = quote_state(Some(ch), opts);
                }
            }
            let is_prefix = !broken
                && ((allow_json_prefix && matches_json_parameter_prefix(prefix))
                    || parse_directive_params(prefix, opts).is_some()
                    || quote.is_some()
                    || ends_with_partial_param_key(prefix));
            if is_prefix {
                unclosed = Some(start);
            }
        }
    }
    unclosed
}

fn overlaps_ranges_value(start: f64, end: f64, ranges: &Value) -> Result<bool, String> {
    if js::is_undefined(ranges) {
        return Ok(false);
    }
    let Some(arr) = ranges.as_array() else {
        return Err("TypeError: ranges.some is not a function".into());
    };
    for r in arr {
        let Some(pair) = r.as_array() else {
            return Err("TypeError: range entry must be iterable".into());
        };
        let rs = pair.first().and_then(js::as_number).unwrap_or(f64::NAN);
        let re = pair.get(1).and_then(js::as_number).unwrap_or(f64::NAN);
        if start < re && end > rs {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Port of `findUnclosedAssistantDirectiveStart` (`assistantDirectiveParser.ts:315`).
pub fn find_unclosed_assistant_directive_start(
    content: String,
    directive_name: String,
    protected_ranges: Value,
    options: Value,
) -> Result<Value, String> {
    let units = utf16::units(&content);
    let opts = syntax_opts_from_js(&options)?;
    let allow_json = options
        .as_object()
        .and_then(|m| m.get("allowJsonParameterPrefix"))
        == Some(&Value::Bool(true));
    let name_units = utf16::units(&directive_name);
    let mut unclosed = None;
    for (start, open) in find_directive_starts(&units, &name_units, opts) {
        if overlaps_ranges_value(start as f64, (open + 1) as f64, &protected_ranges)? {
            continue;
        }
        if find_closing_brace(&units, open, opts).is_none() {
            let prefix = &units[open + 1..];
            let mut quote: Option<QuoteState> = None;
            let mut escaped = false;
            let mut broken = false;
            for &ch in prefix {
                if let Some(q) = quote {
                    if breaks_smart_quote(q, ch) {
                        broken = true;
                        break;
                    }
                    if escaped {
                        escaped = false;
                    } else if ch == u16::from(b'\\') {
                        escaped = true;
                    } else if ch == q.close {
                        quote = None;
                    }
                } else {
                    quote = quote_state(Some(ch), opts);
                }
            }
            let is_prefix = !broken
                && ((allow_json && matches_json_parameter_prefix(prefix))
                    || parse_directive_params(prefix, opts).is_some()
                    || quote.is_some()
                    || ends_with_partial_param_key(prefix));
            if is_prefix {
                unclosed = Some(start);
            }
        }
    }
    Ok(match unclosed {
        Some(idx) => json!(idx),
        None => Value::Null,
    })
}

fn find_prefix_start_inner(
    units: &[u16],
    names: &[String],
    protected: &[(f64, f64)],
    single_names: &HashSet<String>,
    triple_names: &HashSet<String>,
    min_single_len: f64,
) -> Option<usize> {
    let is_prefix_with_ws = |full: &[u16], suffix: &[u16]| -> bool {
        full.starts_with(suffix)
            || (suffix.starts_with(full) && suffix[full.len()..].iter().all(|&u| is_js_ws_u16(u)))
    };
    let mut index = units.len();
    while index > 0 {
        index -= 1;
        if units[index] != u16::from(b':') {
            continue;
        }
        if index > 0 && units[index - 1] == u16::from(b':') {
            continue;
        }
        if overlaps_f64(index as f64, (index + 1) as f64, protected) {
            continue;
        }
        let suffix = &units[index..];
        let matched = names.iter().any(|name| {
            let triple = utf16::units(&format!(":::{name}"));
            if triple_names.contains(name)
                && suffix.starts_with(&[u16::from(b':'); 3])
                && is_prefix_with_ws(&triple, suffix)
            {
                return true;
            }
            let canon = utf16::units(&format!("::{name}"));
            if suffix.starts_with(&[u16::from(b':'); 2]) && is_prefix_with_ws(&canon, suffix) {
                return true;
            }
            if !single_names.contains(name) || (suffix.len() as f64) < min_single_len {
                return false;
            }
            let single = utf16::units(&format!(":{name}"));
            is_prefix_with_ws(&single, suffix)
        });
        if matched {
            return Some(index);
        }
    }
    None
}

fn str_set_from_js(obj: Option<&Map<String, Value>>, key: &str) -> Result<HashSet<String>, String> {
    let Some(val) = obj.and_then(|m| m.get(key)) else {
        return Ok(HashSet::new());
    };
    if is_nullish(val) {
        return Ok(HashSet::new());
    }
    match val {
        Value::Array(arr) => Ok(arr
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect()),
        Value::String(s) => Ok(s.chars().map(|c| c.to_string()).collect()),
        _ => Err("TypeError: value is not iterable".into()),
    }
}

/// Port of `findAssistantDirectivePrefixStart` (`assistantDirectiveParser.ts:371`).
pub fn find_assistant_directive_prefix_start(
    content: String,
    directive_names: Vec<String>,
    protected_ranges: Value,
    options: Value,
) -> Result<Value, String> {
    if options.is_null() {
        return Err("TypeError: Cannot read properties of null".into());
    }
    let opts_map = if js::is_undefined(&options) {
        None
    } else {
        is_plain_record(&options)
    };
    let single = str_set_from_js(opts_map, "singleColonDirectiveNames")?;
    let triple = str_set_from_js(opts_map, "tripleColonDirectiveNames")?;
    let min_single = opts_map
        .and_then(|m| m.get("minimumSingleColonPrefixLength"))
        .filter(|v| !is_nullish(v))
        .and_then(js::as_number)
        .unwrap_or(2.0);
    let units = utf16::units(&content);
    let is_prefix_with_ws = |full: &[u16], suffix: &[u16]| -> bool {
        full.starts_with(suffix)
            || (suffix.starts_with(full) && suffix[full.len()..].iter().all(|&u| is_js_ws_u16(u)))
    };
    let mut index = units.len();
    while index > 0 {
        index -= 1;
        if units[index] != u16::from(b':') {
            continue;
        }
        if index > 0 && units[index - 1] == u16::from(b':') {
            continue;
        }
        if overlaps_ranges_value(index as f64, (index + 1) as f64, &protected_ranges)? {
            continue;
        }
        let suffix = &units[index..];
        let matched = directive_names.iter().any(|name| {
            let tri = utf16::units(&format!(":::{name}"));
            if triple.contains(name)
                && suffix.starts_with(&[u16::from(b':'); 3])
                && is_prefix_with_ws(&tri, suffix)
            {
                return true;
            }
            let canon = utf16::units(&format!("::{name}"));
            if suffix.starts_with(&[u16::from(b':'); 2]) && is_prefix_with_ws(&canon, suffix) {
                return true;
            }
            if !single.contains(name) || (suffix.len() as f64) < min_single {
                return false;
            }
            let one = utf16::units(&format!(":{name}"));
            is_prefix_with_ws(&one, suffix)
        });
        if matched {
            return Ok(json!(index));
        }
    }
    Ok(Value::Null)
}

fn is_valid_gen_ui_path_str(path: &str) -> bool {
    let ulen = path.encode_utf16().count();
    if !(1..=4096).contains(&ulen) {
        return false;
    }
    if path.contains('\0') || path.contains('\r') || path.contains('\n') {
        return false;
    }
    let b = path.as_bytes();
    let abs_ok = b.first() == Some(&b'/')
        || (b.len() >= 3
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && matches!(b[2], b'/' | b'\\'))
        || (b.len() >= 2 && b[0] == b'\\' && b[1] == b'\\');
    if !abs_ok {
        return false;
    }
    let segments: Vec<&str> = path.split(['/', '\\']).collect();
    if segments.contains(&"..") {
        return false;
    }
    let Some(last) = segments.last() else {
        return false;
    };
    let Some(stem) = last.strip_suffix(".html") else {
        return false;
    };
    !stem.is_empty()
        && stem.split('-').all(|part| {
            !part.is_empty() && part.bytes().all(|c| matches!(c, b'a'..=b'z' | b'0'..=b'9'))
        })
}

/// Port of `isValidGenUiPath` (`packages/shared/src/gen-ui/contract.ts:34`).
pub fn is_valid_gen_ui_path(path: String) -> Result<bool, String> {
    Ok(is_valid_gen_ui_path_str(&path))
}

fn parse_gen_ui_ref_inner(input: &Value) -> Option<Value> {
    let m = is_plain_record(input)?;
    if m.keys()
        .any(|k| !matches!(k.as_str(), "path" | "title" | "mode"))
    {
        return None;
    }
    let path = m.get("path")?.as_str()?;
    if !is_valid_gen_ui_path_str(path) {
        return None;
    }
    let mut out = Map::new();
    out.insert("path".into(), Value::String(path.to_string()));
    if let Some(tv) = m.get("title")
        && !js::is_undefined(tv)
    {
        let title = tv.as_str()?;
        if title.encode_utf16().count() > 250 {
            return None;
        }
        out.insert("title".into(), Value::String(title.to_string()));
    }
    if let Some(mv) = m.get("mode")
        && !js::is_undefined(mv)
    {
        if mv.as_str() != Some("wide") {
            return None;
        }
        out.insert("mode".into(), Value::String("wide".into()));
    }
    Some(Value::Object(out))
}

/// Port of `parseGenUiReference` (`packages/shared/src/gen-ui/contract.ts:47`).
pub fn parse_gen_ui_reference(input: Value) -> Result<Option<Value>, String> {
    Ok(parse_gen_ui_ref_inner(&input))
}

fn scope_key_value(scope: &Value) -> Result<String, String> {
    if is_nullish(scope) {
        return Err("TypeError: Cannot read properties of null or undefined".into());
    }
    let identity = match scope.get("workspaceIdentity") {
        Some(Value::String(s)) => {
            let t = trim_js(s);
            (!t.is_empty()).then(|| Value::String(t.to_string()))
        }
        Some(v) if !is_nullish(v) => {
            return Err("TypeError: workspaceIdentity.trim is not a function".into());
        }
        _ => None,
    };
    let first = identity.unwrap_or_else(|| {
        scope
            .get("workspacePath")
            .filter(|v| !js::is_undefined(v))
            .cloned()
            .unwrap_or(Value::Null)
    });
    let second = scope
        .get("sessionId")
        .filter(|v| !js::is_undefined(v))
        .cloned()
        .unwrap_or(Value::Null);
    serde_json::to_string(&Value::Array(vec![first, second])).map_err(|e| e.to_string())
}

/// Port of `buildGenUiScopeKey` (`packages/shared/src/gen-ui/contract.ts:197`).
pub fn build_gen_ui_scope_key(scope: Value) -> Result<String, String> {
    scope_key_value(&scope)
}

/// Port of `buildGenUiStateKey` (`packages/shared/src/gen-ui/contract.ts:200`).
pub fn build_gen_ui_state_key(target: Value) -> Result<String, String> {
    let scope_key = scope_key_value(&target)?;
    let path = target
        .get("path")
        .filter(|v| !js::is_undefined(v))
        .cloned()
        .unwrap_or(Value::Null);
    serde_json::to_string(&Value::Array(vec![Value::String(scope_key), path]))
        .map_err(|e| e.to_string())
}

enum CandidateKind {
    Directive(Option<Map<String, Value>>, usize),
    Unclosed,
    Pua(Option<(usize, usize)>),
}

/// Port of `projectGenUiReferences` (`packages/ui/src/gen-ui/domain/references.ts:23`).
pub fn project_gen_ui_references(text: String, completed: bool) -> Result<Vec<Value>, String> {
    let units = utf16::units(&text);
    let ranges = find_code_ranges_inner(&units);
    let ranges_f64: Vec<(f64, f64)> = ranges.iter().map(|&(s, e)| (s as f64, e as f64)).collect();
    let strict = SyntaxOpts {
        allow_smart_quotes: false,
        allow_single_colon: false,
        allow_triple_colon: false,
    };

    let mut candidates: Vec<(usize, usize, CandidateKind)> = Vec::new();
    for dir in extract_directives_inner(&units, "visualize", strict) {
        candidates.push((
            dir.start,
            dir.end,
            CandidateKind::Directive(dir.params, dir.open),
        ));
    }
    if let Some(unclosed) = find_unclosed_inner(&units, "visualize", &ranges_f64, strict, true) {
        candidates.push((unclosed, units.len(), CandidateKind::Unclosed));
    }
    let pua_open = utf16::units("\u{E200}visualize\u{E202}");
    let pua_close = [0xE201u16];
    let mut scan = 0usize;
    while let Some(start) = utf16::index_of(&units, &pua_open, scan) {
        let body_start = start + pua_open.len();
        match utf16::index_of(&units, &pua_close, body_start) {
            Some(end) => {
                candidates.push((start, end + 1, CandidateKind::Pua(Some((body_start, end)))));
            }
            None => {
                candidates.push((start, units.len(), CandidateKind::Pua(None)));
            }
        }
        scan = body_start;
    }
    candidates.sort_by_key(|c| c.0);

    let mut parts: Vec<Value> = Vec::new();
    let mut cursor = 0usize;
    for (start, end, kind) in candidates {
        if ranges.iter().any(|&(from, to)| start >= from && start < to) || start < cursor {
            continue;
        }
        if start > cursor {
            parts.push(json!({ "kind": "text", "text": js::utf16_string(&units[cursor..start]) }));
        }
        cursor = end;
        if !completed {
            parts.push(json!({ "kind": "pending" }));
            continue;
        }
        let decoded: Option<Value> = match kind {
            CandidateKind::Directive(Some(params), _) => Some(Value::Object(params)),
            CandidateKind::Directive(None, open) => String::from_utf16(&units[open..end])
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok()),
            CandidateKind::Unclosed => None,
            CandidateKind::Pua(Some((bs, be))) => String::from_utf16(&units[bs..be])
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok()),
            CandidateKind::Pua(None) => None,
        };
        match decoded.as_ref().and_then(parse_gen_ui_ref_inner) {
            Some(reference) => {
                parts.push(json!({ "kind": "ui", "reference": reference, "offset": start }));
            }
            None => parts.push(json!({ "kind": "invalid" })),
        }
    }

    let mut tail_end = units.len();
    if !completed {
        let empty = HashSet::new();
        let vis = vec!["visualize".to_string()];
        if let Some(prefix) =
            find_prefix_start_inner(&units, &vis, &ranges_f64, &empty, &empty, 2.0)
            && prefix >= cursor
        {
            tail_end = prefix;
        }
        if let Some(idx) = utf16::last_index_of(&units, &[0xE200u16])
            && idx >= cursor
            && !ranges.iter().any(|&(from, to)| idx >= from && idx < to)
            && pua_open.starts_with(&units[idx..])
        {
            tail_end = tail_end.min(idx);
        }
    }
    if tail_end > cursor {
        parts.push(json!({ "kind": "text", "text": js::utf16_string(&units[cursor..tail_end]) }));
    }
    Ok(parts)
}

fn is_hex_color(s: &str) -> bool {
    let Some(hex) = s.strip_prefix('#') else {
        return false;
    };
    matches!(hex.len(), 3 | 4 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_annotation_value_js(control: &Value, candidate: &Value) -> Result<Option<bool>, String> {
    if is_nullish(control) {
        return Err("TypeError: Cannot read properties of null or undefined".into());
    }
    match control.get("type").and_then(Value::as_str) {
        Some("range") => {
            let Some(n) = js::as_number(candidate) else {
                return Ok(Some(false));
            };
            let min = control
                .get("min")
                .and_then(js::as_number)
                .unwrap_or(f64::NAN);
            let max = control
                .get("max")
                .and_then(js::as_number)
                .unwrap_or(f64::NAN);
            Ok(Some(n.is_finite() && n >= min && n <= max))
        }
        Some("color") => Ok(Some(candidate.as_str().is_some_and(is_hex_color))),
        Some("toggle") => Ok(Some(candidate.is_boolean())),
        Some("select") => {
            let Some(s) = candidate.as_str() else {
                return Ok(Some(false));
            };
            let Some(opts) = control.get("options").and_then(Value::as_array) else {
                return Err(
                    "TypeError: Cannot read properties of undefined (reading 'some')".into(),
                );
            };
            Ok(Some(opts.iter().any(|o| {
                o.get("value").and_then(Value::as_str) == Some(s)
            })))
        }
        _ => Ok(None),
    }
}

fn is_annotation_value_inner(control: &Value, candidate: &Value) -> Result<bool, String> {
    Ok(is_annotation_value_js(control, candidate)?.unwrap_or(false))
}

/// Port of `isGenUiAnnotationValue` (`packages/shared/src/gen-ui/tweakProtocol.ts:41`).
pub fn is_gen_ui_annotation_value(control: Value, candidate: Value) -> Result<Value, String> {
    Ok(match is_annotation_value_js(&control, &candidate)? {
        Some(b) => Value::Bool(b),
        None => js::undefined(),
    })
}

fn has_only_keys(m: &Map<String, Value>, allowed: &[&str]) -> bool {
    m.keys().all(|k| allowed.contains(&k.as_str()))
}

fn req_str<'a>(m: &'a Map<String, Value>, key: &str, min: usize, max: usize) -> Option<&'a str> {
    let s = m.get(key)?.as_str()?;
    let len = s.encode_utf16().count();
    (len >= min && len <= max).then_some(s)
}

fn req_finite(m: &Map<String, Value>, key: &str) -> Option<f64> {
    let n = m.get(key).and_then(js::as_number)?;
    n.is_finite().then_some(n)
}

fn parse_annotation_control(raw: &Value) -> Option<Value> {
    let m = is_plain_record(raw)?;
    let cb = req_str(m, "callback", 1, 128)?;
    let label = req_str(m, "label", 1, 120)?;
    let reference = match m.get("reference") {
        None => None,
        Some(v) if js::is_undefined(v) => None,
        Some(Value::String(s)) if s.encode_utf16().count() <= 160 => Some(s.as_str()),
        _ => return None,
    };
    let mut out = Map::new();
    out.insert("callback".into(), Value::String(cb.to_string()));
    out.insert("label".into(), Value::String(label.to_string()));
    if let Some(r) = reference {
        out.insert("reference".into(), Value::String(r.to_string()));
    }
    match m.get("type").and_then(Value::as_str)? {
        "range" => {
            if !has_only_keys(
                m,
                &[
                    "type",
                    "callback",
                    "label",
                    "reference",
                    "currentValue",
                    "min",
                    "max",
                    "step",
                ],
            ) {
                return None;
            }
            let cv = req_finite(m, "currentValue")?;
            let min = req_finite(m, "min")?;
            let max = req_finite(m, "max")?;
            let step = req_finite(m, "step")?;
            if step <= 0.0 {
                return None;
            }
            out.insert("type".into(), Value::String("range".into()));
            out.insert("currentValue".into(), js::number(cv));
            out.insert("min".into(), js::number(min));
            out.insert("max".into(), js::number(max));
            out.insert("step".into(), js::number(step));
        }
        "color" => {
            if !has_only_keys(
                m,
                &["type", "callback", "label", "reference", "currentValue"],
            ) {
                return None;
            }
            let cv = m.get("currentValue")?.as_str()?;
            if !is_hex_color(cv) {
                return None;
            }
            out.insert("type".into(), Value::String("color".into()));
            out.insert("currentValue".into(), Value::String(cv.to_string()));
        }
        "toggle" => {
            if !has_only_keys(
                m,
                &["type", "callback", "label", "reference", "currentValue"],
            ) {
                return None;
            }
            let cv = m.get("currentValue")?.as_bool()?;
            out.insert("type".into(), Value::String("toggle".into()));
            out.insert("currentValue".into(), Value::Bool(cv));
        }
        "select" => {
            if !has_only_keys(
                m,
                &[
                    "type",
                    "callback",
                    "label",
                    "reference",
                    "currentValue",
                    "options",
                ],
            ) {
                return None;
            }
            let cv = req_str(m, "currentValue", 0, 120)?;
            let opts = m.get("options")?.as_array()?;
            if !(1..=12).contains(&opts.len()) {
                return None;
            }
            let mut parsed_opts = Vec::with_capacity(opts.len());
            for o in opts {
                let om = is_plain_record(o)?;
                if !has_only_keys(om, &["label", "value"]) {
                    return None;
                }
                let ol = req_str(om, "label", 1, 120)?;
                let ov = req_str(om, "value", 0, 120)?;
                parsed_opts.push(json!({ "label": ol, "value": ov }));
            }
            out.insert("type".into(), Value::String("select".into()));
            out.insert("currentValue".into(), Value::String(cv.to_string()));
            out.insert("options".into(), Value::Array(parsed_opts));
        }
        _ => return None,
    }
    Some(Value::Object(out))
}

fn parse_annotation_controls(raw: &Value) -> Option<Value> {
    let m = is_plain_record(raw)?;
    if !has_only_keys(m, &["controlsMode", "controls"])
        || m.get("controlsMode").and_then(Value::as_str) != Some("replace")
    {
        return None;
    }
    let arr = m.get("controls")?.as_array()?;
    if !(1..=12).contains(&arr.len()) {
        return None;
    }
    let mut controls = Vec::with_capacity(arr.len());
    let mut seen = HashSet::new();
    for item in arr {
        let parsed = parse_annotation_control(item)?;
        let cb = parsed.get("callback")?.as_str()?;
        if !seen.insert(cb.to_string()) {
            return None;
        }
        let cv = parsed.get("currentValue")?;
        if !is_annotation_value_inner(&parsed, cv).ok()? {
            return None;
        }
        controls.push(parsed);
    }
    let res = json!({ "controlsMode": "replace", "controls": controls });
    let serialized = serde_json::to_string(&res).ok()?;
    if serialized.encode_utf16().count() > 16_384 {
        return None;
    }
    Some(res)
}

fn parse_target(raw: &Value) -> Option<Value> {
    let m = is_plain_record(raw)?;
    if !has_only_keys(m, &["id", "label", "selector", "tagName", "rect"]) {
        return None;
    }
    let id = req_str(m, "id", 1, 128)?;
    let label = req_str(m, "label", 1, 80)?;
    let selector = req_str(m, "selector", 0, 1024)?;
    let tag_name = req_str(m, "tagName", 1, 120)?;
    let rect = is_plain_record(m.get("rect")?)?;
    if !has_only_keys(rect, &["x", "y", "width", "height"]) {
        return None;
    }
    let x = req_finite(rect, "x")?;
    let y = req_finite(rect, "y")?;
    let w = req_finite(rect, "width")?;
    let h = req_finite(rect, "height")?;
    if w < 0.0 || h < 0.0 {
        return None;
    }
    Some(json!({
        "id": id,
        "label": label,
        "selector": selector,
        "tagName": tag_name,
        "rect": { "x": js::number(x), "y": js::number(y), "width": js::number(w), "height": js::number(h) },
    }))
}

/// Port of `parseGenUiTweakMessage` (`packages/shared/src/gen-ui/tweakProtocol.ts:104`).
pub fn parse_gen_ui_tweak_message(input: Value) -> Result<Value, String> {
    let err = || "Invalid Tweak message".to_string();
    let m = is_plain_record(&input).ok_or_else(err)?;
    match m.get("type").and_then(Value::as_str) {
        Some("escape") if has_only_keys(m, &["type"]) => Ok(json!({ "type": "escape" })),
        Some("dispose") if has_only_keys(m, &["type", "registrationId"]) => {
            let rid = req_str(m, "registrationId", 1, 128).ok_or_else(err)?;
            Ok(json!({ "type": "dispose", "registrationId": rid }))
        }
        Some("select") if has_only_keys(m, &["type", "registrationId", "targetId"]) => {
            let rid = req_str(m, "registrationId", 1, 128).ok_or_else(err)?;
            let tid = req_str(m, "targetId", 1, 128).ok_or_else(err)?;
            Ok(json!({ "type": "select", "registrationId": rid, "targetId": tid }))
        }
        Some(t @ ("register" | "update"))
            if has_only_keys(
                m,
                &["type", "registrationId", "annotationControls", "targets"],
            ) =>
        {
            let rid = req_str(m, "registrationId", 1, 128).ok_or_else(err)?;
            let controls = m
                .get("annotationControls")
                .and_then(parse_annotation_controls)
                .ok_or_else(err)?;
            let targets = m.get("targets").and_then(Value::as_array).ok_or_else(err)?;
            if targets.len() != 1 {
                return Err(err());
            }
            let target = parse_target(&targets[0]).ok_or_else(err)?;
            Ok(json!({
                "type": t,
                "registrationId": rid,
                "annotationControls": controls,
                "targets": [target],
            }))
        }
        _ => Err(err()),
    }
}

fn owner_registrations(regs: &[Value]) -> Result<Vec<&Value>, String> {
    let mut order: Vec<String> = Vec::new();
    let mut by_target: std::collections::HashMap<String, &Value> = std::collections::HashMap::new();
    for entry in regs {
        let tid = entry
            .get("targets")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(|t| t.get("id"))
            .and_then(Value::as_str)
            .ok_or_else(|| "TypeError: invalid registration target".to_string())?;
        if !by_target.contains_key(tid) {
            order.push(tid.to_string());
        }
        by_target.insert(tid.to_string(), entry);
    }
    Ok(order
        .into_iter()
        .filter_map(|k| by_target.remove(&k))
        .collect())
}

/// Port of `reduceGenUiTweakMessage` (`packages/ui/src/gen-ui/app/tweaks.ts:23`).
pub fn reduce_gen_ui_tweak_message(state: Value, input: Value) -> Result<Value, String> {
    let message = parse_gen_ui_tweak_message(input)?;
    if is_nullish(&state) {
        return Err("TypeError: Cannot read properties of null or undefined".into());
    }
    let mut regs = state
        .get("registrations")
        .and_then(Value::as_array)
        .ok_or_else(|| "TypeError: state.registrations is not iterable".to_string())?
        .clone();
    let mut selection = state
        .get("selection")
        .filter(|v| !is_nullish(v))
        .cloned()
        .unwrap_or(Value::Null);

    let msg_type = message.get("type").and_then(Value::as_str).unwrap_or("");
    if msg_type == "escape" {
        return Ok(json!({
            "state": { "registrations": regs, "selection": Value::Null },
            "result": {},
        }));
    }
    if msg_type == "dispose" {
        let rid = message
            .get("registrationId")
            .and_then(Value::as_str)
            .unwrap_or("");
        regs.retain(|e| e.get("registrationId").and_then(Value::as_str) != Some(rid));
        if selection.get("registrationId").and_then(Value::as_str) == Some(rid) {
            selection = Value::Null;
        }
        return Ok(json!({
            "state": { "registrations": regs, "selection": selection },
            "result": {},
        }));
    }
    if msg_type == "select" {
        let rid = message
            .get("registrationId")
            .and_then(Value::as_str)
            .unwrap_or("");
        let tid = message
            .get("targetId")
            .and_then(Value::as_str)
            .unwrap_or("");
        let found = owner_registrations(&regs)?.into_iter().any(|entry| {
            entry.get("registrationId").and_then(Value::as_str) == Some(rid)
                && entry
                    .get("targets")
                    .and_then(Value::as_array)
                    .and_then(|a| a.first())
                    .and_then(|t| t.get("id"))
                    .and_then(Value::as_str)
                    == Some(tid)
        });
        if !found {
            return Err("Tweak target is no longer available".into());
        }
        return Ok(json!({
            "state": {
                "registrations": regs,
                "selection": { "registrationId": rid, "targetId": tid },
            },
            "result": {},
        }));
    }

    let rid = message
        .get("registrationId")
        .and_then(Value::as_str)
        .unwrap_or("");
    let new_tid = message
        .get("targets")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(|t| t.get("id"))
        .and_then(Value::as_str);
    let prev_idx = regs
        .iter()
        .position(|e| e.get("registrationId").and_then(Value::as_str) == Some(rid));
    let invalid_gen = if msg_type == "register" {
        prev_idx.is_some() || regs.len() >= 64
    } else {
        match prev_idx {
            None => true,
            Some(idx) => {
                regs[idx]
                    .get("targets")
                    .and_then(Value::as_array)
                    .and_then(|a| a.first())
                    .and_then(|t| t.get("id"))
                    .and_then(Value::as_str)
                    != new_tid
            }
        }
    };
    if invalid_gen {
        return Err("Invalid Tweak registration generation".into());
    }
    let mut other_callbacks: HashSet<&str> = HashSet::new();
    for entry in &regs {
        if entry.get("registrationId").and_then(Value::as_str) == Some(rid) {
            continue;
        }
        if let Some(ctrls) = entry
            .get("annotationControls")
            .and_then(|ac| ac.get("controls"))
            .and_then(Value::as_array)
        {
            for c in ctrls {
                if let Some(cb) = c.get("callback").and_then(Value::as_str) {
                    other_callbacks.insert(cb);
                }
            }
        }
    }
    if let Some(ctrls) = message
        .get("annotationControls")
        .and_then(|ac| ac.get("controls"))
        .and_then(Value::as_array)
        && ctrls.iter().any(|c| {
            c.get("callback")
                .and_then(Value::as_str)
                .is_some_and(|cb| other_callbacks.contains(cb))
        })
    {
        return Err("Duplicate Tweak callback".into());
    }
    let controls_out = message
        .get("annotationControls")
        .cloned()
        .unwrap_or(Value::Null);
    if let Some(idx) = prev_idx {
        regs[idx] = message;
    } else {
        regs.push(message);
    }
    Ok(json!({
        "state": { "registrations": regs, "selection": selection },
        "result": { "annotationControls": controls_out },
    }))
}

/// Port of `projectGenUiTweakGroups` (`packages/ui/src/gen-ui/app/tweaks.ts:65`).
pub fn project_gen_ui_tweak_groups(state: Value) -> Result<Vec<Value>, String> {
    if is_nullish(&state) {
        return Err("TypeError: Cannot read properties of null or undefined".into());
    }
    let regs = state
        .get("registrations")
        .and_then(Value::as_array)
        .ok_or_else(|| "TypeError: state.registrations is not iterable".to_string())?;
    let mut groups = Vec::new();
    for entry in owner_registrations(regs)? {
        let title = entry
            .get("targets")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(|t| t.get("label"))
            .cloned()
            .unwrap_or_else(js::undefined);
        let ctrls = entry
            .get("annotationControls")
            .and_then(|ac| ac.get("controls"))
            .and_then(Value::as_array)
            .ok_or_else(|| "TypeError: controls is not iterable".to_string())?;
        let mut out_ctrls = Vec::with_capacity(ctrls.len());
        for c in ctrls {
            let Some(cm) = c.as_object() else {
                return Err("TypeError: control must be an object".into());
            };
            let id = cm.get("callback").cloned().unwrap_or_else(js::undefined);
            let value = cm
                .get("currentValue")
                .cloned()
                .unwrap_or_else(js::undefined);
            let mapped_type = if cm.get("type").and_then(Value::as_str) == Some("range") {
                Value::String("slider".into())
            } else {
                cm.get("type").cloned().unwrap_or_else(js::undefined)
            };
            let mut rest = Map::new();
            let mut saw_type = false;
            for (k, v) in cm {
                if k == "callback" || k == "currentValue" {
                    continue;
                }
                if k == "type" {
                    saw_type = true;
                    rest.insert(k.clone(), mapped_type.clone());
                } else {
                    rest.insert(k.clone(), v.clone());
                }
            }
            rest.insert("id".into(), id);
            rest.insert("value".into(), value);
            if !saw_type {
                rest.insert("type".into(), mapped_type);
            }
            out_ctrls.push(Value::Object(rest));
        }
        groups.push(json!({ "title": title, "controls": out_ctrls }));
    }
    Ok(groups)
}

fn js_strict_neq(a: &Value, b: &Value) -> bool {
    if js::is_undefined(a) && js::is_undefined(b) {
        return false;
    }
    if let (Some(na), Some(nb)) = (js::as_number(a), js::as_number(b)) {
        return na != nb;
    }
    a != b
}

/// Port of `buildGenUiTweakAnnotation` (`packages/ui/src/gen-ui/app/tweaks.ts:79`).
pub fn build_gen_ui_tweak_annotation(state: Value, values: Value) -> Result<Value, String> {
    if is_nullish(&state) || is_nullish(&values) {
        return Err("TypeError: Cannot read properties of null or undefined".into());
    }
    let regs = state
        .get("registrations")
        .and_then(Value::as_array)
        .ok_or_else(|| "TypeError: state.registrations is not iterable".to_string())?;
    let selection = state
        .get("selection")
        .cloned()
        .unwrap_or_else(js::undefined);
    let mut changes = Vec::new();
    for entry in owner_registrations(regs)? {
        let ctrls = entry
            .get("annotationControls")
            .and_then(|ac| ac.get("controls"))
            .and_then(Value::as_array)
            .ok_or_else(|| "TypeError: controls is not iterable".to_string())?;
        let mut ctrl_changes = Vec::new();
        for c in ctrls {
            let cb = c.get("callback").and_then(Value::as_str).unwrap_or("");
            let current = c.get("currentValue").cloned().unwrap_or_else(js::undefined);
            let val = values.get(cb).cloned().unwrap_or_else(js::undefined);
            if js_strict_neq(&val, &current) && is_annotation_value_inner(c, &val)? {
                ctrl_changes.push(json!({
                    "callback": cb,
                    "previousValue": current,
                    "value": val,
                }));
            }
        }
        if !ctrl_changes.is_empty() {
            let rid = entry
                .get("registrationId")
                .cloned()
                .unwrap_or_else(js::undefined);
            let tid = entry
                .get("targets")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .and_then(|t| t.get("id"))
                .cloned()
                .unwrap_or_else(js::undefined);
            changes.push(json!({
                "registrationId": rid,
                "targetId": tid,
                "annotationControlChanges": ctrl_changes,
            }));
        }
    }
    Ok(json!({ "active": false, "selection": selection, "changes": changes }))
}

/// Port of `extractGenUiOriginalTweakValues` (`packages/ui/src/gen-ui/components/TweakPanel.tsx:9`).
pub fn extract_gen_ui_original_tweak_values(groups: Vec<Value>) -> Result<Value, String> {
    let mut out = Map::new();
    for g in groups {
        if is_nullish(&g) {
            return Err("TypeError: Cannot read properties of null or undefined".into());
        }
        let ctrls = g
            .get("controls")
            .and_then(Value::as_array)
            .ok_or_else(|| "TypeError: group.controls is not iterable".to_string())?;
        for c in ctrls {
            if is_nullish(c) {
                return Err("TypeError: Cannot read properties of null or undefined".into());
            }
            let id = match c.get("id") {
                Some(Value::String(s)) => s.clone(),
                Some(v) if js::is_undefined(v) => "undefined".into(),
                Some(Value::Null) => "null".into(),
                Some(Value::Bool(b)) => b.to_string(),
                Some(v) if js::as_number(v).is_some() => {
                    js::number_to_string(js::as_number(v).unwrap_or(f64::NAN))
                }
                None => "undefined".into(),
                _ => "[object Object]".into(),
            };
            let val = c.get("value").cloned().unwrap_or_else(js::undefined);
            out.insert(id, val);
        }
    }
    Ok(Value::Object(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn projects_visualize_directives_and_excludes_code_ranges() {
        let input = "See `::visualize{path=\"/tmp/a.html\"}` then ::visualize{path=\"/tmp/chart-1.html\" title=\"Sales\" mode=wide} done";
        let Ok(parts) = project_gen_ui_references(input.into(), true) else {
            panic!("project_gen_ui_references failed");
        };
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0]["kind"], "text");
        assert_eq!(parts[1]["kind"], "ui");
        assert_eq!(parts[1]["reference"]["path"], "/tmp/chart-1.html");
        assert_eq!(parts[1]["reference"]["mode"], "wide");
        assert_eq!(parts[2]["text"], " done");
    }

    #[test]
    fn projects_streaming_pending_and_prefix_suppression() {
        let Ok(parts) = project_gen_ui_references("Hello ::vis".into(), false) else {
            panic!("streaming prefix failed");
        };
        assert_eq!(parts, vec![json!({ "kind": "text", "text": "Hello " })]);

        let Ok(parts2) = project_gen_ui_references(
            "Hi ::visualize{\"path\":\"/tmp/chart-1.html\"".into(),
            false,
        ) else {
            panic!("unclosed json failed");
        };
        assert_eq!(
            parts2,
            vec![
                json!({ "kind": "text", "text": "Hi " }),
                json!({ "kind": "pending" }),
            ]
        );
    }

    #[test]
    fn reduces_tweak_registry_lifecycle_and_annotations() {
        let empty = json!({ "registrations": [], "selection": null });
        let reg_msg = json!({
            "type": "register",
            "registrationId": "reg-1",
            "annotationControls": {
                "controlsMode": "replace",
                "controls": [
                    {
                        "type": "range",
                        "callback": "scale",
                        "label": "Scale",
                        "currentValue": 2,
                        "min": 1,
                        "max": 5,
                        "step": 1
                    }
                ]
            },
            "targets": [{
                "id": "t-1",
                "label": "Hero",
                "selector": "#hero",
                "tagName": "section",
                "rect": { "x": 0, "y": 0, "width": 100, "height": 50 }
            }]
        });
        let Ok(res) = reduce_gen_ui_tweak_message(empty, reg_msg) else {
            panic!("register failed");
        };
        let state = res["state"].clone();
        let Ok(groups) = project_gen_ui_tweak_groups(state.clone()) else {
            panic!("groups failed");
        };
        assert_eq!(groups[0]["controls"][0]["type"], "slider");
        assert_eq!(groups[0]["controls"][0]["id"], "scale");

        let Ok(ann) = build_gen_ui_tweak_annotation(state, json!({ "scale": 4 })) else {
            panic!("annotation failed");
        };
        assert_eq!(ann["changes"][0]["annotationControlChanges"][0]["value"], 4);
    }
}