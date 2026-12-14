//! Pure-Rust port of DeepSeek Harness time & recurrence utilities
//! (`instant`, `duration`, `recurrence`, `cron`, `rrule`, and IANA time zones).

#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};

use crate::js;

/// Inclusive lower epoch-millisecond bound of a four-digit-year RFC 3339 UTC instant (`0001-01-01T00:00:00.000Z`).
pub const MIN_FOUR_DIGIT_YEAR_MS: i64 = days_from_civil(1, 1, 1) * DAY_MS;

/// Inclusive upper epoch-millisecond bound of a four-digit-year RFC 3339 UTC instant (`9999-12-31T23:59:59.999Z`).
pub const MAX_FOUR_DIGIT_YEAR_MS: i64 = days_from_civil(10_000, 1, 1) * DAY_MS - 1;

/// Gregorian calendar repetition bounds both forward and backward Cron searches.
pub const CRON_SEARCH_HORIZON_YEARS: i64 = 400;

const MAX_SAFE_INT_I64: i64 = (1i64 << 53) - 1;
const MAX_SAFE_INT_F64: f64 = MAX_SAFE_INT_I64 as f64;
const SAFE_INT_BOUND_F64: f64 = (1i64 << 53) as f64;
const DAY_MS: i64 = 86_400_000;
const LAST_RRULE_WALL_MS: i64 = days_from_civil(10_000, 1, 1) * DAY_MS - 1_000;
const MAX_TEMPORAL_EPOCH_MS: i64 = 100_000_000 * DAY_MS;
const MIN_TEMPORAL_EPOCH_MS: i64 = -MAX_TEMPORAL_EPOCH_MS;

// =============================================================================
// Calendar & string helpers
// =============================================================================

fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'..='\u{000D}'
            | '\u{0020}'
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
            | '\u{FEFF}'
    )
}

fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_whitespace)
}

fn js_split_ws(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start: Option<usize> = None;
    for (idx, ch) in s.char_indices() {
        if is_js_whitespace(ch) {
            if let Some(st) = start.take() {
                parts.push(&s[st..idx]);
            }
        } else if start.is_none() {
            start = Some(idx);
        }
    }
    if let Some(st) = start {
        parts.push(&s[st..]);
    }
    parts
}

fn is_leap_year(year: i64) -> bool {
    (year.rem_euclid(4) == 0 && year.rem_euclid(100) != 0) || year.rem_euclid(400) == 0
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

const fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let m = month as i64;
    let d = day as i64;
    let y = if m <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    (y, m as u32, d as u32)
}

/// 0 = Sunday .. 6 = Saturday.
fn sunday_weekday(epoch_days: i64) -> u32 {
    (epoch_days + 4).rem_euclid(7) as u32
}

/// 0 = Monday .. 6 = Sunday (RFC 5545 / Python / rrule).
fn monday_weekday(epoch_days: i64) -> usize {
    (epoch_days + 3).rem_euclid(7) as usize
}

fn utc_ms_from_parts(
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
    millisecond: u32,
) -> i64 {
    let days = days_from_civil(year, month, day);
    let sod_ms = i64::from(hour) * 3_600_000
        + i64::from(minute) * 60_000
        + i64::from(second) * 1_000
        + i64::from(millisecond);
    days * DAY_MS + sod_ms
}

fn utc_parts_from_ms(epoch_ms: i64) -> (i64, u32, u32, u32, u32, u32, u32) {
    let days = epoch_ms.div_euclid(DAY_MS);
    let rem = epoch_ms.rem_euclid(DAY_MS);
    let (y, m, d) = civil_from_days(days);
    let hour = (rem / 3_600_000) as u32;
    let rem = rem % 3_600_000;
    let minute = (rem / 60_000) as u32;
    let rem = rem % 60_000;
    let second = (rem / 1_000) as u32;
    let ms = (rem % 1_000) as u32;
    (y, m, d, hour, minute, second, ms)
}

fn format_iso_utc(epoch_ms: i64) -> String {
    let (y, m, d, h, mi, s, ms) = utc_parts_from_ms(epoch_ms);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}.{ms:03}Z")
}

fn parse_ascii_digits_u32(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() {
        return None;
    }
    let mut acc: u32 = 0;
    for &b in bytes {
        if !b.is_ascii_digit() {
            return None;
        }
        acc = acc.checked_mul(10)?.checked_add(u32::from(b - b'0'))?;
    }
    Some(acc)
}

fn parse_fraction_ms(bytes: &[u8]) -> Option<u32> {
    match bytes.len() {
        1 => Some(parse_ascii_digits_u32(bytes)? * 100),
        2 => Some(parse_ascii_digits_u32(bytes)? * 10),
        3 => parse_ascii_digits_u32(bytes),
        _ => None,
    }
}

fn parse_ascii_u64_safe(text: &str) -> Option<i64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let val = text.parse::<u128>().ok()?;
    if val > MAX_SAFE_INT_I64 as u128 {
        return None;
    }
    Some(val as i64)
}

