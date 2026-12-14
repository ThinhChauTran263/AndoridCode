//! Pure-Rust port of DeepSeek Harness `read-aloud`
//! (`packages/experimental/read-aloud/src/{speech-text,segments}.ts`).

#![forbid(unsafe_code)]

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_json::{Value, json};

use crate::{js, utf16};

const INLINE_MATH_LIMIT: usize = 20;
const UNIT_CAP: usize = 100;

static RES: LazyLock<Result<[Regex; 13], String>> = LazyLock::new(|| {
    let r = |p| Regex::new(p).map_err(|e| e.to_string());
    Ok([
        r(r"[\p{L}\p{N}]")?,
        r(r"\p{N}")?,
        r(
            r"(?mi)^ {0,3}(?:`{3,}[^`\n]*(?:\n[\s\S]*?(?:^ {0,3}`{3,}[ \t]*$|\z)|$)|~{3,}[^\n]*(?:\n[\s\S]*?(?:^ {0,3}~{3,}[ \t]*$|\z)|$)|<(?:pre|script|style|textarea)(?:[ \t>][\s\S]*?</(?:pre|script|style|textarea)>|[\s\S]*\z)|<!--[\s\S]*?-->|<\?[\s\S]*?\?>|<!\[CDATA\[[\s\S]*?\]\]>|<(?:address|article|aside|base|basefont|blockquote|body|caption|center|col|colgroup|dd|details|dialog|dir|div|dl|dt|fieldset|figcaption|figure|footer|form|frame|frameset|h[1-6]|head|header|hr|html|iframe|legend|li|link|main|menu|menuitem|nav|noframes|ol|optgroup|option|p|param|search|section|summary|table|tbody|td|tfoot|th|thead|title|tr|track|ul)(?:[ \t>/][^\n]*)?(?:\n[^\n]+)*)|(?m)(?:\A|\n[ \t]*\n)(?:(?:    |\t)[^\n]*(?:\n|$))+",
        )?,
        r(
            r#"(?:<!--[\s\S]*?-->|<\?[\s\S]*?\?>|<!\[CDATA\[[\s\S]*?\]\]>|<!\[?[A-Za-z][^>]*>|<[A-Za-z][A-Za-z0-9-]*(?:[ \t\n\r]+[A-Za-z_:][A-Za-z0-9_.:-]*(?:[ \t\n\r]*=[ \t\n\r]*(?:[^ \t\n\r"'=<>`]+|'[^']*'|"[^"]*"))?)*[ \t\n\r]*/?>|</[A-Za-z][A-Za-z0-9-]*[ \t\n\r]*>)"#,
        )?,
        r(
            r"(?m)^[^\n]*\|[^\n]*\n {0,3}\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-+:?[ \t]*)*\|?[ \t]*(?:\n[^\n\r]+)*|^ {0,3}(?:(?:-[ \t]*){3,}|(?:\*[ \t]*){3,}|(?:_[ \t]*){3,}|=+|-+)[ \t]*$",
        )?,
        r(r"(?m)^ {0,3}\[([^\[\]]+)\]:[ \t]*([^\n]*)(?:\n(?:  |\t)[^\n]*)*")?,
        r(r"(?m)^ {0,3}(?:[-+*]|\d{1,9}[.)])[ \t]+(?:\[[ xX]\][ \t]+)?")?,
        r(r"(?m)^ {0,3}#{1,6}(?:[ \t]+(.*?)(?:[ \t]+#+)?[ \t]*|[ \t]*)$")?,
        r(r"(?m)^ {0,3}> ?")?,
        r(r"<([A-Za-z][A-Za-z0-9+.-]{1,31}:[^\s<>]*)>")?,
        r(r"&(?:#[xX]([0-9a-fA-F]+)|#([0-9]+)|(amp|AMP|lt|LT|gt|GT|quot|QUOT|apos|nbsp));")?,
        r(r"!\[[^\]]*\](?:\([^)]*\)|\[[^\]]*\])")?,
        r(r"\[([^\]]+)\]\([^)]*\)")?,
    ])
});
static INLINE_RES: LazyLock<Result<[Regex; 3], String>> = LazyLock::new(|| {
    let r = |p| Regex::new(p).map_err(|e| e.to_string());
    Ok([
        r(r"\[([^\]]+)\]\[([^\]]*)\]")?,
        r(r"\*\*([^\n*]+?)\*\*|~~([^\n~]+?)~~|__([^\n_]+?)__")?,
        r(r"(^|[^*])\*([^\s*\n/](?:[^\n*]*[^\s*\n])?)\*($|[^*])")?,
    ])
});

