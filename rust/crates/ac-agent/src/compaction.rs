//! Two-phase KV-cache-preserving context compaction (ported from opencode architecture).
//!
//! - Phase 1 (model-free): prunes historical `ToolResult` blocks older than `KEEP_TOKENS`
//!   using `ac_tools::prune_historical_tool_result`.
//! - Phase 2 (summary + 5-level shrink): summarizes older turns while preserving the recent
//!   tail (`KEEP_TOKENS = 15_000`) and shrinking the summarizer input across
//!   `[1.0, 0.85, 0.7, 0.5, 0.35]` (`SHRINK_STEPS`) on overflow without EVER splitting
//!   `tool_use` / `tool_result` pairs.

use std::collections::{BTreeMap, HashSet};
use std::future::Future;

use ac_ported_deepseek::output_retention::{
    describe_omitted, truncate_without_splitting_surrogate_pair, ItemRetainer,
};
use ac_ported_economizer::approx_tokens;
use ac_ported_opencode::context_usage::{estimate_tokens as opencode_estimate_tokens, BucketId};
pub use ac_ported_zcode::gated::compact_policy::{
    AutoCompactDecision, AutoCompactPolicyConfig, AutoCompactReason,
    MAX_CONSECUTIVE_AUTOCOMPACT_FAILURES,
};
use ac_ported_zcode::gated::compact_policy::{
    self, CompactContent, CompactModelMessage, CompactToolCall,
};
use ac_providers::{CanonicalContentBlock, CanonicalMessage, CanonicalRole, ProviderError};
use ac_tools::prune_historical_tool_result;

use crate::ported_engines::{
    classify_tool_for_context_usage, format_tokens_hud, retain_head_tail_utf8,
};

pub const KEEP_TOKENS: u64 = 15_000;
pub const RESERVE_SHARE: f64 = 0.15;
pub const RESERVE_MIN: u64 = 16_000;
pub const SHRINK_STEPS: [f64; 4] = [0.85, 0.7, 0.5, 0.35];
pub const DEFAULT_KEEP_RECENT_IMAGES: usize = 2;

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

/// Computes ZCode's 1M-window-aware output reserve (`min(max_output ?? 32k, max(21k, floor(window * 0.08)))`)
/// via `ac_ported_zcode::gated::compact_policy::get_auto_compact_output_reserve_tokens`.
pub fn compute_scaled_reserve_tokens(context_window: u64, max_output_tokens: Option<u64>) -> u64 {
    let policy_cfg = AutoCompactPolicyConfig {
        enabled: Some(true),
        context_window: Some(context_window),
        max_output_tokens,
        ..Default::default()
    };
    compact_policy::get_auto_compact_output_reserve_tokens(&policy_cfg)
}

fn to_compact_model_messages(messages: &[CanonicalMessage]) -> Vec<CompactModelMessage> {
    let mut out = Vec::with_capacity(messages.len());
    for msg in messages {
        let role = match msg.role {
            CanonicalRole::System => "system",
            CanonicalRole::User => "user",
            CanonicalRole::Assistant => "assistant",
        };
        let mut texts = Vec::new();
        let mut tool_calls = Vec::new();
        let mut tool_results: Vec<(String, String, bool)> = Vec::new();
        let mut has_image = false;

        for block in &msg.blocks {
            match block {
                CanonicalContentBlock::Text(t) => texts.push(t.clone()),
                CanonicalContentBlock::Reasoning { text, .. } => texts.push(text.clone()),
                CanonicalContentBlock::ImageBase64 { .. } => has_image = true,
                CanonicalContentBlock::ToolCall {
                    id,
                    name,
                    arguments,
                } => {
                    let input = serde_json::from_str(arguments)
                        .unwrap_or_else(|_| serde_json::json!({ "raw": arguments }));
                    tool_calls.push(CompactToolCall {
                        id: id.clone(),
                        name: name.clone(),
                        input,
                    });
                }
                CanonicalContentBlock::ToolResult {
                    tool_use_id,
                    content,
                    is_error,
                } => {
                    tool_results.push((tool_use_id.clone(), content.clone(), *is_error));
                }
            }
        }

        if !texts.is_empty() || !tool_calls.is_empty() || has_image {
            let content = if has_image {
                let mut blocks: Vec<serde_json::Value> = texts
                    .into_iter()
                    .map(|t| serde_json::json!({ "type": "text", "text": t }))
                    .collect();
                blocks.push(serde_json::json!({ "type": "image" }));
                CompactContent::Blocks(blocks)
            } else {
                CompactContent::Text(texts.join("\n"))
            };
            out.push(CompactModelMessage {
                role: role.to_string(),
                content,
                tool_calls,
                tool_call_id: None,
                tool_name: None,
                is_error: false,
            });
        }

        for (tc_id, content, is_error) in tool_results {
            out.push(CompactModelMessage {
                role: "tool".to_string(),
                content: CompactContent::Text(content),
                tool_calls: Vec::new(),
                tool_call_id: Some(tc_id),
                tool_name: Some("tool".to_string()),
                is_error,
            });
        }
    }
    out
}

