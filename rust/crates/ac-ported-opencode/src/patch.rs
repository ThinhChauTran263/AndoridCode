//! The Rust port of `packages/util/src/patch.ts` (with `packages/util/src/bom.ts` helpers).

#![forbid(unsafe_code)]

use serde_json::{Map, Value};
use std::fmt;

use crate::js;

const BOM_CHAR: char = '\u{FEFF}';

/// Which patch boundary marker was missing or misplaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Boundary {
    First,
    Last,
}

/// Error when a patch is missing `*** Begin Patch` or `*** End Patch`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryError {
    pub boundary: Boundary,
}

impl BoundaryError {
    pub fn message(&self) -> String {
        match self.boundary {
            Boundary::First => "The first line of the patch must be '*** Begin Patch'".to_string(),
            Boundary::Last => "The last line of the patch must be '*** End Patch'".to_string(),
        }
    }
}

impl fmt::Display for BoundaryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

/// Error when a patch hunk header or body line is invalid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidHunkError {
    pub line: String,
    pub line_number: usize,
    pub reason: Option<String>,
}

impl InvalidHunkError {
    pub fn message(&self) -> String {
        if let Some(reason) = &self.reason {
            format!("Invalid hunk at line {}: {}", self.line_number, reason)
        } else {
            format!(
                "Invalid hunk at line {}: '{}' is not a valid hunk header. Valid hunk headers: '*** Add File: {{path}}', '*** Delete File: {{path}}', '*** Update File: {{path}}'",
                self.line_number, self.line
            )
        }
    }
}

impl fmt::Display for InvalidHunkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

/// Parse errors produced by [`parse`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    Boundary(BoundaryError),
    InvalidHunk(InvalidHunkError),
}

impl ParseError {
    pub fn message(&self) -> String {
        match self {
            Self::Boundary(err) => err.message(),
            Self::InvalidHunk(err) => err.message(),
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for ParseError {}

/// One contiguous replacement chunk inside an `Update File` hunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateFileChunk {
    pub old_lines: Vec<String>,
    pub new_lines: Vec<String>,
    pub change_context: Option<String>,
    pub end_of_file: bool,
}

/// A parsed patch hunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hunk {
    Add {
        path: String,
        contents: String,
    },
    Delete {
        path: String,
    },
    Update {
        path: String,
        move_path: Option<String>,
        chunks: Vec<UpdateFileChunk>,
    },
}

/// Result of deriving updated file text while tracking UTF-8 BOM presence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileUpdate {
    pub content: String,
    pub bom: bool,
}

/// ECMAScript `WhiteSpace` and `LineTerminator` code points trimmed by `String.prototype.trim*`.
fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'
            | '\u{000A}'
            | '\u{000B}'
            | '\u{000C}'
            | '\u{000D}'
            | '\u{0020}'
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'
            ..='\u{200A}'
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

fn js_trim_end(s: &str) -> &str {
    s.trim_end_matches(is_js_whitespace)
}

/// Port of `Bom.split` (`packages/util/src/bom.ts:9`).
pub fn bom_split(text: &str) -> (bool, &str) {
    let stripped = text.trim_start_matches(BOM_CHAR);
    (stripped.len() != text.len(), stripped)
}

/// Port of `Bom.join` (`packages/util/src/bom.ts:14`).
pub fn bom_join(text: &str, bom: bool) -> String {
    let (_, stripped) = bom_split(text);
    if bom {
        let mut out = String::with_capacity(BOM_CHAR.len_utf8() + stripped.len());
        out.push(BOM_CHAR);
        out.push_str(stripped);
        out
    } else {
        stripped.to_string()
    }
}

/// Port of `stripHeredoc` (`packages/util/src/patch.ts:383`):
/// `/^(?:cat\s+)?<<(['"]?)(\w+)\1\s*\n([\s\S]*?)\n\2\s*$/`
fn strip_heredoc(input: &str) -> &str {
    let after_cat = if let Some(rest) = input.strip_prefix("cat") {
        let trimmed = rest.trim_start_matches(is_js_whitespace);
        if trimmed.len() < rest.len() {
            trimmed
        } else {
            input
        }
    } else {
        input
    };
    let Some(after_heredoc) = after_cat.strip_prefix("<<") else {
        return input;
    };
    let (quote, after_open_quote) = match after_heredoc.as_bytes().first() {
        Some(b'\'') => (Some('\''), &after_heredoc[1..]),
        Some(b'"') => (Some('"'), &after_heredoc[1..]),
        _ => (None, after_heredoc),
    };
    let delim_len = after_open_quote
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
        .count();
    if delim_len == 0 {
        return input;
    }
    let delim = &after_open_quote[..delim_len];
    let mut rest = &after_open_quote[delim_len..];
    if let Some(q) = quote {
        let Some(after_close_quote) = rest.strip_prefix(q) else {
            return input;
        };
        rest = after_close_quote;
    }
    let trimmed_end = js_trim_end(rest);
    let Some(before_delim) = trimmed_end.strip_suffix(delim) else {
        return input;
    };
    let Some(mid) = before_delim.strip_suffix('\n') else {
        return input;
    };
    // Match greedy leading `\s*\n`: consume through the last `\n` within the leading whitespace run.
    let mut last_nl_after: Option<usize> = None;
    for (idx, ch) in mid.char_indices() {
        if !is_js_whitespace(ch) {
            break;
        }
        if ch == '\n' {
            last_nl_after = Some(idx + 1);
        }
    }
    match last_nl_after {
        Some(start) => &mid[start..],
        None => input,
    }
}

