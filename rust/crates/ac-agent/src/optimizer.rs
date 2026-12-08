//! Prompt Optimizer with strict word budget (`min(3 * words, 250)`) and verbatim
//! preservation guards for `@path` file references and `[ Paste #N ]` attachments.

use std::sync::OnceLock;

use regex::Regex;

pub const MAX_OPTIMIZED_WORDS: usize = 250;
pub const WORD_EXPANSION_MULTIPLIER: usize = 3;

fn at_path_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?:^|\s)(@[A-Za-z0-9_.\-/\\:]+)").unwrap_or_else(|_| unreachable!("static regex"))
    })
}

fn paste_tag_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\[\s*Paste\s*#\d+\s*\]").unwrap_or_else(|_| unreachable!("static regex"))
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptimizedPrompt {
    pub text: String,
    pub word_budget: usize,
    pub used_fallback: bool,
    pub preserved_tokens: Vec<String>,
}

pub fn count_words(text: &str) -> usize {
    text.split_whitespace().count()
}

/// Exact budget rule: `min(3 * words, 250)` (with minimum floor 1 for non-empty text).
pub fn max_output_words(input: &str) -> usize {
    let words = count_words(input);
    if words == 0 {
        return 0;
    }
    words
        .saturating_mul(WORD_EXPANSION_MULTIPLIER)
        .min(MAX_OPTIMIZED_WORDS)
}

/// Extracts all `@path` mentions and `[ Paste #N ]` placeholders that MUST survive optimization verbatim.
pub fn extract_protected_tokens(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    for cap in at_path_regex().captures_iter(input) {
        if let Some(m) = cap.get(1) {
            let tok = m.as_str().to_string();
            if !tokens.contains(&tok) {
                tokens.push(tok);
            }
        }
    }
    for m in paste_tag_regex().find_iter(input) {
        let tok = m.as_str().to_string();
        if !tokens.contains(&tok) {
            tokens.push(tok);
        }
    }
    tokens
}

pub fn verify_protected_tokens_preserved(original: &str, candidate: &str) -> bool {
    extract_protected_tokens(original)
        .iter()
        .all(|tok| candidate.contains(tok.as_str()))
}

/// Builds the constrained system + user instruction for an LLM-backed prompt optimization call.
pub fn build_optimizer_instruction(original: &str) -> String {
    let budget = max_output_words(original);
    let protected = extract_protected_tokens(original);
    let guard_note = if protected.is_empty() {
        String::new()
    } else {
        format!(
            " You MUST preserve these exact tokens verbatim without altering spelling or spacing: {}.",
            protected.join(", ")
        )
    };
    format!(
        "Rewrite the user's coding request to be clearer, concrete, and directly actionable. \
         Stay within {budget} words.{guard_note} Output only the improved prompt.\n\nOriginal:\n{original}"
    )
}

/// Validates an externally generated optimization candidate against BOTH the word budget
/// (`min(3 * words, 250)`) and the `@path` / `[ Paste #N ]` guard. Falls back to `original`
/// (trimmed) if any protected token was dropped; truncates cleanly if over word budget while
/// keeping protected tokens intact.
pub fn apply_optimized_candidate(original: &str, candidate: &str) -> OptimizedPrompt {
    let budget = max_output_words(original);
    let protected = extract_protected_tokens(original);
    let cleaned = candidate.trim();

    if cleaned.is_empty() || !verify_protected_tokens_preserved(original, cleaned) {
        return OptimizedPrompt {
            text: original.trim().to_string(),
            word_budget: budget,
            used_fallback: true,
            preserved_tokens: protected,
        };
    }

    if count_words(cleaned) <= budget {
        return OptimizedPrompt {
            text: cleaned.to_string(),
            word_budget: budget,
            used_fallback: false,
            preserved_tokens: protected,
        };
    }

    // Over word budget: attempt safe truncation; if truncation drops a protected token, fall back to original
    let truncated: String = cleaned
        .split_whitespace()
        .take(budget)
        .collect::<Vec<_>>()
        .join(" ");

    if verify_protected_tokens_preserved(original, &truncated) {
        OptimizedPrompt {
            text: truncated,
            word_budget: budget,
            used_fallback: false,
            preserved_tokens: protected,
        }
    } else {
        OptimizedPrompt {
            text: original.trim().to_string(),
            word_budget: budget,
            used_fallback: true,
            preserved_tokens: protected,
        }
    }
}

/// Deterministic offline prompt optimizer normalizing whitespace while strictly enforcing
/// `min(3 * words, 250)` and preserving all `@path` and `[ Paste #N ]` tokens.
pub fn optimize_prompt_local(original: &str) -> OptimizedPrompt {
    let normalized = original
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    apply_optimized_candidate(original, &normalized)
}