fn is_js_ws(c: char) -> bool {
    matches!(c, '\t'..='\r' | ' ' | '\u{00A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}' | '\u{FEFF}')
}

fn is_strong(c: char) -> bool {
    matches!(c, '。' | '！' | '？' | '；' | '.' | '!' | '?' | ';' | '\n')
}

fn pauses(c: char, next: Option<char>) -> bool {
    (is_strong(c) || matches!(c, '，' | ','))
        && (c == '\n' || (c as u32) > 0x7F || !next.is_some_and(|n| n.is_ascii_alphanumeric()))
}

fn estimate_ms(text: &str, readable: &Regex, number: &Regex) -> u64 {
    let chars: Vec<char> = text.chars().collect();
    let mut buf = [0u8; 4];
    chars
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let s = c.encode_utf8(&mut buf);
            if readable.is_match(s) {
                let ideo = matches!(c, '\u{2E80}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7AF}' | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{3FFFF}');
                if ideo || number.is_match(s) { 200 } else { 70 }
            } else if matches!(c, '、' | '：') {
                150
            } else if !pauses(c, chars.get(i + 1).copied()) {
                0
            } else if is_strong(c) {
                300
            } else {
                150
            }
        })
        .sum()
}

/// Port of `speechEstimateMs` (`segments.ts:58`).
pub fn speech_estimate_ms(text: String) -> Result<f64, String> {
    let res = RES.as_ref().map_err(Clone::clone)?;
    Ok(estimate_ms(&text, &res[0], &res[1]) as f64)
}

fn field_f64(rule: &Value, key: &str) -> f64 {
    let Some(v) = rule.as_object().and_then(|m| m.get(key)) else {
        return f64::NAN;
    };
    js::as_number(v).unwrap_or_else(|| match v {
        Value::Null => 0.0,
        Value::Bool(b) => f64::from(*b),
        Value::String(s) => match s.trim_matches(is_js_ws) {
            "" => 0.0,
            t => t.parse().unwrap_or(f64::NAN),
        },
        _ => f64::NAN,
    })
}

