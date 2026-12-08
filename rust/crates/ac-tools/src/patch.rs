//! 8-stage fuzzy search-replace & atomic multi-edit patcher adapted from ZCode, OpenCode,
//! deepseek-harness, and codex-rs.
//!
//! Matching stages (applied strictly in order, stopping on the first unambiguous match):
//! 1. Exact line match
//! 2. Trailing-whitespace trimmed match
//! 3. Both-ends trimmed match
//! 4. Indentation-flexible match (dedents common indent and re-applies file's base indent)
//! 5. Collapsed horizontal whitespace match
//! 6. Escape-sequence normalized match (`\n`, `\t`, `\"`, `\'`)
//! 7. Unicode punctuation normalized match (smart quotes, em/en-dashes, NBSP)
//! 8. Block-anchor fuzzy match (>=3 lines: trimmed first/last anchors + Dice similarity >= 0.65)
//!
//! When all 8 stages miss, the gated ZCode edit matcher (`ac-ported-zcode::gated::edit_matchers`)
//! gets a last try: it also recovers searches pasted with `read_file` line-number prefixes.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum PatchError {
    #[error("target block not found in file after 8-stage matching")]
    NotFound,
    #[error("ambiguous match ({count} occurrences); provide more surrounding context")]
    Ambiguous { count: usize },
    #[error("empty search block is not allowed")]
    EmptySearch,
    #[error("multi_edit requires at least one edit")]
    EmptyEdits,
    #[error("edit #{index} failed: {source}")]
    EditFailed {
        index: usize,
        #[source]
        source: Box<PatchError>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchStage {
    Exact,
    TrimTrailing,
    TrimBoth,
    IndentFlexible,
    WhitespaceCollapsed,
    EscapeNormalized,
    UnicodeNormalized,
    BlockAnchor,
    /// Recovered by the gated ZCode edit matcher after the 8 native stages missed.
    PortedMatcher,
}

impl MatchStage {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Exact => "exact",
            Self::TrimTrailing => "trim_trailing",
            Self::TrimBoth => "trim_both",
            Self::IndentFlexible => "indent_flexible",
            Self::WhitespaceCollapsed => "whitespace_collapsed",
            Self::EscapeNormalized => "escape_normalized",
            Self::UnicodeNormalized => "unicode_normalized",
            Self::BlockAnchor => "block_anchor",
            Self::PortedMatcher => "ported_matcher",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchLocation {
    pub start_line: usize,
    pub matched_len: usize,
    pub stage: MatchStage,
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

fn collapse_whitespace(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_ws = false;
    for c in s.trim().chars() {
        if c.is_whitespace() {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(c);
            prev_ws = false;
        }
    }
    out
}

fn unescape_common(s: &str) -> String {
    s.trim()
        .replace("\\t", "\t")
        .replace("\\\"", "\"")
        .replace("\\'", "'")
        .replace("\\\\", "\\")
}

fn common_indent_prefix(lines: &[&str]) -> String {
    let non_empty: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|l| !l.trim().is_empty())
        .collect();
    if non_empty.is_empty() {
        return String::new();
    }
    let min_ws = non_empty
        .iter()
        .map(|l| l.len() - l.trim_start_matches([' ', '\t']).len())
        .min()
        .unwrap_or(0);
    non_empty[0][..min_ws].to_string()
}

fn dedent_lines(lines: &[&str]) -> Vec<String> {
    let min_ws = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start_matches([' ', '\t']).len())
        .min()
        .unwrap_or(0);
    lines
        .iter()
        .map(|l| {
            if l.trim().is_empty() {
                String::new()
            } else {
                let cut = min_ws.min(l.len());
                l[cut..].trim_end().to_string()
            }
        })
        .collect()
}

fn reindent_lines(lines: &[&str], target_indent: &str) -> Vec<String> {
    let dedented = dedent_lines(lines);
    dedented
        .into_iter()
        .map(|l| {
            if l.is_empty() {
                String::new()
            } else {
                format!("{target_indent}{l}")
            }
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

fn find_indent_flexible(haystack: &[&str], needle: &[&str]) -> Vec<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return Vec::new();
    }
    let norm_needle = dedent_lines(needle);
    let mut matches = Vec::new();
    for start in 0..=(haystack.len() - needle.len()) {
        let window = &haystack[start..start + needle.len()];
        if dedent_lines(window) == norm_needle {
            matches.push(start);
        }
    }
    matches
}

fn dice_similarity(a: &str, b: &str) -> f64 {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    if a_chars.is_empty() && b_chars.is_empty() {
        return 1.0;
    }
    if a_chars.len() < 2 || b_chars.len() < 2 {
        return if a == b { 1.0 } else { 0.0 };
    }
    let mut a_bi: std::collections::HashMap<(char, char), usize> = std::collections::HashMap::new();
    for w in a_chars.windows(2) {
        *a_bi.entry((w[0], w[1])).or_insert(0) += 1;
    }
    let mut overlap = 0usize;
    for w in b_chars.windows(2) {
        if let Some(cnt) = a_bi.get_mut(&(w[0], w[1])) {
            if *cnt > 0 {
                *cnt -= 1;
                overlap += 1;
            }
        }
    }
    (2.0 * overlap as f64) / ((a_chars.len() - 1 + b_chars.len() - 1) as f64)
}

fn find_block_anchor(haystack: &[&str], needle: &[&str]) -> Vec<(usize, usize, f64)> {
    if needle.len() < 3 || haystack.len() < 3 {
        return Vec::new();
    }
    let first_anchor = needle[0].trim();
    let last_anchor = needle[needle.len() - 1].trim();
    if first_anchor.is_empty() || last_anchor.is_empty() {
        return Vec::new();
    }
    let needle_mid = needle[1..needle.len() - 1]
        .iter()
        .map(|l| collapse_whitespace(l))
        .collect::<Vec<_>>()
        .join("\n");

    let mut candidates = Vec::new();
    let max_span = (needle.len() + 6).min(haystack.len());
    let min_span = needle.len().saturating_sub(2).max(3);

    for start in 0..haystack.len() {
        if haystack[start].trim() != first_anchor {
            continue;
        }
        let end_min = start + min_span - 1;
        let end_max = (start + max_span - 1).min(haystack.len() - 1);
        for end in end_min..=end_max {
            if haystack[end].trim() != last_anchor {
                continue;
            }
            let hay_mid = haystack[start + 1..end]
                .iter()
                .map(|l| collapse_whitespace(l))
                .collect::<Vec<_>>()
                .join("\n");
            let sim = dice_similarity(&hay_mid, &needle_mid);
            if sim >= 0.65 {
                candidates.push((start, end - start + 1, sim));
            }
        }
    }
    candidates
}

/// Preserved 4-pass sequence locator for backwards compatibility.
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

/// 8-stage fuzzy sequence locator used by `apply_patch` and `multi_edit`.
pub fn seek_sequence_8stage(
    haystack: &[&str],
    needle: &[&str],
) -> Result<MatchLocation, PatchError> {
    if needle.is_empty() {
        return Err(PatchError::EmptySearch);
    }

    let check_hits = |hits: Vec<usize>, stage: MatchStage| -> Option<Result<MatchLocation, PatchError>> {
        if hits.len() == 1 {
            Some(Ok(MatchLocation {
                start_line: hits[0],
                matched_len: needle.len(),
                stage,
            }))
        } else if hits.len() > 1 {
            Some(Err(PatchError::Ambiguous { count: hits.len() }))
        } else {
            None
        }
    };

    // Stages 1–3: Exact -> TrimTrailing -> TrimBoth
    if let Some(res) = check_hits(
        find_sequence_pass(haystack, needle, |s| s.to_string()),
        MatchStage::Exact,
    ) {
        return res;
    }
    if let Some(res) = check_hits(
        find_sequence_pass(haystack, needle, |s| s.trim_end().to_string()),
        MatchStage::TrimTrailing,
    ) {
        return res;
    }
    if let Some(res) = check_hits(
        find_sequence_pass(haystack, needle, |s| s.trim().to_string()),
        MatchStage::TrimBoth,
    ) {
        return res;
    }

    // Stage 4: Indentation-flexible (relative indent preserved)
    if let Some(res) = check_hits(
        find_indent_flexible(haystack, needle),
        MatchStage::IndentFlexible,
    ) {
        return res;
    }

    // Stage 5: Collapsed whitespace
    if let Some(res) = check_hits(
        find_sequence_pass(haystack, needle, collapse_whitespace),
        MatchStage::WhitespaceCollapsed,
    ) {
        return res;
    }

    // Stage 6: Escape-normalized
    if let Some(res) = check_hits(
        find_sequence_pass(haystack, needle, unescape_common),
        MatchStage::EscapeNormalized,
    ) {
        return res;
    }

    // Stage 7: Unicode punctuation normalized
    if let Some(res) = check_hits(
        find_sequence_pass(haystack, needle, |s| normalize_unicode_punct(s.trim())),
        MatchStage::UnicodeNormalized,
    ) {
        return res;
    }

    // Stage 8: Block-anchor similarity match (>=3 lines)
    let mut anchors = find_block_anchor(haystack, needle);
    if anchors.len() == 1 {
        let (start_line, matched_len, _) = anchors[0];
        return Ok(MatchLocation {
            start_line,
            matched_len,
            stage: MatchStage::BlockAnchor,
        });
    } else if anchors.len() > 1 {
        anchors.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
        // Accept uniquely dominant anchor candidate if clearly separated from runner-up
        if anchors[0].2 - anchors[1].2 >= 0.15 {
            return Ok(MatchLocation {
                start_line: anchors[0].0,
                matched_len: anchors[0].1,
                stage: MatchStage::BlockAnchor,
            });
        }
        return Err(PatchError::Ambiguous {
            count: anchors.len(),
        });
    }

    Err(PatchError::NotFound)
}

#[derive(Debug, Clone)]
pub struct PatchOutcome {
    pub updated_content: String,
    pub lines_added: u32,
    pub lines_removed: u32,
    pub stage: MatchStage,
}

#[derive(Debug, Clone)]
pub struct SearchReplaceEdit {
    pub search: String,
    pub replace: String,
}

#[derive(Debug, Clone)]
pub struct MultiEditOutcome {
    pub updated_content: String,
    pub total_lines_added: u32,
    pub total_lines_removed: u32,
    pub edits_applied: usize,
    pub stages: Vec<MatchStage>,
}

/// Applies a single search/replace patch atomically using 8-stage fuzzy matching
/// (LF-normalized matching, preserving CRLF and trailing newline).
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
    let repl_raw: Vec<&str> = if replace_lf.is_empty() {
        Vec::new()
    } else {
        replace_lf.lines().collect()
    };

    let loc = match seek_sequence_8stage(&hay, &needle) {
        Ok(loc) => loc,
        Err(PatchError::NotFound) => {
            return apply_via_ported_matcher(&orig_lf, &search_lf, &replace_lf, had_crlf)
        }
        Err(e) => return Err(e),
    };

    // Preserve target file's base indentation when matched via IndentFlexible or TrimBoth
    let owned_repl: Vec<String> = if matches!(
        loc.stage,
        MatchStage::IndentFlexible | MatchStage::TrimBoth
    ) && !repl_raw.is_empty()
    {
        let matched_window = &hay[loc.start_line..loc.start_line + loc.matched_len];
        let hay_indent = common_indent_prefix(matched_window);
        let search_indent = common_indent_prefix(&needle);
        if hay_indent != search_indent {
            reindent_lines(&repl_raw, &hay_indent)
        } else {
            repl_raw.iter().map(|s| (*s).to_string()).collect()
        }
    } else {
        repl_raw.iter().map(|s| (*s).to_string()).collect()
    };

    let mut out_lines: Vec<String> = Vec::with_capacity(
        hay.len().saturating_sub(loc.matched_len) + owned_repl.len(),
    );
    out_lines.extend(hay[..loc.start_line].iter().map(|s| (*s).to_string()));
    out_lines.extend(owned_repl.iter().cloned());
    out_lines.extend(
        hay[loc.start_line + loc.matched_len..]
            .iter()
            .map(|s| (*s).to_string()),
    );

    let sep = if had_crlf { "\r\n" } else { "\n" };
    let mut updated = out_lines.join(sep);
    if had_trailing_nl && !updated.is_empty() {
        updated.push_str(sep);
    }

    Ok(PatchOutcome {
        updated_content: updated,
        lines_added: owned_repl.len() as u32,
        lines_removed: loc.matched_len as u32,
        stage: loc.stage,
    })
}

/// Last-chance match through the gated ZCode edit matcher. It returns the exact text it matched,
/// so the replacement is a plain substring swap; only a unique match is accepted.
fn apply_via_ported_matcher(
    orig_lf: &str,
    search_lf: &str,
    replace_lf: &str,
    had_crlf: bool,
) -> Result<PatchOutcome, PatchError> {
    use ac_ported_zcode::gated::edit_matchers::{find_edit_match, normalize_replacement_for_match};

    let res = find_edit_match(serde_json::json!({
        "content": orig_lf,
        "search": search_lf,
        "replaceAll": false,
    }))
    .map_err(|_| PatchError::NotFound)?;
    let count = res["candidateCount"].as_u64().unwrap_or(0) as usize;
    let actual = match res["status"].as_str() {
        Some("matched") if count == 1 => res["actualString"].as_str().unwrap_or_default(),
        Some("matched" | "ambiguous") => return Err(PatchError::Ambiguous { count }),
        _ => return Err(PatchError::NotFound),
    };
    if actual.is_empty() || orig_lf.matches(actual).count() != 1 {
        return Err(PatchError::NotFound);
    }
    let strategy = res["strategy"].as_str().unwrap_or_default().to_string();
    let replacement = normalize_replacement_for_match(strategy, replace_lf.to_string())
        .unwrap_or_else(|_| replace_lf.to_string());

    let updated_lf = orig_lf.replacen(actual, &replacement, 1);
    let updated = if had_crlf {
        updated_lf.replace('\n', "\r\n")
    } else {
        updated_lf
    };
    Ok(PatchOutcome {
        updated_content: updated,
        lines_added: replacement.lines().count() as u32,
        lines_removed: actual.lines().count() as u32,
        stage: MatchStage::PortedMatcher,
    })
}

/// Applies multiple search/replace edits sequentially in memory; atomic all-or-nothing.
pub fn apply_multi_edit(
    original: &str,
    edits: &[SearchReplaceEdit],
) -> Result<MultiEditOutcome, PatchError> {
    if edits.is_empty() {
        return Err(PatchError::EmptyEdits);
    }
    let mut current = original.to_string();
    let mut total_added = 0u32;
    let mut total_removed = 0u32;
    let mut stages = Vec::with_capacity(edits.len());

    for (idx, edit) in edits.iter().enumerate() {
        let outcome =
            apply_search_replace(&current, &edit.search, &edit.replace).map_err(|err| {
                PatchError::EditFailed {
                    index: idx,
                    source: Box::new(err),
                }
            })?;
        current = outcome.updated_content;
        total_added = total_added.saturating_add(outcome.lines_added);
        total_removed = total_removed.saturating_add(outcome.lines_removed);
        stages.push(outcome.stage);
    }

    Ok(MultiEditOutcome {
        updated_content: current,
        total_lines_added: total_added,
        total_lines_removed: total_removed,
        edits_applied: edits.len(),
        stages,
    })
}
