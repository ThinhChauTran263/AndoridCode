//! The Rust port of `apps/zcode-cli/packages/core/src/tool/edit-matchers.ts`.


use serde_json::{Value, json};

const BLOCK_ANCHOR_MIN_SIMILARITY: f64 = 0.8;
const LEFT_SINGLE_CURLY_QUOTE: char = '\u{2018}';
const RIGHT_SINGLE_CURLY_QUOTE: char = '\u{2019}';
const LEFT_DOUBLE_CURLY_QUOTE: char = '\u{201C}';
const RIGHT_DOUBLE_CURLY_QUOTE: char = '\u{201D}';

#[derive(Clone, Copy)]
enum Strategy {
    QuoteNormalized,
    LineNumberPrefixStripped,
    EscapeNormalized,
    UnicodeEscapeNormalized,
    LineTrimmed,
    IndentationFlexible,
    BlockAnchor,
}

impl Strategy {
    const ALL: [Self; 7] = [
        Self::QuoteNormalized,
        Self::LineNumberPrefixStripped,
        Self::EscapeNormalized,
        Self::UnicodeEscapeNormalized,
        Self::LineTrimmed,
        Self::IndentationFlexible,
        Self::BlockAnchor,
    ];

    const fn as_str(self) -> &'static str {
        match self {
            Self::QuoteNormalized => "quote_normalized",
            Self::LineNumberPrefixStripped => "line_number_prefix_stripped",
            Self::EscapeNormalized => "escape_normalized",
            Self::UnicodeEscapeNormalized => "unicode_escape_normalized",
            Self::LineTrimmed => "line_trimmed",
            Self::IndentationFlexible => "indentation_flexible",
            Self::BlockAnchor => "block_anchor",
        }
    }

    const fn is_broad(self) -> bool {
        matches!(
            self,
            Self::LineTrimmed | Self::IndentationFlexible | Self::BlockAnchor
        )
    }
}

/// Port of `findEditMatch` (`apps/zcode-cli/packages/core/src/tool/edit-matchers.ts:43`).
pub fn find_edit_match(input: Value) -> Result<Value, String> {
    if input.is_null() {
        return Err("TypeError: Cannot read properties of null (reading 'content')".into());
    }
    if crate::gated::js::is_undefined(&input) {
        return Err("TypeError: Cannot read properties of undefined (reading 'content')".into());
    }
    let Some(obj) = input.as_object() else {
        return Err("TypeError: Cannot read properties of undefined (reading 'length')".into());
    };
    let search_val = obj.get("search");
    let Some(search) = search_val.and_then(crate::gated::js::string_units) else {
        let what = if search_val.is_some_and(Value::is_null) {
            "null"
        } else {
            "undefined"
        };
        return Err(format!(
            "TypeError: Cannot read properties of {what} (reading 'length')"
        ));
    };
    let content_val = obj.get("content");
    let Some(content) = content_val.and_then(crate::gated::js::string_units) else {
        let what = if content_val.is_some_and(Value::is_null) {
            "null"
        } else {
            "undefined"
        };
        let prop = if search.is_empty() {
            "replaceAll"
        } else {
            "length"
        };
        return Err(format!(
            "TypeError: Cannot read properties of {what} (reading '{prop}')"
        ));
    };
    let replace_all = is_truthy(obj.get("replaceAll"));

    let exact = collect_substring_candidates(&content, &search);
    if !exact.is_empty() {
        return Ok(to_match_result("exact", exact));
    }

    for strategy in Strategy::ALL {
        if replace_all && strategy.is_broad() {
            continue;
        }
        let candidates = match strategy {
            Strategy::QuoteNormalized => collect_quote_normalized_candidates(&content, &search),
            Strategy::LineNumberPrefixStripped => {
                collect_line_number_prefix_candidates(&content, &search)
            }
            Strategy::EscapeNormalized => collect_escape_normalized_candidates(&content, &search),
            Strategy::UnicodeEscapeNormalized => {
                collect_unicode_escape_normalized_candidates(&content, &search)
            }
            Strategy::LineTrimmed => collect_line_trimmed_candidates(&content, &search),
            Strategy::IndentationFlexible => {
                collect_indentation_flexible_candidates(&content, &search)
            }
            Strategy::BlockAnchor => collect_block_anchor_candidates(&content, &search),
        };
        if !candidates.is_empty() {
            return Ok(to_match_result(strategy.as_str(), candidates));
        }
    }

    Ok(json!({ "status": "not_found" }))
}

