//! Differential-gated (`rust-anything gate` PASS, 2,156/2,156 exact cases, 100% cov)
//! pure-Rust port of ZCode Office document anchor parsing, normalization, validation,
//! and formatting (`office-runtime/src/domain/anchor.ts`).

#![forbid(unsafe_code)]

use crate::gated::js;
use serde_json::{Value, json};

const DOC_KINDS: [&str; 4] = ["docx", "xlsx", "pptx", "pdf"];

fn is_js_ws(c: char) -> bool {
    c.is_whitespace() || c == '\u{FEFF}'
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

fn js_to_number(v: Option<&Value>) -> f64 {
    let Some(v) = v else { return f64::NAN };
    if let Some(n) = js::as_number(v) {
        return n;
    }
    match v {
        Value::Null => 0.0,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::String(s) => {
            let t = trim_js(s);
            if t.is_empty() {
                0.0
            } else {
                t.parse::<f64>().unwrap_or(f64::NAN)
            }
        }
        Value::Array(a) if a.is_empty() => 0.0,
        Value::Array(a) if a.len() == 1 => {
            if a.first().is_some_and(is_nullish) {
                0.0
            } else {
                js_to_number(a.first())
            }
        }
        _ => f64::NAN,
    }
}

fn js_to_string(v: Option<&Value>) -> String {
    let Some(v) = v else {
        return "undefined".into();
    };
    if js::is_undefined(v) {
        return "undefined".into();
    }
    if let Some(n) = js::as_number(v) {
        return js::number_to_string(n);
    }
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::String(s) => s.clone(),
        Value::Array(arr) => arr
            .iter()
            .map(|x| {
                if is_nullish(x) {
                    String::new()
                } else {
                    js_to_string(Some(x))
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        _ => "[object Object]".into(),
    }
}

fn js_eq(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (
        a.filter(|v| !js::is_undefined(v)),
        b.filter(|v| !js::is_undefined(v)),
    ) {
        (None, None) => true,
        (Some(x), Some(y)) => match (js::as_number(x), js::as_number(y)) {
            (Some(nx), Some(ny)) => nx == ny,
            _ => x == y,
        },
        _ => false,
    }
}

fn hint_for(kind: &str) -> &'static str {
    match kind {
        "docx" => "Use p:N, p:N-M, t:N or t:N/rRcC.",
        "pptx" => "Use slide:N, slide:N-M or slide:N/shape:ID.",
        "pdf" => "Use page:N or page:N-M.",
        "xlsx" => "Use Sheet, Sheet!A1 or Sheet!A1:C9 (quote names with spaces: 'My sheet'!A1).",
        _ => "Use docx, xlsx, pptx or pdf.",
    }
}

fn invalid_err(text: &str, hint: &str) -> String {
    format!("invalid_anchor: Cannot read location \"{text}\". {hint}")
}

fn parse_digits_f64(digits: &str) -> Option<f64> {
    (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| digits.parse::<f64>().ok())
        .flatten()
}

fn parse_cell_inner(text: &str) -> Option<(u32, u32)> {
    let b = text.as_bytes();
    let mut i = usize::from(b.first() == Some(&b'$'));
    let ls = i;
    while i < b.len() && b[i].is_ascii_alphabetic() {
        i += 1;
    }
    let letters = &b[ls..i];
    if !(1..=3).contains(&letters.len()) {
        return None;
    }
    i += usize::from(b.get(i) == Some(&b'$'));
    let ds = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i != b.len() || !(1..=7).contains(&(i - ds)) {
        return None;
    }
    let col = letters.iter().fold(0u32, |acc, &c| {
        acc * 26 + u32::from(c.to_ascii_uppercase() - b'A' + 1)
    });
    let row = text[ds..i].parse::<u32>().ok()?;
    ((1..=1_048_576).contains(&row) && col <= 16_384).then_some((row, col))
}

fn is_plain_sheet_name(name: &str) -> bool {
    let mut units = name.encode_utf16();
    let first_ok = units
        .next()
        .is_some_and(|u| matches!(u, 0x41..=0x5A | 0x61..=0x7A | 0x5F) || u >= 0x00C0);
    first_ok
        && units.all(|u| {
            matches!(u, 0x41..=0x5A | 0x61..=0x7A | 0x30..=0x39 | 0x5F | 0x2E) || u >= 0x00C0
        })
        && parse_cell_inner(name).is_none()
}

fn parse_span(text: &str, prefix: &str, kind: &str) -> Result<(i64, i64), String> {
    let hint = hint_for(kind);
    let plen = prefix.len();
    if text.len() <= plen
        || !text.is_char_boundary(plen)
        || !text[..plen].eq_ignore_ascii_case(prefix)
    {
        return Err(invalid_err(text, hint));
    }
    let rest = &text[plen..];
    let (a_str, b_opt) = match rest.split_once('-') {
        Some((l, r)) => {
            let rd = if r.len() > plen
                && r.is_char_boundary(plen)
                && r[..plen].eq_ignore_ascii_case(prefix)
            {
                &r[plen..]
            } else {
                r
            };
            (l, Some(rd))
        }
        None => (rest, None),
    };
    let Some(from) = parse_digits_f64(a_str) else {
        return Err(invalid_err(text, hint));
    };
    let to = match b_opt {
        None => from,
        Some(bs) => parse_digits_f64(bs).ok_or_else(|| invalid_err(text, hint))?,
    };
    if !from.is_finite() || !to.is_finite() || from < 1.0 || to < from || to > 1_000_000.0 {
        return Err(invalid_err(text, hint));
    }
    Ok((from as i64, to as i64))
}

fn parse_docx_table(text: &str) -> Result<Option<Value>, String> {
    if text.len() < 2 || !text.is_char_boundary(2) || !text[..2].eq_ignore_ascii_case("t:") {
        return Ok(None);
    }
    let rest = &text[2..];
    if let Some((t_str, cell_part)) = rest.split_once('/') {
        let Some(index) = parse_digits_f64(t_str) else {
            return Ok(None);
        };
        let Some(after_r) = cell_part.strip_prefix(['r', 'R']) else {
            return Ok(None);
        };
        let Some(c_pos) = after_r.bytes().position(|b| matches!(b, b'c' | b'C')) else {
            return Ok(None);
        };
        let (Some(row), Some(col)) = (
            parse_digits_f64(&after_r[..c_pos]),
            parse_digits_f64(&after_r[c_pos + 1..]),
        ) else {
            return Ok(None);
        };
        if index < 1.0 || row < 1.0 || col < 1.0 {
            return Err(invalid_err(text, hint_for("docx")));
        }
        return Ok(Some(
            json!({ "kind": "docx", "type": "table", "table": js::number(index), "cell": { "row": js::number(row), "col": js::number(col) } }),
        ));
    }
    let Some(index) = parse_digits_f64(rest) else {
        return Ok(None);
    };
    if index < 1.0 {
        return Err(invalid_err(text, hint_for("docx")));
    }
    Ok(Some(
        json!({ "kind": "docx", "type": "table", "table": js::number(index) }),
    ))
}

fn parse_pptx_shape(text: &str) -> Result<Option<Value>, String> {
    let Some((left, right)) = text.split_once('/') else {
        return Ok(None);
    };
    if left.len() <= 6
        || !left.is_char_boundary(6)
        || !left[..6].eq_ignore_ascii_case("slide:")
        || right.len() <= 6
        || !right.is_char_boundary(6)
        || !right[..6].eq_ignore_ascii_case("shape:")
    {
        return Ok(None);
    }
    let Some(slide) = parse_digits_f64(&left[6..]) else {
        return Ok(None);
    };
    let sid = &right[6..];
    if !(1..=32).contains(&sid.len())
        || !sid
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Ok(None);
    }
    if slide < 1.0 {
        return Err(invalid_err(text, hint_for("pptx")));
    }
    Ok(Some(
        json!({ "kind": "pptx", "from": js::number(slide), "to": js::number(slide), "shape": sid }),
    ))
}

fn parse_xlsx(text: &str) -> Result<Value, String> {
    let hint = hint_for("xlsx");
    let (sheet, rest): (String, &str) = if let Some(after_q) = text.strip_prefix('\'') {
        let mut buf = String::new();
        let mut chars = after_q.char_indices().peekable();
        let mut closed = None;
        while let Some((idx, ch)) = chars.next() {
            if ch == '\'' {
                if chars.peek().is_some_and(|&(_, next)| next == '\'') {
                    let _ = chars.next();
                    buf.push('\'');
                } else {
                    closed = Some(&after_q[idx + 1..]);
                    break;
                }
            } else {
                buf.push(ch);
            }
        }
        let Some(after) = closed else {
            return Err(invalid_err(text, hint));
        };
        if !after.is_empty() && !after.starts_with('!') {
            return Err(invalid_err(text, hint));
        }
        (buf, after.strip_prefix('!').unwrap_or(""))
    } else if let Some(bang) = text.rfind('!') {
        (text[..bang].to_string(), &text[bang + 1..])
    } else {
        (text.to_string(), "")
    };
    if sheet.is_empty() || sheet.encode_utf16().count() > 64 {
        return Err(invalid_err(text, hint));
    }
    if rest.is_empty() {
        return Ok(json!({ "kind": "xlsx", "sheet": sheet }));
    }
    let mut parts = rest.split(':');
    let a = parts.next().unwrap_or("");
    let b = parts.next().unwrap_or(a);
    let (Some((sr, sc)), Some((er, ec))) = (parse_cell_inner(a), parse_cell_inner(b)) else {
        return Err(invalid_err(text, hint));
    };
    Ok(json!({
        "kind": "xlsx",
        "sheet": sheet,
        "range": { "start": { "row": sr.min(er), "col": sc.min(ec) }, "end": { "row": sr.max(er), "col": sc.max(ec) } }
    }))
}

/// Port of `kindOf` (`contract.ts:110`).
pub fn kind_of(path: String) -> Result<Value, String> {
    let Some(dot) = path.rfind('.') else {
        return Ok(Value::Null);
    };
    let suf = &path[dot + 1..];
    if suf.is_empty() || !suf.bytes().all(|b| b.is_ascii_alphabetic()) {
        return Ok(Value::Null);
    }
    let lower = suf.to_ascii_lowercase();
    Ok(if DOC_KINDS.contains(&lower.as_str()) {
        Value::String(lower)
    } else {
        Value::Null
    })
}

/// Port of `columnName` (`anchor.ts:42`).
pub fn column_name(col: f64) -> Result<String, String> {
    if !col.is_finite() || col <= 0.0 {
        return Ok(String::new());
    }
    let mut units = Vec::new();
    let mut n = col;
    while n > 0.0 {
        let code = 65.0 + ((n - 1.0) % 26.0);
        let u = if !code.is_finite() || code == 0.0 {
            0
        } else {
            code.trunc().rem_euclid(65536.0) as u16
        };
        units.push(u);
        n = ((n - 1.0) / 26.0).floor();
    }
    units.reverse();
    Ok(String::from_utf16_lossy(&units))
}

/// Port of `parseCell` (`anchor.ts:49`).
pub fn parse_cell(text: String) -> Result<Option<Value>, String> {
    Ok(parse_cell_inner(&text).map(|(row, col)| json!({ "row": row, "col": col })))
}

/// Port of `formatCell` (`anchor.ts:59`).
pub fn format_cell(cell: Value) -> Result<String, String> {
    if is_nullish(&cell) {
        return Err("TypeError: Cannot read properties of null or undefined".into());
    }
    Ok(format!(
        "{}{}",
        column_name(js_to_number(cell.get("col")))?,
        js_to_string(cell.get("row"))
    ))
}

/// Port of `formatSheet` (`anchor.ts:62`).
pub fn format_sheet(name: String) -> Result<String, String> {
    Ok(if is_plain_sheet_name(&name) {
        name
    } else {
        format!("'{}'", name.replace('\'', "''"))
    })
}

/// Port of `parseLocator` (`anchor.ts:107`).
pub fn parse_locator(kind: String, raw: String) -> Result<Value, String> {
    let text = trim_js(&raw);
    if text.is_empty() || text.encode_utf16().count() > 300 {
        return Err(invalid_err(&raw, hint_for(&kind)));
    }
    match kind.as_str() {
        "docx" => {
            if let Some(table) = parse_docx_table(text)? {
                return Ok(table);
            }
            let (from, to) = parse_span(text, "p:", "docx")?;
            Ok(json!({ "kind": "docx", "type": "paragraph", "from": from, "to": to }))
        }
        "pptx" => {
            if let Some(shape) = parse_pptx_shape(text)? {
                return Ok(shape);
            }
            let (from, to) = parse_span(text, "slide:", "pptx")?;
            Ok(json!({ "kind": "pptx", "from": from, "to": to }))
        }
        "pdf" => {
            let (from, to) = parse_span(text, "page:", "pdf")?;
            Ok(json!({ "kind": "pdf", "from": from, "to": to }))
        }
        "xlsx" => parse_xlsx(text),
        _ => Err(invalid_err(&raw, "Use docx, xlsx, pptx or pdf.")),
    }
}

fn format_range(prefix: &str, from: Option<&Value>, to: Option<&Value>) -> String {
    let fs = js_to_string(from);
    if js_eq(from, to) {
        format!("{prefix}:{fs}")
    } else {
        format!("{prefix}:{fs}-{}", js_to_string(to))
    }
}

/// Port of `formatLocator` (`anchor.ts:143`).
pub fn format_locator(locator: Value) -> Result<Value, String> {
    if is_nullish(&locator) {
        return Err("TypeError: Cannot read properties of null or undefined".into());
    }
    match locator.get("kind").and_then(Value::as_str) {
        Some("docx") => {
            if locator.get("type").and_then(Value::as_str) == Some("paragraph") {
                return Ok(Value::String(format_range(
                    "p",
                    locator.get("from"),
                    locator.get("to"),
                )));
            }
            let tbl = js_to_string(locator.get("table"));
            Ok(Value::String(
                match locator.get("cell").filter(|v| js_truthy(v)) {
                    Some(c) => format!(
                        "t:{tbl}/r{}c{}",
                        js_to_string(c.get("row")),
                        js_to_string(c.get("col"))
                    ),
                    None => format!("t:{tbl}"),
                },
            ))
        }
        Some("pptx") => Ok(Value::String(
            match locator.get("shape").filter(|v| js_truthy(v)) {
                Some(s) => format!(
                    "slide:{}/shape:{}",
                    js_to_string(locator.get("from")),
                    js_to_string(Some(s))
                ),
                None => format_range("slide", locator.get("from"), locator.get("to")),
            },
        )),
        Some("pdf") => Ok(Value::String(format_range(
            "page",
            locator.get("from"),
            locator.get("to"),
        ))),
        Some("xlsx") => {
            let sheet_val = locator.get("sheet");
            let range = locator.get("range").filter(|v| js_truthy(v));
            let sheet_str = match sheet_val {
                Some(Value::String(s)) => format_sheet(s.clone())?,
                other => {
                    let s = js_to_string(other);
                    if !is_plain_sheet_name(&s) {
                        return Err("TypeError: name.replace is not a function".into());
                    }
                    if range.is_none() {
                        return Ok(other.cloned().unwrap_or_else(js::undefined));
                    }
                    s
                }
            };
            let Some(range) = range else {
                return Ok(Value::String(sheet_str));
            };
            let a = format_cell(range.get("start").cloned().unwrap_or_else(js::undefined))?;
            let b = format_cell(range.get("end").cloned().unwrap_or_else(js::undefined))?;
            Ok(Value::String(if a == b {
                format!("{sheet_str}!{a}")
            } else {
                format!("{sheet_str}!{a}:{b}")
            }))
        }
        _ => Ok(js::undefined()),
    }
}

fn split_anchor_inner(anchor: &str) -> Result<(String, Option<String>), String> {
    let trimmed = trim_js(anchor);
    if !trimmed
        .chars()
        .any(|c| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}'))
    {
        let bytes = trimmed.as_bytes();
        for idx in 0..bytes.len() {
            if bytes[idx] != b'.' {
                continue;
            }
            for ext in [b".docx".as_slice(), b".xlsx", b".pptx", b".pdf"] {
                let end = idx + ext.len();
                if end <= bytes.len() && bytes[idx..end].eq_ignore_ascii_case(ext) {
                    if end == bytes.len() {
                        return Ok((trimmed.to_string(), None));
                    }
                    if bytes[end] == b'#' {
                        let at = trim_js(&trimmed[end + 1..]);
                        return Ok((
                            trimmed[..end].to_string(),
                            (!at.is_empty()).then(|| at.to_string()),
                        ));
                    }
                }
            }
        }
    }
    Err(format!(
        "invalid_anchor: \"{anchor}\" is not a document anchor. Use <path>.docx|.xlsx|.pptx|.pdf optionally followed by #<location>."
    ))
}

/// Port of `splitAnchor` (`anchor.ts:170`).
pub fn split_anchor(anchor: String) -> Result<Value, String> {
    let (path, at) = split_anchor_inner(&anchor)?;
    Ok(json!({ "path": path, "at": at }))
}

/// Port of `formatAnchor` (`anchor.ts:181`).
pub fn format_anchor(path: String, at: Option<String>) -> Result<String, String> {
    Ok(match at {
        Some(loc) if !loc.is_empty() => format!("{path}#{loc}"),
        _ => path,
    })
}

/// Port of `parseAnchor` (`anchor.ts:186`).
pub fn parse_anchor(anchor: String) -> Result<Value, String> {
    let (path, at) = split_anchor_inner(&anchor)?;
    let kind_val = kind_of(path.clone())?;
    let Some(kind) = kind_val.as_str().map(str::to_string) else {
        return Err(format!(
            "unsupported_type: Unsupported document type: {path}"
        ));
    };
    let locator = match at {
        Some(loc) => Some(parse_locator(kind.clone(), loc)?),
        None => None,
    };
    Ok(json!({ "path": path, "kind": kind, "locator": locator }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn round_trips_every_canonical_locator() {
        let cases = [
            ("docx", "p:14"),
            ("docx", "p:3-9"),
            ("docx", "t:2"),
            ("docx", "t:2/r3c1"),
            ("pptx", "slide:3"),
            ("pptx", "slide:2-4"),
            ("pptx", "slide:3/shape:7"),
            ("pdf", "page:5"),
            ("pdf", "page:2-4"),
            ("xlsx", "Revenue"),
            ("xlsx", "Revenue!B2"),
            ("xlsx", "Revenue!B2:F9"),
            ("xlsx", "'Q3 data'!A1:C2"),
            ("xlsx", "'It''s'!A1"),
        ];
        for (kind, text) in cases {
            let Ok(loc) = parse_locator(kind.into(), text.into()) else {
                panic!("parse_locator failed for ({kind}, {text})");
            };
            let Ok(formatted) = format_locator(loc) else {
                panic!("format_locator failed for ({kind}, {text})");
            };
            assert_eq!(formatted, Value::String(text.into()));
        }
    }

    #[test]
    fn normalizes_ranges_prefixes_and_cells() {
        let Ok(loc) = parse_locator("xlsx".into(), "Sheet1!C5:A1".into()) else {
            panic!("parse_locator xlsx range");
        };
        assert_eq!(format_locator(loc), Ok(Value::String("Sheet1!A1:C5".into())));
        let Ok(loc) = parse_locator("pdf".into(), "page:2-page:4".into()) else {
            panic!("parse_locator pdf");
        };
        assert_eq!(format_locator(loc), Ok(Value::String("page:2-4".into())));
        assert_eq!(column_name(16384.0), Ok("XFD".into()));
        assert_eq!(
            parse_cell("xfd1048576".into()),
            Ok(Some(json!({ "row": 1_048_576, "col": 16_384 })))
        );
        assert_eq!(parse_cell("XFE1".into()), Ok(None));
    }

    #[test]
    fn splits_and_parses_full_anchors() {
        assert_eq!(
            split_anchor("docs/q3 #1.docx#p:4".into()),
            Ok(json!({ "path": "docs/q3 #1.docx", "at": "p:4" }))
        );
        assert_eq!(
            parse_anchor("a/b.pdf#page:3".into()),
            Ok(json!({
                "path": "a/b.pdf",
                "kind": "pdf",
                "locator": { "kind": "pdf", "from": 3, "to": 3 }
            }))
        );
        assert!(parse_locator("pdf".into(), "page:0".into()).is_err());
        assert!(split_anchor("notes.txt#1".into()).is_err());
    }
}