fn parse_ascii_i64_signed(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let (neg, digits) = match bytes[0] {
        b'+' => (false, &bytes[1..]),
        b'-' => (true, &bytes[1..]),
        _ => (false, bytes),
    };
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let raw = std::str::from_utf8(digits).ok()?.parse::<i128>().ok()?;
    let signed = if neg { -raw } else { raw };
    if signed < -i128::from(MAX_SAFE_INT_I64) || signed > i128::from(MAX_SAFE_INT_I64) {
        return None;
    }
    Some(signed as i64)
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct PlainDate {
    year: i64,
    month: u32,
    day: u32,
}

impl PlainDate {
    fn from_epoch_days(days: i64) -> Self {
        let (year, month, day) = civil_from_days(days);
        Self { year, month, day }
    }

    fn to_epoch_days(self) -> i64 {
        days_from_civil(self.year, self.month, self.day)
    }

    fn add_days(self, delta: i64) -> Self {
        Self::from_epoch_days(self.to_epoch_days() + delta)
    }

    fn next_month_first(self) -> Self {
        if self.month == 12 {
            Self {
                year: self.year + 1,
                month: 1,
                day: 1,
            }
        } else {
            Self {
                year: self.year,
                month: self.month + 1,
                day: 1,
            }
        }
    }

    fn prev_month_last(self) -> Self {
        if self.month == 1 {
            Self {
                year: self.year - 1,
                month: 12,
                day: 31,
            }
        } else {
            let m = self.month - 1;
            Self {
                year: self.year,
                month: m,
                day: days_in_month(self.year, m),
            }
        }
    }

    fn add_years(self, years: i64) -> Self {
        let y = self.year + years;
        let max_d = days_in_month(y, self.month);
        Self {
            year: y,
            month: self.month,
            day: self.day.min(max_d),
        }
    }

    fn cron_weekday(self) -> u32 {
        sunday_weekday(self.to_epoch_days())
    }
}

// =============================================================================
// IANA Time Zone & POSIX DST Engine
// =============================================================================

#[rustfmt::skip]
const TZ_PREFIXES: &[&str] = &[
    "", "Africa", "America", "America/Argentina", "America/Indiana", "America/Kentucky",
    "America/North_Dakota", "Antarctica", "Arctic", "Asia", "Atlantic", "Australia",
    "Brazil", "Canada", "Chile", "Etc", "Europe", "Indian",
    "Mexico", "Pacific", "SystemV", "US",
];

#[derive(Clone, Copy)]
struct DstRule {
    std_off: i32,
    dst_off: i32,
    start_m: u8,
    start_w: u8,
    start_d: u8,
    start_sec: i32,
    end_m: u8,
    end_w: u8,
    end_d: u8,
    end_sec: i32,
    us_pre2007: bool,
}

#[rustfmt::skip]
const DST_RULES: &[DstRule] = &[
    DstRule { std_off: 7200, dst_off: 10800, start_m: 4, start_w: 5, start_d: 5, start_sec: 0, end_m: 10, end_w: 5, end_d: 4, end_sec: 86400, us_pre2007: false },
    DstRule { std_off: 3600, dst_off: 7200, start_m: 3, start_w: 5, start_d: 0, start_sec: 7200, end_m: 10, end_w: 5, end_d: 0, end_sec: 10800, us_pre2007: false },
    DstRule { std_off: -36000, dst_off: -32400, start_m: 3, start_w: 2, start_d: 0, start_sec: 7200, end_m: 11, end_w: 1, end_d: 0, end_sec: 7200, us_pre2007: true },
    DstRule { std_off: -32400, dst_off: -28800, start_m: 3, start_w: 2, start_d: 0, start_sec: 7200, end_m: 11, end_w: 1, end_d: 0, end_sec: 7200, us_pre2007: true },
    DstRule { std_off: -25200, dst_off: -21600, start_m: 3, start_w: 2, start_d: 0, start_sec: 7200, end_m: 11, end_w: 1, end_d: 0, end_sec: 7200, us_pre2007: true },
    DstRule { std_off: -21600, dst_off: -18000, start_m: 3, start_w: 2, start_d: 0, start_sec: 7200, end_m: 11, end_w: 1, end_d: 0, end_sec: 7200, us_pre2007: true },
    DstRule { std_off: -18000, dst_off: -14400, start_m: 3, start_w: 2, start_d: 0, start_sec: 7200, end_m: 11, end_w: 1, end_d: 0, end_sec: 7200, us_pre2007: true },
    DstRule { std_off: -14400, dst_off: -10800, start_m: 3, start_w: 2, start_d: 0, start_sec: 7200, end_m: 11, end_w: 1, end_d: 0, end_sec: 7200, us_pre2007: true },
    DstRule { std_off: -7200, dst_off: -3600, start_m: 3, start_w: 5, start_d: 0, start_sec: -3600, end_m: 10, end_w: 5, end_d: 0, end_sec: 0, us_pre2007: false },
    DstRule { std_off: -18000, dst_off: -14400, start_m: 3, start_w: 2, start_d: 0, start_sec: 0, end_m: 11, end_w: 1, end_d: 0, end_sec: 3600, us_pre2007: false },
    DstRule { std_off: -28800, dst_off: -25200, start_m: 3, start_w: 2, start_d: 0, start_sec: 7200, end_m: 11, end_w: 1, end_d: 0, end_sec: 7200, us_pre2007: true },
    DstRule { std_off: -10800, dst_off: -7200, start_m: 3, start_w: 2, start_d: 0, start_sec: 7200, end_m: 11, end_w: 1, end_d: 0, end_sec: 7200, us_pre2007: true },
    DstRule { std_off: -14400, dst_off: -10800, start_m: 9, start_w: 1, start_d: 6, start_sec: 86400, end_m: 4, end_w: 1, end_d: 6, end_sec: 86400, us_pre2007: false },
    DstRule { std_off: -12600, dst_off: -9000, start_m: 3, start_w: 2, start_d: 0, start_sec: 7200, end_m: 11, end_w: 1, end_d: 0, end_sec: 7200, us_pre2007: true },
    DstRule { std_off: 36000, dst_off: 39600, start_m: 10, start_w: 1, start_d: 0, start_sec: 7200, end_m: 4, end_w: 1, end_d: 0, end_sec: 10800, us_pre2007: false },
    DstRule { std_off: 43200, dst_off: 46800, start_m: 9, start_w: 5, start_d: 0, start_sec: 7200, end_m: 4, end_w: 1, end_d: 0, end_sec: 10800, us_pre2007: false },
    DstRule { std_off: 0, dst_off: 7200, start_m: 3, start_w: 5, start_d: 0, start_sec: 3600, end_m: 10, end_w: 5, end_d: 0, end_sec: 10800, us_pre2007: false },
    DstRule { std_off: 7200, dst_off: 10800, start_m: 3, start_w: 5, start_d: 0, start_sec: 0, end_m: 10, end_w: 5, end_d: 0, end_sec: 0, us_pre2007: false },
    DstRule { std_off: 7200, dst_off: 10800, start_m: 3, start_w: 5, start_d: 0, start_sec: 10800, end_m: 10, end_w: 5, end_d: 0, end_sec: 14400, us_pre2007: false },
    DstRule { std_off: 7200, dst_off: 10800, start_m: 3, start_w: 4, start_d: 4, start_sec: 180000, end_m: 10, end_w: 4, end_d: 4, end_sec: 180000, us_pre2007: false },
    DstRule { std_off: 7200, dst_off: 10800, start_m: 3, start_w: 4, start_d: 4, start_sec: 93600, end_m: 10, end_w: 5, end_d: 0, end_sec: 7200, us_pre2007: false },
    DstRule { std_off: -3600, dst_off: 0, start_m: 3, start_w: 5, start_d: 0, start_sec: 0, end_m: 10, end_w: 5, end_d: 0, end_sec: 3600, us_pre2007: false },
    DstRule { std_off: 0, dst_off: 3600, start_m: 3, start_w: 5, start_d: 0, start_sec: 3600, end_m: 10, end_w: 5, end_d: 0, end_sec: 7200, us_pre2007: false },
    DstRule { std_off: 34200, dst_off: 37800, start_m: 10, start_w: 1, start_d: 0, start_sec: 7200, end_m: 4, end_w: 1, end_d: 0, end_sec: 10800, us_pre2007: false },
    DstRule { std_off: 37800, dst_off: 39600, start_m: 10, start_w: 1, start_d: 0, start_sec: 7200, end_m: 4, end_w: 1, end_d: 0, end_sec: 7200, us_pre2007: false },
    DstRule { std_off: 7200, dst_off: 10800, start_m: 3, start_w: 5, start_d: 0, start_sec: 7200, end_m: 10, end_w: 5, end_d: 0, end_sec: 10800, us_pre2007: false },
    DstRule { std_off: 45900, dst_off: 49500, start_m: 9, start_w: 5, start_d: 0, start_sec: 9900, end_m: 4, end_w: 1, end_d: 0, end_sec: 13500, us_pre2007: false },
    DstRule { std_off: -21600, dst_off: -18000, start_m: 9, start_w: 1, start_d: 6, start_sec: 79200, end_m: 4, end_w: 1, end_d: 6, end_sec: 79200, us_pre2007: false },
    DstRule { std_off: 39600, dst_off: 43200, start_m: 10, start_w: 1, start_d: 0, start_sec: 7200, end_m: 4, end_w: 1, end_d: 0, end_sec: 10800, us_pre2007: false },
    DstRule { std_off: -14400, dst_off: -10800, start_m: 4, start_w: 5, start_d: 0, start_sec: 7200, end_m: 10, end_w: 5, end_d: 0, end_sec: 7200, us_pre2007: false },
    DstRule { std_off: -21600, dst_off: -18000, start_m: 4, start_w: 5, start_d: 0, start_sec: 7200, end_m: 10, end_w: 5, end_d: 0, end_sec: 7200, us_pre2007: false },
    DstRule { std_off: -18000, dst_off: -14400, start_m: 4, start_w: 5, start_d: 0, start_sec: 7200, end_m: 10, end_w: 5, end_d: 0, end_sec: 7200, us_pre2007: false },
    DstRule { std_off: -25200, dst_off: -21600, start_m: 4, start_w: 5, start_d: 0, start_sec: 7200, end_m: 10, end_w: 5, end_d: 0, end_sec: 7200, us_pre2007: false },
    DstRule { std_off: -28800, dst_off: -25200, start_m: 4, start_w: 5, start_d: 0, start_sec: 7200, end_m: 10, end_w: 5, end_d: 0, end_sec: 7200, us_pre2007: false },
    DstRule { std_off: -32400, dst_off: -28800, start_m: 4, start_w: 5, start_d: 0, start_sec: 7200, end_m: 10, end_w: 5, end_d: 0, end_sec: 7200, us_pre2007: false },
];

#[rustfmt::skip]
const MOROCCO_TRANSITIONS: &[(i64, i32)] = &[
    (1587261600, 0), (1590890400, 3600), (1618106400, 0), (1621130400, 3600), (1648346400, 0), (1651975200, 3600),
    (1679191200, 0), (1682215200, 3600), (1710036000, 0), (1713060000, 3600), (1740276000, 0), (1743904800, 3600),
    (1771120800, 0), (1774144800, 3600), (1801965600, 0), (1804989600, 3600), (1832205600, 0), (1835834400, 3600),
    (1863050400, 0), (1866074400, 3600), (1893290400, 0), (1896919200, 3600), (1924135200, 0), (1927159200, 3600),
    (1954980000, 0), (1958004000, 3600), (1985220000, 0), (1988848800, 3600), (2016064800, 0), (2019088800, 3600),
    (2046304800, 0), (2049933600, 3600), (2077149600, 0), (2080778400, 3600), (2107994400, 0), (2111018400, 3600),
    (2138234400, 0), (2141863200, 3600), (2169079200, 0), (2172103200, 3600), (2199924000, 0), (2202948000, 3600),
    (2230164000, 0), (2233792800, 3600), (2261008800, 0), (2264032800, 3600), (2291248800, 0), (2294877600, 3600),
    (2322093600, 0), (2325722400, 3600), (2352938400, 0), (2355962400, 3600), (2383178400, 0), (2386807200, 3600),
    (2414023200, 0), (2417047200, 3600), (2444868000, 0), (2447892000, 3600), (2475108000, 0), (2478736800, 3600),
    (2505952800, 0), (2508976800, 3600), (2536192800, 0), (2539821600, 3600), (2567037600, 0), (2570666400, 3600),
    (2597882400, 0), (2600906400, 3600), (2628122400, 0), (2631751200, 3600), (2658967200, 0), (2661991200, 3600),
    (2689812000, 0), (2692836000, 3600), (2720052000, 0), (2723680800, 3600), (2750896800, 0), (2753920800, 3600),
    (2781136800, 0), (2784765600, 3600), (2811981600, 0), (2815610400, 3600), (2842826400, 0), (2845850400, 3600),
    (2873066400, 0), (2876695200, 3600), (2903911200, 0), (2906935200, 3600), (2934756000, 0), (2937780000, 3600),
    (2964996000, 0), (2968624800, 3600), (2995840800, 0), (2998864800, 3600), (3026080800, 0), (3029709600, 3600),
    (3056925600, 0), (3060554400, 3600), (3087770400, 0), (3090794400, 3600), (3118010400, 0), (3121639200, 3600),
    (3148855200, 0), (3151879200, 3600), (3179700000, 0), (3182724000, 3600), (3209940000, 0), (3213568800, 3600),
    (3240784800, 0), (3243808800, 3600), (3271024800, 0), (3274653600, 3600), (3301869600, 0), (3305498400, 3600),
    (3332714400, 0), (3335738400, 3600), (3362954400, 0), (3366583200, 3600), (3393799200, 0), (3396823200, 3600),
    (3424644000, 0), (3427668000, 3600), (3454884000, 0), (3458512800, 3600), (3485728800, 0), (3488752800, 3600),
    (3515968800, 0), (3519597600, 3600), (3546813600, 0), (3549837600, 3600), (3577658400, 0), (3580682400, 3600),
    (3607898400, 0), (3611527200, 3600), (3638743200, 0), (3641767200, 3600), (3669588000, 0), (3672612000, 3600),
    (3699828000, 0), (3703456800, 3600),
];

#[derive(Clone, Copy)]
struct ZoneEntry {
    prefix: u8,
    loc: &'static str,
    std_off: i32,
    dst_idx: i8,
    lmt_off: i32,
    first_trans: i64,
}

impl ZoneEntry {
    fn canonical_name(self) -> String {
        let p = TZ_PREFIXES[usize::from(self.prefix)];
        if p.is_empty() {
            self.loc.to_owned()
        } else {
            format!("{p}/{}", self.loc)
        }
    }
}

const fn z(
    prefix: u8,
    loc: &'static str,
    std_off: i32,
    dst_idx: i8,
    lmt_off: i32,
    first_trans: i64,
) -> ZoneEntry {
    ZoneEntry {
        prefix,
        loc,
        std_off,
        dst_idx,
        lmt_off,
        first_trans,
    }
}

#[rustfmt::skip]
const ZONES: &[ZoneEntry] = &[
    z(1, "Abidjan", 0, -1, -968, -1830383032), z(1, "Accra", 0, -1, -968, -1830383032),
    z(1, "Addis_Ababa", 10800, -1, 8836, -1946168836), z(1, "Algiers", 3600, -1, 732, -2486592732),
    z(1, "Asmera", 10800, -1, 8836, -1946168836), z(1, "Bamako", 0, -1, -968, -1830383032),
    z(1, "Bangui", 3600, -1, 815, -2035584815), z(1, "Banjul", 0, -1, -968, -1830383032),
    z(1, "Bissau", 0, -1, -3740, -1830380400), z(1, "Blantyre", 7200, -1, 7818, -1924999818),
    z(1, "Brazzaville", 3600, -1, 815, -2035584815), z(1, "Bujumbura", 7200, -1, 7818, -1924999818),
    z(1, "Cairo", 7200, 0, 7509, -2185409109), z(1, "Casablanca", 3600, -2, -1820, -1773012580),
    z(1, "Ceuta", 3600, 1, -1276, -2177452800), z(1, "Conakry", 0, -1, -968, -1830383032),
    z(1, "Dakar", 0, -1, -968, -1830383032), z(1, "Dar_es_Salaam", 10800, -1, 8836, -1946168836),
    z(1, "Djibouti", 10800, -1, 8836, -1946168836), z(1, "Douala", 3600, -1, 815, -2035584815),
    z(1, "El_Aaiun", 3600, -2, -3168, -1136070432), z(1, "Freetown", 0, -1, -968, -1830383032),
    z(1, "Gaborone", 7200, -1, 7818, -1924999818), z(1, "Harare", 7200, -1, 7818, -1924999818),
    z(1, "Johannesburg", 7200, -1, 6720, -2458173120), z(1, "Juba", 7200, -1, 7588, -1230775588),
    z(1, "Kampala", 10800, -1, 8836, -1946168836), z(1, "Khartoum", 7200, -1, 7808, -1230775808),
    z(1, "Kigali", 7200, -1, 7818, -1924999818), z(1, "Kinshasa", 3600, -1, 815, -2035584815),
    z(1, "Lagos", 3600, -1, 815, -2035584815), z(1, "Libreville", 3600, -1, 815, -2035584815),
    z(1, "Lome", 0, -1, -968, -1830383032), z(1, "Luanda", 3600, -1, 815, -2035584815),
    z(1, "Lubumbashi", 7200, -1, 7818, -1924999818), z(1, "Lusaka", 7200, -1, 7818, -1924999818),
    z(1, "Malabo", 3600, -1, 815, -2035584815), z(1, "Maputo", 7200, -1, 7818, -1924999818),
    z(1, "Maseru", 7200, -1, 6720, -2458173120), z(1, "Mbabane", 7200, -1, 6720, -2458173120),
    z(1, "Mogadishu", 10800, -1, 8836, -1946168836), z(1, "Monrovia", 0, -1, -2588, -1604359012),
    z(1, "Nairobi", 10800, -1, 8836, -1946168836), z(1, "Ndjamena", 3600, -1, 3612, -1830387612),
    z(1, "Niamey", 3600, -1, 815, -2035584815), z(1, "Nouakchott", 0, -1, -968, -1830383032),
    z(1, "Ouagadougou", 0, -1, -968, -1830383032), z(1, "Porto-Novo", 3600, -1, 815, -2035584815),
    z(1, "Sao_Tome", 0, -1, 1616, -2713912016), z(1, "Tripoli", 7200, -1, 3164, -1577926364),
    z(1, "Tunis", 3600, -1, 2444, -2797202444), z(1, "Windhoek", 7200, -1, 4104, -2458170504),
    z(2, "Adak", -36000, 2, 44002, -3225223727), z(2, "Anchorage", -32400, 3, 50424, -3225223727),
    z(2, "Anguilla", -14400, -1, -15865, -2233035335), z(2, "Antigua", -14400, -1, -15865, -2233035335),
    z(2, "Araguaina", -10800, -1, -11568, -1767214032), z(3, "La_Rioja", -10800, -1, -16044, -2372095956),
    z(3, "Rio_Gallegos", -10800, -1, -16612, -2372095388), z(3, "Salta", -10800, -1, -15700, -2372096300),
    z(3, "San_Juan", -10800, -1, -16444, -2372095556), z(3, "San_Luis", -10800, -1, -15924, -2372096076),
    z(3, "Tucuman", -10800, -1, -15652, -2372096348), z(3, "Ushuaia", -10800, -1, -16392, -2372095608),
    z(2, "Aruba", -14400, -1, -15865, -2233035335), z(2, "Asuncion", -10800, -1, -13840, -1206389360),
    z(2, "Bahia", -10800, -1, -9244, -1767216356), z(2, "Bahia_Banderas", -21600, -1, -25260, -1514739600),
    z(2, "Barbados", -14400, -1, -14309, -1841256091), z(2, "Belem", -10800, -1, -11636, -1767213964),
    z(2, "Belize", -21600, -1, -21168, -1822500432), z(2, "Blanc-Sablon", -14400, -1, -15865, -2233035335),
    z(2, "Boa_Vista", -14400, -1, -14560, -1767211040), z(2, "Bogota", -18000, -1, -17776, -1739041424),
    z(2, "Boise", -25200, 4, -27889, -2717640000), z(2, "Buenos_Aires", -10800, -1, -14028, -2372097972),
    z(2, "Cambridge_Bay", -25200, 4, 0, -1577923200), z(2, "Campo_Grande", -14400, -1, -13108, -1767212492),
    z(2, "Cancun", -18000, -1, -20824, -1514743200), z(2, "Caracas", -14400, -1, -16064, -2524505536),
    z(2, "Catamarca", -10800, -1, -15788, -2372096212), z(2, "Cayenne", -10800, -1, -12560, -1846269040),
    z(2, "Cayman", -18000, -1, -19088, -2524502512), z(2, "Chicago", -21600, 5, -21036, -2717647200),
    z(2, "Chihuahua", -21600, -1, -25460, -1514739600), z(2, "Ciudad_Juarez", -25200, 4, -25556, -1514739600),
    z(2, "Coral_Harbour", -18000, -1, -19088, -2524502512), z(2, "Cordoba", -10800, -1, -15408, -1567453392),
    z(2, "Costa_Rica", -21600, -1, -20173, -1545071027), z(2, "Coyhaique", -10800, -1, -17296, -2524504304),
    z(2, "Creston", -25200, -1, -26898, -2717643600), z(2, "Cuiaba", -14400, -1, -13460, -1767212140),
    z(2, "Curacao", -14400, -1, -15865, -2233035335), z(2, "Danmarkshavn", 0, -1, -4480, -1686091520),
    z(2, "Dawson", -25200, -1, -33460, -2188996940), z(2, "Dawson_Creek", -25200, -1, -28856, -2713881544),
    z(2, "Denver", -25200, 4, -25196, -2717643600), z(2, "Detroit", -18000, 6, -19931, -2051202469),
    z(2, "Dominica", -14400, -1, -15865, -2233035335), z(2, "Edmonton", -25200, 4, -27232, -1998663968),
    z(2, "Eirunepe", -18000, -1, -16768, -1767208832), z(2, "El_Salvador", -21600, -1, -21408, -1546279392),
    z(2, "Fort_Nelson", -25200, -1, -29447, -2713880953), z(2, "Fortaleza", -10800, -1, -9240, -1767216360),
    z(2, "Glace_Bay", -14400, 7, -14388, -2131646412), z(2, "Godthab", -7200, 8, -12416, -1686083584),
    z(2, "Goose_Bay", -14400, 7, -14500, -2713895900), z(2, "Grand_Turk", -18000, 6, -17072, -2524504528),
    z(2, "Grenada", -14400, -1, -15865, -2233035335), z(2, "Guadeloupe", -14400, -1, -15865, -2233035335),
    z(2, "Guatemala", -21600, -1, -21724, -1617040676), z(2, "Guayaquil", -18000, -1, -19160, -2524502440),
    z(2, "Guyana", -14400, -1, -13959, -1843589241), z(2, "Halifax", -14400, 7, -15264, -2131645536),
    z(2, "Havana", -18000, 9, -19768, -2524501832), z(2, "Hermosillo", -25200, -1, -26632, -1514739600),
    z(4, "Knox", -21600, 5, -20790, -2717647200), z(4, "Marengo", -18000, 6, -20723, -2717647200),
    z(4, "Petersburg", -18000, 6, -20947, -2717647200), z(4, "Tell_City", -21600, 5, -20823, -2717647200),
    z(4, "Vevay", -18000, 6, -20416, -2717647200), z(4, "Vincennes", -18000, 6, -21007, -2717647200),
    z(4, "Winamac", -18000, 6, -20785, -2717647200), z(2, "Indianapolis", -18000, 6, -20678, -2717647200),
    z(2, "Inuvik", -25200, 4, 0, -536457600), z(2, "Iqaluit", -18000, 6, 0, -865296000),
    z(2, "Jamaica", -18000, -1, -18430, -1827687170), z(2, "Jujuy", -10800, -1, -15672, -2372096328),
    z(2, "Juneau", -32400, 3, 54139, -3225223727), z(5, "Monticello", -18000, 6, -20364, -2717647200),
    z(2, "Kralendijk", -14400, -1, -15865, -2233035335), z(2, "La_Paz", -14400, -1, -16356, -1205954844),
    z(2, "Lima", -18000, -1, -18492, -2524503108), z(2, "Los_Angeles", -28800, 10, -28378, -2717640000),
    z(2, "Louisville", -18000, 6, -20582, -2717647200), z(2, "Lower_Princes", -14400, -1, -15865, -2233035335),
    z(2, "Maceio", -10800, -1, -8572, -1767217028), z(2, "Managua", -21600, -1, -20708, -2524500892),
    z(2, "Manaus", -14400, -1, -14404, -1767211196), z(2, "Marigot", -14400, -1, -15865, -2233035335),
    z(2, "Martinique", -14400, -1, -14660, -1851537340), z(2, "Matamoros", -21600, 5, -23400, -1514743200),
    z(2, "Mazatlan", -25200, -1, -25540, -1514739600), z(2, "Mendoza", -10800, -1, -16516, -2372095484),
    z(2, "Menominee", -21600, 5, -21027, -2659759773), z(2, "Merida", -21600, -1, -21508, -1514743200),
    z(2, "Metlakatla", -32400, 3, 54822, -3225223727), z(2, "Mexico_City", -21600, -1, -23796, -1514739600),
    z(2, "Miquelon", -10800, 11, -13480, -1847650520), z(2, "Moncton", -14400, 7, -15548, -2715882052),
    z(2, "Monterrey", -21600, -1, -24076, -1514743200), z(2, "Montevideo", -10800, -1, -13491, -1567455309),
    z(2, "Montserrat", -14400, -1, -15865, -2233035335), z(2, "Nassau", -18000, 6, -19052, -2366736148),
    z(2, "New_York", -18000, 6, -17762, -2717650800), z(2, "Nome", -32400, 3, 46702, -3225223727),
    z(2, "Noronha", -7200, -1, -7780, -1767217820), z(6, "Beulah", -21600, 5, -24427, -2717643600),
    z(6, "Center", -21600, 5, -24312, -2717643600), z(6, "New_Salem", -21600, 5, -24339, -2717643600),
    z(2, "Ojinaga", -21600, 5, -25060, -1514739600), z(2, "Panama", -18000, -1, -19088, -2524502512),
    z(2, "Paramaribo", -10800, -1, -13240, -1861906760), z(2, "Phoenix", -25200, -1, -26898, -2717643600),
    z(2, "Port-au-Prince", -18000, 6, -17360, -2524504240), z(2, "Port_of_Spain", -14400, -1, -15865, -2233035335),
    z(2, "Porto_Velho", -14400, -1, -15336, -1767210264), z(2, "Puerto_Rico", -14400, -1, -15865, -2233035335),
    z(2, "Punta_Arenas", -10800, -1, -17020, -2524504580), z(2, "Rankin_Inlet", -21600, 5, 0, -410227200),
    z(2, "Recife", -10800, -1, -8376, -1767217224), z(2, "Regina", -21600, -1, -25116, -2030202084),
    z(2, "Resolute", -21600, 5, 0, -704937600), z(2, "Rio_Branco", -18000, -1, -16272, -1767209328),
    z(2, "Santarem", -10800, -1, -13128, -1767212472), z(2, "Santiago", -14400, 12, -16965, -1892661435),
    z(2, "Santo_Domingo", -14400, -1, -16776, -2524504824), z(2, "Sao_Paulo", -10800, -1, -11188, -1767214412),
    z(2, "Scoresbysund", -7200, 8, -5272, -1686090728), z(2, "Sitka", -32400, 3, 53927, -3225223727),
    z(2, "St_Barthelemy", -14400, -1, -15865, -2233035335), z(2, "St_Johns", -12600, 13, -12652, -1664130548),
    z(2, "St_Kitts", -14400, -1, -15865, -2233035335), z(2, "St_Lucia", -14400, -1, -15865, -2233035335),
    z(2, "St_Thomas", -14400, -1, -15865, -2233035335), z(2, "St_Vincent", -14400, -1, -15865, -2233035335),
    z(2, "Swift_Current", -21600, -1, -25880, -2030201320), z(2, "Tegucigalpa", -21600, -1, -20932, -1538503868),
    z(2, "Thule", -14400, 7, -16508, -1686079492), z(2, "Tijuana", -28800, 10, -28084, -1514739600),
    z(2, "Toronto", -18000, 6, -19052, -2366736148), z(2, "Tortola", -14400, -1, -15865, -2233035335),
    z(2, "Vancouver", -28800, 10, -29548, -2713880852), z(2, "Whitehorse", -25200, -1, -32412, -2188997988),
    z(2, "Winnipeg", -21600, 5, -23316, -2602258284), z(2, "Yakutat", -32400, 3, 52865, -3225223727),
    z(7, "Casey", 28800, -1, 0, -31536000), z(7, "Davis", 25200, -1, 0, -409190400),
    z(7, "DumontDUrville", 36000, -1, 35320, -2840176120), z(7, "Macquarie", 36000, 14, 0, -2214259200),
    z(7, "Mawson", 18000, -1, 0, -501206400), z(7, "McMurdo", 43200, 15, 41944, -3192435544),
    z(7, "Palmer", -10800, -1, 0, -157766400), z(7, "Rothera", -10800, -1, 0, 218246400),
    z(7, "Syowa", 10800, -1, 11212, -719636812), z(7, "Troll", 0, 16, 0, 1111885200),
    z(7, "Vostok", 18000, -1, 0, -380073600), z(8, "Longyearbyen", 3600, 1, 3208, -2422054408),
    z(9, "Aden", 10800, -1, 11212, -719636812), z(9, "Almaty", 18000, -1, 18468, -1441170468),
    z(9, "Amman", 10800, -1, 8624, -1230776624), z(9, "Anadyr", 43200, -1, 42596, -1441194596),
    z(9, "Aqtau", 18000, -1, 12064, -1441164064), z(9, "Aqtobe", 18000, -1, 13720, -1441165720),
    z(9, "Ashgabat", 18000, -1, 14012, -1441166012), z(9, "Atyrau", 18000, -1, 12464, -1441164464),
    z(9, "Baghdad", 10800, -1, 10660, -2524532260), z(9, "Bahrain", 10800, -1, 12368, -1577935568),
    z(9, "Baku", 14400, -1, 11964, -1441163964), z(9, "Bangkok", 25200, -1, 24124, -1570084924),
    z(9, "Barnaul", 25200, -1, 20100, -1579844100), z(9, "Beirut", 7200, 17, 8520, -2840149320),
    z(9, "Bishkek", 21600, -1, 17904, -1441169904), z(9, "Brunei", 28800, -1, 26480, -1383463280),
    z(9, "Calcutta", 19800, -1, 21208, -3645237208), z(9, "Chita", 32400, -1, 27232, -1579419232),
    z(9, "Colombo", 19800, -1, 19164, -2840159964), z(9, "Damascus", 10800, -1, 8712, -1577931912),
    z(9, "Dhaka", 21600, -1, 21700, -2524543300), z(9, "Dili", 32400, -1, 30140, -1830412800),
    z(9, "Dubai", 14400, -1, 13272, -1577936472), z(9, "Dushanbe", 18000, -1, 16512, -1441168512),
    z(9, "Famagusta", 7200, 18, 8148, -1518920148), z(9, "Gaza", 7200, 19, 8272, -2185409872),
    z(9, "Hebron", 7200, 19, 8423, -2185410023), z(9, "Hong_Kong", 28800, -1, 27402, -2056690800),
    z(9, "Hovd", 25200, -1, 21996, -2032927596), z(9, "Irkutsk", 28800, -1, 25025, -1575874625),
    z(9, "Jakarta", 25200, -1, 25632, -1451719200), z(9, "Jayapura", 32400, -1, 33768, -1172913768),
    z(9, "Jerusalem", 7200, 20, 8454, -2840149254), z(9, "Kabul", 16200, -1, 16608, -2524538208),
    z(9, "Kamchatka", 43200, -1, 38076, -1487759676), z(9, "Karachi", 18000, -1, 16092, -1988166492),
    z(9, "Katmandu", 20700, -1, 20476, -1577943676), z(9, "Khandyga", 32400, -1, 32533, -1579424533),
    z(9, "Krasnoyarsk", 25200, -1, 22286, -1577513486), z(9, "Kuala_Lumpur", 28800, -1, 24925, -2038200925),
    z(9, "Kuching", 28800, -1, 26480, -1383463280), z(9, "Kuwait", 10800, -1, 11212, -719636812),
    z(9, "Macau", 28800, -1, 27250, -2056692850), z(9, "Magadan", 39600, -1, 36192, -1441188192),
    z(9, "Makassar", 28800, -1, 28656, -1172908656), z(9, "Manila", 28800, -1, -57368, -2219083200),
    z(9, "Muscat", 14400, -1, 13272, -1577936472), z(9, "Nicosia", 7200, 18, 8008, -1518920008),
    z(9, "Novokuznetsk", 25200, -1, 20928, -1441259328), z(9, "Novosibirsk", 25200, -1, 19900, -1579476700),
    z(9, "Omsk", 21600, -1, 17610, -1582088010), z(9, "Oral", 18000, -1, 12324, -1441164324),
    z(9, "Phnom_Penh", 25200, -1, 24124, -1570084924), z(9, "Pontianak", 25200, -1, 26240, -1172906240),
    z(9, "Pyongyang", 32400, -1, 30180, -1948782180), z(9, "Qatar", 10800, -1, 12368, -1577935568),
    z(9, "Qostanay", 18000, -1, 15268, -1441167268), z(9, "Qyzylorda", 18000, -1, 15712, -1441167712),
    z(9, "Rangoon", 23400, -1, 23087, -1577946287), z(9, "Riyadh", 10800, -1, 11212, -719636812),
    z(9, "Saigon", 25200, -1, 25590, -1851577590), z(9, "Sakhalin", 39600, -1, 34248, -2031039048),
    z(9, "Samarkand", 18000, -1, 16073, -1441168073), z(9, "Seoul", 32400, -1, 30472, -1948782472),
    z(9, "Shanghai", 28800, -1, 29143, -2177481943), z(9, "Singapore", 28800, -1, 24925, -2038200925),
    z(9, "Srednekolymsk", 39600, -1, 36892, -1441188892), z(9, "Taipei", 28800, -1, 29160, -2335248360),
    z(9, "Tashkent", 18000, -1, 16631, -1441168631), z(9, "Tbilisi", 14400, -1, 10751, -1441162751),
    z(9, "Tehran", 12600, -1, 12344, -1090466744), z(9, "Thimphu", 21600, -1, 21516, -706341516),
    z(9, "Tokyo", 32400, -1, 33539, -2587712400), z(9, "Tomsk", 25200, -1, 20391, -1578807591),
    z(9, "Ulaanbaatar", 28800, -1, 25652, -2032931252), z(9, "Urumqi", 21600, -1, 21020, -1325483420),
    z(9, "Ust-Nera", 36000, -1, 34374, -1579426374), z(9, "Vientiane", 25200, -1, 24124, -1570084924),
    z(9, "Vladivostok", 36000, -1, 31651, -1487321251), z(9, "Yakutsk", 32400, -1, 31138, -1579423138),
    z(9, "Yekaterinburg", 18000, -1, 14553, -1688270553), z(9, "Yerevan", 14400, -1, 10680, -1441162680),
    z(10, "Azores", -3600, 21, -6160, -2713904240), z(10, "Bermuda", -14400, 7, -15558, -1664307642),
    z(10, "Canary", 0, 22, -3696, -1509663504), z(10, "Cape_Verde", -3600, -1, -5644, -1830376800),
    z(10, "Faeroe", 0, 22, -1624, -1955748776), z(10, "Madeira", 0, 22, -4056, -1830380400),
    z(10, "Reykjavik", 0, -1, -968, -1830383032), z(10, "South_Georgia", -7200, -1, -8768, -2524512832),
    z(10, "St_Helena", 0, -1, -968, -1830383032), z(10, "Stanley", -10800, -1, -13884, -1824235716),
    z(11, "Adelaide", 34200, 23, 33260, -2364110060), z(11, "Brisbane", 36000, -1, 36728, -2366791928),
    z(11, "Broken_Hill", 34200, 23, 33948, -2364110748), z(11, "Darwin", 34200, -1, 31400, -2364108200),
    z(11, "Eucla", 31500, -1, 30928, -2337928528), z(11, "Hobart", 36000, 14, 35356, -2345795356),
    z(11, "Lindeman", 36000, -1, 35756, -2366790956), z(11, "Lord_Howe", 37800, 24, 38180, -2364114980),
    z(11, "Melbourne", 36000, 14, 34792, -2364111592), z(11, "Perth", 28800, -1, 27804, -2337925404),
    z(11, "Sydney", 36000, 14, 36292, -2364113092), z(15, "GMT+1", -3600, -1, -3600, i64::MIN),
    z(15, "GMT+10", -36000, -1, -36000, i64::MIN), z(15, "GMT+11", -39600, -1, -39600, i64::MIN),
    z(15, "GMT+12", -43200, -1, -43200, i64::MIN), z(15, "GMT+2", -7200, -1, -7200, i64::MIN),
    z(15, "GMT+3", -10800, -1, -10800, i64::MIN), z(15, "GMT+4", -14400, -1, -14400, i64::MIN),
    z(15, "GMT+5", -18000, -1, -18000, i64::MIN), z(15, "GMT+6", -21600, -1, -21600, i64::MIN),
    z(15, "GMT+7", -25200, -1, -25200, i64::MIN), z(15, "GMT+8", -28800, -1, -28800, i64::MIN),
    z(15, "GMT+9", -32400, -1, -32400, i64::MIN), z(15, "GMT-1", 3600, -1, 3600, i64::MIN),
    z(15, "GMT-10", 36000, -1, 36000, i64::MIN), z(15, "GMT-11", 39600, -1, 39600, i64::MIN),
    z(15, "GMT-12", 43200, -1, 43200, i64::MIN), z(15, "GMT-13", 46800, -1, 46800, i64::MIN),
    z(15, "GMT-14", 50400, -1, 50400, i64::MIN), z(15, "GMT-2", 7200, -1, 7200, i64::MIN),
    z(15, "GMT-3", 10800, -1, 10800, i64::MIN), z(15, "GMT-4", 14400, -1, 14400, i64::MIN),
    z(15, "GMT-5", 18000, -1, 18000, i64::MIN), z(15, "GMT-6", 21600, -1, 21600, i64::MIN),
    z(15, "GMT-7", 25200, -1, 25200, i64::MIN), z(15, "GMT-8", 28800, -1, 28800, i64::MIN),
    z(15, "GMT-9", 32400, -1, 32400, i64::MIN), z(16, "Amsterdam", 3600, 1, 1050, -2450995200),
    z(16, "Andorra", 3600, 1, 364, -2177453164), z(16, "Astrakhan", 14400, -1, 11532, -1441249932),
    z(16, "Athens", 7200, 18, 5692, -1686101632), z(16, "Belgrade", 3600, 1, 4920, -2713915320),
    z(16, "Berlin", 3600, 1, 3208, -2422054408), z(16, "Bratislava", 3600, 1, 3464, -2469401864),
    z(16, "Brussels", 3600, 1, 1050, -2450995200), z(16, "Bucharest", 7200, 18, 6264, -1213148664),
    z(16, "Budapest", 3600, 1, 4580, -2498260580), z(16, "Busingen", 3600, 1, 2048, -3675198848),
    z(16, "Chisinau", 7200, 25, 6920, -2840147720), z(16, "Copenhagen", 3600, 1, 3208, -2422054408),
    z(16, "Dublin", 0, 22, -1521, -1691962479), z(16, "Gibraltar", 3600, 1, -1284, -2821649916),
    z(16, "Guernsey", 0, 22, -75, -3852662325), z(16, "Helsinki", 7200, 18, 5989, -1535938789),
    z(16, "Isle_of_Man", 0, 22, -75, -3852662325), z(16, "Istanbul", 10800, -1, 6952, -2840147752),
    z(16, "Jersey", 0, 22, -75, -3852662325), z(16, "Kaliningrad", 7200, -1, 4920, -2422056120),
    z(16, "Kiev", 7200, 18, 7324, -1441159324), z(16, "Kirov", 10800, -1, 11928, -1593820800),
    z(16, "Lisbon", 0, 22, -2205, -1830384000), z(16, "Ljubljana", 3600, 1, 4920, -2713915320),
    z(16, "London", 0, 22, -75, -3852662325), z(16, "Luxembourg", 3600, 1, 1050, -2450995200),
    z(16, "Madrid", 3600, 1, -884, -2177452800), z(16, "Malta", 3600, 1, 3484, -2403478684),
    z(16, "Mariehamn", 7200, 18, 5989, -1535938789), z(16, "Minsk", 10800, -1, 6616, -2840147416),
    z(16, "Monaco", 3600, 1, 561, -1855958961), z(16, "Moscow", 10800, -1, 9017, -1688265017),
    z(16, "Oslo", 3600, 1, 3208, -2422054408), z(16, "Paris", 3600, 1, 561, -1855958961),
    z(16, "Podgorica", 3600, 1, 4920, -2713915320), z(16, "Prague", 3600, 1, 3464, -2469401864),
    z(16, "Riga", 7200, 18, 5794, -1632008194), z(16, "Rome", 3600, 1, 2996, -2403565200),
    z(16, "Samara", 14400, -1, 12020, -1593820800), z(16, "San_Marino", 3600, 1, 2996, -2403565200),
    z(16, "Sarajevo", 3600, 1, 4920, -2713915320), z(16, "Saratov", 14400, -1, 11058, -1593820800),
    z(16, "Simferopol", 10800, -1, 8184, -2840148984), z(16, "Skopje", 3600, 1, 4920, -2713915320),
    z(16, "Sofia", 7200, 18, 5596, -2840146396), z(16, "Stockholm", 3600, 1, 3208, -2422054408),
    z(16, "Tallinn", 7200, 18, 5940, -1638322740), z(16, "Tirane", 3600, 1, 4760, -1767230360),
    z(16, "Ulyanovsk", 14400, -1, 11616, -1593820800), z(16, "Vaduz", 3600, 1, 2048, -3675198848),
    z(16, "Vatican", 3600, 1, 2996, -2403565200), z(16, "Vienna", 3600, 1, 3921, -2422055121),
    z(16, "Vilnius", 7200, 18, 6076, -2840146876), z(16, "Volgograd", 10800, -1, 10660, -1577761060),
    z(16, "Warsaw", 3600, 1, 5040, -1717032240), z(16, "Zagreb", 3600, 1, 4920, -2713915320),
    z(16, "Zurich", 3600, 1, 2048, -3675198848), z(17, "Antananarivo", 10800, -1, 8836, -1946168836),
    z(17, "Chagos", 21600, -1, 17380, -1988167780), z(17, "Christmas", 25200, -1, 24124, -1570084924),
    z(17, "Cocos", 23400, -1, 23087, -1577946287), z(17, "Comoro", 10800, -1, 8836, -1946168836),
    z(17, "Kerguelen", 18000, -1, 17640, -315636840), z(17, "Mahe", 14400, -1, 13272, -1577936472),
    z(17, "Maldives", 18000, -1, 17640, -315636840), z(17, "Mauritius", 14400, -1, 13800, -1988164200),
    z(17, "Mayotte", 10800, -1, 8836, -1946168836), z(17, "Reunion", 14400, -1, 13272, -1577936472),
    z(19, "Apia", 46800, -1, 45184, -2445424384), z(19, "Auckland", 43200, 15, 41944, -3192435544),
    z(19, "Bougainville", 39600, -1, 37336, -2840178136), z(19, "Chatham", 45900, 26, 44028, -3192437628),
    z(19, "Easter", -21600, 27, -26248, -1178124152), z(19, "Efate", 39600, -1, 40396, -1829387596),
    z(19, "Enderbury", 46800, -1, 0, -1020470400), z(19, "Fakaofo", 46800, -1, -41096, -2177411704),
    z(19, "Fiji", 43200, -1, 42944, -1709985344), z(19, "Funafuti", 43200, -1, 41524, -2177494324),
    z(19, "Galapagos", -21600, -1, -21504, -1230746496), z(19, "Gambier", -32400, -1, -32388, -1806678012),
    z(19, "Guadalcanal", 39600, -1, 38388, -1806748788), z(19, "Guam", 36000, -1, -51660, -2177487540),
    z(19, "Honolulu", -36000, -1, -37886, -2334101314), z(19, "Kiritimati", 50400, -1, -37760, -2177415040),
    z(19, "Kosrae", 39600, -1, -47284, -2177491916), z(19, "Kwajalein", 43200, -1, 40160, -2177492960),
    z(19, "Majuro", 43200, -1, 41524, -2177494324), z(19, "Marquesas", -34200, -1, -33480, -1806676920),
    z(19, "Midway", -39600, -1, 45432, -2445424632), z(19, "Nauru", 43200, -1, 40060, -1545131260),
    z(19, "Niue", -39600, -1, -40780, -543069620), z(19, "Norfolk", 39600, 28, 40312, -2177493112),
    z(19, "Noumea", 39600, -1, 39948, -1829387148), z(19, "Pago_Pago", -39600, -1, 45432, -2445424632),
    z(19, "Palau", 32400, -1, -54124, -2177485076), z(19, "Pitcairn", -28800, -1, -31220, -2177421580),
    z(19, "Ponape", 39600, -1, 38388, -1806748788), z(19, "Port_Moresby", 36000, -1, 35320, -2840176120),
    z(19, "Rarotonga", -36000, -1, 48056, -2209555256), z(19, "Saipan", 36000, -1, -51660, -2177487540),
    z(19, "Tahiti", -36000, -1, -35896, -1806674504), z(19, "Tarawa", 43200, -1, 41524, -2177494324),
    z(19, "Tongatapu", 46800, -1, 44352, -767189952), z(19, "Truk", 36000, -1, 35320, -2840176120),
    z(19, "Wake", 43200, -1, 41524, -2177494324), z(19, "Wallis", 43200, -1, 41524, -2177494324),
    z(20, "AST4", -14400, -1, -14400, i64::MIN), z(20, "AST4ADT", -14400, 29, -14400, -2135872800),
    z(20, "CST6", -21600, -1, -21600, i64::MIN), z(20, "CST6CDT", -21600, 30, -21600, -2135865600),
    z(20, "EST5", -18000, -1, -18000, i64::MIN), z(20, "EST5EDT", -18000, 31, -18000, -2135869200),
    z(20, "HST10", -36000, -1, -36000, i64::MIN), z(20, "MST7", -25200, -1, -25200, i64::MIN),
    z(20, "MST7MDT", -25200, 32, -25200, -2135862000), z(20, "PST8", -28800, -1, -28800, i64::MIN),
    z(20, "PST8PDT", -28800, 33, -28800, -2135858400), z(20, "YST9", -32400, -1, -32400, i64::MIN),
    z(20, "YST9YDT", -32400, 34, -32400, -2135854800), z(0, "UTC", 0, -1, 0, i64::MIN),
];

#[rustfmt::skip]
const ZONE_ALIASES: &[(u8, &str, u16)] = &[
    (1, "asmara", 4), (1, "timbuktu", 5), (3, "buenos_aires", 75), (3, "catamarca", 80),
    (3, "comodrivadavia", 80), (3, "cordoba", 87), (3, "jujuy", 127), (3, "mendoza", 143),
    (2, "atikokan", 86), (2, "atka", 52), (2, "ensenada", 189), (2, "fort_wayne", 123),
    (4, "indianapolis", 123), (5, "louisville", 134), (2, "knox_in", 116), (2, "montreal", 190),
    (2, "nipigon", 190), (2, "nuuk", 105), (2, "pangnirtung", 125), (2, "porto_acre", 173),
    (2, "rainy_river", 194), (2, "rosario", 87), (2, "santa_isabel", 189), (2, "shiprock", 96),
    (2, "thunder_bay", 190), (2, "virgin", 184), (2, "yellowknife", 99), (7, "south_pole", 201),
    (9, "ashkhabad", 214), (9, "choibalsan", 282), (9, "chongqing", 272), (9, "chungking", 272),
    (9, "dacca", 228), (9, "harbin", 272), (9, "ho_chi_minh", 268), (9, "istanbul", 355),
    (9, "kashgar", 283), (9, "kathmandu", 244), (9, "kolkata", 224), (9, "macao", 250),
    (9, "tel_aviv", 240), (9, "thimbu", 279), (9, "ujung_pandang", 252), (9, "ulan_bator", 282),
    (9, "yangon", 266), (10, "faroe", 294), (10, "jan_mayen", 207), (11, "act", 310),
    (11, "canberra", 310), (11, "currie", 305), (11, "lhi", 307), (11, "north", 303),
    (11, "nsw", 310), (11, "queensland", 301), (11, "south", 300), (11, "tasmania", 305),
    (11, "victoria", 308), (11, "west", 309), (11, "yancowinna", 302), (12, "acre", 173),
    (12, "denoronha", 156), (12, "east", 177), (12, "west", 138), (13, "atlantic", 113),
    (13, "central", 194), (13, "east-saskatchewan", 171), (13, "eastern", 190), (13, "mountain", 99),
    (13, "newfoundland", 181), (13, "pacific", 192), (13, "saskatchewan", 171), (13, "yukon", 193),
    (0, "cet", 344), (14, "continental", 175), (14, "easterisland", 410), (0, "cst6cdt", 83),
    (0, "cuba", 114), (0, "eet", 340), (0, "egypt", 12), (0, "eire", 350),
    (0, "est", 161), (0, "est5edt", 154), (15, "gmt", 457), (15, "gmt+0", 457),
    (15, "gmt-0", 457), (15, "gmt0", 457), (15, "greenwich", 457), (15, "uct", 457),
    (15, "universal", 457), (15, "utc", 457), (15, "zulu", 457), (16, "belfast", 362),
    (16, "kyiv", 358), (16, "nicosia", 255), (16, "tiraspol", 348), (16, "uzhgorod", 358),
    (16, "zaporozhye", 358), (0, "gb", 362), (0, "gb-eire", 362), (0, "gmt", 457),
    (0, "gmt+0", 457), (0, "gmt-0", 457), (0, "gmt0", 457), (0, "greenwich", 457),
    (0, "hongkong", 235), (0, "hst", 420), (0, "iceland", 296), (0, "iran", 278),
    (0, "israel", 240), (0, "jamaica", 126), (0, "japan", 280), (0, "kwajalein", 423),
    (0, "libya", 49), (0, "met", 344), (18, "bajanorte", 189), (18, "bajasur", 142),
    (18, "general", 147), (0, "mst", 163), (0, "mst7mdt", 96), (0, "navajo", 96),
    (0, "nz", 407), (0, "nz-chat", 409), (19, "chuuk", 441), (19, "johnston", 420),
    (19, "kanton", 412), (19, "pohnpei", 434), (19, "samoa", 431), (19, "yap", 441),
    (0, "poland", 392), (0, "portugal", 360), (0, "prc", 272), (0, "pst8pdt", 133),
    (0, "roc", 275), (0, "rok", 271), (0, "singapore", 273), (0, "turkey", 355),
    (0, "uct", 457), (0, "universal", 457), (21, "alaska", 53), (21, "aleutian", 52),
    (21, "arizona", 163), (21, "central", 83), (21, "east-indiana", 123), (21, "eastern", 154),
    (21, "hawaii", 420), (21, "indiana-starke", 116), (21, "michigan", 97), (21, "mountain", 96),
    (21, "pacific", 133), (21, "pacific-new", 133), (21, "samoa", 431), (0, "w-su", 369),
    (0, "wet", 360), (0, "zulu", 457),
];

fn cmp_prefixed_ascii_lowercase(prefix_idx: u8, loc: &str, candidate: &str) -> Ordering {
    let prefix = TZ_PREFIXES[usize::from(prefix_idx)];
    let sep: &[u8] = if prefix.is_empty() { b"" } else { b"/" };
    let mut lhs = prefix
        .bytes()
        .chain(sep.iter().copied())
        .chain(loc.bytes())
        .map(|b| b.to_ascii_lowercase());
    let mut rhs = candidate.bytes().map(|b| b.to_ascii_lowercase());
    loop {
        match (lhs.next(), rhs.next()) {
            (Some(x), Some(y)) => {
                let ord = x.cmp(&y);
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (None, None) => return Ordering::Equal,
        }
    }
}

fn lookup_iana_zone(name: &str) -> Option<&'static ZoneEntry> {
    if let Ok(idx) = ZONES.binary_search_by(|e| cmp_prefixed_ascii_lowercase(e.prefix, e.loc, name))
    {
        return Some(&ZONES[idx]);
    }
    if let Ok(idx) =
        ZONE_ALIASES.binary_search_by(|&(p, loc, _)| cmp_prefixed_ascii_lowercase(p, loc, name))
    {
        return Some(&ZONES[usize::from(ZONE_ALIASES[idx].2)]);
    }
    None
}

fn is_iana_area_location(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_alphabetic() {
        return false;
    }
    let mut slash_count = 0usize;
    let mut seg_len = 0usize;
    for &b in bytes {
        if b == b'/' {
            if seg_len == 0 {
                return false;
            }
            slash_count += 1;
            seg_len = 0;
        } else if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'+' | b'.' | b'-') {
            seg_len += 1;
        } else {
            return false;
        }
    }
    slash_count >= 1 && seg_len >= 1
}