/// Port of `normalizeLineEndings` (`apps/zcode-cli/packages/core/src/tool/edit-matchers.ts:73`).
pub fn normalize_line_endings(content: String) -> Result<String, String> {
    Ok(content.replace("\r\n", "\n"))
}

/// Port of `normalizeReplacementForMatch` (`apps/zcode-cli/packages/core/src/tool/edit-matchers.ts:77`).
pub fn normalize_replacement_for_match(
    strategy: String,
    new_string: String,
) -> Result<String, String> {
    if strategy == "escape_normalized" {
        let units = unescape_visible_characters(&crate::gated::utf16::units(&new_string));
        Ok(String::from_utf16(&units).unwrap_or(new_string))
    } else {
        Ok(new_string)
    }
}

/// Port of `preserveQuoteStyle` (`apps/zcode-cli/packages/core/src/tool/edit-matchers.ts:84`).
pub fn preserve_quote_style(
    old_string: String,
    actual_old_string: String,
    new_string: String,
) -> Result<String, String> {
    if old_string == actual_old_string {
        return Ok(new_string);
    }

    let mut result = new_string;
    if actual_old_string.contains(LEFT_DOUBLE_CURLY_QUOTE)
        || actual_old_string.contains(RIGHT_DOUBLE_CURLY_QUOTE)
    {
        result = apply_curly_quotes(
            &result,
            '"',
            LEFT_DOUBLE_CURLY_QUOTE,
            RIGHT_DOUBLE_CURLY_QUOTE,
        );
    }
    if actual_old_string.contains(LEFT_SINGLE_CURLY_QUOTE)
        || actual_old_string.contains(RIGHT_SINGLE_CURLY_QUOTE)
    {
        result = apply_curly_quotes(
            &result,
            '\'',
            LEFT_SINGLE_CURLY_QUOTE,
            RIGHT_SINGLE_CURLY_QUOTE,
        );
    }
    Ok(result)
}

/// Port of `stripReadLineNumberPrefixes` (`apps/zcode-cli/packages/core/src/tool/edit-matchers.ts:255`).
pub fn strip_read_line_number_prefixes(search: String) -> Result<Value, String> {
    let units = crate::gated::utf16::units(&search);
    match strip_read_line_number_prefixes_units(&units) {
        Some(stripped) => Ok(crate::gated::js::utf16_string(&stripped)),
        None => Ok(Value::Null),
    }
}

fn is_truthy(value: Option<&Value>) -> bool {
    let Some(v) = value else {
        return false;
    };
    if v.is_null() || crate::gated::js::is_undefined(v) {
        return false;
    }
    match v {
        Value::Bool(b) => *b,
        Value::String(s) => !s.is_empty(),
        _ => {
            if let Some(n) = crate::gated::js::as_number(v) {
                n != 0.0 && !n.is_nan()
            } else if let Some(u) = crate::gated::js::string_units(v) {
                !u.is_empty()
            } else {
                true
            }
        }
    }
}

fn to_match_result(strategy: &str, candidates: Vec<Vec<u16>>) -> Value {
    let count = candidates.len();
    let Some(first) = candidates.first() else {
        return json!({ "status": "not_found" });
    };
    if candidates.iter().skip(1).any(|c| c != first) {
        return json!({
            "status": "ambiguous",
            "strategy": strategy,
            "candidateCount": count,
        });
    }
    json!({
        "status": "matched",
        "actualString": crate::gated::js::utf16_string(first),
        "strategy": strategy,
        "candidateCount": count,
    })
}

