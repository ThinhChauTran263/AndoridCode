//! Pure-Rust port of KiroCrew metadata-only skill deduplication prompt builder
//! and tri-state verdict parser (`skills_dedupe.py`).
//!
//! Covers:
//! - [`build_dedupe_prompt`]: compact metadata-only judge prompt comparing a new
//!   skill candidate against existing skills
//! - [`parse_dedupe_verdict`]: whole-token tri-state parser (`NEW`, `DUP <key>`,
//!   `UPDATE <key>`) immune to substring prefix collisions, prose wrappers,
//!   code fences, trailing punctuation, and echoing the prompt's `"NEW"` word

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

/// Compact skill identity used for deduplication comparison.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillMetaSummary {
    pub key: String,
    pub description: String,
    #[serde(default)]
    pub triggers: String,
}

/// Tri-state deduplication verdict matching KiroCrew `VERDICT_NEW` / `DUP` / `UPDATE`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verdict", content = "key", rename_all = "lowercase")]
pub enum DedupeVerdict {
    New,
    Dup(String),
    Update(String),
}

fn collapse_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn meta_line(entry: &SkillMetaSummary) -> String {
    let key = entry.key.trim();
    let desc = collapse_whitespace(&entry.description);
    let trig = collapse_whitespace(&entry.triggers);
    let mut line = format!("- {key}: {desc}");
    if !trig.is_empty() {
        line.push_str(&format!(" [triggers: {trig}]"));
    }
    line
}

/// Builds the metadata-only deduplication judge prompt comparing `candidate`
/// against all `existing` skills.
pub fn build_dedupe_prompt(
    candidate: &SkillMetaSummary,
    existing: &[SkillMetaSummary],
) -> String {
    let existing_block = if existing.is_empty() {
        "(none)".to_string()
    } else {
        existing
            .iter()
            .map(meta_line)
            .collect::<Vec<_>>()
            .join("\n")
    };
    let cand = meta_line(candidate);
    format!(
        "You are de-duplicating a library of auto-generated agent skills. \
A NEW skill candidate was just produced. Decide whether it is \
essentially the SAME skill as one that already exists — i.e. it \
captures the same procedure / would be triggered by the same \
situations, even if the wording differs. Minor scope differences are \
NOT duplicates; near-identical purpose IS a duplicate.\n\n\
NEW candidate:\n{cand}\n\n\
EXISTING skills:\n{existing_block}\n\n\
Reply with EXACTLY ONE of the following forms — nothing else, no \
explanation:\n\
- `NONE` — the candidate is genuinely new; no existing skill covers it.\n\
- `DUP <key>` — the candidate is the same skill as <key> and adds nothing new (a plain duplicate).\n\
- `UPDATE <key>` — the candidate is the same skill as <key> but carries meaningful NEW requirements or steps worth folding into the existing skill.\n\n\
<key> must be the exact key of an existing skill above (e.g. `DUP auto/deploy-timeout`)."
    )
}

fn is_token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'/' | b'-')
}

