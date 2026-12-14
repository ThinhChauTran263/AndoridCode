//! Differential-gated (rust-anything gate PASS, 2,200/2,200 exact cases, 100% cov)
//! Pure-Rust port of ZCode `automationCron.ts` and `automationCronValidation.ts`.

#![forbid(unsafe_code)]

use super::js;
use serde_json::{Value, json};

const ONE_SHOT_MISSED_RUN_GRACE_MS: f64 = 60_000.0;
const ONE_SHOT_STALE_TARGET_WINDOW_MS: f64 = 1_800_000.0;
const MAX_MONTHLY_INTERVAL: f64 = 1_200.0;
const MAX_JS_TIME_MS: f64 = 8.64e15;

fn is_js_ws(c: char) -> bool {
    c.is_whitespace() || c == '\u{FEFF}'
}

fn is_nullish(v: &Value) -> bool {
    v.is_null() || js::is_undefined(v)
}

fn js_truthy(v: &Value) -> bool {
    if is_nullish(v) {
        return false;
    }
    if let Some(x) = js::as_number(v) {
        return x != 0.0 && !x.is_nan();
    }
    match v {
        Value::Bool(b) => *b,
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn val_to_f64(v: &Value) -> f64 {
    if let Some(x) = js::as_number(v) {
        return x;
    }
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
            let t = s.trim_matches(is_js_ws);
            if t.is_empty() {
                0.0
            } else {
                t.parse::<f64>().unwrap_or(f64::NAN)
            }
        }
        _ => f64::NAN,
    }
}

fn time_clip(ms: f64) -> f64 {
    if !ms.is_finite() || ms.abs() > MAX_JS_TIME_MS {
        f64::NAN
    } else {
        let t = ms.trunc();
        if t == 0.0 { 0.0 } else { t }
    }
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (
        yoe + era * 400 + i64::from(m <= 2),
        m,
        doy - (153 * mp + 2) / 5 + 1,
    )
}

#[derive(Clone, Copy)]
struct JsDate(f64);

impl JsDate {
    fn from_ms(ms: f64) -> Self {
        Self(time_clip(ms))
    }

    fn from_ymd_hm(y: f64, m0: f64, d: f64, h: f64, min: f64) -> Self {
        if !(y.is_finite() && m0.is_finite() && d.is_finite() && h.is_finite() && min.is_finite()) {
            return Self(f64::NAN);
        }
        let mut yi = y.trunc() as i64;
        if (0..=99).contains(&yi) {
            yi += 1900;
        }
        let mi = m0.trunc() as i64;
        let days = days_from_civil(
            yi.saturating_add(mi.div_euclid(12)),
            mi.rem_euclid(12) + 1,
            1,
        )
        .saturating_add((d.trunc() as i64).saturating_sub(1));
        Self::from_ms(
            (days as f64) * 86_400_000.0
                + (h.trunc() as i64 as f64) * 3_600_000.0
                + (min.trunc() as i64 as f64) * 60_000.0,
        )
    }

    fn parts(self) -> Option<(i64, i64, i64, i64, i64, i64)> {
        if !self.0.is_finite() {
            return None;
        }
        let ms = self.0 as i64;
        let days = ms.div_euclid(86_400_000);
        let rem = ms.rem_euclid(86_400_000);
        let (y, m1, d) = civil_from_days(days);
        Some((
            y,
            m1 - 1,
            d,
            rem / 3_600_000,
            (rem % 3_600_000) / 60_000,
            (days + 4).rem_euclid(7),
        ))
    }

    fn year(self) -> f64 {
        self.parts().map_or(f64::NAN, |p| p.0 as f64)
    }
    fn month0(self) -> f64 {
        self.parts().map_or(f64::NAN, |p| p.1 as f64)
    }
    fn day(self) -> f64 {
        self.parts().map_or(f64::NAN, |p| p.2 as f64)
    }
    fn hours(self) -> f64 {
        self.parts().map_or(f64::NAN, |p| p.3 as f64)
    }
    fn minutes(self) -> f64 {
        self.parts().map_or(f64::NAN, |p| p.4 as f64)
    }
    fn dow(self) -> f64 {
        self.parts().map_or(f64::NAN, |p| p.5 as f64)
    }

    fn with_minutes_zero_sec(self, min: f64) -> Self {
        let Some((y, m0, d, h, _, _)) = self.parts() else {
            return Self(f64::NAN);
        };
        if !min.is_finite() {
            return Self(f64::NAN);
        }
        Self::from_ms(
            (days_from_civil(y, m0 + 1, d) as f64) * 86_400_000.0
                + (h as f64) * 3_600_000.0
                + min.trunc() * 60_000.0,
        )
    }

