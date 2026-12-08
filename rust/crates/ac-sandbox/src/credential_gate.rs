//! Single-pass linear-time credential pre-gate ported 1:1 from KiroCrew `native/kc_native/src/lib.rs` (Apache-2.0).

use std::sync::OnceLock;

use regex::bytes::Regex as BytesRegex;
use regex::Regex;

/// Exact 21 literals + 5 regexes from KiroCrew `kc_native/src/lib.rs`.
const PRE_GATE_PATTERN: &str = concat!(
    "(?:AKIA|ASIA|AccessKey|aws_secret_access_key|aws_session_token|aws_access_key_id|",
    "SessionToken|PRIVATE KEY-----|xox|github_pat_|glpat-|k_live_|k_test_|SG\\.|",
    "sk-proj-|sk-ant-|sk-[A-Za-z0-9]{20,}|npm_|pypi-|_v1_|GOCSPX-|eyJ|",
    "gh[opsur]_|[0-9]{6,}:[A-Za-z0-9_\\-]{30}|[MNO][A-Za-z0-9_\\-]{22,30}\\.|",
    "://[^\\s:/@]*:[^\\s/]+@|(?i:Authorization\\s*:))"
);

fn pre_gate_regex() -> &'static BytesRegex {
    static RE: OnceLock<BytesRegex> = OnceLock::new();
    RE.get_or_init(|| {
        BytesRegex::new(PRE_GATE_PATTERN).unwrap_or_else(|_| unreachable!("static bytes regex"))
    })
}

fn redaction_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(concat!(
            r"(?i)(?:Bearer\s+[A-Za-z0-9\-._~+/]+=*|",
            r"sk-(?:proj-|ant-)?[A-Za-z0-9\-_]{16,}|",
            r"gh[opsur]_[A-Za-z0-9]{20,}|",
            r"github_pat_[A-Za-z0-9_]{20,}|",
            r"glpat-[A-Za-z0-9\-_]{16,}|",
            r"xox[baprs]-[A-Za-z0-9\-]{12,}|",
            r"AKIA[0-9A-Z]{16}|",
            r"ASIA[0-9A-Z]{16}|",
            r"GOCSPX-[A-Za-z0-9\-_]{16,}|",
            r"-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z ]*PRIVATE KEY-----|",
            r"://[^\s:/@]+:[^\s/@]+@)"
        ))
        .unwrap_or_else(|_| unreachable!("static redaction regex"))
    })
}

/// Fast O(n) check returning true if bytes may contain credentials or secret tokens.
pub fn contains_potential_secret(data: &[u8]) -> bool {
    pre_gate_regex().is_match(data)
}

/// Redacts detected credentials/secrets from text prior to logging, memory writes, or SEL hashing.
pub fn redact_secrets(text: &str) -> String {
    let base = if contains_potential_secret(text.as_bytes()) {
        redaction_regex()
            .replace_all(text, "[REDACTED_SECRET]")
            .into_owned()
    } else {
        text.to_string()
    };
    ac_ported_zcode::gated::log_redaction::redact_private_key_blocks(
        base.clone(),
        "[REDACTED_SECRET]".to_string(),
    )
    .unwrap_or(base)
}

/// Deep diagnostic log redaction powered by the `rust-anything`-gated ZCode log redaction engine
/// (JSON-aware sensitive-key scrubbing, Bearer/connection-string/header/private-key/user-path redaction).
pub fn redact_diagnostic_log(text: &str) -> String {
    ac_ported_zcode::gated::log_redaction::redact_diagnostic_log_text(text.to_string())
        .unwrap_or_else(|_| redact_secrets(text))
}

/// Neutralizes forged structural prompt-injection markers in untrusted memory/skill/external text.
pub fn neutralize_prompt_injection_markers(text: &str) -> String {
    text.replace("--- USER MESSAGE BEGIN ---", "--- user-message-begin ---")
        .replace("--- USER MESSAGE END ---", "--- user-message-end ---")
        .replace("<system>", "&lt;system&gt;")
        .replace("</system>", "&lt;/system&gt;")
}
