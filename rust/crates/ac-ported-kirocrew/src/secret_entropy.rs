//! Pure-Rust port of KiroCrew 7-gate bare AWS-secret entropy detector
//! (`security/redaction_entropy.py`).
//!
//! Detects unlabelled 40-character base64 secret keys (e.g. standalone AWS
//! secret access keys) with conservative multi-gate filtering:
//! 1. Exact length = 40
//! 2. Contains lowercase + uppercase + digit
//! 3. Not all-hex (rejects git SHAs / SHA-256 / MD5)
//! 4. Max consecutive lowercase run <= 5 (rejects camelCase / file paths)
//! 5. Vowel ratio <= 0.30 (rejects dictionary words)
//! 6. Shannon entropy >= 4.3 bits/char (bit-identical first-occurrence order)
//! 7. Does not base64-decode to >= 85% printable ASCII (rejects PKCE/text blobs)
//!
//! Plus sliding-window scanning across `>= 40`-char runs with separator density
//! (`/` <= 3) and code-host routed-commit permalink exclusions.

#![forbid(unsafe_code)]

pub const SECRET_KEY_LEN: usize = 40;
pub const SECRET_ENTROPY_MIN: f64 = 4.3;
pub const SECRET_MAX_LOWER_RUN: usize = 5;
pub const SECRET_MAX_VOWEL_RATIO: f64 = 0.30;
pub const SECRET_MAX_SLASHES: usize = 3;
pub const ROUTED_COMMIT_PIECE_MIN: usize = 8;
pub const SECRET_PRINTABLE_DECODE_RATIO: f64 = 0.85;

const ROUTE_WORDS: &[&str] = &[
    "blob", "blobs", "tree", "trees", "blame", "raw", "commit", "commits", "src",
];

fn is_base64_run_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'+' || b == b'/'
}

fn is_vowel(ch: char) -> bool {
    matches!(ch, 'a' | 'e' | 'i' | 'o' | 'u' | 'A' | 'E' | 'I' | 'O' | 'U')
}

/// Computes Shannon entropy in bits/char using first-occurrence character order
/// (bit-identical to Python `Counter(token).values()` summation).
pub fn shannon_entropy(token: &str) -> f64 {
    if token.is_empty() {
        return 0.0;
    }
    let mut order: Vec<(char, usize)> = Vec::new();
    let mut length = 0usize;
    for ch in token.chars() {
        length += 1;
        if let Some((_, cnt)) = order.iter_mut().find(|(c, _)| *c == ch) {
            *cnt += 1;
        } else {
            order.push((ch, 1));
        }
    }
    let len_f = length as f64;
    let sum: f64 = order
        .into_iter()
        .map(|(_, c)| {
            let p = (c as f64) / len_f;
            p * p.log2()
        })
        .sum();
    -sum
}

/// True iff `text` contains at least one lowercase letter, uppercase letter, and digit.
pub fn has_all_three_char_classes(text: &str) -> bool {
    let (mut lower, mut upper, mut digit) = (false, false, false);
    for ch in text.chars() {
        if !lower && ch.is_lowercase() {
            lower = true;
        } else if !upper && ch.is_uppercase() {
            upper = true;
        } else if !digit && ch.is_numeric() {
            digit = true;
        }
        if lower && upper && digit {
            return true;
        }
    }
    false
}

/// True iff `token` is non-empty and consists exclusively of ASCII hexadecimal digits.
pub fn is_hex_only(token: &str) -> bool {
    !token.is_empty() && token.bytes().all(|b| b.is_ascii_hexdigit())
}

/// True iff any consecutive run of lowercase letters in `token` exceeds `cap`.
pub fn lowercase_run_exceeds(token: &str, cap: usize) -> bool {
    let mut current = 0usize;
    for ch in token.chars() {
        if ch.is_lowercase() {
            current += 1;
            if current > cap {
                return true;
            }
        } else {
            current = 0;
        }
    }
    false
}

/// Fraction of alphabetic characters in `token` that are ASCII vowels.
pub fn vowel_ratio(token: &str) -> f64 {
    let mut letters = 0usize;
    let mut vowels = 0usize;
    for ch in token.chars() {
        if ch.is_alphabetic() {
            letters += 1;
            if is_vowel(ch) {
                vowels += 1;
            }
        }
    }
    if letters == 0 {
        0.0
    } else {
        (vowels as f64) / (letters as f64)
    }
}

fn b64_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Lenient standard base64 decoder matching Python `base64.b64decode(..., validate=False)`.
fn decode_b64_lenient(token: &str) -> Vec<u8> {
    let mut vals: Vec<u8> = Vec::with_capacity(token.len());
    for &b in token.as_bytes() {
        if let Some(v) = b64_val(b) {
            vals.push(v);
        }
    }
    let mut out = Vec::with_capacity((vals.len() * 3) / 4);
    let mut i = 0usize;
    while i + 1 < vals.len() {
        let a = vals[i];
        let b = vals[i + 1];
        out.push((a << 2) | (b >> 4));
        if i + 2 < vals.len() {
            let c = vals[i + 2];
            out.push((b << 4) | (c >> 2));
            if i + 3 < vals.len() {
                let d = vals[i + 3];
                out.push((c << 6) | d);
            }
        }
        i += 4;
    }
    out
}