#[derive(Clone, Copy)]
enum ResolvedZone {
    Iana(&'static ZoneEntry),
    FixedOffsetSec(i64),
}

fn parse_temporal_offset_zone(s: &str) -> Option<i64> {
    let bytes = s.as_bytes();
    if bytes.len() < 3 {
        return None;
    }
    let sign: i64 = match bytes[0] {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let rest = &bytes[1..];
    // Supported offset forms: HH, HH:MM, HHMM, HH:MM:SS(.frac)?, HHMMSS(.frac)?
    let (h, m, sec) = match rest.len() {
        2 => (parse_ascii_digits_u32(rest)?, 0u32, 0u32),
        4 => (
            parse_ascii_digits_u32(&rest[0..2])?,
            parse_ascii_digits_u32(&rest[2..4])?,
            0u32,
        ),
        5 if rest[2] == b':' => (
            parse_ascii_digits_u32(&rest[0..2])?,
            parse_ascii_digits_u32(&rest[3..5])?,
            0u32,
        ),
        6 => (
            parse_ascii_digits_u32(&rest[0..2])?,
            parse_ascii_digits_u32(&rest[2..4])?,
            parse_ascii_digits_u32(&rest[4..6])?,
        ),
        8 if rest[2] == b':' && rest[5] == b':' => (
            parse_ascii_digits_u32(&rest[0..2])?,
            parse_ascii_digits_u32(&rest[3..5])?,
            parse_ascii_digits_u32(&rest[6..8])?,
        ),
        _ => return None,
    };
    if h > 23 || m > 59 || sec > 59 {
        return None;
    }
    Some(sign * (i64::from(h) * 3600 + i64::from(m) * 60 + i64::from(sec)))
}

fn resolve_zone_for_temporal(name: &str) -> Option<ResolvedZone> {
    if let Some(off) = parse_temporal_offset_zone(name) {
        return Some(ResolvedZone::FixedOffsetSec(off));
    }
    lookup_iana_zone(name).map(ResolvedZone::Iana)
}

fn mwd_epoch_sec(
    year: i64,
    month: u8,
    week: u8,
    dow: u8,
    time_sec: i32,
    active_offset_sec: i32,
) -> i64 {
    let first_days = days_from_civil(year, u32::from(month), 1);
    let first_dow = sunday_weekday(first_days) as i64;
    let offset = (i64::from(dow) - first_dow).rem_euclid(7);
    let mut day = 1 + offset + (i64::from(week) - 1) * 7;
    let dim = i64::from(days_in_month(year, u32::from(month)));
    if day > dim {
        day -= 7;
    }
    let wall_sec = (first_days + day - 1) * 86_400 + i64::from(time_sec);
    wall_sec - i64::from(active_offset_sec)
}

fn dst_transitions_for_year(rule: &DstRule, year: i64) -> (i64, i64) {
    if rule.us_pre2007 && (1987..=2006).contains(&year) {
        let t_start = mwd_epoch_sec(year, 4, 1, 0, 7200, rule.std_off);
        let t_end = mwd_epoch_sec(year, 10, 5, 0, 7200, rule.dst_off);
        return (t_start, t_end);
    }
    let t_start = mwd_epoch_sec(
        year,
        rule.start_m,
        rule.start_w,
        rule.start_d,
        rule.start_sec,
        rule.std_off,
    );
    let t_end = mwd_epoch_sec(
        year,
        rule.end_m,
        rule.end_w,
        rule.end_d,
        rule.end_sec,
        rule.dst_off,
    );
    (t_start, t_end)
}

fn zone_offset_sec_at(zone: ResolvedZone, epoch_ms: i64) -> i64 {
    let entry = match zone {
        ResolvedZone::FixedOffsetSec(off) => return off,
        ResolvedZone::Iana(e) => e,
    };
    let epoch_sec = epoch_ms.div_euclid(1_000);
    if epoch_sec < entry.first_trans {
        return i64::from(entry.lmt_off);
    }
    if entry.dst_idx == -1 {
        return i64::from(entry.std_off);
    }
    if entry.dst_idx == -2 {
        let idx = MOROCCO_TRANSITIONS.partition_point(|&(t, _)| t <= epoch_sec);
        return if idx == 0 {
            3600
        } else {
            i64::from(MOROCCO_TRANSITIONS[idx - 1].1)
        };
    }
    let rule = &DST_RULES[entry.dst_idx as usize];
    let (year, _, _) = civil_from_days(epoch_sec.div_euclid(86_400));
    if year < 1918 {
        return i64::from(rule.std_off);
    }
    let (t_start, t_end) = dst_transitions_for_year(rule, year);
    let off = if t_start < t_end {
        if epoch_sec >= t_start && epoch_sec < t_end {
            rule.dst_off
        } else {
            rule.std_off
        }
    } else if epoch_sec >= t_end && epoch_sec < t_start {
        rule.std_off
    } else {
        rule.dst_off
    };
    i64::from(off)
}

fn collect_candidate_offsets(zone: ResolvedZone, wall_ms: i64) -> Vec<i64> {
    let mut offsets = Vec::with_capacity(4);
    let mut push_unique = |o: i64| {
        if !offsets.contains(&o) {
            offsets.push(o);
        }
    };
    match zone {
        ResolvedZone::FixedOffsetSec(off) => push_unique(off),
        ResolvedZone::Iana(entry) => {
            push_unique(zone_offset_sec_at(zone, wall_ms - 90_000_000));
            push_unique(zone_offset_sec_at(zone, wall_ms));
            push_unique(zone_offset_sec_at(zone, wall_ms + 90_000_000));
            if entry.dst_idx >= 0 {
                let rule = &DST_RULES[entry.dst_idx as usize];
                push_unique(i64::from(rule.std_off));
                push_unique(i64::from(rule.dst_off));
            } else if entry.dst_idx == -2 {
                push_unique(3600);
                push_unique(0);
            }
            if entry.first_trans != i64::MIN {
                push_unique(i64::from(entry.lmt_off));
                push_unique(i64::from(entry.std_off));
            }
        }
    }
    // Descending offset => ascending epoch_ms (earlier disambiguation first).
    offsets.sort_unstable_by(|a, b| b.cmp(a));
    offsets
}

fn resolve_wall_ms_in_zone(wall_ms: i64, zone: ResolvedZone) -> Option<i64> {
    for off_sec in collect_candidate_offsets(zone, wall_ms) {
        let cand_ms = wall_ms - off_sec * 1_000;
        if zone_offset_sec_at(zone, cand_ms) == off_sec {
            return Some(cand_ms);
        }
    }
    None
}

fn wall_ms_of_epoch(epoch_ms: i64, zone: ResolvedZone) -> i64 {
    epoch_ms + zone_offset_sec_at(zone, epoch_ms) * 1_000
}

fn local_date_of_epoch(epoch_ms: i64, zone: ResolvedZone) -> PlainDate {
    let wall = wall_ms_of_epoch(epoch_ms, zone);
    PlainDate::from_epoch_days(wall.div_euclid(DAY_MS))
}

// =============================================================================
// instant.ts
// =============================================================================

fn rejected_reason(reason: &str) -> Value {
    json!({ "kind": "rejected", "reason": reason })
}

fn in_four_digit_year_range_f64(epoch: f64) -> Option<i64> {
    if !epoch.is_finite() || epoch.fract() != 0.0 || epoch.abs() > MAX_SAFE_INT_F64 {
        return None;
    }
    let v = epoch as i64;
    if (MIN_FOUR_DIGIT_YEAR_MS..=MAX_FOUR_DIGIT_YEAR_MS).contains(&v) {
        Some(v)
    } else {
        None
    }
}

/// Port of `parseLocalCalendar`.
pub fn parse_local_calendar(date: String, time: String) -> Result<Value, String> {
    let db = date.as_bytes();
    if db.len() != 10 || db[4] != b'-' || db[7] != b'-' {
        return Ok(rejected_reason("malformed"));
    }
    let (Some(year), Some(month), Some(day)) = (
        parse_ascii_digits_u32(&db[0..4]),
        parse_ascii_digits_u32(&db[5..7]),
        parse_ascii_digits_u32(&db[8..10]),
    ) else {
        return Ok(rejected_reason("malformed"));
    };

    let tb = time.as_bytes();
    if tb.len() < 8 || tb[2] != b':' || tb[5] != b':' {
        return Ok(rejected_reason("malformed"));
    }
    let (Some(hour), Some(minute), Some(second)) = (
        parse_ascii_digits_u32(&tb[0..2]),
        parse_ascii_digits_u32(&tb[3..5]),
        parse_ascii_digits_u32(&tb[6..8]),
    ) else {
        return Ok(rejected_reason("malformed"));
    };
    let millisecond = if tb.len() == 8 {
        0
    } else if tb[8] == b'.' {
        let Some(ms) = parse_fraction_ms(&tb[9..]) else {
            return Ok(rejected_reason("malformed"));
        };
        ms
    } else {
        return Ok(rejected_reason("malformed"));
    };

    if year == 0 || hour > 23 || minute > 59 || second > 59 {
        return Ok(rejected_reason("out_of_range"));
    }
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(i64::from(year), month) {
        return Ok(rejected_reason("not_a_calendar_date"));
    }

    Ok(json!({
        "kind": "accepted",
        "time": {
            "year": year,
            "month": month,
            "day": day,
            "hour": hour,
            "minute": minute,
            "second": second,
            "millisecond": millisecond,
        }
    }))
}

/// Port of `parseOffsetInstant`.
pub fn parse_offset_instant(value: String) -> Result<Value, String> {
    let b = value.as_bytes();
    if b.len() < 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
    {
        return Ok(rejected_reason("not_rfc3339"));
    }
    let (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second)) = (
        parse_ascii_digits_u32(&b[0..4]),
        parse_ascii_digits_u32(&b[5..7]),
        parse_ascii_digits_u32(&b[8..10]),
        parse_ascii_digits_u32(&b[11..13]),
        parse_ascii_digits_u32(&b[14..16]),
        parse_ascii_digits_u32(&b[17..19]),
    ) else {
        return Ok(rejected_reason("not_rfc3339"));
    };

    let mut pos = 19usize;
    let millisecond = if b.get(pos) == Some(&b'.') {
        pos += 1;
        let frac_start = pos;
        while b.get(pos).is_some_and(u8::is_ascii_digit) {
            pos += 1;
        }
        let Some(ms) = parse_fraction_ms(&b[frac_start..pos]) else {
            return Ok(rejected_reason("not_rfc3339"));
        };
        ms
    } else {
        0
    };

    let zone_slice = &b[pos..];
    let offset_info: Option<(i64, u32, u32)> = if zone_slice == b"Z" {
        None
    } else if zone_slice.len() == 6 && matches!(zone_slice[0], b'+' | b'-') && zone_slice[3] == b':'
    {
        let (Some(oh), Some(om)) = (
            parse_ascii_digits_u32(&zone_slice[1..3]),
            parse_ascii_digits_u32(&zone_slice[4..6]),
        ) else {
            return Ok(rejected_reason("not_rfc3339"));
        };
        let dir = if zone_slice[0] == b'+' { 1 } else { -1 };
        Some((dir, oh, om))
    } else {
        return Ok(rejected_reason("not_rfc3339"));
    };

    if year == 0 || hour > 23 || minute > 59 || second > 59 {
        return Ok(rejected_reason("out_of_range"));
    }
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(i64::from(year), month) {
        return Ok(rejected_reason("not_a_calendar_date"));
    }

    let local_epoch = utc_ms_from_parts(
        i64::from(year),
        month,
        day,
        hour,
        minute,
        second,
        millisecond,
    );
    match offset_info {
        None => Ok(json!({ "kind": "accepted", "epoch": local_epoch })),
        Some((dir, oh, om)) => {
            if oh > 23 || om > 59 || (dir == -1 && oh == 0 && om == 0) {
                return Ok(rejected_reason("invalid_numeric_offset"));
            }
            let epoch = local_epoch - dir * (i64::from(oh) * 60 + i64::from(om)) * 60_000;
            Ok(json!({ "kind": "accepted", "epoch": epoch }))
        }
    }
}

fn parse_four_digit_year_epoch_inner(value: &str) -> Result<i64, &'static str> {
    let b = value.as_bytes();
    if b.len() != 24
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'.'
        || b[23] != b'Z'
    {
        return Err("not_rfc3339");
    }
    let (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second), Some(ms)) = (
        parse_ascii_digits_u32(&b[0..4]),
        parse_ascii_digits_u32(&b[5..7]),
        parse_ascii_digits_u32(&b[8..10]),
        parse_ascii_digits_u32(&b[11..13]),
        parse_ascii_digits_u32(&b[14..16]),
        parse_ascii_digits_u32(&b[17..19]),
        parse_ascii_digits_u32(&b[20..23]),
    ) else {
        return Err("not_rfc3339");
    };
    if year == 0
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return Err("not_rfc3339");
    }
    if day > days_in_month(i64::from(year), month) {
        return Err("not_a_calendar_date");
    }
    let epoch = utc_ms_from_parts(i64::from(year), month, day, hour, minute, second, ms);
    if !(MIN_FOUR_DIGIT_YEAR_MS..=MAX_FOUR_DIGIT_YEAR_MS).contains(&epoch) {
        return Err("not_a_calendar_date");
    }
    Ok(epoch)
}