    fn at_time(self, h: f64, m: f64) -> Self {
        Self::from_ymd_hm(self.year(), self.month0(), self.day(), h, m)
    }
}

// --- Croner-compatible 5/6-field cron & one-shot date parser ---

struct CronSpec {
    sec: u64,
    min: u64,
    hour: u32,
    dom: u32,
    month: u16,
    dow: u8,
    dom_star: bool,
    dow_star: bool,
}

enum CronKind {
    Pattern(CronSpec),
    Once(f64),
}

fn parse_cron_atom(
    s: &str,
    min: u32,
    max: u32,
    names: &[&str],
    name_base: u32,
    allow_7: bool,
) -> Option<u32> {
    let up = s.to_ascii_uppercase();
    if let Some(idx) = names.iter().position(|&n| n == up) {
        return Some(name_base + idx as u32);
    }
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let v: u32 = s.parse().ok()?;
    if allow_7 && v == 7 {
        return Some(0);
    }
    (v >= min && v <= max).then_some(v)
}

fn parse_cron_field(
    field: &str,
    min: u32,
    max: u32,
    names: &[&str],
    base: u32,
    allow_7: bool,
) -> Option<(u64, bool)> {
    let is_star = matches!(field, "*" | "?");
    let mut mask = 0u64;
    for part in field.split(',') {
        if part.is_empty() {
            return None;
        }
        let (rp, step) = match part.split_once('/') {
            Some((r, st)) => {
                if st.is_empty() || !st.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                let n: u32 = st.parse().ok()?;
                if n == 0 {
                    return None;
                }
                (r, Some(n))
            }
            None => (part, None),
        };
        let (lo, hi) = if matches!(rp, "*" | "?") {
            (min, max)
        } else if let Some((a, b)) = rp.split_once('-') {
            let s = if allow_7 && a == "7" {
                0
            } else {
                parse_cron_atom(a, min, max, names, base, allow_7)?
            };
            let e = if allow_7 && b == "7" {
                7
            } else {
                parse_cron_atom(b, min, max, names, base, allow_7)?
            };
            if s > e {
                return None;
            }
            (s, e)
        } else {
            let v = parse_cron_atom(rp, min, max, names, base, allow_7)?;
            (v, if step.is_some() { max } else { v })
        };
        let mut cur = lo;
        let st = step.unwrap_or(1);
        while cur <= hi {
            mask |= 1u64 << (if allow_7 && cur == 7 { 0 } else { cur });
            cur = cur.saturating_add(st);
        }
    }
    (mask != 0).then_some((mask, is_star))
}

fn parse_croner_date(expr: &str) -> Option<f64> {
    let b = expr.as_bytes();
    if b.len() >= 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b[0..4].iter().all(u8::is_ascii_digit)
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[8..10].iter().all(u8::is_ascii_digit)
    {
        let (y, mo, d): (i64, i64, i64) = (
            expr[0..4].parse().ok()?,
            expr[5..7].parse().ok()?,
            expr[8..10].parse().ok()?,
        );
        if !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
            return None;
        }
        let rest = &expr[10..];
        let (h, min, sec) = if let Some(t) = rest.strip_prefix(['T', 't', ' ']) {
            let mut tp = t.trim_end_matches(['Z', 'z']).split(':');
            let (hh, mm): (i64, i64) = (tp.next()?.parse().ok()?, tp.next()?.parse().ok()?);
            let ss: i64 = tp
                .next()
                .and_then(|s| s.split('.').next()?.parse().ok())
                .unwrap_or(0);
            if !(0..=23).contains(&hh) || !(0..=59).contains(&mm) || !(0..=59).contains(&ss) {
                return None;
            }
            (hh, mm, ss)
        } else {
            (0, 0, 0)
        };
        let c = time_clip(
            (days_from_civil(y, mo, d) as f64) * 86_400_000.0
                + (h as f64) * 3_600_000.0
                + (min as f64) * 60_000.0
                + (sec as f64) * 1_000.0,
        );
        return c.is_finite().then_some(c);
    }
    let nums: Vec<&str> = expr
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .collect();
    if nums.len() == 1
        && let Ok(n) = nums[0].parse::<i64>()
        && (0..=9999).contains(&n)
    {
        let (y, m1) = if n == 0 {
            (2000, 1)
        } else if n <= 12 {
            (2001, n)
        } else if n < 100 {
            (2000 + n, 1)
        } else {
            (n, 1)
        };
        let c = time_clip((days_from_civil(y, m1, 1) as f64) * 86_400_000.0);
        return c.is_finite().then_some(c);
    }
    None
}

