//! Pure-Rust port of OpenCode's contribution activity calendar (`packages/util/src/activity-calendar.ts`).
//!
//! Aligns Monday-first weeks over an end-exclusive timestamp range `[from, to)`,
//! clips long histories to at most 53 weeks (bounded by `max_weeks`), buckets
//! positive step counts into quartile intensity levels `1..=4` (with `0` for empty
//! in-range days and `-1` for out-of-range padding cells), and computes month
//! header spans using each week's clamped Thursday.

#![forbid(unsafe_code)]

use crate::js;
use chrono::{Datelike, Local, TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

const MS_DAY: i64 = 86_400_000;
const MAX_MS: f64 = 8.64e15;
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// A single recorded day of activity (`YYYY-MM-DD` and step count).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActivityDay {
    pub date: String,
    pub steps: f64,
}

/// Input parameters for constructing an activity calendar grid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityCalendarInput {
    pub activity: Vec<ActivityDay>,
    /// Inclusive start timestamp in milliseconds since Unix epoch.
    pub from: f64,
    /// Exclusive end timestamp in milliseconds since Unix epoch.
    pub to: f64,
    /// Maximum number of weeks to display (clamped to `1..=53`).
    pub max_weeks: f64,
}

/// One day cell inside a 7-day Monday-first week row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActivityCell {
    pub date: String,
    pub steps: f64,
    /// `-1` for out-of-range padding, `0` for zero steps, `1..=4` for quartile intensity.
    pub level: i32,
}

/// A contiguous month label spanning one or more week columns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityMonth {
    pub week: usize,
    pub label: String,
    pub span: usize,
}

/// Rendered contribution calendar grid, month headers, and clipping indicator.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActivityCalendar {
    pub weeks: Vec<Vec<ActivityCell>>,
    pub months: Vec<ActivityMonth>,
    pub clipped: bool,
}

fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == 0.0 && b == 0.0 {
        if a.is_sign_negative() || b.is_sign_negative() {
            -0.0
        } else {
            0.0
        }
    } else if a < b {
        a
    } else {
        b
    }
}

fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == 0.0 && b == 0.0 {
        if a.is_sign_positive() || b.is_sign_positive() {
            0.0
        } else {
            -0.0
        }
    } else if a > b {
        a
    } else {
        b
    }
}

fn to_num(v: Option<&Value>) -> Result<f64, String> {
    let Some(v) = v else {
        return Ok(f64::NAN);
    };
    if let Some(n) = js::as_number(v) {
        return Ok(n);
    }
    if js::is_undefined(v) {
        return Ok(f64::NAN);
    }
    match v {
        Value::Null => Ok(0.0),
        Value::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
        Value::String(s) => {
            let t = s.trim();
            Ok(if t.is_empty() {
                0.0
            } else {
                t.parse::<f64>().unwrap_or(f64::NAN)
            })
        }
        Value::Object(o) if o.len() == 1 && o.contains_key("$bigint") => {
            Err("TypeError: Cannot convert a BigInt value to a number".into())
        }
        Value::Array(a) if a.is_empty() => Ok(0.0),
        Value::Array(a) if a.len() == 1 => to_num(a.first()),
        _ => Ok(f64::NAN),
    }
}

fn clip(ms: f64) -> Option<i64> {
    (ms.is_finite() && ms.abs() <= MAX_MS).then(|| ms.trunc() as i64)
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        (yoe as i64) + era * 400 + i64::from(m <= 2),
        m as u32,
        (doy - (153 * mp + 2) / 5 + 1) as u32,
    )
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = (y - era * 400) as u64;
    let m64 = u64::from(m);
    let doy = (153 * (if m64 > 2 { m64 - 3 } else { m64 + 9 }) + 2) / 5 + u64::from(d) - 1;
    era * 146_097 + (yoe * 365 + yoe / 4 - yoe / 100 + doy) as i64 - 719_468
}

fn ordinal_offset(time_ms: f64, offset_ms: f64) -> f64 {
    let Some(ms) = clip(time_ms + offset_ms) else {
        return f64::NAN;
    };
    let days = ms.div_euclid(MS_DAY);
    let (y, m, d) = civil_from_days(days);
    let eff = if (0..=99).contains(&y) {
        days_from_civil(1900 + y, m, d)
    } else {
        days
    };
    clip((eff as f64) * (MS_DAY as f64)).map_or(f64::NAN, |_| eff as f64)
}