fn collect_substring_candidates(content: &[u16], search: &[u16]) -> Vec<Vec<u16>> {
    if search.is_empty() {
        return Vec::new();
    }
    let mut candidates = Vec::new();
    let mut position = 0;
    while position <= content.len() {
        let Some(index) = crate::gated::utf16::index_of(content, search, position) else {
            break;
        };
        candidates.push(search.to_vec());
        position = index + search.len().max(1);
    }
    candidates
}

fn normalize_quotes_units(units: &[u16]) -> Vec<u16> {
    units
        .iter()
        .map(|&u| match u {
            0x2018 | 0x2019 => u16::from(b'\''),
            0x201C | 0x201D => u16::from(b'"'),
            other => other,
        })
        .collect()
}

fn collect_quote_normalized_candidates(content: &[u16], search: &[u16]) -> Vec<Vec<u16>> {
    let normalized_content = normalize_quotes_units(content);
    let normalized_search = normalize_quotes_units(search);
    let mut candidates = Vec::new();
    let mut position = 0;
    while position <= normalized_content.len() {
        let Some(index) = crate::gated::utf16::index_of(&normalized_content, &normalized_search, position)
        else {
            break;
        };
        candidates.push(crate::gated::utf16::slice_units(content, index, index + search.len()).to_vec());
        position = index + normalized_search.len().max(1);
    }
    candidates
}

fn strip_read_line_number_prefixes_units(search: &[u16]) -> Option<Vec<u16>> {
    let mut stripped_lines: Vec<&[u16]> = Vec::new();
    for line in search.split(|&u| u == u16::from(b'\n')) {
        let digit_count = line
            .iter()
            .take_while(|&&u| (u16::from(b'0')..=u16::from(b'9')).contains(&u))
            .count();
        if digit_count == 0 {
            return None;
        }
        let after_digits = &line[digit_count..];
        let rest = after_digits
            .strip_prefix(&[u16::from(b':'), u16::from(b' ')])
            .or_else(|| after_digits.strip_prefix(&[u16::from(b'\t')]))?;
        // JS `/^\d+: (.*)$/` (without `/s`) rejects LineTerminator characters inside `(.*)`.
        if rest.iter().any(|&u| matches!(u, 0x000D | 0x2028 | 0x2029)) {
            return None;
        }
        stripped_lines.push(rest);
    }
    Some(join_lines(&stripped_lines))
}

fn collect_line_number_prefix_candidates(content: &[u16], search: &[u16]) -> Vec<Vec<u16>> {
    let Some(stripped) = strip_read_line_number_prefixes_units(search) else {
        return Vec::new();
    };
    if stripped == search {
        return Vec::new();
    }
    collect_substring_candidates(content, &stripped)
}

fn unescape_visible_characters(units: &[u16]) -> Vec<u16> {
    let mut out = Vec::with_capacity(units.len());
    let mut i = 0;
    while i < units.len() {
        if units[i] == u16::from(b'\\')
            && let Some(&next) = units.get(i + 1)
        {
            let mapped = match next {
                0x006E => Some(u16::from(b'\n')), // 'n'
                0x0074 => Some(u16::from(b'\t')), // 't'
                0x0072 => Some(u16::from(b'\r')), // 'r'
                0x0022 | 0x0027 | 0x0060 | 0x005C | 0x0024 => Some(next),
                _ => None,
            };
            if let Some(ch) = mapped {
                out.push(ch);
                i += 2;
                continue;
            }
        }
        out.push(units[i]);
        i += 1;
    }
    out
}

fn collect_escape_normalized_candidates(content: &[u16], search: &[u16]) -> Vec<Vec<u16>> {
    let unescaped = unescape_visible_characters(search);
    if unescaped == search {
        return Vec::new();
    }
    collect_substring_candidates(content, &unescaped)
}