/// Port of `segmentSpeech` (`segments.ts:111`).
pub fn segment_speech(text: String, rule: Value) -> Result<Vec<Value>, String> {
    if rule.is_null() || js::is_undefined(&rule) {
        return Err(format!(
            "TypeError: Cannot read properties of {} (reading 'maxCharacters')",
            if rule.is_null() { "null" } else { "undefined" }
        ));
    }
    let max_chars = field_f64(&rule, "maxCharacters");
    if !max_chars.is_finite() || max_chars < 1.0 {
        return Err("RangeError: maxCharacters must be at least 1".into());
    }
    let (target_ms, cap) = (
        field_f64(&rule, "targetMs"),
        UNIT_CAP.min(max_chars.floor() as usize),
    );
    let (res, u16s) = (RES.as_ref().map_err(Clone::clone)?, utf16::units(&text));
    let mut units: Vec<(usize, u64, u8, bool)> = Vec::new();
    let mut push_clause = |mut s: usize, cl_e: usize| loop {
        let e = if cl_e - s > cap {
            let mut cut = s + cap;
            if let Some(sp) = u16s[..cut].iter().rposition(|&u| u == 0x20)
                && sp > s
            {
                cut = sp + 1;
            } else if cut - 1 > s && (u16s[cut] & 0xFC00) == 0xDC00 {
                cut -= 1;
            }
            cut
        } else {
            cl_e
        };
        let sub = utf16::slice_units(&u16s, s, e);
        let slice = String::from_utf16_lossy(sub);
        let tail = match sub
            .last()
            .copied()
            .and_then(|u| char::from_u32(u32::from(u)))
        {
            Some(c) if is_strong(c) => 0,
            Some('，' | ',' | ' ') => 1,
            _ => 2,
        };
        units.push((
            e,
            estimate_ms(&slice, &res[0], &res[1]),
            tail,
            res[0].is_match(&slice),
        ));
        if e == cl_e {
            break;
        }
        s = e;
    };
    let chars: Vec<char> = text.chars().collect();
    let (mut cs, mut off) = (0usize, 0usize);
    for (i, &c) in chars.iter().enumerate() {
        off += c.len_utf16();
        if pauses(c, chars.get(i + 1).copied()) {
            push_clause(cs, off);
            cs = off;
        }
    }
    if cs < u16s.len() {
        push_clause(cs, u16s.len());
    }
    let total: u64 = units.iter().map(|u| u.1).sum();
    let (mut after, mut later) = (vec![false; units.len()], false);
    for i in (0..units.len()).rev() {
        after[i] = later;
        later |= units[i].3;
    }
    let (mut out, mut start, mut end, mut ms, mut spent, mut readable) =
        (Vec::new(), 0, 0, 0, 0, false);
    for (i, &(pe, pms, tail, pread)) in units.iter().enumerate() {
        spent += pms;
        if !readable && !pread {
            start = pe;
            continue;
        }
        readable = true;
        ms += pms;
        if pread {
            end = pe;
        }
        let Some(&(ne, _, _, _)) = units.get(i + 1) else {
            continue;
        };
        if !after[i] {
            continue;
        }
        let full = ((ne - start) as f64) > max_chars;
        let mult = if tail == 1 { 1.5 } else { 2.0 };
        let due = (ms as f64) >= target_ms
            && ((total - spent) as f64) > target_ms / 2.0
            && (tail == 0 || (ms as f64) >= target_ms * mult);
        if full || due {
            out.push(json!({"start": start, "end": pe}));
            start = pe;
            ms = 0;
            readable = false;
        }
    }
    if readable {
        out.push(json!({"start": start, "end": end}));
    }
    Ok(out)
}

fn find_code_span(s: &str, start: usize) -> Option<(usize, usize)> {
    let b = s.as_bytes();
    let n = b[start..].iter().take_while(|&&c| c == b'`').count();
    let mut j = start + n;
    while j < b.len() {
        if b[j] == b'`' {
            let m = b[j..].iter().take_while(|&&c| c == b'`').count();
            if m == n {
                return Some((n, j));
            }
            j += m;
        } else {
            j += 1;
        }
    }
    None
}