fn ordinal_local(time_ms: f64) -> f64 {
    let Some(ms) = clip(time_ms) else {
        return f64::NAN;
    };
    if let Some(dt) = Local.timestamp_millis_opt(ms).single() {
        let y = i64::from(dt.year());
        let eff_year = if (0..=99).contains(&y) { 1900 + y } else { y };
        let days = days_from_civil(eff_year, dt.month(), dt.day());
        return clip((days as f64) * (MS_DAY as f64)).map_or(f64::NAN, |_| days as f64);
    }
    ordinal_offset(time_ms, 0.0)
}

fn iso_day(days_f: f64) -> Result<String, String> {
    let ms = clip(days_f * (MS_DAY as f64)).ok_or("RangeError: Invalid time value")?;
    let (y, m, d) = civil_from_days(ms.div_euclid(MS_DAY));
    Ok(if (0..=9999).contains(&y) {
        format!("{y:04}-{m:02}-{d:02}")
    } else if y < 0 {
        format!("-{:06}-{m:02}", y.unsigned_abs())
    } else {
        format!("+{y:06}-{m:02}")
    })
}

fn month_label(days_f: f64) -> Result<&'static str, String> {
    let ms = clip(days_f * (MS_DAY as f64)).ok_or("RangeError: Invalid time value")?;
    let (_, m, _) = civil_from_days(ms.div_euclid(MS_DAY));
    MONTHS
        .get((m.saturating_sub(1)) as usize)
        .copied()
        .ok_or_else(|| "RangeError: Invalid time value".into())
}

fn same_vz(a: &Value, b: &Value) -> bool {
    match (js::as_number(a), js::as_number(b)) {
        (Some(x), Some(y)) => (x.is_nan() && y.is_nan()) || x == y,
        _ => (js::is_undefined(a) && js::is_undefined(b)) || a == b,
    }
}

fn strict_eq(a: &Value, b: &Value) -> bool {
    match (js::as_number(a), js::as_number(b)) {
        (Some(x), Some(y)) => x == y,
        _ => (js::is_undefined(a) && js::is_undefined(b)) || a == b,
    }
}

fn build_calendar_typed(
    input: &ActivityCalendarInput,
    from: f64,
    to: f64,
) -> Result<ActivityCalendar, String> {
    let monday = clip(from * (MS_DAY as f64)).map_or(f64::NAN, |ms| {
        let dow = (ms.div_euclid(MS_DAY) + 4).rem_euclid(7);
        from - ((dow + 6) % 7) as f64
    });
    let total = if input.to <= input.from {
        0.0
    } else {
        ((to - monday) / 7.0).floor() + 1.0
    };
    let count = js_min(js_min(total, 53.0), js_max(1.0, input.max_weeks.floor()));
    let start = monday + js_max(0.0, total - count) * 7.0;

    let mut values: Vec<(&str, f64)> = Vec::with_capacity(input.activity.len());
    for day in &input.activity {
        if let Some(slot) = values.iter_mut().find(|(k, _)| *k == day.date.as_str()) {
            slot.1 = day.steps;
        } else {
            values.push((day.date.as_str(), day.steps));
        }
    }

    let mut levels: Vec<f64> = Vec::new();
    for &(_, steps) in &values {
        if steps > 0.0 && !levels.contains(&steps) {
            levels.push(steps);
        }
    }
    levels.sort_by(|a, b| (a - b).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));

    let week_count = if count.is_nan() || count <= 0.0 {
        0
    } else {
        count.trunc() as usize
    };

    let mut weeks = Vec::with_capacity(week_count);
    for w in 0..week_count {
        let mut row = Vec::with_capacity(7);
        for d in 0..7usize {
            let date = start + (w * 7 + d) as f64;
            let key = iso_day(date)?;
            let steps = values
                .iter()
                .find(|(k, _)| *k == key.as_str())
                .map_or(0.0, |&(_, v)| v);
            let level = if date < from || date > to {
                -1
            } else if steps == 0.0 {
                0
            } else {
                let idx = levels
                    .iter()
                    .position(|&v| v == steps)
                    .map_or(-1.0, |i| i as f64);
                let raw = (((idx + 1.0) / (levels.len() as f64)) * 4.0).ceil();
                js_max(1.0, raw) as i32
            };
            row.push(ActivityCell {
                date: key,
                steps,
                level,
            });
        }
        weeks.push(row);
    }

    let mut raw_months: Vec<(usize, &'static str)> = Vec::new();
    for w in 0..week_count {
        let label = month_label(js_min(to, js_max(from, start + (w * 7 + 3) as f64)))?;
        if raw_months.last().is_none_or(|(_, prev)| *prev != label) {
            raw_months.push((w, label));
        }
    }

    let months = raw_months
        .iter()
        .enumerate()
        .map(|(i, &(week, label))| {
            let next = raw_months.get(i + 1).map_or(week_count, |&(w, _)| w);
            ActivityMonth {
                week,
                label: label.to_string(),
                span: next.saturating_sub(week),
            }
        })
        .collect();

    Ok(ActivityCalendar {
        weeks,
        months,
        clipped: count < total,
    })
}

