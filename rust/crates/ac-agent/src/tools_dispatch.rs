//! Tool orchestration integrating `WorkspaceJail`, `ApprovalPolicy` (async oneshot waiter),
//! shadow `CheckpointStore`, `repeat-tool-reminder` (`[3,5,8]`), `ac-ported-economizer`,
//! `ac-tools`, `ac-mcp`, and `ac-sandbox` secret redaction + `SecurityEventLog`.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ac_backend::{CommandSpec, ExecutionBackend, LineRange, ProcessLimits};
use ac_mcp::McpClientManager;
use ac_ported_economizer::{
    approx_tokens, EnvelopeTracker, EnvFactsDistiller, GuardAction, ToolPruneConfig,
    ToolPruneState, TurnGuard,
};
use ac_protocol::v1::{
    session_event, ApprovalDecision, ApprovalRequested, ApprovalResolved, CheckpointCreated,
    FileDiffStat as ProtoFileDiffStat, RiskLevel as ProtoRiskLevel, SessionEvent, SessionState,
    SessionStateChanged, ToolCallCompleted, ToolCallOutputDelta, ToolCallStarted,
};
use ac_providers::{CanonicalContentBlock, ToolSchema};
use ac_sandbox::{
    redact_secrets, ApprovalPolicy, ApprovalRequirement, RiskLevel as SandboxRiskLevel,
    SecurityEventLog, WorkspaceJail,
};
use ac_storage::{ApprovalRecord, CheckpointRecord, Storage};
use ac_tools::{
    apply_multi_edit, apply_search_replace, build_repo_map, builtin_tool_definitions, git_diff,
    git_status, glob_files, grep_workspace, list_workspace_tree, retain_or_spill, CheckpointStore,
    PreviewFeedbackStore, SearchReplaceEdit, DEFAULT_MAX_INLINE_CHARS,
};
use base64::Engine;
use chrono::Utc;
use prost::Message;
use serde_json::{json, Value};
use tokio::sync::{broadcast, oneshot};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::memory::MemoryStore;

pub const REPEAT_TOOL_REMINDER_THRESHOLDS: [u32; 3] = [3, 5, 8];

/// Thread-safe async approval broker bridging `SessionActor` tool pauses and RPC `ApprovalRespond`.
#[derive(Clone, Default)]
pub struct ApprovalBroker {
    pending: Arc<Mutex<HashMap<String, oneshot::Sender<ApprovalDecision>>>>,
}

impl ApprovalBroker {
    pub fn register(&self, request_id: String) -> oneshot::Receiver<ApprovalDecision> {
        let (tx, rx) = oneshot::channel();
        if let Ok(mut guard) = self.pending.lock() {
            guard.insert(request_id, tx);
        }
        rx
    }

    pub fn resolve(&self, request_id: &str, decision: ApprovalDecision) -> bool {
        let sender = self
            .pending
            .lock()
            .ok()
            .and_then(|mut g| g.remove(request_id));
        if let Some(tx) = sender {
            tx.send(decision).is_ok()
        } else {
            false
        }
    }

    pub fn cancel(&self, request_id: &str) {
        if let Ok(mut guard) = self.pending.lock() {
            guard.remove(request_id);
        }
    }

    pub fn pending_count(&self) -> usize {
        self.pending.lock().map(|g| g.len()).unwrap_or(0)
    }
}

/// Tracks repeated identical `(tool_name, args)` calls and emits reminders at counts `[3, 5, 8]`.
#[derive(Debug, Default, Clone)]
pub struct RepeatToolTracker {
    counts: HashMap<(String, String), u32>,
}

impl RepeatToolTracker {
    pub fn record(&mut self, tool_name: &str, args_canonical: &str) -> Option<String> {
        let key = (tool_name.to_string(), args_canonical.trim().to_string());
        let count = self.counts.entry(key).or_insert(0);
        *count += 1;
        if REPEAT_TOOL_REMINDER_THRESHOLDS.contains(count) {
            Some(format!(
                "\n<repeat_tool_reminder count=\"{count}\" tool=\"{tool_name}\">\
                 You have invoked `{tool_name}` with identical arguments {count} times. \
                 Stop repeating the exact same call; inspect the previous output and adopt a different approach.\
                 </repeat_tool_reminder>"
            ))
        } else {
            None
        }
    }

    pub fn count(&self, tool_name: &str, args_canonical: &str) -> u32 {
        self.counts
            .get(&(tool_name.to_string(), args_canonical.trim().to_string()))
            .copied()
            .unwrap_or(0)
    }

    pub fn reset(&mut self) {
        self.counts.clear();
    }
}

/// Shared event emitter writing durably to SQLite (`seq_id`) and broadcasting live to subscribers.
#[derive(Clone)]
pub struct EventEmitter {
    pub session_id: String,
    pub storage: Storage,
    pub tx: broadcast::Sender<SessionEvent>,
}

impl EventEmitter {
    pub fn emit(&self, turn_id: &str, event_kind: &str, detail: session_event::Detail) -> SessionEvent {
        let mut ev = SessionEvent {
            seq_id: 0,
            session_id: self.session_id.clone(),
            turn_id: turn_id.to_string(),
            timestamp_ms: Utc::now().timestamp_millis(),
            detail: Some(detail),
        };
        let encoded = ev.encode_to_vec();
        let seq_id = self
            .storage
            .append_event(&self.session_id, turn_id, event_kind, &encoded)
            .unwrap_or(0);
        ev.seq_id = seq_id;
        let _ = self.tx.send(ev.clone());
        ev
    }

