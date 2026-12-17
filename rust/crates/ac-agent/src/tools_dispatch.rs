//! Tool orchestration integrating `WorkspaceJail`, `ApprovalPolicy` (async oneshot waiter),
//! shadow `CheckpointStore`, `repeat-tool-reminder` (`[3,5,8]`), `PluginHookEngine`,
//! `ac-ported-economizer`, `ac-ported-opencode::{patch,tool_input_repair,form_engine,revert_plan}`,
//! `ac-ported-deepseek::{repeat_guard,fs_observation,replay_theater,blast_radius}`,
//! `ac-ported-zcode::gated::{tool_search,plan_mode_policy,webfetch_guard}`,
//! `ac-ported-kirocrew::{mcp_problems,raster}`, `ac-tools`, `ac-mcp`, and `ac-sandbox`.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ac_backend::{CommandSpec, ExecutionBackend, LineRange, ProcessLimits};
use ac_mcp::McpClientManager;
use ac_ported_deepseek::repeat_guard::{
    canonicalize_tool_arguments, RepeatToolGuard, RepeatToolGuardConfig,
};
use ac_ported_economizer::{
    approx_tokens, EnvFactsDistiller, EnvelopeTracker, GuardAction, LoopGuardLevel, SpiralState,
    ToolPruneConfig, ToolPruneState, TurnGuard,
};
use ac_ported_opencode::patch::{bom_join, derive_typed, Hunk};
use ac_protocol::v1::{
    session_event, ApprovalDecision, ApprovalRequested, ApprovalResolved, CheckpointCreated,
    FileDiffStat as ProtoFileDiffStat, QuestionPrompt, QuestionRequested,
    RiskLevel as ProtoRiskLevel, SessionEvent, SessionState, SessionStateChanged,
    ToolCallCompleted, ToolCallOutputDelta, ToolCallStarted,
};
use ac_providers::{CanonicalContentBlock, ToolSchema};
use ac_sandbox::{
    classify_blast_radius, contains_potential_secret, diagnose_runner_spawn_error,
    format_blast_radius_deny, format_escalation_notice, is_plan_artifact_path,
    matches_sandbox_denial_signature, neutralize_prompt_injection_markers, parse_permission_effect,
    redact_secrets, resolve_plan_mode_transition, sha256_hex, ApprovalPolicy, ApprovalRequirement,
    PermissionRule, RiskLevel as SandboxRiskLevel, SafetyOverride, SecurityEventLog, WorkspaceJail,
};
use ac_storage::{ApprovalRecord, CheckpointRecord, SessionTodoRecord, Storage, ToolAuditRecord};
use ac_tools::{
    apply_multi_edit, apply_search_replace, build_repo_map, builtin_tool_definitions,
    classify_connector_tool_risk, connector_tool_definitions_for_enabled,
    evaluate_connector_policy, execute_google_rest_tool, execute_microsoft_graph_tool,
    execute_social_api_tool, gated_classify_artifact, gated_language_for_path,
    gated_parse_apply_patch, gated_rank_workspace_files, git_diff, git_diff_args, git_status,
    git_status_args, git_worktree_create, git_worktree_create_remote, git_worktree_remove,
    git_worktree_remove_remote, glob_files, glob_match_paths,
    grep_workspace, is_concurrency_safe_tool, list_workspace_tree, open_document_anchor, open_document_bytes,
    parse_git_status_porcelain_v2, redact_audit_args, retain_or_spill, run_lsp_operation,
    search_document_bytes, search_document_content, sha256_args_hex, tool_produces_untrusted_content, web_fetch,
    web_search, web_search_with_config, BackgroundJobInfo, CheckpointStore,
    ConnectorPolicyDecision, ConnectorRisk, DeviceBridge, DeviceBridgeError, JobRegistry,
    JobStatus, LspOperation, LspRequest, PreviewFeedbackStore, SearchReplaceEdit, TurnTaintTracker,
    WebFetchRequest, WebSearchConfig, WebSearchRequest, WorktreeCreateOptions, WorktreeRemovalGate,
    WorktreeRemoveOptions, DEFAULT_LSP_TIMEOUT_MS, DEFAULT_MAX_INLINE_CHARS,
};
use base64::Engine;
use chrono::Utc;
use futures::future::join_all;
use prost::Message;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{broadcast, oneshot};
use tokio_util::sync::CancellationToken;

use crate::remote_jobs::all_job_infos;
use uuid::Uuid;

use crate::crew::{list_change_card_kinds, CrewCoordinator};
use crate::memory::MemoryStore;
use crate::plugins::{HookContext, HookEvent, PluginHookEngine, UserCommandHook};
use crate::ported_engines;
use crate::skills::{load_skill_content_remote, load_skill_content_with_extra_dirs};
use crate::subagents::{
    ExploreSubagentConfig, SubagentRequest, SubagentRunner, MAX_SUBAGENT_DEPTH,
};
use crate::LlmClient;

pub const REPEAT_TOOL_REMINDER_THRESHOLDS: [u32; 3] = [3, 5, 8];
pub const DEFAULT_MAX_PARALLEL_TOOLS: usize = 6;
const LOOPGUARD_RESULT_SAFE_BYTES: usize = 20_000;

/// Structured response returned by `SessionHandle::ask_side_question` without touching the main
/// conversation timeline or history.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SideChatResponse {
    pub request_id: String,
    pub question: String,
    pub answer: String,
    pub error: Option<String>,
}

/// Companion high-level structured agent events streamed independently of `ac_protocol::v1::SessionEvent`
/// so side chat, live tool input previews, todo updates, rewind reports, and crash diagnostics are
/// exposed cleanly without mutating the protobuf wire contract.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEvent {
    SideChatDelta {
        request_id: String,
        question: String,
        text_chunk: String,
    },
    SideChatDone {
        request_id: String,
        question: String,
        full_text: String,
        error: Option<String>,
    },
    TodoUpdated {
        session_id: String,
        turn_id: String,
        items: Vec<TodoItem>,
    },
    ToolInputPreview {
        turn_id: String,
        call_id: String,
        tool_name: String,
        preview: Value,
        compact_summary: Value,
        complete: bool,
    },
    CrashDiagnostic {
        turn_id: String,
        source: String,
        diagnostic: Value,
    },
    SessionRewound {
        turn_id: String,
        checkpoint_id: Option<String>,
        files_restored: usize,
        messages_removed: usize,
        strategy: String,
    },
    EconomizerUpdated {
        session_id: String,
        effective_tokens: f64,
        saved_tokens: u64,
        active_microskills: usize,
        pruned_tools: usize,
    },
    ReplayTheaterUpdated {
        turn_id: String,
        step_index: usize,
        total_steps: usize,
        open: bool,
        current_file: Option<String>,
        diff_lines: Vec<Value>,
        hint: String,
    },
    TokenWeatherUpdated {
        session_id: String,
        turn_id: String,
        icon: String,
        word: String,
        color: String,
        percent: f64,
        tokens: u64,
        window: u64,
        sparkline: String,
        trend: Option<String>,
        headline: String,
    },
    ActionCardsDetected {
        session_id: String,
        turn_id: String,
        cards: Vec<Value>,
    },
    PlanReviewRequested {
        session_id: String,
        turn_id: String,
        title: String,
        plan_path: Option<String>,
        summary: String,
        content: String,
    },
    DeliverablesPresented {
        session_id: String,
        turn_id: String,
        title: String,
        summary: String,
        deliverables: Vec<Value>,
    },
    ToolCallTitled {
        turn_id: String,
        call_id: String,
        tool_name: String,
        title: String,
        kind: String,
        derived: bool,
    },
    ChangeCardProposed {
        session_id: String,
        turn_id: String,
        card_id: String,
        kind: String,
        preview: Value,
    },
    GenUiDirectivesDetected {
        session_id: String,
        turn_id: String,
        references: Vec<Value>,
    },
    SessionStatsUpdated {
        session_id: String,
        turn_id: String,
        stats: Value,
    },
    BackgroundJobsChanged {
        session_id: String,
        jobs: Vec<BackgroundJobInfo>,
    },
}

/// Recorded turn/message snapshot entry fed into `ac_ported_opencode::revert_plan`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevertTurnEntry {
    pub message_id: String,
    pub seq: usize,
    pub role: String,
    pub checkpoint_id: Option<String>,
    pub files: Vec<String>,
}

/// Active staged undo state enabling reversible Redo via `ac_ported_opencode::revert_plan::build_clear_restore`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveRevertRecord {
    pub message_id: String,
    pub original_snapshot: String,
    pub files: Vec<String>,
}

fn default_envelope_tracker() -> EnvelopeTracker {
    EnvelopeTracker::new(LoopGuardLevel::Default)
}

fn default_nudge_budget() -> u32 {
    2
}

#[derive(Debug, Serialize, Deserialize)]
struct EconomizerDiskState {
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

impl Default for EconomizerDiskState {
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

/// Answers to an `ask_user` form, one list per question; `None` means the user dismissed it.
pub type QuestionAnswers = Option<Vec<Vec<String>>>;
/// Live OAuth access-token resolver injected by the Android JNI bridge (connector name -> token).
pub type ConnectorTokenResolver = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// Thread-safe async interaction broker bridging `SessionActor` pauses and the client RPCs
/// `ApprovalRespond` (tool approvals) and `QuestionAnswer` (`ask_user` forms).
#[derive(Clone, Default)]
pub struct ApprovalBroker {
    pending: Arc<Mutex<HashMap<String, oneshot::Sender<ApprovalDecision>>>>,
    questions: Arc<Mutex<HashMap<String, oneshot::Sender<QuestionAnswers>>>>,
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

    pub fn register_question(&self, request_id: String) -> oneshot::Receiver<QuestionAnswers> {
        let (tx, rx) = oneshot::channel();
        if let Ok(mut guard) = self.questions.lock() {
            guard.insert(request_id, tx);
        }
        rx
    }

    /// Delivers the user's answers; returns `false` when no question with this id is pending.
    pub fn answer_question(&self, request_id: &str, answers: QuestionAnswers) -> bool {
        let sender = self
            .questions
            .lock()
            .ok()
            .and_then(|mut g| g.remove(request_id));
        sender.is_some_and(|tx| tx.send(answers).is_ok())
    }

    pub fn cancel_question(&self, request_id: &str) {
        if let Ok(mut guard) = self.questions.lock() {
            guard.remove(request_id);
        }
    }
}

const MAX_QUESTIONS: usize = 4;
const MAX_OPTIONS: usize = 6;

/// Validates model-supplied `ask_user` input at the trust boundary: 1-4 questions with text,
/// at most 6 non-empty options each, and every string length-capped.
pub fn parse_ask_user_questions(args: &Value) -> Result<Vec<QuestionPrompt>, String> {
    let items = args
        .get("questions")
        .and_then(Value::as_array)
        .ok_or("missing required array 'questions'")?;
    if items.is_empty() || items.len() > MAX_QUESTIONS {
        return Err(format!("'questions' must hold 1-{MAX_QUESTIONS} entries"));
    }
    let clip = |v: Option<&Value>, max: usize| -> String {
        v.and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .chars()
            .take(max)
            .collect()
    };
    items
        .iter()
        .enumerate()
        .map(|(i, q)| {
            let question = clip(q.get("question"), 500);
            if question.is_empty() {
                return Err(format!("question #{i} has no text"));
            }
            let options: Vec<String> = q
                .get("options")
                .and_then(Value::as_array)
                .map(|opts| {
                    opts.iter()
                        .map(|o| clip(Some(o), 120))
                        .filter(|o| !o.is_empty())
                        .take(MAX_OPTIONS)
                        .collect()
                })
                .unwrap_or_default();
            Ok(QuestionPrompt {
                question,
                header: clip(q.get("header"), 24),
                options,
                multiple: q.get("multiple").and_then(Value::as_bool).unwrap_or(false),
            })
        })
        .collect()
}

/// Renders the user's answers as the tool result the model reads next.
pub fn format_question_answers(questions: &[QuestionPrompt], answers: &[Vec<String>]) -> String {
    let pairs: Vec<String> = questions
        .iter()
        .enumerate()
        .map(|(i, q)| {
            let answer = answers
                .get(i)
                .filter(|a| !a.is_empty())
                .map(|a| a.join(", "))
                .unwrap_or_else(|| "Unanswered".to_string());
            format!("\"{}\" = \"{}\"", q.question, answer)
        })
        .collect();
    format!(
        "User answered: {}. Continue with these answers in mind.",
        pairs.join("; ")
    )
}

/// Tracks repeated identical `(tool_name, args)` calls backed by DeepSeek's gated
/// `RepeatToolGuard` (deep key-sorted JSON canonicalization + `[3, 5, 8]` reminders).
#[derive(Debug, Clone)]
pub struct RepeatToolTracker {
    guard: RepeatToolGuard,
    counts: HashMap<(String, String), u32>,
}

impl Default for RepeatToolTracker {
    fn default() -> Self {
        let guard = RepeatToolGuard::new(RepeatToolGuardConfig {
            thresholds: REPEAT_TOOL_REMINDER_THRESHOLDS.to_vec(),
            ..RepeatToolGuardConfig::default()
        })
        .unwrap_or_else(|_| unreachable!("default repeat guard thresholds are always valid"));
        Self {
            guard,
            counts: HashMap::new(),
        }
    }
}

impl RepeatToolTracker {
    pub fn record(&mut self, tool_name: &str, args_canonical: &str) -> Option<String> {
        let parsed: Value = serde_json::from_str(args_canonical)
            .unwrap_or_else(|_| Value::String(args_canonical.trim().to_string()));
        self.record_value(tool_name, &parsed, false)
    }

    pub fn record_value(
        &mut self,
        tool_name: &str,
        args: &Value,
        is_error: bool,
    ) -> Option<String> {
        let canon = canonicalize_tool_arguments(args);
        let key = (tool_name.to_string(), canon);
        let entry = self.counts.entry(key).or_insert(0);
        *entry = entry.saturating_add(1);

        self.guard.observe(tool_name, args, is_error).map(|rem| {
            format!(
                "\n<repeat_tool_reminder count=\"{}\" tool=\"{}\">{}</repeat_tool_reminder>",
                rem.consecutive_calls, rem.tool_name, rem.text
            )
        })
    }

    pub fn count(&self, tool_name: &str, args_canonical: &str) -> u32 {
        let parsed: Value = serde_json::from_str(args_canonical)
            .unwrap_or_else(|_| Value::String(args_canonical.trim().to_string()));
        let canon = canonicalize_tool_arguments(&parsed);
        self.counts
            .get(&(tool_name.to_string(), canon))
            .copied()
            .unwrap_or(0)
    }

    pub fn reset(&mut self) {
        self.guard.reset();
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
    pub fn emit(
        &self,
        turn_id: &str,
        event_kind: &str,
        detail: session_event::Detail,
    ) -> SessionEvent {
        if let session_event::Detail::UserPrompt(ref u) = detail {
            let _ = self.storage.index_session_event_text(
                &self.session_id,
                turn_id,
                event_kind,
                &u.text,
            );
        }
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
        let _ = self
            .storage
            .update_session_state(&self.session_id, state_str);
        self.emit(
            turn_id,
            "state_changed",
            session_event::Detail::StateChanged(SessionStateChanged {
                state: state as i32,
            }),
        )
    }
}

fn default_todo_priority() -> String {
    "medium".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodoItem {
    pub id: String,
    pub content: String,
    pub status: String,
    #[serde(default = "default_todo_priority")]
    pub priority: String,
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
    pub current_cwd: PathBuf,
    pub jail: WorkspaceJail,
    pub policy: ApprovalPolicy,
    pub full_access_mode: bool,
    pub permission_read_only: bool,
    pub active_mode: String,
    pub backend: Arc<dyn ExecutionBackend>,
    pub checkpoint_store: Arc<CheckpointStore>,
    pub job_registry: JobRegistry,
    /// P2-03: background jobs running on a remote workspace host (never in `job_registry`).
    pub remote_jobs: crate::remote_jobs::RemoteJobTable,
    pub approval_broker: ApprovalBroker,
    pub preview_store: PreviewFeedbackStore,
    pub screenshot_requester: Option<Arc<dyn PreviewScreenshotRequester>>,
    pub memory_store: MemoryStore,
    pub mcp_manager: Option<Arc<McpClientManager>>,
    pub sel: Option<Arc<Mutex<SecurityEventLog>>>,
    pub emitter: EventEmitter,
    pub agent_tx: Option<broadcast::Sender<AgentEvent>>,
    pub plugins: PluginHookEngine,
    pub activated_skills: BTreeMap<String, String>,
    pub extra_skill_dirs: Vec<PathBuf>,
    pub disabled_skills: BTreeSet<String>,
    pub extra_agent_dirs: Vec<PathBuf>,
    pub disabled_subagents: BTreeSet<String>,
    pub subagent_model_overrides: BTreeMap<String, String>,
    pub subagent_cancels: Arc<Mutex<HashMap<String, CancellationToken>>>,
    pub user_hooks_enabled: bool,
    pub user_command_hooks: Vec<UserCommandHook>,
    pub subagent_depth: usize,
    pub repeat_tracker: RepeatToolTracker,
    pub turn_guard: TurnGuard,
    pub envelope_tracker: EnvelopeTracker,
    pub tool_prune: ToolPruneState,
    pub tool_prune_cfg: ToolPruneConfig,
    pub env_distiller: EnvFactsDistiller,
    pub gated_facts: BTreeMap<String, Value>,
    pub used_tools_in_session: BTreeSet<String>,
    pub todos: Vec<TodoItem>,
    pub active_turn_checkpoint: Option<String>,
    pub spill_dir: PathBuf,
    pub turn_step_counter: u32,
    pub last_edit_step: u32,
    pub last_verify_step: u32,
    pub last_verify_failed: bool,
    pub turn_had_fatal_error: bool,
    pub turn_aborted: bool,
    pub turn_nudges_emitted: u64,
    pub strict_read_before_edit: bool,
    pub fs_observations: Arc<Mutex<HashMap<String, Value>>>,
    pub replay_events: Vec<Value>,
    pub hydrated_tools: Arc<Mutex<BTreeSet<String>>>,
    pub deferred_tool_catalog: Arc<Mutex<Vec<ToolSchema>>>,
    pub revert_journal: Vec<RevertTurnEntry>,
    pub active_revert: Option<ActiveRevertRecord>,
    pub web_search_config: Option<WebSearchConfig>,
    pub crew: CrewCoordinator,
    pub safety_override: SafetyOverride,
    pub worktree_gate: WorktreeRemovalGate,
    pub active_worktree: Option<PathBuf>,
    pub pre_worktree_cwd: Option<PathBuf>,
    pub device_bridge: Option<Arc<dyn DeviceBridge>>,
    pub connector_token_resolver: Option<ConnectorTokenResolver>,
    pub taint_tracker: TurnTaintTracker,
    pub session_approved_connector_writes: BTreeSet<String>,
    forbidden_roots: Vec<PathBuf>,
    llm_for_subagents: Option<Arc<dyn LlmClient>>,
    subagent_cfg: Option<ExploreSubagentConfig>,
    economizer_state_path: PathBuf,
    economizer_transcript_path: PathBuf,
    microskills_root: PathBuf,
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
        let economizer_transcript_path = workspace_root
            .join(".androidcode")
            .join("economizer_transcripts")
            .join(format!("{}.jsonl", emitter.session_id));
        let microskills_root = workspace_root.join(".androidcode").join("microskills");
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
        let envelope_tracker = persisted.envelope_tracker;
        let gated_facts = persisted.gated_facts;
        let nudge_budget = persisted.nudge_budget.max(1);

        let hydrated_todos: Vec<TodoItem> = emitter
            .storage
            .list_session_todos(&emitter.session_id)
            .unwrap_or_default()
            .into_iter()
            .map(|r| TodoItem {
                id: r.todo_id,
                content: r.content,
                status: r.status,
                priority: r.priority,
            })
            .collect();

        let user_plugins_root = std::env::var_os("ANDROIDCODE_HOME").map(PathBuf::from);
        let plugins = PluginHookEngine::discover(&workspace_root, user_plugins_root.as_deref());
        let active_mode = if policy.read_only_mode {
            "explore".to_string()
        } else {
            "build".to_string()
        };

        let initial_permission_ro = policy.read_only_mode;
        let current_cwd = jail.workspace_root().to_path_buf();
        let crew = CrewCoordinator::new(Some(&workspace_root));
        Ok(Self {
            workspace_id,
            workspace_root,
            current_cwd,
            jail,
            policy,
            full_access_mode: false,
            permission_read_only: initial_permission_ro,
            active_mode,
            backend,
            checkpoint_store,
            job_registry: JobRegistry::new(),
            remote_jobs: crate::remote_jobs::RemoteJobTable::default(),
            approval_broker,
            preview_store,
            screenshot_requester: None,
            memory_store,
            mcp_manager,
            sel,
            emitter,
            agent_tx: None,
            plugins,
            activated_skills: BTreeMap::new(),
            extra_skill_dirs: Vec::new(),
            disabled_skills: BTreeSet::new(),
            extra_agent_dirs: Vec::new(),
            disabled_subagents: BTreeSet::new(),
            subagent_model_overrides: BTreeMap::new(),
            subagent_cancels: Arc::new(Mutex::new(HashMap::new())),
            user_hooks_enabled: true,
            user_command_hooks: Vec::new(),
            subagent_depth: 0,
            repeat_tracker: RepeatToolTracker::default(),
            turn_guard: TurnGuard::new(nudge_budget),
            envelope_tracker,
            tool_prune,
            tool_prune_cfg,
            env_distiller,
            gated_facts,
            used_tools_in_session: BTreeSet::new(),
            todos: hydrated_todos,
            active_turn_checkpoint: None,
            spill_dir,
            turn_step_counter: 0,
            last_edit_step: 0,
            last_verify_step: 0,
            last_verify_failed: false,
            turn_had_fatal_error: false,
            turn_aborted: false,
            turn_nudges_emitted: 0,
            strict_read_before_edit: false,
            fs_observations: Arc::new(Mutex::new(HashMap::new())),
            replay_events: Vec::new(),
            hydrated_tools: Arc::new(Mutex::new(BTreeSet::new())),
            deferred_tool_catalog: Arc::new(Mutex::new(Vec::new())),
            revert_journal: Vec::new(),
            active_revert: None,
            web_search_config: None,
            crew,
            safety_override: SafetyOverride::new(),
            worktree_gate: WorktreeRemovalGate::default(),
            active_worktree: None,
            pre_worktree_cwd: None,
            device_bridge: None,
            connector_token_resolver: None,
            taint_tracker: TurnTaintTracker::new(),
            session_approved_connector_writes: BTreeSet::new(),
            forbidden_roots,
            llm_for_subagents: None,
            subagent_cfg: None,
            economizer_state_path,
            economizer_transcript_path,
            microskills_root,
        })
    }

    /// Attaches Android JNI `DeviceBridge` and live OAuth token resolver for App Connectors.
    pub fn with_connector_bridges(
        mut self,
        device_bridge: Option<Arc<dyn DeviceBridge>>,
        connector_token_resolver: Option<ConnectorTokenResolver>,
    ) -> Self {
        self.device_bridge = device_bridge;
        self.connector_token_resolver = connector_token_resolver;
        self
    }

    /// Registers additional deferred extended tools searchable and hydratable via `tool_search`.
    pub fn register_deferred_tools(&self, tools: Vec<ToolSchema>) {
        if let Ok(mut guard) = self.deferred_tool_catalog.lock() {
            for t in tools {
                if !guard.iter().any(|existing| existing.name == t.name) {
                    guard.push(t);
                }
            }
        }
    }

    /// Attaches an explicit `WebSearchConfig` override for BYOK `web_search` calls.
    pub fn with_web_search_config(mut self, cfg: WebSearchConfig) -> Self {
        self.web_search_config = Some(cfg);
        self
    }

    /// Records a turn/message entry into the revert journal for `ac_ported_opencode::revert_plan`.
    pub fn record_revert_entry(
        &mut self,
        message_id: String,
        role: &str,
        checkpoint_id: Option<String>,
        files: Vec<String>,
    ) {
        let seq = self.revert_journal.len() + 1;
        self.revert_journal.push(RevertTurnEntry {
            message_id,
            seq,
            role: role.to_string(),
            checkpoint_id,
            files,
        });
    }

    pub fn with_agent_events(mut self, agent_tx: broadcast::Sender<AgentEvent>) -> Self {
        self.agent_tx = Some(agent_tx);
        self
    }

    pub fn with_skill_overrides(
        mut self,
        extra_skill_dirs: Vec<PathBuf>,
        disabled_skills: BTreeSet<String>,
    ) -> Self {
        self.extra_skill_dirs = extra_skill_dirs;
        self.disabled_skills = disabled_skills;
        self
    }

    pub fn with_runtime_overrides(
        mut self,
        extra_agent_dirs: Vec<PathBuf>,
        disabled_subagents: BTreeSet<String>,
        subagent_model_overrides: BTreeMap<String, String>,
        user_hooks_enabled: bool,
        user_command_hooks: Vec<UserCommandHook>,
    ) -> Self {
        self.extra_agent_dirs = extra_agent_dirs;
        self.disabled_subagents = disabled_subagents;
        self.subagent_model_overrides = subagent_model_overrides;
        self.user_hooks_enabled = user_hooks_enabled;
        self.user_command_hooks = user_command_hooks;
        self
    }

    fn emit_background_jobs_changed(&self) {
        self.emit_agent_event(AgentEvent::BackgroundJobsChanged {
            session_id: self.emitter.session_id.clone(),
            jobs: all_job_infos(&self.job_registry, &self.remote_jobs),
        });
    }

    /// P2-03: runs a short control script on the workspace host through the backend.
    async fn remote_exec_script(
        &self,
        script: &str,
        cancel: CancellationToken,
    ) -> Result<ac_backend::CommandOutput, String> {
        let (program, args) = self.shell_invocation(script, false);
        let spec = CommandSpec {
            program,
            args,
            cwd: self.current_cwd.clone(),
            extra_env: BTreeMap::new(),
            timeout: Duration::from_secs(30),
            limits: ProcessLimits::default(),
        };
        self.backend
            .exec_command(spec, cancel)
            .await
            .map_err(|e| e.to_string())
    }

    /// P2-03 (I-5): `shell_exec run_in_background` on a remote workspace starts the job on the
    /// remote host (see `remote_jobs`), never through the local `JobRegistry`.
    async fn remote_job_start(
        &self,
        command: &str,
        workdir_rel: Option<&str>,
        cancel: CancellationToken,
    ) -> (String, bool, i32) {
        let job_id = crate::remote_jobs::new_job_id();
        let script = crate::remote_jobs::start_script(&job_id, workdir_rel, command);
        match self.remote_exec_script(&script, cancel).await {
            Ok(out) if out.exit_code == 0 => {
                let cwd = workdir_rel
                    .filter(|s| !s.is_empty())
                    .unwrap_or(".")
                    .to_string();
                self.remote_jobs
                    .insert(crate::remote_jobs::RemoteJobEntry::new(
                        job_id.clone(),
                        command.to_string(),
                        cwd.clone(),
                    ));
                self.emit_background_jobs_changed();
                self.spawn_remote_job_watcher(job_id.clone());
                (
                    format!(
                        "Started background job {job_id} on the remote host (status=running, cwd={cwd}). Poll with job_output(job_id=\"{job_id}\") or stop with job_kill."
                    ),
                    false,
                    0,
                )
            }
            Ok(out) => (
                format!(
                    "shell_exec background spawn failed on the remote host (exit {}): {}",
                    out.exit_code,
                    out.stderr.trim()
                ),
                true,
                1,
            ),
            Err(e) => (format!("shell_exec background spawn failed: {e}"), true, 1),
        }
    }

    /// Returns the known remote job or a `not found` error; ids are validated first (I-6).
    fn known_remote_job(&self, job_id: &str) -> Result<(), String> {
        if crate::remote_jobs::is_valid_job_id(job_id) && self.remote_jobs.get(job_id).is_some() {
            Ok(())
        } else {
            Err(format!("background job '{job_id}' not found"))
        }
    }

    async fn remote_job_kill(&self, job_id: &str) -> Result<BackgroundJobInfo, String> {
        self.known_remote_job(job_id)?;
        let fs = self.active_workspace_fs();
        let entry = crate::remote_jobs::refresh(fs.as_ref(), &self.remote_jobs, job_id)
            .await
            .ok_or_else(|| format!("background job '{job_id}' not found"))?;
        if entry.status != JobStatus::Running {
            return Ok(entry.info());
        }
        let out = self
            .remote_exec_script(
                &crate::remote_jobs::kill_script(job_id),
                CancellationToken::new(),
            )
            .await?;
        if out.exit_code != 0 {
            return Err(format!(
                "remote kill failed (exit {}): {}",
                out.exit_code,
                out.stderr.trim()
            ));
        }
        let updated = if out.stdout.contains("already_exited") {
            crate::remote_jobs::refresh(fs.as_ref(), &self.remote_jobs, job_id).await
        } else {
            self.remote_jobs.update(job_id, |e| {
                e.finish(
                    JobStatus::Killed,
                    Some(crate::remote_jobs::KILLED_EXIT_CODE),
                )
            })
        };
        updated
            .map(|e| e.info())
            .ok_or_else(|| format!("background job '{job_id}' not found"))
    }

    /// Kills every running remote job of this session; returns how many were terminated.
    pub async fn kill_all_remote_jobs(&self) -> usize {
        let mut killed = 0usize;
        for job_id in self.remote_jobs.running_ids() {
            if matches!(self.remote_job_kill(&job_id).await, Ok(info) if info.status == JobStatus::Killed)
            {
                killed += 1;
            }
        }
        if killed > 0 {
            self.emit_background_jobs_changed();
        }
        killed
    }

    fn spawn_remote_job_watcher(&self, job_id: String) {
        let Some(tx) = self.agent_tx.clone() else {
            return;
        };
        let fs = self.active_workspace_fs();
        let table = self.remote_jobs.clone();
        let registry = self.job_registry.clone();
        let session_id = self.emitter.session_id.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                if tx.receiver_count() == 0 {
                    break;
                }
                let still_running =
                    match crate::remote_jobs::refresh(fs.as_ref(), &table, &job_id).await {
                        Some(e) => e.status == JobStatus::Running,
                        None => false,
                    };
                if !still_running {
                    let jobs = all_job_infos(&registry, &table);
                    let _ = tx.send(AgentEvent::BackgroundJobsChanged { session_id, jobs });
                    break;
                }
            }
        });
    }