/// Port of `fourDigitYearEpoch`.
pub fn four_digit_year_epoch(value: String) -> Result<Value, String> {
    match parse_four_digit_year_epoch_inner(&value) {
        Ok(epoch) => Ok(json!({ "kind": "accepted", "epoch": epoch })),
        Err(reason) => Ok(rejected_reason(reason)),
    }
}

/// Port of `isFourDigitYearInstant`.
pub fn is_four_digit_year_instant(epoch: f64) -> Result<bool, String> {
    Ok(in_four_digit_year_range_f64(epoch).is_some())
}

/// Port of `formatFourDigitYearInstant`.
pub fn format_four_digit_year_instant(epoch: f64) -> Result<Option<String>, String> {
    Ok(in_four_digit_year_range_f64(epoch).map(format_iso_utc))
}

fn canonicalize_time_zone_inner(value: &str) -> Result<String, &'static str> {
    if value.is_empty() {
        return Err("blank");
    }
    if js_trim(value) != value {
        return Err("padded");
    }
    if value != "UTC" && !is_iana_area_location(value) {
        return Err("not_area_location");
    }
    let Some(entry) = lookup_iana_zone(value) else {
        return Err("unsupported");
    };
    let canonical = entry.canonical_name();
    if canonical != "UTC" && !is_iana_area_location(&canonical) {
        return Err("not_canonical_shape");
    }
    Ok(canonical)
}

/// Port of `canonicalizeTimeZone`.
pub fn canonicalize_time_zone(value: String) -> Result<Value, String> {
    match canonicalize_time_zone_inner(&value) {
        Ok(tz) => Ok(json!({ "kind": "accepted", "timeZone": tz })),
        Err(reason) => Ok(rejected_reason(reason)),
    }
}

/// Port of `canonicalClientTimeZone`.
pub fn canonical_client_time_zone(value: String) -> Result<Option<String>, String> {
    Ok(canonicalize_time_zone_inner(&value).ok())
}

fn read_temporal_int(obj: &Map<String, Value>, key: &str, required: bool) -> Result<i64, String> {
    let val = obj.get(key);
    let Some(v) = val.filter(|v| !js::is_undefined(v)) else {
        if required {
            return Err(format!("TypeError: missing required property {key}"));
        }
        return Ok(0);
    };
    let num = if let Some(n) = js::as_number(v) {
        n
    } else {
        match v {
            Value::Null => 0.0,
            Value::Bool(b) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            Value::String(s) => {
                let t = js_trim(s);
                if t.is_empty() {
                    0.0
                } else {
                    t.parse::<f64>().unwrap_or(f64::NAN)
                }
            }
            _ => f64::NAN,
        }
    };
    if !num.is_finite() {
        return Err("RangeError: invalid number value".into());
    }
    let tr = num.trunc();
    if tr < -SAFE_INT_BOUND_F64 || tr > SAFE_INT_BOUND_F64 {
        return Err("RangeError: date/time value is outside of supported range".into());
    }
    Ok(tr as i64)
}

struct RawCalendarFields {
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
    millisecond: i64,
}

/// Parse a basic RFC 9557 PlainDateTime string (`YYYY-MM-DD`, `YYYY-MM-DDTHH:mm(:ss(.fff)?)?`),
/// matching `Temporal.PlainDateTime.from(string, { overflow: 'reject' })`.
fn parse_rfc9557_plain_date_time(s: &str) -> Result<RawCalendarFields, String> {
    let err = || format!("RangeError: invalid RFC 9557 string: {s}");
    let b = s.as_bytes();
    if b.len() < 10 || b[4] != b'-' || b[7] != b'-' {
        return Err(err());
    }
    let (Some(y), Some(mo), Some(d)) = (
        parse_ascii_digits_u32(&b[0..4]),
        parse_ascii_digits_u32(&b[5..7]),
        parse_ascii_digits_u32(&b[8..10]),
    ) else {
        return Err(err());
    };
    if b.len() == 10 {
        return Ok(RawCalendarFields {
            year: i64::from(y),
            month: i64::from(mo),
            day: i64::from(d),
            hour: 0,
            minute: 0,
            second: 0,
            millisecond: 0,
        });
    }
    if !matches!(b[10], b'T' | b't' | b' ') {
        return Err(err());
    }
    let rest = &b[11..];
    if rest.len() < 5 || rest[2] != b':' {
        return Err(err());
    }
    let (Some(h), Some(mi)) = (
        parse_ascii_digits_u32(&rest[0..2]),
        parse_ascii_digits_u32(&rest[3..5]),
    ) else {
        return Err(err());
    };
    if rest.len() == 5 {
        return Ok(RawCalendarFields {
            year: i64::from(y),
            month: i64::from(mo),
            day: i64::from(d),
            hour: i64::from(h),
            minute: i64::from(mi),
            second: 0,
            millisecond: 0,
        });
    }
    if rest.len() < 8 || rest[5] != b':' {
        return Err(err());
    }
    let Some(sec) = parse_ascii_digits_u32(&rest[6..8]) else {
        return Err(err());
    };
    let ms = if rest.len() == 8 {
        0
    } else if matches!(rest[8], b'.' | b',')
        && rest.len() > 9
        && rest.len() <= 18
        && rest[9..].iter().all(u8::is_ascii_digit)
    {
        let frac = &rest[9..];
        let d0 = u32::from(frac[0] - b'0');
        let d1 = frac.get(1).map_or(0, |&c| u32::from(c - b'0'));
        let d2 = frac.get(2).map_or(0, |&c| u32::from(c - b'0'));
        d0 * 100 + d1 * 10 + d2
    } else {
        return Err(err());
    };
    Ok(RawCalendarFields {
        year: i64::from(y),
        month: i64::from(mo),
        day: i64::from(d),
        hour: i64::from(h),
        minute: i64::from(mi),
        second: i64::from(sec),
        millisecond: i64::from(ms),
    })
}

/// Port of `resolveLocalInstant`.
pub fn resolve_local_instant(time: Value, time_zone: String) -> Result<Option<f64>, String> {
    let RawCalendarFields {
        year,
        month,
        day,
        hour,
        minute,
        second,
        millisecond,
    } = if let Some(s) = time.as_str() {
        parse_rfc9557_plain_date_time(s)?
    } else if let Some(raw_obj) = time.as_object() {
        let obj = if raw_obj.len() == 1 {
            if let Some(inner) = raw_obj.get("$object").and_then(Value::as_object) {
                inner
            } else if raw_obj.contains_key("$utf16") {
                return Err("RangeError: invalid RFC 9557 string".into());
            } else if raw_obj.contains_key("$undefined")
                || raw_obj.contains_key("$num")
                || raw_obj.contains_key("$bigint")
            {
                return Err("TypeError: expected LocalCalendarTime object".into());
            } else {
                raw_obj
            }
        } else {
            raw_obj
        };
        RawCalendarFields {
            year: read_temporal_int(obj, "year", true)?,
            month: read_temporal_int(obj, "month", true)?,
            day: read_temporal_int(obj, "day", true)?,
            hour: read_temporal_int(obj, "hour", false)?,
            minute: read_temporal_int(obj, "minute", false)?,
            second: read_temporal_int(obj, "second", false)?,
            millisecond: read_temporal_int(obj, "millisecond", false)?,
        }
    } else {
        return Err("TypeError: expected LocalCalendarTime object".into());
    };

    if month < 1 || day < 1 {
        return Err(
            "RangeError: Cannot convert a number less than one to a positive integer".into(),
        );
    }
    if month > 12 {
        return Err(format!(
            "RangeError: value out of range: 1 <= {month} <= 12"
        ));
    }
    if !(-271_821..=275_760).contains(&year) {
        return Err("RangeError: date/time value is outside of supported range".into());
    }
    let dim = i64::from(days_in_month(year, month as u32));
    if day > dim {
        return Err(format!(
            "RangeError: value out of range: 1 <= {day} <= {dim}"
        ));
    }
    if !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=59).contains(&second)
        || !(0..=999).contains(&millisecond)
    {
        return Err("RangeError: time field value out of range".into());
    }

    let wall_ms = utc_ms_from_parts(
        year,
        month as u32,
        day as u32,
        hour as u32,
        minute as u32,
        second as u32,
        millisecond as u32,
    );
    if !((MIN_TEMPORAL_EPOCH_MS - DAY_MS)..=(MAX_TEMPORAL_EPOCH_MS + DAY_MS)).contains(&wall_ms) {
        return Err("RangeError: date/time value is outside of supported range".into());
    }

    let Some(zone) = resolve_zone_for_temporal(&time_zone) else {
        return Err(format!("RangeError: Unrecognized time zone {time_zone}"));
    };

    let Some(resolved_ms) = resolve_wall_ms_in_zone(wall_ms, zone) else {
        return Ok(None);
    };
    if !(MIN_TEMPORAL_EPOCH_MS..=MAX_TEMPORAL_EPOCH_MS).contains(&resolved_ms) {
        return Err("RangeError: date/time value is outside of supported range".into());
    }
    Ok(Some(resolved_ms as f64))
}

// =============================================================================
// duration.ts
// =============================================================================

/// Port of `durationFromMilliseconds`.
pub fn duration_from_milliseconds(milliseconds: f64) -> Result<f64, String> {
    if !milliseconds.is_finite() {
        return Err(format!(
            "TypeError: duration milliseconds must be finite, got {}",
            js::number_to_string(milliseconds)
        ));
    }
    if milliseconds.abs() > MAX_SAFE_INT_F64 {
        return Err(format!(
            "TypeError: duration milliseconds must not exceed {MAX_SAFE_INT_I64} so its parts stay exact, got {}",
            js::number_to_string(milliseconds)
        ));
    }
    Ok(milliseconds)
}

/// Port of `durationDecompose`.
pub fn duration_decompose(milliseconds: f64) -> Result<Value, String> {
    let span = duration_from_milliseconds(milliseconds)?;
    if span < 0.0 {
        return Err("RangeError: a negative duration has no whole-part decomposition".into());
    }
    let total_seconds = (span / 1_000.0).floor();
    let mut seconds = total_seconds;
    let days = (seconds / 86_400.0).floor();
    seconds %= 86_400.0;
    let hours = (seconds / 3_600.0).floor();
    seconds %= 3_600.0;
    let minutes = (seconds / 60.0).floor();
    seconds %= 60.0;
    let rem_ms = span - total_seconds * 1_000.0;
    Ok(json!({
        "days": js::number(days),
        "hours": js::number(hours),
        "minutes": js::number(minutes),
        "seconds": js::number(seconds),
        "milliseconds": js::number(rem_ms),
    }))
}

// =============================================================================
// recurrence.ts
// =============================================================================

struct RecurrenceError {
    reason: &'static str,
    detail: String,
}

impl RecurrenceError {
    fn new(reason: &'static str, detail: impl Into<String>) -> Self {
        Self {
            reason,
            detail: detail.into(),
        }
    }

    fn to_json(&self) -> Value {
        json!({
            "kind": "rejected",
            "reason": self.reason,
            "detail": self.detail,
        })
    }
}

fn recurrence_decision_inner(scheduled_at: &str, accepted_at: f64) -> Result<(i64, i64), String> {
    let saved = parse_four_digit_year_epoch_inner(scheduled_at);
    let accepted = in_four_digit_year_range_f64(accepted_at);
    match (saved, accepted) {
        (Ok(saved_epoch), Some(acc_epoch)) if acc_epoch >= saved_epoch => Ok((saved_epoch, acc_epoch)),
        _ => Err(
            "RangeError: Recurrence decision must be representable and at or after its committed target"
                .into(),
        ),
    }
}

/// Port of `recurrenceDecision`.
pub fn recurrence_decision(scheduled_at: String, accepted_at: f64) -> Result<f64, String> {
    let (saved, _) = recurrence_decision_inner(&scheduled_at, accepted_at)?;
    Ok(saved as f64)
}

// =============================================================================
// cron.ts
// =============================================================================

#[derive(Clone, Copy)]
struct CronFieldSpec {
    name: &'static str,
    min: u32,
    max: u32,
    canonical_max: u32,
}

const CRON_FIELDS: [CronFieldSpec; 5] = [
    CronFieldSpec {
        name: "minute",
        min: 0,
        max: 59,
        canonical_max: 59,
    },
    CronFieldSpec {
        name: "hour",
        min: 0,
        max: 23,
        canonical_max: 23,
    },
    CronFieldSpec {
        name: "day-of-month",
        min: 1,
        max: 31,
        canonical_max: 31,
    },
    CronFieldSpec {
        name: "month",
        min: 1,
        max: 12,
        canonical_max: 12,
    },
    CronFieldSpec {
        name: "day-of-week",
        min: 0,
        max: 7,
        canonical_max: 6,
    },
];

struct ParsedCronField {
    values: Vec<u32>,
    canonical: String,
    star: bool,
}

struct CronRule {
    expression: String,
    time_zone: String,
    zone: ResolvedZone,
    minutes: Vec<u32>,
    hours: Vec<u32>,
    days_of_month: Vec<u32>,
    months: Vec<u32>,
    days_of_week: Vec<u32>,
    day_of_month_star: bool,
    day_of_week_star: bool,
}

fn invalid_cron_field(spec: CronFieldSpec, element: &str) -> RecurrenceError {
    let quoted = serde_json::to_string(element).unwrap_or_else(|_| format!("\"{element}\""));
    let suffix = "or a comma-separated list of those.";
    RecurrenceError::new(
        "syntax",
        format!(
            "cron.expression {} field element {quoted} must be *, a value, a-b, */n, a-b/n, {suffix}",
            spec.name
        ),
    )
}

fn cron_field_value(text: &str, spec: CronFieldSpec) -> Result<u32, RecurrenceError> {
    let Some(val) = parse_ascii_u64_safe(text) else {
        return Err(RecurrenceError::new(
            "syntax",
            format!(
                "cron.expression {} field value {text} is outside {}-{}.",
                spec.name, spec.min, spec.max
            ),
        ));
    };
    if val < i64::from(spec.min) || val > i64::from(spec.max) {
        return Err(RecurrenceError::new(
            "syntax",
            format!(
                "cron.expression {} field value {text} is outside {}-{}.",
                spec.name, spec.min, spec.max
            ),
        ));
    }
    Ok(val as u32)
}

fn cron_field_step(text: &str, spec: CronFieldSpec) -> Result<i64, RecurrenceError> {
    let Some(step) = parse_ascii_u64_safe(text) else {
        return Err(RecurrenceError::new(
            "syntax",
            format!(
                "cron.expression {} field step must be a positive integer.",
                spec.name
            ),
        ));
    };
    if step < 1 {
        return Err(RecurrenceError::new(
            "syntax",
            format!(
                "cron.expression {} field step must be a positive integer.",
                spec.name
            ),
        ));
    }
    Ok(step)
}