    pub fn emit_state(&self, turn_id: &str, state: SessionState) -> SessionEvent {
        let state_str = match state {
            SessionState::Idle => "idle",
            SessionState::Streaming => "streaming",
            SessionState::WaitingApproval => "waiting_approval",
            SessionState::ExecutingTool => "executing_tool",
            SessionState::Interrupted => "interrupted",
            SessionState::Cancelled => "cancelled",
            SessionState::Error => "error",
            SessionState::Unspecified => "idle",
        };
        let _ = self.storage.update_session_state(&self.session_id, state_str);
        self.emit(
            turn_id,
            "state_changed",
            session_event::Detail::StateChanged(SessionStateChanged {
                state: state as i32,
            }),
        )
    }
}

#[derive(Debug, Clone)]
pub struct TodoItem {
    pub id: String,
    pub content: String,
    pub status: String,
}

#[derive(Debug, Clone)]
pub struct PreviewScreenshotResult {
    pub jpeg_bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Async broker allowing `ac-agent` to request a live JPEG screenshot from the in-app WebView
/// hosted in `:ui` without creating a circular crate dependency on `ac-daemon`.
#[async_trait::async_trait]
pub trait PreviewScreenshotRequester: Send + Sync {
    async fn request_screenshot(
        &self,
        workspace_id: &str,
        max_width_px: u32,
    ) -> Result<PreviewScreenshotResult, String>;
}

#[derive(Debug, Clone)]
pub struct ToolExecutionOutput {
    pub content: String,
    pub is_error: bool,
    pub exit_code: i32,
    pub truncated: bool,
    pub tokens_saved: u64,
    pub loop_guard_action: GuardAction,
    pub extra_blocks: Vec<CanonicalContentBlock>,
}

pub struct ToolDispatcher {
    pub workspace_id: String,
    pub workspace_root: PathBuf,
    pub jail: WorkspaceJail,
    pub policy: ApprovalPolicy,
    pub backend: Arc<dyn ExecutionBackend>,
    pub checkpoint_store: Arc<CheckpointStore>,
    pub approval_broker: ApprovalBroker,
    pub preview_store: PreviewFeedbackStore,
    pub screenshot_requester: Option<Arc<dyn PreviewScreenshotRequester>>,
    pub memory_store: MemoryStore,
    pub mcp_manager: Option<Arc<McpClientManager>>,
    pub sel: Option<Arc<Mutex<SecurityEventLog>>>,
    pub emitter: EventEmitter,
    pub repeat_tracker: RepeatToolTracker,
    pub turn_guard: TurnGuard,
    pub envelope_tracker: EnvelopeTracker,
    pub tool_prune: ToolPruneState,
    pub tool_prune_cfg: ToolPruneConfig,
    pub env_distiller: EnvFactsDistiller,
    pub used_tools_in_session: std::collections::BTreeSet<String>,
    pub todos: Vec<TodoItem>,
    pub active_turn_checkpoint: Option<String>,
    pub spill_dir: PathBuf,
}

impl ToolDispatcher {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        workspace_id: String,
        workspace_root: PathBuf,
        forbidden_roots: Vec<PathBuf>,
        policy: ApprovalPolicy,
        backend: Arc<dyn ExecutionBackend>,
        checkpoint_store: Arc<CheckpointStore>,
        approval_broker: ApprovalBroker,
        preview_store: PreviewFeedbackStore,
        memory_store: MemoryStore,
        mcp_manager: Option<Arc<McpClientManager>>,
        sel: Option<Arc<Mutex<SecurityEventLog>>>,
        emitter: EventEmitter,
    ) -> Result<Self, String> {
        let jail = WorkspaceJail::new(workspace_root.clone(), forbidden_roots)
            .map_err(|e| format!("init workspace jail: {e}"))?;
        let spill_dir = workspace_root.join(".androidcode").join("spill");
        Ok(Self {
            workspace_id,
            workspace_root,
            jail,
            policy,
            backend,
            checkpoint_store,
            approval_broker,
            preview_store,
            screenshot_requester: None,
            memory_store,
            mcp_manager,
            sel,
            emitter,
            repeat_tracker: RepeatToolTracker::default(),
            turn_guard: TurnGuard::new(2),
            envelope_tracker: EnvelopeTracker::new(
                ac_ported_economizer::LoopGuardLevel::Default,
            ),
            tool_prune: ToolPruneState::default(),
            tool_prune_cfg: ToolPruneConfig::default(),
            env_distiller: EnvFactsDistiller::default(),
            used_tools_in_session: std::collections::BTreeSet::new(),
            todos: Vec::new(),
            active_turn_checkpoint: None,
            spill_dir,
        })
    }

    pub fn with_screenshot_requester(
        mut self,
        requester: Option<Arc<dyn PreviewScreenshotRequester>>,
    ) -> Self {
        self.screenshot_requester = requester;
        self
    }

    pub fn begin_turn(&mut self) {
        self.active_turn_checkpoint = None;
    }

