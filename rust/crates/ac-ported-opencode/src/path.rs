//! The Rust port of `packages/util/src/path.ts`.


use serde_json::{Value, json};

const ELLIPSIS: u16 = 0x2026;
const MAX_LINE_NUMBER: u32 = 1_000_000;

fn js_slice_index(x: f64, len: usize) -> usize {
    let n = if x.is_nan() || x == 0.0 {
        0.0
    } else {
        x.trunc()
    };
    if n == f64::NEG_INFINITY {
        0
    } else if n < 0.0 {
        (len as f64 + n).max(0.0) as usize
    } else {
        n.min(len as f64) as usize
    }
}

fn js_slice(units: &[u16], start: f64, end: Option<f64>) -> &[u16] {
    let from = js_slice_index(start, units.len());
    let to = end.map_or(units.len(), |e| js_slice_index(e, units.len()));
    if from >= to { &[] } else { &units[from..to] }
}

fn get_filename_str(path: Option<&str>) -> String {
    let Some(p) = path.filter(|s| !s.is_empty()) else {
        return String::new();
    };
    let trimmed = p.trim_end_matches(['/', '\\']);
    match trimmed.rfind(['/', '\\']) {
        Some(idx) => trimmed[idx + 1..].to_string(),
        None => trimmed.to_string(),
    }
}

/// Port of `getFilename` (`packages/util/src/path.ts:1`).
pub fn get_filename(path: Option<String>) -> Result<Value, String> {
    Ok(Value::String(get_filename_str(path.as_deref())))
}

/// Port of `getDirectory` (`packages/util/src/path.ts:8`).
pub fn get_directory(path: Option<String>) -> Result<Value, String> {
    let Some(p) = path.as_deref().filter(|s| !s.is_empty()) else {
        return Ok(Value::String(String::new()));
    };
    let trimmed = p.trim_end_matches(['/', '\\']);
    let out = match trimmed.rfind(['/', '\\']) {
        Some(idx) => format!("{}/", trimmed[..idx].replace('\\', "/")),
        None => "/".to_string(),
    };
    Ok(Value::String(out))
}

/// Port of `getFilenameTruncated` (`packages/util/src/path.ts:15`).
pub fn get_filename_truncated(
    path: Option<String>,
    max_length: Option<f64>,
) -> Result<Value, String> {
    let filename = get_filename_str(path.as_deref());
    let units = crate::utf16::units(&filename);
    let max_len = max_length.unwrap_or(20.0);
    if (units.len() as f64) <= max_len {
        return Ok(Value::String(filename));
    }
    let ext = match crate::utf16::last_index_of(&units, &[u16::from(b'.')]) {
        Some(idx) if idx > 0 => &units[idx..],
        _ => &[],
    };
    let available = max_len - (ext.len() as f64) - 1.0;
    let out = if available <= 0.0 {
        [js_slice(&units, 0.0, Some(max_len - 1.0)), &[ELLIPSIS]].concat()
    } else {
        [js_slice(&units, 0.0, Some(available)), &[ELLIPSIS], ext].concat()
    };
    Ok(crate::js::utf16_string(&out))
}

/// Port of `truncateMiddle` (`packages/util/src/path.ts:25`).
pub fn truncate_middle(text: String, max_length: Option<f64>) -> Result<Value, String> {
    let max_len = max_length.unwrap_or(20.0);
    if max_len <= 0.0 {
        return Ok(Value::String(String::new()));
    }
    let units = crate::utf16::units(&text);
    if (units.len() as f64) <= max_len {
        return Ok(Value::String(text));
    }
    let (start, end) = (
        ((max_len - 1.0) / 2.0).ceil(),
        ((max_len - 1.0) / 2.0).floor(),
    );
    let head = js_slice(&units, 0.0, Some(start));
    let out = if end <= 0.0 {
        [head, &[ELLIPSIS]].concat()
    } else {
        [head, &[ELLIPSIS], js_slice(&units, -end, None)].concat()
    };
    Ok(crate::js::utf16_string(&out))
}

fn is_drive(s: &str) -> bool {
    matches!(s.as_bytes(), [c, b':'] if c.is_ascii_alphabetic())
}

