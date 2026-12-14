//! Pure-Rust port of ZCode auto-compaction policy, assistant-round grouping,
//! and local tool-result microcompaction (`compact/policy.ts`, `microcompact.ts`,
//! `manual.ts`, `rounds.ts`).
//!
//! Covers:
//! - Effective context window & output-reserve scaling (21K floor, 8% window
//!   scaling for 1M+ windows, 13K buffer)
//! - Auto-compact decision with 3-failure circuit breaker, provider usage
//!   override vs local estimate, and minimum-round guard
//! - Local microcompact: idle-time OR token-pressure clearing of older tool
//!   results while protecting media (`image`/`video`/`file`), errors, and the
//!   most recent N tool-result groups, gated by minimum token savings

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const ESTIMATED_TOKEN_CHAR_DIVISOR: usize = 3;
pub const DEFAULT_COMPACT_CONTEXT_WINDOW: u64 = 200_000;
pub const DEFAULT_AUTOCOMPACT_OUTPUT_RESERVE_TOKENS: u64 = 32_000;
pub const PREFLIGHT_AUTOCOMPACT_OUTPUT_RESERVE_TOKENS: u64 = 21_000;
pub const AUTOCOMPACT_OUTPUT_RESERVE_CONTEXT_WINDOW_RATIO: f64 = 0.08;
pub const AUTOCOMPACT_BUFFER_TOKENS: u64 = 13_000;
pub const DEFAULT_AUTOCOMPACT_THRESHOLD_PERCENT: u64 = 100;
pub const MAX_CONSECUTIVE_AUTOCOMPACT_FAILURES: u64 = 3;

pub const MICROCOMPACT_CLEARED_TOOL_RESULT_MESSAGE: &str = "[Old tool result content cleared]";
pub const DEFAULT_MICROCOMPACT_KEEP_RECENT_TOOL_RESULTS: usize = 5;
pub const DEFAULT_MICROCOMPACT_IDLE_THRESHOLD_MINUTES: u64 = 60;
pub const DEFAULT_MICROCOMPACT_MIN_TOKEN_SAVINGS: u64 = 256;
pub const DEFAULT_MICROCOMPACT_THRESHOLD_RATIO: f64 = 0.9;
pub const DEFAULT_MICROCOMPACT_THRESHOLD_BUFFER_TOKENS: u64 = 2_000;