    /// Returns active `ToolSchema` list filtered by `read_only_mode` and `ToolPruneState`,
    /// merged with cached MCP tools.
    pub async fn available_tool_schemas(&self) -> Vec<ToolSchema> {
        let mut schemas: Vec<ToolSchema> = builtin_tool_definitions()
            .into_iter()
            .filter(|t| {
                if self.policy.read_only_mode
                    && matches!(
                        t.name.as_str(),
                        "write_file"
                            | "apply_patch"
                            | "multi_edit"
                            | "shell_exec"
                            | "todowrite"
                            | "git_commit"
                    )
                {
                    return false;
                }
                !self.tool_prune.applied_pruned.contains(&t.name)
            })
            .map(|t| ToolSchema {
                name: t.name,
                description: t.description,
                input_schema: t.input_schema,
            })
            .collect();

        if !self.policy.read_only_mode {
            if let Some(ref mcp) = self.mcp_manager {
                for (qualified, tool) in mcp.all_qualified_tools().await {
                    if !self.tool_prune.applied_pruned.contains(&qualified) {
                        schemas.push(ToolSchema {
                            name: qualified,
                            description: tool.description,
                            input_schema: tool.input_schema,
                        });
                    }
                }
            }
        }

        schemas
    }

    fn is_mutating_tool(tool_name: &str) -> bool {
        matches!(
            tool_name,
            "write_file" | "apply_patch" | "multi_edit" | "shell_exec" | "git_commit"
        ) || tool_name.starts_with("mcp__")
    }

    fn log_sel(&self, event_kind: &str, tool_name: &str, raw_summary: &str, decision: &str) {
        if let Some(ref sel_arc) = self.sel {
            if let Ok(mut sel) = sel_arc.lock() {
                let _ = sel.append(
                    event_kind,
                    &self.emitter.session_id,
                    tool_name,
                    raw_summary,
                    decision,
                );
            }
        }
    }

    /// Captures a shadow checkpoint before the first mutating tool call in the active turn.
    fn ensure_turn_checkpoint(&mut self, turn_id: &str) {
        if self.active_turn_checkpoint.is_some() {
            return;
        }
        if let Ok(manifest) = self
            .checkpoint_store
            .create_snapshot(&self.workspace_root, turn_id)
        {
            self.active_turn_checkpoint = Some(manifest.checkpoint_id);
        }
    }

    /// Finalizes the turn checkpoint (if any mutating tool ran), stores it in SQLite,
    /// and emits `CheckpointCreated`.
    pub fn finalize_turn_checkpoint(&mut self, turn_id: &str) -> Option<String> {
        let cp_id = self.active_turn_checkpoint.take()?;
        let report = self
            .checkpoint_store
            .diff_against_workspace(&cp_id, &self.workspace_root)
            .ok()?;

        let diff_summary_json = serde_json::to_string(&report.files).unwrap_or_else(|_| "[]".into());
        let rec = CheckpointRecord {
            id: cp_id.clone(),
            session_id: self.emitter.session_id.clone(),
            turn_id: turn_id.to_string(),
            tree_oid: cp_id.clone(),
            files_changed_count: report.files.len() as u32,
            lines_added: report.total_added,
            lines_removed: report.total_removed,
            diff_summary_json,
            status: "active".to_string(),
            created_at_ms: Utc::now().timestamp_millis(),
        };
        let _ = self.emitter.storage.insert_checkpoint(&rec);

        let proto_files: Vec<ProtoFileDiffStat> = report
            .files
            .into_iter()
            .map(|f| ProtoFileDiffStat {
                relative_path: f.relative_path,
                status: f.status,
                lines_added: f.lines_added,
                lines_removed: f.lines_removed,
            })
            .collect();

        self.emitter.emit(
            turn_id,
            "checkpoint_created",
            session_event::Detail::CheckpointCreated(CheckpointCreated {
                checkpoint_id: cp_id.clone(),
                files_changed: proto_files.len() as u32,
                lines_added: report.total_added,
                lines_removed: report.total_removed,
                files: proto_files,
            }),
        );

        Some(cp_id)
    }

