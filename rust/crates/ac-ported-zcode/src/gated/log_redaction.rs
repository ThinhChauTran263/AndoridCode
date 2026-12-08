//! The Rust port of `packages/shared/src/feedback-privacy/logRedaction.ts`
//! (including `tokenCountKey.ts`).


use fancy_regex::Regex as FancyRegex;
use regex::{Captures, Regex};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::OnceLock;

const REDACTED_PLACEHOLDER: &str = "***REDACTED***";
const MAX_JSON_REDACTION_DEPTH: usize = 256;
const JSON_DEPTH_EXCEEDED_LINE: &str =
    r#"{"exportRedaction":"line replaced: JSON nested deeper than 256 levels"}"#;
const JS_WS: &str = "\t\n\x0B\x0C\r \u{00A0}\u{1680}\u{2000}-\u{200A}\u{2028}\u{2029}\u{202F}\u{205F}\u{3000}\u{FEFF}";
const JS_DOT: &str = "[^\n\r\u{2028}\u{2029}]";

const CLI_TOKEN_COUNT_KEYS_LIST: &str = "\
autocompactthresholdtokens baselinemaxoutputtokens basetokencount buffertokens cachetokens \
computedtotaltokens contextusagetokencount contextusagetokens effectivebudgettokens \
estimatedtokencount freetokens incrementaltokencount inheritedtokens inputbudgettokens \
inputtokendetails maxfiletokens maxtotaltokens modelmaxoutputtokens modeltokens nocachetokens \
outputreservetokens outputtokendetails peakdaytokens percenttokens policycontextwindowtokens \
postcompacttokencount postmicrocompacttokencount precompacttokencount premicrocompacttokencount \
providerbasetokencount providercachereadtokens providercachewritetokens providercontexttokens \
providercontextusagetokencount providerincrementaltokencount providerinputtokens \
provideroutputtokens providertotaltokens requestedbudgettokens spenttokens summaryreservetokens \
texttokens thresholdtokens truepostcompacttokencount usagecachereadtokens \
usagecachewritetokens usageinputtokens usageoutputtokens usagereasoningtokens usagetotaltokens \
usedtokens";

const TOKEN_COUNT_PREFIXES: &str = concat!(
    "prompt|completion|total|input|output|reasoning|max|budget|audio|candidates|thoughts|",
    "accepted_prediction|rejected_prediction|tool_use_prompt|max_output|max_completion|",
    "prompt_cache_(?:hit|miss)|(?:un)?cached(?:_(?:read|write|content))?(?:_input)?|",
    "cache_(?:read|write|creation)(?:_input)?|ephemeral_[0-9]+[mh]_input",
);

struct Patterns {
    cli_token_keys: HashSet<&'static str>,
    private_key_block: Regex,
    token_count_key: Regex,
    non_sensitive_allowlist: Regex,
    sensitive_key_name: Regex,
    json_style: Regex,
    assignment_style: Regex,
    header_style: Regex,
    bearer_header_prefix: Regex,
    bearer_header_full: Regex,
    bearer_token: Regex,
    query_token: Regex,
    connection_string: FancyRegex,
    inline_assignment: FancyRegex,
    user_path: FancyRegex,
}

static PATTERNS: OnceLock<Patterns> = OnceLock::new();

fn compile(pat: &str) -> Result<Regex, String> {
    Regex::new(pat).map_err(|e| format!("regex compile error: {e}"))
}

fn compile_fancy(pat: &str) -> Result<FancyRegex, String> {
    FancyRegex::new(pat).map_err(|e| format!("fancy-regex compile error: {e}"))
}

