//! AndroidCode Agent Harness: SQ/EQ `SessionActor`, durable inbox (`steer`/`queue`/`cancel`),
//! `ToolCallRecovery`, 2-phase KV-cache-preserving compaction + `image_offload`, `SKILL.md`
//! discovery & activation, Plugin & Lifecycle Hook Engine, slash commands, ZCode Goal Mode,
//! multi-role & custom Subagents, live MCP discovery/execution/diagnostics, KiroCrew Memory Store,
//! Prompt Optimizer, and all 16 Wave B runtime engines (`webfetch_guard`, `plan_mode_policy`,
//! `automation_cron`, `tool_search`, `tool_input_repair`, `shell_ast`, `form_engine`,
//! `revert_plan`, `blast_radius`, `replay_theater`, `token_weather`, `fs_observation`,
//! `image_offload`, `auto_resume`, `read_aloud`, `action_cards`).

#![forbid(unsafe_code)]

pub mod builtin_plugins;
pub mod commands;
pub mod compaction;
pub mod crew;
pub mod goal;
pub mod memory;
pub mod optimizer;
pub mod plugins;
pub mod ported_engines;
pub mod project_rules;
pub mod recovery;
pub mod remote_jobs;
pub mod skills;
pub mod subagents;
pub mod tools_dispatch;
pub mod workflow;

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use ac_backend::{ExecutionBackend, LineRange};
use ac_mcp::McpClientManager;
use ac_ported_economizer::pricing::{cache_saved_tokens, effective_tokens, TokenUsageBreakdown};
use ac_ported_economizer::TurnGuard;
use ac_ported_zcode::ZCodeApiType;
use ac_protocol::v1::{
    session_event, ApprovalDecision, AssistantDelta, CompactionOccurred, ConversationTruncated,
    PromptAttachment,
    SessionErrorEvent, SessionEvent, SessionState, TokenUsageUpdated, UserPromptRecorded,
};
use ac_providers::{
    AuthStrategy, CanonicalContentBlock, CanonicalMessage, CanonicalRole, FinishReason,
    ProviderError, ProviderRequest, ProviderRouter, ProviderStreamItem,
};
use ac_sandbox::{
    neutralize_prompt_injection_markers, redact_secrets, ApprovalPolicy, SecurityEventLog,
};
use ac_storage::{EconomizerLedgerRecord, SessionRecord, Storage, UsageEventRecord};
use ac_tools::{
    build_repo_map, git_diff, git_status, CheckpointStore, JobRegistry, PreviewFeedbackStore,
};
use base64::Engine;
use chrono::Utc;
use prost::Message;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{broadcast, mpsc, oneshot, Notify};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

pub use builtin_plugins::{
    builtin_bundled_skills, bundled_skills_for_plugin, find_builtin_plugin, find_builtin_skill,
    official_builtin_plugins, BuiltinBundledSkill, BuiltinPluginDescriptor,
    BUILTIN_BUNDLED_SKILLS, OFFICIAL_BUILTIN_PLUGINS, OFFICIAL_BUILTIN_PLUGIN_COUNT,
};
pub use commands::{
    expand_command_template, parse_slash_command, SlashCommandAction, SlashCommandMeta,
    SlashCommandRegistry, BUILTIN_COMMANDS,
};
pub use compaction::{
    classify_conversation_usage, compact_history, compact_history_with_instructions,
    compute_reserve_tokens, compute_scaled_reserve_tokens, estimate_conversation_tokens,
    estimate_message_tokens, find_recent_tail_split, format_context_usage_hud,
    is_safe_split_boundary, needs_compaction, offload_oldest_images_in_history,
    phase1_prune_tool_results, verify_alternating_roles, verify_tool_pairs_intact,
    zcode_auto_compact_decision, AutoCompactDecision, AutoCompactPolicyConfig, AutoCompactReason,
    CompactionConfig, CompactionOutcome, Phase1Outcome, DEFAULT_KEEP_RECENT_IMAGES, KEEP_TOKENS,
    MAX_CONSECUTIVE_AUTOCOMPACT_FAILURES, RESERVE_MIN, RESERVE_SHARE, SHRINK_STEPS,
};
pub use crew::{
    build_change_card_preview, build_change_card_undo, build_session_entry_data,
    change_card_offers_no_undo, change_card_result_summary, change_card_setting_risk,
    change_card_undo_label, check_change_card_editable, classify_concurrency_pressure,
    conductor_worker_fields_are_disjoint, derive_gantt_swimlanes, derive_lane, derive_lane_typed,
    derive_swimlane_from_events, derive_timeline_handoffs, health_telemetry, is_acceptance_concrete,
    is_system_lane, lane_key_for, lane_weight, ledger_iso_local, ledger_key,
    list_change_card_kinds, may_conduct, next_schedule_occurrence, parse_ts, redact_labels,
    render_session_snapshot, require_acceptance, require_artifacts, require_choice, require_text,
    session_ledger_fold, session_ledger_step, summarize_crew_timeline, summarize_typed,
    validate_change_card_params, verdict_after_report, AdaptiveConcurrencyController,
    AdaptivePolicy, AgentTeamBoard, CardCatalogError, ChangeCardManager, ChangeCardRecord,
    ConcurrencyDecision, ConcurrencySample, ConcurrencyThresholds, ConductorRecord,
    CrewCoordinator, CrewPauseState, CronScheduleEntry, CronScheduleStore, HealthTelemetry,
    HealthThresholds, LaneCreditSnapshot, LaneScheduler, LastCut, ParsedTimestamp, PauseRecord,
    PolicyParams, PolicySnapshot, PressureReport, RalphLoopState, ReleaseTaken, ResumeResult,
    SessionEventEntry, SessionLedgerState, SessionTriedEntry, SpawnGateStats, TimelineHandoff,
    TimelineLane, TimelineMark, TimelineSegment, TimelineSummary, TimelineTreeManager, ToolRowKind,
    WorkEvent, WorkItem, WorkLedgerError, WorkLedgerManager,
};
pub use goal::{
    run_goal_loop, run_verification_commands, GoalConfig, GoalFinalStatus, GoalOutcome,
    DEFAULT_GOAL_MAX_ITERATIONS, DEFAULT_GOAL_TOKEN_BUDGET,
};
pub use memory::{
    advance_memory_extraction_cursor, build_memory_dream_prompt, build_memory_extraction_prompt,
    collect_dream_touched_paths, days_to_line, decay_band, decay_rule_for_tags,
    episodic_relevance_threshold, evaluate_auto_dream_eligibility, evaluate_dream_lock,
    evaluate_memory_extraction_eligibility, fade_line, is_memory_file_candidate,
    is_sensitive_memory_path, jaccard_similarity, kind_of_key, recall_score, record_decay_snapshot,
    render_pinned_block, resolve_safe_memory_path, settle_and_select_pins,
    strip_privacy_tokens, DecayBand, MemoryItem, MemoryPin, MemoryPrivacyMode, MemoryStore,
    MemoryTier, PinnedRecordState, PrivacyPermissions, RecordDecaySnapshot, SettledPins,
    UpsertOutcome, BAND_FADED, BAND_FADING, BAND_STRONG, DEFAULT_IMPORTANCE,
    JACCARD_DEDUP_THRESHOLD, MAX_MEMORY_ENTRIES, MODE_INCOGNITO, MODE_PERSISTENT, MODE_TEMPORARY,
    PINNED_HARD_CHARS, PINNED_MEMORY_END, PINNED_MEMORY_PREFIX,
};
pub use optimizer::{
    apply_optimized_candidate, build_optimizer_instruction, count_words, extract_protected_tokens,
    max_output_words, optimize_prompt_local, verify_protected_tokens_preserved, OptimizedPrompt,
    MAX_OPTIMIZED_WORDS,
};
pub use plugins::{
    tool_pattern_matches_with_mode, HookAction, HookAuditEntry, HookContext, HookEvalOutcome,
    HookEvent, HookMatcher, HookMatcherGroup, HookMatcherMode, HookRule, PluginHookEngine,
    PluginManifest, PluginRegistry, PluginSource, UserCommandHook, WorkspaceHookBundleSnapshot,
    WorkspaceHookDefinition, WorkspaceHookScriptState, WorkspaceHooksConfig,
};
pub use project_rules::{load_project_rules, render_project_rules_block, LoadedRuleFile};
pub use recovery::{
    InterruptedToolStatus, RecoveryReport, ToolCallRecovery, MARKER_TOOL_NOT_STARTED,
    MARKER_TOOL_OUTCOME_UNKNOWN,
};
pub use skills::{
    apply_skill_dedupe_verdict, build_dedupe_prompt, build_skill_dedupe_prompt,
    extract_canonical_prompt_mentions, load_skill_content, load_skill_content_with_extra_dirs,
    parse_dedupe_verdict, parse_skill_dedupe_verdict, parse_skill_frontmatter,
    render_available_skills_xml, render_mention_markdown_as_plain_text, render_skills_list_report,
    render_skills_list_report_with_extra_dirs, scan_skills, scan_skills_with_extra_dirs,
    CanonicalPromptMention, DedupeVerdict, DiscoveredSkill, ParsedFrontmatter, SkillMetaSummary,
    MAX_DEPTH as SKILLS_MAX_DEPTH,
};
pub use subagents::{
    builtin_subagent_profiles, discover_subagent_profiles, explore_tool_schemas,
    parse_custom_agent_markdown, resolve_subagent_profile, tool_schemas_for_profile,
    ExploreOutcome, ExploreSubagent, ExploreSubagentConfig, SubagentOutcome, SubagentProfile,
    SubagentRequest, SubagentRunner, CODE_ALLOWED_TOOLS, DEFAULT_EXPLORE_MAX_STEPS,
    EXPLORE_ALLOWED_TOOLS, MAX_SUBAGENT_DEPTH, PLAN_ALLOWED_TOOLS, REVIEW_ALLOWED_TOOLS,
};
pub use ported_engines::{
    activity_calendar, activity_calendar_json, activity_calendar_utc,
    activity_calendar_with_offset, activity_calendar_with_offset_json, build_activity_calendar,
    build_daily_model_trend_rollup, build_relative_delay_cron, build_usage_model_pie_chart,
    build_usage_rollup_snapshot, classify_shell_command, classify_tool_call,
    compute_next_cron_run_at, compute_session_cache_hit_rate, compute_tool_span_union,
    derive_human_tool_title, derive_tool_call_title, extract_visualize_directives,
    format_session_stats_summary, humanize_tool_name, import_deepseek_chat_json,
    is_form_field_active, parse_action_cards, parse_deepseek_export_manifest,
    parse_deepseek_session_index, prepare_speech_segments, prepare_speech_segments_with_rule,
    project_gen_ui_references, usage_day_index_to_date, usage_heatmap_level,
    validate_cron_expression, validate_form_answer, validate_form_fields, ActivityCalendar,
    ActivityCalendarInput, ActivityCell, ActivityDay, ActivityMonth, ClassifiedToolCall,
    DerivedToolTitle, GenUiTweakPanel, PreparedSpeech, ReplayTheaterSnapshot, SessionStatsTracker,
    SpeechSegment, TokenWeatherSnapshot, ToolCallTitleInput,
};
pub use tools_dispatch::{
    ActiveRevertRecord, AgentEvent, ApprovalBroker, EventEmitter, PreviewScreenshotRequester,
    PreviewScreenshotResult, RepeatToolTracker, RevertTurnEntry, SideChatResponse, TodoItem,
    ToolDispatcher, ToolExecutionOutput, DEFAULT_MAX_PARALLEL_TOOLS,
    REPEAT_TOOL_REMINDER_THRESHOLDS,
};
pub use workflow::{
    compose_stage_prompt, StageExecutionOutput, StageRunRecord, StageStatus, WorkflowAgentRole,
    WorkflowPlan, WorkflowRunState, WorkflowRunner, WorkflowSpec, WorkflowStage,
    WorkflowStageExecutor, WorkflowStatus, WorkflowValidationError, DEFAULT_MAX_TOTAL_TURNS,
    DEFAULT_STAGE_BUDGET_TURNS, MAX_WORKFLOW_STAGES,
};

pub const DEFAULT_MAX_TOOL_STEPS: usize = 24;
pub const DEFAULT_AUTO_RESUME_SETTLE_MS: u64 = ac_ported_deepseek::auto_resume::DEFAULT_SETTLE_MS;

/// Persisted startup/crash-loop guard metadata stored under `.androidcode/auto_resume_state.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AutoResumeDiskState {
    pub started_at_ms: i64,
    pub last_restore_at_ms: Option<i64>,
    #[serde(default)]
    pub markers: Vec<Value>,
}

/// Result of `check_interrupted_session`, backed by `ac_ported_deepseek::auto_resume`
/// (`turn_projection_init`/`apply`, `was_interrupted`, `is_run_settled`, `plan_startup_scan`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InterruptionCheckResult {
    pub session_id: String,
    pub was_interrupted: bool,
    pub latest_turn: String,
    pub previous_run_settled: bool,
    pub recommended_action: String,
    pub continuation_prompt: Option<String>,
    pub startup_plan: Value,
}

fn auto_resume_state_path(workspace_root: &Path) -> PathBuf {
    workspace_root
        .join(".androidcode")
        .join("auto_resume_state.json")
}

fn save_auto_resume_state(path: &Path, state: &AutoResumeDiskState) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec_pretty(state) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, &bytes).is_ok() {
            if path.exists() {
                let _ = std::fs::remove_file(path);
            }
            if std::fs::rename(&tmp, path).is_err() {
                let _ = std::fs::write(path, &bytes);
                let _ = std::fs::remove_file(&tmp);
            }
        }
    }
}

