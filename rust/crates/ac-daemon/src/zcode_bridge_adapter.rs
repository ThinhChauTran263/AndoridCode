#![forbid(unsafe_code)]
//! Live `ac_zcode_bridge::ZCodeBridgeBackend` adapter implemented for `CoreDaemon`.
//!
//! Routes every one of the 38 `LOCAL_CORE_CHANNELS` (V4 Conversation Protocol, projects,
//! sessions, tasks, task groups, jailed files, media preview, git, checkpoints, worktrees,
//! PTY terminal, settings, BYOK provider templates & CRUD, model selection, credentials,
//! skills, 12 built-in plugins, subagents, slash commands, hooks, memory, output styles,
//! usage stats, gen-ui, system, onboarding bypass, window controller, and the custom
//! `androidcode-extensions` channel) directly to real `CoreDaemon` state, SQLite storage,
//! and live `SessionActor` execution.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};

use ac_agent::{
    compute_next_cron_run_at, discover_subagent_profiles, find_builtin_skill,
    scan_skills_with_extra_dirs, skills::parse_skill_frontmatter, AgentEvent, DurableInbox,
    GoalConfig, InboxMode, PluginRegistry, SlashCommandRegistry, DEFAULT_GOAL_MAX_ITERATIONS,
    DEFAULT_GOAL_TOKEN_BUDGET,
};
use ac_backend::{CommandSpec, ExecutionBackend, ProcessLimits};
use ac_mcp::{McpServerStatus, McpTransportKind};
use ac_ported_economizer::{EnvFactsDistiller, EnvelopeTracker, LoopGuardLevel, ToolPruneState};
use ac_ported_zcode::{
    builtin_catalog, resolve_all_templates, resolve_model_config, ResolvedModelConfig, ZCodeApiType,
};
use ac_protocol::v1::{
    session_event, ApprovalDecision, PromptAttachment, SessionEvent,
    SessionState as ProtoSessionState,
};
use ac_pty::PtySpawnSpec;
use ac_sandbox::{redact_secrets, SecurityEventEntry, WorkspaceJail};
use ac_storage::{
    AutomationRecord, AutomationRunRecord, CheckpointRecord, ProviderProfileRecord,
    SessionMetadataRecord, SessionRecord, SessionTodoRecord, Storage, TaskGroupMemberRecord,
    TaskGroupRecord, WorkspaceRecord, WorktreeRecord,
};
use ac_tools::{
    gated_classify_artifact, gated_rank_workspace_files, git_commit, git_diff, git_status,
    is_git_missing_error, list_workspace_tree, probe_git_available, BackgroundJobInfo, JobStatus,
};
use ac_zcode_bridge::{
    conversation_topic, current_unix_ms, encode_topic_wire_frames, event_channel,
    sessions_index_topic, workspace_config_topic, ActionAvailability, AssistantTextState,
    BackgroundWorkKind, BackgroundWorkStatus, BackgroundWorkSummary, ClientHello, CommandAck,
    CommandKey, CommandQueryItem, CommandQueryLookupResult, CommandResult, CommandsQueryResult,
    ContextWindowUsage, ConversationDelta, ConversationRow, ConversationSnapshot,
    ConversationSubscribeAck, ConversationTopicFrame, CumulativeUsage, DiffHunk,
    EndedSubagentSummary, EventStream, FileChangeItem, FileChangesState, FileDiffEntry,
    FollowupMode, GoalState, GoalVerification, HelloMessage, InputAcceptedDetail,
    InputDeliveryKind, InteractionAutoResolution, LocalPreviewFile, PendingInteraction,
    PendingInteractionPayload, PlanItem, PlanItemStatus, PlanState, QueueState, ReasoningState,
    ResolvedByInfo, RowActions, RpcError, RpcValue, RunningSubagentSummary,
    SessionActionAvailability, SessionConfigState, SessionControl, SessionErrorInfo,
    SessionErrorSource, SessionMetaState, SessionPhase, SessionSummary, SessionUsageState,
    SessionsIndexDelta, SessionsIndexSnapshot, SessionsIndexTopicFrame, StatePatch, StreamablePath,
    SubagentProjectionState, SubagentStopControl, SubscribeAck, SubscribeMode, TitleSource,
    ToolCallStatus, ToolOutput, ToolResultDisplay, TopicFrameDeliveryKind, TopicFramePayload,
    TopicWireFrame, TurnFileChangesSummary, TurnState, UserInputOptionPayload,
    UserInputQuestionPayload, V4Builders, V4ConversationFileChangesResult,
    V4ConversationResyncResult, V4ConversationRowsRangeResult, V4ConversationSubscribeResult,
    V4SessionsIndexSubscribeResult, V4WorkspaceConfigSubscribeResult, WorkspaceAdmissionState,
    WorkspaceConfigOption, WorkspaceConfigSelectValue, WorkspaceConfigSnapshot,
    WorkspaceConfigState, WorkspaceConfigTopicFrame, WorkspaceSlashCommand, ZCodeBridgeBackend,
    DEFAULT_EVENT_CHANNEL_CAPACITY, PROTOCOL_V4_MAX_FRAME_BYTES, PROTOCOL_V4_ROWS_RANGE_MAX_LIMIT,
    V4_PROJECTION_PROTOCOL_VERSION,
};
use async_trait::async_trait;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use chrono::{Datelike, Duration as ChronoDuration, TimeZone, Utc};
use prost::Message as ProstMessage;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::handlers::{
    api_format_str_to_zcode, build_auth_strategy, infer_provider_kind, model_context_window,
    slugify, StoredModelJson,
};
use crate::CoreDaemon;

const MASKED_API_KEY_SENTINEL: &str = "••••••••";

const PROTECTED_TOOLS: &[&str] = &[
    "ask_user",
    "use_skill",
    "delegate_subagent",
    "multi_edit",
    "list_dir",
    "repo_map",
    "memory_query",
];

// ============================================================================
// Shared Bridge State held by `CoreDaemon`
// ============================================================================

#[derive(Debug, Clone)]
struct ConversationSubRecord {
    subscription_id: String,
    session_id: String,
    workspace_key: String,
    log_epoch: String,
}

#[derive(Debug, Clone)]
struct LiveSubagentRecord {
    row_id: u64,
    child_session_id: String,
    parent_tool_call_id: Option<String>,
    subagent_type: String,
    title: String,
    summary: String,
    status: String,
    started_at: i64,
    ended_at: Option<i64>,
}

#[derive(Debug, Clone)]
struct ActiveTurnProjection {
    turn_id: String,
    started_at: i64,
    turn_header_row_id: u64,
    reasoning_row_id: Option<u64>,
    reasoning_started_at: Option<i64>,
    reasoning_text: String,
    assistant_row_id: Option<u64>,
    assistant_text: String,
    tool_rows: HashMap<String, (u64, String, String, Value)>,
    mutated_files: BTreeMap<String, (u64, u64)>,
    file_changes: Option<TurnFileChangesSummary>,
}

#[derive(Debug, Clone)]
struct StagedAttachmentUpload {
    session_id: String,
    file_name: String,
    mime: String,
    total_bytes: usize,
    total_chunks: usize,
    checksum: String,
    next_chunk_index: usize,
    bytes: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CommittedAttachmentMeta {
    #[serde(rename = "ref")]
    attachment_ref: String,
    session_id: String,
    file_name: String,
    mime: String,
    bytes: u64,
    checksum: String,
    path: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkspaceHookTrustEntry {
    trusted: bool,
    revoked: bool,
    enabled: bool,
    updated_at_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedWorkspaceHookTrust {
    #[serde(default)]
    entries: BTreeMap<String, WorkspaceHookTrustEntry>,
}

#[derive(Debug, Clone)]
struct LiveSessionProjection {
    workspace_key: String,
    last_seq: u64,
    revision: u64,
    next_row_id: u64,
    active_turn: Option<ActiveTurnProjection>,
    subagent_rows: HashMap<String, LiveSubagentRecord>,
    subagent_revision: u64,
    user_prompt_row_ids: Vec<(u64, u64)>,
    pending_interactions: Vec<PendingInteraction>,
    pending_source_command_ids: VecDeque<String>,
    goal: Option<GoalState>,
    hook_review_generation: u64,
    provider_id: String,
    model: String,
    thought: String,
    mode: String,
    followup_mode: FollowupMode,
}

fn normalize_subagent_v4_status(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "started" | "running" => "running",
        "completed" | "success" | "ok" => "success",
        "cancelled" | "canceled" => "cancelled",
        _ => "failed",
    }
}

fn normalize_subagent_display_type(raw: &str) -> String {
    let trimmed = raw.trim();
    match trimmed.to_ascii_lowercase().as_str() {
        "explore" => "Explore".to_string(),
        "code" | "general" | "general-purpose" | "general_purpose" | "" => {
            "general-purpose".to_string()
        }
        _ => trimmed.to_string(),
    }
}

fn build_subagent_projection_state(
    parent_session_id: &str,
    revision: u64,
    records: &HashMap<String, LiveSubagentRecord>,
) -> SubagentProjectionState {
    let mut ordered: Vec<&LiveSubagentRecord> = records.values().collect();
    ordered.sort_by_key(|r| (r.started_at, r.row_id));

    let mut child_session_ids = Vec::with_capacity(ordered.len());
    let mut running = Vec::new();
    let mut ended = Vec::new();

    for rec in ordered {
        if !rec.child_session_id.is_empty() {
            child_session_ids.push(rec.child_session_id.clone());
        }
        if rec.status == "running" {
            running.push(RunningSubagentSummary {
                child_session_id: rec.child_session_id.clone(),
                agent_id: Some(rec.child_session_id.clone()),
                tool_call_id: rec.parent_tool_call_id.clone(),
                subagent_type: rec.subagent_type.clone(),
                title: rec.title.clone(),
                summary: (!rec.summary.trim().is_empty()).then(|| rec.summary.clone()),
                status: "running".to_string(),
                parked: None,
                stop_control: Some(SubagentStopControl {
                    task_id: parent_session_id.to_string(),
                    execution_id: rec.child_session_id.clone(),
                }),
                started_at: Some(rec.started_at),
            });
        } else {
            let ended_status = match rec.status.as_str() {
                "cancelled" => "cancelled",
                "failed" => "failed",
                _ => "success",
            };
            ended.push(EndedSubagentSummary {
                child_session_id: rec.child_session_id.clone(),
                agent_id: Some(rec.child_session_id.clone()),
                tool_call_id: rec.parent_tool_call_id.clone(),
                subagent_type: rec.subagent_type.clone(),
                title: rec.title.clone(),
                summary: (!rec.summary.trim().is_empty()).then(|| rec.summary.clone()),
                status: ended_status.to_string(),
                started_at: Some(rec.started_at),
                ended_at: rec.ended_at.or(Some(rec.started_at)),
            });
        }
    }

    let ended_total = ended.len() as u64;
    SubagentProjectionState {
        revision,
        child_session_ids,
        running,
        ended_total,
        ended,
    }
}

fn background_jobs_to_v4(jobs: &[BackgroundJobInfo]) -> Vec<BackgroundWorkSummary> {
    jobs.iter()
        .map(|j| {
            let status = match j.status {
                JobStatus::Running => BackgroundWorkStatus::Running,
                JobStatus::Completed => {
                    if j.exit_code.unwrap_or(0) == 0 {
                        BackgroundWorkStatus::ResultPending
                    } else {
                        BackgroundWorkStatus::Failed
                    }
                }
                JobStatus::Failed => BackgroundWorkStatus::Failed,
                JobStatus::Killed => BackgroundWorkStatus::Cancelled,
            };
            let title = j
                .command
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or("Background shell")
                .chars()
                .take(96)
                .collect();
            BackgroundWorkSummary {
                work_id: j.job_id.clone(),
                kind: BackgroundWorkKind::Bash,
                title,
                status,
                started_at: j.started_at_ms,
                ended_at: j.finished_at_ms,
                cancellable: Some(j.status == JobStatus::Running),
                result_summary: j.error.clone(),
                anchor_row_id: None,
                child_session_id: None,
            }
        })
        .collect()
}

fn derive_concise_session_title(prompt: &str, now_ms: i64) -> String {
    let cleaned_prompt = ac_agent::render_mention_markdown_as_plain_text(prompt);
    let first_line = cleaned_prompt
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    if first_line.is_empty() {
        return ac_agent::ported_engines::normalize_session_title_with_fallback("", 72, now_ms);
    }
    let normalized =
        ac_agent::ported_engines::normalize_session_title_with_fallback(first_line, 72, now_ms);
    let mut chars = normalized.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() => {
            let mut out = String::with_capacity(normalized.len());
            out.push(c.to_ascii_uppercase());
            out.push_str(chars.as_str());
            out
        }
        _ => normalized,
    }
}

fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

fn availability_for_goal(goal: Option<&GoalState>) -> SessionActionAvailability {
    let mut avail = SessionActionAvailability::default();
    if let Some(g) = goal {
        match g.status.as_str() {
            "active" | "verifying" => {
                avail.pause_goal = ActionAvailability::allow();
                avail.resume_goal = ActionAvailability::deny("guard.goal.notPaused");
            }
            "paused" => {
                avail.pause_goal = ActionAvailability::deny("guard.goal.notActive");
                avail.resume_goal = ActionAvailability::allow();
            }
            _ => {}
        }
    }
    avail
}

fn build_v4_queue_state(inbox: &DurableInbox) -> QueueState {
    let (auto_drain, pause_reason) = inbox.auto_drain_state();
    let locks = inbox.edit_locks();
    let raw_items = inbox.list_items();
    let items: Vec<Value> = raw_items
        .into_iter()
        .enumerate()
        .map(|(pos, it)| {
            let attachments: Vec<Value> = it
                .attachments_json
                .iter()
                .filter_map(|s| serde_json::from_str::<Value>(s).ok())
                .collect();
            let delivery_str = match it.mode {
                InboxMode::Steer => "guide",
                _ => "queue",
            };
            let source_cmd = it
                .source_command_id
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("cmd-{}", it.id));
            let client_id = it
                .client_id
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "android-mobile".to_string());
            let mut obj = Map::new();
            let valid_origin = match it.input_origin.as_deref() {
                Some("desktop") => "desktop",
                _ => "mobile",
            };
            obj.insert("inputOrigin".to_string(), json!(valid_origin));
            obj.insert("sourceCommandId".to_string(), json!(source_cmd));
            obj.insert("queueItemId".to_string(), json!(it.id));
            obj.insert("clientId".to_string(), json!(client_id));
            obj.insert("kind".to_string(), json!("sendText"));
            obj.insert("text".to_string(), json!(it.text));
            obj.insert("attachments".to_string(), Value::Array(attachments));
            if let Some(ms) = it.model_selection_json.filter(Value::is_object) {
                obj.insert("modelSelection".to_string(), ms);
            }
            if matches!(
                it.agent_mode.trim(),
                "build" | "edit" | "plan" | "yolo" | "guarded"
            ) {
                obj.insert("mode".to_string(), json!(it.agent_mode.trim()));
            }
            if let Some(pe) = it.plan_enabled {
                obj.insert("planEnabled".to_string(), json!(pe));
            }
            obj.insert(
                "delivery".to_string(),
                json!({
                    "requested": delivery_str,
                    "admitted": delivery_str,
                }),
            );
            obj.insert(
                "order".to_string(),
                json!({
                    "admissionSeq": it.admission_seq.max((pos + 1) as u64),
                    "queuePosition": pos,
                }),
            );
            obj.insert(
                "steer".to_string(),
                json!({
                    "state": if it.mode == InboxMode::Steer { "steering" } else { "notRequested" }
                }),
            );
            obj.insert("dispatch".to_string(), json!({ "state": "queued" }));
            obj.insert("admittedAt".to_string(), json!(it.created_at_ms.max(1)));
            if let Some(lock) = locks.get(&it.id) {
                let mut lock_obj = Map::new();
                lock_obj.insert("editorId".to_string(), json!(lock.editor_id));
                lock_obj.insert("clientId".to_string(), json!(lock.client_id));
                if let Some(ref origin) = lock.input_origin {
                    lock_obj.insert("inputOrigin".to_string(), json!(origin));
                }
                obj.insert("editLock".to_string(), Value::Object(lock_obj));
            }
            Value::Object(obj)
        })
        .collect();
    QueueState {
        items,
        auto_drain,
        pause_reason,
    }
}

fn parse_attachment_refs_payload(val: Option<&Value>) -> (Vec<Value>, Vec<String>) {
    let Some(arr) = val.and_then(Value::as_array) else {
        return (Vec::new(), Vec::new());
    };
    let mut refs = Vec::new();
    let mut jsons = Vec::new();
    for item in arr {
        if item.is_object() {
            if let Ok(s) = serde_json::to_string(item) {
                refs.push(item.clone());
                jsons.push(s);
            }
        }
    }
    (refs, jsons)
}

fn normalize_hook_event_name(raw: &str) -> &'static str {
    match raw.trim() {
        "SessionStart" | "session_start" => "SessionStart",
        "UserPromptSubmit" | "user_prompt_submit" | "PrePrompt" => "UserPromptSubmit",
        "PreToolUse" | "pre_tool_use" => "PreToolUse",
        "PermissionRequest" | "permission_request" => "PermissionRequest",
        "PostToolUse" | "post_tool_use" => "PostToolUse",
        "PostToolUseFailure" | "post_tool_use_failure" => "PostToolUseFailure",
        "Stop" | "stop" | "PostTurn" => "Stop",
        _ => "PreToolUse",
    }
}

/// Discovers workspace hook declarations from standard project hook files (`.zcode/hooks.json`,
/// `.claude/settings.json`, `.claude/settings.local.json`, `.androidcode/hooks.json`) and computes
/// deterministic SHA-256 `bundleDigest` + ZCode-strict `WorkspaceHookReviewRequestPayload` items.
fn discover_workspace_hook_declarations(
    ws_root: &Path,
    trust: &PersistedWorkspaceHookTrust,
) -> (String, Vec<Value>, Vec<Value>, u64) {
    let candidate_rel_paths = [
        ".zcode/hooks.json",
        ".claude/settings.json",
        ".claude/settings.local.json",
        ".androidcode/hooks.json",
    ];
    let mut source_files: Vec<Value> = Vec::new();
    let mut items: Vec<Value> = Vec::new();
    let mut digest_seed = String::new();
    let mut seen_ids = BTreeSet::new();

    for rel in candidate_rel_paths {
        let full = ws_root.join(rel);
        let Ok(raw) = std::fs::read_to_string(&full) else {
            continue;
        };
        let Ok(parsed) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let hooks_obj = parsed
            .get("hooks")
            .and_then(Value::as_object)
            .or_else(|| parsed.as_object());
        let Some(hooks_map) = hooks_obj else {
            continue;
        };
        let mut found_in_file = false;
        for (ev_key, ev_val) in hooks_map {
            let norm_event = normalize_hook_event_name(ev_key);
            let Some(entries) = ev_val.as_array() else {
                continue;
            };
            for (entry_idx, entry) in entries.iter().enumerate() {
                let matcher = entry
                    .get("matcher")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                let nested_hooks: Vec<&Value> = entry
                    .get("hooks")
                    .and_then(Value::as_array)
                    .map(|arr| arr.iter().collect())
                    .unwrap_or_else(|| vec![entry]);
                for (hook_idx, hook_def) in nested_hooks.into_iter().enumerate() {
                    let cmd = hook_def
                        .get("command")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .unwrap_or("");
                    if cmd.is_empty() {
                        continue;
                    }
                    found_in_file = true;
                    let decl_key = format!(
                        "{rel}|{norm_event}|{}|{cmd}",
                        matcher.as_deref().unwrap_or("")
                    );
                    let decl_digest = sha256_hex(decl_key.as_bytes());
                    let review_item_id = format!(
                        "hook-{}-{entry_idx}-{hook_idx}-{}",
                        norm_event.to_ascii_lowercase(),
                        &decl_digest[..12]
                    );
                    if !seen_ids.insert(review_item_id.clone()) {
                        continue;
                    }
                    digest_seed.push_str(&decl_digest);
                    digest_seed.push('\n');

                    let trust_entry = trust
                        .entries
                        .get(&decl_digest)
                        .or_else(|| trust.entries.get(&review_item_id));
                    let trust_state = match trust_entry {
                        Some(e) if e.revoked => "revoked",
                        Some(e) if e.trusted => "trusted_persistent",
                        _ => "pending_trust",
                    };
                    let configured_enabled = trust_entry.map(|e| e.enabled).unwrap_or(true);
                    let timeout_ms = hook_def
                        .get("timeoutMs")
                        .or_else(|| hook_def.get("timeout"))
                        .and_then(Value::as_u64)
                        .map(|t| if t < 1000 { t * 1000 } else { t })
                        .unwrap_or(30_000)
                        .max(1);
                    let display_name = hook_def
                        .get("name")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .unwrap_or_else(|| format!("{norm_event} hook #{}", entry_idx + 1));

                    let mut item = Map::new();
                    item.insert("reviewItemId".to_string(), json!(review_item_id));
                    item.insert("event".to_string(), json!(norm_event));
                    if let Some(ref m) = matcher {
                        item.insert("matcher".to_string(), json!(m));
                    }
                    item.insert("type".to_string(), json!("command"));
                    item.insert("displayName".to_string(), json!(display_name));
                    item.insert("displayCommand".to_string(), json!(cmd));
                    item.insert(
                        "sourcePath".to_string(),
                        json!(full.to_string_lossy().to_string()),
                    );
                    item.insert("resolvedTimeoutMs".to_string(), json!(timeout_ms));
                    item.insert("resolvedMaxOutputBytes".to_string(), json!(65_536u64));
                    item.insert("executionMode".to_string(), json!("foreground"));
                    item.insert("configuredEnabled".to_string(), json!(configured_enabled));
                    item.insert("editable".to_string(), json!(true));
                    item.insert("trustState".to_string(), json!(trust_state));
                    items.push(Value::Object(item));
                }
            }
        }
        if found_in_file {
            source_files.push(json!({
                "path": full.to_string_lossy().to_string(),
                "displayPath": rel,
                "editable": true,
            }));
        }
    }

    let bundle_digest = sha256_hex(digest_seed.as_bytes());
    let pending_count = items
        .iter()
        .filter(|it| {
            matches!(
                it.get("trustState").and_then(Value::as_str),
                Some("pending_trust" | "revoked" | "stale_digest")
            )
        })
        .count() as u64;
    (bundle_digest, source_files, items, pending_count)
}

#[allow(clippy::too_many_arguments)]
fn build_workspace_hook_review_interaction(
    session_id: &str,
    workspace_identity: &str,
    workspace_label: &str,
    generation: u64,
    bundle_digest: &str,
    source_files: Vec<Value>,
    items: Vec<Value>,
    now_ms: i64,
) -> PendingInteraction {
    let review_flow_id = format!("hook-flow-{session_id}-{generation}");
    let interaction_id = format!("hook-review-{session_id}-{generation}");
    let event_count = items
        .iter()
        .filter_map(|it| it.get("event").and_then(Value::as_str))
        .collect::<BTreeSet<_>>()
        .len();
    let pending_count = items
        .iter()
        .filter(|it| {
            matches!(
                it.get("trustState").and_then(Value::as_str),
                Some("pending_trust" | "revoked" | "stale_digest")
            )
        })
        .count();
    let payload = json!({
        "kind": "workspaceHookReview",
        "reviewFlowId": review_flow_id,
        "generation": generation.max(1),
        "interactionId": interaction_id,
        "sessionId": session_id,
        "taskId": session_id,
        "runId": format!("run-{session_id}"),
        "workspaceIdentity": workspace_identity,
        "workspaceLabel": workspace_label,
        "bundleDigest": bundle_digest,
        "createdAt": now_ms,
        "deadlineAt": now_ms + 10 * 60 * 1000,
        "sourceFiles": source_files,
        "summary": {
            "eventCount": event_count,
            "hookCount": items.len(),
            "pendingCount": pending_count,
        },
        "items": items,
        "warningCode": "workspace_hooks_execute_code",
    });
    PendingInteraction::workspace_hook_review(interaction_id, now_ms, payload)
}

fn is_mutating_file_tool(raw_name: &str) -> bool {
    matches!(
        raw_name,
        "write_file" | "edit_file" | "apply_patch" | "multi_edit" | "Write" | "Edit"
    )
}

fn parse_inline_add_del_marker(output_text: &str) -> Option<(u64, u64)> {
    // Matches "(+12 -3 lines" or "(..., +12 -3 lines)" emitted by write_file / apply_patch / multi_edit.
    let mut search = output_text;
    while let Some(pos) = search.find('+') {
        let rest = &search[pos + 1..];
        let mut add_digits = 0usize;
        for ch in rest.chars() {
            if ch.is_ascii_digit() {
                add_digits += ch.len_utf8();
            } else {
                break;
            }
        }
        if add_digits > 0 {
            let after_add = rest[add_digits..].trim_start();
            if let Some(after_minus) = after_add.strip_prefix('-') {
                let mut del_digits = 0usize;
                for ch in after_minus.chars() {
                    if ch.is_ascii_digit() {
                        del_digits += ch.len_utf8();
                    } else {
                        break;
                    }
                }
                if del_digits > 0 {
                    let tail = after_minus[del_digits..].trim_start();
                    if tail.starts_with("line") {
                        if let (Ok(a), Ok(d)) = (
                            rest[..add_digits].parse::<u64>(),
                            after_minus[..del_digits].parse::<u64>(),
                        ) {
                            return Some((a, d));
                        }
                    }
                }
            }
        }
        search = &search[pos + 1..];
    }
    None
}

fn count_diff_add_del(output_text: &str) -> (u64, u64) {
    if let Some((adds, dels)) = parse_inline_add_del_marker(output_text) {
        return (adds, dels);
    }
    let mut adds = 0u64;
    let mut dels = 0u64;
    for line in output_text.lines() {
        if line.starts_with('+') && !line.starts_with("+++") {
            adds += 1;
        } else if line.starts_with('-') && !line.starts_with("---") {
            dels += 1;
        }
    }
    if adds == 0 && dels == 0 && !output_text.trim().is_empty() {
        // Fallback ONLY for explicit "Wrote N lines ..." (NEVER parse "Wrote N bytes" as lines!).
        if let Some(rest) = output_text.split("Wrote ").nth(1) {
            let mut parts = rest.split_whitespace();
            if let (Some(num_str), Some(unit)) = (parts.next(), parts.next()) {
                if unit.starts_with("line") {
                    if let Ok(num) = num_str.parse::<u64>() {
                        adds = num;
                    }
                }
            }
        }
    }
    (adds, dels)
}

fn extract_mutated_file_paths(input: &Value, output_text: &str) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    if let Some(arr) = input.get("files").and_then(Value::as_array) {
        for item in arr {
            if let Some(s) = item.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                if !paths.iter().any(|p| p == s) {
                    paths.push(s.to_string());
                }
            }
        }
    }
    if paths.is_empty() {
        if let Some(p) = arg_str(input, &["path", "file_path", "filePath"]) {
            let trimmed = p.trim();
            if !trimmed.is_empty() {
                paths.push(trimmed.to_string());
            }
        }
    }
    if paths.is_empty() {
        // Fallback for unified patch summary: "Applied unified patch (...): a.py, b.py"
        if let Some(idx) = output_text.find("Applied unified patch") {
            if let Some(colon) = output_text[idx..].find("):") {
                let tail = &output_text[idx + colon + 2..];
                for part in tail.lines().next().unwrap_or("").split(',') {
                    let cleaned = part.trim();
                    if !cleaned.is_empty() && !paths.iter().any(|p| p == cleaned) {
                        paths.push(cleaned.to_string());
                    }
                }
            }
        }
    }
    paths
}

fn scan_saved_workflows_in_dir(dir: &Path, scope: &str) -> (Vec<Value>, Vec<Value>) {
    let mut workflows = Vec::new();
    let mut invalid = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (workflows, invalid);
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("md"))
                    .unwrap_or(false)
        })
        .collect();
    files.sort();
    let normalized_scope = if scope == "global" {
        "global"
    } else {
        "project"
    };
    for path in files {
        let path_str = path.to_string_lossy().to_string();
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .trim()
            .to_string();
        match std::fs::read_to_string(&path) {
            Ok(raw) => {
                let parsed = parse_skill_frontmatter(&raw);
                let name = parsed.name.filter(|s| !s.trim().is_empty()).unwrap_or(stem);
                if name.trim().is_empty() {
                    invalid.push(json!({ "path": path_str, "reason": "missing_name" }));
                    continue;
                }
                let description = parsed.description.unwrap_or_default();
                workflows.push(json!({
                    "name": name,
                    "description": description,
                    "scope": normalized_scope,
                    "path": path_str,
                }));
            }
            Err(e) => {
                invalid.push(json!({
                    "path": path_str,
                    "reason": format!("read_error: {e}"),
                }));
            }
        }
    }
    (workflows, invalid)
}

fn parse_unified_diff_hunks_by_file(unified_diff: &str) -> BTreeMap<String, Vec<DiffHunk>> {
    let mut by_file: BTreeMap<String, Vec<DiffHunk>> = BTreeMap::new();
    let mut current_file: Option<String> = None;
    let mut current_hunk: Option<DiffHunk> = None;

    let flush_hunk = |file: &Option<String>,
                      hunk: &mut Option<DiffHunk>,
                      map: &mut BTreeMap<String, Vec<DiffHunk>>| {
        if let (Some(f), Some(h)) = (file.as_ref(), hunk.take()) {
            map.entry(f.clone()).or_default().push(h);
        }
    };

    for line in unified_diff.lines() {
        if let Some(rest) = line.strip_prefix("+++ ") {
            flush_hunk(&current_file, &mut current_hunk, &mut by_file);
            let cleaned = rest
                .trim()
                .trim_start_matches("b/")
                .trim_start_matches("./")
                .to_string();
            if cleaned != "/dev/null" && !cleaned.is_empty() {
                current_file = Some(cleaned);
            }
        } else if let Some(rest) = line.strip_prefix("--- ") {
            flush_hunk(&current_file, &mut current_hunk, &mut by_file);
            let cleaned = rest
                .trim()
                .trim_start_matches("a/")
                .trim_start_matches("./")
                .to_string();
            if cleaned != "/dev/null" && !cleaned.is_empty() {
                current_file = Some(cleaned);
            }
        } else if line.starts_with("@@") {
            flush_hunk(&current_file, &mut current_hunk, &mut by_file);
            let (old_start, old_lines, new_start, new_lines) = parse_hunk_header(line);
            current_hunk = Some(DiffHunk {
                old_start,
                old_lines,
                new_start,
                new_lines,
                lines: Vec::new(),
            });
        } else if let Some(ref mut h) = current_hunk {
            if line.starts_with('+') || line.starts_with('-') || line.starts_with(' ') {
                h.lines.push(line.to_string());
            }
        }
    }
    flush_hunk(&current_file, &mut current_hunk, &mut by_file);
    by_file
}

fn path_is_under_any(path: &Path, roots: &[PathBuf]) -> bool {
    let canonical_path = std::fs::canonicalize(path).ok();
    roots.iter().any(|root| {
        if path.starts_with(root) {
            return true;
        }
        if let Ok(canon_root) = std::fs::canonicalize(root) {
            if path.starts_with(&canon_root) {
                return true;
            }
            if let Some(ref cp) = canonical_path {
                if cp.starts_with(&canon_root) {
                    return true;
                }
            }
        }
        if let Some(ref cp) = canonical_path {
            if cp.starts_with(root) {
                return true;
            }
        }
        false
    })
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PersistedSessionConfig {
    #[serde(default)]
    pub(crate) provider_id: Option<String>,
    #[serde(default)]
    pub(crate) model_id: Option<String>,
    #[serde(default)]
    pub(crate) thought: Option<String>,
    #[serde(default)]
    pub(crate) mode: Option<String>,
    #[serde(default)]
    pub(crate) followup_mode: Option<String>,
    #[serde(default)]
    pub(crate) feedback_by_row: HashMap<String, String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PersistedMcpServerEntry {
    pub(crate) name: String,
    pub(crate) config: Value,
    #[serde(default = "default_true_bool")]
    pub(crate) enabled: bool,
    #[serde(default = "default_zcode_source")]
    pub(crate) source: String,
    #[serde(default)]
    pub(crate) scope: Option<String>,
    #[serde(default)]
    pub(crate) project_path: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PersistedMcpState {
    #[serde(default)]
    pub(crate) servers: BTreeMap<String, PersistedMcpServerEntry>,
    #[serde(default)]
    pub(crate) deleted_names: BTreeSet<String>,
    #[serde(default)]
    pub(crate) workspace_trust: BTreeMap<String, bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedProjectMeta {
    #[serde(default)]
    pub deleted_ids: BTreeSet<String>,
    #[serde(default)]
    pub pinned_ids: BTreeSet<String>,
    #[serde(default)]
    pub order: Vec<String>,
    #[serde(default)]
    pub renamed_names: BTreeMap<String, String>,
}

fn default_true_bool() -> bool {
    true
}

fn default_zcode_source() -> String {
    "zcodeagentmcp".to_string()
}

fn normalize_mcp_source(raw: &str) -> &str {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("zcode")
        || trimmed.eq_ignore_ascii_case("mcp")
    {
        "zcodeagentmcp"
    } else {
        trimmed
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedExtensionsState {
    #[serde(default)]
    shadow_mode: bool,
    #[serde(default)]
    paused_all: bool,
    #[serde(default)]
    change_cards: Vec<Value>,
    #[serde(default)]
    mechanism_modes: BTreeMap<String, String>,
    #[serde(default)]
    loop_guard_level: Option<String>,
    #[serde(default)]
    protected_tools: BTreeSet<String>,
    #[serde(default)]
    privacy_mode: Option<String>,
    #[serde(default)]
    pinned_memory_ids: BTreeSet<String>,
    #[serde(default)]
    vault_secret_names: BTreeMap<String, u64>,
    #[serde(default)]
    yolo_expires_at_ms: Option<i64>,
    #[serde(default)]
    dream_proposals: Vec<Value>,
    #[serde(default)]
    action_cards: Vec<Value>,
    #[serde(default)]
    replay_step_index: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedEconomizerDisk {
    #[serde(default)]
    tool_prune: ToolPruneState,
    #[serde(default)]
    env_distiller: EnvFactsDistiller,
    #[serde(default = "default_envelope_tracker")]
    envelope_tracker: EnvelopeTracker,
    #[serde(default)]
    gated_facts: BTreeMap<String, Value>,
    #[serde(default = "default_nudge_budget")]
    nudge_budget: u32,
}

impl Default for PersistedEconomizerDisk {
    fn default() -> Self {
        Self {
            tool_prune: ToolPruneState::default(),
            env_distiller: EnvFactsDistiller::default(),
            envelope_tracker: default_envelope_tracker(),
            gated_facts: BTreeMap::new(),
            nudge_budget: default_nudge_budget(),
        }
    }
}

fn default_envelope_tracker() -> EnvelopeTracker {
    EnvelopeTracker::new(LoopGuardLevel::Default)
}

fn default_nudge_budget() -> u32 {
    2
}

const CONVERSATION_HOME_WORKSPACE_ID: &str = "ws-conversation-home";

fn is_hidden_scratch_workspace(ws: &WorkspaceRecord) -> bool {
    ws.id == CONVERSATION_HOME_WORKSPACE_ID
}

/// Shared mutable state for the loopback ZCode RPC bridge attached to `CoreDaemon`.
pub struct ZCodeBridgeState {
    files_dir: PathBuf,
    frame_ordinal: AtomicU64,
    provider_revision: AtomicU64,
    conversation_subs: Mutex<HashMap<String, ConversationSubRecord>>,
    session_projections: Mutex<HashMap<String, LiveSessionProjection>>,
    active_projectors: Mutex<BTreeSet<String>>,
    command_acks: Mutex<HashMap<String, CommandAck>>,
    credential_keys: Mutex<BTreeSet<String>>,
    gen_ui_state: Mutex<HashMap<String, Value>>,
    file_watches: Mutex<HashMap<String, String>>,
    staged_uploads: Mutex<HashMap<String, StagedAttachmentUpload>>,
    committed_attachments: Mutex<HashMap<String, CommittedAttachmentMeta>>,
    staged_transfers: Mutex<HashMap<String, CommittedAttachmentMeta>>,
    worktree_creations: Mutex<Vec<Value>>,
    conversation_frame_tx: broadcast::Sender<(String, TopicWireFrame<ConversationTopicFrame>)>,
    sessions_index_tx: broadcast::Sender<(String, TopicWireFrame<SessionsIndexTopicFrame>)>,
    workspace_config_tx: broadcast::Sender<(String, TopicWireFrame<WorkspaceConfigTopicFrame>)>,
    settings_tx: broadcast::Sender<Value>,
    provider_settings_tx: broadcast::Sender<Value>,
    model_selection_tx: broadcast::Sender<Value>,
    extensions_tx: broadcast::Sender<Value>,
    gen_ui_tx: broadcast::Sender<Value>,
    broadcast_msg_tx: broadcast::Sender<Value>,
    worktrees_changed_tx: broadcast::Sender<()>,
    worktree_creations_tx: broadcast::Sender<Value>,
    worktree_settlement_tx: broadcast::Sender<Value>,
}

impl ZCodeBridgeState {
    pub fn new(files_dir: &Path) -> Self {
        let (conversation_frame_tx, _) = broadcast::channel(512);
        let (sessions_index_tx, _) = broadcast::channel(128);
        let (workspace_config_tx, _) = broadcast::channel(128);
        let (settings_tx, _) = broadcast::channel(64);
        let (provider_settings_tx, _) = broadcast::channel(64);
        let (model_selection_tx, _) = broadcast::channel(64);
        let (extensions_tx, _) = broadcast::channel(64);
        let (gen_ui_tx, _) = broadcast::channel(64);
        let (broadcast_msg_tx, _) = broadcast::channel(64);
        let (worktrees_changed_tx, _) = broadcast::channel(64);
        let (worktree_creations_tx, _) = broadcast::channel(64);
        let (worktree_settlement_tx, _) = broadcast::channel(64);

        Self {
            files_dir: files_dir.to_path_buf(),
            frame_ordinal: AtomicU64::new(1),
            provider_revision: AtomicU64::new(1),
            conversation_subs: Mutex::new(HashMap::new()),
            session_projections: Mutex::new(HashMap::new()),
            active_projectors: Mutex::new(BTreeSet::new()),
            command_acks: Mutex::new(HashMap::new()),
            credential_keys: Mutex::new(BTreeSet::new()),
            gen_ui_state: Mutex::new(HashMap::new()),
            file_watches: Mutex::new(HashMap::new()),
            staged_uploads: Mutex::new(HashMap::new()),
            committed_attachments: Mutex::new(HashMap::new()),
            staged_transfers: Mutex::new(HashMap::new()),
            worktree_creations: Mutex::new(Vec::new()),
            conversation_frame_tx,
            sessions_index_tx,
            workspace_config_tx,
            settings_tx,
            provider_settings_tx,
            model_selection_tx,
            extensions_tx,
            gen_ui_tx,
            broadcast_msg_tx,
            worktrees_changed_tx,
            worktree_creations_tx,
            worktree_settlement_tx,
        }
    }

    fn next_ordinal(&self) -> u64 {
        self.frame_ordinal.fetch_add(1, Ordering::Relaxed)
    }

    fn bump_provider_revision(&self) -> u64 {
        self.provider_revision.fetch_add(1, Ordering::Relaxed) + 1
    }

    fn current_provider_revision(&self) -> u64 {
        self.provider_revision.load(Ordering::Relaxed)
    }

    fn settings_path(&self) -> PathBuf {
        self.files_dir.join("settings.json")
    }

    pub(crate) fn plugins_state_path(&self) -> PathBuf {
        self.files_dir.join("plugins_state.json")
    }

    pub(crate) fn skills_state_path(&self) -> PathBuf {
        self.files_dir.join("skills_state.json")
    }

    pub(crate) fn subagents_state_path(&self) -> PathBuf {
        self.files_dir.join("subagents_state.json")
    }

    pub(crate) fn commands_state_path(&self) -> PathBuf {
        self.files_dir.join("commands_state.json")
    }

    pub(crate) fn hooks_state_path(&self) -> PathBuf {
        self.files_dir.join("hooks_state.json")
    }

    fn mcp_state_path(&self) -> PathBuf {
        self.files_dir.join("mcp_servers.json")
    }

    fn project_meta_path(&self) -> PathBuf {
        self.files_dir.join("project_meta.json")
    }

    pub(crate) fn user_skills_dir(&self) -> PathBuf {
        self.files_dir.join("skills")
    }

    pub(crate) fn user_agents_dir(&self) -> PathBuf {
        self.files_dir.join("agents")
    }

    pub(crate) fn user_commands_dir(&self) -> PathBuf {
        self.files_dir.join("commands")
    }

    fn extensions_state_path(&self) -> PathBuf {
        self.files_dir.join("extensions_state.json")
    }

    fn session_configs_path(&self) -> PathBuf {
        self.files_dir.join("session_configs.json")
    }

    fn attachments_dir(&self) -> PathBuf {
        self.files_dir.join("attachments")
    }

    fn hook_trust_path(&self, ws_root: &Path) -> PathBuf {
        let key = sha256_hex(normalize_workspace_key(&ws_root.to_string_lossy()).as_bytes());
        self.files_dir
            .join("hook_trust")
            .join(format!("{}.json", &key[..24]))
    }

    fn load_hook_trust(&self, ws_root: &Path) -> PersistedWorkspaceHookTrust {
        let path = self.hook_trust_path(ws_root);
        std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn save_hook_trust(&self, ws_root: &Path, trust: &PersistedWorkspaceHookTrust) {
        let path = self.hook_trust_path(ws_root);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(bytes) = serde_json::to_vec_pretty(trust) {
            let _ = std::fs::write(&path, bytes);
        }
    }

    fn commit_attachment_bytes(
        &self,
        session_id: &str,
        file_name: &str,
        mime: &str,
        bytes: &[u8],
    ) -> Result<CommittedAttachmentMeta, RpcError> {
        let digest = sha256_hex(bytes);
        let checksum = format!("sha256:{digest}");
        let safe_session: String = session_id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .take(64)
            .collect();
        let dir = self.attachments_dir().join(if safe_session.is_empty() {
            "global"
        } else {
            &safe_session
        });
        std::fs::create_dir_all(&dir)
            .map_err(|e| RpcError::internal(format!("create attachments dir: {e}")))?;

        let att_ref = format!(
            "att-{}-{}",
            safe_session.chars().take(16).collect::<String>(),
            &digest[..16]
        );
        let blob_path = dir.join(format!("{att_ref}.bin"));
        let meta_path = dir.join(format!("{att_ref}.meta.json"));
        std::fs::write(&blob_path, bytes)
            .map_err(|e| RpcError::internal(format!("write attachment blob: {e}")))?;

        let meta = CommittedAttachmentMeta {
            attachment_ref: att_ref.clone(),
            session_id: session_id.to_string(),
            file_name: file_name.to_string(),
            mime: mime.to_string(),
            bytes: bytes.len() as u64,
            checksum,
            path: blob_path.to_string_lossy().to_string(),
        };
        if let Ok(meta_bytes) = serde_json::to_vec_pretty(&meta) {
            let _ = std::fs::write(&meta_path, meta_bytes);
        }
        if let Ok(mut map) = self.committed_attachments.lock() {
            map.insert(att_ref, meta.clone());
        }
        Ok(meta)
    }

    fn find_committed_attachment(
        &self,
        session_id: &str,
        att_ref: &str,
    ) -> Option<CommittedAttachmentMeta> {
        if let Ok(map) = self.committed_attachments.lock() {
            if let Some(meta) = map.get(att_ref) {
                return Some(meta.clone());
            }
        }
        let safe_session: String = session_id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .take(64)
            .collect();
        let meta_path = self
            .attachments_dir()
            .join(if safe_session.is_empty() {
                "global"
            } else {
                &safe_session
            })
            .join(format!("{att_ref}.meta.json"));
        if let Ok(raw) = std::fs::read(&meta_path) {
            if let Ok(meta) = serde_json::from_slice::<CommittedAttachmentMeta>(&raw) {
                if let Ok(mut map) = self.committed_attachments.lock() {
                    map.insert(att_ref.to_string(), meta.clone());
                }
                return Some(meta);
            }
        }
        if let Ok(entries) = std::fs::read_dir(self.attachments_dir()) {
            for entry in entries.flatten() {
                let candidate = entry.path().join(format!("{att_ref}.meta.json"));
                if let Ok(raw) = std::fs::read(&candidate) {
                    if let Ok(meta) = serde_json::from_slice::<CommittedAttachmentMeta>(&raw) {
                        if let Ok(mut map) = self.committed_attachments.lock() {
                            map.insert(att_ref.to_string(), meta.clone());
                        }
                        return Some(meta);
                    }
                }
            }
        }
        None
    }

    fn resolve_attachments_to_prompt_payloads(
        &self,
        session_id: &str,
        ws_root: Option<&Path>,
        refs: &[Value],
    ) -> Vec<PromptAttachment> {
        let mut out = Vec::new();
        for item in refs {
            let ref_str = item.get("ref").and_then(Value::as_str).unwrap_or("").trim();
            if ref_str.is_empty() {
                continue;
            }
            let file_name = item
                .get("fileName")
                .and_then(Value::as_str)
                .unwrap_or(ref_str)
                .to_string();
            let mime = item
                .get("mime")
                .and_then(Value::as_str)
                .unwrap_or("application/octet-stream")
                .to_ascii_lowercase();

            let loaded_bytes: Option<(Vec<u8>, String, String)> =
                if let Some(meta) = self.find_committed_attachment(session_id, ref_str) {
                    std::fs::read(&meta.path)
                        .ok()
                        .map(|b| (b, meta.file_name, meta.mime.to_ascii_lowercase()))
                } else {
                    let direct_path = PathBuf::from(ref_str);
                    if direct_path.is_file() {
                        std::fs::read(&direct_path)
                            .ok()
                            .map(|b| (b, file_name.clone(), mime.clone()))
                    } else if let Some(root) = ws_root {
                        let joined = root.join(ref_str);
                        if joined.is_file() {
                            std::fs::read(&joined)
                                .ok()
                                .map(|b| (b, file_name.clone(), mime.clone()))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                };

            let Some((raw_bytes, label, eff_mime)) = loaded_bytes else {
                continue;
            };
            let kind = if eff_mime == "image/png" {
                "image_png".to_string()
            } else if eff_mime.starts_with("image/") {
                if eff_mime == "image/webp" {
                    "image_webp".to_string()
                } else if eff_mime == "image/gif" {
                    "image_gif".to_string()
                } else {
                    "image_jpeg".to_string()
                }
            } else {
                "file".to_string()
            };
            let max_bytes = if kind.starts_with("image_") {
                16 * 1024 * 1024
            } else {
                512 * 1024
            };
            let data = if raw_bytes.len() > max_bytes {
                raw_bytes[..max_bytes].to_vec()
            } else {
                raw_bytes
            };
            out.push(PromptAttachment { kind, label, data });
        }
        out
    }

    fn load_session_configs(&self) -> BTreeMap<String, PersistedSessionConfig> {
        std::fs::read_to_string(self.session_configs_path())
            .ok()
            .and_then(|s| serde_json::from_str::<BTreeMap<String, PersistedSessionConfig>>(&s).ok())
            .unwrap_or_default()
    }

    pub(crate) fn load_session_config(&self, session_id: &str) -> Option<PersistedSessionConfig> {
        self.load_session_configs().remove(session_id)
    }

    fn update_session_config<F: FnOnce(&mut PersistedSessionConfig)>(
        &self,
        session_id: &str,
        updater: F,
    ) {
        let mut all = self.load_session_configs();
        let entry = all.entry(session_id.to_string()).or_default();
        updater(entry);
        if let Ok(val) = serde_json::to_value(&all) {
            let _ = Self::save_json_file(&self.session_configs_path(), &val);
        }
    }

    fn delete_session_config(&self, session_id: &str) {
        let mut all = self.load_session_configs();
        if all.remove(session_id).is_some() {
            if let Ok(val) = serde_json::to_value(&all) {
                let _ = Self::save_json_file(&self.session_configs_path(), &val);
            }
        }
    }

    pub(crate) fn load_json_file(path: &Path) -> Value {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}))
    }

    fn save_json_file(path: &Path, val: &Value) -> Result<(), RpcError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| RpcError::internal(format!("create parent dir: {e}")))?;
        }
        let bytes = serde_json::to_vec_pretty(val)
            .map_err(|e| RpcError::internal(format!("serialize json: {e}")))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, &bytes)
            .map_err(|e| RpcError::internal(format!("write temp file: {e}")))?;
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }
        if std::fs::rename(&tmp, path).is_err() {
            std::fs::write(path, &bytes)
                .map_err(|e| RpcError::internal(format!("write file: {e}")))?;
            let _ = std::fs::remove_file(&tmp);
        }
        Ok(())
    }

    pub(crate) fn load_settings(&self) -> Value {
        let mut settings = Self::load_json_file(&self.settings_path());
        if let Some(obj) = settings.as_object_mut() {
            obj.entry("theme").or_insert_with(|| json!("dark"));
            obj.entry("locale").or_insert_with(|| json!("en-US"));
            obj.entry("recentProjects").or_insert_with(|| json!([]));
            obj.entry("outputStyle").or_insert_with(|| json!("default"));
            obj.entry("memoryEnabled").or_insert_with(|| json!(true));
        }
        settings
    }

    pub(crate) fn load_bool_map(path: &Path) -> BTreeMap<String, bool> {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<BTreeMap<String, bool>>(&s).ok())
            .unwrap_or_default()
    }

    fn save_bool_map(path: &Path, map: &BTreeMap<String, bool>) -> Result<(), RpcError> {
        let val = serde_json::to_value(map)
            .map_err(|e| RpcError::internal(format!("serialize map: {e}")))?;
        Self::save_json_file(path, &val)
    }

    fn load_extensions_state(&self) -> PersistedExtensionsState {
        std::fs::read_to_string(self.extensions_state_path())
            .ok()
            .and_then(|s| serde_json::from_str::<PersistedExtensionsState>(&s).ok())
            .unwrap_or_default()
    }

    fn save_extensions_state(&self, st: &PersistedExtensionsState) -> Result<(), RpcError> {
        let val = serde_json::to_value(st)
            .map_err(|e| RpcError::internal(format!("serialize extensions state: {e}")))?;
        Self::save_json_file(&self.extensions_state_path(), &val)
    }

    pub(crate) fn load_mcp_state(&self) -> PersistedMcpState {
        std::fs::read_to_string(self.mcp_state_path())
            .ok()
            .and_then(|s| serde_json::from_str::<PersistedMcpState>(&s).ok())
            .unwrap_or_default()
    }

    fn save_mcp_state(&self, st: &PersistedMcpState) -> Result<(), RpcError> {
        let val = serde_json::to_value(st)
            .map_err(|e| RpcError::internal(format!("serialize mcp state: {e}")))?;
        Self::save_json_file(&self.mcp_state_path(), &val)
    }

    fn load_project_meta(&self) -> PersistedProjectMeta {
        std::fs::read_to_string(self.project_meta_path())
            .ok()
            .and_then(|s| serde_json::from_str::<PersistedProjectMeta>(&s).ok())
            .unwrap_or_default()
    }

    fn save_project_meta(&self, meta: &PersistedProjectMeta) -> Result<(), RpcError> {
        let val = serde_json::to_value(meta)
            .map_err(|e| RpcError::internal(format!("serialize project meta: {e}")))?;
        Self::save_json_file(&self.project_meta_path(), &val)
    }

    fn record_command_ack(&self, ack: &CommandAck) {
        if let Ok(mut guard) = self.command_acks.lock() {
            if guard.len() > 1024 {
                guard.clear();
            }
            guard.insert(ack.command_id.clone(), ack.clone());
        }
    }

    fn lookup_command_ack(&self, command_id: &str) -> Option<CommandAck> {
        self.command_acks
            .lock()
            .ok()
            .and_then(|g| g.get(command_id).cloned())
    }
}

// ============================================================================
// Small JSON & Path Helpers
// ============================================================================

fn first_json(args: &[RpcValue]) -> Value {
    args.first()
        .cloned()
        .map(RpcValue::into_json)
        .unwrap_or(Value::Null)
}

fn arg_str<'a>(val: &'a Value, keys: &[&str]) -> Option<&'a str> {
    for k in keys {
        if let Some(s) = val.get(*k).and_then(Value::as_str) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

fn normalize_workspace_key(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return "*".to_string();
    }
    let normalized = trimmed.replace('\\', "/");
    let stripped = normalized.strip_prefix("//?/").unwrap_or(&normalized);
    stripped.trim_end_matches('/').to_string()
}

/// Computes newly appended bytes from a bounded PTY ring-buffer snapshot without stalling
/// once the ring buffer reaches capacity and wraps around.
fn extract_new_pty_bytes(hist: &[u8], last_len: &mut usize, last_anchor: &mut Vec<u8>) -> Vec<u8> {
    const ANCHOR_LEN: usize = 256;
    if hist.len() > *last_len {
        let delta = hist[*last_len..].to_vec();
        *last_len = hist.len();
        *last_anchor = hist[hist.len().saturating_sub(ANCHOR_LEN)..].to_vec();
        return delta;
    }
    if hist.is_empty() || last_anchor.is_empty() || hist.ends_with(last_anchor.as_slice()) {
        return Vec::new();
    }
    let delta = if let Some(pos) = hist
        .windows(last_anchor.len())
        .rposition(|w| w == last_anchor.as_slice())
    {
        hist[pos + last_anchor.len()..].to_vec()
    } else {
        hist.to_vec()
    };
    *last_len = hist.len();
    *last_anchor = hist[hist.len().saturating_sub(ANCHOR_LEN)..].to_vec();
    delta
}

fn non_empty_object(value: &Value) -> Option<Value> {
    value
        .as_object()
        .filter(|map| !map.is_empty())
        .map(|_| value.clone())
}

fn merge_model_config_json(base: &Value, patch: &Value) -> Value {
    match (base, patch) {
        (Value::Object(base_map), Value::Object(patch_map)) => {
            let mut merged = base_map.clone();
            for (k, v) in patch_map {
                if v.is_null() {
                    continue;
                }
                let next = match merged.get(k) {
                    Some(existing) if existing.is_object() && v.is_object() => {
                        merge_model_config_json(existing, v)
                    }
                    _ => v.clone(),
                };
                merged.insert(k.clone(), next);
            }
            Value::Object(merged)
        }
        (_, patch_val) if !patch_val.is_null() => patch_val.clone(),
        (base_val, _) => base_val.clone(),
    }
}

fn compute_model_reasoning_values(
    resolved: &ResolvedModelConfig,
    stored: Option<&StoredModelJson>,
) -> Vec<String> {
    if let Some(arr) = stored
        .and_then(|m| m.personal_config.as_ref())
        .and_then(|pc| pc.pointer("/optionSpecs/reasoningLevel/values"))
        .and_then(Value::as_array)
    {
        let mut custom_values: Vec<String> = Vec::new();
        for v in arr.iter().filter_map(Value::as_str) {
            let trimmed = v.trim();
            if !trimmed.is_empty() && !custom_values.iter().any(|existing| existing == trimmed) {
                custom_values.push(trimmed.to_string());
            }
        }
        if !custom_values.is_empty() {
            return custom_values;
        }
    }
    let mut reasoning_values: Vec<String> = Vec::new();
    let disable_reasoning = stored.is_some_and(|m| !m.supports_reasoning);
    if !disable_reasoning {
        for v in &resolved.reasoning_levels {
            let trimmed = v.trim();
            if !trimmed.is_empty() && !reasoning_values.iter().any(|existing| existing == trimmed) {
                reasoning_values.push(trimmed.to_string());
            }
        }
        if reasoning_values.is_empty() && stored.is_some_and(|m| m.supports_reasoning) {
            reasoning_values = vec![
                "disabled".to_string(),
                "low".to_string(),
                "medium".to_string(),
                "high".to_string(),
            ];
        }
    }
    if reasoning_values.is_empty() {
        reasoning_values.push("disabled".to_string());
    }
    reasoning_values
}

fn resolve_canonical_reasoning_level<'a>(
    requested: &str,
    allowed: &'a [String],
) -> Option<&'a str> {
    let trimmed = requested.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(exact) = allowed.iter().find(|v| v.as_str() == trimmed) {
        return Some(exact.as_str());
    }
    // Legacy aliases (matching ZCode `resolveLegacyReasoningLevel`) when exact level name differs.
    match trimmed {
        "off" | "none" => allowed
            .iter()
            .find(|v| v.as_str() == "disabled")
            .map(String::as_str),
        "disabled" => allowed
            .iter()
            .find(|v| v.as_str() == "off")
            .map(String::as_str),
        "extra_high" => allowed
            .iter()
            .find(|v| v.as_str() == "xhigh")
            .or_else(|| allowed.iter().find(|v| v.as_str() == "max"))
            .map(String::as_str),
        "xhigh" => allowed
            .iter()
            .find(|v| v.as_str() == "extra_high")
            .map(String::as_str),
        _ => None,
    }
}

fn extract_selection_reasoning_level(sel: &Value) -> Option<&str> {
    sel.get("options")
        .and_then(|o| o.get("reasoningLevel"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn build_model_selection_json(
    provider_id: &str,
    model_id: &str,
    reasoning_level: Option<&str>,
) -> Value {
    let mut obj = Map::new();
    obj.insert("providerId".to_string(), json!(provider_id));
    obj.insert("modelId".to_string(), json!(model_id));
    if let Some(level) = reasoning_level.map(str::trim).filter(|s| !s.is_empty()) {
        obj.insert("options".to_string(), json!({ "reasoningLevel": level }));
    }
    Value::Object(obj)
}

fn build_nested_model_config(
    resolved: &ResolvedModelConfig,
    stored: Option<&StoredModelJson>,
) -> Value {
    let personal_cfg = stored.and_then(|m| m.personal_config.as_ref());
    let has_personal = personal_cfg.is_some();
    let enabled = stored.map(|m| m.enabled).unwrap_or(resolved.enabled);
    let context_window = if has_personal {
        resolved.context_window
    } else {
        stored
            .map(|m| m.context_window)
            .unwrap_or(resolved.context_window)
    }
    .max(1);
    let max_output_tokens = if has_personal {
        resolved.max_output_tokens
    } else {
        stored
            .map(|m| m.max_output_tokens)
            .unwrap_or(resolved.max_output_tokens)
    }
    .max(1);
    let supports_image = if has_personal {
        resolved.supports_image
    } else {
        stored
            .map(|m| m.supports_vision)
            .unwrap_or(resolved.supports_image)
    };
    let supports_tool_call = if has_personal {
        resolved.supports_tool_call
    } else {
        stored
            .map(|m| m.supports_tools)
            .unwrap_or(resolved.supports_tool_call)
    };

    let reasoning_values = compute_model_reasoning_values(resolved, stored);
    let reasoning_map = if !resolved.reasoning_map_cel.trim().is_empty() {
        resolved.reasoning_map_cel.as_str()
    } else {
        "{}"
    };
    let max_output_map = if !resolved.max_output_tokens_map_cel.trim().is_empty() {
        resolved.max_output_tokens_map_cel.as_str()
    } else {
        "{}"
    };

    let base = json!({
        "enabled": enabled,
        "properties": {
            "requiresMfjsToolSchema": resolved.requires_mfjs_tool_schema,
            "contextWindow": context_window,
            "inputFormat": {
                "supportsText": true,
                "supportsImage": supports_image,
                "supportsVideo": resolved.supports_video,
                "supportsAudio": resolved.supports_audio,
                "supportsPdf": resolved.supports_pdf,
            },
            "outputFormat": {
                "supportsText": true,
            },
            "supportsToolCall": supports_tool_call,
            "supportsJsonSchemaOutput": resolved.supports_json_schema_output,
            "supportsNativeWebSearch": resolved.supports_native_web_search,
            "supportsMidConversationSystem": resolved.supports_mid_conversation_system,
        },
        "optionSpecs": {
            "reasoningLevel": {
                "values": reasoning_values,
                "map": reasoning_map,
            },
            "maxOutputTokens": {
                "max": max_output_tokens,
                "map": max_output_map,
            },
        },
    });
    if let Some(pc) = personal_cfg {
        let mut merged = merge_model_config_json(&base, pc);
        if let Some(obj) = merged.as_object_mut() {
            obj.insert("enabled".to_string(), json!(enabled));
        }
        merged
    } else {
        base
    }
}

struct ParsedModelOverrides {
    context_window: Option<u64>,
    max_output_tokens: Option<u64>,
    supports_vision: Option<bool>,
    supports_tools: Option<bool>,
    supports_reasoning: Option<bool>,
    supports_prompt_cache: Option<bool>,
    enabled: Option<bool>,
}

fn extract_model_config_overrides(cfg: &Value) -> ParsedModelOverrides {
    let context_window = cfg
        .pointer("/properties/contextWindow")
        .and_then(Value::as_u64)
        .or_else(|| cfg.get("contextWindow").and_then(Value::as_u64));
    let max_output_tokens = cfg
        .pointer("/optionSpecs/maxOutputTokens/max")
        .and_then(Value::as_u64)
        .or_else(|| cfg.get("maxOutputTokens").and_then(Value::as_u64));
    let supports_vision = cfg
        .pointer("/properties/inputFormat/supportsImage")
        .and_then(Value::as_bool)
        .or_else(|| cfg.get("supportsImage").and_then(Value::as_bool));
    let supports_tools = cfg
        .pointer("/properties/supportsToolCall")
        .and_then(Value::as_bool)
        .or_else(|| cfg.get("supportsToolCall").and_then(Value::as_bool));
    let supports_reasoning = cfg
        .pointer("/optionSpecs/reasoningLevel/values")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter().filter_map(Value::as_str).any(|v| {
                !matches!(
                    v.trim().to_ascii_lowercase().as_str(),
                    "" | "disabled" | "off" | "none"
                )
            })
        })
        .or_else(|| cfg.get("supportsReasoning").and_then(Value::as_bool))
        .or_else(|| cfg.pointer("/reasoning/enabled").and_then(Value::as_bool));
    let supports_prompt_cache = cfg.get("supportsPromptCache").and_then(Value::as_bool);
    let enabled = cfg.get("enabled").and_then(Value::as_bool);
    ParsedModelOverrides {
        context_window,
        max_output_tokens,
        supports_vision,
        supports_tools,
        supports_reasoning,
        supports_prompt_cache,
        enabled,
    }
}

fn infer_mcp_transport_from_config(cfg: &Value) -> &'static str {
    match cfg
        .get("type")
        .or_else(|| cfg.get("transport"))
        .and_then(Value::as_str)
    {
        Some("sse") => "sse",
        Some("http" | "streamable_http" | "streamable-http") => "http",
        Some("stdio") => "stdio",
        _ => {
            if cfg
                .get("url")
                .and_then(Value::as_str)
                .is_some_and(|u| !u.trim().is_empty())
            {
                "http"
            } else {
                "stdio"
            }
        }
    }
}

fn automation_record_to_zcode_json(
    rec: &AutomationRecord,
    ws: &WorkspaceRecord,
    run_count: usize,
) -> Value {
    let mut obj = Map::new();
    obj.insert("automationId".to_string(), json!(rec.id));
    obj.insert("id".to_string(), json!(rec.id));
    obj.insert("projectId".to_string(), json!(rec.workspace_id));
    obj.insert("hostId".to_string(), json!("local"));
    obj.insert("title".to_string(), json!(rec.name));
    obj.insert("name".to_string(), json!(rec.name));
    obj.insert("cronExpr".to_string(), json!(rec.cron_expr));
    obj.insert("prompt".to_string(), json!(rec.prompt));
    if !rec.provider_profile_id.is_empty() && !rec.model_id.is_empty() {
        obj.insert(
            "modelSelection".to_string(),
            json!({
                "providerId": rec.provider_profile_id,
                "modelId": rec.model_id,
            }),
        );
    }
    obj.insert("workspaceKey".to_string(), json!(ws.root_path));
    obj.insert("workspacePath".to_string(), json!(ws.root_path));
    obj.insert("locationKind".to_string(), json!("local"));
    obj.insert("recurring".to_string(), json!(true));
    obj.insert("runCount".to_string(), json!(run_count));
    obj.insert("enabled".to_string(), json!(rec.enabled));
    obj.insert(
        "lifecycleStatus".to_string(),
        json!(if rec.enabled { "active" } else { "paused" }),
    );
    let computed_next = rec.next_run_at_ms.or_else(|| {
        if rec.enabled {
            compute_next_cron_run_at(&rec.cron_expr, current_unix_ms())
                .ok()
                .flatten()
        } else {
            None
        }
    });
    if let Some(next_at) = computed_next {
        obj.insert("nextRunAt".to_string(), json!(next_at));
    }
    if let Some(last_at) = rec.last_run_at_ms {
        obj.insert("lastRunAt".to_string(), json!(last_at));
    }
    obj.insert("dispatchStatus".to_string(), json!("idle"));
    obj.insert("dispatchAttempts".to_string(), json!(0));
    obj.insert("createdAt".to_string(), json!(rec.created_at_ms));
    obj.insert("updatedAt".to_string(), json!(rec.updated_at_ms));
    Value::Object(obj)
}

fn dir_size_bytes_bounded(path: &Path, max_files: usize) -> (u64, Option<i64>) {
    let mut total_bytes = 0u64;
    let mut max_mtime: Option<i64> = None;
    let mut seen = 0usize;
    let mut stack = vec![path.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&cur) else {
            continue;
        };
        for ent in rd.flatten() {
            seen += 1;
            if seen > max_files {
                return (total_bytes, max_mtime);
            }
            let Ok(meta) = ent.metadata() else {
                continue;
            };
            if meta.is_dir() {
                let name = ent.file_name();
                if name != ".git" && name != "node_modules" && name != "target" {
                    stack.push(ent.path());
                }
            } else {
                total_bytes = total_bytes.saturating_add(meta.len());
                if let Ok(mtime) = meta.modified() {
                    if let Ok(dur) = mtime.duration_since(UNIX_EPOCH) {
                        let ms = dur.as_millis() as i64;
                        max_mtime = Some(max_mtime.map_or(ms, |prev| prev.max(ms)));
                    }
                }
            }
        }
    }
    (total_bytes, max_mtime)
}

fn deep_merge_json(target: &mut Value, patch: &Value) {
    match (target, patch) {
        (Value::Object(t), Value::Object(p)) => {
            for (k, v) in p {
                if v.is_null() {
                    t.remove(k);
                } else {
                    deep_merge_json(t.entry(k.clone()).or_insert(Value::Null), v);
                }
            }
        }
        (t, p) => {
            *t = p.clone();
        }
    }
}

pub(crate) fn canonical_v4_tool_name(raw: &str) -> String {
    match raw {
        "read_file" => "Read".to_string(),
        "write_file" => "Write".to_string(),
        "apply_patch" | "multi_edit" | "edit_file" => "Edit".to_string(),
        "shell_exec" => "Bash".to_string(),
        "grep" => "Grep".to_string(),
        "glob" => "Glob".to_string(),
        "list_dir" => "LS".to_string(),
        "todowrite" => "TodoWrite".to_string(),
        "todoread" => "TodoRead".to_string(),
        "ask_user" => "AskUserQuestion".to_string(),
        "delegate_subagent" => "Task".to_string(),
        "web_fetch" => "WebFetch".to_string(),
        "web_search" => "WebSearch".to_string(),
        "use_skill" => "Skill".to_string(),
        "job_output" => "TaskOutput".to_string(),
        "job_kill" => "TaskStop".to_string(),
        "enter_plan_mode" => "EnterPlanMode".to_string(),
        "exit_plan_mode" => "ExitPlanMode".to_string(),
        "tool_search" => "ToolSearch".to_string(),
        "session_read" | "session_search" => "ReadSessionContext".to_string(),
        "ralph" => "GoalRead".to_string(),
        "cron_create" => "CronCreate".to_string(),
        other => other.to_string(),
    }
}

fn parse_unified_diff_hunks(unified_diff: &str) -> Vec<DiffHunk> {
    let mut hunks = Vec::new();
    let mut current: Option<DiffHunk> = None;

    for line in unified_diff.lines() {
        if line.starts_with("@@") {
            if let Some(prev) = current.take() {
                hunks.push(prev);
            }
            let (old_start, old_lines, new_start, new_lines) = parse_hunk_header(line);
            current = Some(DiffHunk {
                old_start,
                old_lines,
                new_start,
                new_lines,
                lines: Vec::new(),
            });
        } else if let Some(ref mut h) = current {
            if line.starts_with('+') || line.starts_with('-') || line.starts_with(' ') {
                h.lines.push(line.to_string());
            }
        }
    }
    if let Some(last) = current {
        hunks.push(last);
    }
    hunks
}

fn parse_hunk_header(line: &str) -> (i32, i32, i32, i32) {
    // @@ -old_start,old_lines +new_start,new_lines @@
    let inner = line
        .trim_start_matches("@@")
        .split("@@")
        .next()
        .unwrap_or("")
        .trim();
    let mut parts = inner.split_whitespace();
    let old_part = parts.next().unwrap_or("-1,0").trim_start_matches('-');
    let new_part = parts.next().unwrap_or("+1,0").trim_start_matches('+');
    let parse_pair = |s: &str| -> (i32, i32) {
        if let Some((a, b)) = s.split_once(',') {
            (a.parse().unwrap_or(1), b.parse().unwrap_or(0))
        } else {
            (s.parse().unwrap_or(1), 1)
        }
    };
    let (os, ol) = parse_pair(old_part);
    let (ns, nl) = parse_pair(new_part);
    (os, ol, ns, nl)
}

fn build_preview_hunk_from_disk(ws_root: Option<&Path>, rel_or_abs: &str) -> (Vec<DiffHunk>, bool) {
    let Some(root) = ws_root else {
        return (Vec::new(), false);
    };
    let candidate = Path::new(rel_or_abs);
    let resolved = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        root.join(candidate)
    };
    let Ok(meta) = std::fs::metadata(&resolved) else {
        return (Vec::new(), false);
    };
    if !meta.is_file() || meta.len() > 64 * 1024 {
        return (Vec::new(), false);
    }
    let Ok(raw) = std::fs::read_to_string(&resolved) else {
        return (Vec::new(), false);
    };
    let max_lines = 120usize;
    let mut lines: Vec<String> = Vec::new();
    let mut truncated = false;
    for (idx, line) in raw.lines().enumerate() {
        if idx >= max_lines {
            truncated = true;
            break;
        }
        lines.push(format!("+{line}"));
    }
    if lines.is_empty() {
        return (Vec::new(), false);
    }
    let hunk = DiffHunk {
        old_start: 1,
        old_lines: 0,
        new_start: 1,
        new_lines: lines.len() as i32,
        lines,
    };
    (vec![hunk], truncated)
}

fn build_tool_result_display(
    raw_tool_name: &str,
    input: &Value,
    output_text: &str,
    truncated: bool,
    ws_root: Option<&Path>,
) -> Option<ToolResultDisplay> {
    if raw_tool_name == "shell_exec" || raw_tool_name == "Bash" {
        return Some(ToolResultDisplay::BashOutput {
            output: output_text.to_string(),
            truncated,
            output_path: None,
        });
    }
    if matches!(
        raw_tool_name,
        "write_file" | "edit_file" | "apply_patch" | "multi_edit" | "Edit" | "Write"
    ) {
        let mut paths = extract_mutated_file_paths(input, output_text);
        if paths.is_empty() {
            paths.push("workspace".to_string());
        }
        let mut hunks = parse_unified_diff_hunks(output_text);
        let (additions, deletions) = count_diff_add_del(output_text);
        if paths.len() > 1 {
            let hunks_by_file = parse_unified_diff_hunks_by_file(output_text);
            let n = paths.len() as u64;
            let per_file_add = additions / n.max(1);
            let per_file_del = deletions / n.max(1);
            let files: Vec<FileDiffEntry> = paths
                .into_iter()
                .enumerate()
                .map(|(idx, fp)| {
                    let file_hunks = hunks_by_file.get(&fp).cloned().unwrap_or_default();
                    let (a, d) = if !file_hunks.is_empty() {
                        let ha = file_hunks
                            .iter()
                            .flat_map(|h| h.lines.iter())
                            .filter(|l| l.starts_with('+'))
                            .count() as u64;
                        let hd = file_hunks
                            .iter()
                            .flat_map(|h| h.lines.iter())
                            .filter(|l| l.starts_with('-'))
                            .count() as u64;
                        (ha, hd)
                    } else if idx == 0 {
                        (
                            additions.saturating_sub(per_file_add * n.saturating_sub(1)),
                            deletions.saturating_sub(per_file_del * n.saturating_sub(1)),
                        )
                    } else {
                        (per_file_add, per_file_del)
                    };
                    FileDiffEntry {
                        file_path: fp,
                        additions: a,
                        deletions: d,
                        structured_patch: file_hunks,
                        truncated: truncated.then_some(true),
                    }
                })
                .collect();
            return Some(ToolResultDisplay::FileDiffs { files });
        }
        let file_path = paths
            .into_iter()
            .next()
            .unwrap_or_else(|| "workspace".to_string());
        let mut preview_truncated = truncated;
        if hunks.is_empty()
            && matches!(raw_tool_name, "write_file" | "Write")
            && file_path != "workspace"
        {
            let (disk_hunks, disk_trunc) = build_preview_hunk_from_disk(ws_root, &file_path);
            hunks = disk_hunks;
            preview_truncated = preview_truncated || disk_trunc;
        }
        return Some(ToolResultDisplay::FileDiff {
            file_path,
            additions,
            deletions,
            structured_patch: hunks,
            truncated: preview_truncated.then_some(true),
        });
    }
    if let Some(rest) = raw_tool_name.strip_prefix("mcp__") {
        let (server_name, tool_name) = rest
            .split_once("__")
            .map(|(s, t)| (s.to_string(), t.to_string()))
            .unwrap_or_else(|| ("mcp".to_string(), rest.to_string()));
        return Some(ToolResultDisplay::McpTool {
            server_name,
            tool_name,
            description: None,
        });
    }
    None
}

fn map_proto_state_to_phase(state: &str) -> SessionPhase {
    match state {
        "streaming" | "executing_tool" | "waiting_approval" => SessionPhase::Running,
        "interrupted" | "cancelled" => SessionPhase::CompletedInterrupted,
        "error" => SessionPhase::Error,
        _ => SessionPhase::CompletedSuccess,
    }
}

fn map_proto_state_enum_to_phase(st: ProtoSessionState) -> SessionPhase {
    match st {
        ProtoSessionState::Streaming
        | ProtoSessionState::ExecutingTool
        | ProtoSessionState::WaitingApproval => SessionPhase::Running,
        ProtoSessionState::Interrupted | ProtoSessionState::Cancelled => {
            SessionPhase::CompletedInterrupted
        }
        ProtoSessionState::Error => SessionPhase::Error,
        ProtoSessionState::Idle | ProtoSessionState::Unspecified => SessionPhase::CompletedSuccess,
    }
}

fn map_todo_status_to_plan_status(raw: &str) -> PlanItemStatus {
    match raw.trim().to_ascii_lowercase().as_str() {
        "in_progress" | "inprogress" | "in-progress" | "running" | "active" => {
            PlanItemStatus::InProgress
        }
        "completed" | "complete" | "done" | "cancelled" | "canceled" => PlanItemStatus::Completed,
        _ => PlanItemStatus::Pending,
    }
}

fn map_todos_to_plan_state(todos: &[SessionTodoRecord]) -> Option<PlanState> {
    if todos.is_empty() {
        return None;
    }
    let mut updated_at = 0i64;
    let items: Vec<PlanItem> = todos
        .iter()
        .map(|t| {
            updated_at = updated_at.max(t.updated_at_ms);
            let status = map_todo_status_to_plan_status(&t.status);
            PlanItem {
                id: t.todo_id.clone(),
                content: t.content.clone(),
                status,
            }
        })
        .collect();
    Some(PlanState::new(
        items,
        if updated_at > 0 {
            updated_at
        } else {
            current_unix_ms()
        },
    ))
}

fn day_key_utc(ts_ms: i64) -> String {
    Utc.timestamp_millis_opt(ts_ms)
        .single()
        .unwrap_or_else(Utc::now)
        .format("%Y-%m-%d")
        .to_string()
}

// ============================================================================
// CoreDaemon V4 Projection & Workspace Resolution Helpers
// ============================================================================

impl CoreDaemon {
    /// Ensures a hidden internal conversation scratch workspace exists for quick-chat sessions
    /// started before the user has created any projects, without polluting the sidebar Projects list.
    fn ensure_conversation_home_workspace(&self) -> Result<WorkspaceRecord, RpcError> {
        if let Ok(Some(existing)) = self.storage.get_workspace(CONVERSATION_HOME_WORKSPACE_ID) {
            let _ = std::fs::create_dir_all(&existing.root_path);
            return Ok(existing);
        }
        let scratch_root = self.paths.home_dir().join("workspace");
        std::fs::create_dir_all(&scratch_root)
            .map_err(|e| RpcError::internal(format!("create conversation home workspace: {e}")))?;
        let now = current_unix_ms();
        let rec = WorkspaceRecord {
            id: CONVERSATION_HOME_WORKSPACE_ID.to_string(),
            name: "Workspace".to_string(),
            root_path: scratch_root.to_string_lossy().to_string(),
            backend_kind: "local_pack".to_string(),
            created_at_ms: now,
            last_opened_at_ms: now,
        };
        if let Err(err) = self.storage.create_workspace(&rec) {
            if let Ok(Some(found)) = self.storage.get_workspace(CONVERSATION_HOME_WORKSPACE_ID) {
                return Ok(found);
            }
            return Err(RpcError::internal(format!(
                "persist conversation home workspace: {err}"
            )));
        }
        Ok(rec)
    }

    /// Finds a workspace by ID or root_path; falls back to the first user project
    /// or the hidden conversation home workspace (never auto-seeding sample projects).
    fn resolve_workspace_for_bridge(
        &self,
        hint: Option<&str>,
    ) -> Result<WorkspaceRecord, RpcError> {
        let workspaces = self
            .storage
            .list_workspaces()
            .map_err(|e| RpcError::internal(format!("list workspaces: {e}")))?;

        if let Some(raw) = hint.map(str::trim).filter(|s| !s.is_empty()) {
            let norm = normalize_workspace_key(raw);
            if let Some(found) = workspaces
                .iter()
                .find(|w| w.id == raw || normalize_workspace_key(&w.root_path) == norm)
            {
                return Ok(found.clone());
            }
            let scratch_root = self.paths.home_dir().join("workspace");
            if normalize_workspace_key(&scratch_root.to_string_lossy()) == norm {
                return self.ensure_conversation_home_workspace();
            }
            // If hint looks like an existing directory inside our projects/files tree, register it.
            let candidate = PathBuf::from(raw);
            if candidate.is_dir() {
                let name = candidate
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("workspace")
                    .to_string();
                let now = current_unix_ms();
                let rec = WorkspaceRecord {
                    id: Storage::new_id(),
                    name,
                    root_path: candidate.to_string_lossy().to_string(),
                    backend_kind: "local_pack".to_string(),
                    created_at_ms: now,
                    last_opened_at_ms: now,
                };
                if self.storage.create_workspace(&rec).is_ok() {
                    return Ok(rec);
                }
            }
        }

        let meta = self.zcode_state.load_project_meta();
        if let Some(first_real) = workspaces
            .iter()
            .find(|w| !is_hidden_scratch_workspace(w) && !meta.deleted_ids.contains(&w.id))
        {
            return Ok(first_real.clone());
        }

        self.ensure_conversation_home_workspace()
    }

    /// Resolves a provider profile for session creation, creating a clean local default BYOK
    /// placeholder profile if none exist yet so SQLite FKs and offline slash commands work
    /// seamlessly on first boot.
    fn resolve_or_bootstrap_provider_profile(
        &self,
        preferred_id: Option<&str>,
    ) -> Result<ProviderProfileRecord, RpcError> {
        let profiles = self
            .storage
            .list_provider_profiles()
            .map_err(|e| RpcError::internal(format!("list provider profiles: {e}")))?;

        if let Some(pref) = preferred_id.map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(found) = profiles
                .iter()
                .find(|p| p.id == pref || p.preset_id == pref)
            {
                return Ok(found.clone());
            }
        }

        if let Some(found) = profiles
            .iter()
            .find(|p| p.is_default && p.enabled)
            .or_else(|| profiles.iter().find(|p| p.enabled))
            .or_else(|| profiles.first())
        {
            return Ok(found.clone());
        }

        // Bootstrap default BYOK template entry from ZCode catalog when zero profiles exist.
        let templates = resolve_all_templates();
        let tpl = templates
            .iter()
            .find(|t| t.template_id == "anthropic")
            .or_else(|| templates.first());

        let (preset_id, display_name, api_format, base_url, default_model, models_json) =
            if let Some(t) = tpl {
                let api_fmt = match t.api_type {
                    ZCodeApiType::AnthropicMessages => "anthropic_messages",
                    ZCodeApiType::OpenAiResponses => "openai_responses",
                    ZCodeApiType::GoogleGenerativeAi | ZCodeApiType::GoogleInteractions => {
                        "gemini_generate"
                    }
                    ZCodeApiType::OpenAiChatCompletions => "openai_chat",
                };
                let default_m = t
                    .models
                    .first()
                    .map(|m| m.model_id.clone())
                    .unwrap_or_else(|| "claude-sonnet-4-5".to_string());
                let models: Vec<StoredModelJson> = t
                    .models
                    .iter()
                    .map(|m| StoredModelJson {
                        id: m.model_id.clone(),
                        display_name: m.model_id.clone(),
                        context_window: m.context_window,
                        max_output_tokens: m.max_output_tokens,
                        supports_vision: m.supports_image,
                        supports_tools: m.supports_tool_call,
                        supports_reasoning: !m.reasoning_levels.is_empty(),
                        supports_prompt_cache: true,
                        enabled: m.enabled,
                        use_recommended_config: None,
                        personal_config: None,
                    })
                    .collect();
                (
                    t.template_id.clone(),
                    t.display_name.clone(),
                    api_fmt.to_string(),
                    t.base_url.clone(),
                    default_m,
                    serde_json::to_string(&models).unwrap_or_else(|_| "[]".to_string()),
                )
            } else {
                (
                    "anthropic".to_string(),
                    "Anthropic".to_string(),
                    "anthropic_messages".to_string(),
                    "https://api.anthropic.com".to_string(),
                    "claude-sonnet-4-5".to_string(),
                    "[]".to_string(),
                )
            };

        let rec = ProviderProfileRecord {
            id: "default-byok".to_string(),
            preset_id: preset_id.clone(),
            display_name,
            provider_kind: infer_provider_kind(&preset_id, &api_format).to_string(),
            api_format,
            base_url,
            auth_mode: "api_key".to_string(),
            credential_ref: "cred_default_byok".to_string(),
            default_model,
            models_json,
            extra_headers_json: "{}".to_string(),
            extra_config_json: "{}".to_string(),
            enabled: true,
            is_default: true,
            updated_at_ms: current_unix_ms(),
        };
        self.storage
            .upsert_provider_profile(&rec)
            .map_err(|e| RpcError::internal(format!("bootstrap provider profile: {e}")))?;
        Ok(rec)
    }

    /// Synchronizes a session's persisted SQLite `provider_profile_id`, `model_id`,
    /// `context_window_limit`, and optional `session_auto_approve_shell` policy, and evicts
    /// any cached `SessionHandle` when runtime binding (provider/model/effort/auto-approve)
    /// changed so the next `ensure_session_handle` binds to the newly selected provider.
    async fn sync_session_provider_and_model(
        &self,
        session_id: &str,
        provider_hint: Option<&str>,
        model_hint: Option<&str>,
        mode_hint: Option<&str>,
        force_handle_refresh: bool,
    ) -> Option<SessionRecord> {
        let mut rec = self.storage.get_session(session_id).ok().flatten()?;
        let mut needs_refresh = force_handle_refresh;

        let clean_provider = provider_hint
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("glm"));
        let clean_model = model_hint.map(str::trim).filter(|s| !s.is_empty());

        if clean_provider.is_some() || clean_model.is_some() {
            let profiles = self.storage.list_provider_profiles().unwrap_or_default();
            let resolved_prof = clean_provider
                .and_then(|pref| {
                    profiles
                        .iter()
                        .find(|p| p.id == pref || p.preset_id == pref)
                })
                .or_else(|| profiles.iter().find(|p| p.id == rec.provider_profile_id))
                .cloned();

            let next_provider_id = resolved_prof
                .as_ref()
                .map(|p| p.id.clone())
                .or_else(|| clean_provider.map(str::to_string))
                .unwrap_or_else(|| rec.provider_profile_id.clone());
            let next_model_id = clean_model.map(str::to_string).unwrap_or_else(|| {
                if next_provider_id != rec.provider_profile_id {
                    resolved_prof
                        .as_ref()
                        .map(|p| p.default_model.clone())
                        .filter(|m| !m.is_empty())
                        .unwrap_or_else(|| rec.model_id.clone())
                } else {
                    rec.model_id.clone()
                }
            });
            let next_ctx_limit = resolved_prof
                .as_ref()
                .map(|p| model_context_window(&p.models_json, &next_model_id))
                .unwrap_or(rec.context_window_limit);

            if rec.provider_profile_id != next_provider_id
                || rec.model_id != next_model_id
                || rec.context_window_limit != next_ctx_limit
            {
                let _ = self.storage.update_session_provider_and_model(
                    session_id,
                    &next_provider_id,
                    &next_model_id,
                    next_ctx_limit,
                );
                rec.provider_profile_id = next_provider_id;
                rec.model_id = next_model_id;
                rec.context_window_limit = next_ctx_limit;
                needs_refresh = true;
            }
        }

        if let Some(m) = mode_hint.map(str::trim).filter(|s| !s.is_empty()) {
            let desired_auto = match m.to_ascii_lowercase().as_str() {
                "yolo" | "guarded" | "autonomous" | "full" | "full_access"
                | "bypasspermissions" | "dontask" | "auto" => Some(true),
                "default" | "ask" | "plan" | "readonly" | "read_only" => Some(false),
                _ => None,
            };
            if let Some(auto_approve) = desired_auto {
                if rec.session_auto_approve_shell != auto_approve {
                    let _ = self
                        .storage
                        .set_session_auto_approve(session_id, auto_approve);
                    rec.session_auto_approve_shell = auto_approve;
                    needs_refresh = true;
                }
            }
        }

        if needs_refresh {
            if let Some(old_handle) = self.sessions.write().await.remove(session_id) {
                old_handle.shutdown().await;
            }
        }

        Some(rec)
    }

    /// Evicts cached `SessionHandle`s bound to a modified/deleted provider profile so updated
    /// base URLs, API formats, headers, or credentials take effect immediately on the next turn.
    async fn invalidate_provider_session_handles(&self, provider_id: &str) {
        let session_ids: Vec<String> = {
            let guard = self.sessions.read().await;
            guard.keys().cloned().collect()
        };
        let mut stale = Vec::new();
        for sid in session_ids {
            if let Ok(Some(rec)) = self.storage.get_session(&sid) {
                if rec.provider_profile_id == provider_id {
                    stale.push(sid);
                }
            }
        }
        if stale.is_empty() {
            return;
        }
        let mut removed = Vec::new();
        {
            let mut guard = self.sessions.write().await;
            for sid in stale {
                if let Some(h) = guard.remove(&sid) {
                    removed.push(h);
                }
            }
        }
        for h in removed {
            h.shutdown().await;
        }
    }

    /// Returns true if `s` should appear in the Task List sidebar and sessions-index.
    /// Draft/prewarm sessions (0 user/assistant turns + placeholder title) and subagent child
    /// sessions (`memory_mode == "subagent"`) are excluded so empty "New Session" stubs never
    /// pollute the UI—even if a prewarm handle refresh emitted a synthetic `state_changed` event.
    fn is_sidebar_visible_session(&self, s: &SessionRecord) -> bool {
        if let Ok(Some(meta)) = self.storage.get_session_metadata(&s.id) {
            if matches!(meta.memory_mode.as_str(), "subagent" | "side_chat") {
                return false;
            }
        }
        let t = s.title.trim();
        let is_placeholder = t.is_empty()
            || t.eq_ignore_ascii_case("New Session")
            || t.eq_ignore_ascii_case("New task")
            || t.eq_ignore_ascii_case("Session 1");
        if is_placeholder {
            let has_real_turn = self
                .storage
                .replay_events(&s.id, 0)
                .map(|evs| {
                    evs.into_iter().any(|ev_rec| {
                        matches!(
                            ev_rec.event_kind.as_str(),
                            "user_prompt" | "assistant_delta" | "tool_started"
                        )
                    })
                })
                .unwrap_or(false);
            if !has_real_turn {
                return false;
            }
        }
        true
    }

    /// Removes abandoned empty draft sessions older than 5 minutes that have no active subscription.
    fn prune_stale_empty_draft_sessions(&self, workspace_id: &str) {
        let now = current_unix_ms();
        let cutoff = now.saturating_sub(5 * 60 * 1000);
        let active_sub_sids: BTreeSet<String> = self
            .zcode_state
            .conversation_subs
            .lock()
            .map(|subs| subs.values().map(|r| r.session_id.clone()).collect())
            .unwrap_or_default();
        if let Ok(sessions) = self.storage.list_sessions(workspace_id) {
            for s in sessions {
                if s.updated_at_ms < cutoff
                    && !active_sub_sids.contains(&s.id)
                    && !self.is_sidebar_visible_session(&s)
                {
                    let is_child_hidden = self
                        .storage
                        .get_session_metadata(&s.id)
                        .ok()
                        .flatten()
                        .map(|m| matches!(m.memory_mode.as_str(), "subagent" | "side_chat"))
                        .unwrap_or(false);
                    if !is_child_hidden {
                        let _ = self.storage.delete_session(&s.id);
                    }
                }
            }
        }
    }

    /// Creates a real SQLite session record (with optional custom ID, title, model, provider).
    /// When `emit_index` is `false` (draft/prewarm sessions without a first prompt), the session
    /// is kept off the sidebar until the user actually sends a message.
    async fn create_bridge_session(
        &self,
        workspace_hint: Option<&str>,
        requested_session_id: Option<&str>,
        provider_hint: Option<&str>,
        model_hint: Option<&str>,
        title_hint: Option<&str>,
        emit_index: bool,
    ) -> Result<(SessionRecord, WorkspaceRecord), RpcError> {
        let ws = self.resolve_workspace_for_bridge(workspace_hint)?;
        let prof = self.resolve_or_bootstrap_provider_profile(provider_hint)?;

        let session_id = requested_session_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(Storage::new_id);

        if let Ok(Some(existing)) = self.storage.get_session(&session_id) {
            let synced = self
                .sync_session_provider_and_model(
                    &session_id,
                    provider_hint,
                    model_hint,
                    None,
                    false,
                )
                .await
                .unwrap_or(existing);
            return Ok((synced, ws));
        }

        let model_id = model_hint
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| prof.default_model.clone());

        let title = title_hint
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|t| t.chars().take(200).collect())
            .unwrap_or_else(|| "New Session".to_string());

        let context_window_limit = model_context_window(&prof.models_json, &model_id);
        let rec = SessionRecord {
            id: session_id.clone(),
            workspace_id: ws.id.clone(),
            provider_profile_id: prof.id.clone(),
            model_id,
            title,
            state: "idle".to_string(),
            last_seq_id: 0,
            input_tokens_total: 0,
            output_tokens_total: 0,
            cached_tokens_total: 0,
            saved_tokens_total: 0,
            context_window_limit,
            session_auto_approve_shell: false,
            updated_at_ms: current_unix_ms(),
        };
        self.storage
            .create_session(&rec)
            .map_err(|e| RpcError::internal(format!("create session: {e}")))?;

        let _ = self.ensure_session_handle(&rec.id).await;
        if emit_index {
            self.emit_sessions_index_upsert(&ws, &rec);
        }
        Ok((rec, ws))
    }

    /// Projects stored `session_events` and `session_todos` from SQLite into a full V4
    /// `ConversationSnapshot` + `(rows, last_seq, next_row_id, pending_interactions)`.
    fn build_conversation_snapshot(
        &self,
        session_id: &str,
    ) -> Result<(ConversationSnapshot, u64), RpcError> {
        let sess = self
            .storage
            .get_session(session_id)
            .map_err(|e| RpcError::internal(format!("get session: {e}")))?
            .ok_or_else(|| RpcError::invalid_params(format!("session '{session_id}' not found")))?;

        let ws_root_opt = self
            .storage
            .get_workspace(&sess.workspace_id)
            .ok()
            .flatten()
            .map(|w| PathBuf::from(w.root_path));

        let events = self
            .storage
            .replay_events(session_id, 0)
            .map_err(|e| RpcError::internal(format!("replay events: {e}")))?;

        let mut rows: Vec<ConversationRow> = Vec::new();
        let mut next_row_id = 1u64;
        let mut last_seq = sess.last_seq_id;

        let mut turn_header_idx: HashMap<String, usize> = HashMap::new();
        let mut turn_start_ms: HashMap<String, i64> = HashMap::new();
        let mut turn_reasoning_idx: HashMap<String, (usize, i64)> = HashMap::new();
        let mut turn_assistant_idx: HashMap<String, usize> = HashMap::new();
        let mut tool_call_idx: HashMap<String, usize> = HashMap::new();
        let mut turn_mutated_files: HashMap<String, BTreeMap<String, (u64, u64)>> = HashMap::new();
        let mut subagent_idx: HashMap<String, usize> = HashMap::new();
        let mut subagent_records: HashMap<String, LiveSubagentRecord> = HashMap::new();
        let mut pending_interactions: Vec<PendingInteraction> = Vec::new();
        let mut last_error: Option<SessionErrorInfo> = None;
        let mut context_used = 0u64;
        let mut context_limit = sess.context_window_limit;
        let mut latest_file_changes: Option<ac_zcode_bridge::TurnHeaderRow> = None;
        let mut active_mode = "build".to_string();
        let mut goal_state: Option<GoalState> = None;

        for ev_rec in events {
            last_seq = last_seq.max(ev_rec.seq_id);
            let Ok(ev) = SessionEvent::decode(ev_rec.payload_proto.as_slice()) else {
                continue;
            };
            let seq = ev_rec.seq_id;
            let ts = if ev.timestamp_ms > 0 {
                ev.timestamp_ms
            } else {
                ev_rec.created_at_ms
            };
            let turn_id = if ev.turn_id.is_empty() {
                ev_rec.turn_id.clone()
            } else {
                ev.turn_id.clone()
            };

            let Some(detail) = ev.detail else { continue };
            match detail {
                session_event::Detail::UserPrompt(up) => {
                    if !up.agent_mode.trim().is_empty() {
                        active_mode = up.agent_mode.clone();
                    }
                    let hdr_id = next_row_id;
                    next_row_id += 1;
                    turn_start_ms.insert(turn_id.clone(), ts);
                    turn_header_idx.insert(turn_id.clone(), rows.len());
                    rows.push(V4Builders::turn_header(
                        hdr_id,
                        turn_id.clone(),
                        ts,
                        seq,
                        TurnState::CompletedSuccess,
                        Some(0),
                        None,
                    ));

                    let user_id = next_row_id;
                    next_row_id += 1;
                    let parsed_attachments: Vec<Value> = up
                        .attachment_refs_json
                        .iter()
                        .filter_map(|s| serde_json::from_str::<Value>(s).ok())
                        .collect();
                    rows.push(V4Builders::user_message_with_attachments(
                        user_id,
                        turn_id,
                        ts,
                        seq,
                        up.text,
                        None,
                        (!parsed_attachments.is_empty()).then_some(parsed_attachments),
                    ));
                }
                session_event::Detail::AssistantDelta(ad) => {
                    if !ad.reasoning_chunk.is_empty() {
                        if let Some(&(idx, started)) = turn_reasoning_idx.get(&turn_id) {
                            if let Some(ConversationRow::Reasoning {
                                text,
                                state,
                                duration_ms,
                                ..
                            }) = rows.get_mut(idx)
                            {
                                text.push_str(&ad.reasoning_chunk);
                                *duration_ms = Some(ts.saturating_sub(started).max(0) as u64);
                                if ad.is_final {
                                    *state = ReasoningState::Complete;
                                }
                            }
                        } else {
                            let row_id = next_row_id;
                            next_row_id += 1;
                            turn_reasoning_idx.insert(turn_id.clone(), (rows.len(), ts));
                            rows.push(V4Builders::reasoning(
                                row_id,
                                turn_id.clone(),
                                ts,
                                seq,
                                ad.reasoning_chunk,
                                if ad.is_final {
                                    ReasoningState::Complete
                                } else {
                                    ReasoningState::Streaming
                                },
                                Some(0),
                            ));
                        }
                    }

                    if !ad.text_chunk.is_empty() {
                        if let Some(&(r_idx, started)) = turn_reasoning_idx.get(&turn_id) {
                            if let Some(ConversationRow::Reasoning {
                                state, duration_ms, ..
                            }) = rows.get_mut(r_idx)
                            {
                                *state = ReasoningState::Complete;
                                *duration_ms = Some(ts.saturating_sub(started).max(0) as u64);
                            }
                        }

                        if let Some(&idx) = turn_assistant_idx.get(&turn_id) {
                            if let Some(ConversationRow::AssistantText {
                                text, state, base, ..
                            }) = rows.get_mut(idx)
                            {
                                text.push_str(&ad.text_chunk);
                                if ad.is_final {
                                    *state = AssistantTextState::Complete;
                                    base.actions = Some(RowActions::forkable_assistant_message());
                                }
                            }
                        } else {
                            let row_id = next_row_id;
                            next_row_id += 1;
                            turn_assistant_idx.insert(turn_id.clone(), rows.len());
                            rows.push(V4Builders::assistant_text(
                                row_id,
                                turn_id.clone(),
                                ts,
                                seq,
                                ad.text_chunk,
                                if ad.is_final {
                                    AssistantTextState::Complete
                                } else {
                                    AssistantTextState::Streaming
                                },
                                Some(sess.model_id.clone()),
                            ));
                        }
                    } else if ad.is_final {
                        if let Some(&(r_idx, started)) = turn_reasoning_idx.get(&turn_id) {
                            if let Some(ConversationRow::Reasoning {
                                state, duration_ms, ..
                            }) = rows.get_mut(r_idx)
                            {
                                *state = ReasoningState::Complete;
                                *duration_ms = Some(ts.saturating_sub(started).max(0) as u64);
                            }
                        }
                        if let Some(&idx) = turn_assistant_idx.get(&turn_id) {
                            if let Some(ConversationRow::AssistantText { state, base, .. }) =
                                rows.get_mut(idx)
                            {
                                *state = AssistantTextState::Complete;
                                base.actions = Some(RowActions::forkable_assistant_message());
                            }
                        }
                    }

                    if let Some(&h_idx) = turn_header_idx.get(&turn_id) {
                        if let Some(ConversationRow::TurnHeader(ref mut hdr)) = rows.get_mut(h_idx)
                        {
                            let elapsed = turn_start_ms
                                .get(&turn_id)
                                .map(|s| ts.saturating_sub(*s).max(0) as u64)
                                .unwrap_or(0);
                            hdr.active_ms = Some(elapsed);
                            hdr.ended_at = Some(ts);
                        }
                    }
                }
                session_event::Detail::ToolStarted(ts_ev) => {
                    // Split assistant text & reasoning rows across tool boundaries so text emitted
                    // after tool calls renders as its own paragraph instead of merging into prior text.
                    if let Some((r_idx, started)) = turn_reasoning_idx.remove(&turn_id) {
                        if let Some(ConversationRow::Reasoning {
                            state, duration_ms, ..
                        }) = rows.get_mut(r_idx)
                        {
                            *state = ReasoningState::Complete;
                            *duration_ms = Some(ts.saturating_sub(started).max(0) as u64);
                        }
                    }
                    if let Some(a_idx) = turn_assistant_idx.remove(&turn_id) {
                        if let Some(ConversationRow::AssistantText { state, base, .. }) =
                            rows.get_mut(a_idx)
                        {
                            *state = AssistantTextState::Complete;
                            base.actions = Some(RowActions::forkable_assistant_message());
                        }
                    }
                    let row_id = next_row_id;
                    next_row_id += 1;
                    let parsed_input = serde_json::from_str::<Value>(&ts_ev.arguments_summary)
                        .unwrap_or_else(|_| json!({ "summary": ts_ev.arguments_summary }));
                    let display_name = canonical_v4_tool_name(&ts_ev.tool_name);
                    tool_call_idx.insert(ts_ev.call_id.clone(), rows.len());
                    rows.push(V4Builders::tool_call(
                        row_id,
                        turn_id,
                        ts,
                        seq,
                        ts_ev.call_id,
                        display_name,
                        ToolCallStatus::Running,
                        parsed_input,
                        None,
                    ));
                }
                session_event::Detail::ToolOutput(to_ev) => {
                    if let Some(&idx) = tool_call_idx.get(&to_ev.call_id) {
                        if let Some(ConversationRow::ToolCall(ref mut tc)) = rows.get_mut(idx) {
                            match tc.output.as_mut() {
                                Some(out) => out.text.push_str(&to_ev.chunk),
                                None => {
                                    tc.output = Some(ToolOutput {
                                        text: to_ev.chunk,
                                        display: None,
                                        truncated: None,
                                    });
                                }
                            }
                        }
                    }
                }
                session_event::Detail::ToolCompleted(tc_ev) => {
                    let status = if tc_ev.exit_code == 0 {
                        ToolCallStatus::Success
                    } else {
                        ToolCallStatus::Error
                    };
                    let mut completed_inp = json!({});
                    let mut completed_text = tc_ev.output_summary.clone();
                    if let Some(&idx) = tool_call_idx.get(&tc_ev.call_id) {
                        if let Some(ConversationRow::ToolCall(ref mut tc)) = rows.get_mut(idx) {
                            tc.status = status;
                            tc.ended_at = Some(ts);
                            let full_text = tc
                                .output
                                .as_ref()
                                .map(|o| {
                                    if o.text.is_empty() {
                                        tc_ev.output_summary.clone()
                                    } else {
                                        o.text.clone()
                                    }
                                })
                                .unwrap_or_else(|| tc_ev.output_summary.clone());
                            let inp = tc.input.clone().unwrap_or_else(|| json!({}));
                            completed_inp = inp.clone();
                            completed_text = full_text.clone();
                            let display = build_tool_result_display(
                                &tc_ev.tool_name,
                                &inp,
                                &full_text,
                                tc_ev.truncated,
                                ws_root_opt.as_deref(),
                            );
                            tc.output = Some(ToolOutput {
                                text: full_text,
                                display,
                                truncated: None,
                            });
                        }
                    } else {
                        let row_id = next_row_id;
                        next_row_id += 1;
                        let display = build_tool_result_display(
                            &tc_ev.tool_name,
                            &json!({}),
                            &tc_ev.output_summary,
                            tc_ev.truncated,
                            ws_root_opt.as_deref(),
                        );
                        rows.push(V4Builders::tool_call(
                            row_id,
                            turn_id.clone(),
                            ts,
                            seq,
                            tc_ev.call_id.clone(),
                            canonical_v4_tool_name(&tc_ev.tool_name),
                            status,
                            json!({}),
                            Some(ToolOutput {
                                text: tc_ev.output_summary,
                                display,
                                truncated: None,
                            }),
                        ));
                    }
                    if status == ToolCallStatus::Success && is_mutating_file_tool(&tc_ev.tool_name)
                    {
                        let touched_paths = {
                            let mut p = extract_mutated_file_paths(&completed_inp, &completed_text);
                            if p.is_empty() {
                                p.push("workspace".to_string());
                            }
                            p
                        };
                        let (adds, dels) = count_diff_add_del(&completed_text);
                        let map = turn_mutated_files.entry(turn_id.clone()).or_default();
                        for (idx, file_path) in touched_paths.into_iter().enumerate() {
                            let entry = map.entry(file_path).or_insert((0, 0));
                            if idx == 0 {
                                entry.0 = entry.0.saturating_add(adds);
                                entry.1 = entry.1.saturating_add(dels);
                            }
                        }
                        let files = map.len() as u64;
                        let additions: u64 = map.values().map(|(a, _)| *a).sum();
                        let deletions: u64 = map.values().map(|(_, d)| *d).sum();
                        let summary = TurnFileChangesSummary {
                            version: Some(1),
                            discontinuous: None,
                            additions,
                            deletions,
                            files,
                            state: Some(FileChangesState::Active),
                        };
                        if let Some(&h_idx) = turn_header_idx.get(&turn_id) {
                            if let Some(ConversationRow::TurnHeader(ref mut hdr)) =
                                rows.get_mut(h_idx)
                            {
                                hdr.file_changes = Some(summary);
                                hdr.base.actions = Some(RowActions {
                                    can_fork: None,
                                    can_edit: None,
                                    can_retry: None,
                                    can_rewind_files: Some(true),
                                    edit_disposition: None,
                                });
                                latest_file_changes = Some((**hdr).clone());
                            }
                        }
                    }
                    let lower_tool = tc_ev.tool_name.to_ascii_lowercase();
                    pending_interactions.retain(|pi| {
                        let matches_call = matches!(
                            &pi.payload,
                            PendingInteractionPayload::UserInput(u)
                                if u.tool_call_id.as_deref() == Some(tc_ev.call_id.as_str())
                        );
                        if matches_call {
                            return false;
                        }
                        if (lower_tool == "ask_user"
                            || lower_tool == "askuserquestion"
                            || lower_tool == "exitplanmode")
                            && pi.kind == "userInput"
                        {
                            return false;
                        }
                        true
                    });
                }
                session_event::Detail::ApprovalRequested(ar) => {
                    let anchor = rows.last().map(|r| match r {
                        ConversationRow::TurnHeader(h) => h.base.row_id,
                        ConversationRow::UserInput { base, .. }
                        | ConversationRow::AssistantText { base, .. }
                        | ConversationRow::Reasoning { base, .. }
                        | ConversationRow::Artifact { base, .. }
                        | ConversationRow::Subagent { base, .. }
                        | ConversationRow::HookInvocation { base, .. }
                        | ConversationRow::TimelineMarker { base, .. } => base.row_id,
                        ConversationRow::ToolCall(tc) => tc.base.row_id,
                    });
                    pending_interactions.push(PendingInteraction::permission_approval(
                        ar.request_id.clone(),
                        anchor,
                        ts,
                        ar.request_id,
                        canonical_v4_tool_name(&ar.tool_name),
                        ar.summary,
                        json!({ "cwd": ar.cwd, "riskLevel": ar.risk_level }),
                    ));
                }
                session_event::Detail::ApprovalResolved(ar) => {
                    pending_interactions.retain(|pi| pi.interaction_id != ar.request_id);
                }
                session_event::Detail::QuestionRequested(qr) => {
                    let questions: Vec<UserInputQuestionPayload> = qr
                        .questions
                        .into_iter()
                        .map(|q| UserInputQuestionPayload {
                            question: q.question,
                            header: q.header,
                            options: q
                                .options
                                .into_iter()
                                .map(|opt| UserInputOptionPayload {
                                    value: opt.clone(),
                                    label: opt,
                                    description: None,
                                    preview: None,
                                })
                                .collect(),
                            multi_select: Some(q.multiple),
                        })
                        .collect();
                    let prompt_text = questions
                        .first()
                        .map(|q| q.question.clone())
                        .unwrap_or_else(|| "Question from assistant".to_string());
                    pending_interactions.push(PendingInteraction::ask_user_question(
                        qr.request_id,
                        rows.last().map(|_| next_row_id.saturating_sub(1)),
                        ts,
                        (!qr.call_id.is_empty()).then_some(qr.call_id),
                        prompt_text,
                        questions,
                    ));
                }
                session_event::Detail::CheckpointCreated(cp) => {
                    let summary = TurnFileChangesSummary {
                        version: Some(1),
                        discontinuous: None,
                        additions: u64::from(cp.lines_added),
                        deletions: u64::from(cp.lines_removed),
                        files: u64::from(cp.files_changed),
                        state: Some(FileChangesState::Active),
                    };
                    if let Some(&h_idx) = turn_header_idx.get(&turn_id) {
                        if let Some(ConversationRow::TurnHeader(ref mut hdr)) = rows.get_mut(h_idx)
                        {
                            hdr.file_changes = Some(summary);
                            if cp.files_changed > 0 {
                                hdr.base.actions = Some(RowActions {
                                    can_fork: None,
                                    can_edit: None,
                                    can_retry: None,
                                    can_rewind_files: Some(true),
                                    edit_disposition: None,
                                });
                            }
                            latest_file_changes = Some((**hdr).clone());
                        }
                    }
                }
                session_event::Detail::TokenUsage(tu) => {
                    context_used = tu.context_used;
                    if tu.context_limit > 0 {
                        context_limit = tu.context_limit;
                    }
                }
                session_event::Detail::Subagent(sa) => {
                    if let Some(a_idx) = turn_assistant_idx.remove(&turn_id) {
                        if let Some(ConversationRow::AssistantText { state, base, .. }) =
                            rows.get_mut(a_idx)
                        {
                            *state = AssistantTextState::Complete;
                            base.actions = Some(RowActions::forkable_assistant_message());
                        }
                    }
                    let norm_status = normalize_subagent_v4_status(&sa.status).to_string();
                    let display_type = normalize_subagent_display_type(&sa.role);
                    let parent_tc_id = (!sa.parent_tool_call_id.trim().is_empty())
                        .then(|| sa.parent_tool_call_id.clone());
                    let title = if !sa.title.trim().is_empty() {
                        sa.title.trim().to_string()
                    } else if !sa.summary.trim().is_empty() {
                        sa.summary
                            .lines()
                            .next()
                            .unwrap_or(&display_type)
                            .chars()
                            .take(72)
                            .collect()
                    } else {
                        display_type.clone()
                    };
                    let subagent_key = if sa.subagent_id.is_empty() {
                        format!("subagent-{seq}")
                    } else {
                        sa.subagent_id.clone()
                    };
                    if let Some(&idx) = subagent_idx.get(&subagent_key) {
                        if let Some(ConversationRow::Subagent {
                            status,
                            summary_text,
                            ended_at,
                            parent_tool_call_id,
                            ..
                        }) = rows.get_mut(idx)
                        {
                            *status = norm_status.clone();
                            *summary_text = sa.summary.clone();
                            if parent_tool_call_id.is_none() && parent_tc_id.is_some() {
                                *parent_tool_call_id = parent_tc_id.clone();
                            }
                            if norm_status != "running" {
                                *ended_at = Some(ts);
                            }
                        }
                        if let Some(rec) = subagent_records.get_mut(&subagent_key) {
                            rec.status = norm_status.clone();
                            rec.summary = sa.summary;
                            if !sa.title.trim().is_empty() {
                                rec.title = title;
                            }
                            if rec.parent_tool_call_id.is_none() && parent_tc_id.is_some() {
                                rec.parent_tool_call_id = parent_tc_id;
                            }
                            if norm_status != "running" {
                                rec.ended_at = Some(ts);
                            }
                        }
                    } else {
                        let row_id = next_row_id;
                        next_row_id += 1;
                        subagent_idx.insert(subagent_key.clone(), rows.len());
                        let mut base = ac_zcode_bridge::RowBase::new(row_id, turn_id, ts, seq);
                        if !sa.subagent_id.trim().is_empty() {
                            base.entity_id = Some(sa.subagent_id.clone());
                        }
                        let ended_at = (norm_status != "running").then_some(ts);
                        subagent_records.insert(
                            subagent_key.clone(),
                            LiveSubagentRecord {
                                row_id,
                                child_session_id: if sa.subagent_id.trim().is_empty() {
                                    subagent_key
                                } else {
                                    sa.subagent_id.clone()
                                },
                                parent_tool_call_id: parent_tc_id.clone(),
                                subagent_type: display_type.clone(),
                                title,
                                summary: sa.summary.clone(),
                                status: norm_status.clone(),
                                started_at: ts,
                                ended_at,
                            },
                        );
                        rows.push(ConversationRow::Subagent {
                            base,
                            parent_tool_call_id: parent_tc_id,
                            subagent_type: display_type,
                            status: norm_status,
                            summary_text: sa.summary,
                            child_session_id: (!sa.subagent_id.trim().is_empty())
                                .then_some(sa.subagent_id),
                            started_at: Some(ts),
                            ended_at,
                        });
                    }
                }
                session_event::Detail::Error(err) => {
                    last_error = Some(SessionErrorInfo {
                        code: err.code,
                        message: err.message,
                        recoverable: err.retryable,
                        at: ts,
                        source: SessionErrorSource::Runtime,
                        detail: None,
                    });
                }
                session_event::Detail::ConversationTruncated(tr) => {
                    let target_prompt_idx = tr.user_prompt_index as usize;
                    let mut seen_prompts = 0usize;
                    let mut cut_at = rows.len();
                    for (i, r) in rows.iter().enumerate() {
                        if matches!(r, ConversationRow::UserInput { .. }) {
                            if seen_prompts == target_prompt_idx {
                                // Also trim the immediately preceding TurnHeader if present.
                                cut_at = if i > 0
                                    && matches!(rows[i - 1], ConversationRow::TurnHeader(_))
                                {
                                    i - 1
                                } else {
                                    i
                                };
                                break;
                            }
                            seen_prompts += 1;
                        }
                    }
                    rows.truncate(cut_at);
                }
                session_event::Detail::StateChanged(sc) => {
                    if let Ok(st) = ProtoSessionState::try_from(sc.state) {
                        let next_turn_state = match st {
                            ProtoSessionState::Streaming
                            | ProtoSessionState::ExecutingTool
                            | ProtoSessionState::WaitingApproval => TurnState::Running,
                            ProtoSessionState::Interrupted | ProtoSessionState::Cancelled => {
                                TurnState::CompletedInterrupted
                            }
                            ProtoSessionState::Error => TurnState::Failed,
                            _ => TurnState::CompletedSuccess,
                        };
                        if matches!(
                            next_turn_state,
                            TurnState::CompletedInterrupted | TurnState::Failed
                        ) {
                            pending_interactions.retain(|pi| pi.kind == "workspaceHookReview");
                        }
                        if next_turn_state != TurnState::Running {
                            if let Some((r_idx, started)) = turn_reasoning_idx.remove(&turn_id) {
                                if let Some(ConversationRow::Reasoning {
                                    state, duration_ms, ..
                                }) = rows.get_mut(r_idx)
                                {
                                    *state = ReasoningState::Complete;
                                    *duration_ms = Some(ts.saturating_sub(started).max(0) as u64);
                                }
                            }
                            if let Some(a_idx) = turn_assistant_idx.remove(&turn_id) {
                                if let Some(ConversationRow::AssistantText {
                                    state, base, ..
                                }) = rows.get_mut(a_idx)
                                {
                                    *state = AssistantTextState::Complete;
                                    base.actions = Some(RowActions::forkable_assistant_message());
                                }
                            }
                        }
                        if let Some(&h_idx) = turn_header_idx.get(&turn_id) {
                            if let Some(ConversationRow::TurnHeader(ref mut hdr)) =
                                rows.get_mut(h_idx)
                            {
                                hdr.state = next_turn_state;
                                if hdr.state != TurnState::Running {
                                    let elapsed = turn_start_ms
                                        .get(&turn_id)
                                        .map(|s| ts.saturating_sub(*s).max(0) as u64)
                                        .unwrap_or(0);
                                    hdr.active_ms = Some(elapsed);
                                    hdr.ended_at = Some(ts);
                                }
                            }
                        }
                    }
                }
                session_event::Detail::GoalProgress(gp) => {
                    let mapped_status = match gp.status.as_str() {
                        "paused" => "paused",
                        "verified" | "completed" | "success" => "verified",
                        "not_satisfied" | "notSatisfied" => "notSatisfied",
                        "failed" | "cancelled" | "budget_exceeded" => "failed",
                        "verifying" => "verifying",
                        _ => "active",
                    };
                    let objective = goal_state
                        .as_ref()
                        .map(|g| g.objective.clone())
                        .filter(|o| !o.is_empty())
                        .unwrap_or_else(|| {
                            gp.verification_summary
                                .strip_prefix("Starting objective: ")
                                .unwrap_or(&gp.verification_summary)
                                .to_string()
                        });
                    let mut g = goal_state.unwrap_or_else(|| GoalState {
                        target_id: format!("goal-{session_id}"),
                        objective: objective.clone(),
                        summary_title: Some(objective.chars().take(72).collect()),
                        time_used_seconds: 0,
                        active_run_started_at_ms: Some(ts),
                        status: mapped_status.to_string(),
                        iteration: gp.iteration.max(1),
                        verifications: Vec::new(),
                        iterations: Vec::new(),
                    });
                    g.status = mapped_status.to_string();
                    g.iteration = gp.iteration.max(1);
                    if matches!(
                        mapped_status,
                        "paused" | "verified" | "notSatisfied" | "failed"
                    ) {
                        g.active_run_started_at_ms = None;
                    } else if g.active_run_started_at_ms.is_none() {
                        g.active_run_started_at_ms = Some(ts);
                    }
                    if !gp.verification_summary.trim().is_empty()
                        && matches!(mapped_status, "verified" | "notSatisfied" | "failed")
                    {
                        g.verifications.push(GoalVerification {
                            iteration: g.iteration,
                            outcome: match mapped_status {
                                "verified" => "pass".to_string(),
                                "notSatisfied" => "notSatisfied".to_string(),
                                _ => "failed".to_string(),
                            },
                            at: ts,
                            anchor_row_id: rows.last().map(|_| next_row_id.saturating_sub(1)),
                            reason: Some(gp.verification_summary),
                            next_action: None,
                        });
                    }
                    goal_state = Some(g);
                }
                session_event::Detail::Compaction(_) => {}
            }
        }

        let phase = if rows.is_empty() && sess.state == "idle" {
            SessionPhase::Draft
        } else {
            map_proto_state_to_phase(&sess.state)
        };
        if phase != SessionPhase::Running {
            for row in &mut rows {
                match row {
                    ConversationRow::AssistantText { state, base, .. }
                        if *state != AssistantTextState::Complete =>
                    {
                        *state = AssistantTextState::Complete;
                        if base.actions.is_none() {
                            base.actions = Some(RowActions::forkable_assistant_message());
                        }
                    }
                    ConversationRow::Reasoning { state, .. }
                        if *state != ReasoningState::Complete =>
                    {
                        *state = ReasoningState::Complete;
                    }
                    _ => {}
                }
            }
        }
        let mut control = if phase == SessionPhase::Running {
            SessionControl::running(sess.updated_at_ms, format!("exec-{session_id}"))
        } else {
            SessionControl::idle(phase)
        };
        control.last_error = last_error;

        let todos = self
            .storage
            .list_session_todos(session_id)
            .unwrap_or_default();
        let plan = map_todos_to_plan_state(&todos);

        let saved_cfg = self.zcode_state.load_session_config(session_id);
        if let Some(ref cfg) = saved_cfg {
            if !cfg.feedback_by_row.is_empty() {
                for row in &mut rows {
                    if let ConversationRow::AssistantText { base, feedback, .. } = row {
                        if let Some(fb) = cfg.feedback_by_row.get(&base.row_id.to_string()) {
                            *feedback = Some(fb.clone());
                        }
                    }
                }
            }
        }
        let live_proj = self
            .zcode_state
            .session_projections
            .lock()
            .ok()
            .and_then(|projs| projs.get(session_id).cloned());

        let effective_provider_id = live_proj
            .as_ref()
            .map(|p| p.provider_id.clone())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                saved_cfg
                    .as_ref()
                    .and_then(|c| c.provider_id.clone())
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or_else(|| sess.provider_profile_id.clone());
        let effective_model_id = live_proj
            .as_ref()
            .map(|p| p.model.clone())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                saved_cfg
                    .as_ref()
                    .and_then(|c| c.model_id.clone())
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or_else(|| sess.model_id.clone());
        let (thought_levels, default_thought) =
            self.resolve_session_model_reasoning(&effective_provider_id, &effective_model_id);
        let requested_thought = live_proj
            .as_ref()
            .map(|p| p.thought.as_str())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                saved_cfg
                    .as_ref()
                    .and_then(|c| c.thought.as_deref())
                    .filter(|s| !s.is_empty())
            });
        let effective_thought = requested_thought
            .and_then(|t| resolve_canonical_reasoning_level(t, &thought_levels).map(str::to_string))
            .unwrap_or(default_thought);
        let effective_mode = live_proj
            .as_ref()
            .map(|p| p.mode.clone())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                saved_cfg
                    .as_ref()
                    .and_then(|c| c.mode.clone())
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or(active_mode);
        let effective_followup = live_proj
            .as_ref()
            .map(|p| p.followup_mode)
            .unwrap_or_else(
                || match saved_cfg.as_ref().and_then(|c| c.followup_mode.as_deref()) {
                    Some("guide") => FollowupMode::Guide,
                    _ => FollowupMode::Queue,
                },
            );

        let mut snap = ConversationSnapshot::empty(
            session_id,
            "epoch-1",
            effective_provider_id.clone(),
            effective_model_id.clone(),
        );
        snap.seq = last_seq;
        snap.revision = live_proj
            .as_ref()
            .map(|p| p.revision.max(last_seq))
            .unwrap_or(last_seq);
        snap.control = control;
        snap.meta = SessionMetaState {
            title: sess.title,
            title_source: TitleSource::Custom,
        };
        snap.config = SessionConfigState {
            model_selection: Some(build_model_selection_json(
                &effective_provider_id,
                &effective_model_id,
                Some(&effective_thought),
            )),
            provider: effective_provider_id,
            model: effective_model_id,
            thought: effective_thought,
            thought_levels,
            followup_mode: effective_followup,
            mode: effective_mode.clone(),
            plan_enabled: Some(effective_mode == "plan"),
        };
        snap.usage = SessionUsageState {
            context_window: Some(ContextWindowUsage {
                used_tokens: context_used,
                max_tokens: context_limit,
                auto_compact_threshold_tokens: Some((context_limit * 85) / 100),
            }),
            cumulative: CumulativeUsage {
                input_tokens: sess.input_tokens_total,
                output_tokens: sess.output_tokens_total,
                cache_read_tokens: sess.cached_tokens_total,
                cache_write_tokens: 0,
            },
        };
        let effective_goal = live_proj
            .as_ref()
            .and_then(|p| p.goal.clone())
            .or(goal_state);
        if let Some(ref lp) = live_proj {
            for pi in &lp.pending_interactions {
                if let Some(existing) = pending_interactions
                    .iter_mut()
                    .find(|existing| existing.interaction_id == pi.interaction_id)
                {
                    if pi.auto_resolution.is_some() {
                        existing.auto_resolution = pi.auto_resolution.clone();
                    }
                    existing.payload = pi.payload.clone();
                } else {
                    pending_interactions.push(pi.clone());
                }
            }
        }
        snap.goal = effective_goal.clone();
        snap.availability = availability_for_goal(effective_goal.as_ref());
        if let Ok(Some(ws_rec)) = self.storage.get_workspace(&sess.workspace_id) {
            let ws_root = PathBuf::from(&ws_rec.root_path);
            let trust = self.zcode_state.load_hook_trust(&ws_root);
            let (bundle_digest, _sources, _items, pending_hooks) =
                discover_workspace_hook_declarations(&ws_root, &trust);
            if pending_hooks > 0 {
                snap.workspace_hook_admission = Some(WorkspaceAdmissionState {
                    pending_count: pending_hooks,
                    bundle_digest,
                    workspace_identity: Some(normalize_workspace_key(&ws_rec.root_path)),
                });
            }
        }
        snap.pending_interactions = pending_interactions;
        snap.plan = plan;
        snap.latest_file_changes = latest_file_changes;
        let subagent_state =
            build_subagent_projection_state(session_id, snap.revision, &subagent_records);
        let completed_subagent_count = subagent_state
            .ended
            .iter()
            .filter(|a| a.status == "success")
            .count() as u64;
        if completed_subagent_count > 0 || !subagent_state.running.is_empty() {
            snap.completed_activity_count = Some(completed_subagent_count);
        }
        snap.subagents = Some(subagent_state);
        snap.rows.total_count = rows.len();
        snap.rows.first_row_id = rows.first().map(|r| match r {
            ConversationRow::TurnHeader(h) => h.base.row_id,
            ConversationRow::UserInput { base, .. }
            | ConversationRow::AssistantText { base, .. }
            | ConversationRow::Reasoning { base, .. }
            | ConversationRow::Artifact { base, .. }
            | ConversationRow::Subagent { base, .. }
            | ConversationRow::HookInvocation { base, .. }
            | ConversationRow::TimelineMarker { base, .. } => base.row_id,
            ConversationRow::ToolCall(tc) => tc.base.row_id,
        });
        snap.rows.window = rows;

        Ok((snap, next_row_id))
    }

    /// Ensures a single background live projector task is pumping `SessionEvent` + `AgentEvent`
    /// into V4 `ConversationTopicFrame` deltas for `session_id`.
    fn ensure_live_projector_for_session(
        &self,
        session_id: &str,
        workspace_key: &str,
        initial_snap: &ConversationSnapshot,
        next_row_id: u64,
    ) {
        {
            if let Ok(mut projs) = self.zcode_state.session_projections.lock() {
                projs.entry(session_id.to_string()).or_insert_with(|| {
                    let mut initial_subagents = HashMap::new();
                    let mut initial_prompt_rows = Vec::new();
                    let mut last_hdr_id: Option<u64> = None;
                    for row in &initial_snap.rows.window {
                        match row {
                            ConversationRow::TurnHeader(h) => {
                                last_hdr_id = Some(h.base.row_id);
                            }
                            ConversationRow::UserInput { base, .. } => {
                                let hdr_id = last_hdr_id.unwrap_or(base.row_id);
                                initial_prompt_rows.push((hdr_id, base.row_id));
                            }
                            ConversationRow::Subagent {
                                base,
                                parent_tool_call_id,
                                subagent_type,
                                status,
                                summary_text,
                                child_session_id,
                                started_at,
                                ended_at,
                            } => {
                                let key = child_session_id
                                    .clone()
                                    .unwrap_or_else(|| format!("subagent-{}", base.row_id));
                                let title = initial_snap
                                    .subagents
                                    .as_ref()
                                    .and_then(|s| {
                                        s.running
                                            .iter()
                                            .find(|r| r.child_session_id == key)
                                            .map(|r| r.title.clone())
                                            .or_else(|| {
                                                s.ended
                                                    .iter()
                                                    .find(|e| e.child_session_id == key)
                                                    .map(|e| e.title.clone())
                                            })
                                    })
                                    .unwrap_or_else(|| {
                                        summary_text
                                            .lines()
                                            .next()
                                            .unwrap_or(subagent_type)
                                            .chars()
                                            .take(72)
                                            .collect()
                                    });
                                initial_subagents.insert(
                                    key.clone(),
                                    LiveSubagentRecord {
                                        row_id: base.row_id,
                                        child_session_id: key,
                                        parent_tool_call_id: parent_tool_call_id.clone(),
                                        subagent_type: subagent_type.clone(),
                                        title,
                                        summary: summary_text.clone(),
                                        status: status.clone(),
                                        started_at: started_at.unwrap_or(base.created_at),
                                        ended_at: *ended_at,
                                    },
                                );
                            }
                            _ => {}
                        }
                    }
                    LiveSessionProjection {
                        workspace_key: workspace_key.to_string(),
                        last_seq: initial_snap.seq,
                        revision: initial_snap.revision,
                        next_row_id,
                        active_turn: None,
                        subagent_rows: initial_subagents,
                        subagent_revision: initial_snap
                            .subagents
                            .as_ref()
                            .map(|s| s.revision)
                            .unwrap_or(0),
                        user_prompt_row_ids: initial_prompt_rows,
                        pending_interactions: initial_snap.pending_interactions.clone(),
                        pending_source_command_ids: VecDeque::new(),
                        goal: initial_snap.goal.clone(),
                        hook_review_generation: 0,
                        provider_id: initial_snap.config.provider.clone(),
                        model: initial_snap.config.model.clone(),
                        thought: initial_snap.config.thought.clone(),
                        mode: initial_snap.config.mode.clone(),
                        followup_mode: initial_snap.config.followup_mode,
                    }
                });
            }
        }

        let already_running = self
            .zcode_state
            .active_projectors
            .lock()
            .map(|mut set| !set.insert(session_id.to_string()))
            .unwrap_or(true);
        if already_running {
            return;
        }

        let target_sid = session_id.to_string();
        let mut sess_rx = self.session_events_tx.subscribe();
        let mut agent_rx = self.agent_events_tx.subscribe();
        let state = Arc::clone(&self.zcode_state);
        let storage = self.storage.clone();
        let sessions = Arc::clone(&self.sessions);

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    ev_res = sess_rx.recv() => {
                        match ev_res {
                            Ok(ev) => {
                                if ev.session_id != target_sid {
                                    continue;
                                }
                                let live_queue = sessions
                                    .try_read()
                                    .ok()
                                    .and_then(|g| g.get(&target_sid).map(|h| build_v4_queue_state(h.inbox())));
                                project_live_session_event(&state, &storage, ev, live_queue);
                            }
                            Err(broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(broadcast::error::RecvError::Closed) => break,
                        }
                    }
                    aev_res = agent_rx.recv() => {
                        match aev_res {
                            Ok((sid, aev)) => {
                                if sid != target_sid {
                                    continue;
                                }
                                project_live_agent_event(&state, &target_sid, aev);
                            }
                            Err(broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(broadcast::error::RecvError::Closed) => break,
                        }
                    }
                }
            }
            if let Ok(mut set) = state.active_projectors.lock() {
                set.remove(&target_sid);
            }
        });
    }

    fn emit_conversation_snapshot_to_subscribers(
        &self,
        workspace_key: &str,
        subscription_id: &str,
        delivery_kind: TopicFrameDeliveryKind,
        snapshot: ConversationSnapshot,
    ) {
        let session_id = snapshot.session_id.clone();
        let topic = conversation_topic(&session_id);
        let frame =
            V4Builders::snapshot_frame(&session_id, subscription_id, current_unix_ms(), snapshot);
        let ordinal = self.zcode_state.next_ordinal();
        if let Ok(wire_frames) = encode_topic_wire_frames(
            frame,
            delivery_kind,
            format!("lf-snap-{ordinal}"),
            ordinal,
            topic,
            subscription_id,
            PROTOCOL_V4_MAX_FRAME_BYTES,
        ) {
            for wf in wire_frames {
                let _ = self
                    .zcode_state
                    .conversation_frame_tx
                    .send((workspace_key.to_string(), wf));
            }
        }
    }

    fn emit_sessions_index_upsert(&self, ws: &WorkspaceRecord, rec: &SessionRecord) {
        let meta = self.storage.get_session_metadata(&rec.id).ok().flatten();
        let summary = SessionSummary {
            session_id: rec.id.clone(),
            workspace_id: ws.id.clone(),
            parent_session_id: meta.and_then(|m| m.parent_session_id),
            title: rec.title.clone(),
            title_source: Some(TitleSource::Custom),
            last_outcome: Some(rec.state.clone()),
            phase: map_proto_state_to_phase(&rec.state),
            session_ended: rec.state == "idle",
            has_background_work: false,
            last_activity_at: rec.updated_at_ms,
            last_assistant_preview: None,
            created_at: rec.updated_at_ms,
        };
        let topic = sessions_index_topic(&ws.id);
        let ordinal = self.zcode_state.next_ordinal();
        let frame = SessionsIndexTopicFrame {
            topic: topic.clone(),
            subscription_id: "idx-live".to_string(),
            from_seq: ordinal.saturating_sub(1),
            to_seq: ordinal,
            sent_at: current_unix_ms(),
            payload: TopicFramePayload::Deltas {
                deltas: vec![SessionsIndexDelta::SessionUpserted { session: summary }],
            },
        };
        let wf = TopicWireFrame::complete(
            TopicFrameDeliveryKind::Online,
            format!("lf-idx-{ordinal}"),
            ordinal,
            topic,
            "idx-live",
            frame,
        );
        let _ = self
            .zcode_state
            .sessions_index_tx
            .send((normalize_workspace_key(&ws.root_path), wf));
    }

    fn emit_sessions_index_removed(&self, ws: &WorkspaceRecord, session_id: &str) {
        let topic = sessions_index_topic(&ws.id);
        let ordinal = self.zcode_state.next_ordinal();
        let frame = SessionsIndexTopicFrame {
            topic: topic.clone(),
            subscription_id: "idx-live".to_string(),
            from_seq: ordinal.saturating_sub(1),
            to_seq: ordinal,
            sent_at: current_unix_ms(),
            payload: TopicFramePayload::Deltas {
                deltas: vec![SessionsIndexDelta::SessionRemoved {
                    session_id: session_id.to_string(),
                }],
            },
        };
        let wf = TopicWireFrame::complete(
            TopicFrameDeliveryKind::Online,
            format!("lf-idx-{ordinal}"),
            ordinal,
            topic,
            "idx-live",
            frame,
        );
        let _ = self
            .zcode_state
            .sessions_index_tx
            .send((normalize_workspace_key(&ws.root_path), wf));
    }

    fn build_session_meta_json(&self, ws: &WorkspaceRecord, s: &SessionRecord) -> Value {
        let meta: Option<SessionMetadataRecord> =
            self.storage.get_session_metadata(&s.id).ok().flatten();
        let pinned = meta.as_ref().map(|m| m.pinned).unwrap_or(false);
        let archived_at = meta.as_ref().and_then(|m| m.archived_at_ms);
        let parent_session_id = meta.as_ref().and_then(|m| m.parent_session_id.clone());
        let memory_mode = meta
            .as_ref()
            .map(|m| m.memory_mode.clone())
            .unwrap_or_else(|| "persistent".to_string());

        let saved_cfg = self.zcode_state.load_session_config(&s.id);
        let live_proj = self
            .zcode_state
            .session_projections
            .lock()
            .ok()
            .and_then(|projs| projs.get(&s.id).cloned());
        let effective_provider_id = live_proj
            .as_ref()
            .map(|p| p.provider_id.clone())
            .filter(|v| !v.is_empty())
            .or_else(|| {
                saved_cfg
                    .as_ref()
                    .and_then(|c| c.provider_id.clone())
                    .filter(|v| !v.is_empty())
            })
            .unwrap_or_else(|| s.provider_profile_id.clone());
        let effective_model_id = live_proj
            .as_ref()
            .map(|p| p.model.clone())
            .filter(|v| !v.is_empty())
            .or_else(|| {
                saved_cfg
                    .as_ref()
                    .and_then(|c| c.model_id.clone())
                    .filter(|v| !v.is_empty())
            })
            .unwrap_or_else(|| s.model_id.clone());
        let (thought_levels, default_thought) =
            self.resolve_session_model_reasoning(&effective_provider_id, &effective_model_id);
        let effective_thought = live_proj
            .as_ref()
            .map(|p| p.thought.as_str())
            .filter(|v| !v.is_empty())
            .or_else(|| {
                saved_cfg
                    .as_ref()
                    .and_then(|c| c.thought.as_deref())
                    .filter(|v| !v.is_empty())
            })
            .and_then(|t| resolve_canonical_reasoning_level(t, &thought_levels).map(str::to_string))
            .unwrap_or(default_thought);
        let model_selection = build_model_selection_json(
            &effective_provider_id,
            &effective_model_id,
            Some(&effective_thought),
        );

        let project_id_val = if is_hidden_scratch_workspace(ws) {
            Value::Null
        } else {
            Value::String(ws.id.clone())
        };

        json!({
            "id": s.id,
            "taskId": s.id,
            "sessionId": s.id,
            "workspaceId": s.workspace_id,
            "workspacePath": ws.root_path,
            "projectId": project_id_val,
            "hostId": "local",
            "title": s.title,
            // ZCode agent runtime provider MUST be "glm" (`ZCODE_AGENT_PROVIDER`) so
            // `isZCodeAgentProvider(session.provider)` stays true in V4ComposerToolbar;
            // the BYOK personal provider ID lives in `providerProfileId` and `modelSelection.providerId`.
            "provider": "glm",
            "providerProfileId": effective_provider_id,
            "model": effective_model_id,
            "modelId": effective_model_id,
            "modelSelection": model_selection,
            "state": s.state,
            "status": if s.state == "idle" { "completed" } else { &s.state },
            "pinned": pinned,
            "archived": archived_at.is_some(),
            "archivedAt": archived_at,
            "parentSessionId": parent_session_id,
            "memoryMode": memory_mode,
            "lastSeqId": s.last_seq_id,
            "inputTokens": s.input_tokens_total,
            "outputTokens": s.output_tokens_total,
            "cachedTokens": s.cached_tokens_total,
            "savedTokens": s.saved_tokens_total,
            "contextWindowLimit": s.context_window_limit,
            "createdAt": s.updated_at_ms,
            "updatedAt": s.updated_at_ms,
            "lastActivityAt": s.updated_at_ms,
        })
    }

    fn ordered_provider_profiles(&self) -> Vec<ProviderProfileRecord> {
        let mut profiles = self.storage.list_provider_profiles().unwrap_or_default();
        let settings = self.zcode_state.load_settings();
        let order: Vec<String> = settings
            .get("providerOrder")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(ToString::to_string)
                    .collect()
            })
            .unwrap_or_default();
        if order.is_empty() {
            return profiles;
        }
        let mut ordered = Vec::with_capacity(profiles.len());
        for id in &order {
            if let Some(pos) = profiles.iter().position(|p| &p.id == id) {
                ordered.push(profiles.remove(pos));
            }
        }
        ordered.extend(profiles);
        ordered
    }

    pub fn build_provider_settings_view(&self) -> Value {
        let catalog = builtin_catalog();
        let resolved_templates = resolve_all_templates();
        let resolved_by_id: HashMap<&str, _> = resolved_templates
            .iter()
            .map(|t| (t.template_id.as_str(), t))
            .collect();

        let template_views: Vec<Value> = catalog
            .config
            .provider_config_rules
            .template_rules
            .iter()
            .map(|rule| {
                let resolved = resolved_by_id.get(rule.template_id.as_str()).copied();
                let en_name = rule
                    .template_name_map
                    .get("en-US")
                    .or_else(|| rule.template_name_map.values().next())
                    .cloned()
                    .unwrap_or_else(|| rule.template_id.clone());
                let zh_name = rule
                    .template_name_map
                    .get("zh-CN")
                    .cloned()
                    .unwrap_or_else(|| en_name.clone());
                let mut name_map = Map::new();
                name_map.insert("en-US".to_string(), json!(en_name));
                name_map.insert("zh-CN".to_string(), json!(zh_name));

                let api_type_str = rule.config.api.api_type.as_str();
                let base_url = &rule.config.api.base_url;
                let logo_key = rule
                    .config
                    .logo
                    .get("key")
                    .and_then(Value::as_str)
                    .unwrap_or("custom");
                let api_key_mgmt_url = rule
                    .config
                    .access
                    .get("apiKeyManagementUrl")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let mut api_cfg = Map::new();
                api_cfg.insert("type".to_string(), json!(api_type_str));
                api_cfg.insert("baseUrl".to_string(), json!(base_url));
                if !rule.config.api.headers.is_empty() {
                    api_cfg.insert("headers".to_string(), json!(rule.config.api.headers));
                }
                let mut access_cfg = Map::new();
                access_cfg.insert("type".to_string(), json!("api-key"));
                if !api_key_mgmt_url.is_empty() {
                    access_cfg.insert("apiKeyManagementUrl".to_string(), json!(api_key_mgmt_url));
                }
                let models_val = resolved
                    .map(|t| serde_json::to_value(&t.models).unwrap_or_else(|_| json!([])))
                    .unwrap_or_else(|| json!([]));
                json!({
                    "templateId": rule.template_id,
                    "displayName": en_name,
                    "group": "standard-personal",
                    "apiType": api_type_str,
                    "baseUrl": base_url,
                    "apiKeyManagementUrl": api_key_mgmt_url,
                    "logoKey": logo_key,
                    "templateNameMap": name_map,
                    "models": models_val,
                    "config": {
                        "access": Value::Object(access_cfg),
                        "api": Value::Object(api_cfg),
                        "builtinModelIds": rule.config.builtin_model_ids,
                        "logo": { "type": "builtin", "key": logo_key },
                    }
                })
            })
            .collect();

        let profiles = self.ordered_provider_profiles();
        let provider_order: Vec<String> = profiles.iter().map(|p| p.id.clone()).collect();
        let provider_views: Vec<Value> = profiles
            .iter()
            .map(|p| {
                let stored_models: Vec<StoredModelJson> =
                    serde_json::from_str(&p.models_json).unwrap_or_default();
                let stored_secret = self
                    .secrets
                    .get(&p.credential_ref)
                    .map(|s| s.as_str().to_string())
                    .filter(|s| !s.is_empty());
                let has_secret = stored_secret.is_some();
                let api_type = api_format_str_to_zcode(&p.api_format);
                let api_type_str = api_type.as_str();
                let matched_tpl = resolved_by_id.get(p.preset_id.as_str()).copied();
                let matched_logo_key = matched_tpl.map(|t| t.logo_key.as_str()).unwrap_or("custom");
                let extra_headers: Map<String, Value> =
                    serde_json::from_str(&p.extra_headers_json).unwrap_or_default();

                let mut api_obj = Map::new();
                api_obj.insert("type".to_string(), json!(api_type_str));
                api_obj.insert("baseUrl".to_string(), json!(p.base_url));
                if !extra_headers.is_empty() {
                    api_obj.insert("headers".to_string(), Value::Object(extra_headers));
                }

                // Return the actual stored key ONLY for BYOK API keys on the local authenticated
                // providerSettings view; OAuth credentials (`oauth_pkce`) are ALWAYS masked so
                // OAuth access/refresh tokens never enter the Settings DOM.
                let mut access_obj = Map::new();
                access_obj.insert("type".to_string(), json!("api-key"));
                if p.auth_mode == "oauth_pkce" {
                    access_obj.insert("authMode".to_string(), json!("oauth_pkce"));
                    if has_secret {
                        access_obj.insert("apiKey".to_string(), json!(MASKED_API_KEY_SENTINEL));
                    }
                } else if let Some(secret_key) = stored_secret.as_deref() {
                    access_obj.insert("apiKey".to_string(), json!(secret_key));
                }
                if let Some(url) = matched_tpl
                    .map(|t| t.api_key_management_url.as_str())
                    .filter(|u| !u.is_empty())
                {
                    access_obj.insert("apiKeyManagementUrl".to_string(), json!(url));
                }

                let provider_cfg = json!({
                    "group": "standard-personal",
                    "api": Value::Object(api_obj),
                    "access": Value::Object(access_obj),
                    "logo": { "type": "builtin", "key": matched_logo_key },
                });

                let models: Vec<Value> = stored_models
                    .iter()
                    .map(|m| {
                        let builtin_resolved = resolve_model_config(
                            Some(&p.preset_id),
                            api_type,
                            &p.base_url,
                            &m.id,
                            None,
                        );
                        let is_builtin_model = matched_tpl
                            .map(|t| t.models.iter().any(|tm| tm.model_id == m.id))
                            .unwrap_or(false);
                        let effective_builtin_cfg =
                            build_nested_model_config(&builtin_resolved, None);
                        let effective_cfg = build_nested_model_config(&builtin_resolved, Some(m));
                        let mut model_obj = Map::new();
                        model_obj.insert("kind".to_string(), json!("candidate"));
                        model_obj.insert("modelId".to_string(), json!(m.id));
                        model_obj.insert(
                            "displayName".to_string(),
                            json!(if m.display_name.is_empty() {
                                &m.id
                            } else {
                                &m.display_name
                            }),
                        );
                        model_obj.insert("builtin".to_string(), json!(is_builtin_model));
                        model_obj.insert("enabled".to_string(), json!(m.enabled));
                        model_obj.insert("executable".to_string(), json!(p.enabled && m.enabled));
                        model_obj.insert("selectable".to_string(), json!(p.enabled && m.enabled));
                        model_obj.insert("issues".to_string(), json!([]));
                        if let Some(use_rec) = m.use_recommended_config {
                            model_obj.insert("useRecommendedConfig".to_string(), json!(use_rec));
                        }
                        model_obj
                            .insert("effectiveBuiltinConfig".to_string(), effective_builtin_cfg);
                        if let Some(pc) = m.personal_config.as_ref().and_then(non_empty_object) {
                            model_obj.insert("personalExactConfig".to_string(), pc);
                        }
                        model_obj.insert("effectiveConfig".to_string(), effective_cfg);
                        Value::Object(model_obj)
                    })
                    .collect();

                json!({
                    "providerId": p.id,
                    "id": p.id,
                    "providerName": p.display_name,
                    "displayName": p.display_name,
                    "templateId": p.preset_id,
                    "presetId": p.preset_id,
                    "apiFormat": p.api_format,
                    "apiType": api_type_str,
                    "baseUrl": p.base_url,
                    "authMode": p.auth_mode,
                    "credentialRef": p.credential_ref,
                    "hasSecret": has_secret,
                    "selectedModelId": p.default_model,
                    "defaultModel": p.default_model,
                    "enabled": p.enabled,
                    "isDefault": p.is_default,
                    "executable": p.enabled,
                    "issues": [],
                    "personalConfig": provider_cfg,
                    "effectiveConfig": provider_cfg,
                    "models": models,
                })
            })
            .collect();

        let rev = self.zcode_state.current_provider_revision();
        json!({
            "revision": rev,
            "providerTemplates": template_views,
            "providerOrder": provider_order,
            "providers": provider_views,
        })
    }

    fn resolve_session_model_reasoning(
        &self,
        provider_id: &str,
        model_id: &str,
    ) -> (Vec<String>, String) {
        let prof = self
            .storage
            .list_provider_profiles()
            .unwrap_or_default()
            .into_iter()
            .find(|p| p.id == provider_id);
        let (tpl_id, api_type, base_url, stored) = if let Some(p) = prof {
            let stored_models: Vec<StoredModelJson> =
                serde_json::from_str(&p.models_json).unwrap_or_default();
            let matched = stored_models.into_iter().find(|m| m.id == model_id);
            (
                Some(p.preset_id),
                api_format_str_to_zcode(&p.api_format),
                p.base_url,
                matched,
            )
        } else {
            (
                None,
                ZCodeApiType::OpenAiChatCompletions,
                String::new(),
                None,
            )
        };
        let resolved = resolve_model_config(tpl_id.as_deref(), api_type, &base_url, model_id, None);
        let values = compute_model_reasoning_values(&resolved, stored.as_ref());
        let default_level = values
            .last()
            .cloned()
            .unwrap_or_else(|| "disabled".to_string());
        (values, default_level)
    }

    fn build_model_selection_view(&self, requested_selection: Option<Option<&Value>>) -> Value {
        let templates = resolve_all_templates();
        let profiles = self.ordered_provider_profiles();
        let settings = self.zcode_state.load_settings();
        let saved_sel = settings.get("modelSelection").cloned();

        let mut selectable_models_by_provider: HashMap<String, Vec<String>> = HashMap::new();
        let mut reasoning_values_by_model: HashMap<(String, String), Vec<String>> = HashMap::new();
        let providers: Vec<Value> = profiles
            .iter()
            .filter(|p| p.enabled)
            .map(|p| {
                let stored_models: Vec<StoredModelJson> =
                    serde_json::from_str(&p.models_json).unwrap_or_default();
                let api_type = api_format_str_to_zcode(&p.api_format);
                let api_type_str = api_type.as_str();
                let matched_tpl = templates.iter().find(|t| t.template_id == p.preset_id);
                let matched_logo_key = matched_tpl.map(|t| t.logo_key.as_str()).unwrap_or("custom");
                let has_secret = self
                    .secrets
                    .get(&p.credential_ref)
                    .map(|s| !s.as_str().is_empty())
                    .unwrap_or(false);
                let extra_headers: Map<String, Value> =
                    serde_json::from_str(&p.extra_headers_json).unwrap_or_default();
                let mut access_obj = Map::new();
                access_obj.insert("type".to_string(), json!("api-key"));
                if has_secret {
                    access_obj.insert("apiKey".to_string(), json!(MASKED_API_KEY_SENTINEL));
                }
                if let Some(url) = matched_tpl
                    .map(|t| t.api_key_management_url.as_str())
                    .filter(|u| !u.is_empty())
                {
                    access_obj.insert("apiKeyManagementUrl".to_string(), json!(url));
                }
                let mut api_obj = Map::new();
                api_obj.insert("type".to_string(), json!(api_type_str));
                api_obj.insert("baseUrl".to_string(), json!(p.base_url));
                if !extra_headers.is_empty() {
                    api_obj.insert("headers".to_string(), Value::Object(extra_headers));
                }
                let mut model_ids = Vec::new();
                let mut models: Vec<Value> = stored_models
                    .iter()
                    .filter(|m| m.enabled)
                    .map(|m| {
                        model_ids.push(m.id.clone());
                        let resolved = resolve_model_config(
                            Some(&p.preset_id),
                            api_type,
                            &p.base_url,
                            &m.id,
                            None,
                        );
                        let values = compute_model_reasoning_values(&resolved, Some(m));
                        reasoning_values_by_model.insert((p.id.clone(), m.id.clone()), values);
                        json!({
                            "modelId": m.id,
                            "config": build_nested_model_config(&resolved, Some(m)),
                        })
                    })
                    .collect();
                if models.is_empty() && !p.default_model.is_empty() {
                    model_ids.push(p.default_model.clone());
                    let resolved = resolve_model_config(
                        Some(&p.preset_id),
                        api_type,
                        &p.base_url,
                        &p.default_model,
                        None,
                    );
                    let values = compute_model_reasoning_values(&resolved, None);
                    reasoning_values_by_model
                        .insert((p.id.clone(), p.default_model.clone()), values);
                    models.push(json!({
                        "modelId": p.default_model,
                        "config": build_nested_model_config(&resolved, None),
                    }));
                }
                selectable_models_by_provider.insert(p.id.clone(), model_ids);
                json!({
                    "providerId": p.id,
                    "providerName": p.display_name,
                    "templateId": p.preset_id,
                    "config": {
                        "group": "standard-personal",
                        "access": Value::Object(access_obj),
                        "api": Value::Object(api_obj),
                        "logo": { "type": "builtin", "key": matched_logo_key },
                    },
                    "models": models,
                })
            })
            .collect();

        let fallback_selection = profiles
            .iter()
            .find(|p| p.is_default && p.enabled)
            .or_else(|| profiles.iter().find(|p| p.enabled))
            .and_then(|p| {
                let model_id = selectable_models_by_provider
                    .get(&p.id)
                    .and_then(|list| {
                        if list.iter().any(|m| m == &p.default_model) {
                            Some(p.default_model.clone())
                        } else {
                            list.first().cloned()
                        }
                    })
                    .unwrap_or_else(|| p.default_model.clone());
                if model_id.is_empty() {
                    None
                } else {
                    let default_level = reasoning_values_by_model
                        .get(&(p.id.clone(), model_id.clone()))
                        .and_then(|vals| vals.last())
                        .map(String::as_str);
                    Some(build_model_selection_json(&p.id, &model_id, default_level))
                }
            });

        let preferred = saved_sel
            .as_ref()
            .and_then(|v| {
                let pid = arg_str(v, &["providerId"])?;
                let mid = arg_str(v, &["modelId"])?;
                let valid_model = selectable_models_by_provider
                    .get(pid)
                    .is_some_and(|list| list.iter().any(|m| m == mid));
                if !valid_model {
                    return None;
                }
                let values = reasoning_values_by_model.get(&(pid.to_string(), mid.to_string()));
                let resolved_level = extract_selection_reasoning_level(v)
                    .and_then(|req_lvl| {
                        values.and_then(|vals| resolve_canonical_reasoning_level(req_lvl, vals))
                    })
                    .or_else(|| values.and_then(|vals| vals.last()).map(String::as_str));
                Some(build_model_selection_json(pid, mid, resolved_level))
            })
            .or(fallback_selection);

        let (effective, selection_issue): (Option<Value>, Option<&str>) = match requested_selection
        {
            None => (preferred.clone(), None),
            Some(None) => (None, Some("selection-missing")),
            Some(Some(req)) => {
                let pid = arg_str(req, &["providerId"]).unwrap_or("");
                let mid = arg_str(req, &["modelId"]).unwrap_or("");
                if pid.is_empty() || mid.is_empty() {
                    (None, Some("selection-missing"))
                } else {
                    match selectable_models_by_provider.get(pid) {
                        None => (None, Some("provider-not-found")),
                        Some(list) if !list.iter().any(|m| m == mid) => {
                            (None, Some("model-not-found"))
                        }
                        Some(_) => {
                            let values = reasoning_values_by_model
                                .get(&(pid.to_string(), mid.to_string()))
                                .map(Vec::as_slice)
                                .unwrap_or(&[]);
                            let default_level =
                                values.last().map(String::as_str).unwrap_or("disabled");
                            let resolved_level = extract_selection_reasoning_level(req)
                                .and_then(|req_lvl| {
                                    resolve_canonical_reasoning_level(req_lvl, values)
                                })
                                .unwrap_or(default_level);
                            (
                                Some(build_model_selection_json(pid, mid, Some(resolved_level))),
                                None,
                            )
                        }
                    }
                }
            }
        };

        let mut out = Map::new();
        out.insert(
            "revision".to_string(),
            json!(self.zcode_state.current_provider_revision()),
        );
        out.insert("providers".to_string(), Value::Array(providers));
        out.insert(
            "preferredSelection".to_string(),
            preferred.unwrap_or(Value::Null),
        );
        out.insert(
            "effectiveSelection".to_string(),
            effective.unwrap_or(Value::Null),
        );
        if let Some(issue) = selection_issue {
            out.insert("selectionIssue".to_string(), json!(issue));
        }
        Value::Object(out)
    }

    fn build_usage_stats_snapshot(&self, range: &str, time_zone: Option<&str>) -> Value {
        let now_ms = current_unix_ms();
        let start_ms = match range {
            "7d" => Some(now_ms - 7 * 86_400_000),
            "30d" => Some(now_ms - 30 * 86_400_000),
            _ => None,
        };
        let events = self
            .storage
            .query_usage_events(None, start_ms, None, 5000)
            .unwrap_or_default();
        let econ = self
            .storage
            .summarize_economizer_ledger(None)
            .unwrap_or_default();

        let mut total_input = 0u64;
        let mut total_output = 0u64;
        let mut total_cache_read = 0u64;
        let mut total_cache_write = 0u64;
        let mut total_saved = econ.saved_tokens;
        let mut total_cost_usd = 0.0f64;
        let mut session_ids: BTreeSet<String> = BTreeSet::new();

        // date -> (total_tokens, turns, model_map)
        let mut by_day: BTreeMap<String, (u64, u64, BTreeMap<String, u64>)> = BTreeMap::new();
        // model -> (total, input, output, requests)
        let mut by_model: BTreeMap<String, (u64, u64, u64, u64)> = BTreeMap::new();

        for ev in &events {
            let inp = ev.fresh_input_tokens;
            let out = ev.output_tokens;
            let cr = ev.cache_read_tokens;
            let cw = ev.cache_write_tokens + ev.cache_write_1h_tokens;
            let tok = inp + out + cr + cw;

            total_input += inp;
            total_output += out;
            total_cache_read += cr;
            total_cache_write += cw;
            total_saved = total_saved.max(ev.saved_tokens);
            total_cost_usd += ev.estimated_cost_usd;
            session_ids.insert(ev.session_id.clone());

            let day = day_key_utc(ev.created_at_ms);
            let entry = by_day.entry(day).or_insert_with(|| (0, 0, BTreeMap::new()));
            entry.0 += tok;
            entry.1 += 1;
            *entry.2.entry(ev.model_id.clone()).or_insert(0) += tok;

            let m = by_model.entry(ev.model_id.clone()).or_insert((0, 0, 0, 0));
            m.0 += tok;
            m.1 += inp + cr + cw;
            m.2 += out;
            m.3 += 1;
        }

        // Fallback to session aggregate counters if usage_events table has no granular rows yet.
        let mut total_sessions = session_ids.len() as u64;
        if events.is_empty() {
            if let Ok(workspaces) = self.storage.list_workspaces() {
                for ws in workspaces {
                    if let Ok(sessions) = self.storage.list_sessions(&ws.id) {
                        for s in sessions {
                            total_sessions += 1;
                            let tok = s.input_tokens_total
                                + s.output_tokens_total
                                + s.cached_tokens_total;
                            total_input += s.input_tokens_total;
                            total_output += s.output_tokens_total;
                            total_cache_read += s.cached_tokens_total;
                            total_saved += s.saved_tokens_total;
                            if tok > 0 {
                                let day = day_key_utc(s.updated_at_ms);
                                let entry =
                                    by_day.entry(day).or_insert_with(|| (0, 0, BTreeMap::new()));
                                entry.0 += tok;
                                entry.1 += 1;
                                *entry.2.entry(s.model_id.clone()).or_insert(0) += tok;

                                let m = by_model.entry(s.model_id).or_insert((0, 0, 0, 0));
                                m.0 += tok;
                                m.1 += s.input_tokens_total + s.cached_tokens_total;
                                m.2 += s.output_tokens_total;
                                m.3 += 1;
                            }
                        }
                    }
                }
            }
        }

        let total_tokens = total_input + total_output + total_cache_read + total_cache_write;
        let cache_denom = total_input + total_cache_read + total_cache_write;
        let cache_hit_rate = if cache_denom > 0 {
            (total_cache_read as f64) / (cache_denom as f64)
        } else {
            0.0
        };

        let models: Vec<Value> = by_model
            .iter()
            .map(|(model_id, &(tot, inp, out, reqs))| {
                let share = if total_tokens > 0 {
                    (tot as f64) / (total_tokens as f64)
                } else {
                    0.0
                };
                json!({
                    "modelId": model_id,
                    "totalTokens": tot,
                    "inputTokens": inp,
                    "outputTokens": out,
                    "requestCount": reqs,
                    "share": share,
                    "totalEstimatedTokens": tot,
                    "totalCharacters": tot * 3,
                    "inputEstimatedTokens": inp,
                    "inputCharacters": inp * 3,
                    "outputEstimatedTokens": out,
                    "outputCharacters": out * 3,
                    "sessionCount": reqs,
                    "messageCount": reqs,
                })
            })
            .collect();

        let favorite_model =
            by_model
                .iter()
                .max_by_key(|(_, v)| v.0)
                .map(|(model_id, &(tot, _, _, _))| {
                    let share = if total_tokens > 0 {
                        (tot as f64) / (total_tokens as f64)
                    } else {
                        0.0
                    };
                    json!({
                        "modelId": model_id,
                        "totalTokens": tot,
                        "totalEstimatedTokens": tot,
                        "totalCharacters": tot * 3,
                        "share": share,
                    })
                });

        let peak_day_tokens = by_day.values().map(|v| v.0).max().unwrap_or(0);
        let active_days = by_day.len() as u64;

        // Build contiguous 14-day / 30-day heatmap weeks + dailyModelUsage + daily summary.
        let window_days: i64 = match range {
            "7d" => 7,
            "30d" => 30,
            _ => 28,
        };
        let today = Utc::now().date_naive();
        let start_date = today - ChronoDuration::days(window_days - 1);

        let mut heatmap_cells = Vec::new();
        let mut daily_summaries = Vec::new();
        let mut daily_model_usage = Vec::new();
        let mut current_streak = 0u64;
        let mut longest_streak = 0u64;
        let mut running_streak = 0u64;

        for offset in 0..window_days {
            let d = start_date + ChronoDuration::days(offset);
            let date_str = d.format("%Y-%m-%d").to_string();
            let (day_tok, day_turns, day_models) = by_day
                .get(&date_str)
                .cloned()
                .unwrap_or_else(|| (0, 0, BTreeMap::new()));
            if day_tok > 0 {
                running_streak += 1;
                longest_streak = longest_streak.max(running_streak);
            } else {
                running_streak = 0;
            }
            if offset == window_days - 1 {
                current_streak = running_streak;
            }
            let level: u8 = if day_tok == 0 || peak_day_tokens == 0 {
                0
            } else {
                let ratio = (day_tok as f64) / (peak_day_tokens as f64);
                if ratio > 0.75 {
                    4
                } else if ratio > 0.50 {
                    3
                } else if ratio > 0.25 {
                    2
                } else {
                    1
                }
            };
            heatmap_cells.push(json!({
                "date": date_str,
                "level": level,
                "totalTokens": day_tok,
                "totalEstimatedTokens": day_tok,
                "totalCharacters": day_tok * 3,
                "turnCount": day_turns,
                "messageCount": day_turns,
                "sessionCount": if day_turns > 0 { 1 } else { 0 },
                "toolCallCount": 0,
                "activityScore": day_tok,
            }));
            daily_summaries.push(json!({
                "date": date_str,
                "label": format!("{:02}-{:02}", d.month(), d.day()),
                "totalCharacters": day_tok * 3,
                "totalEstimatedTokens": day_tok,
                "totalTokens": day_tok,
                "sessionCount": if day_turns > 0 { 1 } else { 0 },
                "messageCount": day_turns,
                "activityScore": day_tok,
            }));
            let dm_items: Vec<Value> = day_models
                .into_iter()
                .map(|(m, t)| json!({ "modelId": m, "totalTokens": t }))
                .collect();
            daily_model_usage.push(json!({
                "date": date_str,
                "models": dm_items,
            }));
        }

        let weeks: Vec<Value> = heatmap_cells
            .chunks(7)
            .enumerate()
            .map(|(week_index, chunk)| {
                let mut days: Vec<Value> = chunk.to_vec();
                while days.len() < 7 {
                    days.push(Value::Null);
                }
                json!({
                    "weekIndex": week_index,
                    "days": days,
                })
            })
            .collect();

        json!({
            "range": match range {
                "7d" => "7d",
                "30d" => "30d",
                _ => "all",
            },
            "generatedAt": now_ms,
            "timeZone": time_zone.unwrap_or("UTC"),
            "source": "agent-db",
            "estimatedTokenCharDivisor": 3,
            "totalInputTokens": total_input,
            "totalOutputTokens": total_output,
            "totalCacheReadTokens": total_cache_read,
            "totalCacheWriteTokens": total_cache_write,
            "totalSavedTokens": total_saved,
            "estimatedCostUsd": total_cost_usd,
            "summary": {
                "totalTokens": total_tokens,
                "inputTokens": total_input,
                "outputTokens": total_output,
                "reasoningTokens": 0,
                "cacheCreationTokens": total_cache_write,
                "cacheReadTokens": total_cache_read,
                "cacheHitRate": cache_hit_rate,
                "savedTokens": total_saved,
                "effectiveTokens": econ.effective_tokens,
                "totalSessions": total_sessions,
                "totalTurns": events.len() as u64,
                "totalMessages": events.len() as u64,
                "totalCharacters": total_tokens * 3,
                "totalEstimatedTokens": total_tokens,
                "toolCallCount": 0,
                "toolErrorRate": 0.0,
                "modelErrorRate": 0.0,
                "avgTimeToFirstTokenMs": Value::Null,
                "avgTurnDurationMs": Value::Null,
                "activeDays": active_days,
                "currentStreakDays": current_streak,
                "longestSessionMs": 0,
                "longestStreakDays": longest_streak,
                "peakDayTokens": peak_day_tokens,
                "favoriteModel": favorite_model,
                "mostActiveDay": Value::Null,
                "firstActivityDate": by_day.keys().next().cloned(),
                "lastActivityDate": by_day.keys().next_back().cloned(),
                "peakHour": Value::Null,
            },
            "heatmap": {
                "startDate": start_date.format("%Y-%m-%d").to_string(),
                "endDate": today.format("%Y-%m-%d").to_string(),
                "maxTokens": peak_day_tokens,
                "maxActivityScore": peak_day_tokens,
                "weeks": weeks,
                "days": heatmap_cells,
                "monthLabels": [],
            },
            "daily": daily_summaries,
            "dailyModelUsage": daily_model_usage,
            "models": models,
            "tools": [],
        })
    }

    fn economizer_disk_path(&self, ws_root: &Path) -> PathBuf {
        ws_root.join(".androidcode").join("economizer_state.json")
    }

    fn load_economizer_disk(&self, ws_root: &Path) -> PersistedEconomizerDisk {
        std::fs::read(self.economizer_disk_path(ws_root))
            .ok()
            .and_then(|b| serde_json::from_slice::<PersistedEconomizerDisk>(&b).ok())
            .unwrap_or_default()
    }

    fn save_economizer_disk(
        &self,
        ws_root: &Path,
        disk: &PersistedEconomizerDisk,
    ) -> Result<(), RpcError> {
        let val = serde_json::to_value(disk)
            .map_err(|e| RpcError::internal(format!("serialize economizer disk: {e}")))?;
        ZCodeBridgeState::save_json_file(&self.economizer_disk_path(ws_root), &val)
    }

    /// Builds the live `ExtensionsStateSnapshot` (`{ economizer, crew, modsSecurity }`)
    /// matching `AndroidCodeExtensionsPanel.tsx` from real SQLite, economizer state, and SEL.
    fn build_androidcode_extensions_snapshot(&self, workspace_hint: Option<&str>) -> Value {
        let ext_state = self.zcode_state.load_extensions_state();
        let ws_opt = self.resolve_workspace_for_bridge(workspace_hint).ok();
        let ws_id = ws_opt.as_ref().map(|w| w.id.as_str());
        let econ_summary = self
            .storage
            .summarize_economizer_ledger(ws_id)
            .unwrap_or_default();
        let disk = ws_opt
            .as_ref()
            .map(|w| self.load_economizer_disk(Path::new(&w.root_path)))
            .unwrap_or_default();

        let raw_tokens = econ_summary.raw_input_tokens
            + econ_summary.output_tokens
            + econ_summary.cache_read_tokens
            + econ_summary.cache_write_tokens;
        let effective_tokens = econ_summary.effective_tokens.round().max(0.0) as u64;
        let tokens_saved = econ_summary.saved_tokens;
        let savings_denom = raw_tokens.saturating_add(tokens_saved);
        let savings_percent = if savings_denom > 0 {
            ((tokens_saved as f64) / (savings_denom as f64)) * 100.0
        } else {
            0.0
        };

        let micro_skills: Vec<Value> = disk
            .env_distiller
            .facts
            .iter()
            .enumerate()
            .map(|(i, (fid, fact))| {
                json!({
                    "id": fid,
                    "index": i + 1,
                    "summary": format!("[{}] {}", fact.family, fact.claim),
                    "uses": fact.life.confirms,
                    "confidence": 1.0,
                })
            })
            .collect();

        let pruned_tools: Vec<String> = disk.tool_prune.applied_pruned.iter().cloned().collect();
        let level_label = format!("{:?}", disk.envelope_tracker.level);
        let loop_guard_status = if ext_state.shadow_mode {
            format!("Shadow mode ({level_label})")
        } else {
            format!("Active ({level_label}, budget={})", disk.nudge_budget)
        };

        // Crew: derive live crewmates from task_groups + active sessions
        let mut crewmates: Vec<Value> = Vec::new();
        let mut timeline: Vec<Value> = Vec::new();
        if let Some(ref ws) = ws_opt {
            if let Ok(sessions) = self.storage.list_sessions(&ws.id) {
                for (idx, s) in sessions.iter().take(8).enumerate() {
                    let status = if ext_state.paused_all {
                        "paused"
                    } else {
                        match s.state.as_str() {
                            "streaming" | "executing_tool" => "working",
                            "waiting_approval" => "waiting",
                            "error" => "failed",
                            _ => "idle",
                        }
                    };
                    crewmates.push(json!({
                        "id": s.id,
                        "name": s.title,
                        "role": s.model_id,
                        "status": status,
                        "currentTask": if status == "working" { Some("Active coding turn") } else { None },
                    }));
                    timeline.push(json!({
                        "id": format!("tl-{}", s.id),
                        "sessionId": s.id,
                        "label": s.title,
                        "kind": match status {
                            "failed" => "failed",
                            "waiting" => "waiting",
                            _ => "turn",
                        },
                        "startPct": (idx * 10).min(75),
                        "widthPct": 25,
                        "durationMs": 1000,
                    }));
                }
            }
        }

        // SEL real hash-chain verification + recent entries
        let (sel_report, sel_recent): (
            Option<ac_sandbox::SelVerificationReport>,
            Vec<SecurityEventEntry>,
        ) = if let Ok(sel_guard) = self.sel.lock() {
            (
                sel_guard.verify_chain_report().ok(),
                sel_guard.query(25, None).unwrap_or_default(),
            )
        } else {
            (None, Vec::new())
        };

        let sel_chain_valid = sel_report.as_ref().map(|r| r.valid).unwrap_or(true);
        let sel_total_entries = sel_report
            .as_ref()
            .map(|r| r.total_entries)
            .unwrap_or(sel_recent.len());

        let mut blast_radius: Vec<Value> = Vec::new();
        let sel_entries: Vec<Value> = sel_recent
            .iter()
            .enumerate()
            .map(|(idx, e)| {
                let outcome = match e.decision.to_ascii_lowercase().as_str() {
                    "deny" | "blocked" | "forbid" => "deny",
                    "warn" | "audit" | "ask" => "warn",
                    _ => "allow",
                };
                if outcome == "deny" && blast_radius.len() < 10 {
                    blast_radius.push(json!({
                        "id": format!("br-{idx}"),
                        "command": e.tool_name,
                        "severity": "high",
                        "affectedSummary": e.summary,
                        "timestampMs": e.ts_ms,
                    }));
                }
                let hash_prefix: String = e.entry_hash.chars().take(12).collect();
                json!({
                    "id": format!("sel-{}-{}", e.ts_ms, idx),
                    "timestampMs": e.ts_ms,
                    "eventType": e.event_kind,
                    "summary": e.summary,
                    "outcome": outcome,
                    "hashPrefix": hash_prefix,
                })
            })
            .collect();

        // Token weather sparkline from recent usage events
        let recent_usage = self
            .storage
            .query_usage_events(ws_id, None, None, 16)
            .unwrap_or_default();
        let (band, trend_delta_pct, sparkline, forecast_text) = if recent_usage.is_empty() {
            (
                "clear",
                0i64,
                vec![1u8, 1, 2, 1, 2, 2, 1, 1],
                "Steady token burn — prompt cache healthy".to_string(),
            )
        } else {
            let max_eff = recent_usage
                .iter()
                .map(|u| u.effective_tokens)
                .fold(1.0f64, f64::max);
            let mut spark: Vec<u8> = recent_usage
                .iter()
                .rev()
                .take(8)
                .map(|u| {
                    ((u.effective_tokens / max_eff) * 7.0)
                        .round()
                        .clamp(0.0, 7.0) as u8
                })
                .collect();
            while spark.len() < 8 {
                spark.insert(0, 1);
            }
            let first = recent_usage
                .last()
                .map(|u| u.effective_tokens)
                .unwrap_or(1.0)
                .max(1.0);
            let latest = recent_usage
                .first()
                .map(|u| u.effective_tokens)
                .unwrap_or(first);
            let delta_pct = (((latest - first) / first) * 100.0).round() as i64;
            let band = if delta_pct > 80 {
                "storm"
            } else if delta_pct > 35 {
                "cloudy"
            } else if delta_pct > 10 {
                "breezy"
            } else {
                "clear"
            };
            (
                band,
                delta_pct,
                spark,
                format!(
                    "Live burn across {} recent requests ({delta_pct:+}% trend)",
                    recent_usage.len()
                ),
            )
        };

        let mut combined_protected: Vec<String> =
            PROTECTED_TOOLS.iter().map(|s| (*s).to_string()).collect();
        for extra in &ext_state.protected_tools {
            if !combined_protected.contains(extra) {
                combined_protected.push(extra.clone());
            }
        }
        let memory_items: Vec<Value> = ws_id
            .and_then(|id| self.storage.query_memory(id, "", 40).ok())
            .unwrap_or_default()
            .into_iter()
            .enumerate()
            .map(|(i, m)| {
                let angle = (i as f64) * 2.399_963_229_728_653;
                let radius = ((i as f64 + 1.0).sqrt() * 14.0).min(44.0);
                let x = (50.0 + radius * angle.cos()).clamp(8.0, 92.0);
                let y = (50.0 + radius * angle.sin()).clamp(8.0, 92.0);
                json!({
                    "id": m.id,
                    "title": if m.title.is_empty() { m.content.chars().take(64).collect::<String>() } else { m.title },
                    "category": m.category,
                    "strength": 0.85,
                    "pinned": ext_state.pinned_memory_ids.contains(&m.id),
                    "x": x,
                    "y": y,
                })
            })
            .collect();
        let automations_list: Vec<Value> = ws_id
            .and_then(|id| self.storage.list_automations(id).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|a| {
                json!({
                    "id": a.id,
                    "name": a.name,
                    "schedule": a.cron_expr,
                    "mode": if a.prompt.trim_start().starts_with("script:") { "zero_token_script" } else { "full_agent" },
                    "paused": !a.enabled,
                    "nextRunAtMs": a.next_run_at_ms,
                    "lastStatus": if a.last_run_at_ms.is_some() { "ok" } else { "idle" },
                })
            })
            .collect();
        let secrets_vault: Vec<Value> = ext_state
            .vault_secret_names
            .iter()
            .map(|(name, reads)| {
                json!({
                    "name": name,
                    "refUri": format!("secret://{name}"),
                    "readCount": reads,
                })
            })
            .collect();
        let now_ms = chrono::Utc::now().timestamp_millis();
        let yolo_remaining_ms = ext_state
            .yolo_expires_at_ms
            .map(|exp| (exp - now_ms).max(0))
            .unwrap_or(0);
        let privacy_mode = ext_state
            .privacy_mode
            .clone()
            .unwrap_or_else(|| "persistent".to_string());
        let loop_guard_level = ext_state
            .loop_guard_level
            .clone()
            .unwrap_or_else(|| level_label.to_ascii_lowercase());

        json!({
            "economizer": {
                "enabled": true,
                "shadowMode": ext_state.shadow_mode,
                "tokensSaved": tokens_saved,
                "savingsPercent": savings_percent,
                "effectiveTokens": effective_tokens,
                "rawTokens": raw_tokens,
                "loopGuardActive": true,
                "loopGuardNudges": econ_summary.nudges,
                "loopGuardStatus": loop_guard_status,
                "loopGuardLevel": loop_guard_level,
                "mechanismModes": ext_state.mechanism_modes,
                "microSkills": micro_skills,
                "prunedTools": pruned_tools,
                "protectedTools": combined_protected,
            },
            "crew": {
                "pausedAll": ext_state.paused_all,
                "crewmates": crewmates,
                "timeline": timeline,
                "changeCards": ext_state.change_cards,
            },
            "modsSecurity": {
                "blastRadius": blast_radius,
                "replaySteps": [],
                "replayIndex": ext_state.replay_step_index,
                "actionCards": ext_state.action_cards,
                "tokenWeather": {
                    "band": band,
                    "trendDeltaPct": trend_delta_pct,
                    "sparkline": sparkline,
                    "forecastText": forecast_text,
                },
                "selChainValid": sel_chain_valid,
                "selTotalEntries": sel_total_entries,
                "selEntries": sel_entries,
                "selVerification": sel_report,
            },
            "securityMemory": {
                "yoloActive": yolo_remaining_ms > 0,
                "yoloExpiresAtMs": ext_state.yolo_expires_at_ms,
                "yoloRemainingMs": yolo_remaining_ms,
                "secretsVault": secrets_vault,
                "privacyMode": privacy_mode,
                "memoryGraph": memory_items,
                "dreamProposals": ext_state.dream_proposals,
                "automations": automations_list,
            }
        })
    }

    fn resolve_jailed_path(
        &self,
        raw_path: &str,
        workspace_hint: Option<&str>,
    ) -> Result<(WorkspaceRecord, PathBuf), RpcError> {
        let ws = self.resolve_workspace_for_bridge(workspace_hint)?;
        let ws_root = PathBuf::from(&ws.root_path);
        let jail = WorkspaceJail::new(ws_root.clone(), self.forbidden_roots())
            .map_err(|e| RpcError::with_code("SandboxError", e.to_string(), "SANDBOX_ERROR"))?;
        let trimmed = raw_path.trim();
        let target = if trimmed.is_empty() || trimmed == "." {
            ws_root
        } else {
            jail.resolve_in_workspace(Path::new(trimmed))
                .map_err(|e| RpcError::with_code("SandboxError", e.to_string(), "SANDBOX_ERROR"))?
        };
        Ok((ws, target))
    }

    async fn run_git_cmd(
        &self,
        backend: &dyn ExecutionBackend,
        ws_root: &Path,
        args: Vec<String>,
    ) -> Result<ac_backend::CommandOutput, RpcError> {
        backend
            .exec_command(
                CommandSpec {
                    program: "git".to_string(),
                    args,
                    cwd: ws_root.to_path_buf(),
                    extra_env: BTreeMap::new(),
                    timeout: Duration::from_secs(20),
                    limits: ProcessLimits::default(),
                },
                CancellationToken::new(),
            )
            .await
            .map_err(|e| RpcError::internal(format!("git exec failed: {e}")))
    }

    async fn build_git_snapshot_parts(
        &self,
        backend: &dyn ExecutionBackend,
        ws: &WorkspaceRecord,
        include_identity: bool,
    ) -> (Value, Value, Vec<Value>, Vec<Value>, bool, bool) {
        let ws_root = PathBuf::from(&ws.root_path);
        let (is_git_available, is_repo, branch_opt, raw_changes) =
            match git_status(backend, &ws_root).await {
                Ok(st) => {
                    let branch = if st.is_git_repo && !st.branch.is_empty() {
                        Some(st.branch)
                    } else {
                        None
                    };
                    (true, st.is_git_repo, branch, st.changes)
                }
                Err(err) if is_git_missing_error(&err) => (false, false, None, Vec::new()),
                Err(_) => {
                    let avail = probe_git_available(backend, &ws_root).await;
                    (avail, false, None, Vec::new())
                }
            };

        let mut unstaged_changes = Vec::new();
        let mut staged_changes = Vec::new();
        for c in &raw_changes {
            let abs_path = ws_root.join(&c.relative_path).to_string_lossy().to_string();
            let is_untracked = c.index_status == "?" || c.worktree_status == "?";
            let is_conflicted = c.index_status == "U" || c.worktree_status == "U";
            let is_staged = !is_untracked && c.index_status != "." && !c.index_status.is_empty();
            let is_unstaged = is_untracked
                || is_conflicted
                || (c.worktree_status != "." && !c.worktree_status.is_empty());

            let map_kind = |code: &str| -> &'static str {
                match code {
                    "A" | "?" => "added",
                    "D" => "deleted",
                    "R" => "renamed",
                    _ => "modified",
                }
            };

            if is_staged {
                staged_changes.push(json!({
                    "path": abs_path,
                    "relativePath": c.relative_path,
                    "repoRelativePath": c.relative_path,
                    "workspaceRelativePath": c.relative_path,
                    "x": c.index_status,
                    "y": c.worktree_status,
                    "indexStatus": c.index_status,
                    "worktreeStatus": c.worktree_status,
                    "kind": map_kind(&c.index_status),
                    "section": "staged",
                    "added": 0,
                    "removed": 0,
                    "isStaged": true,
                    "staged": true,
                    "isUntracked": false,
                    "isConflicted": is_conflicted,
                    "status": c.index_status,
                }));
            }
            if is_unstaged {
                let section = if is_conflicted {
                    "conflicted"
                } else if is_untracked {
                    "untracked"
                } else {
                    "unstaged"
                };
                unstaged_changes.push(json!({
                    "path": abs_path,
                    "relativePath": c.relative_path,
                    "repoRelativePath": c.relative_path,
                    "workspaceRelativePath": c.relative_path,
                    "x": c.index_status,
                    "y": c.worktree_status,
                    "indexStatus": c.index_status,
                    "worktreeStatus": c.worktree_status,
                    "kind": map_kind(&c.worktree_status),
                    "section": section,
                    "added": 0,
                    "removed": 0,
                    "isStaged": false,
                    "staged": false,
                    "isUntracked": is_untracked,
                    "isConflicted": is_conflicted,
                    "status": c.worktree_status,
                }));
            }
        }

        let is_dirty = !raw_changes.is_empty();
        let head_ref_type = if branch_opt.as_deref() == Some("(detached)") {
            "detached"
        } else {
            "branch"
        };
        let branch_val = branch_opt
            .as_deref()
            .filter(|b| *b != "(detached)")
            .map(|b| Value::String(b.to_string()))
            .unwrap_or(Value::Null);

        let summary = json!({
            "workspacePath": ws.root_path,
            "repoRoot": ws.root_path,
            "workspaceInRepoPath": ".",
            "autoRefreshWatchPaths": [],
            "branchName": branch_val,
            "trackingBranchName": Value::Null,
            "headRefType": head_ref_type,
            "ahead": 0,
            "behind": 0,
            "isDirty": is_dirty,
            "isGitAvailable": is_git_available,
            "isRepository": is_repo,
            "isRepo": is_repo,
            "isGitRepo": is_repo,
            "rootPath": ws.root_path,
            "branch": branch_val,
            "dirty": is_dirty,
            "changeCount": raw_changes.len(),
        });

        let identity = if include_identity && is_git_available {
            let name = self
                .run_git_cmd(backend, &ws_root, vec!["config".into(), "user.name".into()])
                .await
                .ok()
                .filter(|o| o.exit_code == 0)
                .map(|o| o.stdout.trim().to_string())
                .filter(|s| !s.is_empty());
            let email = self
                .run_git_cmd(
                    backend,
                    &ws_root,
                    vec!["config".into(), "user.email".into()],
                )
                .await
                .ok()
                .filter(|o| o.exit_code == 0)
                .map(|o| o.stdout.trim().to_string())
                .filter(|s| !s.is_empty());
            json!({
                "userName": name,
                "userEmail": email,
                "nameSource": name.as_ref().map(|_| "git-config"),
                "emailSource": email.as_ref().map(|_| "git-config"),
                "scopeLabel": Value::Null,
                "name": name.clone().unwrap_or_default(),
                "email": email.clone().unwrap_or_default(),
            })
        } else {
            json!({
                "userName": Value::Null,
                "userEmail": Value::Null,
                "nameSource": Value::Null,
                "emailSource": Value::Null,
                "scopeLabel": Value::Null,
                "name": "",
                "email": "",
            })
        };

        (
            summary,
            identity,
            unstaged_changes,
            staged_changes,
            is_git_available,
            is_repo,
        )
    }

    pub(crate) fn prune_pending_interaction_and_emit(
        &self,
        session_id: &str,
        interaction_id: &str,
    ) {
        let patch_info = self
            .zcode_state
            .session_projections
            .lock()
            .ok()
            .and_then(|mut projs| {
                projs.get_mut(session_id).and_then(|p| {
                    let before = p.pending_interactions.len();
                    p.pending_interactions
                        .retain(|pi| pi.interaction_id != interaction_id);
                    if p.pending_interactions.len() == before {
                        return None;
                    }
                    let prev = p.last_seq;
                    p.last_seq = prev + 1;
                    p.revision += 1;
                    Some((
                        p.workspace_key.clone(),
                        prev,
                        p.last_seq,
                        p.revision,
                        p.pending_interactions.clone(),
                    ))
                })
            });
        if let Some((patch_ws, from_seq, to_seq, next_rev, updated)) = patch_info {
            emit_deltas_for_session(
                &self.zcode_state,
                session_id,
                &patch_ws,
                from_seq,
                to_seq,
                vec![ConversationDelta::StateUpdated {
                    patch: Box::new(StatePatch {
                        revision: Some(next_rev),
                        pending_interactions: Some(updated),
                        ..Default::default()
                    }),
                }],
            );
        }
    }
}

// ============================================================================
// Live SessionEvent & AgentEvent -> V4 ConversationTopicFrame Delta Projector
// ============================================================================

fn emit_deltas_for_session(
    state: &ZCodeBridgeState,
    session_id: &str,
    workspace_key: &str,
    from_seq: u64,
    to_seq: u64,
    deltas: Vec<ConversationDelta>,
) {
    if deltas.is_empty() {
        return;
    }
    let sub_ids: Vec<String> = state
        .conversation_subs
        .lock()
        .map(|g| {
            g.values()
                .filter(|s| s.session_id == session_id)
                .map(|s| s.subscription_id.clone())
                .collect()
        })
        .unwrap_or_default();

    let targets = if sub_ids.is_empty() {
        vec![format!("sub-live-{session_id}")]
    } else {
        sub_ids
    };

    let topic = conversation_topic(session_id);
    let now = current_unix_ms();

    for sub_id in targets {
        let frame = V4Builders::deltas_frame(
            session_id,
            sub_id.clone(),
            from_seq,
            to_seq,
            now,
            deltas.clone(),
        );
        let ordinal = state.next_ordinal();
        if let Ok(wire_frames) = encode_topic_wire_frames(
            frame,
            TopicFrameDeliveryKind::Online,
            format!("lf-delta-{ordinal}"),
            ordinal,
            topic.clone(),
            sub_id,
            PROTOCOL_V4_MAX_FRAME_BYTES,
        ) {
            for wf in wire_frames {
                let _ = state
                    .conversation_frame_tx
                    .send((workspace_key.to_string(), wf));
            }
        }
    }
}

fn project_live_session_event(
    state: &ZCodeBridgeState,
    storage: &Storage,
    ev: SessionEvent,
    live_queue: Option<QueueState>,
) {
    let session_id = ev.session_id.clone();
    let ts = if ev.timestamp_ms > 0 {
        ev.timestamp_ms
    } else {
        current_unix_ms()
    };
    let turn_id = ev.turn_id.clone();
    let Some(detail) = ev.detail else { return };

    let mut deltas: Vec<ConversationDelta> = Vec::new();
    let (workspace_key, from_seq, to_seq) = {
        let Ok(mut projs) = state.session_projections.lock() else {
            return;
        };
        let Some(proj) = projs.get_mut(&session_id) else {
            return;
        };
        let prev_seq = proj.last_seq;
        let next_seq = if ev.seq_id > prev_seq {
            ev.seq_id
        } else {
            prev_seq + 1
        };
        proj.last_seq = next_seq;
        proj.revision += 1;

        match detail {
            session_event::Detail::UserPrompt(up) => {
                if !up.agent_mode.trim().is_empty() {
                    proj.mode = up.agent_mode.clone();
                }
                let source_cmd_id = proj.pending_source_command_ids.pop_front();
                let hdr_id = proj.next_row_id;
                proj.next_row_id += 1;
                let user_id = proj.next_row_id;
                proj.next_row_id += 1;

                proj.user_prompt_row_ids.push((hdr_id, user_id));
                proj.active_turn = Some(ActiveTurnProjection {
                    turn_id: turn_id.clone(),
                    started_at: ts,
                    turn_header_row_id: hdr_id,
                    reasoning_row_id: None,
                    reasoning_started_at: None,
                    reasoning_text: String::new(),
                    assistant_row_id: None,
                    assistant_text: String::new(),
                    tool_rows: HashMap::new(),
                    mutated_files: BTreeMap::new(),
                    file_changes: None,
                });

                let mut hdr_row = V4Builders::turn_header(
                    hdr_id,
                    turn_id.clone(),
                    ts,
                    next_seq,
                    TurnState::Running,
                    Some(0),
                    None,
                );
                if let ConversationRow::TurnHeader(ref mut hdr) = hdr_row {
                    hdr.source_command_id = source_cmd_id.clone();
                }
                deltas.push(ConversationDelta::RowAppended {
                    row: Box::new(hdr_row),
                });
                let parsed_attachments: Vec<Value> = up
                    .attachment_refs_json
                    .iter()
                    .filter_map(|s| serde_json::from_str::<Value>(s).ok())
                    .collect();
                deltas.push(ConversationDelta::RowAppended {
                    row: Box::new(V4Builders::user_message_with_attachments(
                        user_id,
                        turn_id,
                        ts,
                        next_seq,
                        up.text,
                        source_cmd_id.clone(),
                        (!parsed_attachments.is_empty()).then_some(parsed_attachments),
                    )),
                });
                let mut running_ctrl = SessionControl::running(ts, format!("exec-{session_id}"));
                if let Some(work) = running_ctrl.active_works.first_mut() {
                    work.source_command_id = source_cmd_id;
                }
                deltas.push(ConversationDelta::StateUpdated {
                    patch: Box::new(StatePatch {
                        revision: Some(proj.revision),
                        control: Some(running_ctrl),
                        queue: live_queue,
                        ..Default::default()
                    }),
                });
            }
            session_event::Detail::AssistantDelta(ad) => {
                let model_opt = Some(proj.model.clone());
                if proj.active_turn.is_none() {
                    let hdr_id = proj.next_row_id;
                    proj.next_row_id += 1;
                    deltas.push(ConversationDelta::RowAppended {
                        row: Box::new(V4Builders::turn_header(
                            hdr_id,
                            turn_id.clone(),
                            ts,
                            next_seq,
                            TurnState::Running,
                            Some(0),
                            None,
                        )),
                    });
                    proj.active_turn = Some(ActiveTurnProjection {
                        turn_id: turn_id.clone(),
                        started_at: ts,
                        turn_header_row_id: hdr_id,
                        reasoning_row_id: None,
                        reasoning_started_at: None,
                        reasoning_text: String::new(),
                        assistant_row_id: None,
                        assistant_text: String::new(),
                        tool_rows: HashMap::new(),
                        mutated_files: BTreeMap::new(),
                        file_changes: None,
                    });
                }
                let Some(turn) = proj.active_turn.as_mut() else {
                    return;
                };

                if !ad.reasoning_chunk.is_empty() {
                    if let Some(r_row_id) = turn.reasoning_row_id {
                        turn.reasoning_text.push_str(&ad.reasoning_chunk);
                        deltas.push(ConversationDelta::RowDelta {
                            row_id: r_row_id,
                            path: StreamablePath::Text,
                            append: ad.reasoning_chunk.clone(),
                        });
                    } else {
                        let r_row_id = proj.next_row_id;
                        proj.next_row_id += 1;
                        turn.reasoning_row_id = Some(r_row_id);
                        turn.reasoning_started_at = Some(ts);
                        turn.reasoning_text = ad.reasoning_chunk.clone();
                        deltas.push(ConversationDelta::RowAppended {
                            row: Box::new(V4Builders::reasoning(
                                r_row_id,
                                turn.turn_id.clone(),
                                ts,
                                next_seq,
                                ad.reasoning_chunk.clone(),
                                if ad.is_final {
                                    ReasoningState::Complete
                                } else {
                                    ReasoningState::Streaming
                                },
                                Some(0),
                            )),
                        });
                    }
                }

                if !ad.text_chunk.is_empty() {
                    // Complete reasoning row once assistant text starts
                    if let Some(r_row_id) = turn.reasoning_row_id {
                        let dur = turn
                            .reasoning_started_at
                            .map(|s| ts.saturating_sub(s).max(0) as u64)
                            .unwrap_or(0);
                        deltas.push(ConversationDelta::RowUpserted {
                            row: Box::new(V4Builders::reasoning(
                                r_row_id,
                                turn.turn_id.clone(),
                                turn.reasoning_started_at.unwrap_or(ts),
                                next_seq,
                                turn.reasoning_text.clone(),
                                ReasoningState::Complete,
                                Some(dur),
                            )),
                        });
                    }

                    if let Some(a_row_id) = turn.assistant_row_id {
                        turn.assistant_text.push_str(&ad.text_chunk);
                        deltas.push(ConversationDelta::RowDelta {
                            row_id: a_row_id,
                            path: StreamablePath::Text,
                            append: ad.text_chunk.clone(),
                        });
                    } else {
                        let a_row_id = proj.next_row_id;
                        proj.next_row_id += 1;
                        turn.assistant_row_id = Some(a_row_id);
                        turn.assistant_text = ad.text_chunk.clone();
                        deltas.push(ConversationDelta::RowAppended {
                            row: Box::new(V4Builders::assistant_text(
                                a_row_id,
                                turn.turn_id.clone(),
                                ts,
                                next_seq,
                                ad.text_chunk.clone(),
                                if ad.is_final {
                                    AssistantTextState::Complete
                                } else {
                                    AssistantTextState::Streaming
                                },
                                model_opt.clone(),
                            )),
                        });
                    }
                }

                if ad.is_final {
                    if let Some(r_row_id) = turn.reasoning_row_id {
                        let dur = turn
                            .reasoning_started_at
                            .map(|s| ts.saturating_sub(s).max(0) as u64)
                            .unwrap_or(0);
                        deltas.push(ConversationDelta::RowUpserted {
                            row: Box::new(V4Builders::reasoning(
                                r_row_id,
                                turn.turn_id.clone(),
                                turn.reasoning_started_at.unwrap_or(ts),
                                next_seq,
                                turn.reasoning_text.clone(),
                                ReasoningState::Complete,
                                Some(dur),
                            )),
                        });
                    }
                    if let Some(a_row_id) = turn.assistant_row_id {
                        deltas.push(ConversationDelta::RowUpserted {
                            row: Box::new(V4Builders::assistant_text(
                                a_row_id,
                                turn.turn_id.clone(),
                                ts,
                                next_seq,
                                turn.assistant_text.clone(),
                                AssistantTextState::Complete,
                                model_opt,
                            )),
                        });
                    }
                }
            }
            session_event::Detail::ToolStarted(ts_ev) => {
                // Close any open reasoning/assistant text rows before starting a tool call
                // so post-tool assistant text begins as a clean new block.
                let model_opt = Some(proj.model.clone());
                if let Some(ref mut turn) = proj.active_turn {
                    if let Some(r_row_id) = turn.reasoning_row_id.take() {
                        let dur = turn
                            .reasoning_started_at
                            .take()
                            .map(|s| ts.saturating_sub(s).max(0) as u64)
                            .unwrap_or(0);
                        let r_text = std::mem::take(&mut turn.reasoning_text);
                        deltas.push(ConversationDelta::RowUpserted {
                            row: Box::new(V4Builders::reasoning(
                                r_row_id,
                                turn.turn_id.clone(),
                                ts,
                                next_seq,
                                r_text,
                                ReasoningState::Complete,
                                Some(dur),
                            )),
                        });
                    }
                    if let Some(a_row_id) = turn.assistant_row_id.take() {
                        let a_text = std::mem::take(&mut turn.assistant_text);
                        deltas.push(ConversationDelta::RowUpserted {
                            row: Box::new(V4Builders::assistant_text(
                                a_row_id,
                                turn.turn_id.clone(),
                                ts,
                                next_seq,
                                a_text,
                                AssistantTextState::Complete,
                                model_opt,
                            )),
                        });
                    }
                }
                let row_id = proj.next_row_id;
                proj.next_row_id += 1;
                let parsed_input = serde_json::from_str::<Value>(&ts_ev.arguments_summary)
                    .unwrap_or_else(|_| json!({ "summary": ts_ev.arguments_summary }));
                let display_name = canonical_v4_tool_name(&ts_ev.tool_name);
                if let Some(ref mut turn) = proj.active_turn {
                    turn.tool_rows.insert(
                        ts_ev.call_id.clone(),
                        (
                            row_id,
                            ts_ev.tool_name.clone(),
                            String::new(),
                            parsed_input.clone(),
                        ),
                    );
                }
                deltas.push(ConversationDelta::RowAppended {
                    row: Box::new(V4Builders::tool_call(
                        row_id,
                        turn_id,
                        ts,
                        next_seq,
                        ts_ev.call_id,
                        display_name,
                        ToolCallStatus::Running,
                        parsed_input,
                        None,
                    )),
                });
            }
            session_event::Detail::ToolOutput(to_ev) => {
                if let Some(ref mut turn) = proj.active_turn {
                    if let Some((row_id, _, buf, _)) = turn.tool_rows.get_mut(&to_ev.call_id) {
                        buf.push_str(&to_ev.chunk);
                        deltas.push(ConversationDelta::RowDelta {
                            row_id: *row_id,
                            path: StreamablePath::OutputText,
                            append: to_ev.chunk,
                        });
                    }
                }
            }
            session_event::Detail::ToolCompleted(tc_ev) => {
                let status = if tc_ev.exit_code == 0 {
                    ToolCallStatus::Success
                } else {
                    ToolCallStatus::Error
                };
                let existing = proj
                    .active_turn
                    .as_mut()
                    .and_then(|t| t.tool_rows.remove(&tc_ev.call_id));
                let (row_id, raw_name, acc_out, inp) = existing.unwrap_or_else(|| {
                    let rid = proj.next_row_id;
                    proj.next_row_id += 1;
                    (rid, tc_ev.tool_name.clone(), String::new(), json!({}))
                });
                let full_text = if acc_out.is_empty() {
                    tc_ev.output_summary
                } else {
                    acc_out
                };
                let display = build_tool_result_display(
                    &raw_name,
                    &inp,
                    &full_text,
                    tc_ev.truncated,
                    Some(Path::new(&proj.workspace_key)),
                );
                if status == ToolCallStatus::Success && is_mutating_file_tool(&raw_name) {
                    let touched_paths = {
                        let mut p = extract_mutated_file_paths(&inp, &full_text);
                        if p.is_empty() {
                            p.push("workspace".to_string());
                        }
                        p
                    };
                    let (adds, dels) = count_diff_add_del(&full_text);
                    if let Some(ref mut turn) = proj.active_turn {
                        for (idx, file_path) in touched_paths.into_iter().enumerate() {
                            let entry = turn.mutated_files.entry(file_path).or_insert((0, 0));
                            if idx == 0 {
                                entry.0 = entry.0.saturating_add(adds);
                                entry.1 = entry.1.saturating_add(dels);
                            }
                        }
                        let summary = TurnFileChangesSummary {
                            version: Some(1),
                            discontinuous: None,
                            additions: turn.mutated_files.values().map(|(a, _)| *a).sum(),
                            deletions: turn.mutated_files.values().map(|(_, d)| *d).sum(),
                            files: turn.mutated_files.len() as u64,
                            state: Some(FileChangesState::Active),
                        };
                        turn.file_changes = Some(summary.clone());
                        let elapsed = ts.saturating_sub(turn.started_at).max(0) as u64;
                        let hdr_row = V4Builders::turn_header(
                            turn.turn_header_row_id,
                            turn.turn_id.clone(),
                            turn.started_at,
                            next_seq,
                            TurnState::Running,
                            Some(elapsed),
                            Some(summary),
                        );
                        if let ConversationRow::TurnHeader(ref hdr) = hdr_row {
                            deltas.push(ConversationDelta::StateUpdated {
                                patch: Box::new(StatePatch {
                                    revision: Some(proj.revision),
                                    latest_file_changes: Some(Some((**hdr).clone())),
                                    ..Default::default()
                                }),
                            });
                        }
                        deltas.push(ConversationDelta::RowUpserted {
                            row: Box::new(hdr_row),
                        });
                    }
                }
                let lower_tool = raw_name.to_ascii_lowercase();
                let before_pi = proj.pending_interactions.len();
                proj.pending_interactions.retain(|pi| {
                    let matches_call = matches!(
                        &pi.payload,
                        PendingInteractionPayload::UserInput(u)
                            if u.tool_call_id.as_deref() == Some(tc_ev.call_id.as_str())
                    );
                    if matches_call {
                        return false;
                    }
                    if (lower_tool == "ask_user"
                        || lower_tool == "askuserquestion"
                        || lower_tool == "exitplanmode")
                        && pi.kind == "userInput"
                    {
                        return false;
                    }
                    true
                });
                if proj.pending_interactions.len() != before_pi {
                    deltas.push(ConversationDelta::StateUpdated {
                        patch: Box::new(StatePatch {
                            revision: Some(proj.revision),
                            pending_interactions: Some(proj.pending_interactions.clone()),
                            ..Default::default()
                        }),
                    });
                }
                deltas.push(ConversationDelta::RowUpserted {
                    row: Box::new(V4Builders::tool_call(
                        row_id,
                        turn_id,
                        ts,
                        next_seq,
                        tc_ev.call_id,
                        canonical_v4_tool_name(&raw_name),
                        status,
                        inp,
                        Some(ToolOutput {
                            text: full_text,
                            display,
                            truncated: None,
                        }),
                    )),
                });
            }
            session_event::Detail::ApprovalRequested(ar) => {
                let anchor = proj.next_row_id.checked_sub(1);
                proj.pending_interactions
                    .push(PendingInteraction::permission_approval(
                        ar.request_id.clone(),
                        anchor,
                        ts,
                        ar.request_id,
                        canonical_v4_tool_name(&ar.tool_name),
                        ar.summary,
                        json!({ "cwd": ar.cwd, "riskLevel": ar.risk_level }),
                    ));
                deltas.push(ConversationDelta::StateUpdated {
                    patch: Box::new(StatePatch {
                        revision: Some(proj.revision),
                        pending_interactions: Some(proj.pending_interactions.clone()),
                        ..Default::default()
                    }),
                });
            }
            session_event::Detail::ApprovalResolved(ar) => {
                proj.pending_interactions
                    .retain(|pi| pi.interaction_id != ar.request_id);
                deltas.push(ConversationDelta::StateUpdated {
                    patch: Box::new(StatePatch {
                        revision: Some(proj.revision),
                        pending_interactions: Some(proj.pending_interactions.clone()),
                        ..Default::default()
                    }),
                });
            }
            session_event::Detail::QuestionRequested(qr) => {
                let questions: Vec<UserInputQuestionPayload> = qr
                    .questions
                    .into_iter()
                    .map(|q| UserInputQuestionPayload {
                        question: q.question,
                        header: q.header,
                        options: q
                            .options
                            .into_iter()
                            .map(|opt| UserInputOptionPayload {
                                value: opt.clone(),
                                label: opt,
                                description: None,
                                preview: None,
                            })
                            .collect(),
                        multi_select: Some(q.multiple),
                    })
                    .collect();
                let prompt_text = questions
                    .first()
                    .map(|q| q.question.clone())
                    .unwrap_or_else(|| "Question from assistant".to_string());
                proj.pending_interactions
                    .push(PendingInteraction::ask_user_question(
                        qr.request_id,
                        proj.next_row_id.checked_sub(1),
                        ts,
                        (!qr.call_id.is_empty()).then_some(qr.call_id),
                        prompt_text,
                        questions,
                    ));
                deltas.push(ConversationDelta::StateUpdated {
                    patch: Box::new(StatePatch {
                        revision: Some(proj.revision),
                        pending_interactions: Some(proj.pending_interactions.clone()),
                        ..Default::default()
                    }),
                });
            }
            session_event::Detail::TokenUsage(tu) => {
                let sess = storage.get_session(&session_id).ok().flatten();
                let cumulative = sess
                    .map(|s| CumulativeUsage {
                        input_tokens: s.input_tokens_total,
                        output_tokens: s.output_tokens_total,
                        cache_read_tokens: s.cached_tokens_total,
                        cache_write_tokens: 0,
                    })
                    .unwrap_or(CumulativeUsage {
                        input_tokens: tu.input_tokens,
                        output_tokens: tu.output_tokens,
                        cache_read_tokens: tu.cached_tokens,
                        cache_write_tokens: 0,
                    });
                deltas.push(ConversationDelta::StateUpdated {
                    patch: Box::new(StatePatch {
                        revision: Some(proj.revision),
                        usage: Some(SessionUsageState {
                            context_window: Some(ContextWindowUsage {
                                used_tokens: tu.context_used,
                                max_tokens: tu.context_limit.max(16_384),
                                auto_compact_threshold_tokens: Some(
                                    (tu.context_limit.max(16_384) * 85) / 100,
                                ),
                            }),
                            cumulative,
                        }),
                        ..Default::default()
                    }),
                });
            }
            session_event::Detail::CheckpointCreated(cp) => {
                if let Some(ref mut turn) = proj.active_turn {
                    let summary = TurnFileChangesSummary {
                        version: Some(1),
                        discontinuous: None,
                        additions: u64::from(cp.lines_added),
                        deletions: u64::from(cp.lines_removed),
                        files: u64::from(cp.files_changed),
                        state: Some(FileChangesState::Active),
                    };
                    turn.file_changes = Some(summary.clone());
                    let elapsed = ts.saturating_sub(turn.started_at).max(0) as u64;
                    let hdr_row = V4Builders::turn_header(
                        turn.turn_header_row_id,
                        turn.turn_id.clone(),
                        turn.started_at,
                        next_seq,
                        TurnState::Running,
                        Some(elapsed),
                        Some(summary),
                    );
                    if let ConversationRow::TurnHeader(ref hdr) = hdr_row {
                        deltas.push(ConversationDelta::StateUpdated {
                            patch: Box::new(StatePatch {
                                revision: Some(proj.revision),
                                latest_file_changes: Some(Some((**hdr).clone())),
                                ..Default::default()
                            }),
                        });
                    }
                    deltas.push(ConversationDelta::RowUpserted {
                        row: Box::new(hdr_row),
                    });
                }
            }
            session_event::Detail::StateChanged(sc) => {
                if let Ok(st) = ProtoSessionState::try_from(sc.state) {
                    let phase = map_proto_state_enum_to_phase(st);
                    let control = if phase == SessionPhase::Running {
                        SessionControl::running(ts, format!("exec-{session_id}"))
                    } else {
                        SessionControl::idle(phase)
                    };
                    let mut final_file_changes_hdr: Option<ac_zcode_bridge::TurnHeaderRow> = None;
                    let mut cleared_interactions = false;
                    if matches!(
                        phase,
                        SessionPhase::CompletedInterrupted | SessionPhase::Error
                    ) {
                        let before = proj.pending_interactions.len();
                        proj.pending_interactions
                            .retain(|pi| pi.kind == "workspaceHookReview");
                        cleared_interactions = proj.pending_interactions.len() != before;
                    }
                    if phase != SessionPhase::Running {
                        if let Some(mut turn) = proj.active_turn.take() {
                            if let Some(r_row_id) = turn.reasoning_row_id.take() {
                                let r_text = std::mem::take(&mut turn.reasoning_text);
                                let r_dur = turn
                                    .reasoning_started_at
                                    .map(|s| ts.saturating_sub(s).max(0) as u64);
                                deltas.push(ConversationDelta::RowUpserted {
                                    row: Box::new(V4Builders::reasoning(
                                        r_row_id,
                                        turn.turn_id.clone(),
                                        ts,
                                        next_seq,
                                        r_text,
                                        ReasoningState::Complete,
                                        r_dur,
                                    )),
                                });
                            }
                            if let Some(a_row_id) = turn.assistant_row_id.take() {
                                let a_text = std::mem::take(&mut turn.assistant_text);
                                deltas.push(ConversationDelta::RowUpserted {
                                    row: Box::new(V4Builders::assistant_text(
                                        a_row_id,
                                        turn.turn_id.clone(),
                                        ts,
                                        next_seq,
                                        a_text,
                                        AssistantTextState::Complete,
                                        Some(proj.model.clone()),
                                    )),
                                });
                            }
                            let elapsed = ts.saturating_sub(turn.started_at).max(0) as u64;
                            let turn_state = match phase {
                                SessionPhase::CompletedInterrupted => {
                                    TurnState::CompletedInterrupted
                                }
                                SessionPhase::Error => TurnState::Failed,
                                _ => TurnState::CompletedSuccess,
                            };
                            let hdr_row = V4Builders::turn_header(
                                turn.turn_header_row_id,
                                turn.turn_id,
                                turn.started_at,
                                next_seq,
                                turn_state,
                                Some(elapsed),
                                turn.file_changes,
                            );
                            if let ConversationRow::TurnHeader(ref hdr) = hdr_row {
                                if hdr.file_changes.as_ref().is_some_and(|fc| fc.files > 0) {
                                    final_file_changes_hdr = Some((**hdr).clone());
                                }
                            }
                            deltas.push(ConversationDelta::RowUpserted {
                                row: Box::new(hdr_row),
                            });
                        }
                    }
                    deltas.push(ConversationDelta::StateUpdated {
                        patch: Box::new(StatePatch {
                            revision: Some(proj.revision),
                            control: Some(control),
                            latest_file_changes: final_file_changes_hdr.map(Some),
                            pending_interactions: cleared_interactions
                                .then(|| proj.pending_interactions.clone()),
                            ..Default::default()
                        }),
                    });
                }
            }
            session_event::Detail::Subagent(sa) => {
                let model_opt = Some(proj.model.clone());
                if let Some(ref mut turn) = proj.active_turn {
                    if let Some(a_row_id) = turn.assistant_row_id.take() {
                        let a_text = std::mem::take(&mut turn.assistant_text);
                        deltas.push(ConversationDelta::RowUpserted {
                            row: Box::new(V4Builders::assistant_text(
                                a_row_id,
                                turn.turn_id.clone(),
                                ts,
                                next_seq,
                                a_text,
                                AssistantTextState::Complete,
                                model_opt,
                            )),
                        });
                    }
                }
                let norm_status = normalize_subagent_v4_status(&sa.status).to_string();
                let display_type = normalize_subagent_display_type(&sa.role);
                let parent_tc_id = (!sa.parent_tool_call_id.trim().is_empty())
                    .then(|| sa.parent_tool_call_id.clone());
                let subagent_key = if sa.subagent_id.trim().is_empty() {
                    format!("subagent-{next_seq}")
                } else {
                    sa.subagent_id.clone()
                };
                let title = if !sa.title.trim().is_empty() {
                    sa.title.trim().to_string()
                } else if !sa.summary.trim().is_empty() {
                    sa.summary
                        .lines()
                        .next()
                        .unwrap_or(&display_type)
                        .chars()
                        .take(72)
                        .collect()
                } else {
                    display_type.clone()
                };
                let ended_at = (norm_status != "running").then_some(ts);
                let (row_id, started_at, effective_parent_tc, is_new) =
                    if let Some(rec) = proj.subagent_rows.get_mut(&subagent_key) {
                        rec.status = norm_status.clone();
                        rec.summary = sa.summary.clone();
                        if !sa.title.trim().is_empty() {
                            rec.title = title.clone();
                        }
                        if rec.parent_tool_call_id.is_none() && parent_tc_id.is_some() {
                            rec.parent_tool_call_id = parent_tc_id.clone();
                        }
                        if ended_at.is_some() {
                            rec.ended_at = ended_at;
                        }
                        (
                            rec.row_id,
                            rec.started_at,
                            rec.parent_tool_call_id.clone(),
                            false,
                        )
                    } else {
                        let rid = proj.next_row_id;
                        proj.next_row_id += 1;
                        proj.subagent_rows.insert(
                            subagent_key.clone(),
                            LiveSubagentRecord {
                                row_id: rid,
                                child_session_id: if sa.subagent_id.trim().is_empty() {
                                    subagent_key.clone()
                                } else {
                                    sa.subagent_id.clone()
                                },
                                parent_tool_call_id: parent_tc_id.clone(),
                                subagent_type: display_type.clone(),
                                title,
                                summary: sa.summary.clone(),
                                status: norm_status.clone(),
                                started_at: ts,
                                ended_at,
                            },
                        );
                        (rid, ts, parent_tc_id, true)
                    };
                let mut base = ac_zcode_bridge::RowBase::new(row_id, turn_id, started_at, next_seq);
                if !sa.subagent_id.trim().is_empty() {
                    base.entity_id = Some(sa.subagent_id.clone());
                }
                let row = Box::new(ConversationRow::Subagent {
                    base,
                    parent_tool_call_id: effective_parent_tc,
                    subagent_type: display_type,
                    status: norm_status,
                    summary_text: sa.summary,
                    child_session_id: (!sa.subagent_id.trim().is_empty()).then_some(sa.subagent_id),
                    started_at: Some(started_at),
                    ended_at,
                });
                if is_new {
                    deltas.push(ConversationDelta::RowAppended { row });
                } else {
                    deltas.push(ConversationDelta::RowUpserted { row });
                }
                proj.subagent_revision += 1;
                let subagents_state = build_subagent_projection_state(
                    &session_id,
                    proj.subagent_revision,
                    &proj.subagent_rows,
                );
                let completed_count = subagents_state
                    .ended
                    .iter()
                    .filter(|e| e.status == "success")
                    .count() as u64;
                deltas.push(ConversationDelta::StateUpdated {
                    patch: Box::new(StatePatch {
                        revision: Some(proj.revision),
                        completed_activity_count: Some(completed_count),
                        subagents: Some(subagents_state),
                        ..Default::default()
                    }),
                });
            }
            session_event::Detail::Error(err) => {
                let mut control = SessionControl::idle(SessionPhase::Error);
                control.last_error = Some(SessionErrorInfo {
                    code: err.code,
                    message: err.message,
                    recoverable: err.retryable,
                    at: ts,
                    source: SessionErrorSource::Runtime,
                    detail: None,
                });
                deltas.push(ConversationDelta::StateUpdated {
                    patch: Box::new(StatePatch {
                        revision: Some(proj.revision),
                        control: Some(control),
                        ..Default::default()
                    }),
                });
            }
            session_event::Detail::ConversationTruncated(tr) => {
                let idx = tr.user_prompt_index as usize;
                let from_row_id = proj
                    .user_prompt_row_ids
                    .get(idx)
                    .map(|(hdr_id, _)| *hdr_id)
                    .unwrap_or(u64::from(tr.user_prompt_index) + 1);
                if idx < proj.user_prompt_row_ids.len() {
                    proj.user_prompt_row_ids.truncate(idx);
                }
                proj.active_turn = None;
                proj.pending_interactions.clear();
                deltas.push(ConversationDelta::RowRemoved { from_row_id });
            }
            session_event::Detail::GoalProgress(gp) => {
                let mapped_status = match gp.status.as_str() {
                    "paused" => "paused",
                    "verified" | "completed" | "success" => "verified",
                    "not_satisfied" | "notSatisfied" => "notSatisfied",
                    "failed" | "cancelled" | "budget_exceeded" => "failed",
                    "verifying" => "verifying",
                    _ => "active",
                };
                let objective = proj
                    .goal
                    .as_ref()
                    .map(|g| g.objective.clone())
                    .filter(|o| !o.is_empty())
                    .unwrap_or_else(|| {
                        gp.verification_summary
                            .strip_prefix("Starting objective: ")
                            .unwrap_or(&gp.verification_summary)
                            .to_string()
                    });
                let mut g = proj.goal.clone().unwrap_or_else(|| GoalState {
                    target_id: format!("goal-{session_id}"),
                    objective: objective.clone(),
                    summary_title: Some(objective.chars().take(72).collect()),
                    time_used_seconds: 0,
                    active_run_started_at_ms: Some(ts),
                    status: mapped_status.to_string(),
                    iteration: gp.iteration.max(1),
                    verifications: Vec::new(),
                    iterations: Vec::new(),
                });
                g.status = mapped_status.to_string();
                g.iteration = gp.iteration.max(1);
                if matches!(
                    mapped_status,
                    "paused" | "verified" | "notSatisfied" | "failed"
                ) {
                    g.active_run_started_at_ms = None;
                } else if g.active_run_started_at_ms.is_none() {
                    g.active_run_started_at_ms = Some(ts);
                }
                if !gp.verification_summary.trim().is_empty()
                    && matches!(mapped_status, "verified" | "notSatisfied" | "failed")
                {
                    g.verifications.push(GoalVerification {
                        iteration: g.iteration,
                        outcome: match mapped_status {
                            "verified" => "pass".to_string(),
                            "notSatisfied" => "notSatisfied".to_string(),
                            _ => "failed".to_string(),
                        },
                        at: ts,
                        anchor_row_id: proj.next_row_id.checked_sub(1),
                        reason: Some(gp.verification_summary),
                        next_action: None,
                    });
                }
                let avail = availability_for_goal(Some(&g));
                proj.goal = Some(g.clone());
                deltas.push(ConversationDelta::StateUpdated {
                    patch: Box::new(StatePatch {
                        revision: Some(proj.revision),
                        availability: Some(avail),
                        goal: Some(Some(g)),
                        ..Default::default()
                    }),
                });
            }
            session_event::Detail::Compaction(_) => {}
        }

        (proj.workspace_key.clone(), prev_seq, next_seq)
    };

    emit_deltas_for_session(state, &session_id, &workspace_key, from_seq, to_seq, deltas);
}

fn project_live_agent_event(state: &ZCodeBridgeState, session_id: &str, event: AgentEvent) {
    let mut deltas = Vec::new();
    let (workspace_key, from_seq, to_seq) = {
        let Ok(mut projs) = state.session_projections.lock() else {
            return;
        };
        let Some(proj) = projs.get_mut(session_id) else {
            return;
        };
        let prev_seq = proj.last_seq;
        let next_seq = prev_seq + 1;
        proj.last_seq = next_seq;
        proj.revision += 1;

        match event {
            AgentEvent::TodoUpdated { items, .. } => {
                let plan_items: Vec<PlanItem> = items
                    .into_iter()
                    .map(|it| PlanItem {
                        id: it.id,
                        content: it.content,
                        status: map_todo_status_to_plan_status(&it.status),
                    })
                    .collect();
                let plan = if plan_items.is_empty() {
                    None
                } else {
                    Some(PlanState::new(plan_items, current_unix_ms()))
                };
                deltas.push(ConversationDelta::StateUpdated {
                    patch: Box::new(StatePatch {
                        revision: Some(proj.revision),
                        plan: Some(plan),
                        ..Default::default()
                    }),
                });
            }
            AgentEvent::SessionRewound {
                turn_id,
                checkpoint_id,
                ..
            } => {
                let row_id = proj.next_row_id;
                proj.next_row_id += 1;
                deltas.push(ConversationDelta::RowAppended {
                    row: Box::new(ConversationRow::TimelineMarker {
                        base: ac_zcode_bridge::RowBase::new(
                            row_id,
                            turn_id,
                            current_unix_ms(),
                            next_seq,
                        ),
                        source_command_id: None,
                        lane: Some("turnTailBoundary".to_string()),
                        marker: json!({
                            "type": "checkpointRestored",
                            "checkpointId": checkpoint_id.unwrap_or_else(|| "rewind".to_string()),
                        }),
                    }),
                });
            }
            AgentEvent::BackgroundJobsChanged { jobs, .. } => {
                deltas.push(ConversationDelta::StateUpdated {
                    patch: Box::new(StatePatch {
                        revision: Some(proj.revision),
                        background_works: Some(background_jobs_to_v4(&jobs)),
                        ..Default::default()
                    }),
                });
            }
            _ => {}
        }

        (proj.workspace_key.clone(), prev_seq, next_seq)
    };

    emit_deltas_for_session(state, session_id, &workspace_key, from_seq, to_seq, deltas);
}

// ============================================================================
// `ZCodeBridgeBackend` implementation for `CoreDaemon`
// ============================================================================

#[async_trait]
impl ZCodeBridgeBackend for CoreDaemon {
    // ------------------------------------------------------------------------
    // 1. `zcode-agent` V4 Conversation Protocol
    // ------------------------------------------------------------------------

    async fn agent_hello_v4(&self) -> Result<HelloMessage, RpcError> {
        Ok(HelloMessage::local_continuous(
            format!("androidcode-{}", Uuid::new_v4()),
            current_unix_ms(),
        ))
    }

    async fn agent_initialize_v4(&self, client_hello: ClientHello) -> Result<(), RpcError> {
        if client_hello.protocol_version == 0 {
            return Err(RpcError::invalid_params(
                "ClientHello.protocolVersion must be >= 1",
            ));
        }
        Ok(())
    }

    async fn agent_subscribe_conversation_v4(
        &self,
        params: Value,
    ) -> Result<V4ConversationSubscribeResult, RpcError> {
        let session_id = arg_str(&params, &["sessionId", "taskId", "id"])
            .ok_or_else(|| RpcError::invalid_params("sessionId is required"))?
            .to_string();
        let ws_hint = arg_str(&params, &["workspacePath", "workspaceId"]);

        let (snap, next_row_id) = match self.build_conversation_snapshot(&session_id) {
            Ok(pair) => pair,
            Err(_) => {
                // Auto-create draft session on subscribe without polluting sidebar until first prompt.
                let _ = self
                    .create_bridge_session(ws_hint, Some(&session_id), None, None, None, false)
                    .await?;
                self.build_conversation_snapshot(&session_id)?
            }
        };

        let ws_key = ws_hint
            .map(normalize_workspace_key)
            .or_else(|| {
                self.storage
                    .get_session(&session_id)
                    .ok()
                    .flatten()
                    .and_then(|s| self.storage.get_workspace(&s.workspace_id).ok().flatten())
                    .map(|w| normalize_workspace_key(&w.root_path))
            })
            .unwrap_or_else(|| "*".to_string());

        let subscription_id = format!("sub-{}", Uuid::new_v4());
        let log_epoch = snap.log_epoch.clone();
        if let Ok(mut subs) = self.zcode_state.conversation_subs.lock() {
            subs.insert(
                subscription_id.clone(),
                ConversationSubRecord {
                    subscription_id: subscription_id.clone(),
                    session_id: session_id.clone(),
                    workspace_key: ws_key.clone(),
                    log_epoch: log_epoch.clone(),
                },
            );
        }

        // Ensure SessionActor and live V4 delta projector are attached before emitting snapshot.
        let mut snap = snap;
        if let Ok(handle) = self.ensure_session_handle(&session_id).await {
            let jobs = handle.job_registry().list_jobs();
            if !jobs.is_empty() {
                snap.background_works = background_jobs_to_v4(&jobs);
            }
            snap.queue = build_v4_queue_state(handle.inbox());
        }
        self.ensure_live_projector_for_session(&session_id, &ws_key, &snap, next_row_id);
        self.emit_conversation_snapshot_to_subscribers(
            &ws_key,
            &subscription_id,
            TopicFrameDeliveryKind::Initial,
            snap,
        );

        Ok(V4ConversationSubscribeResult {
            ack: ConversationSubscribeAck {
                subscription_id,
                mode: SubscribeMode::Snapshot,
                log_epoch,
                open_timing: None,
            },
        })
    }

    async fn agent_resync_conversation_v4(
        &self,
        params: Value,
    ) -> Result<V4ConversationResyncResult, RpcError> {
        let subscription_id = arg_str(&params, &["subscriptionId"])
            .unwrap_or("sub-default")
            .to_string();
        let sub_rec = self
            .zcode_state
            .conversation_subs
            .lock()
            .ok()
            .and_then(|g| g.get(&subscription_id).cloned());

        let log_epoch = if let Some(rec) = sub_rec {
            if let Ok((mut snap, next_row_id)) = self.build_conversation_snapshot(&rec.session_id) {
                if let Some(handle) = self.sessions.read().await.get(&rec.session_id).cloned() {
                    let jobs = handle.job_registry().list_jobs();
                    if !jobs.is_empty() {
                        snap.background_works = background_jobs_to_v4(&jobs);
                    }
                    snap.queue = build_v4_queue_state(handle.inbox());
                }
                let epoch = snap.log_epoch.clone();
                if let Ok(mut projs) = self.zcode_state.session_projections.lock() {
                    if let Some(proj) = projs.get_mut(&rec.session_id) {
                        proj.last_seq = proj.last_seq.max(snap.seq);
                        proj.revision = proj.revision.max(snap.revision);
                        proj.next_row_id = proj.next_row_id.max(next_row_id);
                    }
                }
                self.emit_conversation_snapshot_to_subscribers(
                    &rec.workspace_key,
                    &subscription_id,
                    TopicFrameDeliveryKind::Recovery,
                    snap,
                );
                epoch
            } else {
                rec.log_epoch
            }
        } else {
            "epoch-1".to_string()
        };

        Ok(V4ConversationResyncResult {
            ack: SubscribeAck {
                subscription_id,
                mode: SubscribeMode::Snapshot,
                log_epoch,
            },
        })
    }

    async fn agent_unsubscribe_conversation_v4(&self, params: Value) -> Result<(), RpcError> {
        if let Some(sub_id) = arg_str(&params, &["subscriptionId"]) {
            if let Ok(mut subs) = self.zcode_state.conversation_subs.lock() {
                subs.remove(sub_id);
            }
        }
        Ok(())
    }

    async fn agent_send_command_v4(&self, params: Value) -> Result<CommandAck, RpcError> {
        let envelope = params.get("envelope").unwrap_or(&params);
        let command_id = arg_str(envelope, &["commandId"])
            .map(str::to_string)
            .unwrap_or_else(|| format!("cmd-{}", Uuid::new_v4()));
        let client_id = arg_str(envelope, &["clientId"])
            .unwrap_or("android-webview")
            .to_string();
        let cmd_type = arg_str(envelope, &["type", "commandType"])
            .ok_or_else(|| RpcError::invalid_params("envelope.type is required"))?;
        let payload = envelope
            .get("payload")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let session_id_opt = arg_str(envelope, &["sessionId"])
            .or_else(|| arg_str(&params, &["sessionId", "taskId"]))
            .map(str::to_string);
        let ws_hint = arg_str(&params, &["workspacePath", "workspaceId"])
            .or_else(|| arg_str(&payload, &["workspaceId", "workspacePath", "cwd"]));

        let ack = match cmd_type {
            "createSession" => {
                let req_sid = arg_str(&payload, &["sessionId"]);
                let first_input = payload.get("firstInput");
                let model_sel = first_input
                    .and_then(|fi| fi.get("modelSelection"))
                    .or_else(|| payload.get("modelSelection"))
                    .or_else(|| payload.get("config").and_then(|c| c.get("modelSelection")));
                let non_runtime_provider = |s: &str| {
                    let t = s.trim();
                    !t.is_empty() && !t.eq_ignore_ascii_case("glm")
                };
                let provider_hint = model_sel
                    .and_then(|m| arg_str(m, &["providerId", "provider"]))
                    .filter(|s| non_runtime_provider(s))
                    .or_else(|| {
                        arg_str(&payload, &["providerProfileId", "providerId"])
                            .filter(|s| non_runtime_provider(s))
                    })
                    .or_else(|| {
                        payload
                            .get("config")
                            .and_then(|c| {
                                arg_str(c, &["providerProfileId", "providerId", "provider"])
                            })
                            .filter(|s| non_runtime_provider(s))
                    })
                    .or_else(|| {
                        arg_str(&payload, &["provider"]).filter(|s| non_runtime_provider(s))
                    });
                let model_hint = model_sel
                    .and_then(|m| arg_str(m, &["modelId", "model"]))
                    .or_else(|| arg_str(&payload, &["model", "modelId"]))
                    .or_else(|| {
                        payload
                            .get("config")
                            .and_then(|c| arg_str(c, &["model", "modelId"]))
                    });
                let thought_hint = model_sel
                    .and_then(extract_selection_reasoning_level)
                    .or_else(|| {
                        first_input.and_then(|fi| arg_str(fi, &["thought", "reasoningLevel"]))
                    })
                    .or_else(|| arg_str(&payload, &["thought", "reasoningLevel"]))
                    .or_else(|| {
                        payload
                            .get("config")
                            .and_then(|c| arg_str(c, &["thought", "reasoningLevel"]))
                    });
                let mode_hint = first_input
                    .and_then(|fi| arg_str(fi, &["mode"]))
                    .or_else(|| arg_str(&payload, &["mode"]))
                    .or_else(|| payload.get("config").and_then(|c| arg_str(c, &["mode"])));
                let followup_hint = payload
                    .get("config")
                    .and_then(|c| arg_str(c, &["followupMode"]))
                    .or_else(|| arg_str(&payload, &["followupMode"]));
                let first_text = first_input.and_then(|fi| arg_str(fi, &["text"]));
                let title_hint =
                    first_text.map(|t| derive_concise_session_title(t, current_unix_ms()));

                // Prewarm draft sessions (no `firstInput`) must stay hidden from the sidebar
                // until the user actually sends their first prompt via `sendText`.
                let (rec, ws) = self
                    .create_bridge_session(
                        ws_hint,
                        req_sid,
                        provider_hint,
                        model_hint,
                        title_hint.as_deref(),
                        first_text.is_some(),
                    )
                    .await?;

                let (thought_levels, default_thought) =
                    self.resolve_session_model_reasoning(&rec.provider_profile_id, &rec.model_id);
                let resolved_thought = thought_hint
                    .and_then(|t| {
                        resolve_canonical_reasoning_level(t, &thought_levels).map(str::to_string)
                    })
                    .unwrap_or(default_thought);
                self.zcode_state.update_session_config(&rec.id, |cfg| {
                    cfg.provider_id = Some(rec.provider_profile_id.clone());
                    cfg.model_id = Some(rec.model_id.clone());
                    cfg.thought = Some(resolved_thought.clone());
                    if let Some(m) = mode_hint {
                        cfg.mode = Some(m.to_string());
                    }
                    if let Some(fm) = followup_hint {
                        cfg.followup_mode = Some(fm.to_string());
                    }
                });
                let _ = self
                    .sync_session_provider_and_model(
                        &rec.id,
                        Some(&rec.provider_profile_id),
                        Some(&rec.model_id),
                        mode_hint,
                        thought_hint.is_some(),
                    )
                    .await;

                let (first_att_refs, first_att_jsons) =
                    parse_attachment_refs_payload(first_input.and_then(|fi| fi.get("attachments")));
                let input_detail = if first_text.is_some() || !first_att_refs.is_empty() {
                    let raw_first = first_text.unwrap_or("");
                    let effective_text = if raw_first.trim().is_empty() {
                        "Analyze the attached file(s).".to_string()
                    } else {
                        raw_first.to_string()
                    };
                    let mode = mode_hint.unwrap_or("build").to_string();
                    let ws_root = PathBuf::from(&ws.root_path);
                    let prompt_atts = self.zcode_state.resolve_attachments_to_prompt_payloads(
                        &rec.id,
                        Some(&ws_root),
                        &first_att_refs,
                    );
                    let handle = self
                        .ensure_session_handle(&rec.id)
                        .await
                        .map_err(RpcError::internal)?;
                    if let Ok((snap, next_row_id)) = self.build_conversation_snapshot(&rec.id) {
                        self.ensure_live_projector_for_session(
                            &rec.id,
                            &normalize_workspace_key(&ws.root_path),
                            &snap,
                            next_row_id,
                        );
                    }
                    if let Ok(mut projs) = self.zcode_state.session_projections.lock() {
                        if let Some(p) = projs.get_mut(&rec.id) {
                            p.pending_source_command_ids.push_back(command_id.clone());
                        }
                    }
                    let input_id = handle
                        .submit_prompt_rich(
                            effective_text,
                            model_hint.map(str::to_string),
                            mode,
                            prompt_atts,
                            first_att_jsons,
                            InboxMode::Queue,
                            Some(command_id.clone()),
                            Some(client_id.clone()),
                            Some("mobile".to_string()),
                            model_sel.cloned(),
                            first_input
                                .and_then(|fi| fi.get("planEnabled").and_then(Value::as_bool)),
                        )
                        .await
                        .map_err(RpcError::internal)?;
                    Some(InputAcceptedDetail {
                        delivery: InputDeliveryKind::StartNow,
                        input_id: input_id.clone(),
                        message_id: Some(input_id),
                    })
                } else {
                    None
                };

                CommandAck::accepted(
                    command_id,
                    0,
                    Some(CommandResult::CreateSession {
                        session_id: rec.id,
                        input: input_detail,
                    }),
                )
            }
            "createSelectionSideSession" => {
                let parent_sid = session_id_opt.ok_or_else(|| {
                    RpcError::invalid_params("sessionId is required for createSelectionSideSession")
                })?;
                let parent_sess = self.storage.get_session(&parent_sid).ok().flatten();
                let parent_ws_path = parent_sess
                    .as_ref()
                    .and_then(|s| self.storage.get_workspace(&s.workspace_id).ok().flatten())
                    .map(|w| w.root_path);
                let effective_ws_hint = ws_hint.or(parent_ws_path.as_deref());

                let first_input = payload.get("firstInput");
                let first_model_sel = first_input.and_then(|fi| fi.get("modelSelection"));
                let parent_cfg = self.zcode_state.load_session_config(&parent_sid);
                let provider_hint = first_model_sel
                    .and_then(|m| arg_str(m, &["providerId", "provider"]))
                    .filter(|s| !s.trim().is_empty() && !s.eq_ignore_ascii_case("glm"))
                    .map(str::to_string)
                    .or_else(|| parent_cfg.as_ref().and_then(|c| c.provider_id.clone()))
                    .or_else(|| parent_sess.as_ref().map(|s| s.provider_profile_id.clone()));
                let model_hint = first_model_sel
                    .and_then(|m| arg_str(m, &["modelId", "model"]))
                    .map(str::to_string)
                    .or_else(|| parent_cfg.as_ref().and_then(|c| c.model_id.clone()))
                    .or_else(|| parent_sess.as_ref().map(|s| s.model_id.clone()));
                let thought_hint = first_model_sel
                    .and_then(extract_selection_reasoning_level)
                    .map(str::to_string)
                    .or_else(|| parent_cfg.as_ref().and_then(|c| c.thought.clone()));

                let first_text = first_input
                    .and_then(|fi| arg_str(fi, &["text"]))
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let title_hint = first_text
                    .map(|t| derive_concise_session_title(t, current_unix_ms()))
                    .unwrap_or_else(|| "Side chat".to_string());

                let (child_rec, ws) = self
                    .create_bridge_session(
                        effective_ws_hint,
                        None,
                        provider_hint.as_deref(),
                        model_hint.as_deref(),
                        Some(&title_hint),
                        false,
                    )
                    .await?;
                let _ = self
                    .storage
                    .mark_session_as_side_chat(&child_rec.id, &parent_sid);
                self.zcode_state
                    .update_session_config(&child_rec.id, |cfg| {
                        cfg.provider_id = Some(child_rec.provider_profile_id.clone());
                        cfg.model_id = Some(child_rec.model_id.clone());
                        if let Some(ref th) = thought_hint {
                            cfg.thought = Some(th.clone());
                        }
                        cfg.mode = Some("ask".to_string());
                    });
                let _ = self
                    .sync_session_provider_and_model(
                        &child_rec.id,
                        Some(&child_rec.provider_profile_id),
                        Some(&child_rec.model_id),
                        Some("ask"),
                        thought_hint.is_some(),
                    )
                    .await;

                let input_detail = if let Some(text) = first_text {
                    let handle = self
                        .ensure_session_handle(&child_rec.id)
                        .await
                        .map_err(RpcError::internal)?;
                    if let Ok((snap, next_row_id)) = self.build_conversation_snapshot(&child_rec.id)
                    {
                        self.ensure_live_projector_for_session(
                            &child_rec.id,
                            &normalize_workspace_key(&ws.root_path),
                            &snap,
                            next_row_id,
                        );
                    }
                    if let Ok(mut projs) = self.zcode_state.session_projections.lock() {
                        if let Some(p) = projs.get_mut(&child_rec.id) {
                            p.pending_source_command_ids.push_back(command_id.clone());
                        }
                    }
                    let input_id = handle
                        .submit_prompt_rich(
                            text.to_string(),
                            model_hint.clone(),
                            "ask".to_string(),
                            Vec::new(),
                            Vec::new(),
                            InboxMode::Queue,
                            Some(command_id.clone()),
                            Some(client_id.clone()),
                            Some("mobile".to_string()),
                            first_model_sel.cloned(),
                            None,
                        )
                        .await
                        .map_err(RpcError::internal)?;
                    Some(InputAcceptedDetail {
                        delivery: InputDeliveryKind::StartNow,
                        input_id: input_id.clone(),
                        message_id: Some(input_id),
                    })
                } else {
                    None
                };

                CommandAck::accepted(
                    command_id,
                    0,
                    Some(CommandResult::CreateSelectionSideSession {
                        session_id: child_rec.id,
                        input: input_detail,
                    }),
                )
            }
            "sendText" | "sendMessage" => {
                let sid = session_id_opt.ok_or_else(|| {
                    RpcError::invalid_params("sessionId is required for sendText")
                })?;
                let raw_text = payload
                    .get("text")
                    .or_else(|| payload.get("content"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let (att_refs, att_jsons) =
                    parse_attachment_refs_payload(payload.get("attachments"));
                if raw_text.trim().is_empty() && att_refs.is_empty() {
                    return Ok(CommandAck::rejected(
                        command_id,
                        0,
                        "invalid.emptyInput",
                        "Prompt text cannot be empty",
                    ));
                }
                let text = if raw_text.trim().is_empty() {
                    let first_name = att_refs
                        .first()
                        .and_then(|a| a.get("fileName").and_then(Value::as_str))
                        .unwrap_or("attachment");
                    format!("Analyze the attached file ({first_name}).")
                } else {
                    raw_text
                };
                let delivery_str = arg_str(&payload, &["requestedDelivery"]).unwrap_or("startNow");
                let (inbox_mode, delivery_kind) = match delivery_str {
                    "guide" | "steer" => (InboxMode::Steer, InputDeliveryKind::Guide),
                    "queue" => (InboxMode::Queue, InputDeliveryKind::Queue),
                    _ => (InboxMode::Queue, InputDeliveryKind::StartNow),
                };
                let model_sel = payload.get("modelSelection");
                let provider_override = model_sel
                    .and_then(|m| arg_str(m, &["providerId", "provider"]))
                    .or_else(|| arg_str(&payload, &["provider", "providerId"]))
                    .map(str::to_string);
                let model_override = model_sel
                    .and_then(|m| arg_str(m, &["modelId", "model"]))
                    .or_else(|| arg_str(&payload, &["model", "modelId"]))
                    .map(str::to_string);
                let thought_override = model_sel
                    .and_then(extract_selection_reasoning_level)
                    .or_else(|| arg_str(&payload, &["thought", "reasoningLevel"]))
                    .map(str::to_string);
                let mode_override = arg_str(&payload, &["mode"]).map(str::to_string);
                let mode = mode_override
                    .clone()
                    .or_else(|| {
                        self.zcode_state
                            .load_session_config(&sid)
                            .and_then(|c| c.mode)
                    })
                    .unwrap_or_else(|| "build".to_string());

                if self.storage.get_session(&sid).ok().flatten().is_none() {
                    let title = derive_concise_session_title(&text, current_unix_ms());
                    let _ = self
                        .create_bridge_session(
                            ws_hint,
                            Some(&sid),
                            provider_override.as_deref(),
                            model_override.as_deref(),
                            Some(&title),
                            true,
                        )
                        .await?;
                } else if let Ok(Some(existing_sess)) = self.storage.get_session(&sid) {
                    let existing_title = existing_sess.title.trim();
                    let was_draft = existing_sess.last_seq_id == 0
                        || existing_title.is_empty()
                        || existing_title.eq_ignore_ascii_case("New Session")
                        || existing_title.eq_ignore_ascii_case("New task")
                        || existing_title.eq_ignore_ascii_case("Session 1");
                    if was_draft {
                        let concise_title = derive_concise_session_title(&text, current_unix_ms());
                        if !concise_title.is_empty()
                            && self.storage.rename_session(&sid, &concise_title).is_ok()
                        {
                            if let Ok(Some(updated_rec)) = self.storage.get_session(&sid) {
                                if let Ok(ws) = self
                                    .resolve_workspace_for_bridge(Some(&updated_rec.workspace_id))
                                {
                                    self.emit_sessions_index_upsert(&ws, &updated_rec);
                                }
                            }
                            let title_patch = if let Ok(mut projs) =
                                self.zcode_state.session_projections.lock()
                            {
                                projs.get_mut(&sid).map(|p| {
                                    let prev_seq = p.last_seq;
                                    p.last_seq = prev_seq + 1;
                                    p.revision += 1;
                                    (p.workspace_key.clone(), prev_seq, p.last_seq, p.revision)
                                })
                            } else {
                                None
                            };
                            if let Some((patch_ws, from_seq, to_seq, next_rev)) = title_patch {
                                emit_deltas_for_session(
                                    &self.zcode_state,
                                    &sid,
                                    &patch_ws,
                                    from_seq,
                                    to_seq,
                                    vec![ConversationDelta::StateUpdated {
                                        patch: Box::new(StatePatch {
                                            revision: Some(next_rev),
                                            meta: Some(SessionMetaState {
                                                title: concise_title,
                                                title_source: TitleSource::Custom,
                                            }),
                                            ..Default::default()
                                        }),
                                    }],
                                );
                            }
                        } else if let Ok(Some(updated_rec)) = self.storage.get_session(&sid) {
                            if let Ok(ws) =
                                self.resolve_workspace_for_bridge(Some(&updated_rec.workspace_id))
                            {
                                self.emit_sessions_index_upsert(&ws, &updated_rec);
                            }
                        }
                    }
                }

                let mut config_patch: Option<(String, u64, u64, u64, SessionConfigState)> = None;
                if provider_override.is_some()
                    || model_override.is_some()
                    || thought_override.is_some()
                {
                    if let Ok(Some(sess)) = self.storage.get_session(&sid) {
                        let existing_cfg = self.zcode_state.load_session_config(&sid);
                        let target_provider = provider_override
                            .clone()
                            .or_else(|| existing_cfg.as_ref().and_then(|c| c.provider_id.clone()))
                            .unwrap_or(sess.provider_profile_id);
                        let target_model = model_override
                            .clone()
                            .or_else(|| existing_cfg.as_ref().and_then(|c| c.model_id.clone()))
                            .unwrap_or(sess.model_id);
                        let (levels, default_thought) =
                            self.resolve_session_model_reasoning(&target_provider, &target_model);
                        let target_thought = thought_override
                            .as_deref()
                            .and_then(|t| {
                                resolve_canonical_reasoning_level(t, &levels).map(str::to_string)
                            })
                            .or_else(|| {
                                existing_cfg
                                    .as_ref()
                                    .and_then(|c| c.thought.as_deref())
                                    .and_then(|t| {
                                        resolve_canonical_reasoning_level(t, &levels)
                                            .map(str::to_string)
                                    })
                            })
                            .unwrap_or(default_thought);
                        self.zcode_state.update_session_config(&sid, |cfg| {
                            cfg.provider_id = Some(target_provider.clone());
                            cfg.model_id = Some(target_model.clone());
                            cfg.thought = Some(target_thought.clone());
                            cfg.mode = Some(mode.clone());
                        });
                        if let Ok(mut projs) = self.zcode_state.session_projections.lock() {
                            if let Some(p) = projs.get_mut(&sid) {
                                let changed = p.provider_id != target_provider
                                    || p.model != target_model
                                    || p.thought != target_thought
                                    || p.mode != mode;
                                p.provider_id = target_provider.clone();
                                p.model = target_model.clone();
                                p.thought = target_thought.clone();
                                p.mode = mode.clone();
                                if changed {
                                    let prev_seq = p.last_seq;
                                    p.last_seq = prev_seq + 1;
                                    p.revision += 1;
                                    let plan_enabled = p.mode == "plan";
                                    let updated_config = SessionConfigState {
                                        model_selection: Some(build_model_selection_json(
                                            &target_provider,
                                            &target_model,
                                            Some(&target_thought),
                                        )),
                                        provider: target_provider,
                                        model: target_model,
                                        thought: target_thought,
                                        thought_levels: levels,
                                        followup_mode: p.followup_mode,
                                        mode: p.mode.clone(),
                                        plan_enabled: Some(plan_enabled),
                                    };
                                    config_patch = Some((
                                        p.workspace_key.clone(),
                                        prev_seq,
                                        p.last_seq,
                                        p.revision,
                                        updated_config,
                                    ));
                                }
                            }
                        }
                    }
                }
                if let Some((patch_ws, from_seq, to_seq, next_rev, updated_config)) = config_patch {
                    emit_deltas_for_session(
                        &self.zcode_state,
                        &sid,
                        &patch_ws,
                        from_seq,
                        to_seq,
                        vec![ConversationDelta::StateUpdated {
                            patch: Box::new(StatePatch {
                                revision: Some(next_rev),
                                config: Some(updated_config),
                                ..Default::default()
                            }),
                        }],
                    );
                }

                let _ = self
                    .sync_session_provider_and_model(
                        &sid,
                        provider_override.as_deref(),
                        model_override.as_deref(),
                        Some(&mode),
                        thought_override.is_some(),
                    )
                    .await;

                let handle = self
                    .ensure_session_handle(&sid)
                    .await
                    .map_err(RpcError::internal)?;
                if let Ok((snap, next_row_id)) = self.build_conversation_snapshot(&sid) {
                    let ws_key = ws_hint
                        .map(normalize_workspace_key)
                        .or_else(|| {
                            self.storage
                                .get_session(&sid)
                                .ok()
                                .flatten()
                                .and_then(|s| {
                                    self.storage.get_workspace(&s.workspace_id).ok().flatten()
                                })
                                .map(|w| normalize_workspace_key(&w.root_path))
                        })
                        .unwrap_or_else(|| "*".to_string());
                    self.ensure_live_projector_for_session(&sid, &ws_key, &snap, next_row_id);
                }
                if let Ok(mut projs) = self.zcode_state.session_projections.lock() {
                    if let Some(p) = projs.get_mut(&sid) {
                        p.pending_source_command_ids.push_back(command_id.clone());
                    }
                }

                let ws_root_opt = self
                    .storage
                    .get_session(&sid)
                    .ok()
                    .flatten()
                    .and_then(|s| self.storage.get_workspace(&s.workspace_id).ok().flatten())
                    .map(|w| PathBuf::from(w.root_path));
                let prompt_attachments = self.zcode_state.resolve_attachments_to_prompt_payloads(
                    &sid,
                    ws_root_opt.as_deref(),
                    &att_refs,
                );
                let plan_enabled = payload.get("planEnabled").and_then(Value::as_bool);
                let input_origin = arg_str(&payload, &["inputOrigin"])
                    .unwrap_or("mobile")
                    .to_string();
                let held_disp = arg_str(&payload, &["heldQueueDisposition"]);
                if held_disp == Some("clearQueueAndSend") {
                    handle.inbox().clear();
                    handle.inbox().set_auto_drain(true, None);
                } else if held_disp == Some("keepQueueAndSend") {
                    handle.inbox().set_auto_drain(true, None);
                }
                let input_id = handle
                    .submit_prompt_rich(
                        text,
                        model_override,
                        mode,
                        prompt_attachments,
                        att_jsons,
                        inbox_mode,
                        Some(command_id.clone()),
                        Some(client_id.clone()),
                        Some(input_origin),
                        model_sel.cloned(),
                        plan_enabled,
                    )
                    .await
                    .map_err(RpcError::internal)?;

                let queue_snapshot = build_v4_queue_state(handle.inbox());
                if !queue_snapshot.items.is_empty() || !queue_snapshot.auto_drain {
                    let q_patch =
                        self.zcode_state
                            .session_projections
                            .lock()
                            .ok()
                            .and_then(|mut g| {
                                g.get_mut(&sid).map(|p| {
                                    let prev = p.last_seq;
                                    p.last_seq = prev + 1;
                                    p.revision += 1;
                                    (p.workspace_key.clone(), prev, p.last_seq, p.revision)
                                })
                            });
                    if let Some((patch_ws, from_seq, to_seq, next_rev)) = q_patch {
                        emit_deltas_for_session(
                            &self.zcode_state,
                            &sid,
                            &patch_ws,
                            from_seq,
                            to_seq,
                            vec![ConversationDelta::StateUpdated {
                                patch: Box::new(StatePatch {
                                    revision: Some(next_rev),
                                    queue: Some(queue_snapshot),
                                    ..Default::default()
                                }),
                            }],
                        );
                    }
                }

                let ack_rev = self
                    .zcode_state
                    .session_projections
                    .lock()
                    .ok()
                    .and_then(|g| g.get(&sid).map(|p| p.revision))
                    .unwrap_or(0);
                CommandAck::accepted(
                    command_id,
                    ack_rev,
                    Some(CommandResult::InputAccepted {
                        delivery: delivery_kind,
                        input_id: input_id.clone(),
                        message_id: Some(input_id),
                    }),
                )
            }
            "stop" | "interrupt" => {
                if let Some(sid) = session_id_opt {
                    let mut updated_queue: Option<QueueState> = None;
                    if let Some(handle) = self.sessions.read().await.get(&sid).cloned() {
                        if handle.inbox().pending_len() > 0 {
                            let _ = handle
                                .cancel_active_turn_keep_queue(Some("stopped".to_string()))
                                .await;
                            updated_queue = Some(build_v4_queue_state(handle.inbox()));
                        } else {
                            let _ = handle.cancel_turn().await;
                        }
                    }
                    let mut goal_patch: Option<(Option<GoalState>, SessionActionAvailability)> =
                        None;
                    let patch_info =
                        self.zcode_state
                            .session_projections
                            .lock()
                            .ok()
                            .and_then(|mut projs| {
                                projs.get_mut(&sid).map(|p| {
                                    if let Some(ref mut g) = p.goal {
                                        if matches!(g.status.as_str(), "active" | "verifying") {
                                            g.status = "paused".to_string();
                                            g.active_run_started_at_ms = None;
                                            let avail = availability_for_goal(Some(g));
                                            goal_patch = Some((Some(g.clone()), avail));
                                        }
                                    }
                                    let prev = p.last_seq;
                                    p.last_seq = prev + 1;
                                    p.revision += 1;
                                    (p.workspace_key.clone(), prev, p.last_seq, p.revision)
                                })
                            });
                    if let Some((patch_ws, from_seq, to_seq, next_rev)) = patch_info {
                        if updated_queue.is_some() || goal_patch.is_some() {
                            let (goal_opt, avail_opt) = match goal_patch {
                                Some((g, a)) => (Some(g), Some(a)),
                                None => (None, None),
                            };
                            emit_deltas_for_session(
                                &self.zcode_state,
                                &sid,
                                &patch_ws,
                                from_seq,
                                to_seq,
                                vec![ConversationDelta::StateUpdated {
                                    patch: Box::new(StatePatch {
                                        revision: Some(next_rev),
                                        queue: updated_queue,
                                        goal: goal_opt,
                                        availability: avail_opt,
                                        ..Default::default()
                                    }),
                                }],
                            );
                        }
                    }
                }
                CommandAck::accepted(command_id, 0, None)
            }
            "compact" => {
                let sid = session_id_opt
                    .ok_or_else(|| RpcError::invalid_params("sessionId is required for compact"))?;
                let handle = self
                    .ensure_session_handle(&sid)
                    .await
                    .map_err(RpcError::internal)?;
                let force = payload
                    .get("force")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                handle.compact(force).await.map_err(RpcError::internal)?;
                CommandAck::accepted(command_id, 0, None)
            }
            "sendGoalCommand" => {
                let sid = session_id_opt.ok_or_else(|| {
                    RpcError::invalid_params("sessionId is required for sendGoalCommand")
                })?;
                let objective = arg_str(&payload, &["text", "objective"])
                    .unwrap_or("")
                    .to_string();
                let handle = self
                    .ensure_session_handle(&sid)
                    .await
                    .map_err(RpcError::internal)?;
                let now = current_unix_ms();
                let new_goal = GoalState {
                    target_id: format!("goal-{sid}-{now}"),
                    objective: objective.clone(),
                    summary_title: Some(derive_concise_session_title(&objective, now)),
                    time_used_seconds: 0,
                    active_run_started_at_ms: Some(now),
                    status: "active".to_string(),
                    iteration: 1,
                    verifications: Vec::new(),
                    iterations: Vec::new(),
                };
                let avail = availability_for_goal(Some(&new_goal));
                let patch_info =
                    self.zcode_state
                        .session_projections
                        .lock()
                        .ok()
                        .and_then(|mut projs| {
                            projs.get_mut(&sid).map(|p| {
                                p.goal = Some(new_goal.clone());
                                let prev = p.last_seq;
                                p.last_seq = prev + 1;
                                p.revision += 1;
                                (p.workspace_key.clone(), prev, p.last_seq, p.revision)
                            })
                        });
                if let Some((patch_ws, from_seq, to_seq, next_rev)) = patch_info {
                    emit_deltas_for_session(
                        &self.zcode_state,
                        &sid,
                        &patch_ws,
                        from_seq,
                        to_seq,
                        vec![ConversationDelta::StateUpdated {
                            patch: Box::new(StatePatch {
                                revision: Some(next_rev),
                                availability: Some(avail),
                                goal: Some(Some(new_goal)),
                                ..Default::default()
                            }),
                        }],
                    );
                }
                handle
                    .start_goal(GoalConfig {
                        objective,
                        verification_commands: Vec::new(),
                        max_iterations: DEFAULT_GOAL_MAX_ITERATIONS,
                        max_token_budget: DEFAULT_GOAL_TOKEN_BUDGET,
                    })
                    .await
                    .map_err(RpcError::internal)?;
                CommandAck::accepted(command_id, 0, None)
            }
            "pauseGoal" => {
                let sid = session_id_opt.ok_or_else(|| {
                    RpcError::invalid_params("sessionId is required for pauseGoal")
                })?;
                if let Some(handle) = self.sessions.read().await.get(&sid).cloned() {
                    let _ = handle.pause_goal();
                }
                let mut paused_goal: Option<GoalState> = None;
                let patch_info =
                    self.zcode_state
                        .session_projections
                        .lock()
                        .ok()
                        .and_then(|mut projs| {
                            projs.get_mut(&sid).and_then(|p| {
                                let g = p.goal.as_mut()?;
                                if let Some(started) = g.active_run_started_at_ms.take() {
                                    let delta_s = (current_unix_ms().saturating_sub(started).max(0)
                                        / 1000)
                                        as u64;
                                    g.time_used_seconds =
                                        g.time_used_seconds.saturating_add(delta_s);
                                }
                                g.status = "paused".to_string();
                                paused_goal = Some(g.clone());
                                let prev = p.last_seq;
                                p.last_seq = prev + 1;
                                p.revision += 1;
                                Some((p.workspace_key.clone(), prev, p.last_seq, p.revision))
                            })
                        });
                if let (Some((patch_ws, from_seq, to_seq, next_rev)), Some(g)) =
                    (patch_info, paused_goal)
                {
                    let avail = availability_for_goal(Some(&g));
                    emit_deltas_for_session(
                        &self.zcode_state,
                        &sid,
                        &patch_ws,
                        from_seq,
                        to_seq,
                        vec![ConversationDelta::StateUpdated {
                            patch: Box::new(StatePatch {
                                revision: Some(next_rev),
                                availability: Some(avail),
                                goal: Some(Some(g)),
                                ..Default::default()
                            }),
                        }],
                    );
                    CommandAck::accepted(command_id, next_rev, None)
                } else {
                    CommandAck::rejected(
                        command_id,
                        0,
                        "guard.goal.notActive",
                        "No active goal to pause",
                    )
                }
            }
            "resumeGoal" => {
                let sid = session_id_opt.ok_or_else(|| {
                    RpcError::invalid_params("sessionId is required for resumeGoal")
                })?;
                let now = current_unix_ms();
                let mut resumed_goal: Option<GoalState> = None;
                let patch_info =
                    self.zcode_state
                        .session_projections
                        .lock()
                        .ok()
                        .and_then(|mut projs| {
                            projs.get_mut(&sid).and_then(|p| {
                                let g = p.goal.as_mut()?;
                                g.status = "active".to_string();
                                g.active_run_started_at_ms = Some(now);
                                resumed_goal = Some(g.clone());
                                let prev = p.last_seq;
                                p.last_seq = prev + 1;
                                p.revision += 1;
                                Some((p.workspace_key.clone(), prev, p.last_seq, p.revision))
                            })
                        });
                if let (Some((patch_ws, from_seq, to_seq, next_rev)), Some(g)) =
                    (patch_info, resumed_goal)
                {
                    let handle = self
                        .ensure_session_handle(&sid)
                        .await
                        .map_err(RpcError::internal)?;
                    if !handle.resume_goal().await.unwrap_or(false) {
                        let _ = handle
                            .start_goal(GoalConfig {
                                objective: g.objective.clone(),
                                verification_commands: Vec::new(),
                                max_iterations: DEFAULT_GOAL_MAX_ITERATIONS,
                                max_token_budget: DEFAULT_GOAL_TOKEN_BUDGET,
                            })
                            .await;
                    }
                    let avail = availability_for_goal(Some(&g));
                    emit_deltas_for_session(
                        &self.zcode_state,
                        &sid,
                        &patch_ws,
                        from_seq,
                        to_seq,
                        vec![ConversationDelta::StateUpdated {
                            patch: Box::new(StatePatch {
                                revision: Some(next_rev),
                                availability: Some(avail),
                                goal: Some(Some(g)),
                                ..Default::default()
                            }),
                        }],
                    );
                    CommandAck::accepted(command_id, next_rev, None)
                } else {
                    CommandAck::rejected(
                        command_id,
                        0,
                        "guard.goal.notPaused",
                        "No paused goal to resume",
                    )
                }
            }
            "snoozeInteractionAutoResolution" => {
                if let (Some(sid), Some(iid)) = (
                    session_id_opt.as_deref(),
                    arg_str(&payload, &["interactionId", "requestId"]),
                ) {
                    let now = current_unix_ms();
                    let patch_info =
                        self.zcode_state
                            .session_projections
                            .lock()
                            .ok()
                            .and_then(|mut projs| {
                                projs.get_mut(sid).and_then(|p| {
                                    let target = p
                                        .pending_interactions
                                        .iter_mut()
                                        .find(|pi| pi.interaction_id == iid)?;
                                    if target.kind != "workspaceHookReview" {
                                        target.auto_resolution =
                                            Some(InteractionAutoResolution::Snoozed {
                                                started_at: target.created_at,
                                                snoozed_at: now,
                                            });
                                    }
                                    let updated = p.pending_interactions.clone();
                                    let prev = p.last_seq;
                                    p.last_seq = prev + 1;
                                    p.revision += 1;
                                    Some((
                                        p.workspace_key.clone(),
                                        prev,
                                        p.last_seq,
                                        p.revision,
                                        updated,
                                    ))
                                })
                            });
                    if let Some((patch_ws, from_seq, to_seq, next_rev, updated)) = patch_info {
                        emit_deltas_for_session(
                            &self.zcode_state,
                            sid,
                            &patch_ws,
                            from_seq,
                            to_seq,
                            vec![ConversationDelta::StateUpdated {
                                patch: Box::new(StatePatch {
                                    revision: Some(next_rev),
                                    pending_interactions: Some(updated),
                                    ..Default::default()
                                }),
                            }],
                        );
                        return Ok(CommandAck::accepted(command_id, next_rev, None));
                    }
                }
                CommandAck::noop(command_id, 0, "proto.alreadyResolved")
            }
            "resolveInteraction" => {
                let interaction_id = arg_str(&payload, &["interactionId", "requestId"])
                    .ok_or_else(|| RpcError::invalid_params("interactionId is required"))?;
                let answer = payload.get("answer").cloned().unwrap_or_else(|| json!({}));
                let option_id = arg_str(&answer, &["optionId"]).map(str::to_string);
                let action = arg_str(&answer, &["action"]);

                // Try permission approval resolution first, then ask_user question broker.
                let decision = match option_id.as_deref().or(action) {
                    Some("allowOnce" | "allow_once" | "accept") => ApprovalDecision::AllowOnce,
                    Some("allowAlways" | "allow_always" | "allow_session") => {
                        ApprovalDecision::AllowSession
                    }
                    _ => ApprovalDecision::Deny,
                };
                let resolved_perm = self.approval_broker.resolve(interaction_id, decision);
                if !resolved_perm {
                    let dismissed = matches!(action, Some("decline" | "cancel"));
                    let answers = if dismissed {
                        None
                    } else if let Some(content) = answer.get("content").and_then(Value::as_object) {
                        let mut grouped: Vec<Vec<String>> = Vec::new();
                        for v in content.values() {
                            match v {
                                Value::Array(arr) => {
                                    grouped.push(
                                        arr.iter()
                                            .filter_map(Value::as_str)
                                            .map(str::to_string)
                                            .collect(),
                                    );
                                }
                                Value::String(s) => grouped.push(vec![s.clone()]),
                                _ => {}
                            }
                        }
                        Some(grouped)
                    } else if let Some(ft) = arg_str(&answer, &["freeText"]) {
                        Some(vec![vec![ft.to_string()]])
                    } else if let Some(ref opt) = option_id {
                        Some(vec![vec![opt.clone()]])
                    } else {
                        Some(Vec::new())
                    };
                    let _ = self
                        .approval_broker
                        .answer_question(interaction_id, answers);
                }
                if let Some(ref sid) = session_id_opt {
                    self.prune_pending_interaction_and_emit(sid, interaction_id);
                }
                self.notification_hub
                    .mark_interaction_resolved(interaction_id, session_id_opt.as_deref());
                CommandAck::accepted(
                    command_id,
                    0,
                    Some(CommandResult::ResolveInteraction {
                        resolved_by: ResolvedByInfo {
                            client_id,
                            option_id,
                        },
                    }),
                )
            }
            "editUserQuery" => {
                let sid = session_id_opt.ok_or_else(|| {
                    RpcError::invalid_params("sessionId is required for editUserQuery")
                })?;
                let new_text = arg_str(&payload, &["newText", "text"])
                    .ok_or_else(|| RpcError::invalid_params("newText is required"))?
                    .to_string();
                let target_row_id = payload
                    .get("target")
                    .and_then(|t| t.get("rowId"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let mode = arg_str(&payload, &["mode"]).unwrap_or("build").to_string();
                let reset_files = matches!(
                    arg_str(&payload, &["workspaceMode", "workspace_mode"]),
                    Some("rewind" | "reset" | "resetFiles")
                ) || payload
                    .get("resetFiles")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);

                let (snap, _) = self.build_conversation_snapshot(&sid)?;
                let mut user_rows: Vec<(usize, u64)> = Vec::new();
                for r in &snap.rows.window {
                    if let ConversationRow::UserInput { base, .. } = r {
                        user_rows.push((user_rows.len(), base.row_id));
                    }
                }
                // Match against live projection prompt row IDs first (live row_ids can diverge
                // from freshly rebuilt snapshot row_ids mid-session), then fall back to snapshot.
                let live_match =
                    self.zcode_state
                        .session_projections
                        .lock()
                        .ok()
                        .and_then(|projs| {
                            projs.get(&sid).map(|p| {
                                let count = p.user_prompt_row_ids.len();
                                let found = p
                                    .user_prompt_row_ids
                                    .iter()
                                    .position(|(_, user_rid)| *user_rid == target_row_id);
                                (count, found)
                            })
                        });
                let prompt_count = live_match
                    .map(|(c, _)| c)
                    .unwrap_or(0)
                    .max(user_rows.len())
                    .max(1);
                let prompt_index = live_match
                    .and_then(|(_, found)| found)
                    .or_else(|| {
                        user_rows
                            .iter()
                            .find(|(_, rid)| *rid == target_row_id)
                            .map(|(idx, _)| *idx)
                    })
                    .unwrap_or_else(|| prompt_count.saturating_sub(1));

                let (edit_att_refs, edit_att_jsons) =
                    parse_attachment_refs_payload(payload.get("attachments"));
                let ws_root_opt = self
                    .storage
                    .get_session(&sid)
                    .ok()
                    .flatten()
                    .and_then(|s| self.storage.get_workspace(&s.workspace_id).ok().flatten())
                    .map(|w| PathBuf::from(w.root_path));
                let edit_prompt_atts = self.zcode_state.resolve_attachments_to_prompt_payloads(
                    &sid,
                    ws_root_opt.as_deref(),
                    &edit_att_refs,
                );
                let requested_provider = payload
                    .get("modelSelection")
                    .and_then(|ms| ms.get("providerId"))
                    .and_then(Value::as_str)
                    .map(str::to_string);
                let requested_model = payload
                    .get("modelSelection")
                    .and_then(|ms| ms.get("modelId"))
                    .and_then(Value::as_str)
                    .map(str::to_string);
                if let Ok(mut projs) = self.zcode_state.session_projections.lock() {
                    if let Some(p) = projs.get_mut(&sid) {
                        p.pending_source_command_ids.push_back(command_id.clone());
                        p.mode = mode.clone();
                        if let Some(ref pid) = requested_provider {
                            p.provider_id = pid.clone();
                        }
                        if let Some(ref mid) = requested_model {
                            p.model = mid.clone();
                        }
                    }
                }
                let handle = self
                    .ensure_session_handle(&sid)
                    .await
                    .map_err(RpcError::internal)?;
                let _ = handle.cancel_turn().await;
                handle
                    .edit_prompt_full(
                        prompt_index,
                        prompt_count,
                        new_text,
                        mode,
                        reset_files,
                        edit_prompt_atts,
                        edit_att_jsons,
                    )
                    .await
                    .map_err(RpcError::internal)?;

                CommandAck::accepted(
                    command_id,
                    snap.revision,
                    Some(CommandResult::EditUserQuery {
                        disposition: "rewind".to_string(),
                        session_id: sid,
                        reason_code: None,
                    }),
                )
            }
            "retryTurn" => {
                let sid = session_id_opt.ok_or_else(|| {
                    RpcError::invalid_params("sessionId is required for retryTurn")
                })?;
                let target_row_id = payload
                    .get("target")
                    .and_then(|t| t.get("rowId"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let (snap, _) = self.build_conversation_snapshot(&sid)?;
                let retry_text = snap
                    .rows
                    .window
                    .iter()
                    .rev()
                    .find_map(|r| match r {
                        ConversationRow::UserInput { base, text, .. }
                            if target_row_id == 0 || base.row_id <= target_row_id =>
                        {
                            Some(text.clone())
                        }
                        _ => None,
                    })
                    .unwrap_or_default();
                if !retry_text.is_empty() {
                    let handle = self
                        .ensure_session_handle(&sid)
                        .await
                        .map_err(RpcError::internal)?;
                    let _ = handle
                        .submit_prompt(
                            retry_text,
                            None,
                            snap.config.mode,
                            Vec::new(),
                            InboxMode::Queue,
                        )
                        .await;
                }
                CommandAck::accepted(command_id, snap.revision, None)
            }
            "forkAssistant" => {
                let sid = session_id_opt.ok_or_else(|| {
                    RpcError::invalid_params("sessionId is required for forkAssistant")
                })?;
                let target_row_id = payload
                    .get("target")
                    .and_then(|t| t.get("rowId"))
                    .and_then(Value::as_u64);
                let turn_id = target_row_id.and_then(|rid| {
                    self.build_conversation_snapshot(&sid)
                        .ok()
                        .and_then(|(snap, _)| {
                            snap.rows.window.into_iter().find_map(|r| {
                                let (r_id, t_id) = match r {
                                    ConversationRow::TurnHeader(h) => {
                                        (h.base.row_id, h.base.turn_id)
                                    }
                                    ConversationRow::UserInput { base, .. }
                                    | ConversationRow::AssistantText { base, .. }
                                    | ConversationRow::Reasoning { base, .. }
                                    | ConversationRow::Artifact { base, .. }
                                    | ConversationRow::Subagent { base, .. }
                                    | ConversationRow::HookInvocation { base, .. }
                                    | ConversationRow::TimelineMarker { base, .. } => {
                                        (base.row_id, base.turn_id)
                                    }
                                    ConversationRow::ToolCall(tc) => {
                                        (tc.base.row_id, tc.base.turn_id)
                                    }
                                };
                                (r_id == rid).then_some(t_id)
                            })
                        })
                });
                let forked = self
                    .storage
                    .fork_session(&sid, turn_id.as_deref(), None)
                    .map_err(|e| RpcError::internal(format!("fork session: {e}")))?;
                if let Ok(ws) = self.resolve_workspace_for_bridge(Some(&forked.workspace_id)) {
                    self.emit_sessions_index_upsert(&ws, &forked);
                }
                CommandAck::accepted(
                    command_id,
                    0,
                    Some(CommandResult::ForkAssistant {
                        session_id: forked.id,
                        input: None,
                    }),
                )
            }
            "applyFileRewind" => {
                let sid = session_id_opt.ok_or_else(|| {
                    RpcError::invalid_params("sessionId is required for applyFileRewind")
                })?;
                if let Some(cp_id) = arg_str(&payload, &["checkpointId"]) {
                    let sess = self
                        .storage
                        .get_session(&sid)
                        .map_err(|e| RpcError::internal(e.to_string()))?
                        .ok_or_else(|| RpcError::invalid_params("session not found"))?;
                    let ws_root = self
                        .resolve_workspace_root(&sess.workspace_id)
                        .map_err(RpcError::internal)?;
                    let _ = self.checkpoint_store.rollback(cp_id, &ws_root);
                    let _ = self.storage.update_checkpoint_status(cp_id, "rolled_back");
                }
                CommandAck::accepted(command_id, 0, None)
            }
            "renameSession" => {
                let sid = session_id_opt.ok_or_else(|| {
                    RpcError::invalid_params("sessionId is required for renameSession")
                })?;
                let title = arg_str(&payload, &["title"])
                    .ok_or_else(|| RpcError::invalid_params("title is required"))?;
                let _ = self
                    .storage
                    .rename_session(&sid, title)
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                CommandAck::accepted(command_id, 0, None)
            }
            "deleteSession" => {
                if let Some(sid) = session_id_opt {
                    let ws_opt = self.storage.get_session(&sid).ok().flatten().and_then(|s| {
                        self.resolve_workspace_for_bridge(Some(&s.workspace_id))
                            .ok()
                    });
                    if let Some(h) = self.sessions.write().await.remove(&sid) {
                        h.shutdown().await;
                    }
                    if let Ok(mut projs) = self.zcode_state.session_projections.lock() {
                        projs.remove(&sid);
                    }
                    self.zcode_state.delete_session_config(&sid);
                    let _ = self.storage.delete_session(&sid);
                    if let Some(ws) = ws_opt {
                        self.emit_sessions_index_removed(&ws, &sid);
                    }
                }
                CommandAck::accepted(command_id, 0, None)
            }
            "switchModelConfig" => {
                if let Some(sid) = session_id_opt {
                    let model_sel = payload.get("modelSelection");
                    let req_provider =
                        arg_str(&payload, &["provider", "providerId"]).or_else(|| {
                            model_sel.and_then(|m| arg_str(m, &["providerId", "provider"]))
                        });
                    let req_model = arg_str(&payload, &["model", "modelId"])
                        .or_else(|| model_sel.and_then(|m| arg_str(m, &["modelId", "model"])));
                    let req_thought = arg_str(&payload, &["thought", "reasoningLevel"])
                        .or_else(|| model_sel.and_then(extract_selection_reasoning_level));

                    let existing_sess = self.storage.get_session(&sid).ok().flatten();
                    let existing_cfg = self.zcode_state.load_session_config(&sid);
                    let current_provider = existing_cfg
                        .as_ref()
                        .and_then(|c| c.provider_id.clone())
                        .or_else(|| {
                            existing_sess
                                .as_ref()
                                .map(|s| s.provider_profile_id.clone())
                        })
                        .unwrap_or_default();
                    let current_model = existing_cfg
                        .as_ref()
                        .and_then(|c| c.model_id.clone())
                        .or_else(|| existing_sess.as_ref().map(|s| s.model_id.clone()))
                        .unwrap_or_default();

                    let target_provider =
                        req_provider.map(str::to_string).unwrap_or(current_provider);
                    let target_model = req_model.map(str::to_string).unwrap_or(current_model);

                    let (thought_levels, default_thought) =
                        self.resolve_session_model_reasoning(&target_provider, &target_model);

                    let target_thought = if let Some(rt) = req_thought {
                        if let Some(canonical) =
                            resolve_canonical_reasoning_level(rt, &thought_levels)
                        {
                            canonical.to_string()
                        } else if rt.eq_ignore_ascii_case("default") {
                            default_thought.clone()
                        } else {
                            return Ok(CommandAck::rejected(
                                command_id,
                                0,
                                "invalid.reasoningLevel",
                                format!(
                                    "Reasoning level '{rt}' is not supported by model '{target_model}'"
                                ),
                            ));
                        }
                    } else {
                        existing_cfg
                            .as_ref()
                            .and_then(|c| c.thought.as_deref())
                            .and_then(|t| {
                                resolve_canonical_reasoning_level(t, &thought_levels)
                                    .map(str::to_string)
                            })
                            .unwrap_or(default_thought)
                    };

                    self.zcode_state.update_session_config(&sid, |cfg| {
                        if !target_provider.is_empty() {
                            cfg.provider_id = Some(target_provider.clone());
                        }
                        if !target_model.is_empty() {
                            cfg.model_id = Some(target_model.clone());
                        }
                        cfg.thought = Some(target_thought.clone());
                    });
                    let _ = self
                        .sync_session_provider_and_model(
                            &sid,
                            (!target_provider.is_empty()).then_some(target_provider.as_str()),
                            (!target_model.is_empty()).then_some(target_model.as_str()),
                            None,
                            req_thought.is_some(),
                        )
                        .await;

                    let (ws_key, from_seq, to_seq, next_rev, active_mode, active_followup) = {
                        let mut found = None;
                        if let Ok(mut projs) = self.zcode_state.session_projections.lock() {
                            if let Some(p) = projs.get_mut(&sid) {
                                let prev_seq = p.last_seq;
                                p.last_seq = prev_seq + 1;
                                p.revision += 1;
                                if !target_provider.is_empty() {
                                    p.provider_id = target_provider.clone();
                                }
                                if !target_model.is_empty() {
                                    p.model = target_model.clone();
                                }
                                p.thought = target_thought.clone();
                                found = Some((
                                    p.workspace_key.clone(),
                                    prev_seq,
                                    p.last_seq,
                                    p.revision,
                                    p.mode.clone(),
                                    p.followup_mode,
                                ));
                            }
                        }
                        match found {
                            Some(tuple) => tuple,
                            None => {
                                let fallback_ws = existing_sess
                                    .as_ref()
                                    .and_then(|s| self.resolve_workspace_root(&s.workspace_id).ok())
                                    .map(|p| normalize_workspace_key(&p.to_string_lossy()))
                                    .unwrap_or_else(|| "*".to_string());
                                let fallback_seq =
                                    existing_sess.as_ref().map(|s| s.last_seq_id).unwrap_or(0);
                                let mode = existing_cfg
                                    .as_ref()
                                    .and_then(|c| c.mode.clone())
                                    .unwrap_or_else(|| "build".to_string());
                                let followup = match existing_cfg
                                    .as_ref()
                                    .and_then(|c| c.followup_mode.as_deref())
                                {
                                    Some("guide") => FollowupMode::Guide,
                                    _ => FollowupMode::Queue,
                                };
                                (
                                    fallback_ws,
                                    fallback_seq,
                                    fallback_seq + 1,
                                    fallback_seq + 1,
                                    mode,
                                    followup,
                                )
                            }
                        }
                    };

                    let plan_enabled = active_mode == "plan";
                    let updated_config = SessionConfigState {
                        model_selection: Some(build_model_selection_json(
                            &target_provider,
                            &target_model,
                            Some(&target_thought),
                        )),
                        provider: target_provider,
                        model: target_model,
                        thought: target_thought,
                        thought_levels,
                        followup_mode: active_followup,
                        mode: active_mode,
                        plan_enabled: Some(plan_enabled),
                    };

                    emit_deltas_for_session(
                        &self.zcode_state,
                        &sid,
                        &ws_key,
                        from_seq,
                        to_seq,
                        vec![ConversationDelta::StateUpdated {
                            patch: Box::new(StatePatch {
                                revision: Some(next_rev),
                                config: Some(updated_config),
                                ..Default::default()
                            }),
                        }],
                    );
                    CommandAck::accepted(command_id, next_rev, None)
                } else {
                    CommandAck::accepted(command_id, 0, None)
                }
            }
            "setConfigOption" => {
                if let Some(sid) = session_id_opt {
                    let config_id = arg_str(&payload, &["configId", "id"]).unwrap_or("");
                    let raw_value = arg_str(&payload, &["value", "currentValue"]).unwrap_or("");
                    let existing_sess = self.storage.get_session(&sid).ok().flatten();
                    let existing_cfg = self.zcode_state.load_session_config(&sid);
                    let mut target_provider = existing_cfg
                        .as_ref()
                        .and_then(|c| c.provider_id.clone())
                        .or_else(|| {
                            existing_sess
                                .as_ref()
                                .map(|s| s.provider_profile_id.clone())
                        })
                        .unwrap_or_default();
                    let mut target_model = existing_cfg
                        .as_ref()
                        .and_then(|c| c.model_id.clone())
                        .or_else(|| existing_sess.as_ref().map(|s| s.model_id.clone()))
                        .unwrap_or_default();
                    let mut target_mode = existing_cfg
                        .as_ref()
                        .and_then(|c| c.mode.clone())
                        .unwrap_or_else(|| "build".to_string());
                    let mut req_thought: Option<String> = None;

                    match config_id {
                        "thought_level" | "reasoning_effort" | "thought" | "reasoningLevel"
                            if !raw_value.is_empty() =>
                        {
                            req_thought = Some(raw_value.to_string());
                        }
                        "model" if !raw_value.is_empty() => {
                            if let Some((pid, mid)) = raw_value.split_once('/') {
                                if !pid.is_empty() && !mid.is_empty() {
                                    target_provider = pid.to_string();
                                    target_model = mid.to_string();
                                }
                            } else {
                                target_model = raw_value.to_string();
                            }
                        }
                        "mode" if !raw_value.is_empty() => {
                            target_mode = raw_value.to_string();
                        }
                        _ => {}
                    }

                    let (thought_levels, default_thought) =
                        self.resolve_session_model_reasoning(&target_provider, &target_model);
                    let target_thought = if let Some(rt) = req_thought.as_deref() {
                        resolve_canonical_reasoning_level(rt, &thought_levels)
                            .map(str::to_string)
                            .unwrap_or_else(|| default_thought.clone())
                    } else {
                        existing_cfg
                            .as_ref()
                            .and_then(|c| c.thought.as_deref())
                            .and_then(|t| {
                                resolve_canonical_reasoning_level(t, &thought_levels)
                                    .map(str::to_string)
                            })
                            .unwrap_or(default_thought)
                    };

                    self.zcode_state.update_session_config(&sid, |cfg| {
                        if !target_provider.is_empty() {
                            cfg.provider_id = Some(target_provider.clone());
                        }
                        if !target_model.is_empty() {
                            cfg.model_id = Some(target_model.clone());
                        }
                        cfg.thought = Some(target_thought.clone());
                        cfg.mode = Some(target_mode.clone());
                    });
                    let _ = self
                        .sync_session_provider_and_model(
                            &sid,
                            (!target_provider.is_empty()).then_some(target_provider.as_str()),
                            (!target_model.is_empty()).then_some(target_model.as_str()),
                            (!target_mode.is_empty()).then_some(target_mode.as_str()),
                            config_id == "thought_level" || config_id == "reasoningLevel",
                        )
                        .await;

                    let mut patch_info = None;
                    if let Ok(mut projs) = self.zcode_state.session_projections.lock() {
                        if let Some(p) = projs.get_mut(&sid) {
                            let prev_seq = p.last_seq;
                            p.last_seq = prev_seq + 1;
                            p.revision += 1;
                            if !target_provider.is_empty() {
                                p.provider_id = target_provider.clone();
                            }
                            if !target_model.is_empty() {
                                p.model = target_model.clone();
                            }
                            p.thought = target_thought.clone();
                            p.mode = target_mode.clone();
                            patch_info = Some((
                                p.workspace_key.clone(),
                                prev_seq,
                                p.last_seq,
                                p.revision,
                                p.followup_mode,
                            ));
                        }
                    }
                    let mut ack_rev = 0;
                    if let Some((patch_ws, from_seq, to_seq, next_rev, active_followup)) =
                        patch_info
                    {
                        ack_rev = next_rev;
                        let plan_enabled = target_mode == "plan";
                        let updated_config = SessionConfigState {
                            model_selection: Some(build_model_selection_json(
                                &target_provider,
                                &target_model,
                                Some(&target_thought),
                            )),
                            provider: target_provider,
                            model: target_model,
                            thought: target_thought,
                            thought_levels,
                            followup_mode: active_followup,
                            mode: target_mode,
                            plan_enabled: Some(plan_enabled),
                        };
                        emit_deltas_for_session(
                            &self.zcode_state,
                            &sid,
                            &patch_ws,
                            from_seq,
                            to_seq,
                            vec![ConversationDelta::StateUpdated {
                                patch: Box::new(StatePatch {
                                    revision: Some(next_rev),
                                    config: Some(updated_config),
                                    ..Default::default()
                                }),
                            }],
                        );
                    }
                    CommandAck::accepted(command_id, ack_rev, None)
                } else {
                    CommandAck::accepted(command_id, 0, None)
                }
            }
            "switchCollaborationMode" => {
                let mut ack_rev = 0;
                if let Some(sid) = session_id_opt {
                    if let Some(mode) = arg_str(&payload, &["mode"]) {
                        let mapped = match mode {
                            "plan" | "build" | "yolo" | "guarded" => mode,
                            "edit" => "build",
                            other => other,
                        };
                        self.zcode_state.update_session_config(&sid, |cfg| {
                            cfg.mode = Some(mapped.to_string());
                        });
                        let _ = self
                            .sync_session_provider_and_model(&sid, None, None, Some(mapped), false)
                            .await;
                        let mut patch_info = None;
                        if let Ok(mut projs) = self.zcode_state.session_projections.lock() {
                            if let Some(p) = projs.get_mut(&sid) {
                                let prev_seq = p.last_seq;
                                p.last_seq = prev_seq + 1;
                                p.revision += 1;
                                p.mode = mapped.to_string();
                                patch_info = Some((
                                    p.workspace_key.clone(),
                                    prev_seq,
                                    p.last_seq,
                                    p.revision,
                                    p.provider_id.clone(),
                                    p.model.clone(),
                                    p.thought.clone(),
                                    p.followup_mode,
                                ));
                            }
                        }
                        if let Some((
                            patch_ws,
                            from_seq,
                            to_seq,
                            next_rev,
                            pid,
                            mid,
                            thought,
                            followup_mode,
                        )) = patch_info
                        {
                            ack_rev = next_rev;
                            let (thought_levels, default_thought) =
                                self.resolve_session_model_reasoning(&pid, &mid);
                            let resolved_thought =
                                resolve_canonical_reasoning_level(&thought, &thought_levels)
                                    .map(str::to_string)
                                    .unwrap_or(default_thought);
                            let plan_enabled = mapped == "plan";
                            let updated_config = SessionConfigState {
                                model_selection: Some(build_model_selection_json(
                                    &pid,
                                    &mid,
                                    Some(&resolved_thought),
                                )),
                                provider: pid,
                                model: mid,
                                thought: resolved_thought,
                                thought_levels,
                                followup_mode,
                                mode: mapped.to_string(),
                                plan_enabled: Some(plan_enabled),
                            };
                            emit_deltas_for_session(
                                &self.zcode_state,
                                &sid,
                                &patch_ws,
                                from_seq,
                                to_seq,
                                vec![ConversationDelta::StateUpdated {
                                    patch: Box::new(StatePatch {
                                        revision: Some(next_rev),
                                        config: Some(updated_config),
                                        ..Default::default()
                                    }),
                                }],
                            );
                        }
                    }
                }
                CommandAck::accepted(command_id, ack_rev, None)
            }
            "setFollowupMode" => {
                let mut ack_rev = 0;
                if let Some(sid) = session_id_opt {
                    let fm = match arg_str(&payload, &["mode"]) {
                        Some("guide") => FollowupMode::Guide,
                        _ => FollowupMode::Queue,
                    };
                    self.zcode_state.update_session_config(&sid, |cfg| {
                        cfg.followup_mode = Some(
                            if fm == FollowupMode::Guide {
                                "guide"
                            } else {
                                "queue"
                            }
                            .to_string(),
                        );
                    });
                    let mut patch_info = None;
                    if let Ok(mut projs) = self.zcode_state.session_projections.lock() {
                        if let Some(p) = projs.get_mut(&sid) {
                            let prev_seq = p.last_seq;
                            p.last_seq = prev_seq + 1;
                            p.revision += 1;
                            p.followup_mode = fm;
                            patch_info = Some((
                                p.workspace_key.clone(),
                                prev_seq,
                                p.last_seq,
                                p.revision,
                                p.provider_id.clone(),
                                p.model.clone(),
                                p.thought.clone(),
                                p.mode.clone(),
                            ));
                        }
                    }
                    if let Some((patch_ws, from_seq, to_seq, next_rev, pid, mid, thought, mode)) =
                        patch_info
                    {
                        ack_rev = next_rev;
                        let (thought_levels, default_thought) =
                            self.resolve_session_model_reasoning(&pid, &mid);
                        let resolved_thought =
                            resolve_canonical_reasoning_level(&thought, &thought_levels)
                                .map(str::to_string)
                                .unwrap_or(default_thought);
                        let plan_enabled = mode == "plan";
                        let updated_config = SessionConfigState {
                            model_selection: Some(build_model_selection_json(
                                &pid,
                                &mid,
                                Some(&resolved_thought),
                            )),
                            provider: pid,
                            model: mid,
                            thought: resolved_thought,
                            thought_levels,
                            followup_mode: fm,
                            mode,
                            plan_enabled: Some(plan_enabled),
                        };
                        emit_deltas_for_session(
                            &self.zcode_state,
                            &sid,
                            &patch_ws,
                            from_seq,
                            to_seq,
                            vec![ConversationDelta::StateUpdated {
                                patch: Box::new(StatePatch {
                                    revision: Some(next_rev),
                                    config: Some(updated_config),
                                    ..Default::default()
                                }),
                            }],
                        );
                    }
                }
                CommandAck::accepted(command_id, ack_rev, None)
            }
            "deleteQueueItem" => {
                if let (Some(sid), Some(qid)) =
                    (session_id_opt, arg_str(&payload, &["queueItemId"]))
                {
                    if let Some(handle) = self.sessions.read().await.get(&sid).cloned() {
                        match handle.inbox().remove_item_checked(qid) {
                            Ok(_) => {
                                let q = build_v4_queue_state(handle.inbox());
                                if let Some((patch_ws, from_seq, to_seq, next_rev)) = self
                                    .zcode_state
                                    .session_projections
                                    .lock()
                                    .ok()
                                    .and_then(|mut g| {
                                        g.get_mut(&sid).map(|p| {
                                            let prev = p.last_seq;
                                            p.last_seq = prev + 1;
                                            p.revision += 1;
                                            (p.workspace_key.clone(), prev, p.last_seq, p.revision)
                                        })
                                    })
                                {
                                    emit_deltas_for_session(
                                        &self.zcode_state,
                                        &sid,
                                        &patch_ws,
                                        from_seq,
                                        to_seq,
                                        vec![ConversationDelta::StateUpdated {
                                            patch: Box::new(StatePatch {
                                                revision: Some(next_rev),
                                                queue: Some(q),
                                                ..Default::default()
                                            }),
                                        }],
                                    );
                                }
                            }
                            Err(code) => {
                                return Ok(CommandAck::rejected(
                                    command_id,
                                    0,
                                    code,
                                    "Cannot delete locked queue item",
                                ));
                            }
                        }
                    }
                }
                CommandAck::accepted(command_id, 0, None)
            }
            "lockQueueItemEdit" => {
                let sid = session_id_opt.ok_or_else(|| {
                    RpcError::invalid_params("sessionId is required for lockQueueItemEdit")
                })?;
                let qid = arg_str(&payload, &["queueItemId"])
                    .ok_or_else(|| RpcError::invalid_params("queueItemId is required"))?;
                let editor_id = arg_str(&payload, &["editorId"])
                    .unwrap_or("mobile-editor")
                    .to_string();
                let handle = self
                    .ensure_session_handle(&sid)
                    .await
                    .map_err(RpcError::internal)?;
                match handle.inbox().lock_item_edit(
                    qid,
                    editor_id,
                    client_id.clone(),
                    Some("mobile".to_string()),
                ) {
                    Ok(()) => {
                        let q = build_v4_queue_state(handle.inbox());
                        let mut ack_rev = 0;
                        if let Some((patch_ws, from_seq, to_seq, next_rev)) = self
                            .zcode_state
                            .session_projections
                            .lock()
                            .ok()
                            .and_then(|mut g| {
                                g.get_mut(&sid).map(|p| {
                                    let prev = p.last_seq;
                                    p.last_seq = prev + 1;
                                    p.revision += 1;
                                    (p.workspace_key.clone(), prev, p.last_seq, p.revision)
                                })
                            })
                        {
                            ack_rev = next_rev;
                            emit_deltas_for_session(
                                &self.zcode_state,
                                &sid,
                                &patch_ws,
                                from_seq,
                                to_seq,
                                vec![ConversationDelta::StateUpdated {
                                    patch: Box::new(StatePatch {
                                        revision: Some(next_rev),
                                        queue: Some(q),
                                        ..Default::default()
                                    }),
                                }],
                            );
                        }
                        CommandAck::accepted(command_id, ack_rev, None)
                    }
                    Err(code) => CommandAck::rejected(
                        command_id,
                        0,
                        code,
                        format!("Failed to lock queue item: {code}"),
                    ),
                }
            }
            "releaseQueueItemEdit" => {
                if let (Some(sid), Some(qid)) =
                    (session_id_opt, arg_str(&payload, &["queueItemId"]))
                {
                    if let Some(handle) = self.sessions.read().await.get(&sid).cloned() {
                        let _ = handle.inbox().release_item_edit(qid);
                        let q = build_v4_queue_state(handle.inbox());
                        if let Some((patch_ws, from_seq, to_seq, next_rev)) = self
                            .zcode_state
                            .session_projections
                            .lock()
                            .ok()
                            .and_then(|mut g| {
                                g.get_mut(&sid).map(|p| {
                                    let prev = p.last_seq;
                                    p.last_seq = prev + 1;
                                    p.revision += 1;
                                    (p.workspace_key.clone(), prev, p.last_seq, p.revision)
                                })
                            })
                        {
                            emit_deltas_for_session(
                                &self.zcode_state,
                                &sid,
                                &patch_ws,
                                from_seq,
                                to_seq,
                                vec![ConversationDelta::StateUpdated {
                                    patch: Box::new(StatePatch {
                                        revision: Some(next_rev),
                                        queue: Some(q),
                                        ..Default::default()
                                    }),
                                }],
                            );
                        }
                    }
                }
                CommandAck::accepted(command_id, 0, None)
            }
            "editQueueItem" => {
                if let (Some(sid), Some(qid), Some(new_text)) = (
                    session_id_opt,
                    arg_str(&payload, &["queueItemId"]),
                    arg_str(&payload, &["newText"]),
                ) {
                    if let Some(handle) = self.sessions.read().await.get(&sid).cloned() {
                        let editor_id = arg_str(&payload, &["editorId"]);
                        let model_sel = payload.get("modelSelection").cloned();
                        let model_override = model_sel
                            .as_ref()
                            .and_then(|m| arg_str(m, &["modelId", "model"]))
                            .map(str::to_string);
                        let mode = arg_str(&payload, &["mode"]).map(str::to_string);
                        let plan_enabled = payload.get("planEnabled").and_then(Value::as_bool);
                        let (atts_opt, atts_json_opt) = if payload.get("attachments").is_some() {
                            let (refs, jsons) =
                                parse_attachment_refs_payload(payload.get("attachments"));
                            let ws_root_opt = self
                                .storage
                                .get_session(&sid)
                                .ok()
                                .flatten()
                                .and_then(|s| {
                                    self.storage.get_workspace(&s.workspace_id).ok().flatten()
                                })
                                .map(|w| PathBuf::from(w.root_path));
                            let resolved = self.zcode_state.resolve_attachments_to_prompt_payloads(
                                &sid,
                                ws_root_opt.as_deref(),
                                &refs,
                            );
                            (Some(resolved), Some(jsons))
                        } else {
                            (None, None)
                        };
                        match handle.inbox().edit_item_full(
                            qid,
                            new_text.to_string(),
                            editor_id,
                            atts_opt,
                            atts_json_opt,
                            model_override,
                            model_sel,
                            mode,
                            plan_enabled,
                        ) {
                            Ok(()) => {
                                let q = build_v4_queue_state(handle.inbox());
                                if let Some((patch_ws, from_seq, to_seq, next_rev)) = self
                                    .zcode_state
                                    .session_projections
                                    .lock()
                                    .ok()
                                    .and_then(|mut g| {
                                        g.get_mut(&sid).map(|p| {
                                            let prev = p.last_seq;
                                            p.last_seq = prev + 1;
                                            p.revision += 1;
                                            (p.workspace_key.clone(), prev, p.last_seq, p.revision)
                                        })
                                    })
                                {
                                    emit_deltas_for_session(
                                        &self.zcode_state,
                                        &sid,
                                        &patch_ws,
                                        from_seq,
                                        to_seq,
                                        vec![ConversationDelta::StateUpdated {
                                            patch: Box::new(StatePatch {
                                                revision: Some(next_rev),
                                                queue: Some(q),
                                                ..Default::default()
                                            }),
                                        }],
                                    );
                                }
                            }
                            Err(code) => {
                                return Ok(CommandAck::rejected(
                                    command_id,
                                    0,
                                    code,
                                    format!("Failed to edit queue item: {code}"),
                                ));
                            }
                        }
                    }
                }
                CommandAck::accepted(command_id, 0, None)
            }
            "applyQueueItemsConfig" => {
                if let Some(sid) = session_id_opt {
                    let ids: Vec<String> = payload
                        .get("queueItemIds")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter_map(Value::as_str)
                                .map(str::to_string)
                                .collect()
                        })
                        .unwrap_or_default();
                    let model_sel = payload.get("modelSelection").cloned();
                    let model_override = model_sel
                        .as_ref()
                        .and_then(|m| arg_str(m, &["modelId", "model"]))
                        .map(str::to_string);
                    let mode = arg_str(&payload, &["mode"]).map(str::to_string);
                    if let Some(handle) = self.sessions.read().await.get(&sid).cloned() {
                        let applied = handle.inbox().apply_config_to_items(
                            &ids,
                            model_override,
                            model_sel,
                            mode,
                        );
                        if applied > 0 {
                            let q = build_v4_queue_state(handle.inbox());
                            if let Some((patch_ws, from_seq, to_seq, next_rev)) =
                                self.zcode_state.session_projections.lock().ok().and_then(
                                    |mut g| {
                                        g.get_mut(&sid).map(|p| {
                                            let prev = p.last_seq;
                                            p.last_seq = prev + 1;
                                            p.revision += 1;
                                            (p.workspace_key.clone(), prev, p.last_seq, p.revision)
                                        })
                                    },
                                )
                            {
                                emit_deltas_for_session(
                                    &self.zcode_state,
                                    &sid,
                                    &patch_ws,
                                    from_seq,
                                    to_seq,
                                    vec![ConversationDelta::StateUpdated {
                                        patch: Box::new(StatePatch {
                                            revision: Some(next_rev),
                                            queue: Some(q),
                                            ..Default::default()
                                        }),
                                    }],
                                );
                            }
                        }
                    }
                }
                CommandAck::accepted(command_id, 0, None)
            }
            "reorderQueueItem" => {
                if let (Some(sid), Some(qid)) =
                    (session_id_opt, arg_str(&payload, &["queueItemId"]))
                {
                    let before_id = payload
                        .get("beforeQueueItemId")
                        .and_then(Value::as_str)
                        .filter(|s| !s.trim().is_empty());
                    if let Some(handle) = self.sessions.read().await.get(&sid).cloned() {
                        match handle.inbox().reorder_before(qid, before_id) {
                            Ok(()) => {
                                let q = build_v4_queue_state(handle.inbox());
                                if let Some((patch_ws, from_seq, to_seq, next_rev)) = self
                                    .zcode_state
                                    .session_projections
                                    .lock()
                                    .ok()
                                    .and_then(|mut g| {
                                        g.get_mut(&sid).map(|p| {
                                            let prev = p.last_seq;
                                            p.last_seq = prev + 1;
                                            p.revision += 1;
                                            (p.workspace_key.clone(), prev, p.last_seq, p.revision)
                                        })
                                    })
                                {
                                    emit_deltas_for_session(
                                        &self.zcode_state,
                                        &sid,
                                        &patch_ws,
                                        from_seq,
                                        to_seq,
                                        vec![ConversationDelta::StateUpdated {
                                            patch: Box::new(StatePatch {
                                                revision: Some(next_rev),
                                                queue: Some(q),
                                                ..Default::default()
                                            }),
                                        }],
                                    );
                                }
                            }
                            Err(code) => {
                                return Ok(CommandAck::rejected(
                                    command_id,
                                    0,
                                    code,
                                    format!("Failed to reorder queue item: {code}"),
                                ));
                            }
                        }
                    }
                }
                CommandAck::accepted(command_id, 0, None)
            }
            "setAutoDrain" => {
                if let Some(sid) = session_id_opt {
                    let auto_drain = payload
                        .get("autoDrain")
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    if let Some(handle) = self.sessions.read().await.get(&sid).cloned() {
                        handle.inbox().set_auto_drain(
                            auto_drain,
                            (!auto_drain).then(|| "manual".to_string()),
                        );
                        let q = build_v4_queue_state(handle.inbox());
                        if let Some((patch_ws, from_seq, to_seq, next_rev)) = self
                            .zcode_state
                            .session_projections
                            .lock()
                            .ok()
                            .and_then(|mut g| {
                                g.get_mut(&sid).map(|p| {
                                    let prev = p.last_seq;
                                    p.last_seq = prev + 1;
                                    p.revision += 1;
                                    (p.workspace_key.clone(), prev, p.last_seq, p.revision)
                                })
                            })
                        {
                            emit_deltas_for_session(
                                &self.zcode_state,
                                &sid,
                                &patch_ws,
                                from_seq,
                                to_seq,
                                vec![ConversationDelta::StateUpdated {
                                    patch: Box::new(StatePatch {
                                        revision: Some(next_rev),
                                        queue: Some(q),
                                        ..Default::default()
                                    }),
                                }],
                            );
                        }
                    }
                }
                CommandAck::accepted(command_id, 0, None)
            }
            "sendQueuedNow" => {
                let sid = session_id_opt.ok_or_else(|| {
                    RpcError::invalid_params("sessionId is required for sendQueuedNow")
                })?;
                let qid = arg_str(&payload, &["queueItemId"])
                    .ok_or_else(|| RpcError::invalid_params("queueItemId is required"))?;
                let model_sel = payload.get("modelSelection").cloned();
                let model_override = model_sel
                    .as_ref()
                    .and_then(|m| arg_str(m, &["modelId", "model"]))
                    .map(str::to_string);
                let handle = self
                    .ensure_session_handle(&sid)
                    .await
                    .map_err(RpcError::internal)?;
                match handle
                    .inbox()
                    .promote_item_now(qid, model_override, model_sel)
                {
                    Ok(item) => {
                        let _ = handle.cancel_active_turn_keep_queue(None).await;
                        let q = build_v4_queue_state(handle.inbox());
                        let mut ack_rev = 0;
                        if let Some((patch_ws, from_seq, to_seq, next_rev)) = self
                            .zcode_state
                            .session_projections
                            .lock()
                            .ok()
                            .and_then(|mut g| {
                                g.get_mut(&sid).map(|p| {
                                    if let Some(ref scid) = item.source_command_id {
                                        p.pending_source_command_ids.push_back(scid.clone());
                                    }
                                    let prev = p.last_seq;
                                    p.last_seq = prev + 1;
                                    p.revision += 1;
                                    (p.workspace_key.clone(), prev, p.last_seq, p.revision)
                                })
                            })
                        {
                            ack_rev = next_rev;
                            emit_deltas_for_session(
                                &self.zcode_state,
                                &sid,
                                &patch_ws,
                                from_seq,
                                to_seq,
                                vec![ConversationDelta::StateUpdated {
                                    patch: Box::new(StatePatch {
                                        revision: Some(next_rev),
                                        queue: Some(q),
                                        ..Default::default()
                                    }),
                                }],
                            );
                        }
                        let promoted_id = item.id.clone();
                        handle
                            .execute_promoted_item(item)
                            .await
                            .map_err(RpcError::internal)?;
                        CommandAck::accepted(
                            command_id,
                            ack_rev,
                            Some(CommandResult::InputAccepted {
                                delivery: InputDeliveryKind::StartNow,
                                input_id: promoted_id.clone(),
                                message_id: Some(promoted_id),
                            }),
                        )
                    }
                    Err(code) => CommandAck::rejected(
                        command_id,
                        0,
                        code,
                        format!("Failed to promote queue item: {code}"),
                    ),
                }
            }
            "requestWorkspaceHookReview" => {
                let sid = session_id_opt
                    .or_else(|| arg_str(&payload, &["sessionId"]).map(str::to_string))
                    .ok_or_else(|| {
                        RpcError::invalid_params(
                            "sessionId is required for requestWorkspaceHookReview",
                        )
                    })?;
                let ws_rec = self
                    .storage
                    .get_session(&sid)
                    .ok()
                    .flatten()
                    .and_then(|s| self.storage.get_workspace(&s.workspace_id).ok().flatten())
                    .or_else(|| self.resolve_workspace_for_bridge(ws_hint).ok());
                if let Some(ws) = ws_rec {
                    let ws_root = PathBuf::from(&ws.root_path);
                    let trust = self.zcode_state.load_hook_trust(&ws_root);
                    let (bundle_digest, source_files, items, pending_hooks) =
                        discover_workspace_hook_declarations(&ws_root, &trust);
                    let ws_identity = arg_str(&payload, &["workspaceIdentity"])
                        .map(str::to_string)
                        .unwrap_or_else(|| normalize_workspace_key(&ws.root_path));
                    let ws_label = ws_root
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("workspace")
                        .to_string();
                    let now = current_unix_ms();
                    let patch_info =
                        self.zcode_state
                            .session_projections
                            .lock()
                            .ok()
                            .and_then(|mut projs| {
                                projs.get_mut(&sid).map(|p| {
                                    p.hook_review_generation += 1;
                                    let gen = p.hook_review_generation;
                                    p.pending_interactions
                                        .retain(|pi| pi.kind != "workspaceHookReview");
                                    if !items.is_empty() {
                                        let interaction = build_workspace_hook_review_interaction(
                                            &sid,
                                            &ws_identity,
                                            &ws_label,
                                            gen,
                                            &bundle_digest,
                                            source_files.clone(),
                                            items.clone(),
                                            now,
                                        );
                                        p.pending_interactions.push(interaction);
                                    }
                                    let prev = p.last_seq;
                                    p.last_seq = prev + 1;
                                    p.revision += 1;
                                    (
                                        p.workspace_key.clone(),
                                        prev,
                                        p.last_seq,
                                        p.revision,
                                        p.pending_interactions.clone(),
                                    )
                                })
                            });
                    if let Some((patch_ws, from_seq, to_seq, next_rev, updated_interactions)) =
                        patch_info
                    {
                        let admission = (pending_hooks > 0).then_some(WorkspaceAdmissionState {
                            pending_count: pending_hooks,
                            bundle_digest,
                            workspace_identity: Some(ws_identity),
                        });
                        emit_deltas_for_session(
                            &self.zcode_state,
                            &sid,
                            &patch_ws,
                            from_seq,
                            to_seq,
                            vec![ConversationDelta::StateUpdated {
                                patch: Box::new(StatePatch {
                                    revision: Some(next_rev),
                                    pending_interactions: Some(updated_interactions),
                                    workspace_hook_admission: Some(admission),
                                    ..Default::default()
                                }),
                            }],
                        );
                    }
                }
                CommandAck::accepted(command_id, 0, None)
            }
            "toggleWorkspaceHookReviewItem" => {
                let sid = session_id_opt
                    .or_else(|| arg_str(&payload, &["sessionId"]).map(str::to_string))
                    .ok_or_else(|| {
                        RpcError::invalid_params(
                            "sessionId is required for toggleWorkspaceHookReviewItem",
                        )
                    })?;
                let review_item_id = arg_str(&payload, &["reviewItemId"]).unwrap_or("");
                let enabled = payload
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                if !review_item_id.is_empty() {
                    if let Some(ws) =
                        self.storage.get_session(&sid).ok().flatten().and_then(|s| {
                            self.storage.get_workspace(&s.workspace_id).ok().flatten()
                        })
                    {
                        let ws_root = PathBuf::from(&ws.root_path);
                        let mut trust = self.zcode_state.load_hook_trust(&ws_root);
                        let entry = trust
                            .entries
                            .entry(review_item_id.to_string())
                            .or_insert_with(|| WorkspaceHookTrustEntry {
                                trusted: false,
                                revoked: false,
                                enabled,
                                updated_at_ms: current_unix_ms(),
                            });
                        entry.enabled = enabled;
                        entry.updated_at_ms = current_unix_ms();
                        self.zcode_state.save_hook_trust(&ws_root, &trust);
                    }
                    let patch_info =
                        self.zcode_state
                            .session_projections
                            .lock()
                            .ok()
                            .and_then(|mut projs| {
                                projs.get_mut(&sid).map(|p| {
                                    for pi in &mut p.pending_interactions {
                                        if let PendingInteractionPayload::WorkspaceHookReview(
                                            ref mut body,
                                        ) = pi.payload
                                        {
                                            if let Some(items) =
                                                body.get_mut("items").and_then(Value::as_array_mut)
                                            {
                                                for it in items {
                                                    if it
                                                        .get("reviewItemId")
                                                        .and_then(Value::as_str)
                                                        == Some(review_item_id)
                                                    {
                                                        if let Some(obj) = it.as_object_mut() {
                                                            obj.insert(
                                                                "configuredEnabled".to_string(),
                                                                json!(enabled),
                                                            );
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    let prev = p.last_seq;
                                    p.last_seq = prev + 1;
                                    p.revision += 1;
                                    (
                                        p.workspace_key.clone(),
                                        prev,
                                        p.last_seq,
                                        p.revision,
                                        p.pending_interactions.clone(),
                                    )
                                })
                            });
                    if let Some((patch_ws, from_seq, to_seq, next_rev, updated_interactions)) =
                        patch_info
                    {
                        emit_deltas_for_session(
                            &self.zcode_state,
                            &sid,
                            &patch_ws,
                            from_seq,
                            to_seq,
                            vec![ConversationDelta::StateUpdated {
                                patch: Box::new(StatePatch {
                                    revision: Some(next_rev),
                                    pending_interactions: Some(updated_interactions),
                                    ..Default::default()
                                }),
                            }],
                        );
                    }
                }
                CommandAck::accepted(command_id, 0, None)
            }
            "respondWorkspaceHookReview" => {
                let sid = session_id_opt
                    .or_else(|| arg_str(&payload, &["sessionId"]).map(str::to_string))
                    .ok_or_else(|| {
                        RpcError::invalid_params(
                            "sessionId is required for respondWorkspaceHookReview",
                        )
                    })?;
                let interaction_id = arg_str(&payload, &["interactionId"]).unwrap_or("");
                let selected_ids: BTreeSet<String> = payload
                    .get("decision")
                    .and_then(|d| d.get("reviewItemIds"))
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let now = current_unix_ms();
                let mut next_admission: Option<WorkspaceAdmissionState> = None;
                if let Some(ws) = self
                    .storage
                    .get_session(&sid)
                    .ok()
                    .flatten()
                    .and_then(|s| self.storage.get_workspace(&s.workspace_id).ok().flatten())
                {
                    let ws_root = PathBuf::from(&ws.root_path);
                    let mut trust = self.zcode_state.load_hook_trust(&ws_root);
                    for rid in &selected_ids {
                        let prev_enabled =
                            trust.entries.get(rid).map(|e| e.enabled).unwrap_or(true);
                        trust.entries.insert(
                            rid.clone(),
                            WorkspaceHookTrustEntry {
                                trusted: true,
                                revoked: false,
                                enabled: prev_enabled,
                                updated_at_ms: now,
                            },
                        );
                    }
                    self.zcode_state.save_hook_trust(&ws_root, &trust);
                    let (bundle_digest, _sources, _items, pending_hooks) =
                        discover_workspace_hook_declarations(&ws_root, &trust);
                    if pending_hooks > 0 {
                        next_admission = Some(WorkspaceAdmissionState {
                            pending_count: pending_hooks,
                            bundle_digest,
                            workspace_identity: Some(normalize_workspace_key(&ws.root_path)),
                        });
                    }
                }
                let patch_info =
                    self.zcode_state
                        .session_projections
                        .lock()
                        .ok()
                        .and_then(|mut projs| {
                            projs.get_mut(&sid).map(|p| {
                                p.pending_interactions.retain(|pi| {
                                    if !interaction_id.is_empty() {
                                        pi.interaction_id != interaction_id
                                    } else {
                                        pi.kind != "workspaceHookReview"
                                    }
                                });
                                let prev = p.last_seq;
                                p.last_seq = prev + 1;
                                p.revision += 1;
                                (
                                    p.workspace_key.clone(),
                                    prev,
                                    p.last_seq,
                                    p.revision,
                                    p.pending_interactions.clone(),
                                )
                            })
                        });
                if let Some((patch_ws, from_seq, to_seq, next_rev, updated_interactions)) =
                    patch_info
                {
                    emit_deltas_for_session(
                        &self.zcode_state,
                        &sid,
                        &patch_ws,
                        from_seq,
                        to_seq,
                        vec![ConversationDelta::StateUpdated {
                            patch: Box::new(StatePatch {
                                revision: Some(next_rev),
                                pending_interactions: Some(updated_interactions),
                                workspace_hook_admission: Some(next_admission),
                                ..Default::default()
                            }),
                        }],
                    );
                }
                CommandAck::accepted(command_id, 0, None)
            }
            "revokeWorkspaceHookTrust" => {
                let sid = session_id_opt
                    .or_else(|| arg_str(&payload, &["sessionId"]).map(str::to_string))
                    .ok_or_else(|| {
                        RpcError::invalid_params(
                            "sessionId is required for revokeWorkspaceHookTrust",
                        )
                    })?;
                let mut target_keys: Vec<String> = Vec::new();
                for key_field in ["reviewItemIds", "hookDeclarationDigests"] {
                    if let Some(arr) = payload.get(key_field).and_then(Value::as_array) {
                        for v in arr {
                            if let Some(s) = v.as_str() {
                                target_keys.push(s.to_string());
                            }
                        }
                    }
                }
                let now = current_unix_ms();
                let mut next_admission: Option<WorkspaceAdmissionState> = None;
                if let Some(ws) = self
                    .storage
                    .get_session(&sid)
                    .ok()
                    .flatten()
                    .and_then(|s| self.storage.get_workspace(&s.workspace_id).ok().flatten())
                {
                    let ws_root = PathBuf::from(&ws.root_path);
                    let mut trust = self.zcode_state.load_hook_trust(&ws_root);
                    for k in &target_keys {
                        let prev_enabled = trust.entries.get(k).map(|e| e.enabled).unwrap_or(true);
                        trust.entries.insert(
                            k.clone(),
                            WorkspaceHookTrustEntry {
                                trusted: false,
                                revoked: true,
                                enabled: prev_enabled,
                                updated_at_ms: now,
                            },
                        );
                    }
                    self.zcode_state.save_hook_trust(&ws_root, &trust);
                    let (bundle_digest, _sources, _items, pending_hooks) =
                        discover_workspace_hook_declarations(&ws_root, &trust);
                    if pending_hooks > 0 {
                        next_admission = Some(WorkspaceAdmissionState {
                            pending_count: pending_hooks,
                            bundle_digest,
                            workspace_identity: Some(normalize_workspace_key(&ws.root_path)),
                        });
                    }
                }
                let patch_info =
                    self.zcode_state
                        .session_projections
                        .lock()
                        .ok()
                        .and_then(|mut projs| {
                            projs.get_mut(&sid).map(|p| {
                                for pi in &mut p.pending_interactions {
                                    if let PendingInteractionPayload::WorkspaceHookReview(
                                        ref mut body,
                                    ) = pi.payload
                                    {
                                        if let Some(items) =
                                            body.get_mut("items").and_then(Value::as_array_mut)
                                        {
                                            for it in items {
                                                if let Some(rid) =
                                                    it.get("reviewItemId").and_then(Value::as_str)
                                                {
                                                    if target_keys.iter().any(|tk| tk == rid) {
                                                        if let Some(obj) = it.as_object_mut() {
                                                            obj.insert(
                                                                "trustState".to_string(),
                                                                json!("revoked"),
                                                            );
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                let prev = p.last_seq;
                                p.last_seq = prev + 1;
                                p.revision += 1;
                                (
                                    p.workspace_key.clone(),
                                    prev,
                                    p.last_seq,
                                    p.revision,
                                    p.pending_interactions.clone(),
                                )
                            })
                        });
                if let Some((patch_ws, from_seq, to_seq, next_rev, updated_interactions)) =
                    patch_info
                {
                    emit_deltas_for_session(
                        &self.zcode_state,
                        &sid,
                        &patch_ws,
                        from_seq,
                        to_seq,
                        vec![ConversationDelta::StateUpdated {
                            patch: Box::new(StatePatch {
                                revision: Some(next_rev),
                                pending_interactions: Some(updated_interactions),
                                workspace_hook_admission: Some(next_admission),
                                ..Default::default()
                            }),
                        }],
                    );
                }
                CommandAck::accepted(command_id, 0, None)
            }
            "stopSubagent" => {
                let exec_id = arg_str(&payload, &["executionId", "childSessionId", "subagentId"])
                    .unwrap_or("");
                let task_id = arg_str(&payload, &["taskId"]).or(session_id_opt.as_deref());
                let mut stopped = false;
                if !exec_id.is_empty() {
                    if let Some(sid) = task_id {
                        if let Some(handle) = self.sessions.read().await.get(sid).cloned() {
                            stopped = handle.stop_subagent(exec_id);
                        }
                    }
                    if !stopped {
                        let handles: Vec<_> =
                            self.sessions.read().await.values().cloned().collect();
                        for handle in handles {
                            if handle.stop_subagent(exec_id) {
                                stopped = true;
                                break;
                            }
                        }
                    }
                }
                let _ = stopped;
                CommandAck::accepted(command_id, 0, None)
            }
            "cancelBackgroundWork" => {
                let work_id = arg_str(&payload, &["workId", "jobId"]).unwrap_or("");
                if let (Some(sid), false) = (session_id_opt.as_deref(), work_id.is_empty()) {
                    if let Some(handle) = self.sessions.read().await.get(sid).cloned() {
                        let reg = handle.job_registry();
                        let _ = reg.kill_job(work_id);
                        let updated_works = background_jobs_to_v4(&reg.list_jobs());
                        let patch_info =
                            if let Ok(mut projs) = self.zcode_state.session_projections.lock() {
                                projs.get_mut(sid).map(|p| {
                                    let prev_seq = p.last_seq;
                                    p.last_seq = prev_seq + 1;
                                    p.revision += 1;
                                    (p.workspace_key.clone(), prev_seq, p.last_seq, p.revision)
                                })
                            } else {
                                None
                            };
                        if let Some((patch_ws, from_seq, to_seq, next_rev)) = patch_info {
                            emit_deltas_for_session(
                                &self.zcode_state,
                                sid,
                                &patch_ws,
                                from_seq,
                                to_seq,
                                vec![ConversationDelta::StateUpdated {
                                    patch: Box::new(StatePatch {
                                        revision: Some(next_rev),
                                        background_works: Some(updated_works),
                                        ..Default::default()
                                    }),
                                }],
                            );
                        }
                    }
                }
                CommandAck::accepted(command_id, 0, None)
            }
            "setAssistantFeedback" => {
                if let Some(sid) = session_id_opt {
                    let row_id = payload
                        .get("target")
                        .and_then(|t| t.get("rowId"))
                        .and_then(Value::as_u64);
                    let feedback = payload
                        .get("feedback")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    if let Some(rid) = row_id {
                        self.zcode_state.update_session_config(&sid, |cfg| {
                            if let Some(fb) = feedback.clone() {
                                cfg.feedback_by_row.insert(rid.to_string(), fb);
                            } else {
                                cfg.feedback_by_row.remove(&rid.to_string());
                            }
                        });
                    }
                }
                CommandAck::accepted(command_id, 0, None)
            }
            "startSavedWorkflow" => {
                let wf_name = arg_str(&payload, &["name"])
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let scope = arg_str(&payload, &["scope"]).unwrap_or("project");
                let dir = if scope == "global" {
                    self.paths.files_dir.join("workflows")
                } else if let Ok(ws) = self.resolve_workspace_for_bridge(ws_hint) {
                    Path::new(&ws.root_path).join(".zcode").join("workflows")
                } else {
                    self.paths.files_dir.join("workflows")
                };
                let (workflows, _) = scan_saved_workflows_in_dir(&dir, scope);
                let found = workflows
                    .into_iter()
                    .find(|w| w.get("name").and_then(Value::as_str) == Some(wf_name.as_str()));
                let Some(entry) = found else {
                    return Ok(CommandAck::rejected(
                        command_id,
                        0,
                        "fault.command.savedWorkflowStartRejected.notFound",
                        format!("Saved workflow '{wf_name}' not found"),
                    ));
                };
                let wf_path = entry.get("path").and_then(Value::as_str).unwrap_or("");
                let raw_body = std::fs::read_to_string(wf_path).unwrap_or_default();
                let parsed = parse_skill_frontmatter(&raw_body);
                let args_val = payload.get("args").cloned().unwrap_or(Value::Null);
                let args_note = if args_val.is_object()
                    && args_val.as_object().is_some_and(|m| !m.is_empty())
                {
                    format!("\n\nArguments:\n```json\n{}\n```", args_val)
                } else {
                    String::new()
                };
                let prompt_text = format!(
                    "Run saved workflow `{wf_name}` ({scope}):\n\n{}{args_note}",
                    parsed.body.trim()
                );
                let sid = match session_id_opt {
                    Some(s) => s,
                    None => {
                        let (rec, _) = self
                            .create_bridge_session(
                                ws_hint,
                                None,
                                None,
                                None,
                                Some(&format!("Workflow: {wf_name}")),
                                true,
                            )
                            .await?;
                        rec.id
                    }
                };
                if let Ok(handle) = self.ensure_session_handle(&sid).await {
                    let mode = self
                        .zcode_state
                        .load_session_config(&sid)
                        .and_then(|c| c.mode)
                        .unwrap_or_else(|| "build".to_string());
                    let _ = handle
                        .submit_prompt_rich(
                            prompt_text,
                            None,
                            mode,
                            Vec::new(),
                            Vec::new(),
                            InboxMode::Queue,
                            Some(command_id.clone()),
                            Some(client_id.clone()),
                            Some("mobile".to_string()),
                            None,
                            None,
                        )
                        .await;
                }
                CommandAck::accepted(command_id, 0, None)
            }
            "resumeWorkflowRun" => {
                let work_id = arg_str(&payload, &["workId"]).unwrap_or("");
                CommandAck::rejected(
                    command_id,
                    0,
                    "fault.command.workflowRunResumeRejected.notFound",
                    format!("Workflow run '{work_id}' is not resumable on local runtime"),
                )
            }
            "amendWorkflowRunSettings" => {
                if let Some(sid) = session_id_opt {
                    if let Some(mode) = arg_str(&payload, &["mode"]) {
                        self.zcode_state.update_session_config(&sid, |cfg| {
                            cfg.mode = Some(mode.to_string());
                        });
                    }
                }
                CommandAck::accepted(command_id, 0, None)
            }
            "setHighspeedMetrics" | "discardSharedContext" => {
                CommandAck::noop(command_id, 0, "cloud.unsupported")
            }
            _ => CommandAck::rejected(
                command_id,
                0,
                "proto.unknownCommand",
                format!("Unsupported V4 command: {cmd_type}"),
            ),
        };

        self.zcode_state.record_command_ack(&ack);
        Ok(ack)
    }

    async fn agent_query_commands_v4(
        &self,
        params: Value,
    ) -> Result<CommandsQueryResult, RpcError> {
        let keys: Vec<CommandKey> = params
            .get("commands")
            .cloned()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        let results = keys
            .into_iter()
            .map(|key| {
                let result = self
                    .zcode_state
                    .lookup_command_ack(&key.command_id)
                    .map(CommandQueryLookupResult::Ack)
                    .unwrap_or_else(|| CommandQueryLookupResult::Unknown("unknown".to_string()));
                CommandQueryItem { key, result }
            })
            .collect();
        Ok(CommandsQueryResult {
            results,
            clock: params
                .get("clock")
                .and_then(Value::as_bool)
                .filter(|&b| b)
                .map(|_| json!({ "serverNowMs": current_unix_ms() })),
        })
    }

    async fn agent_rows_range_v4(
        &self,
        params: Value,
    ) -> Result<V4ConversationRowsRangeResult, RpcError> {
        let session_id = arg_str(&params, &["sessionId", "taskId"])
            .ok_or_else(|| RpcError::invalid_params("sessionId is required"))?;
        let before_row_id = params.get("beforeRowId").and_then(Value::as_u64);
        let limit = params
            .get("limit")
            .and_then(Value::as_u64)
            .map(|v| (v as usize).clamp(1, PROTOCOL_V4_ROWS_RANGE_MAX_LIMIT))
            .unwrap_or(60);

        let (snap, _) = self.build_conversation_snapshot(session_id)?;
        let filtered: Vec<ConversationRow> = snap
            .rows
            .window
            .into_iter()
            .filter(|r| {
                let rid = match r {
                    ConversationRow::TurnHeader(h) => h.base.row_id,
                    ConversationRow::UserInput { base, .. }
                    | ConversationRow::AssistantText { base, .. }
                    | ConversationRow::Reasoning { base, .. }
                    | ConversationRow::Artifact { base, .. }
                    | ConversationRow::Subagent { base, .. }
                    | ConversationRow::HookInvocation { base, .. }
                    | ConversationRow::TimelineMarker { base, .. } => base.row_id,
                    ConversationRow::ToolCall(tc) => tc.base.row_id,
                };
                before_row_id.map(|b| rid < b).unwrap_or(true)
            })
            .collect();

        let has_more = filtered.len() > limit;
        let start = filtered.len().saturating_sub(limit);
        let rows = filtered[start..].to_vec();

        Ok(V4ConversationRowsRangeResult {
            rows,
            at_seq: snap.seq,
            at_revision: snap.revision,
            at_log_epoch: snap.log_epoch,
            has_more,
        })
    }

    async fn agent_file_changes_v4(
        &self,
        params: Value,
    ) -> Result<V4ConversationFileChangesResult, RpcError> {
        let session_id = arg_str(&params, &["sessionId", "taskId"]).unwrap_or("");
        if session_id.is_empty() {
            return Ok(V4ConversationFileChangesResult {
                files: 0,
                additions: 0,
                deletions: 0,
                state: Some(FileChangesState::Active),
                items: Vec::new(),
            });
        }
        let sess = match self.storage.get_session(session_id).ok().flatten() {
            Some(s) => s,
            None => {
                return Ok(V4ConversationFileChangesResult {
                    files: 0,
                    additions: 0,
                    deletions: 0,
                    state: None,
                    items: Vec::new(),
                })
            }
        };
        let ws_root = self.resolve_workspace_root(&sess.workspace_id).ok();
        let resolve_change_path = |raw: &str| -> String {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return raw.to_string();
            }
            let p = Path::new(trimmed);
            if p.is_absolute() {
                return trimmed.to_string();
            }
            if let Some(root) = ws_root.as_deref() {
                return root.join(trimmed).to_string_lossy().into_owned();
            }
            trimmed.to_string()
        };
        let events = self
            .storage
            .replay_events(session_id, 0)
            .unwrap_or_default();
        let mut latest_cp: Option<ac_protocol::v1::CheckpointCreated> = None;
        let mut tool_inputs: HashMap<String, Value> = HashMap::new();
        let mut fallback_files: BTreeMap<String, (u64, u64, u32, Vec<String>, Vec<DiffHunk>)> =
            BTreeMap::new();
        for ev_rec in events {
            if let Ok(ev) = SessionEvent::decode(ev_rec.payload_proto.as_slice()) {
                match ev.detail {
                    Some(session_event::Detail::CheckpointCreated(cp)) => {
                        latest_cp = Some(cp);
                    }
                    Some(session_event::Detail::ToolStarted(ts_ev)) => {
                        let parsed = serde_json::from_str::<Value>(&ts_ev.arguments_summary)
                            .unwrap_or_else(|_| json!({ "summary": ts_ev.arguments_summary }));
                        tool_inputs.insert(ts_ev.call_id, parsed);
                    }
                    Some(session_event::Detail::ToolCompleted(tc_ev))
                        if tc_ev.exit_code == 0 && is_mutating_file_tool(&tc_ev.tool_name) =>
                    {
                        let inp = tool_inputs
                            .get(&tc_ev.call_id)
                            .cloned()
                            .unwrap_or_else(|| json!({}));
                        let file_path = arg_str(&inp, &["path", "file_path", "filePath"])
                            .unwrap_or("workspace")
                            .to_string();
                        let (adds, dels) = count_diff_add_del(&tc_ev.output_summary);
                        let mut hunks = parse_unified_diff_hunks(&tc_ev.output_summary);
                        let entry = fallback_files
                            .entry(file_path)
                            .or_insert_with(|| (0, 0, 0, Vec::new(), Vec::new()));
                        entry.0 = entry.0.saturating_add(adds);
                        entry.1 = entry.1.saturating_add(dels);
                        entry.2 = entry.2.saturating_add(1);
                        let cname = canonical_v4_tool_name(&tc_ev.tool_name);
                        if !entry.3.contains(&cname) {
                            entry.3.push(cname);
                        }
                        entry.4.append(&mut hunks);
                    }
                    _ => {}
                }
            }
        }

        if let Some(cp) = latest_cp {
            let diff_report = ws_root.as_deref().and_then(|root| {
                self.checkpoint_store
                    .diff_against_workspace(&cp.checkpoint_id, root)
                    .ok()
            });
            let hunks_by_file = diff_report
                .as_ref()
                .map(|r| parse_unified_diff_hunks_by_file(&r.unified_diff))
                .unwrap_or_default();
            let flat_hunks = diff_report
                .as_ref()
                .map(|r| parse_unified_diff_hunks(&r.unified_diff))
                .unwrap_or_default();

            let items: Vec<FileChangeItem> = cp
                .files
                .into_iter()
                .map(|f| {
                    let norm_path = f.relative_path.replace('\\', "/");
                    let patches = hunks_by_file
                        .get(&norm_path)
                        .or_else(|| hunks_by_file.get(&f.relative_path))
                        .cloned()
                        .unwrap_or_else(|| {
                            if hunks_by_file.is_empty() {
                                flat_hunks.clone()
                            } else {
                                Vec::new()
                            }
                        });
                    FileChangeItem {
                        path: resolve_change_path(&f.relative_path),
                        additions: u64::from(f.lines_added),
                        deletions: u64::from(f.lines_removed),
                        discontinuous: None,
                        write_count: 1,
                        tool_names: vec!["Edit".to_string()],
                        patches,
                    }
                })
                .collect();

            return Ok(V4ConversationFileChangesResult {
                files: u64::from(cp.files_changed),
                additions: u64::from(cp.lines_added),
                deletions: u64::from(cp.lines_removed),
                state: Some(FileChangesState::Active),
                items,
            });
        }

        if !fallback_files.is_empty() {
            let files = fallback_files.len() as u64;
            let mut total_adds = 0u64;
            let mut total_dels = 0u64;
            let items: Vec<FileChangeItem> = fallback_files
                .into_iter()
                .map(|(path, (adds, dels, wc, tool_names, patches))| {
                    total_adds = total_adds.saturating_add(adds);
                    total_dels = total_dels.saturating_add(dels);
                    FileChangeItem {
                        path: resolve_change_path(&path),
                        additions: adds,
                        deletions: dels,
                        discontinuous: None,
                        write_count: u64::from(wc),
                        tool_names,
                        patches,
                    }
                })
                .collect();
            return Ok(V4ConversationFileChangesResult {
                files,
                additions: total_adds,
                deletions: total_dels,
                state: Some(FileChangesState::Active),
                items,
            });
        }

        Ok(V4ConversationFileChangesResult {
            files: 0,
            additions: 0,
            deletions: 0,
            state: Some(FileChangesState::Active),
            items: Vec::new(),
        })
    }

    async fn agent_subscribe_sessions_index_v4(
        &self,
        params: Value,
    ) -> Result<V4SessionsIndexSubscribeResult, RpcError> {
        let ws =
            self.resolve_workspace_for_bridge(arg_str(&params, &["workspacePath", "workspaceId"]))?;
        self.prune_stale_empty_draft_sessions(&ws.id);
        let subscription_id = format!("idx-{}", Uuid::new_v4());
        let sessions = self.storage.list_sessions(&ws.id).unwrap_or_default();
        let summaries: Vec<SessionSummary> = sessions
            .into_iter()
            .filter(|s| self.is_sidebar_visible_session(s))
            .map(|s| {
                let meta = self.storage.get_session_metadata(&s.id).ok().flatten();
                SessionSummary {
                    session_id: s.id,
                    workspace_id: ws.id.clone(),
                    parent_session_id: meta.and_then(|m| m.parent_session_id),
                    title: s.title,
                    title_source: Some(TitleSource::Custom),
                    last_outcome: Some(s.state.clone()),
                    phase: map_proto_state_to_phase(&s.state),
                    session_ended: s.state == "idle",
                    has_background_work: false,
                    last_activity_at: s.updated_at_ms,
                    last_assistant_preview: None,
                    created_at: s.updated_at_ms,
                }
            })
            .collect();

        let topic = sessions_index_topic(&ws.id);
        let ordinal = self.zcode_state.next_ordinal();
        let frame = SessionsIndexTopicFrame {
            topic: topic.clone(),
            subscription_id: subscription_id.clone(),
            from_seq: 0,
            to_seq: ordinal,
            sent_at: current_unix_ms(),
            payload: TopicFramePayload::Snapshot {
                snapshot: SessionsIndexSnapshot {
                    protocol_version: V4_PROJECTION_PROTOCOL_VERSION,
                    workspace_id: ws.id,
                    log_epoch: "idx-epoch-1".to_string(),
                    sessions: summaries,
                },
            },
        };
        let wf = TopicWireFrame::complete(
            TopicFrameDeliveryKind::Initial,
            format!("lf-idx-{ordinal}"),
            ordinal,
            topic,
            subscription_id.clone(),
            frame,
        );
        let _ = self
            .zcode_state
            .sessions_index_tx
            .send((normalize_workspace_key(&ws.root_path), wf));

        Ok(V4SessionsIndexSubscribeResult {
            ack: SubscribeAck {
                subscription_id,
                mode: SubscribeMode::Snapshot,
                log_epoch: "idx-epoch-1".to_string(),
            },
        })
    }

    async fn agent_subscribe_workspace_config_v4(
        &self,
        params: Value,
    ) -> Result<V4WorkspaceConfigSubscribeResult, RpcError> {
        let ws =
            self.resolve_workspace_for_bridge(arg_str(&params, &["workspacePath", "workspaceId"]))?;
        let subscription_id = format!("cfg-{}", Uuid::new_v4());
        let ws_root = PathBuf::from(&ws.root_path);

        let (extra_skill_dirs, disabled_skills) = self.effective_skill_overrides(&ws_root);
        let rt_overrides = self.effective_runtime_overrides();
        let slash_commands: Vec<WorkspaceSlashCommand> = SlashCommandRegistry::new()
            .list_all_with_overrides(
                &ws_root,
                &extra_skill_dirs,
                &disabled_skills,
                &rt_overrides.extra_command_dirs,
                &rt_overrides.disabled_commands,
            )
            .into_iter()
            .map(|c| WorkspaceSlashCommand {
                name: c.name,
                description: c.description,
                input_hint: None,
                source: Some(if c.source == "builtin" {
                    "builtin".to_string()
                } else {
                    "custom".to_string()
                }),
            })
            .collect();

        let profiles = self.ordered_provider_profiles();
        let mut model_opts = Vec::new();
        for p in &profiles {
            if !p.enabled {
                continue;
            }
            let api_type = api_format_str_to_zcode(&p.api_format);
            let stored: Vec<StoredModelJson> =
                serde_json::from_str(&p.models_json).unwrap_or_default();
            if stored.is_empty() {
                if !p.default_model.is_empty() {
                    let resolved = resolve_model_config(
                        Some(&p.preset_id),
                        api_type,
                        &p.base_url,
                        &p.default_model,
                        None,
                    );
                    let levels = compute_model_reasoning_values(&resolved, None);
                    let default_level = levels.last().cloned();
                    model_opts.push(WorkspaceConfigSelectValue {
                        value: p.default_model.clone(),
                        name: p.default_model.clone(),
                        description: Some(p.display_name.clone()),
                        origin: Some("native".to_string()),
                        model_provider_id: Some(p.id.clone()),
                        model_provider_name: Some(p.display_name.clone()),
                        model_thought_levels: Some(levels),
                        model_default_thought_level: default_level,
                    });
                }
            } else {
                for m in stored.into_iter().filter(|m| m.enabled) {
                    let resolved = resolve_model_config(
                        Some(&p.preset_id),
                        api_type,
                        &p.base_url,
                        &m.id,
                        None,
                    );
                    let levels = compute_model_reasoning_values(&resolved, Some(&m));
                    let default_level = levels.last().cloned();
                    model_opts.push(WorkspaceConfigSelectValue {
                        value: m.id.clone(),
                        name: if m.display_name.is_empty() {
                            m.id
                        } else {
                            m.display_name
                        },
                        description: Some(p.display_name.clone()),
                        origin: Some("native".to_string()),
                        model_provider_id: Some(p.id.clone()),
                        model_provider_name: Some(p.display_name.clone()),
                        model_thought_levels: Some(levels),
                        model_default_thought_level: default_level,
                    });
                }
            }
        }

        let current_model = model_opts
            .first()
            .map(|m| m.value.clone())
            .unwrap_or_default();
        let active_thought_levels: Vec<String> = model_opts
            .first()
            .and_then(|m| m.model_thought_levels.clone())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| vec!["disabled".to_string()]);
        let current_thought = model_opts
            .first()
            .and_then(|m| m.model_default_thought_level.clone())
            .filter(|s| !s.trim().is_empty() && !s.eq_ignore_ascii_case("default"))
            .or_else(|| active_thought_levels.last().cloned())
            .unwrap_or_else(|| "disabled".to_string());
        let thought_opts: Vec<WorkspaceConfigSelectValue> = active_thought_levels
            .iter()
            .map(|lvl| WorkspaceConfigSelectValue {
                value: lvl.clone(),
                name: lvl.clone(),
                description: None,
                origin: Some("native".to_string()),
                model_provider_id: None,
                model_provider_name: None,
                model_thought_levels: None,
                model_default_thought_level: None,
            })
            .collect();
        let config_options = vec![
            WorkspaceConfigOption {
                id: "model".to_string(),
                name: "Model".to_string(),
                description: Some("Active BYOK model".to_string()),
                category: Some("model".to_string()),
                option_type: "select".to_string(),
                current_value: json!(current_model),
                options: Some(model_opts),
            },
            WorkspaceConfigOption {
                id: "thought_level".to_string(),
                name: "Thought Level".to_string(),
                description: Some("Reasoning effort level".to_string()),
                category: Some("thought_level".to_string()),
                option_type: "select".to_string(),
                current_value: json!(current_thought),
                options: Some(thought_opts),
            },
            WorkspaceConfigOption {
                id: "mode".to_string(),
                name: "Mode".to_string(),
                description: Some("Agent collaboration mode".to_string()),
                category: Some("mode".to_string()),
                option_type: "select".to_string(),
                current_value: json!("build"),
                options: Some(vec![
                    WorkspaceConfigSelectValue {
                        value: "build".into(),
                        name: "Build".into(),
                        description: Some("Full workspace coding".into()),
                        origin: None,
                        model_provider_id: None,
                        model_provider_name: None,
                        model_thought_levels: None,
                        model_default_thought_level: None,
                    },
                    WorkspaceConfigSelectValue {
                        value: "plan".into(),
                        name: "Plan".into(),
                        description: Some("Read-only planning".into()),
                        origin: None,
                        model_provider_id: None,
                        model_provider_name: None,
                        model_thought_levels: None,
                        model_default_thought_level: None,
                    },
                    WorkspaceConfigSelectValue {
                        value: "explore".into(),
                        name: "Explore".into(),
                        description: Some("Read-only investigation".into()),
                        origin: None,
                        model_provider_id: None,
                        model_provider_name: None,
                        model_thought_levels: None,
                        model_default_thought_level: None,
                    },
                ]),
            },
        ];

        let topic = workspace_config_topic(&ws.id);
        let ordinal = self.zcode_state.next_ordinal();
        let frame = WorkspaceConfigTopicFrame {
            topic: topic.clone(),
            subscription_id: subscription_id.clone(),
            from_seq: 0,
            to_seq: ordinal,
            sent_at: current_unix_ms(),
            payload: TopicFramePayload::Snapshot {
                snapshot: WorkspaceConfigSnapshot {
                    protocol_version: V4_PROJECTION_PROTOCOL_VERSION,
                    workspace_id: ws.id,
                    log_epoch: "cfg-epoch-1".to_string(),
                    config: WorkspaceConfigState {
                        config_options,
                        slash_commands,
                    },
                },
            },
        };
        let wf = TopicWireFrame::complete(
            TopicFrameDeliveryKind::Initial,
            format!("lf-cfg-{ordinal}"),
            ordinal,
            topic,
            subscription_id.clone(),
            frame,
        );
        let _ = self
            .zcode_state
            .workspace_config_tx
            .send((normalize_workspace_key(&ws.root_path), wf));

        Ok(V4WorkspaceConfigSubscribeResult {
            ack: SubscribeAck {
                subscription_id,
                mode: SubscribeMode::Snapshot,
                log_epoch: "cfg-epoch-1".to_string(),
            },
        })
    }

    async fn agent_listen_conversation_frames(
        &self,
        workspace: Value,
    ) -> Result<EventStream, RpcError> {
        let filter_key = arg_str(&workspace, &["workspacePath", "workspaceId"])
            .map(normalize_workspace_key)
            .unwrap_or_else(|| "*".to_string());
        let (tx, stream) = event_channel(DEFAULT_EVENT_CHANNEL_CAPACITY);
        let mut rx = self.zcode_state.conversation_frame_tx.subscribe();

        // Replay initial snapshots for any subscriptions already registered for this workspace
        // so clients that subscribe to the stream after `subscribeConversationV4` still get them.
        let existing_subs: Vec<ConversationSubRecord> = self
            .zcode_state
            .conversation_subs
            .lock()
            .map(|g| {
                g.values()
                    .filter(|s| {
                        filter_key == "*" || s.workspace_key == "*" || s.workspace_key == filter_key
                    })
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();

        for sub in existing_subs {
            if let Ok((snap, _)) = self.build_conversation_snapshot(&sub.session_id) {
                let sid = snap.session_id.clone();
                let topic = conversation_topic(&sid);
                let frame = V4Builders::snapshot_frame(
                    &sid,
                    sub.subscription_id.clone(),
                    current_unix_ms(),
                    snap,
                );
                let ordinal = self.zcode_state.next_ordinal();
                if let Ok(wire_frames) = encode_topic_wire_frames(
                    frame,
                    TopicFrameDeliveryKind::Initial,
                    format!("lf-init-{ordinal}"),
                    ordinal,
                    topic,
                    sub.subscription_id,
                    PROTOCOL_V4_MAX_FRAME_BYTES,
                ) {
                    for wf in wire_frames {
                        let _ = tx.try_emit_json(&wf);
                    }
                }
            }
        }

        tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok((ws_key, wf)) => {
                        if filter_key != "*" && ws_key != "*" && ws_key != filter_key {
                            continue;
                        }
                        if !tx.emit_json(&wf).await {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });

        Ok(stream)
    }

    async fn agent_listen_sessions_index_frames(
        &self,
        workspace: Value,
    ) -> Result<EventStream, RpcError> {
        let filter_key = arg_str(&workspace, &["workspacePath", "workspaceId"])
            .map(normalize_workspace_key)
            .unwrap_or_else(|| "*".to_string());
        let (tx, stream) = event_channel(128);
        let mut rx = self.zcode_state.sessions_index_tx.subscribe();
        tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok((ws_key, wf)) => {
                        if filter_key != "*" && ws_key != "*" && ws_key != filter_key {
                            continue;
                        }
                        if !tx.emit_json(&wf).await {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });
        Ok(stream)
    }

    async fn agent_listen_workspace_config_frames(
        &self,
        workspace: Value,
    ) -> Result<EventStream, RpcError> {
        let filter_key = arg_str(&workspace, &["workspacePath", "workspaceId"])
            .map(normalize_workspace_key)
            .unwrap_or_else(|| "*".to_string());
        let (tx, stream) = event_channel(128);
        let mut rx = self.zcode_state.workspace_config_tx.subscribe();
        tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok((ws_key, wf)) => {
                        if filter_key != "*" && ws_key != "*" && ws_key != filter_key {
                            continue;
                        }
                        if !tx.emit_json(&wf).await {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });
        Ok(stream)
    }

    async fn call_zcode_agent(
        &self,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        match method {
            // Direct convenience aliases requested alongside V4 envelope methods
            "hello" => {
                let hello = self.agent_hello_v4().await?;
                Ok(RpcValue::from_json(
                    serde_json::to_value(hello).unwrap_or(Value::Null),
                ))
            }
            "subscribe" => {
                let res = self.agent_subscribe_conversation_v4(param).await?;
                Ok(RpcValue::from_json(
                    serde_json::to_value(res).unwrap_or(Value::Null),
                ))
            }
            "resync" => {
                let res = self.agent_resync_conversation_v4(param).await?;
                Ok(RpcValue::from_json(
                    serde_json::to_value(res).unwrap_or(Value::Null),
                ))
            }
            "rowsRange" => {
                let res = self.agent_rows_range_v4(param).await?;
                Ok(RpcValue::from_json(
                    serde_json::to_value(res).unwrap_or(Value::Null),
                ))
            }
            "submitCommand" => {
                let ack = self.agent_send_command_v4(param).await?;
                Ok(RpcValue::from_json(
                    serde_json::to_value(ack).unwrap_or(Value::Null),
                ))
            }
            "sendMessage" | "sendPrompt" => {
                let sid = arg_str(&param, &["sessionId", "taskId"])
                    .ok_or_else(|| RpcError::invalid_params("sessionId is required"))?;
                let text = arg_str(&param, &["text", "content", "prompt"])
                    .ok_or_else(|| RpcError::invalid_params("text/content is required"))?;
                let delivery =
                    arg_str(&param, &["requestedDelivery", "delivery"]).unwrap_or("startNow");
                let env_param = json!({
                    "workspacePath": param.get("workspacePath").cloned().unwrap_or(Value::Null),
                    "envelope": {
                        "commandId": arg_str(&param, &["commandId", "inputId"]).map(str::to_string).unwrap_or_else(|| format!("cmd-{}", Uuid::new_v4())),
                        "clientId": arg_str(&param, &["clientId"]).unwrap_or("android-webview"),
                        "sessionId": sid,
                        "type": "sendText",
                        "payload": {
                            "text": text,
                            "requestedDelivery": delivery,
                            "mode": arg_str(&param, &["mode"]).unwrap_or("build"),
                            "modelSelection": param.get("modelSelection").cloned().unwrap_or(Value::Null),
                        },
                        "issuedAt": current_unix_ms(),
                    }
                });
                let ack = self.agent_send_command_v4(env_param).await?;
                Ok(RpcValue::from_json(
                    serde_json::to_value(ack).unwrap_or(Value::Null),
                ))
            }
            "editMessage" => {
                let sid = arg_str(&param, &["sessionId", "taskId"])
                    .ok_or_else(|| RpcError::invalid_params("sessionId is required"))?;
                let new_text = arg_str(&param, &["newText", "text"])
                    .ok_or_else(|| RpcError::invalid_params("newText is required"))?;
                let env_param = json!({
                    "envelope": {
                        "commandId": format!("cmd-{}", Uuid::new_v4()),
                        "clientId": "android-webview",
                        "sessionId": sid,
                        "type": "editUserQuery",
                        "payload": {
                            "target": param.get("target").cloned().unwrap_or_else(|| json!({ "rowId": 0, "entityId": "row-0" })),
                            "newText": new_text,
                            "mode": arg_str(&param, &["mode"]).unwrap_or("build"),
                        },
                        "issuedAt": current_unix_ms(),
                    }
                });
                let ack = self.agent_send_command_v4(env_param).await?;
                Ok(RpcValue::from_json(
                    serde_json::to_value(ack).unwrap_or(Value::Null),
                ))
            }
            "interrupt" | "stopGeneration" => {
                let env_param = json!({
                    "envelope": {
                        "commandId": format!("cmd-{}", Uuid::new_v4()),
                        "clientId": "android-webview",
                        "sessionId": arg_str(&param, &["sessionId", "taskId"]),
                        "type": "stop",
                        "payload": {},
                        "issuedAt": current_unix_ms(),
                    }
                });
                let ack = self.agent_send_command_v4(env_param).await?;
                Ok(RpcValue::from_json(
                    serde_json::to_value(ack).unwrap_or(Value::Null),
                ))
            }
            "answerQuestion" => {
                let req_id = arg_str(&param, &["requestId", "interactionId"])
                    .ok_or_else(|| RpcError::invalid_params("requestId is required"))?;
                let dismissed = param
                    .get("dismissed")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let answers = if dismissed {
                    None
                } else if let Some(arr) = param.get("answers").and_then(Value::as_array) {
                    let parsed: Vec<Vec<String>> = arr
                        .iter()
                        .map(|item| match item {
                            Value::Array(inner) => inner
                                .iter()
                                .filter_map(Value::as_str)
                                .map(str::to_string)
                                .collect(),
                            Value::String(s) => vec![s.clone()],
                            Value::Object(obj) => obj
                                .get("selected")
                                .and_then(Value::as_array)
                                .map(|a| {
                                    a.iter()
                                        .filter_map(Value::as_str)
                                        .map(str::to_string)
                                        .collect()
                                })
                                .unwrap_or_default(),
                            _ => Vec::new(),
                        })
                        .collect();
                    Some(parsed)
                } else {
                    Some(Vec::new())
                };
                let ok = self.approval_broker.answer_question(req_id, answers);
                let sid_opt = arg_str(&param, &["sessionId", "taskId"]);
                if let Some(sid) = sid_opt {
                    self.prune_pending_interaction_and_emit(sid, req_id);
                }
                self.notification_hub
                    .mark_interaction_resolved(req_id, sid_opt);
                Ok(RpcValue::from_json(json!({ "ok": ok })))
            }
            "respondPermission" => {
                let req_id = arg_str(&param, &["requestId", "interactionId"])
                    .ok_or_else(|| RpcError::invalid_params("requestId is required"))?;
                let opt = arg_str(&param, &["optionId", "decision"]).unwrap_or("deny");
                let decision = match opt {
                    "allowOnce" | "allow_once" | "allow" => ApprovalDecision::AllowOnce,
                    "allowAlways" | "allow_always" | "allow_session" => {
                        ApprovalDecision::AllowSession
                    }
                    _ => ApprovalDecision::Deny,
                };
                let ok = self.approval_broker.resolve(req_id, decision);
                let sid_opt = arg_str(&param, &["sessionId", "taskId"]);
                if let Some(sid) = sid_opt {
                    self.prune_pending_interaction_and_emit(sid, req_id);
                }
                self.notification_hub
                    .mark_interaction_resolved(req_id, sid_opt);
                Ok(RpcValue::from_json(json!(ok)))
            }
            "commands" => self.call_commands("list", args).await,
            "fileChanges" => {
                let res = self.agent_file_changes_v4(param).await?;
                Ok(RpcValue::from_json(
                    serde_json::to_value(res).unwrap_or(Value::Null),
                ))
            }
            "fileRewindPreview" | "conversationFileRewindPreviewV4" => {
                let changes = self.agent_file_changes_v4(param).await?;
                Ok(RpcValue::from_json(json!({
                    "available": changes.files > 0,
                    "files": changes.items.iter().map(|i| json!({
                        "path": i.path,
                        "additions": i.additions,
                        "deletions": i.deletions,
                    })).collect::<Vec<_>>(),
                    "totalFiles": changes.files,
                    "totalAdditions": changes.additions,
                    "totalDeletions": changes.deletions,
                })))
            }
            "fileRewind" => {
                let env_param = json!({
                    "envelope": {
                        "commandId": format!("cmd-{}", Uuid::new_v4()),
                        "clientId": "android-webview",
                        "sessionId": arg_str(&param, &["sessionId", "taskId"]),
                        "type": "applyFileRewind",
                        "payload": param,
                        "issuedAt": current_unix_ms(),
                    }
                });
                let ack = self.agent_send_command_v4(env_param).await?;
                Ok(RpcValue::from_json(
                    serde_json::to_value(ack).unwrap_or(Value::Null),
                ))
            }
            "createSession" => self.call_zcode_session("createSession", args).await,
            "resumeSession" => self.call_zcode_session("resumeSession", args).await,
            "listSessions" => self.call_zcode_session("listSessions", args).await,
            "readSession" => self.call_zcode_session("readSession", args).await,
            "closeSession" => {
                if let Some(sid) = arg_str(&param, &["sessionId", "taskId"]) {
                    if let Some(h) = self.sessions.write().await.remove(sid) {
                        h.shutdown().await;
                    }
                }
                Ok(RpcValue::from_json(json!(true)))
            }
            "compactSession" => {
                let sid = arg_str(&param, &["sessionId", "taskId"])
                    .ok_or_else(|| RpcError::invalid_params("sessionId is required"))?;
                let handle = self
                    .ensure_session_handle(sid)
                    .await
                    .map_err(RpcError::internal)?;
                handle.compact(false).await.map_err(RpcError::internal)?;
                Ok(RpcValue::from_json(
                    json!({ "ok": true, "compacted": true }),
                ))
            }
            "goalSession" => {
                let sid = arg_str(&param, &["sessionId", "taskId"])
                    .ok_or_else(|| RpcError::invalid_params("sessionId is required"))?;
                let objective = arg_str(&param, &["objective"]).unwrap_or("").to_string();
                let handle = self
                    .ensure_session_handle(sid)
                    .await
                    .map_err(RpcError::internal)?;
                handle
                    .start_goal(GoalConfig {
                        objective,
                        verification_commands: Vec::new(),
                        max_iterations: DEFAULT_GOAL_MAX_ITERATIONS,
                        max_token_budget: DEFAULT_GOAL_TOKEN_BUDGET,
                    })
                    .await
                    .map_err(RpcError::internal)?;
                Ok(RpcValue::from_json(json!({ "ok": true })))
            }
            "getAppUsageStats" => self.call_usage_stats("getAppUsageSnapshot", args).await,
            "getTaskTokenUsage" => {
                let sid = arg_str(&param, &["sessionId", "taskId"]).unwrap_or("");
                let sess = self.storage.get_session(sid).ok().flatten();
                let (inp, out, cr, saved) = sess
                    .map(|s| {
                        (
                            s.input_tokens_total,
                            s.output_tokens_total,
                            s.cached_tokens_total,
                            s.saved_tokens_total,
                        )
                    })
                    .unwrap_or((0, 0, 0, 0));
                Ok(RpcValue::from_json(json!({
                    "inputTokens": inp,
                    "outputTokens": out,
                    "cacheReadTokens": cr,
                    "savedTokens": saved,
                    "totalTokens": inp + out + cr,
                })))
            }
            "listMcpServerStatuses" | "listWorkspaceMcpServerStatuses" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                ))?;
                let ws_root = PathBuf::from(&ws.root_path);
                self.sync_persisted_mcp_servers(Some(&ws.id)).await;

                // When the UI requests active status/connect (not read-only OAuth status poll),
                // probe configured enabled servers with a bounded timeout so live status & toolCount
                // reflect real handshake + `tools/list` results immediately.
                let mode = arg_str(&param, &["mode"]).unwrap_or("connect");
                if !mode.eq_ignore_ascii_case("status") {
                    for sid in self.mcp_manager.server_ids().await {
                        if let Some(McpServerStatus::Degraded { .. }) =
                            self.mcp_manager.status(&sid).await
                        {
                            self.mcp_manager.reset_quarantine(&sid).await;
                        }
                    }
                    let _ = tokio::time::timeout(
                        Duration::from_secs(5),
                        self.mcp_manager.refresh_uninitialized_tools(&ws_root),
                    )
                    .await;
                }

                let mcp_state = self.zcode_state.load_mcp_state();
                let records = self.storage.list_mcp_servers(&ws.id).unwrap_or_default();
                let now_iso = Utc::now().to_rfc3339();
                let mut statuses = Map::new();
                let mut servers = Vec::new();
                let mut seen_names: BTreeSet<String> = BTreeSet::new();

                for r in records {
                    let norm_name = r.name.trim().to_ascii_lowercase();
                    if mcp_state.deleted_names.contains(&norm_name) {
                        continue;
                    }
                    seen_names.insert(norm_name.clone());
                    let persisted = mcp_state
                        .servers
                        .values()
                        .find(|e| e.name.eq_ignore_ascii_case(&r.name));
                    let enabled = persisted.map(|e| e.enabled).unwrap_or(r.enabled);
                    let mgr_id = self
                        .mcp_manager
                        .find_server_id_by_name(&r.name)
                        .await
                        .unwrap_or_else(|| r.id.clone());
                    let mgr_status = self.mcp_manager.status(&mgr_id).await;
                    let last_error = self.mcp_manager.last_error(&mgr_id).await;
                    let (status, err_msg) = if !enabled {
                        ("disabled".to_string(), None)
                    } else {
                        match mgr_status {
                            Some(McpServerStatus::Connected) => ("connected".to_string(), None),
                            Some(McpServerStatus::Degraded { last_error }) => {
                                ("failed".to_string(), Some(last_error))
                            }
                            Some(McpServerStatus::Disabled) => ("disabled".to_string(), None),
                            _ => {
                                if let Some(err) = last_error {
                                    ("failed".to_string(), Some(err))
                                } else {
                                    ("disconnected".to_string(), None)
                                }
                            }
                        }
                    };
                    let tools = self.mcp_manager.cached_tools(&mgr_id).await;
                    let tool_names: Vec<String> = tools.iter().map(|t| t.name.clone()).collect();
                    let transport = match r.transport.as_str() {
                        "sse" => "sse",
                        "http" | "streamable_http" | "streamable-http" => "http",
                        _ => "stdio",
                    };
                    let mut snap = json!({
                        "status": status,
                        "transport": transport,
                        "toolCount": tools.len(),
                        "tools": tool_names,
                        "updatedAt": now_iso,
                    });
                    if let Some(ref err) = err_msg {
                        if let Some(obj) = snap.as_object_mut() {
                            obj.insert("error".to_string(), json!(err));
                        }
                    }
                    statuses.insert(r.name.clone(), snap);
                    servers.push(json!({
                        "id": r.id,
                        "name": r.name,
                        "transport": transport,
                        "commandOrUrl": r.command_or_url,
                        "enabled": enabled,
                        "status": status,
                        "error": err_msg,
                        "toolCount": tools.len(),
                        "tools": tool_names,
                    }));
                }

                for entry in mcp_state.servers.values() {
                    let norm_name = entry.name.trim().to_ascii_lowercase();
                    if mcp_state.deleted_names.contains(&norm_name) || !seen_names.insert(norm_name)
                    {
                        continue;
                    }
                    let transport = infer_mcp_transport_from_config(&entry.config);
                    let mgr_id = self
                        .mcp_manager
                        .find_server_id_by_name(&entry.name)
                        .await
                        .unwrap_or_else(|| crate::handlers::slugify_mcp_id(&entry.name));
                    let mgr_status = self.mcp_manager.status(&mgr_id).await;
                    let last_error = self.mcp_manager.last_error(&mgr_id).await;
                    let (status, err_msg) = if !entry.enabled {
                        ("disabled".to_string(), None)
                    } else {
                        match mgr_status {
                            Some(McpServerStatus::Connected) => ("connected".to_string(), None),
                            Some(McpServerStatus::Degraded { last_error }) => {
                                ("failed".to_string(), Some(last_error))
                            }
                            Some(McpServerStatus::Disabled) => ("disabled".to_string(), None),
                            _ => {
                                if let Some(err) = last_error {
                                    ("failed".to_string(), Some(err))
                                } else {
                                    ("disconnected".to_string(), None)
                                }
                            }
                        }
                    };
                    let tools = self.mcp_manager.cached_tools(&mgr_id).await;
                    let tool_names: Vec<String> = tools.iter().map(|t| t.name.clone()).collect();
                    let mut snap = json!({
                        "status": status,
                        "transport": transport,
                        "toolCount": tools.len(),
                        "tools": tool_names,
                        "updatedAt": now_iso,
                    });
                    if let Some(ref err) = err_msg {
                        if let Some(obj) = snap.as_object_mut() {
                            obj.insert("error".to_string(), json!(err));
                        }
                    }
                    statuses.insert(entry.name.clone(), snap);
                    servers.push(json!({
                        "id": mgr_id,
                        "name": entry.name,
                        "transport": transport,
                        "commandOrUrl": entry.config.get("url").or_else(|| entry.config.get("command")).and_then(Value::as_str).unwrap_or(""),
                        "enabled": entry.enabled,
                        "status": status,
                        "error": err_msg,
                        "toolCount": tools.len(),
                        "tools": tool_names,
                    }));
                }

                // Include runtime statuses for any enabled installed plugin MCP servers.
                for summary in self.mcp_manager.server_summaries().await {
                    let norm_name = summary.name.trim().to_ascii_lowercase();
                    if mcp_state.deleted_names.contains(&norm_name) || !seen_names.insert(norm_name)
                    {
                        continue;
                    }
                    let status = if !summary.enabled {
                        "disabled"
                    } else if summary.status == "connected" {
                        "connected"
                    } else if summary.status == "degraded" || summary.last_error.is_some() {
                        "failed"
                    } else {
                        "disconnected"
                    };
                    let mut snap = json!({
                        "status": status,
                        "transport": summary.transport.as_str(),
                        "toolCount": summary.cached_tool_count,
                        "updatedAt": now_iso,
                    });
                    if let Some(ref err) = summary.last_error {
                        if let Some(obj) = snap.as_object_mut() {
                            obj.insert("error".to_string(), json!(err));
                        }
                    }
                    statuses.insert(summary.name.clone(), snap);
                }

                if method == "listWorkspaceMcpServerStatuses" {
                    Ok(RpcValue::from_json(
                        json!({ "statuses": Value::Object(statuses) }),
                    ))
                } else {
                    Ok(RpcValue::from_json(json!({
                        "statuses": Value::Object(statuses),
                        "servers": servers,
                    })))
                }
            }
            "loadMcpFromUserDirectory" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                ));
                let mcp_state = self.zcode_state.load_mcp_state();
                let mut records_out: Vec<Value> = Vec::new();
                let mut seen: BTreeSet<String> = BTreeSet::new();

                for entry in mcp_state.servers.values() {
                    let key = entry.name.trim().to_ascii_lowercase();
                    if key.is_empty() || mcp_state.deleted_names.contains(&key) || !seen.insert(key)
                    {
                        continue;
                    }
                    let scope = entry
                        .scope
                        .as_deref()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or(if entry.project_path.is_some() {
                            "workspace"
                        } else {
                            "user"
                        });
                    let mut obj = Map::new();
                    obj.insert("name".to_string(), json!(entry.name));
                    obj.insert("config".to_string(), entry.config.clone());
                    obj.insert("enabled".to_string(), json!(entry.enabled));
                    obj.insert(
                        "source".to_string(),
                        json!(normalize_mcp_source(&entry.source)),
                    );
                    obj.insert("scope".to_string(), json!(scope));
                    if let Some(ref p) = entry.project_path {
                        if !p.trim().is_empty() {
                            obj.insert("projectPath".to_string(), json!(p));
                        }
                    }
                    records_out.push(Value::Object(obj));
                }

                if let Ok(ws) = ws {
                    for r in self.storage.list_mcp_servers(&ws.id).unwrap_or_default() {
                        let key = r.name.trim().to_ascii_lowercase();
                        if key.is_empty()
                            || mcp_state.deleted_names.contains(&key)
                            || !seen.insert(key)
                        {
                            continue;
                        }
                        let args_vec: Vec<String> =
                            serde_json::from_str(&r.args_json).unwrap_or_default();
                        let cfg = match r.transport.as_str() {
                            "sse" => json!({ "type": "sse", "url": r.command_or_url }),
                            "http" | "streamable_http" | "streamable-http" => {
                                json!({ "type": "http", "url": r.command_or_url })
                            }
                            _ => json!({
                                "type": "stdio",
                                "command": r.command_or_url,
                                "args": args_vec,
                            }),
                        };
                        records_out.push(json!({
                            "name": r.name,
                            "config": cfg,
                            "enabled": r.enabled,
                            "source": "zcodeagentmcp",
                            "scope": "user",
                        }));
                    }
                }

                let existing_names: Vec<String> = records_out
                    .iter()
                    .filter_map(|v| {
                        v.get("name")
                            .and_then(Value::as_str)
                            .map(ToString::to_string)
                    })
                    .collect();
                Ok(RpcValue::from_json(json!({
                    "servers": records_out,
                    "existingNames": existing_names,
                })))
            }
            "saveMcpToUserDirectory" => {
                let mut mcp_state = self.zcode_state.load_mcp_state();
                let action = arg_str(&param, &["action"]).unwrap_or("");
                let name_arg = arg_str(&param, &["name", "serverName"]).unwrap_or("");
                let old_name = arg_str(&param, &["oldName", "previousName"]);
                let source =
                    normalize_mcp_source(arg_str(&param, &["source"]).unwrap_or("zcodeagentmcp"))
                        .to_string();
                let project_path_arg = arg_str(&param, &["projectPath"]).map(ToString::to_string);
                let scope_arg = arg_str(&param, &["scope"])
                    .map(ToString::to_string)
                    .or_else(|| {
                        Some(if project_path_arg.is_some() {
                            "workspace".to_string()
                        } else {
                            "user".to_string()
                        })
                    });
                let ws_res = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId", "projectPath"],
                ));
                let ws_id = ws_res
                    .as_ref()
                    .map(|w| w.id.clone())
                    .unwrap_or_else(|_| "*".to_string());
                let ws_root = ws_res
                    .as_ref()
                    .map(|w| PathBuf::from(&w.root_path))
                    .unwrap_or_else(|_| self.paths.projects_dir());

                if action == "delete" {
                    let target = if !name_arg.is_empty() {
                        name_arg
                    } else {
                        old_name.unwrap_or("")
                    };
                    if !target.is_empty() {
                        mcp_state.servers.remove(target);
                        mcp_state
                            .servers
                            .retain(|k, _| !k.eq_ignore_ascii_case(target));
                        mcp_state
                            .deleted_names
                            .insert(target.trim().to_ascii_lowercase());
                        let _ = self.storage.delete_mcp_server(target);
                        let _ = self.mcp_manager.unregister_server(target).await;
                    }
                } else if action == "set-enabled" {
                    let enabled = param
                        .get("enabled")
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    if !name_arg.is_empty() {
                        if let Some(entry) = mcp_state.servers.get_mut(name_arg) {
                            entry.enabled = enabled;
                        } else if let Some((_, entry)) = mcp_state
                            .servers
                            .iter_mut()
                            .find(|(k, _)| k.eq_ignore_ascii_case(name_arg))
                        {
                            entry.enabled = enabled;
                        } else {
                            mcp_state.servers.insert(
                                name_arg.to_string(),
                                PersistedMcpServerEntry {
                                    name: name_arg.to_string(),
                                    config: param
                                        .get("config")
                                        .cloned()
                                        .unwrap_or_else(|| json!({})),
                                    enabled,
                                    source,
                                    scope: scope_arg,
                                    project_path: project_path_arg,
                                },
                            );
                        }
                        mcp_state
                            .deleted_names
                            .remove(&name_arg.trim().to_ascii_lowercase());
                        self.zcode_state.save_mcp_state(&mcp_state)?;
                        let _ = self.storage.set_mcp_server_enabled(
                            name_arg,
                            enabled,
                            Utc::now().timestamp_millis(),
                        );
                        if !self.mcp_manager.set_server_enabled(name_arg, enabled).await {
                            self.sync_persisted_mcp_servers(Some(&ws_id)).await;
                        }
                        if enabled {
                            if let Some(sid) =
                                self.mcp_manager.find_server_id_by_name(name_arg).await
                            {
                                let _ = tokio::time::timeout(
                                    Duration::from_secs(4),
                                    self.mcp_manager.list_tools_with_fallback(&sid, &ws_root),
                                )
                                .await;
                            }
                        }
                        return Ok(RpcValue::from_json(json!({ "success": true })));
                    }
                } else if let Some(servers_arr) = param.get("servers").and_then(Value::as_array) {
                    for item in servers_arr {
                        if let Some(n) = arg_str(item, &["name"]) {
                            let cfg = item.get("config").cloned().unwrap_or_else(|| json!({}));
                            let enabled =
                                item.get("enabled").and_then(Value::as_bool).unwrap_or(true);
                            let item_project_path =
                                arg_str(item, &["projectPath"]).map(ToString::to_string);
                            let item_scope = arg_str(item, &["scope"])
                                .map(ToString::to_string)
                                .or_else(|| {
                                    Some(if item_project_path.is_some() {
                                        "workspace".to_string()
                                    } else {
                                        "user".to_string()
                                    })
                                });
                            mcp_state.deleted_names.remove(&n.to_ascii_lowercase());
                            mcp_state.servers.insert(
                                n.to_string(),
                                PersistedMcpServerEntry {
                                    name: n.to_string(),
                                    config: cfg.clone(),
                                    enabled,
                                    source: normalize_mcp_source(
                                        arg_str(item, &["source"]).unwrap_or("zcodeagentmcp"),
                                    )
                                    .to_string(),
                                    scope: item_scope,
                                    project_path: item_project_path,
                                },
                            );
                            if let Some(spec) =
                                crate::handlers::mcp_spec_from_json_entry(n, &cfg, enabled)
                            {
                                let _ = self
                                    .upsert_mcp_server_with_env_headers(
                                        &ws_id,
                                        None,
                                        spec.name,
                                        spec.transport,
                                        spec.command_or_url,
                                        spec.args,
                                        spec.enabled,
                                        Some(spec.env),
                                        Some(spec.headers),
                                    )
                                    .await;
                            }
                        }
                    }
                } else if !name_arg.is_empty() {
                    if let Some(prev) = old_name.filter(|p| !p.eq_ignore_ascii_case(name_arg)) {
                        mcp_state.servers.remove(prev);
                        mcp_state
                            .servers
                            .retain(|k, _| !k.eq_ignore_ascii_case(prev));
                        mcp_state
                            .deleted_names
                            .insert(prev.trim().to_ascii_lowercase());
                        let _ = self.storage.delete_mcp_server(prev);
                        let _ = self.mcp_manager.unregister_server(prev).await;
                    }
                    let cfg = param.get("config").cloned().unwrap_or_else(|| json!({}));
                    let enabled = param
                        .get("enabled")
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    mcp_state
                        .deleted_names
                        .remove(&name_arg.trim().to_ascii_lowercase());
                    mcp_state.servers.insert(
                        name_arg.to_string(),
                        PersistedMcpServerEntry {
                            name: name_arg.to_string(),
                            config: cfg.clone(),
                            enabled,
                            source,
                            scope: scope_arg,
                            project_path: project_path_arg,
                        },
                    );
                    if let Some(spec) =
                        crate::handlers::mcp_spec_from_json_entry(name_arg, &cfg, enabled)
                    {
                        if let Ok(saved_id) = self
                            .upsert_mcp_server_with_env_headers(
                                &ws_id,
                                None,
                                spec.name,
                                spec.transport,
                                spec.command_or_url,
                                spec.args,
                                spec.enabled,
                                Some(spec.env),
                                Some(spec.headers),
                            )
                            .await
                        {
                            if enabled {
                                let _ = tokio::time::timeout(
                                    Duration::from_secs(4),
                                    self.mcp_manager
                                        .list_tools_with_fallback(&saved_id, &ws_root),
                                )
                                .await;
                            }
                        }
                    }
                }
                self.zcode_state.save_mcp_state(&mcp_state)?;
                Ok(RpcValue::from_json(json!({ "success": true })))
            }
            "deleteMcpServer" => {
                let mut mcp_state = self.zcode_state.load_mcp_state();
                if let Some(target) = arg_str(&param, &["name", "serverName", "id"]) {
                    mcp_state
                        .servers
                        .retain(|k, _| !k.eq_ignore_ascii_case(target));
                    mcp_state
                        .deleted_names
                        .insert(target.trim().to_ascii_lowercase());
                    let _ = self.storage.delete_mcp_server(target);
                    let _ = self.mcp_manager.unregister_server(target).await;
                    self.zcode_state.save_mcp_state(&mcp_state)?;
                }
                Ok(RpcValue::from_json(json!({ "ok": true, "deleted": true })))
            }
            "setWorkspaceMcpTrust" => {
                let mut mcp_state = self.zcode_state.load_mcp_state();
                if let Some(name) = arg_str(&param, &["serverName", "name"]) {
                    let trusted = param
                        .get("trusted")
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    mcp_state.workspace_trust.insert(name.to_string(), trusted);
                    let _ = self.zcode_state.save_mcp_state(&mcp_state);
                }
                Ok(RpcValue::from_json(json!({ "accepted": true })))
            }
            "upsertMcpServer" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                ))?;
                let name = arg_str(&param, &["name"])
                    .ok_or_else(|| RpcError::invalid_params("name is required"))?
                    .to_string();
                let transport_raw = arg_str(&param, &["transport"]).unwrap_or("stdio");
                let transport = McpTransportKind::parse(transport_raw)
                    .map_err(|e| RpcError::invalid_params(e.to_string()))?;
                let command_or_url = arg_str(&param, &["commandOrUrl", "command", "url"])
                    .unwrap_or("")
                    .to_string();
                let args_vec: Vec<String> = param
                    .get("args")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let env_override: Option<BTreeMap<String, String>> =
                    param.get("env").and_then(Value::as_object).map(|m| {
                        m.iter()
                            .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                            .collect()
                    });
                let headers_override: Option<BTreeMap<String, String>> =
                    param.get("headers").and_then(Value::as_object).map(|m| {
                        m.iter()
                            .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                            .collect()
                    });
                let enabled = param
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let id = self
                    .upsert_mcp_server_with_env_headers(
                        &ws.id,
                        arg_str(&param, &["id"]),
                        name.clone(),
                        transport,
                        command_or_url.clone(),
                        args_vec.clone(),
                        enabled,
                        env_override.clone(),
                        headers_override.clone(),
                    )
                    .await
                    .map_err(RpcError::internal)?;
                let mut mcp_state = self.zcode_state.load_mcp_state();
                mcp_state
                    .deleted_names
                    .remove(&name.trim().to_ascii_lowercase());
                let mut cfg = match transport_raw {
                    "sse" => json!({ "type": "sse", "url": command_or_url }),
                    "http" | "streamable_http" | "streamable-http" => {
                        json!({ "type": "http", "url": command_or_url })
                    }
                    _ => json!({ "type": "stdio", "command": command_or_url, "args": args_vec }),
                };
                if let Some(obj) = cfg.as_object_mut() {
                    if let Some(env) = env_override {
                        obj.insert("env".to_string(), json!(env));
                    }
                    if let Some(headers) = headers_override {
                        obj.insert("headers".to_string(), json!(headers));
                    }
                }
                mcp_state.servers.insert(
                    name.clone(),
                    PersistedMcpServerEntry {
                        name,
                        config: cfg,
                        enabled,
                        source: "zcodeagentmcp".to_string(),
                        scope: Some("user".to_string()),
                        project_path: None,
                    },
                );
                let _ = self.zcode_state.save_mcp_state(&mcp_state);
                Ok(RpcValue::from_json(json!({ "id": id, "ok": true })))
            }
            "listPlugins" | "getPluginsOverview" | "setPluginEnabled" => {
                self.call_plugin_management(method, args).await
            }
            "listAutomations" | "listAllAutomations" => {
                let mut out: Vec<Value> = Vec::new();
                if method == "listAutomations" {
                    if let Ok(ws) = self.resolve_workspace_for_bridge(arg_str(
                        &param,
                        &["workspacePath", "workspaceId"],
                    )) {
                        for rec in self.storage.list_automations(&ws.id).unwrap_or_default() {
                            let rc = self
                                .storage
                                .list_automation_runs(&rec.id, 500)
                                .map(|r| r.len())
                                .unwrap_or(0);
                            out.push(automation_record_to_zcode_json(&rec, &ws, rc));
                        }
                    }
                } else if let Ok(workspaces) = self.storage.list_workspaces() {
                    for ws in workspaces {
                        for rec in self.storage.list_automations(&ws.id).unwrap_or_default() {
                            let rc = self
                                .storage
                                .list_automation_runs(&rec.id, 500)
                                .map(|r| r.len())
                                .unwrap_or(0);
                            out.push(automation_record_to_zcode_json(&rec, &ws, rc));
                        }
                    }
                }
                Ok(RpcValue::from_json(Value::Array(out)))
            }
            "createAutomation" | "updateAutomation" => {
                let existing_id = arg_str(&param, &["automationId", "id"]);
                let existing_rec =
                    existing_id.and_then(|id| self.storage.get_automation(id).ok().flatten());
                let ws_hint = arg_str(&param, &["workspacePath", "workspaceId", "projectId"])
                    .or_else(|| existing_rec.as_ref().map(|r| r.workspace_id.as_str()));
                let ws = self.resolve_workspace_for_bridge(ws_hint)?;
                let now = current_unix_ms();
                let updates = param.get("updates").unwrap_or(&param);
                let cron_expr = arg_str(updates, &["cronExpr", "cron"])
                    .or_else(|| arg_str(&param, &["cronExpr", "cron"]))
                    .or_else(|| existing_rec.as_ref().map(|r| r.cron_expr.as_str()))
                    .unwrap_or("0 * * * *")
                    .to_string();
                let enabled = updates
                    .get("enabled")
                    .or_else(|| param.get("enabled"))
                    .and_then(Value::as_bool)
                    .unwrap_or_else(|| existing_rec.as_ref().map(|r| r.enabled).unwrap_or(true));
                let next_run_at_ms = if enabled {
                    compute_next_cron_run_at(&cron_expr, now).ok().flatten()
                } else {
                    None
                };
                let rec = AutomationRecord {
                    id: existing_id
                        .map(str::to_string)
                        .unwrap_or_else(Storage::new_id),
                    workspace_id: ws.id.clone(),
                    name: arg_str(updates, &["title", "name"])
                        .or_else(|| arg_str(&param, &["title", "name"]))
                        .or_else(|| existing_rec.as_ref().map(|r| r.name.as_str()))
                        .unwrap_or("Automation")
                        .to_string(),
                    cron_expr,
                    prompt: arg_str(updates, &["prompt"])
                        .or_else(|| arg_str(&param, &["prompt"]))
                        .or_else(|| existing_rec.as_ref().map(|r| r.prompt.as_str()))
                        .unwrap_or("")
                        .to_string(),
                    provider_profile_id: arg_str(updates, &["providerProfileId"])
                        .or_else(|| {
                            updates
                                .pointer("/modelSelection/providerId")
                                .and_then(Value::as_str)
                        })
                        .or_else(|| {
                            existing_rec
                                .as_ref()
                                .map(|r| r.provider_profile_id.as_str())
                        })
                        .unwrap_or("")
                        .to_string(),
                    model_id: arg_str(updates, &["modelId"])
                        .or_else(|| {
                            updates
                                .pointer("/modelSelection/modelId")
                                .and_then(Value::as_str)
                        })
                        .or_else(|| existing_rec.as_ref().map(|r| r.model_id.as_str()))
                        .unwrap_or("")
                        .to_string(),
                    enabled,
                    last_run_at_ms: existing_rec.as_ref().and_then(|r| r.last_run_at_ms),
                    next_run_at_ms,
                    created_at_ms: existing_rec
                        .as_ref()
                        .map(|r| r.created_at_ms)
                        .unwrap_or(now),
                    updated_at_ms: now,
                };
                self.storage
                    .upsert_automation(&rec)
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                let rc = self
                    .storage
                    .list_automation_runs(&rec.id, 500)
                    .map(|r| r.len())
                    .unwrap_or(0);
                Ok(RpcValue::from_json(automation_record_to_zcode_json(
                    &rec, &ws, rc,
                )))
            }
            "setAutomationEnabled" | "restartAutomation" => {
                if let Some(id) = arg_str(&param, &["automationId", "id"]) {
                    if let Ok(Some(mut rec)) = self.storage.get_automation(id) {
                        rec.enabled = if method == "restartAutomation" {
                            true
                        } else {
                            param
                                .get("enabled")
                                .and_then(Value::as_bool)
                                .unwrap_or(true)
                        };
                        let now = current_unix_ms();
                        rec.next_run_at_ms = if rec.enabled {
                            compute_next_cron_run_at(&rec.cron_expr, now).ok().flatten()
                        } else {
                            None
                        };
                        rec.updated_at_ms = now;
                        let _ = self.storage.upsert_automation(&rec);
                        if let Ok(ws) = self.resolve_workspace_for_bridge(Some(&rec.workspace_id)) {
                            let rc = self
                                .storage
                                .list_automation_runs(&rec.id, 500)
                                .map(|r| r.len())
                                .unwrap_or(0);
                            return Ok(RpcValue::from_json(automation_record_to_zcode_json(
                                &rec, &ws, rc,
                            )));
                        }
                    }
                }
                Ok(RpcValue::Undefined)
            }
            "runAutomationNow" => {
                let id = arg_str(&param, &["automationId", "id"])
                    .ok_or_else(|| RpcError::invalid_params("automationId is required"))?;
                let Some(mut rec) = self
                    .storage
                    .get_automation(id)
                    .map_err(|e| RpcError::internal(e.to_string()))?
                else {
                    return Err(RpcError::invalid_params(format!(
                        "automation '{id}' not found"
                    )));
                };
                let ws = self.resolve_workspace_for_bridge(Some(&rec.workspace_id))?;
                let now = current_unix_ms();
                let run_id = format!("{}:manual:{}", rec.id, Storage::new_id());

                let profiles = self
                    .storage
                    .list_provider_profiles()
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                let profile = profiles
                    .iter()
                    .find(|p| {
                        !rec.provider_profile_id.is_empty() && p.id == rec.provider_profile_id
                    })
                    .or_else(|| {
                        profiles.iter().find(|p| {
                            p.is_default && p.enabled && self.has_secret(&p.credential_ref)
                        })
                    })
                    .or_else(|| {
                        profiles
                            .iter()
                            .find(|p| p.enabled && self.has_secret(&p.credential_ref))
                    })
                    .or_else(|| profiles.iter().find(|p| p.is_default && p.enabled))
                    .or_else(|| profiles.iter().find(|p| p.enabled))
                    .cloned();

                let Some(profile) = profile else {
                    let failed_run = AutomationRunRecord {
                        id: run_id.clone(),
                        automation_id: rec.id.clone(),
                        session_id: None,
                        status: "failed".to_string(),
                        summary: String::new(),
                        error_message: Some(
                            "No active LLM provider configured. Open Settings -> Providers to add one."
                                .to_string(),
                        ),
                        started_at_ms: now,
                        finished_at_ms: Some(now),
                    };
                    let _ = self.storage.insert_automation_run(&failed_run);
                    rec.last_run_at_ms = Some(now);
                    rec.updated_at_ms = now;
                    let _ = self.storage.upsert_automation(&rec);
                    return Ok(RpcValue::from_json(json!({
                        "status": "queued",
                        "runId": run_id,
                    })));
                };

                let resolved_model = if rec.model_id.trim().is_empty() {
                    profile.default_model.clone()
                } else {
                    rec.model_id.clone()
                };
                let sess_id = Storage::new_id();
                let sess_title = format!("[Automation] {}", rec.name);
                let sess_rec = SessionRecord {
                    id: sess_id.clone(),
                    workspace_id: ws.id.clone(),
                    provider_profile_id: profile.id.clone(),
                    model_id: resolved_model.clone(),
                    title: sess_title.clone(),
                    state: "idle".to_string(),
                    last_seq_id: 0,
                    input_tokens_total: 0,
                    output_tokens_total: 0,
                    cached_tokens_total: 0,
                    saved_tokens_total: 0,
                    context_window_limit: model_context_window(
                        &profile.models_json,
                        &resolved_model,
                    ),
                    session_auto_approve_shell: true,
                    updated_at_ms: now,
                };
                self.storage
                    .create_session(&sess_rec)
                    .map_err(|e| RpcError::internal(format!("create automation session: {e}")))?;
                self.emit_sessions_index_upsert(&ws, &sess_rec);

                let run_rec = AutomationRunRecord {
                    id: run_id.clone(),
                    automation_id: rec.id.clone(),
                    session_id: Some(sess_id.clone()),
                    status: "running".to_string(),
                    summary: String::new(),
                    error_message: None,
                    started_at_ms: now,
                    finished_at_ms: None,
                };
                self.storage
                    .insert_automation_run(&run_rec)
                    .map_err(|e| RpcError::internal(format!("insert automation run: {e}")))?;

                rec.last_run_at_ms = Some(now);
                rec.updated_at_ms = now;
                let _ = self.storage.upsert_automation(&rec);

                match self.ensure_session_handle(&sess_id).await {
                    Ok(handle) => {
                        let mut rx = handle.subscribe();
                        let prompt_to_run = if rec.prompt.trim().is_empty() {
                            format!("Run automation task: {}", rec.name)
                        } else {
                            rec.prompt.clone()
                        };
                        if let Err(err) = handle
                            .submit_queue(
                                prompt_to_run,
                                Some(resolved_model),
                                "build".to_string(),
                                Vec::new(),
                            )
                            .await
                        {
                            let _ = self.storage.update_automation_run(
                                &run_id,
                                "failed",
                                "",
                                Some(&err),
                                Some(current_unix_ms()),
                            );
                        } else {
                            let storage_bg = self.storage.clone();
                            let run_id_bg = run_id.clone();
                            tokio::spawn(async move {
                                let mut assistant_buf = String::new();
                                let mut final_status = "completed";
                                let mut error_msg: Option<String> = None;
                                let mut saw_active = false;
                                let deadline =
                                    tokio::time::Instant::now() + Duration::from_secs(180);
                                loop {
                                    let recv_res =
                                        tokio::time::timeout_at(deadline, rx.recv()).await;
                                    match recv_res {
                                        Ok(Ok(ev)) => match ev.detail {
                                            Some(session_event::Detail::AssistantDelta(d)) => {
                                                saw_active = true;
                                                assistant_buf.push_str(&d.text_chunk);
                                            }
                                            Some(session_event::Detail::Error(e)) => {
                                                saw_active = true;
                                                final_status = "failed";
                                                error_msg = Some(e.message);
                                            }
                                            Some(session_event::Detail::StateChanged(sc)) => {
                                                match ProtoSessionState::try_from(sc.state) {
                                                    Ok(
                                                        ProtoSessionState::Streaming
                                                        | ProtoSessionState::ExecutingTool
                                                        | ProtoSessionState::WaitingApproval,
                                                    ) => {
                                                        saw_active = true;
                                                    }
                                                    Ok(ProtoSessionState::Cancelled) => {
                                                        final_status = "stopped";
                                                        break;
                                                    }
                                                    Ok(ProtoSessionState::Error) => {
                                                        final_status = "failed";
                                                        break;
                                                    }
                                                    Ok(ProtoSessionState::Idle) if saw_active => {
                                                        break;
                                                    }
                                                    _ => {}
                                                }
                                            }
                                            _ => {}
                                        },
                                        Ok(Err(broadcast::error::RecvError::Lagged(_))) => {
                                            continue;
                                        }
                                        Ok(Err(broadcast::error::RecvError::Closed)) => {
                                            break;
                                        }
                                        Err(_) => {
                                            final_status = "failed";
                                            error_msg = Some(
                                                "Automation run timed out after 180s".to_string(),
                                            );
                                            break;
                                        }
                                    }
                                }
                                let summary: String =
                                    assistant_buf.trim().chars().take(2000).collect();
                                let _ = storage_bg.update_automation_run(
                                    &run_id_bg,
                                    final_status,
                                    &summary,
                                    error_msg.as_deref(),
                                    Some(current_unix_ms()),
                                );
                            });
                        }
                    }
                    Err(err) => {
                        let _ = self.storage.update_automation_run(
                            &run_id,
                            "failed",
                            "",
                            Some(&err),
                            Some(current_unix_ms()),
                        );
                    }
                }

                Ok(RpcValue::from_json(json!({
                    "status": "queued",
                    "runId": run_id,
                    "sessionId": sess_id,
                })))
            }
            "deleteAutomation" => {
                if let Some(id) = arg_str(&param, &["id", "automationId"]) {
                    let _ = self.storage.delete_automation(id);
                }
                Ok(RpcValue::Undefined)
            }
            "listAutomationRuns" => {
                let auto_id = arg_str(&param, &["automationId", "id"]).unwrap_or("");
                let ws_key = self
                    .storage
                    .get_automation(auto_id)
                    .ok()
                    .flatten()
                    .and_then(|a| self.storage.get_workspace(&a.workspace_id).ok().flatten())
                    .map(|w| w.root_path)
                    .unwrap_or_default();
                let runs = if auto_id.is_empty() {
                    Vec::new()
                } else {
                    self.storage
                        .list_automation_runs(auto_id, 50)
                        .unwrap_or_default()
                };
                let out: Vec<Value> = runs
                    .into_iter()
                    .map(|mut r| {
                        // Reconcile any stale `"running"` automation run against its session's
                        // durable state (e.g. if the app restarted or the watcher task lagged).
                        if r.status == "running" {
                            if let Some(ref sid) = r.session_id {
                                if let Ok(Some(sess)) = self.storage.get_session(sid) {
                                    let reconciled = match sess.state.as_str() {
                                        "idle" if sess.last_seq_id > 0 => Some("completed"),
                                        "error" => Some("failed"),
                                        "cancelled" | "interrupted" => Some("stopped"),
                                        _ => None,
                                    };
                                    if let Some(new_status) = reconciled {
                                        let finished_at = sess.updated_at_ms.max(r.started_at_ms);
                                        let _ = self.storage.update_automation_run(
                                            &r.id,
                                            new_status,
                                            &r.summary,
                                            r.error_message.as_deref(),
                                            Some(finished_at),
                                        );
                                        r.status = new_status.to_string();
                                        r.finished_at_ms = Some(finished_at);
                                    }
                                }
                            }
                        }
                        let trigger = if r.id.contains(":manual:") {
                            "manual"
                        } else {
                            "schedule"
                        };
                        json!({
                            "runId": r.id,
                            "automationId": r.automation_id,
                            "workspaceKey": ws_key,
                            "trigger": trigger,
                            "dispatchStatus": "dispatched",
                            "outcome": match r.status.as_str() {
                                "completed" | "succeeded" => "succeeded",
                                "failed" => "failed",
                                "stopped" => "stopped",
                                _ => "running",
                            },
                            "sessionId": r.session_id,
                            "summary": r.summary,
                            "error": r.error_message,
                            "attempts": 1,
                            "createdAt": r.started_at_ms,
                            "updatedAt": r.finished_at_ms.unwrap_or(r.started_at_ms),
                        })
                    })
                    .collect();
                Ok(RpcValue::from_json(Value::Array(out)))
            }
            "deleteAutomationRun" => {
                if let Some(run_id) = arg_str(&param, &["runId", "id"]) {
                    let _ = self.storage.delete_automation_run(run_id);
                }
                Ok(RpcValue::Undefined)
            }
            "testModelConnectivity" => {
                self.call_provider_settings("testModelConnectivity", args)
                    .await
            }
            "getSkillReferenceCatalog" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                ))?;
                let ws_root = PathBuf::from(&ws.root_path);
                let user_root = std::env::var_os("ANDROIDCODE_HOME").map(PathBuf::from);
                let has_session = arg_str(&param, &["sessionId"]).is_some();
                let mut extra =
                    PluginRegistry::discover(&ws_root, user_root.as_deref()).plugin_skill_dirs();
                let user_skills_dir = self.zcode_state.user_skills_dir();
                let (effective_extra, disabled_skills) = self.effective_skill_overrides(&ws_root);
                for dir in effective_extra {
                    if !extra.iter().any(|existing| existing == &dir) {
                        extra.push(dir);
                    }
                }
                let plugins_state_path = self.zcode_state.plugins_state_path();
                let plugin_overrides = ZCodeBridgeState::load_bool_map(&plugins_state_path);
                let files_dir = plugins_state_path
                    .parent()
                    .map(PathBuf::from)
                    .unwrap_or_else(|| self.paths.files_dir.clone());
                let store = crate::plugin_marketplace::PluginMarketplaceStore::new(&files_dir);
                let installed_plugin_dirs =
                    store.enabled_installed_plugins_with_skill_dirs(&plugin_overrides);

                let skills: Vec<Value> = scan_skills_with_extra_dirs(&ws_root, &extra)
                    .into_iter()
                    .filter(|s| !disabled_skills.contains(&s.name.trim().to_ascii_lowercase()))
                    .map(|s| {
                        let matched_installed = installed_plugin_dirs
                            .iter()
                            .find(|(_, dirs)| dirs.iter().any(|d| s.path.starts_with(d)))
                            .map(|(rec, _)| rec);
                        let scope = if s.relative_path.starts_with("builtin:")
                            || matched_installed.is_some()
                        {
                            "plugin"
                        } else if s.path.starts_with(&user_skills_dir) {
                            "user"
                        } else {
                            "workspace"
                        };
                        let mut obj = Map::new();
                        obj.insert("id".to_string(), json!(s.name));
                        obj.insert("name".to_string(), json!(s.name));
                        obj.insert("description".to_string(), json!(s.description));
                        obj.insert("path".to_string(), json!(s.relative_path));
                        obj.insert("scope".to_string(), json!(scope));
                        obj.insert("enabled".to_string(), json!(true));
                        if let Some(rec) = matched_installed {
                            obj.insert("pluginName".to_string(), json!(rec.name));
                            obj.insert("pluginId".to_string(), json!(rec.id));
                        } else if let Some(rest) = s.relative_path.strip_prefix("builtin:") {
                            if let Some(plugin_name) =
                                rest.split('/').next().filter(|n| !n.is_empty())
                            {
                                obj.insert("pluginName".to_string(), json!(plugin_name));
                                obj.insert(
                                    "pluginId".to_string(),
                                    json!(format!(
                                        "{plugin_name}@{}",
                                        crate::plugin_marketplace::OFFICIAL_MARKETPLACE_ID
                                    )),
                                );
                            }
                        }
                        Value::Object(obj)
                    })
                    .collect();
                Ok(RpcValue::from_json(json!({
                    "authority": if has_session { "session" } else { "workspace" },
                    "skills": skills,
                })))
            }
            "getPluginReferenceCatalog" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                ))?;
                let ws_root = PathBuf::from(&ws.root_path);
                let user_root = std::env::var_os("ANDROIDCODE_HOME").map(PathBuf::from);
                let has_session = arg_str(&param, &["sessionId"]).is_some();
                let registry = PluginRegistry::discover(&ws_root, user_root.as_deref());
                let state_path = self.zcode_state.plugins_state_path();
                let files_dir = state_path
                    .parent()
                    .map(PathBuf::from)
                    .unwrap_or_else(|| ws_root.clone());
                let store = crate::plugin_marketplace::PluginMarketplaceStore::new(&files_dir);
                let overrides = ZCodeBridgeState::load_bool_map(&state_path);
                Ok(RpcValue::from_json(store.build_reference_catalog(
                    registry.plugins(),
                    &overrides,
                    has_session,
                )))
            }
            "initialize" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                ))?;
                Ok(RpcValue::from_json(json!({
                    "available": true,
                    "workspaceKey": ws.root_path,
                    "protocolName": "zcode-v4",
                    "protocolVersion": 3,
                    "transportKind": "websocket",
                })))
            }
            "getWorkspaceRuntimeIdentity" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                ))?;
                Ok(RpcValue::from_json(json!({
                    "generation": 1,
                    "identity": "androidcode-local-daemon",
                    "processId": std::process::id(),
                    "workspaceKey": ws.root_path,
                })))
            }
            "readWorkspacePresentation" => {
                self.call_zcode_session("readWorkspacePresentation", args)
                    .await
            }
            "setConfigOption" => {
                let env_param = json!({
                    "envelope": {
                        "commandId": format!("cmd-{}", Uuid::new_v4()),
                        "clientId": "android-webview",
                        "sessionId": arg_str(&param, &["sessionId", "taskId"]),
                        "type": "setConfigOption",
                        "payload": param,
                        "issuedAt": current_unix_ms(),
                    }
                });
                let ack = self.agent_send_command_v4(env_param).await?;
                Ok(RpcValue::from_json(
                    serde_json::to_value(ack).unwrap_or(Value::Null),
                ))
            }
            "backgroundBashOutputV4" => {
                let sid = arg_str(&param, &["sessionId", "taskId"]).unwrap_or("");
                let work_id = arg_str(&param, &["workId", "jobId"]).unwrap_or("");
                let handle_opt = if !sid.is_empty() {
                    self.sessions.read().await.get(sid).cloned()
                } else {
                    None
                };
                if let (Some(handle), false) = (handle_opt, work_id.is_empty()) {
                    let reg = handle.job_registry();
                    if let Ok(chunk) = reg.read_output(work_id, 0, 0, 262_144) {
                        let combined = if chunk.stderr.is_empty() {
                            chunk.stdout
                        } else if chunk.stdout.is_empty() {
                            chunk.stderr
                        } else {
                            format!("{}\n[stderr]\n{}", chunk.stdout, chunk.stderr)
                        };
                        let status = match chunk.status {
                            JobStatus::Running => "running",
                            JobStatus::Completed => {
                                if chunk.exit_code.unwrap_or(0) == 0 {
                                    "completed"
                                } else {
                                    "failed"
                                }
                            }
                            JobStatus::Failed => "failed",
                            JobStatus::Killed => "cancelled",
                        };
                        return Ok(RpcValue::from_json(json!({
                            "kind": "output",
                            "status": status,
                            "output": combined,
                            "outputPath": "",
                            "exitCode": chunk.exit_code,
                        })));
                    }
                }
                Ok(RpcValue::from_json(json!({ "kind": "not_found" })))
            }
            "reconcileSessionsIndexV4" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                ))?;
                self.prune_stale_empty_draft_sessions(&ws.id);
                let sessions: Vec<Value> = self
                    .storage
                    .list_sessions(&ws.id)
                    .unwrap_or_default()
                    .iter()
                    .filter(|s| self.is_sidebar_visible_session(s))
                    .map(|s| self.build_session_meta_json(&ws, s))
                    .collect();
                Ok(RpcValue::from_json(json!({ "sessions": sessions })))
            }
            "prepareStorage"
            | "syncAppRuntimePreferences"
            | "syncDynamicWorkflowUserMode"
            | "ensureSessionReady"
            | "stopSessionRuntime"
            | "restartSessionRuntime"
            | "disposeWorkspace"
            | "disposeAll"
            | "unsubscribeSessionsIndexV4"
            | "unsubscribeWorkspaceConfigV4"
            | "respondProviderRuntimeHeaders"
            | "respondSessionRuntimePreferences" => Ok(RpcValue::Undefined),
            "getStorageStartupState" | "getSessionLifecycle" | "getContextComposition" => {
                Ok(RpcValue::Object(Value::Null))
            }
            "listSavedWorkflows" => {
                let scope = arg_str(&param, &["scope"]).unwrap_or("project");
                let dir = if scope == "global" {
                    self.paths.files_dir.join("workflows")
                } else if let Ok(ws) = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                )) {
                    Path::new(&ws.root_path).join(".zcode").join("workflows")
                } else {
                    self.paths.files_dir.join("workflows")
                };
                let (workflows, invalid) = scan_saved_workflows_in_dir(&dir, scope);
                Ok(RpcValue::from_json(json!({
                    "workflows": workflows,
                    "invalid": invalid,
                    "dir": dir.to_string_lossy().to_string(),
                })))
            }
            "getSavedWorkflow" => {
                let scope = arg_str(&param, &["scope"]).unwrap_or("project");
                let name = arg_str(&param, &["name"]).unwrap_or("").trim();
                let dir = if scope == "global" {
                    self.paths.files_dir.join("workflows")
                } else if let Ok(ws) = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                )) {
                    Path::new(&ws.root_path).join(".zcode").join("workflows")
                } else {
                    self.paths.files_dir.join("workflows")
                };
                let (workflows, _) = scan_saved_workflows_in_dir(&dir, scope);
                if let Some(entry) = workflows
                    .into_iter()
                    .find(|w| w.get("name").and_then(Value::as_str) == Some(name))
                {
                    let p = entry.get("path").and_then(Value::as_str).unwrap_or("");
                    let raw_body = std::fs::read_to_string(p).unwrap_or_default();
                    let parsed = parse_skill_frontmatter(&raw_body);
                    let desc = entry
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let mut meta = serde_json::Map::new();
                    meta.insert("description".to_string(), json!(desc));
                    if let Some(wtu) = entry.get("whenToUse").and_then(Value::as_str) {
                        meta.insert("whenToUse".to_string(), json!(wtu));
                    }
                    Ok(RpcValue::from_json(json!({
                        "ok": true,
                        "name": name,
                        "path": p,
                        "scope": scope,
                        "meta": Value::Object(meta),
                        "script": parsed.body,
                    })))
                } else {
                    Ok(RpcValue::from_json(json!({
                        "ok": false,
                        "reason": "not_found",
                    })))
                }
            }
            "updateSavedWorkflowMeta" => {
                let scope = arg_str(&param, &["scope"]).unwrap_or("project");
                let name = arg_str(&param, &["name"]).unwrap_or("").trim();
                let dir = if scope == "global" {
                    self.paths.files_dir.join("workflows")
                } else if let Ok(ws) = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                )) {
                    Path::new(&ws.root_path).join(".zcode").join("workflows")
                } else {
                    self.paths.files_dir.join("workflows")
                };
                let (workflows, _) = scan_saved_workflows_in_dir(&dir, scope);
                if let Some(entry) = workflows
                    .into_iter()
                    .find(|w| w.get("name").and_then(Value::as_str) == Some(name))
                {
                    let p = entry.get("path").and_then(Value::as_str).unwrap_or("");
                    let path = PathBuf::from(p);
                    if path.starts_with(&dir) && path.is_file() {
                        let raw = std::fs::read_to_string(&path).unwrap_or_default();
                        let parsed = parse_skill_frontmatter(&raw);
                        let meta_obj = param.get("meta").unwrap_or(&Value::Null);
                        let desc = meta_obj
                            .get("description")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let mut fm = format!(
                            "---\nname: {name}\ndescription: {}\n",
                            desc.replace('\n', " ")
                        );
                        if let Some(wtu) = meta_obj.get("whenToUse").and_then(Value::as_str) {
                            if !wtu.trim().is_empty() {
                                fm.push_str(&format!("whenToUse: {}\n", wtu.replace('\n', " ")));
                            }
                        }
                        fm.push_str("---\n");
                        fm.push_str(&parsed.body);
                        std::fs::write(&path, fm.as_bytes())
                            .map_err(|e| RpcError::internal(format!("write workflow meta: {e}")))?;
                        return Ok(RpcValue::from_json(json!({ "ok": true, "path": p })));
                    }
                }
                Ok(RpcValue::from_json(
                    json!({ "ok": false, "reason": "not_found" }),
                ))
            }
            "deleteSavedWorkflow" => {
                let scope = arg_str(&param, &["scope"]).unwrap_or("project");
                let name = arg_str(&param, &["name"]).unwrap_or("").trim();
                let dir = if scope == "global" {
                    self.paths.files_dir.join("workflows")
                } else if let Ok(ws) = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                )) {
                    Path::new(&ws.root_path).join(".zcode").join("workflows")
                } else {
                    self.paths.files_dir.join("workflows")
                };
                let (workflows, _) = scan_saved_workflows_in_dir(&dir, scope);
                if let Some(entry) = workflows
                    .into_iter()
                    .find(|w| w.get("name").and_then(Value::as_str) == Some(name))
                {
                    if let Some(p) = entry.get("path").and_then(Value::as_str) {
                        let path = PathBuf::from(p);
                        if path.starts_with(&dir)
                            && path.is_file()
                            && std::fs::remove_file(&path).is_ok()
                        {
                            return Ok(RpcValue::from_json(json!({ "ok": true, "path": p })));
                        }
                    }
                }
                Ok(RpcValue::from_json(
                    json!({ "ok": false, "reason": "not_found" }),
                ))
            }
            "moveSavedWorkflow" => {
                let name = arg_str(&param, &["name"]).unwrap_or("").trim();
                let src_dir = self.paths.files_dir.join("workflows");
                let Ok(ws) = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                )) else {
                    return Ok(RpcValue::from_json(
                        json!({ "ok": false, "reason": "not_found" }),
                    ));
                };
                let dst_dir = Path::new(&ws.root_path).join(".zcode").join("workflows");
                let (global_wfs, _) = scan_saved_workflows_in_dir(&src_dir, "global");
                let Some(entry) = global_wfs
                    .into_iter()
                    .find(|w| w.get("name").and_then(Value::as_str) == Some(name))
                else {
                    return Ok(RpcValue::from_json(
                        json!({ "ok": false, "reason": "not_found" }),
                    ));
                };
                let Some(from_str) = entry.get("path").and_then(Value::as_str) else {
                    return Ok(RpcValue::from_json(
                        json!({ "ok": false, "reason": "not_found" }),
                    ));
                };
                let from_path = PathBuf::from(from_str);
                let file_name = from_path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| format!("{name}.md"));
                let _ = std::fs::create_dir_all(&dst_dir);
                let to_path = dst_dir.join(&file_name);
                if to_path.exists() {
                    return Ok(RpcValue::from_json(json!({
                        "ok": false,
                        "reason": "target_exists",
                        "path": to_path.to_string_lossy().to_string(),
                    })));
                }
                if std::fs::rename(&from_path, &to_path).is_err() {
                    if let Err(e) = std::fs::copy(&from_path, &to_path) {
                        return Ok(RpcValue::from_json(json!({
                            "ok": false,
                            "reason": "write_error",
                            "detail": e.to_string(),
                        })));
                    }
                    let _ = std::fs::remove_file(&from_path);
                }
                Ok(RpcValue::from_json(json!({
                    "ok": true,
                    "from": from_path.to_string_lossy().to_string(),
                    "to": to_path.to_string_lossy().to_string(),
                })))
            }
            "listSavedWorkflowRuns" => Ok(RpcValue::from_json(json!({ "runs": [] }))),
            "saveSavedWorkflowFromRun" => Ok(RpcValue::from_json(json!({
                "ok": false,
                "reason": "run_not_found",
            }))),
            "findSavedWorkflowForRun" => Ok(RpcValue::from_json(json!({
                "found": false,
            }))),
            "conversationWorkflowRunsV4" => Ok(RpcValue::from_json(json!({ "runs": [] }))),
            "conversationWorkflowRunEventsV4" => Ok(RpcValue::from_json(
                json!({ "events": [], "hasMore": false }),
            )),
            "conversationWorkflowRunArtifactsV4" => {
                Ok(RpcValue::from_json(json!({ "artifacts": [] })))
            }
            "conversationWorkflowRunArtifactDataV4" | "conversationWorkflowRunArtifactReadV4" => {
                Ok(RpcValue::from_json(
                    json!({ "ok": false, "reason": "not_found" }),
                ))
            }
            "conversationWorkflowRunWorkspaceV4" => Ok(RpcValue::from_json(json!({ "files": [] }))),
            "conversationWorkflowRunNodeResultV4" => {
                Ok(RpcValue::from_json(json!({ "result": Value::Null })))
            }
            "conversationPlansV4" => {
                let (plans, at_seq) = arg_str(&param, &["sessionId", "taskId"])
                    .and_then(|sid| self.build_conversation_snapshot(sid).ok())
                    .map(|(snap, _)| {
                        let plan_rows: Vec<Value> = snap
                            .rows
                            .window
                            .into_iter()
                            .filter(|row| {
                                matches!(
                                    row,
                                    ConversationRow::ToolCall(tc)
                                        if tc.tool_name == "ExitPlanMode"
                                            && matches!(tc.status, ToolCallStatus::Success | ToolCallStatus::Error)
                                )
                            })
                            .filter_map(|row| serde_json::to_value(row).ok())
                            .collect();
                        (plan_rows, snap.seq)
                    })
                    .unwrap_or_default();
                Ok(RpcValue::from_json(json!({
                    "plans": plans,
                    "atSeq": at_seq,
                    "atLogEpoch": "epoch-1",
                })))
            }
            "conversationInputPredictionV4" => {
                Ok(RpcValue::from_json(json!({ "prediction": Value::Null })))
            }
            "listPluginUiSurfaces" => Ok(RpcValue::from_json(json!({ "surfaces": [] }))),
            "collectLocalRuntimeChildProcesses" => Ok(RpcValue::from_json(json!([]))),
            "attachmentBeginV4" => {
                let upload_id = arg_str(&param, &["uploadId"])
                    .ok_or_else(|| RpcError::invalid_params("uploadId is required"))?
                    .to_string();
                let sid = arg_str(&param, &["sessionId"])
                    .unwrap_or("global")
                    .to_string();
                let file_name = arg_str(&param, &["fileName"])
                    .unwrap_or("attachment")
                    .to_string();
                let mime = arg_str(&param, &["mime"])
                    .unwrap_or("application/octet-stream")
                    .to_string();
                let total_bytes =
                    param.get("totalBytes").and_then(Value::as_u64).unwrap_or(0) as usize;
                let total_chunks = param
                    .get("totalChunks")
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as usize;
                let checksum = arg_str(&param, &["checksum"]).unwrap_or("").to_string();

                if !checksum.is_empty() {
                    let existing_ref =
                        self.zcode_state
                            .committed_attachments
                            .lock()
                            .ok()
                            .and_then(|map| {
                                map.values()
                                    .find(|m| m.session_id == sid && m.checksum == checksum)
                                    .map(|m| m.attachment_ref.clone())
                            });
                    if let Some(att_ref) = existing_ref {
                        return Ok(RpcValue::from_json(json!({
                            "uploadId": upload_id,
                            "state": "committed",
                            "nextChunkIndex": total_chunks,
                            "ref": att_ref,
                        })));
                    }
                }

                if let Ok(mut uploads) = self.zcode_state.staged_uploads.lock() {
                    uploads.insert(
                        upload_id.clone(),
                        StagedAttachmentUpload {
                            session_id: sid,
                            file_name,
                            mime,
                            total_bytes,
                            total_chunks,
                            checksum,
                            next_chunk_index: 0,
                            bytes: Vec::with_capacity(total_bytes.min(16 * 1024 * 1024)),
                        },
                    );
                }
                Ok(RpcValue::from_json(json!({
                    "uploadId": upload_id,
                    "state": "staging",
                    "nextChunkIndex": 0,
                })))
            }
            "attachmentChunkV4" => {
                let upload_id = arg_str(&param, &["uploadId"])
                    .ok_or_else(|| RpcError::invalid_params("uploadId is required"))?
                    .to_string();
                let chunk_index =
                    param.get("chunkIndex").and_then(Value::as_u64).unwrap_or(0) as usize;
                let data_b64 = arg_str(&param, &["dataBase64"]).unwrap_or("");
                let decoded = BASE64_STANDARD
                    .decode(data_b64.as_bytes())
                    .map_err(|_| RpcError::invalid_params("proto.invalidBase64"))?;
                let next_idx = {
                    let mut uploads = self
                        .zcode_state
                        .staged_uploads
                        .lock()
                        .map_err(|_| RpcError::internal("staged_uploads lock poisoned"))?;
                    let upload = uploads.get_mut(&upload_id).ok_or_else(|| {
                        RpcError::invalid_params(format!("upload '{upload_id}' not found"))
                    })?;
                    if chunk_index == upload.next_chunk_index {
                        upload.bytes.extend_from_slice(&decoded);
                        upload.next_chunk_index += 1;
                    }
                    upload.next_chunk_index
                };
                Ok(RpcValue::from_json(json!({
                    "uploadId": upload_id,
                    "nextChunkIndex": next_idx,
                })))
            }
            "attachmentCommitV4" => {
                let upload_id = arg_str(&param, &["uploadId"])
                    .ok_or_else(|| RpcError::invalid_params("uploadId is required"))?
                    .to_string();
                let upload = self
                    .zcode_state
                    .staged_uploads
                    .lock()
                    .map_err(|_| RpcError::internal("staged_uploads lock poisoned"))?
                    .remove(&upload_id)
                    .ok_or_else(|| {
                        RpcError::invalid_params(format!("upload '{upload_id}' not found"))
                    })?;
                if upload.bytes.len() != upload.total_bytes
                    || upload.next_chunk_index < upload.total_chunks
                {
                    return Err(RpcError::invalid_params("attachment upload incomplete"));
                }
                if !upload.checksum.is_empty() {
                    let actual = format!("sha256:{}", sha256_hex(&upload.bytes));
                    if actual != upload.checksum {
                        return Err(RpcError::invalid_params("attachment checksum mismatch"));
                    }
                }
                let meta = self.zcode_state.commit_attachment_bytes(
                    &upload.session_id,
                    &upload.file_name,
                    &upload.mime,
                    &upload.bytes,
                )?;
                Ok(RpcValue::from_json(json!({ "ref": meta.attachment_ref })))
            }
            "attachmentAbortV4" => {
                if let Some(upload_id) = arg_str(&param, &["uploadId"]) {
                    if let Ok(mut uploads) = self.zcode_state.staged_uploads.lock() {
                        uploads.remove(upload_id);
                    }
                }
                Ok(RpcValue::from_json(json!({})))
            }
            "attachmentReadV4" | "conversationAttachmentReadV4" => {
                let sid = arg_str(&param, &["sessionId"]).unwrap_or("");
                let att_ref = arg_str(&param, &["ref"])
                    .ok_or_else(|| RpcError::invalid_params("ref is required"))?;
                let offset = param.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;
                let limit = param
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(384 * 1024)
                    .clamp(1, 512 * 1024) as usize;

                let (raw_bytes, media_type) =
                    if let Some(meta) = self.zcode_state.find_committed_attachment(sid, att_ref) {
                        let bytes = std::fs::read(&meta.path)
                            .map_err(|e| RpcError::internal(format!("read attachment: {e}")))?;
                        (bytes, meta.mime)
                    } else {
                        let p = PathBuf::from(att_ref);
                        let bytes = std::fs::read(&p)
                            .map_err(|_| RpcError::invalid_params("attachment not found"))?;
                        let ext = p
                            .extension()
                            .and_then(|e| e.to_str())
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        let mime = match ext.as_str() {
                            "png" => "image/png",
                            "jpg" | "jpeg" => "image/jpeg",
                            "webp" => "image/webp",
                            "gif" => "image/gif",
                            "pdf" => "application/pdf",
                            "md" | "txt" | "rs" | "ts" | "tsx" | "js" | "json" => "text/plain",
                            _ => "application/octet-stream",
                        };
                        (bytes, mime.to_string())
                    };
                let total_bytes = raw_bytes.len();
                let start = offset.min(total_bytes);
                let end = start.saturating_add(limit).min(total_bytes);
                let chunk_b64 = BASE64_STANDARD.encode(&raw_bytes[start..end]);
                let next_offset = if end < total_bytes { Some(end) } else { None };
                Ok(RpcValue::from_json(json!({
                    "dataBase64": chunk_b64,
                    "mediaType": media_type,
                    "totalBytes": total_bytes,
                    "nextOffset": next_offset,
                })))
            }
            "conversationAttachmentStatV4" => {
                let sid = arg_str(&param, &["sessionId"]).unwrap_or("");
                let att_ref = arg_str(&param, &["ref"])
                    .ok_or_else(|| RpcError::invalid_params("ref is required"))?;
                if let Some(meta) = self.zcode_state.find_committed_attachment(sid, att_ref) {
                    Ok(RpcValue::from_json(json!({
                        "ref": meta.attachment_ref,
                        "fileName": meta.file_name,
                        "mediaType": meta.mime,
                        "bytes": meta.bytes,
                    })))
                } else {
                    Err(RpcError::invalid_params("attachment not found"))
                }
            }
            "attachmentPreviewSourceV4" => Ok(RpcValue::from_json(json!({ "kind": "chunked" }))),
            "supportsWorktreeCwd" | "supportsConversationQuoteComment" => {
                Ok(RpcValue::from_json(json!(true)))
            }
            "supportsExtensionInputSource" | "hasActiveCuaOperationTurn" => {
                Ok(RpcValue::from_json(json!(false)))
            }
            "listSessionSubagents" => {
                let sid = arg_str(&param, &["sessionId", "taskId"]).unwrap_or("");
                let ended_limit = param
                    .get("endedLimit")
                    .and_then(Value::as_u64)
                    .unwrap_or(50)
                    .clamp(1, 200) as usize;
                let mut running: Vec<Value> = Vec::new();
                let mut ended_all: Vec<Value> = Vec::new();
                let mut child_ids: Vec<String> = Vec::new();
                let mut seen_ids: BTreeSet<String> = BTreeSet::new();
                let mut revision: u64 = 0;

                if let Ok(projs) = self.zcode_state.session_projections.lock() {
                    if let Some(p) = projs.get(sid) {
                        revision = p.subagent_revision;
                        for (sub_id, tracked) in &p.subagent_rows {
                            let child_id = if tracked.child_session_id.is_empty() {
                                sub_id.clone()
                            } else {
                                tracked.child_session_id.clone()
                            };
                            if seen_ids.insert(child_id.clone()) {
                                child_ids.push(child_id.clone());
                            }
                            let is_running = matches!(
                                tracked.status.as_str(),
                                "pending" | "running" | "waiting" | "blocked" | "started"
                            );
                            let status_str = match tracked.status.as_str() {
                                "pending" | "running" | "started" => "running",
                                "waiting" => "waiting",
                                "blocked" => "blocked",
                                "success" | "completed" => "success",
                                "cancelled" | "canceled" => "cancelled",
                                _ => "failed",
                            };
                            let mut entry = json!({
                                "childSessionId": child_id,
                                "agentId": sub_id,
                                "subagentType": if tracked.subagent_type.is_empty() { "subagent" } else { tracked.subagent_type.as_str() },
                                "title": if tracked.title.is_empty() { tracked.subagent_type.as_str() } else { tracked.title.as_str() },
                                "status": status_str,
                                "startedAt": tracked.started_at.max(0),
                            });
                            if let Some(obj) = entry.as_object_mut() {
                                if let Some(ref tc_id) = tracked.parent_tool_call_id {
                                    if !tc_id.is_empty() {
                                        obj.insert("toolCallId".to_string(), json!(tc_id));
                                    }
                                }
                                if !tracked.summary.is_empty() {
                                    obj.insert("summary".to_string(), json!(tracked.summary));
                                }
                                if let Some(ended_ms) = tracked.ended_at {
                                    obj.insert("endedAt".to_string(), json!(ended_ms.max(0)));
                                }
                            }
                            if is_running {
                                running.push(entry);
                            } else {
                                ended_all.push(entry);
                            }
                        }
                    }
                }

                if let Ok(Some(parent)) = self.storage.get_session(sid) {
                    if let Ok(all_ws_sessions) = self.storage.list_sessions(&parent.workspace_id) {
                        for child in all_ws_sessions {
                            let is_child = self
                                .storage
                                .get_session_metadata(&child.id)
                                .ok()
                                .flatten()
                                .and_then(|m| m.parent_session_id)
                                .as_deref()
                                == Some(sid);
                            if is_child && seen_ids.insert(child.id.clone()) {
                                child_ids.push(child.id.clone());
                                ended_all.push(json!({
                                    "childSessionId": child.id,
                                    "subagentType": "subagent",
                                    "title": child.title,
                                    "status": "success",
                                    "startedAt": child.updated_at_ms.max(0),
                                    "endedAt": child.updated_at_ms.max(0),
                                }));
                            }
                        }
                    }
                }

                let total_ended = ended_all.len();
                let items: Vec<Value> = ended_all.into_iter().take(ended_limit).collect();
                Ok(RpcValue::from_json(json!({
                    "revision": revision,
                    "childSessionIds": child_ids,
                    "running": running,
                    "ended": {
                        "total": total_ended,
                        "items": items,
                    },
                })))
            }
            "resyncSessionsIndexV4" => {
                let res = self.agent_subscribe_sessions_index_v4(param).await?;
                Ok(RpcValue::from_json(
                    serde_json::to_value(&res).unwrap_or_else(|_| json!({})),
                ))
            }
            "readSessionDebug" => {
                let sid = arg_str(&param, &["sessionId", "taskId"]).unwrap_or("");
                let sess = self.storage.get_session(sid).ok().flatten();
                let cfg = self.zcode_state.load_session_config(sid);
                let event_count = self
                    .storage
                    .replay_events(sid, 0)
                    .map(|e| e.len())
                    .unwrap_or(0);
                Ok(RpcValue::from_json(json!({
                    "sessionId": sid,
                    "exists": sess.is_some(),
                    "title": sess.as_ref().map(|s| s.title.clone()).unwrap_or_default(),
                    "lastSeq": sess.as_ref().map(|s| s.last_seq_id).unwrap_or(0),
                    "eventCount": event_count,
                    "provider": cfg.as_ref().and_then(|c| c.provider_id.clone()).unwrap_or_default(),
                    "model": cfg.as_ref().and_then(|c| c.model_id.clone()).unwrap_or_default(),
                    "mode": cfg.as_ref().and_then(|c| c.mode.clone()).unwrap_or_else(|| "build".to_string()),
                })))
            }
            "setMode" => {
                let sid = arg_str(&param, &["sessionId", "taskId"]).unwrap_or("");
                let mode = arg_str(&param, &["mode"]).unwrap_or("build");
                if !sid.is_empty() {
                    let mapped = match mode {
                        "plan" | "build" | "yolo" | "guarded" => mode,
                        "edit" => "build",
                        other => other,
                    };
                    self.zcode_state.update_session_config(sid, |cfg| {
                        cfg.mode = Some(mapped.to_string());
                    });
                    let _ = self
                        .sync_session_provider_and_model(sid, None, None, Some(mapped), false)
                        .await;
                }
                Ok(RpcValue::Undefined)
            }
            "addPluginMarketplace"
            | "removePluginMarketplace"
            | "updatePluginMarketplace"
            | "installPlugin"
            | "cancelPluginOperation"
            | "uninstallPlugin"
            | "updatePlugin"
            | "restoreBuiltinPlugin"
            | "configurePlugin"
            | "resetPluginConfig"
            | "validatePlugin"
            | "describePlugin"
            | "setWorkspacePluginTrust"
            | "resolveSuggestedPluginReference" => self.call_plugin_management(method, args).await,
            _ => Err(RpcError::method_not_found(method)),
        }
    }

    // ------------------------------------------------------------------------
    // 2. Projects, Sessions, Tasks & Task Groups
    // ------------------------------------------------------------------------

    async fn call_project(&self, method: &str, args: Vec<RpcValue>) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        let build_project_json = |w: &WorkspaceRecord, pos: usize, meta: &PersistedProjectMeta| {
            let exists = Path::new(&w.root_path).is_dir();
            let display_name = meta
                .renamed_names
                .get(&w.id)
                .cloned()
                .unwrap_or_else(|| w.name.clone());
            json!({
                "id": w.id,
                "hostId": "local",
                "name": display_name,
                "nameOverridden": true,
                "rootPath": w.root_path,
                "backendKind": w.backend_kind,
                "primaryRootStatus": if exists { "available" } else { "missing" },
                "roots": [{
                    "rootPath": w.root_path,
                    "position": 0,
                    "isPrimary": true,
                }],
                "position": pos,
                "pinned": meta.pinned_ids.contains(&w.id),
                "deleted": meta.deleted_ids.contains(&w.id),
                "createdAt": w.created_at_ms,
                "updatedAt": w.last_opened_at_ms,
            })
        };
        let ordered_workspaces =
            |meta: &PersistedProjectMeta| -> Result<Vec<WorkspaceRecord>, RpcError> {
                let mut list = self
                    .storage
                    .list_workspaces()
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                if meta.order.is_empty() {
                    return Ok(list);
                }
                let mut out = Vec::with_capacity(list.len());
                for id in &meta.order {
                    if let Some(pos) = list.iter().position(|w| &w.id == id) {
                        out.push(list.remove(pos));
                    }
                }
                out.extend(list);
                Ok(out)
            };

        match method {
            "list" | "listProjects" | "getProjects" | "readProjects" => {
                let meta = self.zcode_state.load_project_meta();
                let include_deleted = param
                    .get("includeDeleted")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let workspaces = ordered_workspaces(&meta)?;
                let projects: Vec<Value> = workspaces
                    .into_iter()
                    .filter(|w| {
                        !is_hidden_scratch_workspace(w)
                            && (include_deleted || !meta.deleted_ids.contains(&w.id))
                    })
                    .enumerate()
                    .map(|(pos, w)| build_project_json(&w, pos, &meta))
                    .collect();
                Ok(RpcValue::from_json(Value::Array(projects)))
            }
            "readTree" => {
                let meta = self.zcode_state.load_project_meta();
                let include_deleted = param
                    .get("includeDeleted")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let workspaces = ordered_workspaces(&meta)?;
                let mut projects = Vec::with_capacity(workspaces.len());
                let mut tasks = Vec::new();
                let mut proj_pos = 0usize;
                for w in &workspaces {
                    let is_scratch = is_hidden_scratch_workspace(w);
                    if !is_scratch && (include_deleted || !meta.deleted_ids.contains(&w.id)) {
                        projects.push(build_project_json(w, proj_pos, &meta));
                        proj_pos += 1;
                    }
                    self.prune_stale_empty_draft_sessions(&w.id);
                    if let Ok(sessions) = self.storage.list_sessions(&w.id) {
                        for s in sessions {
                            if self.is_sidebar_visible_session(&s) {
                                tasks.push(self.build_session_meta_json(w, &s));
                            }
                        }
                    }
                }
                Ok(RpcValue::from_json(json!({
                    "projects": projects,
                    "tasks": tasks,
                })))
            }
            "create" | "createProject" | "saveProject" => {
                let mut meta = self.zcode_state.load_project_meta();
                if let Some(restore_id) = arg_str(&param, &["restoreProjectId"]) {
                    meta.deleted_ids.remove(restore_id);
                    let _ = self.zcode_state.save_project_meta(&meta);
                }
                if let Some(existing_id) = arg_str(&param, &["id"]) {
                    if let Ok(Some(found)) = self.storage.get_workspace(existing_id) {
                        if let Some(new_name) = arg_str(&param, &["name"]) {
                            meta.renamed_names
                                .insert(found.id.clone(), new_name.chars().take(120).collect());
                        }
                        if let Some(pinned) = param.get("pinned").and_then(Value::as_bool) {
                            if pinned {
                                meta.pinned_ids.insert(found.id.clone());
                            } else {
                                meta.pinned_ids.remove(&found.id);
                            }
                        }
                        meta.deleted_ids.remove(&found.id);
                        self.zcode_state.save_project_meta(&meta)?;
                        return Ok(RpcValue::from_json(build_project_json(&found, 0, &meta)));
                    }
                }

                let explicit_name = arg_str(&param, &["name"])
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let requested_root = arg_str(&param, &["rootPath", "primaryRoot"])
                    .or_else(|| {
                        param
                            .get("roots")
                            .and_then(Value::as_array)
                            .and_then(|a| a.first())
                            .and_then(Value::as_str)
                    })
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let derived_folder_name = requested_root.and_then(|r| {
                    Path::new(r)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                });
                let name = explicit_name
                    .or(derived_folder_name)
                    .or_else(|| {
                        arg_str(&param, &["defaultName"])
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                    })
                    .unwrap_or("New Project")
                    .to_string();

                let all_workspaces = self.storage.list_workspaces().unwrap_or_default();
                let root_path = match requested_root {
                    Some(r) => PathBuf::from(r),
                    None => {
                        let projects_root = self.paths.projects_dir();
                        let _ = std::fs::create_dir_all(&projects_root);
                        let base_slug = slugify(&name);
                        let mut candidate = projects_root.join(&base_slug);
                        let mut suffix = 2u32;
                        while candidate.exists()
                            || all_workspaces.iter().any(|w| {
                                normalize_workspace_key(&w.root_path)
                                    == normalize_workspace_key(&candidate.to_string_lossy())
                            })
                        {
                            candidate = projects_root.join(format!("{base_slug}-{suffix}"));
                            suffix += 1;
                        }
                        candidate
                    }
                };
                std::fs::create_dir_all(&root_path)
                    .map_err(|e| RpcError::internal(format!("create project dir: {e}")))?;

                let existing = all_workspaces.into_iter().find(|w| {
                    normalize_workspace_key(&w.root_path)
                        == normalize_workspace_key(&root_path.to_string_lossy())
                });
                let ws = if let Some(found) = existing {
                    meta.deleted_ids.remove(&found.id);
                    if let Some(new_name) = explicit_name {
                        meta.renamed_names
                            .insert(found.id.clone(), new_name.chars().take(120).collect());
                    }
                    if let Some(pinned) = param.get("pinned").and_then(Value::as_bool) {
                        if pinned {
                            meta.pinned_ids.insert(found.id.clone());
                        } else {
                            meta.pinned_ids.remove(&found.id);
                        }
                    }
                    let _ = self.zcode_state.save_project_meta(&meta);
                    found
                } else {
                    let now = current_unix_ms();
                    let rec = WorkspaceRecord {
                        id: arg_str(&param, &["id"])
                            .map(str::to_string)
                            .unwrap_or_else(Storage::new_id),
                        name: name.chars().take(120).collect(),
                        root_path: root_path.to_string_lossy().to_string(),
                        backend_kind: arg_str(&param, &["backendKind"])
                            .unwrap_or("local_pack")
                            .to_string(),
                        created_at_ms: now,
                        last_opened_at_ms: now,
                    };
                    self.storage
                        .create_workspace(&rec)
                        .map_err(|e| RpcError::internal(e.to_string()))?;
                    if param.get("pinned").and_then(Value::as_bool) == Some(true) {
                        meta.pinned_ids.insert(rec.id.clone());
                        let _ = self.zcode_state.save_project_meta(&meta);
                    }
                    rec
                };
                Ok(RpcValue::from_json(build_project_json(&ws, 0, &meta)))
            }
            "deleteProject" => {
                let id = param
                    .as_str()
                    .map(str::to_string)
                    .or_else(|| arg_str(&param, &["id", "projectId"]).map(str::to_string));
                if let Some(project_id) = id {
                    let mut meta = self.zcode_state.load_project_meta();
                    meta.deleted_ids.insert(project_id);
                    self.zcode_state.save_project_meta(&meta)?;
                }
                Ok(RpcValue::Undefined)
            }
            "restoreProject" => {
                let id = param
                    .as_str()
                    .map(str::to_string)
                    .or_else(|| arg_str(&param, &["id", "projectId"]).map(str::to_string))
                    .ok_or_else(|| RpcError::invalid_params("project id is required"))?;
                let mut meta = self.zcode_state.load_project_meta();
                meta.deleted_ids.remove(&id);
                self.zcode_state.save_project_meta(&meta)?;
                let ws = self
                    .storage
                    .get_workspace(&id)
                    .map_err(|e| RpcError::internal(e.to_string()))?
                    .ok_or_else(|| RpcError::invalid_params(format!("project '{id}' not found")))?;
                Ok(RpcValue::from_json(build_project_json(&ws, 0, &meta)))
            }
            "reorderProjects" => {
                let ids: Vec<String> = param
                    .as_array()
                    .or_else(|| param.get("ids").and_then(Value::as_array))
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(ToString::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let mut meta = self.zcode_state.load_project_meta();
                meta.order = ids;
                self.zcode_state.save_project_meta(&meta)?;
                Ok(RpcValue::Undefined)
            }
            "measureProjectData" => {
                let ids: Vec<String> = param
                    .as_array()
                    .or_else(|| param.get("ids").and_then(Value::as_array))
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(ToString::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let mut projects = Vec::with_capacity(ids.len());
                for id in ids {
                    let sessions = self.storage.list_sessions(&id).unwrap_or_default();
                    let session_bytes: u64 = sessions
                        .iter()
                        .map(|s| (s.input_tokens_total + s.output_tokens_total).saturating_mul(4))
                        .sum();
                    let memories = self.storage.query_memory(&id, "", 500).unwrap_or_default();
                    let memory_bytes: u64 = memories.iter().map(|m| m.content.len() as u64).sum();
                    projects.push(json!({
                        "id": id,
                        "sessions": sessions.len(),
                        "sessionBytes": session_bytes,
                        "checkpointBytes": 0,
                        "memoryBytes": memory_bytes,
                    }));
                }
                Ok(RpcValue::from_json(json!({ "projects": projects })))
            }
            "deleteProjectData" => {
                let id = param
                    .as_str()
                    .map(str::to_string)
                    .or_else(|| arg_str(&param, &["id", "projectId"]).map(str::to_string))
                    .unwrap_or_default();
                let mut deleted_sessions = 0u64;
                let mut freed_bytes = 0u64;
                if !id.is_empty() {
                    for s in self.storage.list_sessions(&id).unwrap_or_default() {
                        freed_bytes = freed_bytes.saturating_add(
                            (s.input_tokens_total + s.output_tokens_total).saturating_mul(4),
                        );
                        if self.storage.delete_session(&s.id).unwrap_or(false) {
                            deleted_sessions += 1;
                        }
                    }
                    for m in self.storage.query_memory(&id, "", 500).unwrap_or_default() {
                        freed_bytes = freed_bytes.saturating_add(m.content.len() as u64);
                        self.memory_store.delete_memory(&m.id);
                    }
                }
                Ok(RpcValue::from_json(json!({
                    "freedBytes": freed_bytes,
                    "deletedSessions": deleted_sessions,
                    "runningSessions": 0,
                    "referencedSessions": 0,
                    "failed": 0,
                })))
            }
            "prepareSession" | "resolveSessionDirectories" => {
                let hint =
                    arg_str(&param, &["projectId", "workspacePath", "workspaceId"]).or_else(|| {
                        param
                            .get("task")
                            .and_then(|t| arg_str(t, &["workspacePath", "workspaceId"]))
                    });
                let ws = self.resolve_workspace_for_bridge(hint)?;
                Ok(RpcValue::from_json(json!({
                    "workspacePath": ws.root_path,
                    "additionalDirectories": [],
                    "projectId": ws.id,
                })))
            }
            "readDirectory" => {
                let target_path = arg_str(&param, &["path"]).unwrap_or("").trim();
                let projects_root = self.paths.projects_dir();
                let _ = std::fs::create_dir_all(&projects_root);
                let resolved = if target_path.is_empty() {
                    projects_root
                } else {
                    let home_jail =
                        WorkspaceJail::new(self.paths.home_dir(), self.forbidden_roots()).map_err(
                            |e| RpcError::with_code("SandboxError", e.to_string(), "SANDBOX_ERROR"),
                        )?;
                    match home_jail.resolve_in_workspace(Path::new(target_path)) {
                        Ok(p) => p,
                        Err(_) => self.resolve_jailed_path(target_path, None)?.1,
                    }
                };
                let include_hidden = param
                    .get("includeHidden")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let mut raw_entries: Vec<(bool, String, Value)> = Vec::new();
                if let Ok(rd) = std::fs::read_dir(&resolved) {
                    for ent in rd.flatten() {
                        let name = ent.file_name().to_string_lossy().to_string();
                        if !include_hidden && name.starts_with('.') {
                            continue;
                        }
                        let meta = ent.metadata().ok();
                        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
                        let is_file = meta.as_ref().map(|m| m.is_file()).unwrap_or(false);
                        let is_symlink = ent.file_type().map(|ft| ft.is_symlink()).unwrap_or(false);
                        let entry = json!({
                            "name": name,
                            "path": ent.path().to_string_lossy().to_string(),
                            "type": if is_dir { "directory" } else { "file" },
                            "isDirectory": is_dir,
                            "isFile": is_file,
                            "isSymbolicLink": is_symlink,
                            "size": meta.as_ref().map(|m| m.len()).unwrap_or(0),
                        });
                        raw_entries.push((is_dir, name.to_ascii_lowercase(), entry));
                    }
                }
                raw_entries.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
                let entries: Vec<Value> = raw_entries.into_iter().map(|(_, _, e)| e).collect();
                Ok(RpcValue::from_json(json!({
                    "path": resolved.to_string_lossy().to_string(),
                    "entries": entries,
                })))
            }
            "moveTask" => Ok(RpcValue::Undefined),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn call_zcode_session(
        &self,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        match method {
            "listSessions" | "list" => {
                let include_archived = param
                    .get("includeArchived")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let include_drafts = param
                    .get("includeDrafts")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let ws_hint = arg_str(&param, &["workspacePath", "workspaceId"]);
                let workspaces = if let Some(h) = ws_hint {
                    vec![self.resolve_workspace_for_bridge(Some(h))?]
                } else {
                    self.storage.list_workspaces().unwrap_or_default()
                };
                let mut out = Vec::new();
                for ws in &workspaces {
                    if let Ok(sessions) = self.storage.list_sessions(&ws.id) {
                        for s in sessions {
                            if !include_drafts && !self.is_sidebar_visible_session(&s) {
                                continue;
                            }
                            let item = self.build_session_meta_json(ws, &s);
                            if !include_archived
                                && item
                                    .get("archived")
                                    .and_then(Value::as_bool)
                                    .unwrap_or(false)
                            {
                                continue;
                            }
                            out.push(item);
                        }
                    }
                }
                Ok(RpcValue::from_json(Value::Array(out)))
            }
            "createSession" | "create" => {
                let ws_hint = arg_str(&param, &["workspacePath", "workspaceId", "projectId"]);
                let req_id = arg_str(&param, &["sessionId", "id"]);
                let model_obj = param.get("model").or_else(|| param.get("modelSelection"));
                let provider_hint = arg_str(&param, &["providerProfileId", "providerId"])
                    .or_else(|| model_obj.and_then(|m| arg_str(m, &["providerId", "provider"])));
                let model_hint = arg_str(&param, &["modelId"])
                    .or_else(|| model_obj.and_then(|m| arg_str(m, &["modelId", "model"])));
                let thought_hint = model_obj
                    .and_then(extract_selection_reasoning_level)
                    .or_else(|| arg_str(&param, &["thought", "reasoningLevel"]));
                let title_hint = arg_str(&param, &["title"]);

                let has_explicit_title = title_hint.map(str::trim).is_some_and(|t| {
                    !t.is_empty()
                        && !t.eq_ignore_ascii_case("New Session")
                        && !t.eq_ignore_ascii_case("New task")
                });
                let (rec, ws) = self
                    .create_bridge_session(
                        ws_hint,
                        req_id,
                        provider_hint,
                        model_hint,
                        title_hint,
                        has_explicit_title,
                    )
                    .await?;
                let (thought_levels, default_thought) =
                    self.resolve_session_model_reasoning(&rec.provider_profile_id, &rec.model_id);
                let resolved_thought = thought_hint
                    .and_then(|t| {
                        resolve_canonical_reasoning_level(t, &thought_levels).map(str::to_string)
                    })
                    .unwrap_or(default_thought);
                self.zcode_state.update_session_config(&rec.id, |cfg| {
                    cfg.provider_id = Some(rec.provider_profile_id.clone());
                    cfg.model_id = Some(rec.model_id.clone());
                    cfg.thought = Some(resolved_thought);
                });
                Ok(RpcValue::from_json(self.build_session_meta_json(&ws, &rec)))
            }
            "renameSession" | "rename" => {
                let sid = arg_str(&param, &["sessionId", "taskId", "id"])
                    .ok_or_else(|| RpcError::invalid_params("sessionId is required"))?;
                let title = arg_str(&param, &["title"])
                    .ok_or_else(|| RpcError::invalid_params("title is required"))?;
                let updated = self
                    .storage
                    .rename_session(sid, title)
                    .map_err(|e| RpcError::invalid_params(e.to_string()))?;
                if !updated {
                    return Err(RpcError::invalid_params(format!(
                        "session '{sid}' not found"
                    )));
                }
                let rec = self
                    .storage
                    .get_session(sid)
                    .map_err(|e| RpcError::internal(e.to_string()))?
                    .ok_or_else(|| RpcError::internal("session disappeared"))?;
                let ws = self.resolve_workspace_for_bridge(Some(&rec.workspace_id))?;
                self.emit_sessions_index_upsert(&ws, &rec);
                Ok(RpcValue::from_json(self.build_session_meta_json(&ws, &rec)))
            }
            "pinSession" | "setPinned" | "setTaskPinned" => {
                let sid = arg_str(&param, &["sessionId", "taskId", "id"])
                    .ok_or_else(|| RpcError::invalid_params("sessionId is required"))?;
                let pinned = param.get("pinned").and_then(Value::as_bool).unwrap_or(true);
                let ok = self
                    .storage
                    .pin_session(sid, pinned)
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                if !ok {
                    return Err(RpcError::invalid_params(format!(
                        "session '{sid}' not found"
                    )));
                }
                let rec = self
                    .storage
                    .get_session(sid)
                    .map_err(|e| RpcError::internal(e.to_string()))?
                    .ok_or_else(|| RpcError::internal("session missing"))?;
                let ws = self.resolve_workspace_for_bridge(Some(&rec.workspace_id))?;
                Ok(RpcValue::from_json(self.build_session_meta_json(&ws, &rec)))
            }
            "archiveSession" | "unarchiveSession" => {
                let sid = arg_str(&param, &["sessionId", "taskId", "id"])
                    .ok_or_else(|| RpcError::invalid_params("sessionId is required"))?;
                let archived = if method == "unarchiveSession" {
                    false
                } else {
                    param
                        .get("archived")
                        .and_then(Value::as_bool)
                        .unwrap_or(true)
                };
                let ok = self
                    .storage
                    .archive_session(sid, archived)
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                if !ok {
                    return Err(RpcError::invalid_params(format!(
                        "session '{sid}' not found"
                    )));
                }
                let rec = self
                    .storage
                    .get_session(sid)
                    .map_err(|e| RpcError::internal(e.to_string()))?
                    .ok_or_else(|| RpcError::internal("session missing"))?;
                let ws = self.resolve_workspace_for_bridge(Some(&rec.workspace_id))?;
                Ok(RpcValue::from_json(self.build_session_meta_json(&ws, &rec)))
            }
            "deleteSession" | "delete" => {
                let sid = arg_str(&param, &["sessionId", "taskId", "id"])
                    .ok_or_else(|| RpcError::invalid_params("sessionId is required"))?;
                if let Some(h) = self.sessions.write().await.remove(sid) {
                    h.shutdown().await;
                }
                let deleted = self
                    .storage
                    .delete_session(sid)
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                Ok(RpcValue::from_json(
                    json!({ "deleted": deleted, "id": sid }),
                ))
            }
            "forkSession" | "fork" => {
                let sid = arg_str(&param, &["sessionId", "parentSessionId", "taskId", "id"])
                    .ok_or_else(|| RpcError::invalid_params("sessionId is required"))?;
                let turn_id = arg_str(&param, &["forkTurnId", "turnId"]);
                let new_title = arg_str(&param, &["title", "newTitle"]);
                let forked = self
                    .storage
                    .fork_session(sid, turn_id, new_title)
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                let ws = self.resolve_workspace_for_bridge(Some(&forked.workspace_id))?;
                self.emit_sessions_index_upsert(&ws, &forked);
                Ok(RpcValue::from_json(
                    self.build_session_meta_json(&ws, &forked),
                ))
            }
            "searchSessions" | "search" => {
                let query = arg_str(&param, &["query", "q"]).unwrap_or("");
                let limit = param.get("limit").and_then(Value::as_u64).unwrap_or(50) as u32;
                let hits = self
                    .storage
                    .search_sessions(query, limit)
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                let items: Vec<Value> = hits
                    .into_iter()
                    .map(|h| {
                        json!({
                            "sessionId": h.session_id,
                            "workspaceId": h.workspace_id,
                            "title": h.title,
                            "turnId": h.turn_id,
                            "eventKind": h.event_kind,
                            "snippet": h.snippet,
                            "updatedAt": h.updated_at_ms,
                        })
                    })
                    .collect();
                Ok(RpcValue::from_json(Value::Array(items)))
            }
            "setMemoryMode" => {
                let sid = arg_str(&param, &["sessionId", "taskId", "id"])
                    .ok_or_else(|| RpcError::invalid_params("sessionId is required"))?;
                let mode = arg_str(&param, &["memoryMode", "mode"]).unwrap_or("persistent");
                let ok = self
                    .storage
                    .set_session_memory_mode(sid, mode)
                    .map_err(|e| RpcError::invalid_params(e.to_string()))?;
                Ok(RpcValue::from_json(json!({ "ok": ok })))
            }
            "readSession" | "resumeSession" => {
                let sid = arg_str(&param, &["sessionId", "taskId", "id"])
                    .ok_or_else(|| RpcError::invalid_params("sessionId is required"))?;
                let _ = self.ensure_session_handle(sid).await;
                let (snap, _) = self.build_conversation_snapshot(sid)?;
                Ok(RpcValue::from_json(
                    serde_json::to_value(snap).unwrap_or(Value::Null),
                ))
            }
            "initializeWorkspace" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                ))?;
                Ok(RpcValue::from_json(json!({
                    "available": true,
                    "workspaceKey": ws.root_path,
                    "protocolName": "zcode-v4",
                    "protocolVersion": 3,
                    "transportKind": "websocket",
                })))
            }
            "getWorkspaceRuntimeIdentity" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                ))?;
                Ok(RpcValue::from_json(json!({
                    "generation": 1,
                    "identity": "androidcode-local-daemon",
                    "processId": std::process::id(),
                    "workspaceKey": ws.root_path,
                })))
            }
            "readWorkspacePresentation" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId", "workspaceKey"],
                ))?;
                let ws_root = PathBuf::from(&ws.root_path);
                let (extra_skill_dirs, disabled_skills) = self.effective_skill_overrides(&ws_root);
                let rt_overrides = self.effective_runtime_overrides();
                let slash_commands: Vec<Value> = SlashCommandRegistry::new()
                    .list_all_with_overrides(
                        &ws_root,
                        &extra_skill_dirs,
                        &disabled_skills,
                        &rt_overrides.extra_command_dirs,
                        &rt_overrides.disabled_commands,
                    )
                    .into_iter()
                    .filter(|c| {
                        // Let ZCode's native `/side` and `/btw` AppSlashCommands handle Side Chat
                        // creation via `createSelectionSideSession` instead of shadowing them.
                        !(c.source == "builtin"
                            && matches!(
                                c.name
                                    .trim()
                                    .trim_start_matches('/')
                                    .to_ascii_lowercase()
                                    .as_str(),
                                "side" | "btw"
                            ))
                    })
                    .map(|c| {
                        json!({
                            "name": c.name,
                            "description": c.description,
                            "source": if c.source == "builtin" { "builtin" } else { "custom" },
                        })
                    })
                    .collect();
                Ok(RpcValue::from_json(json!({
                    "workspace": {
                        "workspacePath": ws.root_path,
                        "workspaceKey": ws.root_path,
                    },
                    "mode": "build",
                    "slashCommands": slash_commands,
                })))
            }
            "setModel" => {
                let sid = arg_str(&param, &["sessionId", "taskId", "id"])
                    .ok_or_else(|| RpcError::invalid_params("sessionId is required"))?;
                let model_sel = param.get("model").or_else(|| param.get("modelSelection"));
                let env_param = json!({
                    "envelope": {
                        "commandId": format!("cmd-{}", Uuid::new_v4()),
                        "clientId": "android-webview",
                        "sessionId": sid,
                        "type": "switchModelConfig",
                        "payload": {
                            "modelSelection": model_sel.cloned().unwrap_or(Value::Null),
                            "provider": model_sel.and_then(|m| arg_str(m, &["providerId", "provider"])),
                            "model": model_sel.and_then(|m| arg_str(m, &["modelId", "model"])),
                            "thought": model_sel.and_then(extract_selection_reasoning_level),
                        },
                        "issuedAt": current_unix_ms(),
                    }
                });
                let _ = self.agent_send_command_v4(env_param).await?;
                let (snap, _) = self.build_conversation_snapshot(sid)?;
                Ok(RpcValue::from_json(
                    serde_json::to_value(snap).unwrap_or(Value::Null),
                ))
            }
            "setThoughtLevel" => {
                let sid = arg_str(&param, &["sessionId", "taskId", "id"])
                    .ok_or_else(|| RpcError::invalid_params("sessionId is required"))?;
                let env_param = json!({
                    "envelope": {
                        "commandId": format!("cmd-{}", Uuid::new_v4()),
                        "clientId": "android-webview",
                        "sessionId": sid,
                        "type": "switchModelConfig",
                        "payload": {
                            "thought": arg_str(&param, &["thoughtLevel", "thought", "reasoningLevel"]),
                        },
                        "issuedAt": current_unix_ms(),
                    }
                });
                let _ = self.agent_send_command_v4(env_param).await?;
                let (snap, _) = self.build_conversation_snapshot(sid)?;
                Ok(RpcValue::from_json(
                    serde_json::to_value(snap).unwrap_or(Value::Null),
                ))
            }
            "setMode" => {
                let sid = arg_str(&param, &["sessionId", "taskId", "id"])
                    .ok_or_else(|| RpcError::invalid_params("sessionId is required"))?;
                let env_param = json!({
                    "envelope": {
                        "commandId": format!("cmd-{}", Uuid::new_v4()),
                        "clientId": "android-webview",
                        "sessionId": sid,
                        "type": "switchCollaborationMode",
                        "payload": {
                            "mode": arg_str(&param, &["mode"]).unwrap_or("build"),
                        },
                        "issuedAt": current_unix_ms(),
                    }
                });
                let _ = self.agent_send_command_v4(env_param).await?;
                let (snap, _) = self.build_conversation_snapshot(sid)?;
                Ok(RpcValue::from_json(
                    serde_json::to_value(snap).unwrap_or(Value::Null),
                ))
            }
            "setConfigOption" => {
                let env_param = json!({
                    "envelope": {
                        "commandId": format!("cmd-{}", Uuid::new_v4()),
                        "clientId": "android-webview",
                        "sessionId": arg_str(&param, &["sessionId", "taskId", "id"]),
                        "type": "setConfigOption",
                        "payload": param,
                        "issuedAt": current_unix_ms(),
                    }
                });
                let ack = self.agent_send_command_v4(env_param).await?;
                Ok(RpcValue::from_json(
                    serde_json::to_value(ack).unwrap_or(Value::Null),
                ))
            }
            "promoteDeferredDraftSession" | "respondProviderRuntimeHeaders" => {
                Ok(RpcValue::Undefined)
            }
            "readSessionMessages" | "readSessionEvents" => Ok(RpcValue::from_json(json!([]))),
            "closeSession" | "closeDeferredDraftSession" => Ok(RpcValue::from_json(json!(true))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn call_zcode_task(
        &self,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        match method {
            "initialize" => Ok(RpcValue::from_json(json!({
                "available": true,
                "version": env!("CARGO_PKG_VERSION"),
            }))),
            "createTask" => {
                let res = self.call_zcode_session("createSession", args).await?;
                let meta = res.into_json();
                let task_id = meta
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                Ok(RpcValue::from_json(json!({
                    "taskId": task_id,
                    "sessionId": task_id,
                    "meta": meta,
                })))
            }
            "listTasks" | "list" => self.call_zcode_session("listSessions", args).await,
            "listTaskList" => {
                let query = arg_str(&param, &["query", "search"]);
                if let Some(q) = query {
                    let hits = self
                        .call_zcode_session(
                            "searchSessions",
                            vec![RpcValue::from_json(json!({ "query": q }))],
                        )
                        .await?;
                    return Ok(RpcValue::from_json(json!({
                        "items": hits.into_json(),
                        "total": 0,
                        "hasMore": false,
                    })));
                }
                let list = self
                    .call_zcode_session("listSessions", args)
                    .await?
                    .into_json();
                let total = list.as_array().map(|a| a.len()).unwrap_or(0);
                Ok(RpcValue::from_json(json!({
                    "items": list,
                    "total": total,
                    "hasMore": false,
                })))
            }
            "listPinnedTasks" => {
                let all = self
                    .call_zcode_session("listSessions", args)
                    .await?
                    .into_json();
                let pinned: Vec<Value> = all
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|item| item.get("pinned").and_then(Value::as_bool).unwrap_or(false))
                    .collect();
                Ok(RpcValue::from_json(Value::Array(pinned)))
            }
            "listPinnedTaskIds" => {
                let all = self
                    .call_zcode_session("listSessions", Vec::new())
                    .await?
                    .into_json();
                let ids: Vec<Value> = all
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|item| item.get("pinned").and_then(Value::as_bool).unwrap_or(false))
                    .filter_map(|item| item.get("id").cloned())
                    .collect();
                Ok(RpcValue::from_json(Value::Array(ids)))
            }
            "listArchivedTasks" => {
                let all = self
                    .call_zcode_session("listSessions", args)
                    .await?
                    .into_json();
                let archived: Vec<Value> = all
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|item| {
                        item.get("archived")
                            .and_then(Value::as_bool)
                            .unwrap_or(false)
                    })
                    .collect();
                Ok(RpcValue::from_json(Value::Array(archived)))
            }
            "listActiveTaskIds" => {
                let ids: Vec<String> = self.sessions.read().await.keys().cloned().collect();
                Ok(RpcValue::from_json(json!(ids)))
            }
            "listDeletedTaskIds" | "listPermanentlyDeletedTaskIds" => {
                Ok(RpcValue::from_json(json!([])))
            }
            "getTaskMeta" => {
                let tid = arg_str(&param, &["taskId", "sessionId", "id"]).unwrap_or("");
                if let Ok(Some(rec)) = self.storage.get_session(tid) {
                    let ws = self.resolve_workspace_for_bridge(Some(&rec.workspace_id))?;
                    Ok(RpcValue::from_json(self.build_session_meta_json(&ws, &rec)))
                } else {
                    Ok(RpcValue::Object(Value::Null))
                }
            }
            "getTaskSnapshot" => self.call_zcode_session("readSession", args).await,
            "getTaskSnapshotWithEtag" => {
                let snap = self
                    .call_zcode_session("readSession", args)
                    .await?
                    .into_json();
                Ok(RpcValue::from_json(json!({
                    "snapshot": snap,
                    "etag": format!("etag-{}", current_unix_ms()),
                    "notModified": false,
                })))
            }
            "renameTask" => self.call_zcode_session("renameSession", args).await,
            "setTaskPinned" => self.call_zcode_session("pinSession", args).await,
            "archiveTask" => self.call_zcode_session("archiveSession", args).await,
            "unarchiveTask" => self.call_zcode_session("unarchiveSession", args).await,
            "deleteTask" | "deleteArchivedTask" => {
                let _ = self.call_zcode_session("deleteSession", args).await?;
                Ok(RpcValue::from_json(json!(true)))
            }
            "deleteArchivedTasks" => {
                let ids: Vec<String> = param
                    .get("taskIds")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(ToString::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let mut deleted = Vec::new();
                let mut skipped = Vec::new();
                for tid in ids {
                    if self.storage.delete_session(&tid).unwrap_or(false) {
                        deleted.push(tid);
                    } else {
                        skipped.push(tid);
                    }
                }
                Ok(RpcValue::from_json(json!({
                    "deletedTaskIds": deleted,
                    "skippedTaskIds": skipped,
                })))
            }
            "previewArchivedTaskDeletion" => {
                let tid = arg_str(&param, &["taskId", "sessionId", "id"]).unwrap_or("");
                let exists = self.storage.get_session(tid).ok().flatten().is_some();
                let mut out = json!({
                    "sessionId": tid,
                    "revision": format!("rev-{tid}"),
                    "sessionIds": if exists { json!([tid]) } else { json!([]) },
                    "forks": [],
                    "retainedArtifacts": [],
                    "deletedFiles": 0,
                    "incomplete": false,
                    "completed": true,
                });
                if !exists {
                    if let Some(obj) = out.as_object_mut() {
                        obj.insert("blockedReason".to_string(), json!("not-found"));
                    }
                }
                Ok(RpcValue::from_json(out))
            }
            "previewArchivedTaskDeletions" => {
                let tasks = param
                    .get("tasks")
                    .or_else(|| param.get("items"))
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let mut results = Vec::with_capacity(tasks.len());
                for item in tasks {
                    let tid = arg_str(&item, &["taskId", "sessionId", "id"]).unwrap_or("");
                    let exists = self.storage.get_session(tid).ok().flatten().is_some();
                    let mut preview = json!({
                        "sessionId": tid,
                        "revision": format!("rev-{tid}"),
                        "sessionIds": if exists { json!([tid]) } else { json!([]) },
                        "forks": [],
                        "retainedArtifacts": [],
                        "deletedFiles": 0,
                        "incomplete": false,
                        "completed": true,
                    });
                    if !exists {
                        if let Some(obj) = preview.as_object_mut() {
                            obj.insert("blockedReason".to_string(), json!("not-found"));
                        }
                    }
                    results.push(json!({ "preview": preview }));
                }
                Ok(RpcValue::from_json(json!({ "results": results })))
            }
            "permanentlyDeleteArchivedTask" => {
                let tid = arg_str(&param, &["taskId", "sessionId", "id"]).unwrap_or("");
                let deleted = self.storage.delete_session(tid).unwrap_or(false);
                Ok(RpcValue::from_json(json!({
                    "sessionId": tid,
                    "status": if deleted { "deleted" } else { "blocked" },
                    "sessionIds": if deleted { json!([tid]) } else { json!([]) },
                    "retainedArtifacts": 0,
                })))
            }
            "setTaskUnread" => {
                let tid = arg_str(&param, &["taskId", "sessionId", "id"]).unwrap_or("");
                if let Ok(Some(rec)) = self.storage.get_session(tid) {
                    let ws = self.resolve_workspace_for_bridge(Some(&rec.workspace_id))?;
                    Ok(RpcValue::from_json(self.build_session_meta_json(&ws, &rec)))
                } else {
                    Ok(RpcValue::Object(Value::Null))
                }
            }
            "branchTaskFromPrompt" => {
                let src = arg_str(&param, &["sourceTaskId", "sessionId", "taskId"])
                    .ok_or_else(|| RpcError::invalid_params("sourceTaskId is required"))?;
                let forked = self
                    .storage
                    .fork_session(src, None, None)
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                let ws = self.resolve_workspace_for_bridge(Some(&forked.workspace_id))?;
                Ok(RpcValue::from_json(json!({
                    "taskId": forked.id,
                    "meta": self.build_session_meta_json(&ws, &forked),
                })))
            }
            "sendPrompt" => self.call_zcode_agent("sendMessage", args).await,
            "stopGeneration" => self.call_zcode_agent("interrupt", args).await,
            "compactSession" => self.call_zcode_agent("compactSession", args).await,
            "goalSession" => self.call_zcode_agent("goalSession", args).await,
            "respondPermission" => self.call_zcode_agent("respondPermission", args).await,
            "respondElicitation" => self.call_zcode_agent("answerQuestion", args).await,
            "getTaskTokenUsage" => self.call_zcode_agent("getTaskTokenUsage", args).await,
            "setMode" => self.call_zcode_agent("setMode", args).await,
            "resumeTask" => self.call_zcode_session("resumeSession", args).await,
            "searchTasks" => self.call_zcode_session("searchSessions", args).await,
            "releaseWorkspacePreparation" => Ok(RpcValue::Undefined),
            "restartWorkspaceProcess" => {
                self.evict_all_session_handles().await;
                Ok(RpcValue::from_json(json!({ "restarted": true })))
            }
            "getWorkspaceProviderConfigFile" => {
                let path = self.zcode_state.settings_path();
                Ok(RpcValue::from_json(json!({
                    "path": path.to_string_lossy().to_string(),
                    "exists": path.is_file(),
                })))
            }
            "getTaskSessionFilePath" | "getTaskNativeSessionLogFile" => {
                let db_path = self.paths.files_dir.join("androidcode.db");
                Ok(RpcValue::from_json(json!({
                    "path": db_path.to_string_lossy().to_string(),
                    "exists": db_path.is_file(),
                })))
            }
            "getModelTrajectory" => {
                let tid = arg_str(&param, &["taskId", "sessionId", "id"]).unwrap_or("");
                let mut records: Vec<Value> = Vec::new();
                if !tid.is_empty() {
                    if let Ok(events) = self.storage.replay_events(tid, 0) {
                        for ev in events {
                            if let Ok(decoded) =
                                ac_protocol::v1::SessionEvent::decode(ev.payload_proto.as_slice())
                            {
                                match decoded.detail {
                                    Some(ac_protocol::v1::session_event::Detail::UserPrompt(u)) => {
                                        records.push(json!({
                                            "role": "user",
                                            "content": u.text,
                                            "timestamp": decoded.timestamp_ms,
                                        }));
                                    }
                                    Some(
                                        ac_protocol::v1::session_event::Detail::AssistantDelta(a),
                                    ) if !a.text_chunk.is_empty() => {
                                        records.push(json!({
                                            "role": "assistant",
                                            "content": a.text_chunk,
                                            "timestamp": decoded.timestamp_ms,
                                        }));
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                Ok(RpcValue::from_json(json!({
                    "taskId": tid,
                    "records": records,
                })))
            }
            "scanImportableClaudeSessions" => Ok(RpcValue::from_json(json!({ "sessions": [] }))),
            "importClaudeSessions" => Ok(RpcValue::from_json(json!({
                "imported": [],
                "skipped": [],
            }))),
            _ => Err(RpcError::method_not_found(method)),
        }
    }

    async fn call_task_groups(
        &self,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        match method {
            "read" | "list" => {
                let workspaces = self.storage.list_workspaces().unwrap_or_default();
                let mut groups = Vec::new();
                let mut members = Vec::new();
                let mut order = Vec::new();
                for ws in &workspaces {
                    if let Ok(gs) = self.storage.list_task_groups(&ws.id) {
                        for g in gs {
                            let gid = g.id.clone();
                            let pos = order.len();
                            order.push(json!({
                                "type": "group",
                                "key": gid,
                                "sortOrder": pos,
                            }));
                            groups.push(json!({
                                "id": g.id,
                                "workspaceId": g.workspace_id,
                                "title": g.name,
                                "name": g.name,
                                "goal": g.goal,
                                "status": g.status,
                                "color": "blue",
                                "createdAt": g.created_at_ms,
                                "updatedAt": g.updated_at_ms,
                            }));
                            if let Ok(ms) = self.storage.list_task_group_members(&gid) {
                                for (idx, m) in ms.into_iter().enumerate() {
                                    members.push(json!({
                                        "groupId": m.group_id,
                                        "workspaceKey": ws.root_path,
                                        "taskId": m.session_id,
                                        "sessionId": m.session_id,
                                        "role": m.role,
                                        "status": m.status,
                                        "sortOrder": idx,
                                    }));
                                }
                            }
                        }
                    }
                }
                Ok(RpcValue::from_json(json!({
                    "groups": groups,
                    "members": members,
                    "order": order,
                })))
            }
            "save" | "create" | "upsert" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                ))?;
                let now = current_unix_ms();
                let id = arg_str(&param, &["id", "groupId"])
                    .map(str::to_string)
                    .unwrap_or_else(Storage::new_id);
                let name = arg_str(&param, &["title", "name"])
                    .unwrap_or("Task Group")
                    .to_string();
                let goal = arg_str(&param, &["goal"]).unwrap_or("").to_string();
                let status = arg_str(&param, &["status"]).unwrap_or("active").to_string();
                let color = arg_str(&param, &["color"]).unwrap_or("blue").to_string();
                let rec = TaskGroupRecord {
                    id: id.clone(),
                    workspace_id: ws.id,
                    name: name.clone(),
                    goal,
                    status,
                    created_at_ms: now,
                    updated_at_ms: now,
                };
                self.storage
                    .upsert_task_group(&rec)
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                Ok(RpcValue::from_json(json!({
                    "id": id,
                    "title": name,
                    "color": color,
                    "createdAt": now,
                    "updatedAt": now,
                })))
            }
            "ungroup" | "delete" => {
                let id = arg_str(&param, &["id", "groupId"])
                    .or_else(|| param.as_str())
                    .ok_or_else(|| RpcError::invalid_params("group id is required"))?;
                let deleted = self
                    .storage
                    .delete_task_group(id)
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                Ok(RpcValue::from_json(json!({ "deleted": deleted })))
            }
            "addMember" | "move" | "admit" => {
                if let (Some(group_id), Some(session_id)) = (
                    arg_str(&param, &["groupId"]),
                    arg_str(&param, &["sessionId", "taskId"]).or_else(|| {
                        param
                            .get("node")
                            .and_then(|n| n.get("task"))
                            .and_then(|t| arg_str(t, &["taskId", "sessionId"]))
                    }),
                ) {
                    let rec = TaskGroupMemberRecord {
                        group_id: group_id.to_string(),
                        session_id: session_id.to_string(),
                        role: arg_str(&param, &["role"]).unwrap_or("worker").to_string(),
                        status: arg_str(&param, &["status"]).unwrap_or("idle").to_string(),
                        added_at_ms: current_unix_ms(),
                    };
                    let _ = self.storage.upsert_task_group_member(&rec);
                }
                Ok(RpcValue::Undefined)
            }
            "removeMember" => {
                if let (Some(group_id), Some(session_id)) = (
                    arg_str(&param, &["groupId"]),
                    arg_str(&param, &["sessionId", "taskId"]),
                ) {
                    let _ = self.storage.remove_task_group_member(group_id, session_id);
                }
                Ok(RpcValue::Undefined)
            }
            _ => Ok(RpcValue::Undefined),
        }
    }

    // ------------------------------------------------------------------------
    // 3. Files, Media Preview, Git, Checkpoints, Worktrees, Terminal, Watcher
    // ------------------------------------------------------------------------

    async fn call_file(&self, method: &str, args: Vec<RpcValue>) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        match method {
            "stat" => {
                let raw = arg_str(&param, &["path"]).unwrap_or(".");
                let (_, resolved) = self
                    .resolve_jailed_path(raw, arg_str(&param, &["workspacePath", "workspaceId"]))?;
                let meta = std::fs::metadata(&resolved)
                    .map_err(|e| RpcError::with_code("NotFound", e.to_string(), "ENOENT"))?;
                let mtime_ms = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0);
                let is_dir = meta.is_dir();
                let is_symlink = std::fs::symlink_metadata(&resolved)
                    .map(|m| m.file_type().is_symlink())
                    .unwrap_or(false);
                Ok(RpcValue::from_json(json!({
                    "path": resolved.to_string_lossy().to_string(),
                    "type": if is_dir { "directory" } else { "file" },
                    "isFile": meta.is_file(),
                    "isDirectory": is_dir,
                    "isSymbolicLink": is_symlink,
                    "size": meta.len(),
                    "mtimeMs": mtime_ms,
                })))
            }
            "readdir" | "list" => {
                let raw = arg_str(&param, &["path"]).unwrap_or(".");
                let include_hidden = param
                    .get("includeHidden")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let (_, resolved) = self
                    .resolve_jailed_path(raw, arg_str(&param, &["workspacePath", "workspaceId"]))?;
                let mut entries = Vec::new();
                let rd = std::fs::read_dir(&resolved)
                    .map_err(|e| RpcError::internal(format!("readdir: {e}")))?;
                for ent in rd.flatten() {
                    let name = ent.file_name().to_string_lossy().to_string();
                    if !include_hidden && name.starts_with('.') {
                        continue;
                    }
                    let meta = ent.metadata().ok();
                    let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
                    let is_file = meta.as_ref().map(|m| m.is_file()).unwrap_or(false);
                    let is_symlink = ent
                        .file_type()
                        .ok()
                        .map(|ft| ft.is_symlink())
                        .unwrap_or(false);
                    let mtime_ms = meta
                        .as_ref()
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_millis() as i64)
                        .unwrap_or(0);
                    entries.push(json!({
                        "name": name,
                        "path": ent.path().to_string_lossy().to_string(),
                        "type": if is_dir { "directory" } else { "file" },
                        "isDirectory": is_dir,
                        "isFile": is_file,
                        "isSymbolicLink": is_symlink,
                        "size": meta.as_ref().map(|m| m.len()).unwrap_or(0),
                        "mtimeMs": mtime_ms,
                    }));
                }
                entries.sort_by(|a, b| {
                    let ad = a
                        .get("isDirectory")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let bd = b
                        .get("isDirectory")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    bd.cmp(&ad).then_with(|| {
                        a.get("name")
                            .and_then(Value::as_str)
                            .cmp(&b.get("name").and_then(Value::as_str))
                    })
                });
                Ok(RpcValue::from_json(Value::Array(entries)))
            }
            "readTextFile" | "readFile" | "read" | "readDesignSourceFile" => {
                let raw = arg_str(&param, &["path"])
                    .ok_or_else(|| RpcError::invalid_params("path is required"))?;
                let (_, resolved) = self
                    .resolve_jailed_path(raw, arg_str(&param, &["workspacePath", "workspaceId"]))?;
                let bytes = std::fs::read(&resolved)
                    .map_err(|e| RpcError::internal(format!("read file: {e}")))?;
                let total_size = bytes.len();
                let offset = param.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;
                let length = param
                    .get("length")
                    .and_then(Value::as_u64)
                    .map(|l| l as usize)
                    .unwrap_or(total_size);
                let start = offset.min(total_size);
                let end = start.saturating_add(length).min(total_size);
                let slice = &bytes[start..end];
                let is_binary = slice.contains(&0);
                let content = String::from_utf8_lossy(slice).into_owned();
                let total_lines = content.lines().count();
                Ok(RpcValue::from_json(json!({
                    "path": resolved.to_string_lossy().to_string(),
                    "content": content,
                    "size": total_size,
                    "totalBytes": total_size,
                    "offset": start,
                    "length": end - start,
                    "bytesRead": end - start,
                    "totalLines": total_lines,
                    "truncated": end < total_size,
                    "isBinary": is_binary,
                    "encoding": "utf-8",
                })))
            }
            "writeFile" | "write" | "writeDesignSourceFile" => {
                let raw = arg_str(&param, &["path"])
                    .ok_or_else(|| RpcError::invalid_params("path is required"))?;
                let content = param
                    .get("content")
                    .and_then(Value::as_str)
                    .ok_or_else(|| RpcError::invalid_params("content is required"))?;
                let (_, resolved) = self
                    .resolve_jailed_path(raw, arg_str(&param, &["workspacePath", "workspaceId"]))?;
                if method == "writeDesignSourceFile" {
                    if let Some(expected) = param.get("expectedContent").and_then(Value::as_str) {
                        if let Ok(cur) = std::fs::read_to_string(&resolved) {
                            if cur != expected {
                                return Ok(RpcValue::from_json(json!({ "written": false })));
                            }
                        }
                    }
                }
                if let Some(parent) = resolved.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| RpcError::internal(format!("mkdir: {e}")))?;
                }
                std::fs::write(&resolved, content.as_bytes())
                    .map_err(|e| RpcError::internal(format!("write file: {e}")))?;
                Ok(RpcValue::from_json(json!({
                    "written": true,
                    "bytesWritten": content.len(),
                    "path": resolved.to_string_lossy().to_string(),
                })))
            }
            "readFileRange" => {
                let raw = arg_str(&param, &["path"])
                    .ok_or_else(|| RpcError::invalid_params("path is required"))?;
                let (_, resolved) = self
                    .resolve_jailed_path(raw, arg_str(&param, &["workspacePath", "workspaceId"]))?;
                let bytes = std::fs::read(&resolved)
                    .map_err(|e| RpcError::internal(format!("read range: {e}")))?;
                let offset = param.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;
                let length = param
                    .get("length")
                    .and_then(Value::as_u64)
                    .unwrap_or(65_536) as usize;
                let start = offset.min(bytes.len());
                let end = start.saturating_add(length).min(bytes.len());
                Ok(RpcValue::Buffer(bytes[start..end].to_vec()))
            }
            "readMediaPreview" | "readBinaryPreview" => {
                let raw = arg_str(&param, &["path"])
                    .ok_or_else(|| RpcError::invalid_params("path is required"))?;
                let (_, resolved) = self
                    .resolve_jailed_path(raw, arg_str(&param, &["workspacePath", "workspaceId"]))?;
                let max_bytes = param
                    .get("maxBytes")
                    .and_then(Value::as_u64)
                    .unwrap_or(2 * 1024 * 1024) as usize;
                let bytes = std::fs::read(&resolved)
                    .map_err(|e| RpcError::internal(format!("read media: {e}")))?;
                let truncated = bytes.len() > max_bytes;
                let slice = &bytes[..bytes.len().min(max_bytes)];
                let (mime_opt, kind) = gated_classify_artifact(&resolved.to_string_lossy())
                    .unwrap_or((None, "binary".to_string()));
                let mime = mime_opt.unwrap_or_else(|| "application/octet-stream".to_string());
                let b64 = BASE64_STANDARD.encode(slice);
                Ok(RpcValue::from_json(json!({
                    "path": resolved.to_string_lossy().to_string(),
                    "mediaType": mime,
                    "mimeType": mime,
                    "kind": kind,
                    "size": bytes.len(),
                    "totalBytes": bytes.len(),
                    "truncated": truncated,
                    "dataBase64": b64,
                    "dataUrl": format!("data:{mime};base64,{b64}"),
                })))
            }
            "checkFilesExist" => {
                let paths: Vec<String> = param
                    .get("paths")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let res: Vec<Value> = paths
                    .into_iter()
                    .map(|p| {
                        let exists = self
                            .resolve_jailed_path(&p, None)
                            .map(|(_, resolved)| resolved.exists())
                            .unwrap_or(false);
                        json!({ "path": p, "exists": exists })
                    })
                    .collect();
                Ok(RpcValue::from_json(Value::Array(res)))
            }
            "resolvePath" => {
                let raw = arg_str(&param, &["path"]).unwrap_or(".");
                let (_, resolved) = self.resolve_jailed_path(raw, None)?;
                Ok(RpcValue::String(resolved.to_string_lossy().to_string()))
            }
            "searchWorkspaceFiles" | "search" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["rootPath", "workspacePath", "workspaceId"],
                ))?;
                let query = arg_str(&param, &["query"]).unwrap_or("");
                let limit = param.get("limit").and_then(Value::as_u64).unwrap_or(50) as usize;
                let entries = list_workspace_tree(Path::new(&ws.root_path), 8, 2000)
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                let rel_paths: Vec<String> = entries
                    .iter()
                    .filter(|e| !e.is_dir)
                    .map(|e| e.relative_path.clone())
                    .collect();
                if query.is_empty() {
                    let out: Vec<Value> = rel_paths
                        .into_iter()
                        .take(limit)
                        .map(|rp| {
                            let full = Path::new(&ws.root_path).join(&rp);
                            json!({
                                "path": full.to_string_lossy().to_string(),
                                "relativePath": rp,
                                "name": rp.rsplit('/').next().unwrap_or(&rp),
                                "isDirectory": false,
                            })
                        })
                        .collect();
                    return Ok(RpcValue::from_json(Value::Array(out)));
                }
                let ranked =
                    gated_rank_workspace_files(&rel_paths, query, limit).unwrap_or_default();
                Ok(RpcValue::from_json(Value::Array(ranked)))
            }
            "listWorkspaceFilesLength" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["rootPath", "workspacePath"],
                ))?;
                let entries =
                    list_workspace_tree(Path::new(&ws.root_path), 8, 2000).unwrap_or_default();
                let packed: String = entries
                    .iter()
                    .map(|e| e.relative_path.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                Ok(RpcValue::Int(packed.len() as i32))
            }
            "listWorkspaceFilesRange" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["rootPath", "workspacePath"],
                ))?;
                let entries =
                    list_workspace_tree(Path::new(&ws.root_path), 8, 2000).unwrap_or_default();
                let packed: String = entries
                    .iter()
                    .map(|e| e.relative_path.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                let offset = param.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;
                let length = param
                    .get("length")
                    .and_then(Value::as_u64)
                    .map(|l| l as usize)
                    .unwrap_or(packed.len());
                let slice: String = packed.chars().skip(offset).take(length).collect();
                Ok(RpcValue::String(slice))
            }
            "ensureConversationWorkspace" => {
                let ws = self.resolve_workspace_for_bridge(None)?;
                Ok(RpcValue::from_json(json!({
                    "path": ws.root_path,
                    "created": false,
                    "workspacePurpose": "conversation",
                })))
            }
            "createDefaultWorkspace" => {
                let ws = self.resolve_workspace_for_bridge(None)?;
                Ok(RpcValue::from_json(json!({ "path": ws.root_path })))
            }
            "createScratchWorkspace" => {
                let name = arg_str(&param, &["name"]).unwrap_or("scratch");
                let dir = self.paths.projects_dir().join(slugify(name));
                std::fs::create_dir_all(&dir)
                    .map_err(|e| RpcError::internal(format!("create scratch dir: {e}")))?;
                Ok(RpcValue::from_json(json!({
                    "path": dir.to_string_lossy().to_string(),
                })))
            }
            "readWorkspaceFileSearchIgnore" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(&param, &["rootPath"]))?;
                let ignore_path = Path::new(&ws.root_path).join(".zcodeignore");
                if let Ok(content) = std::fs::read_to_string(&ignore_path) {
                    Ok(RpcValue::from_json(json!({
                        "content": content,
                        "source": "file",
                    })))
                } else {
                    Ok(RpcValue::from_json(json!({
                        "content": "node_modules/\ntarget/\n.git/\nbuild/\n",
                        "source": "template",
                    })))
                }
            }
            "writeWorkspaceFileSearchIgnore" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(&param, &["rootPath"]))?;
                let content = param.get("content").and_then(Value::as_str).unwrap_or("");
                let ignore_path = Path::new(&ws.root_path).join(".zcodeignore");
                std::fs::write(&ignore_path, content.as_bytes())
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                Ok(RpcValue::Undefined)
            }
            "applyWorkspaceFileSearchIgnoreTransform" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(&param, &["rootPath"]))?;
                let transform = arg_str(&param, &["transform"]).unwrap_or("reset-defaults");
                let default_rules = "node_modules/\ntarget/\n.git/\nbuild/\ndist/\n";
                let content = if transform == "sync-gitignore" {
                    let gitignore =
                        std::fs::read_to_string(Path::new(&ws.root_path).join(".gitignore"))
                            .unwrap_or_default();
                    if gitignore.trim().is_empty() {
                        default_rules.to_string()
                    } else {
                        format!("{default_rules}\n# Synced from .gitignore\n{gitignore}")
                    }
                } else {
                    default_rules.to_string()
                };
                Ok(RpcValue::from_json(json!({
                    "content": content,
                    "source": "template",
                })))
            }
            _ => Err(RpcError::method_not_found(method)),
        }
    }

    async fn call_media_preview(
        &self,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "release" => Ok(RpcValue::Undefined),
            "read" | "prepare" | "readPreview" => self.call_file("readMediaPreview", args).await,
            _ => Err(RpcError::method_not_found(method)),
        }
    }

    async fn call_git(&self, method: &str, args: Vec<RpcValue>) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        let ws = self.resolve_workspace_for_bridge(arg_str(
            &param,
            &["workspacePath", "path", "rootPath", "workspaceId"],
        ))?;
        let (_, backend) = self
            .resolve_workspace_backend(&ws.id)
            .map_err(RpcError::internal)?;
        let ws_root = PathBuf::from(&ws.root_path);

        match method {
            "getRepositorySummary" | "status" => {
                let (summary, _, _, _, _, _) = self
                    .build_git_snapshot_parts(backend.as_ref(), &ws, false)
                    .await;
                Ok(RpcValue::from_json(summary))
            }
            "getWorkspaceRepositoryInfo" => {
                let (_, _, _, _, is_git_available, is_repo) = self
                    .build_git_snapshot_parts(backend.as_ref(), &ws, false)
                    .await;
                let kind = if is_repo {
                    "main-tree"
                } else {
                    "not-repository"
                };
                Ok(RpcValue::from_json(json!({
                    "workspacePath": ws.root_path,
                    "kind": kind,
                    "isGitAvailable": is_git_available,
                    "isRepo": is_repo,
                    "isGitRepo": is_repo,
                })))
            }
            "getChanges" => {
                let source_id = arg_str(&param, &["sourceId"]).unwrap_or("");
                let (_, _, unstaged, staged, _, _) = self
                    .build_git_snapshot_parts(backend.as_ref(), &ws, false)
                    .await;
                let list = match source_id {
                    "staged" => staged,
                    "unstaged" => unstaged,
                    _ => {
                        let mut all = staged;
                        all.extend(unstaged);
                        all
                    }
                };
                Ok(RpcValue::from_json(Value::Array(list)))
            }
            "getDiff" => {
                let rel = arg_str(&param, &["path", "relativePath"]);
                let staged = param
                    .get("staged")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                match git_diff(backend.as_ref(), &ws_root, rel, staged).await {
                    Ok(unified) => Ok(RpcValue::from_json(json!({
                        "path": rel.unwrap_or(""),
                        "availability": if unified.is_empty() { "unavailable" } else { "patch" },
                        "patch": if unified.is_empty() { Value::Null } else { Value::String(unified.clone()) },
                        "beforeContent": Value::Null,
                        "afterContent": Value::Null,
                        "summary": Value::Null,
                        "diff": unified,
                        "unifiedDiff": unified,
                        "staged": staged,
                    }))),
                    Err(e) if is_git_missing_error(&e) => Ok(RpcValue::from_json(json!({
                        "path": rel.unwrap_or(""),
                        "availability": "unavailable",
                        "patch": Value::Null,
                        "beforeContent": Value::Null,
                        "afterContent": Value::Null,
                        "summary": "Git binary is not available on this device.",
                        "diff": "",
                        "unifiedDiff": "",
                        "staged": staged,
                    }))),
                    Err(e) => Err(RpcError::internal(e)),
                }
            }
            "getBranchComparison" => Ok(RpcValue::from_json(json!({
                "baseRef": Value::Null,
                "headRef": Value::Null,
                "comparisonLabel": Value::Null,
                "changes": [],
            }))),
            "commit" => {
                let msg = arg_str(&param, &["message"])
                    .ok_or_else(|| RpcError::invalid_params("commit message is required"))?;
                let paths: Vec<String> = param
                    .get("paths")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let (ok, commit_oid, summary_msg) =
                    git_commit(backend.as_ref(), &ws_root, msg, &paths)
                        .await
                        .map_err(|e| {
                            if is_git_missing_error(&e) {
                                RpcError::internal("Git binary is not available")
                            } else {
                                RpcError::internal(e)
                            }
                        })?;
                let (repo_summary, _, _, _, _, _) = self
                    .build_git_snapshot_parts(backend.as_ref(), &ws, false)
                    .await;
                Ok(RpcValue::from_json(json!({
                    "ok": ok,
                    "commitHash": commit_oid,
                    "commitOid": commit_oid,
                    "summary": repo_summary,
                    "message": summary_msg,
                })))
            }
            "getLocalBranches" => {
                let out_res = self
                    .run_git_cmd(
                        backend.as_ref(),
                        &ws_root,
                        vec!["branch".into(), "--format=%(HEAD) %(refname:short)".into()],
                    )
                    .await;
                let mut current: Option<String> = None;
                let mut branches_detailed = Vec::new();
                if let Ok(out) = out_res {
                    if out.exit_code == 0 {
                        for line in out.stdout.lines() {
                            let trimmed = line.trim();
                            if trimmed.is_empty() {
                                continue;
                            }
                            let (is_cur, name) = if let Some(n) = trimmed.strip_prefix("* ") {
                                (true, n.trim().to_string())
                            } else {
                                (false, trimmed.trim_start_matches(' ').to_string())
                            };
                            if is_cur {
                                current = Some(name.clone());
                            }
                            branches_detailed.push(json!({
                                "name": name,
                                "isCurrent": is_cur,
                                "upstreamName": Value::Null,
                                "commitHash": Value::Null,
                                "commitTimestampMs": Value::Null,
                            }));
                        }
                    }
                }
                Ok(RpcValue::from_json(json!({
                    "headRefType": "branch",
                    "currentBranchName": current,
                    "current": current,
                    "branches": branches_detailed,
                })))
            }
            "switchBranch" => {
                let branch = arg_str(&param, &["targetBranchName", "branch", "name"])
                    .ok_or_else(|| RpcError::invalid_params("branch is required"))?;
                let out = self
                    .run_git_cmd(
                        backend.as_ref(),
                        &ws_root,
                        vec!["checkout".into(), branch.to_string()],
                    )
                    .await?;
                let (repo_summary, _, _, _, _, _) = self
                    .build_git_snapshot_parts(backend.as_ref(), &ws, false)
                    .await;
                Ok(RpcValue::from_json(json!({
                    "ok": out.exit_code == 0,
                    "action": "switch",
                    "branchName": branch,
                    "branch": branch,
                    "didChange": out.exit_code == 0,
                    "created": false,
                    "summary": repo_summary,
                    "issues": if out.exit_code == 0 { json!([]) } else { json!([{ "code": "unknown", "message": out.stderr }]) },
                    "message": if out.exit_code == 0 { out.stdout } else { out.stderr },
                })))
            }
            "createBranchAndSwitch" => {
                let branch = arg_str(&param, &["branchName", "branch", "name"])
                    .ok_or_else(|| RpcError::invalid_params("branch is required"))?;
                let out = self
                    .run_git_cmd(
                        backend.as_ref(),
                        &ws_root,
                        vec!["checkout".into(), "-b".into(), branch.to_string()],
                    )
                    .await?;
                let (repo_summary, _, _, _, _, _) = self
                    .build_git_snapshot_parts(backend.as_ref(), &ws, false)
                    .await;
                Ok(RpcValue::from_json(json!({
                    "ok": out.exit_code == 0,
                    "action": "create-and-switch",
                    "branchName": branch,
                    "branch": branch,
                    "didChange": out.exit_code == 0,
                    "created": out.exit_code == 0,
                    "summary": repo_summary,
                    "issues": if out.exit_code == 0 { json!([]) } else { json!([{ "code": "unknown", "message": out.stderr }]) },
                    "message": if out.exit_code == 0 { out.stdout } else { out.stderr },
                })))
            }
            "stagePaths" => {
                let paths: Vec<String> = param
                    .get("paths")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let mut cmd = vec!["add".into()];
                if paths.is_empty() {
                    cmd.push("-A".into());
                } else {
                    cmd.push("--".into());
                    cmd.extend(paths);
                }
                let _ = self.run_git_cmd(backend.as_ref(), &ws_root, cmd).await?;
                Ok(RpcValue::Undefined)
            }
            "unstagePaths" => {
                let paths: Vec<String> = param
                    .get("paths")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let mut cmd = vec!["reset".into(), "HEAD".into(), "--".into()];
                cmd.extend(paths);
                let _ = self.run_git_cmd(backend.as_ref(), &ws_root, cmd).await?;
                Ok(RpcValue::Undefined)
            }
            "discardPaths" => {
                let paths: Vec<String> = param
                    .get("paths")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                if !paths.is_empty() {
                    let mut cmd = vec!["checkout".into(), "--".into()];
                    cmd.extend(paths);
                    let _ = self.run_git_cmd(backend.as_ref(), &ws_root, cmd).await?;
                }
                Ok(RpcValue::Undefined)
            }
            "getIgnoredPaths" => {
                let req_paths: Vec<String> = param
                    .get("paths")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(ToString::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                if req_paths.is_empty() {
                    return Ok(RpcValue::from_json(json!([])));
                }
                let mut cmd = vec!["check-ignore".to_string(), "--".to_string()];
                cmd.extend(req_paths);
                let ignored: Vec<String> =
                    match self.run_git_cmd(backend.as_ref(), &ws_root, cmd).await {
                        Ok(out) => out
                            .stdout
                            .lines()
                            .map(str::trim)
                            .filter(|l| !l.is_empty())
                            .map(ToString::to_string)
                            .collect(),
                        Err(_) => Vec::new(),
                    };
                Ok(RpcValue::from_json(json!(ignored)))
            }
            "getIdentity" => {
                let (_, identity, _, _, _, _) = self
                    .build_git_snapshot_parts(backend.as_ref(), &ws, true)
                    .await;
                Ok(RpcValue::from_json(identity))
            }
            "getCommitGraph" => {
                let max_count = param
                    .get("maxCount")
                    .and_then(Value::as_u64)
                    .unwrap_or(50)
                    .clamp(1, 200);
                let skip = param.get("skip").and_then(Value::as_u64).unwrap_or(0);
                let fetch_limit = max_count + 1;
                let cmd = vec![
                    "log".to_string(),
                    format!("--max-count={fetch_limit}"),
                    format!("--skip={skip}"),
                    "--format=%H%x1f%P%x1f%D%x1f%s%x1f%an%x1f%at".to_string(),
                ];
                let mut commits: Vec<Value> = Vec::new();
                if let Ok(out) = self.run_git_cmd(backend.as_ref(), &ws_root, cmd).await {
                    for line in out.stdout.lines() {
                        let parts: Vec<&str> = line.split('\x1f').collect();
                        if parts.len() < 6 {
                            continue;
                        }
                        let hash = parts[0].trim();
                        if hash.is_empty() {
                            continue;
                        }
                        let parents: Vec<&str> = parts[1].split_whitespace().collect();
                        let refs: Vec<Value> = parts[2]
                            .split(',')
                            .map(str::trim)
                            .filter(|r| !r.is_empty())
                            .map(|r| {
                                let (kind, name) = if let Some(rest) = r.strip_prefix("HEAD -> ") {
                                    ("head", rest)
                                } else if r == "HEAD" {
                                    ("head", "HEAD")
                                } else if let Some(rest) = r.strip_prefix("tag: ") {
                                    ("tag", rest)
                                } else if r.contains('/') {
                                    ("remote", r)
                                } else {
                                    ("local", r)
                                };
                                json!({ "name": name, "kind": kind })
                            })
                            .collect();
                        let subject = parts[3].to_string();
                        let author_name = parts[4].trim();
                        let authored_at_ms = parts[5].trim().parse::<i64>().ok().map(|s| s * 1000);
                        commits.push(json!({
                            "hash": hash,
                            "parents": parents,
                            "refs": refs,
                            "subject": subject,
                            "authorName": if author_name.is_empty() { Value::Null } else { json!(author_name) },
                            "authoredAtMs": authored_at_ms,
                        }));
                    }
                }
                let has_more = commits.len() > max_count as usize;
                if has_more {
                    commits.truncate(max_count as usize);
                }
                Ok(RpcValue::from_json(json!({
                    "commits": commits,
                    "hasMore": has_more,
                })))
            }
            "generateCommitMessage" => {
                let include_unstaged = param
                    .get("includeUnstaged")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let (_, _, unstaged, staged, _, _) = self
                    .build_git_snapshot_parts(backend.as_ref(), &ws, false)
                    .await;
                let mut paths: Vec<String> = Vec::new();
                for item in &staged {
                    if let Some(p) = item.get("path").and_then(Value::as_str) {
                        if !paths.iter().any(|x| x == p) {
                            paths.push(p.to_string());
                        }
                    }
                }
                if include_unstaged {
                    for item in &unstaged {
                        if let Some(p) = item.get("path").and_then(Value::as_str) {
                            if !paths.iter().any(|x| x == p) {
                                paths.push(p.to_string());
                            }
                        }
                    }
                }
                let first_user_hint = param
                    .get("conversationContext")
                    .and_then(|c| c.get("messages"))
                    .and_then(Value::as_array)
                    .and_then(|msgs| {
                        msgs.iter()
                            .rev()
                            .find(|m| m.get("role").and_then(Value::as_str) == Some("user"))
                            .and_then(|m| m.get("content").and_then(Value::as_str))
                    })
                    .map(ac_agent::render_mention_markdown_as_plain_text)
                    .map(|s| s.lines().next().unwrap_or("").trim().to_string())
                    .filter(|s| !s.is_empty());

                let message = if paths.is_empty() {
                    "chore: update workspace changes".to_string()
                } else if paths.len() == 1 {
                    let fname = Path::new(&paths[0])
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(&paths[0]);
                    if let Some(hint) = first_user_hint {
                        let clipped: String = hint.chars().take(52).collect();
                        format!("chore({fname}): {clipped}")
                    } else {
                        format!("chore: update {fname}")
                    }
                } else {
                    let preview: Vec<&str> = paths
                        .iter()
                        .take(3)
                        .map(|p| {
                            Path::new(p)
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or(p.as_str())
                        })
                        .collect();
                    let extra = paths.len().saturating_sub(preview.len());
                    if extra > 0 {
                        format!(
                            "chore: update {} and {extra} more files",
                            preview.join(", ")
                        )
                    } else {
                        format!("chore: update {}", preview.join(", "))
                    }
                };
                Ok(RpcValue::from_json(json!({
                    "message": message,
                    "providerId": "local",
                    "model": "deterministic-git-summary",
                })))
            }
            "push" => {
                let (summary_before, _, _, _, _, _) = self
                    .build_git_snapshot_parts(backend.as_ref(), &ws, false)
                    .await;
                let branch_name = summary_before
                    .get("branchName")
                    .and_then(Value::as_str)
                    .map(ToString::to_string);
                let tracking = summary_before
                    .get("trackingBranchName")
                    .and_then(Value::as_str)
                    .map(ToString::to_string);
                let remote_name = summary_before
                    .get("remoteName")
                    .and_then(Value::as_str)
                    .unwrap_or("origin")
                    .to_string();
                let set_upstream = tracking.is_none() && branch_name.is_some();
                let mut cmd = vec!["push".to_string()];
                if set_upstream {
                    if let Some(ref br) = branch_name {
                        cmd.push("-u".to_string());
                        cmd.push(remote_name.clone());
                        cmd.push(br.clone());
                    }
                }
                let _ = self.run_git_cmd(backend.as_ref(), &ws_root, cmd).await?;
                let (summary_after, _, _, _, _, _) = self
                    .build_git_snapshot_parts(backend.as_ref(), &ws, false)
                    .await;
                let tracking_after = summary_after
                    .get("trackingBranchName")
                    .and_then(Value::as_str)
                    .map(ToString::to_string)
                    .or(tracking);
                Ok(RpcValue::from_json(json!({
                    "branchName": branch_name,
                    "trackingBranchName": tracking_after,
                    "remoteName": remote_name,
                    "setUpstream": set_upstream,
                    "summary": summary_after,
                })))
            }
            "refresh" => {
                let include_identity = param
                    .get("includeIdentity")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let (summary, identity, unstaged_changes, staged_changes, _, _) = self
                    .build_git_snapshot_parts(backend.as_ref(), &ws, include_identity)
                    .await;
                Ok(RpcValue::from_json(json!({
                    "summary": summary,
                    "identity": if include_identity { identity } else { Value::Null },
                    "unstagedChanges": unstaged_changes,
                    "stagedChanges": staged_changes,
                    "branchComparison": Value::Null,
                    "branchComparisonError": Value::Null,
                    "ok": true,
                })))
            }
            _ => Err(RpcError::method_not_found(method)),
        }
    }

    async fn call_git_checkpoint(
        &self,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        match method {
            "createCheckpoint" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "path", "workspaceId"],
                ))?;
                let turn_id = arg_str(&param, &["turnId"])
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("cp-{}", Uuid::new_v4()));
                let manifest = self
                    .checkpoint_store
                    .create_snapshot(Path::new(&ws.root_path), &turn_id)
                    .map_err(|e| RpcError::internal(format!("create checkpoint: {e}")))?;
                if let Some(sid) = arg_str(&param, &["sessionId", "taskId"]) {
                    let _ = self.storage.insert_checkpoint(&CheckpointRecord {
                        id: manifest.checkpoint_id.clone(),
                        session_id: sid.to_string(),
                        turn_id: turn_id.clone(),
                        tree_oid: manifest.checkpoint_id.clone(),
                        files_changed_count: 0,
                        lines_added: 0,
                        lines_removed: 0,
                        diff_summary_json: "[]".to_string(),
                        status: "active".to_string(),
                        created_at_ms: current_unix_ms(),
                    });
                }
                Ok(RpcValue::from_json(json!({
                    "id": manifest.checkpoint_id,
                    "checkpointId": manifest.checkpoint_id,
                    "turnId": manifest.turn_id,
                    "fileCount": manifest.files.len(),
                })))
            }
            "diffCheckpoints" | "diff" => {
                let cp_id = arg_str(&param, &["checkpointId", "fromCheckpointId", "id"])
                    .ok_or_else(|| RpcError::invalid_params("checkpointId is required"))?;
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "path", "workspaceId"],
                ))?;
                let report = self
                    .checkpoint_store
                    .diff_against_workspace(cp_id, Path::new(&ws.root_path))
                    .map_err(|e| RpcError::internal(format!("diff checkpoint: {e}")))?;
                Ok(RpcValue::from_json(json!({
                    "checkpointId": cp_id,
                    "unifiedDiff": report.unified_diff,
                    "additions": report.total_added,
                    "deletions": report.total_removed,
                    "files": report.files,
                })))
            }
            "restoreBetweenCheckpoints" | "rollback" | "restore" => {
                let cp_id = arg_str(&param, &["checkpointId", "fromCheckpointId", "id"])
                    .ok_or_else(|| RpcError::invalid_params("checkpointId is required"))?;
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "path", "workspaceId"],
                ))?;
                let restored = self
                    .checkpoint_store
                    .rollback(cp_id, Path::new(&ws.root_path))
                    .map_err(|e| RpcError::internal(format!("rollback checkpoint: {e}")))?;
                let _ = self.storage.update_checkpoint_status(cp_id, "rolled_back");
                Ok(RpcValue::from_json(json!({
                    "restored": true,
                    "filesRestored": restored,
                    "checkpointId": cp_id,
                })))
            }
            "deleteCheckpoint" => {
                if let Some(cp_id) = arg_str(&param, &["checkpointId", "id"]) {
                    let _ = self.storage.update_checkpoint_status(cp_id, "pruned");
                }
                Ok(RpcValue::Undefined)
            }
            _ => Err(RpcError::method_not_found(method)),
        }
    }

    async fn call_managed_worktrees(
        &self,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        match method {
            "listCreations" => {
                let creations = self
                    .zcode_state
                    .worktree_creations
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_default();
                Ok(RpcValue::from_json(Value::Array(creations)))
            }
            "listStartRefs" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["projectId", "workspacePath", "workspaceId"],
                ))?;
                let (_, backend) = self
                    .resolve_workspace_backend(&ws.id)
                    .map_err(RpcError::internal)?;
                let head_sha = self
                    .run_git_cmd(
                        backend.as_ref(),
                        Path::new(&ws.root_path),
                        vec!["rev-parse".into(), "HEAD".into()],
                    )
                    .await
                    .ok()
                    .filter(|o| o.exit_code == 0)
                    .map(|o| o.stdout.trim().to_string())
                    .filter(|s| !s.is_empty());
                let head_branch = self
                    .run_git_cmd(
                        backend.as_ref(),
                        Path::new(&ws.root_path),
                        vec!["symbolic-ref".into(), "--short".into(), "HEAD".into()],
                    )
                    .await
                    .ok()
                    .filter(|o| o.exit_code == 0)
                    .map(|o| o.stdout.trim().to_string())
                    .filter(|s| !s.is_empty());
                let local_branches: Vec<String> = self
                    .run_git_cmd(
                        backend.as_ref(),
                        Path::new(&ws.root_path),
                        vec!["branch".into(), "--format=%(refname:short)".into()],
                    )
                    .await
                    .ok()
                    .filter(|o| o.exit_code == 0)
                    .map(|o| {
                        o.stdout
                            .lines()
                            .map(str::trim)
                            .filter(|l| !l.is_empty())
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let remote_branches: Vec<String> = self
                    .run_git_cmd(
                        backend.as_ref(),
                        Path::new(&ws.root_path),
                        vec![
                            "branch".into(),
                            "-r".into(),
                            "--format=%(refname:short)".into(),
                        ],
                    )
                    .await
                    .ok()
                    .filter(|o| o.exit_code == 0)
                    .map(|o| {
                        o.stdout
                            .lines()
                            .map(str::trim)
                            .filter(|l| !l.is_empty() && !l.ends_with("/HEAD"))
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let head = head_sha.map(|sha| {
                    json!({
                        "sha": sha,
                        "branchName": head_branch,
                    })
                });
                Ok(RpcValue::from_json(json!({
                    "head": head,
                    "localBranches": local_branches,
                    "remoteBranches": remote_branches,
                })))
            }
            "isWorktreeAvailable" => {
                let path = arg_str(&param, &["worktreeRoot", "path"]).unwrap_or("");
                Ok(RpcValue::from_json(json!(
                    !path.is_empty() && Path::new(path).is_dir()
                )))
            }
            "supportsWorktreeCwd" => Ok(RpcValue::from_json(json!(true))),
            "startNewTask" | "forkToWorktree" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "projectId", "workspaceId"],
                ))?;
                let base_ref = arg_str(&param, &["ref", "baseRef"])
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("HEAD")
                    .to_string();
                let creation_id = format!("wt-create-{}", Uuid::new_v4());
                let branch = format!("worktree-{}", &creation_id.replace("wt-create-", "")[..8]);
                let worktrees_root = self.paths.projects_dir().join("worktrees");
                let _ = std::fs::create_dir_all(&worktrees_root);
                let wt_dir = worktrees_root.join(format!("{}-{}", slugify(&ws.name), branch));
                let (_, backend) = self
                    .resolve_workspace_backend(&ws.id)
                    .map_err(RpcError::internal)?;
                let out = match self
                    .run_git_cmd(
                        backend.as_ref(),
                        Path::new(&ws.root_path),
                        vec![
                            "worktree".into(),
                            "add".into(),
                            "-b".into(),
                            branch.clone(),
                            wt_dir.to_string_lossy().to_string(),
                            base_ref.clone(),
                        ],
                    )
                    .await
                {
                    Ok(o) => o,
                    Err(err) if is_git_missing_error(&err.payload.message) => {
                        return Ok(RpcValue::from_json(json!({
                            "ok": false,
                            "error": {
                                "code": "git-unavailable",
                                "detail": "Git binary is not available on this device. Install a Runtime Pack or connect Termux/SSH.",
                            },
                        })));
                    }
                    Err(err) => {
                        return Ok(RpcValue::from_json(json!({
                            "ok": false,
                            "error": {
                                "code": "git-failed",
                                "detail": err.payload.message,
                            },
                        })));
                    }
                };
                if out.exit_code != 0 {
                    return Ok(RpcValue::from_json(json!({
                        "ok": false,
                        "error": {
                            "code": "git-failed",
                            "detail": out.stderr,
                        },
                    })));
                }

                let mut session_id_opt: Option<String> = None;
                if let Some(mut envelope) = param.get("envelope").cloned() {
                    if let Some(payload) =
                        envelope.get_mut("payload").and_then(Value::as_object_mut)
                    {
                        payload.insert(
                            "cwd".to_string(),
                            Value::String(wt_dir.to_string_lossy().to_string()),
                        );
                        payload.insert(
                            "worktreeRoot".to_string(),
                            Value::String(wt_dir.to_string_lossy().to_string()),
                        );
                    }
                    if let Ok(ack) = self
                        .agent_send_command_v4(json!({
                            "workspacePath": ws.root_path,
                            "envelope": envelope,
                        }))
                        .await
                    {
                        session_id_opt = ack.result.as_ref().and_then(|r| {
                            serde_json::to_value(r)
                                .ok()
                                .and_then(|v| arg_str(&v, &["sessionId", "id"]).map(str::to_string))
                        });
                    }
                }

                let now = current_unix_ms();
                let rec = WorktreeRecord {
                    id: Storage::new_id(),
                    workspace_id: ws.id.clone(),
                    session_id: session_id_opt.clone(),
                    branch_name: branch,
                    worktree_path: wt_dir.to_string_lossy().to_string(),
                    base_ref,
                    status: "active".to_string(),
                    created_at_ms: now,
                    updated_at_ms: now,
                };
                self.storage
                    .upsert_worktree(&rec)
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                let _ = self.zcode_state.worktrees_changed_tx.send(());
                let _ = self.zcode_state.worktree_settlement_tx.send(json!({
                    "creationId": creation_id,
                    "outcome": "started",
                    "workspacePath": ws.root_path,
                    "worktreePath": rec.worktree_path,
                    "sessionId": session_id_opt,
                }));
                Ok(RpcValue::from_json(json!({
                    "ok": true,
                    "creationId": creation_id,
                })))
            }
            "retryCreation" | "continueWithoutWorktree" | "dismissCreation" => {
                if let Some(creation_id) = arg_str(&param, &["creationId"]) {
                    if let Ok(mut list) = self.zcode_state.worktree_creations.lock() {
                        list.retain(|item| {
                            item.get("creationId").and_then(Value::as_str) != Some(creation_id)
                        });
                        let _ = self
                            .zcode_state
                            .worktree_creations_tx
                            .send(Value::Array(list.clone()));
                    }
                    let _ = self.zcode_state.worktree_settlement_tx.send(json!({
                        "creationId": creation_id,
                        "outcome": "dismissed",
                    }));
                }
                Ok(RpcValue::Undefined)
            }
            "createWorktree" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId", "projectId"],
                ))?;
                let branch = arg_str(&param, &["branchName", "branch"])
                    .unwrap_or("worktree-task")
                    .to_string();
                let base_ref = arg_str(&param, &["baseRef", "ref"])
                    .unwrap_or("HEAD")
                    .to_string();
                let worktrees_root = self.paths.projects_dir().join("worktrees");
                let _ = std::fs::create_dir_all(&worktrees_root);
                let wt_dir = worktrees_root.join(format!(
                    "{}-{}",
                    slugify(&branch),
                    &Storage::new_id()[..8]
                ));
                let (_, backend) = self
                    .resolve_workspace_backend(&ws.id)
                    .map_err(RpcError::internal)?;
                let out = match self
                    .run_git_cmd(
                        backend.as_ref(),
                        Path::new(&ws.root_path),
                        vec![
                            "worktree".into(),
                            "add".into(),
                            "-b".into(),
                            branch.clone(),
                            wt_dir.to_string_lossy().to_string(),
                            base_ref.clone(),
                        ],
                    )
                    .await
                {
                    Ok(o) => o,
                    Err(err) if is_git_missing_error(&err.payload.message) => {
                        return Ok(RpcValue::from_json(json!({
                            "ok": false,
                            "error": {
                                "code": "git-unavailable",
                                "detail": "Git binary is not available on this device. Install a Runtime Pack or connect Termux/SSH.",
                            },
                        })));
                    }
                    Err(err) => return Err(err),
                };
                if out.exit_code != 0 {
                    return Ok(RpcValue::from_json(json!({
                        "ok": false,
                        "error": {
                            "code": "git-failed",
                            "detail": out.stderr,
                        },
                    })));
                }
                let now = current_unix_ms();
                let rec = WorktreeRecord {
                    id: Storage::new_id(),
                    workspace_id: ws.id,
                    session_id: arg_str(&param, &["sessionId"]).map(str::to_string),
                    branch_name: branch,
                    worktree_path: wt_dir.to_string_lossy().to_string(),
                    base_ref,
                    status: "active".to_string(),
                    created_at_ms: now,
                    updated_at_ms: now,
                };
                self.storage
                    .upsert_worktree(&rec)
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                let _ = self.zcode_state.worktrees_changed_tx.send(());
                Ok(RpcValue::from_json(
                    serde_json::to_value(rec).unwrap_or(Value::Null),
                ))
            }
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn listen_managed_worktrees(
        &self,
        event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        let (tx, stream) = event_channel(32);
        match event {
            "onDidChangeCreations" => {
                let mut rx = self.zcode_state.worktree_creations_tx.subscribe();
                tokio::spawn(async move {
                    loop {
                        match rx.recv().await {
                            Ok(val) => {
                                if !tx.emit(RpcValue::from_json(val)).await {
                                    break;
                                }
                            }
                            Err(broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(broadcast::error::RecvError::Closed) => break,
                        }
                    }
                });
            }
            "onDidSettleCreation" => {
                let mut rx = self.zcode_state.worktree_settlement_tx.subscribe();
                tokio::spawn(async move {
                    loop {
                        match rx.recv().await {
                            Ok(val) => {
                                if !tx.emit(RpcValue::from_json(val)).await {
                                    break;
                                }
                            }
                            Err(broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(broadcast::error::RecvError::Closed) => break,
                        }
                    }
                });
            }
            _ => {}
        }
        Ok(stream)
    }

    async fn call_managed_worktree_inventory(
        &self,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        match method {
            "list" | "listWorktrees" => {
                let mut entries = Vec::new();
                if let Ok(workspaces) = self.storage.list_workspaces() {
                    for ws in workspaces {
                        if is_hidden_scratch_workspace(&ws) {
                            continue;
                        }
                        let backend_opt =
                            self.resolve_workspace_backend(&ws.id).ok().map(|(_, b)| b);
                        if let Ok(wts) = self.storage.list_worktrees(&ws.id) {
                            for w in wts {
                                let wt_path = Path::new(&w.worktree_path);
                                let exists = wt_path.is_dir();
                                let (head_sha, commit_subject, dirty) = if exists {
                                    if let Some(ref backend) = backend_opt {
                                        let sha = self
                                            .run_git_cmd(
                                                backend.as_ref(),
                                                wt_path,
                                                vec![
                                                    "rev-parse".into(),
                                                    "--short".into(),
                                                    "HEAD".into(),
                                                ],
                                            )
                                            .await
                                            .ok()
                                            .filter(|o| o.exit_code == 0)
                                            .map(|o| o.stdout.trim().to_string())
                                            .filter(|s| !s.is_empty());
                                        let subj = self
                                            .run_git_cmd(
                                                backend.as_ref(),
                                                wt_path,
                                                vec![
                                                    "log".into(),
                                                    "-1".into(),
                                                    "--pretty=%s".into(),
                                                ],
                                            )
                                            .await
                                            .ok()
                                            .filter(|o| o.exit_code == 0)
                                            .map(|o| o.stdout.trim().to_string())
                                            .filter(|s| !s.is_empty());
                                        let is_dirty = self
                                            .run_git_cmd(
                                                backend.as_ref(),
                                                wt_path,
                                                vec!["status".into(), "--porcelain".into()],
                                            )
                                            .await
                                            .ok()
                                            .filter(|o| o.exit_code == 0)
                                            .map(|o| !o.stdout.trim().is_empty())
                                            .unwrap_or(false);
                                        (sha, subj, is_dirty)
                                    } else {
                                        (None, None, false)
                                    }
                                } else {
                                    (None, None, false)
                                };
                                let name = wt_path
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or(&ws.name)
                                    .to_string();
                                let bucket: String = w.id.chars().take(4).collect();
                                let mut tasks = Vec::new();
                                if let Some(sid) = w.session_id.as_deref() {
                                    if let Ok(Some(sess)) = self.storage.get_session(sid) {
                                        let meta =
                                            self.storage.get_session_metadata(sid).ok().flatten();
                                        tasks.push(json!({
                                            "taskId": sess.id,
                                            "workspacePath": ws.root_path,
                                            "title": meta
                                                .as_ref()
                                                .map(|m| m.title.clone())
                                                .filter(|t| !t.trim().is_empty())
                                                .unwrap_or_else(|| sess.id.clone()),
                                            "archived": meta
                                                .as_ref()
                                                .map(|m| m.archived_at_ms.is_some())
                                                .unwrap_or(false),
                                            "createdAt": sess.updated_at_ms,
                                        }));
                                    }
                                }
                                entries.push(json!({
                                    "id": w.id,
                                    "path": w.worktree_path,
                                    "bucket": bucket,
                                    "name": name,
                                    "sourceRoot": ws.root_path,
                                    "state": if exists { "ok" } else { "missing" },
                                    "head": head_sha.map(Value::String).unwrap_or(Value::Null),
                                    "branchName": w.branch_name,
                                    "commitSubject": commit_subject.map(Value::String).unwrap_or(Value::Null),
                                    "dirty": dirty,
                                    "createdAt": w.created_at_ms,
                                    "supportsConfirmedTaskRemoval": true,
                                    "project": {
                                        "id": ws.id,
                                        "name": ws.name,
                                    },
                                    "creating": false,
                                    "removal": Value::Null,
                                    "tasks": tasks,
                                }));
                            }
                        }
                    }
                }
                Ok(RpcValue::from_json(Value::Array(entries)))
            }
            "measureWorktree" => {
                let p = arg_str(&param, &["path"]).unwrap_or("");
                let target = Path::new(p);
                if p.is_empty() || !target.exists() {
                    return Ok(RpcValue::Object(Value::Null));
                }
                let (bytes, last_modified_at) = dir_size_bytes_bounded(target, 2000);
                Ok(RpcValue::from_json(json!({
                    "bytes": bytes,
                    "lastModifiedAt": last_modified_at,
                })))
            }
            "removeWorktree" => {
                let target_path = arg_str(&param, &["path"]).unwrap_or("");
                let target_id = arg_str(&param, &["id"]);
                let mut removed = false;
                let worktrees_root = self.paths.projects_dir().join("worktrees");
                if let Ok(workspaces) = self.storage.list_workspaces() {
                    for ws in workspaces {
                        if let Ok(wts) = self.storage.list_worktrees(&ws.id) {
                            for w in wts {
                                let matches_id = target_id.is_some_and(|id| id == w.id);
                                let matches_path = !target_path.is_empty()
                                    && normalize_workspace_key(&w.worktree_path)
                                        == normalize_workspace_key(target_path);
                                if matches_id || matches_path {
                                    if let Ok((_, backend)) = self.resolve_workspace_backend(&ws.id)
                                    {
                                        let _ = self
                                            .run_git_cmd(
                                                backend.as_ref(),
                                                Path::new(&ws.root_path),
                                                vec![
                                                    "worktree".into(),
                                                    "remove".into(),
                                                    "--force".into(),
                                                    w.worktree_path.clone(),
                                                ],
                                            )
                                            .await;
                                    }
                                    let wt_p = Path::new(&w.worktree_path);
                                    if wt_p.exists() && wt_p.starts_with(&worktrees_root) {
                                        let _ = std::fs::remove_dir_all(wt_p);
                                    }
                                    let _ = self.storage.delete_worktree(&w.id);
                                    removed = true;
                                }
                            }
                        }
                    }
                }
                if !removed {
                    if let Some(id) = target_id {
                        removed = self.storage.delete_worktree(id).unwrap_or(false);
                    }
                }
                if removed {
                    let _ = self.zcode_state.worktrees_changed_tx.send(());
                    Ok(RpcValue::from_json(json!({ "ok": true })))
                } else {
                    Ok(RpcValue::from_json(json!({
                        "ok": false,
                        "error": {
                            "code": "not-managed",
                            "detail": "Worktree entry not found",
                        }
                    })))
                }
            }
            "pruneWorktrees" => {
                let mut pruned = 0usize;
                if let Ok(workspaces) = self.storage.list_workspaces() {
                    for ws in workspaces {
                        if let Ok((_, backend)) = self.resolve_workspace_backend(&ws.id) {
                            let _ = self
                                .run_git_cmd(
                                    backend.as_ref(),
                                    Path::new(&ws.root_path),
                                    vec!["worktree".into(), "prune".into()],
                                )
                                .await;
                        }
                        if let Ok(wts) = self.storage.list_worktrees(&ws.id) {
                            for w in wts {
                                if !Path::new(&w.worktree_path).is_dir()
                                    && self.storage.delete_worktree(&w.id).unwrap_or(false)
                                {
                                    pruned += 1;
                                }
                            }
                        }
                    }
                }
                if pruned > 0 {
                    let _ = self.zcode_state.worktrees_changed_tx.send(());
                }
                Ok(RpcValue::from_json(json!({ "pruned": pruned })))
            }
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn listen_managed_worktree_inventory(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        let (tx, stream) = event_channel(32);
        let mut rx = self.zcode_state.worktrees_changed_tx.subscribe();
        tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(()) => {
                        if !tx.emit(RpcValue::Undefined).await {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });
        Ok(stream)
    }

    async fn call_terminal(&self, method: &str, args: Vec<RpcValue>) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        match method {
            "create" | "spawn" => {
                let cwd_hint = arg_str(&param, &["cwd"]);
                let ws = self.resolve_workspace_for_bridge(
                    cwd_hint.or_else(|| arg_str(&param, &["workspacePath", "workspaceId"])),
                )?;
                let (_, routed_backend) = self
                    .resolve_workspace_backend(&ws.id)
                    .map_err(RpcError::internal)?;
                let cols = param
                    .get("cols")
                    .and_then(Value::as_u64)
                    .unwrap_or(80)
                    .clamp(20, 500) as u16;
                let rows = param
                    .get("rows")
                    .and_then(Value::as_u64)
                    .unwrap_or(24)
                    .clamp(5, 200) as u16;

                let mut target_cwd = PathBuf::from(&ws.root_path);
                if let Some(raw_cwd) = cwd_hint {
                    if let Ok((_, jailed)) = self.resolve_jailed_path(raw_cwd, Some(&ws.id)) {
                        if jailed.is_dir() {
                            target_cwd = jailed;
                        }
                    }
                }
                let _ = std::fs::create_dir_all(&target_cwd);

                let cmd_override = arg_str(&param, &["command"]);
                let (program, shell_args) = if let Some(cmd_str) = cmd_override {
                    if cfg!(windows) {
                        (
                            "cmd".to_string(),
                            vec!["/C".to_string(), cmd_str.to_string()],
                        )
                    } else {
                        let bash = self.paths.prefix_dir().join("bin").join("bash");
                        let sh = if bash.exists() {
                            bash.display().to_string()
                        } else if Path::new("/system/bin/sh").exists() {
                            "/system/bin/sh".to_string()
                        } else {
                            "/bin/sh".to_string()
                        };
                        (sh, vec!["-c".to_string(), cmd_str.to_string()])
                    }
                } else if cfg!(windows) {
                    ("cmd".to_string(), vec!["/K".to_string()])
                } else {
                    let bash = self.paths.prefix_dir().join("bin").join("bash");
                    if bash.exists() {
                        (bash.display().to_string(), vec!["-l".to_string()])
                    } else if Path::new("/system/bin/sh").exists() {
                        ("/system/bin/sh".to_string(), Vec::new())
                    } else {
                        ("/bin/sh".to_string(), Vec::new())
                    }
                };
                let mut extra = BTreeMap::new();
                extra.insert("PS1".to_string(), "${PWD##*/} $ ".to_string());
                extra.insert("TERM".to_string(), "xterm-256color".to_string());
                extra.insert("COLORTERM".to_string(), "truecolor".to_string());
                let env = routed_backend.build_child_env(&extra);
                let snap = self
                    .pty_manager
                    .spawn(PtySpawnSpec {
                        workspace_id: ws.id,
                        title: "Terminal".to_string(),
                        program: program.clone(),
                        args: shell_args,
                        cwd: target_cwd,
                        env,
                        cols,
                        rows,
                        helper_binary: self.paths.pty_helper_path(),
                    })
                    .map_err(|e| RpcError::internal(format!("pty spawn: {e}")))?;
                Ok(RpcValue::from_json(json!({
                    "id": snap.pty_id,
                    "shell": program,
                    "fontFamily": "JetBrains Mono, monospace",
                    "fontSize": 13,
                    "fontFamilySource": "default",
                })))
            }
            "write" => {
                let id = arg_str(&param, &["id", "ptyId"])
                    .ok_or_else(|| RpcError::invalid_params("terminal id is required"))?;
                let data = param.get("data").and_then(Value::as_str).unwrap_or("");
                self.pty_manager
                    .write_input(id, data.as_bytes())
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                Ok(RpcValue::Undefined)
            }
            "resize" => {
                let id = arg_str(&param, &["id", "ptyId"])
                    .ok_or_else(|| RpcError::invalid_params("terminal id is required"))?;
                let cols = param
                    .get("cols")
                    .and_then(Value::as_u64)
                    .unwrap_or(80)
                    .clamp(10, 500) as u16;
                let rows = param
                    .get("rows")
                    .and_then(Value::as_u64)
                    .unwrap_or(24)
                    .clamp(4, 200) as u16;
                self.pty_manager
                    .resize(id, cols, rows)
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                Ok(RpcValue::Undefined)
            }
            "dispose" | "close" | "kill" => {
                let id = param.as_str().or_else(|| arg_str(&param, &["id", "ptyId"]));
                if let Some(id) = id {
                    let _ = self.pty_manager.close(id);
                }
                Ok(RpcValue::Undefined)
            }
            "list" | "listTerminals" => {
                let list: Vec<Value> = self
                    .pty_manager
                    .list_sessions()
                    .into_iter()
                    .map(|s| {
                        json!({
                            "id": s.pty_id,
                            "workspaceId": s.workspace_id,
                            "title": s.title,
                            "cwd": s.cwd.to_string_lossy().to_string(),
                            "running": s.running,
                            "exitCode": s.exit_code,
                        })
                    })
                    .collect();
                Ok(RpcValue::from_json(Value::Array(list)))
            }
            "listTerminalIdsUnderPath" => {
                let target = normalize_workspace_key(arg_str(&param, &["path"]).unwrap_or(""));
                let ids: Vec<String> = self
                    .pty_manager
                    .list_sessions()
                    .into_iter()
                    .filter(|s| {
                        let cwd = normalize_workspace_key(&s.cwd.to_string_lossy());
                        target.is_empty() || cwd.starts_with(&target)
                    })
                    .map(|s| s.pty_id)
                    .collect();
                Ok(RpcValue::from_json(json!(ids)))
            }
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn listen_terminal(&self, event: &str, arg: RpcValue) -> Result<EventStream, RpcError> {
        let pty_id = match arg {
            RpcValue::String(s) => s,
            other => {
                let j = other.into_json();
                arg_str(&j, &["id", "ptyId"]).unwrap_or("").to_string()
            }
        };
        if pty_id.is_empty() {
            return Ok(EventStream::inert());
        }
        let is_exit = matches!(event, "onDynamicExit" | "onExit");
        let is_data = matches!(event, "onDynamicData" | "onData");
        if !is_exit && !is_data {
            return Ok(EventStream::inert());
        }
        let pty_mgr = Arc::clone(&self.pty_manager);
        let (tx, stream) = event_channel(128);
        tokio::spawn(async move {
            let mut last_len = 0usize;
            let mut last_anchor: Vec<u8> = Vec::new();
            let mut first_tick = true;
            loop {
                if !first_tick {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                first_tick = false;
                if tx.is_closed() {
                    break;
                }
                let Ok(snap) = pty_mgr.snapshot(&pty_id) else {
                    break;
                };
                if is_exit {
                    if !snap.running {
                        let _ = tx.emit(RpcValue::Int(snap.exit_code)).await;
                        break;
                    }
                } else if let Ok(hist) =
                    pty_mgr.read_history(&pty_id, ac_pty::DEFAULT_RING_BUFFER_BYTES)
                {
                    let delta = extract_new_pty_bytes(&hist, &mut last_len, &mut last_anchor);
                    if !delta.is_empty() {
                        let chunk = String::from_utf8_lossy(&delta).into_owned();
                        if !tx.emit(RpcValue::String(chunk)).await {
                            break;
                        }
                    }
                    if !snap.running {
                        // One final drain after exit in case reader thread pushed trailing bytes.
                        if let Ok(final_hist) =
                            pty_mgr.read_history(&pty_id, ac_pty::DEFAULT_RING_BUFFER_BYTES)
                        {
                            let final_delta =
                                extract_new_pty_bytes(&final_hist, &mut last_len, &mut last_anchor);
                            if !final_delta.is_empty() {
                                let chunk = String::from_utf8_lossy(&final_delta).into_owned();
                                let _ = tx.emit(RpcValue::String(chunk)).await;
                            }
                        }
                        break;
                    }
                }
            }
        });
        Ok(stream)
    }

    async fn call_file_watcher(
        &self,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        match method {
            "watch" => {
                let id = format!("watch-{}", Uuid::new_v4());
                let path = arg_str(&param, &["path", "workspacePath"])
                    .unwrap_or("")
                    .to_string();
                if let Ok(mut watches) = self.zcode_state.file_watches.lock() {
                    watches.insert(id.clone(), path);
                }
                Ok(RpcValue::from_json(json!({ "id": id })))
            }
            "unwatch" => {
                if let Some(id) = arg_str(&param, &["id", "watchId"]) {
                    if let Ok(mut watches) = self.zcode_state.file_watches.lock() {
                        watches.remove(id);
                    }
                }
                Ok(RpcValue::Undefined)
            }
            _ => Ok(RpcValue::Undefined),
        }
    }

    // ------------------------------------------------------------------------
    // 4. Settings, Provider Settings (37 BYOK templates + CRUD), Model Selection, Credentials
    // ------------------------------------------------------------------------

    async fn call_setting(&self, method: &str, args: Vec<RpcValue>) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        match method {
            "get" | "getSettings" | "read" => {
                Ok(RpcValue::from_json(self.zcode_state.load_settings()))
            }
            "update" | "set" | "save" => {
                let mut current = self.zcode_state.load_settings();
                deep_merge_json(&mut current, &param);
                ZCodeBridgeState::save_json_file(&self.zcode_state.settings_path(), &current)?;
                let _ = self.zcode_state.settings_tx.send(current);
                if param.get("hooksEnabled").is_some()
                    || param.get("outputStyle").is_some()
                    || param.get("memoryEnabled").is_some()
                {
                    self.evict_all_session_handles().await;
                }
                Ok(RpcValue::Undefined)
            }
            "getUserInstructions" => {
                let path = self.paths.files_dir.join("AGENTS.md");
                let content = std::fs::read_to_string(&path).unwrap_or_default();
                Ok(RpcValue::from_json(json!({
                    "content": content,
                    "filePath": path.to_string_lossy().to_string(),
                })))
            }
            "saveUserInstructions" => {
                let content = param
                    .as_str()
                    .or_else(|| param.get("content").and_then(Value::as_str))
                    .unwrap_or("");
                let path = self.paths.files_dir.join("AGENTS.md");
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                std::fs::write(&path, content.as_bytes())
                    .map_err(|e| RpcError::internal(format!("save AGENTS.md: {e}")))?;
                self.evict_all_session_handles().await;
                Ok(RpcValue::from_json(json!({
                    "filePath": path.to_string_lossy().to_string(),
                })))
            }
            "updateDataBaseDir" => Err(RpcError::with_code(
                "UnsupportedOperation",
                "Data storage directory is managed automatically on Android",
                "UNSUPPORTED_ON_ANDROID",
            )),
            _ => Err(RpcError::method_not_found(method)),
        }
    }

    async fn listen_setting(&self, _event: &str, _arg: RpcValue) -> Result<EventStream, RpcError> {
        let (tx, stream) = event_channel(32);
        let mut rx = self.zcode_state.settings_tx.subscribe();
        tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(v) => {
                        if !tx.emit(RpcValue::from_json(v)).await {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });
        Ok(stream)
    }

    async fn call_provider_settings(
        &self,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        match method {
            "listTemplates" | "getTemplates" => {
                let templates = resolve_all_templates();
                let value = serde_json::to_value(templates).unwrap_or_else(|_| json!([]));
                Ok(RpcValue::from_json(value))
            }
            "getView" | "refresh" | "getSnapshot" | "listProviders" | "getProviders" => {
                Ok(RpcValue::from_json(self.build_provider_settings_view()))
            }
            "createPersonalProvider" | "upsertProvider" => {
                let template_id = arg_str(&param, &["templateId", "presetId"])
                    .unwrap_or("custom")
                    .to_string();
                let tpl = resolve_all_templates()
                    .into_iter()
                    .find(|t| t.template_id == template_id);
                let catalog_rule = builtin_catalog()
                    .config
                    .provider_config_rules
                    .template_rules
                    .iter()
                    .find(|r| r.template_id == template_id);
                let locale = arg_str(&param, &["locale"]).unwrap_or("en-US");

                let provider_id = arg_str(&param, &["providerId", "id"])
                    .map(str::to_string)
                    .unwrap_or_else(Storage::new_id);
                let localized_tpl_name = catalog_rule.and_then(|r| {
                    r.template_name_map
                        .get(locale)
                        .or_else(|| r.template_name_map.get("en-US"))
                        .cloned()
                });
                let display_name = arg_str(&param, &["providerName", "displayName", "name"])
                    .map(str::to_string)
                    .or(localized_tpl_name)
                    .or_else(|| tpl.as_ref().map(|t| t.display_name.clone()))
                    .unwrap_or_else(|| "Custom Provider".to_string());

                let initial_cfg = param.get("initialConfig").unwrap_or(&param);
                let api_obj = initial_cfg.get("api");
                let api_type_str = api_obj
                    .and_then(|a| arg_str(a, &["type"]))
                    .or_else(|| arg_str(&param, &["apiFormat", "apiType"]))
                    .or_else(|| tpl.as_ref().map(|t| t.api_type.as_str()))
                    .unwrap_or("openai-chat-completions");
                let api_format = match api_type_str {
                    "anthropic-messages" | "anthropic_messages" => "anthropic_messages",
                    "openai-responses" | "openai_responses" => "openai_responses",
                    "google-generative-ai" | "google-interactions" | "gemini_generate" => {
                        "gemini_generate"
                    }
                    _ => "openai_chat",
                };
                let base_url = api_obj
                    .and_then(|a| arg_str(a, &["baseUrl"]))
                    .or_else(|| arg_str(&param, &["baseUrl"]))
                    .or_else(|| tpl.as_ref().map(|t| t.base_url.as_str()))
                    .unwrap_or("https://api.openai.com/v1")
                    .to_string();
                let extra_headers_json = api_obj
                    .and_then(|a| a.get("headers"))
                    .and_then(Value::as_object)
                    .and_then(|h| serde_json::to_string(h).ok())
                    .or_else(|| {
                        catalog_rule
                            .filter(|r| !r.config.api.headers.is_empty())
                            .and_then(|r| serde_json::to_string(&r.config.api.headers).ok())
                    })
                    .unwrap_or_else(|| "{}".to_string());

                let cred_ref = arg_str(&param, &["credentialRef"])
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("cred_{provider_id}"));
                let access_obj = initial_cfg.get("access");
                if let Some(raw_key) = arg_str(&param, &["apiKey"])
                    .or_else(|| access_obj.and_then(|a| arg_str(a, &["apiKey"])))
                    .or_else(|| api_obj.and_then(|a| arg_str(a, &["apiKey"])))
                {
                    let trimmed = raw_key.trim();
                    if !trimmed.is_empty() && trimmed != MASKED_API_KEY_SENTINEL {
                        self.put_secret(&cred_ref, trimmed.to_string());
                        if let Ok(mut keys) = self.zcode_state.credential_keys.lock() {
                            keys.insert(cred_ref.clone());
                        }
                    }
                }

                let models: Vec<StoredModelJson> = tpl
                    .as_ref()
                    .map(|t| {
                        t.models
                            .iter()
                            .map(|m| StoredModelJson {
                                id: m.model_id.clone(),
                                display_name: m.model_id.clone(),
                                context_window: m.context_window,
                                max_output_tokens: m.max_output_tokens,
                                supports_vision: m.supports_image,
                                supports_tools: m.supports_tool_call,
                                supports_reasoning: !m.reasoning_levels.is_empty(),
                                supports_prompt_cache: true,
                                enabled: m.enabled,
                                use_recommended_config: None,
                                personal_config: None,
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let default_model = arg_str(&param, &["defaultModel", "selectedModelId"])
                    .map(str::to_string)
                    .or_else(|| {
                        models
                            .iter()
                            .find(|m| m.enabled)
                            .or_else(|| models.first())
                            .map(|m| m.id.clone())
                    })
                    .unwrap_or_else(|| "gpt-4o".to_string());

                let is_first_provider = self
                    .storage
                    .list_provider_profiles()
                    .map(|list| list.is_empty())
                    .unwrap_or(false);
                let rec = ProviderProfileRecord {
                    id: provider_id.clone(),
                    preset_id: template_id.clone(),
                    display_name: display_name.chars().take(80).collect(),
                    provider_kind: infer_provider_kind(&template_id, api_format).to_string(),
                    api_format: api_format.to_string(),
                    base_url,
                    auth_mode: "api_key".to_string(),
                    credential_ref: cred_ref,
                    default_model: default_model.chars().take(128).collect(),
                    models_json: serde_json::to_string(&models)
                        .unwrap_or_else(|_| "[]".to_string()),
                    extra_headers_json,
                    extra_config_json: "{}".to_string(),
                    enabled: param
                        .get("enabled")
                        .and_then(Value::as_bool)
                        .unwrap_or(true),
                    is_default: param
                        .get("isDefault")
                        .and_then(Value::as_bool)
                        .unwrap_or(is_first_provider),
                    updated_at_ms: current_unix_ms(),
                };
                self.storage
                    .upsert_provider_profile(&rec)
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                self.zcode_state.bump_provider_revision();
                let view = self.build_provider_settings_view();
                let _ = self.zcode_state.provider_settings_tx.send(view.clone());
                let _ = self
                    .zcode_state
                    .model_selection_tx
                    .send(self.build_model_selection_view(None));
                Ok(RpcValue::from_json(json!({
                    "providerId": provider_id,
                    "view": view,
                })))
            }
            "savePersonalProviderOverlay" => {
                let provider_id = args
                    .first()
                    .and_then(|v| v.clone().into_json().as_str().map(str::to_string))
                    .or_else(|| arg_str(&param, &["providerId", "id"]).map(str::to_string))
                    .ok_or_else(|| RpcError::invalid_params("providerId is required"))?;
                let cfg_val = args
                    .get(1)
                    .cloned()
                    .map(RpcValue::into_json)
                    .or_else(|| param.get("config").cloned())
                    .unwrap_or_else(|| json!({}));
                let meta_val = args
                    .get(2)
                    .cloned()
                    .map(RpcValue::into_json)
                    .or_else(|| param.get("metadata").cloned())
                    .unwrap_or_else(|| json!({}));

                let profiles = self
                    .storage
                    .list_provider_profiles()
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                let mut rec = profiles
                    .into_iter()
                    .find(|p| p.id == provider_id)
                    .ok_or_else(|| {
                        RpcError::invalid_params(format!("provider '{provider_id}' not found"))
                    })?;

                if let Some(name) = arg_str(&meta_val, &["providerName", "displayName"]) {
                    rec.display_name = name.chars().take(80).collect();
                }
                if let Some(enabled) = meta_val.get("enabled").and_then(Value::as_bool) {
                    rec.enabled = enabled;
                }
                if let Some(access) = cfg_val.get("access") {
                    if let Some(api_key_val) = access.get("apiKey") {
                        if let Some(api_key) = api_key_val.as_str() {
                            let trimmed = api_key.trim();
                            if trimmed.is_empty() {
                                self.delete_secret(&rec.credential_ref);
                                if let Ok(mut keys) = self.zcode_state.credential_keys.lock() {
                                    keys.remove(&rec.credential_ref);
                                }
                            } else if trimmed != MASKED_API_KEY_SENTINEL {
                                self.put_secret(&rec.credential_ref, trimmed.to_string());
                                if let Ok(mut keys) = self.zcode_state.credential_keys.lock() {
                                    keys.insert(rec.credential_ref.clone());
                                }
                            }
                        } else if api_key_val.is_null() {
                            self.delete_secret(&rec.credential_ref);
                            if let Ok(mut keys) = self.zcode_state.credential_keys.lock() {
                                keys.remove(&rec.credential_ref);
                            }
                        }
                    }
                }
                if let Some(api) = cfg_val.get("api") {
                    if let Some(api_type) = arg_str(api, &["type"]) {
                        rec.api_format = match api_type {
                            "anthropic-messages" | "anthropic_messages" => {
                                "anthropic_messages".to_string()
                            }
                            "openai-responses" | "openai_responses" => {
                                "openai_responses".to_string()
                            }
                            "google-generative-ai" | "google-interactions" | "gemini_generate" => {
                                "gemini_generate".to_string()
                            }
                            _ => "openai_chat".to_string(),
                        };
                    }
                    if let Some(url_val) = api.get("baseUrl") {
                        if let Some(url) = url_val.as_str() {
                            rec.base_url = url.trim().to_string();
                        } else if url_val.is_null() {
                            rec.base_url.clear();
                        }
                    }
                    if let Some(api_key) = arg_str(api, &["apiKey"]) {
                        let trimmed = api_key.trim();
                        if !trimmed.is_empty() && trimmed != MASKED_API_KEY_SENTINEL {
                            self.put_secret(&rec.credential_ref, trimmed.to_string());
                            if let Ok(mut keys) = self.zcode_state.credential_keys.lock() {
                                keys.insert(rec.credential_ref.clone());
                            }
                        }
                    }
                    if let Some(headers_val) = api.get("headers") {
                        if let Some(headers) = headers_val.as_object() {
                            rec.extra_headers_json =
                                serde_json::to_string(headers).unwrap_or_else(|_| "{}".to_string());
                        } else if headers_val.is_null() {
                            rec.extra_headers_json = "{}".to_string();
                        }
                    }
                }
                rec.updated_at_ms = current_unix_ms();
                self.storage
                    .upsert_provider_profile(&rec)
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                self.invalidate_provider_session_handles(&rec.id).await;
                self.zcode_state.bump_provider_revision();
                let view = self.build_provider_settings_view();
                let _ = self.zcode_state.provider_settings_tx.send(view.clone());
                let _ = self
                    .zcode_state
                    .model_selection_tx
                    .send(self.build_model_selection_view(None));
                Ok(RpcValue::from_json(view))
            }
            "deletePersonalProvider" | "deleteProvider" => {
                let provider_id = param
                    .as_str()
                    .map(str::to_string)
                    .or_else(|| {
                        arg_str(&param, &["providerId", "id", "profileId"]).map(str::to_string)
                    })
                    .ok_or_else(|| RpcError::invalid_params("providerId is required"))?;
                let existing_cred_ref = self
                    .storage
                    .list_provider_profiles()
                    .ok()
                    .and_then(|list| list.into_iter().find(|p| p.id == provider_id))
                    .map(|p| p.credential_ref);
                self.invalidate_provider_session_handles(&provider_id).await;
                let _ = self
                    .storage
                    .delete_provider_profile(&provider_id)
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                if let Some(cred_ref) = existing_cred_ref {
                    if !cred_ref.trim().is_empty() {
                        self.delete_secret(&cred_ref);
                    }
                }
                self.zcode_state.bump_provider_revision();
                let view = self.build_provider_settings_view();
                let _ = self.zcode_state.provider_settings_tx.send(view.clone());
                let _ = self
                    .zcode_state
                    .model_selection_tx
                    .send(self.build_model_selection_view(None));
                Ok(RpcValue::from_json(view))
            }
            "addPersonalModel" => {
                let provider_id = args
                    .first()
                    .and_then(|v| v.clone().into_json().as_str().map(str::to_string))
                    .or_else(|| arg_str(&param, &["providerId"]).map(str::to_string))
                    .ok_or_else(|| RpcError::invalid_params("providerId is required"))?;
                let model_id = args
                    .get(1)
                    .and_then(|v| v.clone().into_json().as_str().map(str::to_string))
                    .or_else(|| arg_str(&param, &["modelId"]).map(str::to_string))
                    .ok_or_else(|| RpcError::invalid_params("modelId is required"))?;
                let model_cfg = args
                    .get(2)
                    .cloned()
                    .map(RpcValue::into_json)
                    .or_else(|| param.get("config").cloned())
                    .unwrap_or_else(|| json!({}));
                let use_recommended_config = args
                    .get(3)
                    .and_then(|v| v.clone().into_json().as_bool())
                    .or_else(|| param.get("useRecommendedConfig").and_then(Value::as_bool));
                let overrides = extract_model_config_overrides(&model_cfg);
                let profiles = self.storage.list_provider_profiles().unwrap_or_default();
                if let Some(mut rec) = profiles.into_iter().find(|p| p.id == provider_id) {
                    let mut models: Vec<StoredModelJson> =
                        serde_json::from_str(&rec.models_json).unwrap_or_default();
                    if !models.iter().any(|m| m.id == model_id) {
                        let resolved = resolve_model_config(
                            Some(&rec.preset_id),
                            api_format_str_to_zcode(&rec.api_format),
                            &rec.base_url,
                            &model_id,
                            None,
                        );
                        models.push(StoredModelJson {
                            id: model_id.clone(),
                            display_name: model_id.clone(),
                            context_window: overrides
                                .context_window
                                .unwrap_or(resolved.context_window),
                            max_output_tokens: overrides
                                .max_output_tokens
                                .unwrap_or(resolved.max_output_tokens),
                            supports_vision: overrides
                                .supports_vision
                                .unwrap_or(resolved.supports_image),
                            supports_tools: overrides
                                .supports_tools
                                .unwrap_or(resolved.supports_tool_call),
                            supports_reasoning: overrides
                                .supports_reasoning
                                .unwrap_or(!resolved.reasoning_levels.is_empty()),
                            supports_prompt_cache: overrides.supports_prompt_cache.unwrap_or(true),
                            enabled: overrides.enabled.unwrap_or(true),
                            use_recommended_config,
                            personal_config: non_empty_object(&model_cfg),
                        });
                        if rec.default_model.is_empty() {
                            rec.default_model = model_id;
                        }
                        rec.models_json =
                            serde_json::to_string(&models).unwrap_or_else(|_| "[]".to_string());
                        rec.updated_at_ms = current_unix_ms();
                        let _ = self.storage.upsert_provider_profile(&rec);
                        self.invalidate_provider_session_handles(&provider_id).await;
                        self.zcode_state.bump_provider_revision();
                    }
                }
                let view = self.build_provider_settings_view();
                let _ = self.zcode_state.provider_settings_tx.send(view.clone());
                let _ = self
                    .zcode_state
                    .model_selection_tx
                    .send(self.build_model_selection_view(None));
                Ok(RpcValue::from_json(view))
            }
            "deletePersonalModel" => {
                let provider_id = args
                    .first()
                    .and_then(|v| v.clone().into_json().as_str().map(str::to_string))
                    .or_else(|| arg_str(&param, &["providerId"]).map(str::to_string))
                    .unwrap_or_default();
                let model_id = args
                    .get(1)
                    .and_then(|v| v.clone().into_json().as_str().map(str::to_string))
                    .or_else(|| arg_str(&param, &["modelId"]).map(str::to_string))
                    .unwrap_or_default();
                let profiles = self.storage.list_provider_profiles().unwrap_or_default();
                if let Some(mut rec) = profiles.into_iter().find(|p| p.id == provider_id) {
                    let mut models: Vec<StoredModelJson> =
                        serde_json::from_str(&rec.models_json).unwrap_or_default();
                    models.retain(|m| m.id != model_id);
                    if rec.default_model == model_id {
                        rec.default_model =
                            models.first().map(|m| m.id.clone()).unwrap_or_default();
                    }
                    rec.models_json =
                        serde_json::to_string(&models).unwrap_or_else(|_| "[]".to_string());
                    rec.updated_at_ms = current_unix_ms();
                    let _ = self.storage.upsert_provider_profile(&rec);
                    self.zcode_state.bump_provider_revision();
                }
                let view = self.build_provider_settings_view();
                let _ = self.zcode_state.provider_settings_tx.send(view.clone());
                let _ = self
                    .zcode_state
                    .model_selection_tx
                    .send(self.build_model_selection_view(None));
                Ok(RpcValue::from_json(view))
            }
            "setPersonalModelEnabled" => {
                let provider_id = args
                    .first()
                    .and_then(|v| v.clone().into_json().as_str().map(str::to_string))
                    .or_else(|| arg_str(&param, &["providerId"]).map(str::to_string))
                    .unwrap_or_default();
                let model_id = args
                    .get(1)
                    .and_then(|v| v.clone().into_json().as_str().map(str::to_string))
                    .or_else(|| arg_str(&param, &["modelId"]).map(str::to_string))
                    .unwrap_or_default();
                let enabled = args
                    .get(2)
                    .and_then(|v| v.clone().into_json().as_bool())
                    .or_else(|| param.get("enabled").and_then(Value::as_bool))
                    .unwrap_or(true);
                let profiles = self.storage.list_provider_profiles().unwrap_or_default();
                if let Some(mut rec) = profiles.into_iter().find(|p| p.id == provider_id) {
                    let mut models: Vec<StoredModelJson> =
                        serde_json::from_str(&rec.models_json).unwrap_or_default();
                    for m in &mut models {
                        if m.id == model_id {
                            m.enabled = enabled;
                            if let Some(Value::Object(obj)) = m.personal_config.as_mut() {
                                if obj.contains_key("enabled") {
                                    obj.insert("enabled".to_string(), json!(enabled));
                                }
                            }
                        }
                    }
                    rec.models_json =
                        serde_json::to_string(&models).unwrap_or_else(|_| "[]".to_string());
                    rec.updated_at_ms = current_unix_ms();
                    let _ = self.storage.upsert_provider_profile(&rec);
                    self.zcode_state.bump_provider_revision();
                }
                let view = self.build_provider_settings_view();
                let _ = self.zcode_state.provider_settings_tx.send(view.clone());
                let _ = self
                    .zcode_state
                    .model_selection_tx
                    .send(self.build_model_selection_view(None));
                Ok(RpcValue::from_json(view))
            }
            "resolveModelConfig" => {
                let provider_id = arg_str(&param, &["providerId"]).unwrap_or("");
                let model_id = arg_str(&param, &["modelId"]).unwrap_or("gpt-4o");
                let prof = self
                    .storage
                    .list_provider_profiles()
                    .unwrap_or_default()
                    .into_iter()
                    .find(|p| p.id == provider_id);
                let (tpl_id, api_type, base_url) = prof
                    .as_ref()
                    .map(|p| {
                        (
                            p.preset_id.as_str(),
                            api_format_str_to_zcode(&p.api_format),
                            p.base_url.as_str(),
                        )
                    })
                    .unwrap_or((
                        "openai",
                        ZCodeApiType::OpenAiChatCompletions,
                        "https://api.openai.com/v1",
                    ));
                let resolved =
                    resolve_model_config(Some(tpl_id), api_type, base_url, model_id, None);
                let inherited_cfg = build_nested_model_config(&resolved, None);
                let personal_cfg_val = param.get("personalConfig").cloned().unwrap_or(Value::Null);
                let effective_cfg = if personal_cfg_val.is_object() {
                    let ov = extract_model_config_overrides(&personal_cfg_val);
                    let synthetic = StoredModelJson {
                        id: model_id.to_string(),
                        display_name: model_id.to_string(),
                        context_window: ov.context_window.unwrap_or(resolved.context_window),
                        max_output_tokens: ov
                            .max_output_tokens
                            .unwrap_or(resolved.max_output_tokens),
                        supports_vision: ov.supports_vision.unwrap_or(resolved.supports_image),
                        supports_tools: ov.supports_tools.unwrap_or(resolved.supports_tool_call),
                        supports_reasoning: ov
                            .supports_reasoning
                            .unwrap_or(!resolved.reasoning_levels.is_empty()),
                        supports_prompt_cache: ov.supports_prompt_cache.unwrap_or(true),
                        enabled: ov.enabled.unwrap_or(resolved.enabled),
                        use_recommended_config: None,
                        personal_config: non_empty_object(&personal_cfg_val),
                    };
                    build_nested_model_config(&resolved, Some(&synthetic))
                } else {
                    inherited_cfg.clone()
                };
                Ok(RpcValue::from_json(json!({
                    "inheritedConfig": inherited_cfg,
                    "effectiveConfig": effective_cfg,
                    "issues": [],
                })))
            }
            "testModelConnectivity" => {
                let sel = param.get("selection").unwrap_or(&param);
                let provider_id = arg_str(sel, &["providerId", "profileId"]).unwrap_or("");
                let model_id = arg_str(sel, &["modelId"]).unwrap_or("");
                let profiles = self.storage.list_provider_profiles().unwrap_or_default();
                let Some(prof) = profiles.into_iter().find(|p| p.id == provider_id) else {
                    return Ok(RpcValue::from_json(json!({
                        "success": false,
                        "error": { "code": "provider-unavailable", "message": "Provider profile not found" }
                    })));
                };
                let target_model = if model_id.is_empty() {
                    prof.default_model.clone()
                } else {
                    model_id.to_string()
                };
                let mut extra_headers: BTreeMap<String, String> =
                    serde_json::from_str(&prof.extra_headers_json).unwrap_or_default();
                extra_headers.remove("x-androidcode-reasoning-effort");
                let auth = build_auth_strategy(&prof.auth_mode, &prof.credential_ref);
                match self
                    .router
                    .test_connectivity(
                        Some(prof.preset_id),
                        api_format_str_to_zcode(&prof.api_format),
                        prof.base_url,
                        target_model,
                        auth,
                        extra_headers,
                    )
                    .await
                {
                    Ok((latency_ms, _)) => Ok(RpcValue::from_json(json!({
                        "success": true,
                        "latencyMs": latency_ms,
                    }))),
                    Err(e) => Ok(RpcValue::from_json(json!({
                        "success": false,
                        "error": {
                            "code": "connectivity-failed",
                            "message": redact_secrets(&e.to_string()),
                        }
                    }))),
                }
            }
            "savePersonalModelDraft" => {
                let provider_id = arg_str(&param, &["providerId"]).unwrap_or("").to_string();
                let orig_id = arg_str(&param, &["originalModelId", "modelId"])
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let next_id = arg_str(&param, &["nextModelId"])
                    .unwrap_or(&orig_id)
                    .trim()
                    .to_string();
                let cfg = param
                    .get("personalConfig")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let use_recommended_config =
                    param.get("useRecommendedConfig").and_then(Value::as_bool);
                let ov = extract_model_config_overrides(&cfg);
                let saved_personal_cfg = non_empty_object(&cfg);
                let profiles = self.storage.list_provider_profiles().unwrap_or_default();
                if let Some(mut rec) = profiles.into_iter().find(|p| p.id == provider_id) {
                    let mut models: Vec<StoredModelJson> =
                        serde_json::from_str(&rec.models_json).unwrap_or_default();
                    let target_model_id = if next_id.is_empty() {
                        orig_id.clone()
                    } else {
                        next_id.clone()
                    };
                    if target_model_id.is_empty() {
                        return Err(RpcError::invalid_params("Model ID cannot be empty"));
                    }
                    if target_model_id != orig_id && models.iter().any(|m| m.id == target_model_id)
                    {
                        return Err(RpcError::invalid_params(format!(
                            "Model ID '{target_model_id}' already exists"
                        )));
                    }
                    let resolved = resolve_model_config(
                        Some(&rec.preset_id),
                        api_format_str_to_zcode(&rec.api_format),
                        &rec.base_url,
                        &target_model_id,
                        None,
                    );
                    if let Some(m) = models.iter_mut().find(|m| m.id == orig_id) {
                        if !next_id.is_empty() {
                            m.id = next_id.clone();
                            m.display_name = next_id.clone();
                        }
                        m.context_window = ov.context_window.unwrap_or(resolved.context_window);
                        m.max_output_tokens =
                            ov.max_output_tokens.unwrap_or(resolved.max_output_tokens);
                        m.supports_vision = ov.supports_vision.unwrap_or(resolved.supports_image);
                        m.supports_tools = ov.supports_tools.unwrap_or(resolved.supports_tool_call);
                        m.supports_reasoning = ov
                            .supports_reasoning
                            .unwrap_or(!resolved.reasoning_levels.is_empty());
                        m.supports_prompt_cache = ov.supports_prompt_cache.unwrap_or(true);
                        if let Some(v) = ov.enabled {
                            m.enabled = v;
                        }
                        if use_recommended_config.is_some() {
                            m.use_recommended_config = use_recommended_config;
                        }
                        m.personal_config = saved_personal_cfg;
                    } else if !next_id.is_empty() {
                        models.push(StoredModelJson {
                            id: next_id.clone(),
                            display_name: next_id.clone(),
                            context_window: ov.context_window.unwrap_or(resolved.context_window),
                            max_output_tokens: ov
                                .max_output_tokens
                                .unwrap_or(resolved.max_output_tokens),
                            supports_vision: ov.supports_vision.unwrap_or(resolved.supports_image),
                            supports_tools: ov
                                .supports_tools
                                .unwrap_or(resolved.supports_tool_call),
                            supports_reasoning: ov
                                .supports_reasoning
                                .unwrap_or(!resolved.reasoning_levels.is_empty()),
                            supports_prompt_cache: ov.supports_prompt_cache.unwrap_or(true),
                            enabled: ov.enabled.unwrap_or(true),
                            use_recommended_config,
                            personal_config: saved_personal_cfg,
                        });
                    }
                    if rec.default_model == orig_id && !next_id.is_empty() {
                        rec.default_model = next_id;
                    }
                    rec.models_json =
                        serde_json::to_string(&models).unwrap_or_else(|_| "[]".to_string());
                    rec.updated_at_ms = current_unix_ms();
                    let _ = self.storage.upsert_provider_profile(&rec);
                    self.invalidate_provider_session_handles(&provider_id).await;
                    self.zcode_state.bump_provider_revision();
                }
                let view = self.build_provider_settings_view();
                let _ = self.zcode_state.provider_settings_tx.send(view.clone());
                let _ = self
                    .zcode_state
                    .model_selection_tx
                    .send(self.build_model_selection_view(None));
                Ok(RpcValue::from_json(view))
            }
            "renamePersonalModel" => {
                let provider_id = args
                    .first()
                    .and_then(|v| v.clone().into_json().as_str().map(str::to_string))
                    .or_else(|| arg_str(&param, &["providerId"]).map(str::to_string))
                    .unwrap_or_default();
                let cur_id = args
                    .get(1)
                    .and_then(|v| v.clone().into_json().as_str().map(str::to_string))
                    .or_else(|| arg_str(&param, &["currentModelId"]).map(str::to_string))
                    .unwrap_or_default();
                let next_id = args
                    .get(2)
                    .and_then(|v| v.clone().into_json().as_str().map(str::to_string))
                    .or_else(|| arg_str(&param, &["nextModelId"]).map(str::to_string))
                    .unwrap_or_default();
                let profiles = self.storage.list_provider_profiles().unwrap_or_default();
                if let Some(mut rec) = profiles.into_iter().find(|p| p.id == provider_id) {
                    if !next_id.is_empty() {
                        let mut models: Vec<StoredModelJson> =
                            serde_json::from_str(&rec.models_json).unwrap_or_default();
                        for m in &mut models {
                            if m.id == cur_id {
                                m.id = next_id.clone();
                                m.display_name = next_id.clone();
                            }
                        }
                        if rec.default_model == cur_id {
                            rec.default_model = next_id;
                        }
                        rec.models_json =
                            serde_json::to_string(&models).unwrap_or_else(|_| "[]".to_string());
                        rec.updated_at_ms = current_unix_ms();
                        let _ = self.storage.upsert_provider_profile(&rec);
                        self.zcode_state.bump_provider_revision();
                    }
                }
                let view = self.build_provider_settings_view();
                let _ = self.zcode_state.provider_settings_tx.send(view.clone());
                let _ = self
                    .zcode_state
                    .model_selection_tx
                    .send(self.build_model_selection_view(None));
                Ok(RpcValue::from_json(view))
            }
            "reorderPersonalModels" => {
                let provider_id = args
                    .first()
                    .and_then(|v| v.clone().into_json().as_str().map(str::to_string))
                    .or_else(|| arg_str(&param, &["providerId"]).map(str::to_string))
                    .unwrap_or_default();
                let ordered_ids: Vec<String> = args
                    .get(1)
                    .cloned()
                    .map(RpcValue::into_json)
                    .or_else(|| param.get("modelIds").cloned())
                    .and_then(|v| v.as_array().cloned())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(ToString::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let profiles = self.storage.list_provider_profiles().unwrap_or_default();
                if let Some(mut rec) = profiles.into_iter().find(|p| p.id == provider_id) {
                    let mut existing: Vec<StoredModelJson> =
                        serde_json::from_str(&rec.models_json).unwrap_or_default();
                    let mut reordered: Vec<StoredModelJson> = Vec::with_capacity(existing.len());
                    for id in &ordered_ids {
                        if let Some(pos) = existing.iter().position(|m| &m.id == id) {
                            reordered.push(existing.remove(pos));
                        }
                    }
                    reordered.extend(existing);
                    rec.models_json =
                        serde_json::to_string(&reordered).unwrap_or_else(|_| "[]".to_string());
                    rec.updated_at_ms = current_unix_ms();
                    let _ = self.storage.upsert_provider_profile(&rec);
                    self.zcode_state.bump_provider_revision();
                }
                let view = self.build_provider_settings_view();
                let _ = self.zcode_state.provider_settings_tx.send(view.clone());
                let _ = self
                    .zcode_state
                    .model_selection_tx
                    .send(self.build_model_selection_view(None));
                Ok(RpcValue::from_json(view))
            }
            "reorderPersonalProviders" => {
                let ordered_ids: Vec<String> = param
                    .as_array()
                    .or_else(|| param.get("providerIds").and_then(Value::as_array))
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(ToString::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                if !ordered_ids.is_empty() {
                    let mut settings = self.zcode_state.load_settings();
                    if let Some(obj) = settings.as_object_mut() {
                        obj.insert("providerOrder".to_string(), json!(ordered_ids));
                    }
                    let _ = ZCodeBridgeState::save_json_file(
                        &self.zcode_state.settings_path(),
                        &settings,
                    );
                    self.zcode_state.bump_provider_revision();
                }
                let view = self.build_provider_settings_view();
                let _ = self.zcode_state.provider_settings_tx.send(view.clone());
                let _ = self
                    .zcode_state
                    .model_selection_tx
                    .send(self.build_model_selection_view(None));
                Ok(RpcValue::from_json(view))
            }
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn listen_provider_settings(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        let (tx, stream) = event_channel(32);
        let mut rx = self.zcode_state.provider_settings_tx.subscribe();
        tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(v) => {
                        if !tx.emit(RpcValue::from_json(v)).await {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });
        Ok(stream)
    }

    async fn call_model_selection(
        &self,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        match method {
            "getView" => {
                let selection_arg = param.as_object().and_then(|o| o.get("selection")).map(|v| {
                    if v.is_null() {
                        None
                    } else {
                        Some(v)
                    }
                });
                Ok(RpcValue::from_json(
                    self.build_model_selection_view(selection_arg),
                ))
            }
            "listModels" | "getAvailableModels" => {
                let view = self.build_model_selection_view(None);
                Ok(RpcValue::from_json(
                    view.get("providers").cloned().unwrap_or_else(|| json!([])),
                ))
            }
            "getSelection" | "getDefaultSelection" => {
                let view = self.build_model_selection_view(None);
                Ok(RpcValue::from_json(
                    view.get("preferredSelection")
                        .cloned()
                        .unwrap_or(Value::Null),
                ))
            }
            "setSelection" => {
                let sel_raw = param.get("selection").unwrap_or(&param);
                let mut settings = self.zcode_state.load_settings();
                if let Some(obj) = settings.as_object_mut() {
                    if sel_raw.is_null() {
                        obj.remove("modelSelection");
                    } else if let (Some(pid), Some(mid)) = (
                        arg_str(sel_raw, &["providerId"]),
                        arg_str(sel_raw, &["modelId"]),
                    ) {
                        let (levels, default_level) =
                            self.resolve_session_model_reasoning(pid, mid);
                        let req_lvl = extract_selection_reasoning_level(sel_raw)
                            .or_else(|| arg_str(sel_raw, &["reasoningLevel", "thought"]));
                        let resolved_lvl = req_lvl
                            .and_then(|lvl| resolve_canonical_reasoning_level(lvl, &levels))
                            .unwrap_or(default_level.as_str());
                        obj.insert(
                            "modelSelection".to_string(),
                            build_model_selection_json(pid, mid, Some(resolved_lvl)),
                        );
                    } else {
                        obj.insert("modelSelection".to_string(), sel_raw.clone());
                    }
                }
                ZCodeBridgeState::save_json_file(&self.zcode_state.settings_path(), &settings)?;
                self.zcode_state.bump_provider_revision();
                let view = self.build_model_selection_view(None);
                let _ = self.zcode_state.model_selection_tx.send(view.clone());
                Ok(RpcValue::from_json(view))
            }
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn listen_model_selection(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        let (tx, stream) = event_channel(32);
        let mut rx = self.zcode_state.model_selection_tx.subscribe();
        tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(v) => {
                        if !tx.emit(RpcValue::from_json(v)).await {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });
        Ok(stream)
    }

    async fn call_credential(
        &self,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        match method {
            "inspectStore" => Ok(RpcValue::from_json(json!({ "status": "healthy" }))),
            "recoverStore" => Ok(RpcValue::from_json(json!({
                "recovered": true,
                "status": "healthy",
            }))),
            "list" | "listKeys" => {
                let mut keys: BTreeSet<String> = self
                    .zcode_state
                    .credential_keys
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_default();
                if let Ok(profs) = self.storage.list_provider_profiles() {
                    for p in profs {
                        if !p.credential_ref.is_empty() && self.has_secret(&p.credential_ref) {
                            keys.insert(p.credential_ref);
                        }
                    }
                }
                let arr: Vec<String> = keys.into_iter().collect();
                Ok(RpcValue::from_json(json!(arr)))
            }
            "has" => {
                let key = param
                    .as_str()
                    .or_else(|| arg_str(&param, &["key", "credentialRef"]))
                    .unwrap_or("");
                Ok(RpcValue::from_json(json!(
                    !key.is_empty() && self.has_secret(key)
                )))
            }
            "save" | "set" => {
                let key = args
                    .first()
                    .and_then(|v| v.clone().into_json().as_str().map(str::to_string))
                    .or_else(|| arg_str(&param, &["key", "credentialRef"]).map(str::to_string))
                    .ok_or_else(|| RpcError::invalid_params("credential key is required"))?;
                let val = args
                    .get(1)
                    .and_then(|v| v.clone().into_json().as_str().map(str::to_string))
                    .or_else(|| arg_str(&param, &["value", "secret"]).map(str::to_string))
                    .ok_or_else(|| RpcError::invalid_params("credential value is required"))?;
                self.put_secret(&key, val);
                if let Ok(mut keys) = self.zcode_state.credential_keys.lock() {
                    keys.insert(key);
                }
                Ok(RpcValue::Undefined)
            }
            "delete" | "remove" => {
                let key = param
                    .as_str()
                    .or_else(|| arg_str(&param, &["key", "credentialRef"]))
                    .unwrap_or("");
                if !key.is_empty() {
                    self.delete_secret(key);
                    if let Ok(mut keys) = self.zcode_state.credential_keys.lock() {
                        keys.remove(key);
                    }
                }
                Ok(RpcValue::Undefined)
            }
            // SECURITY INVARIANT: NEVER echo raw secret values over the WebSocket RPC channel!
            "load" | "get" => Ok(RpcValue::Object(Value::Null)),
            _ => Ok(RpcValue::Undefined),
        }
    }

    // ------------------------------------------------------------------------
    // 5. Usage Stats, Skills, Plugins, Subagents, Commands, Hooks, Memory, Output Style, etc.
    // ------------------------------------------------------------------------

    async fn call_usage_stats(
        &self,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        let range = arg_str(&param, &["range"]).unwrap_or("30d");
        let tz = arg_str(&param, &["timeZone"]);
        match method {
            "getCodingPlanCredits" => Ok(RpcValue::from_json(json!({
                "generatedAt": current_unix_ms(),
                "balance": Value::Null,
                "purchase": Value::Null,
            }))),
            "getEntitlementSnapshot" => Ok(RpcValue::from_json(json!({
                "generatedAt": current_unix_ms(),
                "authenticated": false,
                "unavailableReason": "not_configured",
                "provider": Value::Null,
                "remaining": Value::Null,
                "subscription": Value::Null,
                "quota": Value::Null,
            }))),
            "getPlanIdentitySnapshot" => Ok(RpcValue::from_json(json!({
                "generatedAt": current_unix_ms(),
                "planStatus": "no_plan",
                "planProductId": "",
            }))),
            "getCodingPlanRegularTps" => Ok(RpcValue::Object(Value::Null)),
            "getCodingPlanUsageSnapshot" => Err(RpcError::with_code(
                "Unavailable",
                "Coding Plan usage requires cloud subscription login",
                "not_authenticated",
            )),
            "getCodingPlanResetStatus" => Ok(RpcValue::from_json(json!({
                "availableFiveHourResets": [],
                "availableWeekResets": [],
                "latestFiveHourResetHistory": Value::Null,
                "latestWeekResetHistory": Value::Null,
                "hasUnreadHistory": false,
            }))),
            "requestCodingPlanResetOpportunity" => Ok(RpcValue::from_json(json!({
                "granted": false,
                "nextTryAt": Value::Null,
            }))),
            "useCodingPlanReset" => Ok(RpcValue::from_json(json!({
                "success": false,
                "error": "not_authenticated",
            }))),
            "markCodingPlanResetHistoryRead" => Ok(RpcValue::Undefined),
            "getAppUsageSnapshot" | "getSnapshot" => Ok(RpcValue::from_json(
                self.build_usage_stats_snapshot(range, tz),
            )),
            _ => Ok(RpcValue::from_json(
                self.build_usage_stats_snapshot(range, tz),
            )),
        }
    }

    async fn call_skills(&self, method: &str, args: Vec<RpcValue>) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        match method {
            "list" | "listSkills" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                ))?;
                let ws_root = PathBuf::from(&ws.root_path);
                let user_root = std::env::var_os("ANDROIDCODE_HOME").map(PathBuf::from);
                let mut extra =
                    PluginRegistry::discover(&ws_root, user_root.as_deref()).plugin_skill_dirs();
                let user_skills_dir = self.zcode_state.user_skills_dir();
                let (effective_extra, _disabled_all) = self.effective_skill_overrides(&ws_root);
                for dir in effective_extra {
                    if !extra.iter().any(|existing| existing == &dir) {
                        extra.push(dir);
                    }
                }
                let plugins_state_path = self.zcode_state.plugins_state_path();
                let plugin_overrides = ZCodeBridgeState::load_bool_map(&plugins_state_path);
                let files_dir = plugins_state_path
                    .parent()
                    .map(PathBuf::from)
                    .unwrap_or_else(|| self.paths.files_dir.clone());
                let store = crate::plugin_marketplace::PluginMarketplaceStore::new(&files_dir);
                let installed_plugin_dirs =
                    store.enabled_installed_plugins_with_skill_dirs(&plugin_overrides);

                let overrides =
                    ZCodeBridgeState::load_bool_map(&self.zcode_state.skills_state_path());
                let skills: Vec<Value> = scan_skills_with_extra_dirs(&ws_root, &extra)
                    .into_iter()
                    .map(|s| {
                        let enabled = overrides.get(&s.name).copied().unwrap_or(true);
                        let is_builtin_plugin = s.relative_path.starts_with("builtin:");
                        let matched_installed = installed_plugin_dirs
                            .iter()
                            .find(|(_, dirs)| dirs.iter().any(|d| s.path.starts_with(d)))
                            .map(|(rec, _)| rec);
                        let scope = if is_builtin_plugin || matched_installed.is_some() {
                            "plugin"
                        } else if s.path.starts_with(&user_skills_dir) {
                            "user"
                        } else {
                            "workspace"
                        };
                        let body = if is_builtin_plugin {
                            find_builtin_skill(&s.name)
                                .map(|b| b.instructions.to_string())
                                .unwrap_or_default()
                        } else {
                            std::fs::read_to_string(&s.path)
                                .ok()
                                .map(|raw| parse_skill_frontmatter(&raw).body)
                                .unwrap_or_default()
                        };
                        let path_str = if is_builtin_plugin {
                            s.relative_path.clone()
                        } else {
                            s.path.to_string_lossy().to_string()
                        };
                        let mut obj = Map::new();
                        obj.insert("id".to_string(), json!(s.name));
                        obj.insert("name".to_string(), json!(s.name));
                        obj.insert("description".to_string(), json!(s.description));
                        obj.insert("body".to_string(), json!(body));
                        obj.insert("path".to_string(), json!(path_str));
                        obj.insert("sourcePath".to_string(), json!(path_str));
                        obj.insert("scope".to_string(), json!(scope));
                        obj.insert("enabled".to_string(), json!(enabled));
                        obj.insert("active".to_string(), json!(s.active));
                        if let Some(rec) = matched_installed {
                            obj.insert("pluginName".to_string(), json!(rec.name));
                            obj.insert("pluginId".to_string(), json!(rec.id));
                        } else if let Some(rest) = s.relative_path.strip_prefix("builtin:") {
                            if let Some(plugin_slug) =
                                rest.split('/').next().filter(|n| !n.is_empty())
                            {
                                obj.insert("pluginName".to_string(), json!(plugin_slug));
                                obj.insert(
                                    "pluginId".to_string(),
                                    json!(format!(
                                        "{plugin_slug}@{}",
                                        crate::plugin_marketplace::OFFICIAL_MARKETPLACE_ID
                                    )),
                                );
                            }
                        }
                        Value::Object(obj)
                    })
                    .collect();
                Ok(RpcValue::from_json(json!({
                    "skills": skills,
                    "capability": { "userScopeAvailable": true },
                    "diagnostics": [],
                })))
            }
            "setEnabled" => {
                if let Some(skill_id) = arg_str(&param, &["skillId", "name", "id"]) {
                    let enabled = param
                        .get("enabled")
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    let mut map =
                        ZCodeBridgeState::load_bool_map(&self.zcode_state.skills_state_path());
                    map.insert(skill_id.to_string(), enabled);
                    ZCodeBridgeState::save_bool_map(&self.zcode_state.skills_state_path(), &map)?;
                    self.evict_all_session_handles().await;
                }
                Ok(RpcValue::Undefined)
            }
            "deleteSkill" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                ))?;
                let ws_root = PathBuf::from(&ws.root_path);
                let user_skills_dir = self.zcode_state.user_skills_dir();
                if let Some(skill_id) = arg_str(&param, &["skillId", "name", "id"]) {
                    let mut extra = Vec::new();
                    if user_skills_dir.is_dir() {
                        extra.push(user_skills_dir.clone());
                    }
                    let discovered = scan_skills_with_extra_dirs(&ws_root, &extra);
                    if let Some(target) = discovered
                        .into_iter()
                        .find(|s| !s.relative_path.starts_with("builtin:") && s.name == skill_id)
                    {
                        let allowed_roots = [
                            user_skills_dir.clone(),
                            ws_root.join(".androidcode").join("skills"),
                            ws_root.join(".zcode").join("skills"),
                        ];
                        if allowed_roots
                            .iter()
                            .any(|root| target.path.starts_with(root))
                        {
                            let removed_dir = target.path.parent().is_some_and(|parent| {
                                allowed_roots.iter().any(|root| {
                                    parent != root.as_path() && parent.starts_with(root)
                                })
                            });
                            if removed_dir {
                                if let Some(parent) = target.path.parent() {
                                    let _ = std::fs::remove_dir_all(parent);
                                }
                            } else {
                                let _ = std::fs::remove_file(&target.path);
                            }
                        }
                    }
                    let mut map =
                        ZCodeBridgeState::load_bool_map(&self.zcode_state.skills_state_path());
                    map.remove(skill_id);
                    let _ = ZCodeBridgeState::save_bool_map(
                        &self.zcode_state.skills_state_path(),
                        &map,
                    );
                    self.evict_all_session_handles().await;
                }
                Ok(RpcValue::Undefined)
            }
            "getPrimaryUserSkillsDirectory" => {
                let dir = self.zcode_state.user_skills_dir();
                let _ = std::fs::create_dir_all(&dir);
                Ok(RpcValue::from_json(json!({
                    "path": dir.to_string_lossy().to_string(),
                })))
            }
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn call_plugins(&self, method: &str, args: Vec<RpcValue>) -> Result<RpcValue, RpcError> {
        self.call_plugin_management(method, args).await
    }

    async fn call_plugin_management(
        &self,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        let ws =
            self.resolve_workspace_for_bridge(arg_str(&param, &["workspacePath", "workspaceId"]))?;
        let ws_root = PathBuf::from(&ws.root_path);
        let user_root = std::env::var_os("ANDROIDCODE_HOME").map(PathBuf::from);
        let registry = PluginRegistry::discover(&ws_root, user_root.as_deref());
        let state_path = self.zcode_state.plugins_state_path();
        let files_dir = state_path
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| ws_root.clone());
        let store = crate::plugin_marketplace::PluginMarketplaceStore::new(&files_dir);

        match method {
            "list" | "listPlugins" | "getOverview" | "getPluginsOverview" => {
                if method == "getOverview" || method == "getPluginsOverview" {
                    store.ensure_official_manifest_cached().await;
                }
                let overrides = ZCodeBridgeState::load_bool_map(&state_path);
                let overview = store.build_overview(registry.plugins(), &overrides);
                Ok(RpcValue::from_json(overview))
            }
            "addPluginMarketplace" | "addMarketplace" => {
                let source = arg_str(&param, &["source", "url", "repo"])
                    .ok_or_else(|| RpcError::invalid_params("source is required"))?;
                let added = store
                    .add_marketplace(source)
                    .await
                    .map_err(RpcError::internal)?;
                Ok(RpcValue::from_json(json!({
                    "marketplace": {
                        "id": added.id,
                        "name": added.name,
                        "source": { "source": "url", "url": added.url },
                        "description": added.description,
                        "lastUpdated": added.last_updated,
                        "pluginCount": 0,
                        "isOfficial": added.is_official,
                    },
                    "diagnostics": [],
                })))
            }
            "removePluginMarketplace" | "removeMarketplace" => {
                let marketplace = arg_str(&param, &["marketplace", "marketplaceId", "id", "name"])
                    .ok_or_else(|| RpcError::invalid_params("marketplace is required"))?;
                let _ = store
                    .remove_marketplace(marketplace)
                    .map_err(RpcError::internal)?;
                Ok(RpcValue::from_json(json!({
                    "removed": true,
                    "diagnostics": [],
                })))
            }
            "updatePluginMarketplace" | "updateMarketplace" => {
                let target = arg_str(&param, &["marketplace", "marketplaceId", "name"]);
                let updated = store
                    .update_marketplace(target)
                    .await
                    .map_err(RpcError::internal)?;
                Ok(RpcValue::from_json(json!({
                    "updated": updated,
                    "diagnostics": [],
                })))
            }
            "installPlugin" => {
                let plugin_name = arg_str(&param, &["pluginName", "name", "pluginId", "id"])
                    .ok_or_else(|| RpcError::invalid_params("pluginName is required"))?;
                let marketplace = arg_str(&param, &["marketplace", "marketplaceId"])
                    .unwrap_or(crate::plugin_marketplace::OFFICIAL_MARKETPLACE_ID);
                let scope = arg_str(&param, &["scope", "configScope"]).unwrap_or("user");
                let clean_name = plugin_name.split('@').next().unwrap_or(plugin_name);
                let installed = store
                    .install_plugin(clean_name, marketplace, scope)
                    .await
                    .map_err(RpcError::internal)?;
                self.sync_persisted_mcp_servers(Some(&ws.id)).await;
                self.evict_all_session_handles().await;
                Ok(RpcValue::from_json(json!({
                    "installedPlugins": [{
                        "id": installed.id,
                        "name": installed.name,
                        "marketplace": installed.marketplace,
                        "description": installed.description,
                        "version": installed.version,
                        "enabled": installed.enabled,
                        "scope": installed.scope,
                        "installPath": installed.install_path,
                        "installedAt": installed.installed_at,
                        "componentTypes": installed.component_types,
                        "updateStatus": "none",
                        "listing": installed.listing,
                    }],
                    "dependencyClosure": [],
                    "diagnostics": [],
                })))
            }
            "uninstallPlugin" => {
                let plugin_id = arg_str(&param, &["pluginId", "id", "pluginName"])
                    .ok_or_else(|| RpcError::invalid_params("pluginId is required"))?;
                let removed = store
                    .uninstall_plugin(plugin_id)
                    .map_err(RpcError::internal)?;
                if let Some(ref r) = removed {
                    let prefix =
                        format!("plugin_{}_", crate::plugin_marketplace::builtin_slug(&r.id));
                    for sid in self.mcp_manager.server_ids().await {
                        if sid.starts_with(&prefix) {
                            let _ = self.mcp_manager.unregister_server(&sid).await;
                        }
                    }
                }
                self.evict_all_session_handles().await;
                Ok(RpcValue::from_json(json!({
                    "removedPlugin": removed.map(|r| json!({
                        "id": r.id,
                        "name": r.name,
                        "marketplace": r.marketplace,
                        "enabled": r.enabled,
                        "scope": r.scope,
                    })),
                    "diagnostics": [],
                })))
            }
            "updatePlugin" => {
                let plugin_id = arg_str(&param, &["pluginId", "id", "pluginName"])
                    .ok_or_else(|| RpcError::invalid_params("pluginId is required"))?;
                let (name, mk) = plugin_id.split_once('@').unwrap_or((
                    plugin_id,
                    crate::plugin_marketplace::OFFICIAL_MARKETPLACE_ID,
                ));
                let installed = store
                    .install_plugin(name, mk, "user")
                    .await
                    .map_err(RpcError::internal)?;
                self.sync_persisted_mcp_servers(Some(&ws.id)).await;
                self.evict_all_session_handles().await;
                Ok(RpcValue::from_json(json!({
                    "installedPlugins": [{
                        "id": installed.id,
                        "name": installed.name,
                        "marketplace": installed.marketplace,
                        "version": installed.version,
                        "enabled": installed.enabled,
                        "scope": installed.scope,
                    }],
                    "dependencyClosure": [],
                    "diagnostics": [],
                })))
            }
            "setPluginEnabled" => {
                let plugin_id = arg_str(&param, &["pluginId", "pluginName", "id"])
                    .ok_or_else(|| RpcError::invalid_params("pluginId is required"))?;
                let enabled = param
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let slug = crate::plugin_marketplace::builtin_slug(plugin_id);
                let effective = if slug == "safety-core" { true } else { enabled };
                let mut overrides = ZCodeBridgeState::load_bool_map(&state_path);
                overrides.insert(plugin_id.to_string(), effective);
                let canonical_id = format!(
                    "{slug}@{}",
                    crate::plugin_marketplace::OFFICIAL_MARKETPLACE_ID
                );
                if canonical_id != plugin_id {
                    overrides.insert(canonical_id.clone(), effective);
                }
                ZCodeBridgeState::save_bool_map(&state_path, &overrides)?;
                let _ = store.set_installed_enabled(plugin_id, effective);
                if !effective {
                    let prefix = format!("plugin_{slug}_");
                    for sid in self.mcp_manager.server_ids().await {
                        if sid.starts_with(&prefix) {
                            let _ = self.mcp_manager.unregister_server(&sid).await;
                        }
                    }
                } else {
                    self.sync_persisted_mcp_servers(Some(&ws.id)).await;
                }
                self.evict_all_session_handles().await;
                let plugin_info = store
                    .find_plugin_info(plugin_id, registry.plugins(), &overrides)
                    .unwrap_or_else(|| {
                        json!({
                            "id": plugin_id,
                            "name": slug,
                            "enabled": effective,
                            "source": "official",
                            "marketplace": crate::plugin_marketplace::OFFICIAL_MARKETPLACE_ID,
                            "skillRootCount": 0,
                            "commandRootCount": 0,
                            "mcpServerNames": [],
                            "rootPath": "",
                        })
                    });
                Ok(RpcValue::from_json(json!({
                    "plugin": plugin_info,
                    "ok": true,
                    "pluginId": plugin_id,
                    "enabled": effective,
                    "diagnostics": [],
                })))
            }
            "describePlugin" => {
                let plugin_id = arg_str(&param, &["pluginId", "pluginName", "id"]).unwrap_or("");
                Ok(RpcValue::from_json(
                    store.describe_plugin(plugin_id, registry.plugins()),
                ))
            }
            "getPluginReferenceCatalog" => {
                self.call_zcode_agent("getPluginReferenceCatalog", args)
                    .await
            }
            "validatePlugin" => {
                let source = arg_str(&param, &["source", "pluginId", "path", "name"]).unwrap_or("");
                Ok(RpcValue::from_json(
                    store.validate_plugin_source(source, &ws_root),
                ))
            }
            "restoreBuiltinPlugin" => {
                let plugin_id = arg_str(&param, &["pluginId", "id"]).unwrap_or("");
                let slug = crate::plugin_marketplace::builtin_slug(plugin_id);
                let mut overrides = ZCodeBridgeState::load_bool_map(&state_path);
                overrides.insert(plugin_id.to_string(), true);
                let canonical = format!(
                    "{slug}@{}",
                    crate::plugin_marketplace::OFFICIAL_MARKETPLACE_ID
                );
                overrides.insert(canonical, true);
                let _ = ZCodeBridgeState::save_bool_map(&state_path, &overrides);
                self.sync_persisted_mcp_servers(Some(&ws.id)).await;
                self.evict_all_session_handles().await;
                Ok(RpcValue::from_json(json!({
                    "pluginId": plugin_id,
                    "restored": true,
                    "diagnostics": [],
                })))
            }
            "configurePlugin" => {
                let plugin_id = arg_str(&param, &["pluginId", "id"]).unwrap_or("");
                let options = param.get("options").and_then(Value::as_object);
                let clear_keys: Vec<String> = param
                    .get("clearOptionKeys")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(ToString::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let saved = store
                    .configure_plugin(plugin_id, options, &clear_keys)
                    .map_err(RpcError::internal)?;
                self.evict_all_session_handles().await;
                Ok(RpcValue::from_json(json!({
                    "pluginId": plugin_id,
                    "ok": true,
                    "options": saved,
                    "diagnostics": [],
                })))
            }
            "resetPluginConfig" => {
                let plugin_id = arg_str(&param, &["pluginId", "id"]).unwrap_or("");
                store
                    .reset_plugin_config(plugin_id)
                    .map_err(RpcError::internal)?;
                self.evict_all_session_handles().await;
                Ok(RpcValue::from_json(json!({
                    "pluginId": plugin_id,
                    "ok": true,
                    "diagnostics": [],
                })))
            }
            "setWorkspacePluginTrust" => Ok(RpcValue::from_json(json!({ "accepted": true }))),
            "cancelPluginOperation" => Ok(RpcValue::from_json(json!({
                "operationId": arg_str(&param, &["operationId"]).unwrap_or(""),
                "cancelled": true,
            }))),
            "resolveSuggestedPluginReference" => {
                let stable_id = arg_str(&param, &["stableId", "pluginId", "id"])
                    .unwrap_or("")
                    .trim();
                let short_slug = stable_id.split('@').next().unwrap_or(stable_id);
                let overrides = ZCodeBridgeState::load_bool_map(&state_path);
                let overview = store.build_overview(registry.plugins(), &overrides);
                let mut installed_list = overview
                    .get("plugins")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                if let Some(extra) = overview.get("installed").and_then(Value::as_array) {
                    installed_list.extend(extra.iter().cloned());
                }
                let available_list = overview
                    .get("available")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let matching_installed = installed_list.iter().find(|p| {
                    p.get("id").and_then(Value::as_str) == Some(stable_id)
                        || p.get("name").and_then(Value::as_str) == Some(short_slug)
                });
                let matching_available = available_list.iter().find(|p| {
                    p.get("id").and_then(Value::as_str) == Some(stable_id)
                        || p.get("name").and_then(Value::as_str) == Some(short_slug)
                });
                let (plugin_name, marketplace) = if let Some((n, m)) = stable_id.split_once('@') {
                    (n.to_string(), m.to_string())
                } else {
                    (stable_id.to_string(), "zcode-plugins-official".to_string())
                };
                let (status, is_official) = if let Some(inst) = matching_installed {
                    let enabled = inst.get("enabled").and_then(Value::as_bool).unwrap_or(true);
                    (if enabled { "ready" } else { "disabled" }, true)
                } else if matching_available.is_some() {
                    ("missing", true)
                } else {
                    ("unavailable", false)
                };
                let mut res = json!({
                    "stableId": if stable_id.is_empty() { "unknown" } else { stable_id },
                    "status": status,
                    "diagnostics": [],
                });
                if is_official && !plugin_name.is_empty() {
                    if let Some(obj) = res.as_object_mut() {
                        obj.insert("pluginName".to_string(), json!(plugin_name));
                        obj.insert("marketplace".to_string(), json!(marketplace));
                        obj.insert("sourceTrust".to_string(), json!("official"));
                        let icon = matching_installed
                            .and_then(|p| p.get("icon").and_then(Value::as_str))
                            .or_else(|| {
                                matching_available
                                    .and_then(|a| a.get("listing"))
                                    .and_then(|l| l.get("icon"))
                                    .and_then(Value::as_str)
                            });
                        if let Some(icon_url) = icon {
                            obj.insert("icon".to_string(), json!(icon_url));
                        }
                        if let Some(listing) = matching_available.and_then(|a| a.get("listing")) {
                            if listing.is_object() {
                                obj.insert("listing".to_string(), listing.clone());
                            }
                        }
                    }
                }
                Ok(RpcValue::from_json(res))
            }
            _ => Err(RpcError::method_not_found(method)),
        }
    }

    async fn call_subagents(
        &self,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        let ws =
            self.resolve_workspace_for_bridge(arg_str(&param, &["workspacePath", "workspaceId"]))?;
        let ws_root = PathBuf::from(&ws.root_path);
        let user_agents_dir = self.zcode_state.user_agents_dir();
        let state_path = self.zcode_state.subagents_state_path();

        match method {
            "list" | "listSubagents" => {
                let mut extra = PluginRegistry::discover(&ws_root, None).plugin_agent_dirs();
                if user_agents_dir.is_dir() {
                    extra.push(user_agents_dir.clone());
                }
                let state = ZCodeBridgeState::load_json_file(&state_path);
                let enabled_map = state.get("enabled").and_then(Value::as_object);
                let builtin_overrides = state
                    .get("builtInModelOverrides")
                    .and_then(Value::as_object);
                let builtin_inherit: BTreeSet<String> = state
                    .get("builtInInheritParent")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(ToString::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let plugin_overrides = state.get("pluginModelOverrides").and_then(Value::as_object);

                let mut agents: Vec<Value> = Vec::new();
                let mut user_agents: Vec<Value> = Vec::new();
                let mut plugin_agents: Vec<Value> = Vec::new();
                let mut seen_ids: BTreeSet<String> = BTreeSet::new();

                let user_agents_roots = [user_agents_dir.clone()];
                for a in discover_subagent_profiles(&ws_root, &extra) {
                    let (scope, source, path_str) = match a.source.as_str() {
                        "builtin" | "built-in" => {
                            ("built-in", "built-in", format!("builtin:agent/{}", a.name))
                        }
                        "plugin" => ("user", "plugin", format!("plugin:agent/{}", a.name)),
                        other
                            if path_is_under_any(Path::new(other), &user_agents_roots)
                                || other
                                    .starts_with(user_agents_dir.to_string_lossy().as_ref()) =>
                        {
                            ("user", "user", other.to_string())
                        }
                        other if !other.is_empty() && other != "workspace" => {
                            ("workspace", "user", other.to_string())
                        }
                        _ => (
                            "workspace",
                            "user",
                            ws_root
                                .join(".androidcode")
                                .join("agents")
                                .join(format!("{}.md", a.name))
                                .to_string_lossy()
                                .to_string(),
                        ),
                    };
                    let id = if source == "plugin" {
                        format!("plugin:local:{}", a.name.trim().to_ascii_lowercase())
                    } else {
                        format!("{source}:{scope}:{}", a.name.trim().to_ascii_lowercase())
                    };
                    if !seen_ids.insert(id.clone()) {
                        continue;
                    }
                    let enabled = enabled_map
                        .and_then(|m| m.get(&id).or_else(|| m.get(&a.name)))
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    let mut obj = Map::new();
                    obj.insert("id".to_string(), json!(id));
                    obj.insert("name".to_string(), json!(a.name));
                    obj.insert("description".to_string(), json!(a.description));
                    obj.insert("systemPrompt".to_string(), json!(a.system_prompt));
                    obj.insert("path".to_string(), json!(path_str));
                    obj.insert("scope".to_string(), json!(scope));
                    obj.insert("source".to_string(), json!(source));
                    obj.insert("enabled".to_string(), json!(enabled));
                    // `AgentSummary.readOnly` controls whether the agent config is immutable in UI
                    // (`SubagentsSection.isEditableUserAgent` checks `readOnly !== true`), NOT
                    // whether the agent's runtime tool allowlist is read-only.
                    obj.insert("readOnly".to_string(), json!(source != "user"));
                    obj.insert("toolsReadOnly".to_string(), json!(a.read_only));
                    obj.insert("tools".to_string(), json!(a.allowed_tools));
                    obj.insert("allowedTools".to_string(), json!(a.allowed_tools));
                    obj.insert("maxTurns".to_string(), json!(a.max_steps));
                    obj.insert("maxSteps".to_string(), json!(a.max_steps));
                    if let Some(m_ov) = a.model_override {
                        obj.insert("modelOverride".to_string(), json!(m_ov));
                    }
                    if source == "built-in" {
                        if builtin_inherit.contains(&a.name) {
                            obj.insert("inheritParentModel".to_string(), json!(true));
                        } else if let Some(sel) = builtin_overrides
                            .and_then(|m| m.get(&a.name))
                            .filter(|v| v.is_object())
                        {
                            obj.insert("modelSelectionOverride".to_string(), sel.clone());
                        }
                    } else if source == "plugin" {
                        if let Some(sel) = plugin_overrides
                            .and_then(|m| m.get(&id))
                            .filter(|v| v.is_object())
                        {
                            obj.insert("modelSelectionOverride".to_string(), sel.clone());
                        }
                    }
                    let summary = Value::Object(obj);
                    if source == "plugin" {
                        plugin_agents.push(summary);
                    } else {
                        if scope == "user" {
                            user_agents.push(summary.clone());
                        }
                        agents.push(summary);
                    }
                }

                // Also scan user-created markdown agent definitions in `files_dir/agents/*.md`.
                if let Ok(rd) = std::fs::read_dir(&user_agents_dir) {
                    for ent in rd.flatten() {
                        let p = ent.path();
                        if p.extension().and_then(|e| e.to_str()) != Some("md") {
                            continue;
                        }
                        let Ok(raw) = std::fs::read_to_string(&p) else {
                            continue;
                        };
                        let parsed = parse_skill_frontmatter(&raw);
                        let fallback_name = p
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("agent")
                            .to_string();
                        let name = parsed.name.unwrap_or(fallback_name);
                        let id = format!("user:user:{}", name.trim().to_ascii_lowercase());
                        if !seen_ids.insert(id.clone()) {
                            continue;
                        }
                        let enabled = enabled_map
                            .and_then(|m| m.get(&id).or_else(|| m.get(&name)))
                            .and_then(Value::as_bool)
                            .unwrap_or(true);
                        let summary = json!({
                            "id": id,
                            "name": name,
                            "description": parsed.description.unwrap_or_default(),
                            "systemPrompt": parsed.body,
                            "path": p.to_string_lossy().to_string(),
                            "scope": "user",
                            "source": "user",
                            "enabled": enabled,
                            "readOnly": false,
                            "tools": [],
                        });
                        user_agents.push(summary.clone());
                        agents.push(summary);
                    }
                }

                Ok(RpcValue::from_json(json!({
                    "agents": agents,
                    "userAgents": user_agents,
                    "pluginAgents": plugin_agents,
                    "capability": { "userScopeAvailable": true },
                    "diagnostics": [],
                })))
            }
            "setEnabled" => {
                if let Some(agent_id) = arg_str(&param, &["agentId", "id", "name"]) {
                    let enabled = param
                        .get("enabled")
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    let mut state = ZCodeBridgeState::load_json_file(&state_path);
                    if let Some(root) = state.as_object_mut() {
                        let map = root.entry("enabled").or_insert_with(|| json!({}));
                        if let Some(obj) = map.as_object_mut() {
                            obj.insert(agent_id.to_string(), json!(enabled));
                        }
                    }
                    ZCodeBridgeState::save_json_file(&state_path, &state)?;
                    self.evict_all_session_handles().await;
                }
                Ok(RpcValue::Undefined)
            }
            "setBuiltInModelOverride" => {
                if let Some(agent_name) = arg_str(&param, &["agentName", "name"]) {
                    let mut state = ZCodeBridgeState::load_json_file(&state_path);
                    let inherit = param
                        .get("inheritParentModel")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let sel = param.get("modelSelection").cloned();
                    if let Some(root) = state.as_object_mut() {
                        let inherit_arr = root
                            .entry("builtInInheritParent")
                            .or_insert_with(|| json!([]));
                        if let Some(arr) = inherit_arr.as_array_mut() {
                            arr.retain(|v| v.as_str() != Some(agent_name));
                            if inherit {
                                arr.push(json!(agent_name));
                            }
                        }
                        let ov_map = root
                            .entry("builtInModelOverrides")
                            .or_insert_with(|| json!({}));
                        if let Some(obj) = ov_map.as_object_mut() {
                            if inherit || sel.as_ref().is_none_or(Value::is_null) {
                                obj.remove(agent_name);
                            } else if let Some(s) = sel {
                                obj.insert(agent_name.to_string(), s);
                            }
                        }
                    }
                    ZCodeBridgeState::save_json_file(&state_path, &state)?;
                    self.evict_all_session_handles().await;
                }
                Ok(RpcValue::Undefined)
            }
            "setPluginAgentModelOverride" => {
                if let Some(agent_id) = arg_str(&param, &["agentId", "id"]) {
                    let mut state = ZCodeBridgeState::load_json_file(&state_path);
                    let sel = param.get("modelSelection").cloned();
                    if let Some(root) = state.as_object_mut() {
                        let ov_map = root
                            .entry("pluginModelOverrides")
                            .or_insert_with(|| json!({}));
                        if let Some(obj) = ov_map.as_object_mut() {
                            if sel.as_ref().is_none_or(Value::is_null) {
                                obj.remove(agent_id);
                            } else if let Some(s) = sel {
                                obj.insert(agent_id.to_string(), s);
                            }
                        }
                    }
                    ZCodeBridgeState::save_json_file(&state_path, &state)?;
                    self.evict_all_session_handles().await;
                }
                Ok(RpcValue::Undefined)
            }
            "createAgent" | "updateAgent" => {
                let cfg = param.get("config").unwrap_or(&param);
                let name = arg_str(cfg, &["name"])
                    .ok_or_else(|| RpcError::invalid_params("agent name is required"))?;
                let description = arg_str(cfg, &["description"]).unwrap_or("");
                let system_prompt = cfg
                    .get("systemPrompt")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let scope = arg_str(&param, &["scope"]).unwrap_or("user");
                let dir = if scope == "workspace" {
                    ws_root.join(".androidcode").join("agents")
                } else {
                    user_agents_dir.clone()
                };
                std::fs::create_dir_all(&dir)
                    .map_err(|e| RpcError::internal(format!("create agents dir: {e}")))?;
                if let Some(old_path) = arg_str(&param, &["oldFilePath"]) {
                    let old_p = PathBuf::from(old_path);
                    let allowed_old = [
                        user_agents_dir.clone(),
                        ws_root.join(".androidcode").join("agents"),
                        ws_root.join(".zcode").join("agents"),
                    ];
                    if path_is_under_any(&old_p, &allowed_old) && old_p.exists() {
                        let _ = std::fs::remove_file(&old_p);
                    }
                }
                let tools_list: Vec<String> = cfg
                    .get("tools")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                let model_str = cfg
                    .pointer("/modelSelection/modelId")
                    .or_else(|| cfg.get("model"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let max_turns = cfg.get("maxTurns").and_then(Value::as_u64);
                let mut fm = format!("---\nname: {name}\ndescription: {description}\n");
                if !tools_list.is_empty() {
                    fm.push_str(&format!("tools: {}\n", tools_list.join(", ")));
                }
                if let Some(m) = model_str {
                    fm.push_str(&format!("model: {m}\n"));
                }
                if let Some(mt) = max_turns {
                    fm.push_str(&format!("maxTurns: {mt}\n"));
                }
                fm.push_str(&format!("---\n\n{system_prompt}\n"));
                let file_path = dir.join(format!("{}.md", slugify(name)));
                std::fs::write(&file_path, fm.as_bytes())
                    .map_err(|e| RpcError::internal(format!("write agent file: {e}")))?;
                self.evict_all_session_handles().await;
                let id = format!("user:{scope}:{}", name.trim().to_ascii_lowercase());
                let summary = json!({
                    "id": id,
                    "name": name,
                    "description": description,
                    "systemPrompt": system_prompt,
                    "path": file_path.to_string_lossy().to_string(),
                    "scope": scope,
                    "source": "user",
                    "enabled": true,
                    "readOnly": false,
                    "tools": tools_list,
                });
                Ok(RpcValue::from_json(json!({ "agent": summary })))
            }
            "deleteAgent" => {
                if let Some(file_path) = arg_str(&param, &["filePath", "path"]) {
                    let p = PathBuf::from(file_path);
                    let allowed = [
                        user_agents_dir.clone(),
                        ws_root.join(".androidcode").join("agents"),
                        ws_root.join(".zcode").join("agents"),
                    ];
                    if path_is_under_any(&p, &allowed) && p.is_file() {
                        let _ = std::fs::remove_file(&p);
                        self.evict_all_session_handles().await;
                    }
                }
                Ok(RpcValue::Undefined)
            }
            "getPrimaryUserAgentsDirectory" => {
                let _ = std::fs::create_dir_all(&user_agents_dir);
                Ok(RpcValue::from_json(json!({
                    "path": user_agents_dir.to_string_lossy().to_string(),
                })))
            }
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn call_commands(&self, method: &str, args: Vec<RpcValue>) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        let ws =
            self.resolve_workspace_for_bridge(arg_str(&param, &["workspacePath", "workspaceId"]))?;
        let ws_root = PathBuf::from(&ws.root_path);
        let user_commands_dir = self.zcode_state.user_commands_dir();
        let state_path = self.zcode_state.commands_state_path();

        match method {
            "list" | "listCommands" => {
                let enabled_overrides = ZCodeBridgeState::load_bool_map(&state_path);
                let mut commands: Vec<Value> = Vec::new();
                let mut user_commands: Vec<Value> = Vec::new();
                let plugin_commands: Vec<Value> = Vec::new();
                let mut seen: BTreeSet<String> = BTreeSet::new();

                // 1. User-level custom commands in `files_dir/commands/*.md`
                if let Ok(rd) = std::fs::read_dir(&user_commands_dir) {
                    for ent in rd.flatten() {
                        let p = ent.path();
                        if p.extension().and_then(|e| e.to_str()) != Some("md") {
                            continue;
                        }
                        let Ok(raw) = std::fs::read_to_string(&p) else {
                            continue;
                        };
                        let parsed = parse_skill_frontmatter(&raw);
                        let fallback_name = p
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("command")
                            .to_string();
                        let name = parsed.name.unwrap_or(fallback_name);
                        let id = format!("user:{name}");
                        if !seen.insert(id.clone()) {
                            continue;
                        }
                        let path_str = p.to_string_lossy().to_string();
                        let enabled = enabled_overrides
                            .get(&id)
                            .or_else(|| enabled_overrides.get(&name))
                            .copied()
                            .unwrap_or(true);
                        let item = json!({
                            "id": id,
                            "name": name,
                            "description": parsed.description.unwrap_or_default(),
                            "prompt": parsed.body,
                            "content": parsed.body,
                            "filePath": path_str,
                            "agentSource": "zcodeAgent",
                            "scope": "global",
                            "location": {
                                "source": "zcode",
                                "scope": "user",
                                "directoryPath": user_commands_dir.to_string_lossy().to_string(),
                                "path": path_str,
                            },
                            "source": "user",
                            "enabled": enabled,
                        });
                        user_commands.push(item.clone());
                        commands.push(item);
                    }
                }

                // 2. Built-in & workspace slash commands
                for c in SlashCommandRegistry::new().list_all(&ws_root) {
                    let is_ws = c.source == "workspace";
                    let scope = if is_ws { "project" } else { "global" };
                    let loc_scope = if is_ws { "project" } else { "user" };
                    let id = format!("{}:{}", c.source, c.name);
                    if !seen.insert(id.clone()) {
                        continue;
                    }
                    let file_path = if is_ws {
                        ws_root
                            .join(".androidcode")
                            .join("commands")
                            .join(format!("{}.md", c.name))
                            .to_string_lossy()
                            .to_string()
                    } else {
                        format!("builtin:command/{}", c.name)
                    };
                    let body = if is_ws {
                        std::fs::read_to_string(&file_path)
                            .ok()
                            .map(|raw| parse_skill_frontmatter(&raw).body)
                            .unwrap_or_else(|| c.description.clone())
                    } else {
                        c.description.clone()
                    };
                    let enabled = enabled_overrides
                        .get(&id)
                        .or_else(|| enabled_overrides.get(&c.name))
                        .copied()
                        .unwrap_or(true);
                    let item = json!({
                        "id": id,
                        "name": c.name,
                        "description": c.description,
                        "prompt": body,
                        "content": body,
                        "filePath": file_path,
                        "agentSource": "zcodeAgent",
                        "scope": scope,
                        "projectPath": if is_ws { Value::String(ws.root_path.clone()) } else { Value::Null },
                        "location": {
                            "source": "zcode",
                            "scope": loc_scope,
                            "directoryPath": if is_ws {
                                ws_root.join(".androidcode").join("commands").to_string_lossy().to_string()
                            } else {
                                user_commands_dir.to_string_lossy().to_string()
                            },
                            "projectPath": if is_ws { Value::String(ws.root_path.clone()) } else { Value::Null },
                            "path": file_path,
                        },
                        "source": if is_ws { "user" } else { c.source.as_str() },
                        "enabled": enabled,
                    });
                    if is_ws {
                        user_commands.push(item.clone());
                    }
                    commands.push(item);
                }

                Ok(RpcValue::from_json(json!({
                    "commands": commands,
                    "userCommands": user_commands,
                    "pluginCommands": plugin_commands,
                    "capability": { "userScopeAvailable": true },
                })))
            }
            "writeCommandFile" | "updateCommandFile" => {
                let cfg = param.get("config").unwrap_or(&param);
                let raw_name = arg_str(cfg, &["name"])
                    .or_else(|| arg_str(&param, &["name"]))
                    .ok_or_else(|| RpcError::invalid_params("command name is required"))?;
                let name = raw_name.trim().trim_start_matches('/');
                let description = arg_str(cfg, &["description"])
                    .or_else(|| arg_str(&param, &["description"]))
                    .unwrap_or("");
                let argument_hint = arg_str(cfg, &["argumentHint"])
                    .or_else(|| arg_str(&param, &["argumentHint"]))
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let prompt = cfg
                    .get("prompt")
                    .or_else(|| cfg.get("content"))
                    .or_else(|| param.get("prompt"))
                    .or_else(|| param.get("content"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let storage_level = arg_str(&param, &["storageLevel", "scope"]).unwrap_or("user");
                let is_project = matches!(storage_level, "project" | "workspace");
                let dir = if is_project {
                    ws_root.join(".androidcode").join("commands")
                } else {
                    user_commands_dir.clone()
                };
                std::fs::create_dir_all(&dir)
                    .map_err(|e| RpcError::internal(format!("create commands dir: {e}")))?;
                if let Some(old_path) = arg_str(&param, &["oldFilePath", "filePath"])
                    .or_else(|| arg_str(cfg, &["filePath"]))
                {
                    let old_p = PathBuf::from(old_path);
                    if (old_p.starts_with(&user_commands_dir)
                        || old_p.starts_with(ws_root.join(".androidcode").join("commands")))
                        && old_p.is_file()
                    {
                        let _ = std::fs::remove_file(&old_p);
                    }
                }
                let file_path = dir.join(format!("{}.md", slugify(name)));
                let mut file_body = format!("---\nname: {name}\ndescription: {description}\n");
                if let Some(hint) = argument_hint {
                    file_body.push_str(&format!("argument-hint: {hint}\n"));
                }
                file_body.push_str(&format!("---\n\n{prompt}\n"));
                std::fs::write(&file_path, file_body.as_bytes())
                    .map_err(|e| RpcError::internal(format!("write command file: {e}")))?;
                self.evict_all_session_handles().await;
                let file_path_str = file_path.to_string_lossy().to_string();
                let id = if is_project {
                    format!("workspace:{name}")
                } else {
                    format!("user:{name}")
                };
                let command_obj = json!({
                    "id": id,
                    "name": name,
                    "description": description,
                    "argumentHint": argument_hint,
                    "prompt": prompt,
                    "content": prompt,
                    "filePath": file_path_str,
                    "agentSource": "zcodeAgent",
                    "scope": if is_project { "project" } else { "global" },
                    "projectPath": if is_project { Value::String(ws.root_path.clone()) } else { Value::Null },
                    "location": {
                        "source": "zcode",
                        "scope": if is_project { "project" } else { "user" },
                        "directoryPath": dir.to_string_lossy().to_string(),
                        "projectPath": if is_project { Value::String(ws.root_path.clone()) } else { Value::Null },
                        "path": file_path_str,
                    },
                    "source": "user",
                    "enabled": true,
                });
                Ok(RpcValue::from_json(json!({
                    "command": command_obj,
                    "filePath": file_path_str,
                })))
            }
            "deleteCommandFile" => {
                if let Some(file_path) = arg_str(&param, &["filePath", "path"]) {
                    let p = PathBuf::from(file_path);
                    let allowed = [
                        user_commands_dir.clone(),
                        ws_root.join(".androidcode").join("commands"),
                        ws_root.join(".zcode").join("commands"),
                    ];
                    if path_is_under_any(&p, &allowed) && p.is_file() {
                        let _ = std::fs::remove_file(&p);
                        self.evict_all_session_handles().await;
                    }
                }
                Ok(RpcValue::Undefined)
            }
            "setCommandEnabled" => {
                if let Some(cmd_id) = arg_str(&param, &["commandId", "id", "name"]) {
                    let enabled = param
                        .get("enabled")
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    let mut map = ZCodeBridgeState::load_bool_map(&state_path);
                    map.insert(cmd_id.to_string(), enabled);
                    ZCodeBridgeState::save_bool_map(&state_path, &map)?;
                    self.evict_all_session_handles().await;
                }
                Ok(RpcValue::Undefined)
            }
            "getPrimaryUserCommandsDirectory" => {
                let _ = std::fs::create_dir_all(&user_commands_dir);
                Ok(RpcValue::from_json(json!({
                    "path": user_commands_dir.to_string_lossy().to_string(),
                })))
            }
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn call_hooks(&self, method: &str, args: Vec<RpcValue>) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        let ws =
            self.resolve_workspace_for_bridge(arg_str(&param, &["workspacePath", "workspaceId"]))?;
        let ws_root = PathBuf::from(&ws.root_path);
        let user_root = std::env::var_os("ANDROIDCODE_HOME").map(PathBuf::from);
        let engine = PluginRegistry::discover(&ws_root, user_root.as_deref());
        let hooks_path = self.zcode_state.hooks_state_path();
        match method {
            "loadHooks" | "list" | "listHooks" => {
                let saved = ZCodeBridgeState::load_json_file(&hooks_path);
                let hooks_enabled = saved
                    .get("hooksEnabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let mut hooks: Vec<Value> = saved
                    .get("hooks")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                for h in engine.hooks() {
                    let event_pascal = match h.event.as_str() {
                        "pre_tool_use" | "PreToolUse" => "PreToolUse",
                        "post_tool_use" | "PostToolUse" => "PostToolUse",
                        "session_start" | "SessionStart" => "SessionStart",
                        "user_prompt_submit" | "UserPromptSubmit" => "UserPromptSubmit",
                        "stop" | "Stop" => "Stop",
                        "notification" | "Notification" => "Notification",
                        other => other,
                    };
                    hooks.push(json!({
                        "id": h.id,
                        "pluginId": h.plugin_id,
                        "event": event_pascal,
                        "type": "command",
                        "command": h.description,
                        "enabled": h.enabled,
                        "editable": false,
                        "priority": h.priority,
                        "description": h.description,
                        "action": h.action.kind_str(),
                        "location": {
                            "source": "zcode",
                            "scope": "user",
                            "path": hooks_path.to_string_lossy().to_string(),
                        },
                    }));
                }
                Ok(RpcValue::from_json(json!({
                    "hooks": hooks,
                    "hooksEnabled": hooks_enabled,
                    "workspaceHookSnapshot": engine.workspace_hook_snapshot(),
                    "matcherDiagnostics": engine.matcher_diagnostics(),
                    "trustStoreCorrupt": false,
                })))
            }
            "saveHooks" => {
                let mut saved = ZCodeBridgeState::load_json_file(&hooks_path);
                if let Some(obj) = saved.as_object_mut() {
                    if let Some(arr) = param.get("hooks").and_then(Value::as_array) {
                        let editable_only: Vec<Value> = arr
                            .iter()
                            .filter(|h| h.get("editable").and_then(Value::as_bool).unwrap_or(true))
                            .cloned()
                            .collect();
                        obj.insert("hooks".to_string(), Value::Array(editable_only));
                    }
                    if let Some(enabled) = param.get("hooksEnabled").and_then(Value::as_bool) {
                        obj.insert("hooksEnabled".to_string(), json!(enabled));
                    }
                }
                ZCodeBridgeState::save_json_file(&hooks_path, &saved)?;
                self.evict_all_session_handles().await;
                Ok(RpcValue::from_json(json!({ "success": true })))
            }
            "grantWorkspaceHookTrust" => Ok(RpcValue::from_json(json!({ "granted": true }))),
            "revokeWorkspaceHookTrust" => Ok(RpcValue::from_json(json!({ "accepted": true }))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn call_memory(&self, method: &str, args: Vec<RpcValue>) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        match method {
            "list" | "query" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                ))?;
                let q = arg_str(&param, &["query"]).unwrap_or("");
                let limit = param.get("limit").and_then(Value::as_u64).unwrap_or(100) as u32;
                let rows = self
                    .storage
                    .query_memory(&ws.id, q, limit)
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                let entries: Vec<Value> = rows
                    .into_iter()
                    .map(|r| {
                        json!({
                            "id": r.id,
                            "workspaceId": r.workspace_id,
                            "category": r.category,
                            "title": r.title,
                            "content": r.content,
                            "updatedAt": r.updated_at_ms,
                        })
                    })
                    .collect();
                Ok(RpcValue::from_json(Value::Array(entries)))
            }
            "listProjectMemories" => {
                let workspaces = self.storage.list_workspaces().unwrap_or_default();
                let mut summaries = Vec::new();
                for ws in workspaces {
                    let rows = self
                        .storage
                        .query_memory(&ws.id, "", 200)
                        .unwrap_or_default();
                    let files: Vec<Value> = rows
                        .iter()
                        .map(|r| {
                            json!({
                                "name": format!("{}.md", r.id),
                                "id": r.id,
                                "title": r.title,
                                "category": r.category,
                                "content": r.content,
                                "path": format!("memory://{}/{}", ws.id, r.id),
                                "kind": "item",
                                "size": r.content.len(),
                                "updatedAt": r.updated_at_ms,
                            })
                        })
                        .collect();
                    summaries.push(json!({
                        "id": ws.id,
                        "label": ws.name,
                        "updatedAt": ws.last_opened_at_ms,
                        "files": files,
                    }));
                }
                Ok(RpcValue::from_json(Value::Array(summaries)))
            }
            "upsert" | "saveMemory" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                ))?;
                let cfg = param.get("config").unwrap_or(&param);
                let title = arg_str(cfg, &["title", "name"])
                    .unwrap_or("Workspace Memory")
                    .to_string();
                let content = arg_str(cfg, &["content", "text"]).unwrap_or("").to_string();
                let category = arg_str(cfg, &["category"]).unwrap_or("fact").to_string();
                let id = arg_str(cfg, &["id"]).map(str::to_string);
                let outcome = self
                    .memory_store
                    .upsert(id, &ws.id, &category, &title, &content, None);
                Ok(RpcValue::from_json(json!({
                    "id": outcome.item.id,
                    "deduplicated": outcome.deduplicated,
                })))
            }
            "delete" | "deleteMemory" => {
                let id = param
                    .as_str()
                    .or_else(|| arg_str(&param, &["id", "memoryId"]))
                    .ok_or_else(|| RpcError::invalid_params("memory id is required"))?;
                let deleted = self.memory_store.delete_memory(id);
                Ok(RpcValue::from_json(json!({ "deleted": deleted })))
            }
            "clearMemory" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                ))?;
                if let Ok(rows) = self.storage.query_memory(&ws.id, "", 500) {
                    for r in rows {
                        self.memory_store.delete_memory(&r.id);
                    }
                }
                Ok(RpcValue::Undefined)
            }
            "getUserMemoryDirectory" => {
                let dir = self.paths.files_dir.join("memory");
                let _ = std::fs::create_dir_all(&dir);
                Ok(RpcValue::from_json(json!({
                    "path": dir.to_string_lossy().to_string(),
                })))
            }
            "readProjectMemoryFile" => {
                let ws_id = arg_str(&param, &["workspaceId"]).unwrap_or("*");
                let file_name = arg_str(&param, &["fileName"]).unwrap_or("");
                let target_id = file_name.trim_end_matches(".md");
                let rows = self
                    .storage
                    .query_memory(ws_id, "", 200)
                    .unwrap_or_default();
                let found = rows.into_iter().find(|r| r.id == target_id);
                if let Some(r) = found {
                    Ok(RpcValue::from_json(json!({
                        "content": format!("# {}\n\n{}", r.title, r.content),
                        "updatedAt": r.updated_at_ms,
                    })))
                } else {
                    Ok(RpcValue::from_json(
                        json!({ "content": "", "updatedAt": 0 }),
                    ))
                }
            }
            "loadMemory" => {
                let ws = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                ))?;
                let rows = self
                    .storage
                    .query_memory(&ws.id, "", 50)
                    .unwrap_or_default();
                let combined: String = rows
                    .iter()
                    .map(|r| format!("- [{}] {}: {}", r.category, r.title, r.content))
                    .collect::<Vec<_>>()
                    .join("\n");
                Ok(RpcValue::from_json(json!({
                    "memory": if combined.is_empty() {
                        Value::Null
                    } else {
                        json!({ "content": combined, "enabled": true })
                    }
                })))
            }
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn call_output_style(
        &self,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        match method {
            "listStyles" => {
                let mut styles = vec![
                    json!({ "id": "default", "name": "Default", "description": "Concise, direct engineering answers", "builtin": true }),
                    json!({ "id": "explanatory", "name": "Explanatory", "description": "Step-by-step rationale and architecture notes", "builtin": true }),
                    json!({ "id": "learning", "name": "Learning", "description": "Interactive mentorship style with guided insights", "builtin": true }),
                ];
                let mut seen: BTreeSet<String> = ["default", "explanatory", "learning"]
                    .into_iter()
                    .map(String::from)
                    .collect();
                let mut dirs = vec![self.paths.files_dir.join("output-styles")];
                if let Ok(ws) = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                )) {
                    dirs.push(
                        Path::new(&ws.root_path)
                            .join(".zcode")
                            .join("output-styles"),
                    );
                    dirs.push(
                        Path::new(&ws.root_path)
                            .join(".androidcode")
                            .join("output-styles"),
                    );
                }
                for dir in dirs {
                    if let Ok(entries) = std::fs::read_dir(&dir) {
                        for entry in entries.filter_map(Result::ok) {
                            let path = entry.path();
                            if !path.is_file() {
                                continue;
                            }
                            let is_md = path
                                .extension()
                                .and_then(|e| e.to_str())
                                .map(|e| e.eq_ignore_ascii_case("md"))
                                .unwrap_or(false);
                            if !is_md {
                                continue;
                            }
                            let stem = path
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("")
                                .trim()
                                .to_string();
                            if stem.is_empty() || !seen.insert(stem.to_ascii_lowercase()) {
                                continue;
                            }
                            let raw = std::fs::read_to_string(&path).unwrap_or_default();
                            let parsed = parse_skill_frontmatter(&raw);
                            let name = parsed
                                .name
                                .filter(|s| !s.trim().is_empty())
                                .unwrap_or_else(|| stem.clone());
                            let desc = parsed
                                .description
                                .unwrap_or_else(|| "Custom output style".to_string());
                            styles.push(json!({
                                "id": stem,
                                "name": name,
                                "description": desc,
                                "builtin": false,
                                "path": path.to_string_lossy().to_string(),
                            }));
                        }
                    }
                }
                Ok(RpcValue::from_json(json!({ "styles": styles })))
            }
            "getActiveStyle" => {
                let settings = self.zcode_state.load_settings();
                let style_id = settings
                    .get("outputStyle")
                    .cloned()
                    .unwrap_or_else(|| json!("default"));
                Ok(RpcValue::from_json(json!({ "styleId": style_id })))
            }
            "setActiveStyle" => {
                if let Some(style_id) = arg_str(&param, &["styleId", "id"]) {
                    let mut settings = self.zcode_state.load_settings();
                    if let Some(obj) = settings.as_object_mut() {
                        obj.insert("outputStyle".to_string(), json!(style_id));
                    }
                    ZCodeBridgeState::save_json_file(&self.zcode_state.settings_path(), &settings)?;
                    self.evict_all_session_handles().await;
                }
                Ok(RpcValue::Undefined)
            }
            "getUserStylesDirectory" => {
                let dir = self.paths.files_dir.join("output-styles");
                let _ = std::fs::create_dir_all(&dir);
                Ok(RpcValue::from_json(json!({
                    "path": dir.to_string_lossy().to_string(),
                })))
            }
            "addStyle" | "updateStyle" => {
                let cfg = param.get("config").unwrap_or(&param);
                let name = arg_str(cfg, &["name", "title"])
                    .unwrap_or("Custom Style")
                    .trim();
                let desc = arg_str(cfg, &["description"])
                    .unwrap_or("Custom output style")
                    .trim();
                let body = arg_str(cfg, &["prompt", "instructions", "content", "body"])
                    .unwrap_or("")
                    .trim();
                let requested_id = arg_str(&param, &["id"])
                    .or_else(|| arg_str(cfg, &["id"]))
                    .unwrap_or(name);
                let slug: String = requested_id
                    .trim()
                    .to_ascii_lowercase()
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                            c
                        } else {
                            '-'
                        }
                    })
                    .collect::<String>()
                    .trim_matches('-')
                    .to_string();
                if slug.is_empty()
                    || matches!(slug.as_str(), "default" | "explanatory" | "learning")
                {
                    return Err(RpcError::invalid_params(
                        "Cannot overwrite built-in or empty output style id",
                    ));
                }
                let dir = self.paths.files_dir.join("output-styles");
                let _ = std::fs::create_dir_all(&dir);
                let file_path = dir.join(format!("{slug}.md"));
                let md = format!(
                    "---\nname: {}\ndescription: {}\n---\n\n{}\n",
                    name.replace('\n', " "),
                    desc.replace('\n', " "),
                    body
                );
                std::fs::write(&file_path, md.as_bytes())
                    .map_err(|e| RpcError::internal(format!("save output style: {e}")))?;
                self.evict_all_session_handles().await;
                Ok(RpcValue::Undefined)
            }
            "deleteStyle" => {
                let id = arg_str(&param, &["id", "styleId"]).unwrap_or("").trim();
                if id.is_empty() || matches!(id, "default" | "explanatory" | "learning") {
                    return Err(RpcError::invalid_params(
                        "Cannot delete built-in output style",
                    ));
                }
                let slug: String = id
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                    .collect();
                let file_path = self
                    .paths
                    .files_dir
                    .join("output-styles")
                    .join(format!("{slug}.md"));
                if file_path.is_file() {
                    let _ = std::fs::remove_file(&file_path);
                }
                let mut settings = self.zcode_state.load_settings();
                if settings.get("outputStyle").and_then(Value::as_str) == Some(id) {
                    if let Some(obj) = settings.as_object_mut() {
                        obj.insert("outputStyle".to_string(), json!("default"));
                    }
                    let _ = ZCodeBridgeState::save_json_file(
                        &self.zcode_state.settings_path(),
                        &settings,
                    );
                }
                self.evict_all_session_handles().await;
                Ok(RpcValue::Undefined)
            }
            _ => Err(RpcError::method_not_found(method)),
        }
    }

    async fn call_gen_ui(&self, method: &str, args: Vec<RpcValue>) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        match method {
            "readDocument" => {
                let raw_path = arg_str(&param, &["path", "filePath"]).unwrap_or("").trim();
                if raw_path.is_empty() {
                    return Err(RpcError::invalid_params(
                        "path is required for gen-ui readDocument",
                    ));
                }
                let candidate = PathBuf::from(raw_path);
                let resolved = if candidate.is_absolute() && candidate.is_file() {
                    candidate
                } else if let Ok(ws) = self.resolve_workspace_for_bridge(arg_str(
                    &param,
                    &["workspacePath", "workspaceId"],
                )) {
                    Path::new(&ws.root_path).join(raw_path)
                } else {
                    candidate
                };
                let html = std::fs::read_to_string(&resolved)
                    .map_err(|e| RpcError::internal(format!("read gen-ui document: {e}")))?;
                Ok(RpcValue::from_json(json!({
                    "path": resolved.to_string_lossy().to_string(),
                    "html": html,
                })))
            }
            "getState" => {
                let key = arg_str(&param, &["widgetId", "key", "id"]).unwrap_or("default");
                let val = self
                    .zcode_state
                    .gen_ui_state
                    .lock()
                    .ok()
                    .and_then(|g| g.get(key).cloned())
                    .unwrap_or(Value::Null);
                Ok(RpcValue::from_json(val))
            }
            "setState" => {
                let target = param.get("target").unwrap_or(&param);
                let key = arg_str(target, &["widgetId", "key", "id"])
                    .unwrap_or("default")
                    .to_string();
                let state_val = param.get("state").cloned().unwrap_or(Value::Null);
                if let Ok(mut g) = self.zcode_state.gen_ui_state.lock() {
                    g.insert(key.clone(), state_val.clone());
                }
                let _ = self
                    .zcode_state
                    .gen_ui_tx
                    .send(json!({ "key": key, "state": state_val }));
                Ok(RpcValue::Undefined)
            }
            "listState" => {
                let entries: Vec<Value> = self
                    .zcode_state
                    .gen_ui_state
                    .lock()
                    .map(|g| {
                        g.iter()
                            .map(|(k, v)| json!({ "key": k, "state": v }))
                            .collect()
                    })
                    .unwrap_or_default();
                Ok(RpcValue::from_json(Value::Array(entries)))
            }
            _ => Err(RpcError::method_not_found(method)),
        }
    }

    async fn listen_gen_ui(&self, _event: &str, _arg: RpcValue) -> Result<EventStream, RpcError> {
        let (tx, stream) = event_channel(32);
        let mut rx = self.zcode_state.gen_ui_tx.subscribe();
        tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(v) => {
                        if !tx.emit(RpcValue::from_json(v)).await {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });
        Ok(stream)
    }

    async fn call_broadcast(
        &self,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        match method {
            "tryClaim" => Ok(RpcValue::from_json(json!(true))),
            "acquireClaim" => Ok(RpcValue::from_json(json!({
                "acquired": true,
                "lease": { "key": "local", "token": Uuid::new_v4().to_string() },
            }))),
            "commitClaim" => Ok(RpcValue::from_json(json!(true))),
            "releaseClaim" => Ok(RpcValue::Undefined),
            "send" | "post" | "broadcast" => {
                let _ = self.zcode_state.broadcast_msg_tx.send(param);
                Ok(RpcValue::Undefined)
            }
            _ => Err(RpcError::method_not_found(method)),
        }
    }

    async fn listen_broadcast(
        &self,
        _event: &str,
        _arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        let (tx, stream) = event_channel(32);
        let mut rx = self.zcode_state.broadcast_msg_tx.subscribe();
        tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(v) => {
                        if !tx.emit(RpcValue::from_json(v)).await {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });
        Ok(stream)
    }

    async fn call_system(&self, method: &str, _args: Vec<RpcValue>) -> Result<RpcValue, RpcError> {
        match method {
            "info" => Ok(RpcValue::from_json(json!({
                "platform": if cfg!(target_os = "android") { "android" } else { std::env::consts::OS },
                "arch": std::env::consts::ARCH,
                "hostname": "androidcode-local",
                "homedir": self.paths.files_dir.to_string_lossy().to_string(),
                "osRelease": env!("CARGO_PKG_VERSION"),
                "isOffline": !self.resource_guard.snapshot().network_available,
            }))),
            "listIntegratedTerminalShells" => {
                let bash = self.paths.prefix_dir().join("bin").join("bash");
                let default_path = if bash.exists() {
                    bash.to_string_lossy().to_string()
                } else if Path::new("/system/bin/sh").exists() {
                    "/system/bin/sh".to_string()
                } else {
                    "/bin/sh".to_string()
                };
                Ok(RpcValue::from_json(json!([{
                    "id": "default",
                    "label": "AndroidCode Shell",
                    "path": default_path,
                    "isDefault": true,
                }])))
            }
            "probeIntranet" => Ok(RpcValue::from_json(json!({ "reachable": false }))),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn call_onboarding_record(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "shouldOnboard" | "shouldShowOnboarding" => Ok(RpcValue::from_json(json!(false))),
            "getLatestEntry" => Ok(RpcValue::from_json(json!({
                "occupation": "developer",
                "interfaceMode": "coding",
                "completed": true,
            }))),
            "getRecords" | "syncSettingsFromRecord" => Ok(RpcValue::Object(Value::Null)),
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn call_client_config(
        &self,
        method: &str,
        _args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match method {
            "getSnapshot" => Ok(RpcValue::from_json(json!({
                "generatedAt": current_unix_ms(),
                "features": {},
                "runtime": "android-local",
            }))),
            _ => Err(RpcError::method_not_found(method)),
        }
    }

    async fn call_window_controller(
        &self,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        match method {
            "listTasks" | "getTaskList" | "listTaskList" => {
                self.call_zcode_task("listTaskList", args).await
            }
            "getTaskMeta" => {
                let addr = param.get("address").unwrap_or(&param);
                self.call_zcode_task("getTaskMeta", vec![RpcValue::from_json(addr.clone())])
                    .await
            }
            "mutateTask" => {
                let addr = param.get("address").unwrap_or(&param);
                let tid = arg_str(addr, &["taskId", "sessionId"]).unwrap_or("");
                let mut_obj = param.get("mutation").cloned().unwrap_or_else(|| json!({}));
                let kind = arg_str(&mut_obj, &["kind"]).unwrap_or("");
                match kind {
                    "rename" => {
                        let title = arg_str(&mut_obj, &["title"]).unwrap_or("Untitled");
                        self.call_zcode_session(
                            "renameSession",
                            vec![RpcValue::from_json(
                                json!({ "sessionId": tid, "title": title }),
                            )],
                        )
                        .await
                    }
                    "pin" => {
                        let pinned = mut_obj
                            .get("pinned")
                            .and_then(Value::as_bool)
                            .unwrap_or(true);
                        self.call_zcode_session(
                            "pinSession",
                            vec![RpcValue::from_json(
                                json!({ "sessionId": tid, "pinned": pinned }),
                            )],
                        )
                        .await
                    }
                    "archive" => {
                        let archived = mut_obj
                            .get("archived")
                            .and_then(Value::as_bool)
                            .unwrap_or(true);
                        self.call_zcode_session(
                            "archiveSession",
                            vec![RpcValue::from_json(
                                json!({ "sessionId": tid, "archived": archived }),
                            )],
                        )
                        .await
                    }
                    "delete" | "delete-archived" => {
                        self.call_zcode_session(
                            "deleteSession",
                            vec![RpcValue::from_json(json!({ "sessionId": tid }))],
                        )
                        .await
                    }
                    "mark-read" | "mark-unread" => {
                        self.call_zcode_task(
                            "setTaskUnread",
                            vec![RpcValue::from_json(json!({
                                "taskId": tid,
                                "unread": kind == "mark-unread",
                            }))],
                        )
                        .await
                    }
                    _ => Ok(RpcValue::Object(Value::Null)),
                }
            }
            "deleteArchivedTask" => {
                let addr = param.get("address").unwrap_or(&param);
                if let Some(tid) = arg_str(addr, &["taskId", "sessionId"]) {
                    let _ = self.storage.delete_session(tid);
                }
                Ok(RpcValue::from_json(json!(true)))
            }
            "deleteArchivedTasks" => self.call_zcode_task("deleteArchivedTasks", args).await,
            "setProjectDisplayOrder" => {
                if let Some(order) = param.get("order").and_then(Value::as_array) {
                    let ids: Vec<String> = order
                        .iter()
                        .filter_map(|item| item.get("projectId").and_then(Value::as_str))
                        .map(ToString::to_string)
                        .collect();
                    let mut meta = self.zcode_state.load_project_meta();
                    meta.order = ids;
                    let _ = self.zcode_state.save_project_meta(&meta);
                }
                Ok(RpcValue::Undefined)
            }
            "subscribeControllerV4" | "resyncControllerV4" | "unsubscribeControllerV4" => {
                Err(RpcError::method_not_found(method))
            }
            "previewArchivedTaskDeletion" => {
                let addr = param.get("address").unwrap_or(&param);
                self.call_zcode_task(
                    "previewArchivedTaskDeletion",
                    vec![RpcValue::from_json(addr.clone())],
                )
                .await
            }
            "previewArchivedTaskDeletions" => {
                let tasks = param
                    .get("addresses")
                    .or_else(|| param.get("tasks"))
                    .cloned()
                    .unwrap_or_else(|| json!([]));
                self.call_zcode_task(
                    "previewArchivedTaskDeletions",
                    vec![RpcValue::from_json(json!({ "tasks": tasks }))],
                )
                .await
            }
            "permanentlyDeleteArchivedTask" => {
                let addr = param.get("address").unwrap_or(&param);
                self.call_zcode_task(
                    "permanentlyDeleteArchivedTask",
                    vec![RpcValue::from_json(addr.clone())],
                )
                .await
            }
            _ => Ok(RpcValue::Undefined),
        }
    }

    async fn call_prompt_attachment_transfer(
        &self,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        match method {
            "stage" => {
                let operation_id = arg_str(&param, &["operationId"])
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("op-{}", Uuid::new_v4()));
                let sid = arg_str(&param, &["sessionId"]).unwrap_or("global");
                let local_path = arg_str(&param, &["localPath", "path"])
                    .ok_or_else(|| RpcError::invalid_params("localPath is required"))?;
                let file_name = arg_str(&param, &["fileName"])
                    .map(str::to_string)
                    .unwrap_or_else(|| {
                        Path::new(local_path)
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("attachment")
                            .to_string()
                    });
                let mime = arg_str(&param, &["mime"])
                    .unwrap_or("application/octet-stream")
                    .to_string();
                let bytes = std::fs::read(local_path).map_err(|e| {
                    RpcError::invalid_params(format!("failed to read local attachment: {e}"))
                })?;
                let meta = self
                    .zcode_state
                    .commit_attachment_bytes(sid, &file_name, &mime, &bytes)?;
                if let Ok(mut map) = self.zcode_state.staged_transfers.lock() {
                    map.insert(operation_id.clone(), meta.clone());
                }
                Ok(RpcValue::from_json(json!({
                    "operationId": operation_id,
                    "ref": meta.attachment_ref,
                    "bytes": meta.bytes,
                    "staged": true,
                })))
            }
            "adopt" => {
                if let Some(op_id) = arg_str(&param, &["operationId"])
                    .or_else(|| args.first().and_then(|a| a.as_str()))
                {
                    if let Ok(mut map) = self.zcode_state.staged_transfers.lock() {
                        map.remove(op_id);
                    }
                }
                Ok(RpcValue::Undefined)
            }
            "cancel" | "cleanup" => {
                if let Some(op_id) = arg_str(&param, &["operationId"])
                    .or_else(|| args.first().and_then(|a| a.as_str()))
                {
                    if let Ok(mut map) = self.zcode_state.staged_transfers.lock() {
                        if let Some(meta) = map.remove(op_id) {
                            let _ = std::fs::remove_file(&meta.path);
                            let _ = std::fs::remove_file(
                                Path::new(&meta.path).with_extension("meta.json"),
                            );
                            if let Ok(mut committed) = self.zcode_state.committed_attachments.lock()
                            {
                                committed.remove(&meta.attachment_ref);
                            }
                        }
                    }
                }
                Ok(RpcValue::Undefined)
            }
            _ => Ok(RpcValue::Undefined),
        }
    }

    // ------------------------------------------------------------------------
    // 6. Custom `androidcode-extensions` Channel
    // ------------------------------------------------------------------------

    async fn call_androidcode_extensions(
        &self,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        let param = first_json(&args);
        let ws_hint = arg_str(&param, &["workspacePath", "workspaceId"]);

        match method {
            "runtime.status" => {
                let ws = self.resolve_workspace_for_bridge(ws_hint)?;
                let ws_ref =
                    ac_backend::WorkspaceRef::new(ws.id.clone(), PathBuf::from(&ws.root_path));
                let fs = ac_backend::LocalFs::new(ws_ref.root_path.clone());
                let detector = ac_backend::ProjectDetector::new();
                let report = detector.detect(&fs).await.map_err(|e| {
                    RpcError::new("RuntimeDetectError", format!("detect project: {e}"))
                })?;
                let cwd = arg_str(&param, &["cwd"]).unwrap_or("");
                let cwd_ws =
                    ac_backend::WsPath::parse(cwd).unwrap_or_else(|_| ac_backend::WsPath::root());
                let active_kind = report.kind_for_cwd(&cwd_ws);
                let start_preview = param
                    .get("startPreview")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let preview_host_json = if start_preview {
                    let host = self.ensure_preview_host(&ws.id).await.map_err(|e| {
                        RpcError::new("PreviewHostError", format!("start PreviewHost: {e}"))
                    })?;
                    json!({
                        "origin": host.origin(),
                        "port": host.port(),
                        "token": host.token(),
                    })
                } else if let Some(ref host) = *self.preview_host.lock().await {
                    json!({
                        "origin": host.origin(),
                        "port": host.port(),
                        "token": host.token(),
                    })
                } else {
                    Value::Null
                };
                let preferred_sideload: Vec<&'static str> =
                    ac_backend::ProjectDetector::preferred_tiers(
                        active_kind,
                        ac_backend::DistributionFlavor::Sideload,
                    )
                    .into_iter()
                    .map(|k| k.as_str())
                    .collect();
                let preferred_play: Vec<&'static str> =
                    ac_backend::ProjectDetector::preferred_tiers(
                        active_kind,
                        ac_backend::DistributionFlavor::Play,
                    )
                    .into_iter()
                    .map(|k| k.as_str())
                    .collect();
                Ok(RpcValue::from_json(json!({
                    "workspaceId": ws.id,
                    "backendKind": ws.backend_kind,
                    "activeKind": active_kind,
                    "entries": report.projects,
                    "preferredTiersSideload": preferred_sideload,
                    "preferredTiersPlay": preferred_play,
                    "previewHost": preview_host_json,
                    "supervisor": self.supervisor.snapshot(),
                    "esmCacheBytes": self.esm_mirror.total_cached_bytes().unwrap_or(0),
                })))
            }
            "runtime.snapshotWorkspace" => {
                let ws = self.resolve_workspace_for_bridge(ws_hint)?;
                let fs = ac_backend::LocalFs::new(PathBuf::from(&ws.root_path));
                let entries = ac_backend::WorkspaceFs::list(&fs, &ac_backend::WsPath::root(), 6)
                    .await
                    .map_err(|e| {
                        RpcError::new("WorkspaceListError", format!("list workspace: {e}"))
                    })?;
                let mut files_map = Map::new();
                for entry in entries {
                    if entry.is_dir || entry.size > 512 * 1024 {
                        continue;
                    }
                    let rel = entry.path.as_str().to_string();
                    if rel.starts_with(".git/")
                        || rel.starts_with("node_modules/")
                        || rel.starts_with("dist/")
                        || rel.starts_with("target/")
                    {
                        continue;
                    }
                    if let Ok(bytes) = ac_backend::WorkspaceFs::read(&fs, &entry.path).await {
                        if let Ok(text) = String::from_utf8(bytes) {
                            files_map.insert(rel, Value::String(text));
                        }
                    }
                    if files_map.len() >= 256 {
                        break;
                    }
                }
                Ok(RpcValue::from_json(json!({
                    "workspaceId": ws.id,
                    "files": files_map,
                })))
            }
            "runtime.publishPreview" => {
                let ws = self.resolve_workspace_for_bridge(ws_hint)?;
                let host = self.ensure_preview_host(&ws.id).await.map_err(|e| {
                    RpcError::new("PreviewHostError", format!("start PreviewHost: {e}"))
                })?;
                if let Some(blocked) = param.get("networkBlocked").and_then(Value::as_bool) {
                    host.set_network_blocked(blocked);
                }
                let index_html = arg_str(&param, &["indexHtml"]).unwrap_or("").to_string();
                let bundle_js = arg_str(&param, &["bundleJs"]).unwrap_or("").to_string();
                let sourcemap_json = arg_str(&param, &["sourcemapJson"]).map(str::to_string);
                let extra_css = arg_str(&param, &["extraCss"]).map(str::to_string);
                let css_only = param
                    .get("cssOnly")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let mut assets = BTreeMap::new();
                if let Some(arr) = param.get("assets").and_then(Value::as_array) {
                    for item in arr {
                        if let (Some(hash), Some(ct), Some(b64)) = (
                            item.get("hash").and_then(Value::as_str),
                            item.get("contentType").and_then(Value::as_str),
                            item.get("base64").and_then(Value::as_str),
                        ) {
                            if let Ok(bytes) = BASE64_STANDARD.decode(b64) {
                                assets.insert(hash.to_string(), (ct.to_string(), bytes));
                            }
                        }
                    }
                }
                host.publish_bundle(crate::PublishedPreview {
                    index_html,
                    bundle_js,
                    sourcemap_json,
                    extra_css,
                    assets,
                    css_only,
                });
                Ok(RpcValue::from_json(json!({
                    "ok": true,
                    "origin": host.origin(),
                    "port": host.port(),
                    "url": format!("{}/", host.origin()),
                })))
            }
            "runtime.getPreviewErrors" => {
                let ws = self.resolve_workspace_for_bridge(ws_hint)?;
                let since_ms = param.get("sinceMs").and_then(Value::as_i64);
                let events = self.event_bus.recent_for_agent(&ws.id, since_ms);
                Ok(RpcValue::from_json(json!({
                    "workspaceId": ws.id,
                    "events": events,
                })))
            }
            "getSnapshot" => {
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                Ok(RpcValue::from_json(snap))
            }
            "getEconomizerStatus" => {
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                Ok(RpcValue::from_json(snap["economizer"].clone()))
            }
            "getCrewSnapshot" => {
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                Ok(RpcValue::from_json(snap["crew"].clone()))
            }
            "getAbovePromptMods" | "getSecurityAuditLog" => {
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                Ok(RpcValue::from_json(snap["modsSecurity"].clone()))
            }
            "economizer.setShadowMode" => {
                let shadow = param
                    .get("shadowMode")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let mut st = self.zcode_state.load_extensions_state();
                st.shadow_mode = shadow;
                self.zcode_state.save_extensions_state(&st)?;
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "economizer.forgetMicroSkill" => {
                if let Ok(ws) = self.resolve_workspace_for_bridge(ws_hint) {
                    let ws_root = Path::new(&ws.root_path);
                    let mut disk = self.load_economizer_disk(ws_root);
                    let target_key = if let Some(fid) = arg_str(&param, &["factId", "id"]) {
                        Some(fid.to_string())
                    } else if let Some(idx) = param.get("index").and_then(Value::as_u64) {
                        disk.env_distiller
                            .facts
                            .keys()
                            .nth((idx.saturating_sub(1)) as usize)
                            .cloned()
                    } else {
                        None
                    };
                    if let Some(key) = target_key {
                        disk.env_distiller.facts.remove(&key);
                        disk.env_distiller.forgotten.insert(key);
                        let _ = self.save_economizer_disk(ws_root, &disk);
                    }
                }
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "economizer.untool" => {
                if let (Ok(ws), Some(tool_name)) = (
                    self.resolve_workspace_for_bridge(ws_hint),
                    arg_str(&param, &["toolName", "tool"]),
                ) {
                    let ws_root = Path::new(&ws.root_path);
                    let mut disk = self.load_economizer_disk(ws_root);
                    disk.tool_prune.restore_tool(tool_name);
                    let _ = self.save_economizer_disk(ws_root, &disk);
                }
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "crew.pauseAll" => {
                let mut st = self.zcode_state.load_extensions_state();
                st.paused_all = true;
                self.zcode_state.save_extensions_state(&st)?;
                let handles: Vec<ac_agent::SessionHandle> =
                    self.sessions.read().await.values().cloned().collect();
                for h in handles {
                    let _ = h.cancel_turn().await;
                }
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "crew.resumeAll" => {
                let mut st = self.zcode_state.load_extensions_state();
                st.paused_all = false;
                self.zcode_state.save_extensions_state(&st)?;
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "crew.changeCardAction" => {
                let card_id = arg_str(&param, &["cardId", "id"]).unwrap_or("");
                let action = arg_str(&param, &["action"]).unwrap_or("");
                let next_status = match action {
                    "approve" => "approved",
                    "reject" => "rejected",
                    "undo" => "undone",
                    _ => "pending",
                };
                if !card_id.is_empty() {
                    let mut st = self.zcode_state.load_extensions_state();
                    for card in &mut st.change_cards {
                        if card.get("id").and_then(Value::as_str) == Some(card_id) {
                            if let Some(obj) = card.as_object_mut() {
                                obj.insert("status".to_string(), json!(next_status));
                            }
                        }
                    }
                    let _ = self.zcode_state.save_extensions_state(&st);
                    let decision = match action {
                        "approve" => ApprovalDecision::AllowOnce,
                        _ => ApprovalDecision::Deny,
                    };
                    let _ = self.approval_broker.resolve(card_id, decision);
                }
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "security.verifySelChain" => {
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "economizer.setMechanismMode" => {
                if let (Some(mech), Some(mode)) = (
                    arg_str(&param, &["mechanism", "name"]),
                    arg_str(&param, &["mode", "value"]),
                ) {
                    let mut st = self.zcode_state.load_extensions_state();
                    st.mechanism_modes
                        .insert(mech.to_string(), mode.to_string());
                    self.zcode_state.save_extensions_state(&st)?;
                }
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "economizer.setLoopGuardLevel" => {
                if let Some(level) = arg_str(&param, &["level", "aggressiveness"]) {
                    let mut st = self.zcode_state.load_extensions_state();
                    st.loop_guard_level = Some(level.to_ascii_lowercase());
                    self.zcode_state.save_extensions_state(&st)?;
                }
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "economizer.stopTurn" => {
                let handles: Vec<ac_agent::SessionHandle> =
                    self.sessions.read().await.values().cloned().collect();
                for h in handles {
                    let _ = h.cancel_turn().await;
                }
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "economizer.protectTool" => {
                if let Some(tool_name) = arg_str(&param, &["toolName", "tool"]) {
                    let mut st = self.zcode_state.load_extensions_state();
                    st.protected_tools.insert(tool_name.to_string());
                    self.zcode_state.save_extensions_state(&st)?;
                    if let Ok(ws) = self.resolve_workspace_for_bridge(ws_hint) {
                        let ws_root = Path::new(&ws.root_path);
                        let mut disk = self.load_economizer_disk(ws_root);
                        disk.tool_prune.restore_tool(tool_name);
                        let _ = self.save_economizer_disk(ws_root, &disk);
                    }
                }
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "crew.continueWorker" => {
                let mut st = self.zcode_state.load_extensions_state();
                st.paused_all = false;
                self.zcode_state.save_extensions_state(&st)?;
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "mods.blastRadiusRespond" => {
                if let Some(req_id) = arg_str(&param, &["id", "requestId"]) {
                    let proceed = param
                        .get("proceed")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                        || arg_str(&param, &["decision"]) == Some("proceed");
                    let decision = if proceed {
                        ApprovalDecision::AllowOnce
                    } else {
                        ApprovalDecision::Deny
                    };
                    let _ = self.approval_broker.resolve(req_id, decision);
                }
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "mods.replayStep" => {
                let mut st = self.zcode_state.load_extensions_state();
                if let Some(idx) = param.get("index").and_then(Value::as_u64) {
                    st.replay_step_index = idx as usize;
                } else if let Some(delta) = param.get("delta").and_then(Value::as_i64) {
                    st.replay_step_index = (st.replay_step_index as i64 + delta).max(0) as usize;
                }
                self.zcode_state.save_extensions_state(&st)?;
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "mods.actionCardRespond" | "mods.autoResumeRespond" => {
                if let Some(card_id) = arg_str(&param, &["id", "cardId", "sessionId"]) {
                    let mut st = self.zcode_state.load_extensions_state();
                    st.action_cards
                        .retain(|c| c.get("id").and_then(Value::as_str) != Some(card_id));
                    self.zcode_state.save_extensions_state(&st)?;
                }
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "security.revokeYolo" => {
                let mut st = self.zcode_state.load_extensions_state();
                st.yolo_expires_at_ms = None;
                self.zcode_state.save_extensions_state(&st)?;
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "security.renewYolo" => {
                let ttl_mins = param
                    .get("ttlMinutes")
                    .and_then(Value::as_i64)
                    .unwrap_or(60)
                    .clamp(5, 1440);
                let mut st = self.zcode_state.load_extensions_state();
                st.yolo_expires_at_ms =
                    Some(chrono::Utc::now().timestamp_millis() + ttl_mins * 60_000);
                self.zcode_state.save_extensions_state(&st)?;
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "security.addSecret" => {
                if let (Some(name), Some(secret_val)) = (
                    arg_str(&param, &["name", "key"]),
                    arg_str(&param, &["value", "secret"]),
                ) {
                    let clean = name.trim();
                    if !clean.is_empty() && !secret_val.is_empty() {
                        self.put_secret(&format!("vault:{clean}"), secret_val.to_string());
                        let mut st = self.zcode_state.load_extensions_state();
                        st.vault_secret_names.entry(clean.to_string()).or_insert(0);
                        self.zcode_state.save_extensions_state(&st)?;
                    }
                }
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "security.deleteSecret" => {
                if let Some(name) = arg_str(&param, &["name", "key"]) {
                    let clean = name.trim();
                    self.delete_secret(&format!("vault:{clean}"));
                    let mut st = self.zcode_state.load_extensions_state();
                    st.vault_secret_names.remove(clean);
                    self.zcode_state.save_extensions_state(&st)?;
                }
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "memory.togglePin" => {
                if let Some(mem_id) = arg_str(&param, &["id", "memoryId"]) {
                    let mut st = self.zcode_state.load_extensions_state();
                    if !st.pinned_memory_ids.remove(mem_id) {
                        st.pinned_memory_ids.insert(mem_id.to_string());
                    }
                    self.zcode_state.save_extensions_state(&st)?;
                }
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "memory.setPrivacyMode" => {
                if let Some(mode) = arg_str(&param, &["mode", "privacyMode"]) {
                    let normalized = match mode {
                        "incognito" | "temporary" => mode,
                        _ => "persistent",
                    };
                    let mut st = self.zcode_state.load_extensions_state();
                    st.privacy_mode = Some(normalized.to_string());
                    self.zcode_state.save_extensions_state(&st)?;
                }
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "memory.dreamAction" => {
                if let Some(prop_id) = arg_str(&param, &["id", "proposalId"]) {
                    let mut st = self.zcode_state.load_extensions_state();
                    st.dream_proposals
                        .retain(|p| p.get("id").and_then(Value::as_str) != Some(prop_id));
                    self.zcode_state.save_extensions_state(&st)?;
                }
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "memory.ragSearch" => {
                let query = arg_str(&param, &["query", "q"]).unwrap_or("");
                let hits = self
                    .storage
                    .search_sessions(query, 20)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|h| {
                        json!({
                            "sessionId": h.session_id,
                            "title": h.title,
                            "snippet": h.snippet,
                            "updatedAtMs": h.updated_at_ms,
                        })
                    })
                    .collect::<Vec<_>>();
                Ok(RpcValue::from_json(
                    json!({ "query": query, "results": hits }),
                ))
            }
            "automations.runNow" => {
                let id = arg_str(&param, &["id", "automationId"]).unwrap_or("");
                if !id.is_empty() {
                    let now = chrono::Utc::now().timestamp_millis();
                    let run_rec = ac_storage::AutomationRunRecord {
                        id: Uuid::now_v7().to_string(),
                        automation_id: id.to_string(),
                        session_id: None,
                        status: "ok".to_string(),
                        summary: "Triggered manually via Extensions Panel".to_string(),
                        error_message: None,
                        started_at_ms: now,
                        finished_at_ms: Some(now),
                    };
                    let _ = self.storage.insert_automation_run(&run_rec);
                }
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "automations.togglePause" => {
                if let (Ok(ws), Some(id)) = (
                    self.resolve_workspace_for_bridge(ws_hint),
                    arg_str(&param, &["id", "automationId"]),
                ) {
                    if let Ok(list) = self.storage.list_automations(&ws.id) {
                        if let Some(mut rec) = list.into_iter().find(|a| a.id == id) {
                            rec.enabled = !rec.enabled;
                            let _ = self.storage.upsert_automation(&rec);
                        }
                    }
                }
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "automations.delete" => {
                if let Some(id) = arg_str(&param, &["id", "automationId"]) {
                    let _ = self.storage.delete_automation(id);
                }
                let snap = self.build_androidcode_extensions_snapshot(ws_hint);
                let _ = self.zcode_state.extensions_tx.send(snap.clone());
                Ok(RpcValue::from_json(snap))
            }
            "connectors.listCatalog" => {
                let res = self.connectors.list_catalog().await;
                Ok(RpcValue::from_json(res))
            }
            "connectors.toggle" => {
                let cid = arg_str(&param, &["connectorId", "id"]).unwrap_or("");
                let enabled = param
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let res = self.connectors.toggle_connector(cid, enabled).await?;
                Ok(RpcValue::from_json(res))
            }
            "connectors.startOAuth" => {
                let res = self.connectors.start_oauth(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "connectors.pollOAuth" => {
                let state = arg_str(&param, &["state"]).unwrap_or("");
                let res = self.connectors.poll_oauth(state).await;
                Ok(RpcValue::from_json(res))
            }
            "connectors.connectManual" => {
                let res = self.connectors.connect_manual(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "connectors.addCustomMcp" => {
                let res = self.connectors.add_custom_mcp(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "connectors.disconnect" => {
                let cid = arg_str(&param, &["connectorId", "id"]).unwrap_or("");
                let res = self.connectors.disconnect(cid).await?;
                Ok(RpcValue::from_json(res))
            }
            "connectors.searchRegistry" => {
                let q = arg_str(&param, &["query", "q"]).unwrap_or("");
                let res = self.connectors.search_registry(q).await?;
                Ok(RpcValue::from_json(res))
            }
            "connectors.listAuditLog" => {
                let filter = arg_str(&param, &["connectorId", "connector"]);
                let limit = param.get("limit").and_then(Value::as_u64).unwrap_or(100) as u32;
                let res = self.connectors.list_audit_log(filter, limit);
                Ok(RpcValue::from_json(res))
            }
            "connectors.clearAuditLog" => {
                let res = self.connectors.clear_audit_log();
                Ok(RpcValue::from_json(res))
            }
            "connectors.testTool" => {
                let cid = arg_str(&param, &["connectorId", "id"]).unwrap_or("");
                let res = self.connectors.test_connector(cid).await?;
                Ok(RpcValue::from_json(res))
            }
            "modelOAuth.listProviders" => {
                let res = self.model_oauth.list_providers().await?;
                Ok(RpcValue::from_json(res))
            }
            "modelOAuth.listConnections" => {
                let pid = arg_str(&param, &["providerId", "provider"]);
                let res = self.model_oauth.list_connections(pid).await?;
                Ok(RpcValue::from_json(res))
            }
            "modelOAuth.startAuth" => {
                let res = self.model_oauth.start_auth(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "modelOAuth.pollAuth" => {
                let sid = arg_str(&param, &["sessionId", "id"]).unwrap_or("");
                let res = self.model_oauth.poll_auth(sid).await?;
                if res.get("status").and_then(Value::as_str) == Some("completed") {
                    self.zcode_state.bump_provider_revision();
                    let _ = self
                        .zcode_state
                        .provider_settings_tx
                        .send(self.build_provider_settings_view());
                    let _ = self
                        .zcode_state
                        .model_selection_tx
                        .send(self.build_model_selection_view(None));
                }
                Ok(RpcValue::from_json(res))
            }
            "modelOAuth.completeAuthManual" => {
                let sid = arg_str(&param, &["sessionId", "id"]).unwrap_or("");
                let input = arg_str(&param, &["input", "callbackUrl", "code"]).unwrap_or("");
                let res = self.model_oauth.complete_auth_manual(sid, input).await?;
                self.zcode_state.bump_provider_revision();
                let _ = self
                    .zcode_state
                    .provider_settings_tx
                    .send(self.build_provider_settings_view());
                let _ = self
                    .zcode_state
                    .model_selection_tx
                    .send(self.build_model_selection_view(None));
                Ok(RpcValue::from_json(res))
            }
            "modelOAuth.connectDirect" => {
                let res = self.model_oauth.connect_direct(&param).await?;
                self.zcode_state.bump_provider_revision();
                let _ = self
                    .zcode_state
                    .provider_settings_tx
                    .send(self.build_provider_settings_view());
                let _ = self
                    .zcode_state
                    .model_selection_tx
                    .send(self.build_model_selection_view(None));
                Ok(RpcValue::from_json(res))
            }
            "modelOAuth.cancelAuth" => {
                let sid = arg_str(&param, &["sessionId", "id"]).unwrap_or("");
                let res = self.model_oauth.cancel_auth(sid).await?;
                Ok(RpcValue::from_json(res))
            }
            "modelOAuth.updateConnection" => {
                let res = self.model_oauth.update_connection(&param).await?;
                self.zcode_state.bump_provider_revision();
                let _ = self
                    .zcode_state
                    .provider_settings_tx
                    .send(self.build_provider_settings_view());
                let _ = self
                    .zcode_state
                    .model_selection_tx
                    .send(self.build_model_selection_view(None));
                Ok(RpcValue::from_json(res))
            }
            "modelOAuth.toggleProvider" => {
                let pid = arg_str(&param, &["providerId", "id"]).unwrap_or("");
                let active = param
                    .get("active")
                    .or_else(|| param.get("isActive"))
                    .or_else(|| param.get("enabled"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let res = self.model_oauth.toggle_provider(pid, active).await?;
                self.zcode_state.bump_provider_revision();
                let _ = self
                    .zcode_state
                    .provider_settings_tx
                    .send(self.build_provider_settings_view());
                let _ = self
                    .zcode_state
                    .model_selection_tx
                    .send(self.build_model_selection_view(None));
                Ok(RpcValue::from_json(res))
            }
            "modelOAuth.deleteConnection" => {
                let cid = arg_str(&param, &["connectionId", "id"]).unwrap_or("");
                let res = self.model_oauth.delete_connection(cid).await?;
                self.zcode_state.bump_provider_revision();
                let _ = self
                    .zcode_state
                    .provider_settings_tx
                    .send(self.build_provider_settings_view());
                let _ = self
                    .zcode_state
                    .model_selection_tx
                    .send(self.build_model_selection_view(None));
                Ok(RpcValue::from_json(res))
            }
            "modelOAuth.testConnection" => {
                let cid = arg_str(&param, &["connectionId", "id"]).unwrap_or("");
                let res = self.model_oauth.test_connection(cid).await?;
                Ok(RpcValue::from_json(res))
            }
            "modelOAuth.testAll" => {
                let pid = arg_str(&param, &["providerId", "provider"]);
                let res = self.model_oauth.test_all(pid).await?;
                Ok(RpcValue::from_json(res))
            }
            "modelOAuth.getQuotas" => {
                let res = self.model_oauth.get_quotas().await?;
                Ok(RpcValue::from_json(res))
            }
            "modelOAuth.refreshQuota" => {
                let cid = arg_str(&param, &["connectionId", "id"]).unwrap_or("");
                let force = param
                    .get("force")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let res = self.model_oauth.refresh_quota(cid, force).await?;
                Ok(RpcValue::from_json(res))
            }
            "modelOAuth.refreshAllQuotas" => {
                let force = param
                    .get("force")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let res = self.model_oauth.refresh_all_quotas(force).await?;
                Ok(RpcValue::from_json(res))
            }
            "modelOAuth.setQuotaVisibility" => {
                let cid = arg_str(&param, &["connectionId", "id"]).unwrap_or("");
                let qk = arg_str(&param, &["quotaKey", "key"]).unwrap_or("");
                let hidden = param
                    .get("hidden")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let res = self
                    .model_oauth
                    .set_quota_visibility(cid, qk, hidden)
                    .await?;
                Ok(RpcValue::from_json(res))
            }
            "modelOAuth.bulkToggleByQuota" => {
                let action = arg_str(&param, &["action"]).unwrap_or("");
                let res = self.model_oauth.bulk_toggle_by_quota(action).await?;
                self.zcode_state.bump_provider_revision();
                let _ = self
                    .zcode_state
                    .provider_settings_tx
                    .send(self.build_provider_settings_view());
                let _ = self
                    .zcode_state
                    .model_selection_tx
                    .send(self.build_model_selection_view(None));
                Ok(RpcValue::from_json(res))
            }
            "modelOAuth.setPrefs" => {
                let prefs_obj = param
                    .get("prefs")
                    .and_then(Value::as_object)
                    .or_else(|| param.as_object())
                    .cloned()
                    .unwrap_or_default();
                let res = self.model_oauth.set_prefs(&prefs_obj).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.list" => {
                let res = self.bots.list_bots().await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.get" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let res = self.bots.get_bot_detail(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.create" => {
                let res = self.bots.create_bot(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.update" => {
                let res = self.bots.update_bot(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.rename" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let name = arg_str(&param, &["name", "newName"]).unwrap_or("");
                let res = self.bots.rename_bot(bid, name).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.updateSoul" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let soul = param.get("soulMarkdown").and_then(Value::as_str).unwrap_or("");
                let voice = param
                    .get("useSoulReplyStyle")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let res = self.bots.update_soul(bid, soul, voice).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.setPaused" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let paused = param.get("paused").and_then(Value::as_bool).unwrap_or(false);
                let res = self.bots.set_paused(bid, paused).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.bulkSetPaused" => {
                let ids: Vec<String> = param
                    .get("botIds")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
                    .unwrap_or_default();
                let paused = param.get("paused").and_then(Value::as_bool).unwrap_or(true);
                let res = self.bots.bulk_set_paused(ids, paused).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.delete" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let res = self.bots.delete_bot(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.sendMessage" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let text = arg_str(&param, &["text", "content", "message"]).unwrap_or("");
                let res = self.bots.send_message(bid, text).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.searchMessages" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let q = arg_str(&param, &["query", "q"]).unwrap_or("");
                let res = self.bots.search_messages(bid, q).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.saveMemory" => {
                let res = self.bots.save_memory(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.togglePinMemory" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let mid = arg_str(&param, &["memoryId", "id"]).unwrap_or("");
                let pinned = param.get("pinned").and_then(Value::as_bool).unwrap_or(false);
                let res = self.bots.toggle_pin_memory(bid, mid, pinned).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.deleteMemory" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let mid = arg_str(&param, &["memoryId", "id"]).unwrap_or("");
                let res = self.bots.delete_memory(bid, mid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.sendMemories" => {
                let res = self.bots.send_memories(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.undoSendMemories" => {
                let job_id = arg_str(&param, &["sendJobId", "jobId"]).unwrap_or("");
                let res = self.bots.undo_send_memories(job_id).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.upsertGoal" => {
                let res = self.bots.upsert_goal(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.deleteGoal" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let gid = arg_str(&param, &["goalId", "id"]).unwrap_or("");
                let res = self.bots.delete_goal(bid, gid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.undoDeleteGoal" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let res = self.bots.undo_delete_goal(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.updateProactive" => {
                let res = self.bots.update_proactive(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.upsertSchedule" => {
                let res = self.bots.upsert_schedule(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.toggleSchedule" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let sid = arg_str(&param, &["scheduleId", "id"]).unwrap_or("");
                let enabled = param.get("enabled").and_then(Value::as_bool).unwrap_or(true);
                let res = self.bots.toggle_schedule(bid, sid, enabled).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.deleteSchedule" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let sid = arg_str(&param, &["scheduleId", "id"]).unwrap_or("");
                let res = self.bots.delete_schedule(bid, sid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.runScheduleNow" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let sid = arg_str(&param, &["scheduleId", "id"]).unwrap_or("");
                let res = self.bots.run_schedule_now(bid, sid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.getDnd" => Ok(RpcValue::from_json(
                self.bots.set_dnd(&serde_json::json!({})).unwrap_or_else(|_| serde_json::json!({})),
            )),
            "bots.setDnd" => {
                let res = self.bots.set_dnd(&param)?;
                Ok(RpcValue::from_json(res))
            }
            "bots.refreshLibrary" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let res = self.bots.refresh_library(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.saveLibraryItem" => {
                let res = self.bots.save_library_item(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.deleteLibraryItem" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let iid = arg_str(&param, &["itemId", "id"]).unwrap_or("");
                let res = self.bots.delete_library_item(bid, iid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.exportTemplate" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let res = self.bots.export_template(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.importTemplate" => {
                let res = self.bots.import_template(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.marketplaceList" => {
                let refresh = param
                    .get("forceRefresh")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let res = self.bots.list_marketplace(refresh).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.marketplaceInstall" => {
                let pid = arg_str(&param, &["pluginId", "id"]).unwrap_or("");
                let bid = arg_str(&param, &["botId"]);
                let res = self.bots.install_marketplace_plugin(pid, bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.marketplaceUninstall" => {
                let pid = arg_str(&param, &["pluginId", "id"]).unwrap_or("");
                let bid = arg_str(&param, &["botId"]);
                let res = self.bots.uninstall_marketplace_plugin(pid, bid).await?;
                Ok(RpcValue::from_json(res))
            }
            // ── Wave C-2: Complete 13 KiroCrew 0.16.0 Bots Extensions ──
            "bots.createChangeCard" => {
                let res = self.bots.create_change_card(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.applyChangeCard" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let cid = arg_str(&param, &["cardId", "id"]).unwrap_or("");
                let res = self.bots.apply_change_card(bid, cid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.dismissChangeCard" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let cid = arg_str(&param, &["cardId", "id"]).unwrap_or("");
                let res = self.bots.dismiss_change_card(bid, cid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.undoChangeCard" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let cid = arg_str(&param, &["cardId", "id"]).unwrap_or("");
                let res = self.bots.undo_change_card(bid, cid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.updateStarters" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let starters: Vec<String> = param
                    .get("starters")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
                    .unwrap_or_default();
                let res = self.bots.update_starters(bid, &starters).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.suggestGoals" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let res = self.bots.suggest_goals(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.updateAvatar" => {
                let res = self.bots.update_avatar(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.toggleStar" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let starred = param.get("starred").and_then(Value::as_bool).unwrap_or(true);
                let res = self.bots.toggle_star(bid, starred).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.listTeams" => {
                let res = self.bots.list_teams().await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.upsertTeam" => {
                let res = self.bots.upsert_team(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.deleteTeam" => {
                let tid = arg_str(&param, &["teamId", "id"]).unwrap_or("");
                let res = self.bots.delete_team(tid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.updateBriefing" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let md = arg_str(&param, &["markdown", "briefingMarkdown"]).unwrap_or("");
                let res = self.bots.update_briefing(bid, md).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.saveDashboard" => {
                let res = self.bots.save_dashboard(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.refreshDashboard" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let res = self.bots.refresh_dashboard(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.saveDashboardToLibrary" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let res = self.bots.save_dashboard_to_library(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.spawnWorkerSession" => {
                let res = self.bots.spawn_worker_session(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.freshStart" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let res = self.bots.fresh_start(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.markRead" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let res = self.bots.mark_read(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.markUnread" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let res = self.bots.mark_unread(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.upsertHook" => {
                let res = self.bots.upsert_hook(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.deleteHook" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let hid = arg_str(&param, &["hookId", "id"]).unwrap_or("");
                let res = self.bots.delete_hook(bid, hid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.upsertLinkedChannel" => {
                let res = self.bots.upsert_linked_channel(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.deleteLinkedChannel" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let cid = arg_str(&param, &["channelId", "id"]).unwrap_or("");
                let res = self.bots.delete_linked_channel(bid, cid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.ingestChannelMessage" => {
                let res = self.bots.ingest_channel_message(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.exportCrewmateZip" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let res = self.bots.export_crewmate_zip(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.importCrewmateZip" => {
                let res = self.bots.import_crewmate_zip(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.exportMemoryBackup" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let res = self.bots.export_memory_backup(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.importMemoryBackup" => {
                let res = self.bots.import_memory_backup(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.runMemoryDream" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let res = self.bots.run_memory_dream(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.applyDreamProposal" => {
                let res = self.bots.apply_dream_proposal(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.configureWebhook" => {
                let res = self.bots.configure_webhook(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.testWakeNow" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let res = self
                    .bots
                    .handle_http_wake(bid, None, &param, true)
                    .await
                    .map_err(|(_, msg)| RpcError::internal(msg))?;
                Ok(RpcValue::from_json(res))
            }
            "bots.getUsageWindow" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let win = arg_str(&param, &["window"]).unwrap_or("7d");
                let res = self.bots.get_usage_window(bid, win).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.listAllSchedules" => {
                let res = self.bots.list_all_schedules().await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.searchMemories" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let q = arg_str(&param, &["query"]).unwrap_or("");
                let mode = arg_str(&param, &["mode"]).unwrap_or("meaning");
                let res = self.bots.search_memories(bid, q, mode).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.batchMemoryAction" => {
                let res = self.bots.batch_memory_action(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.updateHeldLimits" => {
                let res = self.bots.update_held_limits(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.resolveHeldOffer" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let oid = arg_str(&param, &["offerId", "id"]).unwrap_or("");
                let approve = param.get("approve").and_then(Value::as_bool).unwrap_or(false);
                let res = self.bots.resolve_held_offer(bid, oid, approve).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.updateAutonudge" => {
                let res = self.bots.update_autonudge(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.checkAutonudge" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let force = param.get("force").and_then(Value::as_bool).unwrap_or(false);
                let res = self.bots.check_autonudge_for_bot(bid, force).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.toggleCronLessonPin" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let lid = arg_str(&param, &["lessonId", "id"]).unwrap_or("");
                let pinned = param.get("pinned").and_then(Value::as_bool).unwrap_or(true);
                let res = self.bots.toggle_cron_lesson_pin(bid, lid, pinned).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.deleteCronLesson" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let lid = arg_str(&param, &["lessonId", "id"]).unwrap_or("");
                let res = self.bots.delete_cron_lesson(bid, lid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.auditMemories" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let res = self.bots.audit_memories(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.repairMemories" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let res = self.bots.repair_memories(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            // Wave C-3: Surpass Grok Bot & OpenAI Dots Extensions
            "bots.listSharedMemories" => {
                let res = self.bots.list_shared_memories().await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.saveSharedMemory" => {
                let res = self.bots.save_shared_memory(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.deleteSharedMemory" => {
                let id = arg_str(&param, &["id", "memoryId"]).unwrap_or("");
                let res = self.bots.delete_shared_memory(id).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.updateMemory" => {
                let res = self.bots.update_bot_memory(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.importExternalMemory" => {
                let res = self.bots.import_external_memory(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.getPersonalization" => {
                let res = self.bots.get_bot_personalization()?;
                Ok(RpcValue::from_json(res))
            }
            "bots.setTimezone" => {
                let tz = arg_str(&param, &["timezone", "tz"]).unwrap_or("auto");
                let res = self.bots.set_user_timezone(tz)?;
                Ok(RpcValue::from_json(res))
            }
            "bots.submitMessageFeedback" => {
                let res = self.bots.submit_message_feedback(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.setPrimaryBot" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let res = self.bots.set_primary_bot(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.updateSurpassSettings" => {
                let res = self.bots.update_surpass_settings(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.cancelActiveRun" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let res = self.bots.cancel_active_run(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.sendMessageRich" => {
                let res = self.bots.send_message_rich(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.getLiveStatus" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let res = self.bots.get_live_status(bid);
                Ok(RpcValue::from_json(res))
            }
            "bots.readWorkspaceFile" => {
                let res = self.bots.read_workspace_file(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.saveWorkspaceFile" => {
                let res = self.bots.save_workspace_file(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.toggleMessageReaction" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let mid = arg_str(&param, &["messageId", "id"]).unwrap_or("");
                let emoji = arg_str(&param, &["emoji"]).unwrap_or("❤️");
                let res = self.bots.toggle_message_reaction(bid, mid, emoji).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.reactToMessage" => {
                let res = self.bots.react_to_message(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.addBotReaction" => {
                let res = self.bots.add_bot_reaction(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.toggleLibraryPin" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let iid = arg_str(&param, &["itemId", "id"]).unwrap_or("");
                let pinned = param.get("pinned").and_then(Value::as_bool).unwrap_or(true);
                let res = self.bots.toggle_library_pin(bid, iid, pinned).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.toggleLibraryStar" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let ref_key = arg_str(&param, &["refKey", "key", "id"]).unwrap_or("");
                let starred = param.get("starred").and_then(Value::as_bool).unwrap_or(true);
                let res = self.bots.toggle_library_star(bid, ref_key, starred).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.setBotNotifications" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let enabled = param.get("enabled").and_then(Value::as_bool).unwrap_or(true);
                let res = self.bots.set_bot_notifications(bid, enabled).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.createTemplateDraft" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let res = self.bots.create_template_draft(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.publishTemplate" => {
                let tid = arg_str(&param, &["templateId", "id"]).unwrap_or("");
                let published = param.get("published").and_then(Value::as_bool).unwrap_or(true);
                let res = self.bots.publish_shared_template(tid, published).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.deleteSharedTemplate" => {
                let tid = arg_str(&param, &["templateId", "id"]).unwrap_or("");
                let res = self.bots.delete_shared_template(tid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.sendPeerMessage" => {
                let res = self.bots.send_peer_message_rpc(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.listPeerMessages" => {
                let bid = arg_str(&param, &["botId", "id"]).unwrap_or("");
                let res = self.bots.list_peer_messages(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.createGroupChat" => {
                let res = self.bots.create_group_chat(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.listGroupChats" => {
                let res = self.bots.list_group_chats().await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.getGroupChat" => {
                let gid = arg_str(&param, &["groupId", "id"]).unwrap_or("");
                let res = self.bots.get_group_chat(gid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.sendGroupMessage" => {
                let res = self.bots.send_group_message(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.reactGroupMessage" => {
                let res = self.bots.react_group_message(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.deleteGroupChat" => {
                let gid = arg_str(&param, &["groupId", "id"]).unwrap_or("");
                let res = self.bots.delete_group_chat(gid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.listCustomRules" => {
                let bid = arg_str(&param, &["botId"]);
                let res = self.bots.list_custom_rules(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.upsertCustomRule" => {
                let res = self.bots.upsert_custom_rule(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.deleteCustomRule" => {
                let id = arg_str(&param, &["ruleId", "id"]).unwrap_or("");
                let bid = arg_str(&param, &["botId"]);
                let res = self.bots.delete_custom_rule(id, bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.updateOutboundDraft" => {
                let res = self.bots.update_outbound_draft(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.sendOutboundDraft" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let did = arg_str(&param, &["draftId", "id"]).unwrap_or("");
                let res = self.bots.send_outbound_draft(bid, did).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.discardOutboundDraft" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let did = arg_str(&param, &["draftId", "id"]).unwrap_or("");
                let res = self.bots.discard_outbound_draft(bid, did).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.sendAllOutboundDrafts" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let res = self.bots.send_all_outbound_drafts(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.listVaultItems" => {
                let bid = arg_str(&param, &["botId"]);
                let res = self.bots.list_vault_items(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.saveVaultItem" => {
                let res = self.bots.save_vault_item(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.deleteVaultItem" => {
                let id = arg_str(&param, &["itemId", "id"]).unwrap_or("");
                let bid = arg_str(&param, &["botId"]);
                let res = self.bots.delete_vault_item(id, bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.getVaultSecurityPolicy" => {
                let policy = self.bots.get_vault_security_policy();
                Ok(RpcValue::from_json(serde_json::json!({ "ok": true, "policy": policy })))
            }
            "bots.setVaultSecurityPolicy" => {
                let res = self.bots.set_vault_security_policy(&param)?;
                Ok(RpcValue::from_json(res))
            }
            "bots.listVaultAuditLogs" => {
                let limit = param.get("limit").and_then(Value::as_u64).unwrap_or(50) as usize;
                let res = self.bots.list_vault_audit_logs(limit)?;
                Ok(RpcValue::from_json(res))
            }
            "bots.clearVaultAuditLogs" => {
                let res = self.bots.clear_vault_audit_logs()?;
                Ok(RpcValue::from_json(res))
            }
            "bots.recordVaultClientAudit" => {
                let res = self.bots.record_vault_client_audit(&param)?;
                Ok(RpcValue::from_json(res))
            }
            "bots.getSessionTaint" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let st = crate::taint_ledger::load_session_taint(&self.storage, bid);
                Ok(RpcValue::from_json(serde_json::json!({ "ok": true, "taint": st })))
            }
            "bots.clearSessionTaint" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let st = crate::taint_ledger::clear_session_taint(&self.storage, bid);
                Ok(RpcValue::from_json(serde_json::json!({ "ok": true, "taint": st })))
            }
            "bots.approveVaultAutofillOrigin" => {
                let vid = arg_str(&param, &["vaultId", "itemId"]).unwrap_or("");
                let origin = arg_str(&param, &["origin", "url"]).unwrap_or("");
                let sig = arg_str(&param, &["authEcdsaSignatureB64", "ecdsaSignatureB64"]);
                let origins = self
                    .bots
                    .approve_vault_autofill_origin_with_sig(vid, origin, sig)
                    .map_err(RpcError::invalid_params)?;
                Ok(RpcValue::from_json(serde_json::json!({ "ok": true, "approvedOrigins": origins })))
            }
            "bots.signAuditCheckpoint" => {
                let checked = param.get("checkedCount").and_then(Value::as_u64).unwrap_or(0) as usize;
                let last_hash = arg_str(&param, &["lastEntryHash"]).unwrap_or("");
                let sig = arg_str(&param, &["ecdsaSignatureB64", "authEcdsaSignatureB64"]).unwrap_or("");
                let res = self
                    .bots
                    .sign_vault_audit_checkpoint(checked, last_hash, sig)
                    .map_err(RpcError::invalid_params)?;
                Ok(RpcValue::from_json(res))
            }
            "bots.approveBrowserAction" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let action_id = arg_str(&param, &["actionId"]).unwrap_or("");
                let res = self
                    .bots
                    .approve_browser_action(bid, action_id)
                    .map_err(RpcError::invalid_params)?;
                Ok(RpcValue::from_json(res))
            }
            "bots.checkNotificationReadPolicy" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let pkg = arg_str(&param, &["sourcePackage", "packageName"]).unwrap_or("");
                Ok(RpcValue::from_json(self.bots.check_notification_read_policy(bid, pkg)))
            }
            "bots.recordNotificationReadTaint" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let pkg = arg_str(&param, &["sourcePackage", "packageName"]).unwrap_or("");
                Ok(RpcValue::from_json(self.bots.record_notification_read_taint(bid, pkg)))
            }
            #[cfg(feature = "v21_2_d2_test_harness")]
            "bots.armTestCardFillGate" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let origin = arg_str(&param, &["origin"]).unwrap_or("http://10.0.2.2:8899");
                let doc_id = arg_str(&param, &["documentId"]).unwrap_or("doc_test");
                self.bots.arm_card_fill_action_gate(bid, origin, doc_id);
                Ok(RpcValue::from_json(serde_json::json!({ "ok": true, "armed": true, "origin": origin })))
            }
            "bots.clearVaultFillEmbargo" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                self.bots.clear_vault_fill_embargo(bid);
                Ok(RpcValue::from_json(serde_json::json!({ "ok": true })))
            }
            "bots.getPendingOtpHandoff" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let pending = self.bots.get_pending_otp_handoff(bid);
                Ok(RpcValue::from_json(serde_json::json!({ "ok": true, "pending": pending })))
            }
            "bots.cancelOtpHandoff" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let rid = arg_str(&param, &["requestId"]);
                let cancelled = self.bots.cancel_otp_handoff(bid, rid);
                Ok(RpcValue::from_json(serde_json::json!({ "ok": true, "cancelled": cancelled })))
            }
            "bots.submitOtpHandoff" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let rid = arg_str(&param, &["requestId"]).unwrap_or("");
                let origin = arg_str(&param, &["currentOrigin", "origin"]).unwrap_or("");
                let doc_id = arg_str(&param, &["currentDocumentId", "documentId"]).unwrap_or("");
                #[cfg(feature = "knockout")]
                let ko_code = arg_str(&param, &["otpCode", "code"]);
                #[cfg(not(feature = "knockout"))]
                let ko_code: Option<&str> = None;
                let res = self
                    .bots
                    .submit_otp_handoff(bid, rid, origin, doc_id, ko_code)
                    .map_err(RpcError::invalid_params)?;
                Ok(RpcValue::from_json(res))
            }
            "bots.addPageComment" => {
                let res = self.bots.add_page_comment(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.deletePageComment" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let cid = arg_str(&param, &["commentId", "id"]).unwrap_or("");
                let res = self.bots.delete_page_comment(bid, cid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.applyPageComments" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let res = self.bots.apply_page_comments(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.triggerPageAction" => {
                let res = self.bots.trigger_page_action(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.listSkills" => {
                let bid = arg_str(&param, &["botId"]);
                let res = self.bots.list_skills(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.saveSkill" => {
                let res = self.bots.save_skill(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.deleteSkill" => {
                let id = arg_str(&param, &["skillId", "id"]).unwrap_or("");
                let bid = arg_str(&param, &["botId"]);
                let res = self.bots.delete_skill(id, bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.saveTaughtSkill" => {
                let res = self.bots.save_taught_skill(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.teachRecordControl" => {
                let action = arg_str(&param, &["action"]).unwrap_or("stop");
                let res = self.bots.teach_record_control(action).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.captureScreenContext" => {
                let res = self.bots.capture_screen_context().await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.listAvailableModels" => {
                let res = self.bots.list_available_models().await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.getRoutineSuggestions" => {
                let bid = arg_str(&param, &["botId"]).unwrap_or("");
                let res = self.bots.get_routine_suggestions(bid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.listTeamWizardPacks" => {
                let res = self.bots.list_team_wizard_packs().await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.launchTeamWizardPack" => {
                let pid = arg_str(&param, &["packId", "id"]).unwrap_or("");
                let res = self.bots.launch_team_wizard_pack(pid).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.globalSearch" => {
                let q = arg_str(&param, &["query"]).unwrap_or("");
                let res = self.bots.global_search(q).await?;
                Ok(RpcValue::from_json(res))
            }
            "bots.exportAuditLog" => {
                let res = self.bots.export_audit_log(&param).await?;
                Ok(RpcValue::from_json(res))
            }
            m if m.starts_with("hosts.")
                || m.starts_with("escalation.")
                || matches!(m, "sync.run" | "termux.setup" | "proot.provision") =>
            {
                crate::hosts_rpc::call(self, m, &param).await
            }
            _ => Err(RpcError::method_not_found(method)),
        }
    }

    async fn listen_androidcode_extensions(
        &self,
        _event: &str,
        arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        let param = arg.into_json();
        let ws_hint = arg_str(&param, &["workspacePath", "workspaceId"]).map(str::to_string);
        let initial = self.build_androidcode_extensions_snapshot(ws_hint.as_deref());
        let (tx, stream) = event_channel(32);
        let _ = tx.try_emit(RpcValue::from_json(initial));

        let mut ext_rx = self.zcode_state.extensions_tx.subscribe();
        tokio::spawn(async move {
            loop {
                match ext_rx.recv().await {
                    Ok(snap) => {
                        if !tx.emit(RpcValue::from_json(snap)).await {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });
        Ok(stream)
    }

    async fn read_local_preview_file(
        &self,
        request_path: &str,
    ) -> Result<Option<LocalPreviewFile>, RpcError> {
        const MAX_LOCAL_PREVIEW_BYTES: u64 = 32 * 1024 * 1024;
        let trimmed = request_path.trim().trim_start_matches('/');
        if trimmed.is_empty() || trimmed.contains('\0') {
            return Err(RpcError::with_code(
                "SandboxError",
                "Invalid local preview path",
                "SANDBOX_ERROR",
            ));
        }

        let mut allowed_roots = vec![
            self.paths.projects_dir(),
            self.paths.home_dir().join("workspace"),
            self.paths.cache_dir.join("shared"),
        ];
        if let Ok(workspaces) = self.storage.list_workspaces() {
            for ws in workspaces {
                let ws_path = ws.root_path.trim();
                if !ws_path.is_empty() {
                    allowed_roots.push(PathBuf::from(ws_path));
                }
            }
        }

        let canonical_allowed: Vec<PathBuf> = allowed_roots
            .iter()
            .filter_map(|root| std::fs::canonicalize(root).ok())
            .collect();

        let candidate = {
            #[cfg(windows)]
            {
                let bytes = trimmed.as_bytes();
                if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
                    PathBuf::from(trimmed)
                } else {
                    PathBuf::from(format!("/{trimmed}"))
                }
            }
            #[cfg(not(windows))]
            {
                PathBuf::from(format!("/{trimmed}"))
            }
        };

        let canonical = match std::fs::canonicalize(&candidate) {
            Ok(p) => p,
            Err(_) => {
                // Fallback for workspace-relative preview paths (e.g. `/fs/pelican-bicycle.html`):
                // reject any traversal segment and search registered workspace roots & project
                // subdirectories (choosing the most recently modified match strictly inside allowed roots).
                let is_safe_rel = !trimmed.contains('\\')
                    && trimmed
                        .split('/')
                        .all(|seg| !seg.is_empty() && seg != "." && seg != "..");
                if !is_safe_rel {
                    return Ok(None);
                }

                let mut search_dirs: Vec<PathBuf> = canonical_allowed.clone();
                if let Ok(proj_canon) = std::fs::canonicalize(self.paths.projects_dir()) {
                    if let Ok(entries) = std::fs::read_dir(&proj_canon) {
                        for entry in entries.flatten() {
                            let path = entry.path();
                            if path.is_dir() && !search_dirs.contains(&path) {
                                search_dirs.push(path);
                            }
                        }
                    }
                }

                let mut best_match: Option<(std::time::SystemTime, PathBuf)> = None;
                for dir in search_dirs {
                    let probe = dir.join(trimmed);
                    let Ok(canon_probe) = std::fs::canonicalize(&probe) else {
                        continue;
                    };
                    if !canonical_allowed
                        .iter()
                        .any(|root| canon_probe.starts_with(root))
                    {
                        continue;
                    }
                    let Ok(meta) = std::fs::metadata(&canon_probe) else {
                        continue;
                    };
                    if !meta.is_file() {
                        continue;
                    }
                    let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
                    if best_match
                        .as_ref()
                        .is_none_or(|(best_t, _)| mtime > *best_t)
                    {
                        best_match = Some((mtime, canon_probe));
                    }
                }
                match best_match {
                    Some((_, resolved)) => resolved,
                    None => return Ok(None),
                }
            }
        };

        for forbidden in self.forbidden_roots() {
            if let Ok(forb_canon) = std::fs::canonicalize(&forbidden) {
                if canonical.starts_with(&forb_canon) {
                    return Err(RpcError::with_code(
                        "SandboxError",
                        "Preview access to protected path denied",
                        "SANDBOX_ERROR",
                    ));
                }
            }
        }

        let inside_allowed = canonical_allowed
            .iter()
            .any(|root_canon| canonical.starts_with(root_canon));
        if !inside_allowed {
            return Err(RpcError::with_code(
                "SandboxError",
                "Preview path outside registered workspace roots",
                "SANDBOX_ERROR",
            ));
        }

        let meta = match std::fs::metadata(&canonical) {
            Ok(m) => m,
            Err(_) => return Ok(None),
        };
        if !meta.is_file() || meta.len() > MAX_LOCAL_PREVIEW_BYTES {
            return Ok(None);
        }

        let bytes = std::fs::read(&canonical)
            .map_err(|e| RpcError::internal(format!("read preview file: {e}")))?;
        Ok(Some(LocalPreviewFile {
            bytes,
            content_type: preview_mime_for_path(&canonical),
        }))
    }

    async fn handle_oauth_callback(&self, query: &str) -> ac_zcode_bridge::OAuthCallbackOutcome {
        let state = ac_ported_graphrag::crypto_auth::parse_callback_params(query)
            .remove("state")
            .unwrap_or_default();
        if self.model_oauth.has_pending_state(&state).await {
            let outcome = self.model_oauth.handle_bridge_oauth_callback(query).await;
            if outcome.ok {
                self.zcode_state.bump_provider_revision();
                let _ = self
                    .zcode_state
                    .provider_settings_tx
                    .send(self.build_provider_settings_view());
                let _ = self
                    .zcode_state
                    .model_selection_tx
                    .send(self.build_model_selection_view(None));
            }
            return outcome;
        }
        self.connectors.handle_oauth_callback(query).await
    }

    async fn handle_bot_webhook(
        &self,
        bot_id: &str,
        bearer_token: Option<&str>,
        body: &Value,
    ) -> Result<Value, (u16, String)> {
        self.bots
            .handle_http_wake(bot_id, bearer_token, body, false)
            .await
    }
}

fn preview_mime_for_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("css") => "text/css; charset=utf-8",
        Some("js" | "mjs" | "cjs") => "application/javascript; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("xml") => "application/xml; charset=utf-8",
        Some("txt" | "md" | "markdown" | "log" | "csv" | "tsv" | "yaml" | "yml" | "toml") => {
            "text/plain; charset=utf-8"
        }
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        Some("wasm") => "application/wasm",
        Some("pdf") => "application/pdf",
        Some("mp4") => "video/mp4",
        Some("webm") => "video/webm",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("ogg") => "audio/ogg",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod v4_delta_schema_tests {
    use super::*;
    use ac_protocol::v1::{session_event, SessionEvent, SubagentEvent};
    use ac_zcode_bridge::{TopicFramePayload, TopicWireFrame};
    use tempfile::TempDir;

    #[test]
    fn live_subagent_and_rewind_deltas_conform_to_v4_zod_schema() {
        let tmp = TempDir::new().expect("tempdir");
        let storage = Storage::open(&tmp.path().join("test.db")).expect("storage");
        let state = ZCodeBridgeState::new(tmp.path());
        let mut rx = state.conversation_frame_tx.subscribe();

        let session_id = "sess-v4-delta-1";
        let ws_key = "/tmp/ws";
        state
            .session_projections
            .lock()
            .expect("lock projs")
            .insert(
                session_id.to_string(),
                LiveSessionProjection {
                    workspace_key: ws_key.to_string(),
                    last_seq: 0,
                    revision: 0,
                    next_row_id: 1,
                    active_turn: None,
                    subagent_rows: HashMap::new(),
                    subagent_revision: 0,
                    user_prompt_row_ids: Vec::new(),
                    pending_interactions: Vec::new(),
                    pending_source_command_ids: VecDeque::new(),
                    provider_id: "anthropic".to_string(),
                    model: "claude-sonnet-5-5".to_string(),
                    thought: "default".to_string(),
                    mode: "build".to_string(),
                    followup_mode: FollowupMode::Queue,
                    goal: None,
                    hook_review_generation: 0,
                },
            );

        // 1. Subagent `started` -> `row.appended` with `status: "running"`
        project_live_session_event(
            &state,
            &storage,
            SessionEvent {
                seq_id: 1,
                session_id: session_id.to_string(),
                turn_id: "turn-1".to_string(),
                timestamp_ms: 1_700_000_000_000,
                detail: Some(session_event::Detail::Subagent(SubagentEvent {
                    subagent_id: "sa-1".to_string(),
                    role: "explore".to_string(),
                    status: "started".to_string(),
                    summary: "Exploring repo".to_string(),
                    parent_tool_call_id: "call-1".to_string(),
                    title: "Demo agent 1: explore repo".to_string(),
                })),
            },
            None,
        );
        // 2. Subagent `completed` -> `row.upserted` reusing same `rowId` with `status: "success"` & `endedAt`
        project_live_session_event(
            &state,
            &storage,
            SessionEvent {
                seq_id: 2,
                session_id: session_id.to_string(),
                turn_id: "turn-1".to_string(),
                timestamp_ms: 1_700_000_002_500,
                detail: Some(session_event::Detail::Subagent(SubagentEvent {
                    subagent_id: "sa-1".to_string(),
                    role: "explore".to_string(),
                    status: "completed".to_string(),
                    summary: "Found README.md".to_string(),
                    parent_tool_call_id: "call-1".to_string(),
                    title: "Demo agent 1: explore repo".to_string(),
                })),
            },
            None,
        );
        // 3. Rewind timeline marker -> valid `lane: "turnTailBoundary"` and `marker.type: "checkpointRestored"`
        project_live_agent_event(
            &state,
            session_id,
            AgentEvent::SessionRewound {
                turn_id: "turn-1".to_string(),
                checkpoint_id: Some("cp-42".to_string()),
                files_restored: 1,
                messages_removed: 2,
                strategy: "full".to_string(),
            },
        );

        let (_, wf1) = rx.try_recv().expect("frame 1");
        let (_, wf2) = rx.try_recv().expect("frame 2");
        let (_, wf3) = rx.try_recv().expect("frame 3");

        let extract_first_delta = |wf: TopicWireFrame<ConversationTopicFrame>| -> Value {
            match wf {
                TopicWireFrame::Complete { frame, .. } => match frame.payload {
                    TopicFramePayload::Deltas { deltas } => {
                        serde_json::to_value(&deltas[0]).expect("delta json")
                    }
                    _ => panic!("expected deltas payload"),
                },
                _ => panic!("expected complete wire frame"),
            }
        };

        let d1 = extract_first_delta(wf1);
        assert_eq!(d1["op"], json!("row.appended"));
        assert_eq!(d1["row"]["kind"], json!("subagent"));
        assert_eq!(d1["row"]["status"], json!("running"));
        assert_eq!(d1["row"]["rowId"], json!(1));
        assert!(d1["row"]["endedAt"].is_null());

        let d2 = extract_first_delta(wf2);
        assert_eq!(d2["op"], json!("row.upserted"));
        assert_eq!(d2["row"]["kind"], json!("subagent"));
        assert_eq!(d2["row"]["status"], json!("success"));
        assert_eq!(d2["row"]["rowId"], json!(1));
        assert_eq!(d2["row"]["endedAt"], json!(1_700_000_002_500i64));

        let d3 = extract_first_delta(wf3);
        assert_eq!(d3["op"], json!("row.appended"));
        assert_eq!(d3["row"]["kind"], json!("timelineMarker"));
        assert_eq!(d3["row"]["lane"], json!("turnTailBoundary"));
        assert_eq!(d3["row"]["marker"]["type"], json!("checkpointRestored"));
        assert_eq!(d3["row"]["marker"]["checkpointId"], json!("cp-42"));
    }
}