fn patterns() -> Result<&'static Patterns, String> {
    if let Some(p) = PATTERNS.get() {
        return Ok(p);
    }
    let token_count_pat = format!(
        r"\A(?i-u:{})\z",
        format!(
            "(?:token_count|(?:total_)?(?:{TOKEN_COUNT_PREFIXES})_(?:tokens(?:_details)?|token_count))"
        )
        .replace('_', "(?:_|-)?")
    );
    let allowlist_pat = format!(
        r"\A(?i-u:{})\z",
        "(?:public_key|keywords?|tokenizer|build_snapshot|author(?:s|ity|ed)?)"
            .replace('_', "(?:_|-)?")
    );
    let sensitive_pat = concat!(
        "(?i-u:password|passwd|pwd|secret|token|credential|api(?:_|-)?key|access(?:_|-)?key|",
        "private(?:_|-)?key|auth|cookie|dsn|conn(?:ection)?(?:_|-)?str(?:ing)?|",
        "database(?:_|-)?url|db(?:_|-)?url)",
    );
    let built = Patterns {
        cli_token_keys: CLI_TOKEN_COUNT_KEYS_LIST.split_ascii_whitespace().collect(),
        private_key_block: compile(&format!(
            r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----(?:[A-Za-z0-9+/={JS_WS}\\:,.-]*?-----END [A-Z0-9 ]*PRIVATE KEY-----|[^\r\n]*)"
        ))?,
        token_count_key: compile(&token_count_pat)?,
        non_sensitive_allowlist: compile(&allowlist_pat)?,
        sensitive_key_name: compile(sensitive_pat)?,
        json_style: compile(&format!(
            r#"(?:"([A-Za-z0-9_.-]+)"|'([A-Za-z0-9_.-]+)')([{JS_WS}]*:[{JS_WS}]*)("(?:[^"\\]|\\{JS_DOT})*"|'(?:[^'\\]|\\{JS_DOT})*'|[\[\{{]|[^,\r\n\}}\]]+)"#
        ))?,
        assignment_style: compile(r"((?:\A|\n)[ \t]*)([A-Za-z0-9_.-]+)([ \t]*=[ \t]*)([^\r\n#]+)")?,
        header_style: compile(r"((?:\A|\n)[ \t]*)([A-Za-z0-9-]+)([ \t]*:[ \t]*)([^\r\n]+)")?,
        bearer_header_prefix: compile(&format!(r"\A(?i-u:bearer)[{JS_WS}]+"))?,
        bearer_header_full: compile(&format!(r"\A(?i-u:bearer)[{JS_WS}]+{JS_DOT}+\z"))?,
        bearer_token: compile(&format!(r#"(Bearer[{JS_WS}]+)([^{JS_WS}"']+)"#))?,
        query_token: compile(&format!(
            r"([?&](?i-u:key|api(?:_|-)?key|access(?:_|-)?token|refresh(?:_|-)?token|token|password|passwd|pwd|secret|client(?:_|-)?secret|auth(?:_|-)?token|session(?:_|-)?token)=)([^&#{JS_WS}]+)"
        ))?,
        connection_string: compile_fancy(&format!(
            r"(?<![A-Za-z0-9_])([A-Za-z][A-Za-z0-9+.-]*://)([^:/{JS_WS}]*):([^/{JS_WS}]+)@(?=[^@/{JS_WS}])"
        ))?,
        inline_assignment: compile_fancy(&format!(
            r#"(?<![A-Za-z0-9_.-])([A-Za-z][A-Za-z0-9_.-]*)([ \t]*=[ \t]*)((?:"(?:[^"\\\r\n]|\\{JS_DOT})*"|'[^'\r\n]*')(?=[{JS_WS},;&)\}}\]]|\z)|\\"(?:[^"\\\r\n]|\\[^"])*\\"|[^,{JS_WS};&"'\\]+)"#
        ))?,
        user_path: compile_fancy(&format!(
            r#"(?<![A-Za-z0-9_.-])(?:/(?:[Uu][Ss][Ee][Rr][Ss]|[Hh][Oo][Mm][Ee])/|[A-Za-z]:\\{{1,2}}[Uu][Ss][Ee][Rr][Ss]\\{{1,2}})[^{JS_WS}"'<>]*[^{JS_WS}"'<>\\]"#
        ))?,
    };
    Ok(PATTERNS.get_or_init(|| built))
}

fn is_js_ws(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\x0B' | '\x0C' | '\r' | ' ' | '\u{00A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_ws)
}

fn leading_js_ws(s: &str) -> &str {
    &s[..s.len() - s.trim_start_matches(is_js_ws).len()]
}

fn trailing_js_ws(s: &str) -> &str {
    &s[s.trim_end_matches(is_js_ws).len()..]
}

fn is_token_count_key_name(key: &str, p: &Patterns) -> bool {
    if p.token_count_key.is_match(key) {
        return true;
    }
    let norm: String = key
        .chars()
        .filter(|&c| c != '_' && c != '-')
        .flat_map(char::to_lowercase)
        .collect();
    p.cli_token_keys.contains(norm.as_str())
}

fn is_sensitive_key_name(key: &str, p: &Patterns) -> bool {
    !is_token_count_key_name(key, p)
        && !p.non_sensitive_allowlist.is_match(key)
        && p.sensitive_key_name.is_match(key)
}

fn cap<'a>(caps: &Captures<'a>, i: usize) -> &'a str {
    caps.get(i).map_or("", |m| m.as_str())
}

fn fcap<'a>(caps: &fancy_regex::Captures<'a, str>, i: usize) -> &'a str {
    caps.get(i).map_or("", |m| m.as_str())
}

fn expand_js_replacement(text: &str, start: usize, end: usize, repl: &str, out: &mut String) {
    if !repl.contains('$') {
        out.push_str(repl);
        return;
    }
    let mut chars = repl.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '$' {
            out.push(c);
            continue;
        }
        match chars.peek().copied() {
            Some('$') => {
                chars.next();
                out.push('$');
            }
            Some('&') => {
                chars.next();
                out.push_str(&text[start..end]);
            }
            Some('`') => {
                chars.next();
                out.push_str(&text[..start]);
            }
            Some('\'') => {
                chars.next();
                out.push_str(&text[end..]);
            }
            _ => out.push('$'),
        }
    }
}