fn hex_nibble(u: u16) -> Option<u16> {
    match u {
        0x0030..=0x0039 => Some(u - 0x0030),
        0x0041..=0x0046 => Some(u - 0x0041 + 10),
        0x0061..=0x0066 => Some(u - 0x0061 + 10),
        _ => None,
    }
}

fn unescape_unicode_characters_units(units: &[u16]) -> Vec<u16> {
    let mut out = Vec::with_capacity(units.len());
    let mut i = 0;
    while i < units.len() {
        if units[i] == u16::from(b'\\') {
            if units.get(i + 1) == Some(&u16::from(b'\\')) {
                out.push(u16::from(b'\\'));
                out.push(u16::from(b'\\'));
                i += 2;
                continue;
            }
            if units.get(i + 1) == Some(&u16::from(b'u'))
                && let Some(hex) = units.get(i + 2..i + 6)
                && let (Some(h0), Some(h1), Some(h2), Some(h3)) = (
                    hex_nibble(hex[0]),
                    hex_nibble(hex[1]),
                    hex_nibble(hex[2]),
                    hex_nibble(hex[3]),
                )
            {
                out.push((h0 << 12) | (h1 << 8) | (h2 << 4) | h3);
                i += 6;
                continue;
            }
        }
        out.push(units[i]);
        i += 1;
    }
    out
}

fn collect_unicode_escape_normalized_candidates(content: &[u16], search: &[u16]) -> Vec<Vec<u16>> {
    let unescaped = unescape_unicode_characters_units(search);
    if unescaped == search {
        return Vec::new();
    }
    collect_substring_candidates(content, &unescaped)
}