fn replace_formulas(s: &str, out: &mut String) {
    let (bytes, mut i) = (s.as_bytes(), 0usize);
    while i < bytes.len() {
        if bytes[i] == b'$' && (i == 0 || bytes[i - 1] != b'\\') {
            if bytes.get(i + 1) == Some(&b'$')
                && i + 3 <= bytes.len()
                && let Some(rel) = s[i + 3..].find("$$")
            {
                i = i + 3 + rel + 2;
                continue;
            }
            if let Some(first) = s.get(i + 1..).and_then(|t| t.chars().next())
                && !is_js_ws(first)
                && !matches!(first, '$' | '\n')
            {
                let mut j = i + 1 + first.len_utf8();
                while j < bytes.len() && !matches!(bytes[j], b'\n' | b'$') {
                    j += 1;
                }
                if bytes.get(j) == Some(&b'$')
                    && s[i + 1..j]
                        .chars()
                        .next_back()
                        .is_some_and(|c| !is_js_ws(c))
                    && !bytes.get(j + 1).is_some_and(u8::is_ascii_digit)
                {
                    let inner = &s[i + 1..j];
                    if inner.encode_utf16().count() <= INLINE_MATH_LIMIT {
                        for ch in inner.chars() {
                            if ch.is_ascii_punctuation() {
                                out.push('\\');
                            }
                            out.push(ch);
                        }
                    }
                    i = j + 1;
                    continue;
                }
            }
        }
        let Some(ch) = s[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
}

fn strip_formulas_outside_literals(md: &str, res: &[Regex; 13]) -> String {
    let (mut out, mut at) = (String::with_capacity(md.len()), 0usize);
    let emit_gap = |gap: &str, dst: &mut String| {
        let (b, mut pos, mut i) = (gap.as_bytes(), 0usize, 0usize);
        while i < b.len() {
            if b[i] == b'\\' && i + 1 < b.len() && b[i + 1].is_ascii_punctuation() {
                i += 2;
            } else if b[i] == b'`' {
                if let Some((n, c)) = find_code_span(gap, i) {
                    replace_formulas(&gap[pos..i], dst);
                    dst.push_str(&gap[i..c + n]);
                    i = c + n;
                    pos = i;
                } else {
                    i += b[i..].iter().take_while(|&&x| x == b'`').count();
                }
            } else if b[i] == b'<'
                && !res[9].is_match(&gap[i..])
                && let Some(m) = res[3].find(&gap[i..])
                && m.start() == 0
            {
                replace_formulas(&gap[pos..i], dst);
                dst.push_str(&gap[i..i + m.end()]);
                i += m.end();
                pos = i;
            } else {
                i += 1;
            }
        }
        replace_formulas(&gap[pos..], dst);
    };
    for m in res[2].find_iter(md) {
        if m.start() > at {
            emit_gap(&md[at..m.start()], &mut out);
        }
        out.push_str(&md[m.start()..m.end()]);
        at = m.end();
    }
    emit_gap(&md[at..], &mut out);
    out
}

fn decode_entity(c: &Captures<'_>) -> String {
    let num = c
        .get(1)
        .and_then(|h| u32::from_str_radix(h.as_str(), 16).ok())
        .or_else(|| c.get(2).and_then(|d| d.as_str().parse().ok()));
    if let Some(n) = num {
        return char::from_u32(if n == 0 { 0xFFFD } else { n })
            .unwrap_or('\u{FFFD}')
            .to_string();
    }
    match c.get(3).map_or("", |m| m.as_str()) {
        "amp" | "AMP" => "&",
        "lt" | "LT" => "<",
        "gt" | "GT" => ">",
        "quot" | "QUOT" => "\"",
        "apos" => "'",
        _ => "\u{00A0}",
    }
    .into()
}

fn reduce_inline(
    block: &str,
    res: &[Regex; 13],
    in_re: &[Regex; 3],
    defs: &HashSet<String>,
    fns: &HashSet<String>,
) -> String {
    let mut tok = "\u{E000}R".to_string();
    while block.contains(&tok) {
        tok.push('R');
    }
    let (b, mut masked, mut slots, mut i) = (
        block.as_bytes(),
        String::with_capacity(block.len()),
        Vec::new(),
        0,
    );
    let mut push_slot = |v: String, m: &mut String| {
        m.push_str(&format!("{tok}{}\u{E001}", slots.len()));
        slots.push(v);
    };
    while i < b.len() {
        if b[i] == b'`'
            && let Some((n, close)) = find_code_span(block, i)
        {
            let mut code = block[i + n..close].replace('\n', " ");
            if code.len() >= 2
                && code.starts_with(' ')
                && code.ends_with(' ')
                && code.bytes().any(|c| c != b' ')
            {
                code = code[1..code.len() - 1].to_string();
            }
            push_slot(code, &mut masked);
            i = close + n;
        } else if b[i] == b'\\'
            && i + 1 < b.len()
            && (b[i + 1].is_ascii_punctuation() || b[i + 1] == b'\n')
        {
            push_slot(
                if b[i + 1] == b'\n' {
                    "\n".into()
                } else {
                    (b[i + 1] as char).to_string()
                },
                &mut masked,
            );
            i += 2;
        } else if b[i] == b' ' {
            let sp = b[i..].iter().take_while(|&&c| c == b' ').count();
            if sp >= 2 && b.get(i + sp) == Some(&b'\n') {
                push_slot("\n".into(), &mut masked);
                i += sp + 1;
            } else {
                masked.push(' ');
                i += 1;
            }
        } else if let Some(ch) = block[i..].chars().next() {
            masked.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    let s = res[9].replace_all(&masked, "$1");
    let s = res[3].replace_all(&s, "");
    let s = res[11].replace_all(&s, "");
    let s = res[12].replace_all(&s, "$1");
    let s = in_re[0].replace_all(&s, |c: &Captures<'_>| {
        let (t, r) = (
            c.get(1).map_or("", |m| m.as_str()),
            c.get(2).map_or("", |m| m.as_str()),
        );
        let key = if r.is_empty() { t } else { r }.trim().to_ascii_lowercase();
        if defs.contains(&key) { t } else { &c[0] }.to_string()
    });
    let mut s = res[10].replace_all(&s, decode_entity).into_owned();
    for label in fns {
        s = s.replace(&format!("[{label}]"), "");
    }
    for _ in 0..3 {
        let next = in_re[1].replace_all(&s, "$1$2$3");
        let next = in_re[2].replace_all(&next, "$1$2$3").into_owned();
        if next == s {
            break;
        }
        s = next;
    }
    let mut out = s
        .split('\n')
        .map(|l| l.trim_matches(is_js_ws))
        .collect::<Vec<_>>()
        .join(" ")
        .replace("**", "")
        .replace("__", "")
        .replace("~~", "");
    for (idx, val) in slots.iter().enumerate() {
        out = out.replace(&format!("{tok}{idx}\u{E001}"), val);
    }
    out
}

/// Port of `speechText` (`speech-text.ts:25`).
pub fn speech_text(markdown: String) -> Result<String, String> {
    let (res, in_re) = (
        RES.as_ref().map_err(Clone::clone)?,
        INLINE_RES.as_ref().map_err(Clone::clone)?,
    );
    let doc = strip_formulas_outside_literals(&markdown, res)
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let doc = res[2].replace_all(&doc, "\n\n");
    let doc = res[4].replace_all(&doc, "\n\n");
    let (mut defs, mut fns) = (HashSet::new(), HashSet::new());
    let doc = res[5].replace_all(&doc, |c: &Captures<'_>| {
        let (lb, rest) = (
            c.get(1).map_or("", |m| m.as_str()),
            c.get(2).map_or("", |m| m.as_str()),
        );
        if lb.starts_with('^') && !lb[1..].chars().any(char::is_whitespace) {
            fns.insert(lb.trim().to_ascii_lowercase());
            "\n\n".into()
        } else if !rest.trim_matches([' ', '\t']).is_empty() {
            defs.insert(lb.trim().to_ascii_lowercase());
            "\n\n".into()
        } else {
            c[0].to_string()
        }
    });
    let doc = res[8].replace_all(&doc, "");
    let doc = res[7].replace_all(&doc, "\n\n$1\n\n");
    let doc = res[6].replace_all(&doc, "\n\n");
    let lines: Vec<String> = doc
        .split("\n\n")
        .map(|b| b.trim_matches([' ', '\t', '\n']))
        .filter(|b| !b.is_empty())
        .flat_map(|b| {
            reduce_inline(b, res, in_re, &defs, &fns)
                .split('\n')
                .map(|l| l.trim_end_matches([' ', '\t']).to_string())
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
        })
        .collect();
    Ok(lines.join("\n").trim_matches(is_js_ws).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduces_markdown_gfm_and_formulas_to_speech() {
        assert_eq!(
            speech_text("# 标题\n\n第一段。\n\n> 引用\n\n- 甲\n- 乙\n".into()),
            Ok("标题\n第一段。\n引用\n甲\n乙".into())
        );
        assert_eq!(
            speech_text("质能方程 $E = mc^2$ 很短。".into()),
            Ok("质能方程 E = mc^2 很短。".into())
        );
        assert_eq!(
            speech_text("Plan A costs $20 and $35.".into()),
            Ok("Plan A costs $20 and $35.".into())
        );
        assert_eq!(
            speech_text("./x/**/*.json".into()),
            Ok("./x//*.json".into())
        );
    }

    #[test]
    fn estimates_and_segments_cjk_latin_and_surrogates() {
        assert_eq!(speech_estimate_ms("你好。".into()), Ok(700.0));
        assert_eq!(speech_estimate_ms("3.14".into()), Ok(600.0));
        assert_eq!(
            segment_speech(
                "甲乙。".repeat(6),
                json!({"targetMs": 1000, "maxCharacters": 100})
            )
            .map(|v| v.len()),
            Ok(3)
        );
        assert_eq!(
            segment_speech("𠀀".into(), json!({"targetMs": 1000, "maxCharacters": 1})),
            Ok(vec![])
        );
    }
}