fn comparable_path_str(path: &str) -> String {
    let is_win = path.encode_utf16().nth(1) == Some(u16::from(b':')) || path.starts_with("\\\\");
    let replaced;
    let value = if is_win {
        replaced = path.replace('\\', "/");
        replaced.as_str()
    } else {
        path
    };
    let trimmed = value.trim_end_matches('/');
    if trimmed.is_empty() && value.starts_with('/') {
        "/".to_string()
    } else if is_drive(trimmed) {
        format!("{trimmed}/")
    } else {
        trimmed.to_string()
    }
}

fn comparable_path_key_str(path: &str) -> String {
    let key = comparable_path_str(path);
    let is_drive_key = matches!(key.as_bytes(), [c, b':', b'/', ..] if c.is_ascii_alphabetic());
    if is_drive_key || key.starts_with("//") {
        key.to_lowercase()
    } else {
        key
    }
}

fn contains_directory_bool(parent: &str, child: &str) -> bool {
    let (root, target) = (
        comparable_path_key_str(parent),
        comparable_path_key_str(child),
    );
    target == root
        || (target.starts_with(&root)
            && (root.ends_with('/') || target[root.len()..].starts_with('/')))
}

/// Port of `comparablePath` (`packages/util/src/path.ts:51`).
pub fn comparable_path(path: String) -> Result<Value, String> {
    Ok(Value::String(comparable_path_str(&path)))
}

/// Port of `comparablePathKey` (`packages/util/src/path.ts:60`).
pub fn comparable_path_key(path: String) -> Result<Value, String> {
    Ok(Value::String(comparable_path_key_str(&path)))
}

/// Port of `containsDirectory` (`packages/util/src/path.ts:66`).
pub fn contains_directory(parent: String, child: String) -> Result<Value, String> {
    Ok(Value::Bool(contains_directory_bool(&parent, &child)))
}

/// Port of `sameDirectory` (`packages/util/src/path.ts:72`).
pub fn same_directory(a: String, b: String) -> Result<Value, String> {
    Ok(Value::Bool(
        contains_directory_bool(&a, &b) && contains_directory_bool(&b, &a),
    ))
}

fn parse_machine_path_inner(text: &str) -> Option<(&str, &str)> {
    let colon = text.find(':')?;
    if colon <= 1 {
        return None;
    }
    let (machine, path) = (&text[..colon], &text[colon + 1..]);
    let pb = path.as_bytes();
    if machine == "local" || matches!(pb, [b'/' | b'\\', b'/' | b'\\', ..]) {
        return None;
    }
    let is_wrk = machine.strip_prefix("wrk_").is_some_and(|r| {
        !r.is_empty()
            && r.bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    });
    let valid = if is_wrk {
        path.starts_with('/') || path == "~" || path.starts_with("~/")
    } else {
        let mb = machine.as_bytes();
        let is_name = (2..=63).contains(&mb.len())
            && mb[0].is_ascii_lowercase()
            && mb[1..]
                .iter()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-');
        let is_drive_root = matches!(pb, [c, b':', b'/' | b'\\', ..] if c.is_ascii_alphabetic());
        is_name
            && (path.starts_with('/')
                || path == "~"
                || path.starts_with("~/")
                || path.starts_with("~\\")
                || is_drive_root)
    };
    valid.then_some((machine, path))
}

/// Port of `parseMachinePath` (`packages/util/src/path.ts:85`).
pub fn parse_machine_path(text: String) -> Result<Value, String> {
    Ok(match parse_machine_path_inner(&text) {
        Some((machine, path)) => json!({ "machine": machine, "path": path }),
        None => crate::js::undefined(),
    })
}

/// Port of `isMachinePath` (`packages/util/src/path.ts:101`).
pub fn is_machine_path(text: String) -> Result<Value, String> {
    Ok(Value::Bool(parse_machine_path_inner(&text).is_some()))
}

