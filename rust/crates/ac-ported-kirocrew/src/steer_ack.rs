//! The Rust port of `steer_ack.py`.


use std::collections::HashMap;

use serde_json::{Value, json};

fn is_py_space(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\x1c'..='\x1f')
}

fn match_ign_literal(s: &str, target: &str) -> Option<usize> {
    let mut chars = s.chars();
    for want in target.bytes() {
        let ch = chars.next()?;
        let ok = match want {
            b's' => matches!(ch, 's' | 'S' | '\u{017f}'),
            b'i' => matches!(ch, 'i' | 'I' | '\u{0130}' | '\u{0131}'),
            b => ch.is_ascii() && (ch as u8).eq_ignore_ascii_case(&b),
        };
        if !ok {
            return None;
        }
    }
    Some(s.len() - chars.as_str().len())
}

fn find_prefix(text: &str, pos: usize) -> Option<usize> {
    let mut search = pos;
    while let Some(rel) = text[search..].find('[') {
        let start = search + rel;
        if match_ign_literal(&text[start..], "[steering").is_some() {
            return Some(start);
        }
        search = start + 1;
    }
    None
}

fn balanced_closers(text: &str) -> HashMap<usize, usize> {
    let mut closers = HashMap::new();
    let mut openers = Vec::new();
    for (idx, b) in text.bytes().enumerate() {
        if b == b'[' {
            openers.push(idx);
        } else if b == b']'
            && let Some(open) = openers.pop()
        {
            closers.insert(open, idx);
        }
    }
    closers
}

fn summary_of(text: &str, start: usize, close: usize) -> Option<&str> {
    let slice = text.get(start..close)?;
    let after_prefix = match_ign_literal(slice, "[steering")?;
    let rest = &slice[after_prefix..];
    let after_ws = rest.trim_start_matches(is_py_space);
    if after_ws.len() == rest.len() {
        return None;
    }
    let after_steer = match_ign_literal(after_ws, "steer-")?;
    let id_rest = &after_ws[after_steer..];
    let after_id =
        id_rest.trim_start_matches(|c: char| matches!(c, '0'..='9' | 'a'..='f' | 'A'..='F' | '-'));
    if after_id.len() == id_rest.len() {
        return None;
    }
    if after_id.is_empty() {
        return Some("");
    }
    after_id.trim_start_matches(is_py_space).strip_prefix(':')
}

fn find_acks_bytes(text: &str, unbalanced: bool) -> Vec<(usize, usize, &str)> {
    let mut acks = Vec::new();
    let mut closers: Option<HashMap<usize, usize>> = None;
    let mut next_close: Option<usize> = None;
    let mut pos = 0;
    while let Some(start) = find_prefix(text, pos) {
        let map = closers.get_or_insert_with(|| balanced_closers(text));
        let mut close = map.get(&start).copied();
        if close.is_none() && unbalanced {
            if next_close.is_none_or(|nc| nc < start) {
                let Some(rel) = text[start..].find(']') else {
                    break;
                };
                next_close = Some(start + rel);
            }
            close = next_close;
        }
        let summary = close.and_then(|c| summary_of(text, start, c));
        let Some(summary) = summary else {
            pos = start + 1;
            continue;
        };
        let Some(close_idx) = close else {
            pos = start + 1;
            continue;
        };
        acks.push((start, close_idx + 1, summary));
        pos = close_idx + 1;
    }
    acks
}

/// Port of `balanced_close` (`steer_ack.py:44`).
pub fn balanced_close(text: String, start: i64) -> Result<i64, String> {
    let start_idx = usize::try_from(start.max(0)).unwrap_or(usize::MAX);
    if start_idx >= text.len() {
        return Ok(-1);
    }
    let mut depth: i64 = 0;
    for (idx, ch) in text.chars().enumerate().skip(start_idx) {
        match ch {
            '[' => depth += 1,
            ']' => depth -= 1,
            _ => continue,
        }
        if depth == 0 {
            return Ok(idx as i64);
        }
    }
    Ok(-1)
}

/// Port of `find_steering_acks` (`steer_ack.py:66`).
pub fn find_steering_acks(text: String, unbalanced: bool) -> Result<Vec<Value>, String> {
    let acks = find_acks_bytes(&text, unbalanced);
    let mut byte_cursor = 0usize;
    let mut char_cursor = 0usize;
    let mut to_char_idx = |target_byte: usize| -> i64 {
        char_cursor += text[byte_cursor..target_byte].chars().count();
        byte_cursor = target_byte;
        char_cursor as i64
    };
    Ok(acks
        .into_iter()
        .map(|(start_b, end_b, summary)| {
            let start_c = to_char_idx(start_b);
            let end_c = to_char_idx(end_b);
            json!({ "$tuple": [start_c, end_c, summary] })
        })
        .collect())
}

/// Port of `strip_steering_acks` (`steer_ack.py:122`).
pub fn strip_steering_acks(text: String) -> Result<String, String> {
    let acks = find_acks_bytes(&text, true);
    if acks.is_empty() {
        return Ok(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    for (start, end, _) in acks {
        out.push_str(&text[pos..start]);
        pos = end;
    }
    out.push_str(&text[pos..]);
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::{balanced_close, find_steering_acks, strip_steering_acks};
    use serde_json::json;

    #[test]
    fn balanced_close_handles_nesting_unicode_and_bounds() {
        assert_eq!(balanced_close("😀[a[b]c]d".into(), 1), Ok(7));
        assert_eq!(balanced_close("[a]".into(), -5), Ok(2));
        assert_eq!(balanced_close("][a]".into(), 0), Ok(1));
        assert_eq!(balanced_close("abc".into(), i64::MAX), Ok(-1));
        assert_eq!(balanced_close("abc".into(), i64::MIN), Ok(-1));
    }

    #[test]
    fn finds_and_strips_balanced_unbalanced_and_unicode_acks() {
        let s = "😀[STEERING steer-a1: see [PR #7](url)] tail".to_string();
        assert_eq!(
            find_steering_acks(s.clone(), true),
            Ok(vec![json!({ "$tuple": [1, 38, " see [PR #7](url)"] })])
        );
        assert_eq!(strip_steering_acks(s), Ok("😀 tail".into()));

        let unbal = "[STEERING steer-1: [link] [STEERING steer-2: ok]".to_string();
        assert_eq!(
            find_steering_acks(unbal.clone(), true),
            Ok(vec![
                json!({ "$tuple": [0, 25, " [link"] }),
                json!({ "$tuple": [26, 48, " ok"] }),
            ])
        );
        assert_eq!(
            find_steering_acks(unbal, false),
            Ok(vec![json!({ "$tuple": [26, 48, " ok"] })])
        );

        assert_eq!(
            find_steering_acks("[ſTEERİNG ſteer-aF-0\x1f:\nhi]".into(), true),
            Ok(vec![json!({ "$tuple": [0, 26, "\nhi"] })])
        );
        assert_eq!(
            find_steering_acks("[STEERING steer-1]".into(), true),
            Ok(vec![json!({ "$tuple": [0, 18, ""] })])
        );
    }
}