/// Builds a contribution calendar using the host's local timezone for `[from, to)`
/// boundary date extraction (matching `new Date(time).getFullYear()/getMonth()/getDate()`).
pub fn activity_calendar(input: &ActivityCalendarInput) -> Result<ActivityCalendar, String> {
    let from = ordinal_local(input.from);
    let to = ordinal_local(input.to - 1.0);
    build_calendar_typed(input, from, to)
}

/// Builds a contribution calendar using UTC calendar dates for `[from, to)`.
pub fn activity_calendar_utc(input: &ActivityCalendarInput) -> Result<ActivityCalendar, String> {
    activity_calendar_with_offset(input, 0.0)
}

/// Builds a contribution calendar extracting boundary dates at a fixed UTC offset in minutes.
pub fn activity_calendar_with_offset(
    input: &ActivityCalendarInput,
    tz_offset_minutes: f64,
) -> Result<ActivityCalendar, String> {
    let offset_ms = if tz_offset_minutes.is_finite() {
        tz_offset_minutes * 60_000.0
    } else {
        0.0
    };
    let from = ordinal_offset(input.from, offset_ms);
    let to = ordinal_offset(input.to - 1.0, offset_ms);
    build_calendar_typed(input, from, to)
}

fn build_calendar_json(input: Value, tz_offset_minutes: f64) -> Result<Value, String> {
    if input.is_null() || js::is_undefined(&input) {
        return Err("TypeError: Cannot read properties of nullish (reading 'from')".into());
    }
    let obj = input.as_object();
    let offset_ms = if tz_offset_minutes.is_finite() {
        tz_offset_minutes * 60_000.0
    } else {
        0.0
    };
    let in_from = to_num(obj.and_then(|o| o.get("from")))?;
    let in_to = to_num(obj.and_then(|o| o.get("to")))?;
    let in_max = to_num(obj.and_then(|o| o.get("maxWeeks")))?;
    let from = ordinal_offset(in_from, offset_ms);
    let to = ordinal_offset(in_to - 1.0, offset_ms);
    let monday = clip(from * (MS_DAY as f64)).map_or(f64::NAN, |ms| {
        let dow = (ms.div_euclid(MS_DAY) + 4).rem_euclid(7);
        from - ((dow + 6) % 7) as f64
    });
    let total = if in_to <= in_from {
        0.0
    } else {
        ((to - monday) / 7.0).floor() + 1.0
    };
    let count = js_min(js_min(total, 53.0), js_max(1.0, in_max.floor()));
    let start = monday + js_max(0.0, total - count) * 7.0;

    let Some(Value::Array(arr)) = obj.and_then(|o| o.get("activity")) else {
        return Err("TypeError: Cannot read properties of undefined (reading 'map')".into());
    };
    let mut entries: Vec<(Value, Value)> = Vec::with_capacity(arr.len());
    for item in arr {
        if item.is_null() || js::is_undefined(item) {
            return Err("TypeError: Cannot read properties of nullish (reading 'date')".into());
        }
        let d = item
            .as_object()
            .and_then(|o| o.get("date"))
            .cloned()
            .unwrap_or_else(js::undefined);
        let s = item
            .as_object()
            .and_then(|o| o.get("steps"))
            .cloned()
            .unwrap_or_else(js::undefined);
        if let Some(slot) = entries.iter_mut().find(|(k, _)| same_vz(k, &d)) {
            slot.1 = s;
        } else {
            entries.push((d, s));
        }
    }
    let mut levels: Vec<(Value, f64)> = Vec::new();
    for (_, sv) in &entries {
        let n = to_num(Some(sv))?;
        if n > 0.0 && !levels.iter().any(|(v, _)| same_vz(v, sv)) {
            levels.push((sv.clone(), n));
        }
    }
    levels.sort_by(|(_, a), (_, b)| (a - b).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));

    let week_count = if count.is_nan() || count <= 0.0 {
        0
    } else {
        count.trunc() as usize
    };
    let mut weeks = Vec::with_capacity(week_count);
    for w in 0..week_count {
        let mut row = Vec::with_capacity(7);
        for d in 0..7usize {
            let date = start + (w * 7 + d) as f64;
            let key = iso_day(date)?;
            let kv = Value::String(key);
            let steps = match entries
                .iter()
                .find(|(k, _)| same_vz(k, &kv))
                .map(|(_, v)| v.clone())
            {
                Some(v) if !v.is_null() && !js::is_undefined(&v) => v,
                _ => Value::from(0),
            };
            let level = if date < from || date > to {
                Value::from(-1)
            } else if js::as_number(&steps).is_some_and(|n| n == 0.0) {
                Value::from(0)
            } else {
                let idx = levels
                    .iter()
                    .position(|(v, _)| strict_eq(v, &steps))
                    .map_or(-1.0, |i| i as f64);
                js::number(js_max(
                    1.0,
                    (((idx + 1.0) / (levels.len() as f64)) * 4.0).ceil(),
                ))
            };
            let mut cell = Map::new();
            cell.insert("date".into(), kv);
            cell.insert("steps".into(), steps);
            cell.insert("level".into(), level);
            row.push(Value::Object(cell));
        }
        weeks.push(Value::Array(row));
    }
    let mut raw_months: Vec<(usize, &'static str)> = Vec::new();
    for w in 0..week_count {
        let label = month_label(js_min(to, js_max(from, start + (w * 7 + 3) as f64)))?;
        if raw_months.last().is_none_or(|(_, prev)| *prev != label) {
            raw_months.push((w, label));
        }
    }
    let months: Vec<Value> = raw_months
        .iter()
        .enumerate()
        .map(|(i, &(week, label))| {
            let next = raw_months.get(i + 1).map_or(count, |&(w, _)| w as f64);
            json!({ "week": week, "label": label, "span": js::number(next - (week as f64)) })
        })
        .collect();
    Ok(json!({ "weeks": weeks, "months": months, "clipped": count < total }))
}

