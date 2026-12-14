//! Pure-Rust port of DeepSeek Harness `repeat-tool-reminder` guard
//! (`packages/guard/repeat-tool-reminder/src/index.ts`).
//!
//! Covers:
//! - Deep key-sorted JSON canonicalization ([`canonicalize_tool_arguments`]) so
//!   argument objects differing only in key order hash identically
//! - Fail-loud threshold & preview validation (default `[3, 5, 8]`)
//! - `*`-wildcard `include`, `exclude`, and `restart_count_after` predicates
//! - Gentle-first then detailed reminder escalation with bounded argument preview

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const DEFAULT_THRESHOLDS: &[u32] = &[3, 5, 8];
pub const DEFAULT_ARGUMENTS_PREVIEW_CHARS: usize = 500;

pub const GENTLE_REMINDER: &str = "You are repeating the exact same tool call with identical arguments. \
Carefully analyze the previous result before calling again: if the task is \
not complete, try a different approach or different arguments instead of \
repeating the call.";

/// Configuration for [`RepeatToolGuard`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepeatToolGuardConfig {
    pub thresholds: Vec<u32>,
    #[serde(default)]
    pub include: Vec<String>,
    #[serde(default)]
    pub exclude: Vec<String>,
    #[serde(default)]
    pub restart_count_after: Vec<String>,
    pub arguments_preview_chars: usize,
}

impl Default for RepeatToolGuardConfig {
    fn default() -> Self {
        Self {
            thresholds: DEFAULT_THRESHOLDS.to_vec(),
            include: Vec::new(),
            exclude: Vec::new(),
            restart_count_after: Vec::new(),
            arguments_preview_chars: DEFAULT_ARGUMENTS_PREVIEW_CHARS,
        }
    }
}

/// Advisory reminder emitted when a consecutive-repeat threshold is reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepeatReminder {
    pub tool_name: String,
    pub consecutive_calls: u32,
    pub summary: String,
    pub text: String,
    pub is_detailed: bool,
}