pub const DEFAULT_MICROCOMPACT_COMPACTABLE_TOOLS: &[&str] = &[
    "Read",
    "Bash",
    "Grep",
    "Glob",
    "WebFetch",
    "WebSearch",
    "Edit",
    "Write",
    "ApplyPatch",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompactToolCall {
    pub id: String,
    pub name: String,
    pub input: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CompactContent {
    Text(String),
    Blocks(Vec<Value>),
}

impl CompactContent {
    pub fn to_visible_text(&self) -> String {
        match self {
            Self::Text(s) => s.clone(),
            Self::Blocks(blocks) => blocks
                .iter()
                .filter_map(|b| {
                    let obj = b.as_object()?;
                    let kind = obj.get("type").and_then(Value::as_str).unwrap_or("");
                    if kind == "reasoning" {
                        return None;
                    }
                    obj.get("text")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                })
                .collect::<Vec<_>>()
                .join("\n\n"),
        }
    }

    pub fn to_token_estimate_text(&self) -> String {
        match self {
            Self::Text(s) => s.clone(),
            Self::Blocks(blocks) => blocks
                .iter()
                .filter_map(|b| {
                    let obj = b.as_object()?;
                    obj.get("text")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                })
                .collect::<Vec<_>>()
                .join("\n\n"),
        }
    }

    pub fn has_protected_media(&self) -> bool {
        match self {
            Self::Text(_) => false,
            Self::Blocks(blocks) => blocks.iter().any(|b| {
                matches!(
                    b.as_object()
                        .and_then(|o| o.get("type"))
                        .and_then(Value::as_str),
                    Some("image" | "video" | "file")
                )
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompactModelMessage {
    pub role: String,
    pub content: CompactContent,
    #[serde(default)]
    pub tool_calls: Vec<CompactToolCall>,
    #[serde(default)]
    pub tool_call_id: Option<String>,
    #[serde(default)]
    pub tool_name: Option<String>,
    #[serde(default)]
    pub is_error: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoCompactPolicyConfig {
    pub enabled: Option<bool>,
    pub context_window: Option<u64>,
    pub max_output_tokens: Option<u64>,
    pub buffer_tokens: Option<u64>,
    pub max_consecutive_failures: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoCompactTokenSource {
    Estimate,
    ProviderUsage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoCompactReason {
    Disabled,
    NotEnoughMessages,
    CircuitBreaker,
    BelowThreshold,
    AboveThreshold,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoCompactDecision {
    pub should_compact: bool,
    pub token_count: u64,
    pub token_source: AutoCompactTokenSource,
    pub estimated_token_count: u64,
    pub threshold: u64,
    pub context_window: u64,
    pub effective_context_window: u64,
    pub max_output_tokens: Option<u64>,
    pub output_reserve_tokens: u64,
    pub threshold_percent: u64,
    pub reason: AutoCompactReason,
}

/// Groups conversation items into assistant-started rounds.
pub fn group_by_assistant_started_rounds<'a, T>(
    items: &'a [T],
    role_of: impl Fn(&T) -> &str,
    assistant_id_of: impl Fn(&T) -> Option<&str>,
) -> Vec<Vec<&'a T>> {
    let mut groups: Vec<Vec<&'a T>> = Vec::new();
    let mut current: Vec<&'a T> = Vec::new();
    let mut last_assistant_id: Option<&str> = None;

    for item in items {
        let role = role_of(item);
        let assistant_id = if role == "assistant" {
            assistant_id_of(item)
        } else {
            None
        };
        let starts_new_round = role == "assistant"
            && !current.is_empty()
            && (assistant_id.is_none() || assistant_id != last_assistant_id);

        if starts_new_round {
            groups.push(std::mem::take(&mut current));
        }
        current.push(item);

        if role == "assistant" {
            last_assistant_id = assistant_id;
        }
    }
    if !current.is_empty() {
        groups.push(current);
    }
    groups
}

fn is_context_prefix_message(msg: &CompactModelMessage) -> bool {
    msg.role == "system"
        || (msg.role == "user"
            && msg
                .content
                .to_visible_text()
                .trim_start()
                .starts_with("<system-reminder>"))
}

/// True when the non-prefix history has at least 2 assistant-started rounds and
/// at least one assistant message.
pub fn has_enough_messages_to_compact(messages: &[CompactModelMessage]) -> bool {
    let non_prefix: Vec<&CompactModelMessage> = messages
        .iter()
        .filter(|m| !is_context_prefix_message(m))
        .collect();
    let rounds = group_by_assistant_started_rounds(&non_prefix, |m| m.role.as_str(), |_| None);
    rounds.len() >= 2 && non_prefix.iter().any(|m| m.role == "assistant")
}

/// Conservative UTF-16-code-unit / 3 ceiling token estimator matching ZCode
/// `estimateMessageTokens` (including reasoning blocks and tool-call JSON args).
pub fn estimate_message_tokens(messages: &[CompactModelMessage]) -> u64 {
    messages
        .iter()
        .map(|msg| {
            let mut chars = msg.content.to_token_estimate_text().encode_utf16().count();
            for tc in &msg.tool_calls {
                let input_json = serde_json::to_string(&tc.input).unwrap_or_else(|_| "{}".into());
                chars = chars
                    .saturating_add(tc.name.encode_utf16().count())
                    .saturating_add(input_json.encode_utf16().count());
            }
            chars.div_ceil(ESTIMATED_TOKEN_CHAR_DIVISOR) as u64
        })
        .sum()
}

/// Output token reserve for auto-compaction: `min(max_output_tokens ?? 32k, max(21k, floor(window * 0.08)))`.
pub fn get_auto_compact_output_reserve_tokens(config: &AutoCompactPolicyConfig) -> u64 {
    let context_window = config.context_window.unwrap_or(DEFAULT_COMPACT_CONTEXT_WINDOW);
    let scaled = ((context_window as f64) * AUTOCOMPACT_OUTPUT_RESERVE_CONTEXT_WINDOW_RATIO)
        .floor()
        .max(0.0) as u64;
    let window_reserve = PREFLIGHT_AUTOCOMPACT_OUTPUT_RESERVE_TOKENS.max(scaled);
    let cap = config
        .max_output_tokens
        .unwrap_or(DEFAULT_AUTOCOMPACT_OUTPUT_RESERVE_TOKENS);
    cap.min(window_reserve)
}

/// Effective input context window after reserving output space.
pub fn get_effective_context_window_size(config: &AutoCompactPolicyConfig) -> u64 {
    let context_window = config.context_window.unwrap_or(DEFAULT_COMPACT_CONTEXT_WINDOW);
    let reserve = get_auto_compact_output_reserve_tokens(config).min(context_window);
    context_window.saturating_sub(reserve)
}

/// Input token threshold that triggers automatic compaction.
pub fn get_auto_compact_threshold(config: &AutoCompactPolicyConfig) -> u64 {
    let effective = get_effective_context_window_size(config);
    let buffer = config.buffer_tokens.unwrap_or(AUTOCOMPACT_BUFFER_TOKENS);
    effective.saturating_sub(buffer)
}

/// Evaluates whether auto-compaction should run now.
pub fn should_auto_compact(
    messages: &[CompactModelMessage],
    config: &AutoCompactPolicyConfig,
    consecutive_failures: u64,
    provider_usage_tokens: Option<u64>,
    has_enough_history_override: Option<bool>,
) -> AutoCompactDecision {
    let context_window = config.context_window.unwrap_or(DEFAULT_COMPACT_CONTEXT_WINDOW);
    let effective_context_window = get_effective_context_window_size(config);
    let output_reserve_tokens = get_auto_compact_output_reserve_tokens(config).min(context_window);
    let threshold = get_auto_compact_threshold(config);
    let estimated_token_count = estimate_message_tokens(messages);
    let (token_count, token_source) = match provider_usage_tokens {
        Some(n) => (n, AutoCompactTokenSource::ProviderUsage),
        None => (estimated_token_count, AutoCompactTokenSource::Estimate),
    };

    let make_decision = |should_compact: bool, reason: AutoCompactReason| AutoCompactDecision {
        should_compact,
        token_count,
        token_source,
        estimated_token_count,
        threshold,
        context_window,
        effective_context_window,
        max_output_tokens: config.max_output_tokens,
        output_reserve_tokens,
        threshold_percent: DEFAULT_AUTOCOMPACT_THRESHOLD_PERCENT,
        reason,
    };

    if config.enabled == Some(false) {
        return make_decision(false, AutoCompactReason::Disabled);
    }

    let enough = has_enough_history_override.unwrap_or_else(|| has_enough_messages_to_compact(messages));
    if !enough {
        return make_decision(false, AutoCompactReason::NotEnoughMessages);
    }

    let max_failures = config
        .max_consecutive_failures
        .unwrap_or(MAX_CONSECUTIVE_AUTOCOMPACT_FAILURES);
    if consecutive_failures >= max_failures {
        return make_decision(false, AutoCompactReason::CircuitBreaker);
    }

    if token_count < threshold {
        return make_decision(false, AutoCompactReason::BelowThreshold);
    }

    make_decision(true, AutoCompactReason::AboveThreshold)
}

// ---------------------------------------------------------------------------
// Local microcompact (ZCode `compact/microcompact.ts`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalMicrocompactPolicyConfig {
    pub enabled: Option<bool>,
    pub threshold_tokens: Option<u64>,
    pub idle_threshold_minutes: Option<u64>,
    pub keep_recent_tool_results: Option<usize>,
    pub compactable_tool_names: Option<Vec<String>>,
    pub clear_error_results: bool,
    pub min_token_savings: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MicrocompactTrigger {
    TimeBased,
    TokenPressure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MicrocompactReason {
    Disabled,
    NotTriggered,
    NoCandidates,
    NothingToClear,
    BelowMinSavings,
    Applied,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MicrocompactBoundarySummary {
    pub cleared_message_count: usize,
    pub cleared_tool_call_ids: Vec<String>,
    pub kept_tool_call_ids: Vec<String>,
    pub pre_microcompact_token_count: u64,
    pub post_microcompact_token_count: u64,
    pub tokens_saved: u64,
    pub trigger: MicrocompactTrigger,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalMicrocompactResult {
    pub estimated_token_count: u64,
    pub threshold_tokens: Option<u64>,
    pub trigger: Option<MicrocompactTrigger>,
    pub reason: MicrocompactReason,
    pub messages: Vec<CompactModelMessage>,
    pub boundary: Option<MicrocompactBoundarySummary>,
}

/// Computes the default microcompact token-pressure threshold from `auto_compact_threshold`.
pub fn build_default_microcompact_threshold(auto_compact_threshold: u64) -> u64 {
    let ratio = ((auto_compact_threshold as f64) * DEFAULT_MICROCOMPACT_THRESHOLD_RATIO).floor()
        as u64;
    let buffered = auto_compact_threshold.saturating_sub(DEFAULT_MICROCOMPACT_THRESHOLD_BUFFER_TOKENS);
    ratio.min(buffered)
}

/// Runs ZCode's deterministic local tool-result microcompaction pass.
pub fn maybe_local_microcompact_messages(
    messages: &[CompactModelMessage],
    config: &LocalMicrocompactPolicyConfig,
    last_assistant_completed_at_ms: Option<i64>,
    now_ms: Option<i64>,
) -> LocalMicrocompactResult {
    let mut cloned = messages.to_vec();
    let estimated_token_count = estimate_message_tokens(&cloned);
    let threshold_tokens = config.threshold_tokens;

    if config.enabled == Some(false) {
        return LocalMicrocompactResult {
            estimated_token_count,
            threshold_tokens,
            trigger: None,
            reason: MicrocompactReason::Disabled,
            messages: cloned,
            boundary: None,
        };
    }

    let idle_minutes = config
        .idle_threshold_minutes
        .unwrap_or(DEFAULT_MICROCOMPACT_IDLE_THRESHOLD_MINUTES);
    let trigger = if let (Some(last_ms), Some(now)) = (last_assistant_completed_at_ms, now_ms) {
        let elapsed_ms = now.saturating_sub(last_ms);
        if elapsed_ms > (idle_minutes.saturating_mul(60_000) as i64) {
            Some(MicrocompactTrigger::TimeBased)
        } else if threshold_tokens.is_some_and(|t| estimated_token_count >= t) {
            Some(MicrocompactTrigger::TokenPressure)
        } else {
            None
        }
    } else if threshold_tokens.is_some_and(|t| estimated_token_count >= t) {
        Some(MicrocompactTrigger::TokenPressure)
    } else {
        None
    };

    let Some(trigger) = trigger else {
        return LocalMicrocompactResult {
            estimated_token_count,
            threshold_tokens,
            trigger: None,
            reason: MicrocompactReason::NotTriggered,
            messages: cloned,
            boundary: None,
        };
    };

    let compactable: BTreeSet<&str> = match &config.compactable_tool_names {
        Some(list) => list.iter().map(String::as_str).collect(),
        None => DEFAULT_MICROCOMPACT_COMPACTABLE_TOOLS
            .iter()
            .copied()
            .collect(),
    };

    let mut groups: Vec<Vec<(usize, String)>> = Vec::new();
    let mut current_group: Option<Vec<(usize, String)>> = None;

    for (index, msg) in cloned.iter().enumerate() {
        if msg.role == "assistant" && !msg.tool_calls.is_empty() {
            if let Some(g) = current_group.take()
                && !g.is_empty()
            {
                groups.push(g);
            }
            current_group = Some(Vec::new());
            continue;
        }
        if msg.role != "tool" {
            continue;
        }
        let (Some(tc_id), Some(t_name)) = (msg.tool_call_id.as_deref(), msg.tool_name.as_deref())
        else {
            continue;
        };
        if !compactable.contains(t_name) {
            continue;
        }
        if msg.is_error && !config.clear_error_results {
            continue;
        }
        if msg.content.to_visible_text() == MICROCOMPACT_CLEARED_TOOL_RESULT_MESSAGE {
            continue;
        }
        if msg.content.has_protected_media() {
            continue;
        }
        match current_group.as_mut() {
            Some(g) => g.push((index, tc_id.to_string())),
            None => groups.push(vec![(index, tc_id.to_string())]),
        }
    }
    if let Some(g) = current_group
        && !g.is_empty()
    {
        groups.push(g);
    }

    if groups.is_empty() {
        return LocalMicrocompactResult {
            estimated_token_count,
            threshold_tokens,
            trigger: Some(trigger),
            reason: MicrocompactReason::NoCandidates,
            messages: cloned,
            boundary: None,
        };
    }

    let keep_count = config
        .keep_recent_tool_results
        .unwrap_or(DEFAULT_MICROCOMPACT_KEEP_RECENT_TOOL_RESULTS)
        .max(1);
    let clear_group_count = groups.len().saturating_sub(keep_count);
    if clear_group_count == 0 {
        return LocalMicrocompactResult {
            estimated_token_count,
            threshold_tokens,
            trigger: Some(trigger),
            reason: MicrocompactReason::NothingToClear,
            messages: cloned,
            boundary: None,
        };
    }

    let to_clear: Vec<(usize, String)> = groups[..clear_group_count]
        .iter()
        .flatten()
        .cloned()
        .collect();
    let to_keep: Vec<(usize, String)> = groups[clear_group_count..]
        .iter()
        .flatten()
        .cloned()
        .collect();

    for (idx, _) in &to_clear {
        if let Some(m) = cloned.get_mut(*idx) {
            m.content = CompactContent::Text(MICROCOMPACT_CLEARED_TOOL_RESULT_MESSAGE.to_string());
        }
    }

    let post_token_count = estimate_message_tokens(&cloned);
    let tokens_saved = estimated_token_count.saturating_sub(post_token_count);
    let min_savings = config
        .min_token_savings
        .unwrap_or(DEFAULT_MICROCOMPACT_MIN_TOKEN_SAVINGS);

    if tokens_saved < min_savings {
        return LocalMicrocompactResult {
            estimated_token_count,
            threshold_tokens,
            trigger: Some(trigger),
            reason: MicrocompactReason::BelowMinSavings,
            messages: messages.to_vec(),
            boundary: None,
        };
    }

    LocalMicrocompactResult {
        estimated_token_count,
        threshold_tokens,
        trigger: Some(trigger),
        reason: MicrocompactReason::Applied,
        messages: cloned,
        boundary: Some(MicrocompactBoundarySummary {
            cleared_message_count: to_clear.len(),
            cleared_tool_call_ids: to_clear.into_iter().map(|(_, id)| id).collect(),
            kept_tool_call_ids: to_keep.into_iter().map(|(_, id)| id).collect(),
            pre_microcompact_token_count: estimated_token_count,
            post_microcompact_token_count: post_token_count,
            tokens_saved,
            trigger,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn text_msg(role: &str, text: &str) -> CompactModelMessage {
        CompactModelMessage {
            role: role.into(),
            content: CompactContent::Text(text.into()),
            tool_calls: Vec::new(),
            tool_call_id: None,
            tool_name: None,
            is_error: false,
        }
    }

    #[test]
    fn context_window_reserve_and_threshold_match_zcode() {
        let cfg_200k = AutoCompactPolicyConfig::default();
        // 200k * 0.08 = 16k < 21k floor => reserve 21k; effective = 179k; threshold = 166k
        assert_eq!(get_auto_compact_output_reserve_tokens(&cfg_200k), 21_000);
        assert_eq!(get_effective_context_window_size(&cfg_200k), 179_000);
        assert_eq!(get_auto_compact_threshold(&cfg_200k), 166_000);

        // 1M window with 64k max_output: 1M * 0.08 = 80k, capped by max_output_tokens=64k => 64k
        let cfg_1m = AutoCompactPolicyConfig {
            context_window: Some(1_000_000),
            max_output_tokens: Some(64_000),
            ..Default::default()
        };
        assert_eq!(get_auto_compact_output_reserve_tokens(&cfg_1m), 64_000);
        assert_eq!(get_effective_context_window_size(&cfg_1m), 936_000);
        assert_eq!(get_auto_compact_threshold(&cfg_1m), 923_000);

        assert_eq!(build_default_microcompact_threshold(166_000), 149_400);
    }

    #[test]
    fn should_auto_compact_handles_circuit_breaker_and_rounds() {
        let msgs = vec![
            text_msg("user", "hi"),
            text_msg("assistant", "hello"),
            text_msg("user", "fix bug"),
            text_msg("assistant", "done"),
        ];
        assert!(has_enough_messages_to_compact(&msgs));

        let cfg = AutoCompactPolicyConfig::default();
        let d_below = should_auto_compact(&msgs, &cfg, 0, Some(50_000), None);
        assert!(!d_below.should_compact);
        assert_eq!(d_below.reason, AutoCompactReason::BelowThreshold);

        let d_above = should_auto_compact(&msgs, &cfg, 0, Some(170_000), None);
        assert!(d_above.should_compact);
        assert_eq!(d_above.reason, AutoCompactReason::AboveThreshold);

        let d_breaker = should_auto_compact(&msgs, &cfg, 3, Some(190_000), None);
        assert!(!d_breaker.should_compact);
        assert_eq!(d_breaker.reason, AutoCompactReason::CircuitBreaker);
    }

    #[test]
    fn microcompact_clears_old_tool_results_and_protects_media_and_errors() {
        let big = "x".repeat(2000);
        let msgs = vec![
            CompactModelMessage {
                role: "assistant".into(),
                content: CompactContent::Text(String::new()),
                tool_calls: vec![CompactToolCall {
                    id: "c1".into(),
                    name: "Read".into(),
                    input: json!({"path": "a.rs"}),
                }],
                tool_call_id: None,
                tool_name: None,
                is_error: false,
            },
            CompactModelMessage {
                role: "tool".into(),
                content: CompactContent::Text(big.clone()),
                tool_calls: Vec::new(),
                tool_call_id: Some("c1".into()),
                tool_name: Some("Read".into()),
                is_error: false,
            },
            // Error result must be protected by default
            CompactModelMessage {
                role: "tool".into(),
                content: CompactContent::Text(big.clone()),
                tool_calls: Vec::new(),
                tool_call_id: Some("c_err".into()),
                tool_name: Some("Bash".into()),
                is_error: true,
            },
            // Media result must be protected
            CompactModelMessage {
                role: "tool".into(),
                content: CompactContent::Blocks(vec![json!({"type": "image", "data": "abc"})]),
                tool_calls: Vec::new(),
                tool_call_id: Some("c_img".into()),
                tool_name: Some("Read".into()),
                is_error: false,
            },
            CompactModelMessage {
                role: "assistant".into(),
                content: CompactContent::Text(String::new()),
                tool_calls: vec![CompactToolCall {
                    id: "c2".into(),
                    name: "Read".into(),
                    input: json!({"path": "b.rs"}),
                }],
                tool_call_id: None,
                tool_name: None,
                is_error: false,
            },
            CompactModelMessage {
                role: "tool".into(),
                content: CompactContent::Text(big),
                tool_calls: Vec::new(),
                tool_call_id: Some("c2".into()),
                tool_name: Some("Read".into()),
                is_error: false,
            },
        ];

        let cfg = LocalMicrocompactPolicyConfig {
            keep_recent_tool_results: Some(1),
            threshold_tokens: Some(100),
            min_token_savings: Some(100),
            ..Default::default()
        };
        let res = maybe_local_microcompact_messages(&msgs, &cfg, None, None);
        assert_eq!(res.reason, MicrocompactReason::Applied);
        let Some(boundary) = res.boundary.as_ref() else {
            panic!("boundary");
        };
        assert_eq!(boundary.cleared_tool_call_ids, vec!["c1"]);
        assert_eq!(boundary.kept_tool_call_ids, vec!["c2"]);
        assert_eq!(
            res.messages[1].content.to_visible_text(),
            MICROCOMPACT_CLEARED_TOOL_RESULT_MESSAGE
        );
        // Error & image preserved intact
        assert!(res.messages[2].content.to_visible_text().starts_with("xxx"));
        assert!(res.messages[3].content.has_protected_media());
    }
}