fn is_boundary(line: &str) -> bool {
    line == "*** End Patch"
        || line.starts_with("*** Add File: ")
        || line.starts_with("*** Delete File: ")
        || line.starts_with("*** Update File: ")
}

fn parse_add(
    lines: &[&str],
    start: usize,
    end: usize,
    path: &str,
) -> Result<(String, usize), InvalidHunkError> {
    let mut content = String::new();
    let mut index = start;
    while index < end {
        let raw = lines[index];
        if is_boundary(js_trim(raw)) {
            break;
        }
        let Some(added) = raw.strip_prefix('+') else {
            let trimmed = js_trim(raw);
            return Err(InvalidHunkError {
                line: trimmed.to_string(),
                line_number: index + 1,
                reason: Some(format!(
                    "Invalid Add File line for '{path}': expected a line starting with '+', got '{trimmed}'"
                )),
            });
        };
        content.push_str(added);
        content.push('\n');
        index += 1;
    }
    Ok((content, index))
}

fn parse_update(
    lines: &[&str],
    start: usize,
    end: usize,
    path: &str,
    hunk: usize,
) -> Result<(Vec<UpdateFileChunk>, usize), InvalidHunkError> {
    let mut chunks: Vec<UpdateFileChunk> = Vec::new();
    let mut index = start;
    let mut after_end_of_file = false;
    while index < end {
        let line = lines[index];
        let update_line = js_trim_end(line);
        if after_end_of_file {
            if update_line.is_empty() {
                index += 1;
                continue;
            }
            if update_line == "@@" || update_line.starts_with("@@ ") {
                after_end_of_file = false;
            } else if is_boundary(update_line) {
                break;
            } else {
                return Err(InvalidHunkError {
                    line: line.to_string(),
                    line_number: index + 1,
                    reason: Some(format!(
                        "Expected update hunk to start with a @@ context marker, got: '{line}'"
                    )),
                });
            }
        }
        if update_line == "*** End of File" {
            if let Some(chunk) = chunks.last_mut() {
                if chunk.old_lines.is_empty() && chunk.new_lines.is_empty() {
                    return Err(InvalidHunkError {
                        line: update_line.to_string(),
                        line_number: index + 1,
                        reason: Some("Update hunk does not contain any lines".to_string()),
                    });
                }
                chunk.end_of_file = true;
                after_end_of_file = true;
            }
            index += 1;
            continue;
        }
        if is_boundary(update_line) {
            break;
        }
        if update_line == "@@" || update_line.starts_with("@@ ") {
            if chunks
                .last()
                .is_some_and(|prev| prev.old_lines.is_empty() && prev.new_lines.is_empty())
            {
                return Err(InvalidHunkError {
                    line: line.to_string(),
                    line_number: index + 1,
                    reason: Some(format!(
                        "Unexpected line found in update hunk: '{line}'. Every line should start with ' ' (context line), '+' (added line), or '-' (removed line)"
                    )),
                });
            }
            let change_context = update_line.strip_prefix("@@ ").map(str::to_owned);
            chunks.push(UpdateFileChunk {
                old_lines: Vec::new(),
                new_lines: Vec::new(),
                change_context,
                end_of_file: false,
            });
            index += 1;
            continue;
        }
        if chunks.is_empty() {
            chunks.push(UpdateFileChunk {
                old_lines: Vec::new(),
                new_lines: Vec::new(),
                change_context: None,
                end_of_file: false,
            });
        }
        if let Some(chunk) = chunks.last_mut() {
            if line.is_empty() {
                chunk.old_lines.push(String::new());
                chunk.new_lines.push(String::new());
                index += 1;
                continue;
            }
            if let Some(rest) = line.strip_prefix(' ') {
                chunk.old_lines.push(rest.to_string());
                chunk.new_lines.push(rest.to_string());
                index += 1;
                continue;
            }
            if let Some(rest) = line.strip_prefix('-') {
                chunk.old_lines.push(rest.to_string());
                index += 1;
                continue;
            }
            if let Some(rest) = line.strip_prefix('+') {
                chunk.new_lines.push(rest.to_string());
                index += 1;
                continue;
            }
            let populated = !chunk.old_lines.is_empty() || !chunk.new_lines.is_empty();
            return Err(InvalidHunkError {
                line: line.to_string(),
                line_number: index + 1,
                reason: Some(if populated {
                    format!("Expected update hunk to start with a @@ context marker, got: '{line}'")
                } else {
                    format!(
                        "Unexpected line found in update hunk: '{line}'. Every line should start with ' ' (context line), '+' (added line), or '-' (removed line)"
                    )
                }),
            });
        }
    }
    if chunks.is_empty() {
        let header_line = lines.get(hunk).map_or("", |l| js_trim(l));
        return Err(InvalidHunkError {
            line: header_line.to_string(),
            line_number: hunk + 1,
            reason: Some(format!("Update file hunk for path '{path}' is empty")),
        });
    }
    if chunks
        .last()
        .is_some_and(|last| last.old_lines.is_empty() && last.new_lines.is_empty())
    {
        let line = lines.get(index).map_or("", |l| js_trim(l));
        return Err(InvalidHunkError {
            line: line.to_string(),
            line_number: index + 1,
            reason: Some(if line == "*** End Patch" {
                "Update hunk does not contain any lines".to_string()
            } else {
                format!(
                    "Unexpected line found in update hunk: '{line}'. Every line should start with ' ' (context line), '+' (added line), or '-' (removed line)"
                )
            }),
        });
    }
    Ok((chunks, index))
}

