//! Two-phase KV-cache-preserving context compaction (ported from opencode architecture).
//!
//! - Phase 1 (model-free): prunes historical `ToolResult` blocks older than `KEEP_TOKENS`
//!   using `ac_tools::prune_historical_tool_result`.
//! - Phase 2 (summary + 5-level shrink): summarizes older turns while preserving the recent
//!   tail (`KEEP_TOKENS = 15_000`) and shrinking the summarizer input across
//!   `[1.0, 0.85, 0.7, 0.5, 0.35]` (`SHRINK_STEPS`) on overflow without EVER splitting
//!   `tool_use` / `tool_result` pairs.

use std::collections::HashSet;
use std::future::Future;

use ac_ported_economizer::approx_tokens;
use ac_providers::{CanonicalContentBlock, CanonicalMessage, CanonicalRole, ProviderError};
use ac_tools::prune_historical_tool_result;

pub const KEEP_TOKENS: u64 = 15_000;
pub const RESERVE_SHARE: f64 = 0.15;
pub const RESERVE_MIN: u64 = 16_000;
pub const SHRINK_STEPS: [f64; 4] = [0.85, 0.7, 0.5, 0.35];

#[derive(Debug, Clone)]
pub struct CompactionConfig {
    pub context_window: u64,
    pub keep_tokens: u64,
    pub reserve_share: f64,
    pub reserve_min: u64,
}

impl CompactionConfig {
    pub fn for_window(context_window: u64) -> Self {
        Self {
            context_window,
            keep_tokens: KEEP_TOKENS,
            reserve_share: RESERVE_SHARE,
            reserve_min: RESERVE_MIN,
        }
    }

    pub fn reserve_tokens(&self) -> u64 {
        compute_reserve_tokens(self.context_window, self.reserve_share, self.reserve_min)
    }

    pub fn trigger_threshold(&self) -> u64 {
        self.context_window.saturating_sub(self.reserve_tokens())
    }
}

pub fn compute_reserve_tokens(context_window: u64, reserve_share: f64, reserve_min: u64) -> u64 {
    let share = ((context_window as f64) * reserve_share).round() as u64;
    share.max(reserve_min)
}

pub fn estimate_block_tokens(block: &CanonicalContentBlock) -> u64 {
    match block {
        CanonicalContentBlock::Text(t) => approx_tokens(t),
        CanonicalContentBlock::Reasoning { text, .. } => approx_tokens(text),
        CanonicalContentBlock::ImageBase64 { data_b64, .. } => (data_b64.len() as u64 / 64).max(256),
        CanonicalContentBlock::ToolCall { name, arguments, .. } => {
            approx_tokens(name) + approx_tokens(arguments) + 12
        }
        CanonicalContentBlock::ToolResult { content, .. } => approx_tokens(content) + 12,
    }
}

pub fn estimate_message_tokens(msg: &CanonicalMessage) -> u64 {
    let blocks: u64 = msg.blocks.iter().map(estimate_block_tokens).sum();
    blocks.saturating_add(8)
}

pub fn estimate_conversation_tokens(system_prompt: &str, messages: &[CanonicalMessage]) -> u64 {
    let sys = if system_prompt.is_empty() {
        0
    } else {
        approx_tokens(system_prompt)
    };
    let msgs: u64 = messages.iter().map(estimate_message_tokens).sum();
    sys.saturating_add(msgs)
}

pub fn needs_compaction(
    system_prompt: &str,
    messages: &[CanonicalMessage],
    cfg: &CompactionConfig,
) -> bool {
    estimate_conversation_tokens(system_prompt, messages) >= cfg.trigger_threshold()
}

fn has_tool_calls(msg: &CanonicalMessage) -> bool {
    msg.role == CanonicalRole::Assistant
        && msg
            .blocks
            .iter()
            .any(|b| matches!(b, CanonicalContentBlock::ToolCall { .. }))
}

fn has_tool_results(msg: &CanonicalMessage) -> bool {
    msg.role == CanonicalRole::User
        && msg
            .blocks
            .iter()
            .any(|b| matches!(b, CanonicalContentBlock::ToolResult { .. }))
}

/// Returns true iff `split_idx` can safely partition `messages[..split_idx]` and `messages[split_idx..]`
/// without separating an Assistant `ToolCall` from its matching User `ToolResult`.
pub fn is_safe_split_boundary(messages: &[CanonicalMessage], split_idx: usize) -> bool {
    if split_idx == 0 || split_idx >= messages.len() {
        return true;
    }
    if has_tool_results(&messages[split_idx]) {
        return false;
    }
    if has_tool_calls(&messages[split_idx - 1]) {
        return false;
    }
    true
}

