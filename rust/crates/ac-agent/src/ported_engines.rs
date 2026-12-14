//! Unified runtime bridge exposing the `rust-anything`-gated pure-Rust core engines
//! ported from all 5 analyzed ADE harnesses to `ac-agent`:
//!
//! 1. `ac-ported-economizer::gated` — cache-aware token pricing, LoopGuard, MicroSkills, ToolPrune,
//!    and session ledger accounting (`accounting::fmt_tokens`, `effective`, `summarize`)
//! 2. `ac-ported-zcode::gated` — ordered JSON merge-patch, tool call summary, streaming preview,
//!    subagent profile frontmatter, fuzzy workspace file search, message projection policy,
//!    8-strategy edit matchers, 22-command bash read-only safety policy, `compact_policy`,
//!    `hook_config`, `skill_scan_policy`, `plan_mode_policy`, `tool_search`, `webfetch_guard`,
//!    and `automation_cron`
//! 3. `ac-ported-deepseek` — UTF-8/ANSI session title normalizer, remote stream protocol parser,
//!    sandbox runner failure diagnostics, canonical path-boundary checker, `hook_matcher`,
//!    `output_retention`, `blast_radius`, `fs_observation`, `replay_theater`, `token_weather`,
//!    `image_offload`, `auto_resume`, `read_aloud`, and `action_cards`
//! 4. `ac-ported-opencode` — POSIX/Windows path engine, UTF-16 boundary clipper, URL-safe base64
//!    & sampled checksum, 44-extension artifact MIME/kind classifier, session title fallback,
//!    `permission_policy`, `context_usage`, `shell_ast`, `tool_input_repair`, `form_engine`,
//!    and `revert_plan`
//! 5. `ac-ported-kirocrew` — steering ack parser/stripper, slash command matcher/help builder,
//!    raster magic-byte MIME sniffer, table renderer, fold delta, MCP diagnostics, `pem_scan`,
//!    `secret_entropy`, and `security_diagnostics`

#![forbid(unsafe_code)]

use std::path::Path;

