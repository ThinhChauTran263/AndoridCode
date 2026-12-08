//! Pure-Rust port of Microsoft TokenEconomizer session ledger accounting
//! (`tokeneconomizer/plugin/accounting.py`).
//!
//! Covers:
//! - [`effective`]: computes `(Option<f64>, PricedBy)` delegating to
//!   [`crate::gated::core::effective_tokens`] with labelled fallback pricing for
//!   unpriced model IDs
//! - [`overhead_total`]: aggregates all mechanism overhead fields via
//!   [`crate::gated::core::overhead`]
//! - [`summarize`]: aggregates multi-session ledger records (excluding imported
//!   historical sessions from live totals and overhead ratios)
//! - [`fmt_tokens`]: compact human-readable token formatter (`"1.2M"`, `"340.0k"`,
//!   `"512"`, `"n/a"`) with unit-rollover guard (`999,950 -> "1.0M"`)

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::gated::core;

/// How a session's effective token total was priced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PricedBy {
    Model,
    Fallback,
    NoUsage,
}

impl PricedBy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Model => "model",
            Self::Fallback => "fallback",
            Self::NoUsage => "no_usage",
        }
    }
}

/// Aggregated multi-session ledger summary matching `accounting.summarize`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LedgerSummary {
    pub sessions: usize,
    pub imported_sessions: usize,
    pub priced_sessions: usize,
    pub fallback_sessions: usize,
    pub effective_tokens: f64,
    pub overhead_tokens: f64,
    pub overhead_frac: f64,
    pub requests: u64,
    pub nudges: u64,
    pub aborts: u64,
    pub turns: u64,
    pub injected_sessions: usize,
}

fn fallback_weights_json() -> Value {
    json!({
        "input": 1.0,
        "cache_read": 0.10,
        "cache_write": 1.25,
        "output": 6.0,
    })
}

fn value_as_f64(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_i64().map(|n| n as f64))
        .or_else(|| v.as_u64().map(|n| n as f64))
}

/// Computes `(Option<f64>, PricedBy)` for a usage JSON object, falling back to
/// `FALLBACK_WEIGHTS` when the model is not in the pricing table.
pub fn effective(usage: Option<&Value>) -> Result<(Option<f64>, PricedBy), String> {
    let Some(obj) = usage.and_then(Value::as_object) else {
        return Ok((None, PricedBy::NoUsage));
    };
    if obj.get("input_tokens").is_none_or(Value::is_null) {
        return Ok((None, PricedBy::NoUsage));
    }

    let mut rec = Map::new();
    for key in [
        "input_tokens",
        "cache_read_input_tokens",
        "cache_creation_input_tokens",
        "output_tokens",
        "model",
    ] {
        if let Some(v) = obj.get(key) {
            rec.insert(key.to_string(), v.clone());
        } else {
            rec.insert(key.to_string(), Value::Null);
        }
    }
    let cw1h = core::cache_write_1h_tokens(Value::Object(obj.clone()))?;
    rec.insert("cache_creation_1h_input_tokens".to_string(), cw1h);

    let rec_val = Value::Object(rec);
    match core::effective_tokens(rec_val.clone(), None) {
        Ok(val) => Ok((value_as_f64(&val), PricedBy::Model)),
        Err(err) if err.starts_with("ValueError:") => {
            let val = core::effective_tokens(rec_val, Some(fallback_weights_json()))?;
            Ok((value_as_f64(&val), PricedBy::Fallback))
        }
        Err(err) => Err(err),
    }
}

/// Sums all mechanism overhead token fields for one overhead record.
pub fn overhead_total(overhead: Option<&Value>) -> Result<f64, String> {
    let input = match overhead {
        Some(v) if v.is_object() => v.clone(),
        _ => json!({}),
    };
    let val = core::overhead(input)?;
    Ok(value_as_f64(&val).unwrap_or(0.0))
}

fn is_truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

fn opt_u64(v: Option<&Value>) -> u64 {
    match v {
        Some(Value::Number(n)) => n
            .as_u64()
            .or_else(|| n.as_i64().map(|x| x.max(0) as u64))
            .or_else(|| n.as_f64().map(|x| x.max(0.0) as u64))
            .unwrap_or(0),
        _ => 0,
    }
}