fn extract_tokens(text: &str) -> Vec<Vec<String>> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if is_token_char(bytes[i]) {
            let start = i;
            while i < bytes.len() && is_token_char(bytes[i]) {
                i += 1;
            }
            let tok = &text[start..i];
            let mut forms = vec![tok.to_string()];
            if tok.ends_with('.') {
                let stripped = tok.trim_end_matches('.');
                if !stripped.is_empty() {
                    forms.push(stripped.to_string());
                }
            }
            out.push(forms);
        } else {
            i += 1;
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RawVerdict {
    None,
    Dup,
    Update,
}

fn match_verdict_word(word: &str) -> Option<RawVerdict> {
    match word {
        "NONE" => Some(RawVerdict::None),
        "DUP" => Some(RawVerdict::Dup),
        "UPDATE" => Some(RawVerdict::Update),
        _ => None,
    }
}

fn first_verdict(tokens: &[Vec<String>]) -> Option<(RawVerdict, usize)> {
    for exact in [true, false] {
        for (pos, forms) in tokens.iter().enumerate() {
            for form in forms {
                let candidate = if exact {
                    form.as_str()
                } else {
                    // Compare case-insensitively on second pass
                    match form.to_ascii_uppercase().as_str() {
                        "NONE" => return Some((RawVerdict::None, pos)),
                        "DUP" => return Some((RawVerdict::Dup, pos)),
                        "UPDATE" => return Some((RawVerdict::Update, pos)),
                        _ => continue,
                    }
                };
                if let Some(v) = match_verdict_word(candidate) {
                    return Some((v, pos));
                }
            }
        }
    }
    None
}

fn key_at<'a>(forms: &[String], valid_keys: &'a [&str]) -> Option<&'a str> {
    for form in forms {
        if let Some(&k) = valid_keys.iter().find(|&&k| k == form.as_str()) {
            return Some(k);
        }
    }
    None
}

/// Parses a tri-state deduplication verdict from a judge reply against `valid_keys`.
pub fn parse_dedupe_verdict(text: &str, valid_keys: &[&str]) -> DedupeVerdict {
    if text.is_empty() {
        return DedupeVerdict::New;
    }
    let tokens = extract_tokens(text);
    let found = first_verdict(&tokens);
    if matches!(found, Some((RawVerdict::None, _))) {
        return DedupeVerdict::New;
    }

    let key = match found {
        Some((_, pos)) => tokens[pos + 1..]
            .iter()
            .find_map(|f| key_at(f, valid_keys))
            .or_else(|| tokens[..pos].iter().find_map(|f| key_at(f, valid_keys))),
        None => tokens.iter().find_map(|f| key_at(f, valid_keys)),
    };

    match (found, key) {
        (None, Some(k)) => DedupeVerdict::Dup(k.to_string()),
        (Some((RawVerdict::Dup, _)), Some(k)) => DedupeVerdict::Dup(k.to_string()),
        (Some((RawVerdict::Update, _)), Some(k)) => DedupeVerdict::Update(k.to_string()),
        _ => DedupeVerdict::New,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_exact_tri_state_verdicts_and_avoids_prefix_collisions() {
        let keys = &["auto/deploy-helper", "auto/deploy-helper-v2"];
        assert_eq!(parse_dedupe_verdict("NONE", keys), DedupeVerdict::New);
        assert_eq!(
            parse_dedupe_verdict("DUP auto/deploy-helper-v2.", keys),
            DedupeVerdict::Dup("auto/deploy-helper-v2".into())
        );
        assert_eq!(
            parse_dedupe_verdict("```\nUPDATE `auto/deploy-helper`\n```", keys),
            DedupeVerdict::Update("auto/deploy-helper".into())
        );
        // Bare key backward compatibility => Dup
        assert_eq!(
            parse_dedupe_verdict("auto/deploy-helper", keys),
            DedupeVerdict::Dup("auto/deploy-helper".into())
        );
        // Unknown key falls back to New
        assert_eq!(
            parse_dedupe_verdict("DUP auto/nonexistent", keys),
            DedupeVerdict::New
        );
        // Capitalized DUP wins over lowercase "update" in prose
        assert_eq!(
            parse_dedupe_verdict(
                "No update needed; DUP auto/deploy-helper",
                keys
            ),
            DedupeVerdict::Dup("auto/deploy-helper".into())
        );
    }

    #[test]
    fn builds_compact_dedupe_prompt() {
        let cand = SkillMetaSummary {
            key: "auto/gradle-build".into(),
            description: "Run Android Gradle builds".into(),
            triggers: "gradlew".into(),
        };
        let prompt = build_dedupe_prompt(&cand, &[]);
        assert!(prompt.contains("auto/gradle-build"));
        assert!(prompt.contains("(none)"));
    }
}