fn redact_private_key_blocks_with(text: &str, placeholder: &str, p: &Patterns) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for m in p.private_key_block.find_iter(text) {
        out.push_str(&text[last..m.start()]);
        expand_js_replacement(text, m.start(), m.end(), placeholder, &mut out);
        last = m.end();
    }
    if last == 0 {
        return text.to_string();
    }
    out.push_str(&text[last..]);
    out
}

fn redact_value(raw_value: &str, quote_bare_value: bool) -> String {
    let core = js_trim(raw_value);
    let quote = if core.starts_with('"') && core.ends_with('"') {
        "\""
    } else if core.starts_with('\'') && core.ends_with('\'') {
        "'"
    } else if quote_bare_value {
        "\""
    } else {
        ""
    };
    format!(
        "{}{quote}{REDACTED_PLACEHOLDER}{quote}{}",
        leading_js_ws(raw_value),
        trailing_js_ws(raw_value)
    )
}

fn redact_header_value(raw_value: &str, p: &Patterns) -> String {
    let trimmed = js_trim(raw_value);
    if p.bearer_header_prefix.is_match(trimmed) {
        return p
            .bearer_header_full
            .replace(trimmed, format!("Bearer {REDACTED_PLACEHOLDER}"))
            .into_owned();
    }
    REDACTED_PLACEHOLDER.to_string()
}

fn find_bracketed_value_end(content: &str, start: usize) -> Option<usize> {
    let (mut depth, mut quote) = (0usize, None);
    let mut iter = content[start..].char_indices();
    while let Some((rel, ch)) = iter.next() {
        if ch == '\n' || ch == '\r' {
            return None;
        }
        if let Some(q) = quote {
            if ch == '\\' {
                let _ = iter.next();
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '{' | '[' => depth += 1,
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(start + rel + ch.len_utf8());
                }
            }
            _ => {}
        }
    }
    None
}

fn redact_json_style_values(content: &str, p: &Patterns) -> String {
    let mut out = String::with_capacity(content.len());
    let (mut cursor, mut search_pos) = (0usize, 0usize);
    while let Some(caps) = p.json_style.captures_at(content, search_pos) {
        let Some(whole) = caps.get(0) else { break };
        let next_pos = whole.end();
        let Some((quote, key_name)) = caps
            .get(1)
            .map(|m| ('"', m.as_str()))
            .or_else(|| caps.get(2).map(|m| ('\'', m.as_str())))
        else {
            search_pos = next_pos;
            continue;
        };
        let Some(raw_m) = caps.get(4).filter(|_| is_sensitive_key_name(key_name, p)) else {
            search_pos = next_pos;
            continue;
        };
        let (value_start, mut value_end) = (raw_m.start(), raw_m.end());
        let raw_value = raw_m.as_str();
        let replacement = if raw_value == "{" || raw_value == "[" {
            if let Some(bracket_end) = find_bracketed_value_end(content, value_start) {
                value_end = bracket_end;
            } else {
                let line_end = content[value_start..]
                    .find(['\r', '\n'])
                    .map_or(content.len(), |i| value_start + i);
                if js_trim(&content[value_start + 1..line_end]).is_empty() {
                    search_pos = next_pos;
                    continue;
                }
                value_end = line_end;
            }
            format!("{quote}{REDACTED_PLACEHOLDER}{quote}")
        } else {
            redact_value(raw_value, quote == '"')
        };
        out.push_str(&content[cursor..value_start]);
        out.push_str(&replacement);
        cursor = value_end;
        search_pos = value_end;
    }
    if cursor == 0 {
        return content.to_string();
    }
    out.push_str(&content[cursor..]);
    out
}

fn sanitize_sensitive_log_content(raw_content: &str, p: &Patterns) -> String {
    let s0 = p
        .connection_string
        .replace_all(raw_content, |c: &fancy_regex::Captures<'_, str>| {
            format!(
                "{}{REDACTED_PLACEHOLDER}:{REDACTED_PLACEHOLDER}@",
                fcap(c, 1)
            )
        });
    let s1 = redact_json_style_values(&s0, p);
    let s2 = p.assignment_style.replace_all(&s1, |c: &Captures| {
        let key = cap(c, 2);
        if is_sensitive_key_name(key, p) {
            format!(
                "{}{key}{}{}",
                cap(c, 1),
                cap(c, 3),
                redact_value(cap(c, 4), false)
            )
        } else {
            cap(c, 0).to_string()
        }
    });
    let s3 = p.header_style.replace_all(&s2, |c: &Captures| {
        let hdr = cap(c, 2);
        if is_sensitive_key_name(hdr, p) {
            format!(
                "{}{hdr}{}{}",
                cap(c, 1),
                cap(c, 3),
                redact_header_value(cap(c, 4), p)
            )
        } else {
            cap(c, 0).to_string()
        }
    });
    let s4 = p
        .bearer_token
        .replace_all(&s3, format!("${{1}}{REDACTED_PLACEHOLDER}"));
    p.query_token
        .replace_all(&s4, format!("${{1}}{REDACTED_PLACEHOLDER}"))
        .into_owned()
}

