//! Pure-Rust port of KiroCrew's Crew Mode per-session Gantt timeline projection
//! (`crew_timeline.py` + `tool_row_prefix.py`).
//!
//! Projects transcript rows (`role`, `content`, `ts`, `meta`) into per-session
//! swimlane bars (`turn`, `tool`, `waiting`), point marks (`failed`, `refused`),
//! conductor-to-worker handoff links, redacted labels, and header summaries.

#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, Timelike, Weekday};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

pub const TOOL_CALL: &str = "Tool:";
pub const TOOL_APPROVED: &str = "Approved:";
pub const TOOL_REFUSED: &str = "Refused:";

pub const KIND_TURN: &str = "turn";
pub const KIND_TOOL: &str = "tool";
pub const KIND_WAITING: &str = "waiting";
pub const MARK_FAILED: &str = "failed";
pub const MARK_REFUSED: &str = "refused";

pub const END_RECORDED: &str = "recorded";
pub const END_NEXT_ROW: &str = "next_row";
pub const END_NOW: &str = "now";

/// Facts the transcript does not record, so the timeline lists them instead of drawing them.
pub const GAPS: &[&str] = &[
    "thinking_vs_output",
    "tool_end_time",
    "tool_failure_status",
    "tokens",
    "closed_worker_rows",
    "rows_before_window",
    "served_model_unreported",
];

pub const GAP_SERVED_MODEL: &str = "served_model_unreported";
pub const GAP_CLOSED_NO_RECORD: &str = "closed_worker_rows";

pub const MAX_SEGMENTS_PER_LANE: usize = 400;
pub const LABEL_MAX: usize = 120;
pub const FAILED_LABEL_MAX: usize = 160;
const LABEL_RAW_MAX: usize = 4000;
const ELAPSED_MS_MAX: f64 = 7.0 * 24.0 * 3600.0 * 1000.0;
const HUMAN_TURN_KEY: &str = "human";

const LEADS: &[(&str, ToolRowKind)] = &[
    (TOOL_CALL, ToolRowKind::Call),
    ("\u{1f527}", ToolRowKind::Call),
    (TOOL_APPROVED, ToolRowKind::Approved),
    ("\u{2705}", ToolRowKind::Approved),
    (TOOL_REFUSED, ToolRowKind::Refused),
    ("\u{1f6ab}", ToolRowKind::Refused),
];

const FAILURE_LEADS: &[&str] = &["Error: ", "\u{274c}"];

static SEED_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^\[sent by session (?P<sender>[\w.:\-]+) via session_(?P<via>send|create|broadcast)\]\n\n").ok()
});

static TOOL_NAME_RE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^\S+\s+@[^/\s]+/(?P<name>[\w.\-]+)").ok());

/// Parsed kind of a tool transcript row from its lead prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolRowKind {
    Call,
    Approved,
    Refused,
}

impl ToolRowKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Call => "call",
            Self::Approved => "approved",
            Self::Refused => "refused",
        }
    }

    pub fn lead_word(self) -> &'static str {
        match self {
            Self::Call => TOOL_CALL,
            Self::Approved => TOOL_APPROVED,
            Self::Refused => TOOL_REFUSED,
        }
    }

    pub fn parse(kind: &str) -> Option<Self> {
        match kind {
            "call" => Some(Self::Call),
            "approved" => Some(Self::Approved),
            "refused" => Some(Self::Refused),
            _ => None,
        }
    }
}

/// Timezone-aware timestamp with exact Python 3.12 microsecond and offset semantics.
#[derive(Debug, Clone, Copy)]
pub struct ParsedTimestamp {
    local: NaiveDateTime,
    offset_us: i64,
}

impl ParsedTimestamp {
    pub fn min_utc() -> Self {
        Self {
            local: NaiveDate::from_ymd_opt(1, 1, 1)
                .unwrap_or(NaiveDate::MIN)
                .and_time(NaiveTime::MIN),
            offset_us: 0,
        }
    }

    pub fn from_utc_ymd_hms(
        year: i32,
        month: u32,
        day: u32,
        h: u32,
        m: u32,
        s: u32,
    ) -> Option<Self> {
        if !(1..=9999).contains(&year) {
            return None;
        }
        Some(Self {
            local: NaiveDate::from_ymd_opt(year, month, day)?
                .and_time(NaiveTime::from_hms_opt(h, m, s)?),
            offset_us: 0,
        })
    }

    pub fn utc_us(&self) -> i128 {
        i128::from(self.local.and_utc().timestamp_micros()) - i128::from(self.offset_us)
    }

    pub fn shift_ms(&self, delta_ms: i64) -> Result<Self, String> {
        let shifted = self
            .local
            .checked_add_signed(TimeDelta::milliseconds(delta_ms))
            .ok_or_else(|| "OverflowError: date value out of range".to_string())?;
        if !(1..=9999).contains(&shifted.year()) {
            return Err("OverflowError: date value out of range".to_string());
        }
        Ok(Self {
            local: shifted,
            offset_us: self.offset_us,
        })
    }

    pub fn isoformat(&self) -> String {
        let us = self.local.nanosecond() / 1_000;
        let base = format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            self.local.year(),
            self.local.month(),
            self.local.day(),
            self.local.hour(),
            self.local.minute(),
            self.local.second()
        );
        let mut out = if us != 0 {
            format!("{base}.{us:06}")
        } else {
            base
        };
        if self.offset_us == 0 {
            out.push_str("+00:00");
        } else {
            let sign = if self.offset_us < 0 { '-' } else { '+' };
            let abs_us = self.offset_us.unsigned_abs();
            let total_secs = abs_us / 1_000_000;
            let rem_us = abs_us % 1_000_000;
            let (oh, om, os) = (total_secs / 3600, (total_secs % 3600) / 60, total_secs % 60);
            out.push_str(&format!("{sign}{oh:02}:{om:02}"));
            if os != 0 || rem_us != 0 {
                out.push_str(&format!(":{os:02}"));
                if rem_us != 0 {
                    out.push_str(&format!(".{rem_us:06}"));
                }
            }
        }
        out
    }
}