fn parse_cron(expr: &str) -> Result<CronKind, String> {
    const MONTHS: &[&str] = &[
        "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
    ];
    const DOWS: &[&str] = &["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];
    if expr.find(':').is_some_and(|i| i > 0) {
        return parse_croner_date(expr)
            .map(CronKind::Once)
            .ok_or_else(|| "Error: Invalid ISO8601 passed to timezone parser.".to_string());
    }
    let trimmed = expr.trim_matches(is_js_ws);
    let nick = match trimmed.to_ascii_lowercase().as_str() {
        "@yearly" | "@annually" => Some((1u64, 1u32, 1u32 << 1, 1u16 << 1, 0x7fu8, false, true)),
        "@monthly" => Some((1, 1, 1 << 1, 0x1ffe, 0x7f, false, true)),
        "@weekly" => Some((1, 1, !1u32, 0x1ffe, 1, true, false)),
        "@daily" | "@midnight" => Some((1, 1, !1u32, 0x1ffe, 0x7f, true, true)),
        "@hourly" => Some((1, 0x00ff_ffff, !1u32, 0x1ffe, 0x7f, true, true)),
        _ => None,
    };
    if let Some((min, hour, dom, month, dow, dom_star, dow_star)) = nick {
        return Ok(CronKind::Pattern(CronSpec {
            sec: 1,
            min,
            hour,
            dom,
            month,
            dow,
            dom_star,
            dow_star,
        }));
    }
    let parts: Vec<&str> = trimmed.split(is_js_ws).filter(|p| !p.is_empty()).collect();
    let (s_s, m_s, h_s, d_s, mo_s, dw_s) = match parts.as_slice() {
        [m, h, d, mo, dw] => ("0", *m, *h, *d, *mo, *dw),
        [s, m, h, d, mo, dw] => (*s, *m, *h, *d, *mo, *dw),
        _ => return Err("TypeError: CronPattern: invalid field count".to_string()),
    };
    let err = || "TypeError: CronPattern: invalid field".to_string();
    let (sec, _) = parse_cron_field(s_s, 0, 59, &[], 0, false).ok_or_else(err)?;
    let (min, _) = parse_cron_field(m_s, 0, 59, &[], 0, false).ok_or_else(err)?;
    let (hour, _) = parse_cron_field(h_s, 0, 23, &[], 0, false).ok_or_else(err)?;
    let (dom, dom_star) = parse_cron_field(d_s, 1, 31, &[], 0, false).ok_or_else(err)?;
    let (month, _) = parse_cron_field(mo_s, 1, 12, MONTHS, 1, false).ok_or_else(err)?;
    let (dow, dow_star) = parse_cron_field(dw_s, 0, 6, DOWS, 0, true).ok_or_else(err)?;
    Ok(CronKind::Pattern(CronSpec {
        sec,
        min,
        hour: hour as u32,
        dom: dom as u32,
        month: month as u16,
        dow: dow as u8,
        dom_star,
        dow_star,
    }))
}

fn days_in_month(y: i64, m1: i64) -> i64 {
    match m1 {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        2 => {
            if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

impl CronSpec {
    fn day_matches(&self, y: i64, m1: i64, d: i64) -> bool {
        let dom_ok = (self.dom & (1u32 << d)) != 0;
        let dow_ok = (self.dow & (1u8 << (days_from_civil(y, m1, d) + 4).rem_euclid(7))) != 0;
        match (self.dom_star, self.dow_star) {
            (true, true) => true,
            (true, false) => dow_ok,
            (false, true) => dom_ok,
            (false, false) => dom_ok || dow_ok,
        }
    }

    fn step_run(&self, from_ms: f64, forward: bool) -> Option<f64> {
        let d = JsDate::from_ms(from_ms);
        if !d.0.is_finite() {
            return None;
        }
        let start_sec = if forward {
            (d.0 / 1000.0).floor() as i64 + 1
        } else {
            (d.0 / 1000.0).ceil() as i64 - 1
        };
        let (mut y, mut m1, mut day) = civil_from_days(start_sec.div_euclid(86_400));
        let rem = start_sec.rem_euclid(86_400);
        let (mut h, mut min, mut sec) = (rem / 3600, (rem % 3600) / 60, rem % 60);
        let (lo_y, hi_y) = (y - 28, y + 28);
        let (rh, rm, rs) = if forward { (0, 0, 0) } else { (23, 59, 59) };
        let delta = if forward { 1 } else { -1 };
        while y >= lo_y && y <= hi_y {
            if (self.month & (1u16 << m1)) == 0 || day < 1 || day > days_in_month(y, m1) {
                m1 += delta;
                if m1 > 12 {
                    m1 = 1;
                    y += 1;
                } else if m1 < 1 {
                    m1 = 12;
                    y -= 1;
                }
                day = if forward { 1 } else { days_in_month(y, m1) };
                (h, min, sec) = (rh, rm, rs);
                continue;
            }
            if !self.day_matches(y, m1, day) {
                day += delta;
                (h, min, sec) = (rh, rm, rs);
                continue;
            }
            if (self.hour & (1u32 << h)) == 0 {
                h += delta;
                (min, sec) = (rm, rs);
                if !(0..24).contains(&h) {
                    h = rh;
                    day += delta;
                }
                continue;
            }
            if (self.min & (1u64 << min)) == 0 {
                min += delta;
                sec = rs;
                if !(0..60).contains(&min) {
                    min = rm;
                    h += delta;
                    if !(0..24).contains(&h) {
                        h = rh;
                        day += delta;
                    }
                }
                continue;
            }
            if (self.sec & (1u64 << sec)) == 0 {
                sec += delta;
                if !(0..60).contains(&sec) {
                    sec = rs;
                    min += delta;
                    if !(0..60).contains(&min) {
                        min = rm;
                        h += delta;
                        if !(0..24).contains(&h) {
                            h = rh;
                            day += delta;
                        }
                    }
                }
                continue;
            }
            let c = time_clip(
                (days_from_civil(y, m1, day) as f64) * 86_400_000.0
                    + (h as f64) * 3_600_000.0
                    + (min as f64) * 60_000.0
                    + (sec as f64) * 1_000.0,
            );
            return c.is_finite().then_some(c);
        }
        None
    }
}

impl CronKind {
    fn run(&self, from_ms: f64, forward: bool) -> Option<f64> {
        match self {
            CronKind::Pattern(s) => s.step_run(from_ms, forward),
            CronKind::Once(t) => {
                let d = JsDate::from_ms(from_ms);
                (d.0.is_finite() && if forward { *t > d.0 } else { *t < d.0 }).then_some(*t)
            }
        }
    }
}

// --- Exported functions ---

fn int_in(v: &Value, min: i64, max: i64) -> bool {
    js::as_number(v).is_some_and(|x| {
        x.is_finite() && x.fract() == 0.0 && (x as i64) >= min && (x as i64) <= max
    })
}

fn ints_in(v: Option<&Value>, min: i64, max: i64) -> bool {
    v.and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty() && a.iter().all(|i| int_in(i, min, max)))
}

pub fn is_valid_cron_expr(cron_expr: String) -> Result<bool, String> {
    Ok(parse_cron(&cron_expr).is_ok())
}

pub fn assert_valid_automation_schedule_rule(rule: Value) -> Result<bool, String> {
    if is_nullish(&rule) {
        return Err("TypeError: Cannot read properties of null or undefined".to_string());
    }
    let err = |m: &str| format!("Error: 非法的定时任务调度规则：{m}");
    let unit = rule.get("unit").and_then(Value::as_str).unwrap_or("");
    if !matches!(
        unit,
        "minute" | "hourly" | "daily" | "weekly" | "monthly" | "yearly"
    ) {
        return Err(err("unit 不受支持"));
    }
    let iv = rule.get("interval").and_then(js::as_number);
    if !iv.is_some_and(|x| x.is_finite() && x.fract() == 0.0 && x >= 1.0) {
        return Err(err("interval 必须是正整数"));
    }
    if unit == "monthly" && iv.is_some_and(|x| x > MAX_MONTHLY_INTERVAL) {
        return Err(err("monthly interval 不能超过 1200"));
    }
    if !rule.get("hour").is_some_and(|v| int_in(v, 0, 23)) {
        return Err(err("hour 必须是 0-23 的整数"));
    }
    if !rule.get("minute").is_some_and(|v| int_in(v, 0, 59)) {
        return Err(err("minute 必须是 0-59 的整数"));
    }
    if let Some(mm) = rule.get("monthlyMode").filter(|v| !js::is_undefined(v))
        && !matches!(mm.as_str(), Some("date" | "weekday"))
    {
        return Err(err("monthlyMode 不受支持"));
    }
    let (wd, md, mo) = (
        rule.get("weekdays"),
        rule.get("monthDays"),
        rule.get("months"),
    );
    if wd.is_some_and(js_truthy) && !ints_in(wd, 0, 6) {
        return Err(err("weekdays 必须是 0-6 的非空整数数组"));
    }
    if unit == "weekly" && !ints_in(wd, 0, 6) {
        return Err(err("weekly 规则必须包含有效的 weekdays"));
    }
    if unit == "monthly" {
        let is_wd = rule.get("monthlyMode").and_then(Value::as_str) == Some("weekday");
        if is_wd && !ints_in(wd, 0, 6) {
            return Err(err("monthly weekday 规则必须包含有效的 weekdays"));
        }
        if !is_wd && !ints_in(md, 1, 31) {
            return Err(err("monthly date 规则必须包含有效的 monthDays"));
        }
    }
    if mo.is_some_and(js_truthy) && !ints_in(mo, 1, 12) {
        return Err(err("months 必须是 1-12 的非空整数数组"));
    }
    if md.is_some_and(js_truthy) && !ints_in(md, 1, 31) {
        return Err(err("monthDays 必须是 1-31 的非空整数数组"));
    }
    Ok(true)
}

fn json_val(v: Option<&Value>) -> Value {
    let Some(x) = v.filter(|x| !js::is_undefined(x)) else {
        return Value::Null;
    };
    if let Some(n) = js::as_number(x) {
        return if !n.is_finite() {
            Value::Null
        } else if n == 0.0 {
            json!(0)
        } else if n.fract() == 0.0 && n >= i64::MIN as f64 && n <= i64::MAX as f64 {
            json!(n as i64)
        } else {
            json!(n)
        };
    }
    match x {
        Value::Array(a) => Value::Array(a.iter().map(|i| json_val(Some(i))).collect()),
        _ => x.clone(),
    }
}

fn sorted_nums(v: Option<&Value>) -> Result<Value, String> {
    let Some(val) = v.filter(|x| js_truthy(x)) else {
        return Ok(Value::Null);
    };
    let mut items = val
        .as_array()
        .ok_or_else(|| "TypeError: value is not iterable".to_string())?
        .clone();
    items.sort_by(|a, b| {
        let d = val_to_f64(a) - val_to_f64(b);
        if d < 0.0 {
            std::cmp::Ordering::Less
        } else if d > 0.0 {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    Ok(Value::Array(
        items.iter().map(|i| json_val(Some(i))).collect(),
    ))
}

pub fn schedule_rule_definition(rule: Value) -> Result<String, String> {
    if is_nullish(&rule) {
        return Err("TypeError: Cannot read properties of null or undefined".to_string());
    }
    let arr = Value::Array(vec![
        json_val(rule.get("unit")),
        json_val(rule.get("interval")),
        json_val(rule.get("hour")),
        json_val(rule.get("minute")),
        sorted_nums(rule.get("weekdays"))?,
        sorted_nums(rule.get("monthDays"))?,
        sorted_nums(rule.get("months"))?,
        json_val(rule.get("monthlyMode").filter(|v| !is_nullish(v))),
    ]);
    serde_json::to_string(&arr).map_err(|e| e.to_string())
}

pub fn is_one_shot_automation(automation: Value) -> Result<bool, String> {
    if is_nullish(&automation) {
        return Err("TypeError: Cannot read properties of null or undefined".to_string());
    }
    if automation.get("recurring").is_some_and(js_truthy) {
        return Ok(false);
    }
    Ok(automation
        .get("maxRuns")
        .filter(|v| !is_nullish(v))
        .map_or(1.0, val_to_f64)
        <= 1.0)
}

pub fn compute_next_run_at(cron_expr: String, from: f64) -> Result<Option<f64>, String> {
    Ok(parse_cron(&cron_expr)?.run(from, true))
}

pub fn build_relative_delay_schedule(delay_minutes: f64, from: f64) -> Result<Value, String> {
    let t = JsDate::from_ms(from + delay_minutes * 60_000.0);
    Ok(json!({
        "cronExpr": format!("{} {} {} {} *", js::number_to_string(t.minutes()), js::number_to_string(t.hours()), js::number_to_string(t.day()), js::number_to_string(t.month0() + 1.0)),
        "scheduleRule": { "unit": "minute", "interval": js::number(delay_minutes), "hour": js::number(t.hours()), "minute": js::number(t.minutes()), "anchorAt": js::number(from) }
    }))
}

pub fn compute_schedule_rule_next_run_at(rule: Value, from: f64) -> Result<Option<f64>, String> {
    if is_nullish(&rule) {
        return Err("TypeError: Cannot read properties of null or undefined".to_string());
    }
    let raw_iv = rule.get("interval").map_or(f64::NAN, val_to_f64).floor();
    let iv = if raw_iv.is_nan() {
        f64::NAN
    } else {
        raw_iv.max(1.0)
    };
    let anchor_at = rule.get("anchorAt").map_or(f64::NAN, val_to_f64);
    let hour = rule.get("hour").map_or(f64::NAN, val_to_f64);
    let minute = rule.get("minute").map_or(f64::NAN, val_to_f64);
    let anchor = JsDate::from_ms(anchor_at);
    let unit = rule.get("unit").and_then(Value::as_str).unwrap_or("");
    if unit == "minute" {
        let step = iv * 60_000.0;
        let s = ((from - anchor_at) / step).floor() + 1.0;
        return Ok(Some(
            anchor_at + (if s.is_nan() { f64::NAN } else { s.max(1.0) }) * step,
        ));
    }
    if unit == "hourly" {
        let base = anchor.with_minutes_zero_sec(minute);
        let step = iv * 3_600_000.0;
        let s = ((from - base.0) / step).floor() + 1.0;
        return Ok(Some(
            base.0 + (if s.is_nan() { f64::NAN } else { s.max(0.0) }) * step,
        ));
    }
    if !anchor.0.is_finite() {
        return Ok(None);
    }
    let first_of = |k: &str| {
        rule.get(k)
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .filter(|v| !is_nullish(v))
            .map(val_to_f64)
    };
    if unit == "daily" {
        for idx in 0..36_600 {
            let c = JsDate::from_ymd_hm(
                anchor.year(),
                anchor.month0(),
                anchor.day() + (idx as f64) * iv,
                0.0,
                0.0,
            )
            .at_time(hour, minute)
            .0;
            if c > from {
                return Ok(Some(c));
            }
        }
        return Ok(None);
    }
    if unit == "weekly" {
        let aw0 = JsDate::from_ymd_hm(anchor.year(), anchor.month0(), anchor.day(), 0.0, 0.0);
        let aw = JsDate::from_ymd_hm(
            aw0.year(),
            aw0.month0(),
            aw0.day() - ((aw0.dow() + 6.0) % 7.0),
            0.0,
            0.0,
        );
        let mut wds: Vec<f64> = rule
            .get("weekdays")
            .and_then(Value::as_array)
            .filter(|a| !a.is_empty())
            .map_or_else(|| vec![1.0], |a| a.iter().map(val_to_f64).collect());
        wds.sort_by_key(|a| js::number_to_string(*a));
        let mut w = 0.0;
        while w < 5_220.0 {
            for &wd in &wds {
                let c = JsDate::from_ymd_hm(
                    aw.year(),
                    aw.month0(),
                    aw.day() + w * 7.0 + ((wd + 6.0) % 7.0),
                    0.0,
                    0.0,
                )
                .at_time(hour, minute)
                .0;
                if c > from {
                    return Ok(Some(c));
                }
            }
            w += iv;
        }
        return Ok(None);
    }
    if unit == "monthly" {
        let is_wd = rule.get("monthlyMode").and_then(Value::as_str) == Some("weekday");
        let wd0 = first_of("weekdays").unwrap_or(1.0);
        let mut mds: Vec<f64> = rule
            .get("monthDays")
            .and_then(Value::as_array)
            .filter(|a| !a.is_empty())
            .map_or_else(|| vec![1.0], |a| a.iter().map(val_to_f64).collect());
        js::sort(&mut mds, |a, b| a - b);
        let mut off = 0.0;
        while off <= 1_200.0 {
            let m = JsDate::from_ymd_hm(anchor.year(), anchor.month0() + off, 1.0, 0.0, 0.0);
            let cands: Vec<JsDate> = if is_wd {
                let first = JsDate::from_ymd_hm(m.year(), m.month0(), 1.0, 0.0, 0.0);
                let delta = ((wd0 - first.dow() + 7.0) % 7.0 + 7.0) % 7.0;
                vec![JsDate::from_ymd_hm(
                    m.year(),
                    m.month0(),
                    1.0 + delta,
                    0.0,
                    0.0,
                )]
            } else {
                mds.iter()
                    .map(|&d| JsDate::from_ymd_hm(m.year(), m.month0(), d, 0.0, 0.0))
                    .filter(|d| d.month0() == m.month0())
                    .collect()
            };
            for d in cands {
                let c = d.at_time(hour, minute).0;
                if c > from {
                    return Ok(Some(c));
                }
            }
            off += iv;
        }
        return Ok(None);
    }
    let tm =
        first_of("months").map_or_else(|| anchor.month0(), |x| (((x - 1.0) % 12.0) + 12.0) % 12.0);
    let td = first_of("monthDays").unwrap_or_else(|| anchor.day());
    let mut off = 0.0;
    while off < 400.0 {
        let d = JsDate::from_ymd_hm(anchor.year() + off, tm, td, 0.0, 0.0);
        if d.month0() == tm {
            let c = d.at_time(hour, minute).0;
            if c > from {
                return Ok(Some(c));
            }
        }
        off += iv;
    }
    Ok(None)
}

pub fn infer_minute_interval_schedule_rule(
    cron_expr: String,
    anchor_at: f64,
) -> Result<Option<Value>, String> {
    let parts: Vec<&str> = cron_expr
        .trim_matches(is_js_ws)
        .split(is_js_ws)
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() != 5 || parts[1..] != ["*", "*", "*", "*"] {
        return Ok(None);
    }
    let Some(s) = parts[0].strip_prefix("*/") else {
        return Ok(None);
    };
    if s.is_empty()
        || !s.starts_with(|c: char| matches!(c, '1'..='9'))
        || !s.bytes().all(|b| b.is_ascii_digit())
    {
        return Ok(None);
    }
    let a = JsDate::from_ms(anchor_at);
    Ok(Some(
        json!({ "unit": "minute", "interval": js::number(s.parse::<f64>().unwrap_or(f64::NAN)), "hour": js::number(a.hours()), "minute": js::number(a.minutes()), "anchorAt": js::number(anchor_at) }),
    ))
}

fn parse_cron_int(tok: &str) -> Option<f64> {
    let t = tok.trim_matches(is_js_ws);
    let v = if t.is_empty() {
        0.0
    } else {
        t.parse::<f64>().ok()?
    };
    (v.is_finite() && v.fract() == 0.0).then_some(if v == 0.0 { 0.0 } else { v })
}

pub fn build_interval_schedule_rule(
    interval_unit: String,
    interval: f64,
    cron_expr: String,
    anchor_at: f64,
) -> Result<Value, String> {
    let parts: Vec<&str> = cron_expr
        .trim_matches(is_js_ws)
        .split(is_js_ws)
        .filter(|p| !p.is_empty())
        .collect();
    let single = |i: usize| {
        parts
            .get(i)
            .filter(|&&t| !matches!(t, "*" | "?"))
            .and_then(|t| parse_cron_int(t))
    };
    let list = |i: usize| {
        parts
            .get(i)
            .filter(|&&t| !matches!(t, "*" | "?"))
            .and_then(|t| {
                let vs: Vec<f64> = t.split(',').filter_map(parse_cron_int).collect();
                (!vs.is_empty()).then_some(vs)
            })
    };
    let (fm, fh, fmd, fmo, fwd) = if parts.len() >= 5 {
        (single(0), single(1), list(2), list(3), list(4))
    } else {
        (None, None, None, None, None)
    };
    let a = JsDate::from_ms(anchor_at);
    let (min, hr) = (
        fm.unwrap_or_else(|| a.minutes()),
        fh.unwrap_or_else(|| a.hours()),
    );
    let (mds, mos, wds) = (
        fmd.unwrap_or_else(|| vec![a.day()]),
        fmo.unwrap_or_else(|| vec![a.month0() + 1.0]),
        fwd.unwrap_or_else(|| vec![1.0]),
    );
    let arr = |xs: &[f64]| Value::Array(xs.iter().copied().map(js::number).collect());
    let (iv, at) = (js::number(interval), js::number(anchor_at));
    match interval_unit.as_str() {
        "minute" => Ok(
            json!({ "unit": "minute", "interval": iv, "hour": js::number(a.hours()), "minute": js::number(a.minutes()), "anchorAt": at }),
        ),
        "hourly" => Ok(
            json!({ "unit": "hourly", "interval": iv, "hour": 0, "minute": js::number(min), "anchorAt": at }),
        ),
        "daily" => Ok(
            json!({ "unit": "daily", "interval": iv, "hour": js::number(hr), "minute": js::number(min), "anchorAt": at }),
        ),
        "weekly" => Ok(
            json!({ "unit": "weekly", "interval": iv, "hour": js::number(hr), "minute": js::number(min), "weekdays": arr(&wds), "anchorAt": at }),
        ),
        "monthly" => Ok(
            json!({ "unit": "monthly", "interval": iv, "hour": js::number(hr), "minute": js::number(min), "monthDays": arr(&mds), "monthlyMode": "date", "anchorAt": at }),
        ),
        "yearly" => Ok(
            json!({ "unit": "yearly", "interval": iv, "hour": js::number(hr), "minute": js::number(min), "months": arr(&mos), "monthDays": arr(&mds), "anchorAt": at }),
        ),
        other => Err(format!("Error: Unsupported intervalUnit: {other}")),
    }
}

pub fn compute_automation_next_run_at(automation: Value, from: f64) -> Result<Option<f64>, String> {
    if is_nullish(&automation) {
        return Err("TypeError: Cannot read properties of null or undefined".to_string());
    }
    if let Some(rule) = automation.get("scheduleRule").filter(|v| js_truthy(v)) {
        return compute_schedule_rule_next_run_at(rule.clone(), from);
    }
    let expr = automation
        .get("cronExpr")
        .and_then(Value::as_str)
        .ok_or_else(|| "TypeError: expected string cronExpr".to_string())?;
    compute_next_run_at(expr.to_string(), from)
}

pub fn compute_initial_automation_next_run_at(
    automation: Value,
    from: f64,
) -> Result<Option<f64>, String> {
    let next_run = compute_automation_next_run_at(automation.clone(), from)?;
    let expr = automation
        .get("cronExpr")
        .and_then(Value::as_str)
        .unwrap_or("");
    let parts: Vec<&str> = expr
        .trim_matches(is_js_ws)
        .split(is_js_ws)
        .filter(|p| !p.is_empty())
        .collect();
    let fixed = parts.len() == 5
        && parts[4] == "*"
        && parts[..4]
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    if automation.get("recurring").is_some_and(js_truthy)
        || automation.get("scheduleRule").is_some_and(js_truthy)
        || !fixed
    {
        return Ok(next_run);
    }
    let prev = parse_cron(expr)?.run(from, false);
    let age = prev
        .filter(|&p| from >= p && (from - p) <= ONE_SHOT_STALE_TARGET_WINDOW_MS)
        .map(|p| from - p);
    let rolled = next_run.is_none_or(|n| (n - from) > ONE_SHOT_STALE_TARGET_WINDOW_MS);
    if let Some(a) = age
        && rolled
    {
        return if a < ONE_SHOT_MISSED_RUN_GRACE_MS {
            Ok(Some(from))
        } else {
            Err("Error: 一次性定时任务的目标时间已过去".to_string())
        };
    }
    Ok(next_run)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_rules_and_computes_runs() {
        assert_eq!(is_valid_cron_expr("*/5 * * * *".into()), Ok(true));
        assert_eq!(is_valid_cron_expr("60 * * * *".into()), Ok(false));
        assert_eq!(
            assert_valid_automation_schedule_rule(
                json!({"unit":"weekly","interval":1,"hour":9,"minute":0,"weekdays":[1,3,5],"anchorAt":0})
            ),
            Ok(true)
        );
        assert!(assert_valid_automation_schedule_rule(json!({"unit":"monthly","interval":1201,"hour":9,"minute":0,"monthDays":[1],"anchorAt":0})).is_err());
        assert_eq!(is_one_shot_automation(json!({"recurring":false})), Ok(true));
        assert_eq!(is_one_shot_automation(json!({"recurring":true})), Ok(false));
        assert_eq!(
            compute_next_run_at("30 9 15 6 *".into(), 1_767_225_600_000.0),
            Ok(Some(1_781_515_800_000.0))
        );
        assert_eq!(
            compute_initial_automation_next_run_at(
                json!({"cronExpr":"30 9 15 6 *","recurring":false}),
                1_781_515_820_000.0
            ),
            Ok(Some(1_781_515_820_000.0))
        );
        assert!(
            compute_initial_automation_next_run_at(
                json!({"cronExpr":"30 9 15 6 *","recurring":false}),
                1_781_516_100_000.0
            )
            .is_err()
        );
    }
}