fn sanitize_diagnostic_text_value(text: &str, p: &Patterns) -> String {
    let base = sanitize_sensitive_log_content(text, p);
    p.inline_assignment
        .replace_all(&base, |c: &fancy_regex::Captures<'_, str>| {
            let key = fcap(c, 1);
            if is_sensitive_key_name(key, p) {
                format!("{key}{}{}", fcap(c, 2), redact_value(fcap(c, 3), false))
            } else {
                fcap(c, 0).to_string()
            }
        })
        .into_owned()
}

// ---- Exact RFC-8259 JSON parser & JS serializer (raw number literal & lone surrogate preserving) ----

#[derive(Clone)]
enum JsonVal {
    Null,
    Bool(bool),
    Number(String),
    Str(JsonStr),
    Array(Vec<JsonVal>),
    Object(JsonObj),
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum JsonStr {
    Valid(String),
    Raw(Vec<u16>),
}

impl JsonStr {
    fn from_units(units: Vec<u16>) -> Self {
        match String::from_utf16(&units) {
            Ok(s) => Self::Valid(s),
            Err(_) => Self::Raw(units),
        }
    }

    fn as_valid(&self) -> Option<&str> {
        match self {
            Self::Valid(s) => Some(s),
            Self::Raw(_) => None,
        }
    }

    fn apply_text_rule(&self, rule: &dyn Fn(&str) -> String) -> Self {
        match self {
            Self::Valid(s) => Self::Valid(rule(s)),
            Self::Raw(units) => {
                let (mut out, mut start, mut i) = (Vec::with_capacity(units.len()), 0, 0);
                while i < units.len() {
                    let u = units[i];
                    if (0xD800..=0xDBFF).contains(&u)
                        && units
                            .get(i + 1)
                            .is_some_and(|&lo| (0xDC00..=0xDFFF).contains(&lo))
                    {
                        i += 2;
                    } else if (0xD800..=0xDFFF).contains(&u) {
                        if start < i
                            && let Ok(seg) = String::from_utf16(&units[start..i])
                        {
                            out.extend(rule(&seg).encode_utf16());
                        }
                        out.push(u);
                        i += 1;
                        start = i;
                    } else {
                        i += 1;
                    }
                }
                if start < units.len()
                    && let Ok(seg) = String::from_utf16(&units[start..])
                {
                    out.extend(rule(&seg).encode_utf16());
                }
                Self::from_units(out)
            }
        }
    }
}

#[derive(Clone, Default)]
struct JsonObj {
    entries: Vec<(JsonStr, JsonVal)>,
    index: HashMap<JsonStr, usize>,
}

impl JsonObj {
    fn insert(&mut self, key: JsonStr, val: JsonVal) {
        if let Some(&idx) = self.index.get(&key) {
            self.entries[idx].1 = val;
        } else {
            self.index.insert(key.clone(), self.entries.len());
            self.entries.push((key, val));
        }
    }