fn cron_field_values(raw: &str, spec: CronFieldSpec) -> Result<Vec<u32>, RecurrenceError> {
    let mut matched = BTreeSet::new();
    for element in raw.split(',') {
        if element.is_empty() {
            return Err(RecurrenceError::new(
                "syntax",
                format!(
                    "cron.expression {} field must not contain an empty list element.",
                    spec.name
                ),
            ));
        }
        if element == "*" {
            for v in spec.min..=spec.max {
                matched.insert(v);
            }
            continue;
        }
        if let Some(rest) = element.strip_prefix('*') {
            let Some(step_text) = rest.strip_prefix('/') else {
                return Err(invalid_cron_field(spec, element));
            };
            if step_text.is_empty() || !step_text.bytes().all(|b| b.is_ascii_digit()) {
                return Err(invalid_cron_field(spec, element));
            }
            let step = cron_field_step(step_text, spec)?;
            let mut v = i64::from(spec.min);
            while v <= i64::from(spec.max) {
                matched.insert(v as u32);
                v = match v.checked_add(step) {
                    Some(n) => n,
                    None => break,
                };
            }
            continue;
        }
        // ^(\d+)(?:-(\d+))?(?:/(\d+))?$
        let (range_part, step_part) = match element.split_once('/') {
            Some((r, s)) => (r, Some(s)),
            None => (element, None),
        };
        if let Some(s) = step_part
            && (s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()))
        {
            return Err(invalid_cron_field(spec, element));
        }
        let (start_text, end_text) = match range_part.split_once('-') {
            Some((a, b)) => (a, Some(b)),
            None => (range_part, None),
        };
        if start_text.is_empty() || !start_text.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid_cron_field(spec, element));
        }
        if let Some(e) = end_text
            && (e.is_empty() || !e.bytes().all(|b| b.is_ascii_digit()))
        {
            return Err(invalid_cron_field(spec, element));
        }
        let start = cron_field_value(start_text, spec)?;
        let Some(end_str) = end_text else {
            if step_part.is_some() {
                return Err(invalid_cron_field(spec, element));
            }
            matched.insert(start);
            continue;
        };
        let last = cron_field_value(end_str, spec)?;
        if start > last {
            return Err(RecurrenceError::new(
                "syntax",
                format!(
                    "cron.expression {} field range {start}-{last} is inverted.",
                    spec.name
                ),
            ));
        }
        let step = match step_part {
            None => 1i64,
            Some(s) => cron_field_step(s, spec)?,
        };
        let mut v = i64::from(start);
        while v <= i64::from(last) {
            matched.insert(v as u32);
            v = match v.checked_add(step) {
                Some(n) => n,
                None => break,
            };
        }
    }
    let mut folded = BTreeSet::new();
    for v in matched {
        let f = if spec.canonical_max != spec.max && v == spec.max {
            spec.min
        } else {
            v
        };
        folded.insert(f);
    }
    Ok(folded.into_iter().collect())
}

fn encode_cron_field(values: &[u32]) -> String {
    if values.len() == 1 {
        return values[0].to_string();
    }
    let first = values[0];
    let last = values[values.len() - 1];
    let step = values[1] - first;
    let uniform = values.windows(2).all(|w| w[1] - w[0] == step);
    if uniform {
        return if step == 1 {
            format!("{first}-{last}")
        } else {
            format!("{first}-{last}/{step}")
        };
    }
    let mut parts = Vec::new();
    let mut run_start = first;
    for i in 1..values.len() {
        let cur = values[i];
        let prev = values[i - 1];
        if cur == prev + 1 {
            continue;
        }
        parts.push(if run_start == prev {
            run_start.to_string()
        } else {
            format!("{run_start}-{prev}")
        });
        run_start = cur;
    }
    let final_val = values[values.len() - 1];
    parts.push(if run_start == final_val {
        run_start.to_string()
    } else {
        format!("{run_start}-{final_val}")
    });
    parts.join(",")
}

fn star_walk(spec: CronFieldSpec, step: u32) -> Vec<u32> {
    let mut walked = BTreeSet::new();
    let mut v = spec.min;
    while v <= spec.max {
        let f = if spec.canonical_max != spec.max && v == spec.max {
            spec.min
        } else {
            v
        };
        walked.insert(f);
        v += step;
    }
    walked.into_iter().collect()
}

fn encode_star_cron_field(values: &[u32], spec: CronFieldSpec) -> String {
    if values.len() == (spec.canonical_max - spec.min + 1) as usize {
        return "*".into();
    }
    let mut best_step = 1u32;
    let mut best_walk: Vec<u32> = Vec::new();
    for step in 1..=(spec.max - spec.min + 1) {
        let walk = star_walk(spec, step);
        if walk.len() > best_walk.len() && walk.iter().all(|v| values.binary_search(v).is_ok()) {
            best_step = step;
            best_walk = walk;
        }
    }
    let remaining: Vec<u32> = values
        .iter()
        .copied()
        .filter(|v| best_walk.binary_search(v).is_err())
        .collect();
    let walk_text = format!("*/{best_step}");
    if remaining.is_empty() {
        walk_text
    } else {
        format!("{walk_text},{}", encode_cron_field(&remaining))
    }
}

fn parse_cron_field(raw: &str, spec: CronFieldSpec) -> Result<ParsedCronField, RecurrenceError> {
    let values = cron_field_values(raw, spec)?;
    let star = raw.starts_with('*');
    let canonical = if star {
        encode_star_cron_field(&values, spec)
    } else {
        encode_cron_field(&values)
    };
    Ok(ParsedCronField {
        values,
        canonical,
        star,
    })
}

fn parse_cron_rule(expression: &str, time_zone: &str) -> Result<CronRule, RecurrenceError> {
    if expression.is_empty() || js_trim(expression) != expression {
        return Err(RecurrenceError::new(
            "syntax",
            "cron.expression must be a non-empty trimmed string.",
        ));
    }
    let fields = js_split_ws(expression);
    if fields.len() != 5 {
        let head = "cron.expression must contain exactly five whitespace-separated fields: ";
        let tail = "minute hour day-of-month month day-of-week.";
        return Err(RecurrenceError::new("syntax", format!("{head}{tail}")));
    }
    let minute = parse_cron_field(fields[0], CRON_FIELDS[0])?;
    let hour = parse_cron_field(fields[1], CRON_FIELDS[1])?;
    let dom = parse_cron_field(fields[2], CRON_FIELDS[2])?;
    let month = parse_cron_field(fields[3], CRON_FIELDS[3])?;
    let dow = parse_cron_field(fields[4], CRON_FIELDS[4])?;

    let Ok(canonical_tz) = canonicalize_time_zone_inner(time_zone) else {
        return Err(RecurrenceError::new(
            "time_zone",
            "Cron requires a valid UTC or IANA Area/Location zone.",
        ));
    };
    let Some(entry) = lookup_iana_zone(&canonical_tz) else {
        return Err(RecurrenceError::new(
            "time_zone",
            "Cron requires a valid UTC or IANA Area/Location zone.",
        ));
    };

    let expr = format!(
        "{} {} {} {} {}",
        minute.canonical, hour.canonical, dom.canonical, month.canonical, dow.canonical
    );
    Ok(CronRule {
        expression: expr,
        time_zone: canonical_tz,
        zone: ResolvedZone::Iana(entry),
        minutes: minute.values,
        hours: hour.values,
        days_of_month: dom.values,
        months: month.values,
        days_of_week: dow.values,
        day_of_month_star: dom.star,
        day_of_week_star: dow.star,
    })
}

impl CronRule {
    fn date_matches(&self, date: PlainDate) -> bool {
        if self.months.binary_search(&date.month).is_err() {
            return false;
        }
        let dom_match = self.days_of_month.binary_search(&date.day).is_ok();
        let dow_match = self
            .days_of_week
            .binary_search(&date.cron_weekday())
            .is_ok();
        if !self.day_of_month_star && !self.day_of_week_star {
            dom_match || dow_match
        } else {
            dom_match && dow_match
        }
    }

    fn resolve_minute(&self, date: PlainDate, hour: u32, minute: u32) -> Option<i64> {
        let wall_ms = utc_ms_from_parts(date.year, date.month, date.day, hour, minute, 0, 0);
        resolve_wall_ms_in_zone(wall_ms, self.zone)
    }

    fn next_target(&self, floor: i64) -> Option<String> {
        let wall_floor = wall_ms_of_epoch(floor, self.zone);
        let (fy, fm, fd, fh, fmi, _, _) = utc_parts_from_ms(wall_floor);
        let first_date = PlainDate {
            year: fy,
            month: fm,
            day: fd,
        };
        let floor_minute = fh * 60 + fmi;
        let ceiling = PlainDate {
            year: 10_000,
            month: 1,
            day: 1,
        };
        let horizon = first_date.add_years(CRON_SEARCH_HORIZON_YEARS);
        let last_date = horizon.min(ceiling);

        let mut date = first_date;
        while date <= last_date {
            if self.months.binary_search(&date.month).is_err() {
                date = date.next_month_first();
                continue;
            }
            if self.date_matches(date) {
                for &h in &self.hours {
                    for &m in &self.minutes {
                        let min_of_day = h * 60 + m;
                        if date == first_date && min_of_day < floor_minute {
                            continue;
                        }
                        let Some(target) = self.resolve_minute(date, h, m) else {
                            continue;
                        };
                        if target > MAX_FOUR_DIGIT_YEAR_MS {
                            return None;
                        }
                        if target >= MIN_FOUR_DIGIT_YEAR_MS && target > floor {
                            return Some(format_iso_utc(target));
                        }
                    }
                }
            }
            date = date.add_days(1);
        }
        None
    }

    fn latest_occurrence(&self, decision: i64, saved_target: i64) -> i64 {
        let mut date = PlainDate::from_epoch_days(decision.div_euclid(DAY_MS) + 1);
        let floor_date = local_date_of_epoch(MIN_FOUR_DIGIT_YEAR_MS, self.zone);
        let horizon = date.add_years(-CRON_SEARCH_HORIZON_YEARS);
        let first_date = horizon.max(floor_date);

        while date >= first_date {
            if self.months.binary_search(&date.month).is_err() {
                date = date.prev_month_last();
                continue;
            }
            if self.date_matches(date) {
                let mut earliest: Option<i64> = None;
                'find_earliest: for &h in &self.hours {
                    for &m in &self.minutes {
                        if let Some(t) = self.resolve_minute(date, h, m) {
                            earliest = Some(t);
                            break 'find_earliest;
                        }
                    }
                }
                if let Some(e) = earliest
                    && e > decision
                {
                    date = date.add_days(-1);
                    continue;
                }
                for &h in self.hours.iter().rev() {
                    for &m in self.minutes.iter().rev() {
                        let Some(cand) = self.resolve_minute(date, h, m) else {
                            continue;
                        };
                        if cand > decision || cand < MIN_FOUR_DIGIT_YEAR_MS {
                            continue;
                        }
                        return cand.max(saved_target);
                    }
                }
            }
            date = date.add_days(-1);
        }
        saved_target
    }
}

/// Port of `cronParse`.
pub fn cron_parse(expression: String, time_zone: String) -> Result<Value, String> {
    match parse_cron_rule(&expression, &time_zone) {
        Ok(rule) => Ok(json!({
            "kind": "accepted",
            "expression": rule.expression,
            "timeZone": rule.time_zone,
            "fields": {
                "expression": rule.expression,
                "minutes": rule.minutes,
                "hours": rule.hours,
                "daysOfMonth": rule.days_of_month,
                "months": rule.months,
                "daysOfWeek": rule.days_of_week,
                "dayOfMonthStar": rule.day_of_month_star,
                "dayOfWeekStar": rule.day_of_week_star,
            }
        })),
        Err(err) => Ok(err.to_json()),
    }
}

/// Port of `cronNext`.
pub fn cron_next(expression: String, time_zone: String, after: f64) -> Result<Value, String> {
    let rule = match parse_cron_rule(&expression, &time_zone) {
        Ok(r) => r,
        Err(err) => return Ok(err.to_json()),
    };
    let Some(after_ms) = in_four_digit_year_range_f64(after) else {
        return Err("RangeError: Cron lower bound must be a four-digit-year instant".into());
    };
    Ok(match rule.next_target(after_ms) {
        Some(next) => json!({ "kind": "accepted", "nextScheduledAt": next }),
        None => json!({ "kind": "accepted" }),
    })
}

/// Port of `cronResolve`.
pub fn cron_resolve(
    expression: String,
    time_zone: String,
    scheduled_at: String,
    accepted_at: f64,
) -> Result<Value, String> {
    let rule = match parse_cron_rule(&expression, &time_zone) {
        Ok(r) => r,
        Err(err) => return Ok(err.to_json()),
    };
    let (saved_target, acc_ms) = recurrence_decision_inner(&scheduled_at, accepted_at)?;
    let occ_ms = rule.latest_occurrence(acc_ms, saved_target);
    let occurrence_at = format_iso_utc(occ_ms);
    let next = rule.next_target(acc_ms);
    Ok(match next {
        Some(next_at) => json!({
            "kind": "accepted",
            "occurrenceAt": occurrence_at,
            "nextScheduledAt": next_at,
        }),
        None => json!({
            "kind": "accepted",
            "occurrenceAt": occurrence_at,
        }),
    })
}

// =============================================================================
// rrule.ts + pure-Rust RFC 5545 rrule@2.8.1 engine
// =============================================================================

const MAX_RRULE_COUNT: i64 = 1_000;
const MAX_PERIOD_CANDIDATES: i64 = 10_080;
const MAX_SET_POSITIONS: usize = 31;
const MIN_RRULE_YEAR: u32 = 100;
const CYCLE_DAYS: i128 = 146_097;
const CYCLE_MS: i128 = CYCLE_DAYS * (DAY_MS as i128);

const RRULE_WEEKDAYS: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
const SUPPORTED_RRULE_PARTS: [&str; 14] = [
    "FREQ",
    "INTERVAL",
    "COUNT",
    "UNTIL",
    "WKST",
    "BYSECOND",
    "BYMINUTE",
    "BYHOUR",
    "BYDAY",
    "BYMONTHDAY",
    "BYYEARDAY",
    "BYWEEKNO",
    "BYMONTH",
    "BYSETPOS",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum RRuleFreq {
    Minutely,
    Hourly,
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

impl RRuleFreq {
    fn as_str(self) -> &'static str {
        match self {
            Self::Minutely => "MINUTELY",
            Self::Hourly => "HOURLY",
            Self::Daily => "DAILY",
            Self::Weekly => "WEEKLY",
            Self::Monthly => "MONTHLY",
            Self::Yearly => "YEARLY",
        }
    }

    fn cycle_periods(self) -> i128 {
        match self {
            Self::Minutely => 210_379_680,
            Self::Hourly => 3_506_328,
            Self::Daily => 146_097,
            Self::Weekly => 20_871,
            Self::Monthly => 4_800,
            Self::Yearly => 400,
        }
    }
}

#[derive(Clone, Copy)]
struct ByDayEntry {
    weekday: usize,
    ordinal: Option<i32>,
}

struct PreparedRRule {
    normalized: String,
    time_zone: String,
    zone: ResolvedZone,
    start: i64,
    frequency: RRuleFreq,
    interval: i64,
    week_start: usize,
    count: Option<i64>,
    limit: i64,
    invalid_run_limit: i128,
    // Expanded options (with DTSTART defaults applied, time lists sorted ascending)
    bymonth: Vec<u32>,
    byweekno: Vec<i32>,
    byyearday: Vec<i32>,
    bymonthday: Vec<i32>,
    bynmonthday: Vec<i32>,
    byweekday: Vec<usize>,
    bynweekday: Vec<(usize, i32)>,
    byhour: Vec<u32>,
    byminute: Vec<u32>,
    bysecond: Vec<u32>,
    bysetpos: Vec<i32>,
}

fn rrule_basic_time(field: &str, text: &str) -> Result<i64, RecurrenceError> {
    let b = text.as_bytes();
    let msg = format!("{field} must be a real calendar date and time in years 0100 through 9999.");
    if b.len() != 15 || b[8] != b'T' {
        return Err(RecurrenceError::new("syntax", msg));
    }
    let (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second)) = (
        parse_ascii_digits_u32(&b[0..4]),
        parse_ascii_digits_u32(&b[4..6]),
        parse_ascii_digits_u32(&b[6..8]),
        parse_ascii_digits_u32(&b[9..11]),
        parse_ascii_digits_u32(&b[11..13]),
        parse_ascii_digits_u32(&b[13..15]),
    ) else {
        return Err(RecurrenceError::new("syntax", msg));
    };
    if year < MIN_RRULE_YEAR
        || !(1..=12).contains(&month)
        || day < 1
        || day > days_in_month(i64::from(year), month)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return Err(RecurrenceError::new("syntax", msg));
    }
    Ok(utc_ms_from_parts(
        i64::from(year),
        month,
        day,
        hour,
        minute,
        second,
        0,
    ))
}