    pub async fn execute_tool(
        &mut self,
        turn_id: &str,
        call_id: &str,
        tool_name: &str,
        raw_arguments: &str,
        cancel: CancellationToken,
    ) -> ToolExecutionOutput {
        self.used_tools_in_session.insert(tool_name.to_string());
        let parsed_args: Value =
            serde_json::from_str(raw_arguments).unwrap_or_else(|_| json!({}));
        let target_summary = extract_target_summary(tool_name, &parsed_args);
        let safe_args_summary = redact_secrets(&target_summary);

        self.emitter.emit(
            turn_id,
            "tool_started",
            session_event::Detail::ToolStarted(ToolCallStarted {
                call_id: call_id.to_string(),
                tool_name: tool_name.to_string(),
                arguments_summary: safe_args_summary.chars().take(240).collect(),
            }),
        );

        // Determine if candidate path escapes workspace
        let outside_workspace = check_path_outside_workspace(&self.jail, tool_name, &parsed_args);

        // Evaluate ApprovalPolicy
        let req = self
            .policy
            .evaluate_tool(tool_name, &target_summary, outside_workspace);

        match req {
            ApprovalRequirement::Forbidden { reason } => {
                self.log_sel("tool_forbidden", tool_name, &reason, "forbidden");
                return self.finish_tool(
                    turn_id,
                    call_id,
                    tool_name,
                    &target_summary,
                    None,
                    raw_arguments,
                    format!("Tool '{tool_name}' forbidden: {reason}"),
                    true,
                    126,
                );
            }
            ApprovalRequirement::NeedsApproval { risk, reason } => {
                let req_id = Uuid::now_v7().to_string();
                let risk_str = match risk {
                    SandboxRiskLevel::Low => "low",
                    SandboxRiskLevel::Medium => "medium",
                    SandboxRiskLevel::High => "high",
                };
                let proto_risk = match risk {
                    SandboxRiskLevel::Low => ProtoRiskLevel::Low,
                    SandboxRiskLevel::Medium => ProtoRiskLevel::Medium,
                    SandboxRiskLevel::High => ProtoRiskLevel::High,
                };
                let safe_reason = redact_secrets(&reason);

                let _ = self.emitter.storage.insert_approval(&ApprovalRecord {
                    id: req_id.clone(),
                    session_id: self.emitter.session_id.clone(),
                    turn_id: turn_id.to_string(),
                    tool_name: tool_name.to_string(),
                    summary: safe_reason.clone(),
                    cwd: self.workspace_root.display().to_string(),
                    risk_level: risk_str.to_string(),
                    decision: "pending".to_string(),
                    created_at_ms: Utc::now().timestamp_millis(),
                    resolved_at_ms: None,
                });

                self.log_sel("approval_requested", tool_name, &safe_reason, "pending");

                let rx = self.approval_broker.register(req_id.clone());
                self.emitter.emit_state(turn_id, SessionState::WaitingApproval);
                self.emitter.emit(
                    turn_id,
                    "approval_requested",
                    session_event::Detail::ApprovalRequested(ApprovalRequested {
                        request_id: req_id.clone(),
                        tool_name: tool_name.to_string(),
                        summary: safe_reason.clone(),
                        cwd: self.workspace_root.display().to_string(),
                        risk_level: proto_risk as i32,
                    }),
                );

                let decision = tokio::select! {
                    _ = cancel.cancelled() => {
                        self.approval_broker.cancel(&req_id);
                        let _ = self.emitter.storage.resolve_approval(&req_id, "expired");
                        self.log_sel("approval_cancelled", tool_name, &safe_reason, "expired");
                        return self.finish_tool(
                            turn_id,
                            call_id,
                            tool_name,
                            &target_summary,
                            None,
                            raw_arguments,
                            "Tool cancelled while awaiting user approval.".into(),
                            true,
                            130,
                        );
                    }
                    res = rx => res.unwrap_or(ApprovalDecision::Deny),
                };

                let decision_str = match decision {
                    ApprovalDecision::AllowOnce => "allow_once",
                    ApprovalDecision::AllowSession => "allow_session",
                    ApprovalDecision::Deny | ApprovalDecision::Unspecified => "deny",
                };
                let _ = self.emitter.storage.resolve_approval(&req_id, decision_str);
                self.log_sel("approval_resolved", tool_name, &safe_reason, decision_str);

                self.emitter.emit(
                    turn_id,
                    "approval_resolved",
                    session_event::Detail::ApprovalResolved(ApprovalResolved {
                        request_id: req_id,
                        decision: decision as i32,
                    }),
                );

                match decision {
                    ApprovalDecision::AllowSession => {
                        self.policy.session_auto_approve_shell = true;
                        let _ = self
                            .emitter
                            .storage
                            .set_session_auto_approve(&self.emitter.session_id, true);
                    }
                    ApprovalDecision::AllowOnce => {}
                    ApprovalDecision::Deny | ApprovalDecision::Unspecified => {
                        self.emitter.emit_state(turn_id, SessionState::Streaming);
                        return self.finish_tool(
                            turn_id,
                            call_id,
                            tool_name,
                            &target_summary,
                            None,
                            raw_arguments,
                            format!("User denied execution of '{tool_name}': {safe_reason}"),
                            true,
                            126,
                        );
                    }
                }
            }
            ApprovalRequirement::AutoApprove => {}
        }

        // Reject workspace-escaping paths even after policy evaluation for file tools
        if outside_workspace {
            let msg = format!("Workspace jail rejected path outside workspace for '{tool_name}'");
            self.log_sel("workspace_escape", tool_name, &msg, "blocked");
            return self.finish_tool(
                turn_id,
                call_id,
                tool_name,
                &target_summary,
                None,
                raw_arguments,
                msg,
                true,
                1,
            );
        }

        self.emitter.emit_state(turn_id, SessionState::ExecutingTool);

        if Self::is_mutating_tool(tool_name) {
            self.ensure_turn_checkpoint(turn_id);
        }

        let edited_basename = match tool_name {
            "write_file" | "apply_patch" | "multi_edit" => parsed_args
                .get("path")
                .and_then(Value::as_str)
                .and_then(|p| Path::new(p).file_name())
                .map(|n| n.to_string_lossy().into_owned()),
            _ => None,
        };

        let (raw_output, is_error, exit_code, extra_blocks) = self
            .run_tool_inner(turn_id, call_id, tool_name, &parsed_args, cancel)
            .await;

        let mut finished = self.finish_tool(
            turn_id,
            call_id,
            tool_name,
            &target_summary,
            edited_basename.as_deref(),
            raw_arguments,
            raw_output,
            is_error,
            exit_code,
        );
        finished.extra_blocks = extra_blocks;
        finished
    }

