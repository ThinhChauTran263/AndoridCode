//! Single-pass linear-time credential pre-gate, ReDoS-safe PEM scanner, 7-gate bare-secret
//! entropy detector, and leak-free refusal diagnostics (wired from `ac-ported-kirocrew` + `ac-ported-zcode`).

use std::sync::OnceLock;

use ac_ported_kirocrew::pem_scan;
use ac_ported_kirocrew::secret_entropy;
pub use ac_ported_kirocrew::security_diagnostics::{
    annotate_refusal, case_distinct_names, refusal_diagnostic, refusal_rule_id, RefusalDiagnostic,
    RefusalSpanShape,
};
use regex::bytes::Regex as BytesRegex;
use regex::Regex;
use sha2::{Digest, Sha256};

/// Computes a lowercase hexadecimal SHA-256 digest of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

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
            r"://[^\s:/@]+:[^\s/@]+@)"
        ))
        .unwrap_or_else(|_| unreachable!("static redaction regex"))
    })
}

/// Returns `true` if `text` contains a `-----BEGIN ...PRIVATE KEY-----` header with no
/// closing `-----END ...PRIVATE KEY-----` marker after it, computed in O(n) via
/// `ac_ported_kirocrew::pem_scan`.
pub fn has_unclosed_pem_header(text: &str) -> bool {
    if !text.contains(pem_scan::HEADER_PREFIX) {
        return false;
    }
    let last_end = pem_scan::last_end_start_byte(text);
    let mut search = 0usize;
    while let Some(rel) = text[search..].find(pem_scan::HEADER_PREFIX) {
        let pos = search + rel;
        if pem_scan::has_no_end_after_byte(text, pos, last_end) {
            return true;
        }
        search = pos + pem_scan::HEADER_PREFIX.len();
    }
    false
}

/// Linear-time scrubber for any unclosed PEM private key headers detected by `pem_scan`.
fn redact_unclosed_pem_headers(text: &str) -> String {
    if !text.contains(pem_scan::HEADER_PREFIX) {
        return text.to_string();
    }
    let last_end = pem_scan::last_end_start_byte(text);
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0usize;
    let mut search = 0usize;
    let mut changed = false;

    while let Some(rel) = text[search..].find(pem_scan::HEADER_PREFIX) {
        let pos = search + rel;
        if pem_scan::has_no_end_after_byte(text, pos, last_end) {
            out.push_str(&text[cursor..pos]);
            out.push_str("[REDACTED_SECRET]");
            // Advance past the header line and any contiguous base64 PEM body lines.
            let mut end = text[pos..]
                .find('\n')
                .map(|nl| pos + nl + 1)
                .unwrap_or(text.len());
            while end < text.len() {
                let line_end = text[end..]
                    .find('\n')
                    .map(|nl| end + nl + 1)
                    .unwrap_or(text.len());
                let line = text[end..line_end].trim();
                let looks_pem_body = !line.is_empty()
                    && line.len() >= 16
                    && line
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='));
                if looks_pem_body {
                    end = line_end;
                } else {
                    break;
                }
            }
            cursor = end;
            search = end;
            changed = true;
        } else {
            search = pos + pem_scan::HEADER_PREFIX.len();
        }
    }

    if !changed {
        return text.to_string();
    }
    out.push_str(&text[cursor..]);
    out
}

fn is_base64_run_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'+' || b == b'/'
}

/// Replaces any unlabelled 40+ char base64 run matching the 7-gate `secret_entropy`
/// bare AWS-secret detector with `[REDACTED_SECRET]`.
fn redact_bare_entropy_secrets(text: &str) -> String {
    if !secret_entropy::text_contains_bare_secret(text) {
        return text.to_string();
    }
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0usize;
    let mut i = 0usize;

    while i < bytes.len() {
        if is_base64_run_byte(bytes[i]) {
            let start = i;
            while i < bytes.len() && is_base64_run_byte(bytes[i]) {
                i += 1;
            }
            if i - start >= secret_entropy::SECRET_KEY_LEN
                && secret_entropy::contains_bare_secret(&text[start..i])
            {
                out.push_str(&text[cursor..start]);
                out.push_str("[REDACTED_SECRET]");
                cursor = i;
            }
        } else {
            i += 1;
        }
    }

    out.push_str(&text[cursor..]);
    out
}