use ac_ported_deepseek::output_retention::{TextRetainer, TextRetentionStrategy};
pub use ac_ported_economizer::gated::accounting::{LedgerSummary, PricedBy};
use ac_ported_economizer::loopguard::{EnvelopeTracker, LoopGuardLevel, SpiralState};
pub use ac_ported_opencode::context_usage::{
    BucketId, GlobalPaths, SyntheticUsageEntry, SystemUpdateUsageEntry, ToolCallClassification,
};
pub use ac_ported_zcode::gated::session_rewind::{
    ActiveConversationBranchOptions, RewindItem, RewindScope, RewindStrategy,
    RewindTargetEvaluation, RewindTargetStatus,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// Computes cache-aware effective token count using the `rust-anything`-gated
/// TokenEconomizer pricing engine.
pub fn gated_effective_tokens(
    model: &str,
    input_tokens: u64,
    cache_read_tokens: u64,
    cache_creation_tokens: u64,
    output_tokens: u64,
) -> Result<f64, String> {
    let val = ac_ported_economizer::gated::core::effective_tokens(
        json!({
            "model": model,
            "input_tokens": input_tokens,
            "cache_read_input_tokens": cache_read_tokens,
            "cache_creation_input_tokens": cache_creation_tokens,
            "output_tokens": output_tokens,
        }),
        None,
    )?;
    val.as_f64()
        .ok_or_else(|| "effective_tokens returned non-numeric value".to_string())
}

/// Formats a token count for HUD/status reporting via `ac_ported_economizer::gated::accounting::fmt_tokens`
/// (`"1.2M"`, `"340.0k"`, `"512"`, `"n/a"`, rolling `999,950 -> "1.0M"`).
pub fn format_tokens_hud(tokens: Option<u64>) -> String {
    ac_ported_economizer::gated::accounting::fmt_tokens(tokens.map(|t| t as f64))
}

/// Prices a usage payload with model-or-fallback labeling via `ac_ported_economizer::gated::accounting::effective`.
pub fn gated_accounting_effective(usage: Option<&Value>) -> Result<(Option<f64>, PricedBy), String> {
    ac_ported_economizer::gated::accounting::effective(usage)
}

/// Aggregates session ledger records via `ac_ported_economizer::gated::accounting::summarize`.
pub fn gated_accounting_summarize(records: &[Value]) -> Result<LedgerSummary, String> {
    ac_ported_economizer::gated::accounting::summarize(records)
}

/// Classifies a tool invocation into an OpenCode `context_usage` bucket and compact display label.
pub fn classify_tool_for_context_usage(
    name: &str,
    input: Option<&Value>,
    metadata: Option<&Value>,
) -> ToolCallClassification {
    let normalized = match name {
        "read_file" | "list_dir" | "repo_map" => "read",
        "write_file" | "file_write" => "write",
        "file_edit" | "edit_file" | "apply_patch" | "multi_edit" => "edit",
        "shell_exec" => "shell",
        "use_skill" => "skill",
        "delegate_subagent" => "subagent",
        other => other,
    };
    ac_ported_opencode::context_usage::classify_tool_call(normalized, input, metadata)
}

/// Retains a UTF-8-safe head+tail excerpt of `text` within `head_bytes + tail_bytes` via
/// `ac_ported_deepseek::output_retention::TextRetainer`.
pub fn retain_head_tail_utf8(text: &str, head_bytes: usize, tail_bytes: usize) -> String {
    if text.len() <= head_bytes.saturating_add(tail_bytes) {
        return text.to_string();
    }
    let mut head_r = TextRetainer::new(TextRetentionStrategy::Head {
        max_bytes: head_bytes,
    });
    head_r.push_str(text);
    let head = head_r.finish();

    let mut tail_r = TextRetainer::new(TextRetentionStrategy::Tail {
        max_bytes: tail_bytes,
    });
    tail_r.push_str(text);
    let tail = tail_r.finish();

    let omitted = text
        .len()
        .saturating_sub(head.text.len().saturating_add(tail.text.len()));
    format!(
        "{}\n[... {} bytes omitted ...]\n{}",
        head.text, omitted, tail.text
    )
}

/// Evaluates whether a shell tool invocation indicates an edit or revert via the
/// `rust-anything`-gated TokenEconomizer LoopGuard shell-edit analyzer.
pub fn gated_loopguard_shell_targets(cmd: &str) -> Result<Vec<String>, String> {
    let val =
        ac_ported_economizer::gated::loopguard::shell_edit_targets(Value::String(cmd.to_string()))?;
    Ok(val
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default())
}

/// Evaluates whether a shell tool invocation reverts workspace files via the gated
/// TokenEconomizer LoopGuard shell-revert analyzer.
pub fn gated_loopguard_shell_revert_targets(cmd: &str) -> Result<Vec<String>, String> {
    let val = ac_ported_economizer::gated::loopguard::shell_revert_targets(Value::String(
        cmd.to_string(),
    ))?;
    Ok(val
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default())
}

/// Returns whether a shell command's exit status reliably covers all its subcommands.
pub fn gated_loopguard_exit_status_covers(cmd: &str) -> bool {
    ac_ported_economizer::gated::loopguard::exit_status_covers(Value::String(cmd.to_string()))
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// Classifies how a test command's status propagates (`Some("own"|"hidden"|"mixed")`, or `None`).
pub fn gated_loopguard_status_of_tests(cmd: &str) -> Option<String> {
    ac_ported_economizer::gated::loopguard::status_of_tests(Value::String(cmd.to_string()))
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
}

/// Inspects test runner output text via gated LoopGuard `runner_verdict`:
/// `Some(true)` = tests failed, `Some(false)` = tests passed, `None` = inconclusive.
pub fn gated_loopguard_runner_verdict(text: &str) -> Option<bool> {
    ac_ported_economizer::gated::loopguard::runner_verdict(Value::String(text.to_string()))
        .ok()
        .and_then(|v| v.as_bool())
}

fn loopguard_level_str(level: LoopGuardLevel) -> &'static str {
    match level {
        LoopGuardLevel::Conservative => "conservative",
        LoopGuardLevel::Default => "default",
        LoopGuardLevel::Aggressive => "aggressive",
    }
}

fn spiral_state_to_gated_value(state: &SpiralState) -> Value {
    let mut edits = Map::new();
    for (k, &v) in &state.edit_counts {
        edits.insert(k.clone(), json!(i64::from(v)));
    }
    let mut fail_sigs = Map::new();
    for (k, &v) in &state.fail_sigs {
        fail_sigs.insert(k.clone(), json!(i64::from(v)));
    }
    json!({
        "$object": "SpiralState",
        "attrs": {
            "turns": i64::from(state.turns),
            "edit_counts": Value::Object(edits),
            "edit_order": [],
            "error_outputs": i64::from(state.error_outputs),
            "test_runs": i64::from(state.test_runs),
            "fail_sigs": Value::Object(fail_sigs),
            "repeated_fail_sigs": i64::from(state.repeated_fail_sigs),
            "recent": state.recent,
        }
    })
}

fn envelope_tracker_to_gated_value(tracker: &EnvelopeTracker) -> Value {
    let level_s = loopguard_level_str(tracker.level);
    let base_thr = ac_ported_economizer::gated::loopguard::scaled_thresholds(Some(level_s.into()))
        .unwrap_or_else(|_| json!({}));
    let margin = base_thr
        .get("envelope_margin")
        .cloned()
        .unwrap_or_else(|| json!(1.25));
    let pct = base_thr
        .get("envelope_pct")
        .cloned()
        .unwrap_or_else(|| json!(90));
    let min_samples = base_thr
        .get("envelope_min_samples")
        .cloned()
        .unwrap_or_else(|| json!(5));
    let resolved_turns: Vec<Value> = tracker
        .resolved_turns
        .iter()
        .map(|&t| json!(i64::from(t)))
        .collect();
    let resolved_snaps: Vec<Value> = tracker
        .resolved_snaps
        .iter()
        .map(|s| {
            json!({
                "edit_churn": i64::from(s.edit_churn),
                "distinct_edit_files": i64::from(s.distinct_edit_files),
                "error_outputs": i64::from(s.error_outputs),
                "stagnation": s.stagnation,
            })
        })
        .collect();
    json!({
        "$object": "EnvelopeTracker",
        "attrs": {
            "level": level_s,
            "base_thr": base_thr,
            "margin": margin,
            "pct": pct,
            "min_samples": min_samples,
            "frozen_envelope": Value::Null,
            "resolved_turns": resolved_turns,
            "resolved_snaps": resolved_snaps,
        }
    })
}

/// Computes adaptive p90 thresholds via `ac_ported_economizer::gated::loopguard::thresholds`.
pub fn gated_loopguard_thresholds(tracker: &EnvelopeTracker) -> Result<Value, String> {
    let gated_tracker = envelope_tracker_to_gated_value(tracker);
    ac_ported_economizer::gated::loopguard::thresholds(gated_tracker, None)
}

/// Evaluates whether the active spiral window is stuck via `ac_ported_economizer::gated::loopguard::is_stuck`.
pub fn gated_loopguard_is_stuck(state: &SpiralState, tracker: &EnvelopeTracker) -> bool {
    let gated_state = spiral_state_to_gated_value(state);
    let thr = gated_loopguard_thresholds(tracker).ok();
    ac_ported_economizer::gated::loopguard::is_stuck(gated_state, thr)
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// Formats the process-check nudge prompt via `ac_ported_economizer::gated::loopguard::nudge_text`.
pub fn gated_loopguard_nudge_text(state: &SpiralState) -> String {
    let gated_state = spiral_state_to_gated_value(state);
    ac_ported_economizer::gated::loopguard::nudge_text(gated_state)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| {
            "Process check: repetitive error loop detected; pause and try a materially different hypothesis."
                .to_string()
        })
}

/// Runs TokenEconomizer's gated MicroSkills `observe_task` over a JSONL trajectory file.
pub fn gated_microskills_observe_task(transcript_path: &Path) -> Result<Value, String> {
    ac_ported_economizer::gated::microskills::observe_task(
        Value::String(transcript_path.to_string_lossy().into_owned()),
        None,
    )
}

/// Runs TokenEconomizer's gated MicroSkills `fold` lifecycle update on a fact object.
pub fn gated_microskills_fold_fact(
    fact: &mut Value,
    now: i64,
    verdict: Option<&str>,
    fired: bool,
    exercised: bool,
    files: &[String],
) -> Result<(), String> {
    let verdict_val = match verdict {
        Some(v) => Value::String(v.to_string()),
        None => Value::Null,
    };
    let files_val = Value::Array(files.iter().cloned().map(Value::String).collect());
    ac_ported_economizer::gated::microskills::fold(
        fact,
        json!(now),
        verdict_val,
        Value::Bool(fired),
        Value::Bool(exercised),
        files_val,
    )
}

/// Forgets (or restores when `undo == true`) microskill fact IDs via gated `forget_facts`.
pub fn gated_microskills_forget_facts(
    repo: &str,
    root: &Path,
    ids: &[String],
    undo: bool,
) -> Result<Value, String> {
    ac_ported_economizer::gated::microskills::forget_facts(
        Value::String(repo.to_string()),
        Value::String(root.to_string_lossy().into_owned()),
        Value::Array(ids.iter().cloned().map(Value::String).collect()),
        None,
        undo,
    )
}

/// Classifies a single shell command via gated MicroSkills `classify_command`.
pub fn gated_microskills_classify_command(
    cmd: &str,
    cwd: Option<&str>,
    root: Option<&str>,
) -> Result<Value, String> {
    ac_ported_economizer::gated::microskills::classify_command(
        Value::String(cmd.to_string()),
        Some(0),
        None,
        cwd.map(str::to_string),
        root.map(|s| Value::String(s.to_string())),
        None,
    )
}

/// Classifies command output error class via gated MicroSkills `error_class`.
pub fn gated_microskills_error_class(output: &str) -> Option<String> {
    ac_ported_economizer::gated::microskills::error_class(Value::String(output.to_string()))
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
}

/// Extracts `@session:<id>` and `ses_...` session mentions using `ac_ported_opencode::session_mention`.
pub fn extract_session_mentions(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(Value::Array(arr)) =
        ac_ported_opencode::session_mention::session_mentions(text.to_string())
    {
        for item in arr {
            if let Some(id) = item.get("id").and_then(Value::as_str) {
                if !out.iter().any(|x| x == id) {
                    out.push(id.to_string());
                }
            }
        }
    }
    // Also support AndroidCode UUID / custom `@session:<id>` mentions cleanly via parse_session_id fallback
    for raw in text.split_whitespace() {
        let cleaned = raw.trim_end_matches(|c: char| {
            matches!(c, ',' | ';' | '.' | ')' | ']' | '}' | '!' | '?')
        });
        if let Some(rest) = cleaned.strip_prefix("@session:") {
            let sid = ac_ported_opencode::session_mention::parse_session_id(cleaned.to_string())
                .ok()
                .flatten()
                .unwrap_or_else(|| rest.to_string());
            if !sid.is_empty() && !out.iter().any(|x| x == &sid) {
                out.push(sid);
            }
        }
    }
    out
}

/// Parses `@file#L10-L20` or `@file:10-20` into `(normalized_path, Option<(start_line, end_line)>)`
/// using `ac_ported_opencode::path::{parse_path_line_suffix, comparable_path}`.
pub fn parse_file_mention_line_range(raw: &str) -> (String, Option<(usize, usize)>) {
    let parsed = ac_ported_opencode::path::parse_path_line_suffix(raw.to_string())
        .unwrap_or_else(|_| json!({ "path": raw }));
    let raw_path = parsed
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or(raw)
        .to_string();
    let normalized = ac_ported_opencode::path::comparable_path(raw_path.clone())
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or(raw_path);
    let selection = parsed.get("selection").and_then(|sel| {
        let start = sel.get("start").and_then(Value::as_u64)? as usize;
        let end = sel.get("end").and_then(Value::as_u64)? as usize;
        if start >= 1 && end >= start {
            Some((start, end))
        } else {
            None
        }
    });
    (normalized, selection)
}

/// Incremental streaming tool-input preview tracker backed by ZCode's gated
/// `streaming_tool_input_preview`, DeepSeek's `partial_json`, and ZCode's `tool_call_summary`.
#[derive(Debug, Clone)]
pub struct StreamingToolPreviewTracker {
    pub tool_name: String,
    state: Value,
    chunks: Vec<String>,
}

impl StreamingToolPreviewTracker {
    pub fn new(tool_name: String) -> Self {
        Self {
            tool_name,
            state: json!({
                "deltaCount": 0,
                "rawInput": "",
                "lastPreviewAt": 0,
                "lastPreviewRawInputLength": 0
            }),
            chunks: Vec::new(),
        }
    }

    pub fn push_delta(&mut self, fragment: &str, now_ms: i64) -> Option<(Value, Value, bool)> {
        if fragment.is_empty() {
            return None;
        }
        self.chunks.push(fragment.to_string());
        if let Ok(next_state) =
            ac_ported_zcode::gated::streaming_tool_input_preview::append_z_code_streaming_tool_input_delta(
                self.state.clone(),
                Value::String(fragment.to_string()),
            )
        {
            self.state = next_state;
        }

        let should = ac_ported_zcode::gated::streaming_tool_input_preview::should_materialize_z_code_streaming_tool_input_preview(
            self.state.clone(),
            json!({
                "mode": "active",
                "toolName": self.tool_name,
                "now": now_ms as f64
            }),
        )
        .unwrap_or(false);
        if !should {
            return None;
        }

        let raw_input = self
            .state
            .get("rawInput")
            .cloned()
            .unwrap_or_else(|| Value::String(String::new()));
        let raw_len = raw_input.as_str().map(str::len).unwrap_or(0);
        if let Some(obj) = self.state.as_object_mut() {
            obj.insert("lastPreviewAt".into(), json!(now_ms as f64));
            obj.insert("lastPreviewRawInputLength".into(), json!(raw_len as f64));
        }

        let undef = json!({ "$undefined": true });
        let mut preview =
            ac_ported_zcode::gated::streaming_tool_input_preview::build_z_code_streaming_tool_input_preview(
                raw_input,
                undef,
            )
            .unwrap_or_else(|_| json!({ "complete": false, "input": {} }));

        let chunk_refs: Vec<&str> = self.chunks.iter().map(String::as_str).collect();
        if let Ok(pj) = inspect_streaming_tool_args(
            &chunk_refs,
            vec![
                "path".into(),
                "command".into(),
                "pattern".into(),
                "content".into(),
                "query".into(),
            ],
        ) {
            preview["partialJson"] = pj;
        }

        let complete = preview
            .get("complete")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let input_obj = preview.get("input").cloned().unwrap_or_else(|| json!({}));
        let summary = summarize_tool_call(&self.tool_name, "input-streaming", input_obj)
            .unwrap_or_else(|_| json!({ "primaryText": self.tool_name }));
        Some((preview, summary, complete))
    }
}

/// Evaluates whether a target message/turn can be rewound under `scope` using ZCode's gated
/// compact-aware `session_rewind` engine.
pub fn evaluate_session_rewind(
    items: &[RewindItem],
    target_id: &str,
    scope: RewindScope,
    checkpoint_available: bool,
) -> RewindTargetEvaluation {
    ac_ported_zcode::gated::session_rewind::evaluate_rewind_target(
        items,
        target_id,
        scope,
        checkpoint_available,
    )
}

/// Slices the active conversation branch on rewind via ZCode's gated `select_active_conversation_branch`.
pub fn slice_active_conversation_branch<T: Clone>(
    messages: &[T],
    id_of: impl Fn(&T) -> &str,
    options: &ActiveConversationBranchOptions,
) -> Vec<T> {
    ac_ported_zcode::gated::session_rewind::select_active_conversation_branch(
        messages, id_of, options,
    )
}

/// Parses a structured, secret-redacted process exit crash diagnostic via ZCode's gated
/// `crash_diagnostic` module.
pub fn build_process_exit_crash_diagnostic(
    exit_code: Option<i32>,
    stderr_lines: &[String],
    workspace_path: &Path,
) -> Value {
    let code_val = exit_code.map(|c| json!(f64::from(c))).unwrap_or(Value::Null);
    let _cause = ac_ported_zcode::gated::crash_diagnostic::classify_agent_process_exit_cause(
        exit_code.map(f64::from),
    );
    ac_ported_zcode::gated::crash_diagnostic::parse_agent_process_exit_diagnostic(json!({
        "exitCode": code_val,
        "stderrTail": stderr_lines,
        "workspacePath": workspace_path.to_string_lossy(),
    }))
    .unwrap_or_else(|_| {
        let joined = stderr_lines.join("\n");
        let safe = ac_ported_zcode::gated::crash_diagnostic::redact_agent_diagnostic_secrets(joined)
            .unwrap_or_default();
        json!({
            "errorName": "ProcessExitError",
            "errorCode": "ERR_PROCESS_EXIT",
            "errorMessage": safe,
            "category": "exit"
        })
    })
}

/// Parses a structured, secret-redacted process spawn crash diagnostic via ZCode's gated
/// `crash_diagnostic` module.
pub fn build_process_spawn_crash_diagnostic(
    program: &str,
    error_code: Option<&str>,
    error_message: &str,
    workspace_path: &Path,
) -> Value {
    ac_ported_zcode::gated::crash_diagnostic::parse_agent_process_spawn_diagnostic(json!({
        "command": program,
        "errorCode": error_code.unwrap_or("ERR_SPAWN"),
        "errorMessage": error_message,
        "workspacePath": workspace_path.to_string_lossy(),
    }))
    .unwrap_or_else(|_| {
        let safe = ac_ported_zcode::gated::crash_diagnostic::redact_agent_diagnostic_secrets(
            error_message.to_string(),
        )
        .unwrap_or_else(|_| error_message.to_string());
        json!({
            "errorName": "ProcessSpawnError",
            "errorCode": error_code.unwrap_or("ERR_SPAWN"),
            "errorMessage": safe,
            "category": "spawn"
        })
    })
}

/// Classifies a conversation message's projection policy (`realUserInput`, `visibleAssistant`,
/// `providerContextOnly`, `timelineOnly`, `hiddenSynthetic`) via ZCode's gated
/// `message_projection_policy`.
pub fn classify_message_projection_policy(
    role: &str,
    text: &str,
    synthetic: bool,
    provider_context_only: bool,
) -> String {
    let mut info = json!({ "role": role });
    if provider_context_only {
        info["metadata"] = json!({ "source": "background_task" });
    }
    let msg = json!({
        "info": info,
        "parts": [{
            "type": "text",
            "text": text,
            "synthetic": synthetic,
        }]
    });
    ac_ported_zcode::gated::message_projection_policy::get_conversation_message_projection_policy(
        msg,
    )
    .unwrap_or_else(|_| {
        if role == "assistant" {
            "visibleAssistant".to_string()
        } else {
            "realUserInput".to_string()
        }
    })
}

pub fn is_hidden_synthetic_projection(role: &str, text: &str, synthetic: bool) -> bool {
    let msg = json!({
        "info": { "role": role },
        "parts": [{
            "type": "text",
            "text": text,
            "synthetic": synthetic,
        }]
    });
    ac_ported_zcode::gated::message_projection_policy::is_conversation_hidden_synthetic_message(msg)
        .unwrap_or(false)
}

/// Normalizes a session title using the `rust-anything`-gated DeepSeek UTF-8 & ANSI-stripping
/// normalizer, falling back cleanly via the gated OpenCode title fallback engine.
pub fn normalize_session_title_with_fallback(
    raw_title: &str,
    max_bytes: usize,
    created_ms: i64,
) -> String {
    if let Ok(clean) = ac_ported_deepseek::title_normalize::normalize_session_title(
        raw_title.to_string(),
        max_bytes as f64,
    ) {
        if !clean.is_empty() {
            return clean;
        }
    }
    ac_ported_opencode::session_title_fallback::with_timestamped_fallback(json!({
        "time": { "created": created_ms }
    }))
    .ok()
    .and_then(|v| v.as_str().map(str::to_string))
    .unwrap_or_else(|| "New session".to_string())
}

/// Summarizes a compact tool call status via the `rust-anything`-gated ZCode tool-call summary engine.
pub fn summarize_tool_call(tool_name: &str, status: &str, input: Value) -> Result<Value, String> {
    let kind = match tool_name {
        "read_file" | "list_dir" | "glob" | "grep" | "repo_map" => "read",
        "write_file" | "apply_patch" | "multi_edit" => "edit",
        "shell_exec" => "bash",
        _ => "tool",
    };
    ac_ported_zcode::gated::tool_call_summary::get_compact_tool_call_summary(json!({
        "title": tool_name,
        "kind": kind,
        "status": status,
        "input": input,
    }))
}

/// Parses a Markdown agent profile's YAML frontmatter via the `rust-anything`-gated ZCode parser.
pub fn parse_subagent_profile_frontmatter(markdown: &str) -> Result<Value, String> {
    let split = ac_ported_zcode::gated::subagent_frontmatter::split_markdown_frontmatter(
        markdown.to_string(),
    )?;
    let fm = split["frontmatter"].as_str().unwrap_or(markdown).to_string();
    ac_ported_zcode::gated::subagent_frontmatter::parse_agent_frontmatter(fm)
}

/// Strips KiroCrew steering acknowledgment markers from an assistant response via the
/// `rust-anything`-gated `ac-ported-kirocrew::steer_ack` engine.
pub fn strip_steering_acks(text: &str) -> Result<String, String> {
    ac_ported_kirocrew::steer_ack::strip_steering_acks(text.to_string())
}

/// Streaming filter that strips `[STEERING steer-...]` ack markers across arbitrary chunk
/// boundaries using `ac_ported_kirocrew::steer_ack::strip_steering_acks` without delaying normal prose.
#[derive(Debug, Default)]
pub struct SteerAckStreamFilter {
    pending: String,
}

impl SteerAckStreamFilter {
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    pub fn push(&mut self, chunk: &str) -> String {
        if chunk.is_empty() {
            return String::new();
        }
        self.pending.push_str(chunk);
        let stripped = strip_steering_acks(&self.pending).unwrap_or_else(|_| self.pending.clone());
        if let Some(hold_from) = find_potential_incomplete_steer_prefix(&stripped) {
            let emit = stripped[..hold_from].to_string();
            self.pending = stripped[hold_from..].to_string();
            emit
        } else {
            self.pending.clear();
            stripped
        }
    }

    pub fn finish(&mut self) -> String {
        if self.pending.is_empty() {
            return String::new();
        }
        let tail = std::mem::take(&mut self.pending);
        strip_steering_acks(&tail).unwrap_or(tail)
    }
}

fn find_potential_incomplete_steer_prefix(text: &str) -> Option<usize> {
    let open = text.rfind('[')?;
    let tail = &text[open..];
    if tail.contains(']') {
        return None;
    }
    let lower = tail.to_ascii_lowercase();
    if "[steering".starts_with(&lower) || lower.starts_with("[steering") {
        Some(open)
    } else {
        None
    }
}

/// Sniffs raster image MIME type from raw magic bytes via the `rust-anything`-gated
/// `ac-ported-kirocrew::raster` engine.
pub fn sniff_attachment_raster_mime(header: &[u8]) -> Result<Option<String>, String> {
    ac_ported_kirocrew::raster::sniff_raster_mime(header.to_vec())
}

/// Media type for an image attachment sent to the provider. The magic bytes win over the declared
/// kind, because providers reject an image whose media type does not match its data.
pub fn resolve_image_media_type(declared_kind: &str, data: &[u8]) -> String {
    let declared = if declared_kind == "image_png" {
        "image/png"
    } else {
        "image/jpeg"
    };
    let head = &data[..data.len().min(16)];
    match sniff_attachment_raster_mime(head) {
        Ok(Some(mime))
            if matches!(
                mime.as_str(),
                "image/png" | "image/jpeg" | "image/gif" | "image/webp"
            ) =>
        {
            mime
        }
        _ => declared.to_string(),
    }
}

/// Renders Markdown tables for mobile/narrow viewports via the `rust-anything`-gated
/// `ac-ported-kirocrew::tables` Unicode-width table renderer.
pub fn render_markdown_tables_for_mobile(markdown: &str, policy: &str) -> Result<String, String> {
    ac_ported_kirocrew::tables::render_tables(
        markdown.to_string(),
        policy.to_string(),
        false,
        true,
    )
}

/// Clips streaming terminal/output text to a UTF-16 budget using OpenCode's safe boundary clipper.
pub fn clip_utf16_tail(text: &str, max_utf16_units: usize) -> &str {
    ac_ported_opencode::text_boundary::tail(text, max_utf16_units)
}

/// Inspects streaming partial JSON tool-call arguments via the `rust-anything`-gated
/// `ac-ported-deepseek::partial_json` UTF-16 incremental scanner.
pub fn inspect_streaming_tool_args(
    chunks: &[&str],
    watch_keys: Vec<String>,
) -> Result<Value, String> {
    ac_ported_deepseek::partial_json::inspect_partial_json_stream(
        chunks.iter().map(|s| (*s).to_string()).collect(),
        watch_keys,
        128.0,
        4096.0,
    )
}

// =========================================================================
// Wave B Runtime Engine Bridges
// =========================================================================

/// Output of `repair_tool_call_input`, backed by `ac_ported_opencode::tool_input_repair`.
#[derive(Debug, Clone)]
pub struct RepairedToolCall {
    pub effective_name: String,
    pub parsed_args: Value,
    pub aliased_from: Option<String>,
    pub repair_note: Option<String>,
}

/// Repairs an incoming model tool call BEFORE policy check & dispatch:
/// - Resolves `bash` / `Bash` -> `shell_exec` via `ac_ported_opencode::tool_input_repair::resolve_tool_alias`
/// - Renames `cwd` -> `workdir` on shell calls via `rename_cwd` / `repair_tool_input`
/// - Coerces stringified numbers, booleans, arrays, and objects using the tool's JSON schema.
pub fn repair_tool_call_input(
    raw_name: &str,
    raw_arguments: &str,
    schema: Option<&Value>,
) -> RepairedToolCall {
    let initial: Value = serde_json::from_str(raw_arguments).unwrap_or_else(|_| json!({}));

    let mut aliased_from: Option<String> = None;
    let mut effective_name = raw_name.to_string();
    let mut repair_note: Option<String> = None;

    if let Ok(Some(mapped)) = ac_ported_opencode::tool_input_repair::resolve_tool_alias(
        raw_name.to_string(),
    ) {
        let canonical = if mapped == "shell" {
            "shell_exec".to_string()
        } else {
            mapped
        };
        if canonical != raw_name {
            aliased_from = Some(raw_name.to_string());
            repair_note = ac_ported_opencode::tool_input_repair::format_repair_note(
                raw_name.to_string(),
                canonical.clone(),
                format!("tools.{canonical}"),
                true,
                false,
            )
            .ok()
            .flatten();
            effective_name = canonical;
        }
    }

    let repair_tool_tag = if effective_name == "shell_exec" {
        "shell".to_string()
    } else {
        effective_name.clone()
    };

    let repaired = match schema {
        Some(sch) => ac_ported_opencode::tool_input_repair::repair_tool_input(
            repair_tool_tag,
            initial.clone(),
            sch.clone(),
        )
        .unwrap_or(initial),
        None if effective_name == "shell_exec" => {
            ac_ported_opencode::tool_input_repair::rename_cwd(initial.clone()).unwrap_or(initial)
        }
        None => initial,
    };

    RepairedToolCall {
        effective_name,
        parsed_args: repaired,
        aliased_from,
        repair_note,
    }
}

/// Evaluates DeepSeek's 3-state `fs_observation` write intent (`createIfAbsent` vs `replaceIfVersion`).
pub fn fs_decide_write_intent(prior: Option<Value>) -> Result<Value, String> {
    ac_ported_deepseek::fs_observation::decide_write_intent(prior)
}

/// Evaluates DeepSeek's 3-state `fs_observation` edit intent (`present` required).
pub fn fs_decide_edit_intent(display_path: &str, prior: Option<Value>) -> Result<Value, String> {
    ac_ported_deepseek::fs_observation::decide_edit_intent(display_path.to_string(), prior, true)
}

/// Evaluates DeepSeek's 3-state `fs_observation` delete intent (`present` required).
pub fn fs_decide_delete_intent(display_path: &str, prior: Option<Value>) -> Result<Value, String> {
    ac_ported_deepseek::fs_observation::decide_delete_intent(display_path.to_string(), prior, true)
}

/// Replays a sequence of FS observation operations via `ac_ported_deepseek::fs_observation::replay_observation_gate`.
pub fn replay_fs_observation_gate(ops: Value) -> Result<Vec<Value>, String> {
    ac_ported_deepseek::fs_observation::replay_observation_gate(ops)
}

/// Snapshot of the DeepSeek `replay_theater` state machine for a turn.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayTheaterSnapshot {
    pub step_index: usize,
    pub total_steps: usize,
    pub open: bool,
    pub current_file: Option<String>,
    pub diff_lines: Vec<Value>,
    pub hint: String,
}