/// Recursively sorts all object keys alphabetically so semantically identical
/// JSON objects serialize identically.
pub fn sort_json_value(value: &Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.iter().map(sort_json_value).collect()),
        Value::Object(map) => {
            let sorted: BTreeMap<&String, Value> = map
                .iter()
                .map(|(k, v)| (k, sort_json_value(v)))
                .collect();
            let mut out = serde_json::Map::with_capacity(sorted.len());
            for (k, v) in sorted {
                out.insert(k.clone(), v);
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

/// Canonical JSON string for tool call arguments (deep key-sorted).
pub fn canonicalize_tool_arguments(arguments: &Value) -> String {
    serde_json::to_string(&sort_json_value(arguments)).unwrap_or_else(|_| "null".into())
}

fn star_wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;

    while ti < t.len() {
        if pi < p.len() && p[pi] != '*' && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            star_ti += 1;
            ti = star_ti;
            pi = sp + 1;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn preview_arguments(canonical: &str, cap: usize) -> String {
    let total_chars = canonical.chars().count();
    if total_chars <= cap {
        return canonical.to_string();
    }
    let head: String = canonical.chars().take(cap).collect();
    format!("{head}… (+{} more chars)", total_chars - cap)
}

fn detailed_reminder(tool_name: &str, count: u32, preview: &str) -> String {
    format!(
        "Repeated tool call detected:\n\
         - tool: {tool_name}\n\
         - consecutive_calls: {count}\n\
         - arguments: {preview}\n\
         The repeated calls are not making progress. Do not call this tool with \
         these exact arguments again. Inspect the latest result and choose a \
         different action, different arguments, or finish the task if enough \
         evidence has been gathered."
    )
}

/// Per-agent consecutive identical tool-call detector.
#[derive(Debug, Clone)]
pub struct RepeatToolGuard {
    thresholds: Vec<u32>,
    threshold_set: BTreeSet<u32>,
    include: Vec<String>,
    exclude: Vec<String>,
    restart_count_after: Vec<String>,
    arguments_preview_chars: usize,
    last_key: Option<String>,
    consecutive_count: u32,
}

impl RepeatToolGuard {
    /// Validates `config` fail-loud and constructs a fresh guard.
    pub fn new(config: RepeatToolGuardConfig) -> Result<Self, String> {
        if config.thresholds.is_empty() {
            return Err("repeat-tool-reminder: `thresholds` must not be empty".into());
        }
        let mut seen = BTreeSet::new();
        for &v in &config.thresholds {
            if v < 2 {
                return Err(format!(
                    "repeat-tool-reminder: invalid threshold {v} — every threshold must be an integer >= 2"
                ));
            }
            if !seen.insert(v) {
                return Err("repeat-tool-reminder: `thresholds` must not contain duplicates".into());
            }
        }
        if config.arguments_preview_chars < 1 {
            return Err(format!(
                "repeat-tool-reminder: invalid argumentsPreviewChars {} — must be an integer >= 1",
                config.arguments_preview_chars
            ));
        }
        let thresholds: Vec<u32> = seen.iter().copied().collect();
        Ok(Self {
            thresholds,
            threshold_set: seen,
            include: config.include,
            exclude: config.exclude,
            restart_count_after: config.restart_count_after,
            arguments_preview_chars: config.arguments_preview_chars,
            last_key: None,
            consecutive_count: 0,
        })
    }

    /// Resets the active repeat chain (called on user interjection).
    pub fn reset(&mut self) {
        self.last_key = None;
        self.consecutive_count = 0;
    }

    fn tracked(&self, tool_name: &str) -> bool {
        if !self.include.is_empty()
            && !self
                .include
                .iter()
                .any(|pat| star_wildcard_match(pat, tool_name))
        {
            return false;
        }
        !self
            .exclude
            .iter()
            .any(|pat| star_wildcard_match(pat, tool_name))
    }

    /// Observes one model-direct tool execution and returns a reminder whenever
    /// the consecutive repeat count hits a configured threshold.
    pub fn observe(
        &mut self,
        tool_name: &str,
        arguments: &Value,
        is_error: bool,
    ) -> Option<RepeatReminder> {
        if !is_error
            && self
                .restart_count_after
                .iter()
                .any(|pat| star_wildcard_match(pat, tool_name))
        {
            self.reset();
            return None;
        }
        if !self.tracked(tool_name) {
            return None;
        }
        let canonical = canonicalize_tool_arguments(arguments);
        let key = serde_json::to_string(&[tool_name, &canonical]).unwrap_or_default();
        if self.last_key.as_deref() == Some(key.as_str()) {
            self.consecutive_count = self.consecutive_count.saturating_add(1);
        } else {
            self.last_key = Some(key);
            self.consecutive_count = 1;
        }

        let count = self.consecutive_count;
        if !self.threshold_set.contains(&count) {
            return None;
        }
        let first_threshold = self.thresholds.first().copied().unwrap_or(3);
        let is_detailed = count != first_threshold;
        let text = if is_detailed {
            let preview = preview_arguments(&canonical, self.arguments_preview_chars);
            detailed_reminder(tool_name, count, &preview)
        } else {
            GENTLE_REMINDER.to_string()
        };
        Some(RepeatReminder {
            tool_name: tool_name.to_string(),
            consecutive_calls: count,
            summary: format!("{tool_name} × {count}"),
            text,
            is_detailed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn canonicalizes_nested_keys_and_escalates_at_3_5_8() {
        let a = json!({"b": 1, "a": {"z": true, "y": 2}});
        let b = json!({"a": {"y": 2, "z": true}, "b": 1});
        assert_eq!(canonicalize_tool_arguments(&a), canonicalize_tool_arguments(&b));

        let Ok(mut guard) = RepeatToolGuard::new(RepeatToolGuardConfig::default()) else {
            panic!("valid");
        };
        assert!(guard.observe("read_file", &a, false).is_none());
        assert!(guard.observe("read_file", &b, false).is_none());
        let Some(r3) = guard.observe("read_file", &a, false) else {
            panic!("threshold 3");
        };
        assert!(!r3.is_detailed);
        assert_eq!(r3.consecutive_calls, 3);
        assert_eq!(r3.text, GENTLE_REMINDER);

        assert!(guard.observe("read_file", &a, false).is_none());
        let Some(r5) = guard.observe("read_file", &b, false) else {
            panic!("threshold 5");
        };
        assert!(r5.is_detailed);
        assert_eq!(r5.consecutive_calls, 5);
        assert!(r5.text.contains("- tool: read_file"));
    }

    #[test]
    fn exclude_is_transparent_and_restart_after_resets_only_on_success() {
        let Ok(mut guard) = RepeatToolGuard::new(RepeatToolGuardConfig {
            thresholds: vec![2, 4],
            exclude: vec!["mcp_*".into()],
            restart_count_after: vec!["wait_*".into()],
            ..Default::default()
        }) else {
            panic!("valid");
        };

        assert!(guard.observe("grep", &json!({"q": "x"}), false).is_none());
        // Excluded tool does not break the chain
        assert!(guard.observe("mcp_ping", &json!({}), false).is_none());
        let Some(r2) = guard.observe("grep", &json!({"q": "x"}), false) else {
            panic!("hit 2");
        };
        assert_eq!(r2.consecutive_calls, 2);

        // Successful wait_* resets chain
        assert!(guard.observe("wait_job", &json!({}), false).is_none());
        assert!(guard.observe("grep", &json!({"q": "x"}), false).is_none());
    }

    #[test]
    fn rejects_invalid_thresholds_fail_loud() {
        assert!(RepeatToolGuard::new(RepeatToolGuardConfig {
            thresholds: vec![],
            ..Default::default()
        })
        .is_err());
        assert!(RepeatToolGuard::new(RepeatToolGuardConfig {
            thresholds: vec![1, 3],
            ..Default::default()
        })
        .is_err());
        assert!(RepeatToolGuard::new(RepeatToolGuardConfig {
            thresholds: vec![3, 3],
            ..Default::default()
        })
        .is_err());
    }
}
