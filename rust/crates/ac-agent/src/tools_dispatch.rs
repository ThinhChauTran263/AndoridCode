//! Tool orchestration integrating `WorkspaceJail`, `ApprovalPolicy` (async oneshot waiter),
//! shadow `CheckpointStore`, `repeat-tool-reminder` (`[3,5,8]`), `PluginHookEngine`,
//! `ac-ported-economizer`, `ac-ported-opencode::patch`, `ac-ported-kirocrew::mcp_problems`,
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
use ac_ported_opencode::patch::{bom_join, derive_typed, Hunk};
use ac_protocol::v1::{
    session_event, ApprovalDecision, ApprovalRequested, ApprovalResolved, CheckpointCreated,
    FileDiffStat as ProtoFileDiffStat, RiskLevel as ProtoRiskLevel, SessionEvent, SessionState,
    SessionStateChanged, ToolCallCompleted, ToolCallOutputDelta, ToolCallStarted,
};
use ac_providers::{CanonicalContentBlock, ToolSchema};
use ac_sandbox::{
    format_escalation_notice, matches_sandbox_denial_signature, redact_secrets, ApprovalPolicy,
    ApprovalRequirement, RiskLevel as SandboxRiskLevel, SecurityEventLog, WorkspaceJail,
};
use ac_storage::{ApprovalRecord, CheckpointRecord, Storage};
use ac_tools::{
    apply_multi_edit, apply_search_replace, build_repo_map, builtin_tool_definitions,
    gated_language_for_path, gated_parse_apply_patch, gated_rank_workspace_files, git_diff,
    git_status, glob_files, grep_workspace, list_workspace_tree, retain_or_spill, CheckpointStore,
    PreviewFeedbackStore, SearchReplaceEdit, DEFAULT_MAX_INLINE_CHARS,
};
use base64::Engine;
use chrono::Utc;
use prost::Message;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{broadcast, oneshot};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::memory::MemoryStore;
use crate::plugins::{HookContext, HookEvent, PluginHookEngine};
use crate::skills::load_skill_content_with_extra_dirs;
use crate::subagents::{
    ExploreSubagentConfig, SubagentRequest, SubagentRunner, MAX_SUBAGENT_DEPTH,
};
use crate::LlmClient;

pub const REPEAT_TOOL_REMINDER_THRESHOLDS: [u32; 3] = [3, 5, 8];
const LOOPGUARD_RESULT_SAFE_BYTES: usize = 20_000;

#[derive(Debug, Default, Serialize, Deserialize)]
struct EconomizerDiskState {
    tool_prune: ToolPruneState,
    env_distiller: EnvFactsDistiller,
}