/// Groups contiguous message indices into atomic ranges so `tool_use`/`tool_result`
/// pairs are always kept together.
pub fn atomic_message_groups(messages: &[CanonicalMessage]) -> Vec<(usize, usize)> {
    let mut groups = Vec::new();
    let mut i = 0usize;
    while i < messages.len() {
        let start = i;
        i += 1;
        while i < messages.len() && !is_safe_split_boundary(messages, i) {
            i += 1;
        }
        groups.push((start, i));
    }
    groups
}

/// Verifies that every `ToolCall` has a following matching `ToolResult` and no orphan `ToolResult` exists.
pub fn verify_tool_pairs_intact(messages: &[CanonicalMessage]) -> bool {
    let mut pending_calls: HashSet<String> = HashSet::new();

    for msg in messages {
        if !pending_calls.is_empty() {
            if msg.role != CanonicalRole::User {
                return false;
            }
            let mut resolved = HashSet::new();
            for b in &msg.blocks {
                if let CanonicalContentBlock::ToolResult { tool_use_id, .. } = b {
                    if !pending_calls.contains(tool_use_id) {
                        return false;
                    }
                    resolved.insert(tool_use_id.clone());
                }
            }
            if resolved.len() != pending_calls.len() {
                return false;
            }
            pending_calls.clear();
            continue;
        }

        // No pending calls: user messages must not contain orphan ToolResult blocks
        if msg.role == CanonicalRole::User && has_tool_results(msg) {
            return false;
        }

        if msg.role == CanonicalRole::Assistant {
            for b in &msg.blocks {
                if let CanonicalContentBlock::ToolCall { id, .. } = b {
                    pending_calls.insert(id.clone());
                }
            }
        }
    }

    pending_calls.is_empty()
}

/// Finds the largest safe split index `split_idx` such that `messages[split_idx..]`
/// fits within `keep_tokens` (always keeping at least the last atomic group when non-empty).
pub fn find_recent_tail_split(messages: &[CanonicalMessage], keep_tokens: u64) -> usize {
    if messages.is_empty() {
        return 0;
    }
    let groups = atomic_message_groups(messages);
    let mut kept_tokens = 0u64;
    let mut keep_from_group = groups.len();

    for (g_idx, &(start, end)) in groups.iter().enumerate().rev() {
        let group_tokens: u64 = messages[start..end]
            .iter()
            .map(estimate_message_tokens)
            .sum();
        if keep_from_group == groups.len() || kept_tokens.saturating_add(group_tokens) <= keep_tokens {
            kept_tokens = kept_tokens.saturating_add(group_tokens);
            keep_from_group = g_idx;
        } else {
            break;
        }
    }

    if keep_from_group >= groups.len() {
        messages.len()
    } else {
        groups[keep_from_group].0
    }
}

#[derive(Debug, Clone)]
pub struct Phase1Outcome {
    pub pruned_blocks: usize,
    pub chars_saved: usize,
    pub tokens_before: u64,
    pub tokens_after: u64,
}

/// Phase 1 (model-free): prunes large historical `ToolResult` payloads older than `keep_tokens`.
pub fn phase1_prune_tool_results(
    system_prompt: &str,
    messages: &mut [CanonicalMessage],
    keep_tokens: u64,
) -> Phase1Outcome {
    let tokens_before = estimate_conversation_tokens(system_prompt, messages);
    let protected_start = find_recent_tail_split(messages, keep_tokens);

    let mut pruned_blocks = 0usize;
    let mut chars_saved = 0usize;

    for msg in &mut messages[..protected_start] {
        for block in &mut msg.blocks {
            if let CanonicalContentBlock::ToolResult { content, .. } = block {
                if let Some((pruned, saved)) = prune_historical_tool_result(content) {
                    *content = pruned;
                    pruned_blocks += 1;
                    chars_saved = chars_saved.saturating_add(saved);
                }
            }
        }
    }

    let tokens_after = estimate_conversation_tokens(system_prompt, messages);
    Phase1Outcome {
        pruned_blocks,
        chars_saved,
        tokens_before,
        tokens_after,
    }
}

