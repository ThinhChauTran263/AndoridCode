//! The Rust port of `packages/session/session-title/src/normalize.ts`.


use std::sync::LazyLock;

use regex::Regex;

static PATTERNS: LazyLock<Result<[Regex; 5], String>> = LazyLock::new(|| {
    let compile = |p| Regex::new(p).map_err(|e| e.to_string());
    Ok([
        compile(
            r"(?:\x1B\]|\u{9D})(?:[^\x07\x1B]|\x1B+[^\x07\x1B\\])*(?:\x1B*\x07|\x1B+\\|\x1B*$)",
        )?,
        compile(r"(?:\x1B\[|\u{9B})[0-?]*[ -/]*[@-~]")?,
        compile(r"\x1B[@-_]")?,
        compile(
            r"[\x00-\x08\x0B\x0C\x0E-\x1F\x7F-\u{9F}\u{200B}\u{200E}\u{200F}\u{202A}-\u{202E}\u{2060}-\u{2064}\u{2066}-\u{206F}\u{FEFF}]",
        )?,
        compile(
            r"[\t\n\x0B\x0C\r \u{A0}\u{1680}\u{2000}-\u{200A}\u{2028}\u{2029}\u{202F}\u{205F}\u{3000}\u{FEFF}]+",
        )?,
    ])
});

fn assert_positive_integer(name: &str, value: f64) -> Result<usize, String> {
    if !value.is_finite() || value.fract() != 0.0 || value <= 0.0 {
        return Err(format!("{name} must be a positive integer"));
    }
    Ok(if value >= (usize::MAX as f64) {
        usize::MAX
    } else {
        value as usize
    })
}

fn clean_title_text(input: &str) -> Result<String, String> {
    let [osc, csi, esc, ctrl, ws] = PATTERNS.as_ref().map_err(Clone::clone)?;
    let s = osc.replace_all(input, "");
    let s = csi.replace_all(&s, "");
    let s = esc.replace_all(&s, "");
    let s = ctrl.replace_all(&s, "");
    Ok(ws.replace_all(&s, " ").trim_matches(' ').to_string())
}

/// Port of `truncateTitleUtf8` (`packages/session/session-title/src/normalize.ts:39`).
pub fn truncate_title_utf8(mut input: String, max_bytes: f64) -> Result<String, String> {
    let limit = assert_positive_integer("maxBytes", max_bytes)?;
    input.truncate(input.floor_char_boundary(limit));
    Ok(input)
}

/// Port of `normalizeSessionTitle` (`packages/session/session-title/src/normalize.ts:59`).
pub fn normalize_session_title(input: String, max_bytes: f64) -> Result<String, String> {
    Ok(truncate_title_utf8(clean_title_text(&input)?, max_bytes)?
        .trim_end_matches(' ')
        .to_string())
}

/// Port of `fallbackSessionTitle` (`packages/session/session-title/src/normalize.ts:70`).
pub fn fallback_session_title(
    input: String,
    max_words: f64,
    max_bytes: f64,
) -> Result<String, String> {
    let word_cap = assert_positive_integer("maxWords", max_words)?;
    let joined = clean_title_text(&input)?
        .split_whitespace()
        .take(word_cap)
        .collect::<Vec<_>>()
        .join(" ");
    Ok(truncate_title_utf8(joined, max_bytes)?
        .trim_end_matches(' ')
        .to_string())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_escapes_controls_and_whitespace() {
        assert_eq!(
            normalize_session_title("\x1B]0;stolen\x07  Hello\t brave\nnew world  ".into(), 80.0),
            Ok("Hello brave new world".into())
        );
        assert_eq!(
            normalize_session_title("\x1B[31mred\x1B[0m \u{9D}unterminated".into(), 80.0),
            Ok("red".into())
        );
        assert_eq!(
            normalize_session_title(
                "\x1B]1;a\x1B\x1B\\ok\x1BX\u{202E}\u{FEFF}a\x0Bb".into(),
                80.0
            ),
            Ok("okab".into())
        );
    }

    #[test]
    fn truncates_utf8_and_caps_words() {
        assert_eq!(
            truncate_title_utf8("你好世界".into(), 7.0),
            Ok("你好".into())
        );
        assert_eq!(truncate_title_utf8("😀😀".into(), 5.0), Ok("😀".into()));
        assert_eq!(normalize_session_title("K K k".into(), 3.0), Ok("K".into()));
        assert_eq!(
            fallback_session_title("one two three four".into(), 3.0, 80.0),
            Ok("one two three".into())
        );
        assert_eq!(truncate_title_utf8("ok".into(), 1e21), Ok("ok".into()));
    }

    #[test]
    fn rejects_invalid_limits() {
        for bad in [
            0.0,
            -0.0,
            -1.0,
            0.5,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ] {
            assert_eq!(
                truncate_title_utf8("x".into(), bad),
                Err("maxBytes must be a positive integer".into())
            );
            assert_eq!(
                fallback_session_title("x".into(), bad, 10.0),
                Err("maxWords must be a positive integer".into())
            );
        }
        assert_eq!(
            fallback_session_title("x".into(), 2.0, 0.5),
            Err("maxBytes must be a positive integer".into())
        );
    }
}