fn rrule_lines(value: &str) -> Result<(String, String), RecurrenceError> {
    let normalized = value.replace("\r\n", "\n");
    let trimmed = js_trim(&normalized);
    let lines: Vec<&str> = trimmed
        .split('\n')
        .map(js_trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.len() != 2 || !lines[0].starts_with("DTSTART") || !lines[1].starts_with("RRULE:") {
        return Err(RecurrenceError::new(
            "syntax",
            "rrule must contain one DTSTART line followed by one RRULE line.",
        ));
    }
    Ok((lines[0].to_owned(), lines[1].to_owned()))
}

fn is_15_basic_dt(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 15
        && b[8] == b'T'
        && b[0..8].iter().all(u8::is_ascii_digit)
        && b[9..15].iter().all(u8::is_ascii_digit)
}

fn parse_rrule_start(line: &str) -> Result<(String, ResolvedZone, i64), RecurrenceError> {
    if let Some(rest) = line.strip_prefix("DTSTART:")
        && rest.len() == 16
        && rest.ends_with('Z')
        && is_15_basic_dt(&rest[..15])
    {
        let start = rrule_basic_time("DTSTART", &rest[..15])?;
        let Some(utc) = lookup_iana_zone("UTC") else {
            return Err(RecurrenceError::new(
                "time_zone",
                "TZID must be UTC or a valid IANA Area/Location name.",
            ));
        };
        return Ok(("UTC".to_owned(), ResolvedZone::Iana(utc), start));
    }
    if let Some(rest) = line.strip_prefix("DTSTART;TZID=")
        && let Some((tz_raw, dt_part)) = rest.split_once(':')
        && !tz_raw.is_empty()
        && !tz_raw.contains(';')
        && is_15_basic_dt(dt_part)
    {
        let Ok(canonical_tz) = canonicalize_time_zone_inner(tz_raw) else {
            return Err(RecurrenceError::new(
                "time_zone",
                "TZID must be UTC or a valid IANA Area/Location name.",
            ));
        };
        let Some(entry) = lookup_iana_zone(&canonical_tz) else {
            return Err(RecurrenceError::new(
                "time_zone",
                "TZID must be UTC or a valid IANA Area/Location name.",
            ));
        };
        let start = rrule_basic_time("DTSTART", dt_part)?;
        return Ok((canonical_tz, ResolvedZone::Iana(entry), start));
    }
    Err(RecurrenceError::new(
        "syntax",
        "DTSTART must use UTC with Z or a local date-time with an explicit TZID.",
    ))
}

fn parse_rrule_parts(line: &str) -> Result<BTreeMap<String, String>, RecurrenceError> {
    let body = line.strip_prefix("RRULE:").unwrap_or("");
    let mut parts = BTreeMap::new();
    for component in body.split(';') {
        let Some((key, text)) = component.split_once('=') else {
            return Err(RecurrenceError::new(
                "syntax",
                "RRULE fields must be non-empty and unique.",
            ));
        };
        if key.is_empty() || text.is_empty() || parts.contains_key(key) {
            return Err(RecurrenceError::new(
                "syntax",
                "RRULE fields must be non-empty and unique.",
            ));
        }
        if !SUPPORTED_RRULE_PARTS.contains(&key) {
            return Err(RecurrenceError::new(
                "syntax",
                format!("RRULE supports only {}.", SUPPORTED_RRULE_PARTS.join(", ")),
            ));
        }
        parts.insert(key.to_owned(), text.to_owned());
    }
    Ok(parts)
}

fn parse_rrule_freq(text: Option<&str>) -> Result<RRuleFreq, RecurrenceError> {
    let Some(t) = text else {
        return Err(RecurrenceError::new("syntax", "RRULE must contain FREQ."));
    };
    match t {
        "SECONDLY" => Err(RecurrenceError::new(
            "density",
            "FREQ=SECONDLY is not supported; occurrences must be at least 60 seconds apart.",
        )),
        "MINUTELY" => Ok(RRuleFreq::Minutely),
        "HOURLY" => Ok(RRuleFreq::Hourly),
        "DAILY" => Ok(RRuleFreq::Daily),
        "WEEKLY" => Ok(RRuleFreq::Weekly),
        "MONTHLY" => Ok(RRuleFreq::Monthly),
        "YEARLY" => Ok(RRuleFreq::Yearly),
        _ => Err(RecurrenceError::new(
            "syntax",
            "FREQ must be MINUTELY, HOURLY, DAILY, WEEKLY, MONTHLY, or YEARLY.",
        )),
    }
}

fn parse_positive_rrule_val(
    text: Option<&str>,
    max: i64,
    message: &str,
) -> Result<Option<i64>, RecurrenceError> {
    let Some(t) = text else {
        return Ok(None);
    };
    let Some(val) = parse_ascii_u64_safe(t) else {
        return Err(RecurrenceError::new("syntax", message));
    };
    if val < 1 || val > max {
        return Err(RecurrenceError::new("syntax", message));
    }
    Ok(Some(val))
}

fn parse_rrule_until(text: Option<&str>) -> Result<Option<i64>, RecurrenceError> {
    let Some(t) = text else {
        return Ok(None);
    };
    if t.len() != 16 || !t.ends_with('Z') || !is_15_basic_dt(&t[..15]) {
        return Err(RecurrenceError::new(
            "syntax",
            "UNTIL must be an absolute UTC date-time ending in Z.",
        ));
    }
    Ok(Some(rrule_basic_time("UNTIL", &t[..15])?))
}

fn parse_rrule_wkst(text: Option<&str>) -> Result<usize, RecurrenceError> {
    let t = text.unwrap_or("MO");
    RRULE_WEEKDAYS.iter().position(|&w| w == t).ok_or_else(|| {
        RecurrenceError::new("syntax", "WKST must be MO, TU, WE, TH, FR, SA, or SU.")
    })
}

fn parse_rrule_list(
    key: &str,
    text: &str,
    min: i32,
    max: i32,
) -> Result<Vec<i32>, RecurrenceError> {
    let signed = min < 0;
    let mut values = Vec::new();
    let mut seen = BTreeSet::new();
    for item in text.split(',') {
        let parsed = if signed {
            parse_ascii_i64_signed(item)
        } else {
            parse_ascii_u64_safe(item)
        };
        let Some(v) = parsed else {
            return Err(RecurrenceError::new(
                "syntax",
                format!(
                    "{key} values must be integers from {min} to {max}{}.",
                    if signed { ", excluding 0" } else { "" }
                ),
            ));
        };
        if v < i64::from(min) || v > i64::from(max) || (signed && v == 0) {
            return Err(RecurrenceError::new(
                "syntax",
                format!(
                    "{key} values must be integers from {min} to {max}{}.",
                    if signed { ", excluding 0" } else { "" }
                ),
            ));
        }
        let v32 = v as i32;
        if !seen.insert(v32) {
            return Err(RecurrenceError::new(
                "syntax",
                format!("{key} values must be unique."),
            ));
        }
        values.push(v32);
    }
    Ok(values)
}

fn parse_rrule_byday(text: Option<&str>) -> Result<Option<Vec<ByDayEntry>>, RecurrenceError> {
    let Some(t) = text else {
        return Ok(None);
    };
    let mut entries = Vec::new();
    let mut seen = BTreeSet::new();
    for selector in t.split(',') {
        if selector.len() < 2 {
            return Err(RecurrenceError::new(
                "syntax",
                "BYDAY contains an invalid weekday selector.",
            ));
        }
        let split_at = selector.len() - 2;
        if !selector.is_char_boundary(split_at) {
            return Err(RecurrenceError::new(
                "syntax",
                "BYDAY contains an invalid weekday selector.",
            ));
        }
        let (ord_str, wd_str) = selector.split_at(split_at);
        let Some(weekday) = RRULE_WEEKDAYS.iter().position(|&w| w == wd_str) else {
            return Err(RecurrenceError::new(
                "syntax",
                "BYDAY contains an invalid weekday selector.",
            ));
        };
        let ordinal = if ord_str.is_empty() {
            None
        } else {
            // Regex: [+-]?(?:[1-9]|[1-4]\d|5[0-3])
            let b = ord_str.as_bytes();
            let (neg, digs) = match b[0] {
                b'+' => (false, &b[1..]),
                b'-' => (true, &b[1..]),
                _ => (false, b),
            };
            let valid_ord = match digs.len() {
                1 => (b'1'..=b'9').contains(&digs[0]),
                2 => {
                    ((b'1'..=b'4').contains(&digs[0]) && digs[1].is_ascii_digit())
                        || (digs[0] == b'5' && (b'0'..=b'3').contains(&digs[1]))
                }
                _ => false,
            };
            if !valid_ord {
                return Err(RecurrenceError::new(
                    "syntax",
                    "BYDAY contains an invalid weekday selector.",
                ));
            }
            let Some(mag) = parse_ascii_digits_u32(digs) else {
                return Err(RecurrenceError::new(
                    "syntax",
                    "BYDAY contains an invalid weekday selector.",
                ));
            };
            let signed = if neg { -(mag as i32) } else { mag as i32 };
            Some(signed)
        };
        let key = (ordinal.unwrap_or(0), weekday);
        if !seen.insert(key) {
            return Err(RecurrenceError::new(
                "syntax",
                "BYDAY values must be unique.",
            ));
        }
        entries.push(ByDayEntry { weekday, ordinal });
    }
    Ok(Some(entries))
}

fn gcd_i128(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a.abs()
}

fn by_day_days(by_day: Option<&[ByDayEntry]>, per_weekday: i64) -> Option<i64> {
    let entries = by_day?;
    let ordinals = entries.iter().filter(|e| e.ordinal.is_some()).count() as i64;
    let non_ordinals = entries.len() as i64 - ordinals;
    Some(ordinals + per_weekday * non_ordinals)
}

fn min_opt(a: i64, b: Option<i64>) -> i64 {
    match b {
        Some(v) => a.min(v),
        None => a,
    }
}

fn prepare_rrule(
    value: &str,
    reject_ineffective_set_positions: bool,
) -> Result<PreparedRRule, RecurrenceError> {
    let (start_line, rule_line) = rrule_lines(value)?;
    let (time_zone, zone, start) = parse_rrule_start(&start_line)?;
    if resolve_wall_ms_in_zone(start, zone).is_none() {
        return Err(RecurrenceError::new(
            "syntax",
            "DTSTART must be a real local date and time in its time zone.",
        ));
    }
    let parts = parse_rrule_parts(&rule_line)?;
    let frequency = parse_rrule_freq(parts.get("FREQ").map(String::as_str))?;
    let interval = parse_positive_rrule_val(
        parts.get("INTERVAL").map(String::as_str),
        MAX_SAFE_INT_I64,
        "INTERVAL must be a positive safe integer.",
    )?
    .unwrap_or(1);
    let count_msg = format!(
        "COUNT must be an integer from 1 to {MAX_RRULE_COUNT}; use UNTIL for a longer finite recurrence."
    );
    let count = parse_positive_rrule_val(
        parts.get("COUNT").map(String::as_str),
        MAX_RRULE_COUNT,
        &count_msg,
    )?;
    let until = parse_rrule_until(parts.get("UNTIL").map(String::as_str))?;
    let week_start = parse_rrule_wkst(parts.get("WKST").map(String::as_str))?;

    let list_specs: [(&str, i32, i32); 8] = [
        ("BYSECOND", 0, 59),
        ("BYMINUTE", 0, 59),
        ("BYHOUR", 0, 23),
        ("BYMONTHDAY", -31, 31),
        ("BYYEARDAY", -366, 366),
        ("BYWEEKNO", -53, 53),
        ("BYMONTH", 1, 12),
        ("BYSETPOS", -366, 366),
    ];
    let mut lists: BTreeMap<&'static str, Vec<i32>> = BTreeMap::new();
    for (key, min, max) in list_specs {
        if let Some(text) = parts.get(key) {
            lists.insert(key, parse_rrule_list(key, text, min, max)?);
        }
    }
    let by_day = parse_rrule_byday(parts.get("BYDAY").map(String::as_str))?;

    // checkCombination
    let ordinals = by_day
        .as_ref()
        .map_or(0, |v| v.iter().filter(|e| e.ordinal.is_some()).count());
    if count.is_some() && until.is_some() {
        return Err(RecurrenceError::new(
            "syntax",
            "RRULE must not contain both COUNT and UNTIL.",
        ));
    }
    if lists.get("BYSECOND").is_some_and(|v| v.len() > 1) {
        return Err(RecurrenceError::new(
            "density",
            "BYSECOND must contain one value; occurrences must be at least 60 seconds apart.",
        ));
    }
    if matches!(frequency, RRuleFreq::Minutely | RRuleFreq::Hourly)
        && (!lists.is_empty() || by_day.is_some())
    {
        return Err(RecurrenceError::new(
            "syntax",
            format!(
                "FREQ={} does not support BY rule parts; use FREQ=DAILY or FREQ=WEEKLY with BYHOUR and BYMINUTE.",
                frequency.as_str()
            ),
        ));
    }
    for key in ["BYWEEKNO", "BYYEARDAY"] {
        if lists.contains_key(key) && frequency != RRuleFreq::Yearly {
            return Err(RecurrenceError::new(
                "syntax",
                format!("{key} requires FREQ=YEARLY."),
            ));
        }
    }
    if lists.contains_key("BYMONTHDAY")
        && !matches!(frequency, RRuleFreq::Monthly | RRuleFreq::Yearly)
    {
        return Err(RecurrenceError::new(
            "syntax",
            "BYMONTHDAY requires FREQ=MONTHLY or FREQ=YEARLY.",
        ));
    }
    if ordinals > 0 && !matches!(frequency, RRuleFreq::Monthly | RRuleFreq::Yearly) {
        return Err(RecurrenceError::new(
            "syntax",
            "BYDAY ordinals require FREQ=MONTHLY or FREQ=YEARLY.",
        ));
    }
    if ordinals > 0 && lists.contains_key("BYWEEKNO") {
        return Err(RecurrenceError::new(
            "syntax",
            "BYDAY ordinals cannot be combined with BYWEEKNO.",
        ));
    }
    if lists.contains_key("BYSETPOS") && lists.len() == 1 && by_day.is_none() {
        return Err(RecurrenceError::new(
            "syntax",
            "BYSETPOS requires another BY rule part.",
        ));
    }

    // Apply startDefaults for DAILY..YEARLY
    let (_, sm, sd, sh, smi, ss, _) = utc_parts_from_ms(start);
    let mut rec_lists = lists;
    let mut rec_by_day = by_day;
    if !matches!(frequency, RRuleFreq::Minutely | RRuleFreq::Hourly) {
        rec_lists.entry("BYHOUR").or_insert_with(|| vec![sh as i32]);
        rec_lists
            .entry("BYMINUTE")
            .or_insert_with(|| vec![smi as i32]);
        rec_lists
            .entry("BYSECOND")
            .or_insert_with(|| vec![ss as i32]);
        let has_day_part = rec_by_day.is_some()
            || rec_lists.contains_key("BYMONTHDAY")
            || rec_lists.contains_key("BYYEARDAY")
            || rec_lists.contains_key("BYWEEKNO");
        if !has_day_part {
            match frequency {
                RRuleFreq::Weekly => {
                    let wd = monday_weekday(start.div_euclid(DAY_MS));
                    rec_by_day = Some(vec![ByDayEntry {
                        weekday: wd,
                        ordinal: None,
                    }]);
                }
                RRuleFreq::Monthly => {
                    rec_lists.insert("BYMONTHDAY", vec![sd as i32]);
                }
                RRuleFreq::Yearly => {
                    rec_lists.insert("BYMONTHDAY", vec![sd as i32]);
                    rec_lists
                        .entry("BYMONTH")
                        .or_insert_with(|| vec![sm as i32]);
                }
                _ => {}
            }
        }
    }

    // checkCost on recurrenceValues (with DTSTART defaults explicit)
    let times = ["BYHOUR", "BYMINUTE", "BYSECOND"]
        .iter()
        .fold(1i64, |acc, k| {
            acc * rec_lists.get(k).map_or(1, |v| v.len() as i64)
        });
    let size = |k: &str| rec_lists.get(k).map(|v| v.len() as i64);
    let months = size("BYMONTH");
    let period_days = match frequency {
        RRuleFreq::Minutely | RRuleFreq::Hourly | RRuleFreq::Daily => 1,
        RRuleFreq::Weekly => min_opt(7, by_day_days(rec_by_day.as_deref(), 1)),
        RRuleFreq::Monthly => {
            let d = min_opt(31, size("BYMONTHDAY"));
            min_opt(d, by_day_days(rec_by_day.as_deref(), 5))
        }
        RRuleFreq::Yearly => match months {
            None => {
                let d = min_opt(366, size("BYYEARDAY"));
                let d = min_opt(d, size("BYMONTHDAY").map(|n| 12 * n));
                let d = min_opt(d, size("BYWEEKNO").map(|n| 9 * n));
                min_opt(d, by_day_days(rec_by_day.as_deref(), 53))
            }
            Some(m) => {
                let d = min_opt(31 * m, size("BYYEARDAY"));
                let d = min_opt(d, size("BYMONTHDAY").map(|n| m * n));
                let d = min_opt(d, size("BYWEEKNO").map(|n| 9 * n));
                min_opt(d, by_day_days(rec_by_day.as_deref(), 5).map(|n| m * n))
            }
        },
    };
    let candidates = period_days * times;
    if candidates > MAX_PERIOD_CANDIDATES {
        return Err(RecurrenceError::new(
            "density",
            format!(
                "One FREQ period of this RRULE can contain up to {candidates} occurrences; the limit is {MAX_PERIOD_CANDIDATES}."
            ),
        ));
    }
    let positions = rec_lists.get("BYSETPOS").cloned().unwrap_or_default();
    if reject_ineffective_set_positions && candidates == 1 && !positions.is_empty() {
        let p1 = format!(
            "BYSETPOS has no effect because one FREQ={} period of this RRULE contains at most 1 occurrence. ",
            frequency.as_str()
        );
        let p2 = "BYSETPOS selects among the occurrences of one period; for example, ";
        let p3 =
            "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1 selects the last weekday of each month.";
        return Err(RecurrenceError::new("syntax", format!("{p1}{p2}{p3}")));
    }
    if positions.len() > MAX_SET_POSITIONS {
        return Err(RecurrenceError::new(
            "syntax",
            format!("BYSETPOS must contain at most {MAX_SET_POSITIONS} values."),
        ));
    }
    if positions.iter().any(|&p| i64::from(p.abs()) > candidates) {
        let p1 =
            format!("BYSETPOS values must be from 1 to {candidates} or from -{candidates} to -1; ");
        let p2 =
            format!("one FREQ period of this RRULE contains at most {candidates} occurrences.");
        return Err(RecurrenceError::new("syntax", format!("{p1}{p2}")));
    }

    // Build sorted time parts & split positive/negative monthdays & ordinal/non-ordinal weekdays
    let mut byhour: Vec<u32> = rec_lists
        .get("BYHOUR")
        .map_or_else(Vec::new, |v| v.iter().map(|&x| x as u32).collect());
    byhour.sort_unstable();
    let mut byminute: Vec<u32> = rec_lists
        .get("BYMINUTE")
        .map_or_else(Vec::new, |v| v.iter().map(|&x| x as u32).collect());
    byminute.sort_unstable();
    let mut bysecond: Vec<u32> = rec_lists
        .get("BYSECOND")
        .map_or_else(Vec::new, |v| v.iter().map(|&x| x as u32).collect());
    bysecond.sort_unstable();

    let bymonth: Vec<u32> = rec_lists
        .get("BYMONTH")
        .map_or_else(Vec::new, |v| v.iter().map(|&x| x as u32).collect());
    let byweekno: Vec<i32> = rec_lists.get("BYWEEKNO").cloned().unwrap_or_default();
    let byyearday: Vec<i32> = rec_lists.get("BYYEARDAY").cloned().unwrap_or_default();

    let mut bymonthday = Vec::new();
    let mut bynmonthday = Vec::new();
    if let Some(mds) = rec_lists.get("BYMONTHDAY") {
        for &d in mds {
            if d > 0 {
                bymonthday.push(d);
            } else if d < 0 {
                bynmonthday.push(d);
            }
        }
    }

    let mut byweekday = Vec::new();
    let mut bynweekday = Vec::new();
    if let Some(entries) = rec_by_day {
        for e in entries {
            match e.ordinal {
                Some(n) if matches!(frequency, RRuleFreq::Monthly | RRuleFreq::Yearly) => {
                    bynweekday.push((e.weekday, n));
                }
                _ => byweekday.push(e.weekday),
            }
        }
    }

    let invalid_run_limit =
        CYCLE_MS * i128::from(interval) / gcd_i128(i128::from(interval), frequency.cycle_periods());

    Ok(PreparedRRule {
        normalized: format!("{start_line}\n{rule_line}"),
        time_zone,
        zone,
        start,
        frequency,
        interval,
        week_start,
        count,
        limit: until.unwrap_or(MAX_FOUR_DIGIT_YEAR_MS),
        invalid_run_limit,
        bymonth,
        byweekno,
        byyearday,
        bymonthday,
        bynmonthday,
        byweekday,
        bynweekday,
        byhour,
        byminute,
        bysecond,
        bysetpos: positions,
    })
}

fn rrule_day_of(epoch: i64) -> i64 {
    epoch.div_euclid(DAY_MS)
}

fn rrule_week_start_day(day: i64, week_start: usize) -> i64 {
    day - (day + 3 - week_start as i64).rem_euclid(7)
}

fn rrule_month_of(epoch: i64) -> i64 {
    let (y, m, _, _, _, _, _) = utc_parts_from_ms(epoch);
    y * 12 + i64::from(m - 1)
}

fn rrule_year_of(epoch: i64) -> i64 {
    utc_parts_from_ms(epoch).0
}

fn floor_step_i128(origin: i128, value: i128, step: i128) -> i128 {
    origin + (value - origin).div_euclid(step) * step
}

impl PreparedRRule {
    fn period_start(&self, wall: i64) -> i64 {
        let interval = i128::from(self.interval);
        match self.frequency {
            RRuleFreq::Minutely => {
                floor_step_i128(i128::from(self.start), i128::from(wall), interval * 60_000) as i64
            }
            RRuleFreq::Hourly => floor_step_i128(
                i128::from(self.start),
                i128::from(wall),
                interval * 3_600_000,
            ) as i64,
            RRuleFreq::Daily => {
                let d = floor_step_i128(
                    i128::from(rrule_day_of(self.start)),
                    i128::from(rrule_day_of(wall)),
                    interval,
                );
                (d * i128::from(DAY_MS)) as i64
            }
            RRuleFreq::Weekly => {
                let d = floor_step_i128(
                    i128::from(rrule_week_start_day(
                        rrule_day_of(self.start),
                        self.week_start,
                    )),
                    i128::from(rrule_week_start_day(rrule_day_of(wall), self.week_start)),
                    7 * interval,
                );
                (d * i128::from(DAY_MS)) as i64
            }
            RRuleFreq::Monthly => {
                let m = floor_step_i128(
                    i128::from(rrule_month_of(self.start)),
                    i128::from(rrule_month_of(wall)),
                    interval,
                );
                let y = m.div_euclid(12) as i64;
                let mo = (m.rem_euclid(12) + 1) as u32;
                days_from_civil(y, mo, 1) * DAY_MS
            }
            RRuleFreq::Yearly => {
                let y = floor_step_i128(
                    i128::from(rrule_year_of(self.start)),
                    i128::from(rrule_year_of(wall)),
                    interval,
                ) as i64;
                days_from_civil(y, 1, 1) * DAY_MS
            }
        }
    }

    fn period_anchor(&self, wall: i64) -> i64 {
        if wall > self.start {
            self.period_start(wall).max(self.start)
        } else {
            self.start
        }
    }

    /// Exact port of `rrule@2.8.1`'s `iter()` loop for UTC-shaped wall times starting at `anchor`.
    /// Calls `visitor(wall_ms)` for each generated wall time; stops when `visitor` returns `false`.
    fn for_each_wall(&self, anchor: i64, mut visitor: impl FnMut(i64) -> bool) {
        if matches!(self.frequency, RRuleFreq::Minutely | RRuleFreq::Hourly) {
            let step: i128 = if self.frequency == RRuleFreq::Minutely {
                i128::from(self.interval) * 60_000
            } else {
                i128::from(self.interval) * 3_600_000
            };
            let mut cur = i128::from(anchor);
            while cur <= i128::from(LAST_RRULE_WALL_MS) {
                if !visitor(cur as i64) {
                    return;
                }
                cur += step;
            }
            return;
        }

        // Precompute timeset in milliseconds of day (already ascending because byhour/byminute/bysecond are sorted)
        let mut timeset_ms =
            Vec::with_capacity(self.byhour.len() * self.byminute.len() * self.bysecond.len());
        for &h in &self.byhour {
            for &mi in &self.byminute {
                for &s in &self.bysecond {
                    timeset_ms.push(
                        i64::from(h) * 3_600_000 + i64::from(mi) * 60_000 + i64::from(s) * 1_000,
                    );
                }
            }
        }

        let (mut cy, mut cm, mut cd, _, _, _, _) = utc_parts_from_ms(anchor);
        let mut year_info: Option<RRuleYearInfo> = None;
        let mut month_cache_ym: Option<(i64, u32)> = None;
        let mut nwdaymask: Vec<bool> = Vec::new();
        let max_9999_day = days_from_civil(9999, 12, 31);

        loop {
            if cy > 9999 {
                return;
            }
            let need_year = year_info.as_ref().is_none_or(|yi| yi.year != cy);
            if need_year {
                year_info = Some(RRuleYearInfo::build(cy, self.week_start, &self.byweekno));
            }
            let Some(yi) = year_info.as_ref() else {
                return;
            };
            if !self.bynweekday.is_empty() && month_cache_ym != Some((cy, cm)) {
                nwdaymask =
                    build_nwdaymask(self.frequency, cm, yi, &self.bymonth, &self.bynweekday);
                month_cache_ym = Some((cy, cm));
            }

            let (start_idx, end_idx) = match self.frequency {
                RRuleFreq::Yearly => (0usize, yi.yearlen),
                RRuleFreq::Monthly => (yi.mrange[(cm - 1) as usize], yi.mrange[cm as usize]),
                RRuleFreq::Weekly => {
                    let i = (days_from_civil(cy, cm, cd) - yi.yearordinal) as usize;
                    let start = i;
                    let mut cur = i;
                    for _ in 0..7 {
                        cur += 1;
                        if yi.wdaymask[cur] == self.week_start {
                            break;
                        }
                    }
                    (start, cur)
                }
                RRuleFreq::Daily => {
                    let i = (days_from_civil(cy, cm, cd) - yi.yearordinal) as usize;
                    (i, i + 1)
                }
                RRuleFreq::Minutely | RRuleFreq::Hourly => (0, 0),
            };

            let mut kept_days: Vec<usize> = Vec::with_capacity(end_idx.saturating_sub(start_idx));
            for d_idx in start_idx..end_idx {
                if !self.is_day_filtered(d_idx, yi, &nwdaymask) {
                    kept_days.push(d_idx);
                }
            }

            if !self.bysetpos.is_empty() {
                let n_times = timeset_ms.len() as i64;
                if n_times > 0 {
                    let mut poslist: Vec<i64> = Vec::with_capacity(self.bysetpos.len());
                    for &pos in &self.bysetpos {
                        let p = i64::from(pos);
                        let (daypos, timepos) = if p < 0 {
                            (p.div_euclid(n_times), p.rem_euclid(n_times) as usize)
                        } else {
                            (
                                (p - 1).div_euclid(n_times),
                                (p - 1).rem_euclid(n_times) as usize,
                            )
                        };
                        let maybe_day = if daypos < 0 {
                            if kept_days.is_empty() {
                                None
                            } else {
                                // Matches rrule@2.8.1 poslist.js `tmp.slice(daypos)[0]` (clamps to 0!)
                                let idx = (kept_days.len() as i64 + daypos).max(0) as usize;
                                kept_days.get(idx).copied()
                            }
                        } else {
                            kept_days.get(daypos as usize).copied()
                        };
                        if let Some(d_idx) = maybe_day {
                            let res =
                                (yi.yearordinal + d_idx as i64) * DAY_MS + timeset_ms[timepos];
                            poslist.push(res);
                        }
                    }
                    poslist.sort_unstable();
                    for res in poslist {
                        if res >= anchor && !visitor(res) {
                            return;
                        }
                    }
                }
            } else {
                for &d_idx in &kept_days {
                    let day_base = (yi.yearordinal + d_idx as i64) * DAY_MS;
                    for &t_ms in &timeset_ms {
                        let res = day_base + t_ms;
                        if res >= anchor && !visitor(res) {
                            return;
                        }
                    }
                }
            }

            // Advance counter_date according to frequency & interval
            match self.frequency {
                RRuleFreq::Yearly => {
                    let next_y = i128::from(cy) + i128::from(self.interval);
                    if next_y > 9999 {
                        return;
                    }
                    cy = next_y as i64;
                }
                RRuleFreq::Monthly => {
                    let total_m =
                        i128::from(cy) * 12 + i128::from(cm - 1) + i128::from(self.interval);
                    let next_y = total_m.div_euclid(12);
                    if next_y > 9999 {
                        return;
                    }
                    cy = next_y as i64;
                    cm = (total_m.rem_euclid(12) + 1) as u32;
                }
                RRuleFreq::Weekly => {
                    let cur_days = days_from_civil(cy, cm, cd);
                    let wd = monday_weekday(cur_days) as i64;
                    let back = (wd - self.week_start as i64).rem_euclid(7);
                    let next_days =
                        i128::from(cur_days) - i128::from(back) + i128::from(self.interval) * 7;
                    if next_days > i128::from(max_9999_day) {
                        return;
                    }
                    let (ny, nm, nd) = civil_from_days(next_days as i64);
                    cy = ny;
                    cm = nm;
                    cd = nd;
                }
                RRuleFreq::Daily => {
                    let cur_days = days_from_civil(cy, cm, cd);
                    let next_days = i128::from(cur_days) + i128::from(self.interval);
                    if next_days > i128::from(max_9999_day) {
                        return;
                    }
                    let (ny, nm, nd) = civil_from_days(next_days as i64);
                    cy = ny;
                    cm = nm;
                    cd = nd;
                }
                RRuleFreq::Minutely | RRuleFreq::Hourly => return,
            }
        }
    }

    fn is_day_filtered(&self, d: usize, yi: &RRuleYearInfo, nwdaymask: &[bool]) -> bool {
        if !self.bymonth.is_empty() && !self.bymonth.contains(&yi.mmask[d]) {
            return true;
        }
        if !self.byweekno.is_empty() && !yi.wnomask.get(d).copied().unwrap_or(false) {
            return true;
        }
        if !self.byweekday.is_empty() && !self.byweekday.contains(&yi.wdaymask[d]) {
            return true;
        }
        if !nwdaymask.is_empty() && !nwdaymask.get(d).copied().unwrap_or(false) {
            return true;
        }
        if (!self.bymonthday.is_empty() || !self.bynmonthday.is_empty())
            && !self.bymonthday.contains(&yi.mdaymask[d])
            && !self.bynmonthday.contains(&yi.nmdaymask[d])
        {
            return true;
        }
        if !self.byyearday.is_empty() {
            let di = d as i32;
            let yl = yi.yearlen as i32;
            let nyl = yi.nextyearlen as i32;
            let ok = if d < yi.yearlen {
                self.byyearday.contains(&(di + 1)) || self.byyearday.contains(&(-yl + di))
            } else {
                self.byyearday.contains(&(di + 1 - yl))
                    || self.byyearday.contains(&(-nyl + di - yl))
            };
            if !ok {
                return true;
            }
        }
        false
    }

    fn has_candidate(&self) -> bool {
        if matches!(self.frequency, RRuleFreq::Minutely | RRuleFreq::Hourly) {
            return true;
        }
        let first = self.period_start(self.start);
        let first_year = rrule_year_of(first);
        let years: i128 = 400;
        let cycle_years = years * i128::from(self.interval)
            / gcd_i128(i128::from(self.interval), self.frequency.cycle_periods());
        let min_cycles: i128 = if first_year < i64::from(MIN_RRULE_YEAR) {
            1
        } else {
            0
        };
        let cycles =
            ((9999 - i128::from(first_year) - cycle_years - 1).div_euclid(years)).max(min_cycles);
        let anchor = (i128::from(first) + cycles * CYCLE_MS) as i64;
        let mut found = false;
        self.for_each_wall(anchor, |wall| {
            if wall >= anchor {
                found = true;
                return false;
            }
            true
        });
        found
    }

    fn scan_window(&self, from_wall: i64, decision: i64) -> (Option<i64>, Option<i64>) {
        let mut latest: Option<i64> = None;
        let mut next: Option<i64> = None;
        if from_wall > LAST_RRULE_WALL_MS {
            return (latest, next);
        }
        let bound = decision.min(self.limit);
        let bound_wall = wall_ms_of_epoch(bound, self.zone);
        let mut below: Vec<i64> = Vec::new();
        let mut last_valid_wall = bound_wall;
        let anchor = self.period_anchor(from_wall);
        self.for_each_wall(anchor, |wall| {
            if wall < from_wall {
                return true;
            }
            if wall <= bound_wall {
                below.push(wall);
                return true;
            }
            if i128::from(wall) >= i128::from(self.limit) + i128::from(DAY_MS) {
                return false;
            }
            let Some(instant) = resolve_wall_ms_in_zone(wall, self.zone) else {
                return i128::from(wall) - i128::from(last_valid_wall) <= self.invalid_run_limit;
            };
            last_valid_wall = wall;
            if instant <= bound {
                latest = Some(instant);
                return true;
            }
            if instant <= self.limit {
                next = Some(instant);
            }
            false
        });
        while latest.is_none() {
            let Some(wall) = below.pop() else {
                break;
            };
            if let Some(instant) = resolve_wall_ms_in_zone(wall, self.zone)
                && instant <= bound
            {
                latest = Some(instant);
            }
        }
        (latest, next)
    }

    fn dispatch_window(&self, saved: i64, decision: i64) -> (Option<i64>, Option<i64>) {
        let saved_wall = wall_ms_of_epoch(saved, self.zone);
        let bound_wall = wall_ms_of_epoch(decision.min(self.limit), self.zone);
        let mut span: i128 = 2 * i128::from(DAY_MS);
        loop {
            let cand_from = i128::from(bound_wall) - span;
            let from_wall = cand_from.max(i128::from(saved_wall)) as i64;
            let (latest, next) = self.scan_window(from_wall, decision);
            if latest.is_some() || from_wall == saved_wall {
                return (latest, next);
            }
            span = span.saturating_mul(2);
        }
    }

    fn count_window(&self, decision: i64, count: i64) -> (Option<i64>, Option<i64>) {
        let mut latest: Option<i64> = None;
        let mut next: Option<i64> = None;
        let mut remaining = count;
        let mut last_valid_wall = self.start;
        self.for_each_wall(self.start, |wall| {
            let Some(instant) = resolve_wall_ms_in_zone(wall, self.zone) else {
                return i128::from(wall) - i128::from(last_valid_wall) <= self.invalid_run_limit;
            };
            if latest == Some(instant) {
                return true;
            }
            last_valid_wall = wall;
            if instant > decision {
                if instant <= MAX_FOUR_DIGIT_YEAR_MS {
                    next = Some(instant);
                }
                return false;
            }
            latest = Some(instant);
            remaining -= 1;
            remaining > 0
        });
        (latest, next)
    }

    fn next_occurrence(&self, after: i64) -> Option<String> {
        if !self.has_candidate() {
            return None;
        }
        let next = match self.count {
            None => {
                self.scan_window(wall_ms_of_epoch(after, self.zone), after)
                    .1
            }
            Some(c) => self.count_window(after, c).1,
        };
        next.map(format_iso_utc)
    }
}

struct RRuleYearInfo {
    year: i64,
    yearlen: usize,
    nextyearlen: usize,
    yearordinal: i64,
    mrange: [usize; 13],
    mmask: Vec<u32>,
    mdaymask: Vec<i32>,
    nmdaymask: Vec<i32>,
    wdaymask: Vec<usize>,
    wnomask: Vec<bool>,
}

const M365RANGE: [usize; 13] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334, 365];
const M366RANGE: [usize; 13] = [0, 31, 60, 91, 121, 152, 182, 213, 244, 274, 305, 335, 366];