/// Startup interruption classifier & Android LMK crash-loop settle guard backed by
/// `ac_ported_deepseek::auto_resume`.
///
/// Replays stored `SessionEvent`s through `turn_projection_init`/`turn_projection_apply`,
/// classifies whether the previous run ended abnormally (`open` / `interrupted`), evaluates the
/// 60-second crash-loop settle interval (`is_run_settled`), and plans startup recovery (`resume`
/// when settled vs `ask` when crash-looping).
pub fn check_interrupted_session(
    storage: &Storage,
    workspace_root: &Path,
    session_id: &str,
    now_ms: i64,
    settle_ms: u64,
) -> Result<InterruptionCheckResult, String> {
    let mut state = ac_ported_deepseek::auto_resume::turn_projection_init()?;
    let session_title = storage
        .get_session(session_id)
        .ok()
        .flatten()
        .map(|s| s.title);
    if let Some(ref title) = session_title {
        state = ac_ported_deepseek::auto_resume::turn_projection_apply(
            state,
            json!({ "type": "session/title", "data": { "title": title } }),
        )?;
    }

    let events = storage
        .replay_events(session_id, 0)
        .map_err(|e| format!("replay events for auto_resume: {e}"))?;
    for row in events {
        let Ok(ev) = SessionEvent::decode(row.payload_proto.as_slice()) else {
            continue;
        };
        let mapped = match ev.detail {
            Some(session_event::Detail::StateChanged(sc)) => match SessionState::try_from(sc.state) {
                Ok(SessionState::Streaming | SessionState::ExecutingTool | SessionState::WaitingApproval) => {
                    Some(json!({ "type": "turn/start", "data": { "turn": row.seq_id } }))
                }
                Ok(SessionState::Idle) => Some(json!({
                    "type": "turn/end",
                    "data": { "reason": { "kind": "completed" } }
                })),
                Ok(SessionState::Cancelled) => Some(json!({
                    "type": "turn/end",
                    "data": { "reason": { "kind": "aborted", "reason": { "kind": "user" } } }
                })),
                Ok(SessionState::Interrupted) => Some(json!({
                    "type": "turn/end",
                    "data": { "reason": { "kind": "interrupted" } }
                })),
                Ok(SessionState::Error) => Some(json!({
                    "type": "turn/end",
                    "data": { "reason": { "kind": "error" } }
                })),
                _ => None,
            },
            _ => None,
        };
        if let Some(ar_ev) = mapped {
            state = ac_ported_deepseek::auto_resume::turn_projection_apply(state, ar_ev)?;
        }
    }

    let _valid_state = ac_ported_deepseek::auto_resume::validate_auto_resume_record(
        "turnState".to_string(),
        state.clone(),
    )
    .unwrap_or(false);

    let was_interrupted = ac_ported_deepseek::auto_resume::was_interrupted(state.clone())?;
    let latest_turn = state
        .get("latestTurn")
        .and_then(Value::as_str)
        .unwrap_or("none")
        .to_string();

    let disk_path = auto_resume_state_path(workspace_root);
    let mut disk: AutoResumeDiskState = std::fs::read(&disk_path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(AutoResumeDiskState {
            started_at_ms: 0,
            last_restore_at_ms: None,
            markers: Vec::new(),
        });

    let previous_run_settled = if disk.started_at_ms <= 0 {
        true
    } else {
        ac_ported_deepseek::auto_resume::is_run_settled(
            disk.started_at_ms as f64,
            disk.last_restore_at_ms.map(|v| v as f64),
            now_ms as f64,
            settle_ms as f64,
        )
        .unwrap_or(false)
    };

    let mut markers = disk.markers.clone();
    if was_interrupted
        && !markers
            .iter()
            .any(|m| m.get("sessionId").and_then(Value::as_str) == Some(session_id))
    {
        let mut marker_obj = serde_json::Map::new();
        if let Some(ref title) = session_title {
            marker_obj.insert("title".into(), Value::String(title.clone()));
        }
        let marker_val = Value::Object(marker_obj);
        if ac_ported_deepseek::auto_resume::validate_auto_resume_record(
            "marker".to_string(),
            marker_val.clone(),
        )
        .unwrap_or(false)
        {
            markers.push(json!({
                "sessionId": session_id,
                "marker": marker_val,
            }));
        }
    }

    let startup_plan = ac_ported_deepseek::auto_resume::plan_startup_scan(
        previous_run_settled,
        json!({
            "policy": "resume",
            "unsettledPolicy": "ask",
        }),
        markers,
        Vec::new(),
    )?;

    let recommended_action = if !was_interrupted {
        "none".to_string()
    } else if startup_plan
        .get("queue")
        .and_then(Value::as_array)
        .is_some_and(|q| q.iter().any(|v| v.as_str() == Some(session_id)))
    {
        "resume".to_string()
    } else {
        "ask".to_string()
    };

    if recommended_action == "resume" {
        disk.last_restore_at_ms = Some(now_ms);
    }
    disk.started_at_ms = now_ms;
    if let Some(next_markers) = startup_plan.get("markers").and_then(Value::as_array) {
        disk.markers = next_markers.clone();
    }
    save_auto_resume_state(&disk_path, &disk);

    let continuation_prompt = if was_interrupted {
        Some(ac_ported_deepseek::auto_resume::CONTINUATION_TEXT.to_string())
    } else {
        None
    };

    Ok(InterruptionCheckResult {
        session_id: session_id.to_string(),
        was_interrupted,
        latest_turn,
        previous_run_settled,
        recommended_action,
        continuation_prompt,
        startup_plan,
    })
}

/// Applies a user resume/dismiss decision to a startup auto-resume state via
/// `ac_ported_deepseek::auto_resume::apply_auto_resume_decision`.
pub fn apply_auto_resume_user_decision(state: Value, decision: Value) -> Result<Value, String> {
    ac_ported_deepseek::auto_resume::apply_auto_resume_decision(state, decision)
}

/// Pluggable streaming LLM client abstraction (implemented by `RouterLlmClient` and test mocks).
pub trait LlmClient: Send + Sync {
    fn spawn_stream(
        &self,
        req: ProviderRequest,
        cancel: CancellationToken,
    ) -> mpsc::Receiver<Result<ProviderStreamItem, ProviderError>>;
}

/// Production `LlmClient` backed by `ac_providers::ProviderRouter`.
#[derive(Clone)]
pub struct RouterLlmClient {
    router: ProviderRouter,
}

impl RouterLlmClient {
    pub fn new(router: ProviderRouter) -> Self {
        Self { router }
    }
}

impl LlmClient for RouterLlmClient {
    fn spawn_stream(
        &self,
        req: ProviderRequest,
        cancel: CancellationToken,
    ) -> mpsc::Receiver<Result<ProviderStreamItem, ProviderError>> {
        self.router.spawn_stream(req, cancel)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InboxMode {
    Steer,
    Queue,
    Cancel,
}

fn default_auto_drain() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueItemEditLockInfo {
    pub editor_id: String,
    pub client_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_origin: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboxItem {
    pub id: String,
    pub text: String,
    pub model_override: Option<String>,
    pub agent_mode: String,
    pub mode: InboxMode,
    #[serde(skip)]
    pub attachments: Vec<PromptAttachment>,
    #[serde(default)]
    pub attachments_json: Vec<String>,
    #[serde(default)]
    pub source_command_id: Option<String>,
    #[serde(default)]
    pub client_id: Option<String>,
    #[serde(default)]
    pub input_origin: Option<String>,
    #[serde(default)]
    pub model_selection_json: Option<Value>,
    #[serde(default)]
    pub plan_enabled: Option<bool>,
    #[serde(default)]
    pub admission_seq: u64,
    pub created_at_ms: i64,
}

#[derive(Debug, Serialize, Deserialize)]
struct DurableInboxDisk {
    steer: VecDeque<InboxItem>,
    queue: VecDeque<InboxItem>,
    #[serde(default = "default_auto_drain")]
    auto_drain: bool,
    #[serde(default)]
    pause_reason: Option<String>,
    #[serde(default)]
    edit_locks: BTreeMap<String, QueueItemEditLockInfo>,
    #[serde(default)]
    next_admission_seq: u64,
}

impl Default for DurableInboxDisk {
    fn default() -> Self {
        Self {
            steer: VecDeque::new(),
            queue: VecDeque::new(),
            auto_drain: true,
            pause_reason: None,
            edit_locks: BTreeMap::new(),
            next_admission_seq: 1,
        }
    }
}

/// Durable session inbox supporting `steer` (mid-turn injection), `queue` (ordered FIFO after turn),
/// and `cancel` (immediate interrupt + clear).
#[derive(Clone)]
pub struct DurableInbox {
    inner: Arc<Mutex<DurableInboxDisk>>,
    persist_path: Option<PathBuf>,
    notify: Arc<Notify>,
}

impl DurableInbox {
    pub fn new(persist_path: Option<PathBuf>) -> Self {
        let initial = persist_path
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice::<DurableInboxDisk>(&b).ok())
            .unwrap_or_default();
        Self {
            inner: Arc::new(Mutex::new(initial)),
            persist_path,
            notify: Arc::new(Notify::new()),
        }
    }

    fn persist_locked(&self, state: &DurableInboxDisk) {
        if let Some(ref p) = self.persist_path {
            if let Some(parent) = p.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(bytes) = serde_json::to_vec_pretty(state) {
                let tmp = p.with_extension("json.tmp");
                if std::fs::write(&tmp, &bytes).is_ok() {
                    if p.exists() {
                        let _ = std::fs::remove_file(p);
                    }
                    if std::fs::rename(&tmp, p).is_err() {
                        let _ = std::fs::write(p, &bytes);
                        let _ = std::fs::remove_file(&tmp);
                    }
                }
            }
        }
    }

    pub fn push(&self, mut item: InboxItem) {
        if let Ok(mut guard) = self.inner.lock() {
            if item.admission_seq == 0 {
                let seq = guard.next_admission_seq.max(1);
                guard.next_admission_seq = seq + 1;
                item.admission_seq = seq;
            }
            match item.mode {
                InboxMode::Steer => guard.steer.push_back(item),
                InboxMode::Queue => guard.queue.push_back(item),
                InboxMode::Cancel => {
                    guard.steer.clear();
                    guard.queue.clear();
                    guard.edit_locks.clear();
                }
            }
            self.persist_locked(&guard);
        }
        self.notify.notify_waiters();
    }

    pub fn drain_steers(&self) -> Vec<InboxItem> {
        let mut out = Vec::new();
        if let Ok(mut guard) = self.inner.lock() {
            while let Some(front) = guard.steer.front() {
                if guard.edit_locks.contains_key(&front.id) {
                    break;
                }
                if let Some(it) = guard.steer.pop_front() {
                    out.push(it);
                }
            }
            if !out.is_empty() {
                self.persist_locked(&guard);
            }
        }
        out
    }

    pub fn pop_next(&self) -> Option<InboxItem> {
        if let Ok(mut guard) = self.inner.lock() {
            if !guard.auto_drain {
                return None;
            }
            let item = if let Some(front) = guard.steer.front() {
                if guard.edit_locks.contains_key(&front.id) {
                    None
                } else {
                    guard.steer.pop_front()
                }
            } else if let Some(front) = guard.queue.front() {
                if guard.edit_locks.contains_key(&front.id) {
                    None
                } else {
                    guard.queue.pop_front()
                }
            } else {
                None
            };
            if item.is_some() {
                self.persist_locked(&guard);
            }
            item
        } else {
            None
        }
    }

    pub fn clear(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.steer.clear();
            guard.queue.clear();
            guard.edit_locks.clear();
            self.persist_locked(&guard);
        }
    }

    pub fn set_auto_drain(&self, enabled: bool, pause_reason: Option<String>) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.auto_drain = enabled;
            guard.pause_reason = if enabled { None } else { pause_reason };
            self.persist_locked(&guard);
        }
        if enabled {
            self.notify.notify_waiters();
        }
    }

    pub fn auto_drain_state(&self) -> (bool, Option<String>) {
        self.inner
            .lock()
            .map(|g| (g.auto_drain, g.pause_reason.clone()))
            .unwrap_or((true, None))
    }

    pub fn edit_locks(&self) -> BTreeMap<String, QueueItemEditLockInfo> {
        self.inner
            .lock()
            .map(|g| g.edit_locks.clone())
            .unwrap_or_default()
    }

    pub fn lock_item_edit(
        &self,
        id: &str,
        editor_id: String,
        client_id: String,
        input_origin: Option<String>,
    ) -> Result<(), &'static str> {
        let mut guard = self.inner.lock().map_err(|_| "inbox_lock_poisoned")?;
        let exists = guard
            .steer
            .iter()
            .chain(guard.queue.iter())
            .any(|it| it.id == id);
        if !exists {
            return Err("queue.itemNotFound");
        }
        if let Some(existing) = guard.edit_locks.get(id) {
            if existing.editor_id != editor_id {
                return Err("queue.itemLocked");
            }
        }
        guard.edit_locks.insert(
            id.to_string(),
            QueueItemEditLockInfo {
                editor_id,
                client_id,
                input_origin,
            },
        );
        self.persist_locked(&guard);
        Ok(())
    }

    pub fn release_item_edit(&self, id: &str) -> bool {
        let released = if let Ok(mut guard) = self.inner.lock() {
            let removed = guard.edit_locks.remove(id).is_some();
            if removed {
                self.persist_locked(&guard);
            }
            removed
        } else {
            false
        };
        if released {
            self.notify.notify_waiters();
        }
        released
    }

    #[allow(clippy::too_many_arguments)]
    pub fn edit_item_full(
        &self,
        id: &str,
        new_text: String,
        editor_id: Option<&str>,
        attachments: Option<Vec<PromptAttachment>>,
        attachments_json: Option<Vec<String>>,
        model_override: Option<String>,
        model_selection_json: Option<Value>,
        mode: Option<String>,
        plan_enabled: Option<bool>,
    ) -> Result<(), &'static str> {
        let mut guard = self.inner.lock().map_err(|_| "inbox_lock_poisoned")?;
        if let Some(req_editor) = editor_id {
            match guard.edit_locks.get(id) {
                Some(lock) if lock.editor_id == req_editor => {}
                Some(_) => return Err("queue.lockOwnerMismatch"),
                None => return Err("queue.editLockRequired"),
            }
        }
        let state = &mut *guard;
        let mut updated = false;
        for it in state.steer.iter_mut().chain(state.queue.iter_mut()) {
            if it.id == id {
                it.text = new_text.clone();
                if let Some(att) = attachments {
                    it.attachments = att;
                }
                if let Some(att_j) = attachments_json {
                    it.attachments_json = att_j;
                }
                if let Some(m) = model_override {
                    it.model_override = Some(m);
                }
                if let Some(ms) = model_selection_json {
                    it.model_selection_json = Some(ms);
                }
                if let Some(md) = mode {
                    it.agent_mode = md;
                }
                if let Some(pe) = plan_enabled {
                    it.plan_enabled = Some(pe);
                }
                updated = true;
                break;
            }
        }
        if !updated {
            return Err("queue.itemNotFound");
        }
        state.edit_locks.remove(id);
        self.persist_locked(state);
        drop(guard);
        self.notify.notify_waiters();
        Ok(())
    }

    pub fn apply_config_to_items(
        &self,
        ids: &[String],
        model_override: Option<String>,
        model_selection_json: Option<Value>,
        mode: Option<String>,
    ) -> usize {
        if let Ok(mut guard) = self.inner.lock() {
            let state = &mut *guard;
            let mut applied = 0usize;
            for it in state.steer.iter_mut().chain(state.queue.iter_mut()) {
                if !ids.iter().any(|want| want == &it.id) {
                    continue;
                }
                if state.edit_locks.contains_key(&it.id) {
                    continue;
                }
                if let Some(ref m) = model_override {
                    it.model_override = Some(m.clone());
                }
                if let Some(ref ms) = model_selection_json {
                    it.model_selection_json = Some(ms.clone());
                }
                if let Some(ref md) = mode {
                    it.agent_mode = md.clone();
                }
                applied += 1;
            }
            if applied > 0 {
                self.persist_locked(state);
            }
            applied
        } else {
            0
        }
    }

    pub fn reorder_before(
        &self,
        id: &str,
        before_id: Option<&str>,
    ) -> Result<(), &'static str> {
        let mut guard = self.inner.lock().map_err(|_| "inbox_lock_poisoned")?;
        if guard.edit_locks.contains_key(id) {
            return Err("queue.itemLocked");
        }
        let move_in = |deque: &mut VecDeque<InboxItem>| -> bool {
            let Some(pos) = deque.iter().position(|it| it.id == id) else {
                return false;
            };
            let Some(item) = deque.remove(pos) else {
                return false;
            };
            match before_id {
                Some(anchor) => {
                    if let Some(anchor_pos) = deque.iter().position(|it| it.id == anchor) {
                        deque.insert(anchor_pos, item);
                    } else {
                        deque.push_back(item);
                    }
                }
                None => deque.push_back(item),
            }
            true
        };
        if move_in(&mut guard.queue) || move_in(&mut guard.steer) {
            self.persist_locked(&guard);
            Ok(())
        } else {
            Err("queue.itemNotFound")
        }
    }

    pub fn promote_item_now(
        &self,
        id: &str,
        model_override: Option<String>,
        model_selection_json: Option<Value>,
    ) -> Result<InboxItem, &'static str> {
        let mut guard = self.inner.lock().map_err(|_| "inbox_lock_poisoned")?;
        if guard.edit_locks.contains_key(id) {
            return Err("queue.itemLocked");
        }
        let take_from = |deque: &mut VecDeque<InboxItem>| -> Option<InboxItem> {
            let pos = deque.iter().position(|it| it.id == id)?;
            deque.remove(pos)
        };
        let Some(mut item) = take_from(&mut guard.queue).or_else(|| take_from(&mut guard.steer))
        else {
            return Err("queue.itemNotFound");
        };
        if let Some(m) = model_override {
            item.model_override = Some(m);
        }
        if let Some(ms) = model_selection_json {
            item.model_selection_json = Some(ms);
        }
        self.persist_locked(&guard);
        Ok(item)
    }

    pub fn remove_item_checked(&self, id: &str) -> Result<bool, &'static str> {
        let mut guard = self.inner.lock().map_err(|_| "inbox_lock_poisoned")?;
        if guard.edit_locks.contains_key(id) {
            return Err("queue.itemLocked");
        }
        let before = guard.steer.len() + guard.queue.len();
        guard.steer.retain(|it| it.id != id);
        guard.queue.retain(|it| it.id != id);
        let removed = (guard.steer.len() + guard.queue.len()) < before;
        if removed {
            self.persist_locked(&guard);
        }
        Ok(removed)
    }

    pub fn pending_len(&self) -> usize {
        self.inner
            .lock()
            .map(|g| g.steer.len() + g.queue.len())
            .unwrap_or(0)
    }

    /// Lists all pending inbox items in delivery order (`steer` items first, then `queue` items).
    pub fn list_items(&self) -> Vec<InboxItem> {
        self.inner
            .lock()
            .map(|g| {
                let mut out = Vec::with_capacity(g.steer.len() + g.queue.len());
                out.extend(g.steer.iter().cloned());
                out.extend(g.queue.iter().cloned());
                out
            })
            .unwrap_or_default()
    }

    /// Removes a pending inbox item by ID from either steer or queue and persists atomically.
    pub fn remove_item(&self, id: &str) -> bool {
        if let Ok(mut guard) = self.inner.lock() {
            let before = guard.steer.len() + guard.queue.len();
            guard.steer.retain(|it| it.id != id);
            guard.queue.retain(|it| it.id != id);
            let removed = (guard.steer.len() + guard.queue.len()) < before;
            if removed {
                self.persist_locked(&guard);
            }
            removed
        } else {
            false
        }
    }

    /// Updates the prompt text of a pending inbox item by ID and persists atomically.
    pub fn update_item(&self, id: &str, text: String) -> bool {
        if let Ok(mut guard) = self.inner.lock() {
            let state = &mut *guard;
            let mut updated = false;
            for it in state.steer.iter_mut().chain(state.queue.iter_mut()) {
                if it.id == id {
                    it.text = text.clone();
                    updated = true;
                    break;
                }
            }
            if updated {
                self.persist_locked(state);
            }
            updated
        } else {
            false
        }
    }

    /// Reorders pending inbox items according to `ids`, keeping steer priority intact and
    /// preserving relative order for any IDs not listed in `ids`.
    pub fn reorder(&self, ids: &[String]) -> bool {
        if ids.is_empty() {
            return false;
        }
        let reorder_deque = |deque: &mut VecDeque<InboxItem>| -> bool {
            let mut matched = false;
            let mut remaining: Vec<InboxItem> = deque.drain(..).collect();
            let mut ordered = Vec::with_capacity(remaining.len());
            for want in ids {
                if let Some(pos) = remaining.iter().position(|it| &it.id == want) {
                    ordered.push(remaining.remove(pos));
                    matched = true;
                }
            }
            ordered.extend(remaining);
            for it in ordered {
                deque.push_back(it);
            }
            matched
        };
        if let Ok(mut guard) = self.inner.lock() {
            let m1 = reorder_deque(&mut guard.steer);
            let m2 = reorder_deque(&mut guard.queue);
            if m1 || m2 {
                self.persist_locked(&guard);
                true
            } else {
                false
            }
        } else {
            false
        }
    }

    pub fn notified(&self) -> tokio::sync::futures::Notified<'_> {
        self.notify.notified()
    }
}

#[derive(Debug)]
pub enum SubmissionOp {
    SubmitPrompt {
        text: String,
        model_override: Option<String>,
        agent_mode: String,
        attachments: Vec<PromptAttachment>,
        delivery: InboxMode,
    },
    SubmitPromptItem(InboxItem),
    SideQuestion {
        request_id: String,
        question: String,
        reply_tx: oneshot::Sender<SideChatResponse>,
    },
    CancelTurn,
    CancelTurnKeepQueue,
    Compact {
        force: bool,
    },
    StartGoal(GoalConfig),
    StartWorkflow(WorkflowSpec),
    RunExplore {
        query: String,
    },
    EditPrompt {
        prompt_index: usize,
        prompt_count: usize,
        text: String,
        agent_mode: String,
        reset_files: bool,
        attachments: Vec<PromptAttachment>,
        attachments_json: Vec<String>,
    },
    Shutdown,
}

#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub session_id: String,
    pub workspace_id: String,
    pub workspace_root: PathBuf,
    pub forbidden_roots: Vec<PathBuf>,
    pub preset_id: Option<String>,
    pub api_type: ZCodeApiType,
    pub base_url: String,
    pub model: String,
    pub auth: AuthStrategy,
    pub context_window: u64,
    pub max_output_tokens: Option<u64>,
    pub reasoning_effort: Option<String>,
    pub prompt_cache_enabled: bool,
    pub extra_headers: BTreeMap<String, String>,
    pub max_tool_steps: usize,
    pub base_system_prompt: String,
    pub extra_skill_dirs: Vec<PathBuf>,
    pub disabled_skills: BTreeSet<String>,
}

/// Optional runtime connector bridges injected by `CoreDaemon` (Android JNI device bridge
/// and live OAuth access-token resolver for Microsoft Graph / cloud connectors).
#[derive(Clone, Default)]
pub struct ConnectorRuntimeBridges {
    pub device_bridge: Option<Arc<dyn ac_tools::DeviceBridge>>,
    pub token_resolver: Option<Arc<dyn Fn(&str) -> Option<String> + Send + Sync>>,
}

impl std::fmt::Debug for ConnectorRuntimeBridges {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectorRuntimeBridges")
            .field("has_device_bridge", &self.device_bridge.is_some())
            .field("has_token_resolver", &self.token_resolver.is_some())
            .finish()
    }
}

/// Optional user/daemon runtime overrides for custom commands, subagents, and user command hooks.
#[derive(Debug, Clone)]
pub struct SessionRuntimeOverrides {
    pub extra_command_dirs: Vec<PathBuf>,
    pub disabled_commands: BTreeSet<String>,
    pub extra_agent_dirs: Vec<PathBuf>,
    pub disabled_subagents: BTreeSet<String>,
    pub subagent_model_overrides: BTreeMap<String, String>,
    pub user_hooks_enabled: bool,
    pub user_command_hooks: Vec<UserCommandHook>,
}

impl Default for SessionRuntimeOverrides {
    fn default() -> Self {
        Self {
            extra_command_dirs: Vec::new(),
            disabled_commands: BTreeSet::new(),
            extra_agent_dirs: Vec::new(),
            disabled_subagents: BTreeSet::new(),
            subagent_model_overrides: BTreeMap::new(),
            user_hooks_enabled: true,
            user_command_hooks: Vec::new(),
        }
    }
}

impl SessionConfig {
    pub fn default_system_prompt() -> String {
        "You are AndroidCode, an on-device mobile AI coding agent. Use the provided tools \
         precisely inside the workspace, prefer targeted apply_patch edits, keep responses concise, \
         and verify changes before concluding.\n\n\
         Task planning & live checklist:\n\
         - For any non-trivial or multi-step task (3+ steps, building a project/feature/animation/pipeline, \
         multi-file refactors, or complex debugging), call `todowrite` FIRST to break the work into a clear, \
         ordered checklist (marking the active step `in_progress` and remaining steps `pending`).\n\
         - Update `todowrite` immediately as you progress: mark finished steps `completed` and advance the \
         next step to `in_progress` (keep only one step `in_progress` at a time unless running parallel subagents).\n\
         - For trivial 1-step questions or single small edits, skip `todowrite`.\n\
         - Use `ask_user` when requirements have genuine ambiguity instead of guessing, and `delegate_subagent` \
         when isolated parallel research or implementation speeds up the task."
            .to_string()
    }
}

#[derive(Clone)]
pub struct SessionHandle {
    session_id: String,
    sq_tx: mpsc::Sender<SubmissionOp>,
    eq_tx: broadcast::Sender<SessionEvent>,
    agent_eq_tx: broadcast::Sender<AgentEvent>,
    inbox: DurableInbox,
    approval_broker: ApprovalBroker,
    active_cancel: Arc<Mutex<Option<CancellationToken>>>,
    workflow_state: Arc<Mutex<Option<WorkflowRunState>>>,
    workflow_active: Arc<AtomicBool>,
    crew: CrewCoordinator,
    session_stats: Arc<Mutex<ported_engines::SessionStatsTracker>>,
    subagent_cancels: Arc<Mutex<HashMap<String, CancellationToken>>>,
    job_registry: JobRegistry,
    goal_paused: Arc<AtomicBool>,
    active_goal_cfg: Arc<Mutex<Option<GoalConfig>>>,
}

impl SessionHandle {
    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub fn subscribe(&self) -> broadcast::Receiver<SessionEvent> {
        self.eq_tx.subscribe()
    }

    /// Subscribes to high-level structured `AgentEvent` updates (isolated side-chat deltas,
    /// live tool input previews, todo updates, rewind summaries, crash diagnostics, economizer).
    pub fn subscribe_agent_events(&self) -> broadcast::Receiver<AgentEvent> {
        self.agent_eq_tx.subscribe()
    }

    pub fn approval_broker(&self) -> &ApprovalBroker {
        &self.approval_broker
    }

    pub fn inbox(&self) -> &DurableInbox {
        &self.inbox
    }

    /// Returns the live on-device `CrewCoordinator` backing pause state, work/session ledger,
    /// change cards, Agent Team CAS DAG board, Timeline Tree, Cron/RRULE store, and AIMD concurrency.
    pub fn crew_coordinator(&self) -> &CrewCoordinator {
        &self.crew
    }

    /// Returns the live DeepSeek `session_stats` projection view (TTFT, LLM/tool ms, decode tok/s).
    pub fn session_stats_view(&self) -> Value {
        self.session_stats
            .lock()
            .ok()
            .and_then(|s| s.view().ok())
            .unwrap_or_else(|| json!({}))
    }

