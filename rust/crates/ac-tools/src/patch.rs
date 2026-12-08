//! 4-pass fuzzy search-replace & unified hunk patcher adapted from deepseek-harness / codex-rs.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum PatchError {
    #[error("target block not found in file after 4-pass matching")]
    NotFound,
    #[error("ambiguous match ({count} occurrences); provide more surrounding context")]
    Ambiguous { count: usize },
    #[error("empty search block is not allowed")]
    EmptySearch,
}

fn normalize_unicode_punct(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201C}' | '\u{201D}' => '"',
            '\u{00A0}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}' => ' ',
            other => other,
        })
        .collect()
}

fn find_sequence_pass<F>(haystack: &[&str], needle: &[&str], normalize: F) -> Vec<usize>
where
    F: Fn(&str) -> String,
{
    if needle.is_empty() || needle.len() > haystack.len() {
        return Vec::new();
    }
    let norm_needle: Vec<String> = needle.iter().map(|l| normalize(l)).collect();
    let norm_hay: Vec<String> = haystack.iter().map(|l| normalize(l)).collect();

    let mut matches = Vec::new();
    for start in 0..=(norm_hay.len() - norm_needle.len()) {
        if norm_hay[start..start + norm_needle.len()] == norm_needle[..] {
            matches.push(start);
        }
    }
    matches
}

/// 4-pass sequence locator:
/// 1. Exact line match
/// 2. Trim trailing whitespace
/// 3. Trim both ends
/// 4. Normalize unicode punctuation (smart quotes, unicode dashes, unicode spaces)
pub fn seek_sequence_4pass(haystack: &[&str], needle: &[&str]) -> Result<usize, PatchError> {
    if needle.is_empty() {
        return Err(PatchError::EmptySearch);
    }

    let passes: [fn(&str) -> String; 4] = [
        |s| s.to_string(),
        |s| s.trim_end().to_string(),
        |s| s.trim().to_string(),
        |s| normalize_unicode_punct(s.trim()),
    ];

    for pass in passes {
        let hits = find_sequence_pass(haystack, needle, pass);
        if hits.len() == 1 {
            return Ok(hits[0]);
        }
        if hits.len() > 1 {
            return Err(PatchError::Ambiguous { count: hits.len() });
        }
    }

    Err(PatchError::NotFound)
}

#[derive(Debug, Clone)]
pub struct PatchOutcome {
    pub updated_content: String,
    pub lines_added: u32,
    pub lines_removed: u32,
}

/// Applies a single search/replace patch atomically (LF-normalized matching, preserving trailing newline).
pub fn apply_search_replace(
    original: &str,
    search: &str,
    replace: &str,
) -> Result<PatchOutcome, PatchError> {
    if search.is_empty() {
        return Err(PatchError::EmptySearch);
    }

    let had_crlf = original.contains("\r\n");
    let had_trailing_nl = original.ends_with('\n');
    let orig_lf = original.replace("\r\n", "\n");
    let search_lf = search.replace("\r\n", "\n");
    let replace_lf = replace.replace("\r\n", "\n");

    let hay: Vec<&str> = orig_lf.lines().collect();
    let needle: Vec<&str> = search_lf.lines().collect();
    let repl: Vec<&str> = if replace_lf.is_empty() {
        Vec::new()
    } else {
        replace_lf.lines().collect()
    };

    let idx = seek_sequence_4pass(&hay, &needle)?;

    let mut out_lines: Vec<&str> =
        Vec::with_capacity(hay.len().saturating_sub(needle.len()) + repl.len());
    out_lines.extend_from_slice(&hay[..idx]);
    out_lines.extend_from_slice(&repl);
    out_lines.extend_from_slice(&hay[idx + needle.len()..]);

    let sep = if had_crlf { "\r\n" } else { "\n" };
    let mut updated = out_lines.join(sep);
    if had_trailing_nl && !updated.is_empty() {
        updated.push_str(sep);
    }

    Ok(PatchOutcome {
        updated_content: updated,
        lines_added: repl.len() as u32,
        lines_removed: needle.len() as u32,
    })
}