    fn spawn_background_job_watcher(&self, job_id: String) {
        let Some(tx) = self.agent_tx.clone() else {
            return;
        };
        let registry = self.job_registry.clone();
        let session_id = self.emitter.session_id.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(500)).await;
                let jobs = registry.list_jobs();
                let still_running = jobs
                    .iter()
                    .find(|j| j.job_id == job_id)
                    .map(|j| j.status == JobStatus::Running)
                    .unwrap_or(false);
                if !still_running {
                    let _ = tx.send(AgentEvent::BackgroundJobsChanged { session_id, jobs });
                    break;
                }
            }
        });
    }

    async fn run_delegate_subagent(
        &self,
        turn_id: &str,
        call_id: &str,
        args: &Value,
        cancel: CancellationToken,
    ) -> (String, bool, i32) {
        let role = args
            .get("role")
            .or_else(|| args.get("subagent_type"))
            .or_else(|| args.get("agent_type"))
            .and_then(Value::as_str);
        let Some(role) = role else {
            return ("missing required argument 'role'".into(), true, 1);
        };
        let task = args
            .get("task")
            .or_else(|| args.get("prompt"))
            .and_then(Value::as_str);
        let Some(task) = task else {
            return ("missing required argument 'task'".into(), true, 1);
        };
        let description = args
            .get("description")
            .or_else(|| args.get("title"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let role_lower = role.trim().to_ascii_lowercase();
        if self.disabled_subagents.contains(&role_lower) {
            return (
                format!("Subagent '{role}' is currently disabled in Settings -> Subagents."),
                true,
                1,
            );
        }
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
        let mut all_agent_dirs = self.plugins.plugin_agent_dirs();
        for dir in &self.extra_agent_dirs {
            if !all_agent_dirs.iter().any(|existing| existing == dir) {
                all_agent_dirs.push(dir.clone());
            }
        }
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
        .with_extra_agent_dirs(all_agent_dirs)
        .with_cancel_registry(Arc::clone(&self.subagent_cancels));

        let model_override = self
            .subagent_model_overrides
            .get(&role_lower)
            .or_else(|| self.subagent_model_overrides.get(role.trim()))
            .cloned();
        let req = SubagentRequest {
            role: role.to_string(),
            task: task.to_string(),
            max_steps,
            model_override,
        };
        match Box::pin(runner.run_with_context(
            turn_id,
            Some(call_id),
            description,
            &req,
            cfg,
            cancel,
        ))
        .await
        {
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

    /// Evaluates enabled user-configured shell/process hooks (`Settings -> Hooks`) for the given
    /// lifecycle event. Exit code 2 denies/blocks the action; exit code 0 injects trimmed stdout
    /// as `<hook_context>` (redacted and bounded); other errors are audited fail-open.
    #[allow(clippy::too_many_arguments)]
    pub async fn evaluate_user_command_hooks(
        &self,
        event: HookEvent,
        tool_name: Option<&str>,
        tool_args: Option<&str>,
        tool_output: Option<&str>,
        prompt_text: Option<&str>,
        is_error: bool,
        cancel: CancellationToken,
    ) -> (bool, Option<String>, Option<String>, Vec<String>) {
        if !self.user_hooks_enabled || self.user_command_hooks.is_empty() {
            return (true, None, None, Vec::new());
        }
        let mut injected = Vec::new();
        for hook in &self.user_command_hooks {
            if !hook.matches(event, tool_name, is_error) {
                continue;
            }
            let mut env = BTreeMap::new();
            env.insert(
                "ANDROIDCODE_HOOK_EVENT".to_string(),
                event.as_str().to_string(),
            );
            env.insert(
                "ANDROIDCODE_WORKSPACE".to_string(),
                self.workspace_root.to_string_lossy().to_string(),
            );
            if let Some(t) = tool_name {
                env.insert("ANDROIDCODE_TOOL_NAME".to_string(), t.to_string());
            }
            if let Some(a) = tool_args {
                env.insert(
                    "ANDROIDCODE_TOOL_ARGS".to_string(),
                    a.chars().take(4096).collect(),
                );
            }
            if let Some(o) = tool_output {
                env.insert(
                    "ANDROIDCODE_TOOL_OUTPUT".to_string(),
                    o.chars().take(4096).collect(),
                );
            }
            if let Some(p) = prompt_text {
                env.insert(
                    "ANDROIDCODE_PROMPT".to_string(),
                    p.chars().take(4096).collect(),
                );
            }

            let (program, args) = if hook.hook_type == "process" {
                (hook.command.clone(), hook.args.clone())
            } else {
                self.shell_invocation(&hook.command, false)
            };

            let spec = CommandSpec {
                program,
                args,
                cwd: self.current_cwd.clone(),
                extra_env: env,
                timeout: Duration::from_secs(hook.timeout_secs.clamp(1, 15)),
                limits: ProcessLimits::default(),
            };
            match self.backend.exec_command(spec, cancel.clone()).await {
                Ok(out) => {
                    if out.exit_code == 2 {
                        let reason_raw = if !out.stderr.trim().is_empty() {
                            out.stderr.trim().to_string()
                        } else if !out.stdout.trim().is_empty() {
                            out.stdout.trim().to_string()
                        } else {
                            format!("Blocked by user hook '{}'", hook.id)
                        };
                        let safe_reason = redact_secrets(&reason_raw);
                        self.log_sel("user_hook_denied", &hook.id, &safe_reason, "denied");
                        return (false, Some(hook.id.clone()), Some(safe_reason), injected);
                    } else if out.exit_code == 0 {
                        let trimmed = out.stdout.trim();
                        if !trimmed.is_empty() {
                            let safe = neutralize_prompt_injection_markers(&redact_secrets(
                                &trimmed.chars().take(4000).collect::<String>(),
                            ));
                            self.log_sel("user_hook_ok", &hook.id, &safe, "allowed");
                            injected.push(safe);
                        } else {
                            self.log_sel("user_hook_ok", &hook.id, event.as_str(), "allowed");
                        }
                    } else {
                        let detail = format!(
                            "exit={} stderr={}",
                            out.exit_code,
                            out.stderr.trim().chars().take(240).collect::<String>()
                        );
                        self.log_sel("user_hook_nonblocking_error", &hook.id, &detail, "warning");
                    }
                }
                Err(e) => {
                    self.log_sel("user_hook_exec_error", &hook.id, &e.to_string(), "warning");
                }
            }
        }
        (true, None, None, injected)
    }

    pub fn emit_agent_event(&self, ev: AgentEvent) {
        if let Some(ref tx) = self.agent_tx {
            let _ = tx.send(ev);
        }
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

    pub fn permission_mode_label(&self) -> &'static str {
        if self.policy.read_only_mode {
            "readonly"
        } else if self.full_access_mode {
            "full"
        } else if self.policy.session_auto_approve_shell {
            "session"
        } else {
            "ask"
        }
    }

    /// Atomically persists `ToolPruneState`, `EnvFactsDistiller`, `EnvelopeTracker`, and gated
    /// MicroSkills facts via temp-file + rename so interrupted writes never corrupt state.
    pub fn persist_economizer_state(&self) {
        if let Some(parent) = self.economizer_state_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let disk = EconomizerDiskState {
            tool_prune: self.tool_prune.clone(),
            env_distiller: self.env_distiller.clone(),
            envelope_tracker: self.envelope_tracker.clone(),
            gated_facts: self.gated_facts.clone(),
            nudge_budget: self.turn_guard.nudge_budget,
        };
        if let Ok(bytes) = serde_json::to_vec_pretty(&disk) {
            let tmp_path = self.economizer_state_path.with_extension("json.tmp");
            if std::fs::write(&tmp_path, &bytes).is_ok() {
                if self.economizer_state_path.exists() {
                    let _ = std::fs::remove_file(&self.economizer_state_path);
                }
                if std::fs::rename(&tmp_path, &self.economizer_state_path).is_err() {
                    let _ = std::fs::write(&self.economizer_state_path, &bytes);
                    let _ = std::fs::remove_file(&tmp_path);
                }
            }
        }
        self.sync_microskills_manual_state();
    }

    fn microskills_repo_file_path(&self) -> PathBuf {
        let filename = ac_ported_economizer::gated::core::repo_filename(Value::String(
            self.workspace_id.clone(),
        ))
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| format!("{}.json", self.workspace_id.replace(['/', '\\'], "__")));
        self.microskills_root.join("manual_state").join(filename)
    }

    fn sync_microskills_manual_state(&self) {
        let path = self.microskills_repo_file_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let mut facts_map = serde_json::Map::new();
        for (id, fact) in &self.env_distiller.facts {
            let state_str = match fact.life.state {
                ac_ported_economizer::FactState::Candidate => "CANDIDATE",
                ac_ported_economizer::FactState::Active => "ACTIVE",
                ac_ported_economizer::FactState::Retired => "RETIRED",
            };
            facts_map.insert(
                id.clone(),
                json!({
                    "spec": {
                        "id": id,
                        "claim": fact.claim,
                        "injection": fact.claim,
                        "detector": { "scope": fact.family, "confirm": fact.claim }
                    },
                    "life": {
                        "key": id,
                        "high": fact.life.high_stakes,
                        "drift": false,
                        "state": state_str,
                        "confirms": fact.life.confirms,
                        "contradicts": fact.life.contradicts,
                        "fire_num": fact.life.fire_num,
                        "fire_den": fact.life.fire_den,
                        "promoted_at": if state_str == "ACTIVE" { json!(self.env_distiller.now) } else { Value::Null },
                        "retired_at": if state_str == "RETIRED" { json!(self.env_distiller.now) } else { Value::Null }
                    }
                }),
            );
        }
        let mut forgotten_map = serde_json::Map::new();
        for fid in &self.env_distiller.forgotten {
            forgotten_map.insert(
                fid.clone(),
                json!({
                    "claim": fid,
                    "evidence": []
                }),
            );
        }
        let doc = json!({
            "repo": self.workspace_id,
            "now": self.env_distiller.now,
            "opt_tokens": 0.0,
            "last_propose": 0,
            "extractors": {},
            "facts": Value::Object(facts_map),
            "forgotten": Value::Object(forgotten_map),
            "window": [],
            "raw_cmds": []
        });
        if let Ok(bytes) = serde_json::to_vec_pretty(&doc) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, &bytes).is_ok() {
                if path.exists() {
                    let _ = std::fs::remove_file(&path);
                }
                if std::fs::rename(&tmp, &path).is_err() {
                    let _ = std::fs::write(&path, &bytes);
                    let _ = std::fs::remove_file(&tmp);
                }
            }
        }
    }

    fn append_economizer_transcript_line(&self, item: Value) {
        if let Some(parent) = self.economizer_transcript_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.economizer_transcript_path)
        {
            if let Ok(line) = serde_json::to_string(&item) {
                let _ = writeln!(file, "{line}");
            }
        }
    }

    /// Runs TokenEconomizer's gated MicroSkills pipeline (`observe_task` + `fold`) over the
    /// recorded session trajectory instead of hardcoded string checks.
    fn observe_and_fold_microskills(&mut self) {
        let Ok(observed) =
            ported_engines::gated_microskills_observe_task(&self.economizer_transcript_path)
        else {
            return;
        };
        let edited_files: Vec<String> = observed
            .get("edited")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let Some(obs_arr) = observed.get("obs").and_then(Value::as_array) else {
            return;
        };
        let Some(last_obs) = obs_arr.last() else {
            return;
        };
        let Some(attrs) = last_obs.get("attrs").and_then(Value::as_object) else {
            return;
        };
        let intent = attrs.get("intent").and_then(Value::as_str).unwrap_or("");
        let form = attrs
            .get("form")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let head = attrs
            .get("head")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let outcome = attrs.get("outcome").and_then(Value::as_str);
        let not_found = attrs
            .get("not_found")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if intent.is_empty() || (form.is_empty() && head.is_empty()) {
            return;
        }

        let worked = ac_ported_economizer::gated::microskills::form_worked(last_obs.clone())
            .ok()
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let failed = ac_ported_economizer::gated::microskills::form_failed(last_obs.clone())
            .ok()
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let (fact_id, family, claim, high_stakes, verdict) = if not_found && !head.is_empty() {
            (
                format!("absent_tool:{head}"),
                "absent_tool".to_string(),
                format!("`{head}` is not installed in this workspace environment."),
                true,
                Some("confirm"),
            )
        } else if !form.is_empty() && (worked || failed || outcome == Some("ran")) {
            let v = if failed {
                Some("contradict")
            } else if worked || outcome == Some("ran") {
                Some("confirm")
            } else {
                None
            };
            (
                format!("form_repair:{intent}:{form}"),
                "form_repair".to_string(),
                format!("`{form}` works for `{intent}` in this workspace."),
                false,
                v,
            )
        } else {
            return;
        };

        if self.env_distiller.forgotten.contains(&fact_id) {
            return;
        }
        let lint_pass =
            ac_ported_economizer::gated::microskills::lint_ok(Value::String(claim.clone()))
                .ok()
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
        if !lint_pass {
            return;
        }

        let now_tick = i64::from(self.env_distiller.now.saturating_add(1));
        let fact_entry = self.gated_facts.entry(fact_id.clone()).or_insert_with(|| {
            json!({
                "$object": "EnvFact",
                "attrs": {
                    "id": fact_id,
                    "family": family,
                    "claim": claim,
                    "params": {},
                    "life": {
                        "$object": "Lifecycle",
                        "attrs": {
                            "key": fact_id,
                            "high": high_stakes,
                            "drift": false,
                            "state": "CANDIDATE",
                            "confirms": [],
                            "contradicts": [],
                            "fire_num": 0,
                            "fire_den": 0,
                            "promoted_at": Value::Null,
                            "retired_at": Value::Null
                        }
                    }
                }
            })
        });

        let _ = ported_engines::gated_microskills_fold_fact(
            fact_entry,
            now_tick,
            verdict,
            true,
            true,
            &edited_files,
        );

        // Mirror gated fold decision into EnvFactsDistiller for bounded prompt rendering
        match verdict {
            Some("confirm") => {
                self.env_distiller.observe_confirmation(
                    &fact_id,
                    &family,
                    &claim,
                    if high_stakes { 2 } else { 1 },
                    high_stakes,
                    true,
                );
            }
            Some("contradict") => {
                self.env_distiller.observe_contradiction(&fact_id);
            }
            _ => {}
        }
    }

    /// Forgets a microskill fact by 1-based index or exact fact ID using gated `forget_facts`
    /// and updates `EnvFactsDistiller` atomically.
    pub fn forget_microskill(&mut self, selector: &str) -> Result<String, String> {
        let trimmed = selector.trim();
        if trimmed.is_empty() {
            return Err("Usage: /economizer forget <index|fact_id>".to_string());
        }
        let ordered_ids: Vec<String> = self.env_distiller.facts.keys().cloned().collect();
        let target_id = if let Ok(idx) = trimmed.parse::<usize>() {
            if idx == 0 || idx > ordered_ids.len() {
                return Err(format!(
                    "Microskill index {idx} out of range (1..={}).",
                    ordered_ids.len()
                ));
            }
            ordered_ids[idx - 1].clone()
        } else if self.env_distiller.facts.contains_key(trimmed) {
            trimmed.to_string()
        } else {
            return Err(format!("Microskill '{trimmed}' not found."));
        };

        self.sync_microskills_manual_state();
        let _ = ported_engines::gated_microskills_forget_facts(
            &self.workspace_id,
            &self.microskills_root,
            std::slice::from_ref(&target_id),
            false,
        );
        self.env_distiller.forget(&target_id);
        self.gated_facts.remove(&target_id);
        self.persist_economizer_state();
        Ok(target_id)
    }

    /// Records the finished prompt-turn into `EnvelopeTracker` ONLY when the turn ended cleanly
    /// (not aborted, no fatal error, and no unaddressed failing verification after last edit).
    pub fn record_turn_envelope(&mut self) -> bool {
        let cum_turns = self.turn_guard.whole.turns;
        let unresolved_verify =
            self.last_verify_failed && self.last_verify_step > self.last_edit_step;
        let resolved =
            !self.turn_aborted && !self.turn_had_fatal_error && cum_turns > 0 && !unresolved_verify;
        if resolved {
            let snap = self.turn_guard.whole.snapshot();
            self.envelope_tracker.record_resolved(cum_turns, snap);
        }
        // Reset per-prompt-turn spiral windows and nudge counter cleanly
        let budget = self.turn_guard.nudge_budget;
        self.turn_guard = TurnGuard::new(budget);
        resolved
    }

    pub fn begin_turn(&mut self) {
        self.active_turn_checkpoint = None;
        let budget = self.turn_guard.nudge_budget;
        self.turn_guard = TurnGuard::new(budget);
        self.turn_step_counter = 0;
        self.last_edit_step = 0;
        self.last_verify_step = 0;
        self.last_verify_failed = false;
        self.turn_had_fatal_error = false;
        self.turn_aborted = false;
        self.turn_nudges_emitted = 0;
        self.replay_events.push(json!({ "type": "turn.start" }));
    }

    fn effective_policy_mode(&self) -> &str {
        if self.permission_read_only {
            "readonly"
        } else {
            self.active_mode.as_str()
        }
    }

    fn resolve_path_from_cwd(&self, raw_path: &str) -> Result<(PathBuf, String), String> {
        let p = Path::new(raw_path);
        let candidate = if p.is_absolute()
            || raw_path.starts_with(".androidcode/")
            || raw_path.starts_with(".androidcode\\")
            || raw_path == ".androidcode"
        {
            p.to_path_buf()
        } else {
            self.current_cwd.join(p)
        };
        let canonical = self
            .jail
            .resolve_in_workspace(&candidate)
            .map_err(|e| format!("path error: {e}"))?;
        let rel = canonical
            .strip_prefix(self.jail.workspace_root())
            .unwrap_or(&canonical)
            .to_string_lossy()
            .replace('\\', "/");
        Ok((canonical, rel))
    }

    /// True when the active backend has no local workspace disk (e.g. `RemoteSshBackend`): workspace
    /// files must then be accessed only through `ExecutionBackend::workspace_fs` (I-5, BUG-3).
    pub(crate) fn uses_remote_workspace_fs(&self) -> bool {
        !self
            .backend
            .capabilities()
            .contains(ac_backend::Capabilities::LOCAL_FS)
    }

    /// BUG-4: the shell is chosen from where the command RUNS, not from the device OS. A remote
    /// workspace (no `LOCAL_FS`) always runs on a POSIX host, so it gets `sh -c` even on Windows.
    fn shell_invocation(&self, script: &str, login: bool) -> (String, Vec<String>) {
        if cfg!(windows) && !self.uses_remote_workspace_fs() {
            (
                "cmd".to_string(),
                vec!["/C".to_string(), script.to_string()],
            )
        } else {
            let flag = if login { "-lc" } else { "-c" };
            ("sh".to_string(), vec![flag.to_string(), script.to_string()])
        }
    }

    /// FIX-5 (I-5): the SSH backend ignores `CommandSpec::cwd` and starts at the workspace root, so
    /// the directory chosen with `cd` must be applied inside the remote shell. `None` on local
    /// workspaces and when the cwd is the workspace root.
    fn remote_cwd_rel(&self) -> Option<String> {
        if !self.uses_remote_workspace_fs() {
            return None;
        }
        self.current_cwd
            .strip_prefix(&self.workspace_root)
            .or_else(|_| self.current_cwd.strip_prefix(self.jail.workspace_root()))
            .ok()
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .filter(|r| !r.is_empty())
    }

    fn active_workspace_fs(&self) -> Arc<dyn ac_backend::WorkspaceFs> {
        let ws_ref =
            ac_backend::WorkspaceRef::new(self.workspace_id.clone(), self.workspace_root.clone());
        self.backend.workspace_fs(&ws_ref)
    }

    /// P2-03 lát 5: reads a tool-addressed file's bytes. Remote workspaces (no `LOCAL_FS`) go
    /// through `WorkspaceFs` (I-5, path checked by `WsPath`, I-6); local workspaces keep the jailed
    /// local read. Outer `Err` = path rejected; inner `Err` = read failure (message only).
    async fn read_tool_file_bytes(
        &self,
        raw_path: &str,
    ) -> Result<(Result<Vec<u8>, String>, String), String> {
        if self.uses_remote_workspace_fs() {
            let wp = self.resolve_ws_path_from_cwd(raw_path)?;
            let rel = wp.as_str().to_string();
            let read = self
                .active_workspace_fs()
                .read(&wp)
                .await
                .map_err(|e| e.to_string());
            Ok((read, rel))
        } else {
            let (canonical, rel) = self.resolve_path_from_cwd(raw_path)?;
            Ok((std::fs::read(&canonical).map_err(|e| e.to_string()), rel))
        }
    }

    /// Resolves a tool path to a workspace-relative [`ac_backend::WsPath`] WITHOUT touching the
    /// local disk. `..` escapes are rejected by `WsPath::parse` (I-6); absolute paths are accepted
    /// only when they point inside the local workspace placeholder root.
    fn resolve_ws_path_from_cwd(&self, raw_path: &str) -> Result<ac_backend::WsPath, String> {
        let normalized = raw_path.replace('\\', "/");
        let roots = [
            self.jail.workspace_root().to_path_buf(),
            self.workspace_root.clone(),
        ];
        let rel_of = |p: &Path| {
            roots.iter().find_map(|r| {
                p.strip_prefix(r)
                    .ok()
                    .map(|rel| rel.to_string_lossy().replace('\\', "/"))
            })
        };
        let rel_str = if Path::new(raw_path).is_absolute() {
            rel_of(Path::new(raw_path)).ok_or_else(|| {
                format!(
                    "path error: absolute path '{raw_path}' is outside the remote workspace; use a workspace-relative path"
                )
            })?
        } else if normalized.starts_with('/') {
            return Err(format!(
                "path error: absolute path '{raw_path}' is not allowed on a remote workspace"
            ));
        } else if normalized == ".androidcode" || normalized.starts_with(".androidcode/") {
            normalized
        } else {
            let cwd_rel = rel_of(&self.current_cwd).unwrap_or_default();
            if cwd_rel.is_empty() {
                normalized
            } else {
                format!("{cwd_rel}/{normalized}")
            }
        };
        ac_backend::WsPath::parse(&rel_str).map_err(|e| format!("path error: {e}"))
    }

    fn lookup_tool_schema(&self, tool_name: &str) -> Option<Value> {
        if let Some(def) = builtin_tool_definitions()
            .into_iter()
            .find(|d| d.name == tool_name)
        {
            return Some(def.input_schema);
        }
        if let Ok(guard) = self.deferred_tool_catalog.lock() {
            if let Some(t) = guard.iter().find(|t| t.name == tool_name) {
                return Some(t.input_schema.clone());
            }
        }
        None
    }

    fn repair_incoming_call(
        &self,
        raw_name: &str,
        raw_arguments: &str,
    ) -> ported_engines::RepairedToolCall {
        // Resolve alias first so schema lookup finds the canonical built-in tool schema (e.g. bash -> shell_exec)
        let probe = ported_engines::repair_tool_call_input(raw_name, "{}", None);
        let schema = self.lookup_tool_schema(&probe.effective_name);
        ported_engines::repair_tool_call_input(raw_name, raw_arguments, schema.as_ref())
    }

    fn record_fs_observation_present(&self, rel_path: &str, sha256: &str) {
        if let Ok(mut guard) = self.fs_observations.lock() {
            guard.insert(
                rel_path.to_string(),
                json!({ "kind": "present", "version": sha256 }),
            );
        }
    }

    fn record_fs_observation_absent(&self, rel_path: &str) {
        if let Ok(mut guard) = self.fs_observations.lock() {
            guard.insert(rel_path.to_string(), json!({ "kind": "absent" }));
        }
    }

    /// Evaluates DeepSeek `fs_observation` optimistic concurrency before a write/edit/delete:
    /// - Hard-blocks stale external disk modifications since the last `read_file` observation.
    /// - Hard-blocks unread edits when `self.strict_read_before_edit` is true; otherwise attaches
    ///   a `<fs_observation_warning>` note so callers stay warned without breaking legacy flows.
    fn check_fs_observation_before_mutate(
        &self,
        rel_path: &str,
        canonical: &Path,
        op_kind: &str, // "write" | "edit" | "delete"
    ) -> Result<Option<String>, String> {
        self.check_fs_observation_with(
            rel_path,
            op_kind,
            || std::fs::read(canonical).ok(),
            || canonical.exists(),
        )
    }

    /// Backend-agnostic core of [`Self::check_fs_observation_before_mutate`]: `current` yields the
    /// file's present bytes (None = unreadable/absent) and `exists` whether it exists, so remote
    /// (`WorkspaceFs`) workspaces hash the REMOTE file instead of the local placeholder (BUG-3).
    fn check_fs_observation_with(
        &self,
        rel_path: &str,
        op_kind: &str, // "write" | "edit" | "delete"
        current: impl FnOnce() -> Option<Vec<u8>>,
        exists: impl FnOnce() -> bool,
    ) -> Result<Option<String>, String> {
        let prior = self
            .fs_observations
            .lock()
            .ok()
            .and_then(|g| g.get(rel_path).cloned());

        let intent_res = match op_kind {
            "write" => ported_engines::fs_decide_write_intent(prior.clone()),
            "delete" => ported_engines::fs_decide_delete_intent(rel_path, prior.clone()),
            _ => ported_engines::fs_decide_edit_intent(rel_path, prior.clone()),
        };

        if let Some(ref obs) = prior {
            let kind = obs.get("kind").and_then(Value::as_str).unwrap_or("");
            if kind == "present" {
                if let Some(expected_sha) = obs.get("version").and_then(Value::as_str) {
                    match current() {
                        Some(bytes) => {
                            let current_sha = sha256_hex(&bytes);
                            if current_sha != expected_sha {
                                return Err(format!(
                                    "FS_STALE_VERSION: '{rel_path}' changed externally since last read_file (expected {expected_sha}, found {current_sha}). Re-read '{rel_path}' before modifying."
                                ));
                            }
                        }
                        None => {
                            return Err(format!(
                                "FS_STALE_VERSION: '{rel_path}' was removed externally since last read_file. Re-read before modifying."
                            ));
                        }
                    }
                }
            } else if kind == "absent" && op_kind == "write" && exists() {
                return Err(format!(
                    "FS_STALE_VERSION: '{rel_path}' was observed absent but now exists on disk. Re-read '{rel_path}' before overwriting."
                ));
            }
        }

        match intent_res {
            Ok(_) => Ok(None),
            Err(msg) => {
                if self.strict_read_before_edit {
                    Err(msg)
                } else {
                    Ok(Some(format!(
                        "\n<fs_observation_warning>{msg}</fs_observation_warning>"
                    )))
                }
            }
        }
    }

    fn record_replay_edit(
        &mut self,
        tool_kind: &str,
        rel_path: &str,
        before: String,
        after: String,
    ) {
        if ac_ported_deepseek::replay_theater::is_edit_tool(tool_kind.to_string()).unwrap_or(false)
        {
            if tool_kind == "Write" {
                self.replay_events.push(json!({
                    "type": "tool.call",
                    "tool": "Write",
                    "file_path": rel_path,
                    "existingContent": before,
                    "content": after,
                }));
            } else {
                self.replay_events.push(json!({
                    "type": "tool.call",
                    "tool": "Edit",
                    "file_path": rel_path,
                    "old_string": before,
                    "new_string": after,
                }));
            }
        }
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
    /// lazily discovering uninitialized MCP servers, merging live MCP tool schemas, and including
    /// deferred tools hydrated via `tool_search`.
    pub async fn available_tool_schemas(&self) -> Vec<ToolSchema> {
        let read_only = self.is_read_only_active();
        let allow_subagent =
            self.llm_for_subagents.is_some() && self.subagent_depth < MAX_SUBAGENT_DEPTH;
        let hydrated: BTreeSet<String> = self
            .hydrated_tools
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();

        let has_local_fs = self
            .backend
            .capabilities()
            .contains(ac_backend::Capabilities::LOCAL_FS);
        let mut schemas: Vec<ToolSchema> = builtin_tool_definitions()
            .into_iter()
            .filter(|t| {
                if !has_local_fs && !t.remote_safe {
                    return false;
                }
                if read_only && Self::is_mutating_tool(&t.name) {
                    return false;
                }
                if t.name == "delegate_subagent" && !allow_subagent {
                    return false;
                }
                hydrated.contains(&t.name) || !self.tool_prune.applied_pruned.contains(&t.name)
            })
            .map(|t| ToolSchema {
                name: t.name,
                description: t.description,
                input_schema: t.input_schema,
            })
            .collect();

        if let Ok(deferred) = self.deferred_tool_catalog.lock() {
            for tool in deferred.iter() {
                if hydrated.contains(&tool.name)
                    && !(read_only && Self::is_mutating_tool(&tool.name))
                    && !schemas.iter().any(|s| s.name == tool.name)
                {
                    schemas.push(tool.clone());
                }
            }
        }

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
                    if (hydrated.contains(&qualified)
                        || !self.tool_prune.applied_pruned.contains(&qualified))
                        && !schemas.iter().any(|s| s.name == qualified)
                    {
                        schemas.push(ToolSchema {
                            name: qualified,
                            description: tool.description,
                            input_schema: tool.input_schema,
                        });
                    }
                }
            }
        }

        // Inject enabled on-device Android & Microsoft 365 connector tools from SQLite
        if let Ok(configs) = self.emitter.storage.list_connector_configs() {
            let enabled: std::collections::HashSet<String> = configs
                .into_iter()
                .filter(|c| c.enabled)
                .map(|c| c.connector_id)
                .collect();
            for tool in connector_tool_definitions_for_enabled(&enabled) {
                if !(read_only && Self::is_mutating_tool(&tool.name))
                    && !schemas.iter().any(|s| s.name == tool.name)
                {
                    schemas.push(ToolSchema {
                        name: tool.name,
                        description: tool.description,
                        input_schema: tool.input_schema,
                    });
                }
            }
        }

        schemas
    }

    fn is_mutating_tool(tool_name: &str) -> bool {
        if tool_name.starts_with("android.")
            || tool_name.starts_with("microsoft.")
            || tool_name.starts_with("google.")
            || tool_name.starts_with("social.")
        {
            return classify_connector_tool_risk(tool_name) != ConnectorRisk::Read;
        }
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
                | "memory_save"
                | "memory_forget"
                | "job_kill"
                | "revert_stage"
                | "revert_redo"
                | "propose_change"
                | "work_brief"
                | "work_report"
                | "team_task_create"
                | "team_task_update"
                | "timeline_tasks"
                | "cron_create"
                | "cron_delete"
                | "enter_worktree"
                | "exit_worktree"
                | "ralph"
        ) || tool_name.starts_with("mcp__")
    }

    fn load_saved_permission_rules(&self) -> Vec<PermissionRule> {
        let mut rules: Vec<PermissionRule> = self
            .emitter
            .storage
            .list_saved_permission_rules(&self.workspace_id)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|r| {
                let eff = parse_permission_effect(&r.effect)?;
                Some(PermissionRule::new(r.permission, r.pattern, eff))
            })
            .collect();
        if self.full_access_mode {
            rules.push(PermissionRule::new(
                "*",
                "*",
                ac_sandbox::PermissionEffect::Allow,
            ));
        }
        rules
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

    // ── P2-03 lát 4 (Thiết kế §0.3: `checkpoint.rs`): checkpoint snapshot / diff / rollback /
    // restore of a workspace without LOCAL_FS go through WorkspaceFs; blobs and manifests stay in
    // the app-private CheckpointStore (allowlist (b)).

    /// Snapshot of the ACTIVE workspace (local walk on `LOCAL_FS`, `WorkspaceFs` otherwise).
    pub async fn checkpoint_snapshot(
        &self,
        turn_id: &str,
    ) -> std::io::Result<ac_tools::CheckpointManifest> {
        if self.uses_remote_workspace_fs() {
            let fs = self.active_workspace_fs();
            self.checkpoint_store
                .create_snapshot_fs(fs.as_ref(), turn_id)
                .await
        } else {
            self.checkpoint_store
                .create_snapshot(&self.workspace_root, turn_id)
        }
    }

    /// Diff of checkpoint `cp_id` against the ACTIVE workspace.
    pub async fn checkpoint_diff(
        &self,
        cp_id: &str,
    ) -> std::io::Result<ac_tools::CheckpointDiffReport> {
        if self.uses_remote_workspace_fs() {
            let fs = self.active_workspace_fs();
            self.checkpoint_store.diff_against_fs(cp_id, fs.as_ref()).await
        } else {
            self.checkpoint_store
                .diff_against_workspace(cp_id, &self.workspace_root)
        }
    }

    /// Rolls the ACTIVE workspace back to checkpoint `cp_id`.
    pub async fn checkpoint_rollback(&self, cp_id: &str) -> std::io::Result<u32> {
        if self.uses_remote_workspace_fs() {
            let fs = self.active_workspace_fs();
            self.checkpoint_store.rollback_fs(cp_id, fs.as_ref()).await
        } else {
            self.checkpoint_store.rollback(cp_id, &self.workspace_root)
        }
    }

    async fn checkpoint_restore_file(&self, cp_id: &str, file: &str) -> std::io::Result<bool> {
        if self.uses_remote_workspace_fs() {
            let fs = self.active_workspace_fs();
            self.checkpoint_store
                .restore_file_fs(cp_id, file, fs.as_ref())
                .await
        } else {
            self.checkpoint_store
                .restore_file(cp_id, file, &self.workspace_root)
        }
    }

    /// Captures a shadow checkpoint before the first mutating tool call in the active turn.
    async fn ensure_turn_checkpoint(&mut self, turn_id: &str) {
        if self.active_turn_checkpoint.is_some() {
            return;
        }
        if let Ok(manifest) = self.checkpoint_snapshot(turn_id).await {
            self.active_turn_checkpoint = Some(manifest.checkpoint_id);
        }
    }

    /// Finalizes the turn checkpoint (if any mutating tool ran), stores it in SQLite,
    /// and emits `CheckpointCreated`.
    pub async fn finalize_turn_checkpoint(&mut self, turn_id: &str) -> Option<String> {
        let cp_id = self.active_turn_checkpoint.take()?;
        let report = self.checkpoint_diff(&cp_id).await.ok()?;

        let diff_summary_json =
            serde_json::to_string(&report.files).unwrap_or_else(|_| "[]".into());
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
        // 0. OpenCode schema-guided tool input repair & alias resolution (`bash`->`shell_exec`, `cwd`->`workdir`, type coercions)
        let repaired = self.repair_incoming_call(tool_name, raw_arguments);
        let eff_name = repaired.effective_name;
        let parsed_args = repaired.parsed_args;
        let repair_note = repaired.repair_note;
        let repaired_args_json =
            serde_json::to_string(&parsed_args).unwrap_or_else(|_| raw_arguments.to_string());

        self.used_tools_in_session.insert(eff_name.clone());
        if self.tool_prune.applied_pruned.contains(&eff_name) {
            self.tool_prune.restore_tool(&eff_name);
        }
        let target_summary = extract_target_summary(&eff_name, &parsed_args);
        let safe_args_summary = redact_secrets(&target_summary);
        let derived_title =
            ported_engines::derive_human_tool_title(&eff_name, &parsed_args, &self.current_cwd);
        let safe_human_title = redact_secrets(&derived_title.title);
        self.emit_agent_event(AgentEvent::ToolCallTitled {
            turn_id: turn_id.to_string(),
            call_id: call_id.to_string(),
            tool_name: eff_name.clone(),
            title: safe_human_title,
            kind: derived_title.kind,
            derived: derived_title.derived,
        });

        let tool_started_summary =
            format_tool_started_arguments_summary(&eff_name, &parsed_args, &safe_args_summary);
        self.emitter.emit(
            turn_id,
            "tool_started",
            session_event::Detail::ToolStarted(ToolCallStarted {
                call_id: call_id.to_string(),
                tool_name: eff_name.clone(),
                arguments_summary: tool_started_summary,
            }),
        );

        // Enforce P1-05 remote-workspace guard: tools not yet migrated to WorkspaceFs / spawn()
        // must fail explicitly with UnsupportedOnRemoteWorkspace instead of touching local disk.
        if let Err(err) = ac_tools::check_tool_remote_safety(&eff_name, self.backend.capabilities())
        {
            return self.finish_tool(
                turn_id,
                call_id,
                &eff_name,
                &target_summary,
                None,
                &parsed_args,
                &repaired_args_json,
                err.to_string(),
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
            tool_name: Some(eff_name.clone()),
            tool_args: Some(repaired_args_json.clone()),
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
            self.log_sel("hook_denied_tool", &eff_name, &reason, "denied");
            return self.finish_tool(
                turn_id,
                call_id,
                &eff_name,
                &target_summary,
                None,
                &parsed_args,
                &repaired_args_json,
                format!("Hook '{hook_name}' denied tool '{eff_name}': {reason}"),
                true,
                126,
                Vec::new(),
            );
        }
        let mut pre_injected_contexts = pre_hook.injected_contexts;
        let (user_pre_ok, user_pre_hook_id, user_pre_reason, user_pre_injected) = self
            .evaluate_user_command_hooks(
                HookEvent::PreToolUse,
                Some(&eff_name),
                Some(&repaired_args_json),
                None,
                None,
                false,
                cancel.clone(),
            )
            .await;
        if !user_pre_ok {
            let reason =
                user_pre_reason.unwrap_or_else(|| "denied by user PreToolUse hook".to_string());
            let hook_name = user_pre_hook_id.unwrap_or_else(|| "user-hook".to_string());
            return self.finish_tool(
                turn_id,
                call_id,
                &eff_name,
                &target_summary,
                None,
                &parsed_args,
                &repaired_args_json,
                format!("Hook '{hook_name}' denied tool '{eff_name}': {reason}"),
                true,
                126,
                Vec::new(),
            );
        }
        pre_injected_contexts.extend(user_pre_injected);
        if let Some(note) = repair_note {
            pre_injected_contexts.push(note);
        }

        // BUG-3 (I-6): on a remote (WorkspaceFs) workspace a path that `WsPath` rejects can never
        // be served, even if approved, so fail fast instead of parking on an approval that is
        // meaningless (and would block the turn until a human answers).
        // P2-03: the migrated search/git tools resolve `path` through WsPath too, so they get the
        // same fast-fail (otherwise e.g. `list_dir {"path":"../etc"}` parks on an approval).
        if self.uses_remote_workspace_fs()
            && matches!(
                eff_name.as_str(),
                "read_file" | "write_file" | "list_dir" | "grep" | "glob" | "git_diff"
            )
        {
            if let Some(raw) = parsed_args.get("path").and_then(Value::as_str) {
                if let Err(e) = self.resolve_ws_path_from_cwd(raw) {
                    return self.finish_tool(
                        turn_id,
                        call_id,
                        &eff_name,
                        &target_summary,
                        None,
                        &parsed_args,
                        &repaired_args_json,
                        e,
                        true,
                        1,
                        Vec::new(),
                    );
                }
            }
        }

        // BUG-4 (I-6): same fast-fail for `shell_exec` `workdir` on a remote workspace, so a `..`
        // escape is rejected immediately instead of parking on a meaningless approval.
        if self.uses_remote_workspace_fs() && eff_name == "shell_exec" {
            if let Some(raw) = parsed_args
                .get("workdir")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if let Err(e) = self.resolve_ws_path_from_cwd(raw) {
                    return self.finish_tool(
                        turn_id,
                        call_id,
                        &eff_name,
                        &target_summary,
                        None,
                        &parsed_args,
                        &repaired_args_json,
                        format!("shell_exec workdir {e}"),
                        true,
                        1,
                        Vec::new(),
                    );
                }
            }
        }

        // Determine if candidate path escapes workspace
        let outside_workspace =
            check_path_outside_workspace(&self.jail, &self.current_cwd, &eff_name, &parsed_args);

        // Evaluate ApprovalPolicy (incorporating shell_ast subcommand splitting, blast_radius,
        // ZCode plan_mode_policy allowing writes ONLY inside `.androidcode/plans/*`, and
        // saved_permission_rules from SQLite).
        let extra_rules = if outside_workspace {
            Vec::new()
        } else {
            self.load_saved_permission_rules()
        };
        let policy_mode = self.effective_policy_mode().to_string();
        let now_mono = Utc::now().timestamp_millis() as f64 / 1000.0;
        let is_connector_tool = eff_name.starts_with("android.")
            || eff_name.starts_with("microsoft.")
            || eff_name.starts_with("google.")
            || eff_name.starts_with("social.")
            || eff_name.starts_with("mcp__");
        let connector_id = connector_id_for_tool(&eff_name);
        let connector_risk = classify_connector_tool_risk(&eff_name);
        let turn_tainted = self.taint_tracker.is_tainted(turn_id);
        let tool_exec_start_ms = Utc::now().timestamp_millis();

        let req = if is_connector_tool {
            let session_approved = self
                .session_approved_connector_writes
                .contains(&connector_id);
            // `/permission full` is stored in `full_access_mode`, not in `active_mode`;
            // pass it through so Write-level connector/MCP actions honor it (External/Money
            // and the taint guard still require approval inside the evaluator).
            let connector_mode = if self.full_access_mode && !self.permission_read_only {
                "full"
            } else {
                policy_mode.as_str()
            };
            match evaluate_connector_policy(
                connector_risk,
                turn_tainted,
                connector_mode,
                session_approved,
            ) {
                ConnectorPolicyDecision::AutoAllow => ApprovalRequirement::AutoApprove,
                ConnectorPolicyDecision::Deny { reason } => {
                    ApprovalRequirement::Forbidden { reason }
                }
                ConnectorPolicyDecision::RequireApproval {
                    risk,
                    require_biometric,
                    forced_by_taint,
                    reason,
                } => {
                    let s_risk = match risk {
                        ConnectorRisk::Read => SandboxRiskLevel::Low,
                        ConnectorRisk::Write => SandboxRiskLevel::Medium,
                        ConnectorRisk::External | ConnectorRisk::Money => SandboxRiskLevel::High,
                    };
                    let prefix = match (require_biometric, forced_by_taint) {
                        (true, true) => "[MONEY+TAINT][BIOMETRIC] ",
                        (true, false) => "[MONEY][BIOMETRIC] ",
                        (false, true) => "[TAINT-GUARD] ",
                        (false, false) => "",
                    };
                    ApprovalRequirement::NeedsApproval {
                        risk: s_risk,
                        reason: format!("{prefix}{reason}"),
                    }
                }
            }
        } else {
            self.policy.evaluate_with_safety_override(
                &eff_name,
                &target_summary,
                outside_workspace,
                Some(policy_mode.as_str()),
                &extra_rules,
                &[],
                Some(&mut self.safety_override),
                now_mono,
                None,
            )
        };
        let mut audit_decision = "auto";

        match req {
            ApprovalRequirement::Forbidden { reason } => {
                self.log_sel("tool_forbidden", &eff_name, &reason, "forbidden");
                if is_connector_tool {
                    let _ = self.emitter.storage.append_tool_audit(&ToolAuditRecord {
                        id: 0,
                        ts_ms: Utc::now().timestamp_millis(),
                        session_id: self.emitter.session_id.clone(),
                        connector_id: connector_id.clone(),
                        tool_name: eff_name.clone(),
                        risk: connector_risk.as_str().to_string(),
                        tainted: turn_tainted,
                        args_redacted: redact_audit_args(&parsed_args),
                        args_sha256: sha256_args_hex(&repaired_args_json),
                        decision: "policy_denied".to_string(),
                        result: "denied".to_string(),
                        duration_ms: 0,
                    });
                }
                return self.finish_tool(
                    turn_id,
                    call_id,
                    &eff_name,
                    &target_summary,
                    None,
                    &parsed_args,
                    &repaired_args_json,
                    format!("Tool '{eff_name}' forbidden: {reason}"),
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
                    tool_name: eff_name.clone(),
                    summary: safe_reason.clone(),
                    cwd: self.current_cwd.display().to_string(),
                    risk_level: risk_str.to_string(),
                    decision: "pending".to_string(),
                    created_at_ms: Utc::now().timestamp_millis(),
                    resolved_at_ms: None,
                });

                self.log_sel("approval_requested", &eff_name, &safe_reason, "pending");

                let rx = self.approval_broker.register(req_id.clone());
                self.emitter
                    .emit_state(turn_id, SessionState::WaitingApproval);
                self.emitter.emit(
                    turn_id,
                    "approval_requested",
                    session_event::Detail::ApprovalRequested(ApprovalRequested {
                        request_id: req_id.clone(),
                        tool_name: eff_name.clone(),
                        summary: safe_reason.clone(),
                        cwd: self.current_cwd.display().to_string(),
                        risk_level: proto_risk as i32,
                    }),
                );

                let decision = tokio::select! {
                    _ = cancel.cancelled() => {
                        self.approval_broker.cancel(&req_id);
                        let _ = self.emitter.storage.resolve_approval(&req_id, "expired");
                        self.log_sel("approval_cancelled", &eff_name, &safe_reason, "expired");
                        return self.finish_tool(
                            turn_id,
                            call_id,
                            &eff_name,
                            &target_summary,
                            None,
                            &parsed_args,
                            &repaired_args_json,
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
                self.log_sel("approval_resolved", &eff_name, &safe_reason, decision_str);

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
                        audit_decision = "user_allowed";
                        if is_connector_tool {
                            if connector_risk == ConnectorRisk::Write {
                                self.session_approved_connector_writes
                                    .insert(connector_id.clone());
                            }
                        } else {
                            self.policy.session_auto_approve_shell = true;
                            let _ = self
                                .emitter
                                .storage
                                .set_session_auto_approve(&self.emitter.session_id, true);
                        }
                    }
                    ApprovalDecision::AllowOnce => {
                        audit_decision = "user_allowed";
                    }
                    ApprovalDecision::Deny | ApprovalDecision::Unspecified => {
                        if is_connector_tool {
                            let _ = self.emitter.storage.append_tool_audit(&ToolAuditRecord {
                                id: 0,
                                ts_ms: Utc::now().timestamp_millis(),
                                session_id: self.emitter.session_id.clone(),
                                connector_id: connector_id.clone(),
                                tool_name: eff_name.clone(),
                                risk: connector_risk.as_str().to_string(),
                                tainted: turn_tainted,
                                args_redacted: redact_audit_args(&parsed_args),
                                args_sha256: sha256_args_hex(&repaired_args_json),
                                decision: "user_denied".to_string(),
                                result: "denied".to_string(),
                                duration_ms: (Utc::now().timestamp_millis() - tool_exec_start_ms)
                                    .max(0),
                            });
                        }
                        self.emitter.emit_state(turn_id, SessionState::Streaming);
                        let deny_msg = if eff_name == "shell_exec" {
                            if let Some(br) = classify_blast_radius(&target_summary) {
                                format_blast_radius_deny(&format!("{} ({})", br.impact, br.command))
                            } else {
                                format!("User denied execution of '{eff_name}': {safe_reason}")
                            }
                        } else {
                            format!("User denied execution of '{eff_name}': {safe_reason}")
                        };
                        return self.finish_tool(
                            turn_id,
                            call_id,
                            &eff_name,
                            &target_summary,
                            None,
                            &parsed_args,
                            &repaired_args_json,
                            deny_msg,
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
            let msg = format!("Workspace jail rejected path outside workspace for '{eff_name}'");
            self.log_sel("workspace_escape", &eff_name, &msg, "blocked");
            return self.finish_tool(
                turn_id,
                call_id,
                &eff_name,
                &target_summary,
                None,
                &parsed_args,
                &repaired_args_json,
                msg,
                true,
                1,
                Vec::new(),
            );
        }

        self.emitter
            .emit_state(turn_id, SessionState::ExecutingTool);
        self.turn_step_counter = self.turn_step_counter.saturating_add(1);

        if Self::is_mutating_tool(&eff_name) {
            self.ensure_turn_checkpoint(turn_id).await;
        }

        let edited_basename = extract_edited_basename(&eff_name, &parsed_args);

        let (raw_output, is_error, exit_code, extra_blocks) = self
            .run_tool_inner(turn_id, call_id, &eff_name, &parsed_args, cancel.clone())
            .await;

        // Taint Rule: mark this turn tainted whenever untrusted external data was ingested.
        if !is_error && tool_produces_untrusted_content(&eff_name) {
            self.taint_tracker.mark_tainted(turn_id);
        }

        // Write redacted audit trail for every App Connector invocation.
        if is_connector_tool {
            let needs_perm = raw_output.contains("NEEDS_ANDROID_PERMISSION:");
            let audit_result = if needs_perm {
                "needs_permission"
            } else if is_error {
                "error"
            } else {
                "ok"
            };
            let final_decision = if needs_perm {
                "needs_permission"
            } else {
                audit_decision
            };
            let _ = self.emitter.storage.append_tool_audit(&ToolAuditRecord {
                id: 0,
                ts_ms: Utc::now().timestamp_millis(),
                session_id: self.emitter.session_id.clone(),
                connector_id,
                tool_name: eff_name.clone(),
                risk: connector_risk.as_str().to_string(),
                tainted: turn_tainted,
                args_redacted: redact_audit_args(&parsed_args),
                args_sha256: sha256_args_hex(&repaired_args_json),
                decision: final_decision.to_string(),
                result: audit_result.to_string(),
                duration_ms: (Utc::now().timestamp_millis() - tool_exec_start_ms).max(0),
            });
        }

        let (_, _, _, user_post_injected) = self
            .evaluate_user_command_hooks(
                HookEvent::PostToolUse,
                Some(&eff_name),
                Some(&repaired_args_json),
                Some(&raw_output),
                None,
                is_error,
                cancel,
            )
            .await;
        pre_injected_contexts.extend(user_post_injected);

        if !is_error
            && matches!(
                eff_name.as_str(),
                "write_file" | "apply_patch" | "multi_edit"
            )
        {
            self.last_edit_step = self.turn_step_counter;
            if let Some(path_str) = parsed_args.get("path").and_then(Value::as_str) {
                self.append_economizer_transcript_line(json!({
                    "type": "item.completed",
                    "item": {
                        "type": "file_change",
                        "status": "completed",
                        "changes": [{ "path": path_str, "kind": "update" }]
                    }
                }));
            }
        }

        let mut finished = self.finish_tool(
            turn_id,
            call_id,
            &eff_name,
            &target_summary,
            edited_basename.as_deref(),
            &parsed_args,
            &repaired_args_json,
            raw_output,
            is_error,
            exit_code,
            pre_injected_contexts,
        );
        finished.extra_blocks = extra_blocks;
        finished
    }

    /// Executes a batch of tool calls, running contiguous runs of `concurrency_safe == true`
    /// read-only tools concurrently (via `futures::future::join_all`, capped at `max_parallel`)
    /// while preserving deterministic result order, approval checks, hooks, and LoopGuard folding.
    pub async fn execute_tool_batch(
        &mut self,
        turn_id: &str,
        calls: Vec<(String, String, String)>,
        max_parallel: usize,
        cancel: CancellationToken,
    ) -> Vec<(String, ToolExecutionOutput)> {
        let cap = max_parallel.max(1);
        let mut results = Vec::with_capacity(calls.len());
        let mut idx = 0usize;

        while idx < calls.len() {
            if !is_concurrency_safe_tool(&calls[idx].1) {
                let (cid, name, args) = calls[idx].clone();
                let out = self
                    .execute_tool(turn_id, &cid, &name, &args, cancel.clone())
                    .await;
                results.push((cid, out));
                idx += 1;
                continue;
            }

            let start = idx;
            while idx < calls.len() && is_concurrency_safe_tool(&calls[idx].1) {
                idx += 1;
            }
            let run = &calls[start..idx];
            if run.len() == 1 {
                let (cid, name, args) = run[0].clone();
                let out = self
                    .execute_tool(turn_id, &cid, &name, &args, cancel.clone())
                    .await;
                results.push((cid, out));
                continue;
            }

            for chunk in run.chunks(cap) {
                enum BatchItemPlan {
                    Concurrent {
                        call_id: String,
                        tool_name: String,
                        raw_args: String,
                        parsed_args: Value,
                        target_summary: String,
                        pre_injected: Vec<String>,
                    },
                    ShortCircuit {
                        call_id: String,
                        tool_name: String,
                        raw_args: String,
                        parsed_args: Value,
                        target_summary: String,
                        output: String,
                        exit_code: i32,
                    },
                    NeedsSequential {
                        call_id: String,
                        tool_name: String,
                        raw_args: String,
                    },
                }

                let saved_rules = self.load_saved_permission_rules();
                let policy_mode = self.effective_policy_mode().to_string();
                let mut plans = Vec::with_capacity(chunk.len());
                let mut any_concurrent = false;

                for (cid, name, raw_args) in chunk {
                    let repaired = self.repair_incoming_call(name, raw_args);
                    let eff_name = repaired.effective_name;
                    let parsed_args = repaired.parsed_args;
                    let repaired_args_json =
                        serde_json::to_string(&parsed_args).unwrap_or_else(|_| raw_args.clone());
                    let target_summary = extract_target_summary(&eff_name, &parsed_args);
                    if let Err(err) =
                        ac_tools::check_tool_remote_safety(&eff_name, self.backend.capabilities())
                    {
                        plans.push(BatchItemPlan::ShortCircuit {
                            call_id: cid.clone(),
                            tool_name: eff_name,
                            raw_args: repaired_args_json,
                            parsed_args,
                            target_summary,
                            output: err.to_string(),
                            exit_code: 126,
                        });
                        continue;
                    }
                    let outside_workspace = check_path_outside_workspace(
                        &self.jail,
                        &self.current_cwd,
                        &eff_name,
                        &parsed_args,
                    );
                    let extra_rules: &[PermissionRule] =
                        if outside_workspace { &[] } else { &saved_rules };
                    let req = self.policy.evaluate_with_mode_and_rules(
                        &eff_name,
                        &target_summary,
                        outside_workspace,
                        Some(policy_mode.as_str()),
                        extra_rules,
                        &[],
                    );
                    if matches!(req, ApprovalRequirement::NeedsApproval { .. }) {
                        plans.push(BatchItemPlan::NeedsSequential {
                            call_id: cid.clone(),
                            tool_name: eff_name,
                            raw_args: repaired_args_json,
                        });
                        continue;
                    }

                    self.used_tools_in_session.insert(eff_name.clone());
                    if self.tool_prune.applied_pruned.contains(&eff_name) {
                        self.tool_prune.restore_tool(&eff_name);
                    }
                    let safe_args_summary = redact_secrets(&target_summary);
                    let derived_title = ported_engines::derive_human_tool_title(
                        &eff_name,
                        &parsed_args,
                        &self.current_cwd,
                    );
                    self.emit_agent_event(AgentEvent::ToolCallTitled {
                        turn_id: turn_id.to_string(),
                        call_id: cid.clone(),
                        tool_name: eff_name.clone(),
                        title: redact_secrets(&derived_title.title),
                        kind: derived_title.kind,
                        derived: derived_title.derived,
                    });
                    let tool_started_summary = format_tool_started_arguments_summary(
                        &eff_name,
                        &parsed_args,
                        &safe_args_summary,
                    );
                    self.emitter.emit(
                        turn_id,
                        "tool_started",
                        session_event::Detail::ToolStarted(ToolCallStarted {
                            call_id: cid.clone(),
                            tool_name: eff_name.clone(),
                            arguments_summary: tool_started_summary,
                        }),
                    );

                    let pre_hook_ctx = HookContext {
                        event: HookEvent::PreToolUse,
                        session_id: self.emitter.session_id.clone(),
                        turn_id: turn_id.to_string(),
                        agent_mode: self.active_mode.clone(),
                        tool_name: Some(eff_name.clone()),
                        tool_args: Some(repaired_args_json.clone()),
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
                        self.log_sel("hook_denied_tool", &eff_name, &reason, "denied");
                        plans.push(BatchItemPlan::ShortCircuit {
                            call_id: cid.clone(),
                            tool_name: eff_name.clone(),
                            raw_args: repaired_args_json,
                            parsed_args,
                            target_summary,
                            output: format!(
                                "Hook '{hook_name}' denied tool '{eff_name}': {reason}"
                            ),
                            exit_code: 126,
                        });
                        continue;
                    }

                    if let ApprovalRequirement::Forbidden { reason } = req {
                        self.log_sel("tool_forbidden", &eff_name, &reason, "forbidden");
                        plans.push(BatchItemPlan::ShortCircuit {
                            call_id: cid.clone(),
                            tool_name: eff_name.clone(),
                            raw_args: repaired_args_json,
                            parsed_args,
                            target_summary,
                            output: format!("Tool '{eff_name}' forbidden: {reason}"),
                            exit_code: 126,
                        });
                        continue;
                    }

                    if outside_workspace {
                        let msg = format!(
                            "Workspace jail rejected path outside workspace for '{eff_name}'"
                        );
                        self.log_sel("workspace_escape", &eff_name, &msg, "blocked");
                        plans.push(BatchItemPlan::ShortCircuit {
                            call_id: cid.clone(),
                            tool_name: eff_name.clone(),
                            raw_args: repaired_args_json,
                            parsed_args,
                            target_summary,
                            output: msg,
                            exit_code: 1,
                        });
                        continue;
                    }

                    let mut pre_injected = pre_hook.injected_contexts;
                    let (user_pre_ok, user_pre_hook_id, user_pre_reason, user_pre_injected) = self
                        .evaluate_user_command_hooks(
                            HookEvent::PreToolUse,
                            Some(&eff_name),
                            Some(&repaired_args_json),
                            None,
                            None,
                            false,
                            cancel.clone(),
                        )
                        .await;
                    if !user_pre_ok {
                        let reason = user_pre_reason
                            .unwrap_or_else(|| "denied by user PreToolUse hook".to_string());
                        let hook_name = user_pre_hook_id.unwrap_or_else(|| "user-hook".to_string());
                        plans.push(BatchItemPlan::ShortCircuit {
                            call_id: cid.clone(),
                            tool_name: eff_name.clone(),
                            raw_args: repaired_args_json,
                            parsed_args,
                            target_summary,
                            output: format!(
                                "Hook '{hook_name}' denied tool '{eff_name}': {reason}"
                            ),
                            exit_code: 126,
                        });
                        continue;
                    }
                    pre_injected.extend(user_pre_injected);
                    if let Some(note) = repaired.repair_note {
                        pre_injected.push(note);
                    }
                    any_concurrent = true;
                    plans.push(BatchItemPlan::Concurrent {
                        call_id: cid.clone(),
                        tool_name: eff_name,
                        raw_args: repaired_args_json,
                        parsed_args,
                        target_summary,
                        pre_injected,
                    });
                }

                if any_concurrent {
                    self.emitter
                        .emit_state(turn_id, SessionState::ExecutingTool);
                }

                // Execute all concurrent read-only tools simultaneously using immutable `&self`
                let mut concurrent_indices = Vec::new();
                let mut futs = Vec::new();
                for (i, plan) in plans.iter().enumerate() {
                    if let BatchItemPlan::Concurrent {
                        call_id,
                        tool_name,
                        parsed_args,
                        ..
                    } = plan
                    {
                        concurrent_indices.push(i);
                        futs.push(self.run_readonly_tool_concurrent(
                            turn_id,
                            call_id,
                            tool_name,
                            parsed_args,
                            cancel.clone(),
                        ));
                    }
                }
                let concurrent_outputs = join_all(futs).await;
                let mut outputs_by_plan: HashMap<
                    usize,
                    (String, bool, i32, Vec<CanonicalContentBlock>),
                > = concurrent_indices
                    .into_iter()
                    .zip(concurrent_outputs)
                    .collect();

                // Fold results sequentially in deterministic original call order
                for (i, plan) in plans.into_iter().enumerate() {
                    match plan {
                        BatchItemPlan::Concurrent {
                            call_id,
                            tool_name,
                            raw_args,
                            parsed_args,
                            target_summary,
                            pre_injected,
                        } => {
                            self.turn_step_counter = self.turn_step_counter.saturating_add(1);
                            let (raw_output, is_error, exit_code, extra_blocks) =
                                outputs_by_plan.remove(&i).unwrap_or_else(|| {
                                    ("tool execution missing".into(), true, 1, Vec::new())
                                });
                            let mut all_injected = pre_injected;
                            let (_, _, _, user_post_injected) = self
                                .evaluate_user_command_hooks(
                                    HookEvent::PostToolUse,
                                    Some(&tool_name),
                                    Some(&raw_args),
                                    Some(&raw_output),
                                    None,
                                    is_error,
                                    cancel.clone(),
                                )
                                .await;
                            all_injected.extend(user_post_injected);
                            let mut finished = self.finish_tool(
                                turn_id,
                                &call_id,
                                &tool_name,
                                &target_summary,
                                None,
                                &parsed_args,
                                &raw_args,
                                raw_output,
                                is_error,
                                exit_code,
                                all_injected,
                            );
                            finished.extra_blocks = extra_blocks;
                            results.push((call_id, finished));
                        }
                        BatchItemPlan::ShortCircuit {
                            call_id,
                            tool_name,
                            raw_args,
                            parsed_args,
                            target_summary,
                            output,
                            exit_code,
                        } => {
                            let finished = self.finish_tool(
                                turn_id,
                                &call_id,
                                &tool_name,
                                &target_summary,
                                None,
                                &parsed_args,
                                &raw_args,
                                output,
                                true,
                                exit_code,
                                Vec::new(),
                            );
                            results.push((call_id, finished));
                        }
                        BatchItemPlan::NeedsSequential {
                            call_id,
                            tool_name,
                            raw_args,
                        } => {
                            let out = self
                                .execute_tool(
                                    turn_id,
                                    &call_id,
                                    &tool_name,
                                    &raw_args,
                                    cancel.clone(),
                                )
                                .await;
                            results.push((call_id, out));
                        }
                    }
                }
            }
        }

        results
    }

    /// Executes any `concurrency_safe == true` read-only built-in tool using only `&self`.
    async fn run_readonly_tool_concurrent(
        &self,
        turn_id: &str,
        call_id: &str,
        tool_name: &str,
        args: &Value,
        cancel: CancellationToken,
    ) -> (String, bool, i32, Vec<CanonicalContentBlock>) {
        match tool_name {
            "delegate_subagent" => {
                let (t, e, c) = self
                    .run_delegate_subagent(turn_id, call_id, args, cancel)
                    .await;
                (t, e, c, Vec::new())
            }
            "preview_screenshot" => {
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
                match requester
                    .request_screenshot(&self.workspace_id, max_w)
                    .await
                {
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
                }
            }
            "read_file" => {
                let (t, e, c) = self.exec_read_file(args).await;
                (t, e, c, Vec::new())
            }
            "list_dir" => {
                let (t, e, c) = self.run_list_dir(args).await;
                (t, e, c, Vec::new())
            }
            "repo_map" => {
                let (t, e, c) = self.run_repo_map(args).await;
                (t, e, c, Vec::new())
            }
            "glob" => {
                let (t, e, c) = self.run_glob(args).await;
                (t, e, c, Vec::new())
            }
            "grep" => {
                let (t, e, c) = self.run_grep(args).await;
                (t, e, c, Vec::new())
            }
            "git_status" => {
                let (t, e, c) = self.run_git_status().await;
                (t, e, c, Vec::new())
            }
            "git_diff" => {
                let (t, e, c) = self.run_git_diff(args).await;
                (t, e, c, Vec::new())
            }
            "preview" => {
                let (t, e, c) = self.exec_preview(args).await;
                (t, e, c, Vec::new())
            }
            "get_preview_errors" => {
                let (t, e, c) = self.exec_get_preview_errors(args);
                (t, e, c, Vec::new())
            }
            "runtime_status" => {
                let (t, e, c) = self.exec_runtime_status(args).await;
                (t, e, c, Vec::new())
            }
            "preview_console_logs" => {
                let (t, e, c) = self.exec_preview_console_logs(args);
                (t, e, c, Vec::new())
            }
            "todoread" => {
                let (t, e, c) = self.exec_todoread();
                (t, e, c, Vec::new())
            }
            "memory_query" => {
                let (t, e, c) = self.exec_memory_query(args);
                (t, e, c, Vec::new())
            }
            "list_mcp_resources" => {
                let (t, e, c) = self.exec_list_mcp_resources(args, cancel).await;
                (t, e, c, Vec::new())
            }
            "read_mcp_resource" => {
                let (t, e, c) = self.exec_read_mcp_resource(args, cancel).await;
                (t, e, c, Vec::new())
            }
            "web_fetch" => {
                let (t, e, c) = self.exec_web_fetch(args, cancel).await;
                (t, e, c, Vec::new())
            }
            "web_search" => {
                let (t, e, c) = self.exec_web_search(args, cancel).await;
                (t, e, c, Vec::new())
            }
            "job_output" => {
                let (t, e, c) = self.exec_job_output(args).await;
                (t, e, c, Vec::new())
            }
            "job_list" => {
                let (t, e, c) = self.exec_job_list().await;
                (t, e, c, Vec::new())
            }
            "tool_search" => {
                let (t, e, c) = self.exec_tool_search(args).await;
                (t, e, c, Vec::new())
            }
            "read_image" => self.exec_read_image(args).await,
            "session_search" => {
                let (t, e, c) = self.exec_session_search(args);
                (t, e, c, Vec::new())
            }
            "session_read" => {
                let (t, e, c) = self.exec_session_read(args);
                (t, e, c, Vec::new())
            }
            "lsp" => {
                let (t, e, c) = self.exec_lsp(args).await;
                (t, e, c, Vec::new())
            }
            "open_document" => {
                let (t, e, c) = self.exec_open_document(args).await;
                (t, e, c, Vec::new())
            }
            "search_document" => {
                let (t, e, c) = self.exec_search_document(args).await;
                (t, e, c, Vec::new())
            }
            "team_task_list" => {
                let (t, e, c) = self.exec_team_task_list(args);
                (t, e, c, Vec::new())
            }
            "cron_list" => {
                let (t, e, c) = self.exec_cron_list();
                (t, e, c, Vec::new())
            }
            other => (
                format!("Tool '{other}' is not supported for concurrent read-only dispatch"),
                true,
                1,
                Vec::new(),
            ),
        }
    }

    async fn exec_read_file(&self, args: &Value) -> (String, bool, i32) {
        let Some(path_str) = args.get("path").and_then(Value::as_str) else {
            return ("missing required argument 'path'".into(), true, 1);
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
        if self.uses_remote_workspace_fs() {
            return self.exec_read_file_remote(path_str, range, &lang).await;
        }
        let (canonical, rel_path) = match self.resolve_path_from_cwd(path_str) {
            Ok(v) => v,
            Err(e) => return (e, true, 1),
        };
        match self.backend.read_file(&canonical, range).await {
            Ok(slice) => {
                self.record_fs_observation_present(&rel_path, &slice.sha256);
                (
                    format!(
                        "file: {path_str} ({lang}total_lines={}, sha256={})\n{}",
                        slice.total_lines, slice.sha256, slice.content
                    ),
                    false,
                    0,
                )
            }
            Err(e) => {
                if !canonical.exists() {
                    self.record_fs_observation_absent(&rel_path);
                }
                (format!("read_file failed: {e}"), true, 1)
            }
        }
    }

    /// BUG-3: `read_file` on a workspace without `LOCAL_FS` reads through `WorkspaceFs` (SftpFs).
    async fn exec_read_file_remote(
        &self,
        path_str: &str,
        range: Option<LineRange>,
        lang: &str,
    ) -> (String, bool, i32) {
        let wp = match self.resolve_ws_path_from_cwd(path_str) {
            Ok(p) => p,
            Err(e) => return (e, true, 1),
        };
        let rel_path = wp.as_str().to_string();
        let fs = self.active_workspace_fs();
        match fs.read(&wp).await {
            Ok(bytes) => {
                let slice = ac_backend::FileSlice::from_bytes(&bytes, range);
                self.record_fs_observation_present(&rel_path, &slice.sha256);
                (
                    format!(
                        "file: {path_str} ({lang}total_lines={}, sha256={})\n{}",
                        slice.total_lines, slice.sha256, slice.content
                    ),
                    false,
                    0,
                )
            }
            Err(e) => {
                if matches!(e, ac_backend::FsError::NotFound(_)) {
                    self.record_fs_observation_absent(&rel_path);
                }
                (format!("read_file failed: {e}"), true, 1)
            }
        }
    }

    /// BUG-3: `write_file` on a workspace without `LOCAL_FS` writes through `WorkspaceFs` (SftpFs);
    /// the stale-version guard hashes the REMOTE file, never the local placeholder.
    async fn exec_write_file_remote(
        &mut self,
        path_str: &str,
        content: &str,
    ) -> (String, bool, i32) {
        let wp = match self.resolve_ws_path_from_cwd(path_str) {
            Ok(p) => p,
            Err(e) => return (e, true, 1),
        };
        let rel_path = wp.as_str().to_string();
        let fs = self.active_workspace_fs();
        let current = match fs.read(&wp).await {
            Ok(bytes) => Some(bytes),
            Err(ac_backend::FsError::NotFound(_)) => None,
            Err(e) => {
                return (
                    format!("write_file failed: cannot read remote '{rel_path}': {e}"),
                    true,
                    1,
                )
            }
        };
        let obs_warn = match self.check_fs_observation_with(
            &rel_path,
            "write",
            || current.clone(),
            || current.is_some(),
        ) {
            Ok(w) => w.unwrap_or_default(),
            Err(e) => return (e, true, 1),
        };
        let before = current
            .as_deref()
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default();
        let (lines_added, lines_removed) = compute_line_add_del(&before, content);
        let total_lines = content.lines().count();
        match fs.write_atomic(&wp, content.as_bytes()).await {
            Ok(()) => {
                let new_sha = sha256_hex(content.as_bytes());
                self.record_fs_observation_present(&rel_path, &new_sha);
                self.record_replay_edit("Write", &rel_path, before, content.to_string());
                (
                    format!(
                        "Wrote {total_lines} lines ({} bytes) to {path_str} (+{lines_added} -{lines_removed} lines){obs_warn}",
                        content.len()
                    ),
                    false,
                    0,
                )
            }
            Err(e) => (format!("write_file failed: {e}"), true, 1),
        }
    }

    async fn exec_web_fetch(&self, args: &Value, cancel: CancellationToken) -> (String, bool, i32) {
        let Some(url) = args.get("url").and_then(Value::as_str) else {
            return ("missing required argument 'url'".into(), true, 1);
        };
        let req = WebFetchRequest {
            url: url.to_string(),
            timeout_secs: args.get("timeout_secs").and_then(Value::as_u64),
            max_bytes: args
                .get("max_bytes")
                .and_then(Value::as_u64)
                .map(|n| n as usize),
            format: args
                .get("format")
                .and_then(Value::as_str)
                .map(str::to_string),
        };
        let res = tokio::select! {
            _ = cancel.cancelled() => return ("web_fetch cancelled.".into(), true, 130),
            r = web_fetch(&req) => r,
        };
        match res {
            Ok(resp) => {
                let title_line = resp
                    .title
                    .as_deref()
                    .map(|t| format!("title: {t}\n"))
                    .unwrap_or_default();
                let trunc_note = if resp.truncated { " [truncated]" } else { "" };
                let safe_body = neutralize_prompt_injection_markers(&resp.content);
                (
                    format!(
                        "url: {}\nstatus: {} ({}, {} bytes{trunc_note}, redirects={})\n{title_line}\n{safe_body}",
                        resp.final_url,
                        resp.status_code,
                        resp.content_type,
                        resp.bytes_read,
                        resp.redirects_followed,
                    ),
                    resp.status_code >= 400,
                    if resp.status_code >= 400 { 1 } else { 0 },
                )
            }
            Err(e) => (format!("web_fetch failed: {e}"), true, 1),
        }
    }

    async fn exec_web_search(
        &self,
        args: &Value,
        cancel: CancellationToken,
    ) -> (String, bool, i32) {
        let Some(query) = args.get("query").and_then(Value::as_str) else {
            return ("missing required argument 'query'".into(), true, 1);
        };
        let req = WebSearchRequest {
            query: query.to_string(),
            max_results: args
                .get("max_results")
                .and_then(Value::as_u64)
                .map(|n| n as usize),
            provider: args
                .get("provider")
                .and_then(Value::as_str)
                .map(str::to_string),
            timeout_secs: args.get("timeout_secs").and_then(Value::as_u64),
        };
        let res = tokio::select! {
            _ = cancel.cancelled() => return ("web_search cancelled.".into(), true, 130),
            r = async {
                if let Some(ref cfg) = self.web_search_config {
                    web_search_with_config(&req, cfg).await
                } else {
                    web_search(&req).await
                }
            } => r,
        };
        match res {
            Ok(resp) => {
                if resp.results.is_empty() {
                    return (
                        format!(
                            "No web search results found via '{}' for '{}'.",
                            resp.provider, resp.query
                        ),
                        false,
                        0,
                    );
                }
                let mut lines = vec![format!(
                    "Web search results via {} ({} hits for '{}'):",
                    resp.provider,
                    resp.results.len(),
                    resp.query
                )];
                for (i, item) in resp.results.iter().enumerate() {
                    let date = item
                        .published_date
                        .as_deref()
                        .map(|d| format!(" ({d})"))
                        .unwrap_or_default();
                    let snippet = neutralize_prompt_injection_markers(&item.snippet);
                    lines.push(format!(
                        "{}. {}{date}\n   URL: {}\n   {}",
                        i + 1,
                        neutralize_prompt_injection_markers(&item.title),
                        item.url,
                        snippet
                    ));
                }
                (lines.join("\n"), false, 0)
            }
            Err(e) => (format!("web_search failed: {e}"), true, 1),
        }
    }

    /// P2-03 (I-5): on a remote workspace the job output lives on the remote host and is read
    /// through `WorkspaceFs`; the local `JobRegistry` is never consulted.
    async fn exec_remote_job_output(&self, args: &Value) -> (String, bool, i32) {
        let Some(job_id) = args.get("job_id").and_then(Value::as_str) else {
            return ("missing required argument 'job_id'".into(), true, 1);
        };
        if let Err(e) = self.known_remote_job(job_id) {
            return (format!("job_output failed: {e}"), true, 1);
        }
        let cursor = |key: &str| {
            args.get(key)
                .and_then(Value::as_u64)
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or(0)
        };
        let (stdout_cursor, stderr_cursor) = (cursor("stdout_cursor"), cursor("stderr_cursor"));
        let max_chars = args
            .get("max_chars")
            .and_then(Value::as_u64)
            .and_then(|v| usize::try_from(v).ok())
            .unwrap_or(16_384)
            .clamp(64, crate::remote_jobs::MAX_OUTPUT_CHUNK);
        let fs = self.active_workspace_fs();
        // Status first, then output: the output returned is never older than the status.
        let Some(entry) = crate::remote_jobs::refresh(fs.as_ref(), &self.remote_jobs, job_id).await
        else {
            return (
                format!("job_output failed: background job '{job_id}' not found"),
                true,
                1,
            );
        };
        let out_bytes = crate::remote_jobs::read_job_file(fs.as_ref(), job_id, "stdout").await;
        let err_bytes = crate::remote_jobs::read_job_file(fs.as_ref(), job_id, "stderr").await;
        let (stdout, next_stdout_cursor) =
            crate::remote_jobs::slice_output(&out_bytes, stdout_cursor, max_chars);
        let (stderr, next_stderr_cursor) =
            crate::remote_jobs::slice_output(&err_bytes, stderr_cursor, max_chars);
        let mut body = format!(
            "job_id={} status={} running={} exit_code={:?} next_stdout_cursor={} next_stderr_cursor={}",
            entry.job_id,
            entry.status.as_str(),
            entry.status == JobStatus::Running,
            entry.exit_code,
            next_stdout_cursor,
            next_stderr_cursor
        );
        if !stdout.is_empty() {
            body.push_str("\n[stdout]\n");
            body.push_str(&stdout);
        }
        if !stderr.is_empty() {
            body.push_str("\n[stderr]\n");
            body.push_str(&stderr);
        }
        if entry.status != JobStatus::Running {
            self.emit_background_jobs_changed();
        }
        (body, false, 0)
    }

    async fn exec_remote_job_list(&self) -> (String, bool, i32) {
        let fs = self.active_workspace_fs();
        for job_id in self.remote_jobs.running_ids() {
            let _ = crate::remote_jobs::refresh(fs.as_ref(), &self.remote_jobs, &job_id).await;
        }
        let jobs = self.remote_jobs.list();
        if jobs.is_empty() {
            return (
                "No background jobs recorded in this session.".into(),
                false,
                0,
            );
        }
        let lines: Vec<String> = jobs
            .iter()
            .map(|j| {
                format!(
                    "- {} [{}] exit={:?} stdout={}B stderr={}B cwd={} cmd=`{}` (remote)",
                    j.job_id,
                    j.status.as_str(),
                    j.exit_code,
                    j.stdout_bytes,
                    j.stderr_bytes,
                    j.cwd,
                    j.command
                )
            })
            .collect();
        (lines.join("\n"), false, 0)
    }

    async fn exec_job_output(&self, args: &Value) -> (String, bool, i32) {
        if self.uses_remote_workspace_fs() {
            return self.exec_remote_job_output(args).await;
        }
        let Some(job_id) = args.get("job_id").and_then(Value::as_str) else {
            return ("missing required argument 'job_id'".into(), true, 1);
        };
        let stdout_cursor = args
            .get("stdout_cursor")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;
        let stderr_cursor = args
            .get("stderr_cursor")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;
        let max_chars = args
            .get("max_chars")
            .and_then(Value::as_u64)
            .unwrap_or(16_384) as usize;
        match self
            .job_registry
            .read_output(job_id, stdout_cursor, stderr_cursor, max_chars)
        {
            Ok(chunk) => {
                let mut body = format!(
                    "job_id={} status={} running={} exit_code={:?} next_stdout_cursor={} next_stderr_cursor={}",
                    chunk.job_id,
                    chunk.status.as_str(),
                    chunk.running,
                    chunk.exit_code,
                    chunk.next_stdout_cursor,
                    chunk.next_stderr_cursor
                );
                if chunk.stdout_dropped_bytes > 0 || chunk.stderr_dropped_bytes > 0 {
                    body.push_str(&format!(
                        " (dropped stdout={} B, stderr={} B)",
                        chunk.stdout_dropped_bytes, chunk.stderr_dropped_bytes
                    ));
                }
                if !chunk.stdout.is_empty() {
                    body.push_str("\n[stdout]\n");
                    body.push_str(&chunk.stdout);
                }
                if !chunk.stderr.is_empty() {
                    body.push_str("\n[stderr]\n");
                    body.push_str(&chunk.stderr);
                }
                (body, false, 0)
            }
            Err(e) => (format!("job_output failed: {e}"), true, 1),
        }
    }

    async fn exec_job_list(&self) -> (String, bool, i32) {
        if self.uses_remote_workspace_fs() {
            return self.exec_remote_job_list().await;
        }
        let jobs = self.job_registry.list_jobs();
        if jobs.is_empty() {
            return (
                "No background jobs recorded in this session.".into(),
                false,
                0,
            );
        }
        let lines: Vec<String> = jobs
            .into_iter()
            .map(|j| {
                format!(
                    "- {} [{}] exit={:?} stdout={}B stderr={}B cwd={} cmd=`{}`",
                    j.job_id,
                    j.status.as_str(),
                    j.exit_code,
                    j.stdout_bytes,
                    j.stderr_bytes,
                    j.cwd,
                    j.command
                )
            })
            .collect();
        (lines.join("\n"), false, 0)
    }

    async fn exec_tool_search(&self, args: &Value) -> (String, bool, i32) {
        let Some(query) = args.get("query").and_then(Value::as_str) else {
            return ("missing required argument 'query'".into(), true, 1);
        };
        let max_results = args
            .get("max_results")
            .and_then(Value::as_u64)
            .map(|n| (n as usize).clamp(1, 25));

        let mut catalog: Vec<Value> = Vec::new();
        let mut schema_by_name: HashMap<String, ToolSchema> = HashMap::new();

        let has_local_fs = self
            .backend
            .capabilities()
            .contains(ac_backend::Capabilities::LOCAL_FS);
        for def in builtin_tool_definitions() {
            if !has_local_fs && !def.remote_safe {
                continue;
            }
            let is_pruned = self.tool_prune.applied_pruned.contains(&def.name);
            catalog.push(json!({
                "name": def.name,
                "description": def.description,
                "deferred": is_pruned,
            }));
            schema_by_name.insert(
                def.name.clone(),
                ToolSchema {
                    name: def.name,
                    description: def.description,
                    input_schema: def.input_schema,
                },
            );
        }

        if let Ok(deferred) = self.deferred_tool_catalog.lock() {
            for tool in deferred.iter() {
                let is_mcp =
                    ac_ported_zcode::gated::tool_search::is_mcp_tool_name(tool.name.clone())
                        .unwrap_or(false);
                let mut entry = json!({
                    "name": tool.name,
                    "description": tool.description,
                    "deferred": true,
                });
                if is_mcp {
                    if let Some(rest) = tool.name.strip_prefix("mcp__") {
                        if let Some((srv, tn)) = rest.split_once("__") {
                            entry["mcp"] = json!({ "serverName": srv, "toolName": tn });
                        }
                    }
                }
                catalog.push(entry);
                schema_by_name.insert(tool.name.clone(), tool.clone());
            }
        }

        if let Some(ref mcp) = self.mcp_manager {
            for (qualified, tool) in mcp.all_qualified_tools().await {
                if schema_by_name.contains_key(&qualified) {
                    continue;
                }
                let mut entry = json!({
                    "name": qualified,
                    "description": tool.description,
                    "deferred": true,
                });
                if let Some(rest) = qualified.strip_prefix("mcp__") {
                    if let Some((srv, tn)) = rest.split_once("__") {
                        entry["mcp"] = json!({ "serverName": srv, "toolName": tn });
                    }
                }
                catalog.push(entry);
                schema_by_name.insert(
                    qualified.clone(),
                    ToolSchema {
                        name: qualified,
                        description: tool.description,
                        input_schema: tool.input_schema,
                    },
                );
            }
        }

        match ported_engines::search_deferred_tools(query, catalog, max_results) {
            Ok(matched) => {
                if matched.is_empty() {
                    return (
                        format!("No deferred or extended tools matched query '{query}'."),
                        false,
                        0,
                    );
                }
                if let Ok(mut guard) = self.hydrated_tools.lock() {
                    for name in &matched {
                        guard.insert(name.clone());
                    }
                }
                let mut lines = vec![format!(
                    "Hydrated {} tool(s) for query '{}':",
                    matched.len(),
                    query
                )];
                for name in &matched {
                    if let Some(schema) = schema_by_name.get(name) {
                        lines.push(format!(
                            "- {}: {}\n  schema: {}",
                            schema.name, schema.description, schema.input_schema
                        ));
                    } else {
                        lines.push(format!("- {name}"));
                    }
                }
                (lines.join("\n"), false, 0)
            }
            Err(e) => (format!("tool_search failed: {e}"), true, 1),
        }
    }

    async fn exec_read_image(
        &self,
        args: &Value,
    ) -> (String, bool, i32, Vec<CanonicalContentBlock>) {
        let Some(path_str) = args.get("path").and_then(Value::as_str) else {
            return (
                "missing required argument 'path'".into(),
                true,
                1,
                Vec::new(),
            );
        };
        let max_bytes = args
            .get("max_bytes")
            .and_then(Value::as_u64)
            .unwrap_or(5 * 1024 * 1024)
            .clamp(1024, 10 * 1024 * 1024) as usize;
        // P2-03 lát 5: a workspace without LOCAL_FS reads the image through WorkspaceFs (I-5).
        let (read_res, rel_path) = match self.read_tool_file_bytes(path_str).await {
            Ok(v) => v,
            Err(e) => return (e, true, 1, Vec::new()),
        };
        let bytes = match read_res {
            Ok(b) => b,
            Err(e) => {
                return (
                    format!("read_image failed for '{path_str}': {e}"),
                    true,
                    1,
                    Vec::new(),
                )
            }
        };
        if bytes.is_empty() {
            return (
                format!("read_image failed: '{path_str}' is empty"),
                true,
                1,
                Vec::new(),
            );
        }
        if bytes.len() > max_bytes {
            return (
                format!(
                    "read_image failed: '{path_str}' ({} bytes) exceeds limit of {max_bytes} bytes",
                    bytes.len()
                ),
                true,
                1,
                Vec::new(),
            );
        }
        let head = &bytes[..bytes.len().min(32)];
        let sniffed = ported_engines::sniff_attachment_raster_mime(head)
            .ok()
            .flatten();
        let Some(mime) = sniffed else {
            return (
                format!(
                    "read_image rejected '{path_str}': unrecognized raster image magic bytes (supported: PNG, JPEG, GIF, WebP)"
                ),
                true,
                1,
                Vec::new(),
            );
        };
        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        (
            format!(
                "Loaded image '{rel_path}' ({mime}, {} bytes) into vision context.",
                bytes.len()
            ),
            false,
            0,
            vec![CanonicalContentBlock::ImageBase64 {
                media_type: mime,
                data_b64: b64,
            }],
        )
    }

    fn exec_session_search(&self, args: &Value) -> (String, bool, i32) {
        let Some(query) = args.get("query").and_then(Value::as_str) else {
            return ("missing required argument 'query'".into(), true, 1);
        };
        let limit = args
            .get("limit")
            .and_then(Value::as_u64)
            .unwrap_or(10)
            .clamp(1, 50) as u32;
        match self.emitter.storage.search_sessions(query, limit) {
            Ok(hits) => {
                if hits.is_empty() {
                    return (format!("No sessions matched query '{query}'."), false, 0);
                }
                let lines: Vec<String> = hits
                    .into_iter()
                    .enumerate()
                    .map(|(i, h)| {
                        format!(
                            "{}. session_id={} | title=\"{}\" | kind={} | snippet: {}",
                            i + 1,
                            h.session_id,
                            redact_secrets(&h.title),
                            h.event_kind,
                            redact_secrets(&h.snippet)
                        )
                    })
                    .collect();
                (lines.join("\n"), false, 0)
            }
            Err(e) => (format!("session_search failed: {e}"), true, 1),
        }
    }

    fn exec_session_read(&self, args: &Value) -> (String, bool, i32) {
        let Some(session_id) = args.get("session_id").and_then(Value::as_str) else {
            return ("missing required argument 'session_id'".into(), true, 1);
        };
        let after_seq = args.get("after_seq").and_then(Value::as_u64).unwrap_or(0);
        let limit = args
            .get("limit")
            .and_then(Value::as_u64)
            .unwrap_or(60)
            .clamp(1, 200) as usize;
        let session = match self.emitter.storage.get_session(session_id) {
            Ok(Some(s)) => s,
            Ok(None) => return (format!("Session '{session_id}' not found."), true, 1),
            Err(e) => return (format!("session_read failed: {e}"), true, 1),
        };
        let events = match self.emitter.storage.replay_events(session_id, after_seq) {
            Ok(evs) => evs,
            Err(e) => return (format!("session_read replay failed: {e}"), true, 1),
        };
        let mut lines = vec![format!(
            "# Session {} ({}) — model={} state={}",
            session.id,
            redact_secrets(&session.title),
            session.model_id,
            session.state
        )];
        let mut emitted = 0usize;
        for row in events {
            if emitted >= limit {
                break;
            }
            if let Ok(decoded) = SessionEvent::decode(row.payload_proto.as_slice()) {
                match decoded.detail {
                    Some(session_event::Detail::UserPrompt(u)) if !u.text.trim().is_empty() => {
                        lines.push(format!(
                            "[seq {}] User: {}",
                            row.seq_id,
                            redact_secrets(u.text.trim())
                        ));
                        emitted += 1;
                    }
                    Some(session_event::Detail::AssistantDelta(a))
                        if !a.text_chunk.trim().is_empty() =>
                    {
                        lines.push(format!(
                            "[seq {}] Assistant: {}",
                            row.seq_id,
                            redact_secrets(a.text_chunk.trim())
                        ));
                        emitted += 1;
                    }
                    Some(session_event::Detail::ToolCompleted(tc)) => {
                        lines.push(format!(
                            "[seq {}] Tool {} (exit={}): {}",
                            row.seq_id,
                            tc.tool_name,
                            tc.exit_code,
                            redact_secrets(&tc.output_summary)
                        ));
                        emitted += 1;
                    }
                    _ => {}
                }
            }
        }
        (lines.join("\n"), false, 0)
    }

    /// Stages a reversible undo back to `target_message_id` (or the previous recorded user turn)
    /// using `ac_ported_opencode::revert_plan::build_stage_restore` + `CheckpointStore::restore_file`.
    pub async fn stage_revert_undo(
        &mut self,
        target_message_id: Option<&str>,
        include_files: bool,
    ) -> Result<(String, usize), String> {
        if self.revert_journal.is_empty() {
            return Err("No turn history recorded yet to undo.".to_string());
        }
        let target_id = match target_message_id.map(str::trim).filter(|s| !s.is_empty()) {
            Some(id) => id.to_string(),
            None => self
                .revert_journal
                .iter()
                .rev()
                .find(|e| e.role == "user")
                .or_else(|| self.revert_journal.first())
                .map(|e| e.message_id.clone())
                .ok_or_else(|| "No revert boundary available.".to_string())?,
        };

        let messages_json: Vec<Value> = self
            .revert_journal
            .iter()
            .map(|e| {
                let mut obj = json!({
                    "sessionID": self.emitter.session_id,
                    "id": e.message_id,
                    "seq": e.seq,
                    "type": e.role,
                });
                if let Some(ref cp) = e.checkpoint_id {
                    obj["snapshot"] = json!({
                        "start": cp,
                        "files": e.files,
                    });
                }
                obj
            })
            .collect();

        let captured_snap = self
            .checkpoint_snapshot("pre-revert")
            .await
            .map(|m| m.checkpoint_id)
            .map_err(|e| format!("capture pre-revert snapshot failed: {e}"))?;

        let prev_revert_val = self.active_revert.as_ref().map(|r| {
            json!({
                "messageID": r.message_id,
                "snapshot": r.original_snapshot,
                "files": r.files,
            })
        });

        let mut plan_input = json!({
            "messages": messages_json,
            "sessionID": self.emitter.session_id,
            "messageID": target_id,
            "capturedSnapshot": captured_snap,
            "files": include_files,
        });
        if let Some(prev) = prev_revert_val {
            plan_input["previousRevert"] = prev;
        }

        let plan = ported_engines::build_staged_revert_restore(plan_input)?;
        if plan.get("ok").and_then(Value::as_bool) != Some(true) {
            let err = plan
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("RevertPlanFailed");
            return Err(format!("Cannot stage undo to '{target_id}': {err}"));
        }

        let mut restored = 0usize;
        if let Some(restore_arr) = plan.get("restore").and_then(Value::as_array) {
            for item in restore_arr {
                let Some(file) = item.get("file").and_then(Value::as_str) else {
                    continue;
                };
                let Some(snap) = item.get("snapshot").and_then(Value::as_str) else {
                    continue;
                };
                if self
                    .checkpoint_restore_file(snap, file)
                    .await
                    .map_err(|e| format!("restore '{file}' from {snap} failed: {e}"))?
                {
                    restored += 1;
                }
            }
        }

        let original_snapshot = plan
            .get("original")
            .and_then(Value::as_str)
            .unwrap_or(&captured_snap)
            .to_string();
        let diff_paths: Vec<String> = plan
            .get("diffPaths")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();

        self.active_revert = Some(ActiveRevertRecord {
            message_id: target_id.clone(),
            original_snapshot,
            files: diff_paths.clone(),
        });
        // Invalidate stale FS observations after restoring files
        if let Ok(mut guard) = self.fs_observations.lock() {
            guard.clear();
        }

        Ok((
            format!(
                "Staged reversible undo to boundary '{target_id}' ({restored} file(s) restored; tracked diff paths: {}). Run /redo or revert_redo to restore.",
                if diff_paths.is_empty() {
                    "none".to_string()
                } else {
                    diff_paths.join(", ")
                }
            ),
            restored,
        ))
    }

    /// Clears the active staged undo and restores pre-undo files via
    /// `ac_ported_opencode::revert_plan::build_clear_restore`.
    pub async fn clear_revert_redo(&mut self) -> Result<(String, usize), String> {
        let current = self.active_revert.as_ref().map(|r| {
            json!({
                "messageID": r.message_id,
                "snapshot": r.original_snapshot,
                "files": r.files,
            })
        });
        let clear_plan = ported_engines::build_clear_revert_restore(current)?;
        let active = clear_plan
            .get("active")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !active {
            return Ok(("No active staged undo to redo.".to_string(), 0));
        }

        let mut restored = 0usize;
        let should_restore = clear_plan
            .get("shouldRestore")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if should_restore {
            if let Some(restore_arr) = clear_plan.get("restore").and_then(Value::as_array) {
                for item in restore_arr {
                    let Some(file) = item.get("file").and_then(Value::as_str) else {
                        continue;
                    };
                    let Some(snap) = item.get("snapshot").and_then(Value::as_str) else {
                        continue;
                    };
                    if self
                        .checkpoint_restore_file(snap, file)
                        .await
                        .map_err(|e| format!("redo restore '{file}' from {snap} failed: {e}"))?
                    {
                        restored += 1;
                    }
                }
            }
        }
        self.active_revert = None;
        if let Ok(mut guard) = self.fs_observations.lock() {
            guard.clear();
        }
        Ok((
            format!("Cleared staged undo and redid workspace state ({restored} file(s) restored)."),
            restored,
        ))
    }

    // ── P2-03 (Thiết kế §0.3 bước 2): search.rs / git.rs tools on workspaces without LOCAL_FS go
    // through WorkspaceFs (`list` / `search_text` / `git_exec`), never the local placeholder dir.

    /// P2-03 lát 3: source files of a remote workspace for the repo map, read via `WorkspaceFs`.
    /// Selection matches the local walk (`ac_tools::is_repo_map_candidate`); non-UTF-8 files are
    /// skipped like `read_to_string` does locally.
    async fn remote_repo_map_sources(&self) -> Result<Vec<(String, String)>, String> {
        let fs = self.active_workspace_fs();
        let entries = fs
            .list(&ac_backend::WsPath::root(), REMOTE_GLOB_MAX_DEPTH)
            .await
            .map_err(|e| e.to_string())?;
        let mut sources = Vec::new();
        for entry in entries {
            if sources.len() >= ac_tools::REPO_MAP_MAX_SCANNED_FILES {
                break;
            }
            let rel = entry.path.as_str();
            if entry.is_dir
                || is_skipped_listing_path(rel)
                || !ac_tools::is_repo_map_candidate(rel, entry.size)
            {
                continue;
            }
            let Ok(bytes) = fs.read(&entry.path).await else {
                continue;
            };
            let Ok(content) = String::from_utf8(bytes) else {
                continue;
            };
            sources.push((rel.to_string(), content));
        }
        Ok(sources)
    }

    /// Repo map of the ACTIVE workspace for session context (frozen start-of-session map, `@repo`
    /// mention): local walk on `LOCAL_FS` backends, `WorkspaceFs` on remote ones. A remote listing
    /// error yields an empty map (the context block is then simply omitted).
    pub async fn workspace_repo_map(
        &self,
        max_tokens: usize,
        max_files: usize,
    ) -> ac_tools::RepoMapReport {
        if !self.uses_remote_workspace_fs() {
            return build_repo_map(&self.workspace_root, max_tokens, max_files);
        }
        let sources = self.remote_repo_map_sources().await.unwrap_or_default();
        ac_tools::build_repo_map_from_sources(sources, max_tokens, max_files)
    }

    async fn run_list_dir(&self, args: &Value) -> (String, bool, i32) {
        if self.uses_remote_workspace_fs() {
            self.exec_list_dir_remote(args).await
        } else {
            self.exec_list_dir(args)
        }
    }

    async fn run_glob(&self, args: &Value) -> (String, bool, i32) {
        if self.uses_remote_workspace_fs() {
            self.exec_glob_remote(args).await
        } else {
            self.exec_glob(args)
        }
    }

    async fn run_grep(&self, args: &Value) -> (String, bool, i32) {
        if self.uses_remote_workspace_fs() {
            self.exec_grep_remote(args).await
        } else {
            self.exec_grep(args)
        }
    }

    async fn run_git_status(&self) -> (String, bool, i32) {
        if self.uses_remote_workspace_fs() {
            self.exec_git_status_remote().await
        } else {
            self.exec_git_status().await
        }
    }

    async fn run_git_diff(&self, args: &Value) -> (String, bool, i32) {
        if self.uses_remote_workspace_fs() {
            self.exec_git_diff_remote(args).await
        } else {
            self.exec_git_diff(args).await
        }
    }

    /// P2-03: `list_dir` on a remote workspace lists through `WorkspaceFs::list` (SftpFs).
    /// Output format matches the local tool (dirs first, `dir/` and `path (N B)`, relative to base).
    async fn exec_list_dir_remote(&self, args: &Value) -> (String, bool, i32) {
        let rel = args.get("path").and_then(Value::as_str).unwrap_or("");
        let depth = args
            .get("max_depth")
            .and_then(Value::as_u64)
            .unwrap_or(3)
            .clamp(1, 6) as u8;
        let base = if rel.trim().is_empty() || rel.trim() == "." {
            ac_backend::WsPath::root()
        } else {
            match self.resolve_ws_path_from_cwd(rel) {
                Ok(p) => p,
                Err(e) => return (e, true, 1),
            }
        };
        let entries = match self.active_workspace_fs().list(&base, depth).await {
            Ok(v) => v,
            Err(e) => return (format!("list_dir failed: {e}"), true, 1),
        };
        let prefix = if base.as_str().is_empty() {
            String::new()
        } else {
            format!("{}/", base.as_str())
        };
        let mut rows: Vec<(bool, String, u64)> = entries
            .into_iter()
            .filter_map(|e| {
                let full = e.path.as_str();
                let rel = full
                    .strip_prefix(prefix.as_str())
                    .unwrap_or(full)
                    .to_string();
                (!is_skipped_listing_path(&rel)).then_some((e.is_dir, rel, e.size))
            })
            .collect();
        rows.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        rows.truncate(300);
        if rows.is_empty() {
            return ("Directory is empty.".into(), false, 0);
        }
        let lines: Vec<String> = rows
            .into_iter()
            .map(|(is_dir, rel, size)| {
                if is_dir {
                    format!("{rel}/")
                } else {
                    format!("{rel} ({size} B)")
                }
            })
            .collect();
        (lines.join("\n"), false, 0)
    }

    /// Workspace-relative file paths of the remote tree (`WorkspaceFs::list`, skip dirs honoured).
    async fn remote_file_list(&self) -> Result<Vec<String>, String> {
        let entries = self
            .active_workspace_fs()
            .list(&ac_backend::WsPath::root(), REMOTE_GLOB_MAX_DEPTH)
            .await
            .map_err(|e| e.to_string())?;
        Ok(entries
            .into_iter()
            .filter(|e| !e.is_dir)
            .map(|e| e.path.as_str().to_string())
            .filter(|p| !is_skipped_listing_path(p))
            .take(REMOTE_GLOB_MAX_FILES)
            .collect())
    }

    /// P2-03: `glob` on a remote workspace matches against the `WorkspaceFs::list` file set.
    async fn exec_glob_remote(&self, args: &Value) -> (String, bool, i32) {
        let Some(pattern) = args.get("pattern").and_then(Value::as_str) else {
            return ("missing required argument 'pattern'".into(), true, 1);
        };
        let max = args
            .get("max_results")
            .and_then(Value::as_u64)
            .unwrap_or(200)
            .clamp(1, 500) as usize;
        let files = match self.remote_file_list().await {
            Ok(f) => f,
            Err(e) => return (format!("glob failed: {e}"), true, 1),
        };
        match glob_match_paths(&files, pattern, max) {
            Ok(found) if found.is_empty() => (glob_miss_message_from(&files, pattern), false, 0),
            Ok(found) => (found.join("\n"), false, 0),
            Err(e) => (format!("glob failed: {e}"), true, 1),
        }
    }

    /// P2-03: `grep` on a remote workspace runs `WorkspaceFs::search_text` on the host (rg/grep).
    async fn exec_grep_remote(&self, args: &Value) -> (String, bool, i32) {
        let Some(pattern) = args.get("pattern").and_then(Value::as_str) else {
            return ("missing required argument 'pattern'".into(), true, 1);
        };
        let mut query = ac_backend::SearchQuery::new(pattern);
        query.case_insensitive = args
            .get("case_insensitive")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        query.max_results = args
            .get("max_matches")
            .and_then(Value::as_u64)
            .unwrap_or(100)
            .clamp(1, 200) as usize;
        match self.active_workspace_fs().search_text(&query).await {
            Ok(hits) => {
                let lines: Vec<String> = hits
                    .into_iter()
                    .filter(|h| !is_skipped_listing_path(h.path.as_str()))
                    .map(|h| format!("{}:{}:{}", h.path.as_str(), h.line, h.text))
                    .collect();
                if lines.is_empty() {
                    ("No matches found.".into(), false, 0)
                } else {
                    (lines.join("\n"), false, 0)
                }
            }
            Err(e) => (format!("grep failed: {e}"), true, 1),
        }
    }

    /// P2-03: `git_status` on a remote workspace runs `git` on the host via `WorkspaceFs::git_exec`.
    async fn exec_git_status_remote(&self) -> (String, bool, i32) {
        match self
            .active_workspace_fs()
            .git_exec(&git_status_args())
            .await
        {
            Ok(out) if out.exit_code != 0 => ("Not a git repository.".into(), false, 0),
            Ok(out) => (
                format_git_status(&parse_git_status_porcelain_v2(&out.stdout)),
                false,
                0,
            ),
            Err(e) => (format!("git_status failed: {e}"), true, 1),
        }
    }

    /// P2-03: `git_diff` on a remote workspace runs `git diff` on the host via `git_exec`;
    /// the optional path is normalised through `WsPath` (I-6) before reaching git.
    async fn exec_git_diff_remote(&self, args: &Value) -> (String, bool, i32) {
        let staged = args.get("staged").and_then(Value::as_bool).unwrap_or(false);
        let rel = match args
            .get("path")
            .and_then(Value::as_str)
            .filter(|p| !p.trim().is_empty())
        {
            Some(p) => match self.resolve_ws_path_from_cwd(p) {
                Ok(wp) => Some(wp.as_str().to_string()),
                Err(e) => return (e, true, 1),
            },
            None => None,
        };
        match self
            .active_workspace_fs()
            .git_exec(&git_diff_args(rel.as_deref(), staged))
            .await
        {
            Ok(out) if out.exit_code != 0 && out.stdout.trim().is_empty() => {
                let msg: String = out.stderr.trim().chars().take(500).collect();
                (format!("git_diff failed: {msg}"), true, 1)
            }
            Ok(out) if out.stdout.trim().is_empty() => ("No diff.".into(), false, 0),
            Ok(out) => (out.stdout, false, 0),
            Err(e) => (format!("git_diff failed: {e}"), true, 1),
        }
    }

    fn exec_list_dir(&self, args: &Value) -> (String, bool, i32) {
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

    /// P2-03 lát 3 (Thiết kế §0.3: `repo_map.rs`): on a workspace without `LOCAL_FS` the source
    /// files are listed and read through `WorkspaceFs` on the host, never the local placeholder.
    async fn run_repo_map(&self, args: &Value) -> (String, bool, i32) {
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
        let report = if self.uses_remote_workspace_fs() {
            match self.remote_repo_map_sources().await {
                Ok(sources) => {
                    ac_tools::build_repo_map_from_sources(sources, max_tokens, max_files)
                }
                Err(e) => return (format!("repo_map failed: {e}"), true, 1),
            }
        } else {
            build_repo_map(&self.workspace_root, max_tokens, max_files)
        };
        if report.rendered.is_empty() {
            ("No source files indexed in workspace.".into(), false, 0)
        } else {
            (report.rendered, false, 0)
        }
    }

    fn exec_glob(&self, args: &Value) -> (String, bool, i32) {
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

    fn exec_grep(&self, args: &Value) -> (String, bool, i32) {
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
                        .map(|h| format!("{}:{}:{}", h.relative_path, h.line_number, h.line_text))
                        .collect();
                    (lines.join("\n"), false, 0)
                }
            }
            Err(e) => (format!("grep failed: {e}"), true, 1),
        }
    }

    async fn exec_git_status(&self) -> (String, bool, i32) {
        match git_status(self.backend.as_ref(), &self.workspace_root).await {
            Ok(st) => {
                if !st.is_git_repo {
                    ("Not a git repository.".into(), false, 0)
                } else {
                    (format_git_status(&st), false, 0)
                }
            }
            Err(e) => (format!("git_status failed: {e}"), true, 1),
        }
    }

    async fn exec_git_diff(&self, args: &Value) -> (String, bool, i32) {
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

    async fn exec_preview(&self, args: &Value) -> (String, bool, i32) {
        let cwd = args.get("path").and_then(Value::as_str).unwrap_or("");
        let network_blocked = args
            .get("network_blocked")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let ws_ref =
            ac_backend::WorkspaceRef::new(self.workspace_id.clone(), self.workspace_root.clone());
        let fs = self.backend.workspace_fs(&ws_ref);
        let detector = ac_backend::ProjectDetector::new();
        let report = match detector.detect(fs.as_ref()).await {
            Ok(r) => r,
            Err(err) => return (format!("preview detection failed: {err}"), true, 1),
        };
        let cwd_ws = ac_backend::WsPath::parse(cwd).unwrap_or_else(|_| ac_backend::WsPath::root());
        let active_kind = report.kind_for_cwd(&cwd_ws);
        let supported_in_tier0 = matches!(
            active_kind,
            ac_backend::ProjectKind::WebSpa | ac_backend::ProjectKind::StaticSite
        );
        let preferred_sideload: Vec<&'static str> = ac_backend::ProjectDetector::preferred_tiers(
            active_kind,
            ac_backend::DistributionFlavor::Sideload,
        )
        .into_iter()
        .map(|k| k.as_str())
        .collect();
        let preferred_play: Vec<&'static str> = ac_backend::ProjectDetector::preferred_tiers(
            active_kind,
            ac_backend::DistributionFlavor::Play,
        )
        .into_iter()
        .map(|k| k.as_str())
        .collect();

        let payload = if supported_in_tier0 {
            json!({
                "ok": true,
                "workspace_id": self.workspace_id,
                "path": cwd,
                "project_kind": active_kind,
                "supported_in_tier0": true,
                "backend": "instant",
                "network_blocked": network_blocked,
                "suggested_tiers": preferred_sideload,
                "suggested_tiers_play": preferred_play,
            })
        } else {
            json!({
                "ok": false,
                "workspace_id": self.workspace_id,
                "path": cwd,
                "project_kind": active_kind,
                "supported_in_tier0": false,
                "error_code": "UnsupportedProject",
                "unsupported_reason": format!(
                    "Project kind '{active_kind:?}' requires a full runtime backend beyond Tier 0 Instant Preview."
                ),
                "suggested_tiers": preferred_sideload,
                "suggested_tiers_play": preferred_play,
            })
        };
        (
            serde_json::to_string_pretty(&payload).unwrap_or_else(|_| payload.to_string()),
            false,
            0,
        )
    }

    fn exec_get_preview_errors(&self, args: &Value) -> (String, bool, i32) {
        let since_ms = args.get("since_ms").and_then(Value::as_i64);
        let limit = args
            .get("limit")
            .and_then(Value::as_u64)
            .unwrap_or(20)
            .clamp(1, 20) as usize;
        let all = self.preview_store.recent(&self.workspace_id, 200);
        let filtered: Vec<Value> = all
            .into_iter()
            .filter(|e| since_ms.map(|s| e.timestamp_ms >= s).unwrap_or(true))
            .rev()
            .take(limit)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(|e| {
                json!({
                    "level": e.level,
                    "message": redact_secrets(&e.message),
                    "source_url": redact_secrets(&e.source_url),
                    "line": e.line_number,
                    "timestamp_ms": e.timestamp_ms,
                })
            })
            .collect();
        let payload = json!({
            "workspace_id": self.workspace_id,
            "count": filtered.len(),
            "errors": filtered,
        });
        (
            serde_json::to_string_pretty(&payload).unwrap_or_else(|_| payload.to_string()),
            false,
            0,
        )
    }

    async fn exec_runtime_status(&self, args: &Value) -> (String, bool, i32) {
        let cwd = args.get("cwd").and_then(Value::as_str).unwrap_or("");
        let ws_ref =
            ac_backend::WorkspaceRef::new(self.workspace_id.clone(), self.workspace_root.clone());
        let fs = self.backend.workspace_fs(&ws_ref);
        let detector = ac_backend::ProjectDetector::new();
        let report = detector.detect(fs.as_ref()).await.ok();
        let cwd_ws = ac_backend::WsPath::parse(cwd).unwrap_or_else(|_| ac_backend::WsPath::root());
        let active_kind = report
            .as_ref()
            .map(|r| r.kind_for_cwd(&cwd_ws))
            .unwrap_or(ac_backend::ProjectKind::Unknown);
        let runtime_cfg = ac_backend::RuntimeConfig::load(fs.as_ref())
            .await
            .unwrap_or_default();
        let status = self.backend.status().await;
        let caps = self.backend.capabilities();
        let preferred: Vec<&'static str> = ac_backend::ProjectDetector::preferred_tiers(
            active_kind,
            ac_backend::DistributionFlavor::Sideload,
        )
        .into_iter()
        .map(|k| k.as_str())
        .collect();
        let payload = json!({
            "workspace_id": self.workspace_id,
            "backend": self.backend.kind().as_str(),
            "capabilities": caps.bits(),
            "has_local_fs": caps.contains(ac_backend::Capabilities::LOCAL_FS),
            "status": status,
            "active_kind": active_kind,
            "detected_entries": report.as_ref().map(|r| &r.projects),
            "preferred_tiers": preferred,
            "limits": runtime_cfg.runtime.limits,
        });
        (
            serde_json::to_string_pretty(&payload).unwrap_or_else(|_| payload.to_string()),
            false,
            0,
        )
    }

    fn exec_preview_console_logs(&self, args: &Value) -> (String, bool, i32) {
        let limit = args
            .get("limit")
            .and_then(Value::as_u64)
            .unwrap_or(50)
            .clamp(1, 100) as usize;
        let logs = self.preview_store.recent(&self.workspace_id, limit);
        if logs.is_empty() {
            (
                "No WebView preview console entries recorded.".into(),
                false,
                0,
            )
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

    fn exec_todoread(&self) -> (String, bool, i32) {
        let items: Vec<TodoItem> = match self
            .emitter
            .storage
            .list_session_todos(&self.emitter.session_id)
        {
            Ok(rows) if !rows.is_empty() => rows
                .into_iter()
                .map(|r| TodoItem {
                    id: r.todo_id,
                    content: r.content,
                    status: r.status,
                    priority: r.priority,
                })
                .collect(),
            _ => self.todos.clone(),
        };
        if items.is_empty() {
            return ("No todo items recorded for this session.".into(), false, 0);
        }
        let lines: Vec<String> = items
            .iter()
            .enumerate()
            .map(|(idx, item)| {
                format!(
                    "{}. [{}] ({}, priority={}) {}",
                    idx + 1,
                    item.id,
                    item.status,
                    item.priority,
                    item.content
                )
            })
            .collect();
        (lines.join("\n"), false, 0)
    }

    fn exec_memory_query(&self, args: &Value) -> (String, bool, i32) {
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
                .map(|h| format!("[{} | id={}] {}: {}", h.category, h.id, h.title, h.content))
                .collect();
            (lines.join("\n"), false, 0)
        }
    }

    async fn exec_list_mcp_resources(
        &self,
        args: &Value,
        cancel: CancellationToken,
    ) -> (String, bool, i32) {
        let Some(ref mcp) = self.mcp_manager else {
            return ("No MCP servers configured.".into(), false, 0);
        };
        let requested_server = args.get("server_id").and_then(Value::as_str);
        let include_templates = args
            .get("include_templates")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let server_ids: Vec<String> = match requested_server {
            Some(sid) if !sid.trim().is_empty() => vec![sid.trim().to_string()],
            _ => mcp.server_ids().await,
        };
        if server_ids.is_empty() {
            return ("No MCP servers registered.".into(), false, 0);
        }
        let mut lines = Vec::new();
        for sid in server_ids {
            if cancel.is_cancelled() {
                return ("list_mcp_resources cancelled.".into(), true, 130);
            }
            match tokio::time::timeout(
                Duration::from_secs(15),
                mcp.list_resources(&sid, &self.workspace_root),
            )
            .await
            {
                Ok(Ok(resources)) => {
                    for r in resources {
                        let mime = r
                            .mime_type
                            .as_deref()
                            .map(|m| format!(" [{m}]"))
                            .unwrap_or_default();
                        let desc = r
                            .description
                            .as_deref()
                            .map(|d| format!(" — {d}"))
                            .unwrap_or_default();
                        lines.push(format!("- {sid} | {} ({}){mime}{desc}", r.uri, r.name));
                    }
                }
                Ok(Err(e)) => {
                    lines.push(format!("- {sid}: resources/list error: {e}"));
                }
                Err(_) => {
                    lines.push(format!("- {sid}: resources/list timed out"));
                }
            }
            if include_templates {
                if let Ok(Ok(templates)) = tokio::time::timeout(
                    Duration::from_secs(10),
                    mcp.list_resource_templates(&sid, &self.workspace_root),
                )
                .await
                {
                    for t in templates {
                        lines.push(format!(
                            "- {sid} [template] | {} ({})",
                            t.uri_template, t.name
                        ));
                    }
                }
            }
        }
        if lines.is_empty() {
            ("No MCP resources available.".into(), false, 0)
        } else {
            (lines.join("\n"), false, 0)
        }
    }

    async fn exec_read_mcp_resource(
        &self,
        args: &Value,
        cancel: CancellationToken,
    ) -> (String, bool, i32) {
        let Some(ref mcp) = self.mcp_manager else {
            return ("No MCP servers configured.".into(), true, 1);
        };
        let Some(server_id) = args.get("server_id").and_then(Value::as_str) else {
            return ("missing required argument 'server_id'".into(), true, 1);
        };
        let Some(uri) = args.get("uri").and_then(Value::as_str) else {
            return ("missing required argument 'uri'".into(), true, 1);
        };
        let fut = tokio::time::timeout(
            Duration::from_secs(20),
            mcp.read_resource(server_id, uri, &self.workspace_root),
        );
        let res = tokio::select! {
            _ = cancel.cancelled() => return ("read_mcp_resource cancelled.".into(), true, 130),
            r = fut => r,
        };
        match res {
            Ok(Ok(contents)) => {
                if contents.is_empty() {
                    return (
                        format!("MCP resource '{uri}' returned empty content."),
                        false,
                        0,
                    );
                }
                let mut parts = Vec::new();
                for c in contents {
                    let mime = c
                        .mime_type
                        .as_deref()
                        .map(|m| format!(" ({m})"))
                        .unwrap_or_default();
                    if let Some(txt) = c.text {
                        parts.push(format!("### {}{mime}\n{txt}", c.uri));
                    } else if let Some(blob) = c.blob {
                        parts.push(format!(
                            "### {}{mime}\n[binary blob: {} base64 chars]",
                            c.uri,
                            blob.len()
                        ));
                    }
                }
                (parts.join("\n\n"), false, 0)
            }
            Ok(Err(e)) => (format!("read_mcp_resource failed: {e}"), true, 1),
            Err(_) => (
                format!("read_mcp_resource '{uri}' timed out after 20s."),
                true,
                124,
            ),
        }
    }

    async fn run_tool_inner(
        &mut self,
        turn_id: &str,
        call_id: &str,
        tool_name: &str,
        args: &Value,
        cancel: CancellationToken,
    ) -> (String, bool, i32, Vec<CanonicalContentBlock>) {
        if tool_name == "read_image" {
            return self.exec_read_image(args).await;
        }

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
            return match requester
                .request_screenshot(&self.workspace_id, max_w)
                .await
            {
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

        if tool_name.starts_with("android.") {
            let Some(ref bridge) = self.device_bridge else {
                return (
                    format!("Android device bridge unavailable for tool '{tool_name}'."),
                    true,
                    1,
                    Vec::new(),
                );
            };
            let bridge_clone = Arc::clone(bridge);
            let tname = tool_name.to_string();
            let args_str = serde_json::to_string(args).unwrap_or_else(|_| "{}".to_string());
            let fut = tokio::task::spawn_blocking(move || {
                bridge_clone.invoke_device_tool(&tname, &args_str)
            });
            let joined = tokio::select! {
                _ = cancel.cancelled() => {
                    return (format!("Device connector '{tool_name}' cancelled."), true, 130, Vec::new());
                }
                res = tokio::time::timeout(Duration::from_secs(20), fut) => res,
            };
            return match joined {
                Ok(Ok(Ok(json_out))) => (json_out, false, 0, Vec::new()),
                Ok(Ok(Err(DeviceBridgeError::NeedsPermission { permission, rationale }))) => (
                    format!(
                        "NEEDS_ANDROID_PERMISSION:{permission} — {rationale}. Ask the user to grant this permission in App Connectors."
                    ),
                    true,
                    1,
                    Vec::new(),
                ),
                Ok(Ok(Err(err))) => (err.to_string(), true, 1, Vec::new()),
                Ok(Err(join_err)) => (
                    format!("Device connector thread error: {join_err}"),
                    true,
                    1,
                    Vec::new(),
                ),
                Err(_) => (
                    format!("Device connector '{tool_name}' timed out after 20s."),
                    true,
                    124,
                    Vec::new(),
                ),
            };
        }

        if tool_name.starts_with("microsoft.") {
            let cid = connector_id_for_tool(tool_name);
            let token = self
                .connector_token_resolver
                .as_ref()
                .and_then(|resolver| resolver(&cid).or_else(|| resolver("microsoft_365")));
            let Some(access_token) = token.filter(|t| !t.trim().is_empty()) else {
                return (
                    format!(
                        "Microsoft 365 connector '{cid}' is not authorized yet. Ask the user to connect Microsoft 365 in Settings -> App Connectors."
                    ),
                    true,
                    1,
                    Vec::new(),
                );
            };
            let fut = execute_microsoft_graph_tool(tool_name, args, &access_token);
            let outcome = tokio::select! {
                _ = cancel.cancelled() => {
                    return (format!("Microsoft Graph tool '{tool_name}' cancelled."), true, 130, Vec::new());
                }
                res = fut => res,
            };
            return match outcome {
                Ok(json_out) => (json_out, false, 0, Vec::new()),
                Err(err) => (err, true, 1, Vec::new()),
            };
        }

        if tool_name.starts_with("google.") {
            let cid = connector_id_for_tool(tool_name);
            let token = self
                .connector_token_resolver
                .as_ref()
                .and_then(|resolver| resolver(&cid).or_else(|| resolver("google_workspace")));
            let Some(access_token) = token.filter(|t| !t.trim().is_empty()) else {
                return (
                    format!(
                        "Google connector '{cid}' is not authorized yet. Ask the user to connect Google Workspace in Settings -> App Connectors."
                    ),
                    true,
                    1,
                    Vec::new(),
                );
            };
            let fut = execute_google_rest_tool(tool_name, args, &access_token);
            let outcome = tokio::select! {
                _ = cancel.cancelled() => {
                    return (format!("Google API tool '{tool_name}' cancelled."), true, 130, Vec::new());
                }
                res = fut => res,
            };
            return match outcome {
                Ok(json_out) => (json_out, false, 0, Vec::new()),
                Err(err) => (err, true, 1, Vec::new()),
            };
        }

        if tool_name.starts_with("social.") {
            let cid = connector_id_for_tool(tool_name);
            let token = self
                .connector_token_resolver
                .as_ref()
                .and_then(|resolver| resolver(&cid));
            let fut = execute_social_api_tool(tool_name, args, token.as_deref());
            let outcome = tokio::select! {
                _ = cancel.cancelled() => {
                    return (format!("Social API tool '{tool_name}' cancelled."), true, 130, Vec::new());
                }
                res = fut => res,
            };
            return match outcome {
                Ok(json_out) => (json_out, false, 0, Vec::new()),
                Err(err) => (err, true, 1, Vec::new()),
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
                        format!(
                            "MCP tool '{tool_name}' returned {} image block(s).",
                            extra.len()
                        )
                    } else if summary.is_empty() {
                        format!("MCP tool '{tool_name}' succeeded with empty output.")
                    } else {
                        summary
                    };
                    (
                        display,
                        res.is_error,
                        if res.is_error { 1 } else { 0 },
                        extra,
                    )
                }
                Ok(Err(e)) => (
                    format!("MCP tool '{tool_name}' failed: {e}"),
                    true,
                    1,
                    Vec::new(),
                ),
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
            "read_file" => self.exec_read_file(args).await,
            "write_file" => {
                let Some(path_str) = args.get("path").and_then(Value::as_str) else {
                    return ("missing required argument 'path'".into(), true, 1);
                };
                let Some(content) = args.get("content").and_then(Value::as_str) else {
                    return ("missing required argument 'content'".into(), true, 1);
                };
                if self.uses_remote_workspace_fs() {
                    return self.exec_write_file_remote(path_str, content).await;
                }
                let (canonical, rel_path) = match self.resolve_path_from_cwd(path_str) {
                    Ok(v) => v,
                    Err(e) => return (e, true, 1),
                };
                let obs_warn =
                    match self.check_fs_observation_before_mutate(&rel_path, &canonical, "write") {
                        Ok(w) => w.unwrap_or_default(),
                        Err(e) => return (e, true, 1),
                    };
                let before = std::fs::read_to_string(&canonical).unwrap_or_default();
                let (lines_added, lines_removed) = compute_line_add_del(&before, content);
                let total_lines = content.lines().count();
                match self
                    .backend
                    .write_file(&canonical, content.as_bytes())
                    .await
                {
                    Ok(()) => {
                        let new_sha = sha256_hex(content.as_bytes());
                        self.record_fs_observation_present(&rel_path, &new_sha);
                        self.record_replay_edit("Write", &rel_path, before, content.to_string());
                        (
                            format!(
                                "Wrote {total_lines} lines ({} bytes) to {path_str} (+{lines_added} -{lines_removed} lines){obs_warn}",
                                content.len()
                            ),
                            false,
                            0,
                        )
                    }
                    Err(e) => (format!("write_file failed: {e}"), true, 1),
                }
            }
            "apply_patch" => {
                // P2-03 lát 6: remote workspaces read/write through WorkspaceFs (I-5).
                if self.uses_remote_workspace_fs() {
                    return self.exec_apply_patch_remote(args).await;
                }
                if let Some(patch_text) = extract_unified_patch_arg(args) {
                    return self.execute_unified_patch(patch_text).await;
                }
                let Some(path_str) = args.get("path").and_then(Value::as_str) else {
                    return (
                        "missing required argument 'patch' or 'path'".into(),
                        true,
                        1,
                    );
                };
                let Some(search) = args.get("search").and_then(Value::as_str) else {
                    return ("missing required argument 'search'".into(), true, 1);
                };
                let Some(replace) = args.get("replace").and_then(Value::as_str) else {
                    return ("missing required argument 'replace'".into(), true, 1);
                };
                let (canonical, rel_path) = match self.resolve_path_from_cwd(path_str) {
                    Ok(v) => v,
                    Err(e) => return (e, true, 1),
                };
                let obs_warn =
                    match self.check_fs_observation_before_mutate(&rel_path, &canonical, "edit") {
                        Ok(w) => w.unwrap_or_default(),
                        Err(e) => return (e, true, 1),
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
                            Ok(()) => {
                                let new_sha = sha256_hex(outcome.updated_content.as_bytes());
                                self.record_fs_observation_present(&rel_path, &new_sha);
                                self.record_replay_edit(
                                    "Edit",
                                    &rel_path,
                                    original,
                                    outcome.updated_content.clone(),
                                );
                                (
                                    format!(
                                        "Patched {path_str} (+{} -{} lines, stage={}){obs_warn}",
                                        outcome.lines_added,
                                        outcome.lines_removed,
                                        outcome.stage.as_str()
                                    ),
                                    false,
                                    0,
                                )
                            }
                            Err(e) => (format!("apply_patch write failed: {e}"), true, 1),
                        }
                    }
                    Err(e) => (format!("apply_patch failed: {e}"), true, 1),
                }
            }
            "multi_edit" => {
                // P2-03 lát 6: remote workspaces read/write through WorkspaceFs (I-5).
                if self.uses_remote_workspace_fs() {
                    return self.exec_multi_edit_remote(args).await;
                }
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
                let (canonical, rel_path) = match self.resolve_path_from_cwd(path_str) {
                    Ok(v) => v,
                    Err(e) => return (e, true, 1),
                };
                let obs_warn =
                    match self.check_fs_observation_before_mutate(&rel_path, &canonical, "edit") {
                        Ok(w) => w.unwrap_or_default(),
                        Err(e) => return (e, true, 1),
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
                            Ok(()) => {
                                let new_sha = sha256_hex(outcome.updated_content.as_bytes());
                                self.record_fs_observation_present(&rel_path, &new_sha);
                                self.record_replay_edit(
                                    "Edit",
                                    &rel_path,
                                    original,
                                    outcome.updated_content.clone(),
                                );
                                (
                                    format!(
                                        "Applied {} edits to {path_str} (+{} -{} lines){obs_warn}",
                                        outcome.edits_applied,
                                        outcome.total_lines_added,
                                        outcome.total_lines_removed
                                    ),
                                    false,
                                    0,
                                )
                            }
                            Err(e) => (format!("multi_edit write failed: {e}"), true, 1),
                        }
                    }
                    Err(e) => (format!("multi_edit failed (file unchanged): {e}"), true, 1),
                }
            }
            "list_dir" => self.run_list_dir(args).await,
            "repo_map" => self.run_repo_map(args).await,
            "glob" => self.run_glob(args).await,
            "grep" => self.run_grep(args).await,
            "shell_exec" => {
                let Some(command) = args.get("command").and_then(Value::as_str) else {
                    return ("missing required argument 'command'".into(), true, 1);
                };
                let timeout_secs = args
                    .get("timeout_secs")
                    .and_then(Value::as_u64)
                    .unwrap_or(120)
                    .clamp(1, 600);
                let run_in_background = args
                    .get("run_in_background")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let remote_ws = self.uses_remote_workspace_fs();
                let workdir_arg = args
                    .get("workdir")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                // BUG-4 (I-5/I-6): on a remote workspace the command runs on the remote host, so the
                // workdir is resolved through WsPath and checked on the REMOTE tree (never the local
                // placeholder). P2-03: background jobs run on the remote host too (`remote_jobs`).
                let mut remote_cd: Option<String> = None;
                if remote_ws {
                    if let Some(wd) = workdir_arg {
                        let ws_path = match self.resolve_ws_path_from_cwd(wd) {
                            Ok(p) => p,
                            Err(e) => return (format!("shell_exec workdir {e}"), true, 1),
                        };
                        match self.active_workspace_fs().stat(&ws_path).await {
                            Ok(entry) if entry.is_dir => {}
                            Ok(_) => {
                                return (
                                    format!("shell_exec workdir '{wd}' is not a directory on the remote workspace"),
                                    true,
                                    1,
                                );
                            }
                            Err(e) => {
                                return (
                                    format!("shell_exec workdir '{wd}' is not available on the remote workspace: {e}"),
                                    true,
                                    1,
                                );
                            }
                        }
                        if !ws_path.as_str().is_empty() {
                            remote_cd = Some(ws_path.as_str().to_string());
                        }
                    } else if let Some(rel) = self
                        .current_cwd
                        .strip_prefix(&self.workspace_root)
                        .or_else(|_| self.current_cwd.strip_prefix(self.jail.workspace_root()))
                        .ok()
                        .map(|r| r.to_string_lossy().replace('\\', "/"))
                        .filter(|r| !r.is_empty())
                    {
                        // P2-03 lát 6b: honour the remote cwd set by `cd`.
                        remote_cd = Some(rel);
                    }
                }
                let effective_cwd = if remote_ws {
                    // Remote: the workdir is applied with `cd` inside the remote shell (below).
                    self.current_cwd.clone()
                } else if let Some(wd) = workdir_arg {
                    match self.resolve_path_from_cwd(wd) {
                        Ok((p, _)) if p.is_dir() => p,
                        Ok((p, _)) => {
                            return (
                                format!("shell_exec workdir '{}' is not a directory", p.display()),
                                true,
                                1,
                            );
                        }
                        Err(e) => return (format!("shell_exec workdir {e}"), true, 1),
                    }
                } else {
                    self.current_cwd.clone()
                };
                self.log_sel("shell_exec", "shell_exec", command, "allowed");

                if run_in_background && remote_ws {
                    return self
                        .remote_job_start(command, remote_cd.as_deref(), cancel.clone())
                        .await;
                }
                if run_in_background {
                    return match self.job_registry.spawn_background(
                        command,
                        &effective_cwd,
                        BTreeMap::new(),
                    ) {
                        Ok(info) => {
                            self.emit_background_jobs_changed();
                            self.spawn_background_job_watcher(info.job_id.clone());
                            (
                                format!(
                                    "Started background job {} (status={}, cwd={}). Poll with job_output(job_id=\"{}\") or stop with job_kill.",
                                    info.job_id,
                                    info.status.as_str(),
                                    info.cwd,
                                    info.job_id
                                ),
                                false,
                                0,
                            )
                        }
                        Err(e) => (format!("shell_exec background spawn failed: {e}"), true, 1),
                    };
                }

                let script = match remote_cd.as_deref() {
                    Some(rel) => format!(
                        "cd {} && {}",
                        ac_backend::ssh::shell_escape(&format!("./{rel}")),
                        command
                    ),
                    None => command.to_string(),
                };
                let (program, shell_args) = self.shell_invocation(&script, false);

                let spec = CommandSpec {
                    program: program.clone(),
                    args: shell_args,
                    cwd: effective_cwd,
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

                        // 1. Gated MicroSkills observation (`observe_task` + `fold`) over JSONL trajectory
                        let safe_output: String =
                            redact_secrets(&combined).chars().take(8192).collect();
                        self.append_economizer_transcript_line(json!({
                            "type": "item.completed",
                            "item": {
                                "type": "command_execution",
                                "command": command,
                                "exit_code": out.exit_code,
                                "aggregated_output": safe_output,
                                "status": "completed",
                            }
                        }));
                        self.observe_and_fold_microskills();

                        // 2. Gated LoopGuard shell edit / revert target tracking
                        let edit_targets = ported_engines::gated_loopguard_shell_targets(command)
                            .unwrap_or_default();
                        let revert_targets =
                            ported_engines::gated_loopguard_shell_revert_targets(command)
                                .unwrap_or_default();
                        if !edit_targets.is_empty() || !revert_targets.is_empty() {
                            self.last_edit_step = self.turn_step_counter;
                            for target in edit_targets.iter().chain(revert_targets.iter()) {
                                *self
                                    .turn_guard
                                    .st
                                    .edit_counts
                                    .entry(target.clone())
                                    .or_insert(0) += 1;
                                *self
                                    .turn_guard
                                    .whole
                                    .edit_counts
                                    .entry(target.clone())
                                    .or_insert(0) += 1;
                            }
                        }

                        // 3. Gated LoopGuard test-runner status & verdict classification
                        let test_status_mode =
                            ported_engines::gated_loopguard_status_of_tests(command);
                        let exit_covers =
                            ported_engines::gated_loopguard_exit_status_covers(command);
                        let runner_verdict =
                            ported_engines::gated_loopguard_runner_verdict(&combined);
                        if test_status_mode.is_some() || runner_verdict.is_some() {
                            self.last_verify_step = self.turn_step_counter;
                            let failed = match runner_verdict {
                                Some(v) => v,
                                None => {
                                    if exit_covers {
                                        out.exit_code != 0
                                    } else {
                                        out.exit_code != 0 || out.timed_out
                                    }
                                }
                            };
                            self.last_verify_failed = failed;
                            self.turn_guard.st.test_runs =
                                self.turn_guard.st.test_runs.saturating_add(1);
                            self.turn_guard.whole.test_runs =
                                self.turn_guard.whole.test_runs.saturating_add(1);
                        }

                        // 4. Structured crash diagnostics on phantom kill / signal exit / OOM
                        let exit_cause = ac_ported_zcode::gated::crash_diagnostic::classify_agent_process_exit_cause(
                            Some(f64::from(out.exit_code)),
                        )
                        .ok()
                        .flatten();
                        if out.suspected_phantom_kill
                            || out.exit_code < 0
                            || out.exit_code >= 128
                            || exit_cause.is_some()
                        {
                            let stderr_lines: Vec<String> = out
                                .stderr
                                .lines()
                                .rev()
                                .take(25)
                                .map(str::to_string)
                                .collect::<Vec<_>>()
                                .into_iter()
                                .rev()
                                .collect();
                            let diag = ported_engines::build_process_exit_crash_diagnostic(
                                Some(out.exit_code),
                                &stderr_lines,
                                &self.workspace_root,
                            );
                            self.emit_agent_event(AgentEvent::CrashDiagnostic {
                                turn_id: turn_id.to_string(),
                                source: "shell_exec".to_string(),
                                diagnostic: diag,
                            });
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
                        (
                            msg,
                            out.exit_code != 0 || out.timed_out || out.cancelled,
                            out.exit_code,
                        )
                    }
                    Err(e) => {
                        let err_text = e.to_string();
                        let io_err = std::io::Error::other(err_text.clone());
                        let spawn_diag = diagnose_runner_spawn_error(
                            &io_err,
                            Some(&program),
                            &self.workspace_root,
                        );
                        if spawn_diag.is_runner_failure {
                            self.turn_had_fatal_error = true;
                        }
                        let crash_diag = ported_engines::build_process_spawn_crash_diagnostic(
                            &program,
                            spawn_diag.error_code.as_deref(),
                            &err_text,
                            &self.workspace_root,
                        );
                        self.emit_agent_event(AgentEvent::CrashDiagnostic {
                            turn_id: turn_id.to_string(),
                            source: "shell_exec_spawn".to_string(),
                            diagnostic: crash_diag,
                        });
                        (format!("shell_exec failed: {err_text}"), true, 1)
                    }
                }
            }
            "git_status" => self.run_git_status().await,
            "git_diff" => self.run_git_diff(args).await,
            "preview" => self.exec_preview(args).await,
            "get_preview_errors" => self.exec_get_preview_errors(args),
            "runtime_status" => self.exec_runtime_status(args).await,
            "preview_console_logs" => self.exec_preview_console_logs(args),
            "ask_user" => {
                // Support OpenCode structured `fields` validated by `form_engine::validate_fields`
                // and `form_engine::validate_answer`, while preserving 100% backwards-compatibility
                // with classic `questions` arrays.
                let structured_fields: Option<Vec<Value>> =
                    if let Some(fields_val) = args.get("fields") {
                        if let Err(err) = ported_engines::validate_form_fields(fields_val) {
                            return (format!("Invalid ask_user form schema: {err}"), true, 1);
                        }
                        fields_val.as_array().cloned()
                    } else {
                        None
                    };

                let questions = if let Some(ref fields) = structured_fields {
                    fields
                        .iter()
                        .map(|f| {
                            let key = f.get("key").and_then(Value::as_str).unwrap_or("field");
                            let prompt = f
                                .get("label")
                                .or_else(|| f.get("question"))
                                .and_then(Value::as_str)
                                .unwrap_or(key)
                                .to_string();
                            let options: Vec<String> = f
                                .get("options")
                                .and_then(Value::as_array)
                                .map(|arr| {
                                    arr.iter()
                                        .filter_map(|o| {
                                            o.as_str()
                                                .or_else(|| o.get("value").and_then(Value::as_str))
                                                .or_else(|| o.get("label").and_then(Value::as_str))
                                                .map(str::to_string)
                                        })
                                        .take(MAX_OPTIONS)
                                        .collect()
                                })
                                .unwrap_or_default();
                            let multiple =
                                f.get("type").and_then(Value::as_str) == Some("multiselect");
                            QuestionPrompt {
                                question: prompt,
                                header: key.chars().take(24).collect(),
                                options,
                                multiple,
                            }
                        })
                        .collect()
                } else {
                    match parse_ask_user_questions(args) {
                        Ok(q) => {
                            let projected_fields: Vec<Value> = q
                                .iter()
                                .enumerate()
                                .map(|(i, item)| {
                                    let ftype = if item.multiple {
                                        "multiselect"
                                    } else {
                                        "string"
                                    };
                                    let mut obj = json!({
                                        "key": format!("q{i}"),
                                        "type": ftype,
                                        "custom": true,
                                    });
                                    if !item.options.is_empty() {
                                        let opts: Vec<Value> = item
                                            .options
                                            .iter()
                                            .map(|o| json!({ "value": o, "label": o }))
                                            .collect();
                                        obj["options"] = Value::Array(opts);
                                    }
                                    obj
                                })
                                .collect();
                            if let Err(err) = ported_engines::validate_form_fields(&Value::Array(
                                projected_fields,
                            )) {
                                return (format!("Invalid ask_user questions: {err}"), true, 1);
                            }
                            q
                        }
                        Err(e) => return (e, true, 1),
                    }
                };
                let req_id = Uuid::now_v7().to_string();
                let rx = self.approval_broker.register_question(req_id.clone());
                self.emitter
                    .emit_state(turn_id, SessionState::WaitingApproval);
                self.emitter.emit(
                    turn_id,
                    "question_requested",
                    session_event::Detail::QuestionRequested(QuestionRequested {
                        request_id: req_id.clone(),
                        call_id: call_id.to_string(),
                        questions: questions.clone(),
                    }),
                );
                let answers = tokio::select! {
                    _ = cancel.cancelled() => {
                        self.approval_broker.cancel_question(&req_id);
                        return ("Question cancelled before the user answered.".into(), true, 130);
                    }
                    res = rx => res.unwrap_or(None),
                };
                self.emitter
                    .emit_state(turn_id, SessionState::ExecutingTool);
                match answers {
                    Some(a) => {
                        if let Some(ref fields) = structured_fields {
                            let mut answer_obj = serde_json::Map::new();
                            for (i, field) in fields.iter().enumerate() {
                                let Some(key) = field.get("key").and_then(Value::as_str) else {
                                    continue;
                                };
                                let Some(raw_vals) = a.get(i).filter(|v| !v.is_empty()) else {
                                    continue;
                                };
                                let ftype = field
                                    .get("type")
                                    .and_then(Value::as_str)
                                    .unwrap_or("string");
                                let coerced = match ftype {
                                    "boolean" | "external" => {
                                        match raw_vals[0].trim().to_ascii_lowercase().as_str() {
                                            "true" | "yes" | "1" => Value::Bool(true),
                                            "false" | "no" | "0" => Value::Bool(false),
                                            _ => Value::String(raw_vals[0].clone()),
                                        }
                                    }
                                    "integer" | "number" => raw_vals[0]
                                        .trim()
                                        .parse::<f64>()
                                        .ok()
                                        .and_then(serde_json::Number::from_f64)
                                        .map(Value::Number)
                                        .unwrap_or_else(|| Value::String(raw_vals[0].clone())),
                                    "multiselect" => Value::Array(
                                        raw_vals.iter().cloned().map(Value::String).collect(),
                                    ),
                                    _ => Value::String(raw_vals.join(", ")),
                                };
                                answer_obj.insert(key.to_string(), coerced);
                            }
                            let ans_val = Value::Object(answer_obj);
                            if let Err(val_err) =
                                ported_engines::validate_form_answer(fields, &ans_val)
                            {
                                return (
                                    format!("ask_user answer validation failed: {val_err}"),
                                    true,
                                    1,
                                );
                            }
                        }
                        (format_question_answers(&questions, &a), false, 0)
                    }
                    None => (
                        "The user dismissed the questions without answering. Continue with your best \
judgement, and ask again only if it is essential."
                            .into(),
                        false,
                        0,
                    ),
                }
            }
            "todowrite" => {
                let items = args
                    .get("items")
                    .or_else(|| args.get("todos"))
                    .or_else(|| args.get("steps"))
                    .or_else(|| args.get("plan"))
                    .and_then(Value::as_array);
                let Some(items) = items else {
                    return (
                        "missing required array 'items' (or 'todos')".into(),
                        true,
                        1,
                    );
                };
                let now_ms = Utc::now().timestamp_millis();
                self.todos.clear();
                let mut records = Vec::with_capacity(items.len());
                for (i, item) in items.iter().enumerate() {
                    let (id, content, raw_status, priority) = if let Some(text) = item.as_str() {
                        (
                            format!("todo-{}", i + 1),
                            text.trim().to_string(),
                            if i == 0 { "in_progress" } else { "pending" },
                            "medium".to_string(),
                        )
                    } else {
                        let id = item
                            .get("id")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_string)
                            .unwrap_or_else(|| format!("todo-{}", i + 1));
                        let content = item
                            .get("content")
                            .or_else(|| item.get("title"))
                            .or_else(|| item.get("step"))
                            .or_else(|| item.get("text"))
                            .or_else(|| item.get("activeForm"))
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        let raw_status = item
                            .get("status")
                            .and_then(Value::as_str)
                            .unwrap_or("pending");
                        let priority = item
                            .get("priority")
                            .and_then(Value::as_str)
                            .unwrap_or("medium")
                            .to_string();
                        (id, content, raw_status, priority)
                    };
                    if content.is_empty() {
                        continue;
                    }
                    let status = match raw_status.trim().to_ascii_lowercase().as_str() {
                        "in_progress" | "inprogress" | "in-progress" | "running" | "active" => {
                            "in_progress".to_string()
                        }
                        "completed" | "complete" | "done" => "completed".to_string(),
                        "cancelled" | "canceled" => "cancelled".to_string(),
                        _ => "pending".to_string(),
                    };
                    records.push(SessionTodoRecord {
                        session_id: self.emitter.session_id.clone(),
                        todo_id: id.clone(),
                        content: content.clone(),
                        status: status.clone(),
                        priority: priority.clone(),
                        position: i as i32,
                        updated_at_ms: now_ms,
                    });
                    self.todos.push(TodoItem {
                        id,
                        content,
                        status,
                        priority,
                    });
                }
                if let Err(e) = self
                    .emitter
                    .storage
                    .replace_session_todos(&self.emitter.session_id, &records)
                {
                    return (format!("todowrite storage failed: {e}"), true, 1);
                }
                self.emit_agent_event(AgentEvent::TodoUpdated {
                    session_id: self.emitter.session_id.clone(),
                    turn_id: turn_id.to_string(),
                    items: self.todos.clone(),
                });
                (
                    format!("Updated task checklist ({} items).", self.todos.len()),
                    false,
                    0,
                )
            }
            "todoread" => self.exec_todoread(),
            "memory_query" => self.exec_memory_query(args),
            "memory_save" => {
                let Some(title) = args
                    .get("title")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                else {
                    return ("missing required argument 'title'".into(), true, 1);
                };
                let Some(content) = args
                    .get("content")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                else {
                    return ("missing required argument 'content'".into(), true, 1);
                };
                if contains_potential_secret(title.as_bytes())
                    || contains_potential_secret(content.as_bytes())
                {
                    self.log_sel(
                        "memory_credential_blocked",
                        "memory_save",
                        "Blocked attempt to save credential/secret into persistent memory",
                        "blocked",
                    );
                    return (
                        "Refused to save memory entry: potential secret or credential detected."
                            .into(),
                        true,
                        1,
                    );
                }
                let category = args
                    .get("category")
                    .and_then(Value::as_str)
                    .unwrap_or("convention");
                let explicit_id = args
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                let tags: Vec<String> = args
                    .get("tags")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let full_content = if tags.is_empty() {
                    content.to_string()
                } else {
                    format!("{content} [tags: {}]", tags.join(", "))
                };
                let saved = self.memory_store.upsert(
                    explicit_id,
                    &self.workspace_id,
                    category,
                    title,
                    &full_content,
                    None,
                );
                (
                    format!(
                        "Saved memory '{}' (id={}).",
                        saved.item.title, saved.item.id
                    ),
                    false,
                    0,
                )
            }
            "memory_forget" => {
                if let Some(id) = args
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    if self.memory_store.delete_memory(id) {
                        (format!("Deleted memory entry '{id}'."), false, 0)
                    } else {
                        (format!("Memory entry '{id}' not found."), true, 1)
                    }
                } else if let Some(query) = args
                    .get("query")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let removed = self.memory_store.delete_matching(&self.workspace_id, query);
                    if removed.is_empty() {
                        (
                            format!("No memory entries matched query '{query}'."),
                            false,
                            0,
                        )
                    } else {
                        (
                            format!(
                                "Deleted {} memory entries matching '{query}': {}",
                                removed.len(),
                                removed.join(", ")
                            ),
                            false,
                            0,
                        )
                    }
                } else {
                    (
                        "memory_forget requires either 'id' or 'query'".into(),
                        true,
                        1,
                    )
                }
            }
            "list_mcp_resources" => self.exec_list_mcp_resources(args, cancel).await,
            "read_mcp_resource" => self.exec_read_mcp_resource(args, cancel).await,
            "use_skill" => {
                let Some(skill_name) = args.get("name").and_then(Value::as_str) else {
                    return ("missing required argument 'name'".into(), true, 1);
                };
                let norm = skill_name.trim().to_ascii_lowercase();
                if self.disabled_skills.contains(&norm) {
                    return (
                        format!("use_skill failed: skill '{skill_name}' is currently disabled"),
                        true,
                        1,
                    );
                }
                let mut extra_dirs = self.plugins.plugin_skill_dirs();
                extra_dirs.extend(self.extra_skill_dirs.iter().cloned());
                // FIX-3 (I-5): on a remote workspace skills are discovered on the host via WorkspaceFs.
                let loaded = if self.uses_remote_workspace_fs() {
                    let fs = self.active_workspace_fs();
                    load_skill_content_remote(fs.as_ref(), skill_name, &extra_dirs).await
                } else {
                    load_skill_content_with_extra_dirs(
                        &self.workspace_root,
                        skill_name,
                        &extra_dirs,
                    )
                };
                match loaded {
                    Ok(content) => {
                        self.activated_skills.insert(norm, content.clone());
                        (content, false, 0)
                    }
                    Err(e) => (format!("use_skill failed: {e}"), true, 1),
                }
            }
            "delegate_subagent" => {
                self.run_delegate_subagent(turn_id, call_id, args, cancel)
                    .await
            }
            "web_fetch" => self.exec_web_fetch(args, cancel).await,
            "web_search" => self.exec_web_search(args, cancel).await,
            "job_output" => self.exec_job_output(args).await,
            "job_list" => self.exec_job_list().await,
            "job_kill" => {
                let Some(job_id) = args.get("job_id").and_then(Value::as_str) else {
                    return ("missing required argument 'job_id'".into(), true, 1);
                };
                let res = if self.uses_remote_workspace_fs() {
                    self.remote_job_kill(job_id).await
                } else {
                    self.job_registry.kill_job(job_id)
                };
                match res {
                    Ok(info) => {
                        self.emit_background_jobs_changed();
                        (
                            format!(
                                "Terminated background job {} (status={}).",
                                info.job_id,
                                info.status.as_str()
                            ),
                            false,
                            0,
                        )
                    }
                    Err(e) => (format!("job_kill failed: {e}"), true, 1),
                }
            }
            "cd" => {
                let Some(path_str) = args.get("path").and_then(Value::as_str) else {
                    return ("missing required argument 'path'".into(), true, 1);
                };
                // P2-03 lát 6b: remote workspaces validate the directory on the host (I-5).
                if self.uses_remote_workspace_fs() {
                    return self.exec_cd_remote(path_str).await;
                }
                match self.resolve_path_from_cwd(path_str) {
                    Ok((canonical, rel_path)) => {
                        if !canonical.is_dir() {
                            return (
                                format!("cd failed: '{}' is not an existing directory", path_str),
                                true,
                                1,
                            );
                        }
                        self.current_cwd = canonical;
                        let display_rel = if rel_path.is_empty() {
                            "."
                        } else {
                            rel_path.as_str()
                        };
                        (
                            format!("Changed working directory to '{display_rel}'."),
                            false,
                            0,
                        )
                    }
                    Err(e) => (format!("cd failed: {e}"), true, 1),
                }
            }
            "cancel" => {
                let reason = args
                    .get("reason")
                    .and_then(Value::as_str)
                    .unwrap_or("requested by agent");
                if let Some(job_id) = args
                    .get("job_id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let res = if self.uses_remote_workspace_fs() {
                        self.remote_job_kill(job_id).await
                    } else {
                        self.job_registry.kill_job(job_id)
                    };
                    match res {
                        Ok(info) => (
                            format!("Cancelled job {} ({reason}).", info.job_id),
                            false,
                            0,
                        ),
                        Err(e) => (format!("cancel failed: {e}"), true, 1),
                    }
                } else {
                    let kill_all = args
                        .get("cancel_all_jobs")
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    let killed = if kill_all {
                        self.job_registry.kill_all() + self.kill_all_remote_jobs().await
                    } else {
                        0
                    };
                    self.turn_aborted = true;
                    (
                        format!("Cancellation acknowledged ({reason}; {killed} background job(s) stopped)."),
                        false,
                        0,
                    )
                }
            }
            "enter_plan_mode" => {
                let _ = resolve_plan_mode_transition(
                    "enter_plan_mode",
                    &self.active_mode,
                    Some(self.active_mode == "plan"),
                );
                let reason = args
                    .get("reason")
                    .and_then(Value::as_str)
                    .unwrap_or("planning changes before implementation");
                self.active_mode = "plan".to_string();
                self.policy.read_only_mode = true;
                // FIX-2: a remote workspace has no local disk. The plans dir is created on the host by
                // WorkspaceFs::write_atomic (ensure_parent_dirs) when exit_plan_mode writes the plan.
                if !self.uses_remote_workspace_fs() {
                    let plans_dir = self.workspace_root.join(".androidcode").join("plans");
                    let _ = std::fs::create_dir_all(&plans_dir);
                }
                (
                    format!(
                        "Entered plan mode ({reason}). Edits are now restricted strictly to '.androidcode/plans/*'; call exit_plan_mode when ready for review."
                    ),
                    false,
                    0,
                )
            }
            "exit_plan_mode" => {
                let plan_active = self.active_mode.eq_ignore_ascii_case("plan");
                if let Ok(Some(dec)) = resolve_plan_mode_transition(
                    "exit_plan_mode",
                    &self.active_mode,
                    Some(plan_active),
                ) {
                    if dec.get("behavior").and_then(Value::as_str) == Some("deny") {
                        let msg = dec
                            .get("reason")
                            .and_then(Value::as_str)
                            .unwrap_or("ExitPlanMode can only be used while plan mode is active");
                        return (msg.to_string(), true, 126);
                    }
                }
                let title = args
                    .get("plan_title")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Implementation Plan")
                    .to_string();
                let summary = args
                    .get("summary")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let requested_path = args
                    .get("plan_path")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                let provided_content = args
                    .get("plan_content")
                    .and_then(Value::as_str)
                    .map(str::to_string);

                let mut final_plan_path = requested_path.clone();
                let mut final_content = String::new();

                if let Some(ref p) = requested_path {
                    if !is_plan_artifact_path(p) {
                        return (
                            format!(
                                "exit_plan_mode rejected plan_path '{p}': must reside inside '.androidcode/plans/*'"
                            ),
                            true,
                            1,
                        );
                    }
                }

                if let Some(body) = provided_content {
                    let target_rel = final_plan_path.clone().unwrap_or_else(|| {
                        let slug: String = title
                            .chars()
                            .map(|c| {
                                if c.is_ascii_alphanumeric() {
                                    c.to_ascii_lowercase()
                                } else {
                                    '-'
                                }
                            })
                            .collect();
                        let clean_slug = slug.trim_matches('-');
                        let fname = if clean_slug.is_empty() {
                            "plan"
                        } else {
                            clean_slug
                        };
                        format!(".androidcode/plans/{fname}.md")
                    });
                    if !is_plan_artifact_path(&target_rel) {
                        return (
                            format!("exit_plan_mode invalid plan path '{target_rel}'"),
                            true,
                            1,
                        );
                    }
                    // FIX-2 (I-5): on a remote workspace the plan is written on the host through WorkspaceFs.
                    let rel_saved = if self.uses_remote_workspace_fs() {
                        let wp = match self.resolve_ws_path_from_cwd(&target_rel) {
                            Ok(wp) => wp,
                            Err(e) => return (format!("exit_plan_mode {e}"), true, 1),
                        };
                        if let Err(e) = self
                            .active_workspace_fs()
                            .write_atomic(&wp, body.as_bytes())
                            .await
                        {
                            return (format!("exit_plan_mode write failed: {e}"), true, 1);
                        }
                        wp.as_str().to_string()
                    } else {
                        let (canonical, rel_saved) = match self.resolve_path_from_cwd(&target_rel) {
                            Ok(v) => v,
                            Err(e) => return (format!("exit_plan_mode {e}"), true, 1),
                        };
                        if let Err(e) = self.backend.write_file(&canonical, body.as_bytes()).await {
                            return (format!("exit_plan_mode write failed: {e}"), true, 1);
                        }
                        rel_saved
                    };
                    final_plan_path = Some(rel_saved);
                    final_content = body;
                } else if let Some(ref p) = final_plan_path {
                    if self.uses_remote_workspace_fs() {
                        if let Ok(wp) = self.resolve_ws_path_from_cwd(p) {
                            if let Ok(bytes) = self.active_workspace_fs().read(&wp).await {
                                final_content = String::from_utf8_lossy(&bytes).into_owned();
                            }
                        }
                    } else if let Ok((canonical, _)) = self.resolve_path_from_cwd(p) {
                        final_content = std::fs::read_to_string(&canonical).unwrap_or_default();
                    }
                }

                self.emit_agent_event(AgentEvent::PlanReviewRequested {
                    session_id: self.emitter.session_id.clone(),
                    turn_id: turn_id.to_string(),
                    title: title.clone(),
                    plan_path: final_plan_path.clone(),
                    summary: summary.clone(),
                    content: final_content,
                });

                self.active_mode = "build".to_string();
                self.policy.read_only_mode = self.permission_read_only;

                (
                    format!(
                        "Exited plan mode and submitted '{}' for review (plan_path={}).",
                        title,
                        final_plan_path.as_deref().unwrap_or("inline")
                    ),
                    false,
                    0,
                )
            }
            "tool_search" => self.exec_tool_search(args).await,
            "present" => {
                let title = args
                    .get("title")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Deliverables")
                    .to_string();
                let summary = args
                    .get("summary")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let raw_items = args
                    .get("deliverables")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let mut deliverables = Vec::with_capacity(raw_items.len());
                for item in raw_items {
                    let path_opt = item.get("path").and_then(Value::as_str);
                    let mut entry = item.clone();
                    if let Some(p) = path_opt {
                        // FIX-2 (I-5): `exists` is answered by the host that owns the workspace.
                        let resolved: Result<(String, bool), String> = if self
                            .uses_remote_workspace_fs()
                        {
                            match self.resolve_ws_path_from_cwd(p) {
                                Ok(wp) => {
                                    let exists = self.active_workspace_fs().stat(&wp).await.is_ok();
                                    Ok((wp.as_str().to_string(), exists))
                                }
                                Err(e) => Err(e),
                            }
                        } else {
                            self.resolve_path_from_cwd(p)
                                .map(|(canonical, rel)| (rel, canonical.exists()))
                        };
                        match resolved {
                            Ok((rel_path, exists)) => {
                                let (mime, kind) = gated_classify_artifact(&rel_path)
                                    .unwrap_or((None, "file".to_string()));
                                if let Some(obj) = entry.as_object_mut() {
                                    obj.insert("path".into(), Value::String(rel_path));
                                    obj.insert("exists".into(), Value::Bool(exists));
                                    obj.insert("kind".into(), Value::String(kind));
                                    if let Some(m) = mime {
                                        obj.insert("mime".into(), Value::String(m));
                                    }
                                }
                            }
                            Err(e) => {
                                return (
                                    format!("present rejected deliverable path '{p}': {e}"),
                                    true,
                                    1,
                                );
                            }
                        }
                    }
                    deliverables.push(entry);
                }
                let count = deliverables.len();
                self.emit_agent_event(AgentEvent::DeliverablesPresented {
                    session_id: self.emitter.session_id.clone(),
                    turn_id: turn_id.to_string(),
                    title: title.clone(),
                    summary: summary.clone(),
                    deliverables,
                });
                (
                    format!("Presented '{title}' ({count} deliverable(s))."),
                    false,
                    0,
                )
            }
            "session_search" => self.exec_session_search(args),
            "session_read" => self.exec_session_read(args),
            "revert_stage" => {
                let target_id = args.get("message_id").and_then(Value::as_str);
                let include_files = args.get("files").and_then(Value::as_bool).unwrap_or(true);
                match self.stage_revert_undo(target_id, include_files).await {
                    Ok((msg, _)) => (msg, false, 0),
                    Err(e) => (e, true, 1),
                }
            }
            "revert_redo" => match self.clear_revert_redo().await {
                Ok((msg, _)) => (msg, false, 0),
                Err(e) => (e, true, 1),
            },
            "lsp" => self.exec_lsp(args).await,
            "open_document" => self.exec_open_document(args).await,
            "search_document" => self.exec_search_document(args).await,
            "propose_change" => self.exec_propose_change(turn_id, args),
            "work_brief" => self.exec_work_brief(args),
            "work_report" => self.exec_work_report(args),
            "team_task_create" => self.exec_team_task_create(args),
            "team_task_list" => self.exec_team_task_list(args),
            "team_task_update" => self.exec_team_task_update(args),
            "timeline_tasks" => self.exec_timeline_tasks(args),
            "cron_create" => self.exec_cron_create(args),
            "cron_list" => self.exec_cron_list(),
            "cron_delete" => self.exec_cron_delete(args),
            "enter_worktree" => self.exec_enter_worktree(args).await,
            "exit_worktree" => self.exec_exit_worktree(args).await,
            "ralph" => self.exec_ralph(args, cancel).await,
            unknown => (format!("Unknown tool '{unknown}'"), true, 1),
        }
    }

    async fn exec_lsp(&self, args: &Value) -> (String, bool, i32) {
        let Some(op_raw) = args.get("operation").and_then(Value::as_str) else {
            return (
                "lsp requires 'operation' (goToDefinition|findReferences|hover|diagnostics)".into(),
                true,
                1,
            );
        };
        let Some(operation) = LspOperation::parse(op_raw) else {
            return (format!("unsupported lsp operation '{op_raw}'"), true, 1);
        };
        let Some(path_raw) = args.get("path").and_then(Value::as_str) else {
            return ("lsp requires 'path'".into(), true, 1);
        };
        let (canonical, _rel) = match self.resolve_path_from_cwd(path_raw) {
            Ok(v) => v,
            Err(e) => return (e, true, 1),
        };
        let line = args.get("line").and_then(Value::as_u64).unwrap_or(1).max(1) as u32;
        let character = args
            .get("character")
            .and_then(Value::as_u64)
            .unwrap_or(1)
            .max(1) as u32;
        let timeout_ms = args
            .get("timeout_ms")
            .and_then(Value::as_u64)
            .unwrap_or(DEFAULT_LSP_TIMEOUT_MS);
        let req = LspRequest {
            operation,
            file_path: canonical,
            workspace_root: self.workspace_root.clone(),
            line,
            character,
            timeout_ms,
            server_override: None,
        };
        match run_lsp_operation(&req).await {
            Ok(res) => (
                serde_json::to_string_pretty(&res).unwrap_or(res.summary),
                false,
                0,
            ),
            Err(e) => (format!("lsp {op_raw} failed: {e}"), true, 1),
        }
    }

    async fn exec_open_document(&self, args: &Value) -> (String, bool, i32) {
        let Some(anchor) = args
            .get("anchor")
            .or_else(|| args.get("path"))
            .and_then(Value::as_str)
        else {
            return (
                "open_document requires 'anchor' (e.g. 'doc.docx#p:1-5')".into(),
                true,
                1,
            );
        };
        let path_part = anchor.split('#').next().unwrap_or(anchor).trim();
        let max_chars = args
            .get("max_chars")
            .and_then(Value::as_u64)
            .unwrap_or(16_384) as usize;
        let opened = if self.uses_remote_workspace_fs() {
            // P2-03 lát 5: read the REMOTE document through WorkspaceFs (I-5).
            match self.read_tool_file_bytes(path_part).await {
                Ok((Ok(bytes), rel)) => open_document_bytes(&bytes, &rel, anchor, max_chars),
                Ok((Err(e), rel)) => Err(format!("failed to read document '{rel}': {e}")),
                Err(e) => return (e, true, 1),
            }
        } else {
            let (canonical, rel) = match self.resolve_path_from_cwd(path_part) {
                Ok(v) => v,
                Err(e) => return (e, true, 1),
            };
            open_document_anchor(&canonical, &rel, anchor, max_chars)
        };
        match opened {
            Ok(view) => (
                serde_json::to_string_pretty(&view).unwrap_or_else(|_| {
                    format!(
                        "Opened {} ({} section(s))",
                        view.anchor,
                        view.sections.len()
                    )
                }),
                false,
                0,
            ),
            Err(e) => (format!("open_document failed: {e}"), true, 1),
        }
    }

    async fn exec_search_document(&self, args: &Value) -> (String, bool, i32) {
        let Some(path_raw) = args.get("path").and_then(Value::as_str) else {
            return ("search_document requires 'path'".into(), true, 1);
        };
        let Some(query) = args.get("query").and_then(Value::as_str) else {
            return ("search_document requires 'query'".into(), true, 1);
        };
        let max_matches = args
            .get("max_matches")
            .and_then(Value::as_u64)
            .unwrap_or(20) as usize;
        let searched = if self.uses_remote_workspace_fs() {
            // P2-03 lát 5: search the REMOTE document read through WorkspaceFs (I-5).
            if query.trim().is_empty() {
                Err("search_document query must not be empty".to_string())
            } else {
                match self.read_tool_file_bytes(path_raw).await {
                    Ok((Ok(bytes), rel)) => {
                        search_document_bytes(&bytes, &rel, query, max_matches)
                    }
                    Ok((Err(e), rel)) => Err(format!("failed to read document '{rel}': {e}")),
                    Err(e) => return (e, true, 1),
                }
            }
        } else {
            let (canonical, rel) = match self.resolve_path_from_cwd(path_raw) {
                Ok(v) => v,
                Err(e) => return (e, true, 1),
            };
            search_document_content(&canonical, &rel, query, max_matches)
        };
        match searched {
            Ok(res) => (
                serde_json::to_string_pretty(&res)
                    .unwrap_or_else(|_| format!("{} match(es)", res.hits.len())),
                false,
                0,
            ),
            Err(e) => (format!("search_document failed: {e}"), true, 1),
        }
    }

    fn exec_propose_change(&self, turn_id: &str, args: &Value) -> (String, bool, i32) {
        let action = args
            .get("action")
            .and_then(Value::as_str)
            .unwrap_or("propose");
        match action {
            "list_kinds" => {
                let kinds = list_change_card_kinds();
                (
                    serde_json::to_string_pretty(&json!({ "kinds": kinds }))
                        .unwrap_or_else(|_| format!("{} change card kinds", kinds.len())),
                    false,
                    0,
                )
            }
            "propose" => {
                let Some(kind) = args.get("kind").and_then(Value::as_str) else {
                    return ("propose_change requires 'kind'".into(), true, 1);
                };
                let params = args.get("params").cloned().unwrap_or_else(|| json!({}));
                let snapshot = args.get("snapshot").cloned().unwrap_or_else(|| json!({}));
                let context = args.get("context").cloned().unwrap_or_else(|| json!({}));
                match self.crew.propose_change(kind, &params, &snapshot, &context) {
                    Ok(rec) => {
                        self.emit_agent_event(AgentEvent::ChangeCardProposed {
                            session_id: self.emitter.session_id.clone(),
                            turn_id: turn_id.to_string(),
                            card_id: rec.card_id.clone(),
                            kind: rec.kind.clone(),
                            preview: rec.preview.clone(),
                        });
                        (
                            serde_json::to_string_pretty(&rec).unwrap_or_else(|_| {
                                format!("Proposed change card {}", rec.card_id)
                            }),
                            false,
                            0,
                        )
                    }
                    Err(e) => (format!("propose_change rejected: {e}"), true, 1),
                }
            }
            "apply" => {
                let Some(card_id) = args.get("card_id").and_then(Value::as_str) else {
                    return ("propose_change apply requires 'card_id'".into(), true, 1);
                };
                match self.crew.apply_change(card_id, args.get("evidence")) {
                    Ok(rec) => (
                        serde_json::to_string_pretty(&rec)
                            .unwrap_or_else(|_| format!("Applied change card {}", rec.card_id)),
                        false,
                        0,
                    ),
                    Err(e) => (format!("propose_change apply failed: {e}"), true, 1),
                }
            }
            "undo" => {
                let Some(card_id) = args.get("card_id").and_then(Value::as_str) else {
                    return ("propose_change undo requires 'card_id'".into(), true, 1);
                };
                match self.crew.undo_change(card_id) {
                    Ok(rec) => (
                        serde_json::to_string_pretty(&rec)
                            .unwrap_or_else(|_| format!("Undid change card {}", rec.card_id)),
                        false,
                        0,
                    ),
                    Err(e) => (format!("propose_change undo failed: {e}"), true, 1),
                }
            }
            other => (
                format!("unsupported propose_change action '{other}'"),
                true,
                1,
            ),
        }
    }

    fn exec_work_brief(&self, args: &Value) -> (String, bool, i32) {
        let now_ms = Utc::now().timestamp_millis();
        match self.crew.work_brief(args, now_ms) {
            Ok(val) => (
                serde_json::to_string_pretty(&val).unwrap_or_else(|_| val.to_string()),
                false,
                0,
            ),
            Err(e) => (format!("work_brief failed: {e}"), true, 1),
        }
    }

    fn exec_work_report(&self, args: &Value) -> (String, bool, i32) {
        let now_ms = Utc::now().timestamp_millis();
        match self
            .crew
            .work_report(&self.emitter.session_id, args, now_ms)
        {
            Ok(val) => (
                serde_json::to_string_pretty(&val).unwrap_or_else(|_| val.to_string()),
                false,
                0,
            ),
            Err(e) => (format!("work_report failed: {e}"), true, 1),
        }
    }

    fn exec_team_task_create(&self, args: &Value) -> (String, bool, i32) {
        let Some(subject) = args.get("subject").and_then(Value::as_str) else {
            return ("team_task_create requires 'subject'".into(), true, 1);
        };
        let Some(description) = args.get("description").and_then(Value::as_str) else {
            return ("team_task_create requires 'description'".into(), true, 1);
        };
        let blocked_by: Vec<String> = args
            .get("blocked_by")
            .or_else(|| args.get("blockedBy"))
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let write_scopes: Vec<String> = args
            .get("write_scopes")
            .or_else(|| args.get("writeScopes"))
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        match self
            .crew
            .team_task_create(subject, description, &blocked_by, &write_scopes)
        {
            Ok(val) => {
                let ok = val.get("ok").and_then(Value::as_bool).unwrap_or(false);
                (
                    serde_json::to_string_pretty(&val).unwrap_or_else(|_| val.to_string()),
                    !ok,
                    if ok { 0 } else { 1 },
                )
            }
            Err(e) => (format!("team_task_create failed: {e}"), true, 1),
        }
    }

    fn exec_team_task_list(&self, args: &Value) -> (String, bool, i32) {
        let task_id = args
            .get("task_id")
            .or_else(|| args.get("id"))
            .and_then(Value::as_str);
        match self.crew.team_task_list(task_id) {
            Ok(val) => {
                let ok = val.get("ok").and_then(Value::as_bool).unwrap_or(true);
                (
                    serde_json::to_string_pretty(&val).unwrap_or_else(|_| val.to_string()),
                    !ok,
                    if ok { 0 } else { 1 },
                )
            }
            Err(e) => (format!("team_task_list failed: {e}"), true, 1),
        }
    }

    fn exec_team_task_update(&self, args: &Value) -> (String, bool, i32) {
        let Some(task_id) = args
            .get("task_id")
            .or_else(|| args.get("taskId"))
            .and_then(Value::as_str)
        else {
            return ("team_task_update requires 'task_id'".into(), true, 1);
        };
        let Some(expected_rev) = args
            .get("expected_revision")
            .or_else(|| args.get("expectedRevision"))
            .and_then(Value::as_i64)
        else {
            return (
                "team_task_update requires 'expected_revision'".into(),
                true,
                1,
            );
        };
        let inferred_action = args
            .get("action")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| {
                args.get("status").and_then(Value::as_str).map(|s| match s {
                    "in_progress" => "claim".to_string(),
                    "completed" => "complete".to_string(),
                    "deleted" => "delete".to_string(),
                    "pending" => "reopen".to_string(),
                    other => other.to_string(),
                })
            })
            .or_else(|| {
                if args.get("blocked_by").is_some()
                    || args.get("blockedBy").is_some()
                    || args.get("add_blocked_by").is_some()
                {
                    Some("set_dependencies".to_string())
                } else if args.get("owner").is_some() {
                    Some("reassign".to_string())
                } else {
                    Some("edit".to_string())
                }
            })
            .unwrap_or_else(|| "edit".to_string());
        let mut req = json!({
            "taskId": task_id,
            "expectedRevision": expected_rev,
            "action": inferred_action,
        });
        if let Some(obj) = req.as_object_mut() {
            if let Some(v) = args.get("owner") {
                obj.insert("owner".into(), v.clone());
            }
            if let Some(v) = args.get("subject") {
                obj.insert("subject".into(), v.clone());
            }
            if let Some(v) = args.get("description") {
                obj.insert("description".into(), v.clone());
            }
            if let Some(v) = args
                .get("blocked_by")
                .or_else(|| args.get("blockedBy"))
                .or_else(|| args.get("add_blocked_by"))
                .or_else(|| args.get("addBlockedBy"))
            {
                obj.insert("blockedBy".into(), v.clone());
            }
            if let Some(v) = args.get("write_scopes").or_else(|| args.get("writeScopes")) {
                obj.insert("writeScopes".into(), v.clone());
            }
        }
        match self
            .crew
            .team_task_update(&self.emitter.session_id, "agent", req)
        {
            Ok(val) => {
                let ok = val.get("ok").and_then(Value::as_bool).unwrap_or(false);
                (
                    serde_json::to_string_pretty(&val).unwrap_or_else(|_| val.to_string()),
                    !ok,
                    if ok { 0 } else { 1 },
                )
            }
            Err(e) => (format!("team_task_update failed: {e}"), true, 1),
        }
    }

    fn exec_timeline_tasks(&self, args: &Value) -> (String, bool, i32) {
        let action = args
            .get("action")
            .and_then(Value::as_str)
            .unwrap_or("measure");
        let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(50) as usize;
        let res = match action {
            "patch" => {
                let patches = args.get("patches").cloned().unwrap_or_else(|| json!([]));
                let now_ms = Utc::now().timestamp_millis();
                self.crew
                    .timeline_patch(patches, now_ms, limit)
                    .map(|tasks| json!({ "ok": true, "tasks": tasks }))
            }
            "measure" => self
                .crew
                .timeline_measure(true)
                .map(|trees| json!({ "ok": true, "trees": trees })),
            "prioritize" => self
                .crew
                .timeline_prioritize(limit)
                .map(|prioritized| json!({ "ok": true, "prioritized": prioritized })),
            "history" => Ok(json!({ "ok": true, "history": self.crew.timeline_history() })),
            "periods" => self.crew.timeline_periods(),
            other => Err(format!("unsupported timeline_tasks action '{other}'")),
        };
        match res {
            Ok(val) => (
                serde_json::to_string_pretty(&val).unwrap_or_else(|_| val.to_string()),
                false,
                0,
            ),
            Err(e) => (format!("timeline_tasks failed: {e}"), true, 1),
        }
    }

    fn exec_cron_create(&self, args: &Value) -> (String, bool, i32) {
        let Some(name) = args.get("name").and_then(Value::as_str) else {
            return ("cron_create requires 'name'".into(), true, 1);
        };
        let Some(schedule) = args.get("schedule").and_then(Value::as_str) else {
            return ("cron_create requires 'schedule'".into(), true, 1);
        };
        let Some(prompt) = args.get("prompt").and_then(Value::as_str) else {
            return ("cron_create requires 'prompt'".into(), true, 1);
        };
        let tz = args
            .get("time_zone")
            .or_else(|| args.get("timeZone"))
            .and_then(Value::as_str)
            .unwrap_or("UTC");
        let now_ms = Utc::now().timestamp_millis();
        match self.crew.cron_create(name, schedule, tz, prompt, now_ms) {
            Ok(entry) => (
                serde_json::to_string_pretty(&entry).unwrap_or(entry.id),
                false,
                0,
            ),
            Err(e) => (format!("cron_create failed: {e}"), true, 1),
        }
    }

    fn exec_cron_list(&self) -> (String, bool, i32) {
        let entries = self.crew.cron_list();
        (
            serde_json::to_string_pretty(&json!({ "schedules": entries }))
                .unwrap_or_else(|_| format!("{} schedule(s)", entries.len())),
            false,
            0,
        )
    }

    fn exec_cron_delete(&self, args: &Value) -> (String, bool, i32) {
        let Some(id) = args.get("id").and_then(Value::as_str) else {
            return ("cron_delete requires 'id'".into(), true, 1);
        };
        if self.crew.cron_delete(id) {
            (format!("Deleted cron schedule '{id}'."), false, 0)
        } else {
            (format!("Cron schedule '{id}' not found."), true, 1)
        }
    }

    async fn exec_enter_worktree(&mut self, args: &Value) -> (String, bool, i32) {
        let Some(raw_name) = args.get("name").and_then(Value::as_str) else {
            return ("enter_worktree requires 'name'".into(), true, 1);
        };
        let name = raw_name.trim();
        if name.is_empty()
            || name.contains('/')
            || name.contains('\\')
            || name.contains("..")
            || name.starts_with('.')
        {
            return (
                format!(
                    "invalid worktree name '{raw_name}': use a simple alphanumeric/hyphen name"
                ),
                true,
                1,
            );
        }
        if self.uses_remote_workspace_fs() {
            return self.exec_enter_worktree_remote(name, args).await;
        }
        let target_rel = PathBuf::from(".androidcode").join("worktrees").join(name);
        let target_path = match self.jail.resolve_in_workspace(&target_rel) {
            Ok(p) => p,
            Err(e) => return (format!("worktree path rejected by jail: {e}"), true, 1),
        };
        if target_path.is_dir() {
            if self.pre_worktree_cwd.is_none() {
                self.pre_worktree_cwd = Some(self.current_cwd.clone());
            }
            self.active_worktree = Some(target_path.clone());
            self.current_cwd = target_path.clone();
            return (
                serde_json::to_string_pretty(&json!({
                    "entered": true,
                    "reused": true,
                    "path": target_path.display().to_string(),
                }))
                .unwrap_or_else(|_| {
                    format!("Entered existing worktree '{}'", target_path.display())
                }),
                false,
                0,
            );
        }
        let branch = args
            .get("branch")
            .and_then(Value::as_str)
            .map(str::to_string);
        let create_branch = args
            .get("create_branch")
            .and_then(Value::as_bool)
            .unwrap_or(branch.is_some());
        let start_ref = args
            .get("start_ref")
            .and_then(Value::as_str)
            .map(str::to_string);
        let opts = WorktreeCreateOptions {
            worktree_path: target_path.clone(),
            branch,
            start_ref,
            create_branch,
            apply_worktree_include: true,
        };
        match git_worktree_create(&*self.backend, &self.workspace_root, &opts).await {
            Ok(res) => {
                if self.pre_worktree_cwd.is_none() {
                    self.pre_worktree_cwd = Some(self.current_cwd.clone());
                }
                self.active_worktree = Some(target_path.clone());
                self.current_cwd = target_path;
                (
                    serde_json::to_string_pretty(&res).unwrap_or(res.path),
                    false,
                    0,
                )
            }
            Err(e) => (format!("enter_worktree failed: {e}"), true, 1),
        }
    }

    async fn exec_exit_worktree(&mut self, args: &Value) -> (String, bool, i32) {
        let Some(wt_path) = self.active_worktree.clone() else {
            return ("Not currently inside a worktree.".into(), true, 1);
        };
        let restore_cwd = self
            .pre_worktree_cwd
            .take()
            .unwrap_or_else(|| self.jail.workspace_root().to_path_buf());
        self.current_cwd = restore_cwd.clone();
        self.active_worktree = None;

        let remove = args.get("remove").and_then(Value::as_bool).unwrap_or(false);
        if !remove {
            return (
                serde_json::to_string_pretty(&json!({
                    "exited": true,
                    "removed": false,
                    "cwd": restore_cwd.display().to_string(),
                }))
                .unwrap_or_else(|_| format!("Exited worktree back to {}", restore_cwd.display())),
                false,
                0,
            );
        }
        let force = args.get("force").and_then(Value::as_bool).unwrap_or(false);
        let confirmed_task_ids: Vec<String> = args
            .get("confirmed_task_ids")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let opts = WorktreeRemoveOptions {
            worktree_path: wt_path,
            force,
            confirmed_task_ids,
            ..WorktreeRemoveOptions::default()
        };
        if self.uses_remote_workspace_fs() {
            return self.exit_worktree_remove_remote(opts).await;
        }
        match git_worktree_remove(
            &*self.backend,
            &self.workspace_root,
            &opts,
            &mut self.worktree_gate,
        )
        .await
        {
            Ok(res) => (
                serde_json::to_string_pretty(&res).unwrap_or(res.message.clone()),
                !res.removed,
                if res.removed { 0 } else { 1 },
            ),
            Err(e) => (format!("exit_worktree removal failed: {e}"), true, 1),
        }
    }

    /// P2-03 lát 7: `enter_worktree` on a workspace without `LOCAL_FS`. The worktree lives on the
    /// HOST under `.androidcode/worktrees/<name>`: existence is checked with `WorkspaceFs::stat`,
    /// creation runs `git worktree add` on the host and copies `.worktreeinclude` files through
    /// `WorkspaceFs` (I-5); the local placeholder disk is never touched. `current_cwd` only keeps
    /// the relative position under the placeholder root (same scheme as `cd`).
    async fn exec_enter_worktree_remote(
        &mut self,
        name: &str,
        args: &Value,
    ) -> (String, bool, i32) {
        let rel = format!(".androidcode/worktrees/{name}");
        let wp = match ac_backend::WsPath::parse(&rel) {
            Ok(p) => p,
            Err(e) => return (format!("worktree path rejected: {e}"), true, 1),
        };
        let target_path = self.workspace_root.join(wp.as_str());
        let fs = self.active_workspace_fs();
        if matches!(fs.stat(&wp).await, Ok(entry) if entry.is_dir) {
            if self.pre_worktree_cwd.is_none() {
                self.pre_worktree_cwd = Some(self.current_cwd.clone());
            }
            self.active_worktree = Some(target_path.clone());
            self.current_cwd = target_path;
            return (
                serde_json::to_string_pretty(&json!({
                    "entered": true,
                    "reused": true,
                    "path": wp.as_str(),
                }))
                .unwrap_or_else(|_| format!("Entered existing worktree '{}'", wp.as_str())),
                false,
                0,
            );
        }
        let branch = args
            .get("branch")
            .and_then(Value::as_str)
            .map(str::to_string);
        let create_branch = args
            .get("create_branch")
            .and_then(Value::as_bool)
            .unwrap_or(branch.is_some());
        let start_ref = args
            .get("start_ref")
            .and_then(Value::as_str)
            .map(str::to_string);
        let opts = WorktreeCreateOptions {
            worktree_path: PathBuf::from(wp.as_str()),
            branch,
            start_ref,
            create_branch,
            apply_worktree_include: true,
        };
        match git_worktree_create_remote(&*fs, &wp, &opts).await {
            Ok(res) => {
                if self.pre_worktree_cwd.is_none() {
                    self.pre_worktree_cwd = Some(self.current_cwd.clone());
                }
                self.active_worktree = Some(target_path.clone());
                self.current_cwd = target_path;
                (
                    serde_json::to_string_pretty(&res).unwrap_or(res.path),
                    false,
                    0,
                )
            }
            Err(e) => (format!("enter_worktree failed: {e}"), true, 1),
        }
    }

    /// P2-03 lát 7: the removal half of `exit_worktree` on a workspace without `LOCAL_FS`. The
    /// worktree path is mapped back to a workspace-relative `WsPath` (I-6); dirty check and
    /// `git worktree remove` both run on the host.
    async fn exit_worktree_remove_remote(
        &mut self,
        mut opts: WorktreeRemoveOptions,
    ) -> (String, bool, i32) {
        let wp = match self.resolve_ws_path_from_cwd(&opts.worktree_path.to_string_lossy()) {
            Ok(p) => p,
            Err(e) => return (format!("exit_worktree removal failed: {e}"), true, 1),
        };
        opts.worktree_path = PathBuf::from(wp.as_str());
        let fs = self.active_workspace_fs();
        match git_worktree_remove_remote(&*fs, &wp, &opts, &mut self.worktree_gate).await {
            Ok(res) => (
                serde_json::to_string_pretty(&res).unwrap_or(res.message.clone()),
                !res.removed,
                if res.removed { 0 } else { 1 },
            ),
            Err(e) => (format!("exit_worktree removal failed: {e}"), true, 1),
        }
    }

    async fn exec_ralph(&self, args: &Value, cancel: CancellationToken) -> (String, bool, i32) {
        let action = args
            .get("action")
            .and_then(Value::as_str)
            .unwrap_or("status");
        match action {
            "start" => {
                let objective = args
                    .get("objective")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if objective.is_empty() {
                    return ("ralph start requires non-empty 'objective'".into(), true, 1);
                }
                let verify_commands: Vec<String> = args
                    .get("verify_commands")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                let max_iterations = args
                    .get("max_iterations")
                    .and_then(Value::as_u64)
                    .unwrap_or(10)
                    .clamp(1, 50) as usize;
                let completion_promise = args
                    .get("completion_promise")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                let st = self.crew.ralph_update(|r| {
                    r.active = true;
                    r.objective = objective;
                    r.verify_commands = verify_commands;
                    r.max_iterations = max_iterations;
                    r.current_iteration = 0;
                    r.completion_promise = completion_promise;
                    r.last_status = "started".to_string();
                    r.history.clear();
                });
                (
                    serde_json::to_string_pretty(&st)
                        .unwrap_or_else(|_| "Ralph loop started.".into()),
                    false,
                    0,
                )
            }
            "verify" => {
                let state = self.crew.ralph_state();
                if !state.active {
                    return (
                        "Ralph loop is not active; call ralph(action='start') first.".into(),
                        true,
                        1,
                    );
                }
                if state.current_iteration >= state.max_iterations {
                    let st = self.crew.ralph_update(|r| {
                        r.active = false;
                        r.last_status = "max_iterations_reached".to_string();
                    });
                    return (
                        serde_json::to_string_pretty(&st)
                            .unwrap_or_else(|_| "Ralph loop reached max iterations.".into()),
                        true,
                        1,
                    );
                }
                let mut all_passed = true;
                let mut cmd_results = Vec::new();
                for cmd in &state.verify_commands {
                    let hardened = ac_sandbox::evaluate_hardened_shell_command(cmd);
                    if !hardened.allowed {
                        all_passed = false;
                        cmd_results.push(json!({
                            "command": cmd,
                            "exit_code": 126,
                            "blocked": true,
                            "reason": hardened.refusal_diagnostic,
                        }));
                        break;
                    }
                    let script = match self.remote_cwd_rel() {
                        Some(rel) => format!(
                            "cd {} && {}",
                            ac_backend::ssh::shell_escape(&format!("./{rel}")),
                            cmd
                        ),
                        None => cmd.to_string(),
                    };
                    let (prog, prog_args) = self.shell_invocation(&script, true);
                    let spec = CommandSpec {
                        program: prog,
                        args: prog_args,
                        cwd: self.current_cwd.clone(),
                        extra_env: BTreeMap::new(),
                        timeout: Duration::from_secs(120),
                        limits: ProcessLimits::default(),
                    };
                    match self.backend.exec_command(spec, cancel.child_token()).await {
                        Ok(out) => {
                            if out.exit_code != 0 {
                                all_passed = false;
                            }
                            cmd_results.push(json!({
                                "command": cmd,
                                "exit_code": out.exit_code,
                                "stdout_tail": redact_secrets(&out.stdout).chars().take(600).collect::<String>(),
                                "stderr_tail": redact_secrets(&out.stderr).chars().take(600).collect::<String>(),
                            }));
                        }
                        Err(e) => {
                            all_passed = false;
                            cmd_results.push(json!({
                                "command": cmd,
                                "exit_code": 1,
                                "error": e.to_string(),
                            }));
                        }
                    }
                }
                let note = args.get("note").and_then(Value::as_str).unwrap_or("");
                let st = self.crew.ralph_update(|r| {
                    r.current_iteration += 1;
                    if all_passed {
                        r.active = false;
                        r.last_status = "passed".to_string();
                    } else if r.current_iteration >= r.max_iterations {
                        r.active = false;
                        r.last_status = "failed_max_iterations".to_string();
                    } else {
                        r.last_status = "retry_required".to_string();
                    }
                    r.history.push(format!(
                        "iter {}: {} {}",
                        r.current_iteration,
                        r.last_status,
                        note.trim()
                    ));
                });
                (
                    serde_json::to_string_pretty(&json!({
                        "all_passed": all_passed,
                        "state": st,
                        "checks": cmd_results,
                    }))
                    .unwrap_or_else(|_| format!("ralph verify: passed={all_passed}")),
                    !all_passed,
                    if all_passed { 0 } else { 1 },
                )
            }
            "stop" => {
                let note = args
                    .get("note")
                    .and_then(Value::as_str)
                    .unwrap_or("stopped");
                let st = self.crew.ralph_update(|r| {
                    r.active = false;
                    r.last_status = "stopped".to_string();
                    r.history.push(format!("stopped: {note}"));
                });
                (
                    serde_json::to_string_pretty(&st)
                        .unwrap_or_else(|_| "Ralph loop stopped.".into()),
                    false,
                    0,
                )
            }
            "status" => {
                let st = self.crew.ralph_state();
                (
                    serde_json::to_string_pretty(&st).unwrap_or(st.last_status),
                    false,
                    0,
                )
            }
            other => (format!("unsupported ralph action '{other}'"), true, 1),
        }
    }

    /// Parses and atomically applies an OpenCode/Codex `*** Begin Patch` unified patch
    /// via `ac_tools::gated_parse_apply_patch` and `ac_ported_opencode::patch::derive_typed`,
    /// jailing EVERY target and move path inside `self.jail` before mutating any file.
    /// P2-03 lát 6b: `cd` on a workspace without `LOCAL_FS`. The directory is checked on the host
    /// with `WorkspaceFs::stat` (path resolved by `WsPath`, I-6). `current_cwd` only keeps the
    /// relative position under the local placeholder root; the placeholder disk is never touched.
    async fn exec_cd_remote(&mut self, path_str: &str) -> (String, bool, i32) {
        let wp = match self.resolve_ws_path_from_cwd(path_str) {
            Ok(p) => p,
            Err(e) => return (format!("cd failed: {e}"), true, 1),
        };
        if wp.as_str().is_empty() {
            self.current_cwd = self.workspace_root.clone();
            return ("Changed working directory to '.'.".into(), false, 0);
        }
        match self.active_workspace_fs().stat(&wp).await {
            Ok(entry) if entry.is_dir => {
                self.current_cwd = self.workspace_root.join(wp.as_str());
                (
                    format!("Changed working directory to '{}'.", wp.as_str()),
                    false,
                    0,
                )
            }
            Ok(_) => (
                format!("cd failed: '{path_str}' is not an existing directory"),
                true,
                1,
            ),
            Err(e) => (format!("cd failed: '{path_str}': {e}"), true, 1),
        }
    }

    /// P2-03 lát 6: reads a remote file for an edit through `WorkspaceFs`. Returns its UTF-8 text
    /// and the fs-observation warning. The error side is a ready-to-return tool output.
    async fn remote_read_for_edit(
        &self,
        wp: &ac_backend::WsPath,
        op_kind: &str,
        tool: &str,
    ) -> Result<(String, String), (String, bool, i32)> {
        let rel = wp.as_str().to_string();
        let bytes = match self.active_workspace_fs().read(wp).await {
            Ok(b) => b,
            Err(e) => return Err((format!("{tool} read failed: {e}"), true, 1)),
        };
        let warn = self
            .check_fs_observation_with(&rel, op_kind, || Some(bytes.clone()), || true)
            .map_err(|e| (e, true, 1))?;
        let text = String::from_utf8(bytes)
            .map_err(|_| (format!("{tool} failed: '{rel}' is not valid UTF-8"), true, 1))?;
        Ok((text, warn.unwrap_or_default()))
    }

    /// P2-03 lát 6: `apply_patch` on a workspace without `LOCAL_FS` (search/replace or unified).
    async fn exec_apply_patch_remote(&mut self, args: &Value) -> (String, bool, i32) {
        if let Some(patch_text) = extract_unified_patch_arg(args) {
            return self.execute_unified_patch_remote(patch_text).await;
        }
        let Some(path_str) = args.get("path").and_then(Value::as_str) else {
            return (
                "missing required argument 'patch' or 'path'".into(),
                true,
                1,
            );
        };
        let Some(search) = args.get("search").and_then(Value::as_str) else {
            return ("missing required argument 'search'".into(), true, 1);
        };
        let Some(replace) = args.get("replace").and_then(Value::as_str) else {
            return ("missing required argument 'replace'".into(), true, 1);
        };
        let wp = match self.resolve_ws_path_from_cwd(path_str) {
            Ok(p) => p,
            Err(e) => return (e, true, 1),
        };
        let rel_path = wp.as_str().to_string();
        let (original, obs_warn) = match self.remote_read_for_edit(&wp, "edit", "apply_patch").await
        {
            Ok(v) => v,
            Err(r) => return r,
        };
        match apply_search_replace(&original, search, replace) {
            Ok(outcome) => {
                let fs = self.active_workspace_fs();
                match fs
                    .write_atomic(&wp, outcome.updated_content.as_bytes())
                    .await
                {
                    Ok(()) => {
                        let new_sha = sha256_hex(outcome.updated_content.as_bytes());
                        self.record_fs_observation_present(&rel_path, &new_sha);
                        self.record_replay_edit(
                            "Edit",
                            &rel_path,
                            original,
                            outcome.updated_content.clone(),
                        );
                        (
                            format!(
                                "Patched {path_str} (+{} -{} lines, stage={}){obs_warn}",
                                outcome.lines_added,
                                outcome.lines_removed,
                                outcome.stage.as_str()
                            ),
                            false,
                            0,
                        )
                    }
                    Err(e) => (format!("apply_patch write failed: {e}"), true, 1),
                }
            }
            Err(e) => (format!("apply_patch failed: {e}"), true, 1),
        }
    }

    /// P2-03 lát 6: `multi_edit` on a workspace without `LOCAL_FS`.
    async fn exec_multi_edit_remote(&mut self, args: &Value) -> (String, bool, i32) {
        let Some(path_str) = args.get("path").and_then(Value::as_str) else {
            return ("missing required argument 'path'".into(), true, 1);
        };
        let Some(edits_arr) = args.get("edits").and_then(Value::as_array) else {
            return ("missing required array 'edits'".into(), true, 1);
        };
        let mut edits = Vec::with_capacity(edits_arr.len());
        for (i, item) in edits_arr.iter().enumerate() {
            let Some(sr) = item.get("search").and_then(Value::as_str) else {
                return (format!("edit #{i} missing 'search'"), true, 1);
            };
            let Some(rp) = item.get("replace").and_then(Value::as_str) else {
                return (format!("edit #{i} missing 'replace'"), true, 1);
            };
            edits.push(SearchReplaceEdit {
                search: sr.to_string(),
                replace: rp.to_string(),
            });
        }
        let wp = match self.resolve_ws_path_from_cwd(path_str) {
            Ok(p) => p,
            Err(e) => return (e, true, 1),
        };
        let rel_path = wp.as_str().to_string();
        let (original, obs_warn) = match self.remote_read_for_edit(&wp, "edit", "multi_edit").await
        {
            Ok(v) => v,
            Err(r) => return r,
        };
        match apply_multi_edit(&original, &edits) {
            Ok(outcome) => {
                let fs = self.active_workspace_fs();
                match fs
                    .write_atomic(&wp, outcome.updated_content.as_bytes())
                    .await
                {
                    Ok(()) => {
                        let new_sha = sha256_hex(outcome.updated_content.as_bytes());
                        self.record_fs_observation_present(&rel_path, &new_sha);
                        self.record_replay_edit(
                            "Edit",
                            &rel_path,
                            original,
                            outcome.updated_content.clone(),
                        );
                        (
                            format!(
                                "Applied {} edits to {path_str} (+{} -{} lines){obs_warn}",
                                outcome.edits_applied,
                                outcome.total_lines_added,
                                outcome.total_lines_removed
                            ),
                            false,
                            0,
                        )
                    }
                    Err(e) => (format!("multi_edit write failed: {e}"), true, 1),
                }
            }
            Err(e) => (format!("multi_edit failed (file unchanged): {e}"), true, 1),
        }
    }

    /// P2-03 lát 6: unified patch on a workspace without `LOCAL_FS`. Same all-or-nothing staging
    /// as [`Self::execute_unified_patch`], but every read/write/delete goes through `WorkspaceFs`.
    async fn execute_unified_patch_remote(&mut self, patch_text: &str) -> (String, bool, i32) {
        let hunks = match gated_parse_apply_patch(patch_text) {
            Ok(h) => h,
            Err(e) => return (format!("apply_patch parse failed: {e}"), true, 1),
        };
        if hunks.is_empty() {
            return (
                "apply_patch failed: patch contained no hunks".into(),
                true,
                1,
            );
        }
        let fs = self.active_workspace_fs();

        enum StagedOp {
            Write {
                rel: String,
                wp: ac_backend::WsPath,
                before: String,
                bytes: Vec<u8>,
                kind: &'static str,
            },
            Delete {
                rel: String,
                wp: ac_backend::WsPath,
                before: String,
            },
            Move {
                rel: String,
                dest_rel: String,
                from: ac_backend::WsPath,
                to: ac_backend::WsPath,
                before: String,
                bytes: Vec<u8>,
            },
        }

        let mut staged: Vec<StagedOp> = Vec::with_capacity(hunks.len());
        for hunk in hunks {
            match hunk {
                Hunk::Add { path, contents } => {
                    let wp = match self.resolve_ws_path_from_cwd(&path) {
                        Ok(v) => v,
                        Err(e) => {
                            return (format!("apply_patch path error for '{path}': {e}"), true, 1)
                        }
                    };
                    let rel = wp.as_str().to_string();
                    let current = match fs.read(&wp).await {
                        Ok(b) => Some(b),
                        Err(ac_backend::FsError::NotFound(_)) => None,
                        Err(e) => {
                            return (
                                format!("apply_patch read failed for '{path}': {e}"),
                                true,
                                1,
                            )
                        }
                    };
                    if let Err(e) = self.check_fs_observation_with(
                        &rel,
                        "write",
                        || current.clone(),
                        || current.is_some(),
                    ) {
                        return (e, true, 1);
                    }
                    let before = current
                        .as_deref()
                        .map(|b| String::from_utf8_lossy(b).into_owned())
                        .unwrap_or_default();
                    staged.push(StagedOp::Write {
                        rel,
                        wp,
                        before,
                        bytes: contents.into_bytes(),
                        kind: "added",
                    });
                }
                Hunk::Delete { path } => {
                    let wp = match self.resolve_ws_path_from_cwd(&path) {
                        Ok(v) => v,
                        Err(e) => {
                            return (format!("apply_patch path error for '{path}': {e}"), true, 1)
                        }
                    };
                    let rel = wp.as_str().to_string();
                    let bytes = match fs.read(&wp).await {
                        Ok(b) => b,
                        Err(ac_backend::FsError::NotFound(_)) => {
                            return (
                                format!("apply_patch delete failed: '{path}' does not exist"),
                                true,
                                1,
                            )
                        }
                        Err(e) => {
                            return (
                                format!("apply_patch read failed for '{path}': {e}"),
                                true,
                                1,
                            )
                        }
                    };
                    if let Err(e) = self.check_fs_observation_with(
                        &rel,
                        "delete",
                        || Some(bytes.clone()),
                        || true,
                    ) {
                        return (e, true, 1);
                    }
                    staged.push(StagedOp::Delete {
                        rel,
                        wp,
                        before: String::from_utf8_lossy(&bytes).into_owned(),
                    });
                }
                Hunk::Update {
                    path,
                    move_path,
                    chunks,
                } => {
                    let wp = match self.resolve_ws_path_from_cwd(&path) {
                        Ok(v) => v,
                        Err(e) => {
                            return (format!("apply_patch path error for '{path}': {e}"), true, 1)
                        }
                    };
                    let rel = wp.as_str().to_string();
                    let original = match self.remote_read_for_edit(&wp, "edit", "apply_patch").await
                    {
                        Ok((text, _warn)) => text,
                        Err(r) => return r,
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
                        let dest = match self.resolve_ws_path_from_cwd(&dest_rel) {
                            Ok(v) => v,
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
                        let dest_norm = dest.as_str().to_string();
                        staged.push(StagedOp::Move {
                            rel: format!("{rel} -> {dest_norm}"),
                            dest_rel: dest_norm,
                            from: wp,
                            to: dest,
                            before: original,
                            bytes: final_text.into_bytes(),
                        });
                    } else {
                        staged.push(StagedOp::Write {
                            rel,
                            wp,
                            before: original,
                            bytes: final_text.into_bytes(),
                            kind: "updated",
                        });
                    }
                }
            }
        }

        let (mut added, mut updated, mut deleted, mut moved) = (0usize, 0usize, 0usize, 0usize);
        let mut total_lines_added = 0usize;
        let mut total_lines_removed = 0usize;
        let mut touched = Vec::with_capacity(staged.len());
        for op in staged {
            match op {
                StagedOp::Write {
                    rel,
                    wp,
                    before,
                    bytes,
                    kind,
                } => {
                    if let Err(e) = fs.write_atomic(&wp, &bytes).await {
                        return (
                            format!("apply_patch write failed for '{rel}': {e}"),
                            true,
                            1,
                        );
                    }
                    self.record_fs_observation_present(&rel, &sha256_hex(&bytes));
                    let after = String::from_utf8_lossy(&bytes).into_owned();
                    let (la, lr) = compute_line_add_del(&before, &after);
                    total_lines_added += la;
                    total_lines_removed += lr;
                    self.record_replay_edit(
                        if kind == "added" { "Write" } else { "Edit" },
                        &rel,
                        before,
                        after,
                    );
                    if kind == "added" {
                        added += 1;
                    } else {
                        updated += 1;
                    }
                    touched.push(rel);
                }
                StagedOp::Delete { rel, wp, before } => {
                    if let Err(e) = fs.remove(&wp, false).await {
                        return (
                            format!("apply_patch delete failed for '{rel}': {e}"),
                            true,
                            1,
                        );
                    }
                    self.record_fs_observation_absent(&rel);
                    let (la, lr) = compute_line_add_del(&before, "");
                    total_lines_added += la;
                    total_lines_removed += lr;
                    self.record_replay_edit("Edit", &rel, before, String::new());
                    deleted += 1;
                    touched.push(rel);
                }
                StagedOp::Move {
                    rel,
                    dest_rel,
                    from,
                    to,
                    before,
                    bytes,
                } => {
                    if let Err(e) = fs.write_atomic(&to, &bytes).await {
                        return (
                            format!("apply_patch move write failed for '{rel}': {e}"),
                            true,
                            1,
                        );
                    }
                    if from.as_str() != to.as_str() {
                        let _ = fs.remove(&from, false).await;
                        self.record_fs_observation_absent(from.as_str());
                    }
                    self.record_fs_observation_present(&dest_rel, &sha256_hex(&bytes));
                    let after = String::from_utf8_lossy(&bytes).into_owned();
                    let (la, lr) = compute_line_add_del(&before, &after);
                    total_lines_added += la;
                    total_lines_removed += lr;
                    self.record_replay_edit("Edit", &dest_rel, before, after);
                    moved += 1;
                    touched.push(dest_rel);
                }
            }
        }
        (
            format!(
                "Applied unified patch ({updated} updated, {added} added, {deleted} deleted, {moved} moved, +{total_lines_added} -{total_lines_removed} lines): {}",
                touched.join(", ")
            ),
            false,
            0,
        )
    }

    async fn execute_unified_patch(&mut self, patch_text: &str) -> (String, bool, i32) {
        let hunks = match gated_parse_apply_patch(patch_text) {
            Ok(h) => h,
            Err(e) => return (format!("apply_patch parse failed: {e}"), true, 1),
        };
        if hunks.is_empty() {
            return (
                "apply_patch failed: patch contained no hunks".into(),
                true,
                1,
            );
        }

        enum StagedOp {
            Write {
                rel: String,
                canonical: PathBuf,
                before: String,
                bytes: Vec<u8>,
                kind: &'static str,
            },
            Delete {
                rel: String,
                canonical: PathBuf,
                before: String,
            },
            Move {
                rel: String,
                dest_rel: String,
                from: PathBuf,
                to: PathBuf,
                before: String,
                bytes: Vec<u8>,
            },
        }

        let mut staged: Vec<StagedOp> = Vec::with_capacity(hunks.len());

        // Stage & validate ALL hunks in memory first (all-or-nothing atomicity!)
        for hunk in hunks {
            match hunk {
                Hunk::Add { path, contents } => {
                    let (canonical, rel_norm) = match self.resolve_path_from_cwd(&path) {
                        Ok(v) => v,
                        Err(e) => {
                            return (format!("apply_patch path error for '{path}': {e}"), true, 1)
                        }
                    };
                    if let Err(e) =
                        self.check_fs_observation_before_mutate(&rel_norm, &canonical, "write")
                    {
                        return (e, true, 1);
                    }
                    let before = std::fs::read_to_string(&canonical).unwrap_or_default();
                    staged.push(StagedOp::Write {
                        rel: rel_norm,
                        canonical,
                        before,
                        bytes: contents.into_bytes(),
                        kind: "added",
                    });
                }
                Hunk::Delete { path } => {
                    let (canonical, rel_norm) = match self.resolve_path_from_cwd(&path) {
                        Ok(v) => v,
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
                    if let Err(e) =
                        self.check_fs_observation_before_mutate(&rel_norm, &canonical, "delete")
                    {
                        return (e, true, 1);
                    }
                    let before = std::fs::read_to_string(&canonical).unwrap_or_default();
                    staged.push(StagedOp::Delete {
                        rel: rel_norm,
                        canonical,
                        before,
                    });
                }
                Hunk::Update {
                    path,
                    move_path,
                    chunks,
                } => {
                    let (canonical, rel_norm) = match self.resolve_path_from_cwd(&path) {
                        Ok(v) => v,
                        Err(e) => {
                            return (format!("apply_patch path error for '{path}': {e}"), true, 1)
                        }
                    };
                    if let Err(e) =
                        self.check_fs_observation_before_mutate(&rel_norm, &canonical, "edit")
                    {
                        return (e, true, 1);
                    }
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
                        let (dest_canon, dest_norm) = match self.resolve_path_from_cwd(&dest_rel) {
                            Ok(v) => v,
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
                            rel: format!("{rel_norm} -> {dest_norm}"),
                            dest_rel: dest_norm,
                            from: canonical,
                            to: dest_canon,
                            before: original,
                            bytes: final_text.into_bytes(),
                        });
                    } else {
                        staged.push(StagedOp::Write {
                            rel: rel_norm,
                            canonical,
                            before: original,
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
        let mut total_lines_added = 0usize;
        let mut total_lines_removed = 0usize;
        let mut touched = Vec::with_capacity(staged.len());

        for op in staged {
            match op {
                StagedOp::Write {
                    rel,
                    canonical,
                    before,
                    bytes,
                    kind,
                } => {
                    if let Err(e) = self.backend.write_file(&canonical, &bytes).await {
                        return (
                            format!("apply_patch write failed for '{rel}': {e}"),
                            true,
                            1,
                        );
                    }
                    let new_sha = sha256_hex(&bytes);
                    self.record_fs_observation_present(&rel, &new_sha);
                    let after = String::from_utf8_lossy(&bytes).into_owned();
                    let (la, lr) = compute_line_add_del(&before, &after);
                    total_lines_added += la;
                    total_lines_removed += lr;
                    self.record_replay_edit(
                        if kind == "added" { "Write" } else { "Edit" },
                        &rel,
                        before,
                        after,
                    );
                    if kind == "added" {
                        added += 1;
                    } else {
                        updated += 1;
                    }
                    touched.push(rel);
                }
                StagedOp::Delete {
                    rel,
                    canonical,
                    before,
                } => {
                    if let Err(e) = std::fs::remove_file(&canonical) {
                        return (
                            format!("apply_patch delete failed for '{rel}': {e}"),
                            true,
                            1,
                        );
                    }
                    self.record_fs_observation_absent(&rel);
                    let (la, lr) = compute_line_add_del(&before, "");
                    total_lines_added += la;
                    total_lines_removed += lr;
                    self.record_replay_edit("Edit", &rel, before, String::new());
                    deleted += 1;
                    touched.push(rel);
                }
                StagedOp::Move {
                    rel,
                    dest_rel,
                    from,
                    to,
                    before,
                    bytes,
                } => {
                    if let Err(e) = self.backend.write_file(&to, &bytes).await {
                        return (
                            format!("apply_patch move write failed for '{rel}': {e}"),
                            true,
                            1,
                        );
                    }
                    if from != to && from.exists() {
                        let _ = std::fs::remove_file(&from);
                    }
                    let new_sha = sha256_hex(&bytes);
                    self.record_fs_observation_present(&dest_rel, &new_sha);
                    let after = String::from_utf8_lossy(&bytes).into_owned();
                    let (la, lr) = compute_line_add_del(&before, &after);
                    total_lines_added += la;
                    total_lines_removed += lr;
                    self.record_replay_edit("Edit", &dest_rel, before, after);
                    moved += 1;
                    touched.push(dest_rel);
                }
            }
        }

        (
            format!(
                "Applied unified patch ({updated} updated, {added} added, {deleted} deleted, {moved} moved, +{total_lines_added} -{total_lines_removed} lines): {}",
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
        parsed_args: &Value,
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

        // 4. DeepSeek RepeatToolGuard ([3, 5, 8], canonical key-order-insensitive JSON)
        if let Some(reminder) = self
            .repeat_tracker
            .record_value(tool_name, parsed_args, is_error)
        {
            final_text.push_str(&reminder);
        }

        // 5. TokenEconomizer TurnGuard / Gated LoopGuard (`is_stuck`, `thresholds`, `nudge_text`)
        //    (UTF-8 char-boundary clipped <= 20,000 bytes so multi-byte text never panics)
        let safe_for_guard = floor_char_boundary_str(&final_text, LOOPGUARD_RESULT_SAFE_BYTES);
        let pre_fold_state = self.turn_guard.st.clone();
        let mut guard_action = self.turn_guard.fold_tool_call(
            tool_name,
            target_summary,
            edited_basename,
            Some(is_error),
            safe_for_guard,
            &self.envelope_tracker,
        );
        if matches!(guard_action, GuardAction::Continue)
            && self.turn_guard.nudges_done < self.turn_guard.nudge_budget
            && ported_engines::gated_loopguard_is_stuck(&self.turn_guard.st, &self.envelope_tracker)
        {
            let prompt = ported_engines::gated_loopguard_nudge_text(&self.turn_guard.st);
            self.turn_guard.nudges_done = self.turn_guard.nudges_done.saturating_add(1);
            self.turn_guard.st = SpiralState::default();
            guard_action = GuardAction::Nudge {
                reason: "gated_loopguard_stuck".to_string(),
                prompt,
            };
        }
        match &guard_action {
            GuardAction::Nudge { .. } => {
                self.turn_nudges_emitted = self.turn_nudges_emitted.saturating_add(1);
                let nudge_prompt = ported_engines::gated_loopguard_nudge_text(&pre_fold_state);
                final_text.push_str(&format!(
                    "\n\n<loop_guard_nudge>\n{nudge_prompt}\n</loop_guard_nudge>"
                ));
            }
            GuardAction::NoticeStillStuck { reason } => {
                final_text.push_str(&format!(
                    "\n\n<loop_guard_notice>Still stuck ({reason}); consider asking the user for clarification.</loop_guard_notice>"
                ));
            }
            GuardAction::Continue => {}
        }

        // 6. Emit ToolCallCompleted event (plus compact ZCode tool summary for UI diagnostics)
        let _compact_summary = ported_engines::summarize_tool_call(
            tool_name,
            if is_error {
                "output-error"
            } else {
                "output-available"
            },
            parsed_args.clone(),
        );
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

    /// Counts currently active (promoted) MicroSkills facts.
    pub fn active_microskills_count(&self) -> usize {
        self.env_distiller
            .facts
            .values()
            .filter(|f| f.life.state == ac_ported_economizer::FactState::Active)
            .count()
    }

    /// Formats `/economizer <status|explain|microskills|forget|toolprune|untool|config>` responses
    /// and mutates persistent economizer state when requested.
    pub fn format_economizer_command(
        &mut self,
        subcommand: &str,
        args: &[String],
        model: &str,
        session_usage_records: &[Value],
    ) -> String {
        match subcommand.trim().to_ascii_lowercase().as_str() {
            "" | "status" => {
                let ledger = ported_engines::gated_accounting_summarize(session_usage_records)
                    .unwrap_or(ported_engines::LedgerSummary {
                        sessions: 0,
                        imported_sessions: 0,
                        priced_sessions: 0,
                        fallback_sessions: 0,
                        effective_tokens: 0.0,
                        overhead_tokens: 0.0,
                        overhead_frac: 0.0,
                        requests: 0,
                        nudges: 0,
                        aborts: 0,
                        turns: 0,
                        injected_sessions: 0,
                    });
                let active_ms = self.active_microskills_count();
                let total_ms = self.env_distiller.facts.len();
                let pruned = self.tool_prune.applied_pruned.len();
                let thr = ported_engines::gated_loopguard_thresholds(&self.envelope_tracker)
                    .unwrap_or_else(|_| json!({}));
                let level_name = format!("{:?}", self.envelope_tracker.level).to_ascii_lowercase();
                format!(
                    "TokenEconomizer status (model={model}):\n\
                     - Ledger: requests={} | effective={} | overhead={}\n\
                     - LoopGuard: level={level_name} | resolved_samples={} | nudge_budget={} | turn_nudges={} | thresholds={}\n\
                     - MicroSkills: active={active_ms} / total={total_ms} | forgotten={}\n\
                     - ToolPrune: pending={} | currently_pruned={pruned} | user_kept={}",
                    ledger.requests,
                    ported_engines::format_tokens_hud(Some(
                        ledger.effective_tokens.round().max(0.0) as u64
                    )),
                    ported_engines::format_tokens_hud(Some(
                        ledger.overhead_tokens.round().max(0.0) as u64
                    )),
                    self.envelope_tracker.resolved_turns.len(),
                    self.turn_guard.nudge_budget,
                    self.turn_nudges_emitted,
                    thr,
                    self.env_distiller.forgotten.len(),
                    self.tool_prune.pending_items.len(),
                    self.tool_prune.user_kept.len(),
                )
            }
            "explain" => {
                let thr = ported_engines::gated_loopguard_thresholds(&self.envelope_tracker)
                    .unwrap_or_else(|_| json!({}));
                let (env_block, _) = self.env_distiller.render_block();
                let pruned: Vec<String> = self.tool_prune.applied_pruned.iter().cloned().collect();
                format!(
                    "TokenEconomizer explanation:\n\
                     1. Cache-aware pricing weights cache reads (~0.1x), cache writes (~1.25x), and output tokens (~5x).\n\
                     2. Per-session start context (`env_block` + `repo_map`) is frozen at session start to keep provider prompt caches warm.\n\
                     3. LoopGuard active thresholds (p90 envelope samples={}): {}\n\
                     4. Active MicroSkills block:\n{}\n\
                     5. ToolPrune hidden tools ({}): {}",
                    self.envelope_tracker.resolved_turns.len(),
                    thr,
                    if env_block.is_empty() {
                        "(none yet)"
                    } else {
                        env_block.as_str()
                    },
                    pruned.len(),
                    if pruned.is_empty() {
                        "(none)".to_string()
                    } else {
                        pruned.join(", ")
                    }
                )
            }
            "microskills" => {
                if self.env_distiller.facts.is_empty() {
                    return "No MicroSkills facts recorded yet for this workspace.".to_string();
                }
                let mut lines = vec![format!(
                    "MicroSkills facts ({} total, {} active):",
                    self.env_distiller.facts.len(),
                    self.active_microskills_count()
                )];
                for (i, (fid, fact)) in self.env_distiller.facts.iter().enumerate() {
                    lines.push(format!(
                        "{}. [{}] {:?} ({}) — {}",
                        i + 1,
                        fid,
                        fact.life.state,
                        fact.family,
                        fact.claim
                    ));
                }
                lines.join("\n")
            }
            "forget" => {
                let selector = args.first().map(String::as_str).unwrap_or("");
                match self.forget_microskill(selector) {
                    Ok(fid) => format!("Forgot MicroSkill '{fid}' and persisted state."),
                    Err(e) => e,
                }
            }
            "toolprune" => {
                let pruned: Vec<String> = self.tool_prune.applied_pruned.iter().cloned().collect();
                let pending: Vec<String> = self.tool_prune.pending_items.iter().cloned().collect();
                let kept: Vec<String> = self.tool_prune.user_kept.iter().cloned().collect();
                format!(
                    "ToolPrune state:\n\
                     - Pending tools ({}): {}\n\
                     - Pruned tools ({}): {}\n\
                     - User-kept/restored tools ({}): {}\n\
                     - Used this session ({}): {}",
                    pending.len(),
                    if pending.is_empty() {
                        "(none)".to_string()
                    } else {
                        pending.join(", ")
                    },
                    pruned.len(),
                    if pruned.is_empty() {
                        "(none)".to_string()
                    } else {
                        pruned.join(", ")
                    },
                    kept.len(),
                    if kept.is_empty() {
                        "(none)".to_string()
                    } else {
                        kept.join(", ")
                    },
                    self.used_tools_in_session.len(),
                    self.used_tools_in_session
                        .iter()
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
            "untool" => {
                let Some(tool_name) = args.first().map(|s| s.trim()).filter(|s| !s.is_empty())
                else {
                    return "Usage: /economizer untool <tool_name>".to_string();
                };
                self.tool_prune.restore_tool(tool_name);
                self.persist_economizer_state();
                format!("Restored & pinned tool '{tool_name}' in ToolPrune.")
            }
            "config" => {
                if args.len() >= 2 {
                    match args[0].to_ascii_lowercase().as_str() {
                        "level" => match args[1].to_ascii_lowercase().as_str() {
                            "conservative" => {
                                self.envelope_tracker.level = LoopGuardLevel::Conservative;
                                self.persist_economizer_state();
                                return "Updated LoopGuard level to 'conservative'.".to_string();
                            }
                            "default" => {
                                self.envelope_tracker.level = LoopGuardLevel::Default;
                                self.persist_economizer_state();
                                return "Updated LoopGuard level to 'default'.".to_string();
                            }
                            "aggressive" => {
                                self.envelope_tracker.level = LoopGuardLevel::Aggressive;
                                self.persist_economizer_state();
                                return "Updated LoopGuard level to 'aggressive'.".to_string();
                            }
                            other => {
                                return format!(
                                    "Unknown LoopGuard level '{other}'. Choose conservative|default|aggressive."
                                );
                            }
                        },
                        "budget" => match args[1].parse::<u32>() {
                            Ok(b) => {
                                let clamped = b.clamp(0, 10);
                                self.turn_guard.nudge_budget = clamped;
                                self.persist_economizer_state();
                                return format!("Updated LoopGuard nudge budget to {clamped}.");
                            }
                            Err(_) => {
                                return "Usage: /economizer config budget <0..10>".to_string();
                            }
                        },
                        _ => {}
                    }
                }
                format!(
                    "Economizer config:\n\
                     - loopguard.level = {:?}\n\
                     - loopguard.nudge_budget = {}\n\
                     - state_file = {}\n\
                     Tip: `/economizer config level <conservative|default|aggressive>` or `/economizer config budget <n>`",
                    self.envelope_tracker.level,
                    self.turn_guard.nudge_budget,
                    self.economizer_state_path.display()
                )
            }
            other => format!(
                "Unknown /economizer subcommand '{other}'. Available: status, explain, microskills, forget <idx>, toolprune, untool <name>, config"
            ),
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
        "read_file" | "write_file" | "multi_edit" | "list_dir" | "read_image" | "cd" | "lsp"
        | "search_document" => args
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        "open_document" => args
            .get("anchor")
            .or_else(|| args.get("path"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        "propose_change" => args
            .get("kind")
            .or_else(|| args.get("card_id"))
            .or_else(|| args.get("action"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        "work_brief" | "timeline_tasks" | "ralph" => args
            .get("action")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        "work_report" => args
            .get("summary")
            .or_else(|| args.get("status"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        "team_task_create" => args
            .get("subject")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        "team_task_list" | "team_task_update" => args
            .get("task_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        "cron_create" | "enter_worktree" => args
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        "cron_delete" => args
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        "web_fetch" => args
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        "web_search" | "tool_search" | "session_search" => args
            .get("query")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        "session_read" => args
            .get("session_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        "job_output" | "job_kill" => args
            .get("job_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        "exit_plan_mode" => args
            .get("plan_path")
            .or_else(|| args.get("plan_title"))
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
        "ask_user" => args
            .get("questions")
            .and_then(Value::as_array)
            .and_then(|q| q.first())
            .and_then(|q| q.get("question"))
            .and_then(Value::as_str)
            .or_else(|| {
                args.get("fields")
                    .and_then(Value::as_array)
                    .and_then(|f| f.first())
                    .and_then(|f| f.get("label").or_else(|| f.get("key")))
                    .and_then(Value::as_str)
            })
            .unwrap_or("")
            .to_string(),
        "delegate_subagent" => {
            let role = args
                .get("role")
                .or_else(|| args.get("subagent_type"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let desc = args
                .get("description")
                .or_else(|| args.get("task"))
                .or_else(|| args.get("prompt"))
                .and_then(Value::as_str)
                .unwrap_or("");
            format!("{role}: {desc}")
        }
        _ => args.to_string(),
    }
}

fn format_tool_started_arguments_summary(
    eff_name: &str,
    parsed_args: &Value,
    safe_target_summary: &str,
) -> String {
    match eff_name {
        "delegate_subagent" => {
            let role = parsed_args
                .get("role")
                .or_else(|| parsed_args.get("subagent_type"))
                .or_else(|| parsed_args.get("agent_type"))
                .and_then(Value::as_str)
                .unwrap_or("general-purpose")
                .trim();
            let subagent_type = match role.to_ascii_lowercase().as_str() {
                "explore" => "Explore".to_string(),
                "code" | "general" | "general-purpose" | "general_purpose" => {
                    "general-purpose".to_string()
                }
                _ if !role.is_empty() => role.to_string(),
                _ => "general-purpose".to_string(),
            };
            let raw_task = parsed_args
                .get("task")
                .or_else(|| parsed_args.get("prompt"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let desc = parsed_args
                .get("description")
                .or_else(|| parsed_args.get("title"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(redact_secrets)
                .unwrap_or_else(|| {
                    redact_secrets(raw_task)
                        .lines()
                        .map(str::trim)
                        .find(|l| !l.is_empty())
                        .unwrap_or(&subagent_type)
                        .chars()
                        .take(80)
                        .collect()
                });
            let prompt_preview: String = redact_secrets(raw_task).chars().take(400).collect();
            json!({
                "subagent_type": subagent_type,
                "description": desc,
                "prompt": prompt_preview,
            })
            .to_string()
        }
        "write_file" | "edit_file" | "apply_patch" | "multi_edit" | "read_file" | "list_dir" => {
            let path = parsed_args
                .get("path")
                .or_else(|| parsed_args.get("file_path"))
                .or_else(|| parsed_args.get("filePath"))
                .and_then(Value::as_str)
                .map(redact_secrets)
                .filter(|s| !s.trim().is_empty());
            if let Some(p) = path {
                json!({
                    "file_path": p,
                    "path": p,
                    "summary": safe_target_summary.chars().take(200).collect::<String>(),
                })
                .to_string()
            } else if eff_name == "apply_patch" {
                let mut patch_files: Vec<String> = Vec::new();
                if let Some(patch_text) = extract_unified_patch_arg(parsed_args) {
                    if let Ok(hunks) = gated_parse_apply_patch(patch_text) {
                        for h in hunks {
                            let target = match h {
                                Hunk::Add { path, .. } | Hunk::Delete { path } => path,
                                Hunk::Update {
                                    path, move_path, ..
                                } => move_path.unwrap_or(path),
                            };
                            let cleaned = redact_secrets(&target);
                            if !cleaned.trim().is_empty() && !patch_files.contains(&cleaned) {
                                patch_files.push(cleaned);
                            }
                        }
                    }
                }
                if let Some(first) = patch_files.first().cloned() {
                    json!({
                        "file_path": first,
                        "path": first,
                        "files": patch_files,
                        "summary": safe_target_summary.chars().take(200).collect::<String>(),
                    })
                    .to_string()
                } else {
                    safe_target_summary.chars().take(240).collect()
                }
            } else {
                safe_target_summary.chars().take(240).collect()
            }
        }
        "use_skill" => {
            let skill = parsed_args
                .get("name")
                .or_else(|| parsed_args.get("skill"))
                .and_then(Value::as_str)
                .map(|s| redact_secrets(s).chars().take(120).collect::<String>())
                .unwrap_or_default();
            let skill_args = parsed_args
                .get("args")
                .and_then(Value::as_str)
                .map(|s| redact_secrets(s).chars().take(160).collect::<String>());
            let mut obj = serde_json::Map::new();
            if !skill.is_empty() {
                obj.insert("skill".to_string(), json!(skill));
                obj.insert("name".to_string(), json!(skill));
            }
            if let Some(a) = skill_args.filter(|s| !s.is_empty()) {
                obj.insert("args".to_string(), json!(a));
            }
            Value::Object(obj).to_string()
        }
        "web_fetch" => {
            let url = parsed_args
                .get("url")
                .and_then(Value::as_str)
                .map(|s| redact_secrets(s).chars().take(300).collect::<String>())
                .unwrap_or_default();
            let prompt = parsed_args
                .get("prompt")
                .and_then(Value::as_str)
                .map(|s| redact_secrets(s).chars().take(200).collect::<String>());
            json!({ "url": url, "prompt": prompt }).to_string()
        }
        "web_search" => {
            let query = parsed_args
                .get("query")
                .and_then(Value::as_str)
                .map(|s| redact_secrets(s).chars().take(240).collect::<String>())
                .unwrap_or_default();
            json!({ "query": query }).to_string()
        }
        "todowrite" => {
            let items = parsed_args
                .get("items")
                .or_else(|| parsed_args.get("todos"))
                .or_else(|| parsed_args.get("steps"))
                .or_else(|| parsed_args.get("plan"))
                .cloned()
                .unwrap_or_else(|| json!([]));
            let serialized = json!({ "todos": items }).to_string();
            if serialized.len() <= 2048 {
                serialized
            } else {
                safe_target_summary.chars().take(240).collect()
            }
        }
        "shell_exec" => {
            let cmd = parsed_args
                .get("command")
                .and_then(Value::as_str)
                .map(|c| redact_secrets(c).chars().take(300).collect::<String>())
                .unwrap_or_else(|| safe_target_summary.chars().take(240).collect());
            let bg = parsed_args
                .get("run_in_background")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            json!({
                "command": cmd,
                "run_in_background": bg,
            })
            .to_string()
        }
        "glob" | "grep" => {
            let pat = parsed_args
                .get("pattern")
                .and_then(Value::as_str)
                .map(|s| redact_secrets(s).chars().take(160).collect::<String>())
                .unwrap_or_default();
            let path = parsed_args
                .get("path")
                .and_then(Value::as_str)
                .map(|s| redact_secrets(s).chars().take(160).collect::<String>());
            json!({
                "pattern": pat,
                "path": path,
            })
            .to_string()
        }
        _ => safe_target_summary.chars().take(240).collect(),
    }
}

fn compute_line_add_del(before: &str, after: &str) -> (usize, usize) {
    if before.is_empty() {
        return (after.lines().count(), 0);
    }
    if after.is_empty() {
        return (0, before.lines().count());
    }
    let old_lines: Vec<&str> = before.lines().collect();
    let new_lines: Vec<&str> = after.lines().collect();
    let mut prefix = 0usize;
    while prefix < old_lines.len()
        && prefix < new_lines.len()
        && old_lines[prefix] == new_lines[prefix]
    {
        prefix += 1;
    }
    let mut suffix = 0usize;
    while suffix + prefix < old_lines.len()
        && suffix + prefix < new_lines.len()
        && old_lines[old_lines.len() - 1 - suffix] == new_lines[new_lines.len() - 1 - suffix]
    {
        suffix += 1;
    }
    let removed = old_lines.len().saturating_sub(prefix + suffix);
    let added = new_lines.len().saturating_sub(prefix + suffix);
    (added, removed)
}

fn resolve_candidate_with_cwd(jail: &WorkspaceJail, current_cwd: &Path, raw: &str) -> bool {
    let p = Path::new(raw);
    let candidate = if p.is_absolute()
        || raw.starts_with(".androidcode/")
        || raw.starts_with(".androidcode\\")
        || raw == ".androidcode"
    {
        p.to_path_buf()
    } else {
        current_cwd.join(p)
    };
    jail.resolve_in_workspace(&candidate).is_err()
}

fn check_path_outside_workspace(
    jail: &WorkspaceJail,
    current_cwd: &Path,
    tool_name: &str,
    args: &Value,
) -> bool {
    if tool_name == "apply_patch" {
        if let Some(patch_text) = extract_unified_patch_arg(args) {
            if let Ok(hunks) = gated_parse_apply_patch(patch_text) {
                for h in hunks {
                    match h {
                        Hunk::Add { path, .. } | Hunk::Delete { path } => {
                            if resolve_candidate_with_cwd(jail, current_cwd, &path) {
                                return true;
                            }
                        }
                        Hunk::Update {
                            path, move_path, ..
                        } => {
                            if resolve_candidate_with_cwd(jail, current_cwd, &path) {
                                return true;
                            }
                            if let Some(dest) = move_path {
                                if resolve_candidate_with_cwd(jail, current_cwd, &dest) {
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

    if tool_name == "shell_exec" {
        if let Some(wd) = args
            .get("workdir")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return resolve_candidate_with_cwd(jail, current_cwd, wd);
        }
        return false;
    }

    if !matches!(
        tool_name,
        "read_file"
            | "write_file"
            | "apply_patch"
            | "multi_edit"
            | "list_dir"
            | "git_diff"
            | "read_image"
            | "cd"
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
    resolve_candidate_with_cwd(jail, current_cwd, path_str)
}

/// On a glob miss, suggests close file names through the gated ZCode fuzzy workspace file ranker,
/// so the agent can recover from a misspelled path instead of guessing again.
const GLOB_NO_MATCH: &str = "No matching files found.";
/// P2-03: depth / size bounds for the remote `glob` file listing (`WorkspaceFs::list`).
const REMOTE_GLOB_MAX_DEPTH: u8 = 32;
const REMOTE_GLOB_MAX_FILES: usize = 5_000;

/// Listing/search filter shared by remote `list_dir` / `glob` / `grep`: mirrors the local
/// walker's `.git` / `.androidcode` exclusion.
fn is_skipped_listing_path(rel: &str) -> bool {
    rel.split('/').any(|s| s == ".git" || s == ".androidcode")
}

fn format_git_status(st: &ac_tools::git::GitStatusSummary) -> String {
    let mut lines = vec![format!("branch: {}", st.branch)];
    for c in &st.changes {
        lines.push(format!(
            "{}{} {}",
            c.index_status, c.worktree_status, c.relative_path
        ));
    }
    lines.join("\n")
}

fn glob_miss_query(pattern: &str) -> Option<String> {
    let last_segment = pattern.rsplit('/').next().unwrap_or(pattern);
    let query: String = last_segment
        .chars()
        .filter(|c| !matches!(c, '*' | '?' | '[' | ']' | '{' | '}' | '!'))
        .collect();
    let query = query.trim_matches('.');
    (!query.is_empty()).then(|| query.to_string())
}

fn glob_miss_message(workspace_root: &Path, pattern: &str) -> String {
    if glob_miss_query(pattern).is_none() {
        return GLOB_NO_MATCH.into();
    }
    let all_files = glob_files(workspace_root, "**/*", 5_000).unwrap_or_default();
    glob_miss_message_from(&all_files, pattern)
}

/// "No match" message with closest-file suggestions ranked from an already-listed file set.
fn glob_miss_message_from(all_files: &[String], pattern: &str) -> String {
    const NO_MATCH: &str = GLOB_NO_MATCH;
    let Some(query) = glob_miss_query(pattern) else {
        return NO_MATCH.into();
    };
    let ranked = gated_rank_workspace_files(all_files, &query, 10).unwrap_or_default();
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

fn connector_id_for_tool(tool_name: &str) -> String {
    if let Some(rest) = tool_name.strip_prefix("mcp__") {
        let server = rest.split("__").next().unwrap_or(rest);
        return format!("mcp.{server}");
    }
    let mut parts = tool_name.split('.');
    match (parts.next(), parts.next()) {
        (Some(ns), Some(svc)) if !ns.is_empty() && !svc.is_empty() => format!("{ns}.{svc}"),
        _ => tool_name.to_string(),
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
        assert!(
            msg.starts_with("No matching files found. Closest files:"),
            "{msg}"
        );
        assert!(msg.contains("src/agent/session.rs"), "{msg}");

        assert_eq!(
            glob_miss_message(dir.path(), "**/*"),
            "No matching files found."
        );
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod ask_user_tests {
    use super::{format_question_answers, parse_ask_user_questions};
    use serde_json::json;

    #[test]
    fn parse_validates_and_caps_model_input() {
        assert!(parse_ask_user_questions(&json!({})).is_err());
        assert!(parse_ask_user_questions(&json!({ "questions": [] })).is_err());
        assert!(parse_ask_user_questions(&json!({ "questions": [{ "question": " " }] })).is_err());
        let five = json!({ "questions": vec![json!({ "question": "q" }); 5] });
        assert!(parse_ask_user_questions(&five).is_err());

        let opts: Vec<String> = (0..9).map(|i| format!("o{i}")).collect();
        let q = parse_ask_user_questions(&json!({ "questions": [{
            "question": "x".repeat(900), "options": opts, "multiple": true
        }]}))
        .unwrap();
        assert_eq!(q[0].question.chars().count(), 500);
        assert_eq!(q[0].options.len(), 6);
        assert!(q[0].multiple);
    }

    #[test]
    fn answers_render_per_question_with_unanswered_gaps() {
        let q = parse_ask_user_questions(&json!({ "questions": [
            { "question": "A?" }, { "question": "B?" }
        ]}))
        .unwrap();
        let text = format_question_answers(&q, &[vec!["one".into(), "two".into()]]);
        assert!(text.contains("\"A?\" = \"one, two\""), "{text}");
        assert!(text.contains("\"B?\" = \"Unanswered\""), "{text}");
    }
}