/// Fast O(n) check returning true if bytes may contain credentials, PEM keys, or
/// unlabelled 40-char high-entropy AWS secrets (`ac_ported_kirocrew::secret_entropy`).
pub fn contains_potential_secret(data: &[u8]) -> bool {
    if pre_gate_regex().is_match(data) {
        return true;
    }
    std::str::from_utf8(data).is_ok_and(secret_entropy::text_contains_bare_secret)
}

/// Redacts detected credentials, closed & unclosed PEM private keys (ReDoS-safe via
/// `ac_ported_kirocrew::pem_scan`), and 7-gate bare AWS secrets (`secret_entropy`)
/// from text prior to logging, memory writes, or SEL hashing.
pub fn redact_secrets(text: &str) -> String {
    let mut current = if pre_gate_regex().is_match(text.as_bytes()) {
        redaction_regex()
            .replace_all(text, "[REDACTED_SECRET]")
            .into_owned()
    } else {
        text.to_string()
    };

    // O(n) ReDoS-safe PEM handling: only invoke closed-PEM block redactor when a valid
    // `-----END ...PRIVATE KEY-----` marker exists; scrub any trailing/unclosed headers linearly.
    if current.contains(pem_scan::HEADER_PREFIX) {
        if pem_scan::last_end_start_byte(&current).is_some() {
            current = ac_ported_zcode::gated::log_redaction::redact_private_key_blocks(
                current.clone(),
                "[REDACTED_SECRET]".to_string(),
            )
            .unwrap_or(current);
        }
        if has_unclosed_pem_header(&current) {
            current = redact_unclosed_pem_headers(&current);
        }
    }

    // 7-gate bare 40-char AWS secret redaction
    redact_bare_entropy_secrets(&current)
}

/// Deep diagnostic log redaction powered by the `rust-anything`-gated ZCode log redaction engine
/// (JSON-aware sensitive-key scrubbing, Bearer/connection-string/header/private-key/user-path redaction)
/// plus bare-secret entropy scrubbing.
pub fn redact_diagnostic_log(text: &str) -> String {
    let base = ac_ported_zcode::gated::log_redaction::redact_diagnostic_log_text(text.to_string())
        .unwrap_or_else(|_| redact_secrets(text));
    redact_bare_entropy_secrets(&base)
}

/// Builds a leak-free structured `RefusalDiagnostic` containing rule ID, component, span,
/// and character-class census without echoing payload bytes.
pub fn build_refusal_diagnostic(
    rule: &str,
    component: &str,
    subject: &str,
    span: Option<(usize, usize)>,
) -> RefusalDiagnostic {
    refusal_diagnostic(rule, component, subject, span)
}

/// Annotates a refusal reason with a leak-free `Refusal diagnostic: ...` line via
/// `ac_ported_kirocrew::security_diagnostics`.
pub fn format_annotated_refusal(
    reason: &str,
    rule: &str,
    component: &str,
    subject: &str,
) -> String {
    let diag = refusal_diagnostic(rule, component, subject, None);
    annotate_refusal(reason, &diag)
}

fn injection_marker_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(</?(?:system|skill_content|available_skills|project_rules|hook_context|compaction_summary)\b[^>]*>|---\s*USER\s+MESSAGE\s+(?:BEGIN|END)\s*---)",
        )
        .unwrap_or_else(|_| unreachable!("static injection marker regex"))
    })
}

/// Neutralizes forged structural prompt-injection markers in untrusted memory/skill/external text.
pub fn neutralize_prompt_injection_markers(text: &str) -> String {
    injection_marker_regex()
        .replace_all(text, |caps: &regex::Captures<'_>| {
            let m = caps.get(0).map(|x| x.as_str()).unwrap_or("");
            if m.starts_with('<') {
                m.replace('<', "&lt;").replace('>', "&gt;")
            } else if m.to_ascii_uppercase().contains("BEGIN") {
                "--- user-message-begin ---".to_string()
            } else {
                "--- user-message-end ---".to_string()
            }
        })
        .into_owned()
}
