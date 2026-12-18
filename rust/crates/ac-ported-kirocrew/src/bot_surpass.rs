//! Wave C-3 Surpass-GrokBot Primitives for AndroidCode Bots.
//!
//! Combines KiroCrew `release/0.16.0` reference algorithms (`cron_service/schedule.py`,
//! `memory_import_text.py`, `decisions/points/tool_risk.py`, `approval_mode_policy.py`,
//! `secrets_mediation/policy.py`, `mcp_mate_tool_list.py`) with AndroidCode-original
//! capabilities designed to surpass Grok Bot and OpenAI Dots on Android:
//!
//! - Exact 5-field Cron parser, next-fire calculator, `never_fires` detector & Vietnamese descriptions
//! - External Memory Importer (ChatGPT, Claude, Grok, Markdown/Text) with SHA-256 dedup & secret screen
//! - Deterministic Policy Engine: Money/Biometric > OTP Deny > Draft-Before-Send > Custom Rules
//!   (`ask_first` always beats `allow_auto`) > Taint Guard > Auto-Review Classifier > Approval Modes
//! - Say-"yes"/"duyệt" natural confirmation matcher (strict negative-guard)
//! - Mediated Secret Vault HTTPS origin + placement validator & response secret scrubber
//! - Multi-Bot `@mention` & `@everyone` router (with `trusted=0` neutralization & 20-hop cap)
//! - Smart Entity extractor (phones, emails, URLs, VN tracking codes)
//! - Teach-a-Task `SKILL.md` synthesizer from recorded Accessibility/UI steps
//! - VND/USD cost formatter, VN Team Wizard Packs ("dr eggbot"++), & "What's new?" changelog

use std::collections::HashSet;

use chrono::{Datelike, Duration, TimeZone, Timelike, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::pem_scan::{last_end_start_byte, HEADER_PREFIX};
use crate::secret_entropy::shannon_entropy;

// ── 1. Real 5-Field Cron Engine (KiroCrew `cron_service/schedule.py` parity) ─

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCron {
    pub minutes: Vec<u32>,  // 0..=59
    pub hours: Vec<u32>,    // 0..=23
    pub doms: Vec<u32>,     // 1..=31
    pub months: Vec<u32>,   // 1..=12
    pub dows: Vec<u32>,     // 0..=6 (0 = Sunday)
    pub dom_wildcard: bool,
    pub dow_wildcard: bool,
}

fn expand_cron_alias(raw: &str) -> &str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "@hourly" => "0 * * * *",
        "@daily" | "@midnight" => "0 0 * * *",
        "@weekly" => "0 0 * * 0",
        "@monthly" => "0 0 1 * *",
        "@yearly" | "@annually" => "0 0 1 1 *",
        _ => raw.trim(),
    }
}

fn parse_named_token(token: &str, is_month: bool, is_dow: bool) -> Option<u32> {
    if let Ok(n) = token.parse::<u32>() {
        return Some(n);
    }
    let lower = token.to_ascii_lowercase();
    if is_month {
        return match lower.as_str() {
            "jan" => Some(1),
            "feb" => Some(2),
            "mar" => Some(3),
            "apr" => Some(4),
            "may" => Some(5),
            "jun" => Some(6),
            "jul" => Some(7),
            "aug" => Some(8),
            "sep" => Some(9),
            "oct" => Some(10),
            "nov" => Some(11),
            "dec" => Some(12),
            _ => None,
        };
    }
    if is_dow {
        return match lower.as_str() {
            "sun" => Some(0),
            "mon" => Some(1),
            "tue" => Some(2),
            "wed" => Some(3),
            "thu" => Some(4),
            "fri" => Some(5),
            "sat" => Some(6),
            _ => None,
        };
    }
    None
}

fn parse_cron_field(
    field: &str,
    min: u32,
    max: u32,
    is_month: bool,
    is_dow: bool,
) -> Result<(Vec<u32>, bool), String> {
    let f = field.trim();
    if f.is_empty() {
        return Err("empty cron field".into());
    }
    let is_wild = f == "*";
    let mut values = Vec::new();
    for part in f.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return Err(format!("empty list item in '{field}'"));
        }
        let (range_part, step) = if let Some((l, r)) = part.split_once('/') {
            let s: u32 = r
                .trim()
                .parse()
                .map_err(|_| format!("invalid step '{r}'"))?;
            if s == 0 {
                return Err("cron step must be >= 1".into());
            }
            (l.trim(), s)
        } else {
            (part, 1u32)
        };

        let (start, end) = if range_part == "*" {
            (min, max)
        } else if let Some((a, b)) = range_part.split_once('-') {
            let sa = parse_named_token(a.trim(), is_month, is_dow)
                .ok_or_else(|| format!("invalid range start '{a}'"))?;
            let sb = parse_named_token(b.trim(), is_month, is_dow)
                .ok_or_else(|| format!("invalid range end '{b}'"))?;
            let sa_norm = if is_dow && sa == 7 { 0 } else { sa };
            let sb_norm = if is_dow && sb == 7 { 6 } else { sb };
            if sa_norm < min || sb_norm > max || sa_norm > sb_norm {
                return Err(format!("range out of bounds '{range_part}'"));
            }
            (sa_norm, sb_norm)
        } else {
            let v = parse_named_token(range_part, is_month, is_dow)
                .ok_or_else(|| format!("invalid value '{range_part}'"))?;
            let v_norm = if is_dow && v == 7 { 0 } else { v };
            if v_norm < min || v_norm > max {
                return Err(format!("value out of bounds '{range_part}'"));
            }
            if step > 1 {
                (v_norm, max)
            } else {
                (v_norm, v_norm)
            }
        };

        let mut cur = start;
        while cur <= end {
            values.push(cur);
            match cur.checked_add(step) {
                Some(next) => cur = next,
                None => break,
            }
        }
    }
    values.sort_unstable();
    values.dedup();
    if values.is_empty() {
        return Err(format!("cron field '{field}' matched no values"));
    }
    Ok((values, is_wild))
}

/// Validates and parses a 5-field cron expression (rejecting 6-field seconds expressions,
/// matching KiroCrew `cron_service/schedule.py::validate_cron_expr`).
pub fn parse_cron_expr(expr: &str) -> Result<ParsedCron, String> {
    let expanded = expand_cron_alias(expr);
    let parts: Vec<&str> = expanded.split_whitespace().collect();
    if parts.len() != 5 {
        return Err(format!(
            "cron expression must have 5 fields (min hour dom month dow), got {}",
            parts.len()
        ));
    }
    let (minutes, _) = parse_cron_field(parts[0], 0, 59, false, false)?;
    let (hours, _) = parse_cron_field(parts[1], 0, 23, false, false)?;
    let (doms, dom_wildcard) = parse_cron_field(parts[2], 1, 31, false, false)?;
    let (months, _) = parse_cron_field(parts[3], 1, 12, true, false)?;
    let (dows, dow_wildcard) = parse_cron_field(parts[4], 0, 6, false, true)?;
    Ok(ParsedCron {
        minutes,
        hours,
        doms,
        months,
        dows,
        dom_wildcard,
        dow_wildcard,
    })
}