    async fn run_tool_inner(
        &mut self,
        turn_id: &str,
        call_id: &str,
        tool_name: &str,
        args: &Value,
        cancel: CancellationToken,
    ) -> (String, bool, i32, Vec<CanonicalContentBlock>) {
        if tool_name == "preview_screenshot" {
            let max_w = args
                .get("max_width_px")
                .and_then(Value::as_u64)
                .unwrap_or(720)
                .clamp(240, 1280) as u32;
            let Some(ref requester) = self.screenshot_requester else {
                return (
                    "Preview screenshot bridge is not attached in this runtime.".into(),
                    true,
                    1,
                    Vec::new(),
                );
            };
            return match requester.request_screenshot(&self.workspace_id, max_w).await {
                Ok(res) if !res.jpeg_bytes.is_empty() => {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&res.jpeg_bytes);
                    let summary = format!(
                        "Captured live WebView preview screenshot ({}x{}, {} bytes).",
                        res.width,
                        res.height,
                        res.jpeg_bytes.len()
                    );
                    (
                        summary,
                        false,
                        0,
                        vec![CanonicalContentBlock::ImageBase64 {
                            media_type: "image/jpeg".to_string(),
                            data_b64: b64,
                        }],
                    )
                }
                Ok(_) => (
                    "Preview screenshot returned empty image data.".into(),
                    true,
                    1,
                    Vec::new(),
                ),
                Err(err) => (
                    format!("preview_screenshot failed: {err}"),
                    true,
                    1,
                    Vec::new(),
                ),
            };
        }