/// Pure safe Rust port of `parse` (`packages/util/src/patch.ts:49`).
pub fn parse(patch_text: &str) -> Result<Vec<Hunk>, ParseError> {
    let body = strip_heredoc(js_trim(patch_text));
    let lines: Vec<&str> = body
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    let has_begin = lines
        .first()
        .is_some_and(|line| js_trim(line) == "*** Begin Patch");
    if !has_begin {
        return Err(ParseError::Boundary(BoundaryError {
            boundary: Boundary::First,
        }));
    }
    let end = lines.len().saturating_sub(1);
    let has_end = lines
        .last()
        .is_some_and(|line| js_trim(line) == "*** End Patch");
    if !has_end || end == 0 {
        return Err(ParseError::Boundary(BoundaryError {
            boundary: Boundary::Last,
        }));
    }

    let mut hunks = Vec::new();
    let mut index = 1usize;
    while index < end {
        let header = js_trim(lines[index]);
        if index == 1
            && let Some(env_rest) = header.strip_prefix("*** Environment ID:")
            && !js_trim(env_rest).is_empty()
        {
            index += 1;
            continue;
        }
        if let Some(rest) = header.strip_prefix("*** Add File: ") {
            let path = js_trim(rest);
            let (contents, next) =
                parse_add(&lines, index + 1, end, path).map_err(ParseError::InvalidHunk)?;
            hunks.push(Hunk::Add {
                path: path.to_string(),
                contents,
            });
            index = next;
            continue;
        }
        if let Some(rest) = header.strip_prefix("*** Delete File: ") {
            let path = js_trim(rest);
            if index + 1 < end {
                let next_trimmed = js_trim(lines[index + 1]);
                if !is_boundary(next_trimmed) {
                    if next_trimmed.starts_with("*** ") {
                        return Err(ParseError::InvalidHunk(InvalidHunkError {
                            line: next_trimmed.to_string(),
                            line_number: index + 2,
                            reason: None,
                        }));
                    }
                    return Err(ParseError::InvalidHunk(InvalidHunkError {
                        line: next_trimmed.to_string(),
                        line_number: index + 2,
                        reason: Some(format!(
                            "Unexpected line after Delete File '{path}': '{next_trimmed}'. Delete hunks do not contain body lines"
                        )),
                    }));
                }
            }
            hunks.push(Hunk::Delete {
                path: path.to_string(),
            });
            index += 1;
            continue;
        }
        if let Some(rest) = header.strip_prefix("*** Update File: ") {
            let path = js_trim(rest);
            let mut next = index + 1;
            let mut move_path: Option<String> = None;
            while lines
                .get(next)
                .is_some_and(|line| js_trim_end(line) == "*** End of File")
            {
                next += 1;
            }
            if let Some(move_line) = lines.get(next).map(|line| js_trim_end(line))
                && (move_line == "*** Move to:" || move_line.starts_with("*** Move to: "))
            {
                let dest = move_line.strip_prefix("*** Move to: ").map_or("", js_trim);
                if dest.is_empty() {
                    return Err(ParseError::InvalidHunk(InvalidHunkError {
                        line: js_trim(lines[next]).to_string(),
                        line_number: next + 1,
                        reason: Some(format!("Move destination for '{path}' must not be empty")),
                    }));
                }
                move_path = Some(dest.to_string());
                next += 1;
            }
            let (chunks, after) =
                parse_update(&lines, next, end, path, index).map_err(ParseError::InvalidHunk)?;
            hunks.push(Hunk::Update {
                path: path.to_string(),
                move_path,
                chunks,
            });
            index = after;
            continue;
        }
        return Err(ParseError::InvalidHunk(InvalidHunkError {
            line: header.to_string(),
            line_number: index + 1,
            reason: None,
        }));
    }
    Ok(hunks)
}