    fn ordered_indices(&self) -> Vec<usize> {
        let (mut arr, mut rest) = (Vec::new(), Vec::new());
        for (i, (k, _)) in self.entries.iter().enumerate() {
            if let Some(n) = k.as_valid().and_then(array_index) {
                arr.push((n, i));
            } else {
                rest.push(i);
            }
        }
        if arr.is_empty() {
            return rest;
        }
        arr.sort_by_key(|&(n, _)| n);
        arr.into_iter().map(|(_, i)| i).chain(rest).collect()
    }
}

fn array_index(key: &str) -> Option<u32> {
    let b = key.as_bytes();
    if b.is_empty()
        || b.len() > 10
        || (b.len() > 1 && b[0] == b'0')
        || !b.iter().all(u8::is_ascii_digit)
    {
        return None;
    }
    key.parse::<u32>().ok().filter(|&n| n < u32::MAX)
}

struct JsonParser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

enum ParseFrame {
    Array(Vec<JsonVal>),
    Object(JsonObj, JsonStr),
}

impl<'a> JsonParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while matches!(self.bytes.get(self.pos), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn eat_digits(&mut self) -> bool {
        let start = self.pos;
        while matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        self.pos > start
    }

    fn parse_hex4(&mut self) -> Option<u16> {
        let mut val = 0u16;
        for &b in self.bytes.get(self.pos..self.pos + 4)? {
            let d = match b {
                b'0'..=b'9' => b - b'0',
                b'a'..=b'f' => b - b'a' + 10,
                b'A'..=b'F' => b - b'A' + 10,
                _ => return None,
            };
            val = (val << 4) | u16::from(d);
        }
        self.pos += 4;
        Some(val)
    }

    fn parse_string(&mut self) -> Option<JsonStr> {
        if self.bytes.get(self.pos) != Some(&b'"') {
            return None;
        }
        self.pos += 1;
        let (mut valid, mut raw, mut chunk_start) = (String::new(), None::<Vec<u16>>, self.pos);
        let flush = |seg: &str, valid: &mut String, raw: &mut Option<Vec<u16>>| match raw {
            Some(u) => u.extend(seg.encode_utf16()),
            None => valid.push_str(seg),
        };
        let push_ch = |ch: char, valid: &mut String, raw: &mut Option<Vec<u16>>| match raw {
            Some(u) => {
                let mut buf = [0u16; 2];
                u.extend_from_slice(ch.encode_utf16(&mut buf));
            }
            None => valid.push(ch),
        };
        while let Some(&b) = self.bytes.get(self.pos) {
            if b == b'"' {
                flush(&self.src[chunk_start..self.pos], &mut valid, &mut raw);
                self.pos += 1;
                return Some(raw.map_or(JsonStr::Valid(valid), JsonStr::from_units));
            }
            if b < 0x20 {
                return None;
            }
            if b != b'\\' {
                self.pos += 1;
                continue;
            }
            flush(&self.src[chunk_start..self.pos], &mut valid, &mut raw);
            self.pos += 1;
            let esc = *self.bytes.get(self.pos)?;
            self.pos += 1;
            match esc {
                b'"' => push_ch('"', &mut valid, &mut raw),
                b'\\' => push_ch('\\', &mut valid, &mut raw),
                b'/' => push_ch('/', &mut valid, &mut raw),
                b'b' => push_ch('\x08', &mut valid, &mut raw),
                b'f' => push_ch('\x0C', &mut valid, &mut raw),
                b'n' => push_ch('\n', &mut valid, &mut raw),
                b'r' => push_ch('\r', &mut valid, &mut raw),
                b't' => push_ch('\t', &mut valid, &mut raw),
                b'u' => {
                    let code = self.parse_hex4()?;
                    let mut paired = false;
                    if (0xD800..=0xDBFF).contains(&code)
                        && self.bytes.get(self.pos..self.pos + 2) == Some(b"\\u")
                    {
                        let saved = self.pos;
                        self.pos += 2;
                        if let Some(lo) = self.parse_hex4()
                            && (0xDC00..=0xDFFF).contains(&lo)
                        {
                            let cp = 0x10000
                                + ((u32::from(code) - 0xD800) << 10)
                                + (u32::from(lo) - 0xDC00);
                            push_ch(char::from_u32(cp)?, &mut valid, &mut raw);
                            paired = true;
                        } else {
                            self.pos = saved;
                        }
                    }
                    if !paired {
                        if (0xD800..=0xDFFF).contains(&code) {
                            raw.get_or_insert_with(|| valid.encode_utf16().collect())
                                .push(code);
                        } else {
                            push_ch(char::from_u32(u32::from(code))?, &mut valid, &mut raw);
                        }
                    }
                }
                _ => return None,
            }
            chunk_start = self.pos;
        }
        None
    }

    fn parse_number(&mut self) -> Option<String> {
        let start = self.pos;
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        match self.bytes.get(self.pos)? {
            b'0' => self.pos += 1,
            b'1'..=b'9' => {
                self.eat_digits();
            }
            _ => return None,
        }
        if self.bytes.get(self.pos) == Some(&b'.') {
            self.pos += 1;
            if !self.eat_digits() {
                return None;
            }
        }
        if matches!(self.bytes.get(self.pos), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.bytes.get(self.pos), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !self.eat_digits() {
                return None;
            }
        }
        Some(self.src[start..self.pos].to_string())
    }

    fn parse_key_colon(&mut self) -> Option<JsonStr> {
        self.skip_ws();
        let key = self.parse_string()?;
        self.skip_ws();
        (self.bytes.get(self.pos) == Some(&b':')).then(|| {
            self.pos += 1;
            key
        })
    }

    fn parse(&mut self) -> Option<JsonVal> {
        let mut stack = Vec::new();
        loop {
            self.skip_ws();
            let mut cur = match *self.bytes.get(self.pos)? {
                b'{' => {
                    self.pos += 1;
                    self.skip_ws();
                    if self.bytes.get(self.pos) == Some(&b'}') {
                        self.pos += 1;
                        JsonVal::Object(JsonObj::default())
                    } else {
                        let key = self.parse_key_colon()?;
                        stack.push(ParseFrame::Object(JsonObj::default(), key));
                        continue;
                    }
                }
                b'[' => {
                    self.pos += 1;
                    self.skip_ws();
                    if self.bytes.get(self.pos) == Some(&b']') {
                        self.pos += 1;
                        JsonVal::Array(Vec::new())
                    } else {
                        stack.push(ParseFrame::Array(Vec::new()));
                        continue;
                    }
                }
                b'"' => JsonVal::Str(self.parse_string()?),
                b't' if self.bytes.get(self.pos..self.pos + 4) == Some(b"true") => {
                    self.pos += 4;
                    JsonVal::Bool(true)
                }
                b'f' if self.bytes.get(self.pos..self.pos + 5) == Some(b"false") => {
                    self.pos += 5;
                    JsonVal::Bool(false)
                }
                b'n' if self.bytes.get(self.pos..self.pos + 4) == Some(b"null") => {
                    self.pos += 4;
                    JsonVal::Null
                }
                b'-' | b'0'..=b'9' => JsonVal::Number(self.parse_number()?),
                _ => return None,
            };
            loop {
                let Some(frame) = stack.pop() else {
                    self.skip_ws();
                    return (self.pos == self.bytes.len()).then_some(cur);
                };
                match frame {
                    ParseFrame::Array(mut items) => {
                        items.push(cur);
                        self.skip_ws();
                        match self.bytes.get(self.pos)? {
                            b',' => {
                                self.pos += 1;
                                stack.push(ParseFrame::Array(items));
                                break;
                            }
                            b']' => {
                                self.pos += 1;
                                cur = JsonVal::Array(items);
                            }
                            _ => return None,
                        }
                    }
                    ParseFrame::Object(mut obj, key) => {
                        obj.insert(key, cur);
                        self.skip_ws();
                        match self.bytes.get(self.pos)? {
                            b',' => {
                                self.pos += 1;
                                let next_key = self.parse_key_colon()?;
                                stack.push(ParseFrame::Object(obj, next_key));
                                break;
                            }
                            b'}' => {
                                self.pos += 1;
                                cur = JsonVal::Object(obj);
                            }
                            _ => return None,
                        }
                    }
                }
            }
        }
    }
}