/// Exact ECMAScript `String.prototype.trim()` whitespace (WhiteSpace + LineTerminator).
fn is_js_whitespace(u: u16) -> bool {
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

fn js_trim(units: &[u16]) -> &[u16] {
    let start = units
        .iter()
        .position(|&u| !is_js_whitespace(u))
        .unwrap_or(units.len());
    let end = units[start..]
        .iter()
        .rposition(|&u| !is_js_whitespace(u))
        .map_or(start, |idx| start + idx + 1);
    &units[start..end]
}

fn split_lines(units: &[u16]) -> Vec<&[u16]> {
    units.split(|&u| u == u16::from(b'\n')).collect()
}

fn trim_trailing_empty_line(mut lines: Vec<&[u16]>) -> Vec<&[u16]> {
    if lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    lines
}

fn join_lines(lines: &[&[u16]]) -> Vec<u16> {
    let cap: usize = lines.iter().map(|l| l.len()).sum::<usize>() + lines.len().saturating_sub(1);
    let mut out = Vec::with_capacity(cap);
    for (idx, line) in lines.iter().enumerate() {
        if idx > 0 {
            out.push(u16::from(b'\n'));
        }
        out.extend_from_slice(line);
    }
    out
}

fn collect_line_trimmed_candidates(content: &[u16], search: &[u16]) -> Vec<Vec<u16>> {
    let content_lines = split_lines(content);
    let search_lines = trim_trailing_empty_line(split_lines(search));
    if search_lines.is_empty() || search_lines.len() > content_lines.len() {
        return Vec::new();
    }
    let trimmed_search: Vec<&[u16]> = search_lines.iter().map(|l| js_trim(l)).collect();
    content_lines
        .windows(search_lines.len())
        .filter(|block| {
            block
                .iter()
                .zip(&trimmed_search)
                .all(|(line, target)| js_trim(line) == *target)
        })
        .map(join_lines)
        .collect()
}

fn remove_common_indent(lines: &[&[u16]]) -> Vec<u16> {
    let min_indent = lines
        .iter()
        .filter(|line| !js_trim(line).is_empty())
        .map(|line| {
            line.iter()
                .take_while(|&&u| u == u16::from(b' ') || u == u16::from(b'\t'))
                .count()
        })
        .min();
    let Some(min_indent) = min_indent else {
        return join_lines(lines);
    };
    let adjusted: Vec<&[u16]> = lines
        .iter()
        .map(|&line| {
            if js_trim(line).is_empty() {
                line
            } else {
                &line[min_indent..]
            }
        })
        .collect();
    join_lines(&adjusted)
}

fn collect_indentation_flexible_candidates(content: &[u16], search: &[u16]) -> Vec<Vec<u16>> {
    let content_lines = split_lines(content);
    let search_lines = trim_trailing_empty_line(split_lines(search));
    if search_lines.len() < 2 || search_lines.len() > content_lines.len() {
        return Vec::new();
    }
    let normalized_search = remove_common_indent(&search_lines);
    content_lines
        .windows(search_lines.len())
        .filter(|block| remove_common_indent(block) == normalized_search)
        .map(join_lines)
        .collect()
}

fn levenshtein_distance(left: &[u16], right: &[u16]) -> usize {
    let mut previous: Vec<usize> = (0..=right.len()).collect();
    let mut current = vec![0usize; right.len() + 1];
    for (left_idx, &left_ch) in left.iter().enumerate() {
        current[0] = left_idx + 1;
        for (right_idx, &right_ch) in right.iter().enumerate() {
            let cost = usize::from(left_ch != right_ch);
            current[right_idx + 1] = (current[right_idx] + 1)
                .min(previous[right_idx + 1] + 1)
                .min(previous[right_idx] + cost);
        }
        previous.copy_from_slice(&current);
    }
    previous[right.len()]
}

fn line_similarity(left: &[u16], right: &[u16]) -> f64 {
    if left == right {
        return 1.0;
    }
    let max_len = left.len().max(right.len());
    if max_len == 0 {
        return 1.0;
    }
    1.0 - (levenshtein_distance(left, right) as f64) / (max_len as f64)
}

fn average_middle_similarity(actual: &[&[u16]], expected: &[&[u16]]) -> f64 {
    if actual.len() <= 2 {
        return 1.0;
    }
    let mut total = 0.0;
    let mut count = 0usize;
    for idx in 1..actual.len() - 1 {
        total += line_similarity(js_trim(actual[idx]), js_trim(expected[idx]));
        count += 1;
    }
    if count == 0 {
        1.0
    } else {
        total / (count as f64)
    }
}

fn collect_block_anchor_candidates(content: &[u16], search: &[u16]) -> Vec<Vec<u16>> {
    let content_lines = split_lines(content);
    let search_lines = trim_trailing_empty_line(split_lines(search));
    if search_lines.len() < 3 || search_lines.len() > content_lines.len() {
        return Vec::new();
    }
    let first = js_trim(search_lines[0]);
    let last = js_trim(search_lines[search_lines.len() - 1]);
    content_lines
        .windows(search_lines.len())
        .filter(|block| {
            js_trim(block[0]) == first
                && js_trim(block[block.len() - 1]) == last
                && average_middle_similarity(block, &search_lines) >= BLOCK_ANCHOR_MIN_SIMILARITY
        })
        .map(join_lines)
        .collect()
}

fn is_opening_quote_context(chars: &[char], index: usize) -> bool {
    if index == 0 {
        return true;
    }
    matches!(
        chars[index - 1],
        ' ' | '\t' | '\n' | '\r' | '(' | '[' | '{' | '\u{2014}' | '\u{2013}'
    )
}

// Opening-quote delimiters are disjoint from Unicode letters (`\p{L}`), so a
// letter-letter single-quote contraction takes the closing quote branch either way.
fn apply_curly_quotes(value: &str, straight: char, open: char, close: char) -> String {
    let chars: Vec<char> = value.chars().collect();
    let mut out = String::with_capacity(value.len());
    for (index, &ch) in chars.iter().enumerate() {
        if ch != straight {
            out.push(ch);
        } else if is_opening_quote_context(&chars, index) {
            out.push(open);
        } else {
            out.push(close);
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn exact_and_non_overlapping_counts() {
        let res = find_edit_match(json!({
            "content": "aaaa",
            "search": "aa",
            "replaceAll": false,
        }));
        assert_eq!(
            res,
            Ok(json!({
                "status": "matched",
                "actualString": "aa",
                "strategy": "exact",
                "candidateCount": 2,
            }))
        );
    }

    #[test]
    fn quote_normalized_and_empty_search_utf16() {
        let res = find_edit_match(json!({
            "content": "const s = \u{201C}hello\u{201D}",
            "search": "\"hello\"",
            "replaceAll": false,
        }));
        assert_eq!(
            res,
            Ok(json!({
                "status": "matched",
                "actualString": "\u{201C}hello\u{201D}",
                "strategy": "quote_normalized",
                "candidateCount": 1,
            }))
        );

        let ambiguous = find_edit_match(json!({
            "content": "\u{201C}hi\u{201D} and \u{201D}hi\u{201C}",
            "search": "\"hi\"",
            "replaceAll": false,
        }));
        assert_eq!(
            ambiguous,
            Ok(json!({
                "status": "ambiguous",
                "strategy": "quote_normalized",
                "candidateCount": 2,
            }))
        );

        // Empty search bypasses exact and hits quote_normalized with UTF-16 length + 1.
        let empty = find_edit_match(json!({
            "content": "a😀",
            "search": "",
            "replaceAll": true,
        }));
        assert_eq!(
            empty,
            Ok(json!({
                "status": "matched",
                "actualString": "",
                "strategy": "quote_normalized",
                "candidateCount": 4,
            }))
        );
    }

    #[test]
    fn line_number_prefixes_and_line_terminators() {
        assert_eq!(
            strip_read_line_number_prefixes("1: first\n2\tsecond".into()),
            Ok(Value::String("first\nsecond".into()))
        );
        assert_eq!(
            strip_read_line_number_prefixes("1: with\rcr".into()),
            Ok(Value::Null)
        );
        assert_eq!(
            strip_read_line_number_prefixes("1: with\u{2028}ls".into()),
            Ok(Value::Null)
        );
        assert_eq!(
            strip_read_line_number_prefixes("no prefix".into()),
            Ok(Value::Null)
        );

        let matched = find_edit_match(json!({
            "content": "alpha\nbeta\n",
            "search": "10: alpha\n11\tbeta",
            "replaceAll": true,
        }));
        assert_eq!(
            matched,
            Ok(json!({
                "status": "matched",
                "actualString": "alpha\nbeta",
                "strategy": "line_number_prefix_stripped",
                "candidateCount": 1,
            }))
        );
    }

    #[test]
    fn escape_and_unicode_escape_strategies() {
        let esc = find_edit_match(json!({
            "content": "a\nb\tc\"$`\\",
            "search": r#"a\nb\tc\"\$`\\"#,
            "replaceAll": false,
        }));
        assert_eq!(
            esc,
            Ok(json!({
                "status": "matched",
                "actualString": "a\nb\tc\"$`\\",
                "strategy": "escape_normalized",
                "candidateCount": 1,
            }))
        );

        assert_eq!(
            normalize_replacement_for_match("escape_normalized".into(), r#"a\nb\\n\$"#.into()),
            Ok("a\nb\\n$".into())
        );
        assert_eq!(
            normalize_replacement_for_match("exact".into(), r#"a\nb"#.into()),
            Ok(r#"a\nb"#.into())
        );

        // Surrogate pair in \uXXXX\uYYYY decodes to 😀; doubled backslash stays literal.
        let uni = find_edit_match(json!({
            "content": r"hi 😀 \\u0041",
            "search": r"hi \uD83D\uDE00 \\u0041",
            "replaceAll": false,
        }));
        assert_eq!(
            uni,
            Ok(json!({
                "status": "matched",
                "actualString": r"hi 😀 \\u0041",
                "strategy": "unicode_escape_normalized",
                "candidateCount": 1,
            }))
        );
    }

    #[test]
    fn broad_matchers_respect_replace_all_and_js_trim() {
        // BOM is whitespace in JS trim().
        let trimmed = find_edit_match(json!({
            "content": "\u{FEFF}hello\nworld",
            "search": "  hello\n",
            "replaceAll": false,
        }));
        assert_eq!(
            trimmed,
            Ok(json!({
                "status": "matched",
                "actualString": "\u{FEFF}hello",
                "strategy": "line_trimmed",
                "candidateCount": 1,
            }))
        );

        let skipped = find_edit_match(json!({
            "content": "\u{FEFF}hello\nworld",
            "search": "  hello\n",
            "replaceAll": true,
        }));
        assert_eq!(skipped, Ok(json!({ "status": "not_found" })));

        // Indentation flexible preserves relative indent while ignoring common indent.
        let indent = find_edit_match(json!({
            "content": "fn main() {\n    if x {\n        run();\n    }\n}",
            "search": "if x {\n    run();\n}",
            "replaceAll": false,
        }));
        assert_eq!(
            indent,
            Ok(json!({
                "status": "matched",
                "actualString": "    if x {\n        run();\n    }",
                "strategy": "line_trimmed",
                "candidateCount": 1,
            }))
        );

        // Direct check of indentation_flexible helper on shifted blocks and blank lines.
        let content = crate::gated::utf16::units("    a\n  \n      b");
        let search = crate::gated::utf16::units("  a\n  \n    b");
        let shifted = collect_indentation_flexible_candidates(&content, &search);
        assert_eq!(shifted, vec![content]);

        let mismatched = collect_indentation_flexible_candidates(
            &crate::gated::utf16::units("    a\n      b"),
            &crate::gated::utf16::units("  a\n  b"),
        );
        assert!(mismatched.is_empty());

        let anchor = find_edit_match(json!({
            "content": "start\n  const alphaBeta = 1;\nend",
            "search": "start\n  const alphaBete = 1;\nend",
            "replaceAll": false,
        }));
        assert_eq!(
            anchor,
            Ok(json!({
                "status": "matched",
                "actualString": "start\n  const alphaBeta = 1;\nend",
                "strategy": "block_anchor",
                "candidateCount": 1,
            }))
        );
    }

    #[test]
    fn preserve_quote_style_and_letter_category() {
        assert_eq!(
            preserve_quote_style(
                "\"hi\"".into(),
                "\u{201C}hi\u{201D}".into(),
                "say \"bye\" (\"ok\")".into()
            ),
            Ok("say \u{201C}bye\u{201D} (\u{201C}ok\u{201D})".into())
        );
        assert_eq!(
            preserve_quote_style(
                "'it'".into(),
                "\u{2018}it\u{2019}".into(),
                "don't 'stop' \u{2014}'go'".into()
            ),
            Ok("don\u{2019}t \u{2018}stop\u{2019} \u{2014}\u{2018}go\u{2019}".into())
        );
        // Roman numeral Ⅰ is General Category Nl (not \p{L}), so not treated as letter contraction.
        assert_eq!(
            preserve_quote_style("'x'".into(), "\u{2018}x\u{2019}".into(), "Ⅰ'a".into()),
            Ok("Ⅰ\u{2019}a".into())
        );
        assert_eq!(
            normalize_line_endings("a\r\nb\rc\r\n".into()),
            Ok("a\nb\rc\n".into())
        );
    }

    #[test]
    fn invalid_inputs_return_type_error() {
        for bad in [json!({"a": {"b": "c"}}), json!([]), json!("x"), Value::Null] {
            let res = find_edit_match(bad);
            assert!(
                matches!(res, Err(ref e) if e.starts_with("TypeError: ")),
                "{res:?}"
            );
        }
    }
}