/// Evaluates ZCode's auto-compaction policy (1M-window 8%/21K output reserve scaling,
/// 13K buffer, minimum-round guard, and 3-failure circuit breaker) via
/// `ac_ported_zcode::gated::compact_policy::should_auto_compact`.
pub fn zcode_auto_compact_decision(
    messages: &[CanonicalMessage],
    cfg: &CompactionConfig,
    max_output_tokens: Option<u64>,
    consecutive_failures: u64,
    provider_usage_tokens: Option<u64>,
) -> AutoCompactDecision {
    let compact_msgs = to_compact_model_messages(messages);
    let policy_cfg = AutoCompactPolicyConfig {
        enabled: Some(true),
        context_window: Some(cfg.context_window),
        max_output_tokens,
        buffer_tokens: None,
        max_consecutive_failures: Some(MAX_CONSECUTIVE_AUTOCOMPACT_FAILURES),
    };
    compact_policy::should_auto_compact(
        &compact_msgs,
        &policy_cfg,
        consecutive_failures,
        provider_usage_tokens,
        None,
    )
}

fn bucket_name(bucket: BucketId) -> &'static str {
    match bucket {
        BucketId::Baseline => "baseline",
        BucketId::CmCatalog => "cm_catalog",
        BucketId::Mcp => "mcp",
        BucketId::Skills => "skills",
        BucketId::AgentsLocal => "agents_local",
        BucketId::AgentsGlobal => "agents_global",
        BucketId::Files => "files",
        BucketId::Shell => "shell",
        BucketId::Agents => "agents",
        BucketId::Codemode => "codemode",
        BucketId::Notices => "notices",
    }
}

/// Classifies conversation token usage across OpenCode `context_usage::BucketId` categories
/// (`baseline`, `files`, `shell`, `skills`, `agents`, `mcp`, `codemode`, `notices`).
pub fn classify_conversation_usage(
    system_prompt: &str,
    messages: &[CanonicalMessage],
) -> BTreeMap<String, usize> {
    let mut buckets: BTreeMap<String, usize> = BTreeMap::new();
    let mut tool_buckets: BTreeMap<String, BucketId> = BTreeMap::new();

    if !system_prompt.is_empty() {
        let est = opencode_estimate_tokens(system_prompt.chars().count(), 4.0);
        *buckets.entry("baseline".to_string()).or_insert(0) += est;
    }

    for msg in messages {
        for block in &msg.blocks {
            match block {
                CanonicalContentBlock::Text(t) => {
                    let bucket = if t.contains("<hook_context>")
                        || t.contains("<compaction_summary>")
                        || t.contains("<mcp_health_notice>")
                    {
                        BucketId::Notices
                    } else if t.contains("<skill_content") {
                        BucketId::Skills
                    } else {
                        BucketId::Baseline
                    };
                    let est = opencode_estimate_tokens(t.chars().count(), 4.0);
                    *buckets.entry(bucket_name(bucket).to_string()).or_insert(0) += est;
                }
                CanonicalContentBlock::Reasoning { text, .. } => {
                    let est = opencode_estimate_tokens(text.chars().count(), 4.0);
                    *buckets.entry("baseline".to_string()).or_insert(0) += est;
                }
                CanonicalContentBlock::ImageBase64 { data_b64, .. } => {
                    let est = (data_b64.len() / 64).max(256);
                    *buckets.entry("files".to_string()).or_insert(0) += est;
                }
                CanonicalContentBlock::ToolCall {
                    id,
                    name,
                    arguments,
                } => {
                    let bucket = if name.starts_with("mcp__") {
                        BucketId::Mcp
                    } else {
                        let parsed = serde_json::from_str::<serde_json::Value>(arguments).ok();
                        classify_tool_for_context_usage(name, parsed.as_ref(), None).cat
                    };
                    tool_buckets.insert(id.clone(), bucket);
                    let chars = name.chars().count() + arguments.chars().count();
                    let est = opencode_estimate_tokens(chars, 3.5);
                    *buckets.entry(bucket_name(bucket).to_string()).or_insert(0) += est;
                }
                CanonicalContentBlock::ToolResult {
                    tool_use_id,
                    content,
                    ..
                } => {
                    let bucket = tool_buckets
                        .get(tool_use_id)
                        .copied()
                        .unwrap_or(BucketId::Codemode);
                    let est = opencode_estimate_tokens(content.chars().count(), 3.5);
                    *buckets.entry(bucket_name(bucket).to_string()).or_insert(0) += est;
                }
            }
        }
    }

    buckets
}