fn write_escaped_char(ch: char, out: &mut String) {
    match ch {
        '"' => out.push_str("\\\""),
        '\\' => out.push_str("\\\\"),
        '\x08' => out.push_str("\\b"),
        '\x0C' => out.push_str("\\f"),
        '\n' => out.push_str("\\n"),
        '\r' => out.push_str("\\r"),
        '\t' => out.push_str("\\t"),
        c if (c as u32) < 0x20 => {
            let _ = write!(out, "\\u{:04x}", c as u32);
        }
        c => out.push(c),
    }
}

fn write_json_str(s: &JsonStr, out: &mut String) {
    out.push('"');
    match s {
        JsonStr::Valid(text) => text.chars().for_each(|c| write_escaped_char(c, out)),
        JsonStr::Raw(units) => {
            let mut i = 0;
            while i < units.len() {
                let u = units[i];
                if (0xD800..=0xDBFF).contains(&u)
                    && let Some(&lo) = units.get(i + 1)
                    && (0xDC00..=0xDFFF).contains(&lo)
                {
                    let cp = 0x10000 + ((u32::from(u) - 0xD800) << 10) + (u32::from(lo) - 0xDC00);
                    if let Some(ch) = char::from_u32(cp) {
                        out.push(ch);
                    }
                    i += 2;
                } else if (0xD800..=0xDFFF).contains(&u) {
                    let _ = write!(out, "\\u{u:04x}");
                    i += 1;
                } else {
                    if let Some(ch) = char::from_u32(u32::from(u)) {
                        write_escaped_char(ch, out);
                    }
                    i += 1;
                }
            }
        }
    }
    out.push('"');
}

fn serialize_json(val: &JsonVal, out: &mut String) {
    match val {
        JsonVal::Null => out.push_str("null"),
        JsonVal::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JsonVal::Number(raw) => out.push_str(raw),
        JsonVal::Str(s) => write_json_str(s, out),
        JsonVal::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                serialize_json(item, out);
            }
            out.push(']');
        }
        JsonVal::Object(obj) => {
            out.push('{');
            for (pos, idx) in obj.ordered_indices().into_iter().enumerate() {
                if pos > 0 {
                    out.push(',');
                }
                let (k, v) = &obj.entries[idx];
                write_json_str(k, out);
                out.push(':');
                serialize_json(v, out);
            }
            out.push('}');
        }
    }
}

struct DepthExceeded;

enum JsonRedactionResult {
    Invalid,
    Unchanged,
    Changed(String),
}

struct JsonRedactionState<'a> {
    changed: bool,
    text_rule: &'a dyn Fn(&str) -> String,
    p: &'a Patterns,
}