fn floor_char_boundary_str(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut idx = max_bytes;
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    &s[..idx]
}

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
    pub active_mode: String,
    pub backend: Arc<dyn ExecutionBackend>,
    pub checkpoint_store: Arc<CheckpointStore>,
    pub approval_broker: ApprovalBroker,
    pub preview_store: PreviewFeedbackStore,
    pub screenshot_requester: Option<Arc<dyn PreviewScreenshotRequester>>,
    pub memory_store: MemoryStore,
    pub mcp_manager: Option<Arc<McpClientManager>>,
    pub sel: Option<Arc<Mutex<SecurityEventLog>>>,
    pub emitter: EventEmitter,
    pub plugins: PluginHookEngine,
    pub activated_skills: BTreeMap<String, String>,
    pub subagent_depth: usize,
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
    forbidden_roots: Vec<PathBuf>,
    llm_for_subagents: Option<Arc<dyn LlmClient>>,
    subagent_cfg: Option<ExploreSubagentConfig>,
    economizer_state_path: PathBuf,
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
        let jail = WorkspaceJail::new(workspace_root.clone(), forbidden_roots.clone())
            .map_err(|e| format!("init workspace jail: {e}"))?;
        let raw_spill_dir = workspace_root.join(".androidcode").join("spill");
        let spill_dir = jail
            .resolve_temp_in_workspace(&raw_spill_dir)
            .unwrap_or(raw_spill_dir);
        let economizer_state_path = workspace_root
            .join(".androidcode")
            .join("economizer_state.json");
        let tool_prune_cfg = ToolPruneConfig::default();

        // Load persisted TokenEconomizer state and commit any quiet-window pending prunes
        // strictly at session start (never mid-session so prompt cache prefix stays stable).
        let persisted = std::fs::read(&economizer_state_path)
            .ok()
            .and_then(|b| serde_json::from_slice::<EconomizerDiskState>(&b).ok())
            .unwrap_or_default();
        let mut tool_prune = persisted.tool_prune;
        let _ = tool_prune.maybe_commit_pending(Utc::now().timestamp(), &tool_prune_cfg);
        let env_distiller = persisted.env_distiller;

        let user_plugins_root = std::env::var_os("ANDROIDCODE_HOME").map(PathBuf::from);
        let plugins = PluginHookEngine::discover(&workspace_root, user_plugins_root.as_deref());
        let active_mode = if policy.read_only_mode {
            "explore".to_string()
        } else {
            "build".to_string()
        };

        Ok(Self {
            workspace_id,
            workspace_root,
            jail,
            policy,
            active_mode,
            backend,
            checkpoint_store,
            approval_broker,
            preview_store,
            screenshot_requester: None,
            memory_store,
            mcp_manager,
            sel,
            emitter,
            plugins,
            activated_skills: BTreeMap::new(),
            subagent_depth: 0,
            repeat_tracker: RepeatToolTracker::default(),
            turn_guard: TurnGuard::new(2),
            envelope_tracker: EnvelopeTracker::new(
                ac_ported_economizer::LoopGuardLevel::Default,
            ),
            tool_prune,
            tool_prune_cfg,
            env_distiller,
            used_tools_in_session: std::collections::BTreeSet::new(),
            todos: Vec::new(),
            active_turn_checkpoint: None,
            spill_dir,
            forbidden_roots,
            llm_for_subagents: None,
            subagent_cfg: None,
            economizer_state_path,
        })
    }

    pub fn with_screenshot_requester(
        mut self,
        requester: Option<Arc<dyn PreviewScreenshotRequester>>,
    ) -> Self {
        self.screenshot_requester = requester;
        self
    }

    pub fn with_subagent_runtime(
        mut self,
        llm: Arc<dyn LlmClient>,
        cfg: ExploreSubagentConfig,
    ) -> Self {
        self.llm_for_subagents = Some(llm);
        self.subagent_cfg = Some(cfg);
        self
    }

    pub fn with_plugin_engine(mut self, plugins: PluginHookEngine) -> Self {
        self.plugins = plugins;
        self
    }

    pub fn update_subagent_model(&mut self, model: &str) {
        if let Some(ref mut cfg) = self.subagent_cfg {
            cfg.model = model.to_string();
        }
    }

    pub fn is_read_only_active(&self) -> bool {
        self.policy.read_only_mode
            || matches!(self.active_mode.as_str(), "plan" | "explore" | "ask")
    }

    pub fn persist_economizer_state(&self) {
        if let Some(parent) = self.economizer_state_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let disk = EconomizerDiskState {
            tool_prune: self.tool_prune.clone(),
            env_distiller: self.env_distiller.clone(),
        };
        if let Ok(bytes) = serde_json::to_vec_pretty(&disk) {
            let _ = std::fs::write(&self.economizer_state_path, bytes);
        }
    }

    pub fn begin_turn(&mut self) {
        self.active_turn_checkpoint = None;
    }

    /// Computes live MCP server health diagnostics and deduplicates problem change notices
    /// through `ac_ported_kirocrew::mcp_problems::declared_mcp_note_change`.
    /// Returns `(full_status_report, changed_problem_notice)`.
    pub async fn mcp_health_diagnostics(&self, session_key: &str) -> (String, String) {
        let Some(ref mcp) = self.mcp_manager else {
            return ("No MCP servers configured.".to_string(), String::new());
        };
        let summaries = mcp.server_summaries().await;
        if summaries.is_empty() {
            return ("No MCP servers registered.".to_string(), String::new());
        }
        let mut lines = vec![format!("MCP servers ({}):", summaries.len())];
        let mut problems = Vec::new();
        let mut total_tools = 0usize;
        for s in &summaries {
            total_tools += s.cached_tool_count;
            let err_suffix = s
                .last_error
                .as_deref()
                .map(|e| format!(" — error: {}", redact_secrets(e)))
                .unwrap_or_default();
            lines.push(format!(
                "- {} [{} | {} | {} tools | retries={}]{}",
                s.name,
                s.transport.as_str(),
                s.status,
                s.cached_tool_count,
                s.backoff_attempts,
                err_suffix
            ));
            if s.enabled && s.status == "degraded" {
                problems.push(format!(
                    "{} ({})",
                    s.name,
                    s.last_error
                        .as_deref()
                        .map(redact_secrets)
                        .unwrap_or_else(|| "degraded".to_string())
                ));
            }
        }
        lines.push(format!("MCP active tools cached: {total_tools}"));

        let raw_problem_note = if problems.is_empty() {
            String::new()
        } else {
            format!(
                "MCP servers degraded or unreachable in this session: {}",
                problems.join("; ")
            )
        };
        let changed_notice = ac_ported_kirocrew::mcp_problems::declared_mcp_note_change(
            session_key.to_string(),
            raw_problem_note,
            true,
        )
        .unwrap_or_default();

        (lines.join("\n"), changed_notice)
    }

    /// Returns active `ToolSchema` list filtered by `read_only_mode` / active mode and `ToolPruneState`,
    /// lazily discovering uninitialized MCP servers and merging live MCP tool schemas.
    pub async fn available_tool_schemas(&self) -> Vec<ToolSchema> {
        let read_only = self.is_read_only_active();
        let allow_subagent =
            self.llm_for_subagents.is_some() && self.subagent_depth < MAX_SUBAGENT_DEPTH;

        let mut schemas: Vec<ToolSchema> = builtin_tool_definitions()
            .into_iter()
            .filter(|t| {
                if read_only && Self::is_mutating_tool(&t.name) {
                    return false;
                }
                if t.name == "delegate_subagent" && !allow_subagent {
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

        if !read_only {
            if let Some(ref mcp) = self.mcp_manager {
                // Lazily discover tools for newly registered enabled MCP servers with a tight timeout
                // so an unreachable MCP server never stalls an agent turn.
                let _ = tokio::time::timeout(
                    Duration::from_secs(5),
                    mcp.refresh_uninitialized_tools(&self.workspace_root),
                )
                .await;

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
            "write_file"
                | "file_write"
                | "file_edit"
                | "edit_file"
                | "apply_patch"
                | "multi_edit"
                | "shell_exec"
                | "todowrite"
                | "git_commit"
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
        if self.tool_prune.applied_pruned.contains(tool_name) {
            self.tool_prune.restore_tool(tool_name);
        }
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

        // Enforce strict read-only mode (plan / explore / ask) before running any mutating tool
        if self.is_read_only_active() && Self::is_mutating_tool(tool_name) {
            let reason = format!(
                "tool '{tool_name}' is forbidden in read-only '{}' mode",
                self.active_mode
            );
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
                Vec::new(),
            );
        }

        // Evaluate PreToolUse plugin & built-in safety hooks
        let pre_hook_ctx = HookContext {
            event: HookEvent::PreToolUse,
            session_id: self.emitter.session_id.clone(),
            turn_id: turn_id.to_string(),
            agent_mode: self.active_mode.clone(),
            tool_name: Some(tool_name.to_string()),
            tool_args: Some(raw_arguments.to_string()),
            tool_output: None,
            prompt_text: None,
            is_error: false,
        };
        let pre_hook = self.plugins.evaluate(&pre_hook_ctx, self.sel.as_ref());
        if !pre_hook.allowed {
            let reason = pre_hook
                .deny_reason
                .unwrap_or_else(|| "denied by PreToolUse hook".to_string());
            let hook_name = pre_hook
                .denied_by_hook
                .unwrap_or_else(|| "hook".to_string());
            self.log_sel("hook_denied_tool", tool_name, &reason, "denied");
            return self.finish_tool(
                turn_id,
                call_id,
                tool_name,
                &target_summary,
                None,
                raw_arguments,
                format!("Hook '{hook_name}' denied tool '{tool_name}': {reason}"),
                true,
                126,
                Vec::new(),
            );
        }
        let pre_injected_contexts = pre_hook.injected_contexts;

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
                    Vec::new(),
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
                            Vec::new(),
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
                            Vec::new(),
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
                Vec::new(),
            );
        }

        self.emitter.emit_state(turn_id, SessionState::ExecutingTool);

        if Self::is_mutating_tool(tool_name) {
            self.ensure_turn_checkpoint(turn_id);
        }

        let edited_basename = extract_edited_basename(tool_name, &parsed_args);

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
            pre_injected_contexts,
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

        if tool_name.starts_with("mcp__") {
            let Some(ref mcp) = self.mcp_manager else {
                return (
                    "MCP client manager not configured".into(),
                    true,
                    1,
                    Vec::new(),
                );
            };
            let Some((server_id, remote_tool)) = mcp.resolve_qualified_tool_name(tool_name).await
            else {
                return (
                    format!("invalid MCP tool name '{tool_name}'"),
                    true,
                    1,
                    Vec::new(),
                );
            };
            let call_fut = tokio::time::timeout(
                Duration::from_secs(35),
                mcp.call_tool(&server_id, &remote_tool, args.clone(), &self.workspace_root),
            );
            let outcome = tokio::select! {
                _ = cancel.cancelled() => {
                    return (
                        format!("MCP tool '{tool_name}' cancelled."),
                        true,
                        130,
                        Vec::new(),
                    );
                }
                res = call_fut => res,
            };
            return match outcome {
                Ok(Ok(res)) => {
                    let mut extra = Vec::new();
                    for blk in &res.content {
                        if blk.kind == "image" {
                            if let (Some(data), Some(mime)) = (&blk.data, &blk.mime_type) {
                                if !data.is_empty() {
                                    extra.push(CanonicalContentBlock::ImageBase64 {
                                        media_type: mime.clone(),
                                        data_b64: data.clone(),
                                    });
                                }
                            }
                        }
                    }
                    let summary = res.text_summary();
                    let display = if summary.is_empty() && !extra.is_empty() {
                        format!("MCP tool '{tool_name}' returned {} image block(s).", extra.len())
                    } else if summary.is_empty() {
                        format!("MCP tool '{tool_name}' succeeded with empty output.")
                    } else {
                        summary
                    };
                    (display, res.is_error, if res.is_error { 1 } else { 0 }, extra)
                }
                Ok(Err(e)) => (format!("MCP tool '{tool_name}' failed: {e}"), true, 1, Vec::new()),
                Err(_) => (
                    format!("MCP tool '{tool_name}' timed out after 35s (isolated safely)."),
                    true,
                    124,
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
                let lang = gated_language_for_path(path_str)
                    .ok()
                    .and_then(|(lang, _)| lang)
                    .map(|l| format!("lang={l}, "))
                    .unwrap_or_default();
                match self.backend.read_file(&canonical, range).await {
                    Ok(slice) => (
                        format!(
                            "file: {path_str} ({lang}total_lines={}, sha256={})\n{}",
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
                if let Some(patch_text) = extract_unified_patch_arg(args) {
                    return self.execute_unified_patch(patch_text).await;
                }
                let Some(path_str) = args.get("path").and_then(Value::as_str) else {
                    return ("missing required argument 'patch' or 'path'".into(), true, 1);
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
                            (glob_miss_message(&self.workspace_root, pattern), false, 0)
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

                        // Observe toolchain confirmations & contradictions for EnvFactsDistiller
                        let lower_combined = combined.to_ascii_lowercase();
                        let missing_bin = out.exit_code == 127
                            || lower_combined.contains("command not found")
                            || lower_combined
                                .contains("is not recognized as an internal or external command");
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
                            } else if command.contains("gradle") {
                                self.env_distiller.observe_confirmation(
                                    "toolchain.gradle",
                                    "toolchain",
                                    "Gradle builds/tests execute cleanly in workspace.",
                                    1,
                                    false,
                                    true,
                                );
                            } else if command.contains("go ") {
                                self.env_distiller.observe_confirmation(
                                    "toolchain.go",
                                    "toolchain",
                                    "Go toolchain commands execute cleanly in workspace.",
                                    1,
                                    false,
                                    true,
                                );
                            }
                        } else if missing_bin {
                            if command.contains("cargo") {
                                self.env_distiller.observe_contradiction("toolchain.cargo");
                            } else if command.contains("npm ") || command.contains("node ") {
                                self.env_distiller.observe_contradiction("toolchain.node");
                            } else if command.contains("pytest") || command.contains("python") {
                                self.env_distiller.observe_contradiction("toolchain.python");
                            } else if command.contains("gradle") {
                                self.env_distiller.observe_contradiction("toolchain.gradle");
                            } else if command.contains("go ") {
                                self.env_distiller.observe_contradiction("toolchain.go");
                            }
                        }

                        let mut msg = format!("exit_code={}\n{}", out.exit_code, combined);
                        if out.exit_code != 0
                            && matches_sandbox_denial_signature(
                                Some(out.exit_code),
                                &out.stderr,
                                &[],
                            )
                        {
                            let notice = format_escalation_notice(
                                "workspace-write",
                                "command",
                                "sandbox.shell-denied",
                                &out.stderr,
                            );
                            msg.push('\n');
                            msg.push_str(&notice);
                        }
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
            "use_skill" => {
                let Some(skill_name) = args.get("name").and_then(Value::as_str) else {
                    return ("missing required argument 'name'".into(), true, 1);
                };
                let extra_dirs = self.plugins.plugin_skill_dirs();
                match load_skill_content_with_extra_dirs(
                    &self.workspace_root,
                    skill_name,
                    &extra_dirs,
                ) {
                    Ok(content) => {
                        self.activated_skills
                            .insert(skill_name.trim().to_ascii_lowercase(), content.clone());
                        (content, false, 0)
                    }
                    Err(e) => (format!("use_skill failed: {e}"), true, 1),
                }
            }
            "delegate_subagent" => {
                let Some(role) = args.get("role").and_then(Value::as_str) else {
                    return ("missing required argument 'role'".into(), true, 1);
                };
                let Some(task) = args.get("task").and_then(Value::as_str) else {
                    return ("missing required argument 'task'".into(), true, 1);
                };
                let max_steps = args
                    .get("max_steps")
                    .and_then(Value::as_u64)
                    .map(|n| (n as usize).clamp(1, 16));
                let (Some(llm), Some(cfg)) = (&self.llm_for_subagents, &self.subagent_cfg) else {
                    return (
                        "Subagent runtime is not attached in this dispatcher.".into(),
                        true,
                        1,
                    );
                };
                let runner = SubagentRunner::new(
                    self.workspace_id.clone(),
                    self.workspace_root.clone(),
                    self.forbidden_roots.clone(),
                    Arc::clone(&self.backend),
                    Arc::clone(&self.checkpoint_store),
                    self.approval_broker.clone(),
                    self.policy.clone(),
                    self.preview_store.clone(),
                    self.memory_store.clone(),
                    self.sel.clone(),
                    Arc::clone(llm),
                    self.emitter.clone(),
                )
                .with_depth(self.subagent_depth, MAX_SUBAGENT_DEPTH)
                .with_parent_read_only(self.is_read_only_active())
                .with_extra_agent_dirs(self.plugins.plugin_agent_dirs());

                let req = SubagentRequest {
                    role: role.to_string(),
                    task: task.to_string(),
                    max_steps,
                    model_override: None,
                };
                match Box::pin(runner.run(turn_id, &req, cfg, cancel)).await {
                    Ok(out) => (
                        format!(
                            "[subagent role={} depth={} steps={} blocked_mutating={}]\n{}",
                            out.role,
                            out.depth,
                            out.steps_executed,
                            out.blocked_mutating_attempts,
                            out.summary
                        ),
                        out.cancelled,
                        if out.cancelled { 130 } else { 0 },
                    ),
                    Err(e) => (format!("delegate_subagent failed: {e}"), true, 1),
                }
            }
            unknown => (format!("Unknown tool '{unknown}'"), true, 1),
        }
    }

    /// Parses and atomically applies an OpenCode/Codex `*** Begin Patch` unified patch
    /// via `ac_tools::gated_parse_apply_patch` and `ac_ported_opencode::patch::derive_typed`,
    /// jailing EVERY target and move path inside `self.jail` before mutating any file.
    async fn execute_unified_patch(&mut self, patch_text: &str) -> (String, bool, i32) {
        let hunks = match gated_parse_apply_patch(patch_text) {
            Ok(h) => h,
            Err(e) => return (format!("apply_patch parse failed: {e}"), true, 1),
        };
        if hunks.is_empty() {
            return ("apply_patch failed: patch contained no hunks".into(), true, 1);
        }

        enum StagedOp {
            Write {
                rel: String,
                canonical: PathBuf,
                bytes: Vec<u8>,
                kind: &'static str,
            },
            Delete {
                rel: String,
                canonical: PathBuf,
            },
            Move {
                rel: String,
                from: PathBuf,
                to: PathBuf,
                bytes: Vec<u8>,
            },
        }

        let mut staged: Vec<StagedOp> = Vec::with_capacity(hunks.len());

        // Stage & validate ALL hunks in memory first (all-or-nothing atomicity!)
        for hunk in hunks {
            match hunk {
                Hunk::Add { path, contents } => {
                    let canonical = match self.jail.resolve_in_workspace(Path::new(&path)) {
                        Ok(p) => p,
                        Err(e) => {
                            return (format!("apply_patch path error for '{path}': {e}"), true, 1)
                        }
                    };
                    staged.push(StagedOp::Write {
                        rel: path,
                        canonical,
                        bytes: contents.into_bytes(),
                        kind: "added",
                    });
                }
                Hunk::Delete { path } => {
                    let canonical = match self.jail.resolve_in_workspace(Path::new(&path)) {
                        Ok(p) => p,
                        Err(e) => {
                            return (format!("apply_patch path error for '{path}': {e}"), true, 1)
                        }
                    };
                    if !canonical.exists() {
                        return (
                            format!("apply_patch delete failed: '{path}' does not exist"),
                            true,
                            1,
                        );
                    }
                    staged.push(StagedOp::Delete {
                        rel: path,
                        canonical,
                    });
                }
                Hunk::Update {
                    path,
                    move_path,
                    chunks,
                } => {
                    let canonical = match self.jail.resolve_in_workspace(Path::new(&path)) {
                        Ok(p) => p,
                        Err(e) => {
                            return (format!("apply_patch path error for '{path}': {e}"), true, 1)
                        }
                    };
                    let original = match self.backend.read_file(&canonical, None).await {
                        Ok(s) => s.content,
                        Err(e) => {
                            return (
                                format!("apply_patch read failed for '{path}': {e}"),
                                true,
                                1,
                            )
                        }
                    };
                    let had_crlf = original.contains("\r\n");
                    let normalized = original.replace("\r\n", "\n");
                    let derived = match derive_typed(&path, &chunks, &normalized) {
                        Ok(d) => d,
                        Err(e) => return (format!("apply_patch failed: {e}"), true, 1),
                    };
                    let mut final_text = bom_join(&derived.content, derived.bom);
                    if had_crlf {
                        final_text = final_text.replace('\n', "\r\n");
                    }

                    if let Some(dest_rel) = move_path {
                        let dest_canon = match self.jail.resolve_in_workspace(Path::new(&dest_rel)) {
                            Ok(p) => p,
                            Err(e) => {
                                return (
                                    format!(
                                        "apply_patch move destination error for '{dest_rel}': {e}"
                                    ),
                                    true,
                                    1,
                                )
                            }
                        };
                        staged.push(StagedOp::Move {
                            rel: format!("{path} -> {dest_rel}"),
                            from: canonical,
                            to: dest_canon,
                            bytes: final_text.into_bytes(),
                        });
                    } else {
                        staged.push(StagedOp::Write {
                            rel: path,
                            canonical,
                            bytes: final_text.into_bytes(),
                            kind: "updated",
                        });
                    }
                }
            }
        }

        let mut added = 0usize;
        let mut updated = 0usize;
        let mut deleted = 0usize;
        let mut moved = 0usize;
        let mut touched = Vec::with_capacity(staged.len());

        for op in staged {
            match op {
                StagedOp::Write {
                    rel,
                    canonical,
                    bytes,
                    kind,
                } => {
                    if let Err(e) = self.backend.write_file(&canonical, &bytes).await {
                        return (format!("apply_patch write failed for '{rel}': {e}"), true, 1);
                    }
                    if kind == "added" {
                        added += 1;
                    } else {
                        updated += 1;
                    }
                    touched.push(rel);
                }
                StagedOp::Delete { rel, canonical } => {
                    if let Err(e) = std::fs::remove_file(&canonical) {
                        return (format!("apply_patch delete failed for '{rel}': {e}"), true, 1);
                    }
                    deleted += 1;
                    touched.push(rel);
                }
                StagedOp::Move {
                    rel,
                    from,
                    to,
                    bytes,
                } => {
                    if let Err(e) = self.backend.write_file(&to, &bytes).await {
                        return (format!("apply_patch move write failed for '{rel}': {e}"), true, 1);
                    }
                    if from != to && from.exists() {
                        let _ = std::fs::remove_file(&from);
                    }
                    moved += 1;
                    touched.push(rel);
                }
            }
        }

        (
            format!(
                "Applied unified patch ({updated} updated, {added} added, {deleted} deleted, {moved} moved): {}",
                touched.join(", ")
            ),
            false,
            0,
        )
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
        pre_injected_contexts: Vec<String>,
    ) -> ToolExecutionOutput {
        // 1. Evaluate PostToolUse lifecycle hooks (includes built-in secret redaction + custom redact/audit/inject)
        let post_ctx = HookContext {
            event: HookEvent::PostToolUse,
            session_id: self.emitter.session_id.clone(),
            turn_id: turn_id.to_string(),
            agent_mode: self.active_mode.clone(),
            tool_name: Some(tool_name.to_string()),
            tool_args: Some(raw_arguments.to_string()),
            tool_output: Some(raw_output.clone()),
            prompt_text: None,
            is_error,
        };
        let post_hook = self.plugins.evaluate(&post_ctx, self.sel.as_ref());
        let after_hooks = post_hook.transformed_text.unwrap_or(raw_output);

        // 2. Mandatory secret redaction backstop BEFORE spill or LLM visibility
        let redacted = redact_secrets(&after_hooks);

        // 3. Spill-to-disk retention for huge outputs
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

        for ctx_note in pre_injected_contexts
            .into_iter()
            .chain(post_hook.injected_contexts)
        {
            final_text.push_str(&format!("\n<hook_context>\n{ctx_note}\n</hook_context>"));
        }

        // 4. repeat-tool-reminder ([3, 5, 8])
        if let Some(reminder) = self.repeat_tracker.record(tool_name, raw_arguments) {
            final_text.push_str(&reminder);
        }

        // 5. TokenEconomizer TurnGuard / LoopGuard (UTF-8 char-boundary clipped <= 20,000 bytes
        //    so multi-byte UTF-8 text NEVER panics inside LoopGuard's byte-length slice!)
        let safe_for_guard = floor_char_boundary_str(&final_text, LOOPGUARD_RESULT_SAFE_BYTES);
        let guard_action = self.turn_guard.fold_tool_call(
            tool_name,
            target_summary,
            edited_basename,
            Some(is_error),
            safe_for_guard,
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

        // 6. Emit ToolCallCompleted event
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

fn extract_unified_patch_arg(args: &Value) -> Option<&str> {
    args.get("patch")
        .or_else(|| args.get("patch_text"))
        .or_else(|| args.get("input"))
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
}

fn extract_edited_basename(tool_name: &str, parsed_args: &Value) -> Option<String> {
    match tool_name {
        "write_file" | "multi_edit" => parsed_args
            .get("path")
            .and_then(Value::as_str)
            .and_then(|p| Path::new(p).file_name())
            .map(|n| n.to_string_lossy().into_owned()),
        "apply_patch" => {
            if let Some(path) = parsed_args.get("path").and_then(Value::as_str) {
                return Path::new(path)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned());
            }
            if let Some(patch_text) = extract_unified_patch_arg(parsed_args) {
                if let Ok(hunks) = gated_parse_apply_patch(patch_text) {
                    if let Some(first) = hunks.first() {
                        let p = match first {
                            Hunk::Add { path, .. }
                            | Hunk::Delete { path }
                            | Hunk::Update { path, .. } => path.as_str(),
                        };
                        return Path::new(p)
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned());
                    }
                }
            }
            None
        }
        _ => None,
    }
}

fn extract_target_summary(tool_name: &str, args: &Value) -> String {
    match tool_name {
        "shell_exec" => args
            .get("command")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        "apply_patch" => {
            if let Some(p) = args.get("path").and_then(Value::as_str) {
                return p.to_string();
            }
            if let Some(patch_text) = extract_unified_patch_arg(args) {
                if let Ok(hunks) = gated_parse_apply_patch(patch_text) {
                    let paths: Vec<&str> = hunks
                        .iter()
                        .map(|h| match h {
                            Hunk::Add { path, .. }
                            | Hunk::Delete { path }
                            | Hunk::Update { path, .. } => path.as_str(),
                        })
                        .collect();
                    if !paths.is_empty() {
                        return paths.join(", ");
                    }
                }
            }
            args.to_string()
        }
        "read_file" | "write_file" | "multi_edit" | "list_dir" => args
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        "glob" | "grep" => args
            .get("pattern")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        "use_skill" => args
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        "delegate_subagent" => {
            let role = args.get("role").and_then(Value::as_str).unwrap_or("");
            let task = args.get("task").and_then(Value::as_str).unwrap_or("");
            format!("{role}: {task}")
        }
        _ => args.to_string(),
    }
}

fn check_path_outside_workspace(jail: &WorkspaceJail, tool_name: &str, args: &Value) -> bool {
    if tool_name == "apply_patch" {
        if let Some(patch_text) = extract_unified_patch_arg(args) {
            if let Ok(hunks) = gated_parse_apply_patch(patch_text) {
                for h in hunks {
                    match h {
                        Hunk::Add { path, .. } | Hunk::Delete { path } => {
                            if jail.resolve_in_workspace(Path::new(&path)).is_err() {
                                return true;
                            }
                        }
                        Hunk::Update {
                            path, move_path, ..
                        } => {
                            if jail.resolve_in_workspace(Path::new(&path)).is_err() {
                                return true;
                            }
                            if let Some(dest) = move_path {
                                if jail.resolve_in_workspace(Path::new(&dest)).is_err() {
                                    return true;
                                }
                            }
                        }
                    }
                }
                return false;
            }
        }
    }

    if !matches!(
        tool_name,
        "read_file" | "write_file" | "apply_patch" | "multi_edit" | "list_dir" | "git_diff"
    ) {
        return false;
    }
    let Some(path_str) = args.get("path").and_then(Value::as_str) else {
        return false;
    };
    if matches!(tool_name, "list_dir" | "git_diff")
        && (path_str.trim().is_empty() || path_str.trim() == ".")
    {
        return false;
    }
    jail.resolve_in_workspace(Path::new(path_str)).is_err()
}

/// On a glob miss, suggests close file names through the gated ZCode fuzzy workspace file ranker,
/// so the agent can recover from a misspelled path instead of guessing again.
fn glob_miss_message(workspace_root: &Path, pattern: &str) -> String {
    const NO_MATCH: &str = "No matching files found.";
    let last_segment = pattern.rsplit('/').next().unwrap_or(pattern);
    let query: String = last_segment
        .chars()
        .filter(|c| !matches!(c, '*' | '?' | '[' | ']' | '{' | '}' | '!'))
        .collect();
    let query = query.trim_matches('.');
    if query.is_empty() {
        return NO_MATCH.into();
    }
    let all_files = glob_files(workspace_root, "**/*", 5_000).unwrap_or_default();
    let ranked = gated_rank_workspace_files(&all_files, query, 10).unwrap_or_default();
    let names: Vec<&str> = ranked
        .iter()
        .filter_map(|v| v["relativePath"].as_str())
        .collect();
    if names.is_empty() {
        NO_MATCH.into()
    } else {
        format!("{NO_MATCH} Closest files:\n{}", names.join("\n"))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod glob_miss_tests {
    use super::glob_miss_message;

    #[test]
    fn glob_miss_suggests_close_files_and_stays_plain_without_a_query() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src/agent")).unwrap();
        std::fs::write(dir.path().join("src/agent/session.rs"), "").unwrap();
        std::fs::write(dir.path().join("README.md"), "").unwrap();

        let msg = glob_miss_message(dir.path(), "**/sess*.rs");
        assert!(msg.starts_with("No matching files found. Closest files:"), "{msg}");
        assert!(msg.contains("src/agent/session.rs"), "{msg}");

        assert_eq!(glob_miss_message(dir.path(), "**/*"), "No matching files found.");
    }
}