/// JS-parity JSON entrypoint for `activityCalendar` (UTC calendar boundaries).
pub fn activity_calendar_json(input: Value) -> Result<Value, String> {
    build_calendar_json(input, 0.0)
}

/// JS-parity JSON entrypoint for `activityCalendar` with an explicit UTC offset in minutes.
pub fn activity_calendar_with_offset_json(
    input: Value,
    tz_offset_minutes: f64,
) -> Result<Value, String> {
    build_calendar_json(input, tz_offset_minutes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn utc_ms(y: i64, m: u32, d: u32) -> f64 {
        (days_from_civil(y, m, d) * MS_DAY) as f64
    }

    fn base_input() -> ActivityCalendarInput {
        ActivityCalendarInput {
            from: utc_ms(2026, 1, 1),
            to: utc_ms(2026, 1, 8),
            max_weeks: 53.0,
            activity: vec![
                ActivityDay {
                    date: "2026-01-01".into(),
                    steps: 1.0,
                },
                ActivityDay {
                    date: "2026-01-02".into(),
                    steps: 50.0,
                },
            ],
        }
    }

    #[test]
    fn aligns_monday_first_weeks_and_excludes_out_of_range_cells() {
        let Ok(cal) = activity_calendar_utc(&base_input()) else {
            panic!("expected valid calendar");
        };
        assert!(!cal.clipped);
        assert_eq!(cal.weeks.len(), 2);
        assert_eq!(
            cal.weeks[0][0],
            ActivityCell {
                date: "2025-12-29".into(),
                steps: 0.0,
                level: -1,
            }
        );
        assert_eq!(
            cal.weeks[0][3],
            ActivityCell {
                date: "2026-01-01".into(),
                steps: 1.0,
                level: 2,
            }
        );
        assert_eq!(
            cal.weeks[0][4],
            ActivityCell {
                date: "2026-01-02".into(),
                steps: 50.0,
                level: 4,
            }
        );
        assert_eq!(
            cal.weeks[1][2],
            ActivityCell {
                date: "2026-01-07".into(),
                steps: 0.0,
                level: 0,
            }
        );
        assert_eq!(cal.weeks[1][3].level, -1);
        assert_eq!(
            cal.months,
            vec![ActivityMonth {
                week: 0,
                label: "Jan".into(),
                span: 2,
            }]
        );
    }

    #[test]
    fn clips_latest_weeks_and_caps_at_53() {
        let mut clipped_input = base_input();
        clipped_input.activity.clear();
        clipped_input.max_weeks = 1.0;
        let Ok(cal) = activity_calendar_utc(&clipped_input) else {
            panic!("expected clipped calendar");
        };
        assert!(cal.clipped);
        assert_eq!(cal.weeks.len(), 1);
        assert_eq!(
            cal.weeks[0][0],
            ActivityCell {
                date: "2026-01-05".into(),
                steps: 0.0,
                level: 0,
            }
        );
        assert_eq!(cal.weeks[0][3].level, -1);

        let mut long_input = base_input();
        long_input.from = utc_ms(2020, 1, 1);
        long_input.max_weeks = 200.0;
        let Ok(long_cal) = activity_calendar_utc(&long_input) else {
            panic!("expected capped calendar");
        };
        assert!(long_cal.clipped);
        assert_eq!(long_cal.weeks.len(), 53);
        let Some(last_week) = long_cal.weeks.last() else {
            panic!("expected 53 weeks");
        };
        assert_eq!(last_week[2].date, "2026-01-07");
        let span_sum: usize = long_cal.months.iter().map(|m| m.span).sum();
        assert_eq!(span_sum, 53);
    }

    #[test]
    fn computes_month_spans_across_partial_and_year_boundaries() {
        let mut partial = base_input();
        partial.from = utc_ms(2026, 4, 29);
        partial.to = utc_ms(2026, 5, 20);
        let Ok(cal) = activity_calendar_utc(&partial) else {
            panic!("expected Apr-May calendar");
        };
        assert_eq!(
            cal.months,
            vec![
                ActivityMonth {
                    week: 0,
                    label: "Apr".into(),
                    span: 1,
                },
                ActivityMonth {
                    week: 1,
                    label: "May".into(),
                    span: 3,
                },
            ]
        );

        let mut single_day = base_input();
        single_day.from = utc_ms(2026, 4, 1);
        single_day.to = utc_ms(2026, 4, 2);
        let Ok(single_cal) = activity_calendar_utc(&single_day) else {
            panic!("expected single day calendar");
        };
        assert_eq!(
            single_cal.months,
            vec![ActivityMonth {
                week: 0,
                label: "Apr".into(),
                span: 1,
            }]
        );

        let mut year_cross = base_input();
        year_cross.from = utc_ms(2025, 12, 22);
        year_cross.to = utc_ms(2026, 1, 12);
        let Ok(year_cal) = activity_calendar_utc(&year_cross) else {
            panic!("expected Dec-Jan calendar");
        };
        assert_eq!(
            year_cal.months,
            vec![
                ActivityMonth {
                    week: 0,
                    label: "Dec".into(),
                    span: 1,
                },
                ActivityMonth {
                    week: 1,
                    label: "Jan".into(),
                    span: 2,
                },
            ]
        );
    }

    #[test]
    fn preserves_leap_day_distinct_cells_and_intensity_quartiles() {
        let leap = ActivityCalendarInput {
            from: utc_ms(2024, 2, 26),
            to: utc_ms(2024, 3, 12),
            max_weeks: 53.0,
            activity: vec![
                ActivityDay {
                    date: "2024-02-29".into(),
                    steps: 1.0,
                },
                ActivityDay {
                    date: "2024-03-10".into(),
                    steps: 1.0,
                },
            ],
        };
        let Ok(cal) = activity_calendar_utc(&leap) else {
            panic!("expected leap calendar");
        };
        assert_eq!(cal.weeks.len(), 3);
        let active: Vec<&str> = cal
            .weeks
            .iter()
            .flatten()
            .filter(|c| c.steps > 0.0)
            .map(|c| c.date.as_str())
            .collect();
        assert_eq!(active, vec!["2024-02-29", "2024-03-10"]);
        let unique: BTreeSet<&str> = cal.weeks.iter().flatten().map(|c| c.date.as_str()).collect();
        assert_eq!(unique.len(), 21);

        let mut single_level = base_input();
        for d in &mut single_level.activity {
            d.steps = 10.0;
        }
        let Ok(single_cal) = activity_calendar_utc(&single_level) else {
            panic!("expected single level calendar");
        };
        let levels: Vec<i32> = single_cal
            .weeks
            .iter()
            .flatten()
            .filter(|c| c.steps > 0.0)
            .map(|c| c.level)
            .collect();
        assert_eq!(levels, vec![4, 4]);

        let ranked_input = ActivityCalendarInput {
            from: utc_ms(2026, 1, 1),
            to: utc_ms(2026, 1, 10),
            max_weeks: 53.0,
            activity: (1..=8)
                .map(|i| ActivityDay {
                    date: format!("2026-01-0{i}"),
                    steps: f64::from(i),
                })
                .collect(),
        };
        let Ok(ranked) = activity_calendar_utc(&ranked_input) else {
            panic!("expected ranked calendar");
        };
        let ranked_levels: Vec<i32> = ranked
            .weeks
            .iter()
            .flatten()
            .filter(|c| c.steps > 0.0)
            .map(|c| c.level)
            .collect();
        assert_eq!(ranked_levels, vec![1, 1, 2, 2, 3, 3, 4, 4]);
    }

    #[test]
    fn keeps_relative_intensity_on_clip_and_handles_empty_range() {
        let clipped_rel = ActivityCalendarInput {
            from: utc_ms(2026, 1, 1),
            to: utc_ms(2026, 1, 8),
            max_weeks: 1.0,
            activity: vec![
                ActivityDay {
                    date: "2026-01-01".into(),
                    steps: 50.0,
                },
                ActivityDay {
                    date: "2026-01-05".into(),
                    steps: 1.0,
                },
            ],
        };
        let Ok(cal) = activity_calendar_utc(&clipped_rel) else {
            panic!("expected clipped relative calendar");
        };
        assert_eq!(cal.weeks[0][0].level, 2);

        let empty = ActivityCalendarInput {
            from: utc_ms(2026, 1, 1),
            to: utc_ms(2026, 1, 1),
            max_weeks: 53.0,
            activity: Vec::new(),
        };
        let Ok(empty_cal) = activity_calendar_utc(&empty) else {
            panic!("expected empty calendar");
        };
        assert_eq!(
            empty_cal,
            ActivityCalendar {
                weeks: Vec::new(),
                months: Vec::new(),
                clipped: false,
            }
        );
    }

    #[test]
    fn supports_fixed_timezone_offsets_and_json_parity() {
        let Ok(shifted) = activity_calendar_with_offset(&base_input(), 420.0) else {
            panic!("expected offset calendar");
        };
        // 2026-01-07T23:59:59.999Z + 7h = 2026-01-08T06:59:59.999 local -> Thursday 2026-01-08 included.
        assert_eq!(shifted.weeks[1][3].date, "2026-01-08");
        assert_eq!(shifted.weeks[1][3].level, 0);

        let Ok(json_out) = activity_calendar_json(json!({
            "from": utc_ms(2026, 1, 1),
            "to": utc_ms(2026, 1, 8),
            "maxWeeks": 53,
            "activity": [{ "date": "2026-01-01", "steps": 1 }, { "date": "2026-01-02", "steps": 50 }]
        })) else {
            panic!("expected json output");
        };
        assert_eq!(json_out["clipped"], json!(false));
        assert_eq!(json_out["weeks"][0][3]["level"], json!(2));
        assert_eq!(json_out["weeks"][0][4]["level"], json!(4));
        assert!(activity_calendar_json(Value::Null).is_err());
    }
}