/// Reduces recorded turn edit events via `ac_ported_deepseek::replay_theater` and computes
/// line diffs and hint text for the currently focused edit step.
pub fn compute_replay_theater_snapshot(events: &[Value]) -> ReplayTheaterSnapshot {
    let reduced = ac_ported_deepseek::replay_theater::reduce_replay_theater(Value::Array(
        events.to_vec(),
    ))
    .unwrap_or_else(|_| {
        json!({ "pending": [], "replay": [], "index": 0, "open": false, "placed": false })
    });
    let replay_arr = reduced
        .get("replay")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .or_else(|| reduced.get("pending").and_then(Value::as_array))
        .cloned()
        .unwrap_or_default();
    let total_steps = replay_arr.len();
    let open = reduced
        .get("open")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let raw_idx = reduced
        .get("index")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let clamped_idx = if total_steps == 0 {
        0usize
    } else {
        ac_ported_deepseek::replay_theater::step_replay_index(
            raw_idx,
            0.0,
            total_steps as f64,
        )
        .unwrap_or(0.0)
        .max(0.0) as usize
    };
    let (current_file, diff_lines) = match replay_arr.get(clamped_idx) {
        Some(step) => {
            let file = step
                .get("file")
                .and_then(Value::as_str)
                .map(str::to_string);
            let before = step
                .get("before")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let after = step
                .get("after")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let lines =
                ac_ported_deepseek::replay_theater::diff_lines(before, after).unwrap_or_default();
            (file, lines)
        }
        None => (None, Vec::new()),
    };
    let hint = if total_steps == 0 {
        "No file edits recorded in this turn.".to_string()
    } else {
        ac_ported_deepseek::replay_theater::format_replay_hint(total_steps as f64)
            .unwrap_or_else(|_| format!("{total_steps} edit(s) this turn"))
    };
    ReplayTheaterSnapshot {
        step_index: clamped_idx,
        total_steps,
        open,
        current_file,
        diff_lines,
        hint,
    }
}