fn redact_json_object_key(
    key: &JsonStr,
    source: &JsonObj,
    result_keys: &HashSet<JsonStr>,
    next_suffix: &mut HashMap<JsonStr, usize>,
    state: &mut JsonRedactionState<'_>,
    sensitive: bool,
) -> JsonStr {
    let sanitized = if sensitive {
        JsonStr::Valid(REDACTED_PLACEHOLDER.to_string())
    } else {
        let plain = key.as_valid().is_some_and(|s| {
            s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'$' | b'-'))
        });
        if plain {
            return key.clone();
        }
        let s = key.apply_text_rule(state.text_rule);
        if s == *key {
            return key.clone();
        }
        s
    };
    state.changed = true;
    let mut index = *next_suffix.get(&sanitized).unwrap_or(&1);
    let with_idx = |base: &JsonStr, idx: usize| -> JsonStr {
        if idx == 1 {
            return base.clone();
        }
        let suffix = format!(" ({idx})");
        match base {
            JsonStr::Valid(s) => JsonStr::Valid(format!("{s}{suffix}")),
            JsonStr::Raw(u) => {
                let mut out = u.clone();
                out.extend(suffix.encode_utf16());
                JsonStr::Raw(out)
            }
        }
    };
    let mut candidate = with_idx(&sanitized, index);
    while result_keys.contains(&candidate) || source.index.contains_key(&candidate) {
        index += 1;
        candidate = with_idx(&sanitized, index);
    }
    next_suffix.insert(sanitized, index + 1);
    candidate
}

fn redact_json_value(
    value: JsonVal,
    sensitive: bool,
    state: &mut JsonRedactionState<'_>,
    depth: usize,
) -> Result<JsonVal, DepthExceeded> {
    if depth > MAX_JSON_REDACTION_DEPTH {
        return Err(DepthExceeded);
    }
    match value {
        JsonVal::Str(_) | JsonVal::Number(_) if sensitive => {
            state.changed = true;
            Ok(JsonVal::Str(JsonStr::Valid(
                REDACTED_PLACEHOLDER.to_string(),
            )))
        }
        JsonVal::Str(s) => {
            if let JsonStr::Valid(ref text) = s {
                let trimmed = js_trim(text);
                if trimmed.starts_with('{') || trimmed.starts_with('[') {
                    match redact_json_text(trimmed, depth + 1, state.text_rule, state.p)? {
                        JsonRedactionResult::Unchanged => return Ok(JsonVal::Str(s)),
                        JsonRedactionResult::Changed(nested) => {
                            state.changed = true;
                            return Ok(JsonVal::Str(JsonStr::Valid(nested)));
                        }
                        JsonRedactionResult::Invalid => {}
                    }
                }
            }
            let sanitized = s.apply_text_rule(state.text_rule);
            if sanitized != s {
                state.changed = true;
            }
            Ok(JsonVal::Str(sanitized))
        }
        JsonVal::Array(items) => Ok(JsonVal::Array(
            items
                .into_iter()
                .map(|item| redact_json_value(item, sensitive, state, depth + 1))
                .collect::<Result<Vec<_>, _>>()?,
        )),
        JsonVal::Object(source) => {
            let (mut result, mut result_keys, mut next_suffix) = (
                JsonObj::default(),
                HashSet::with_capacity(source.entries.len()),
                HashMap::new(),
            );
            for idx in source.ordered_indices() {
                let (key, item) = &source.entries[idx];
                let out_key = redact_json_object_key(
                    key,
                    &source,
                    &result_keys,
                    &mut next_suffix,
                    state,
                    sensitive,
                );
                let key_sensitive = match key {
                    JsonStr::Valid(s) => is_sensitive_key_name(s, state.p),
                    JsonStr::Raw(u) => is_sensitive_key_name(&String::from_utf16_lossy(u), state.p),
                };
                let red_item =
                    redact_json_value(item.clone(), sensitive || key_sensitive, state, depth + 1)?;
                result_keys.insert(out_key.clone());
                result.insert(out_key, red_item);
            }
            Ok(JsonVal::Object(result))
        }
        other => Ok(other),
    }
}

fn redact_json_text(
    text: &str,
    depth: usize,
    text_rule: &dyn Fn(&str) -> String,
    p: &Patterns,
) -> Result<JsonRedactionResult, DepthExceeded> {
    let Some(parsed) = JsonParser::new(text).parse() else {
        return Ok(JsonRedactionResult::Invalid);
    };
    let mut state = JsonRedactionState {
        changed: false,
        text_rule,
        p,
    };
    let redacted = redact_json_value(parsed, false, &mut state, depth)?;
    if !state.changed {
        return Ok(JsonRedactionResult::Unchanged);
    }
    let mut out = String::with_capacity(text.len());
    serialize_json(&redacted, &mut out);
    Ok(JsonRedactionResult::Changed(out))
}

fn sanitize_sensitive_json_line(
    line: &str,
    text_rule: &dyn Fn(&str) -> String,
    p: &Patterns,
) -> Option<String> {
    let trimmed = js_trim(line);
    if !matches!(trimmed.as_bytes().first(), Some(b'[' | b'{' | b'"')) {
        return None;
    }
    match redact_json_text(trimmed, 0, text_rule, p) {
        Err(DepthExceeded) => Some(JSON_DEPTH_EXCEEDED_LINE.to_string()),
        Ok(JsonRedactionResult::Invalid) => None,
        Ok(JsonRedactionResult::Unchanged) => Some(line.to_string()),
        Ok(JsonRedactionResult::Changed(text)) => Some(format!(
            "{}{text}{}",
            leading_js_ws(line),
            trailing_js_ws(line)
        )),
    }
}