fn pct_encode(s: &str, form: bool) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if form && b == b' ' {
            out.push('+');
        } else if b.is_ascii_alphanumeric()
            || matches!(b, b'-' | b'_' | b'.' | b'*')
            || (!form && matches!(b, b'!' | b'~' | b'\'' | b'(' | b')'))
        {
            out.push(b as char);
        } else {
            out.extend([
                '%',
                HEX[(b >> 4) as usize] as char,
                HEX[(b & 15) as usize] as char,
            ]);
        }
    }
    out
}

/// Port of `machineFileURL` (`packages/util/src/path.ts:106`).
pub fn machine_file_url(
    server: String,
    text: String,
    action: Option<String>,
) -> Result<Value, String> {
    let Some((machine, path)) = parse_machine_path_inner(&text) else {
        return Ok(crate::js::undefined());
    };
    let is_win = matches!(path.as_bytes(), [c, b':', ..] if c.is_ascii_alphabetic())
        || path.starts_with("~\\");
    let norm = if is_win {
        path.replace('\\', "/")
    } else {
        path.to_string()
    };
    let query = pct_encode(&format!("{machine}:{norm}"), true);
    let act = action.as_deref().unwrap_or("read");
    Ok(Value::String(format!(
        "{}/api/experimental/machine/file/{act}?path={query}",
        server.trim_end_matches('/')
    )))
}

/// Port of `encodeFilePath` (`packages/util/src/path.ts:115`).
pub fn encode_file_path(filepath: String) -> Result<String, String> {
    let normalized = filepath.replace('\\', "/");
    let rooted = if matches!(normalized.as_bytes(), [c, b':', ..] if c.is_ascii_alphabetic()) {
        format!("/{normalized}")
    } else {
        normalized
    };
    Ok(rooted
        .split('/')
        .enumerate()
        .map(|(i, seg)| {
            if i == 1 && is_drive(seg) {
                seg.to_string()
            } else {
                pct_encode(seg, false)
            }
        })
        .collect::<Vec<_>>()
        .join("/"))
}

fn take_digits(b: &[u8], i: &mut usize) -> Option<(usize, usize)> {
    let start = *i;
    while b.get(*i).is_some_and(u8::is_ascii_digit) {
        *i += 1;
    }
    (*i > start).then_some((start, *i))
}

fn parse_line_hash(s: &str) -> Option<(&str, Option<&str>)> {
    let b = s.as_bytes();
    if b.len() < 3 || b[0] != b'#' || !b[1].eq_ignore_ascii_case(&b'L') {
        return None;
    }
    let mut i = 2;
    let (d1_s, d1_e) = take_digits(b, &mut i)?;
    if b.get(i).is_some_and(|c| c.eq_ignore_ascii_case(&b'C')) {
        i += 1;
        take_digits(b, &mut i)?;
    }
    let mut second = None;
    if b.get(i) == Some(&b'-') {
        i += 1;
        if b.get(i).is_some_and(|c| c.eq_ignore_ascii_case(&b'L')) {
            i += 1;
        }
        let (d2_s, d2_e) = take_digits(b, &mut i)?;
        second = Some(&s[d2_s..d2_e]);
        if b.get(i).is_some_and(|c| c.eq_ignore_ascii_case(&b'C')) {
            i += 1;
            take_digits(b, &mut i)?;
        }
    }
    (i == b.len()).then_some((&s[d1_s..d1_e], second))
}

fn parse_colon_suffix(s: &str) -> Option<(&str, Option<&str>)> {
    let b = s.as_bytes();
    if b.first() != Some(&b':') {
        return None;
    }
    let mut i = 1;
    let (d1_s, d1_e) = take_digits(b, &mut i)?;
    if b.get(i) == Some(&b':') && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
        i += 1;
        take_digits(b, &mut i)?;
    }
    let mut second = None;
    if b.get(i) == Some(&b'-') {
        i += 1;
        let (d2_s, d2_e) = take_digits(b, &mut i)?;
        second = Some(&s[d2_s..d2_e]);
        if b.get(i) == Some(&b':') && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
            i += 1;
            take_digits(b, &mut i)?;
        }
    }
    if b.get(i) == Some(&b':') {
        i += 1;
    }
    (i == b.len()).then_some((&s[d1_s..d1_e], second))
}