/// Formats a compact HUD line of bucketed token usage using OpenCode `context_usage`
/// and TokenEconomizer `accounting::fmt_tokens`.
pub fn format_context_usage_hud(
    system_prompt: &str,
    messages: &[CanonicalMessage],
    context_window: u64,
) -> String {
    let buckets = classify_conversation_usage(system_prompt, messages);
    let total: u64 = buckets.values().map(|&v| v as u64).sum();
    let parts: Vec<String> = buckets
        .iter()
        .filter(|(_, v)| **v > 0)
        .map(|(k, v)| format!("{k}={}", format_tokens_hud(Some(*v as u64))))
        .collect();
    let breakdown = if parts.is_empty() {
        "empty".to_string()
    } else {
        parts.join(", ")
    };
    format!(
        "Context HUD: {}/{} [{}]",
        format_tokens_hud(Some(total)),
        format_tokens_hud(Some(context_window)),
        breakdown
    )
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
    if messages.is_empty() {
        return false;
    }
    estimate_conversation_tokens(system_prompt, messages) >= cfg.trigger_threshold()
}

/// Verifies that non-system messages strictly alternate between `User` and `Assistant`
/// (and begin with `User` when non-empty), matching Anthropic Messages wire rules.
pub fn verify_alternating_roles(messages: &[CanonicalMessage]) -> bool {
    let mut prev_role: Option<CanonicalRole> = None;
    for msg in messages {
        if msg.role == CanonicalRole::System {
            continue;
        }
        if prev_role.is_none() && msg.role != CanonicalRole::User {
            return false;
        }
        if prev_role == Some(msg.role) {
            return false;
        }
        prev_role = Some(msg.role);
    }
    true
}