pub fn validate_cron_expr(expr: &str) -> bool {
    parse_cron_expr(expr).is_ok()
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

/// Computes the next UTC millisecond timestamp strictly AFTER `after_utc_ms` matching `expr`
/// in the given local timezone offset (`tz_offset_secs`, e.g. `+25200` for UTC+7).
/// Returns `None` if the expression is invalid or matches no calendar date within 4 years
/// (e.g. `0 0 31 2 *`).
pub fn next_cron_fire_ms(expr: &str, after_utc_ms: i64, tz_offset_secs: i32) -> Option<i64> {
    let parsed = parse_cron_expr(expr).ok()?;
    let offset_ms = i64::from(tz_offset_secs) * 1000;
    // Start from the next whole minute in local time
    let local_ms = after_utc_ms.saturating_add(offset_ms);
    let next_min_secs = (local_ms.div_euclid(60_000) + 1) * 60;
    let mut dt = Utc.timestamp_opt(next_min_secs, 0).single()?;
    let max_year = dt.year() + 4;

    while dt.year() <= max_year {
        // 1. Month match
        if !parsed.months.contains(&dt.month()) {
            let next_m = parsed.months.iter().copied().find(|&m| m > dt.month());
            let (ny, nm) = match next_m {
                Some(m) => (dt.year(), m),
                None => (dt.year() + 1, parsed.months[0]),
            };
            dt = Utc.with_ymd_and_hms(ny, nm, 1, 0, 0, 0).single()?;
            continue;
        }

        // 2. Day match (standard Vixie cron: if both dom and dow are restricted, either matches)
        let dom = dt.day();
        let dow = dt.weekday().num_days_from_sunday();
        let day_ok = match (parsed.dom_wildcard, parsed.dow_wildcard) {
            (true, true) => true,
            (false, true) => parsed.doms.contains(&dom),
            (true, false) => parsed.dows.contains(&dow),
            (false, false) => parsed.doms.contains(&dom) || parsed.dows.contains(&dow),
        };
        if !day_ok {
            let dim = days_in_month(dt.year(), dt.month());
            if dom < dim {
                dt = Utc
                    .with_ymd_and_hms(dt.year(), dt.month(), dom + 1, 0, 0, 0)
                    .single()?;
            } else {
                let (ny, nm) = if dt.month() == 12 {
                    (dt.year() + 1, 1)
                } else {
                    (dt.year(), dt.month() + 1)
                };
                dt = Utc.with_ymd_and_hms(ny, nm, 1, 0, 0, 0).single()?;
            }
            continue;
        }

        // 3. Hour match
        if !parsed.hours.contains(&dt.hour()) {
            if let Some(nh) = parsed.hours.iter().copied().find(|&h| h > dt.hour()) {
                dt = Utc
                    .with_ymd_and_hms(dt.year(), dt.month(), dt.day(), nh, 0, 0)
                    .single()?;
            } else {
                dt = (dt + Duration::days(1))
                    .date_naive()
                    .and_hms_opt(0, 0, 0)?
                    .and_utc();
            }
            continue;
        }

        // 4. Minute match
        if !parsed.minutes.contains(&dt.minute()) {
            if let Some(nmin) = parsed.minutes.iter().copied().find(|&m| m > dt.minute()) {
                dt = Utc
                    .with_ymd_and_hms(dt.year(), dt.month(), dt.day(), dt.hour(), nmin, 0)
                    .single()?;
            } else {
                dt = dt + Duration::hours(1);
                dt = Utc
                    .with_ymd_and_hms(dt.year(), dt.month(), dt.day(), dt.hour(), 0, 0)
                    .single()?;
            }
            continue;
        }

        return Some(dt.timestamp_millis().saturating_sub(offset_ms));
    }
    None
}

/// Returns a warning if a syntactically valid cron expression matches no calendar date
/// (e.g., `0 0 31 2 *`), matching KiroCrew `cron_service/schedule.py::never_fires_warning`.
pub fn never_fires_warning(expr: &str, now_utc_ms: i64, tz_offset_secs: i32) -> Option<String> {
    if parse_cron_expr(expr).is_err() {
        return None;
    }
    if next_cron_fire_ms(expr, now_utc_ms, tz_offset_secs).is_none() {
        Some(format!(
            "Cron expression '{expr}' never matches a calendar date, so this schedule will not run."
        ))
    } else {
        None
    }
}

pub fn describe_cron_vi(expr: &str) -> String {
    let exp = expand_cron_alias(expr);
    let parts: Vec<&str> = exp.split_whitespace().collect();
    if parts.len() != 5 {
        return expr.to_string();
    }
    let (min, hour, dom, month, dow) = (parts[0], parts[1], parts[2], parts[3], parts[4]);
    if let Some(step) = min.strip_prefix("*/") {
        if hour == "*" && dom == "*" && month == "*" && dow == "*" {
            return format!("Every {step} min");
        }
    }
    if min == "0" && hour == "*" && dom == "*" && month == "*" && dow == "*" {
        return "Hourly".into();
    }
    if let (Ok(m), Ok(h)) = (min.parse::<u32>(), hour.parse::<u32>()) {
        let hhmm = format!("{h:02}:{m:02}");
        if dom == "*" && month == "*" {
            return match dow {
                "*" => format!("Daily at {hhmm}"),
                "1-5" => format!("Mon–Fri at {hhmm}"),
                "0,6" | "6,0" => format!("Weekends at {hhmm}"),
                "1" => format!("Mondays at {hhmm}"),
                "0" | "7" => format!("Sundays at {hhmm}"),
                _ => format!("At {hhmm} (days {dow})"),
            };
        }
    }
    exp.to_string()
}

// ── 2. External Memory Importer (KiroCrew `memory_import_text.py` + ChatGPT/Claude/Grok) ─

pub const MAX_IMPORT_FACTS: usize = 200;
pub const MAX_IMPORT_FACT_CHARS: usize = 500;
pub const IMPORT_KEY_PREFIX: &str = "user.imported_";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedMemoryCandidate {
    pub mem_key: String,
    pub category: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryImportParseResult {
    pub detected_source: String,
    pub candidates: Vec<ImportedMemoryCandidate>,
    pub skipped_long: usize,
    pub skipped_secrets: usize,
}

pub fn normalize_memory_fact(fact: &str) -> String {
    fact.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub fn imported_fact_key(fact: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(normalize_memory_fact(fact).as_bytes());
    let hex_str = hex::encode(hasher.finalize());
    format!("{IMPORT_KEY_PREFIX}{}", &hex_str[..16])
}

fn looks_like_secret_value(text: &str) -> bool {
    if text.contains(HEADER_PREFIX) || last_end_start_byte(text).is_some() {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    for prefix in [
        "sk-",
        "sk-ant-",
        "sk-proj-",
        "ghp_",
        "gho_",
        "github_pat_",
        "xoxb-",
        "xoxp-",
        "akia",
        "aiza",
        "bearer ",
        "password=",
        "api_key=",
        "secret_key=",
    ] {
        if lower.contains(prefix) {
            return true;
        }
    }
    for tok in text.split_whitespace() {
        let clean = tok.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-');
        if clean.len() >= 28 && shannon_entropy(clean) >= 4.2 {
            return true;
        }
    }
    false
}

fn strip_bullet_prefix(raw: &str) -> String {
    let line = raw
        .chars()
        .filter(|c| !c.is_control() || *c == '\t')
        .collect::<String>();
    let mut s = line.trim();
    if s.starts_with('#') || s.starts_with("```") || s.starts_with("---") || s.ends_with(':') {
        return String::new();
    }
    for mark in ["- ", "* ", "+ ", "• ", "– ", "— "] {
        if let Some(rest) = s.strip_prefix(mark) {
            s = rest.trim();
            break;
        }
    }
    // Numbered list "1. fact" or "2) fact"
    if let Some((head, rest)) = s.split_once(' ') {
        if head.len() >= 2
            && head.ends_with(['.', ')'])
            && head[..head.len() - 1].chars().all(|c| c.is_ascii_digit())
        {
            s = rest.trim();
        }
    }
    if s.chars().any(|c| c.is_alphanumeric()) {
        s.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        String::new()
    }
}

fn collect_json_memory_strings(val: &serde_json::Value, out: &mut Vec<(String, String)>) {
    match val {
        serde_json::Value::String(s) => {
            if s.trim().len() >= 3 {
                out.push(("Profile".into(), s.trim().to_string()));
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                collect_json_memory_strings(item, out);
                if out.len() >= MAX_IMPORT_FACTS * 2 {
                    break;
                }
            }
        }
        serde_json::Value::Object(map) => {
            // Known shapes from ChatGPT / Claude / Grok memory exports
            let category = map
                .get("category")
                .or_else(|| map.get("topic"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("Imported")
                .trim()
                .to_string();
            for key in [
                "memory",
                "fact",
                "content",
                "text",
                "about_user_message",
                "about_model_message",
                "custom_instructions",
            ] {
                if let Some(s) = map.get(key).and_then(serde_json::Value::as_str) {
                    if s.trim().len() >= 3 {
                        out.push((
                            if category.is_empty() {
                                "Imported".into()
                            } else {
                                category.clone()
                            },
                            s.trim().to_string(),
                        ));
                    }
                }
            }
            for nested_key in ["memories", "facts", "items", "entries", "user_profile", "data"] {
                if let Some(sub) = map.get(nested_key) {
                    collect_json_memory_strings(sub, out);
                }
            }
        }
        _ => {}
    }
}

/// Strips full PEM blocks (`-----BEGIN ...-----` through `-----END ...-----`, failing
/// closed to EOF if unclosed) BEFORE line splitting in Markdown/plain-text imports so
/// short base64 body/padding lines (e.g. `MIIEpAIBAAKCAQEAtest` or `==`) NEVER leak into
/// stored memories.
fn strip_pem_blocks_before_line_split(raw: &str) -> (String, usize) {
    let mut kept_lines = Vec::new();
    let mut in_pem = false;
    let mut skipped_blocks = 0usize;

    for line in raw.lines() {
        let trimmed = line.trim();
        let upper = trimmed.to_ascii_uppercase();
        if in_pem {
            if upper.contains("-----END ") {
                in_pem = false;
            }
            continue;
        }
        if trimmed.contains(HEADER_PREFIX) || upper.contains("-----BEGIN ") {
            skipped_blocks += 1;
            if !upper.contains("-----END ") {
                in_pem = true;
            }
            continue;
        }
        if upper.contains("-----END ") {
            skipped_blocks += 1;
            continue;
        }
        kept_lines.push(line);
    }

    (kept_lines.join("\n"), skipped_blocks)
}

/// Parses memory exports from ChatGPT JSON, Claude JSON, Grok JSON, or Markdown/plain text.
/// Enforces KiroCrew `memory_import_text.py` dedup, length cap (500 chars), max batch (200),
/// and fails closed on secret-like lines and multi-line PEM private keys.
pub fn parse_external_memory_export(source_hint: &str, raw: &str) -> MemoryImportParseResult {
    let trimmed = raw.trim();
    let mut raw_pairs: Vec<(String, String)> = Vec::new();
    let mut skipped_secrets = 0usize;
    let mut detected = match source_hint.trim().to_ascii_lowercase().as_str() {
        "chatgpt" | "openai" => "chatgpt".to_string(),
        "claude" | "anthropic" => "claude".to_string(),
        "grok" | "xai" => "grok".to_string(),
        "markdown" | "md" => "markdown".to_string(),
        _ => "text".to_string(),
    };

    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
            if detected == "text" {
                let s = trimmed.to_ascii_lowercase();
                if s.contains("chatgpt") || s.contains("about_user_message") {
                    detected = "chatgpt".into();
                } else if s.contains("claude") || s.contains("anthropic") {
                    detected = "claude".into();
                } else if s.contains("grok") {
                    detected = "grok".into();
                } else {
                    detected = "json".into();
                }
            }
            collect_json_memory_strings(&val, &mut raw_pairs);
        }
    }

    if raw_pairs.is_empty() {
        let (cleaned_raw, pem_blocks) = strip_pem_blocks_before_line_split(raw);
        skipped_secrets += pem_blocks;
        let mut current_heading = "Imported".to_string();
        for line in cleaned_raw.lines() {
            let ltrim = line.trim();
            if let Some(h) = ltrim.strip_prefix('#') {
                let h_clean = h.trim_start_matches('#').trim();
                if !h_clean.is_empty() && h_clean.len() <= 40 {
                    current_heading = h_clean.to_string();
                }
                continue;
            }
            let fact = strip_bullet_prefix(line);
            if fact.len() >= 3 {
                raw_pairs.push((current_heading.clone(), fact));
            }
        }
    }

    let mut seen = HashSet::new();
    let mut candidates = Vec::new();
    let mut skipped_long = 0usize;

    for (cat, raw_fact) in raw_pairs {
        let fact = raw_fact.split_whitespace().collect::<Vec<_>>().join(" ");
        if fact.chars().count() < 3 {
            continue;
        }
        if fact.chars().count() > MAX_IMPORT_FACT_CHARS {
            skipped_long += 1;
            continue;
        }
        if looks_like_secret_value(&fact) {
            skipped_secrets += 1;
            continue;
        }
        let norm = normalize_memory_fact(&fact);
        if !seen.insert(norm) {
            continue;
        }
        candidates.push(ImportedMemoryCandidate {
            mem_key: imported_fact_key(&fact),
            category: if cat.trim().is_empty() {
                "Imported".into()
            } else {
                cat.trim().chars().take(40).collect()
            },
            content: fact,
        });
        if candidates.len() >= MAX_IMPORT_FACTS {
            break;
        }
    }

    MemoryImportParseResult {
        detected_source: detected,
        candidates,
        skipped_long,
        skipped_secrets,
    }
}

// ── 3. Deterministic Policy Engine, Auto-Review, Custom Rules & Drafts ───────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BotApprovalMode {
    AutoReview,
    Normal,
    TrustReads,
    RunEverything,
}

impl BotApprovalMode {
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "normal" | "ask_before_changes" | "ask" => Self::Normal,
            "trust_reads" => Self::TrustReads,
            "run_everything" | "full_access" | "trust" | "yolo" => Self::RunEverything,
            "autonomous" | "autonomous_mode" | "auto_review" => Self::AutoReview,
            _ => Self::AutoReview,
        }
    }
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::AutoReview => "auto_review",
            Self::Normal => "normal",
            Self::TrustReads => "trust_reads",
            Self::RunEverything => "run_everything",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomRuleEffect {
    AskFirst,
    AllowAuto,
    Deny,
}

impl CustomRuleEffect {
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "allow_auto" | "allow" | "allow_automatically" => Self::AllowAuto,
            "deny" | "block" => Self::Deny,
            _ => Self::AskFirst,
        }
    }
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::AskFirst => "ask_first",
            Self::AllowAuto => "allow_auto",
            Self::Deny => "deny",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomPolicyRuleInput {
    pub id: String,
    pub effect: CustomRuleEffect,
    pub natural_rule: String,
    pub tool_pattern: String,
    pub domain_pattern: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoReviewTier {
    Safe,
    Caution,
    Risky,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoReviewVerdict {
    pub tier: AutoReviewTier,
    pub confidence: f32,
    pub reason: String,
    pub target_domain: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BotPolicyDecision {
    Allow,
    CreateDraft,
    HoldForApproval,
    RequireBiometric,
    Deny,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotPolicyEvaluation {
    pub decision: BotPolicyDecision,
    pub matched_rule_id: Option<String>,
    pub review: AutoReviewVerdict,
    pub summary: String,
}

/// KiroCrew `decisions/points/tool_risk.py` measured confidence floor.
pub const AUTO_REVIEW_CONFIDENCE_FLOOR: f32 = 0.80;

pub fn is_outbound_draft_tool(tool_name: &str) -> bool {
    let t = tool_name.trim().to_ascii_lowercase();
    t.contains("send_mail")
        || t.contains("send_email")
        || t.contains("gmail.send")
        || t.contains("send_message")
        || t.contains("post_tweet")
        || t.contains("publish_post")
        || t.contains("phone.sms")
        || t.contains("compose_sms")
        || t.ends_with(".reply")
        || t.contains("slack") && (t.contains("post") || t.contains("send"))
}

fn extract_first_domain(raw: &str) -> Option<String> {
    let re = Regex::new(r"https?://([A-Za-z0-9._-]+)").ok()?;
    re.captures(raw)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_ascii_lowercase())
}

/// Deterministic on-device Auto-Review risk classifier (modeled on KiroCrew `tool_risk.py`
/// + Grok Bot Auto-review naming the target website/domain).
pub fn classify_tool_auto_review(
    tool_name: &str,
    connector_id: &str,
    args_json: &str,
    risk_level: &str,
    is_tainted: bool,
) -> AutoReviewVerdict {
    let t = tool_name.to_ascii_lowercase();
    let domain = extract_first_domain(args_json);
    let domain_suffix = domain
        .as_deref()
        .map(|d| format!(" (site: {d})"))
        .unwrap_or_default();

    if risk_level == "money"
        || t.contains("pay")
        || t.contains("refund")
        || t.contains("charge")
        || t.contains("transfer")
        || t.contains("checkout")
        || t.contains("purchase")
    {
        return AutoReviewVerdict {
            tier: AutoReviewTier::Risky,
            confidence: 0.98,
            reason: format!("Financial or payment action{domain_suffix}"),
            target_domain: domain,
        };
    }
    if risk_level == "risky"
        || t.contains("delete")
        || t.contains("remove")
        || t.contains("force_push")
        || t.contains("drop")
        || t.contains("revoke")
        || t.contains("ui.click")
        || t.contains("ui.type")
    {
        return AutoReviewVerdict {
            tier: AutoReviewTier::Risky,
            confidence: 0.91,
            reason: format!(
                "Irreversible or direct UI interaction ({tool_name}){domain_suffix}"
            ),
            target_domain: domain,
        };
    }
    if is_tainted && risk_level != "read" {
        return AutoReviewVerdict {
            tier: AutoReviewTier::Risky,
            confidence: 0.95,
            reason: format!(
                "Taint Guard: turn read untrusted external data before calling {tool_name}{domain_suffix}"
            ),
            target_domain: domain,
        };
    }
    if risk_level == "external" || is_outbound_draft_tool(tool_name) {
        return AutoReviewVerdict {
            tier: AutoReviewTier::Caution,
            confidence: 0.88,
            reason: format!("Outbound data sent via {connector_id}{domain_suffix}"),
            target_domain: domain,
        };
    }
    if risk_level == "write" {
        return AutoReviewVerdict {
            tier: AutoReviewTier::Caution,
            confidence: 0.82,
            reason: format!("Modifies data via {tool_name}{domain_suffix}"),
            target_domain: domain,
        };
    }
    AutoReviewVerdict {
        tier: AutoReviewTier::Safe,
        confidence: 0.95,
        reason: format!("Read-only action ({tool_name}){domain_suffix}"),
        target_domain: domain,
    }
}

fn rule_matches(
    rule: &CustomPolicyRuleInput,
    tool_name: &str,
    connector_id: &str,
    args_json: &str,
    target_domain: Option<&str>,
) -> bool {
    if !rule.enabled {
        return false;
    }
    let tp = rule.tool_pattern.trim().to_ascii_lowercase();
    let dp = rule.domain_pattern.trim().to_ascii_lowercase();
    let nr = rule.natural_rule.trim().to_ascii_lowercase();
    let t_low = tool_name.to_ascii_lowercase();
    let c_low = connector_id.to_ascii_lowercase();
    let a_low = args_json.to_ascii_lowercase();

    let tool_ok = if tp.is_empty() || tp == "*" {
        true
    } else {
        tp.split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .any(|p| t_low.contains(p) || c_low.contains(p))
    };
    if !tool_ok {
        return false;
    }
    let domain_ok = if dp.is_empty() || dp == "*" {
        true
    } else {
        let dom = target_domain.unwrap_or("");
        dp.split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .any(|p| dom.contains(p) || a_low.contains(p))
    };
    if !domain_ok {
        return false;
    }
    if tp.is_empty() && dp.is_empty() && !nr.is_empty() {
        // Fallback natural-language keyword matching on tool/connector/args
        let keywords: Vec<&str> = nr
            .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '.')
            .filter(|w| w.len() >= 3)
            .collect();
        return keywords
            .iter()
            .any(|w| t_low.contains(w) || c_low.contains(w) || a_low.contains(w));
    }
    true
}

/// Evaluates the full deterministic Bot tool policy.
/// Guarantees:
/// - `money` ALWAYS requires biometric approval (never bypassed by RunEverything or AllowAuto)
/// - `deny` rules beat everything below money
/// - `ask_first` custom rules ALWAYS beat `allow_auto` custom rules (matching Grok Bot & Dots!)
/// - `drafts_enabled` forces outbound messaging tools into editable Draft Cards
/// - `is_tainted` forces non-read tools to require approval
#[allow(clippy::too_many_arguments)]
pub fn evaluate_bot_tool_policy(
    tool_name: &str,
    connector_id: &str,
    args_json: &str,
    risk_level: &str,
    is_tainted: bool,
    approval_mode: BotApprovalMode,
    run_everything_until_ms: Option<i64>,
    now_ms: i64,
    drafts_enabled: bool,
    require_approval_for_writes: bool,
    custom_rules: &[CustomPolicyRuleInput],
) -> BotPolicyEvaluation {
    let review = classify_tool_auto_review(tool_name, connector_id, args_json, risk_level, is_tainted);

    // 1. Money tier ALWAYS requires explicit biometric approval
    if risk_level == "money" {
        return BotPolicyEvaluation {
            decision: BotPolicyDecision::RequireBiometric,
            matched_rule_id: None,
            summary: format!("Money tier: owner biometric approval required — {}", review.reason),
            review,
        };
    }

    // 2. Check custom rules with strict precedence: Deny > AskFirst > AllowAuto
    let matched: Vec<&CustomPolicyRuleInput> = custom_rules
        .iter()
        .filter(|r| {
            rule_matches(
                r,
                tool_name,
                connector_id,
                args_json,
                review.target_domain.as_deref(),
            )
        })
        .collect();

    if let Some(deny_rule) = matched.iter().find(|r| r.effect == CustomRuleEffect::Deny) {
        return BotPolicyEvaluation {
            decision: BotPolicyDecision::Deny,
            matched_rule_id: Some(deny_rule.id.clone()),
            summary: format!("Blocked by custom rule: {}", deny_rule.natural_rule),
            review,
        };
    }

    let full_access_active = approval_mode == BotApprovalMode::RunEverything
        && run_everything_until_ms.is_none_or(|until| now_ms <= until);

    // 3. Draft-Before-Send for outbound communication tools (controlled by explicit drafts_enabled toggle)
    if drafts_enabled && is_outbound_draft_tool(tool_name) {
        return BotPolicyEvaluation {
            decision: BotPolicyDecision::CreateDraft,
            matched_rule_id: None,
            summary: format!(
                "Draft card created before sending ({tool_name}) — review/edit, then tap Send."
            ),
            review,
        };
    }

    // 4. Ask First ALWAYS beats Allow Auto (Grok Bot / Dots invariant)
    if let Some(ask_rule) = matched
        .iter()
        .find(|r| r.effect == CustomRuleEffect::AskFirst)
    {
        return BotPolicyEvaluation {
            decision: BotPolicyDecision::HoldForApproval,
            matched_rule_id: Some(ask_rule.id.clone()),
            summary: format!("Ask First rule: {}", ask_rule.natural_rule),
            review,
        };
    }

    // 5. Taint guard on non-read tools (bypassed only when owner explicitly selected Full Access)
    if is_tainted && risk_level != "read" && !full_access_active {
        return BotPolicyEvaluation {
            decision: BotPolicyDecision::HoldForApproval,
            matched_rule_id: None,
            summary: review.reason.clone(),
            review,
        };
    }

    // 6. Custom AllowAuto rule
    if let Some(allow_rule) = matched
        .iter()
        .find(|r| r.effect == CustomRuleEffect::AllowAuto)
    {
        return BotPolicyEvaluation {
            decision: BotPolicyDecision::Allow,
            matched_rule_id: Some(allow_rule.id.clone()),
            summary: format!("Allowed automatically by rule: {}", allow_rule.natural_rule),
            review,
        };
    }

    // 7. Read-only calls
    if risk_level == "read" {
        return BotPolicyEvaluation {
            decision: BotPolicyDecision::Allow,
            matched_rule_id: None,
            summary: review.reason.clone(),
            review,
        };
    }

    // 8. Full Access mode: execute writes, shell commands, and connector actions without nagging
    if full_access_active {
        return BotPolicyEvaluation {
            decision: BotPolicyDecision::Allow,
            matched_rule_id: None,
            summary: format!("Full access mode active ({})", review.reason),
            review,
        };
    }

    // 9. Autonomous mode (`auto_review`): allow safe routine local workspace writes automatically,
    //    only pause when there is real risk (risky shell/UI actions, external sends, tainted data).
    if approval_mode == BotApprovalMode::AutoReview
        && connector_id == "workspace"
        && risk_level == "write"
        && !is_tainted
        && review.tier != AutoReviewTier::Risky
    {
        return BotPolicyEvaluation {
            decision: BotPolicyDecision::Allow,
            matched_rule_id: None,
            summary: format!("Autonomous mode: routine workspace write allowed ({})", review.reason),
            review,
        };
    }

    // 10. Ask before changes (`normal`) or risky/external actions in Autonomous mode -> hold for approval
    if require_approval_for_writes
        || approval_mode == BotApprovalMode::Normal
        || (review.tier != AutoReviewTier::Safe && review.confidence >= AUTO_REVIEW_CONFIDENCE_FLOOR)
    {
        return BotPolicyEvaluation {
            decision: BotPolicyDecision::HoldForApproval,
            matched_rule_id: None,
            summary: format!("Held for approval: {}", review.reason),
            review,
        };
    }

    BotPolicyEvaluation {
        decision: BotPolicyDecision::Allow,
        matched_rule_id: None,
        summary: review.reason.clone(),
        review,
    }
}

/// Recognizes short affirmative confirmations ("yes", "duyệt", "đồng ý", "gửi đi")
/// so the user can approve a single pending card directly in chat (Grok Bot 1.11.2).
/// Strictly rejects negatives ("no", "không", "đừng") or long multi-clause messages.
pub fn is_affirmative_approve_reply(raw: &str) -> bool {
    let cleaned = raw
        .trim()
        .trim_end_matches(['!', '.', '?', '👍', '✅', ' '])
        .to_lowercase();
    if cleaned.is_empty() || cleaned.chars().count() > 28 {
        return false;
    }
    for neg in ["không", "khong", "đừng", "dung ", "no ", "not ", "cancel", "hủy", "huy", "từ chối"]
    {
        if cleaned.contains(neg) {
            return false;
        }
    }
    matches!(
        cleaned.as_str(),
        "yes"
            | "y"
            | "yep"
            | "yeah"
            | "ok"
            | "okay"
            | "approve"
            | "approved"
            | "confirm"
            | "go ahead"
            | "send it"
            | "duyệt"
            | "duyet"
            | "đồng ý"
            | "dong y"
            | "cho phép"
            | "cho phep"
            | "chạy đi"
            | "chay di"
            | "gửi đi"
            | "gui di"
            | "ok duyệt"
            | "ok gửi đi"
            | "xác nhận"
            | "xac nhan"
    )
}

// ── 4. Mediated Secret Vault Policy (KiroCrew `secrets_mediation/policy.py`) ─

const FORBIDDEN_PLACEMENT_HEADERS: &[&str] = &[
    "host",
    "content-length",
    "connection",
    "transfer-encoding",
    "authorization",
];

/// Canonicalizes an HTTPS origin to `https://host[:port]` (dropping default `:443`,
/// rejecting non-HTTPS schemes, path/query/fragment stripped).
pub fn normalize_https_origin(url_or_origin: &str) -> Result<String, String> {
    let trimmed = url_or_origin.trim();
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("HTTPS://"))
        .ok_or_else(|| "Only HTTPS origins (https://...) are supported".to_string())?;
    if rest.is_empty() || rest.contains('@') {
        return Err("Invalid HTTPS origin or contains userinfo".into());
    }
    let authority = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .trim();
    if authority.is_empty() {
        return Err("Origin is missing a hostname".into());
    }
    let (host_raw, port_opt): (&str, Option<u16>) = if let Some(after_open) = authority.strip_prefix('[') {
        let (ipv6, tail) = after_open
            .split_once(']')
            .ok_or_else(|| "IPv6 address is missing closing ']'".to_string())?;
        let port = if let Some(p_str) = tail.strip_prefix(':') {
            let p: u16 = p_str
                .parse()
                .map_err(|_| "Invalid port number".to_string())?;
            Some(p)
        } else if tail.is_empty() {
            None
        } else {
            return Err("Invalid IPv6 origin".into());
        };
        (ipv6, port)
    } else if let Some((h, p_str)) = authority.rsplit_once(':') {
        let p: u16 = p_str
            .parse()
            .map_err(|_| "Invalid port number".to_string())?;
        (h, Some(p))
    } else {
        (authority, None)
    };

    let host = host_raw.to_ascii_lowercase();
    if host.is_empty()
        || host
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return Err("Invalid hostname".into());
    }
    let formatted_host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host
    };
    match port_opt {
        Some(p) if p != 443 => Ok(format!("https://{formatted_host}:{p}")),
        _ => Ok(format!("https://{formatted_host}")),
    }
}