#[derive(Debug, Clone)]
pub struct CompactionOutcome {
    pub compacted: bool,
    pub tokens_before: u64,
    pub tokens_after: u64,
    pub phase1_pruned_blocks: usize,
    pub shrink_level_used: usize,
    pub shrink_factor_used: f64,
    pub summary_preview: String,
    pub messages: Vec<CanonicalMessage>,
}

fn render_messages_for_summary(messages: &[CanonicalMessage]) -> String {
    let mut out = String::new();
    for msg in messages {
        let role = match msg.role {
            CanonicalRole::System => "SYSTEM",
            CanonicalRole::User => "USER",
            CanonicalRole::Assistant => "ASSISTANT",
        };
        out.push_str(&format!("[{role}]\n"));
        for block in &msg.blocks {
            match block {
                CanonicalContentBlock::Text(t) => {
                    out.push_str(t);
                    out.push('\n');
                }
                CanonicalContentBlock::Reasoning { text, .. } => {
                    let preview: String = text.chars().take(400).collect();
                    out.push_str(&format!("<reasoning>{preview}</reasoning>\n"));
                }
                CanonicalContentBlock::ImageBase64 { media_type, .. } => {
                    out.push_str(&format!("[image: {media_type}]\n"));
                }
                CanonicalContentBlock::ToolCall { id, name, arguments } => {
                    let arg_preview: String = arguments.chars().take(400).collect();
                    out.push_str(&format!("tool_call({id}, {name}): {arg_preview}\n"));
                }
                CanonicalContentBlock::ToolResult {
                    tool_use_id,
                    content,
                    is_error,
                } => {
                    let body_preview: String = content.chars().take(800).collect();
                    out.push_str(&format!(
                        "tool_result({tool_use_id}, err={is_error}): {body_preview}\n"
                    ));
                }
            }
        }
        out.push('\n');
    }
    out
}

/// Drops oldest atomic groups from `older` until its estimated token count fits `token_budget`.
fn slice_older_for_budget(older: &[CanonicalMessage], token_budget: u64) -> &[CanonicalMessage] {
    if older.is_empty() {
        return older;
    }
    let groups = atomic_message_groups(older);
    let mut kept = 0u64;
    let mut start_group = groups.len();
    for (g_idx, &(s, e)) in groups.iter().enumerate().rev() {
        let gt: u64 = older[s..e].iter().map(estimate_message_tokens).sum();
        if start_group == groups.len() || kept.saturating_add(gt) <= token_budget {
            kept = kept.saturating_add(gt);
            start_group = g_idx;
        } else {
            break;
        }
    }
    let start_idx = groups.get(start_group).map(|g| g.0).unwrap_or(older.len());
    &older[start_idx..]
}

/// Deterministic extractive fallback if LLM summarization fails at all 5 shrink levels.
pub fn fallback_extractive_summary(older: &[CanonicalMessage]) -> String {
    let mut lines = Vec::new();
    for msg in older {
        for block in &msg.blocks {
            match block {
                CanonicalContentBlock::Text(t) if !t.trim().is_empty() => {
                    let first_line: String = t.trim().lines().next().unwrap_or("").chars().take(160).collect();
                    if !first_line.is_empty() {
                        let prefix = match msg.role {
                            CanonicalRole::User => "User",
                            CanonicalRole::Assistant => "Assistant",
                            CanonicalRole::System => "System",
                        };
                        lines.push(format!("- {prefix}: {first_line}"));
                    }
                }
                CanonicalContentBlock::ToolCall { name, .. } => {
                    lines.push(format!("- Tool invoked: {name}"));
                }
                _ => {}
            }
        }
    }
    if lines.len() > 24 {
        let keep_head = 8;
        let keep_tail = 16;
        let omitted = lines.len() - keep_head - keep_tail;
        let mut condensed = Vec::with_capacity(keep_head + keep_tail + 1);
        condensed.extend_from_slice(&lines[..keep_head]);
        condensed.push(format!("- [... {omitted} earlier actions condensed ...]"));
        condensed.extend_from_slice(&lines[lines.len() - keep_tail..]);
        lines = condensed;
    }
    format!(
        "Condensed conversation history ({} earlier messages):\n{}",
        older.len(),
        lines.join("\n")
    )
}