impl RRuleYearInfo {
    fn build(year: i64, wkst: usize, byweekno: &[i32]) -> Self {
        let leap = is_leap_year(year);
        let yearlen = if leap { 366 } else { 365 };
        let nextyearlen = if is_leap_year(year + 1) { 366 } else { 365 };
        let yearordinal = days_from_civil(year, 1, 1);
        let yearweekday = monday_weekday(yearordinal);
        let mrange = if leap { M366RANGE } else { M365RANGE };

        let mut mmask = Vec::with_capacity(yearlen + 7);
        let mut mdaymask = Vec::with_capacity(yearlen + 7);
        let mut nmdaymask = Vec::with_capacity(yearlen + 7);
        for m in 1u32..=12 {
            let dim = days_in_month(year, m) as i32;
            for d in 1..=dim {
                mmask.push(m);
                mdaymask.push(d);
                nmdaymask.push(d - dim - 1);
            }
        }
        // 7 extra days for cross-year weekly periods (Jan 1..7 of next year)
        for d in 1..=7 {
            mmask.push(1);
            mdaymask.push(d);
            nmdaymask.push(d - 32);
        }

        let mut wdaymask = Vec::with_capacity(yearlen + 14);
        for i in 0..(yearlen + 14) {
            wdaymask.push((yearweekday + i) % 7);
        }

        let mut wnomask = Vec::new();
        if !byweekno.is_empty() {
            wnomask.resize(yearlen + 7, false);
            let firstwkst = ((7 + wkst as i32 - yearweekday as i32).rem_euclid(7)) as usize;
            let (no1wkst, wyearlen) = if firstwkst >= 4 {
                (
                    0usize,
                    yearlen + ((yearweekday as i32 - wkst as i32).rem_euclid(7)) as usize,
                )
            } else {
                (firstwkst, yearlen - firstwkst)
            };
            let div = wyearlen / 7;
            let modulo = wyearlen % 7;
            let numweeks = (div + modulo / 4) as i32;

            for &raw_n in byweekno {
                let mut n = raw_n;
                if n < 0 {
                    n += numweeks + 1;
                }
                if !(n > 0 && n <= numweeks) {
                    continue;
                }
                let mut i = if n > 1 {
                    let mut idx = no1wkst as i32 + (n - 1) * 7;
                    if no1wkst != firstwkst {
                        idx -= 7 - firstwkst as i32;
                    }
                    idx as usize
                } else {
                    no1wkst
                };
                for _ in 0..7 {
                    if i < wnomask.len() {
                        wnomask[i] = true;
                    }
                    i += 1;
                    if wdaymask[i] == wkst {
                        break;
                    }
                }
            }

            if byweekno.contains(&1) {
                let mut idx = no1wkst as i32 + numweeks * 7;
                if no1wkst != firstwkst {
                    idx -= 7 - firstwkst as i32;
                }
                let mut i = idx as usize;
                if i < yearlen {
                    for _ in 0..7 {
                        if i < wnomask.len() {
                            wnomask[i] = true;
                        }
                        i += 1;
                        if wdaymask[i] == wkst {
                            break;
                        }
                    }
                }
            }

            if no1wkst > 0 {
                let lnumweeks = if !byweekno.contains(&-1) {
                    let ly_ord = days_from_civil(year - 1, 1, 1);
                    let lyearweekday = monday_weekday(ly_ord);
                    let lno1wkst = ((7 + wkst as i32 - lyearweekday as i32).rem_euclid(7)) as usize;
                    let lyearlen = if is_leap_year(year - 1) { 366 } else { 365 };
                    // Exact match to rrule@2.8.1 yearinfo.js line 93
                    let weekst = if lno1wkst >= 4 {
                        lyearlen + ((lyearweekday as i32 - wkst as i32).rem_euclid(7)) as usize
                    } else {
                        yearlen - no1wkst
                    };
                    52 + ((weekst % 7) / 4) as i32
                } else {
                    -1
                };
                if byweekno.contains(&lnumweeks) {
                    for slot in wnomask.iter_mut().take(no1wkst) {
                        *slot = true;
                    }
                }
            }
        }

        Self {
            year,
            yearlen,
            nextyearlen,
            yearordinal,
            mrange,
            mmask,
            mdaymask,
            nmdaymask,
            wdaymask,
            wnomask,
        }
    }
}

fn build_nwdaymask(
    freq: RRuleFreq,
    month: u32,
    yi: &RRuleYearInfo,
    bymonth: &[u32],
    bynweekday: &[(usize, i32)],
) -> Vec<bool> {
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    match freq {
        RRuleFreq::Yearly => {
            if bymonth.is_empty() {
                ranges.push((0, yi.yearlen));
            } else {
                for &m in bymonth {
                    ranges.push((yi.mrange[(m - 1) as usize], yi.mrange[m as usize]));
                }
            }
        }
        RRuleFreq::Monthly => {
            ranges.push((yi.mrange[(month - 1) as usize], yi.mrange[month as usize]));
        }
        _ => return Vec::new(),
    }
    if ranges.is_empty() {
        return Vec::new();
    }
    let mut mask = vec![false; yi.yearlen];
    for (first, end) in ranges {
        let first_i = first as i32;
        let last_i = (end - 1) as i32;
        for &(wday, n) in bynweekday {
            let mut i = if n < 0 {
                let base = last_i + (n + 1) * 7;
                if base < 0 || (base as usize) >= yi.wdaymask.len() {
                    continue;
                }
                base - (yi.wdaymask[base as usize] as i32 - wday as i32).rem_euclid(7)
            } else {
                let base = first_i + (n - 1) * 7;
                if base < 0 || (base as usize) >= yi.wdaymask.len() {
                    continue;
                }
                base + (7 - yi.wdaymask[base as usize] as i32 + wday as i32).rem_euclid(7)
            };
            if i < first_i || i > last_i {
                continue;
            }
            if i >= 0 {
                let idx = i as usize;
                if idx < mask.len() {
                    mask[idx] = true;
                }
            }
            let _ = &mut i;
        }
    }
    mask
}

/// Port of `rruleParse`.
pub fn rrule_parse(
    expression: String,
    reject_ineffective_set_positions: bool,
) -> Result<Value, String> {
    match prepare_rrule(&expression, reject_ineffective_set_positions) {
        Ok(rule) => Ok(json!({
            "kind": "accepted",
            "expression": rule.normalized,
            "timeZone": rule.time_zone,
        })),
        Err(err) => Ok(err.to_json()),
    }
}

/// Port of `rruleNext`.
pub fn rrule_next(expression: String, after: f64) -> Result<Value, String> {
    let rule = match prepare_rrule(&expression, false) {
        Ok(r) => r,
        Err(err) => return Ok(err.to_json()),
    };
    let Some(after_ms) = in_four_digit_year_range_f64(after) else {
        return Err("RangeError: RRULE lower bound must be a four-digit-year instant".into());
    };
    Ok(match rule.next_occurrence(after_ms) {
        Some(next) => json!({ "kind": "accepted", "nextScheduledAt": next }),
        None => json!({ "kind": "accepted" }),
    })
}

