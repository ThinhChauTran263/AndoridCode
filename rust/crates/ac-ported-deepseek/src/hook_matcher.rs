//! Pure-Rust port of DeepSeek Harness hook-protocol matcher
//! (`packages/experimental/hook-protocol/src/matcher.ts`).
//!
//! Supports both hook dialects:
//! - `ClaudeCode`: treats alphanumeric/underscore/pipe patterns (`Read|Write|Edit`)
//!   as exact literal alternatives and all other non-empty patterns as unanchored
//!   regexes.
//! - `Codex`: treats every non-empty pattern as an unanchored regex.
//! - Absent, empty (`""`), and `"*"` are match-all sentinels.
//! - Invalid regexes return `false` at runtime (never panic) and produce a
//!   stable diagnostic string via [`matcher_diagnostic`] at config validation time.

#![forbid(unsafe_code)]

use regex::Regex;
use serde::{Deserialize, Serialize};

/// Dialect controlling literal-vs-regex interpretation of hook matcher patterns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MatcherMode {
    #[serde(rename = "claude-code")]
    ClaudeCode,
    #[serde(rename = "codex")]
    Codex,
}

impl MatcherMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude-code",
            Self::Codex => "codex",
        }
    }
}

/// Generic hook group matching DeepSeek `MatcherGroup`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookMatcherGroup<H> {
    #[serde(default)]
    pub matcher: Option<String>,
    pub hooks: Vec<H>,
}

fn is_match_all(matcher: Option<&str>) -> bool {
    matches!(matcher, None | Some("") | Some("*"))
}

fn is_claude_literal(pattern: &str) -> bool {
    !pattern.is_empty()
        && pattern
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'|')
}

/// Validates a configured hook matcher, returning `None` when valid or a stable
/// diagnostic message when malformed.
pub fn matcher_diagnostic(matcher: Option<&str>, mode: MatcherMode) -> Option<String> {
    if is_match_all(matcher) {
        return None;
    }
    let pattern = matcher.unwrap_or_default();
    if mode == MatcherMode::ClaudeCode && is_claude_literal(pattern) {
        return None;
    }
    match Regex::new(pattern) {
        Ok(_) => None,
        Err(_) => {
            let quoted = serde_json::to_string(pattern).unwrap_or_else(|_| format!("\"{pattern}\""));
            Some(format!("invalid {} regex matcher {quoted}", mode.as_str()))
        }
    }
}

/// Returns `true` when `matcher` selects `query` under `mode`.
/// Invalid regexes are contained as `false` rather than panicking.
pub fn matches_matcher(matcher: Option<&str>, query: &str, mode: MatcherMode) -> bool {
    if is_match_all(matcher) {
        return true;
    }
    let pattern = matcher.unwrap_or_default();
    if mode == MatcherMode::ClaudeCode && is_claude_literal(pattern) {
        return pattern.split('|').any(|alt| alt == query);
    }
    Regex::new(pattern)
        .map(|re| re.is_match(query))
        .unwrap_or(false)
}

/// Selects configured hook groups (in config order) that have at least one hook
/// and match `query` under `mode`.
pub fn select_hook_groups<'a, H>(
    groups: &'a [HookMatcherGroup<H>],
    query: &str,
    mode: MatcherMode,
) -> Vec<&'a HookMatcherGroup<H>> {
    groups
        .iter()
        .filter(|g| !g.hooks.is_empty() && matches_matcher(g.matcher.as_deref(), query, mode))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_all_sentinels_and_claude_literal_pipe_alternatives() {
        for mode in [MatcherMode::ClaudeCode, MatcherMode::Codex] {
            assert!(matches_matcher(None, "Bash", mode));
            assert!(matches_matcher(Some(""), "Bash", mode));
            assert!(matches_matcher(Some("*"), "Bash", mode));
            assert_eq!(matcher_diagnostic(Some("*"), mode), None);
        }

        // Claude literal alternatives are exact matches, not substring regexes
        assert!(matches_matcher(
            Some("Read|Write|Edit"),
            "Write",
            MatcherMode::ClaudeCode
        ));
        assert!(!matches_matcher(
            Some("Read|Write|Edit"),
            "WriteFile",
            MatcherMode::ClaudeCode
        ));

        // Codex treats the same pattern as unanchored regex, matching substring
        assert!(matches_matcher(
            Some("Read|Write|Edit"),
            "WriteFile",
            MatcherMode::Codex
        ));
    }

    #[test]
    fn regex_patterns_and_invalid_regex_containment() {
        assert!(matches_matcher(
            Some("^mcp__github__.*"),
            "mcp__github__list_issues",
            MatcherMode::ClaudeCode
        ));
        assert!(!matches_matcher(
            Some("[unclosed"),
            "Bash",
            MatcherMode::ClaudeCode
        ));
        assert_eq!(
            matcher_diagnostic(Some("[unclosed"), MatcherMode::ClaudeCode).as_deref(),
            Some("invalid claude-code regex matcher \"[unclosed\"")
        );
        assert_eq!(
            matcher_diagnostic(Some("[unclosed"), MatcherMode::Codex).as_deref(),
            Some("invalid codex regex matcher \"[unclosed\"")
        );
    }

    #[test]
    fn select_hook_groups_skips_empty_and_preserves_order() {
        let groups = vec![
            HookMatcherGroup {
                matcher: Some("Bash".into()),
                hooks: Vec::<String>::new(),
            },
            HookMatcherGroup {
                matcher: Some("Bash|Edit".into()),
                hooks: vec!["h1".into()],
            },
            HookMatcherGroup {
                matcher: Some("Read".into()),
                hooks: vec!["h2".into()],
            },
            HookMatcherGroup {
                matcher: None,
                hooks: vec!["h3".into()],
            },
        ];
        let selected = select_hook_groups(&groups, "Bash", MatcherMode::ClaudeCode);
        assert_eq!(selected.len(), 2);
        assert_eq!(selected[0].hooks, vec!["h1"]);
        assert_eq!(selected[1].hooks, vec!["h3"]);
    }
}