/// Aggregates ledger records into a [`LedgerSummary`], counting imported
/// historical sessions separately from live sessions.
pub fn summarize(records: &[Value]) -> Result<LedgerSummary, String> {
    let dicts: Vec<&Map<String, Value>> = records.iter().filter_map(Value::as_object).collect();
    let imported_sessions = dicts
        .iter()
        .filter(|r| {
            r.get("kind").and_then(Value::as_str) == Some("session")
                && is_truthy(r.get("imported"))
        })
        .count();

    let live: Vec<&Map<String, Value>> = dicts
        .into_iter()
        .filter(|r| !is_truthy(r.get("imported")))
        .collect();

    let sessions: Vec<&Map<String, Value>> = live
        .iter()
        .copied()
        .filter(|r| r.get("kind").and_then(Value::as_str) == Some("session"))
        .collect();

    let mut priced_sessions = 0usize;
    let mut fallback_sessions = 0usize;
    let mut effective_tokens = 0.0f64;
    let mut requests = 0u64;
    let mut nudges = 0u64;
    let mut aborts = 0u64;
    let mut turns = 0u64;
    let mut injected_sessions = 0usize;

    for s in &sessions {
        if let Some(eff) = s.get("effective_tokens").and_then(value_as_f64) {
            priced_sessions += 1;
            effective_tokens += eff;
        }
        if s.get("priced_by").and_then(Value::as_str) == Some("fallback") {
            fallback_sessions += 1;
        }
        requests = requests.saturating_add(opt_u64(s.get("requests")));
        nudges = nudges.saturating_add(opt_u64(s.get("nudges")));
        aborts = aborts.saturating_add(opt_u64(s.get("aborts")));
        turns = turns.saturating_add(opt_u64(s.get("turns")));
        if is_truthy(s.get("injected_chars")) {
            injected_sessions += 1;
        }
    }

    let mut overhead_tokens = 0.0f64;
    for r in &live {
        if matches!(
            r.get("kind").and_then(Value::as_str),
            Some("session" | "overhead")
        ) {
            overhead_tokens += overhead_total(r.get("overhead"))?;
        }
    }

    let denom = effective_tokens + overhead_tokens;
    let overhead_frac = if denom != 0.0 {
        overhead_tokens / denom
    } else {
        0.0
    };

    Ok(LedgerSummary {
        sessions: sessions.len(),
        imported_sessions,
        priced_sessions,
        fallback_sessions,
        effective_tokens,
        overhead_tokens,
        overhead_frac,
        requests,
        nudges,
        aborts,
        turns,
        injected_sessions,
    })
}

/// Formats a token count identically to Python `accounting.fmt_tokens`:
/// `"1.2M"`, `"340.0k"`, `"512"`, `"n/a"`, rolling `999,950` up to `"1.0M"`.
pub fn fmt_tokens(n: Option<f64>) -> String {
    let Some(n) = n else {
        return "n/a".to_string();
    };
    if !n.is_finite() {
        return "n/a".to_string();
    }
    const UNITS: [(&str, f64, usize); 4] = [
        ("", 1.0, 0),
        ("k", 1e3, 1),
        ("M", 1e6, 1),
        ("B", 1e9, 1),
    ];
    let mut i = 0usize;
    for (j, &(_, div, _)) in UNITS.iter().enumerate() {
        if n.abs() >= div {
            i = j;
        }
    }
    while i + 1 < UNITS.len() {
        let (_, div, places) = UNITS[i];
        let scale = 10_f64.powi(places as i32);
        let rounded = ((n / div) * scale).round_ties_even() / scale;
        if rounded.abs() >= 1000.0 {
            i += 1;
        } else {
            break;
        }
    }
    let (unit, div, places) = UNITS[i];
    format!("{:.*}{unit}", places, n / div)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effective_prices_known_and_fallback_models_and_handles_missing_usage() {
        assert_eq!(effective(None).expect("ok"), (None, PricedBy::NoUsage));
        assert_eq!(
            effective(Some(&json!({"output_tokens": 10}))).expect("ok"),
            (None, PricedBy::NoUsage)
        );

        let claude = json!({
            "model": "claude-sonnet-4-6",
            "input_tokens": 1000,
            "cache_read_input_tokens": 5000,
            "cache_creation_input_tokens": 200,
            "output_tokens": 300
        });
        let (eff, by) = effective(Some(&claude)).expect("claude");
        assert_eq!(by, PricedBy::Model);
        assert!((eff.unwrap_or(0.0) - 3250.0).abs() < 1e-6);

        let unknown = json!({
            "model": "acme-local-v1",
            "input_tokens": 100,
            "cache_read_input_tokens": 0,
            "cache_creation_input_tokens": 0,
            "output_tokens": 50
        });
        let (eff_fb, by_fb) = effective(Some(&unknown)).expect("fallback");
        assert_eq!(by_fb, PricedBy::Fallback);
        // 100 * 1.0 + 50 * 6.0 = 400.0
        assert!((eff_fb.unwrap_or(0.0) - 400.0).abs() < 1e-6);
    }

    #[test]
    fn summarize_and_fmt_tokens_match_tokeneconomizer() {
        let records = vec![
            json!({
                "kind": "session",
                "imported": true,
                "effective_tokens": 9999.0,
                "requests": 50
            }),
            json!({
                "kind": "session",
                "effective_tokens": 1000.0,
                "priced_by": "model",
                "requests": 4,
                "nudges": 1,
                "aborts": 0,
                "turns": 6,
                "injected_chars": 120,
                "overhead": { "optimizer_tokens": 100.0 }
            }),
            json!({
                "kind": "overhead",
                "overhead": { "spiral_judge_tokens": 150.0 }
            }),
        ];
        let s = summarize(&records).expect("summarize");
        assert_eq!(s.sessions, 1);
        assert_eq!(s.imported_sessions, 1);
        assert_eq!(s.priced_sessions, 1);
        assert_eq!(s.requests, 4);
        assert_eq!(s.nudges, 1);
        assert_eq!(s.turns, 6);
        assert_eq!(s.injected_sessions, 1);
        assert!((s.effective_tokens - 1000.0).abs() < 1e-6);
        assert!((s.overhead_tokens - 250.0).abs() < 1e-6);
        assert!((s.overhead_frac - 0.2).abs() < 1e-6);

        assert_eq!(fmt_tokens(None), "n/a");
        assert_eq!(fmt_tokens(Some(512.0)), "512");
        assert_eq!(fmt_tokens(Some(340_000.0)), "340.0k");
        assert_eq!(fmt_tokens(Some(999_950.0)), "1.0M");
        assert_eq!(fmt_tokens(Some(1_200_000.0)), "1.2M");
    }
}