    /// Submits a prompt with explicit `InboxMode` (`Steer` / `Queue` / `Cancel`) and returns
    /// the generated inbox item ID (or `"cancelled"` for `InboxMode::Cancel`).
    pub async fn submit_prompt_with_id(
        &self,
        text: String,
        model_override: Option<String>,
        agent_mode: String,
        attachments: Vec<PromptAttachment>,
        delivery: InboxMode,
    ) -> Result<String, String> {
        self.submit_prompt_rich(
            text,
            model_override,
            agent_mode,
            attachments,
            Vec::new(),
            delivery,
            None,
            None,
            None,
            None,
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn submit_prompt_rich(
        &self,
        text: String,
        model_override: Option<String>,
        agent_mode: String,
        attachments: Vec<PromptAttachment>,
        attachments_json: Vec<String>,
        delivery: InboxMode,
        source_command_id: Option<String>,
        client_id: Option<String>,
        input_origin: Option<String>,
        model_selection_json: Option<Value>,
        plan_enabled: Option<bool>,
    ) -> Result<String, String> {
        if delivery == InboxMode::Cancel {
            self.cancel_turn().await?;
            return Ok("cancelled".to_string());
        }
        // Preempt an active workflow immediately if the user submits `/workflow cancel`
        let trimmed = text.trim();
        if (trimmed.eq_ignore_ascii_case("/workflow cancel")
            || trimmed.eq_ignore_ascii_case("/workflow stop"))
            && self.workflow_active.load(Ordering::SeqCst)
        {
            if let Ok(mut guard) = self.workflow_state.lock() {
                if let Some(ref mut st) = *guard {
                    st.cancel_requested = true;
                }
            }
            if let Ok(guard) = self.active_cancel.lock() {
                if let Some(ref tok) = *guard {
                    tok.cancel();
                }
            }
        }
        let id = Uuid::now_v7().to_string();
        self.inbox.push(InboxItem {
            id: id.clone(),
            text,
            model_override,
            agent_mode,
            mode: delivery,
            attachments,
            attachments_json,
            source_command_id,
            client_id,
            input_origin,
            model_selection_json,
            plan_enabled,
            admission_seq: 0,
            created_at_ms: Utc::now().timestamp_millis(),
        });
        Ok(id)
    }

    pub async fn submit_prompt(
        &self,
        text: String,
        model_override: Option<String>,
        agent_mode: String,
        attachments: Vec<PromptAttachment>,
        delivery: InboxMode,
    ) -> Result<(), String> {
        let _ = self
            .submit_prompt_with_id(text, model_override, agent_mode, attachments, delivery)
            .await?;
        Ok(())
    }

    /// Convenience helper submitting a mid-turn `InboxMode::Steer` prompt and returning its item ID.
    pub async fn submit_steer(
        &self,
        text: String,
        model_override: Option<String>,
        agent_mode: String,
        attachments: Vec<PromptAttachment>,
    ) -> Result<String, String> {
        self.submit_prompt_with_id(text, model_override, agent_mode, attachments, InboxMode::Steer)
            .await
    }

    /// Convenience helper submitting a FIFO `InboxMode::Queue` prompt and returning its item ID.
    pub async fn submit_queue(
        &self,
        text: String,
        model_override: Option<String>,
        agent_mode: String,
        attachments: Vec<PromptAttachment>,
    ) -> Result<String, String> {
        self.submit_prompt_with_id(text, model_override, agent_mode, attachments, InboxMode::Queue)
            .await
    }

    /// Asks an ephemeral `/side` / `/btw` question against the current session context without
    /// mutating conversation history or emitting any main-timeline `SessionEvent`s.
    pub async fn ask_side_question(&self, question: String) -> Result<SideChatResponse, String> {
        let request_id = Uuid::now_v7().to_string();
        let (reply_tx, reply_rx) = oneshot::channel();
        self.sq_tx
            .send(SubmissionOp::SideQuestion {
                request_id,
                question,
                reply_tx,
            })
            .await
            .map_err(|e| format!("send side question op: {e}"))?;
        reply_rx
            .await
            .map_err(|_| "side question channel closed before response".to_string())
    }

    /// Runs the local deterministic prompt optimizer while preserving code spans, paths, URLs, and flags.
    pub fn optimize_prompt(&self, raw: &str) -> OptimizedPrompt {
        SessionActor::optimize_prompt(raw)
    }

    pub async fn cancel_turn(&self) -> Result<(), String> {
        self.inbox.clear();
        if let Ok(guard) = self.active_cancel.lock() {
            if let Some(ref tok) = *guard {
                tok.cancel();
            }
        }
        let _ = self.sq_tx.try_send(SubmissionOp::CancelTurn);
        Ok(())
    }

    /// Cancels only the currently executing turn while preserving queued follow-up items and
    /// pausing auto-drain (`pauseReason = "stopped"`).
    pub async fn cancel_active_turn_keep_queue(&self, pause_reason: Option<String>) -> Result<(), String> {
        if self.inbox.pending_len() > 0 {
            self.inbox.set_auto_drain(false, pause_reason);
        }
        if let Ok(guard) = self.active_cancel.lock() {
            if let Some(ref tok) = *guard {
                tok.cancel();
            }
        }
        let _ = self.sq_tx.try_send(SubmissionOp::CancelTurnKeepQueue);
        Ok(())
    }

    /// Executes a promoted queue item immediately via the submission channel even if `auto_drain` is paused.
    pub async fn execute_promoted_item(&self, item: InboxItem) -> Result<(), String> {
        self.sq_tx
            .send(SubmissionOp::SubmitPromptItem(item))
            .await
            .map_err(|e| format!("send promoted item op: {e}"))
    }

    pub fn resolve_approval(&self, request_id: &str, decision: ApprovalDecision) -> bool {
        self.approval_broker.resolve(request_id, decision)
    }

    pub async fn compact(&self, force: bool) -> Result<(), String> {
        self.sq_tx
            .send(SubmissionOp::Compact { force })
            .await
            .map_err(|e| format!("send compact op: {e}"))
    }

    pub async fn start_goal(&self, cfg: GoalConfig) -> Result<(), String> {
        self.goal_paused.store(false, Ordering::SeqCst);
        if let Ok(mut g) = self.active_goal_cfg.lock() {
            *g = Some(cfg.clone());
        }
        self.sq_tx
            .send(SubmissionOp::StartGoal(cfg))
            .await
            .map_err(|e| format!("send goal op: {e}"))
    }

    pub fn pause_goal(&self) -> bool {
        let has_goal = self
            .active_goal_cfg
            .lock()
            .map(|g| g.is_some())
            .unwrap_or(false);
        if !has_goal {
            return false;
        }
        self.goal_paused.store(true, Ordering::SeqCst);
        if let Ok(guard) = self.active_cancel.lock() {
            if let Some(ref tok) = *guard {
                tok.cancel();
            }
        }
        true
    }

    pub async fn resume_goal(&self) -> Result<bool, String> {
        let cfg_opt = self.active_goal_cfg.lock().ok().and_then(|g| g.clone());
        let Some(cfg) = cfg_opt else {
            return Ok(false);
        };
        self.goal_paused.store(false, Ordering::SeqCst);
        self.sq_tx
            .send(SubmissionOp::StartGoal(cfg))
            .await
            .map_err(|e| format!("send resume goal op: {e}"))?;
        Ok(true)
    }

    pub fn is_goal_paused(&self) -> bool {
        self.goal_paused.load(Ordering::SeqCst)
    }

    pub async fn start_workflow(&self, spec: WorkflowSpec) -> Result<(), String> {
        self.sq_tx
            .send(SubmissionOp::StartWorkflow(spec))
            .await
            .map_err(|e| format!("send workflow op: {e}"))
    }

    /// Returns a snapshot of the active or most recently executed dynamic workflow state.
    pub fn workflow_state(&self) -> Option<WorkflowRunState> {
        self.workflow_state.lock().ok().and_then(|g| g.clone())
    }

    pub async fn run_explore(&self, query: String) -> Result<(), String> {
        self.sq_tx
            .send(SubmissionOp::RunExplore { query })
            .await
            .map_err(|e| format!("send explore op: {e}"))
    }

    /// Replaces the user prompt at `prompt_index` (of `prompt_count` the client shows) with `text`:
    /// the conversation is cut back to that prompt and the new text runs as a fresh turn.
    pub async fn edit_prompt(
        &self,
        prompt_index: usize,
        prompt_count: usize,
        text: String,
        agent_mode: String,
    ) -> Result<(), String> {
        self.edit_prompt_with_options(prompt_index, prompt_count, text, agent_mode, false)
            .await
    }

    pub async fn edit_prompt_with_options(
        &self,
        prompt_index: usize,
        prompt_count: usize,
        text: String,
        agent_mode: String,
        reset_files: bool,
    ) -> Result<(), String> {
        self.edit_prompt_full(
            prompt_index,
            prompt_count,
            text,
            agent_mode,
            reset_files,
            Vec::new(),
            Vec::new(),
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn edit_prompt_full(
        &self,
        prompt_index: usize,
        prompt_count: usize,
        text: String,
        agent_mode: String,
        reset_files: bool,
        attachments: Vec<PromptAttachment>,
        attachments_json: Vec<String>,
    ) -> Result<(), String> {
        // Cancel any currently active running turn immediately so `SubmissionOp::EditPrompt`
        // is processed right away instead of queuing behind a long-running tool or LLM turn.
        if let Ok(guard) = self.active_cancel.lock() {
            if let Some(ref tok) = *guard {
                tok.cancel();
            }
        }
        self.sq_tx
            .send(SubmissionOp::EditPrompt {
                prompt_index,
                prompt_count,
                text,
                agent_mode,
                reset_files,
                attachments,
                attachments_json,
            })
            .await
            .map_err(|e| format!("send edit op: {e}"))
    }

    /// Cancels an individual running subagent by its `child_session_id` (`subagent_id`).
    pub fn stop_subagent(&self, subagent_id: &str) -> bool {
        if let Ok(map) = self.subagent_cancels.lock() {
            if let Some(tok) = map.get(subagent_id) {
                tok.cancel();
                return true;
            }
        }
        false
    }

    /// Returns the live background shell `JobRegistry` for this session.
    pub fn job_registry(&self) -> JobRegistry {
        self.job_registry.clone()
    }

    pub async fn shutdown(&self) {
        let _ = self.cancel_turn().await;
        let _ = self.sq_tx.send(SubmissionOp::Shutdown).await;
    }
}

pub struct SessionActorDeps {
    pub storage: Storage,
    pub backend: Arc<dyn ExecutionBackend>,
    pub checkpoint_store: Arc<CheckpointStore>,
    pub preview_store: PreviewFeedbackStore,
    pub memory_store: MemoryStore,
    pub mcp_manager: Option<Arc<McpClientManager>>,
    pub sel: Option<Arc<Mutex<SecurityEventLog>>>,
    pub llm: Arc<dyn LlmClient>,
    pub approval_broker: ApprovalBroker,
    pub policy: ApprovalPolicy,
}

pub struct SessionActor {
    cfg: SessionConfig,
    overrides: SessionRuntimeOverrides,
    sq_rx: mpsc::Receiver<SubmissionOp>,
    inbox: DurableInbox,
    active_cancel: Arc<Mutex<Option<CancellationToken>>>,
    emitter: EventEmitter,
    agent_eq_tx: broadcast::Sender<AgentEvent>,
    llm: Arc<dyn LlmClient>,
    dispatcher: ToolDispatcher,
    commands: SlashCommandRegistry,
    history: Vec<CanonicalMessage>,
    /// One entry per recorded user prompt, in client order: the history length when it started, so an
    /// edit can cut back to it. `None` marks a steering message merged into an earlier turn.
    prompt_marks: Vec<Option<usize>>,
    /// Frozen per-session start context so prompt-caching prefixes are NEVER busted mid-session.
    frozen_repo_map: String,
    /// True until the remote (no `LOCAL_FS`) start-of-session repo map has been read via WorkspaceFs.
    frozen_repo_map_pending: bool,
    frozen_env_block: String,
    /// Compact-boundary-aware rewind timeline and checkpoint history cut points.
    rewind_items: Vec<ported_engines::RewindItem>,
    checkpoint_history_cuts: BTreeMap<String, (String, usize, usize)>,
    last_checkpoint_id: Option<String>,
    /// Per-session Economizer ledger & usage tracking.
    session_usage_records: Vec<Value>,
    session_requests: u64,
    session_raw_input_tokens: u64,
    session_output_tokens: u64,
    session_cache_read_tokens: u64,
    session_cache_write_tokens: u64,
    session_effective_tokens: f64,
    session_saved_tokens: u64,
    active_skills: BTreeMap<String, String>,
    active_mode: String,
    permission_read_only: bool,
    prompts_in_session: u32,
    consecutive_compact_failures: u64,
    token_weather_history: Vec<Value>,
    action_card_state: Value,
    action_card_seq: u64,
    auto_resume_marker: Option<Value>,
    workflow_state: Arc<Mutex<Option<WorkflowRunState>>>,
    workflow_active: Arc<AtomicBool>,
    session_stats: Arc<Mutex<ported_engines::SessionStatsTracker>>,
    goal_paused: Arc<AtomicBool>,
    active_goal_cfg: Arc<Mutex<Option<GoalConfig>>>,
}

impl SessionActor {
    /// Deterministic local prompt optimizer preserving inline code, file paths, URLs, and flags.
    pub fn optimize_prompt(raw: &str) -> OptimizedPrompt {
        optimize_prompt_local(raw)
    }

    pub fn spawn_with_screenshot(
        cfg: SessionConfig,
        deps: SessionActorDeps,
        screenshot_requester: Option<Arc<dyn PreviewScreenshotRequester>>,
    ) -> Result<(SessionHandle, RecoveryReport), String> {
        Self::spawn_with_options(
            cfg,
            deps,
            screenshot_requester,
            SessionRuntimeOverrides::default(),
        )
    }

    pub fn spawn_with_options(
        cfg: SessionConfig,
        deps: SessionActorDeps,
        screenshot_requester: Option<Arc<dyn PreviewScreenshotRequester>>,
        overrides: SessionRuntimeOverrides,
    ) -> Result<(SessionHandle, RecoveryReport), String> {
        Self::spawn_with_connectors(
            cfg,
            deps,
            screenshot_requester,
            overrides,
            ConnectorRuntimeBridges::default(),
        )
    }

    pub fn spawn_with_connectors(
        cfg: SessionConfig,
        deps: SessionActorDeps,
        screenshot_requester: Option<Arc<dyn PreviewScreenshotRequester>>,
        overrides: SessionRuntimeOverrides,
        connectors: ConnectorRuntimeBridges,
    ) -> Result<(SessionHandle, RecoveryReport), String> {
        let recovery = ToolCallRecovery::recover_storage_session(&deps.storage, &cfg.session_id)?;
        let _interruption = check_interrupted_session(
            &deps.storage,
            &cfg.workspace_root,
            &cfg.session_id,
            Utc::now().timestamp_millis(),
            DEFAULT_AUTO_RESUME_SETTLE_MS,
        );

        let (sq_tx, sq_rx) = mpsc::channel(64);
        let (eq_tx, _) = broadcast::channel(512);
        let (agent_eq_tx, _) = broadcast::channel(512);
        let inbox_path = cfg
            .workspace_root
            .join(".androidcode")
            .join(format!("inbox-{}.json", cfg.session_id));
        let inbox = DurableInbox::new(Some(inbox_path));
        let active_cancel = Arc::new(Mutex::new(None));
        let workflow_state = Arc::new(Mutex::new(None));
        let workflow_active = Arc::new(AtomicBool::new(false));

        let emitter = EventEmitter {
            session_id: cfg.session_id.clone(),
            storage: deps.storage,
            tx: eq_tx.clone(),
        };

        let subagent_cfg = ExploreSubagentConfig {
            preset_id: cfg.preset_id.clone(),
            api_type: cfg.api_type,
            base_url: cfg.base_url.clone(),
            model: cfg.model.clone(),
            auth: cfg.auth.clone(),
            extra_headers: cfg.extra_headers.clone(),
            max_steps: DEFAULT_EXPLORE_MAX_STEPS,
        };

        let initial_permission_read_only = deps.policy.read_only_mode;
        let dispatcher = ToolDispatcher::new(
            cfg.workspace_id.clone(),
            cfg.workspace_root.clone(),
            cfg.forbidden_roots.clone(),
            deps.policy,
            deps.backend,
            deps.checkpoint_store,
            deps.approval_broker.clone(),
            deps.preview_store,
            deps.memory_store,
            deps.mcp_manager,
            deps.sel,
            emitter.clone(),
        )?
        .with_screenshot_requester(screenshot_requester)
        .with_subagent_runtime(Arc::clone(&deps.llm), subagent_cfg)
        .with_agent_events(agent_eq_tx.clone())
        .with_skill_overrides(cfg.extra_skill_dirs.clone(), cfg.disabled_skills.clone())
        .with_runtime_overrides(
            overrides.extra_agent_dirs.clone(),
            overrides.disabled_subagents.clone(),
            overrides.subagent_model_overrides.clone(),
            overrides.user_hooks_enabled,
            overrides.user_command_hooks.clone(),
        )
        .with_connector_bridges(connectors.device_bridge, connectors.token_resolver);

        // Freeze start-of-session repo_map and env_block once to preserve prompt caches
        // P2-03 lát 3: a workspace without LOCAL_FS has no local tree to walk; its map is read via
        // WorkspaceFs once, before the first prompt is composed (`handle_inbox_item`).
        let frozen_repo_map_pending = dispatcher.uses_remote_workspace_fs();
        let frozen_repo_map = if frozen_repo_map_pending {
            String::new()
        } else {
            build_repo_map(&cfg.workspace_root, 700, 32).rendered
        };
        let (frozen_env_block, _) = dispatcher.env_distiller.render_block();

        let handle_crew = dispatcher.crew.clone();
        let handle_subagent_cancels = Arc::clone(&dispatcher.subagent_cancels);
        let handle_job_registry = dispatcher.job_registry.clone();
        let session_stats = Arc::new(Mutex::new(ported_engines::SessionStatsTracker::new()));
        let goal_paused = Arc::new(AtomicBool::new(false));
        let active_goal_cfg = Arc::new(Mutex::new(None));

        let handle = SessionHandle {
            session_id: cfg.session_id.clone(),
            sq_tx,
            eq_tx,
            agent_eq_tx: agent_eq_tx.clone(),
            inbox: inbox.clone(),
            approval_broker: deps.approval_broker,
            active_cancel: Arc::clone(&active_cancel),
            workflow_state: Arc::clone(&workflow_state),
            workflow_active: Arc::clone(&workflow_active),
            crew: handle_crew,
            session_stats: Arc::clone(&session_stats),
            subagent_cancels: handle_subagent_cancels,
            job_registry: handle_job_registry,
            goal_paused: Arc::clone(&goal_paused),
            active_goal_cfg: Arc::clone(&active_goal_cfg),
        };

        let actor = Self {
            cfg,
            overrides,
            sq_rx,
            inbox,
            active_cancel,
            emitter,
            agent_eq_tx,
            llm: deps.llm,
            dispatcher,
            commands: SlashCommandRegistry::new(),
            history: Vec::new(),
            prompt_marks: Vec::new(),
            frozen_repo_map,
            frozen_repo_map_pending,
            frozen_env_block,
            rewind_items: Vec::new(),
            checkpoint_history_cuts: BTreeMap::new(),
            last_checkpoint_id: None,
            session_usage_records: Vec::new(),
            session_requests: 0,
            session_raw_input_tokens: 0,
            session_output_tokens: 0,
            session_cache_read_tokens: 0,
            session_cache_write_tokens: 0,
            session_effective_tokens: 0.0,
            session_saved_tokens: 0,
            active_skills: BTreeMap::new(),
            active_mode: "build".to_string(),
            permission_read_only: initial_permission_read_only,
            prompts_in_session: 0,
            consecutive_compact_failures: 0,
            token_weather_history: Vec::new(),
            action_card_state: ported_engines::init_action_card_projection("main"),
            action_card_seq: 0,
            auto_resume_marker: None,
            workflow_state,
            workflow_active,
            session_stats,
            goal_paused,
            active_goal_cfg,
        };

        tokio::spawn(async move {
            actor.run().await;
        });

        Ok((handle, recovery))
    }

    /// Spawns a `SessionActor` background task on SQ/EQ channels, running `ToolCallRecovery`
    /// automatically before processing new submissions.
    pub fn spawn(
        cfg: SessionConfig,
        deps: SessionActorDeps,
    ) -> Result<(SessionHandle, RecoveryReport), String> {
        Self::spawn_with_screenshot(cfg, deps, None)
    }

    async fn run(mut self) {
        if let Some(ref mcp) = self.dispatcher.mcp_manager {
            let _ = mcp.load_workspace_config(&self.cfg.workspace_root).await;
        }

        loop {
            // Drain any pending durable inbox prompt first before awaiting control channel
            if let Some(item) = self.inbox.pop_next() {
                self.handle_inbox_item(item).await;
                continue;
            }

            tokio::select! {
                _ = self.inbox.notified() => {
                    while let Some(item) = self.inbox.pop_next() {
                        self.handle_inbox_item(item).await;
                    }
                }
                maybe_op = self.sq_rx.recv() => {
                    match maybe_op {
                        Some(SubmissionOp::SubmitPrompt {
                            text,
                            model_override,
                            agent_mode,
                            attachments,
                            delivery,
                        }) => {
                            if delivery == InboxMode::Cancel {
                                self.inbox.clear();
                                continue;
                            }
                            self.handle_inbox_item(InboxItem {
                                id: Uuid::now_v7().to_string(),
                                text,
                                model_override,
                                agent_mode,
                                mode: delivery,
                                attachments,
                                attachments_json: Vec::new(),
                                source_command_id: None,
                                client_id: None,
                                input_origin: None,
                                model_selection_json: None,
                                plan_enabled: None,
                                admission_seq: 0,
                                created_at_ms: Utc::now().timestamp_millis(),
                            })
                            .await;
                        }
                        Some(SubmissionOp::SubmitPromptItem(item)) => {
                            self.handle_inbox_item(item).await;
                        }
                        Some(SubmissionOp::SideQuestion {
                            request_id,
                            question,
                            reply_tx,
                        }) => {
                            let resp = self
                                .run_ephemeral_side_question_isolated(&request_id, &question)
                                .await;
                            let _ = reply_tx.send(resp);
                        }
                        Some(SubmissionOp::CancelTurn) => {
                            self.inbox.clear();
                            let _ = self.dispatcher.job_registry.kill_all();
                            let _ = self.dispatcher.kill_all_remote_jobs().await;
                            self.emitter.emit_state("cancel", SessionState::Cancelled);
                            self.emitter.emit_state("cancel", SessionState::Idle);
                        }
                        Some(SubmissionOp::CancelTurnKeepQueue) => {
                            self.emitter.emit_state("cancel", SessionState::Cancelled);
                            self.emitter.emit_state("cancel", SessionState::Idle);
                        }
                        Some(SubmissionOp::Compact { force }) => {
                            let turn_id = Uuid::now_v7().to_string();
                            let _ = self.run_compaction(&turn_id, force).await;
                        }
                        Some(SubmissionOp::StartGoal(goal_cfg)) => {
                            self.handle_goal(goal_cfg).await;
                        }
                        Some(SubmissionOp::StartWorkflow(spec)) => {
                            let turn_id = Uuid::now_v7().to_string();
                            self.handle_workflow(&turn_id, spec).await;
                        }
                        Some(SubmissionOp::RunExplore { query }) => {
                            let turn_id = Uuid::now_v7().to_string();
                            self.handle_explore(&turn_id, &query).await;
                        }
                        Some(SubmissionOp::EditPrompt {
                            prompt_index,
                            prompt_count,
                            text,
                            agent_mode,
                            reset_files,
                            attachments,
                            attachments_json,
                        }) => {
                            self.handle_edit_prompt(
                                prompt_index,
                                prompt_count,
                                text,
                                agent_mode,
                                reset_files,
                                attachments,
                                attachments_json,
                            )
                            .await;
                        }
                        Some(SubmissionOp::Shutdown) | None => {
                            let _ = self.dispatcher.job_registry.kill_all();
                            let _ = self.dispatcher.kill_all_remote_jobs().await;
                            self.fold_session_economizer().await;
                            break;
                        }
                    }
                }
            }
        }
    }

    fn set_active_cancel(&self, tok: Option<CancellationToken>) {
        if let Ok(mut guard) = self.active_cancel.lock() {
            *guard = tok;
        }
    }

    async fn fold_session_economizer(&mut self) {
        // Never pollute ToolPrune streaks or ledger for 0-prompt sessions.
        if self.prompts_in_session == 0 {
            return;
        }
        let mut catalog: Vec<String> = ac_tools::builtin_tool_definitions()
            .into_iter()
            .map(|t| t.name)
            .collect();
        if let Some(ref mcp) = self.dispatcher.mcp_manager {
            for (qualified, _) in mcp.all_qualified_tools().await {
                if !catalog.iter().any(|existing| existing == &qualified) {
                    catalog.push(qualified);
                }
            }
        }
        self.dispatcher.tool_prune.fold_session(
            &catalog,
            &self.dispatcher.used_tools_in_session,
            self.prompts_in_session,
            Utc::now().timestamp(),
            &self.dispatcher.tool_prune_cfg,
        );
        let ledger_rec = EconomizerLedgerRecord {
            id: Uuid::now_v7().to_string(),
            session_id: self.cfg.session_id.clone(),
            workspace_id: self.cfg.workspace_id.clone(),
            kind: "session_fold".to_string(),
            model_id: self.cfg.model.clone(),
            effective_tokens: self.session_effective_tokens,
            raw_input_tokens: self.session_raw_input_tokens,
            output_tokens: self.session_output_tokens,
            cache_read_tokens: self.session_cache_read_tokens,
            cache_write_tokens: self.session_cache_write_tokens,
            saved_tokens: self.session_saved_tokens,
            requests: self.session_requests,
            turns: u64::from(self.prompts_in_session),
            nudges: self.dispatcher.turn_nudges_emitted,
            injected_chars: self.frozen_env_block.len() as u64,
            priced_by: "model".to_string(),
            imported: false,
            payload_json: json!({
                "pruned_tools": self.dispatcher.tool_prune.applied_pruned.len(),
                "pending_tools": self.dispatcher.tool_prune.pending_items.len(),
                "active_microskills": self.dispatcher.active_microskills_count(),
            })
            .to_string(),
            created_at_ms: Utc::now().timestamp_millis(),
        };
        let _ = self.emitter.storage.insert_economizer_ledger(&ledger_rec);
        self.dispatcher.persist_economizer_state();
    }

    /// History length to cut back to when editing client prompt `index` of `count`. The actor may know
    /// fewer prompts than the client (it restarted, or compaction folded them), so the marks cover the
    /// last ones; an older prompt cuts the whole retained history. `Err` for a steering message.
    fn edit_cut_point(&self, index: usize, count: usize) -> Result<(usize, usize), String> {
        let known = self.prompt_marks.len().min(count);
        let offset = count - known;
        if index < offset {
            return Ok((0, 0));
        }
        let local = index - offset;
        match self.prompt_marks.get(local) {
            Some(Some(cut)) => Ok(((*cut).min(self.history.len()), local)),
            Some(None) => Err("A steering message cannot be edited; edit the prompt before it.".into()),
            None => Err(format!("prompt #{index} is not in this session")),
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn handle_edit_prompt(
        &mut self,
        index: usize,
        count: usize,
        text: String,
        mode: String,
        reset_files: bool,
        attachments: Vec<PromptAttachment>,
        attachments_json: Vec<String>,
    ) {
        let turn_id = Uuid::now_v7().to_string();
        let (cut, keep_marks) = match self.edit_cut_point(index, count) {
            Ok(v) => v,
            Err(message) => {
                self.emitter.emit(
                    &turn_id,
                    "error",
                    session_event::Detail::Error(SessionErrorEvent {
                        code: "EDIT_REJECTED".into(),
                        message,
                        retryable: false,
                    }),
                );
                return;
            }
        };
        if reset_files {
            // Roll back checkpoints created at or after the edited prompt's history cut
            // in reverse chronological order so workspace files match the state before that prompt.
            let mut to_rollback: Vec<String> = self
                .checkpoint_history_cuts
                .iter()
                .filter(|(_, (_, hist_len, marks_len))| *hist_len >= cut || *marks_len >= keep_marks)
                .map(|(cp_id, _)| cp_id.clone())
                .collect();
            if to_rollback.is_empty() {
                if let Some(ref last_cp) = self.last_checkpoint_id {
                    to_rollback.push(last_cp.clone());
                }
            }
            for cp_id in to_rollback.into_iter().rev() {
                if self
                    .dispatcher
                    .checkpoint_store
                    .rollback(&cp_id, &self.cfg.workspace_root)
                    .is_ok()
                {
                    let _ = self
                        .emitter
                        .storage
                        .update_checkpoint_status(&cp_id, "rolled_back");
                }
                self.checkpoint_history_cuts.remove(&cp_id);
            }
        }
        self.history.truncate(cut);
        self.prompt_marks.truncate(keep_marks);
        self.emitter.emit(
            &turn_id,
            "conversation_truncated",
            session_event::Detail::ConversationTruncated(ConversationTruncated {
                user_prompt_index: index as u32,
            }),
        );
        self.handle_inbox_item(InboxItem {
            id: Uuid::now_v7().to_string(),
            text,
            model_override: None,
            agent_mode: mode,
            mode: InboxMode::Queue,
            attachments,
            attachments_json,
            source_command_id: None,
            client_id: None,
            input_origin: None,
            model_selection_json: None,
            plan_enabled: None,
            admission_seq: 0,
            created_at_ms: Utc::now().timestamp_millis(),
        })
        .await;
    }

    /// History was rewritten (cleared or compacted): earlier prompts now all cut back to the start.
    fn reset_prompt_marks(&mut self) {
        for mark in self.prompt_marks.iter_mut().flatten() {
            *mark = 0;
        }
    }

    fn push_user_blocks(&mut self, mut blocks: Vec<CanonicalContentBlock>) {
        if blocks.is_empty() {
            return;
        }
        if let Some(last) = self.history.last_mut() {
            if last.role == CanonicalRole::User {
                last.blocks.append(&mut blocks);
                last.blocks.sort_by_key(|b| {
                    if matches!(b, CanonicalContentBlock::ToolResult { .. }) {
                        0u8
                    } else {
                        1u8
                    }
                });
                return;
            }
        }
        self.history.push(CanonicalMessage {
            role: CanonicalRole::User,
            blocks,
        });
    }

    fn active_skill_names(&self) -> Vec<String> {
        let mut names = std::collections::BTreeSet::new();
        for k in self.active_skills.keys() {
            names.insert(k.clone());
        }
        for k in self.dispatcher.activated_skills.keys() {
            names.insert(k.clone());
        }
        names.into_iter().collect()
    }

    fn compose_system_prompt(&self, query_hint: &str) -> String {
        let mut parts = vec![self.cfg.base_system_prompt.clone()];

        match self.active_mode.as_str() {
            "plan" => parts.push(
                "Current mode: PLAN (strictly read-only). Analyze the codebase and produce a clear \
                 step-by-step plan without modifying files or running shell commands."
                    .to_string(),
            ),
            "explore" => parts.push(
                "Current mode: EXPLORE (strictly read-only). Only inspect files and report findings."
                    .to_string(),
            ),
            "ask" => parts.push(
                "Current mode: ASK (strictly read-only Q&A). Answer questions accurately by reading \
                 relevant files without modifying any workspace files or running shell commands."
                    .to_string(),
            ),
            "goal" => parts.push(
                "Current mode: GOAL (iterative build/verify/fix). Implement changes cleanly, verify \
                 with tests or build commands, and fix any failures before concluding."
                    .to_string(),
            ),
            _ => {}
        }

        let rules_block = render_project_rules_block(&self.cfg.workspace_root);
        if !rules_block.is_empty() {
            parts.push(rules_block);
        }

        if !self.frozen_repo_map.is_empty() {
            parts.push(self.frozen_repo_map.clone());
        }

        let extra_skill_dirs = self.all_skill_dirs();
        let skills: Vec<DiscoveredSkill> =
            scan_skills_with_extra_dirs(&self.cfg.workspace_root, &extra_skill_dirs)
                .into_iter()
                .filter(|s| {
                    !self
                        .cfg
                        .disabled_skills
                        .contains(&s.name.trim().to_ascii_lowercase())
                })
                .collect();
        let skills_xml = render_available_skills_xml(&skills);
        if !skills_xml.is_empty() {
            parts.push(skills_xml);
        }

        if !self.frozen_env_block.is_empty() {
            parts.push(self.frozen_env_block.clone());
        }

        let mem_block = self
            .dispatcher
            .memory_store
            .render_prompt_block(&self.cfg.workspace_id, query_hint, 6);
        if !mem_block.is_empty() {
            parts.push(mem_block);
        }

        let mut merged_skills = self.active_skills.clone();
        for (k, v) in &self.dispatcher.activated_skills {
            merged_skills.insert(k.clone(), v.clone());
        }
        for skill_body in merged_skills.values() {
            parts.push(skill_body.clone());
        }

        parts.join("\n\n")
    }

    fn all_skill_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = self.dispatcher.plugins.plugin_skill_dirs();
        for dir in &self.cfg.extra_skill_dirs {
            if !dirs.iter().any(|existing| existing == dir) {
                dirs.push(dir.clone());
            }
        }
        dirs
    }

    async fn handle_inbox_item(&mut self, item: InboxItem) {
        let turn_id = Uuid::now_v7().to_string();
        if self.frozen_repo_map_pending {
            self.frozen_repo_map_pending = false;
            self.frozen_repo_map = self.dispatcher.workspace_repo_map(700, 32).await.rendered;
        }
        if let Some(ref model) = item.model_override {
            if !model.trim().is_empty() {
                self.cfg.model = model.trim().to_string();
                self.dispatcher.update_subagent_model(&self.cfg.model);
            }
        }
        if !item.agent_mode.trim().is_empty() {
            self.apply_mode(&item.agent_mode);
        }

        // Check for `/side` or `/btw` BEFORE emitting any main-timeline SessionEvent or
        // recording into `prompt_marks` so side questions NEVER leak onto the main chat timeline.
        let resolved_cmd = self.commands.resolve_with_overrides(
            &self.cfg.workspace_root,
            &item.text,
            &self.cfg.extra_skill_dirs,
            &self.cfg.disabled_skills,
            &self.overrides.extra_command_dirs,
            &self.overrides.disabled_commands,
        );
        if let Some(SlashCommandAction::SideQuestion { question }) = resolved_cmd {
            let _ = self
                .run_ephemeral_side_question_isolated(&turn_id, &question)
                .await;
            return;
        }

        self.emitter.emit(
            &turn_id,
            "user_prompt",
            session_event::Detail::UserPrompt(UserPromptRecorded {
                text: item.text.clone(),
                agent_mode: self.active_mode.clone(),
                attachment_refs_json: item.attachments_json.clone(),
            }),
        );
        self.prompt_marks.push(Some(self.history.len()));

        // Handle built-in and custom slash commands
        if let Some(action) = resolved_cmd {
            match action {
                SlashCommandAction::Help { text } => {
                    self.emit_final_assistant_text(&turn_id, &text);
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::Compact { force } => {
                    let msg = self.run_compaction(&turn_id, force).await;
                    self.emit_final_assistant_text(&turn_id, &msg);
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::Goal { objective } => {
                    self.handle_goal(GoalConfig {
                        objective,
                        verification_commands: Vec::new(),
                        max_iterations: DEFAULT_GOAL_MAX_ITERATIONS,
                        max_token_budget: DEFAULT_GOAL_TOKEN_BUDGET,
                    })
                    .await;
                    return;
                }
                SlashCommandAction::WorkflowRun { task } => {
                    let spec = WorkflowSpec::default_for_task(&task);
                    self.handle_workflow(&turn_id, spec).await;
                    return;
                }
                SlashCommandAction::WorkflowRunJson { spec_json } => {
                    match WorkflowSpec::from_json(&spec_json) {
                        Ok(spec) => {
                            self.handle_workflow(&turn_id, spec).await;
                        }
                        Err(message) => {
                            self.emitter.emit(
                                &turn_id,
                                "error",
                                session_event::Detail::Error(SessionErrorEvent {
                                    code: "WORKFLOW_INVALID".into(),
                                    message,
                                    retryable: false,
                                }),
                            );
                            self.emitter.emit_state(&turn_id, SessionState::Idle);
                        }
                    }
                    return;
                }
                SlashCommandAction::WorkflowStatus => {
                    let report = self
                        .workflow_state
                        .lock()
                        .ok()
                        .and_then(|g| g.clone())
                        .map(|st| st.render_status_markdown())
                        .unwrap_or_else(|| {
                            "No workflow has run in this session yet. Start one with `/workflow <task description>`."
                                .to_string()
                        });
                    self.emit_final_assistant_text(&turn_id, &report);
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::WorkflowCancel => {
                    let was_active = self.workflow_active.load(Ordering::SeqCst);
                    if was_active {
                        if let Ok(guard) = self.active_cancel.lock() {
                            if let Some(ref tok) = *guard {
                                tok.cancel();
                            }
                        }
                    }
                    let msg = match self.workflow_state.lock().ok().and_then(|mut g| {
                        if let Some(ref mut st) = *g {
                            if was_active || st.status == WorkflowStatus::Running {
                                st.cancel_requested = true;
                            }
                        }
                        g.clone()
                    }) {
                        Some(st)
                            if was_active
                                || st.status == WorkflowStatus::Cancelled
                                || st.cancel_requested =>
                        {
                            format!(
                                "Workflow `{}` cancelled.\n\n{}",
                                st.run_id,
                                st.render_status_markdown()
                            )
                        }
                        Some(st) => format!(
                            "No workflow is currently running (last workflow `{}` status: `{}`).",
                            st.run_id,
                            st.status.as_str()
                        ),
                        None => "No active workflow to cancel.".to_string(),
                    };
                    self.emit_final_assistant_text(&turn_id, &msg);
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::SetMode { mode } => {
                    self.apply_mode(&mode);
                    self.emit_final_assistant_text(
                        &turn_id,
                        &format!("Switched session mode to '{mode}'."),
                    );
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::SetModel { model_id } => {
                    self.cfg.model = model_id.clone();
                    self.dispatcher.update_subagent_model(&self.cfg.model);
                    self.emit_final_assistant_text(
                        &turn_id,
                        &format!("Switched active model to '{model_id}'."),
                    );
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::SetEffort { effort } => {
                    if effort == "default" {
                        self.cfg.reasoning_effort = None;
                    } else {
                        self.cfg.reasoning_effort = Some(effort.clone());
                    }
                    self.emit_final_assistant_text(
                        &turn_id,
                        &format!("Set reasoning effort to '{effort}'."),
                    );
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::NewSession => {
                    self.fold_session_economizer().await;
                    self.history.clear();
                    self.reset_prompt_marks();
                    self.rewind_items.clear();
                    self.checkpoint_history_cuts.clear();
                    self.last_checkpoint_id = None;
                    self.prompts_in_session = 0;
                    self.session_usage_records.clear();
                    self.session_requests = 0;
                    self.session_raw_input_tokens = 0;
                    self.session_output_tokens = 0;
                    self.session_cache_read_tokens = 0;
                    self.session_cache_write_tokens = 0;
                    self.session_effective_tokens = 0.0;
                    self.session_saved_tokens = 0;
                    self.dispatcher.used_tools_in_session.clear();
                    self.active_skills.clear();
                    self.dispatcher.activated_skills.clear();
                    self.dispatcher.repeat_tracker.reset();
                    let budget = self.dispatcher.turn_guard.nudge_budget;
                    self.dispatcher.turn_guard = TurnGuard::new(budget);
                    self.consecutive_compact_failures = 0;
                    self.token_weather_history.clear();
                    self.action_card_state = ported_engines::init_action_card_projection("main");
                    self.action_card_seq = 0;
                    self.dispatcher.replay_events.clear();
                    self.dispatcher.revert_journal.clear();
                    self.dispatcher.active_revert = None;
                    if let Ok(mut guard) = self.dispatcher.fs_observations.lock() {
                        guard.clear();
                    }
                    // Refresh frozen per-session start context cleanly for the new session
                    self.frozen_repo_map =
                        self.dispatcher.workspace_repo_map(700, 32).await.rendered;
                    self.frozen_repo_map_pending = false;
                    let (env_block, _) = self.dispatcher.env_distiller.render_block();
                    self.frozen_env_block = env_block;
                    self.emit_final_assistant_text(&turn_id, "Cleared active conversation context.");
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::Rewind {
                    checkpoint_id,
                    scope,
                } => {
                    let target_cp = checkpoint_id.or_else(|| self.last_checkpoint_id.clone());
                    let Some(cp_id) = target_cp else {
                        self.emit_final_assistant_text(
                            &turn_id,
                            "Usage: /rewind <checkpoint_id> [both|files|conversation]",
                        );
                        self.emitter.emit_state(&turn_id, SessionState::Idle);
                        return;
                    };
                    let requested_scope = match scope.as_deref() {
                        Some("conversation") | Some("chat") | Some("history") => {
                            ported_engines::RewindScope::Conversation
                        }
                        Some("workspace") | Some("files") => {
                            ported_engines::RewindScope::Workspace
                        }
                        _ => ported_engines::RewindScope::Both,
                    };
                    let checkpoint_available = self
                        .dispatcher
                        .checkpoint_store
                        .diff_against_workspace(&cp_id, &self.cfg.workspace_root)
                        .is_ok();

                    let cut_info = self.checkpoint_history_cuts.get(&cp_id).cloned();
                    let mut files_restored = 0usize;
                    let mut messages_removed = 0usize;
                    let strategy_label: String;
                    let summary_msg: String;

                    if let Some((target_turn_id, hist_before, marks_before)) = cut_info {
                        let eval = ported_engines::evaluate_session_rewind(
                            &self.rewind_items,
                            &target_turn_id,
                            requested_scope,
                            checkpoint_available,
                        );
                        strategy_label = format!("{:?}", eval.strategy).to_ascii_lowercase();
                        match eval.strategy {
                            ported_engines::RewindStrategy::ActiveChain => {
                                let wants_files = matches!(
                                    requested_scope,
                                    ported_engines::RewindScope::Both
                                        | ported_engines::RewindScope::Workspace
                                );
                                let wants_chat = matches!(
                                    requested_scope,
                                    ported_engines::RewindScope::Both
                                        | ported_engines::RewindScope::Conversation
                                );
                                let mut file_err: Option<String> = None;
                                if wants_files && checkpoint_available {
                                    match self
                                        .dispatcher
                                        .checkpoint_store
                                        .rollback(&cp_id, &self.cfg.workspace_root)
                                    {
                                        Ok(n) => {
                                            files_restored = n as usize;
                                            let _ = self
                                                .emitter
                                                .storage
                                                .update_checkpoint_status(&cp_id, "rolled_back");
                                        }
                                        Err(e) => {
                                            file_err = Some(e.to_string());
                                        }
                                    }
                                }
                                if let Some(err) = file_err {
                                    summary_msg = format!("Rollback failed for {cp_id}: {err}");
                                } else {
                                    if wants_chat && hist_before <= self.history.len() {
                                        let before_len = self.history.len();
                                        let indexed: Vec<(String, CanonicalMessage)> = self
                                            .history
                                            .iter()
                                            .enumerate()
                                            .map(|(i, m)| (format!("h-{i}"), m.clone()))
                                            .collect();
                                        let sliced = ported_engines::slice_active_conversation_branch(
                                            &indexed,
                                            |(id, _)| id.as_str(),
                                            &ported_engines::ActiveConversationBranchOptions {
                                                rewind_target_message_id: Some(format!(
                                                    "h-{hist_before}"
                                                )),
                                                ..Default::default()
                                            },
                                        );
                                        self.history =
                                            sliced.into_iter().map(|(_, m)| m).collect();
                                        messages_removed =
                                            before_len.saturating_sub(self.history.len());
                                        self.prompt_marks.truncate(marks_before);
                                        self.emitter.emit(
                                            &turn_id,
                                            "conversation_truncated",
                                            session_event::Detail::ConversationTruncated(
                                                ConversationTruncated {
                                                    user_prompt_index: marks_before as u32,
                                                },
                                            ),
                                        );
                                    }
                                    summary_msg = format!(
                                        "Rewound checkpoint {cp_id} ({files_restored} files restored, {messages_removed} messages removed; strategy={strategy_label})."
                                    );
                                }
                            }
                            ported_engines::RewindStrategy::FileOnly => {
                                match self
                                    .dispatcher
                                    .checkpoint_store
                                    .rollback(&cp_id, &self.cfg.workspace_root)
                                {
                                    Ok(n) => {
                                        files_restored = n as usize;
                                        let _ = self
                                            .emitter
                                            .storage
                                            .update_checkpoint_status(&cp_id, "rolled_back");
                                        summary_msg = format!(
                                            "Rolled back workspace files for checkpoint {cp_id} ({n} files restored; conversation covered by compaction boundary)."
                                        );
                                    }
                                    Err(e) => {
                                        summary_msg =
                                            format!("Rollback failed for {cp_id}: {e}");
                                    }
                                }
                            }
                            ported_engines::RewindStrategy::ForkRequired
                            | ported_engines::RewindStrategy::Unavailable => {
                                summary_msg = format!(
                                    "Cannot rewind checkpoint {cp_id}: {}",
                                    eval.reason
                                );
                            }
                        }
                    } else {
                        strategy_label = "file_only".to_string();
                        match self
                            .dispatcher
                            .checkpoint_store
                            .rollback(&cp_id, &self.cfg.workspace_root)
                        {
                            Ok(n) => {
                                files_restored = n as usize;
                                let _ = self
                                    .emitter
                                    .storage
                                    .update_checkpoint_status(&cp_id, "rolled_back");
                                summary_msg = format!(
                                    "Rolled back checkpoint {cp_id} ({n} files restored)."
                                );
                            }
                            Err(e) => {
                                summary_msg = format!("Rollback failed for {cp_id}: {e}");
                            }
                        }
                    }

                    let _ = self.agent_eq_tx.send(AgentEvent::SessionRewound {
                        turn_id: turn_id.clone(),
                        checkpoint_id: Some(cp_id),
                        files_restored,
                        messages_removed,
                        strategy: strategy_label,
                    });
                    self.emit_final_assistant_text(&turn_id, &summary_msg);
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::Economizer { subcommand, args } => {
                    let report = self.dispatcher.format_economizer_command(
                        &subcommand,
                        &args,
                        &self.cfg.model,
                        &self.session_usage_records,
                    );
                    self.emit_final_assistant_text(&turn_id, &report);
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::OptimizePrompt { raw_prompt } => {
                    let opt = Self::optimize_prompt(&raw_prompt);
                    let orig_words = count_words(&raw_prompt);
                    let opt_words = count_words(&opt.text);
                    let intact = verify_protected_tokens_preserved(&raw_prompt, &opt.text);
                    let preserved = if opt.preserved_tokens.is_empty() {
                        "(none)".to_string()
                    } else {
                        opt.preserved_tokens.join(", ")
                    };
                    let report = format!(
                        "Optimized prompt ({orig_words} -> {opt_words} words, budget={}, preserved tokens intact={intact}):\n\n{}\n\nPreserved: {preserved}",
                        opt.word_budget,
                        opt.text
                    );
                    self.emit_final_assistant_text(&turn_id, &report);
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::McpPrompt {
                    server_id,
                    prompt_name,
                    raw_args,
                    positional_args,
                } => {
                    let Some(ref mcp) = self.dispatcher.mcp_manager else {
                        self.emit_final_assistant_text(
                            &turn_id,
                            "MCP client manager is not configured in this session.",
                        );
                        self.emitter.emit_state(&turn_id, SessionState::Idle);
                        return;
                    };
                    let mut prompt_args = BTreeMap::new();
                    let mut pos_values = Vec::new();
                    for tok in positional_args {
                        if let Some((k, v)) = tok.split_once('=') {
                            let key = k.trim();
                            if !key.is_empty() {
                                prompt_args.insert(key.to_string(), v.trim().to_string());
                                continue;
                            }
                        }
                        pos_values.push(tok);
                    }
                    if !pos_values.is_empty() {
                        let declared_names: Vec<String> = mcp
                            .cached_prompts(&server_id)
                            .await
                            .into_iter()
                            .find(|p| p.name.eq_ignore_ascii_case(&prompt_name))
                            .map(|p| p.arguments.into_iter().map(|a| a.name).collect())
                            .unwrap_or_default();
                        for (idx, val) in pos_values.into_iter().enumerate() {
                            if let Some(arg_name) = declared_names.get(idx) {
                                prompt_args.entry(arg_name.clone()).or_insert(val);
                            } else if idx == 0 && !raw_args.is_empty() {
                                prompt_args.entry("input".to_string()).or_insert(val);
                            }
                        }
                    }
                    match mcp
                        .get_prompt(
                            &server_id,
                            &prompt_name,
                            prompt_args,
                            &self.cfg.workspace_root,
                        )
                        .await
                    {
                        Ok(res) => {
                            let rendered = res.render_text();
                            let safe_prompt =
                                neutralize_prompt_injection_markers(&redact_secrets(&rendered));
                            if safe_prompt.trim().is_empty() {
                                self.emit_final_assistant_text(
                                    &turn_id,
                                    &format!(
                                        "MCP prompt '{server_id}:{prompt_name}' returned no text."
                                    ),
                                );
                                self.emitter.emit_state(&turn_id, SessionState::Idle);
                            } else {
                                let _ = self
                                    .execute_agent_turn(&turn_id, &safe_prompt, &item.attachments)
                                    .await;
                            }
                        }
                        Err(e) => {
                            self.emitter.emit(
                                &turn_id,
                                "error",
                                session_event::Detail::Error(SessionErrorEvent {
                                    code: "MCP_PROMPT_ERROR".into(),
                                    message: format!(
                                        "Failed to resolve MCP prompt '{server_id}:{prompt_name}': {e}"
                                    ),
                                    retryable: false,
                                }),
                            );
                            self.emitter.emit_state(&turn_id, SessionState::Idle);
                        }
                    }
                    return;
                }
                SlashCommandAction::ListSkills => {
                    let active = self.active_skill_names();
                    let extra_dirs = self.all_skill_dirs();
                    let report = render_skills_list_report_with_extra_dirs(
                        &self.cfg.workspace_root,
                        &extra_dirs,
                        &active,
                    );
                    self.emit_final_assistant_text(&turn_id, &report);
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::LoadSkill { name, content } => {
                    self.active_skills
                        .insert(name.trim().to_ascii_lowercase(), content);
                    self.emit_final_assistant_text(
                        &turn_id,
                        &format!("Loaded skill '{name}' into active context."),
                    );
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::LoadSkillAndPrompt {
                    name,
                    content,
                    prompt,
                } => {
                    self.active_skills
                        .insert(name.trim().to_ascii_lowercase(), content);
                    let _ = self
                        .execute_agent_turn(&turn_id, &prompt, &item.attachments)
                        .await;
                    return;
                }
                SlashCommandAction::ListPlugins => {
                    self.dispatcher.plugins.reload();
                    let report = self.dispatcher.plugins.format_plugins_report();
                    self.emit_final_assistant_text(&turn_id, &report);
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::ActivatePlugin { name, prompt } => {
                    self.dispatcher.plugins.reload();
                    let Some(plugin) = self.dispatcher.plugins.find_plugin(&name).cloned() else {
                        self.emitter.emit(
                            &turn_id,
                            "error",
                            session_event::Detail::Error(SessionErrorEvent {
                                code: "PLUGIN_NOT_FOUND".into(),
                                message: format!(
                                    "Plugin '{name}' not found. Run /plugins to list available plugins."
                                ),
                                retryable: false,
                            }),
                        );
                        self.emitter.emit_state(&turn_id, SessionState::Idle);
                        return;
                    };
                    if !plugin.enabled {
                        self.emit_final_assistant_text(
                            &turn_id,
                            &format!("Plugin '{}' ({}) is currently disabled.", plugin.name, plugin.id),
                        );
                        self.emitter.emit_state(&turn_id, SessionState::Idle);
                        return;
                    }
                    let extra_dirs = self.all_skill_dirs();
                    let primary_skill = find_builtin_plugin(&plugin.id)
                        .map(|d| d.primary_skill.to_string())
                        .or_else(|| plugin.bundled_skills.first().cloned());

                    if let Some(ref skill_name) = primary_skill {
                        if let Ok(content) = load_skill_content_with_extra_dirs(
                            &self.cfg.workspace_root,
                            skill_name,
                            &extra_dirs,
                        ) {
                            self.active_skills
                                .insert(skill_name.to_ascii_lowercase(), content);
                        }
                    }

                    if let Some(follow_prompt) = prompt {
                        let _ = self
                            .execute_agent_turn(&turn_id, &follow_prompt, &item.attachments)
                            .await;
                        return;
                    }

                    let skills_note = if plugin.bundled_skills.is_empty() {
                        "no bundled skills".to_string()
                    } else {
                        format!("bundled skills: {}", plugin.bundled_skills.join(", "))
                    };
                    self.emit_final_assistant_text(
                        &turn_id,
                        &format!(
                            "Activated plugin **{}** (`{}` v{}) — {} ({} hooks).",
                            plugin.name, plugin.id, plugin.version, skills_note, plugin.hook_count
                        ),
                    );
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::GuideSelfDiagnosis { topic } => {
                    self.handle_guide_self_diagnosis(&turn_id, topic.as_deref())
                        .await;
                    return;
                }
                SlashCommandAction::ListHooks => {
                    self.dispatcher.plugins.reload();
                    let mut report = self.dispatcher.plugins.format_hooks_report();
                    if !self.dispatcher.user_command_hooks.is_empty() {
                        report.push_str(&format!(
                            "\n\nUser hooks (enabled={}):\n",
                            self.dispatcher.user_hooks_enabled
                        ));
                        for h in &self.dispatcher.user_command_hooks {
                            let state = if h.enabled { "enabled" } else { "disabled" };
                            let matcher = h.matcher.as_deref().unwrap_or("*");
                            report.push_str(&format!(
                                "- [{}] {} ({}, matcher=`{}`): `{}`\n",
                                state, h.event, h.hook_type, matcher, h.command
                            ));
                        }
                    }
                    self.emit_final_assistant_text(&turn_id, &report);
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::McpStatus => {
                    if let Some(ref mcp) = self.dispatcher.mcp_manager {
                        let _ = mcp.refresh_all_tools(&self.cfg.workspace_root).await;
                    }
                    let (report, _) = self
                        .dispatcher
                        .mcp_health_diagnostics(&self.cfg.session_id)
                        .await;
                    self.emit_final_assistant_text(&turn_id, &report);
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::ExportSession => {
                    let mut md = format!("# Session {}\n\n", self.cfg.session_id);
                    for m in &self.history {
                        let (role_heading, role_code) = match m.role {
                            CanonicalRole::User => ("User", "user"),
                            CanonicalRole::Assistant => ("Assistant", "assistant"),
                            CanonicalRole::System => ("System", "system"),
                        };
                        let text_chunks: Vec<&str> = m
                            .blocks
                            .iter()
                            .filter_map(|b| match b {
                                CanonicalContentBlock::Text(t) => Some(t.as_str()),
                                _ => None,
                            })
                            .collect();
                        let combined = text_chunks.join("\n");
                        let policy = ported_engines::classify_message_projection_policy(
                            role_code,
                            &combined,
                            false,
                            false,
                        );
                        if policy == "hiddenSynthetic"
                            || policy == "providerContextOnly"
                            || ported_engines::is_hidden_synthetic_projection(
                                role_code,
                                &combined,
                                false,
                            )
                        {
                            continue;
                        }
                        md.push_str(&format!("## {role_heading}\n\n"));
                        for t in text_chunks {
                            md.push_str(t);
                            md.push_str("\n\n");
                        }
                    }
                    self.emit_final_assistant_text(&turn_id, &md);
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::SetPermission { mode } => {
                    let detail = match mode.as_str() {
                        "ask" => {
                            self.permission_read_only = false;
                            self.dispatcher.permission_read_only = false;
                            self.dispatcher.policy.read_only_mode =
                                matches!(self.active_mode.as_str(), "plan" | "explore" | "ask");
                            self.dispatcher.policy.session_auto_approve_shell = false;
                            self.dispatcher.full_access_mode = false;
                            let _ = self
                                .emitter
                                .storage
                                .set_session_auto_approve(&self.cfg.session_id, false);
                            "Updated permission policy to 'ask' (prompts before shell & MCP calls).".to_string()
                        }
                        "session" => {
                            self.permission_read_only = false;
                            self.dispatcher.permission_read_only = false;
                            self.dispatcher.policy.read_only_mode =
                                matches!(self.active_mode.as_str(), "plan" | "explore" | "ask");
                            self.dispatcher.policy.session_auto_approve_shell = true;
                            self.dispatcher.full_access_mode = false;
                            let _ = self
                                .emitter
                                .storage
                                .set_session_auto_approve(&self.cfg.session_id, true);
                            "Updated permission policy to 'session' (auto-approves safe workspace shell commands for this session).".to_string()
                        }
                        "full" => {
                            self.permission_read_only = false;
                            self.dispatcher.permission_read_only = false;
                            self.dispatcher.policy.read_only_mode =
                                matches!(self.active_mode.as_str(), "plan" | "explore" | "ask");
                            self.dispatcher.policy.session_auto_approve_shell = true;
                            self.dispatcher.full_access_mode = true;
                            let _ = self
                                .emitter
                                .storage
                                .set_session_auto_approve(&self.cfg.session_id, true);
                            "Updated permission policy to 'full' (auto-approves safe workspace operations; non-bypassable credential/secret safety hooks and high-risk guards remain active).".to_string()
                        }
                        "readonly" => {
                            self.permission_read_only = true;
                            self.dispatcher.permission_read_only = true;
                            self.dispatcher.policy.read_only_mode = true;
                            self.dispatcher.full_access_mode = false;
                            "Updated permission policy to 'readonly' (all mutating tools and shell commands blocked).".to_string()
                        }
                        _ => format!("Updated permission policy to '{mode}'."),
                    };
                    self.emit_final_assistant_text(&turn_id, &detail);
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::Replay { arg } => {
                    let report = self.handle_replay_command(&turn_id, arg.as_deref());
                    self.emit_final_assistant_text(&turn_id, &report);
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::TokenWeather => {
                    let report = self.handle_weather_command(&turn_id);
                    self.emit_final_assistant_text(&turn_id, &report);
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::Undo { target_id } => {
                    let msg = match self.dispatcher.stage_revert_undo(target_id.as_deref(), true) {
                        Ok((summary, _)) => summary,
                        Err(err) => err,
                    };
                    self.emit_final_assistant_text(&turn_id, &msg);
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::Redo => {
                    let msg = match self.dispatcher.clear_revert_redo() {
                        Ok((summary, _)) => summary,
                        Err(err) => err,
                    };
                    self.emit_final_assistant_text(&turn_id, &msg);
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::ForkSession { title } => {
                    let msg = self.handle_fork_session(&turn_id, title.as_deref());
                    self.emit_final_assistant_text(&turn_id, &msg);
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::SideQuestion { question } => {
                    let _ = self
                        .run_ephemeral_side_question_isolated(&turn_id, &question)
                        .await;
                    return;
                }
                SlashCommandAction::InitWorkspace { prompt }
                | SlashCommandAction::ReviewChanges { prompt }
                | SlashCommandAction::ExpandedPrompt { prompt, .. } => {
                    let _ = self
                        .execute_agent_turn(&turn_id, &prompt, &item.attachments)
                        .await;
                    return;
                }
                SlashCommandAction::Error { message } => {
                    self.emitter.emit(
                        &turn_id,
                        "error",
                        session_event::Detail::Error(SessionErrorEvent {
                            code: "SLASH_COMMAND_ERROR".into(),
                            message,
                            retryable: false,
                        }),
                    );
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
            }
        }

        if self.active_mode == "explore" {
            self.handle_explore(&turn_id, &item.text).await;
            return;
        }

        let _ = self
            .execute_agent_turn(&turn_id, &item.text, &item.attachments)
            .await;
    }

    fn apply_mode(&mut self, mode: &str) {
        let m = mode.trim().to_ascii_lowercase();
        if m.is_empty() {
            return;
        }
        self.active_mode = m.clone();
        self.dispatcher.active_mode = m.clone();
        self.dispatcher.permission_read_only = self.permission_read_only;
        self.dispatcher.policy.read_only_mode =
            self.permission_read_only || matches!(m.as_str(), "plan" | "explore" | "ask");
    }

    fn handle_replay_command(&mut self, turn_id: &str, arg: Option<&str>) -> String {
        let before_snap = ported_engines::compute_replay_theater_snapshot(&self.dispatcher.replay_events);
        if before_snap.total_steps == 0 {
            return "No file edits recorded in this turn yet to replay.".to_string();
        }
        match arg.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
            None | Some("open") => {
                self.dispatcher
                    .replay_events
                    .push(json!({ "type": "open", "isPlaced": true }));
            }
            Some("close") => {
                self.dispatcher.replay_events.push(json!({ "type": "close" }));
            }
            Some("next") | Some("step") => {
                if !before_snap.open {
                    self.dispatcher
                        .replay_events
                        .push(json!({ "type": "open", "isPlaced": true }));
                }
                self.dispatcher
                    .replay_events
                    .push(json!({ "type": "step", "delta": 1 }));
            }
            Some("prev") | Some("back") => {
                if !before_snap.open {
                    self.dispatcher
                        .replay_events
                        .push(json!({ "type": "open", "isPlaced": true }));
                }
                self.dispatcher
                    .replay_events
                    .push(json!({ "type": "step", "delta": -1 }));
            }
            Some(num_str) => {
                if let Ok(one_based) = num_str.parse::<usize>() {
                    if !before_snap.open {
                        self.dispatcher
                            .replay_events
                            .push(json!({ "type": "open", "isPlaced": true }));
                    }
                    let target_zero = one_based.saturating_sub(1);
                    let cur = if before_snap.open {
                        before_snap.step_index
                    } else {
                        0
                    };
                    let delta = (target_zero as i64) - (cur as i64);
                    self.dispatcher
                        .replay_events
                        .push(json!({ "type": "step", "delta": delta }));
                } else {
                    return "Usage: /replay [open|next|prev|step|close|<1-based-step>]".to_string();
                }
            }
        }

        let snap = ported_engines::compute_replay_theater_snapshot(&self.dispatcher.replay_events);
        let _ = self.agent_eq_tx.send(AgentEvent::ReplayTheaterUpdated {
            turn_id: turn_id.to_string(),
            step_index: snap.step_index,
            total_steps: snap.total_steps,
            open: snap.open,
            current_file: snap.current_file.clone(),
            diff_lines: snap.diff_lines.clone(),
            hint: snap.hint.clone(),
        });

        if !snap.open {
            return format!("Closed Replay Theater ({}).", snap.hint);
        }
        let file = snap.current_file.as_deref().unwrap_or("(unknown)");
        let mut diff_text = String::new();
        for entry in snap.diff_lines.iter().take(40) {
            let sign = entry.get("sign").and_then(Value::as_str).unwrap_or(" ");
            let line = entry.get("line").and_then(Value::as_str).unwrap_or("");
            diff_text.push_str(&format!("{sign}{line}\n"));
        }
        format!(
            "Replay Theater — Step {}/{} ({file})\n```diff\n{}\n```\n{}",
            snap.step_index + 1,
            snap.total_steps,
            diff_text.trim_end(),
            snap.hint
        )
    }

    fn handle_weather_command(&mut self, turn_id: &str) -> String {
        if self.token_weather_history.is_empty() {
            let sys = self.compose_system_prompt("");
            let est = estimate_conversation_tokens(&sys, &self.history);
            if let Some(snap) = ported_engines::append_token_weather_reading(
                &mut self.token_weather_history,
                est,
                self.cfg.context_window,
            ) {
                let _ = self.agent_eq_tx.send(AgentEvent::TokenWeatherUpdated {
                    session_id: self.cfg.session_id.clone(),
                    turn_id: turn_id.to_string(),
                    icon: snap.icon,
                    word: snap.word,
                    color: snap.color,
                    percent: snap.percent,
                    tokens: snap.tokens,
                    window: snap.window,
                    sparkline: snap.sparkline,
                    trend: snap.trend,
                    headline: snap.headline,
                });
            }
        } else if let Some(last) = self.token_weather_history.last() {
            let tokens = last.get("tokens").and_then(Value::as_u64).unwrap_or(0);
            let window = last
                .get("window")
                .and_then(Value::as_u64)
                .unwrap_or(self.cfg.context_window);
            let pct = last.get("percent").and_then(Value::as_f64).unwrap_or(0.0);
            if let Ok(Some(band)) = ac_ported_deepseek::token_weather::format_weather_band(
                Value::Array(self.token_weather_history.clone()),
                80.0,
            ) {
                let _ = self.agent_eq_tx.send(AgentEvent::TokenWeatherUpdated {
                    session_id: self.cfg.session_id.clone(),
                    turn_id: turn_id.to_string(),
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
                    sparkline: band
                        .get("sparkline")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    trend: band
                        .get("trend")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    headline: band
                        .get("headline")
                        .and_then(Value::as_str)
                        .unwrap_or("☀  Clear")
                        .to_string(),
                });
            }
        }
        ported_engines::format_token_weather_report(&self.token_weather_history, 80.0)
    }

    fn handle_fork_session(&self, turn_id: &str, custom_title: Option<&str>) -> String {
        let now_ms = Utc::now().timestamp_millis();
        let new_session_id = Uuid::now_v7().to_string();
        let parent = self
            .emitter
            .storage
            .get_session(&self.cfg.session_id)
            .ok()
            .flatten();
        let raw_title = custom_title
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                let base = parent
                    .as_ref()
                    .map(|p| p.title.as_str())
                    .unwrap_or("Session");
                format!("Fork: {base}")
            });
        let title = ported_engines::normalize_session_title_with_fallback(&raw_title, 120, now_ms);
        let provider_profile_id = parent
            .as_ref()
            .map(|p| p.provider_profile_id.clone())
            .or_else(|| self.cfg.preset_id.clone())
            .unwrap_or_else(|| "default".to_string());
        let record = SessionRecord {
            id: new_session_id.clone(),
            workspace_id: self.cfg.workspace_id.clone(),
            provider_profile_id,
            model_id: self.cfg.model.clone(),
            title: title.clone(),
            state: "idle".to_string(),
            last_seq_id: 0,
            input_tokens_total: self.session_raw_input_tokens,
            output_tokens_total: self.session_output_tokens,
            cached_tokens_total: self.session_cache_read_tokens,
            saved_tokens_total: self.session_saved_tokens,
            context_window_limit: self.cfg.context_window,
            session_auto_approve_shell: self.dispatcher.policy.session_auto_approve_shell,
            updated_at_ms: now_ms,
        };
        if let Err(e) = self.emitter.storage.create_session(&record) {
            return format!("Failed to fork session: {e}");
        }
        let prior_events = self
            .emitter
            .storage
            .replay_events(&self.cfg.session_id, 0)
            .unwrap_or_default();
        let mut copied = 0usize;
        for row in prior_events {
            if let Ok(mut decoded) = SessionEvent::decode(row.payload_proto.as_slice()) {
                decoded.session_id = new_session_id.clone();
                let encoded = decoded.encode_to_vec();
                if self
                    .emitter
                    .storage
                    .append_event(&new_session_id, &row.turn_id, &row.event_kind, &encoded)
                    .is_ok()
                {
                    copied += 1;
                    match decoded.detail {
                        Some(session_event::Detail::UserPrompt(ref u)) => {
                            let _ = self.emitter.storage.index_session_event_text(
                                &new_session_id,
                                &row.turn_id,
                                &row.event_kind,
                                &u.text,
                            );
                        }
                        Some(session_event::Detail::AssistantDelta(ref a))
                            if !a.text_chunk.trim().is_empty() =>
                        {
                            let _ = self.emitter.storage.index_session_event_text(
                                &new_session_id,
                                &row.turn_id,
                                "assistant_message",
                                &a.text_chunk,
                            );
                        }
                        _ => {}
                    }
                }
            }
        }
        let _ = self.emitter.storage.index_session_event_text(
            &new_session_id,
            turn_id,
            "session_fork",
            &format!("Forked from session {} ({title})", self.cfg.session_id),
        );
        format!(
            "Forked session '{}' -> new session_id=`{new_session_id}` (title=\"{title}\", {copied} event(s) copied).",
            self.cfg.session_id
        )
    }

    fn emit_final_assistant_text(&self, turn_id: &str, text: &str) {
        if !text.trim().is_empty() {
            let _ = self.emitter.storage.index_session_event_text(
                &self.cfg.session_id,
                turn_id,
                "assistant_message",
                text,
            );
        }
        self.emitter.emit(
            turn_id,
            "assistant_delta",
            session_event::Detail::AssistantDelta(AssistantDelta {
                text_chunk: text.to_string(),
                reasoning_chunk: String::new(),
                is_final: true,
            }),
        );
    }

    /// Runs an isolated `/side` / `/btw` ephemeral question without mutating conversation
    /// history or emitting ANY main-timeline `SessionEvent`s (`UserPromptRecorded` / `AssistantDelta`).
    async fn run_ephemeral_side_question_isolated(
        &self,
        request_id: &str,
        question: &str,
    ) -> SideChatResponse {
        let cancel = CancellationToken::new();

        let mut msgs = self.history.clone();
        msgs.push(CanonicalMessage {
            role: CanonicalRole::User,
            blocks: vec![CanonicalContentBlock::Text(question.to_string())],
        });

        let req = ProviderRequest {
            preset_id: self.cfg.preset_id.clone(),
            api_type: self.cfg.api_type,
            base_url: self.cfg.base_url.clone(),
            model: self.cfg.model.clone(),
            auth: self.cfg.auth.clone(),
            session_id: Some(format!("{}-side", self.cfg.session_id)),
            system_prompt: self.compose_system_prompt(question),
            messages: msgs,
            tools: Vec::new(),
            temperature: Some(0.2),
            max_output_tokens: self.cfg.max_output_tokens,
            reasoning_effort: self.cfg.reasoning_effort.clone(),
            prompt_cache_enabled: self.cfg.prompt_cache_enabled,
            extra_headers: self.cfg.extra_headers.clone(),
        };

        let mut rx = self.llm.spawn_stream(req, cancel);
        let mut full_text = String::new();
        let mut error_out: Option<String> = None;

        while let Some(res) = rx.recv().await {
            match res {
                Ok(ProviderStreamItem::TextDelta(t)) => {
                    full_text.push_str(&t);
                    let _ = self.agent_eq_tx.send(AgentEvent::SideChatDelta {
                        request_id: request_id.to_string(),
                        question: question.to_string(),
                        text_chunk: t,
                    });
                }
                Ok(ProviderStreamItem::Done { .. }) => {
                    break;
                }
                Err(e) => {
                    error_out = Some(e.to_string());
                    break;
                }
                _ => {}
            }
        }

        let _ = self.agent_eq_tx.send(AgentEvent::SideChatDone {
            request_id: request_id.to_string(),
            question: question.to_string(),
            full_text: full_text.clone(),
            error: error_out.clone(),
        });

        SideChatResponse {
            request_id: request_id.to_string(),
            question: question.to_string(),
            answer: full_text,
            error: error_out,
        }
    }

    async fn handle_explore(&mut self, turn_id: &str, query: &str) {
        let cancel = CancellationToken::new();
        self.set_active_cancel(Some(cancel.clone()));
        self.emitter.emit_state(turn_id, SessionState::Streaming);

        let subagent = ExploreSubagent::new(
            self.cfg.workspace_id.clone(),
            self.cfg.workspace_root.clone(),
            self.cfg.forbidden_roots.clone(),
            Arc::clone(&self.dispatcher.backend),
            Arc::clone(&self.dispatcher.checkpoint_store),
            self.dispatcher.preview_store.clone(),
            self.dispatcher.memory_store.clone(),
            Arc::clone(&self.llm),
            self.emitter.clone(),
        );

        let explore_cfg = ExploreSubagentConfig {
            preset_id: self.cfg.preset_id.clone(),
            api_type: self.cfg.api_type,
            base_url: self.cfg.base_url.clone(),
            model: self.cfg.model.clone(),
            auth: self.cfg.auth.clone(),
            extra_headers: self.cfg.extra_headers.clone(),
            max_steps: DEFAULT_EXPLORE_MAX_STEPS,
        };

        match subagent.run(turn_id, query, &explore_cfg, cancel).await {
            Ok(outcome) => {
                self.emit_final_assistant_text(turn_id, &outcome.summary);
                self.emitter.emit_state(turn_id, SessionState::Idle);
            }
            Err(err) => {
                self.emitter.emit(
                    turn_id,
                    "error",
                    session_event::Detail::Error(SessionErrorEvent {
                        code: "EXPLORE_ERROR".into(),
                        message: err,
                        retryable: true,
                    }),
                );
                self.emitter.emit_state(turn_id, SessionState::Error);
            }
        }
        self.set_active_cancel(None);
    }

    async fn handle_goal(&mut self, goal_cfg: GoalConfig) {
        let turn_id = Uuid::now_v7().to_string();
        self.apply_mode("goal");
        let cancel = CancellationToken::new();
        self.set_active_cancel(Some(cancel.clone()));
        self.emitter.emit_state(&turn_id, SessionState::Streaming);

        let backend = Arc::clone(&self.dispatcher.backend);
        let workspace_root = self.cfg.workspace_root.clone();
        let emitter = self.emitter.clone();

        // Execute Goal Mode loop sequentially reusing `self.execute_agent_turn_with_cancel`
        let cfg = goal_cfg.normalized();
        let mut tokens_consumed = 0u64;
        let mut last_verification = String::new();

        for iter in 1..=cfg.max_iterations {
            if cancel.is_cancelled() {
                let paused = self.goal_paused.load(Ordering::SeqCst);
                emitter.emit(
                    &turn_id,
                    "goal_progress",
                    session_event::Detail::GoalProgress(ac_protocol::v1::GoalProgressEvent {
                        iteration: iter,
                        max_iterations: cfg.max_iterations,
                        status: if paused { "paused" } else { "cancelled" }.into(),
                        verification_summary: last_verification,
                    }),
                );
                if !paused {
                    if let Ok(mut g) = self.active_goal_cfg.lock() {
                        *g = None;
                    }
                    self.emitter.emit_state(&turn_id, SessionState::Cancelled);
                }
                self.emitter.emit_state(&turn_id, SessionState::Idle);
                self.set_active_cancel(None);
                return;
            }
            if tokens_consumed >= cfg.max_token_budget {
                emitter.emit(
                    &turn_id,
                    "goal_progress",
                    session_event::Detail::GoalProgress(ac_protocol::v1::GoalProgressEvent {
                        iteration: iter.saturating_sub(1),
                        max_iterations: cfg.max_iterations,
                        status: "budget_exceeded".into(),
                        verification_summary: format!(
                            "Goal token budget exhausted ({}/{}; {tokens_consumed}/{})",
                            ported_engines::format_tokens_hud(Some(tokens_consumed)),
                            ported_engines::format_tokens_hud(Some(cfg.max_token_budget)),
                            cfg.max_token_budget
                        ),
                    }),
                );
                break;
            }

            emitter.emit(
                &turn_id,
                "goal_progress",
                session_event::Detail::GoalProgress(ac_protocol::v1::GoalProgressEvent {
                    iteration: iter,
                    max_iterations: cfg.max_iterations,
                    status: "running".into(),
                    verification_summary: if iter == 1 {
                        format!("Starting objective: {}", cfg.objective)
                    } else {
                        format!("Fixing verification failure from iteration {}", iter - 1)
                    },
                }),
            );

            let prompt = if iter == 1 {
                format!(
                    "Goal Mode (Iteration {iter}/{}):\nObjective: {}\nVerification commands:\n{}",
                    cfg.max_iterations,
                    cfg.objective,
                    cfg.verification_commands.join("\n")
                )
            } else {
                format!(
                    "Goal Mode (Iteration {iter}/{}):\nObjective: {}\nPrevious verification failed:\n{}\nFix the root cause.",
                    cfg.max_iterations, cfg.objective, last_verification
                )
            };

            let iter_turn_id = format!("{turn_id}-g{iter}");
            match self
                .execute_agent_turn_with_cancel(&iter_turn_id, &prompt, &[], Some(cancel.clone()))
                .await
            {
                Ok(used_tokens) => {
                    tokens_consumed = tokens_consumed.saturating_add(used_tokens);
                }
                Err(err) => {
                    emitter.emit(
                        &turn_id,
                        "goal_progress",
                        session_event::Detail::GoalProgress(ac_protocol::v1::GoalProgressEvent {
                            iteration: iter,
                            max_iterations: cfg.max_iterations,
                            status: "failed".into(),
                            verification_summary: err,
                        }),
                    );
                    break;
                }
            }

            if cancel.is_cancelled() {
                let paused = self.goal_paused.load(Ordering::SeqCst);
                emitter.emit(
                    &turn_id,
                    "goal_progress",
                    session_event::Detail::GoalProgress(ac_protocol::v1::GoalProgressEvent {
                        iteration: iter,
                        max_iterations: cfg.max_iterations,
                        status: if paused { "paused" } else { "cancelled" }.into(),
                        verification_summary: last_verification,
                    }),
                );
                if !paused {
                    if let Ok(mut g) = self.active_goal_cfg.lock() {
                        *g = None;
                    }
                    self.emitter.emit_state(&turn_id, SessionState::Cancelled);
                }
                self.emitter.emit_state(&turn_id, SessionState::Idle);
                self.set_active_cancel(None);
                return;
            }

            let report = run_verification_commands(
                backend.as_ref(),
                &workspace_root,
                &cfg.verification_commands,
                cancel.clone(),
            )
            .await;
            last_verification = report.summary.clone();

            if report.all_passed {
                emitter.emit(
                    &turn_id,
                    "goal_progress",
                    session_event::Detail::GoalProgress(ac_protocol::v1::GoalProgressEvent {
                        iteration: iter,
                        max_iterations: cfg.max_iterations,
                        status: "succeeded".into(),
                        verification_summary: last_verification,
                    }),
                );
                break;
            }

            let status = if tokens_consumed >= cfg.max_token_budget {
                "budget_exceeded"
            } else if iter < cfg.max_iterations {
                "retrying"
            } else {
                "max_iterations_reached"
            };
            emitter.emit(
                &turn_id,
                "goal_progress",
                session_event::Detail::GoalProgress(ac_protocol::v1::GoalProgressEvent {
                    iteration: iter,
                    max_iterations: cfg.max_iterations,
                    status: status.into(),
                    verification_summary: last_verification.clone(),
                }),
            );
            if status == "budget_exceeded" {
                break;
            }
        }

        self.set_active_cancel(None);
        self.emitter.emit_state(&turn_id, SessionState::Idle);
    }

    async fn handle_workflow(&mut self, turn_id: &str, spec: WorkflowSpec) {
        let plan = match WorkflowPlan::validate(spec) {
            Ok(p) => p,
            Err(err) => {
                self.emitter.emit(
                    turn_id,
                    "error",
                    session_event::Detail::Error(SessionErrorEvent {
                        code: "WORKFLOW_INVALID".into(),
                        message: err.to_string(),
                        retryable: false,
                    }),
                );
                self.emitter.emit_state(turn_id, SessionState::Idle);
                return;
            }
        };

        let cancel = CancellationToken::new();
        self.workflow_active.store(true, Ordering::SeqCst);
        self.set_active_cancel(Some(cancel.clone()));
        self.emitter.emit_state(turn_id, SessionState::Streaming);

        let prev_mode = self.active_mode.clone();
        let prev_read_only = self.dispatcher.policy.read_only_mode;
        let prev_max_steps = self.cfg.max_tool_steps;

        let backend = Arc::clone(&self.dispatcher.backend);
        let checkpoint_store = Arc::clone(&self.dispatcher.checkpoint_store);
        let workspace_root = self.cfg.workspace_root.clone();

        let final_state = {
            let mut exec = SessionWorkflowExecutor {
                actor: self,
                turn_id: turn_id.to_string(),
            };
            WorkflowRunner::run(
                &plan,
                backend.as_ref(),
                &workspace_root,
                checkpoint_store.as_ref(),
                cancel.clone(),
                &mut exec,
            )
            .await
        };

        if let Ok(mut guard) = self.workflow_state.lock() {
            *guard = Some(final_state.clone());
        }

        // Restore session mode and tool step budget after workflow finishes
        self.active_mode = prev_mode.clone();
        self.dispatcher.active_mode = prev_mode;
        self.dispatcher.policy.read_only_mode = prev_read_only;
        self.cfg.max_tool_steps = prev_max_steps;
        self.workflow_active.store(false, Ordering::SeqCst);
        self.set_active_cancel(None);

        self.emit_final_assistant_text(turn_id, "");
        if final_state.status == WorkflowStatus::Cancelled {
            self.emitter.emit_state(turn_id, SessionState::Cancelled);
        }
        self.emitter.emit_state(turn_id, SessionState::Idle);
    }

    async fn handle_guide_self_diagnosis(&mut self, turn_id: &str, topic: Option<&str>) {
        self.dispatcher.plugins.reload();
        let extra_dirs = self.all_skill_dirs();

        // Activate `androidcode-guide` (and targeted diagnostic skill when requested)
        if let Ok(content) =
            load_skill_content_with_extra_dirs(&self.cfg.workspace_root, "androidcode-guide", &extra_dirs)
        {
            self.active_skills
                .insert("androidcode-guide".to_string(), content);
        }
        if let Some(t) = topic {
            let lower = t.to_ascii_lowercase();
            let extra_skill = if lower.contains("mcp") {
                Some("diagnosing-mcp")
            } else if lower.contains("skill") {
                Some("diagnosing-skills")
            } else if lower.contains("hook") || lower.contains("plugin") {
                Some("diagnosing-hooks")
            } else {
                None
            };
            if let Some(sk) = extra_skill {
                if let Ok(content) =
                    load_skill_content_with_extra_dirs(&self.cfg.workspace_root, sk, &extra_dirs)
                {
                    self.active_skills.insert(sk.to_string(), content);
                }
            }
        }

        let plugins = self.dispatcher.plugins.plugins();
        let builtin_plugins_count = plugins
            .iter()
            .filter(|p| p.source == PluginSource::Builtin)
            .count();
        let custom_plugins_count = plugins.len().saturating_sub(builtin_plugins_count);

        let all_skills = scan_skills_with_extra_dirs(&self.cfg.workspace_root, &extra_dirs);
        let ws_skills_count = all_skills
            .iter()
            .filter(|s| !s.relative_path.starts_with("builtin:"))
            .count();
        let builtin_skills_count = all_skills.len().saturating_sub(ws_skills_count);
        let active_skills = self.active_skill_names();

        let hooks_count = self.dispatcher.plugins.hooks().len();
        let matcher_diags = self.dispatcher.plugins.matcher_diagnostics();
        let trust_digest = self
            .dispatcher
            .plugins
            .workspace_hook_bundle_digest()
            .unwrap_or("none");
        let audit_count = self.dispatcher.plugins.audit_entries().len();

        let (mcp_report, _) = self
            .dispatcher
            .mcp_health_diagnostics(&self.cfg.session_id)
            .await;

        let kiri_status = match ac_backend::detect_kiri_binary(None) {
            Some(path) => format!("detected ({})", path.display()),
            None => "not detected on PATH (using active workspace backend)".to_string(),
        };

        let workflow_line = self
            .workflow_state
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .map(|st| format!("`{}` ({})", st.run_id, st.status.as_str()))
            .unwrap_or_else(|| "none".to_string());

        let mut report = format!(
            "# AndroidCode Live Self-Diagnosis\n\n\
             ## Session & Runtime\n\
             - **Model:** `{}`\n\
             - **Mode:** `{}` | **Permission:** `{}` | **Reasoning Effort:** `{}`\n\
             - **Context Window:** {} tokens\n\
             - **Workspace:** `{}`\n\
             - **Kiri / Runtime Backend:** {}\n\
             - **Last Workflow:** {}\n\n\
             ## Plugins ({} total: {} built-in, {} workspace/user)\n\
             - Official on-device plugins + Safety Core enabled. Run `/plugins` for the full list.\n\n\
             ## Skills ({} total: {} workspace, {} built-in)\n\
             - **Active in session ({}):** {}\n\n\
             ## Lifecycle Hooks\n\
             - **Registered rules:** {} | **Matcher warnings:** {} | **Recent audits:** {}\n\
             - **Workspace hook SHA-256 bundle digest:** `{}`\n",
            self.cfg.model,
            self.active_mode,
            self.dispatcher.permission_mode_label(),
            self.cfg.reasoning_effort.as_deref().unwrap_or("default"),
            self.cfg.context_window,
            self.cfg.workspace_root.display(),
            kiri_status,
            workflow_line,
            plugins.len(),
            builtin_plugins_count,
            custom_plugins_count,
            all_skills.len(),
            ws_skills_count,
            builtin_skills_count,
            active_skills.len(),
            if active_skills.is_empty() {
                "none".to_string()
            } else {
                active_skills.join(", ")
            },
            hooks_count,
            matcher_diags.len(),
            audit_count,
            trust_digest,
        );

        if !matcher_diags.is_empty() {
            report.push_str("- **Diagnostics:**\n");
            for d in matcher_diags {
                report.push_str(&format!("  - {d}\n"));
            }
        }

        report.push_str(&format!("\n## MCP Servers\n{mcp_report}\n"));
        report.push_str("\nLoaded `androidcode-guide` into active context. Ask a follow-up question or run `/workflow <task>`, `/plugins`, `/skills`, `/hooks`, or `/mcp`.");

        self.emit_final_assistant_text(turn_id, &report);
        self.emitter.emit_state(turn_id, SessionState::Idle);
    }

    async fn run_compaction(&mut self, turn_id: &str, force: bool) -> String {
        let sys_prompt = self.compose_system_prompt("");
        let comp_cfg = CompactionConfig::for_window(self.cfg.context_window);
        if self.history.is_empty() {
            return "Conversation history is empty; nothing to compact.".to_string();
        }
        let zcode_decision = zcode_auto_compact_decision(
            &self.history,
            &comp_cfg,
            self.cfg.max_output_tokens,
            self.consecutive_compact_failures,
            None,
        );
        if !force {
            if zcode_decision.reason == AutoCompactReason::CircuitBreaker {
                return format!(
                    "Auto-compaction paused by {}-failure circuit breaker; use /compact force to retry.",
                    MAX_CONSECUTIVE_AUTOCOMPACT_FAILURES
                );
            }
            if !needs_compaction(&sys_prompt, &self.history, &comp_cfg)
                && !zcode_decision.should_compact
            {
                return format!(
                    "Context window is within threshold ({}); no compaction needed.",
                    format_context_usage_hud(&sys_prompt, &self.history, self.cfg.context_window)
                );
            }
        }

        // Evaluate OnCompact lifecycle hooks
        let hook_ctx = HookContext {
            event: HookEvent::OnCompact,
            session_id: self.cfg.session_id.clone(),
            turn_id: turn_id.to_string(),
            agent_mode: self.active_mode.clone(),
            tool_name: None,
            tool_args: None,
            tool_output: None,
            prompt_text: None,
            is_error: false,
        };
        let hook_out = self
            .dispatcher
            .plugins
            .evaluate(&hook_ctx, self.dispatcher.sel.as_ref());
        if !force && !hook_out.allowed {
            let reason = hook_out
                .deny_reason
                .unwrap_or_else(|| "skipped by OnCompact hook".to_string());
            return format!("Compaction deferred: {reason}");
        }
        let mut instruction_parts = hook_out.injected_contexts;
        // Preserve incarnation-verified KiroCrew pinned memories & compaction-surviving
        // SessionLedgerState snapshot across Phase 2 compaction!
        let (pinned_block, _) = self
            .dispatcher
            .memory_store
            .render_settled_pinned_block(&self.cfg.workspace_id, memory::PINNED_HARD_CHARS);
        if !pinned_block.trim().is_empty() {
            instruction_parts.push(format!(
                "Preserve these incarnation-verified pinned memories verbatim:\n{pinned_block}"
            ));
        }
        let ledger_snap = self.dispatcher.crew.session_ledger_snapshot();
        if !ledger_snap.trim().is_empty() {
            instruction_parts.push(format!(
                "Preserve active Session Ledger state across compaction:\n{ledger_snap}"
            ));
        }
        let extra_instructions = if instruction_parts.is_empty() {
            None
        } else {
            Some(instruction_parts.join("\n\n"))
        };

        let llm = Arc::clone(&self.llm);
        let cfg = self.cfg.clone();
        let history_taken = std::mem::take(&mut self.history);
        let summarizer_called = Arc::new(AtomicBool::new(false));
        let summarizer_succeeded = Arc::new(AtomicBool::new(false));
        let called_clone = Arc::clone(&summarizer_called);
        let ok_clone = Arc::clone(&summarizer_succeeded);

        let outcome = compact_history_with_instructions(
            &sys_prompt,
            history_taken,
            &comp_cfg,
            force,
            extra_instructions.as_deref(),
            move |summary_prompt, _level, _factor| {
                let llm = Arc::clone(&llm);
                let cfg = cfg.clone();
                let called_c = Arc::clone(&called_clone);
                let ok_c = Arc::clone(&ok_clone);
                async move {
                    called_c.store(true, Ordering::SeqCst);
                    let req = ProviderRequest {
                        preset_id: cfg.preset_id,
                        api_type: cfg.api_type,
                        base_url: cfg.base_url,
                        model: cfg.model,
                        auth: cfg.auth,
                        session_id: Some(format!("{}-compact", cfg.session_id)),
                        system_prompt: "You are a precise coding session summarizer.".into(),
                        messages: vec![CanonicalMessage {
                            role: CanonicalRole::User,
                            blocks: vec![CanonicalContentBlock::Text(summary_prompt)],
                        }],
                        tools: Vec::new(),
                        temperature: Some(0.0),
                        max_output_tokens: Some(2048),
                        reasoning_effort: Some("disabled".into()),
                        prompt_cache_enabled: false,
                        extra_headers: cfg.extra_headers,
                    };
                    let mut rx = llm.spawn_stream(req, CancellationToken::new());
                    let mut buf = String::new();
                    while let Some(ev) = rx.recv().await {
                        match ev? {
                            ProviderStreamItem::TextDelta(t) => buf.push_str(&t),
                            ProviderStreamItem::Done { .. } => break,
                            _ => {}
                        }
                    }
                    if !buf.trim().is_empty() {
                        ok_c.store(true, Ordering::SeqCst);
                    }
                    Ok(buf)
                }
            },
        )
        .await;

        if summarizer_called.load(Ordering::SeqCst) {
            if summarizer_succeeded.load(Ordering::SeqCst) {
                self.consecutive_compact_failures = 0;
            } else if !force {
                self.consecutive_compact_failures =
                    self.consecutive_compact_failures.saturating_add(1);
            }
        } else if force {
            self.consecutive_compact_failures = 0;
        }

        self.history = outcome.messages;
        self.reset_prompt_marks();
        let hud = format_context_usage_hud(&sys_prompt, &self.history, self.cfg.context_window);
        if outcome.compacted {
            let boundary_id = format!("compact-{turn_id}");
            self.rewind_items.push(ported_engines::RewindItem {
                id: boundary_id.clone(),
                compact_boundary_id: Some(boundary_id),
            });
            let preview = outcome.summary_preview.clone();
            self.emitter.emit(
                turn_id,
                "compaction",
                session_event::Detail::Compaction(CompactionOccurred {
                    tokens_before: outcome.tokens_before,
                    tokens_after: outcome.tokens_after,
                    summary_preview: preview,
                }),
            );
            format!(
                "Compacted context: {} -> {} tokens ({} -> {}; phase1_pruned={}, shrink_level={}). {}",
                ported_engines::format_tokens_hud(Some(outcome.tokens_before)),
                ported_engines::format_tokens_hud(Some(outcome.tokens_after)),
                outcome.tokens_before,
                outcome.tokens_after,
                outcome.phase1_pruned_blocks,
                outcome.shrink_level_used,
                hud
            )
        } else {
            format!(
                "History kept intact ({} / {} estimated tokens; only recent atomic turn present). {}",
                ported_engines::format_tokens_hud(Some(outcome.tokens_after)),
                outcome.tokens_after,
                hud
            )
        }
    }

    async fn execute_agent_turn(
        &mut self,
        turn_id: &str,
        prompt_text: &str,
        attachments: &[PromptAttachment],
    ) -> Result<u64, String> {
        self.execute_agent_turn_with_cancel(turn_id, prompt_text, attachments, None)
            .await
    }

    /// Executes one full multi-step prompt turn (PrePrompt hooks -> streaming LLM -> tools ->
    /// checkpoints -> steering -> PostTurn hooks -> TokenEconomizer envelope learning).
    /// Returns total effective tokens consumed during this turn.
    async fn execute_agent_turn_with_cancel(
        &mut self,
        turn_id: &str,
        prompt_text: &str,
        attachments: &[PromptAttachment],
        parent_cancel: Option<CancellationToken>,
    ) -> Result<u64, String> {
        let history_len_before_turn = self.history.len();
        let prompt_marks_len_before_turn = self.prompt_marks.len().saturating_sub(1);
        self.prompts_in_session = self.prompts_in_session.saturating_add(1);
        self.dispatcher.begin_turn();
        self.dispatcher
            .record_revert_entry(turn_id.to_string(), "user", None, Vec::new());
        if let Ok(obs) = ac_ported_deepseek::auto_resume::observe_session_event(
            Some("main".to_string()),
            self.auto_resume_marker.clone(),
            None,
            json!({ "type": "turn/start", "data": { "turn": self.prompts_in_session } }),
            None,
        ) {
            if obs.get("markerAction").and_then(Value::as_str) == Some("put") {
                self.auto_resume_marker = obs.get("nextMarker").cloned();
            }
        }

        let manages_cancel = parent_cancel.is_none();
        let cancel = parent_cancel.unwrap_or_default();
        if manages_cancel {
            self.set_active_cancel(Some(cancel.clone()));
        }
        self.emitter.emit_state(turn_id, SessionState::Streaming);

        // Evaluate PrePrompt lifecycle hooks
        let pre_prompt_ctx = HookContext {
            event: HookEvent::PrePrompt,
            session_id: self.cfg.session_id.clone(),
            turn_id: turn_id.to_string(),
            agent_mode: self.active_mode.clone(),
            tool_name: None,
            tool_args: None,
            tool_output: None,
            prompt_text: Some(prompt_text.to_string()),
            is_error: false,
        };
        let pre_prompt_out = self
            .dispatcher
            .plugins
            .evaluate(&pre_prompt_ctx, self.dispatcher.sel.as_ref());
        if !pre_prompt_out.allowed {
            let reason = pre_prompt_out
                .deny_reason
                .unwrap_or_else(|| "denied by PrePrompt hook".to_string());
            let hook_name = pre_prompt_out
                .denied_by_hook
                .unwrap_or_else(|| "hook".to_string());
            self.emit_final_assistant_text(
                turn_id,
                &format!("Prompt blocked by hook '{hook_name}': {reason}"),
            );
            if manages_cancel {
                self.emitter.emit_state(turn_id, SessionState::Idle);
                self.set_active_cancel(None);
            }
            return Ok(0);
        }

        let (user_pre_ok, user_pre_hook_id, user_pre_reason, user_pre_injected) = self
            .dispatcher
            .evaluate_user_command_hooks(
                HookEvent::PrePrompt,
                None,
                None,
                None,
                Some(prompt_text),
                false,
                cancel.clone(),
            )
            .await;
        if !user_pre_ok {
            let reason = user_pre_reason
                .unwrap_or_else(|| "denied by user UserPromptSubmit hook".to_string());
            let hook_name = user_pre_hook_id.unwrap_or_else(|| "user-hook".to_string());
            self.emit_final_assistant_text(
                turn_id,
                &format!("Prompt blocked by hook '{hook_name}': {reason}"),
            );
            if manages_cancel {
                self.emitter.emit_state(turn_id, SessionState::Idle);
                self.set_active_cancel(None);
            }
            return Ok(0);
        }

        let effective_prompt = pre_prompt_out
            .transformed_text
            .unwrap_or_else(|| prompt_text.to_string());

        let mut user_blocks = Vec::new();
        if !effective_prompt.is_empty() {
            user_blocks.push(CanonicalContentBlock::Text(effective_prompt.clone()));
            let mention_ctx = self.resolve_context_mentions(&effective_prompt).await;
            if !mention_ctx.is_empty() {
                user_blocks.push(CanonicalContentBlock::Text(mention_ctx));
            }
        }
        for ctx_note in pre_prompt_out
            .injected_contexts
            .into_iter()
            .chain(user_pre_injected)
        {
            user_blocks.push(CanonicalContentBlock::Text(format!(
                "<hook_context>\n{ctx_note}\n</hook_context>"
            )));
        }

        // Inject deduplicated MCP health diagnostics notice ONLY when status changes
        if self.dispatcher.mcp_manager.is_some() {
            let (_, mcp_change_notice) = self
                .dispatcher
                .mcp_health_diagnostics(&self.cfg.session_id)
                .await;
            if !mcp_change_notice.is_empty() {
                user_blocks.push(CanonicalContentBlock::Text(format!(
                    "<mcp_health_notice>\n{mcp_change_notice}\n</mcp_health_notice>"
                )));
            }
        }

        for att in attachments {
            if att.kind.starts_with("image_") || att.kind.starts_with("image/") {
                user_blocks.push(CanonicalContentBlock::ImageBase64 {
                    media_type: ported_engines::resolve_image_media_type(&att.kind, &att.data),
                    data_b64: base64::engine::general_purpose::STANDARD.encode(&att.data),
                });
            } else {
                let text = String::from_utf8_lossy(&att.data);
                user_blocks.push(CanonicalContentBlock::Text(format!(
                    "[Attachment ({}): {}]\n{}",
                    att.kind, att.label, text
                )));
            }
        }
        if !user_blocks.is_empty() {
            self.push_user_blocks(user_blocks);
        }

        let max_steps = self.cfg.max_tool_steps.max(1);
        let mut turn_tokens_total = 0u64;
        let mut emitted_final_delta = false;
        let mut reactive_compacted_once = false;
        let mut had_steer_in_turn = false;

        let mut step = 0usize;
        while step < max_steps {
            if cancel.is_cancelled() {
                self.dispatcher.finalize_turn_checkpoint(turn_id);
                if manages_cancel {
                    self.emitter.emit_state(turn_id, SessionState::Cancelled);
                    self.emitter.emit_state(turn_id, SessionState::Idle);
                    self.set_active_cancel(None);
                }
                return Ok(turn_tokens_total);
            }

            // Check if automatic 2-phase compaction is needed before hitting the model
            let _ = self.run_compaction(turn_id, false).await;

            // Inject any pending `Steer` messages right before the next model step
            // (coalesced safely into trailing User message to keep Anthropic role alternation valid!)
            let steers = self.inbox.drain_steers();
            if !steers.is_empty() {
                had_steer_in_turn = true;
            }
            for st in steers {
                self.emitter.emit(
                    turn_id,
                    "user_prompt",
                    session_event::Detail::UserPrompt(UserPromptRecorded {
                        text: st.text.clone(),
                        agent_mode: self.active_mode.clone(),
                        attachment_refs_json: st.attachments_json.clone(),
                    }),
                );
                self.prompt_marks.push(None);
                self.push_user_blocks(vec![CanonicalContentBlock::Text(format!(
                    "[Steering update from user]\n{}",
                    st.text
                ))]);
            }

            let system_prompt = self.compose_system_prompt(&effective_prompt);
            let tools = self.dispatcher.available_tool_schemas().await;

            let req = ProviderRequest {
                preset_id: self.cfg.preset_id.clone(),
                api_type: self.cfg.api_type,
                base_url: self.cfg.base_url.clone(),
                model: self.cfg.model.clone(),
                auth: self.cfg.auth.clone(),
                session_id: Some(self.cfg.session_id.clone()),
                system_prompt: system_prompt.clone(),
                messages: self.history.clone(),
                tools,
                temperature: Some(0.0),
                max_output_tokens: self.cfg.max_output_tokens,
                reasoning_effort: self.cfg.reasoning_effort.clone(),
                prompt_cache_enabled: self.cfg.prompt_cache_enabled,
                extra_headers: self.cfg.extra_headers.clone(),
            };

            let step_start_ms = Utc::now().timestamp_millis();
            let stats_turn = u64::from(self.prompts_in_session.max(1));
            let stats_step = (step + 1) as u64;
            if let Ok(mut stats) = self.session_stats.lock() {
                let _ = stats.record_step_start(stats_turn, stats_step, step_start_ms);
            }
            let mut first_token_ms: Option<i64> = None;
            let mut rx = self.llm.spawn_stream(req, cancel.clone());
            let mut text_acc = String::new();
            let mut steer_filter = ported_engines::SteerAckStreamFilter::default();
            let mut reasoning_acc = String::new();
            let mut reasoning_sig: Option<String> = None;
            let mut tool_accum: BTreeMap<usize, (String, String, String)> = BTreeMap::new();
            let mut preview_trackers: BTreeMap<usize, ported_engines::StreamingToolPreviewTracker> =
                BTreeMap::new();
            let mut finish_reason = FinishReason::Stop;
            let mut step_usage = TokenUsageBreakdown::default();
            let mut retry_after_reactive_compact = false;

            while let Some(item_res) = rx.recv().await {
                match item_res {
                    Ok(ProviderStreamItem::TextDelta(t)) => {
                        if first_token_ms.is_none() && !t.is_empty() {
                            first_token_ms = Some(Utc::now().timestamp_millis());
                        }
                        text_acc.push_str(&t);
                        let chunk_out =
                            if had_steer_in_turn || !steer_filter.is_empty() || t.contains('[') {
                                steer_filter.push(&t)
                            } else {
                                t
                            };
                        if !chunk_out.is_empty() {
                            self.emitter.emit(
                                turn_id,
                                "assistant_delta",
                                session_event::Detail::AssistantDelta(AssistantDelta {
                                    text_chunk: chunk_out,
                                    reasoning_chunk: String::new(),
                                    is_final: false,
                                }),
                            );
                        }
                    }
                    Ok(ProviderStreamItem::ReasoningDelta(r)) => {
                        reasoning_acc.push_str(&r);
                        self.emitter.emit(
                            turn_id,
                            "assistant_delta",
                            session_event::Detail::AssistantDelta(AssistantDelta {
                                text_chunk: String::new(),
                                reasoning_chunk: r,
                                is_final: false,
                            }),
                        );
                    }
                    Ok(ProviderStreamItem::ReasoningSignature { signature, .. }) => {
                        reasoning_sig = Some(signature);
                    }
                    Ok(ProviderStreamItem::ToolCallDelta {
                        index,
                        id,
                        name,
                        arguments_fragment,
                    }) => {
                        let entry = tool_accum
                            .entry(index)
                            .or_insert_with(|| (String::new(), String::new(), String::new()));
                        if let Some(i) = id {
                            entry.0 = i;
                        }
                        if let Some(n) = name {
                            entry.1 = n;
                        }
                        entry.2.push_str(&arguments_fragment);
                        if !entry.1.is_empty() && !arguments_fragment.is_empty() {
                            let tracker = preview_trackers.entry(index).or_insert_with(|| {
                                ported_engines::StreamingToolPreviewTracker::new(entry.1.clone())
                            });
                            if let Some((preview, compact_summary, complete)) =
                                tracker.push_delta(&arguments_fragment, Utc::now().timestamp_millis())
                            {
                                let cid = if entry.0.is_empty() {
                                    format!("streaming-{index}")
                                } else {
                                    entry.0.clone()
                                };
                                let _ = self.agent_eq_tx.send(AgentEvent::ToolInputPreview {
                                    turn_id: turn_id.to_string(),
                                    call_id: cid,
                                    tool_name: entry.1.clone(),
                                    preview,
                                    compact_summary,
                                    complete,
                                });
                            }
                        }
                    }
                    Ok(ProviderStreamItem::Usage(u)) => {
                        step_usage = u;
                    }
                    Ok(ProviderStreamItem::Done { finish_reason: fr }) => {
                        let tail = steer_filter.finish();
                        if !tail.is_empty() {
                            self.emitter.emit(
                                turn_id,
                                "assistant_delta",
                                session_event::Detail::AssistantDelta(AssistantDelta {
                                    text_chunk: tail,
                                    reasoning_chunk: String::new(),
                                    is_final: false,
                                }),
                            );
                        }
                        finish_reason = fr;
                        break;
                    }
                    Err(ProviderError::Cancelled) => {
                        self.dispatcher.turn_aborted = true;
                        let _ = self.dispatcher.record_turn_envelope();
                        self.dispatcher.persist_economizer_state();
                        if let Some(cp_id) = self.dispatcher.finalize_turn_checkpoint(turn_id) {
                            self.checkpoint_history_cuts.insert(
                                cp_id.clone(),
                                (
                                    turn_id.to_string(),
                                    history_len_before_turn,
                                    prompt_marks_len_before_turn,
                                ),
                            );
                            self.last_checkpoint_id = Some(cp_id);
                        }
                        if manages_cancel {
                            self.emitter.emit_state(turn_id, SessionState::Cancelled);
                            self.emitter.emit_state(turn_id, SessionState::Idle);
                            self.set_active_cancel(None);
                        }
                        return Ok(turn_tokens_total);
                    }
                    Err(ProviderError::ContextWindowExceeded(_))
                        if !reactive_compacted_once && self.history.len() > 1 =>
                    {
                        reactive_compacted_once = true;
                        retry_after_reactive_compact = true;
                        break;
                    }
                    Err(err) => {
                        self.dispatcher.turn_had_fatal_error = true;
                        let _ = self.dispatcher.record_turn_envelope();
                        self.dispatcher.persist_economizer_state();
                        if let Some(cp_id) = self.dispatcher.finalize_turn_checkpoint(turn_id) {
                            self.checkpoint_history_cuts.insert(
                                cp_id.clone(),
                                (
                                    turn_id.to_string(),
                                    history_len_before_turn,
                                    prompt_marks_len_before_turn,
                                ),
                            );
                            self.last_checkpoint_id = Some(cp_id);
                        }
                        let msg = err.to_string();
                        let crash_diag = ported_engines::build_process_spawn_crash_diagnostic(
                            &self.cfg.model,
                            Some("PROVIDER_ERROR"),
                            &msg,
                            &self.cfg.workspace_root,
                        );
                        let _ = self.agent_eq_tx.send(AgentEvent::CrashDiagnostic {
                            turn_id: turn_id.to_string(),
                            source: "provider_stream".to_string(),
                            diagnostic: crash_diag,
                        });
                        self.emitter.emit(
                            turn_id,
                            "error",
                            session_event::Detail::Error(SessionErrorEvent {
                                code: "PROVIDER_ERROR".into(),
                                message: msg.clone(),
                                retryable: err.is_retryable(),
                            }),
                        );
                        if manages_cancel {
                            self.emitter.emit_state(turn_id, SessionState::Error);
                            self.set_active_cancel(None);
                        }
                        return Err(msg);
                    }
                }
            }

            if retry_after_reactive_compact {
                let _ = self.run_compaction(turn_id, true).await;
                continue;
            }

            step += 1;

            // Record assistant message in history (stripping any leaked KiroCrew steering acks)
            let cleaned_text = if text_acc.is_empty() {
                text_acc
            } else {
                ported_engines::strip_steering_acks(&text_acc).unwrap_or(text_acc)
            };
            let mut assistant_blocks = Vec::new();
            if !reasoning_acc.is_empty() {
                assistant_blocks.push(CanonicalContentBlock::Reasoning {
                    text: reasoning_acc,
                    signature: reasoning_sig,
                });
            }
            if !cleaned_text.is_empty() {
                let _ = self.emitter.storage.index_session_event_text(
                    &self.cfg.session_id,
                    turn_id,
                    "assistant_message",
                    &cleaned_text,
                );
                if let Ok(cards) = ported_engines::parse_action_cards(&cleaned_text) {
                    if !cards.is_empty() {
                        self.action_card_seq = self.action_card_seq.saturating_add(1);
                        self.action_card_state = ported_engines::apply_action_card_assistant_text(
                            self.action_card_state.clone(),
                            self.action_card_seq,
                            u64::from(self.prompts_in_session),
                            &format!("{turn_id}-s{step}"),
                            &cleaned_text,
                        );
                        let _ = self.agent_eq_tx.send(AgentEvent::ActionCardsDetected {
                            session_id: self.cfg.session_id.clone(),
                            turn_id: turn_id.to_string(),
                            cards,
                        });
                    }
                }
                if let Ok(refs) = ported_engines::project_gen_ui_references(&cleaned_text, true) {
                    let has_directive = refs.iter().any(|r| {
                        r.get("kind").and_then(Value::as_str) != Some("text")
                    });
                    if has_directive {
                        let _ = self.agent_eq_tx.send(AgentEvent::GenUiDirectivesDetected {
                            session_id: self.cfg.session_id.clone(),
                            turn_id: turn_id.to_string(),
                            references: refs,
                        });
                    }
                }
                assistant_blocks.push(CanonicalContentBlock::Text(cleaned_text));
            }
            let tool_calls: Vec<(String, String, String)> = tool_accum
                .into_values()
                .map(|(id, name, args)| {
                    let cid = if id.is_empty() {
                        format!("toolu_{}", Uuid::now_v7())
                    } else {
                        id
                    };
                    (cid, name, args)
                })
                .collect();
            for (cid, name, args) in &tool_calls {
                assistant_blocks.push(CanonicalContentBlock::ToolCall {
                    id: cid.clone(),
                    name: name.clone(),
                    arguments: args.clone(),
                });
            }
            if !assistant_blocks.is_empty() {
                self.history.push(CanonicalMessage {
                    role: CanonicalRole::Assistant,
                    blocks: assistant_blocks,
                });
            }

            // Token accounting via TokenEconomizer gated pricing & accounting ledger
            let cache_write_total = step_usage
                .cache_write_tokens
                .saturating_add(step_usage.cache_write_1h_tokens);
            let eff_f64 = ported_engines::gated_effective_tokens(
                &self.cfg.model,
                step_usage.fresh_input_tokens,
                step_usage.cache_read_tokens,
                cache_write_total,
                step_usage.output_tokens,
            )
            .unwrap_or_else(|_| effective_tokens(step_usage, &self.cfg.model));
            let usage_json = json!({
                "model": self.cfg.model,
                "input_tokens": step_usage.fresh_input_tokens,
                "cache_read_input_tokens": step_usage.cache_read_tokens,
                "cache_creation_input_tokens": cache_write_total,
                "output_tokens": step_usage.output_tokens,
            });
            let (acct_eff, _priced_by) =
                ported_engines::gated_accounting_effective(Some(&usage_json))
                    .unwrap_or((Some(eff_f64), ported_engines::PricedBy::Fallback));
            let final_eff_f64 = acct_eff.unwrap_or(eff_f64).max(0.0);
            let eff = final_eff_f64.round() as u64;
            let saved_cache = cache_saved_tokens(step_usage, &self.cfg.model);
            let input_total = step_usage
                .fresh_input_tokens
                .saturating_add(step_usage.cache_read_tokens)
                .saturating_add(cache_write_total);
            turn_tokens_total =
                turn_tokens_total.saturating_add(eff.max(input_total + step_usage.output_tokens));

            self.session_requests = self.session_requests.saturating_add(1);
            self.session_raw_input_tokens =
                self.session_raw_input_tokens.saturating_add(input_total);
            self.session_output_tokens = self
                .session_output_tokens
                .saturating_add(step_usage.output_tokens);
            self.session_cache_read_tokens = self
                .session_cache_read_tokens
                .saturating_add(step_usage.cache_read_tokens);
            self.session_cache_write_tokens = self
                .session_cache_write_tokens
                .saturating_add(cache_write_total);
            self.session_effective_tokens += final_eff_f64;
            self.session_saved_tokens = self.session_saved_tokens.saturating_add(saved_cache);
            self.session_usage_records.push(json!({
                "model": self.cfg.model,
                "requests": 1,
                "usage": usage_json,
                "saved_tokens": saved_cache,
            }));

            let _ = self.emitter.storage.insert_usage_event(&UsageEventRecord {
                id: Uuid::now_v7().to_string(),
                session_id: self.cfg.session_id.clone(),
                workspace_id: self.cfg.workspace_id.clone(),
                provider_profile_id: self
                    .cfg
                    .preset_id
                    .clone()
                    .unwrap_or_else(|| "custom".to_string()),
                model_id: self.cfg.model.clone(),
                fresh_input_tokens: step_usage.fresh_input_tokens,
                cache_read_tokens: step_usage.cache_read_tokens,
                cache_write_tokens: step_usage.cache_write_tokens,
                cache_write_1h_tokens: step_usage.cache_write_1h_tokens,
                output_tokens: step_usage.output_tokens,
                effective_tokens: final_eff_f64,
                saved_tokens: saved_cache,
                estimated_cost_usd: 0.0,
                created_at_ms: Utc::now().timestamp_millis(),
            });

            let context_used = estimate_conversation_tokens(&system_prompt, &self.history);
            let _ = self.emitter.storage.add_session_tokens(
                &self.cfg.session_id,
                input_total,
                step_usage.output_tokens,
                step_usage.cache_read_tokens,
                saved_cache,
            );
            self.emitter.emit(
                turn_id,
                "token_usage",
                session_event::Detail::TokenUsage(TokenUsageUpdated {
                    input_tokens: input_total,
                    output_tokens: step_usage.output_tokens,
                    cached_tokens: step_usage.cache_read_tokens,
                    saved_tokens: saved_cache,
                    context_used,
                    context_limit: self.cfg.context_window,
                }),
            );
            if let Ok(mut stats) = self.session_stats.lock() {
                let now_ms = Utc::now().timestamp_millis();
                let _ = stats.record_assistant_message(
                    stats_turn,
                    stats_step,
                    first_token_ms,
                    now_ms,
                    step_usage.output_tokens,
                );
                if let Ok(view) = stats.record_step_end(stats_turn, stats_step, now_ms) {
                    let _ = self.agent_eq_tx.send(AgentEvent::SessionStatsUpdated {
                        session_id: self.cfg.session_id.clone(),
                        turn_id: turn_id.to_string(),
                        stats: view,
                    });
                }
            }
            if let Some(weather) = ported_engines::append_token_weather_reading(
                &mut self.token_weather_history,
                context_used,
                self.cfg.context_window,
            ) {
                let _ = self.agent_eq_tx.send(AgentEvent::TokenWeatherUpdated {
                    session_id: self.cfg.session_id.clone(),
                    turn_id: turn_id.to_string(),
                    icon: weather.icon,
                    word: weather.word,
                    color: weather.color,
                    percent: weather.percent,
                    tokens: weather.tokens,
                    window: weather.window,
                    sparkline: weather.sparkline,
                    trend: weather.trend,
                    headline: weather.headline,
                });
            }

            if tool_calls.is_empty() && finish_reason != FinishReason::ToolUse {
                self.emitter.emit(
                    turn_id,
                    "assistant_delta",
                    session_event::Detail::AssistantDelta(AssistantDelta {
                        text_chunk: String::new(),
                        reasoning_chunk: String::new(),
                        is_final: true,
                    }),
                );
                emitted_final_delta = true;
                break;
            }

            // Execute requested tools (running contiguous `concurrency_safe == true` read-only
            // batches concurrently via `join_all`, capped at `DEFAULT_MAX_PARALLEL_TOOLS`, while
            // keeping mutating tools strictly sequential in deterministic checkpoint/approval order).
            let batch_outputs = self
                .dispatcher
                .execute_tool_batch(
                    turn_id,
                    tool_calls,
                    DEFAULT_MAX_PARALLEL_TOOLS,
                    cancel.clone(),
                )
                .await;
            // Sync active mode in case `enter_plan_mode` / `exit_plan_mode` transitioned it during the batch
            if self.active_mode != self.dispatcher.active_mode {
                self.active_mode = self.dispatcher.active_mode.clone();
            }
            let mut tool_result_blocks = Vec::with_capacity(batch_outputs.len());
            let mut saved_by_spill_total = 0u64;

            for (cid, out) in batch_outputs {
                saved_by_spill_total = saved_by_spill_total.saturating_add(out.tokens_saved);
                tool_result_blocks.push(CanonicalContentBlock::ToolResult {
                    tool_use_id: cid,
                    content: out.content,
                    is_error: out.is_error,
                });
                tool_result_blocks.extend(out.extra_blocks);
            }

            if saved_by_spill_total > 0 {
                self.session_saved_tokens = self
                    .session_saved_tokens
                    .saturating_add(saved_by_spill_total);
                let _ = self.emitter.storage.add_session_tokens(
                    &self.cfg.session_id,
                    0,
                    0,
                    0,
                    saved_by_spill_total,
                );
            }

            self.history.push(CanonicalMessage {
                role: CanonicalRole::User,
                blocks: tool_result_blocks,
            });
            self.emitter.emit_state(turn_id, SessionState::Streaming);
        }

        if !emitted_final_delta {
            self.emitter.emit(
                turn_id,
                "assistant_delta",
                session_event::Detail::AssistantDelta(AssistantDelta {
                    text_chunk: String::new(),
                    reasoning_chunk: String::new(),
                    is_final: true,
                }),
            );
        }

        // Feed TokenEconomizer LoopGuard adaptive p90 envelope tracker ONLY on verified/non-error
        // turn completion and reset `whole`/`nudges_done` cleanly for the next prompt turn.
        let _ = self.dispatcher.record_turn_envelope();
        self.dispatcher.persist_economizer_state();
        let _ = self.agent_eq_tx.send(AgentEvent::EconomizerUpdated {
            session_id: self.cfg.session_id.clone(),
            effective_tokens: self.session_effective_tokens,
            saved_tokens: self.session_saved_tokens,
            active_microskills: self.dispatcher.active_microskills_count(),
            pruned_tools: self.dispatcher.tool_prune.applied_pruned.len(),
        });

        // Evaluate PostTurn lifecycle hooks
        let post_turn_ctx = HookContext {
            event: HookEvent::PostTurn,
            session_id: self.cfg.session_id.clone(),
            turn_id: turn_id.to_string(),
            agent_mode: self.active_mode.clone(),
            tool_name: None,
            tool_args: None,
            tool_output: None,
            prompt_text: Some(effective_prompt.clone()),
            is_error: false,
        };
        let _ = self
            .dispatcher
            .evaluate_user_command_hooks(
                HookEvent::PostTurn,
                None,
                None,
                None,
                Some(&effective_prompt),
                false,
                CancellationToken::new(),
            )
            .await;
        let _ = self
            .dispatcher
            .plugins
            .evaluate(&post_turn_ctx, self.dispatcher.sel.as_ref());

        // Finalize DeepSeek Replay Theater for this turn and notify subscribers if edits occurred
        self.dispatcher
            .replay_events
            .push(json!({ "type": "turn.complete" }));
        let replay_snap =
            ported_engines::compute_replay_theater_snapshot(&self.dispatcher.replay_events);
        if replay_snap.total_steps > 0 {
            let _ = self.agent_eq_tx.send(AgentEvent::ReplayTheaterUpdated {
                turn_id: turn_id.to_string(),
                step_index: replay_snap.step_index,
                total_steps: replay_snap.total_steps,
                open: replay_snap.open,
                current_file: replay_snap.current_file,
                diff_lines: replay_snap.diff_lines,
                hint: replay_snap.hint,
            });
        }

        // Observe clean turn completion in `auto_resume` marker state machine
        if let Ok(obs) = ac_ported_deepseek::auto_resume::observe_session_event(
            Some("main".to_string()),
            self.auto_resume_marker.clone(),
            None,
            json!({ "type": "turn/end", "data": { "reason": { "kind": "completed" } } }),
            None,
        ) {
            if obs.get("markerAction").and_then(Value::as_str) == Some("delete") {
                self.auto_resume_marker = None;
            }
        }

        // Record rewind timeline point and finalize shadow checkpoint for this turn
        self.rewind_items.push(ported_engines::RewindItem {
            id: turn_id.to_string(),
            compact_boundary_id: None,
        });
        if let Some(cp_id) = self.dispatcher.finalize_turn_checkpoint(turn_id) {
            let changed_files: Vec<String> = self
                .dispatcher
                .checkpoint_store
                .diff_against_workspace(&cp_id, &self.cfg.workspace_root)
                .map(|r| r.files.into_iter().map(|f| f.relative_path).collect())
                .unwrap_or_default();
            self.dispatcher.record_revert_entry(
                format!("asst-{turn_id}"),
                "assistant",
                Some(cp_id.clone()),
                changed_files,
            );
            self.checkpoint_history_cuts.insert(
                cp_id.clone(),
                (
                    turn_id.to_string(),
                    history_len_before_turn,
                    prompt_marks_len_before_turn,
                ),
            );
            self.last_checkpoint_id = Some(cp_id);
        }
        if manages_cancel {
            self.emitter.emit_state(turn_id, SessionState::Idle);
            self.set_active_cancel(None);
        }

        Ok(turn_tokens_total)
    }

    /// Expands canonical ZCode mentions (`[$skill](...)`, `[@plugin](plugin://...)`,
    /// `[file](./...)`, `[#session](#sess_...)`, `$skill`) plus `@git`, `@errors`, `@repo`,
    /// `@session:<id>`, and `@relative/file/path[#L10-L20]` safely within the workspace jail.
    async fn resolve_context_mentions(&self, prompt_text: &str) -> String {
        let mut sections = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let extra_skill_dirs = self.all_skill_dirs();

        // 0. Resolve canonical ZCode mentions: skills, plugins, files, and linked sessions.
        let mut canonical_session_ids: Vec<String> = Vec::new();
        let mut canonical_file_paths: Vec<String> = Vec::new();
        let mut skill_sections_added = 0usize;
        for mention in extract_canonical_prompt_mentions(prompt_text) {
            match mention {
                CanonicalPromptMention::Skill { name, .. } => {
                    let key = name.trim().to_ascii_lowercase();
                    if key.is_empty()
                        || skill_sections_added >= 4
                        || self.cfg.disabled_skills.contains(&key)
                        || !seen.insert(format!("skill:{key}"))
                    {
                        continue;
                    }
                    if let Ok(content) = load_skill_content_with_extra_dirs(
                        &self.cfg.workspace_root,
                        &name,
                        &extra_skill_dirs,
                    ) {
                        sections.push(content);
                        skill_sections_added += 1;
                    }
                }
                CanonicalPromptMention::Plugin { plugin_id, .. } => {
                    let base_id = plugin_id.split('@').next().unwrap_or(&plugin_id).trim();
                    let mut candidate_skills: Vec<String> = Vec::new();
                    if let Some(plugin) = self
                        .dispatcher
                        .plugins
                        .find_plugin(&plugin_id)
                        .or_else(|| self.dispatcher.plugins.find_plugin(base_id))
                    {
                        if plugin.enabled {
                            if let Some(builtin) = find_builtin_plugin(&plugin.id) {
                                candidate_skills.push(builtin.primary_skill.to_string());
                            }
                            for bundled in &plugin.bundled_skills {
                                if !candidate_skills
                                    .iter()
                                    .any(|s| s.eq_ignore_ascii_case(bundled))
                                {
                                    candidate_skills.push(bundled.clone());
                                }
                            }
                        }
                    } else if let Some(builtin) = find_builtin_plugin(base_id) {
                        candidate_skills.push(builtin.primary_skill.to_string());
                    }
                    for skill_name in candidate_skills.into_iter().take(3) {
                        let key = skill_name.trim().to_ascii_lowercase();
                        if key.is_empty()
                            || skill_sections_added >= 4
                            || self.cfg.disabled_skills.contains(&key)
                            || !seen.insert(format!("skill:{key}"))
                        {
                            continue;
                        }
                        if let Ok(content) = load_skill_content_with_extra_dirs(
                            &self.cfg.workspace_root,
                            &skill_name,
                            &extra_skill_dirs,
                        ) {
                            sections.push(content);
                            skill_sections_added += 1;
                        }
                    }
                }
                CanonicalPromptMention::Session { session_id, .. } => {
                    canonical_session_ids.push(session_id);
                }
                CanonicalPromptMention::File { path, .. } => {
                    canonical_file_paths.push(path);
                }
            }
        }

        // 1. Resolve `@session:<id>` / `ses_...` / `[#title](#sess_...)` mentions
        let mut all_session_ids = ported_engines::extract_session_mentions(prompt_text);
        all_session_ids.extend(canonical_session_ids);
        for sid in all_session_ids {
            if sections.len() >= 10 || !seen.insert(format!("session:{sid}")) {
                continue;
            }
            if let Ok(Some(sess)) = self.emitter.storage.get_session(&sid) {
                let events = self.emitter.storage.replay_events(&sid, 0).unwrap_or_default();
                let mut transcript_lines = Vec::new();
                for ev in events.iter().rev().take(20).rev() {
                    if let Ok(decoded) = SessionEvent::decode(ev.payload_proto.as_slice()) {
                        match decoded.detail {
                            Some(session_event::Detail::UserPrompt(u))
                                if !u.text.trim().is_empty() =>
                            {
                                transcript_lines.push(format!("User: {}", u.text.trim()));
                            }
                            Some(session_event::Detail::AssistantDelta(a))
                                if !a.text_chunk.trim().is_empty() =>
                            {
                                transcript_lines
                                    .push(format!("Assistant: {}", a.text_chunk.trim()));
                            }
                            _ => {}
                        }
                    }
                }
                let body: String = transcript_lines.join("\n").chars().take(4000).collect();
                let safe_body =
                    neutralize_prompt_injection_markers(&redact_secrets(&body));
                sections.push(format!(
                    "<mentioned_session id=\"{sid}\" title=\"{}\">\n{}\n</mentioned_session>",
                    redact_secrets(&sess.title),
                    if safe_body.is_empty() {
                        "(no transcript events)".to_string()
                    } else {
                        safe_body
                    }
                ));
            }
        }

        // 1b. Resolve canonical `[label](./relative/path)` file mentions safely within workspace jail
        for rel_path in canonical_file_paths {
            let trimmed = rel_path.trim().trim_start_matches("./");
            if trimmed.is_empty() || sections.len() >= 10 || !seen.insert(format!("file:{trimmed}"))
            {
                continue;
            }
            if let Ok(canonical) = self
                .dispatcher
                .jail
                .resolve_in_workspace(std::path::Path::new(trimmed))
            {
                if canonical.is_file() {
                    if let Ok(slice) = self.dispatcher.backend.read_file(&canonical, None).await {
                        let clipped: String = slice.content.chars().take(8000).collect();
                        sections.push(format!(
                            "<mentioned_file path=\"{trimmed}\" lines=\"{}\">\n{}\n</mentioned_file>",
                            slice.total_lines,
                            ac_sandbox::redact_secrets(&clipped)
                        ));
                    }
                }
            }
        }

        // 2. Resolve `@git`, `@errors`, `@repo`, and `@file[#L10-L20]` via `ac_ported_opencode::path`
        for raw_token in prompt_text.split_whitespace() {
            let Some(after_at) = raw_token.strip_prefix('@') else {
                continue;
            };
            if after_at.starts_with("session:") {
                continue;
            }
            let cleaned = after_at.trim_end_matches(|c: char| {
                matches!(c, ',' | ';' | ':' | ')' | ']' | '}' | '!' | '?')
            });
            if cleaned.is_empty() || !seen.insert(cleaned.to_string()) || sections.len() >= 10 {
                continue;
            }
            match cleaned {
                "git" => {
                    let mut git_buf = String::new();
                    if let Ok(st) =
                        git_status(self.dispatcher.backend.as_ref(), &self.cfg.workspace_root).await
                    {
                        if st.is_git_repo {
                            git_buf.push_str(&format!("branch: {}\n", st.branch));
                            for c in st.changes.iter().take(40) {
                                git_buf.push_str(&format!(
                                    "{}{} {}\n",
                                    c.index_status, c.worktree_status, c.relative_path
                                ));
                            }
                        }
                    }
                    if let Ok(diff) = git_diff(
                        self.dispatcher.backend.as_ref(),
                        &self.cfg.workspace_root,
                        None,
                        false,
                    )
                    .await
                    {
                        if !diff.trim().is_empty() {
                            let clipped: String = diff.chars().take(6000).collect();
                            git_buf.push_str("\nDiff:\n");
                            git_buf.push_str(&clipped);
                        }
                    }
                    if !git_buf.is_empty() {
                        sections.push(format!(
                            "<mentioned_context kind=\"git\">\n{}\n</mentioned_context>",
                            ac_sandbox::redact_secrets(&git_buf)
                        ));
                    }
                }
                "errors" => {
                    let logs = self
                        .dispatcher
                        .preview_store
                        .recent(&self.cfg.workspace_id, 25);
                    if !logs.is_empty() {
                        let body = logs
                            .into_iter()
                            .map(|l| {
                                format!(
                                    "[{}] {}:{} — {}",
                                    l.level, l.source_url, l.line_number, l.message
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("\n");
                        sections.push(format!(
                            "<mentioned_context kind=\"preview_errors\">\n{}\n</mentioned_context>",
                            ac_sandbox::redact_secrets(&body)
                        ));
                    }
                }
                "repo" => {
                    let map = self.dispatcher.workspace_repo_map(1500, 60).await;
                    if !map.rendered.is_empty() {
                        sections.push(map.rendered);
                    }
                }
                rel_spec => {
                    let (parsed_path, line_sel) =
                        ported_engines::parse_file_mention_line_range(rel_spec);
                    let path_candidate = if parsed_path.is_empty() {
                        rel_spec
                    } else {
                        parsed_path.as_str()
                    };
                    if let Ok(canonical) = self
                        .dispatcher
                        .jail
                        .resolve_in_workspace(std::path::Path::new(path_candidate))
                    {
                        if canonical.is_file() {
                            let range = line_sel.map(|(start, end)| LineRange {
                                start_line: start,
                                limit_lines: end.saturating_sub(start).saturating_add(1).clamp(1, 500),
                            });
                            if let Ok(slice) =
                                self.dispatcher.backend.read_file(&canonical, range).await
                            {
                                let clipped: String = slice.content.chars().take(8000).collect();
                                let range_attr = line_sel
                                    .map(|(s, e)| format!(" range=\"L{s}-L{e}\""))
                                    .unwrap_or_default();
                                sections.push(format!(
                                    "<mentioned_file path=\"{path_candidate}\"{range_attr} lines=\"{}\">\n{}\n</mentioned_file>",
                                    slice.total_lines,
                                    ac_sandbox::redact_secrets(&clipped)
                                ));
                            }
                        }
                    }
                }
            }
        }

        sections.join("\n\n")
    }
}

struct SessionWorkflowExecutor<'a> {
    actor: &'a mut SessionActor,
    turn_id: String,
}

#[async_trait::async_trait]
impl WorkflowStageExecutor for SessionWorkflowExecutor<'_> {
    async fn execute_stage(
        &mut self,
        stage: &WorkflowStage,
        composed_prompt: &str,
        stage_index: usize,
        _total_stages: usize,
        cancel: CancellationToken,
    ) -> Result<StageExecutionOutput, String> {
        self.actor.apply_mode(stage.role.session_mode_str());
        self.actor.cfg.max_tool_steps = stage.budget_turns.max(1) as usize;

        let hist_start = self.actor.history.len();
        let stage_turn_id = format!("{}-wf{}-{}", self.turn_id, stage_index + 1, stage.id);
        let tokens_used = self
            .actor
            .execute_agent_turn_with_cancel(&stage_turn_id, composed_prompt, &[], Some(cancel))
            .await?;

        let mut summary_parts = Vec::new();
        for msg in self.actor.history.iter().skip(hist_start) {
            if msg.role == CanonicalRole::Assistant {
                for blk in &msg.blocks {
                    if let CanonicalContentBlock::Text(t) = blk {
                        let trimmed = t.trim();
                        if !trimmed.is_empty() {
                            summary_parts.push(trimmed.to_string());
                        }
                    }
                }
            }
        }

        Ok(StageExecutionOutput {
            summary: summary_parts.join("\n\n"),
            tokens_used,
        })
    }

    fn on_progress(&mut self, state: &WorkflowRunState, markdown_update: &str) {
        if let Ok(mut guard) = self.actor.workflow_state.lock() {
            *guard = Some(state.clone());
        }
        if !markdown_update.is_empty() {
            self.actor.emitter.emit(
                &self.turn_id,
                "assistant_delta",
                session_event::Detail::AssistantDelta(AssistantDelta {
                    text_chunk: markdown_update.to_string(),
                    reasoning_chunk: String::new(),
                    is_final: false,
                }),
            );
        }
    }
}