fn to_line_range(first_str: &str, second_str: Option<&str>) -> Value {
    let parse = |s: &str| {
        s.parse::<u32>()
            .ok()
            .filter(|&n| (1..=MAX_LINE_NUMBER).contains(&n))
    };
    match (
        parse(first_str),
        second_str.map_or_else(|| parse(first_str), parse),
    ) {
        (Some(a), Some(b)) => json!({ "start": a.min(b), "end": a.max(b) }),
        _ => crate::js::undefined(),
    }
}

/// Port of `isLineRangeHash` (`packages/util/src/path.ts:160`).
pub fn is_line_range_hash(hash: String) -> Result<Value, String> {
    Ok(Value::Bool(parse_line_hash(&hash).is_some()))
}

/// Port of `parsePathLineSuffix` (`packages/util/src/path.ts:164`).
pub fn parse_path_line_suffix(input: String) -> Result<Value, String> {
    let is_eol = |c: char| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}');
    if let Some(pos) = input.rfind('#')
        && !input[..pos].chars().any(is_eol)
        && let Some((d1, d2)) = parse_line_hash(&input[pos..])
    {
        return Ok(json!({ "path": &input[..pos], "selection": to_line_range(d1, d2) }));
    }
    for (idx, ch) in input.char_indices() {
        if is_eol(ch) {
            break;
        }
        if ch == ':'
            && let Some((d1, d2)) = parse_colon_suffix(&input[idx..])
        {
            let prefix = &input[..idx];
            let drive = matches!(prefix.as_bytes(), [c] | [c, b':'] if c.is_ascii_alphabetic());
            if !drive {
                return Ok(json!({ "path": prefix, "selection": to_line_range(d1, d2) }));
            }
            break;
        }
    }
    Ok(json!({ "path": input, "selection": crate::js::undefined() }))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn path_and_truncation_edge_cases() {
        assert_eq!(get_filename(Some("a/b/c.ts/".into())), Ok(json!("c.ts")));
        assert_eq!(get_directory(Some("a\\b\\c.ts".into())), Ok(json!("a/b/")));
        assert_eq!(
            get_filename_truncated(Some("straße".into()), Some(-0.0)),
            Ok(json!("straß…"))
        );
        assert_eq!(
            truncate_middle("hello".into(), Some(f64::NAN)),
            Ok(json!("…hello"))
        );
        assert_eq!(
            comparable_path("C:\\Foo\\Bar\\".into()),
            Ok(json!("C:/Foo/Bar"))
        );
        assert_eq!(comparable_path_key("C:\\Foo\\".into()), Ok(json!("c:/foo")));
        assert_eq!(
            contains_directory("C:\\Foo".into(), "c:/foo/bar".into()),
            Ok(json!(true))
        );
        assert_eq!(
            same_directory("/a/b/".into(), "/a/b".into()),
            Ok(json!(true))
        );
    }

    #[test]
    fn machine_url_and_line_suffix() {
        let u = crate::js::undefined();
        assert_eq!(
            parse_machine_path("gpu:/work/a.png".into()),
            Ok(json!({ "machine": "gpu", "path": "/work/a.png" }))
        );
        assert_eq!(parse_machine_path("local:/a".into()), Ok(u.clone()));
        assert_eq!(
            machine_file_url("http://x/".into(), "win:C:\\a b.png".into(), None),
            Ok(json!(
                "http://x/api/experimental/machine/file/read?path=win%3AC%3A%2Fa+b.png"
            ))
        );
        assert_eq!(
            encode_file_path("D:\\a b\\c.ts".into()),
            Ok("/D:/a%20b/c.ts".into())
        );
        assert_eq!(is_line_range_hash("#l10c2-L5".into()), Ok(json!(true)));
        assert_eq!(
            parse_path_line_suffix("src/a.ts:10:2-5:1".into()),
            Ok(json!({ "path": "src/a.ts", "selection": { "start": 5, "end": 10 } }))
        );
        assert_eq!(
            parse_path_line_suffix("C:10:20".into()),
            Ok(json!({ "path": "C:10:20", "selection": u }))
        );
    }
}