fn normalize(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        let mapped = match ch {
            '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}' => '\'',
            '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{201F}' => '"',
            '\u{2010}' | '\u{2011}' | '\u{2012}' | '\u{2013}' | '\u{2014}' | '\u{2015}'
            | '\u{2212}' => '-',
            '\u{00A0}' | '\u{2002}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}' => ' ',
            other => other,
        };
        out.push(mapped);
    }
    out
}

#[derive(Clone, Copy)]
enum MatchMode {
    Exact,
    Rstrip,
    Trim,
    Normalized,
}

const MATCH_MODES: [MatchMode; 4] = [
    MatchMode::Exact,
    MatchMode::Rstrip,
    MatchMode::Trim,
    MatchMode::Normalized,
];

fn compare_lines(left: &str, right: &str, mode: MatchMode) -> bool {
    match mode {
        MatchMode::Exact => left == right,
        MatchMode::Rstrip => js_trim_end(left) == js_trim_end(right),
        MatchMode::Trim => js_trim(left) == js_trim(right),
        MatchMode::Normalized => normalize(js_trim(left)) == normalize(js_trim(right)),
    }
}

fn matches_at(lines: &[String], pattern: &[&str], offset: usize, mode: MatchMode) -> bool {
    pattern
        .iter()
        .enumerate()
        .all(|(i, pat)| compare_lines(&lines[offset + i], pat, mode))
}

fn seek(lines: &[String], pattern: &[&str], start: usize, eof: bool) -> Option<usize> {
    if pattern.is_empty() || pattern.len() > lines.len() {
        return None;
    }
    if eof {
        let offset = lines.len() - pattern.len();
        if offset < start {
            return None;
        }
        for mode in MATCH_MODES {
            if matches_at(lines, pattern, offset, mode) {
                return Some(offset);
            }
        }
        return None;
    }
    let max_offset = lines.len() - pattern.len();
    for mode in MATCH_MODES {
        for offset in start..=max_offset {
            if matches_at(lines, pattern, offset, mode) {
                return Some(offset);
            }
        }
    }
    None
}

/// Typed Rust version of `derive` (`packages/util/src/patch.ts:128`).
pub fn derive_typed(
    path: &str,
    chunks: &[UpdateFileChunk],
    original: &str,
) -> Result<FileUpdate, String> {
    let (source_bom, source_text) = bom_split(original);
    let mut lines: Vec<String> = source_text.split('\n').map(str::to_owned).collect();
    if lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }

    let mut replacements: Vec<(usize, usize, Vec<String>)> = Vec::with_capacity(chunks.len());
    let mut line_index = 0usize;
    for chunk in chunks {
        if let Some(ctx) = chunk.change_context.as_deref()
            && !ctx.is_empty()
        {
            let Some(found_ctx) = seek(&lines, &[ctx], line_index, false) else {
                return Err(format!("Failed to find context '{ctx}' in {path}"));
            };
            line_index = found_ctx + 1;
        }
        if chunk.old_lines.is_empty() {
            replacements.push((lines.len(), 0, chunk.new_lines.clone()));
            continue;
        }
        let mut old_slice: Vec<&str> = chunk.old_lines.iter().map(String::as_str).collect();
        let mut new_slice: Vec<String> = chunk.new_lines.clone();
        let mut found = seek(&lines, &old_slice, line_index, chunk.end_of_file);
        if found.is_none() && old_slice.last().is_some_and(|line| line.is_empty()) {
            old_slice.pop();
            if new_slice.last().is_some_and(String::is_empty) {
                new_slice.pop();
            }
            found = seek(&lines, &old_slice, line_index, chunk.end_of_file);
        }
        let Some(found_idx) = found else {
            if chunk.old_lines.iter().all(String::is_empty) {
                let expected = if chunk.old_lines.len() == 1 {
                    "an expected blank line".to_string()
                } else {
                    format!("{} consecutive blank lines", chunk.old_lines.len())
                };
                return Err(format!("Failed to find {expected} in {path}"));
            }
            return Err(format!(
                "Failed to find expected lines in {path}:\n{}",
                chunk.old_lines.join("\n")
            ));
        };
        replacements.push((found_idx, old_slice.len(), new_slice));
        line_index = found_idx + old_slice.len();
    }

    replacements.sort_by_key(|r| r.0);
    for (start, remove, insert) in replacements.into_iter().rev() {
        let clamped_start = start.min(lines.len());
        let clamped_end = clamped_start.saturating_add(remove).min(lines.len());
        lines.splice(clamped_start..clamped_end, insert);
    }

    lines.push(String::new());
    let joined = lines.join("\n");
    let (next_bom, next_text) = bom_split(&joined);
    Ok(FileUpdate {
        content: next_text.to_string(),
        bom: source_bom || next_bom,
    })
}