fn coalesce_adjacent_roles(messages: Vec<CanonicalMessage>) -> Vec<CanonicalMessage> {
    let mut out: Vec<CanonicalMessage> = Vec::with_capacity(messages.len());
    for msg in messages {
        if msg.blocks.is_empty() {
            continue;
        }
        if let Some(last) = out.last_mut() {
            if last.role == msg.role {
                last.blocks.extend(msg.blocks);
                if last.role == CanonicalRole::User {
                    last.blocks.sort_by_key(|b| {
                        if matches!(b, CanonicalContentBlock::ToolResult { .. }) {
                            0u8
                        } else {
                            1u8
                        }
                    });
                }
                continue;
            }
        }
        out.push(msg);
    }
    out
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

/// Offloads oldest `CanonicalContentBlock::ImageBase64` blocks in multi-image sessions
/// via `ac_ported_deepseek::image_offload` (`select_oldest_offload_targets` + `project_image_offload`),
/// retaining at most `keep_recent_images` newest image blocks in full resolution.
/// Returns the number of image blocks offloaded.
pub fn offload_oldest_images_in_history(
    messages: &mut [CanonicalMessage],
    keep_recent_images: usize,
) -> usize {
    let mut total_images = 0usize;
    let mut events = Vec::with_capacity(messages.len());
    let mut nodes = Vec::with_capacity(messages.len());
    let mut source_seqs = Vec::new();

    for (idx, msg) in messages.iter().enumerate() {
        let mut content_blocks = Vec::new();
        let mut msg_images = 0usize;
        for blk in &msg.blocks {
            match blk {
                CanonicalContentBlock::ImageBase64 { media_type, .. } => {
                    msg_images += 1;
                    total_images += 1;
                    content_blocks.push(serde_json::json!({
                        "type": "image",
                        "mediaType": media_type
                    }));
                }
                CanonicalContentBlock::Text(t) => {
                    content_blocks.push(serde_json::json!({
                        "type": "text",
                        "text": t
                    }));
                }
                _ => {}
            }
        }
        nodes.push(serde_json::json!(idx));
        let is_user_or_tool = msg.role == CanonicalRole::User;
        if is_user_or_tool {
            let etype = if has_tool_results(msg) {
                "tool/result"
            } else {
                "user/message"
            };
            let data = if etype == "user/message" {
                serde_json::json!({ "id": format!("m-{idx}"), "content": content_blocks })
            } else {
                serde_json::json!({ "message": { "id": format!("m-{idx}"), "content": content_blocks } })
            };
            events.push(serde_json::json!({
                "type": etype,
                "seq": idx,
                "data": data,
            }));
            if msg_images > 0 {
                source_seqs.push(idx as f64);
            }
        } else {
            events.push(serde_json::json!({
                "type": "assistant/message",
                "seq": idx,
                "data": { "message": { "id": format!("m-{idx}"), "content": content_blocks } }
            }));
        }
    }

    if total_images <= keep_recent_images {
        return 0;
    }
    let to_offload = total_images - keep_recent_images;
    let ctx = serde_json::json!({
        "nodes": nodes,
        "baseSeq": 0,
        "events": events,
        "messages": [],
    });
    let Ok(targets) = ac_ported_deepseek::image_offload::select_oldest_offload_targets(
        ctx.clone(),
        source_seqs,
        to_offload as f64,
    ) else {
        return 0;
    };
    if targets.is_empty() {
        return 0;
    }
    let Ok(projected) = ac_ported_deepseek::image_offload::project_image_offload(
        serde_json::json!({ "targets": targets }),
        ctx,
    ) else {
        return 0;
    };

    let mut offloaded_count = 0usize;
    for entry in projected {
        let Some(seq) = entry.get("seq").and_then(serde_json::Value::as_u64) else {
            continue;
        };
        let Some(proj_blocks) = entry
            .pointer("/message/content")
            .and_then(serde_json::Value::as_array)
        else {
            continue;
        };
        let offloaded_img_indices: HashSet<usize> = proj_blocks
            .iter()
            .filter(|b| b.get("type").and_then(serde_json::Value::as_str) == Some("image"))
            .enumerate()
            .filter_map(|(img_i, b)| {
                (b.get("offloaded") == Some(&serde_json::Value::Bool(true))).then_some(img_i)
            })
            .collect();
        if let Some(msg) = messages.get_mut(seq as usize) {
            let mut img_cursor = 0usize;
            for blk in &mut msg.blocks {
                if let CanonicalContentBlock::ImageBase64 {
                    media_type,
                    data_b64,
                } = blk
                {
                    if offloaded_img_indices.contains(&img_cursor) {
                        let summary = format!(
                            "[image offloaded during compaction: {media_type}, {} b64 chars]",
                            data_b64.len()
                        );
                        *blk = CanonicalContentBlock::Text(summary);
                        offloaded_count += 1;
                    }
                    img_cursor += 1;
                }
            }
        }
    }
    offloaded_count
}

/// Phase 1 (model-free): prunes large historical `ToolResult` payloads older than `keep_tokens`
/// and offloads oldest `ImageBase64` blocks in multi-image sessions via `ac_ported_deepseek::image_offload`.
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

    let offloaded_images = offload_oldest_images_in_history(messages, DEFAULT_KEEP_RECENT_IMAGES);
    pruned_blocks = pruned_blocks.saturating_add(offloaded_images);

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
                    let preview = retain_head_tail_utf8(text, 240, 160);
                    out.push_str(&format!("<reasoning>{preview}</reasoning>\n"));
                }
                CanonicalContentBlock::ImageBase64 { media_type, .. } => {
                    out.push_str(&format!("[image: {media_type}]\n"));
                }
                CanonicalContentBlock::ToolCall { id, name, arguments } => {
                    let arg_preview = retain_head_tail_utf8(arguments, 240, 160);
                    out.push_str(&format!("tool_call({id}, {name}): {arg_preview}\n"));
                }
                CanonicalContentBlock::ToolResult {
                    tool_use_id,
                    content,
                    is_error,
                } => {
                    let body_preview = retain_head_tail_utf8(content, 512, 288);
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

/// Deterministic extractive fallback if LLM summarization fails at all 5 shrink levels,
/// bounded cleanly with `ac_ported_deepseek::output_retention` (`ItemRetainer` + surrogate-safe clip).
pub fn fallback_extractive_summary(older: &[CanonicalMessage]) -> String {
    let mut retainer = ItemRetainer::head(24);
    for msg in older {
        for block in &msg.blocks {
            match block {
                CanonicalContentBlock::Text(t) if !t.trim().is_empty() => {
                    let first_raw = t.trim().lines().next().unwrap_or("");
                    let first_line = truncate_without_splitting_surrogate_pair(first_raw, 160);
                    if !first_line.is_empty() {
                        let prefix = match msg.role {
                            CanonicalRole::User => "User",
                            CanonicalRole::Assistant => "Assistant",
                            CanonicalRole::System => "System",
                        };
                        retainer.push(format!("- {prefix}: {first_line}"));
                    }
                }
                CanonicalContentBlock::ToolCall { name, .. } => {
                    retainer.push(format!("- Tool invoked: {name}"));
                }
                _ => {}
            }
        }
    }
    let retained = retainer.finish();
    let mut lines = retained.items;
    if retained.truncated {
        lines.push(format!("- {}", describe_omitted(retained.omitted, "earlier items")));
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
    messages: Vec<CanonicalMessage>,
    cfg: &CompactionConfig,
    force: bool,
    summarize_fn: F,
) -> CompactionOutcome
where
    F: FnMut(String, usize, f64) -> Fut,
    Fut: Future<Output = Result<String, ProviderError>>,
{
    compact_history_with_instructions(system_prompt, messages, cfg, force, None, summarize_fn).await
}

/// Runs 2-phase compaction with optional `OnCompact` hook instructions appended to the summarizer prompt.
pub async fn compact_history_with_instructions<F, Fut>(
    system_prompt: &str,
    mut messages: Vec<CanonicalMessage>,
    cfg: &CompactionConfig,
    force: bool,
    extra_instructions: Option<&str>,
    mut summarize_fn: F,
) -> CompactionOutcome
where
    F: FnMut(String, usize, f64) -> Fut,
    Fut: Future<Output = Result<String, ProviderError>>,
{
    let initial_tokens = estimate_conversation_tokens(system_prompt, &messages);
    if messages.is_empty() {
        return CompactionOutcome {
            compacted: false,
            tokens_before: initial_tokens,
            tokens_after: initial_tokens,
            phase1_pruned_blocks: 0,
            shrink_level_used: 0,
            shrink_factor_used: 1.0,
            summary_preview: String::new(),
            messages,
        };
    }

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

    let mut split_idx = find_recent_tail_split(&messages, cfg.keep_tokens);
    if force && split_idx == 0 {
        // Explicit `/compact force` on a short multi-turn session compacts all earlier atomic groups
        // while keeping the latest atomic group (and any tool_use/tool_result pair) intact.
        let groups = atomic_message_groups(&messages);
        if groups.len() > 1 {
            split_idx = groups[groups.len() - 1].0;
        }
    }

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
    let extra_note = extra_instructions
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("\nAdditional preservation rules:\n{s}\n"))
        .unwrap_or_default();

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
             decisions, failing errors, completed edits, and pending tasks. Be concise.{extra_note}\n\n{transcript}"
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

    // KV-cache-preserving layout: system prompt + tools remain untouched; summary replaces older turns.
    // Merge safely into `recent[0]` when `recent[0]` is a non-ToolResult User message so Anthropic
    // wire rules (strictly alternating user/assistant turns) are NEVER violated!
    let summary_block = CanonicalContentBlock::Text(format!(
        "<compaction_summary>\n{summary}\n</compaction_summary>"
    ));
    let mut raw_compacted = Vec::with_capacity(recent.len() + 1);
    if let Some((first_recent, rest_recent)) = recent.split_first() {
        if first_recent.role == CanonicalRole::User && !has_tool_results(first_recent) {
            let mut merged_blocks = Vec::with_capacity(first_recent.blocks.len() + 1);
            merged_blocks.push(summary_block);
            merged_blocks.extend(first_recent.blocks.iter().cloned());
            raw_compacted.push(CanonicalMessage {
                role: CanonicalRole::User,
                blocks: merged_blocks,
            });
            raw_compacted.extend_from_slice(rest_recent);
        } else {
            raw_compacted.push(CanonicalMessage {
                role: CanonicalRole::User,
                blocks: vec![summary_block],
            });
            raw_compacted.extend_from_slice(recent);
        }
    } else {
        raw_compacted.push(CanonicalMessage {
            role: CanonicalRole::User,
            blocks: vec![summary_block],
        });
    }

    let compacted_msgs = coalesce_adjacent_roles(raw_compacted);

    debug_assert!(verify_tool_pairs_intact(&compacted_msgs));
    debug_assert!(verify_alternating_roles(&compacted_msgs));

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