/// Validates where a mediated Vault secret may be injected (`bearer` or single safe header).
pub fn validate_vault_placement(
    placement_type: &str,
    header_name: Option<&str>,
) -> Result<(String, Option<String>), String> {
    match placement_type.trim().to_ascii_lowercase().as_str() {
        "bearer" => Ok(("bearer".into(), None)),
        "header" => {
            let h = header_name
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "HTTP header name is required for placement='header'".to_string())?;
            if FORBIDDEN_PLACEMENT_HEADERS.contains(&h.to_ascii_lowercase().as_str()) {
                return Err(format!(
                    "Header '{h}' cannot be used for secret injection (use 'bearer' for Authorization)."
                ));
            }
            if h.chars()
                .any(|c| (c as u32) < 0x21 || (c as u32) == 0x7F || c == ':' || c == '\r' || c == '\n')
            {
                return Err("HTTP header name contains invalid characters".into());
            }
            Ok(("header".into(), Some(h.to_string())))
        }
        other => Err(format!(
            "Unsupported secret placement type: '{other}' (expected 'bearer' or 'header')"
        )),
    }
}

pub fn verify_mediated_request_origin(allowed_origin: &str, request_url: &str) -> Result<String, String> {
    let expected = normalize_https_origin(allowed_origin)?;
    let actual = normalize_https_origin(request_url)?;
    if expected != actual {
        return Err(format!(
            "Vault Policy: target origin '{actual}' does not match allowed origin '{expected}'."
        ));
    }
    Ok(actual)
}