/// Snapshot of DeepSeek `token_weather` 12-turn context window forecast + sparkline + trend.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenWeatherSnapshot {
    pub icon: String,
    pub word: String,
    pub color: String,
    pub percent: f64,
    pub tokens: u64,
    pub window: u64,
    pub headline: String,
    pub sparkline: String,
    pub trend: Option<String>,
}

/// Appends a context-usage reading to the 12-turn `token_weather` history and returns the
/// updated forecast band, 8-level sparkline, and trend delta.
pub fn append_token_weather_reading(
    history: &mut Vec<Value>,
    tokens: u64,
    window: u64,
) -> Option<TokenWeatherSnapshot> {
    let next = ac_ported_deepseek::token_weather::append_reading(
        Value::Array(history.clone()),
        tokens as f64,
        window as f64,
        None,
    )
    .ok()?;
    *history = next;
    let band = ac_ported_deepseek::token_weather::format_weather_band(
        Value::Array(history.clone()),
        80.0,
    )
    .ok()
    .flatten()?;
    let pct = history
        .last()
        .and_then(|v| v.get("percent"))
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let spark = band
        .get("sparkline")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| ac_ported_deepseek::token_weather::sparkline(history.clone()).ok())
        .unwrap_or_default();
    let trend = band
        .get("trend")
        .and_then(Value::as_str)
        .map(str::to_string);
    Some(TokenWeatherSnapshot {
        icon: band
            .get("icon")
            .and_then(Value::as_str)
            .unwrap_or("☀")
            .to_string(),
        word: band
            .get("word")
            .and_then(Value::as_str)
            .unwrap_or("Clear")
            .to_string(),
        color: band
            .get("color")
            .and_then(Value::as_str)
            .unwrap_or("yellow")
            .to_string(),
        percent: pct,
        tokens,
        window,
        headline: band
            .get("headline")
            .and_then(Value::as_str)
            .unwrap_or("☀  Clear")
            .to_string(),
        sparkline: spark,
        trend,
    })
}

