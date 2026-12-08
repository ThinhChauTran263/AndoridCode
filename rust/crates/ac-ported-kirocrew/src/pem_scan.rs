//! Pure-Rust port of KiroCrew linear-time PEM private-key END-marker scanner
//! (`security/pem_scan.py`).
//!
//! Prevents quadratic regex backtracking on inputs that repeat
//! `-----BEGIN PRIVATE KEY-----` headers without any subsequent
//! `-----END PRIVATE KEY-----` marker by finding the last valid END marker in
//! one linear backward pass.

#![forbid(unsafe_code)]

pub const HEADER_PREFIX: &str = "-----BEGIN ";
pub const END_PREFIX: &str = "-----END ";
const PRIVATE_KEY_SUFFIX: &str = "PRIVATE KEY-----";

fn match_pem_marker_at(text: &str, byte_at: usize, prefix: &str) -> Option<usize> {
    let rest = text.get(byte_at..)?.strip_prefix(prefix)?;
    let suffix_pos = rest.find(PRIVATE_KEY_SUFFIX)?;
    let middle = &rest[..suffix_pos];
    if middle.bytes().all(|b| b.is_ascii_uppercase() || b == b' ') {
        Some(byte_at + prefix.len() + suffix_pos + PRIVATE_KEY_SUFFIX.len())
    } else {
        None
    }
}

/// Byte offset of the last `-----END [A-Z ]*PRIVATE KEY-----` marker in `text`,
/// or `None` when none exists. Linear in `text.len()`.
pub fn last_end_start_byte(text: &str) -> Option<usize> {
    let mut end = text.len();
    while let Some(at) = text[..end].rfind(END_PREFIX) {
        if match_pem_marker_at(text, at, END_PREFIX).is_some() {
            return Some(at);
        }
        // Step back to allow overlapping prefix candidates cleanly.
        end = at + END_PREFIX.len() - 1;
        if end == 0 {
            break;
        }
    }
    None
}

/// Returns `true` when `text` starts with a PEM private-key header at `byte_at`
/// and no valid PEM END marker starts at or after that header's end.
pub fn has_no_end_after_byte(text: &str, byte_at: usize, last_end: Option<usize>) -> bool {
    let Some(header_end) = match_pem_marker_at(text, byte_at, HEADER_PREFIX) else {
        return false;
    };
    match last_end {
        Some(end_pos) => end_pos < header_end,
        None => true,
    }
}

/// Character-index equivalent of Python `last_end_start(text)` (`-1` when absent).
pub fn last_end_start(text: &str) -> isize {
    match last_end_start_byte(text) {
        Some(byte_idx) => text[..byte_idx].chars().count() as isize,
        None => -1,
    }
}

/// Character-index equivalent of Python `has_no_end_after(text, at, last_end)`.
pub fn has_no_end_after(text: &str, char_at: usize, last_end_char: isize) -> bool {
    let Some((byte_at, _)) = text.char_indices().nth(char_at) else {
        return false;
    };
    let Some(header_end_byte) = match_pem_marker_at(text, byte_at, HEADER_PREFIX) else {
        return false;
    };
    let header_end_char = text[..header_end_byte].chars().count() as isize;
    last_end_char < header_end_char
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_last_pem_end_and_detects_unclosed_headers() {
        let closed = "-----BEGIN RSA PRIVATE KEY-----\nabc\n-----END RSA PRIVATE KEY-----";
        let last = last_end_start(closed);
        assert!(last > 0);
        assert!(!has_no_end_after(closed, 0, last));

        let unclosed = "-----BEGIN PRIVATE KEY-----\nbody without end";
        assert_eq!(last_end_start(unclosed), -1);
        assert!(has_no_end_after(unclosed, 0, -1));

        // Header appearing AFTER the last END marker is unclosed
        let mixed = "-----BEGIN PRIVATE KEY-----\nx\n-----END PRIVATE KEY-----\n-----BEGIN EC PRIVATE KEY-----";
        let last_b = last_end_start_byte(mixed);
        assert!(!has_no_end_after_byte(mixed, 0, last_b));
        let second_header = mixed.rfind(HEADER_PREFIX).unwrap_or(0);
        assert!(has_no_end_after_byte(mixed, second_header, last_b));

        // Non-private-key END marker does not satisfy PRIVATE KEY END
        let fake = "-----BEGIN PRIVATE KEY-----\n-----END CERTIFICATE-----";
        assert_eq!(last_end_start(fake), -1);
        assert!(has_no_end_after(fake, 0, -1));
    }

    #[test]
    fn unicode_prefix_char_offsets_are_exact() {
        let s = "xin chào -----BEGIN PRIVATE KEY-----\n-----END PRIVATE KEY-----";
        let char_pos = s.find(HEADER_PREFIX).map(|b| s[..b].chars().count()).unwrap_or(0);
        let last = last_end_start(s);
        assert!(last > char_pos as isize);
        assert!(!has_no_end_after(s, char_pos, last));
    }
}