/// Port of `rruleResolve`.
pub fn rrule_resolve(
    expression: String,
    scheduled_at: String,
    accepted_at: f64,
) -> Result<Value, String> {
    let rule = match prepare_rrule(&expression, false) {
        Ok(r) => r,
        Err(err) => return Ok(err.to_json()),
    };
    let (saved_target, acc_ms) = recurrence_decision_inner(&scheduled_at, accepted_at)?;
    let (latest, next) = match rule.count {
        None => rule.dispatch_window(saved_target, acc_ms),
        Some(c) => rule.count_window(acc_ms, c),
    };
    let occurrence_at = format_iso_utc(latest.unwrap_or(saved_target).max(saved_target));
    Ok(match next {
        Some(n) => json!({
            "kind": "accepted",
            "occurrenceAt": occurrence_at,
            "nextScheduledAt": format_iso_utc(n),
        }),
        None => json!({
            "kind": "accepted",
            "occurrenceAt": occurrence_at,
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn epoch(iso: &str) -> f64 {
        match parse_four_digit_year_epoch_inner(iso) {
            Ok(ms) => ms as f64,
            Err(reason) => panic!("invalid test instant {iso}: {reason}"),
        }
    }

    #[test]
    fn parses_local_calendar_and_distinguishes_rejection_reasons() {
        assert_eq!(
            parse_local_calendar("2026-03-08".into(), "02:30:00".into()),
            Ok(json!({
                "kind": "accepted",
                "time": { "year": 2026, "month": 3, "day": 8, "hour": 2, "minute": 30, "second": 0, "millisecond": 0 }
            }))
        );
        assert_eq!(
            parse_local_calendar("2026-03-08".into(), "02:30:00.5".into()),
            Ok(json!({
                "kind": "accepted",
                "time": { "year": 2026, "month": 3, "day": 8, "hour": 2, "minute": 30, "second": 0, "millisecond": 500 }
            }))
        );
        assert_eq!(
            parse_local_calendar("2026-03-08".into(), "02:30:00.25".into()),
            Ok(json!({
                "kind": "accepted",
                "time": { "year": 2026, "month": 3, "day": 8, "hour": 2, "minute": 30, "second": 0, "millisecond": 250 }
            }))
        );
        assert_eq!(
            parse_local_calendar("2026-3-08".into(), "02:30:00".into()),
            Ok(json!({ "kind": "rejected", "reason": "malformed" }))
        );
        assert_eq!(
            parse_local_calendar("0000-03-08".into(), "02:30:00".into()),
            Ok(json!({ "kind": "rejected", "reason": "out_of_range" }))
        );
        assert_eq!(
            parse_local_calendar("2026-03-08".into(), "24:00:00".into()),
            Ok(json!({ "kind": "rejected", "reason": "out_of_range" }))
        );
        assert_eq!(
            parse_local_calendar("2026-02-30".into(), "02:30:00".into()),
            Ok(json!({ "kind": "rejected", "reason": "not_a_calendar_date" }))
        );
        assert_eq!(
            parse_local_calendar("2025-02-29".into(), "02:30:00".into()),
            Ok(json!({ "kind": "rejected", "reason": "not_a_calendar_date" }))
        );
        assert_eq!(
            parse_local_calendar("2024-02-29".into(), "02:30:00".into()).map(|v| v["kind"].clone()),
            Ok(json!("accepted"))
        );
    }

    #[test]
    fn parses_offset_instants_and_rejects_invalid_offsets() {
        let base = parse_four_digit_year_epoch_inner("2026-03-08T02:30:00.000Z");
        let Ok(wall) = base else {
            panic!("expected valid base epoch");
        };
        assert_eq!(
            parse_offset_instant("2026-03-08T02:30:00Z".into()),
            Ok(json!({ "kind": "accepted", "epoch": wall }))
        );
        assert_eq!(
            parse_offset_instant("2026-03-08T02:30:00+08:00".into()),
            Ok(json!({ "kind": "accepted", "epoch": wall - 8 * 3_600_000 }))
        );
        assert_eq!(
            parse_offset_instant("2026-03-08T02:30:00-05:30".into()),
            Ok(json!({ "kind": "accepted", "epoch": wall + 5 * 3_600_000 + 30 * 60_000 }))
        );
        assert_eq!(
            parse_offset_instant("2026-03-08T02:30:00+00:00".into()),
            Ok(json!({ "kind": "accepted", "epoch": wall }))
        );
        assert_eq!(
            parse_offset_instant("2026-03-08T02:30:00-00:00".into()),
            Ok(json!({ "kind": "rejected", "reason": "invalid_numeric_offset" }))
        );
        assert_eq!(
            parse_offset_instant("2026-03-08T02:30:00+24:00".into()),
            Ok(json!({ "kind": "rejected", "reason": "invalid_numeric_offset" }))
        );
        assert_eq!(
            parse_offset_instant("2026-03-08 02:30:00Z".into()),
            Ok(json!({ "kind": "rejected", "reason": "not_rfc3339" }))
        );
        assert_eq!(
            parse_offset_instant("2026-03-08T02:30:60Z".into()),
            Ok(json!({ "kind": "rejected", "reason": "out_of_range" }))
        );
        assert_eq!(
            parse_offset_instant("2026-02-30T02:30:00Z".into()),
            Ok(json!({ "kind": "rejected", "reason": "not_a_calendar_date" }))
        );
    }

    #[test]
    fn validates_and_formats_four_digit_year_instants() {
        assert_eq!(
            four_digit_year_epoch("0001-01-01T00:00:00.000Z".into()),
            Ok(json!({ "kind": "accepted", "epoch": MIN_FOUR_DIGIT_YEAR_MS }))
        );
        assert_eq!(
            four_digit_year_epoch("9999-12-31T23:59:59.999Z".into()),
            Ok(json!({ "kind": "accepted", "epoch": MAX_FOUR_DIGIT_YEAR_MS }))
        );
        assert_eq!(
            four_digit_year_epoch("2026-02-30T02:30:00.000Z".into()),
            Ok(json!({ "kind": "rejected", "reason": "not_a_calendar_date" }))
        );
        assert_eq!(
            four_digit_year_epoch("2026-03-08T02:30:00Z".into()),
            Ok(json!({ "kind": "rejected", "reason": "not_rfc3339" }))
        );
        assert_eq!(
            is_four_digit_year_instant(MIN_FOUR_DIGIT_YEAR_MS as f64),
            Ok(true)
        );
        assert_eq!(
            is_four_digit_year_instant(MAX_FOUR_DIGIT_YEAR_MS as f64),
            Ok(true)
        );
        assert_eq!(
            is_four_digit_year_instant((MIN_FOUR_DIGIT_YEAR_MS - 1) as f64),
            Ok(false)
        );
        assert_eq!(
            is_four_digit_year_instant((MAX_FOUR_DIGIT_YEAR_MS + 1) as f64),
            Ok(false)
        );
        assert_eq!(is_four_digit_year_instant(0.5), Ok(false));
        assert_eq!(is_four_digit_year_instant(f64::NAN), Ok(false));
        assert_eq!(
            format_four_digit_year_instant(MIN_FOUR_DIGIT_YEAR_MS as f64),
            Ok(Some("0001-01-01T00:00:00.000Z".into()))
        );
        assert_eq!(
            format_four_digit_year_instant(MAX_FOUR_DIGIT_YEAR_MS as f64),
            Ok(Some("9999-12-31T23:59:59.999Z".into()))
        );
        assert_eq!(format_four_digit_year_instant(0.5), Ok(None));
    }

    #[test]
    fn canonicalizes_iana_time_zones_and_aliases() {
        assert_eq!(
            canonicalize_time_zone("UTC".into()),
            Ok(json!({ "kind": "accepted", "timeZone": "UTC" }))
        );
        assert_eq!(
            canonicalize_time_zone("US/Eastern".into()),
            Ok(json!({ "kind": "accepted", "timeZone": "America/New_York" }))
        );
        assert_eq!(
            canonicalize_time_zone("Asia/Chongqing".into()),
            Ok(json!({ "kind": "accepted", "timeZone": "Asia/Shanghai" }))
        );
        assert_eq!(
            canonicalize_time_zone("Asia/Kolkata".into()),
            Ok(json!({ "kind": "accepted", "timeZone": "Asia/Calcutta" }))
        );
        assert_eq!(
            canonicalize_time_zone("Europe/Kyiv".into()),
            Ok(json!({ "kind": "accepted", "timeZone": "Europe/Kiev" }))
        );
        assert_eq!(
            canonicalize_time_zone("Etc/UTC".into()),
            Ok(json!({ "kind": "accepted", "timeZone": "UTC" }))
        );
        assert_eq!(
            canonicalize_time_zone("Etc/GMT+1".into()),
            Ok(json!({ "kind": "accepted", "timeZone": "Etc/GMT+1" }))
        );
        assert_eq!(
            canonicalize_time_zone("".into()),
            Ok(json!({ "kind": "rejected", "reason": "blank" }))
        );
        assert_eq!(
            canonicalize_time_zone(" UTC".into()),
            Ok(json!({ "kind": "rejected", "reason": "padded" }))
        );
        assert_eq!(
            canonicalize_time_zone("Asia".into()),
            Ok(json!({ "kind": "rejected", "reason": "not_area_location" }))
        );
        assert_eq!(
            canonicalize_time_zone("utc".into()),
            Ok(json!({ "kind": "rejected", "reason": "not_area_location" }))
        );
        assert_eq!(
            canonicalize_time_zone("Not/A_Real_Zone".into()),
            Ok(json!({ "kind": "rejected", "reason": "unsupported" }))
        );
        assert_eq!(
            canonical_client_time_zone("US/Eastern".into()),
            Ok(Some("America/New_York".into()))
        );
        assert_eq!(canonical_client_time_zone("EST".into()), Ok(None));
    }

    #[test]
    fn resolves_local_instants_across_dst_gaps_overlaps_and_historical_rules() {
        // Unique time
        assert_eq!(
            resolve_local_instant(
                json!({"year": 2026, "month": 3, "day": 8, "hour": 12, "minute": 0, "second": 0, "millisecond": 0}),
                "America/New_York".into()
            ),
            Ok(Some(epoch("2026-03-08T16:00:00.000Z")))
        );
        // Spring-forward gap -> None
        assert_eq!(
            resolve_local_instant(
                json!({"year": 2026, "month": 3, "day": 8, "hour": 2, "minute": 30, "second": 0, "millisecond": 0}),
                "America/New_York".into()
            ),
            Ok(None)
        );
        // Fall-back overlap -> earlier instant
        assert_eq!(
            resolve_local_instant(
                json!({"year": 2026, "month": 11, "day": 1, "hour": 1, "minute": 30, "second": 0, "millisecond": 0}),
                "America/New_York".into()
            ),
            Ok(Some(epoch("2026-11-01T05:30:00.000Z")))
        );
        // 30-minute DST gap in Australia/Lord_Howe
        assert_eq!(
            resolve_local_instant(
                json!({"year": 2026, "month": 10, "day": 4, "hour": 2, "minute": 15, "second": 0, "millisecond": 0}),
                "Australia/Lord_Howe".into()
            ),
            Ok(None)
        );
        // Historical 1997 US DST (first Sunday April)
        assert_eq!(
            resolve_local_instant(
                json!({"year": 1997, "month": 4, "day": 6, "hour": 2, "minute": 30, "second": 0, "millisecond": 0}),
                "America/New_York".into()
            ),
            Ok(None)
        );
        // Unknown zone -> RangeError
        assert!(
            resolve_local_instant(
                json!({"year": 2026, "month": 3, "day": 8, "hour": 12, "minute": 0, "second": 0, "millisecond": 0}),
                "Not/A_Zone".into()
            )
            .is_err()
        );
    }

    #[test]
    fn validates_and_decomposes_durations() {
        assert_eq!(
            duration_decompose(1_500.25),
            Ok(
                json!({ "days": 0, "hours": 0, "minutes": 0, "seconds": 1, "milliseconds": 500.25 })
            )
        );
        assert_eq!(
            duration_decompose(90_061_500.75),
            Ok(
                json!({ "days": 1, "hours": 1, "minutes": 1, "seconds": 1, "milliseconds": 500.75 })
            )
        );
        assert_eq!(
            duration_decompose(MAX_SAFE_INT_F64),
            Ok(
                json!({ "days": 104_249_991, "hours": 8, "minutes": 59, "seconds": 0, "milliseconds": 991 })
            )
        );
        assert_eq!(duration_from_milliseconds(-1.0), Ok(-1.0));
        assert!(duration_decompose(-1.0).is_err());
        assert!(duration_from_milliseconds(f64::NAN).is_err());
        assert!(duration_from_milliseconds(f64::INFINITY).is_err());
        assert!(duration_from_milliseconds(MAX_SAFE_INT_F64 + 1.0).is_err());
    }

    #[test]
    fn validates_recurrence_decision_floor() {
        let sched = "2026-01-01T00:00:00.000Z";
        let ep = epoch(sched);
        assert_eq!(recurrence_decision(sched.into(), ep), Ok(ep));
        assert_eq!(recurrence_decision(sched.into(), ep + 1000.0), Ok(ep));
        assert!(recurrence_decision(sched.into(), ep - 1.0).is_err());
        assert!(recurrence_decision("2026-02-30T00:00:00.000Z".into(), ep).is_err());
        assert!(recurrence_decision(sched.into(), f64::NAN).is_err());
    }

    #[test]
    fn canonicalizes_cron_expressions_preserving_vixie_star_flags() {
        for (raw, expected) in [
            ("30,10,20 * * * *", "10-30/10 * * * *"),
            ("1,2,5 0 * * *", "1-2,5 0 * * *"),
            ("*/1 * * * *", "* * * * *"),
            ("0-59 0-23 1-31 1-12 0-7", "0-59 0-23 1-31 1-12 0-6"),
            ("0 0 * * 7", "0 0 * * 0"),
            ("0 0 * * 5-7", "0 0 * * 0,5-6"),
            ("0 9 1-31 * */7", "0 9 1-31 * */7"),
            ("0 9 */2,4 * *", "0 9 */2,4 * *"),
            ("*,5 0 * * *", "* 0 * * *"),
            ("5,* 0 * * *", "0-59 0 * * *"),
            ("8,0,1,4,7 9 * * *", "0-1,4,7-8 9 * * *"),
        ] {
            let Ok(parsed) = cron_parse(raw.into(), "UTC".into()) else {
                panic!("cron_parse failed unexpectedly on {raw}");
            };
            assert_eq!(parsed["kind"], "accepted", "input: {raw}");
            assert_eq!(parsed["expression"], expected, "input: {raw}");
            // Idempotence check
            let Ok(reparsed) = cron_parse(expected.into(), "UTC".into()) else {
                panic!("cron_parse failed unexpectedly on {expected}");
            };
            assert_eq!(reparsed["expression"], expected);
        }
    }

    #[test]
    fn rejects_invalid_cron_syntax_and_zones() {
        for (expr, tz, expected_reason) in [
            ("0 0 * * * *", "UTC", "syntax"),
            ("@daily", "UTC", "syntax"),
            ("0 0 L * *", "UTC", "syntax"),
            ("60 0 * * *", "UTC", "syntax"),
            ("0 0 20-10 * *", "UTC", "syntax"),
            ("*/0 * * * *", "UTC", "syntax"),
            ("5/2 * * * *", "UTC", "syntax"),
            (" 0 0 * * *", "UTC", "syntax"),
            ("* * * * *", "Not/A_Zone", "time_zone"),
            ("* * * * *", "EST", "time_zone"),
        ] {
            let Ok(res) = cron_parse(expr.into(), tz.into()) else {
                panic!("cron_parse returned Err on {expr}");
            };
            assert_eq!(res["kind"], "rejected", "expr={expr} tz={tz}");
            assert_eq!(res["reason"], expected_reason, "expr={expr} tz={tz}");
        }
    }

    #[test]
    fn evaluates_cron_vixie_day_matching_and_dst_semantics() {
        // Vixie OR when both DOM and DOW are restricted
        assert_eq!(
            cron_next(
                "0 0 13 * 5".into(),
                "UTC".into(),
                epoch("2026-09-01T00:00:00.000Z")
            ),
            Ok(json!({ "kind": "accepted", "nextScheduledAt": "2026-09-04T00:00:00.000Z" }))
        );
        // Stepped star stays star-flagged (AND semantics)
        assert_eq!(
            cron_next(
                "0 9 */2 * 1".into(),
                "UTC".into(),
                epoch("2026-09-13T00:00:00.000Z")
            ),
            Ok(json!({ "kind": "accepted", "nextScheduledAt": "2026-09-21T09:00:00.000Z" }))
        );
        // DST spring-forward gap skipped
        assert_eq!(
            cron_next(
                "30 2 * 3 0".into(),
                "America/New_York".into(),
                epoch("2026-03-02T00:00:00.000Z")
            ),
            Ok(json!({ "kind": "accepted", "nextScheduledAt": "2026-03-15T06:30:00.000Z" }))
        );
        // DST fall-back repeated hour resolves to earlier overlap once
        assert_eq!(
            cron_resolve(
                "45 1 * * 0".into(),
                "America/New_York".into(),
                "2026-10-25T05:45:00.000Z".into(),
                epoch("2026-11-01T06:30:00.000Z")
            ),
            Ok(json!({
                "kind": "accepted",
                "occurrenceAt": "2026-11-01T05:45:00.000Z",
                "nextScheduledAt": "2026-11-08T06:45:00.000Z"
            }))
        );
        // Pacific/Kiritimati UTC+14 local date is UTC date + 1
        assert_eq!(
            cron_resolve(
                "30 0 * * *".into(),
                "Pacific/Kiritimati".into(),
                "2025-12-31T10:30:00.000Z".into(),
                epoch("2026-01-01T11:00:00.000Z")
            ),
            Ok(json!({
                "kind": "accepted",
                "occurrenceAt": "2026-01-01T10:30:00.000Z",
                "nextScheduledAt": "2026-01-02T10:30:00.000Z"
            }))
        );
    }

    #[test]
    fn handles_cron_horizon_and_four_digit_year_bounds() {
        // Unsatisfiable rule stops at 400-year horizon and keeps committed target
        assert_eq!(
            cron_resolve(
                "0 0 30 2 *".into(),
                "UTC".into(),
                "2026-09-15T00:00:00.000Z".into(),
                epoch("2026-09-16T00:00:00.000Z")
            ),
            Ok(json!({ "kind": "accepted", "occurrenceAt": "2026-09-15T00:00:00.000Z" }))
        );
        // Lowest supported UTC year with negative offset
        assert_eq!(
            cron_resolve(
                "* * * * *".into(),
                "Etc/GMT+1".into(),
                "0001-01-01T00:02:00.000Z".into(),
                epoch("0001-01-01T00:30:00.000Z")
            ),
            Ok(json!({
                "kind": "accepted",
                "occurrenceAt": "0001-01-01T00:30:00.000Z",
                "nextScheduledAt": "0001-01-01T00:31:00.000Z"
            }))
        );
        // Ceiling exhaustion without five-digit target
        assert_eq!(
            cron_resolve(
                "* * * * *".into(),
                "UTC".into(),
                "9999-12-31T23:01:00.000Z".into(),
                epoch("9999-12-31T23:59:59.999Z")
            ),
            Ok(json!({ "kind": "accepted", "occurrenceAt": "9999-12-31T23:59:00.000Z" }))
        );
    }

    #[test]
    fn validates_rrule_syntax_density_zones_and_bysetpos_bounds() {
        assert_eq!(
            rrule_parse(
                " DTSTART;TZID=US/Eastern:20260916T010000\r\n\n RRULE:FREQ=DAILY \n".into(),
                false
            ),
            Ok(json!({
                "kind": "accepted",
                "expression": "DTSTART;TZID=US/Eastern:20260916T010000\nRRULE:FREQ=DAILY",
                "timeZone": "America/New_York"
            }))
        );
        // Density rejections
        let Ok(sec) = rrule_parse(
            "DTSTART:20260916T010000Z\nRRULE:FREQ=SECONDLY".into(),
            false,
        ) else {
            panic!("unexpected Err");
        };
        assert_eq!(sec["reason"], "density");
        let Ok(bysec) = rrule_parse(
            "DTSTART:20260916T010000Z\nRRULE:FREQ=DAILY;BYSECOND=0,30".into(),
            false,
        ) else {
            panic!("unexpected Err");
        };
        assert_eq!(bysec["reason"], "density");
        // Spring gap DTSTART rejected
        let Ok(gap) = rrule_parse(
            "DTSTART;TZID=America/New_York:20260308T023000\nRRULE:FREQ=DAILY".into(),
            false,
        ) else {
            panic!("unexpected Err");
        };
        assert_eq!(gap["reason"], "syntax");
        // Strict authoring profile rejects ineffective BYSETPOS
        let daily_bysetpos =
            "DTSTART:20260916T090000Z\nRRULE:FREQ=DAILY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1";
        assert_eq!(
            rrule_parse(daily_bysetpos.into(), false).map(|v| v["kind"].clone()),
            Ok(json!("accepted"))
        );
        assert_eq!(
            rrule_parse(daily_bysetpos.into(), true).map(|v| v["reason"].clone()),
            Ok(json!("syntax"))
        );
    }

    #[test]
    fn evaluates_rrule_wkst_intervals_and_max_safe_interval() {
        let start = "DTSTART;TZID=America/New_York:19970805T090000";
        let mo_rule = format!("{start}\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,SU;WKST=MO;COUNT=4");
        let su_rule = format!("{start}\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,SU;WKST=SU;COUNT=4");
        assert_eq!(
            rrule_next(mo_rule, epoch("1997-08-05T13:00:00.000Z")),
            Ok(json!({ "kind": "accepted", "nextScheduledAt": "1997-08-10T13:00:00.000Z" }))
        );
        assert_eq!(
            rrule_next(su_rule, epoch("1997-08-05T13:00:00.000Z")),
            Ok(json!({ "kind": "accepted", "nextScheduledAt": "1997-08-17T13:00:00.000Z" }))
        );
        // MAX_SAFE_INTEGER interval finishes immediately after DTSTART
        let once =
            format!("DTSTART:20260916T010000Z\nRRULE:FREQ=DAILY;INTERVAL={MAX_SAFE_INT_I64}");
        assert_eq!(
            rrule_next(once.clone(), epoch("2026-09-16T00:00:00.000Z")),
            Ok(json!({ "kind": "accepted", "nextScheduledAt": "2026-09-16T01:00:00.000Z" }))
        );
        assert_eq!(
            rrule_next(once, epoch("2026-09-16T01:00:00.000Z")),
            Ok(json!({ "kind": "accepted" }))
        );
    }

    #[test]
    fn evaluates_rrule_count_until_bysetpos_and_dst() {
        // Overlapping BYSETPOS counted only once
        let counted = "DTSTART:20260107T020000Z\nRRULE:FREQ=WEEKLY;BYHOUR=2,3;BYDAY=WE,SA;BYSETPOS=2,-3;COUNT=4";
        assert_eq!(
            rrule_resolve(
                counted.into(),
                "2026-01-07T03:00:00.000Z".into(),
                epoch("2026-01-21T12:00:00.000Z")
            ),
            Ok(json!({
                "kind": "accepted",
                "occurrenceAt": "2026-01-21T03:00:00.000Z",
                "nextScheduledAt": "2026-01-28T03:00:00.000Z"
            }))
        );
        // Forward transition skipped and not counted
        let dst_counted = "DTSTART;TZID=America/New_York:20260307T023000\nRRULE:FREQ=DAILY;COUNT=3";
        assert_eq!(
            rrule_resolve(
                dst_counted.into(),
                "2026-03-07T07:30:00.000Z".into(),
                epoch("2026-03-08T12:00:00.000Z")
            ),
            Ok(json!({
                "kind": "accepted",
                "occurrenceAt": "2026-03-07T07:30:00.000Z",
                "nextScheduledAt": "2026-03-09T06:30:00.000Z"
            }))
        );
        assert_eq!(
            rrule_resolve(
                dst_counted.into(),
                "2026-03-07T07:30:00.000Z".into(),
                epoch("2026-03-10T12:00:00.000Z")
            ),
            Ok(json!({
                "kind": "accepted",
                "occurrenceAt": "2026-03-10T06:30:00.000Z"
            }))
        );
        // Unsatisfiable NY 2nd Sunday March 02:30 exhausts cleanly
        let always_gap = "DTSTART;TZID=America/New_York:20260307T023000\nRRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;BYHOUR=2;BYMINUTE=30";
        assert_eq!(
            rrule_next(always_gap.into(), epoch("2026-09-16T00:00:00.000Z")),
            Ok(json!({ "kind": "accepted" }))
        );
        // Inclusive absolute UNTIL in Asia/Singapore
        let until_rule =
            "DTSTART;TZID=Asia/Singapore:20260916T090000\nRRULE:FREQ=DAILY;UNTIL=20260917T010000Z";
        assert_eq!(
            rrule_resolve(
                until_rule.into(),
                "2026-09-16T01:00:00.000Z".into(),
                epoch("2026-09-18T01:00:00.000Z")
            ),
            Ok(json!({
                "kind": "accepted",
                "occurrenceAt": "2026-09-17T01:00:00.000Z"
            }))
        );
    }

    #[test]
    fn evaluates_rrule_byweekno_byyearday_and_year_9999_bounds() {
        // Year 9999 Los Angeles boundary
        let last_day = "DTSTART;TZID=America/Los_Angeles:99991230T200000\nRRULE:FREQ=DAILY";
        assert_eq!(
            rrule_next(last_day.into(), epoch("2026-09-16T00:00:00.000Z")),
            Ok(json!({ "kind": "accepted", "nextScheduledAt": "9999-12-31T04:00:00.000Z" }))
        );
        assert_eq!(
            rrule_resolve(
                last_day.into(),
                "9999-12-31T04:00:00.000Z".into(),
                epoch("9999-12-31T05:00:00.000Z")
            ),
            Ok(json!({ "kind": "accepted", "occurrenceAt": "9999-12-31T04:00:00.000Z" }))
        );
        // Sparse COUNT leap Mondays from year 0100
        let leap_mondays = "DTSTART:01000101T000000Z\nRRULE:FREQ=YEARLY;COUNT=1000;BYMONTH=2;BYMONTHDAY=29;BYDAY=MO";
        assert_eq!(
            rrule_next(leap_mondays.into(), epoch("2026-09-16T00:00:00.000Z")),
            Ok(json!({ "kind": "accepted", "nextScheduledAt": "2044-02-29T00:00:00.000Z" }))
        );
        // BYWEEKNO + BYDAY
        let wk1 = "DTSTART:20250101T090000Z\nRRULE:FREQ=YEARLY;BYWEEKNO=1;BYDAY=MO";
        assert_eq!(
            rrule_next(wk1.into(), epoch("2025-12-25T00:00:00.000Z")),
            Ok(json!({ "kind": "accepted", "nextScheduledAt": "2025-12-29T09:00:00.000Z" }))
        );
        // BYYEARDAY negative
        let yd = "DTSTART:20240101T090000Z\nRRULE:FREQ=YEARLY;BYYEARDAY=-1";
        assert_eq!(
            rrule_next(yd.into(), epoch("2024-01-02T00:00:00.000Z")),
            Ok(json!({ "kind": "accepted", "nextScheduledAt": "2024-12-31T09:00:00.000Z" }))
        );
    }
}