fn is_js_truthy(value: &Value) -> bool {
    if js::is_undefined(value) {
        return false;
    }
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) => true,
        Value::Object(_) => match js::as_number(value) {
            Some(x) => x != 0.0 && !x.is_nan(),
            None => true,
        },
    }
}

fn js_value_to_string(value: &Value) -> String {
    if js::is_undefined(value) {
        return "undefined".to_string();
    }
    if let Some(x) = js::as_number(value) {
        return js::number_to_string(x);
    }
    match value {
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n
            .as_f64()
            .map_or_else(|| n.to_string(), js::number_to_string),
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .map(js_array_elem_to_string)
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}

fn js_array_elem_to_string(value: &Value) -> String {
    if value.is_null() || js::is_undefined(value) {
        String::new()
    } else {
        js_value_to_string(value)
    }
}

fn compare_js_value(left: &str, right: &Value, mode: MatchMode) -> Result<bool, String> {
    match mode {
        MatchMode::Exact => Ok(right.as_str() == Some(left)),
        MatchMode::Rstrip => {
            let Some(rhs) = right.as_str() else {
                return Err("TypeError: right.trimEnd is not a function".to_string());
            };
            Ok(js_trim_end(left) == js_trim_end(rhs))
        }
        MatchMode::Trim => {
            let Some(rhs) = right.as_str() else {
                return Err("TypeError: right.trim is not a function".to_string());
            };
            Ok(js_trim(left) == js_trim(rhs))
        }
        MatchMode::Normalized => {
            let Some(rhs) = right.as_str() else {
                return Err("TypeError: right.trim is not a function".to_string());
            };
            Ok(normalize(js_trim(left)) == normalize(js_trim(rhs)))
        }
    }
}

fn matches_values_at(
    lines: &[String],
    pattern: &[&Value],
    offset: usize,
    mode: MatchMode,
) -> Result<bool, String> {
    for (i, pat) in pattern.iter().enumerate() {
        if !compare_js_value(&lines[offset + i], pat, mode)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn seek_values(
    lines: &[String],
    pattern: &[&Value],
    start: usize,
    eof: bool,
) -> Result<Option<usize>, String> {
    if pattern.is_empty() || pattern.len() > lines.len() {
        return Ok(None);
    }
    if eof {
        let offset = lines.len() - pattern.len();
        if offset < start {
            return Ok(None);
        }
        for mode in MATCH_MODES {
            if matches_values_at(lines, pattern, offset, mode)? {
                return Ok(Some(offset));
            }
        }
        return Ok(None);
    }
    let max_offset = lines.len() - pattern.len();
    for mode in MATCH_MODES {
        for offset in start..=max_offset {
            if matches_values_at(lines, pattern, offset, mode)? {
                return Ok(Some(offset));
            }
        }
    }
    Ok(None)
}

/// Port of `derive` (`packages/util/src/patch.ts:128`).
pub fn derive(
    path: String,
    chunks: Vec<serde_json::Value>,
    original: String,
) -> Result<serde_json::Value, String> {
    let (source_bom, source_text) = bom_split(&original);
    let mut lines: Vec<String> = source_text.split('\n').map(str::to_owned).collect();
    if lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }

    let mut replacements: Vec<(usize, usize, Vec<String>)> = Vec::with_capacity(chunks.len());
    let mut line_index = 0usize;

    for chunk in &chunks {
        if chunk.is_null() || js::is_undefined(chunk) {
            return Err("TypeError: Cannot read properties of nullish chunk".to_string());
        }
        let obj = match chunk {
            Value::Object(map) => Some(map),
            _ => None,
        };
        if let Some(ctx_val) = obj.and_then(|m| m.get("changeContext"))
            && is_js_truthy(ctx_val)
        {
            let found_ctx = seek_values(&lines, &[ctx_val], line_index, false)?;
            let Some(ctx_idx) = found_ctx else {
                return Err(format!(
                    "Failed to find context '{}' in {path}",
                    js_value_to_string(ctx_val)
                ));
            };
            line_index = ctx_idx + 1;
        }
        let Some(old_val) = obj.and_then(|m| m.get("oldLines")) else {
            return Err(
                "TypeError: Cannot read properties of undefined (reading 'length')".to_string(),
            );
        };
        let Some(old_arr) = old_val.as_array() else {
            return Err("TypeError: chunk.oldLines is not an array".to_string());
        };
        let new_val = obj.and_then(|m| m.get("newLines"));
        if old_arr.is_empty() {
            let Some(new_arr) = new_val.and_then(Value::as_array) else {
                return Err("TypeError: chunk.newLines is not iterable".to_string());
            };
            let insert = new_arr.iter().map(js_array_elem_to_string).collect();
            replacements.push((lines.len(), 0, insert));
            continue;
        }

        let eof = obj
            .and_then(|m| m.get("endOfFile"))
            .is_some_and(is_js_truthy);
        let mut old_slice: Vec<&Value> = old_arr.iter().collect();
        let mut found = seek_values(&lines, &old_slice, line_index, eof)?;
        let mut trimmed_new_tail = false;
        if found.is_none() && old_slice.last().and_then(|v| v.as_str()) == Some("") {
            old_slice.pop();
            let Some(new_arr) = new_val.and_then(Value::as_array) else {
                return Err(
                    "TypeError: Cannot read properties of undefined (reading 'at')".to_string(),
                );
            };
            if new_arr.last().and_then(Value::as_str) == Some("") {
                trimmed_new_tail = true;
            }
            found = seek_values(&lines, &old_slice, line_index, eof)?;
        }
        let Some(found_idx) = found else {
            if old_arr.iter().all(|v| v.as_str() == Some("")) {
                let expected = if old_arr.len() == 1 {
                    "an expected blank line".to_string()
                } else {
                    format!("{} consecutive blank lines", old_arr.len())
                };
                return Err(format!("Failed to find {expected} in {path}"));
            }
            let joined_old = old_arr
                .iter()
                .map(js_array_elem_to_string)
                .collect::<Vec<_>>()
                .join("\n");
            return Err(format!(
                "Failed to find expected lines in {path}:\n{joined_old}"
            ));
        };
        let Some(new_arr) = new_val.and_then(Value::as_array) else {
            return Err("TypeError: chunk.newLines is not iterable".to_string());
        };
        let new_len = if trimmed_new_tail {
            new_arr.len().saturating_sub(1)
        } else {
            new_arr.len()
        };
        let insert = new_arr[..new_len]
            .iter()
            .map(js_array_elem_to_string)
            .collect();
        replacements.push((found_idx, old_slice.len(), insert));
        line_index = found_idx + old_slice.len();
    }

    replacements.sort_by_key(|r| r.0);
    for (start, remove, insert) in replacements.into_iter().rev() {
        let clamped_start = start.min(lines.len());
        let clamped_end = clamped_start.saturating_add(remove).min(lines.len());
        lines.splice(clamped_start..clamped_end, insert);
    }

    lines.push(String::new());
    let joined = lines.join("\n");
    let (next_bom, next_text) = bom_split(&joined);
    let mut out = Map::new();
    out.insert("content".to_string(), Value::String(next_text.to_string()));
    out.insert("bom".to_string(), Value::Bool(source_bom || next_bom));
    Ok(Value::Object(out))
}

/// Port of `joinBom` (`packages/util/src/patch.ts:140`).
pub fn join_bom(text: String, bom: bool) -> Result<serde_json::Value, String> {
    Ok(Value::String(bom_join(&text, bom)))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn parses_add_update_delete_and_empty_patch() {
        let hunks = parse(
            "*** Begin Patch\n*** Add File: add.txt\n+added\n*** Update File: update.txt\n@@ section\n-old\n+new\n*** Delete File: delete.txt\n*** End Patch",
        )
        .unwrap();
        assert_eq!(
            hunks,
            vec![
                Hunk::Add {
                    path: "add.txt".into(),
                    contents: "added\n".into(),
                },
                Hunk::Update {
                    path: "update.txt".into(),
                    move_path: None,
                    chunks: vec![UpdateFileChunk {
                        old_lines: vec!["old".into()],
                        new_lines: vec!["new".into()],
                        change_context: Some("section".into()),
                        end_of_file: false,
                    }],
                },
                Hunk::Delete {
                    path: "delete.txt".into(),
                },
            ]
        );
        assert_eq!(parse("*** Begin Patch\n*** End Patch").unwrap(), vec![]);
    }

    #[test]
    fn parses_added_trailing_blank_lines_and_env_preamble() {
        assert_eq!(
            parse("*** Begin Patch\n*** Add File: a.md\n+# Title\n+\n*** End Patch").unwrap(),
            vec![Hunk::Add {
                path: "a.md".into(),
                contents: "# Title\n\n".into(),
            }]
        );
        assert_eq!(
            parse("*** Begin Patch\n*** Add File: a.md\n+\n*** End Patch").unwrap(),
            vec![Hunk::Add {
                path: "a.md".into(),
                contents: "\n".into(),
            }]
        );
        assert_eq!(
            parse("*** Begin Patch\n*** Add File: a.md\n*** End Patch").unwrap(),
            vec![Hunk::Add {
                path: "a.md".into(),
                contents: String::new(),
            }]
        );
        assert_eq!(
            parse("*** Begin Patch\n*** Environment ID: remote\n*** Add File: file.txt\n+content\n*** End Patch")
                .unwrap(),
            vec![Hunk::Add {
                path: "file.txt".into(),
                contents: "content\n".into(),
            }]
        );
    }

    #[test]
    fn parses_move_heredocs_crlf_and_eof_markers() {
        let moved = parse(
            "*** Begin Patch\n*** Update File: old.txt\n*** Move to: new.txt\n@@\n-old\n+new\n*** End Patch",
        )
        .unwrap();
        assert_eq!(
            moved,
            vec![Hunk::Update {
                path: "old.txt".into(),
                move_path: Some("new.txt".into()),
                chunks: vec![UpdateFileChunk {
                    old_lines: vec!["old".into()],
                    new_lines: vec!["new".into()],
                    change_context: None,
                    end_of_file: false,
                }],
            }]
        );

        for wrapped in [
            "cat <<'EOF'\n*** Begin Patch\n*** Add File: add.txt\n+added\n*** End Patch\nEOF",
            "<<EOF\n*** Begin Patch\n*** Add File: add.txt\n+added\n*** End Patch\nEOF",
            "<<'EOF'\n*** Begin Patch\n*** Add File: add.txt\n+added\n*** End Patch\nEOF",
            "<<\"EOF\"\n*** Begin Patch\n*** Add File: add.txt\n+added\n*** End Patch\nEOF",
        ] {
            assert_eq!(
                parse(wrapped).unwrap(),
                vec![Hunk::Add {
                    path: "add.txt".into(),
                    contents: "added\n".into(),
                }]
            );
        }

        // Malformed heredoc quotes must fail boundary check
        let bad_heredoc =
            parse("<<\"EOF'\n*** Begin Patch\n*** Add File: add.txt\n+added\n*** End Patch\nEOF")
                .unwrap_err();
        assert_eq!(
            bad_heredoc.message(),
            "The first line of the patch must be '*** Begin Patch'"
        );

        // CRLF strips one CR and preserves an extra CR
        let crlf = parse(
            "*** Begin Patch\r\n*** Update File: file.txt\r\n@@\r\n-old\r\r\n+new\r\n*** End Patch\r\n",
        )
        .unwrap();
        assert_eq!(
            crlf,
            vec![Hunk::Update {
                path: "file.txt".into(),
                move_path: None,
                chunks: vec![UpdateFileChunk {
                    old_lines: vec!["old\r".into()],
                    new_lines: vec!["new".into()],
                    change_context: None,
                    end_of_file: false,
                }],
            }]
        );

        // End of File marker preserved and allowed before explicit/implicit chunks & move
        let eof_chunk = parse(
            "*** Begin Patch\n*** Update File: file.txt\n@@\n+quux\n*** End of File\n\n*** End Patch",
        )
        .unwrap();
        assert_eq!(
            eof_chunk,
            vec![Hunk::Update {
                path: "file.txt".into(),
                move_path: None,
                chunks: vec![UpdateFileChunk {
                    old_lines: vec![],
                    new_lines: vec!["quux".into()],
                    change_context: None,
                    end_of_file: true,
                }],
            }]
        );
        let eof_before_move = parse(
            "*** Begin Patch\n*** Update File: old.txt\n*** End of File\n*** Move to: new.txt\n@@\n-old\n+new\n*** End Patch",
        )
        .unwrap();
        assert_eq!(
            eof_before_move,
            vec![Hunk::Update {
                path: "old.txt".into(),
                move_path: Some("new.txt".into()),
                chunks: vec![UpdateFileChunk {
                    old_lines: vec!["old".into()],
                    new_lines: vec!["new".into()],
                    change_context: None,
                    end_of_file: false,
                }],
            }]
        );
    }

    #[test]
    fn parses_implicit_chunks_indented_markers_and_bare_empty_context() {
        let implicit =
            parse("*** Begin Patch\n*** Update File: file.txt\n import foo\n+bar\n*** End Patch")
                .unwrap();
        assert_eq!(
            implicit,
            vec![Hunk::Update {
                path: "file.txt".into(),
                move_path: None,
                chunks: vec![UpdateFileChunk {
                    old_lines: vec!["import foo".into()],
                    new_lines: vec!["import foo".into(), "bar".into()],
                    change_context: None,
                    end_of_file: false,
                }],
            }]
        );

        let indented = parse(
            "*** Begin Patch\n*** Update File: file.txt\n@@   section\n before\n *** Move to: moved.txt\n *** End of File\n\n after\n*** End Patch",
        )
        .unwrap();
        assert_eq!(
            indented,
            vec![Hunk::Update {
                path: "file.txt".into(),
                move_path: None,
                chunks: vec![UpdateFileChunk {
                    old_lines: vec![
                        "before".into(),
                        "*** Move to: moved.txt".into(),
                        "*** End of File".into(),
                        String::new(),
                        "after".into(),
                    ],
                    new_lines: vec![
                        "before".into(),
                        "*** Move to: moved.txt".into(),
                        "*** End of File".into(),
                        String::new(),
                        "after".into(),
                    ],
                    change_context: Some("  section".into()),
                    end_of_file: false,
                }],
            }]
        );
    }

    #[test]
    fn rejects_boundary_and_invalid_hunk_errors_with_exact_messages() {
        assert_eq!(
            parse("not a patch").unwrap_err().message(),
            "The first line of the patch must be '*** Begin Patch'"
        );
        assert_eq!(
            parse("*** Begin Patch\n*** Add File: a.txt\n+x")
                .unwrap_err()
                .message(),
            "The last line of the patch must be '*** End Patch'"
        );
        assert_eq!(
            parse("*** Begin Patch\n*** Add File: file.txt\nbad\n*** End Patch")
                .unwrap_err()
                .message(),
            "Invalid hunk at line 3: Invalid Add File line for 'file.txt': expected a line starting with '+', got 'bad'"
        );
        assert_eq!(
            parse("*** Begin Patch\n*** Delete File: file.txt\nbad\n*** End Patch")
                .unwrap_err()
                .message(),
            "Invalid hunk at line 3: Unexpected line after Delete File 'file.txt': 'bad'. Delete hunks do not contain body lines"
        );
        assert_eq!(
            parse("*** Begin Patch\n*** Delete File: file.txt\n*** Frobnicate File: next.txt\n*** End Patch")
                .unwrap_err()
                .message(),
            "Invalid hunk at line 3: '*** Frobnicate File: next.txt' is not a valid hunk header. Valid hunk headers: '*** Add File: {path}', '*** Delete File: {path}', '*** Update File: {path}'"
        );
        assert_eq!(
            parse("*** Begin Patch\n*** Update File: file.txt\n*** End Patch")
                .unwrap_err()
                .message(),
            "Invalid hunk at line 2: Update file hunk for path 'file.txt' is empty"
        );
        assert_eq!(
            parse("*** Begin Patch\n*** Update File: file.txt\n@@\n*** End Patch")
                .unwrap_err()
                .message(),
            "Invalid hunk at line 4: Update hunk does not contain any lines"
        );
        assert_eq!(
            parse("*** Begin Patch\n*** Update File: file.txt\n@@\n*** End of File\n*** End Patch")
                .unwrap_err()
                .message(),
            "Invalid hunk at line 4: Update hunk does not contain any lines"
        );
        assert_eq!(
            parse("*** Begin Patch\n*** Update File: file.txt\n@@\n@@\n-old\n+new\n*** End Patch")
                .unwrap_err()
                .message(),
            "Invalid hunk at line 4: Unexpected line found in update hunk: '@@'. Every line should start with ' ' (context line), '+' (added line), or '-' (removed line)"
        );
        assert_eq!(
            parse("*** Begin Patch\n*** Update File: file.txt\n@@\n-old\nbad\n*** End Patch")
                .unwrap_err()
                .message(),
            "Invalid hunk at line 5: Expected update hunk to start with a @@ context marker, got: 'bad'"
        );
        assert_eq!(
            parse("*** Begin Patch\n*** Update File: old.txt\n*** Move to: \n@@\n-old\n+new\n*** End Patch")
                .unwrap_err()
                .message(),
            "Invalid hunk at line 3: Move destination for 'old.txt' must not be empty"
        );
        assert_eq!(
            parse("*** Begin Patch\n*** Add File: \n*** End Patch")
                .unwrap_err()
                .message(),
            "Invalid hunk at line 2: '*** Add File:' is not a valid hunk header. Valid hunk headers: '*** Add File: {path}', '*** Delete File: {path}', '*** Update File: {path}'"
        );
    }

    #[test]
    fn derives_fuzzy_updates_eof_context_and_bom() {
        let updated = derive_typed(
            "doc.txt",
            &[UpdateFileChunk {
                old_lines: vec!["  alpha  ".into()],
                new_lines: vec!["omega".into()],
                change_context: None,
                end_of_file: false,
            }],
            "\u{FEFF}alpha\n",
        )
        .unwrap();
        assert_eq!(
            updated,
            FileUpdate {
                content: "omega\n".into(),
                bom: true,
            }
        );
        assert_eq!(bom_join(&updated.content, updated.bom), "\u{FEFF}omega\n");

        // Exact match later beats earlier normalized match
        let prec = derive_typed(
            "q.txt",
            &[UpdateFileChunk {
                old_lines: vec!["say \"hi\"".into()],
                new_lines: vec!["say \"ok\"".into()],
                change_context: None,
                end_of_file: false,
            }],
            "say \u{201C}hi\u{201D}\ngap\nsay \"hi\"\n",
        )
        .unwrap();
        assert_eq!(prec.content, "say \u{201C}hi\u{201D}\ngap\nsay \"ok\"\n");

        // Ellipsis must not normalize
        let ellip_err = derive_typed(
            "e.txt",
            &[UpdateFileChunk {
                old_lines: vec!["go...".into()],
                new_lines: vec!["done".into()],
                change_context: None,
                end_of_file: false,
            }],
            "go\u{2026}\n",
        )
        .unwrap_err();
        assert!(ellip_err.starts_with("Failed to find expected lines"));

        // Blank line error formatting
        assert_eq!(
            derive_typed(
                "b.txt",
                &[UpdateFileChunk {
                    old_lines: vec![String::new()],
                    new_lines: vec!["x".into()],
                    change_context: None,
                    end_of_file: false,
                }],
                "solid\n",
            )
            .unwrap_err(),
            "Failed to find an expected blank line in b.txt"
        );
    }
}