/// True iff `token` base64-decodes to `>= 85%` printable ASCII bytes (`\t`, `\n`, `\r`, `0x20..=0x7E`).
pub fn decodes_to_printable_text(token: &str) -> bool {
    let raw = decode_b64_lenient(token);
    if raw.is_empty() {
        return false;
    }
    let printable = raw
        .iter()
        .filter(|&&b| matches!(b, 0x09 | 0x0A | 0x0D | 0x20..=0x7E))
        .count();
    (printable as f64) / (raw.len() as f64) >= SECRET_PRINTABLE_DECODE_RATIO
}

/// Conservative 7-gate classifier for an exact 40-char bare secret key.
pub fn looks_like_secret_key(token: &str) -> bool {
    if token.len() != SECRET_KEY_LEN || !token.is_ascii() {
        return false;
    }
    if !has_all_three_char_classes(token) {
        return false;
    }
    if is_hex_only(token) {
        return false;
    }
    if lowercase_run_exceeds(token, SECRET_MAX_LOWER_RUN) {
        return false;
    }
    if vowel_ratio(token) > SECRET_MAX_VOWEL_RATIO {
        return false;
    }
    if shannon_entropy(token) < SECRET_ENTROPY_MIN {
        return false;
    }
    !decodes_to_printable_text(token)
}

fn find_routed_commit_starts(run: &str) -> Vec<usize> {
    let mut starts = Vec::new();
    let bytes = run.as_bytes();
    let mut seg_start = 0usize;
    while seg_start < bytes.len() {
        let seg_end = run[seg_start..]
            .find('/')
            .map(|p| seg_start + p)
            .unwrap_or(bytes.len());
        let seg = &run[seg_start..seg_end];
        if seg_end < bytes.len() && ROUTE_WORDS.contains(&seg) {
            let commit_start = seg_end + 1;
            let commit_end = run[commit_start..]
                .find('/')
                .map(|p| commit_start + p)
                .unwrap_or(bytes.len());
            let commit = &run[commit_start..commit_end];
            if (commit.len() == 40 || commit.len() == 64)
                && commit
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                starts.push(commit_start);
            }
        }
        seg_start = seg_end.saturating_add(1);
    }
    starts
}

fn crosses_routed_commit(window_start: usize, commit_starts: &[usize]) -> bool {
    let idx = commit_starts.partition_point(|&cs| cs <= window_start);
    idx < commit_starts.len()
        && commit_starts[idx] + ROUTED_COMMIT_PIECE_MIN <= window_start + SECRET_KEY_LEN
}

/// Returns `true` if any 40-char window inside base64-alphabet `run` clears all
/// 7 bare-secret gates (excluding printable-base64 blobs, high-slash paths, and
/// code-host routed commit permalinks).
pub fn contains_bare_secret(run: &str) -> bool {
    if !run.is_ascii() || run.len() < SECRET_KEY_LEN {
        return false;
    }
    let is_fragment = run.len() > SECRET_KEY_LEN;
    if is_fragment && (!has_all_three_char_classes(run) || is_hex_only(run)) {
        return false;
    }
    if decodes_to_printable_text(run) {
        return false;
    }
    let commit_starts = if is_fragment {
        find_routed_commit_starts(run)
    } else {
        Vec::new()
    };

    for start in 0..=(run.len() - SECRET_KEY_LEN) {
        let window = &run[start..start + SECRET_KEY_LEN];
        if !looks_like_secret_key(window) {
            continue;
        }
        if is_fragment
            && (window.bytes().filter(|&b| b == b'/').count() > SECRET_MAX_SLASHES
                || crosses_routed_commit(start, &commit_starts))
        {
            continue;
        }
        return true;
    }
    false
}

/// Scans arbitrary `text` for any isolated `[A-Za-z0-9+/]{40,}` run containing a
/// bare 40-char secret key.
pub fn text_contains_bare_secret(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if is_base64_run_byte(bytes[i]) {
            let start = i;
            while i < bytes.len() && is_base64_run_byte(bytes[i]) {
                i += 1;
            }
            if i - start >= SECRET_KEY_LEN && contains_bare_secret(&text[start..i]) {
                return true;
            }
        } else {
            i += 1;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_aws_style_bare_secret_and_rejects_shas_paths_and_text_blobs() {
        // Synthetic 40-char high-entropy AWS-shaped secret (low vowel ratio, no >5 lowercase run)
        let synthetic_secret = "wJalrXUtnFEMI/K7MDENG/bPxRfiCYz9Q2K8H4M7";
        assert_eq!(synthetic_secret.len(), 40);
        assert!(looks_like_secret_key(synthetic_secret));
        assert!(text_contains_bare_secret(&format!(
            "config value: {synthetic_secret} end"
        )));

        // 40-char git SHA (all hex) => rejected
        let git_sha = "0123456789abcdef0123456789abcdef01234567";
        assert!(!looks_like_secret_key(git_sha));
        assert!(!text_contains_bare_secret(git_sha));

        // Mixed-case file path => rejected (long lowercase runs & high slashes)
        let path = "src/main/java/com/Example/ApplicationControllerService.kt";
        assert!(!text_contains_bare_secret(path));

        // Base64 of printable ASCII text => rejected (PKCE / encoded doc exclusion)
        let b64_text = "VGhpcyBpcyBhIHBsYWluIHRleHQgbWVzc2FnZSBmb3IgdGVzdGluZw==";
        assert!(!text_contains_bare_secret(b64_text));

        // Routed GitHub commit permalink => excluded
        let permalink = "https://github.com/MyOrg/RepoName/blob/0123456789abcdef0123456789abcdef01234567/src/app.rs";
        assert!(!text_contains_bare_secret(permalink));
    }
}