impl PartialEq for ParsedTimestamp {
    fn eq(&self, other: &Self) -> bool {
        self.utc_us() == other.utc_us()
    }
}
impl Eq for ParsedTimestamp {}
impl PartialOrd for ParsedTimestamp {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for ParsedTimestamp {
    fn cmp(&self, other: &Self) -> Ordering {
        self.utc_us().cmp(&other.utc_us())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineSegment {
    pub kind: String,
    pub start: String,
    pub end: String,
    pub end_bound: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineMark {
    pub kind: String,
    pub ts: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineSeed {
    pub ts: String,
    pub from: String,
    pub via: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineSend {
    pub ts: String,
    pub to: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimelineLane {
    pub segments: Vec<TimelineSegment>,
    pub marks: Vec<TimelineMark>,
    pub seeds: Vec<TimelineSeed>,
    pub sends: Vec<TimelineSend>,
    pub credits: f64,
    pub first_ts: String,
    pub last_ts: String,
    pub dropped_segments: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineHandoff {
    pub from: String,
    pub to: String,
    pub start: String,
    pub end: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimelineSummary {
    pub started: String,
    pub ended: String,
    pub elapsed_ms: i64,
    pub credits: f64,
}

fn py_is_space(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\x1c'..='\x1f')
}

fn py_strip(s: &str) -> &str {
    s.trim_matches(py_is_space)
}

fn take_chars(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

fn casefold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            'ß' | 'ẞ' => out.push_str("ss"),
            'µ' => out.push('μ'),
            'ſ' => out.push('s'),
            'İ' => out.push_str("i\u{0307}"),
            'ς' => out.push('σ'),
            'ﬀ' => out.push_str("ff"),
            'ﬁ' => out.push_str("fi"),
            'ﬂ' => out.push_str("fl"),
            'ﬃ' => out.push_str("ffi"),
            'ﬄ' => out.push_str("ffl"),
            'ﬅ' | 'ﬆ' => out.push_str("st"),
            _ => out.extend(ch.to_lowercase()),
        }
    }
    out
}

fn py_round_4(x: f64) -> f64 {
    if !x.is_finite() || x.abs() >= 1e16 {
        return x;
    }
    let rounded = format!("{x:.4}").parse::<f64>().unwrap_or(x);
    if rounded == 0.0 {
        0.0_f64.copysign(x)
    } else {
        rounded
    }
}

pub(crate) fn py_truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => {
            n.as_i64().is_some_and(|i| i != 0)
                || n.as_u64().is_some_and(|u| u != 0)
                || n.as_f64().is_some_and(|f| f != 0.0)
        }
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(m)) => !m.is_empty(),
    }
}

pub(crate) fn py_str_display(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::String(s) => s.clone(),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(u) = n.as_u64() {
                u.to_string()
            } else if let Some(f) = n.as_f64() {
                if f.fract() == 0.0 && f.is_finite() && f.abs() < 1e16 {
                    format!("{f:.1}")
                } else {
                    format!("{f}")
                }
            } else {
                n.to_string()
            }
        }
        _ => v.to_string(),
    }
}

fn py_or_empty_str(v: Option<&Value>) -> String {
    v.filter(|val| py_truthy(Some(val)))
        .map_or_else(String::new, py_str_display)
}

pub(crate) fn py_iter_values(v: &Value) -> Result<Vec<Value>, String> {
    match v {
        Value::Array(arr) => Ok(arr.clone()),
        Value::Object(m) => Ok(m.keys().map(|k| Value::String(k.clone())).collect()),
        Value::String(s) => Ok(s.chars().map(|c| Value::String(c.to_string())).collect()),
        _ => Err("TypeError: object is not iterable".into()),
    }
}

fn lead_of(text: &str) -> Option<(&'static str, ToolRowKind)> {
    LEADS.iter().copied().find(|(p, _)| text.starts_with(p))
}

/// Builds the content of a tool row of `kind`: its lead word, a space, and `body`.
pub fn tool_row(kind: ToolRowKind, body: &str) -> String {
    format!("{} {body}", kind.lead_word())
}

/// Python-compatible `tool_row(kind, body)` matching exact `KeyError`/`TypeError`.
pub fn tool_row_json(kind: &Value, body: &str) -> Result<String, String> {
    match kind {
        Value::String(s) => ToolRowKind::parse(s)
            .map(|k| tool_row(k, body))
            .ok_or_else(|| format!("KeyError: '{s}'")),
        Value::Array(_) | Value::Object(_) => Err("TypeError: unhashable type".into()),
        _ => Err(format!("KeyError: {}", py_str_display(kind))),
    }
}

/// Determines which tool row kind `text` starts with (word or legacy emoji lead).
pub fn tool_row_kind(text: &str) -> Option<ToolRowKind> {
    lead_of(text).map(|(_, kind)| kind)
}

/// Returns `text` without its tool row lead prefix and following whitespace.
pub fn strip_tool_row_lead(text: &str) -> String {
    match lead_of(text) {
        Some((prefix, _)) => text[prefix.len()..]
            .trim_start_matches(py_is_space)
            .to_string(),
        None => text.to_string(),
    }
}

fn digits(bytes: &[u8]) -> Option<u32> {
    bytes.iter().try_fold(0_u32, |acc, &b| {
        b.is_ascii_digit().then(|| acc * 10 + u32::from(b - b'0'))
    })
}

fn parse_iso_date(b: &[u8]) -> Option<(NaiveDate, usize)> {
    if b.len() < 7 {
        return None;
    }
    let year = digits(&b[0..4])? as i32;
    if !(1..=9999).contains(&year) {
        return None;
    }
    if b[4] == b'-' && b.get(5) == Some(&b'W') {
        let week = digits(b.get(6..8)?)?;
        let (dow, end) = if b.get(8) == Some(&b'-') && b.get(9).is_some_and(u8::is_ascii_digit) {
            (u32::from(b[9] - b'0'), 10)
        } else {
            (1, 8)
        };
        let wd = Weekday::try_from((dow.checked_sub(1)?) as u8).ok()?;
        let d = NaiveDate::from_isoywd_opt(year, week, wd)?;
        return (1..=9999).contains(&d.year()).then_some((d, end));
    }
    if b[4] == b'W' {
        let week = digits(b.get(5..7)?)?;
        let (dow, end) = if b.get(7).is_some_and(u8::is_ascii_digit) {
            (u32::from(b[7] - b'0'), 8)
        } else {
            (1, 7)
        };
        let wd = Weekday::try_from((dow.checked_sub(1)?) as u8).ok()?;
        let d = NaiveDate::from_isoywd_opt(year, week, wd)?;
        return (1..=9999).contains(&d.year()).then_some((d, end));
    }
    let (m, d, end) = if b[4] == b'-' {
        if b.len() < 10 || b[7] != b'-' {
            return None;
        }
        (digits(&b[5..7])?, digits(&b[8..10])?, 10)
    } else {
        (digits(b.get(4..6)?)?, digits(b.get(6..8)?)?, 8)
    };
    Some((NaiveDate::from_ymd_opt(year, m, d)?, end))
}

fn parse_hms_and_frac(b: &[u8], pos: &mut usize) -> Option<(u32, u32, u32, u32)> {
    let hh = digits(b.get(*pos..*pos + 2)?)?;
    if hh >= 24 {
        return None;
    }
    *pos += 2;
    let (mut mm, mut ss, mut us) = (0, 0, 0);
    if *pos < b.len() && (b[*pos] == b':' || b[*pos].is_ascii_digit()) {
        let ext = b[*pos] == b':';
        if ext {
            *pos += 1;
        }
        mm = digits(b.get(*pos..*pos + 2)?)?;
        if mm >= 60 {
            return None;
        }
        *pos += 2;
        if *pos < b.len() && (b[*pos] == b':' || b[*pos].is_ascii_digit()) {
            if ext {
                if b[*pos] != b':' {
                    return None;
                }
                *pos += 1;
            } else if b[*pos] == b':' {
                return None;
            }
            ss = digits(b.get(*pos..*pos + 2)?)?;
            if ss >= 60 {
                return None;
            }
            *pos += 2;
        }
    }
    if matches!(b.get(*pos), Some(b'.' | b',')) {
        *pos += 1;
        let start = *pos;
        while *pos < b.len() && b[*pos].is_ascii_digit() {
            *pos += 1;
        }
        let mut scale = 100_000_u32;
        for &d in b[start..*pos].iter().take(6) {
            us += u32::from(d - b'0') * scale;
            scale /= 10;
        }
    }
    Some((hh, mm, ss, us))
}

/// Parses an aware ISO-8601 timestamp matching `crew_timeline.parse_ts`.
pub fn parse_ts(value: &str) -> Option<ParsedTimestamp> {
    if value.is_empty() {
        return None;
    }
    let normalized = value.replace('Z', "+00:00");
    let (date, date_end) = parse_iso_date(normalized.as_bytes())?;
    let rest = &normalized[date_end..];
    let sep = rest.chars().next()?;
    let tb = &rest.as_bytes()[sep.len_utf8()..];
    let mut pos = 0;
    let (hh, mm, ss, us) = parse_hms_and_frac(tb, &mut pos)?;
    let tz = tb.get(pos..)?;
    if tz.is_empty() {
        return None;
    }
    let offset_us = if tz == b"Z" {
        0
    } else {
        let sign: i64 = match tz[0] {
            b'+' => 1,
            b'-' => -1,
            _ => return None,
        };
        let mut tpos = 1;
        let (oh, om, os, ous) = parse_hms_and_frac(tz, &mut tpos)?;
        if tpos != tz.len() {
            return None;
        }
        let mag = (i64::from(oh) * 3600 + i64::from(om) * 60 + i64::from(os)) * 1_000_000
            + i64::from(ous);
        if mag >= 24 * 3600 * 1_000_000 {
            return None;
        }
        sign * mag
    };
    let time = NaiveTime::from_hms_micro_opt(hh, mm, ss, us)?;
    Some(ParsedTimestamp {
        local: date.and_time(time),
        offset_us,
    })
}

pub fn parse_ts_value(value: &Value) -> Option<ParsedTimestamp> {
    value.as_str().and_then(parse_ts)
}

pub fn parse_ts_iso(value: &Value) -> Option<String> {
    parse_ts_value(value).map(|dt| dt.isoformat())
}

fn instant_of(iso: &str) -> ParsedTimestamp {
    parse_ts(iso).unwrap_or_else(ParsedTimestamp::min_utc)
}

fn row_meta(row: &Map<String, Value>) -> Option<&Map<String, Value>> {
    row.get("meta").and_then(Value::as_object)
}

fn row_content(row: &Map<String, Value>) -> &str {
    row.get("content").and_then(Value::as_str).unwrap_or("")
}

fn tool_name_map(row: &Map<String, Value>) -> String {
    if let Some(named) = row_meta(row)
        .and_then(|m| m.get("tool_name"))
        .and_then(Value::as_str)
        && !named.is_empty()
    {
        return named.to_string();
    }
    TOOL_NAME_RE
        .as_ref()
        .and_then(|re| re.captures(row_content(row)))
        .and_then(|c| c.name("name"))
        .map_or_else(String::new, |m| m.as_str().to_string())
}

pub fn tool_name(row: &Value) -> String {
    row.as_object().map_or_else(String::new, tool_name_map)
}

pub fn tool_name_json(row: &Value) -> Result<String, String> {
    let map = row
        .as_object()
        .ok_or_else(|| "AttributeError: object has no attribute 'get'".to_string())?;
    Ok(tool_name_map(map))
}

fn tool_label(row: &Map<String, Value>) -> String {
    take_chars(
        py_strip(&strip_tool_row_lead(row_content(row))),
        LABEL_RAW_MAX,
    )
}

fn tool_arg(row: &Map<String, Value>, name: &str) -> String {
    let Some(raw) = row_meta(row)
        .and_then(|m| m.get("input"))
        .and_then(Value::as_str)
    else {
        return String::new();
    };
    let Ok(Value::Object(parsed)) = serde_json::from_str::<Value>(raw) else {
        return String::new();
    };
    let args = parsed
        .get("arguments")
        .and_then(Value::as_object)
        .unwrap_or(&parsed);
    args.get(name)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

pub fn send_target(row: &Value) -> String {
    row.as_object()
        .map_or_else(String::new, |m| tool_arg(m, "target"))
}

pub fn send_target_json(row: &Value) -> Result<String, String> {
    let map = row
        .as_object()
        .ok_or_else(|| "AttributeError: object has no attribute 'get'".to_string())?;
    Ok(tool_arg(map, "target"))
}

fn is_failure(row: &Map<String, Value>) -> bool {
    row.get("role").and_then(Value::as_str) == Some("error")
        || FAILURE_LEADS
            .iter()
            .any(|lead| row_content(row).starts_with(lead))
}

fn extract_f64_non_bool(v: &Value) -> Option<f64> {
    match v {
        Value::Bool(_) => None,
        Value::Number(n) => n.as_f64(),
        Value::Object(m) if m.len() == 1 => {
            if let Some(Value::String(s)) = m.get("$float") {
                match s.as_str() {
                    "inf" | "Infinity" => Some(f64::INFINITY),
                    "-inf" | "-Infinity" => Some(f64::NEG_INFINITY),
                    "nan" | "NaN" => Some(f64::NAN),
                    _ => None,
                }
            } else {
                m.get("$int")
                    .and_then(Value::as_str)
                    .and_then(|s| s.parse().ok())
            }
        }
        _ => None,
    }
}

fn row_credits(row: &Map<String, Value>) -> f64 {
    row_meta(row)
        .and_then(|m| m.get("turn_stats"))
        .and_then(Value::as_object)
        .and_then(|s| s.get("credits"))
        .and_then(extract_f64_non_bool)
        .filter(|&f| f > 0.0)
        .unwrap_or(0.0)
}

fn row_elapsed_ms(row: &Map<String, Value>) -> Option<i64> {
    let f = row_meta(row)?
        .get("turn_stats")?
        .as_object()?
        .get("elapsed_ms")
        .and_then(extract_f64_non_bool)?;
    (f.is_finite() && (0.0..=ELAPSED_MS_MAX).contains(&f)).then_some(f.trunc() as i64)
}

fn make_bar(
    kind: &str,
    start: ParsedTimestamp,
    end: ParsedTimestamp,
    bound: &str,
    label: String,
) -> Value {
    let end = if end < start { start } else { end };
    json!({"kind": kind, "start": start.isoformat(), "end": end.isoformat(), "end_bound": bound, "label": label})
}

/// Projects one session's transcript `rows` into swimlane bars, marks, seeds, and sends.
pub fn derive_lane(
    rows: &[Value],
    now: ParsedTimestamp,
    running: bool,
    waiting_now: bool,
) -> Result<Value, String> {
    let mut timed: Vec<(ParsedTimestamp, &Map<String, Value>)> = rows
        .iter()
        .filter_map(|row| {
            let map = row.as_object()?;
            let ts = map.get("ts").and_then(parse_ts_value)?;
            py_truthy(map.get("role")).then_some((ts, map))
        })
        .collect();
    timed.sort_by_key(|(ts, _)| *ts);
    let open_end = (running || waiting_now).then_some(now);

    let mut tcids = Vec::with_capacity(timed.len());
    let mut by_tcid: HashMap<String, Vec<usize>> = HashMap::new();
    for (pos, (_, row)) in timed.iter().enumerate() {
        let key = row_meta(row)
            .and_then(|m| m.get("tool_call_id"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if !key.is_empty() {
            by_tcid.entry(key.clone()).or_default().push(pos);
        }
        tcids.push(key);
    }

    let bounded = |index: usize, skip_tcid: &str| -> Option<(ParsedTimestamp, &'static str)> {
        for pos in (index + 1)..timed.len() {
            if !skip_tcid.is_empty() && tcids[pos] == skip_tcid {
                continue;
            }
            return Some((timed[pos].0, END_NEXT_ROW));
        }
        open_end.map(|end| (end, END_NOW))
    };

    let (mut bars, mut marks, mut seeds, mut sends) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut credits = 0.0_f64;
    let mut turn_open_at: Option<ParsedTimestamp> = None;
    let mut seen_tcids: HashSet<String> = HashSet::new();
    let mut last_at: Option<ParsedTimestamp> = timed.last().map(|(ts, _)| *ts);

    for (index, &(ts, row)) in timed.iter().enumerate() {
        let role = row.get("role").and_then(Value::as_str);
        if matches!(role, Some("user" | "steer")) {
            let is_human = row_meta(row).is_some_and(|m| py_truthy(m.get(HUMAN_TURN_KEY)));
            if !is_human
                && let Some(caps) = SEED_RE
                    .as_ref()
                    .and_then(|re| re.captures(row_content(row)))
                && let (Some(sender), Some(via)) = (caps.name("sender"), caps.name("via"))
            {
                seeds.push(
                    json!({"ts": ts.isoformat(), "from": sender.as_str(), "via": via.as_str()}),
                );
            }
            if turn_open_at.is_none() && role == Some("user") {
                turn_open_at = Some(ts);
            }
            continue;
        }
        if role == Some("assistant") {
            if let Some(elapsed) = row_elapsed_ms(row) {
                credits += row_credits(row);
                let turn_end = match turn_open_at {
                    None => ts,
                    Some(open) => {
                        let open_plus = open.shift_ms(elapsed)?;
                        if open_plus > ts { open_plus } else { ts }
                    }
                };
                bars.push(make_bar(
                    KIND_TURN,
                    turn_end.shift_ms(-elapsed)?,
                    turn_end,
                    END_RECORDED,
                    String::new(),
                ));
                if last_at.is_none_or(|prev| turn_end > prev) {
                    last_at = Some(turn_end);
                }
                turn_open_at = None;
            }
            continue;
        }
        if is_failure(row) {
            marks.push(json!({"kind": MARK_FAILED, "ts": ts.isoformat(), "label": take_chars(row_content(row), LABEL_RAW_MAX)}));
            if role == Some("error") {
                turn_open_at = None;
            }
            continue;
        }
        if role == Some("permission") {
            if let Some((end_ts, bound)) = bounded(index, "") {
                bars.push(make_bar(
                    KIND_WAITING,
                    ts,
                    end_ts,
                    bound,
                    take_chars(row_content(row), LABEL_RAW_MAX),
                ));
            }
            continue;
        }
        if role != Some("tool") {
            continue;
        }

        let tcid = &tcids[index];
        let name = tool_name_map(row);
        let row_kind = tool_row_kind(row_content(row));
        if row_kind == Some(ToolRowKind::Refused) {
            marks.push(
                json!({"kind": MARK_REFUSED, "ts": ts.isoformat(), "label": tool_label(row)}),
            );
            continue;
        }
        if !tcid.is_empty() && !seen_tcids.insert(tcid.clone()) {
            continue;
        }
        if name == "session_send" {
            let target = tool_arg(row, "target");
            if !target.is_empty() {
                sends.push(json!({"ts": ts.isoformat(), "to": target}));
            }
        } else if name == "session_create" {
            sends
                .push(json!({"ts": ts.isoformat(), "to": tool_arg(row, "title"), "via": "create"}));
        } else if name == "work_dispatch" {
            let st = tool_arg(row, "session_title");
            let title = if st.is_empty() {
                tool_arg(row, "title")
            } else {
                st
            };
            sends.push(json!({"ts": ts.isoformat(), "to": title, "via": "dispatch"}));
        }

        let mut approved = None;
        let mut end_index = index;
        if !tcid.is_empty()
            && row_kind == Some(ToolRowKind::Call)
            && let Some(&later) = by_tcid
                .get(tcid)
                .and_then(|v| v.iter().find(|&&j| j > index))
            && tool_row_kind(row_content(timed[later].1)) == Some(ToolRowKind::Approved)
        {
            approved = Some(timed[later].0);
            end_index = later;
        }
        let mut start = ts;
        if let Some(app_ts) = approved
            && app_ts > ts
        {
            bars.push(make_bar(
                KIND_WAITING,
                ts,
                app_ts,
                END_RECORDED,
                tool_label(row),
            ));
            start = app_ts;
        }
        let kind = if name == "ask_question" {
            KIND_WAITING
        } else {
            KIND_TOOL
        };
        let (end_ts, bound) = bounded(end_index, tcid).unwrap_or((start, END_NEXT_ROW));
        bars.push(make_bar(kind, start, end_ts, bound, tool_label(row)));
    }

    if let (Some(open), Some(end)) = (turn_open_at, open_end) {
        bars.push(make_bar(KIND_TURN, open, end, END_NOW, String::new()));
    }
    bars.sort_by_key(|bar| instant_of(bar.get("start").and_then(Value::as_str).unwrap_or("")));
    let dropped = bars.len().saturating_sub(MAX_SEGMENTS_PER_LANE);
    if dropped > 0 {
        bars.drain(0..dropped);
    }
    if marks.len() > MAX_SEGMENTS_PER_LANE {
        marks.drain(0..(marks.len() - MAX_SEGMENTS_PER_LANE));
    }

    Ok(json!({
        "segments": bars,
        "marks": marks,
        "seeds": seeds,
        "sends": sends,
        "credits": py_round_4(credits),
        "first_ts": timed.first().map_or_else(String::new, |(ts, _)| ts.isoformat()),
        "last_ts": last_at.map_or_else(String::new, |ts| ts.isoformat()),
        "dropped_segments": dropped,
    }))
}

pub fn derive_lane_typed(
    rows: &[Value],
    now: ParsedTimestamp,
    running: bool,
    waiting_now: bool,
) -> Result<TimelineLane, String> {
    serde_json::from_value(derive_lane(rows, now, running, waiting_now)?)
        .map_err(|e| format!("ValueError: {e}"))
}

fn lane_key_hashable(v: &Value) -> Result<String, String> {
    match v {
        Value::Array(_) | Value::Object(_) => Err("TypeError: unhashable type".into()),
        Value::String(s) => Ok(format!("s:{s}")),
        Value::Null => Ok("n:null".into()),
        Value::Bool(b) => Ok(format!("i:{}", i64::from(*b))),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(format!("i:{i}"))
            } else if let Some(u) = n.as_u64() {
                Ok(format!("u:{u}"))
            } else if let Some(f) = n.as_f64() {
                if f.fract() == 0.0
                    && f.is_finite()
                    && (i64::MIN as f64..=i64::MAX as f64).contains(&f)
                {
                    Ok(format!("i:{}", f as i64))
                } else {
                    Ok(format!("f:{}", f.to_bits()))
                }
            } else {
                Ok(format!("f:{n}"))
            }
        }
    }
}

/// Computes conductor-to-worker handoff links across `lanes` where both ends are recorded.
pub fn handoffs(lanes: &Value) -> Result<Vec<Value>, String> {
    let lane_slice = py_iter_values(lanes)?;
    let mut by_key: HashMap<String, &Map<String, Value>> = HashMap::new();
    let mut lane_maps = Vec::with_capacity(lane_slice.len());
    for lane in &lane_slice {
        let map = lane
            .as_object()
            .ok_or_else(|| "TypeError: lane indices must be integers".to_string())?;
        let key_val = map
            .get("key")
            .ok_or_else(|| "KeyError: 'key'".to_string())?;
        by_key.insert(lane_key_hashable(key_val)?, map);
        lane_maps.push(map);
    }

    let mut titles: HashMap<String, usize> = HashMap::new();
    for map in &lane_maps {
        let title = casefold(py_strip(&py_or_empty_str(map.get("title"))));
        if !title.is_empty() {
            *titles.entry(title).or_insert(0) += 1;
        }
    }

    let matches = |send: &Map<String, Value>, lane: &Map<String, Value>, by_create: bool| -> bool {
        let via = send.get("via").and_then(Value::as_str);
        let title = casefold(py_strip(&py_or_empty_str(lane.get("title"))));
        let wanted = casefold(py_strip(&py_or_empty_str(send.get("to"))));
        if by_create {
            return via != Some("dispatch") && (wanted.is_empty() || wanted == title);
        }
        if via == Some("dispatch") {
            return !wanted.is_empty() && wanted == title && titles.get(&title).copied() == Some(1);
        }
        if via == Some("create") {
            return false;
        }
        let Some(Value::String(t)) = send.get("to") else {
            return false;
        };
        if t.is_empty() {
            return false;
        }
        let key = lane.get("key").map_or_else(String::new, py_str_display);
        if t == &key || t == &format!("dashboard_{key}") {
            return true;
        }
        let wt = casefold(py_strip(t));
        !wt.is_empty() && wt == title && titles.get(&title).copied() == Some(1)
    };

    let mut out = Vec::new();
    for &lane in &lane_maps {
        let seeds_vec = match lane.get("seeds") {
            None => Vec::new(),
            Some(v) => py_iter_values(v)?,
        };
        for seed in &seeds_vec {
            let sm = seed
                .as_object()
                .ok_or_else(|| "AttributeError: object has no attribute 'get'".to_string())?;
            let from_val = sm
                .get("from")
                .cloned()
                .unwrap_or_else(|| Value::String(String::new()));
            let Some(&sender) = by_key.get(&lane_key_hashable(&from_val)?) else {
                continue;
            };
            let Some(landed) = sm.get("ts").and_then(parse_ts_value) else {
                continue;
            };
            let by_create = sm.get("via").and_then(Value::as_str) == Some("create");
            let sends_vec = match sender.get("sends") {
                None => Vec::new(),
                Some(v) => py_iter_values(v)?,
            };
            let mut max_left: Option<ParsedTimestamp> = None;
            for send in &sends_vec {
                let send_map = send
                    .as_object()
                    .ok_or_else(|| "AttributeError: object has no attribute 'get'".to_string())?;
                if matches(send_map, lane, by_create)
                    && let Some(ts) = send_map.get("ts").and_then(parse_ts_value)
                    && ts <= landed
                    && max_left.is_none_or(|prev| ts > prev)
                {
                    max_left = Some(ts);
                }
            }
            if let Some(left_ts) = max_left {
                out.push(json!({
                    "from": sender.get("key").cloned().unwrap_or(Value::Null),
                    "to": lane.get("key").cloned().unwrap_or(Value::Null),
                    "start": left_ts.isoformat(),
                    "end": landed.isoformat(),
                }));
            }
        }
    }
    out.sort_by_key(|link| instant_of(link.get("start").and_then(Value::as_str).unwrap_or("")));
    Ok(out)
}

/// Redacts and truncates every segment and mark `label` in `lane` in place.
pub fn redact_labels<F>(lane: &mut Value, mut redact: F) -> Result<(), String>
where
    F: FnMut(&str) -> String,
{
    let map = lane
        .as_object_mut()
        .ok_or_else(|| "AttributeError: object has no attribute 'get'".to_string())?;
    for field in ["segments", "marks"] {
        match map.get_mut(field) {
            None => {}
            Some(Value::Array(items)) => {
                for item in items {
                    let im = item.as_object_mut().ok_or_else(|| {
                        "AttributeError: object has no attribute 'get'".to_string()
                    })?;
                    let is_failed = im.get("kind").and_then(Value::as_str) == Some(MARK_FAILED);
                    if let Some(Value::String(label)) = im.get("label")
                        && !label.is_empty()
                    {
                        let limit = if is_failed {
                            FAILED_LABEL_MAX
                        } else {
                            LABEL_MAX
                        };
                        let redacted = redact(label);
                        im.insert("label".into(), Value::String(take_chars(&redacted, limit)));
                    }
                }
            }
            Some(Value::Object(m)) if m.is_empty() => {}
            Some(Value::String(s)) if s.is_empty() => {}
            Some(Value::Object(_) | Value::String(_)) => {
                return Err("AttributeError: 'str' object has no attribute 'get'".into());
            }
            Some(_) => return Err("TypeError: value is not iterable".into()),
        }
    }
    Ok(())
}

pub fn redact_labels_token(mut lane: Value, token_to_redact: &str) -> Result<Value, String> {
    redact_labels(&mut lane, |text| {
        if token_to_redact.is_empty() {
            text.to_string()
        } else {
            text.replace(token_to_redact, "[REDACTED]")
        }
    })?;
    Ok(lane)
}

fn py_float(v: &Value) -> Result<f64, String> {
    match v {
        Value::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
        Value::Number(n) => n
            .as_f64()
            .ok_or_else(|| "OverflowError: int too large to convert to float".into()),
        Value::String(s) => {
            let trimmed = py_strip(s);
            match trimmed.to_ascii_lowercase().as_str() {
                "inf" | "+inf" | "infinity" | "+infinity" => Ok(f64::INFINITY),
                "-inf" | "-infinity" => Ok(f64::NEG_INFINITY),
                "nan" | "+nan" | "-nan" => Ok(f64::NAN),
                _ => trimmed
                    .replace('_', "")
                    .parse::<f64>()
                    .map_err(|_| format!("ValueError: could not convert string to float: '{s}'")),
            }
        }
        Value::Object(m) if m.len() == 1 => {
            if let Some(Value::String(s)) = m.get("$float") {
                match s.as_str() {
                    "inf" | "Infinity" => Ok(f64::INFINITY),
                    "-inf" | "-Infinity" => Ok(f64::NEG_INFINITY),
                    "nan" | "NaN" => Ok(f64::NAN),
                    _ => {
                        Err("TypeError: float() argument must be a string or a real number".into())
                    }
                }
            } else if let Some(Value::String(s)) = m.get("$int") {
                s.parse::<f64>()
                    .map_err(|_| "OverflowError: int too large to convert to float".into())
            } else {
                Err("TypeError: float() argument must be a string or a real number".into())
            }
        }
        _ => Err("TypeError: float() argument must be a string or a real number".into()),
    }
}

/// Computes the timeline header summary across all `lanes`.
pub fn summarize(lanes: &Value, now: ParsedTimestamp, live: bool) -> Result<Value, String> {
    let lane_slice = py_iter_values(lanes)?;
    let (mut started, mut latest) = (None, None);
    let mut lane_maps = Vec::with_capacity(lane_slice.len());
    for lane in &lane_slice {
        let map = lane
            .as_object()
            .ok_or_else(|| "AttributeError: object has no attribute 'get'".to_string())?;
        lane_maps.push(map);
        if let Some(ts) = map.get("first_ts").and_then(parse_ts_value)
            && started.is_none_or(|prev| ts < prev)
        {
            started = Some(ts);
        }
    }
    for &map in &lane_maps {
        if let Some(ts) = map.get("last_ts").and_then(parse_ts_value)
            && latest.is_none_or(|prev| ts > prev)
        {
            latest = Some(ts);
        }
    }
    let ended = if live { Some(now) } else { latest };
    let elapsed_ms = match (started, ended) {
        (Some(s), Some(e)) if e >= s => {
            (((e.utc_us() - s.utc_us()) as f64) / 1_000_000.0 * 1000.0).trunc() as i64
        }
        _ => 0,
    };
    let mut total_credits = 0.0_f64;
    for &map in &lane_maps {
        if let Some(v) = map.get("credits").filter(|v| py_truthy(Some(v))) {
            total_credits += py_float(v)?;
        }
    }
    let credits_val = if lane_maps.is_empty() {
        json!(0_i64)
    } else {
        json!(py_round_4(total_credits))
    };
    Ok(json!({
        "started": started.map_or_else(String::new, |ts| ts.isoformat()),
        "ended": ended.map_or_else(String::new, |ts| ts.isoformat()),
        "elapsed_ms": elapsed_ms,
        "credits": credits_val,
    }))
}

pub fn summarize_typed(
    lanes: &[Value],
    now: ParsedTimestamp,
    live: bool,
) -> Result<TimelineSummary, String> {
    serde_json::from_value(summarize(&Value::Array(lanes.to_vec()), now, live)?)
        .map_err(|e| format!("ValueError: {e}"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn tool_row_prefix_roundtrip_and_legacy_glyphs() {
        assert_eq!(
            tool_row(ToolRowKind::Call, "@srv/bash ls"),
            "Tool: @srv/bash ls"
        );
        assert_eq!(tool_row_kind("Tool: @srv/bash ls"), Some(ToolRowKind::Call));
        assert_eq!(
            tool_row_kind("\u{1f527} @srv/bash ls"),
            Some(ToolRowKind::Call)
        );
        assert_eq!(
            tool_row_kind("Approved: @srv/bash ls"),
            Some(ToolRowKind::Approved)
        );
        assert_eq!(
            tool_row_kind("\u{2705} @srv/bash ls"),
            Some(ToolRowKind::Approved)
        );
        assert_eq!(
            tool_row_kind("Refused: @srv/bash rm"),
            Some(ToolRowKind::Refused)
        );
        assert_eq!(
            tool_row_kind("\u{1f6ab} @srv/bash rm"),
            Some(ToolRowKind::Refused)
        );
        assert_eq!(tool_row_kind("plain"), None);
        assert_eq!(strip_tool_row_lead("Tool:   @srv/bash ls"), "@srv/bash ls");
        assert_eq!(strip_tool_row_lead("plain"), "plain");
    }

    #[test]
    fn parse_ts_handles_multi_offset_and_rejects_naive() {
        let z = parse_ts("2026-05-01T10:00:00Z").unwrap();
        let plus2 = parse_ts("2026-05-01T12:00:00+02:00").unwrap();
        assert_eq!(z, plus2);
        assert_eq!(z.isoformat(), "2026-05-01T10:00:00+00:00");
        assert_eq!(plus2.isoformat(), "2026-05-01T12:00:00+02:00");
        assert!(parse_ts("2026-05-01T10:00:00").is_none());
        assert!(parse_ts("2026-05-01Z").is_none());
        assert_eq!(
            parse_ts("2026-05-01T10:00:00.1234569Z")
                .unwrap()
                .isoformat(),
            "2026-05-01T10:00:00.123456+00:00"
        );
    }

    #[test]
    fn derive_lane_projects_bars_marks_and_caps_at_400() {
        let now = parse_ts("2026-05-01T10:02:00Z").unwrap();
        let rows = vec![
            json!({"role": "user", "ts": "2026-05-01T12:00:00+02:00", "content": "[sent by session root via session_create]\n\nhi"}),
            json!({"role": "tool", "ts": "2026-05-01T10:00:05Z", "content": "Tool: @s/bash ls", "meta": {"tool_call_id": "t1"}}),
            json!({"role": "tool", "ts": "2026-05-01T10:00:08Z", "content": "Approved: @s/bash ls", "meta": {"tool_call_id": "t1"}}),
            json!({"role": "tool", "ts": "2026-05-01T10:00:10Z", "content": "Refused: @s/bash rm", "meta": {"tool_call_id": "t2"}}),
            json!({"role": "tool", "ts": "2026-05-01T10:00:12Z", "content": "Tool: @s/ask_question Q", "meta": {"tool_call_id": "t3"}}),
            json!({"role": "assistant", "ts": "2026-05-01T10:00:20Z", "content": "ok", "meta": {"turn_stats": {"elapsed_ms": 20000, "credits": 0.5}}}),
        ];
        let lane = derive_lane_typed(&rows, now, false, false).unwrap();
        assert_eq!(lane.seeds.len(), 1);
        assert_eq!(lane.marks.len(), 1);
        assert_eq!(lane.marks[0].kind, MARK_REFUSED);
        assert_eq!(lane.segments.len(), 4);
        assert_eq!(lane.credits, 0.5);
        assert_eq!(lane.dropped_segments, 0);

        let mut many = Vec::new();
        for i in 0..410_i64 {
            let t = now.shift_ms(i * 1000).unwrap().isoformat();
            many.push(json!({"role": "tool", "ts": t, "content": format!("Tool: @s/t{i}"), "meta": {"tool_call_id": format!("c{i}")}}));
        }
        let capped =
            derive_lane_typed(&many, now.shift_ms(500_000).unwrap(), false, false).unwrap();
        assert_eq!(capped.segments.len(), MAX_SEGMENTS_PER_LANE);
        assert_eq!(capped.dropped_segments, 10);
    }

    #[test]
    fn redact_labels_redacts_before_truncation() {
        let secret = "SECRET_ABC";
        let mut lane = json!({
            "segments": [{"kind": "tool", "label": format!("{}{secret}tail", "a".repeat(115))}],
            "marks": [{"kind": "failed", "label": format!("{}{secret}tail", "e".repeat(155))}],
        });
        redact_labels(&mut lane, |s| s.replace(secret, "[X]")).unwrap();
        let seg_lbl = lane["segments"][0]["label"].as_str().unwrap();
        let mark_lbl = lane["marks"][0]["label"].as_str().unwrap();
        assert!(!seg_lbl.contains("SECRET"));
        assert_eq!(seg_lbl.chars().count(), LABEL_MAX);
        assert!(!mark_lbl.contains("SECRET"));
        assert_eq!(mark_lbl.chars().count(), FAILED_LABEL_MAX);
    }

    #[test]
    fn handoffs_and_summarize_match_multi_offset_semantics() {
        let lanes = json!([
            {
                "key": "root",
                "title": "Root",
                "first_ts": "2026-05-01T12:00:00+02:00",
                "last_ts": "2026-05-01T12:01:00+02:00",
                "credits": 1.25,
                "sends": [{"ts": "2026-05-01T10:00:10Z", "to": "dashboard_w1"}],
                "seeds": []
            },
            {
                "key": "w1",
                "title": "Worker",
                "first_ts": "2026-05-01T10:00:12Z",
                "last_ts": "2026-05-01T10:02:00Z",
                "credits": 0.75,
                "sends": [],
                "seeds": [{"ts": "2026-05-01T12:00:12+02:00", "from": "root", "via": "send"}]
            }
        ]);
        let links = handoffs(&lanes).unwrap();
        assert_eq!(links.len(), 1);
        assert_eq!(links[0]["from"], "root");
        assert_eq!(links[0]["to"], "w1");
        let now = parse_ts("2026-05-01T10:05:00Z").unwrap();
        let sum = summarize(&lanes, now, false).unwrap();
        assert_eq!(sum["elapsed_ms"], 120_000);
        assert_eq!(sum["credits"], 2.0);
    }
}