/// Renders a human-readable `/weather` report from the 12-turn `token_weather` history.
pub fn format_token_weather_report(history: &[Value], columns: f64) -> String {
    let Ok(Some(band)) = ac_ported_deepseek::token_weather::format_weather_band(
        Value::Array(history.to_vec()),
        columns,
    ) else {
        return "Token Weather: no readings recorded yet.".to_string();
    };
    let headline = band
        .get("headline")
        .and_then(Value::as_str)
        .unwrap_or("Clear");
    let pct_label = band
        .get("percentLabel")
        .and_then(Value::as_str)
        .unwrap_or("");
    let usage_label = band
        .get("usageLabel")
        .and_then(Value::as_str)
        .unwrap_or("");
    let spark = band
        .get("sparkline")
        .and_then(Value::as_str)
        .unwrap_or("");
    let trend = band.get("trend").and_then(Value::as_str).unwrap_or("");
    format!(
        "Token Weather ({} turn sample(s)): {headline}{pct_label}{usage_label}\nSparkline: {spark}{trend}",
        history.len()
    )
}

/// One TTS-ready speech segment produced by `prepare_speech_segments`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpeechSegment {
    pub index: usize,
    pub start_utf16: usize,
    pub end_utf16: usize,
    pub text: String,
    pub estimated_ms: f64,
}

/// Full Markdown-to-speech reduction + sentence chunking output for TTS consumers,
/// backed by `ac_ported_deepseek::read_aloud`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreparedSpeech {
    pub plain_text: String,
    pub total_estimated_ms: f64,
    pub segments: Vec<SpeechSegment>,
}

/// Converts Markdown into clean spoken text and sentence-chunked TTS segments using
/// `ac_ported_deepseek::read_aloud` (`target_ms = 3000`, `max_chars = 180`).
pub fn prepare_speech_segments(markdown: &str) -> Result<PreparedSpeech, String> {
    prepare_speech_segments_with_rule(markdown, 3000.0, 180)
}

/// Converts Markdown into spoken text and sentence-chunked TTS segments with explicit rule bounds.
pub fn prepare_speech_segments_with_rule(
    markdown: &str,
    target_ms: f64,
    max_chars: usize,
) -> Result<PreparedSpeech, String> {
    let plain_text = ac_ported_deepseek::read_aloud::speech_text(markdown.to_string())?;
    let total_estimated_ms =
        ac_ported_deepseek::read_aloud::speech_estimate_ms(plain_text.clone())?;
    let raw_segments = ac_ported_deepseek::read_aloud::segment_speech(
        plain_text.clone(),
        json!({
            "targetMs": target_ms,
            "maxCharacters": max_chars.max(1) as f64,
        }),
    )?;
    let utf16_units: Vec<u16> = plain_text.encode_utf16().collect();
    let mut segments = Vec::with_capacity(raw_segments.len());
    for (idx, seg) in raw_segments.iter().enumerate() {
        let start = seg.get("start").and_then(Value::as_u64).unwrap_or(0) as usize;
        let end = seg.get("end").and_then(Value::as_u64).unwrap_or(0) as usize;
        let clamped_start = start.min(utf16_units.len());
        let clamped_end = end.min(utf16_units.len()).max(clamped_start);
        let seg_text = String::from_utf16_lossy(&utf16_units[clamped_start..clamped_end]);
        let est_ms =
            ac_ported_deepseek::read_aloud::speech_estimate_ms(seg_text.clone()).unwrap_or(0.0);
        segments.push(SpeechSegment {
            index: idx,
            start_utf16: clamped_start,
            end_utf16: clamped_end,
            text: seg_text,
            estimated_ms: est_ms,
        });
    }
    Ok(PreparedSpeech {
        plain_text,
        total_estimated_ms,
        segments,
    })
}