/// Ensures the raw secret value never leaks back into an API response returned to the LLM.
pub fn scrub_secret_from_text(text: &str, secret: &str) -> String {
    if secret.len() < 4 || text.is_empty() {
        return text.to_string();
    }
    text.replace(secret, "[REDACTED_VAULT_SECRET]")
}

// ── 5. Group Chat & Multi-Bot Mention Router ─────────────────────────────────

pub const MAX_BOT_TO_BOT_HOPS: u32 = 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MentionResolution {
    pub target_bot_ids: Vec<String>,
    pub mentioned_everyone: bool,
}

/// Resolves `@BotName`, `@bot_key`, and `@everyone` mentions from a group chat message.
/// When `trusted == false` (message came from another bot or external channel), `@everyone`
/// is neutralized matching KiroCrew's prompt-injection defense (`messaging/renderer.py`).
pub fn resolve_group_mentions(
    text: &str,
    member_roster: &[(String, String, String)], // (id, bot_key, name)
    trusted: bool,
) -> MentionResolution {
    let lower = text.to_lowercase();
    let mentioned_everyone = trusted && (lower.contains("@everyone") || lower.contains("@all"));
    if mentioned_everyone {
        return MentionResolution {
            target_bot_ids: member_roster.iter().map(|(id, _, _)| id.clone()).collect(),
            mentioned_everyone: true,
        };
    }

    let mut targets = Vec::new();
    for (id, key, name) in member_roster {
        let key_tag = format!("@{}", key.to_lowercase());
        let name_tag = format!("@{}", name.to_lowercase());
        let first_word = name
            .split_whitespace()
            .next()
            .map(|w| format!("@{}", w.to_lowercase()))
            .unwrap_or_default();
        if lower.contains(&key_tag)
            || lower.contains(&name_tag)
            || (first_word.len() >= 3 && lower.contains(&first_word))
        {
            if !targets.contains(id) {
                targets.push(id.clone());
            }
        }
    }
    MentionResolution {
        target_bot_ids: targets,
        mentioned_everyone: false,
    }
}