        let (text, is_err, code) = self
            .run_text_tool_inner(turn_id, call_id, tool_name, args, cancel)
            .await;
        (text, is_err, code, Vec::new())
    }

    async fn run_text_tool_inner(
        &mut self,
        turn_id: &str,
        call_id: &str,
        tool_name: &str,
        args: &Value,
        cancel: CancellationToken,
    ) -> (String, bool, i32) {
        match tool_name {
            "read_file" => {
                let Some(path_str) = args.get("path").and_then(Value::as_str) else {
                    return ("missing required argument 'path'".into(), true, 1);
                };
                let canonical = match self.jail.resolve_in_workspace(Path::new(path_str)) {
                    Ok(p) => p,
                    Err(e) => return (format!("path error: {e}"), true, 1),
                };
                let range = args.get("start_line").and_then(Value::as_u64).map(|s| {
                    let lim = args
                        .get("limit_lines")
                        .and_then(Value::as_u64)
                        .unwrap_or(200)
                        .clamp(1, 1000) as usize;
                    LineRange {
                        start_line: s.max(1) as usize,
                        limit_lines: lim,
                    }
                });
                match self.backend.read_file(&canonical, range).await {
                    Ok(slice) => (
                        format!(
                            "file: {path_str} (total_lines={}, sha256={})\n{}",
                            slice.total_lines, slice.sha256, slice.content
                        ),
                        false,
                        0,
                    ),
                    Err(e) => (format!("read_file failed: {e}"), true, 1),
                }
            }
            "write_file" => {
                let Some(path_str) = args.get("path").and_then(Value::as_str) else {
                    return ("missing required argument 'path'".into(), true, 1);
                };
                let Some(content) = args.get("content").and_then(Value::as_str) else {
                    return ("missing required argument 'content'".into(), true, 1);
                };
                let canonical = match self.jail.resolve_in_workspace(Path::new(path_str)) {
                    Ok(p) => p,
                    Err(e) => return (format!("path error: {e}"), true, 1),
                };
                match self.backend.write_file(&canonical, content.as_bytes()).await {
                    Ok(()) => (
                        format!("Wrote {} bytes to {path_str}", content.len()),
                        false,
                        0,
                    ),
                    Err(e) => (format!("write_file failed: {e}"), true, 1),
                }
            }
            "apply_patch" => {
                let Some(path_str) = args.get("path").and_then(Value::as_str) else {
                    return ("missing required argument 'path'".into(), true, 1);
                };
                let Some(search) = args.get("search").and_then(Value::as_str) else {
                    return ("missing required argument 'search'".into(), true, 1);
                };
                let Some(replace) = args.get("replace").and_then(Value::as_str) else {
                    return ("missing required argument 'replace'".into(), true, 1);
                };
                let canonical = match self.jail.resolve_in_workspace(Path::new(path_str)) {
                    Ok(p) => p,
                    Err(e) => return (format!("path error: {e}"), true, 1),
                };
                let original = match self.backend.read_file(&canonical, None).await {
                    Ok(s) => s.content,
                    Err(e) => return (format!("apply_patch read failed: {e}"), true, 1),
                };
                match apply_search_replace(&original, search, replace) {
                    Ok(outcome) => {
                        match self
                            .backend
                            .write_file(&canonical, outcome.updated_content.as_bytes())
                            .await
                        {
                            Ok(()) => (
                                format!(
                                    "Patched {path_str} (+{} -{} lines, stage={})",
                                    outcome.lines_added,
                                    outcome.lines_removed,
                                    outcome.stage.as_str()
                                ),
                                false,
                                0,
                            ),
                            Err(e) => (format!("apply_patch write failed: {e}"), true, 1),
                        }
                    }
                    Err(e) => (format!("apply_patch failed: {e}"), true, 1),
                }
            }
            "multi_edit" => {
                let Some(path_str) = args.get("path").and_then(Value::as_str) else {
                    return ("missing required argument 'path'".into(), true, 1);
                };
                let Some(edits_arr) = args.get("edits").and_then(Value::as_array) else {
                    return ("missing required array 'edits'".into(), true, 1);
                };
                let mut edits = Vec::with_capacity(edits_arr.len());
                for (i, item) in edits_arr.iter().enumerate() {
                    let Some(s) = item.get("search").and_then(Value::as_str) else {
                        return (format!("edit #{i} missing 'search'"), true, 1);
                    };
                    let Some(r) = item.get("replace").and_then(Value::as_str) else {
                        return (format!("edit #{i} missing 'replace'"), true, 1);
                    };
                    edits.push(SearchReplaceEdit {
                        search: s.to_string(),
                        replace: r.to_string(),
                    });
                }
                let canonical = match self.jail.resolve_in_workspace(Path::new(path_str)) {
                    Ok(p) => p,
                    Err(e) => return (format!("path error: {e}"), true, 1),
                };
                let original = match self.backend.read_file(&canonical, None).await {
                    Ok(s) => s.content,
                    Err(e) => return (format!("multi_edit read failed: {e}"), true, 1),
                };
                match apply_multi_edit(&original, &edits) {
                    Ok(outcome) => {
                        match self
                            .backend
                            .write_file(&canonical, outcome.updated_content.as_bytes())
                            .await
                        {
                            Ok(()) => (
                                format!(
                                    "Applied {} edits to {path_str} (+{} -{} lines)",
                                    outcome.edits_applied,
                                    outcome.total_lines_added,
                                    outcome.total_lines_removed
                                ),
                                false,
                                0,
                            ),
                            Err(e) => (format!("multi_edit write failed: {e}"), true, 1),
                        }
                    }
                    Err(e) => (format!("multi_edit failed (file unchanged): {e}"), true, 1),
                }
            }
            "list_dir" => {
                let rel = args.get("path").and_then(Value::as_str).unwrap_or("");
                let depth = args
                    .get("max_depth")
                    .and_then(Value::as_u64)
                    .unwrap_or(3)
                    .clamp(1, 6) as usize;
                let base_dir = if rel.trim().is_empty() || rel.trim() == "." {
                    self.workspace_root.clone()
                } else {
                    match self.jail.resolve_in_workspace(Path::new(rel)) {
                        Ok(p) => p,
                        Err(e) => return (format!("path error: {e}"), true, 1),
                    }
                };
                match list_workspace_tree(&base_dir, depth, 300) {
                    Ok(entries) => {
                        if entries.is_empty() {
                            ("Directory is empty.".into(), false, 0)
                        } else {
                            let lines: Vec<String> = entries
                                .into_iter()
                                .map(|e| {
                                    if e.is_dir {
                                        format!("{}/", e.relative_path)
                                    } else {
                                        format!("{} ({} B)", e.relative_path, e.size_bytes)
                                    }
                                })
                                .collect();
                            (lines.join("\n"), false, 0)
                        }
                    }
                    Err(e) => (format!("list_dir failed: {e}"), true, 1),
                }
            }
            "repo_map" => {
                let max_tokens = args
                    .get("max_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(1200)
                    .clamp(200, 4000) as usize;
                let max_files = args
                    .get("max_files")
                    .and_then(Value::as_u64)
                    .unwrap_or(60)
                    .clamp(5, 120) as usize;
                let report = build_repo_map(&self.workspace_root, max_tokens, max_files);
                if report.rendered.is_empty() {
                    ("No source files indexed in workspace.".into(), false, 0)
                } else {
                    (report.rendered, false, 0)
                }
            }
            "glob" => {
                let Some(pattern) = args.get("pattern").and_then(Value::as_str) else {
                    return ("missing required argument 'pattern'".into(), true, 1);
                };
                let max = args
                    .get("max_results")
                    .and_then(Value::as_u64)
                    .unwrap_or(200)
                    .clamp(1, 500) as usize;
                match glob_files(&self.workspace_root, pattern, max) {
                    Ok(files) => {
                        if files.is_empty() {
                            ("No matching files found.".into(), false, 0)
                        } else {
                            (files.join("\n"), false, 0)
                        }
                    }
                    Err(e) => (format!("glob failed: {e}"), true, 1),
                }
            }
            "grep" => {
                let Some(pattern) = args.get("pattern").and_then(Value::as_str) else {
                    return ("missing required argument 'pattern'".into(), true, 1);
                };
                let ci = args
                    .get("case_insensitive")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let max = args
                    .get("max_matches")
                    .and_then(Value::as_u64)
                    .unwrap_or(100)
                    .clamp(1, 200) as usize;
                match grep_workspace(&self.workspace_root, pattern, ci, max) {
                    Ok(hits) => {
                        if hits.is_empty() {
                            ("No matches found.".into(), false, 0)
                        } else {
                            let lines: Vec<String> = hits
                                .into_iter()
                                .map(|h| {
                                    format!("{}:{}:{}", h.relative_path, h.line_number, h.line_text)
                                })
                                .collect();
                            (lines.join("\n"), false, 0)
                        }
                    }
                    Err(e) => (format!("grep failed: {e}"), true, 1),
                }
            }
            "shell_exec" => {
                let Some(command) = args.get("command").and_then(Value::as_str) else {
                    return ("missing required argument 'command'".into(), true, 1);
                };
                let timeout_secs = args
                    .get("timeout_secs")
                    .and_then(Value::as_u64)
                    .unwrap_or(120)
                    .clamp(1, 600);
                self.log_sel("shell_exec", "shell_exec", command, "allowed");

                let (program, shell_args) = if cfg!(windows) {
                    ("cmd".to_string(), vec!["/C".to_string(), command.to_string()])
                } else {
                    ("sh".to_string(), vec!["-c".to_string(), command.to_string()])
                };

                let spec = CommandSpec {
                    program,
                    args: shell_args,
                    cwd: self.workspace_root.clone(),
                    extra_env: BTreeMap::new(),
                    timeout: Duration::from_secs(timeout_secs),
                    limits: ProcessLimits::default(),
                };

                match self.backend.exec_command(spec, cancel).await {
                    Ok(out) => {
                        let combined = if out.stderr.is_empty() {
                            out.stdout.clone()
                        } else if out.stdout.is_empty() {
                            out.stderr.clone()
                        } else {
                            format!("{}\n[stderr]\n{}", out.stdout, out.stderr)
                        };

                        if !combined.is_empty() {
                            let safe_chunk: String =
                                redact_secrets(&combined).chars().take(4096).collect();
                            self.emitter.emit(
                                turn_id,
                                "tool_output",
                                session_event::Detail::ToolOutput(ToolCallOutputDelta {
                                    call_id: call_id.to_string(),
                                    chunk: safe_chunk,
                                }),
                            );
                        }

                        // Observe toolchain confirmations for EnvFactsDistiller
                        if out.exit_code == 0 {
                            if command.contains("cargo") {
                                self.env_distiller.observe_confirmation(
                                    "toolchain.cargo",
                                    "toolchain",
                                    "Workspace builds/tests via cargo in local environment.",
                                    1,
                                    false,
                                    true,
                                );
                            } else if command.contains("npm ") || command.contains("node ") {
                                self.env_distiller.observe_confirmation(
                                    "toolchain.node",
                                    "toolchain",
                                    "Node.js / npm commands execute cleanly in workspace.",
                                    1,
                                    false,
                                    true,
                                );
                            } else if command.contains("pytest") || command.contains("python") {
                                self.env_distiller.observe_confirmation(
                                    "toolchain.python",
                                    "toolchain",
                                    "Python / pytest commands execute cleanly in workspace.",
                                    1,
                                    false,
                                    true,
                                );
                            }
                        }

                        let mut msg = format!("exit_code={}\n{}", out.exit_code, combined);
                        if out.suspected_phantom_kill {
                            msg.push_str("\n[WARNING] Process terminated with SIGKILL (possible Android Phantom Process Killer).");
                        }
                        (msg, out.exit_code != 0 || out.timed_out || out.cancelled, out.exit_code)
                    }
                    Err(e) => (format!("shell_exec failed: {e}"), true, 1),
                }
            }
            "git_status" => match git_status(self.backend.as_ref(), &self.workspace_root).await {
                Ok(st) => {
                    if !st.is_git_repo {
                        ("Not a git repository.".into(), false, 0)
                    } else {
                        let mut lines = vec![format!("branch: {}", st.branch)];
                        for c in st.changes {
                            lines.push(format!(
                                "{}{} {}",
                                c.index_status, c.worktree_status, c.relative_path
                            ));
                        }
                        (lines.join("\n"), false, 0)
                    }
                }
                Err(e) => (format!("git_status failed: {e}"), true, 1),
            },
            "git_diff" => {
                let path = args.get("path").and_then(Value::as_str);
                let staged = args.get("staged").and_then(Value::as_bool).unwrap_or(false);
                match git_diff(self.backend.as_ref(), &self.workspace_root, path, staged).await {
                    Ok(d) => {
                        if d.trim().is_empty() {
                            ("No diff.".into(), false, 0)
                        } else {
                            (d, false, 0)
                        }
                    }
                    Err(e) => (format!("git_diff failed: {e}"), true, 1),
                }
            }
            "preview_console_logs" => {
                let limit = args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(50)
                    .clamp(1, 100) as usize;
                let logs = self.preview_store.recent(&self.workspace_id, limit);
                if logs.is_empty() {
                    ("No WebView preview console entries recorded.".into(), false, 0)
                } else {
                    let lines: Vec<String> = logs
                        .into_iter()
                        .map(|l| {
                            format!(
                                "[{}] {}:{} — {}",
                                l.level, l.source_url, l.line_number, l.message
                            )
                        })
                        .collect();
                    (lines.join("\n"), false, 0)
                }
            }
            "todowrite" => {
                let Some(items) = args.get("items").and_then(Value::as_array) else {
                    return ("missing required array 'items'".into(), true, 1);
                };
                self.todos.clear();
                for item in items {
                    self.todos.push(TodoItem {
                        id: item
                            .get("id")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        content: item
                            .get("content")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        status: item
                            .get("status")
                            .and_then(Value::as_str)
                            .unwrap_or("pending")
                            .to_string(),
                    });
                }
                (
                    format!("Updated task checklist ({} items).", self.todos.len()),
                    false,
                    0,
                )
            }
            "memory_query" => {
                let query = args.get("query").and_then(Value::as_str).unwrap_or("");
                let limit = args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(10)
                    .clamp(1, 50) as usize;
                let hits = self.memory_store.query(&self.workspace_id, query, limit);
                if hits.is_empty() {
                    ("No matching memory entries.".into(), false, 0)
                } else {
                    let lines: Vec<String> = hits
                        .into_iter()
                        .map(|h| format!("[{}] {}: {}", h.category, h.title, h.content))
                        .collect();
                    (lines.join("\n"), false, 0)
                }
            }
            other if other.starts_with("mcp__") => {
                let Some((server_id, remote_tool)) =
                    McpClientManager::parse_qualified_tool_name(other)
                else {
                    return (format!("invalid MCP tool name '{other}'"), true, 1);
                };
                let Some(ref mcp) = self.mcp_manager else {
                    return ("MCP client manager not configured".into(), true, 1);
                };
                match mcp
                    .call_tool(server_id, remote_tool, args.clone(), &self.workspace_root)
                    .await
                {
                    Ok(res) => (
                        res.text_summary(),
                        res.is_error,
                        if res.is_error { 1 } else { 0 },
                    ),
                    Err(e) => (format!("MCP tool '{other}' failed: {e}"), true, 1),
                }
            }
            unknown => (format!("Unknown tool '{unknown}'"), true, 1),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_tool(
        &mut self,
        turn_id: &str,
        call_id: &str,
        tool_name: &str,
        target_summary: &str,
        edited_basename: Option<&str>,
        raw_arguments: &str,
        raw_output: String,
        is_error: bool,
        exit_code: i32,
    ) -> ToolExecutionOutput {
        // 1. Mandatory secret redaction BEFORE spill or LLM visibility
        let redacted = redact_secrets(&raw_output);

        // 2. Spill-to-disk retention for huge outputs
        let spill = retain_or_spill(
            &redacted,
            DEFAULT_MAX_INLINE_CHARS,
            Some(&self.spill_dir),
            tool_name,
        );
        let tokens_saved = if spill.chars_saved > 0 {
            approx_tokens(&redacted).saturating_sub(approx_tokens(&spill.inline_text))
        } else {
            0
        };

        let mut final_text = spill.inline_text;

        // 3. repeat-tool-reminder ([3, 5, 8])
        if let Some(reminder) = self.repeat_tracker.record(tool_name, raw_arguments) {
            final_text.push_str(&reminder);
        }

        // 4. TokenEconomizer TurnGuard / LoopGuard
        let guard_action = self.turn_guard.fold_tool_call(
            tool_name,
            target_summary,
            edited_basename,
            Some(is_error),
            &final_text,
            &self.envelope_tracker,
        );
        match &guard_action {
            GuardAction::Nudge { prompt, .. } => {
                final_text.push_str(&format!("\n\n<loop_guard_nudge>\n{prompt}\n</loop_guard_nudge>"));
            }
            GuardAction::NoticeStillStuck { reason } => {
                final_text.push_str(&format!(
                    "\n\n<loop_guard_notice>Still stuck ({reason}); consider asking the user for clarification.</loop_guard_notice>"
                ));
            }
            GuardAction::Continue => {}
        }

        // 5. Emit ToolCallCompleted event
        let summary_preview: String = final_text.chars().take(320).collect();
        self.emitter.emit(
            turn_id,
            "tool_completed",
            session_event::Detail::ToolCompleted(ToolCallCompleted {
                call_id: call_id.to_string(),
                tool_name: tool_name.to_string(),
                exit_code,
                truncated: spill.truncated,
                tokens_saved_by_economizer: tokens_saved,
                output_summary: summary_preview,
            }),
        );

        ToolExecutionOutput {
            content: final_text,
            is_error,
            exit_code,
            truncated: spill.truncated,
            tokens_saved,
            loop_guard_action: guard_action,
            extra_blocks: Vec::new(),
        }
    }
}

fn extract_target_summary(tool_name: &str, args: &Value) -> String {
    match tool_name {
        "shell_exec" => args
            .get("command")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        "read_file" | "write_file" | "apply_patch" | "multi_edit" | "list_dir" => args
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        "glob" | "grep" => args
            .get("pattern")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        _ => args.to_string(),
    }
}

fn check_path_outside_workspace(jail: &WorkspaceJail, tool_name: &str, args: &Value) -> bool {
    if !matches!(
        tool_name,
        "read_file" | "write_file" | "apply_patch" | "multi_edit" | "list_dir"
    ) {
        return false;
    }
    let Some(path_str) = args.get("path").and_then(Value::as_str) else {
        return false;
    };
    if tool_name == "list_dir" && (path_str.trim().is_empty() || path_str.trim() == ".") {
        return false;
    }
    jail.resolve_in_workspace(Path::new(path_str)).is_err()
}