/// Extracts and validates fenced `action-card` JSON proposals from assistant Markdown
/// via `ac_ported_deepseek::action_cards::action_card_fences`.
pub fn parse_action_cards(markdown: &str) -> Result<Vec<Value>, String> {
    let fences = ac_ported_deepseek::action_cards::action_card_fences(markdown.to_string())?;
    let mut cards = Vec::new();
    for raw in fences {
        let Ok(val) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let Some(obj) = val.as_object() else {
            continue;
        };
        let action = obj
            .get("action")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let title = obj
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let brief = obj
            .get("brief")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let details = obj.get("details").filter(|d| d.is_object());
        if let (Some(a), Some(t), Some(b), Some(d)) = (action, title, brief, details) {
            cards.push(json!({
                "action": a,
                "title": t,
                "brief": b,
                "details": d,
            }));
        }
    }
    Ok(cards)
}

/// Initializes a session-level `action-card` projection state via `ac_ported_deepseek::action_cards`.
pub fn init_action_card_projection(origin: &str) -> Value {
    ac_ported_deepseek::action_cards::action_card_projection_init(
        json!({ "origin": origin }),
        0.0,
    )
    .unwrap_or_else(|_| json!({ "offers": true, "view": { "proposals": {}, "decisions": {} } }))
}

/// Applies an assistant text event to the `action-card` projection reducer.
pub fn apply_action_card_assistant_text(
    state: Value,
    seq: u64,
    turn: u64,
    message_id: &str,
    text: &str,
) -> Value {
    let ev = json!({
        "type": "assistant/message",
        "seq": seq,
        "data": {
            "turn": turn,
            "message": {
                "id": message_id,
                "content": [{ "type": "text", "text": text }]
            }
        }
    });
    ac_ported_deepseek::action_cards::action_card_projection_apply(state.clone(), ev)
        .unwrap_or(state)
}

/// Applies a user decision on an action card to the projection reducer.
pub fn apply_action_card_decision(
    state: Value,
    seq: u64,
    card_id: &str,
    action: &str,
    phase: &str,
    data: Option<Value>,
) -> Value {
    let mut payload = json!({
        "cardId": card_id,
        "action": action,
        "phase": phase,
    });
    if let Some(d) = data {
        payload["data"] = d;
    }
    let ev = json!({
        "type": "action-cards/decision",
        "seq": seq,
        "data": payload,
    });
    ac_ported_deepseek::action_cards::action_card_projection_apply(state.clone(), ev)
        .unwrap_or(state)
}

/// Validates structured OpenCode form fields (`validateFields`) via `ac_ported_opencode::form_engine`.
pub fn validate_form_fields(fields: &Value) -> Result<(), String> {
    match ac_ported_opencode::form_engine::validate_fields(fields.clone())? {
        None => Ok(()),
        Some(err) => Err(err),
    }
}

/// Validates a structured form answer object (`validateAnswer`) via `ac_ported_opencode::form_engine`.
pub fn validate_form_answer(fields: &[Value], answer: &Value) -> Result<(), String> {
    match ac_ported_opencode::form_engine::validate_answer(fields.to_vec(), answer.clone())? {
        None => Ok(()),
        Some(err) => Err(err),
    }
}

/// Evaluates whether a conditional form field (`when`) is active for `answer`.
pub fn is_form_field_active(field: &Value, answer: &Value) -> Result<bool, String> {
    ac_ported_opencode::form_engine::is_active(field.clone(), answer.clone())
}

/// Computes a pure revert plan via `ac_ported_opencode::revert_plan::plan_revert`.
pub fn plan_session_revert(
    messages: Vec<Value>,
    session_id: &str,
    message_id: &str,
) -> Result<Value, String> {
    ac_ported_opencode::revert_plan::plan_revert(
        messages,
        session_id.to_string(),
        message_id.to_string(),
    )
}

/// Stages a reversible undo restore plan via `ac_ported_opencode::revert_plan::build_stage_restore`.
pub fn build_staged_revert_restore(input: Value) -> Result<Value, String> {
    ac_ported_opencode::revert_plan::build_stage_restore(input)
}

/// Clears a staged revert (Redo) via `ac_ported_opencode::revert_plan::build_clear_restore`.
pub fn build_clear_revert_restore(revert: Option<Value>) -> Result<Value, String> {
    ac_ported_opencode::revert_plan::build_clear_restore(revert)
}

/// Searches deferred MCP and extended tools via `ac_ported_zcode::gated::tool_search::search_tools`.
pub fn search_deferred_tools(
    query: &str,
    catalog: Vec<Value>,
    max_results: Option<usize>,
) -> Result<Vec<String>, String> {
    let max_val = match max_results {
        Some(n) => json!(n),
        None => json!({ "$undefined": true }),
    };
    ac_ported_zcode::gated::tool_search::search_tools(query.to_string(), catalog, max_val)
}

/// Formats a model-visible MCP qualified tool name via `ac_ported_zcode::gated::tool_search::to_mcp_tool_name`.
pub fn format_mcp_tool_name(server_name: &str, tool_name: &str) -> Result<String, String> {
    ac_ported_zcode::gated::tool_search::to_mcp_tool_name(json!({
        "serverName": server_name,
        "toolName": tool_name,
    }))
}

/// Validates a 5-field cron schedule expression via `ac_ported_zcode::gated::automation_cron`.
pub fn validate_cron_expression(cron_expr: &str) -> Result<bool, String> {
    ac_ported_zcode::gated::automation_cron::is_valid_cron_expr(cron_expr.to_string())
}

/// Computes the next UTC run timestamp (ms) for a cron expression via `ac_ported_zcode::gated::automation_cron`.
pub fn compute_next_cron_run_at(cron_expr: &str, from_ms: i64) -> Result<Option<i64>, String> {
    let next = ac_ported_zcode::gated::automation_cron::compute_next_run_at(
        cron_expr.to_string(),
        from_ms as f64,
    )?;
    Ok(next.map(|v| v.round() as i64))
}

/// Builds a validated relative-delay automation schedule rule via `ac_ported_zcode::gated::automation_cron`.
pub fn build_relative_delay_cron(delay_minutes: u32, from_ms: i64) -> Result<Value, String> {
    ac_ported_zcode::gated::automation_cron::build_relative_delay_schedule(
        f64::from(delay_minutes),
        from_ms as f64,
    )
}

// =========================================================================
// Wave C/D Runtime Engine Bridges
// =========================================================================

pub use ac_ported_kirocrew::tool_call_title::{
    classify_shell_command, classify_tool_call, derive_tool_call_title, humanize_tool_name,
    ClassifiedToolCall, DerivedToolTitle, ToolCallTitleInput,
};
pub use ac_ported_opencode::activity_calendar::{
    activity_calendar, activity_calendar_json, activity_calendar_utc,
    activity_calendar_with_offset, activity_calendar_with_offset_json, ActivityCalendar,
    ActivityCalendarInput, ActivityCell, ActivityDay, ActivityMonth,
};