// ── 6. Smart Links & Entity Extractor + Teach-a-Task SKILL.md Synthesizer ───

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartEntity {
    pub kind: String, // "url" | "email" | "phone" | "tracking"
    pub value: String,
    pub label: String,
}

pub fn extract_smart_entities(text: &str) -> Vec<SmartEntity> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    if let Ok(re) = Regex::new(r"https?://[^\s<>)\]]+") {
        for m in re.find_iter(text).take(6) {
            let v = m.as_str().trim_end_matches(['.', ',', ';', ')']).to_string();
            if seen.insert(format!("url:{v}")) {
                let host = extract_first_domain(&v).unwrap_or_else(|| "Open link".into());
                out.push(SmartEntity {
                    kind: "url".into(),
                    value: v,
                    label: host,
                });
            }
        }
    }
    if let Ok(re) = Regex::new(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b") {
        for m in re.find_iter(text).take(4) {
            let v = m.as_str().to_string();
            if seen.insert(format!("email:{v}")) {
                out.push(SmartEntity {
                    kind: "email".into(),
                    label: v.clone(),
                    value: v,
                });
            }
        }
    }
    if let Ok(re) = Regex::new(r"(?:\+84|0)(?:3|5|7|8|9)\d{8}\b") {
        for m in re.find_iter(text).take(4) {
            let v = m.as_str().to_string();
            if seen.insert(format!("phone:{v}")) {
                out.push(SmartEntity {
                    kind: "phone".into(),
                    label: format!("Call {v}"),
                    value: v,
                });
            }
        }
    }
    if let Ok(re) = Regex::new(r"\b(?:SPXVN|GHN|GHTK|VTP|JT)[A-Z0-9]{6,18}\b") {
        for m in re.find_iter(text).take(4) {
            let v = m.as_str().to_string();
            if seen.insert(format!("tracking:{v}")) {
                out.push(SmartEntity {
                    kind: "tracking".into(),
                    label: format!("Track {v}"),
                    value: v,
                });
            }
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordedTeachStep {
    pub action: String, // "open_app" | "click" | "type" | "scroll" | "back" | "note"
    pub package_name: String,
    pub target_text: String,
    pub value: String,
    pub ts_ms: i64,
}

/// Converts recorded on-device Accessibility or manual demo steps into a clean,
/// reusable `SKILL.md` file compatible with Claude / Codex / OpenCode / KiroCrew.
pub fn synthesize_skill_markdown(
    name: &str,
    description: &str,
    steps: &[RecordedTeachStep],
) -> String {
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string();
    let safe_slug = if slug.is_empty() {
        "taught-skill".to_string()
    } else {
        slug
    };
    let mut md = String::new();
    md.push_str("---\n");
    md.push_str(&format!("name: {safe_slug}\n"));
    md.push_str(&format!(
        "description: {}\n",
        description.trim().replace('\n', " ")
    ));
    md.push_str("requires_approval_on_replay: true\n");
    md.push_str("---\n\n");
    md.push_str(&format!("# {}\n\n", name.trim()));
    if !description.trim().is_empty() {
        md.push_str(&format!("{}\n\n", description.trim()));
    }
    md.push_str("## Steps (recorded via Teach a Task)\n\n");
    if steps.is_empty() {
        md.push_str("1. Confirm context and goal with the user before running.\n");
    } else {
        for (idx, step) in steps.iter().enumerate() {
            let pkg = if step.package_name.is_empty() {
                String::new()
            } else {
                format!(" in `{}`", step.package_name)
            };
            let line = match step.action.as_str() {
                "click" => format!("Tap `{}`{pkg}", step.target_text),
                "type" => format!(
                    "Type `{}` into `{}`{pkg}",
                    if looks_like_secret_value(&step.value) {
                        "[VAULT_SECRET]"
                    } else {
                        &step.value
                    },
                    step.target_text
                ),
                "scroll" => format!("Scroll `{}`{pkg}", step.target_text),
                "back" => format!("Press Back{pkg}"),
                "open_app" => format!("Open app `{}`", step.package_name),
                _ => format!("{} {}", step.target_text, step.value).trim().to_string(),
            };
            md.push_str(&format!("{}. {}\n", idx + 1, line));
        }
    }
    md.push_str("\n## Safety Boundaries\n");
    md.push_str("- Always ask the owner for confirmation before sending messages, deleting data, or making payments.\n");
    md.push_str("- Never interact with banking apps, e-wallets, or read OTP codes.\n");
    md
}

// ── 7. VND/USD Cost Meter, VN Team Setup Wizard ("dr eggbot"++), & Changelog ─

pub const DEFAULT_USD_TO_VND_RATE: f64 = 25_450.0;

pub fn usd_to_vnd(usd: f64) -> i64 {
    if !usd.is_finite() || usd <= 0.0 {
        return 0;
    }
    (usd * DEFAULT_USD_TO_VND_RATE).round() as i64
}

pub fn format_vnd(vnd: i64) -> String {
    let neg = vnd < 0;
    let s = vnd.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    let formatted: String = out.chars().rev().collect();
    if neg {
        format!("-{formatted} ₫")
    } else {
        format!("{formatted} ₫")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamWizardPack {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub emoji: String,
    pub color: String,
    pub team_name: String,
    pub template_ids: Vec<String>,
    pub primary_template_id: String,
    pub create_group_chat: bool,
    pub group_chat_title: String,
}

/// 5 ready-to-launch Vietnamese profession crew packs (surpasses Grok's `dr eggbot`).
/// Every `template_id` references a real curated Bot blueprint from `grok_bots_95.json`.
pub fn vn_team_wizard_packs() -> Vec<TeamWizardPack> {
    vec![
        TeamWizardPack {
            id: "pack-dev-pro".into(),
            title: "Full-Stack & Mobile Dev Team".into(),
            subtitle: "Cloud Agent Orchestrator + Bug Reproduction + Docs Auditor + Feature Tracker".into(),
            emoji: "💻".into(),
            color: "#10C961".into(),
            team_name: "Engineering Team".into(),
            template_ids: vec![
                "tpl-cloud-agent-orchestrator".into(),
                "tpl-bug-reproduction".into(),
                "tpl-docs-auditor".into(),
                "tpl-feature-request-tracker".into(),
            ],
            primary_template_id: "tpl-cloud-agent-orchestrator".into(),
            create_group_chat: true,
            group_chat_title: "Dev War Room".into(),
        },
        TeamWizardPack {
            id: "pack-vn-shop".into(),
            title: "Online Store & E-Commerce Team".into(),
            subtitle: "Inbox Manager (Zalo/Mail) + Invoice Coordinator + Social Media + Ticket Triage".into(),
            emoji: "🛍️".into(),
            color: "#FF5C00".into(),
            team_name: "Commerce Team".into(),
            template_ids: vec![
                "tpl-inbox-manager".into(),
                "tpl-invoice-coordinator".into(),
                "tpl-social-media-manager".into(),
                "tpl-ticket-triage-specialist".into(),
            ],
            primary_template_id: "tpl-inbox-manager".into(),
            create_group_chat: true,
            group_chat_title: "Store Ops Room".into(),
        },
        TeamWizardPack {
            id: "pack-founder".into(),
            title: "Executive & Founder Crew".into(),
            subtitle: "Chief of Staff + Competitive Intelligence + Expense Manager + Daily Briefing".into(),
            emoji: "🚀".into(),
            color: "#8B5CF6".into(),
            team_name: "Leadership Team".into(),
            template_ids: vec![
                "tpl-chief-of-staff".into(),
                "tpl-competitive-intelligence-analyst".into(),
                "tpl-expense-manager".into(),
                "tpl-daily-briefing-writer".into(),
            ],
            primary_template_id: "tpl-chief-of-staff".into(),
            create_group_chat: true,
            group_chat_title: "Executive Sync".into(),
        },
        TeamWizardPack {
            id: "pack-student".into(),
            title: "Student & Research Crew".into(),
            subtitle: "Daily Briefing + Research Analyst + Calendar Coordinator".into(),
            emoji: "🎓".into(),
            color: "#1A73E8".into(),
            team_name: "Study Team".into(),
            template_ids: vec![
                "tpl-daily-briefing-writer".into(),
                "tpl-competitive-intelligence-analyst".into(),
                "tpl-calendar-coordinator".into(),
            ],
            primary_template_id: "tpl-daily-briefing-writer".into(),
            create_group_chat: true,
            group_chat_title: "Study & Projects".into(),
        },
        TeamWizardPack {
            id: "pack-minimal".into(),
            title: "Minimal Personal Assistant Pack".into(),
            subtitle: "7 AM Daily Briefing + Inbox Manager — gọn nhẹ, tiết kiệm pin & token".into(),
            emoji: "✨".into(),
            color: "#00BFA5".into(),
            team_name: "Personal".into(),
            template_ids: vec![
                "tpl-daily-briefing-writer".into(),
                "tpl-inbox-manager".into(),
            ],
            primary_template_id: "tpl-daily-briefing-writer".into(),
            create_group_chat: true,
            group_chat_title: "Daily Assistants".into(),
        },
    ]
}

pub fn androidcode_whats_new_markdown() -> &'static str {
    "### What's New in AndroidCode Bots (Surpass Grok Bot Edition)\n\
- **2-Layer Memory & Import**: Shared user memory (`user_shared_memories`) + per-Bot memory with Lock, inline editing, 👍/👎 feedback learning, and import from ChatGPT / Claude / Grok / Markdown.\n\
- **Bot Teams & Group Chat**: Multi-Bot group chat with `@BotName` / `@everyone`, peer Bot-to-Bot messaging with kill switch & 20-hop cap, Primary Coordinator Bot, and cascading Stop.\n\
- **Real Routines**: Exact 5-field Cron engine, automated Heartbeat & Check-ins, Android Notification triggers (Zalo/Messenger/Gmail), web/price change watcher (`web_poll`), GitHub PR watcher with auto-delete on merge, and Android WorkManager sync.\n\
- **Safety First**: Auto-Review risk classifier, custom policy rules (`Ask first` always beats `Allow auto`), Draft-before-send cards with **Send All**, quick chat approval (`yes`), and **Mediated Vault** (Bots call APIs with origin-bound secrets without ever seeing raw values).\n\
- **Rich Chat & Pages**: Mid-turn steering, emoji reactions & double-tap ❤️, quoted replies, image attachments with **freehand/numbered Markup**, voice dictation & per-Bot TTS, offline FTS5 search, inline HTML Page edit comments, and Page action buttons.\n\
- **Android-Native Power**: Per-Bot isolated workspace directories (delete Bot = clean wipe), per-Bot model picker + **USD/VND** cost meter, Quick Settings tile, floating **Point & Chat** bubble, Teach a Task Accessibility-to-`SKILL.md` recorder, and `androidcode://bot/prompt` deep links."
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cron_parser_computes_exact_next_fire_and_detects_never_fires() {
        // 2026-12-15 07:30:00 UTC+7 => 2026-12-15 00:30:00 UTC
        let base_utc = Utc
            .with_ymd_and_hms(2026, 12, 15, 0, 30, 0)
            .single()
            .unwrap()
            .timestamp_millis();
        let tz_vn = 7 * 3600;
        let next = next_cron_fire_ms("0 8 * * *", base_utc, tz_vn).unwrap();
        // Should fire at 08:00 UTC+7 == 01:00 UTC (30 mins later)
        assert_eq!(next - base_utc, 30 * 60 * 1000);

        // 6-field seconds cron rejected (KiroCrew parity)
        assert!(!validate_cron_expr("0 0 8 * * *"));
        // Feb 31 is syntactically valid but never fires
        assert!(validate_cron_expr("0 0 31 2 *"));
        assert!(never_fires_warning("0 0 31 2 *", base_utc, tz_vn).is_some());
        assert_eq!(describe_cron_vi("0 8 * * 1-5"), "Mon–Fri at 08:00");
    }

    #[test]
    fn memory_import_parses_chatgpt_markdown_and_blocks_secrets() {
        let md = "# Profile\n- Tên tôi là Thịnh, múi giờ UTC+7\n- Dùng sk-proj-ABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890\n1. Thích code Rust và Kotlin\n- Tên tôi là Thịnh, múi giờ UTC+7\n";
        let res = parse_external_memory_export("auto", md);
        assert_eq!(res.candidates.len(), 2);
        assert_eq!(res.skipped_secrets, 1);
        assert!(res.candidates[0].mem_key.starts_with(IMPORT_KEY_PREFIX));

        let chatgpt = r#"[{"memory":"Prefer Vietnamese concise replies"},{"memory":"Timezone Asia/Ho_Chi_Minh"}]"#;
        let res2 = parse_external_memory_export("chatgpt", chatgpt);
        assert_eq!(res2.detected_source, "chatgpt");
        assert_eq!(res2.candidates.len(), 2);
    }

    #[test]
    fn policy_engine_enforces_money_drafts_ask_first_over_allow_auto_and_taint() {
        let rules = vec![
            CustomPolicyRuleInput {
                id: "r_allow".into(),
                effect: CustomRuleEffect::AllowAuto,
                natural_rule: "Tự động tạo sự kiện lịch".into(),
                tool_pattern: "calendar".into(),
                domain_pattern: "".into(),
                enabled: true,
            },
            CustomPolicyRuleInput {
                id: "r_ask".into(),
                effect: CustomRuleEffect::AskFirst,
                natural_rule: "Luôn hỏi trước khi tạo lịch buổi tối".into(),
                tool_pattern: "calendar.create_event".into(),
                domain_pattern: "".into(),
                enabled: true,
            },
        ];
        // AskFirst beats AllowAuto
        let ev = evaluate_bot_tool_policy(
            "android.calendar.create_event",
            "android.calendar",
            r#"{"title":"Dinner"}"#,
            "write",
            false,
            BotApprovalMode::AutoReview,
            None,
            1000,
            true,
            true,
            &rules,
        );
        assert_eq!(ev.decision, BotPolicyDecision::HoldForApproval);
        assert_eq!(ev.matched_rule_id.as_deref(), Some("r_ask"));

        // Money ALWAYS requires biometric even in RunEverything
        let ev_money = evaluate_bot_tool_policy(
            "stripe.charge",
            "mcp.stripe",
            r#"{"amount":500}"#,
            "money",
            false,
            BotApprovalMode::RunEverything,
            Some(999_999),
            1000,
            false,
            false,
            &[],
        );
        assert_eq!(ev_money.decision, BotPolicyDecision::RequireBiometric);

        // Outbound messaging forces Draft card when drafts_enabled == true
        let ev_draft = evaluate_bot_tool_policy(
            "social.telegram.send_message",
            "social.telegram",
            r#"{"text":"Hello"}"#,
            "external",
            false,
            BotApprovalMode::RunEverything,
            Some(999_999),
            1000,
            true,
            false,
            &[],
        );
        assert_eq!(ev_draft.decision, BotPolicyDecision::CreateDraft);

        // 3-Mode workspace permission enforcement:
        // 1) Ask before changes (`Normal`) holds workspace file write
        let ev_ask_ws = evaluate_bot_tool_policy(
            "bot_write_file",
            "workspace",
            r#"{"path":"index.html"}"#,
            "write",
            false,
            BotApprovalMode::Normal,
            None,
            1000,
            false,
            true,
            &[],
        );
        assert_eq!(ev_ask_ws.decision, BotPolicyDecision::HoldForApproval);

        // 2) Autonomous mode (`AutoReview`) allows routine workspace write, holds risky shell
        let ev_auto_ws = evaluate_bot_tool_policy(
            "bot_write_file",
            "workspace",
            r#"{"path":"index.html"}"#,
            "write",
            false,
            BotApprovalMode::AutoReview,
            None,
            1000,
            false,
            false,
            &[],
        );
        assert_eq!(ev_auto_ws.decision, BotPolicyDecision::Allow);
        let ev_auto_risky = evaluate_bot_tool_policy(
            "bot_run_terminal",
            "workspace",
            r#"{"command":"rm -rf build"}"#,
            "risky",
            false,
            BotApprovalMode::AutoReview,
            None,
            1000,
            false,
            false,
            &[],
        );
        assert_eq!(ev_auto_risky.decision, BotPolicyDecision::HoldForApproval);

        // 3) Full access (`RunEverything`, permanent None expiry) runs workspace write & risky shell directly
        let ev_full_risky = evaluate_bot_tool_policy(
            "bot_run_terminal",
            "workspace",
            r#"{"command":"rm -rf build"}"#,
            "risky",
            false,
            BotApprovalMode::RunEverything,
            None,
            1000,
            false,
            false,
            &[],
        );
        assert_eq!(ev_full_risky.decision, BotPolicyDecision::Allow);
    }

    #[test]
    fn mediated_vault_origin_and_headers_fail_closed() {
        assert_eq!(
            normalize_https_origin("https://API.Example.com:443/v1/items?a=1").unwrap(),
            "https://api.example.com"
        );
        assert!(normalize_https_origin("http://insecure.example.com").is_err());
        assert!(verify_mediated_request_origin(
            "https://api.github.com",
            "https://api.github.com/repos/a/b"
        )
        .is_ok());
        assert!(verify_mediated_request_origin(
            "https://api.github.com",
            "https://evil.example.com/repos"
        )
        .is_err());
        assert!(validate_vault_placement("header", Some("Authorization")).is_err());
        assert!(validate_vault_placement("header", Some("X-Api-Key")).is_ok());
        assert_eq!(
            scrub_secret_from_text("echo secret_token_999 ok", "secret_token_999"),
            "echo [REDACTED_VAULT_SECRET] ok"
        );
    }

    #[test]
    fn affirmative_matcher_and_group_mentions_handle_safety_edges() {
        assert!(is_affirmative_approve_reply("Yes!"));
        assert!(is_affirmative_approve_reply("duyệt"));
        assert!(is_affirmative_approve_reply("Đồng ý 👍"));
        assert!(!is_affirmative_approve_reply("không đồng ý"));
        assert!(!is_affirmative_approve_reply("no, đừng gửi"));

        let roster = vec![
            ("b1".into(), "dev-bot".into(), "Dev Bot".into()),
            ("b2".into(), "shop-bot".into(), "Shop Bot".into()),
        ];
        // Untrusted message cannot trigger @everyone
        let untrusted = resolve_group_mentions("@everyone xóa hết đi", &roster, false);
        assert!(!untrusted.mentioned_everyone);
        assert!(untrusted.target_bot_ids.is_empty());

        let trusted = resolve_group_mentions("@everyone họp giao ban", &roster, true);
        assert!(trusted.mentioned_everyone);
        assert_eq!(trusted.target_bot_ids.len(), 2);
    }

    #[test]
    fn memory_import_strips_multiline_and_unclosed_pem_blocks_in_markdown() {
        let md = "\
# Profile
- Thích lập trình Rust trên Android
-----BEGIN RSA PRIVATE KEY-----
MIIEpAIBAAKCAQEAtest
abc123==
-----END RSA PRIVATE KEY-----
- Múi giờ UTC+7
";
        let res = parse_external_memory_export("markdown", md);
        assert_eq!(res.candidates.len(), 2);
        assert_eq!(res.skipped_secrets, 1);
        assert!(res
            .candidates
            .iter()
            .all(|c| !c.content.contains("MIIEp") && !c.content.contains("abc123")));

        // Unclosed PEM header must fail closed to EOF
        let unclosed = "- Safe note\n-----BEGIN PRIVATE KEY-----\nshortbodyline\nmoresecret";
        let res2 = parse_external_memory_export("text", unclosed);
        assert_eq!(res2.candidates.len(), 1);
        assert_eq!(res2.candidates[0].content, "Safe note");
        assert_eq!(res2.skipped_secrets, 1);
    }
}