/// Runs 2-phase compaction:
/// 1. Phase 1 model-free pruning of historical `ToolResult` blocks.
/// 2. Phase 2 KV-cache-preserving summary with 5-level shrink (`[1.0, 0.85, 0.7, 0.5, 0.35]`).
pub async fn compact_history<F, Fut>(
    system_prompt: &str,
    mut messages: Vec<CanonicalMessage>,
    cfg: &CompactionConfig,
    force: bool,
    mut summarize_fn: F,
) -> CompactionOutcome
where
    F: FnMut(String, usize, f64) -> Fut,
    Fut: Future<Output = Result<String, ProviderError>>,
{
    let initial_tokens = estimate_conversation_tokens(system_prompt, &messages);

    // Phase 1: model-free tool result pruning
    let p1 = phase1_prune_tool_results(system_prompt, &mut messages, cfg.keep_tokens);

    if !force && p1.tokens_after < cfg.trigger_threshold() {
        return CompactionOutcome {
            compacted: p1.pruned_blocks > 0,
            tokens_before: initial_tokens,
            tokens_after: p1.tokens_after,
            phase1_pruned_blocks: p1.pruned_blocks,
            shrink_level_used: 0,
            shrink_factor_used: 1.0,
            summary_preview: if p1.pruned_blocks > 0 {
                format!("Phase 1 pruned {} historical tool outputs", p1.pruned_blocks)
            } else {
                String::new()
            },
            messages,
        };
    }

    let split_idx = find_recent_tail_split(&messages, cfg.keep_tokens);
    if split_idx == 0 {
        // Nothing older than the protected recent tail can be compacted without breaking invariants
        let after = estimate_conversation_tokens(system_prompt, &messages);
        return CompactionOutcome {
            compacted: p1.pruned_blocks > 0,
            tokens_before: initial_tokens,
            tokens_after: after,
            phase1_pruned_blocks: p1.pruned_blocks,
            shrink_level_used: 0,
            shrink_factor_used: 1.0,
            summary_preview: String::new(),
            messages,
        };
    }

    let older = &messages[..split_idx];
    let recent = &messages[split_idx..];

    let older_tokens: u64 = older.iter().map(estimate_message_tokens).sum();
    let shrink_factors: [f64; 5] = [
        1.0,
        SHRINK_STEPS[0],
        SHRINK_STEPS[1],
        SHRINK_STEPS[2],
        SHRINK_STEPS[3],
    ];

    let mut summary_text: Option<String> = None;
    let mut used_level = 0usize;
    let mut used_factor = 1.0f64;

    for (level, &factor) in shrink_factors.iter().enumerate() {
        let budget = ((older_tokens as f64) * factor).round().max(128.0) as u64;
        let slice = if level == 0 {
            older
        } else {
            slice_older_for_budget(older, budget)
        };
        let transcript = render_messages_for_summary(slice);
        let prompt = format!(
            "Summarize the following earlier coding session accurately. Preserve file paths, \
             decisions, failing errors, completed edits, and pending tasks. Be concise.\n\n{transcript}"
        );

        match summarize_fn(prompt, level, factor).await {
            Ok(s) if !s.trim().is_empty() => {
                summary_text = Some(s.trim().to_string());
                used_level = level;
                used_factor = factor;
                break;
            }
            Err(ProviderError::ContextWindowExceeded(_)) => {
                used_level = level;
                used_factor = factor;
                continue;
            }
            Ok(_) | Err(_) => {
                used_level = level;
                used_factor = factor;
                break;
            }
        }
    }

    let summary = summary_text.unwrap_or_else(|| fallback_extractive_summary(older));
    let summary_preview: String = summary.chars().take(240).collect();

    // KV-cache-preserving layout: system prompt + tools remain untouched; summary replaces older turns
    let mut compacted_msgs = Vec::with_capacity(recent.len() + 1);
    compacted_msgs.push(CanonicalMessage {
        role: CanonicalRole::User,
        blocks: vec![CanonicalContentBlock::Text(format!(
            "<compaction_summary>\n{summary}\n</compaction_summary>"
        ))],
    });
    compacted_msgs.extend_from_slice(recent);

    // Guarantee invariant: if recent[0] is also User, merge safely ONLY if recent[0] has no ToolResult
    // (find_recent_tail_split already guarantees recent[0] has no ToolResult!)
    debug_assert!(verify_tool_pairs_intact(&compacted_msgs));

    let tokens_after = estimate_conversation_tokens(system_prompt, &compacted_msgs);
    CompactionOutcome {
        compacted: true,
        tokens_before: initial_tokens,
        tokens_after,
        phase1_pruned_blocks: p1.pruned_blocks,
        shrink_level_used: used_level,
        shrink_factor_used: used_factor,
        summary_preview,
        messages: compacted_msgs,
    }
}