fn sanitize_log_lines(chunk: &str, text_rule: &dyn Fn(&str) -> String, p: &Patterns) -> String {
    let without_keys = redact_private_key_blocks_with(chunk, REDACTED_PLACEHOLDER, p);
    let mut out = String::with_capacity(without_keys.len());
    let bytes = without_keys.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' || bytes[i] == b'\n' {
            out.push(bytes[i] as char);
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && bytes[i] != b'\r' && bytes[i] != b'\n' {
            i += 1;
        }
        let line = &without_keys[start..i];
        match sanitize_sensitive_json_line(line, text_rule, p) {
            Some(sanitized) => out.push_str(&sanitized),
            None => out.push_str(&text_rule(line)),
        }
    }
    out
}

/// Port of `redactPrivateKeyBlocks` (`packages/shared/src/feedback-privacy/logRedaction.ts:14`).
pub fn redact_private_key_blocks(text: String, placeholder: String) -> Result<String, String> {
    Ok(redact_private_key_blocks_with(
        &text,
        &placeholder,
        patterns()?,
    ))
}

/// Port of `sanitizeSensitiveLogChunk` (`packages/shared/src/feedback-privacy/logRedaction.ts:407`).
pub fn sanitize_sensitive_log_chunk(chunk: String) -> Result<String, String> {
    let p = patterns()?;
    let rule = |s: &str| sanitize_sensitive_log_content(s, p);
    Ok(sanitize_log_lines(&chunk, &rule, p))
}

/// Port of `redactDiagnosticLogText` (`packages/shared/src/feedback-privacy/logRedaction.ts:438`).
pub fn redact_diagnostic_log_text(text: String) -> Result<String, String> {
    let p = patterns()?;
    let rule = |s: &str| sanitize_diagnostic_text_value(s, p);
    let sanitized = sanitize_log_lines(&text, &rule, p);
    Ok(p.user_path
        .replace_all(&sanitized, "[USER_PATH]")
        .into_owned())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn redacts_private_key_blocks_with_and_without_end() {
        let pem = "a\n-----BEGIN RSA PRIVATE KEY-----\nMIIE\n-----END RSA PRIVATE KEY-----\nb";
        assert_eq!(
            redact_private_key_blocks(pem.to_string(), "[KEY]".to_string()),
            Ok("a\n[KEY]\nb".to_string())
        );
        let truncated = "-----BEGIN PRIVATE KEY-----abc\nkeep me";
        assert_eq!(
            redact_private_key_blocks(truncated.to_string(), "[KEY]".to_string()),
            Ok("[KEY]\nkeep me".to_string())
        );
    }

    #[test]
    fn preserves_token_counts_and_raw_numbers_in_jsonl() {
        let line = r#"{"input_tokens":42,"auto_compact_threshold_tokens":8000,"author":"a","api_key":"sk-secret","big":9007199254740993,"dec":1.50}"#;
        assert_eq!(
            sanitize_sensitive_log_chunk(line.to_string()),
            Ok(r#"{"input_tokens":42,"auto_compact_threshold_tokens":8000,"author":"a","api_key":"***REDACTED***","big":9007199254740993,"dec":1.50}"#.to_string())
        );
    }

    #[test]
    fn handles_key_collisions_and_array_index_order() {
        let line = r#"{"b":1,"2":2,"token":{"***REDACTED***":"a","k1":"b","k2":9}}"#;
        assert_eq!(
            sanitize_sensitive_log_chunk(line.to_string()),
            Ok(r#"{"2":2,"b":1,"token":{"***REDACTED*** (2)":"***REDACTED***","***REDACTED*** (3)":"***REDACTED***","***REDACTED*** (4)":"***REDACTED***"}}"#.to_string())
        );
    }

    #[test]
    fn handles_deep_json_connection_strings_and_user_paths() {
        let deep = format!("{}{}", "[".repeat(260), "]".repeat(260));
        assert_eq!(
            sanitize_sensitive_log_chunk(deep),
            Ok(JSON_DEPTH_EXCEEDED_LINE.to_string())
        );
        let conn = "postgres://admin:P@ss@db.host:5432/app";
        assert_eq!(
            sanitize_sensitive_log_chunk(conn.to_string()),
            Ok("postgres://***REDACTED***:***REDACTED***@db.host:5432/app".to_string())
        );
        let diag = "login password=hunter2 at /Users/alice/app/file.ts";
        assert_eq!(
            redact_diagnostic_log_text(diag.to_string()),
            Ok("login password=***REDACTED*** at [USER_PATH]".to_string())
        );
    }
}