/// Derives a crisp human-readable title for any AndroidCode tool call via
/// `ac_ported_kirocrew::tool_call_title::derive_tool_call_title`
/// (e.g., `"Read src/lib.rs"`, `"Run cargo test"`, `"Search pattern"`).
pub fn derive_human_tool_title(tool_name: &str, args: &Value, cwd: &Path) -> DerivedToolTitle {
    let (mapped_tool, kind, is_shell, mcp_server) = if let Some(rest) =
        tool_name.strip_prefix("mcp__")
    {
        let (srv, tool) = rest.split_once("__").unwrap_or((rest, tool_name));
        (
            tool.to_string(),
            "other".to_string(),
            false,
            srv.to_string(),
        )
    } else {
        match tool_name {
            "shell_exec" => ("bash".to_string(), "execute".to_string(), true, String::new()),
            "read_file" => ("read_file".to_string(), "read".to_string(), false, String::new()),
            "write_file" => ("write_file".to_string(), "edit".to_string(), false, String::new()),
            "apply_patch" | "multi_edit" => {
                ("edit_file".to_string(), "edit".to_string(), false, String::new())
            }
            "grep" => ("grep".to_string(), "search".to_string(), false, String::new()),
            "glob" => ("glob".to_string(), "search".to_string(), false, String::new()),
            "web_fetch" => ("web_fetch".to_string(), "fetch".to_string(), false, String::new()),
            "web_search" => ("web_search".to_string(), "search".to_string(), false, String::new()),
            other => (other.to_string(), "other".to_string(), false, String::new()),
        }
    };

    // Normalize `path` -> `file_path` copy if needed so KiroCrew native classifiers see it cleanly
    let mut normalized_input = args.clone();
    if let Some(obj) = normalized_input.as_object_mut() {
        if !obj.contains_key("file_path") {
            if let Some(p) = obj.get("path").cloned() {
                obj.insert("file_path".to_string(), p);
            }
        }
    }

    let inp = ToolCallTitleInput {
        title: String::new(),
        kind,
        raw_input: Some(normalized_input),
        is_shell,
        tool_name: mapped_tool,
        mcp_server,
        cwd: cwd.to_string_lossy().into_owned(),
    };
    derive_tool_call_title(&inp)
}

/// Extracts `::visualize{...}` GenUI directives from assistant prose via
/// `ac_ported_zcode::gated::gen_ui_directives`.
pub fn extract_visualize_directives(markdown: &str) -> Result<Vec<Value>, String> {
    ac_ported_zcode::gated::gen_ui_directives::extract_assistant_directives(
        markdown.to_string(),
        "visualize".to_string(),
        json!({}),
    )
}

/// Projects text & `::visualize{...}` GenUI references (excluding code blocks) via
/// `ac_ported_zcode::gated::gen_ui_directives::project_gen_ui_references`.
pub fn project_gen_ui_references(text: &str, completed: bool) -> Result<Vec<Value>, String> {
    ac_ported_zcode::gated::gen_ui_directives::project_gen_ui_references(
        text.to_string(),
        completed,
    )
}

/// Stateful `TweakPanel` reducer wrapping `ac_ported_zcode::gated::gen_ui_directives`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenUiTweakPanel {
    state: Value,
}

impl Default for GenUiTweakPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl GenUiTweakPanel {
    pub fn new() -> Self {
        Self {
            state: json!({
                "registrations": [],
                "selection": Value::Null,
            }),
        }
    }

    pub fn state(&self) -> &Value {
        &self.state
    }

    pub fn parse_message(input: Value) -> Result<Value, String> {
        ac_ported_zcode::gated::gen_ui_directives::parse_gen_ui_tweak_message(input)
    }

    pub fn apply_message(&mut self, input: Value) -> Result<Value, String> {
        let res = ac_ported_zcode::gated::gen_ui_directives::reduce_gen_ui_tweak_message(
            self.state.clone(),
            input,
        )?;
        if let Some(next_state) = res.get("state").cloned() {
            self.state = next_state;
        }
        Ok(res)
    }

    pub fn groups(&self) -> Result<Vec<Value>, String> {
        ac_ported_zcode::gated::gen_ui_directives::project_gen_ui_tweak_groups(self.state.clone())
    }

    pub fn build_annotation(&self, values: Value) -> Result<Value, String> {
        ac_ported_zcode::gated::gen_ui_directives::build_gen_ui_tweak_annotation(
            self.state.clone(),
            values,
        )
    }

    pub fn original_values(&self) -> Result<Value, String> {
        let groups = self.groups()?;
        ac_ported_zcode::gated::gen_ui_directives::extract_gen_ui_original_tweak_values(groups)
    }
}

/// Builds a comprehensive usage analytics snapshot (heatmap, cache hit rate, model/tool error rates)
/// via `ac_ported_zcode::gated::usage_rollup::build_app_usage_snapshot`.
pub fn build_usage_rollup_snapshot(result: Value, opts: Value) -> Result<Value, String> {
    ac_ported_zcode::gated::usage_rollup::build_app_usage_snapshot(result, opts)
}

/// Builds a model pie-chart view model via `ac_ported_zcode::gated::usage_rollup`.
pub fn build_usage_model_pie_chart(
    models: Vec<Value>,
    unknown_label: &str,
    other_label: &str,
) -> Result<Value, String> {
    ac_ported_zcode::gated::usage_rollup::build_app_usage_model_pie_chart_view_model(
        models,
        unknown_label.to_string(),
        other_label.to_string(),
    )
}

/// Builds a daily model trend rollup via `ac_ported_zcode::gated::usage_rollup`.
pub fn build_daily_model_trend_rollup(
    models: Vec<Value>,
    daily_model_usage: Vec<Value>,
    unknown_label: &str,
) -> Result<Value, String> {
    ac_ported_zcode::gated::usage_rollup::build_app_usage_daily_model_trend_rollup(
        models,
        daily_model_usage,
        unknown_label.to_string(),
    )
}

/// Computes a 0..=4 usage heatmap intensity level via `ac_ported_zcode::gated::usage_rollup`.
pub fn usage_heatmap_level(tokens: f64, max: f64) -> Result<Value, String> {
    ac_ported_zcode::gated::usage_rollup::heatmap_level_for(tokens, max)
}

/// Converts a UTC day index to `YYYY-MM-DD` via `ac_ported_zcode::gated::usage_rollup`.
pub fn usage_day_index_to_date(day_index: f64) -> Result<String, String> {
    ac_ported_zcode::gated::usage_rollup::day_index_to_date(day_index)
}

/// Live session performance telemetry tracker wrapping `ac_ported_deepseek::session_stats`
/// (parallel `toolSpanUnion`, TTFT, decode tok/s, cache-hit %, and human-readable formatters).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionStatsTracker {
    state: Value,
}

impl Default for SessionStatsTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionStatsTracker {
    pub fn new() -> Self {
        let init = ac_ported_deepseek::session_stats::session_stats_init().unwrap_or_else(|_| {
            json!({
                "turns": 0,
                "steps": 0,
                "llmMs": 0,
                "toolMs": 0,
                "ttftMs": 0,
                "ttftSteps": 0,
                "decodeMs": 0,
                "decodeTokens": 0,
                "lastTurn": Value::Null,
                "openStep": Value::Null,
                "pendingCalls": {},
            })
        });
        Self { state: init }
    }

    pub fn apply_event(&mut self, event: Value) -> Result<Value, String> {
        let next = ac_ported_deepseek::session_stats::session_stats_apply(
            self.state.clone(),
            event,
        )?;
        self.state = next;
        self.view()
    }

    pub fn record_step_start(&mut self, turn: u64, step: u64, time_ms: i64) -> Result<Value, String> {
        self.apply_event(json!({
            "type": "step/start",
            "time": time_ms as f64,
            "data": { "turn": turn as f64, "step": step as f64 }
        }))
    }

    pub fn record_step_end(&mut self, turn: u64, step: u64, time_ms: i64) -> Result<Value, String> {
        self.apply_event(json!({
            "type": "step/end",
            "time": time_ms as f64,
            "data": { "turn": turn as f64, "step": step as f64 }
        }))
    }

    pub fn record_assistant_message(
        &mut self,
        turn: u64,
        step: u64,
        first_token_ms: Option<i64>,
        end_ms: i64,
        output_tokens: u64,
    ) -> Result<Value, String> {
        let stream = match first_token_ms {
            Some(ft) => json!([{
                "type": "chunk",
                "time": ft as f64,
                "chunk": { "type": "text-delta", "index": 0, "text": "" }
            }]),
            None => json!([]),
        };
        let data = json!({
            "turn": turn as f64,
            "step": step as f64,
            "stream": stream,
            "usage": { "outputTokens": output_tokens as f64 },
        });
        self.apply_event(json!({
            "type": "assistant/message",
            "time": end_ms as f64,
            "data": data,
        }))
    }

    pub fn record_tool_start(&mut self, call_id: &str, time_ms: i64) -> Result<Value, String> {
        self.apply_event(json!({
            "type": "tool/call",
            "time": time_ms as f64,
            "data": { "callId": call_id }
        }))
    }

    pub fn record_tool_end(&mut self, call_id: &str, time_ms: i64) -> Result<Value, String> {
        self.apply_event(json!({
            "type": "tool/result",
            "time": time_ms as f64,
            "data": { "message": { "source": { "callId": call_id } } }
        }))
    }

    pub fn view(&self) -> Result<Value, String> {
        ac_ported_deepseek::session_stats::session_stats_view(self.state.clone())
    }

    pub fn state(&self) -> &Value {
        &self.state
    }
}

/// Computes merged parallel tool execution span duration via `ac_ported_deepseek::session_stats::tool_span_union`.
pub fn compute_tool_span_union(calls: &[Value]) -> Result<Value, String> {
    ac_ported_deepseek::session_stats::tool_span_union(Value::Array(calls.to_vec()))
}

/// Computes cache hit rate percentage from a usage object via `ac_ported_deepseek::session_stats::cache_hit_rate`.
pub fn compute_session_cache_hit_rate(usage: Value) -> Result<Value, String> {
    ac_ported_deepseek::session_stats::cache_hit_rate(usage)
}

/// Formats session stats metrics cleanly (`ms`, `tokens`, `tok/s`, `%`).
pub fn format_session_stats_summary(view: &Value) -> String {
    let llm_ms = view.get("llmMs").and_then(Value::as_f64);
    let tool_ms = view.get("toolMs").and_then(Value::as_f64);
    let decode_toks = view.get("decodeTokens").and_then(Value::as_f64);
    let decode_ms = view.get("decodeMs").and_then(Value::as_f64);
    let tps = match (decode_toks, decode_ms) {
        (Some(t), Some(ms)) if ms > 0.0 => Some(t * 1000.0 / ms),
        _ => None,
    };
    let llm_s = ac_ported_deepseek::session_stats::format_ms(llm_ms)
        .unwrap_or_else(|_| "—".to_string());
    let tool_s = ac_ported_deepseek::session_stats::format_ms(tool_ms)
        .unwrap_or_else(|_| "—".to_string());
    let tok_s = ac_ported_deepseek::session_stats::format_tokens(decode_toks)
        .unwrap_or_else(|_| "—".to_string());
    let tps_s = ac_ported_deepseek::session_stats::format_tps(tps)
        .unwrap_or_else(|_| "—".to_string());
    format!("LLM: {llm_s} | Tools: {tool_s} | Output: {tok_s} tok ({tps_s})")
}

/// Builds a GitHub-style Monday-first activity contribution calendar grid via
/// `ac_ported_opencode::activity_calendar`.
pub fn build_activity_calendar(
    activity: Vec<ActivityDay>,
    from_ms: i64,
    to_ms: i64,
    max_weeks: usize,
) -> Result<ActivityCalendar, String> {
    activity_calendar_utc(&ActivityCalendarInput {
        activity,
        from: from_ms as f64,
        to: to_ms as f64,
        max_weeks: max_weeks.clamp(1, 53) as f64,
    })
}

/// Imports a DeepSeek Chat JSON export file: parses schema, selects the active conversation
/// branch, converts messages, and strips `CONTENT_FILTER` fragments via
/// `ac_ported_deepseek::chat_import`.
pub fn import_deepseek_chat_json(
    raw_json: &str,
    options: Option<Value>,
) -> Result<Value, String> {
    let raw_val: Value =
        serde_json::from_str(raw_json).map_err(|e| format!("invalid chat export JSON: {e}"))?;
    let parsed_file = ac_ported_deepseek::chat_import::parse_session_file(raw_val)?;
    let branch = ac_ported_deepseek::chat_import::select_branch(parsed_file.clone())?;
    let opts = options.unwrap_or_else(|| json!({ "idPrefix": "imp-", "maxTitleBytes": 80 }));
    let converted = ac_ported_deepseek::chat_import::convert_conversation(parsed_file, opts)?;
    Ok(json!({
        "branch_length": branch.len(),
        "conversation": converted,
    }))
}

/// Parses a DeepSeek Chat export manifest JSON object via `ac_ported_deepseek::chat_import::parse_manifest`.
pub fn parse_deepseek_export_manifest(raw_json: &str) -> Result<Value, String> {
    let raw_val: Value =
        serde_json::from_str(raw_json).map_err(|e| format!("invalid manifest JSON: {e}"))?;
    ac_ported_deepseek::chat_import::parse_manifest(raw_val)
}

/// Parses a DeepSeek Chat export session index JSON array via `ac_ported_deepseek::chat_import::parse_session_index`.
pub fn parse_deepseek_session_index(raw_json: &str) -> Result<Vec<Value>, String> {
    let raw_val: Value =
        serde_json::from_str(raw_json).map_err(|e| format!("invalid session index JSON: {e}"))?;
    ac_ported_deepseek::chat_import::parse_session_index(raw_val)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn all_five_ported_crates_interoperate_cleanly_in_ac_agent() {
        // 1. TokenEconomizer gated pricing & accounting HUD formatting
        let eff = gated_effective_tokens("claude-sonnet-4-6", 1000, 5000, 200, 300).unwrap();
        assert!((eff - 3250.0).abs() < 1e-6);
        assert_eq!(format_tokens_hud(Some(512)), "512");
        assert_eq!(format_tokens_hud(Some(340_000)), "340.0k");
        assert_eq!(format_tokens_hud(Some(999_950)), "1.0M");
        assert_eq!(format_tokens_hud(None), "n/a");

        // 2. ZCode gated frontmatter & tool summary
        let fm = parse_subagent_profile_frontmatter(
            "---\nname: reviewer\ndescription: Code reviewer\n---\nPrompt body",
        )
        .unwrap();
        assert_eq!(fm["values"]["name"], json!("reviewer"));

        // 3. DeepSeek + OpenCode title normalization, output_retention, context_usage & partial JSON
        let title = normalize_session_title_with_fallback("\x1b[32m  Fix   parser  \x1b[0m", 64, 0);
        assert_eq!(title, "Fix parser");
        let fallback = normalize_session_title_with_fallback("   ", 64, 0);
        assert_eq!(fallback, "New session - 1970-01-01T00:00:00.000Z");
        let retained = retain_head_tail_utf8("Xin chào tiếng Việt 😀 — middle — kết thúc!", 12, 12);
        assert!(!retained.contains('\u{FFFD}'));
        assert!(retained.contains("bytes omitted"));
        let cls = classify_tool_for_context_usage("read_file", Some(&json!({"path": "src/lib.rs"})), None);
        assert_eq!(cls.cat, BucketId::Files);
        assert_eq!(cls.label, "src/lib.rs");

        let pj = inspect_streaming_tool_args(
            &[r#"{"path":"src/main.rs","content":"fn main() {"#],
            vec!["path".into(), "content".into()],
        )
        .unwrap();
        assert_eq!(pj["isSealed"], json!(false));
        assert_eq!(pj["steps"][0]["state"]["closed"], json!(false));
        assert_eq!(pj["steps"][0]["state"]["invalid"], json!(false));

        // Image media type follows the bytes, not the declared kind
        let png: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D];
        assert_eq!(resolve_image_media_type("image_jpeg", png), "image/png");
        assert_eq!(resolve_image_media_type("image_png", b"not an image"), "image/png");
        assert_eq!(resolve_image_media_type("image_jpeg", b""), "image/jpeg");

        // 4. OpenCode UTF-16 tail clipper
        assert_eq!(clip_utf16_tail("hello😀world", 5), "world");

        // 5. KiroCrew raster MIME sniffer, streaming steering ack stripper, & Markdown table renderer
        let png_sig: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        assert_eq!(
            sniff_attachment_raster_mime(png_sig).unwrap().as_deref(),
            Some("image/png")
        );
        let mut filter = SteerAckStreamFilter::default();
        let mut streamed = String::new();
        streamed.push_str(&filter.push("[STEER"));
        streamed.push_str(&filter.push("ING steer-a1: got it] Continuing now."));
        streamed.push_str(&filter.finish());
        assert_eq!(streamed.trim(), "Continuing now.");

        let tbl =
            render_markdown_tables_for_mobile("| A | B |\n|---|---|\n| 1 | 2 |\n", "code").unwrap();
        assert!(tbl.contains("A") && tbl.contains("1"));
    }
}
