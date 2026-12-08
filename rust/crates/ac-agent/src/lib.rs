//! AndroidCode Agent Harness: SQ/EQ `SessionActor`, durable inbox (`steer`/`queue`/`cancel`),
//! `ToolCallRecovery`, 2-phase KV-cache-preserving compaction, `SKILL.md` discovery & activation,
//! Plugin & Lifecycle Hook Engine, slash commands, ZCode Goal Mode, multi-role & custom Subagents,
//! live MCP discovery/execution/diagnostics, KiroCrew Memory Store, and Prompt Optimizer.

pub mod commands;
pub mod compaction;
pub mod goal;
pub mod memory;
pub mod optimizer;
pub mod plugins;
pub mod ported_engines;
pub mod project_rules;
pub mod recovery;
pub mod skills;
pub mod subagents;
pub mod tools_dispatch;

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use ac_backend::ExecutionBackend;
use ac_mcp::McpClientManager;
use ac_ported_economizer::pricing::{cache_saved_tokens, effective_tokens, TokenUsageBreakdown};
use ac_ported_economizer::{SpiralState, TurnGuard};
use ac_ported_zcode::ZCodeApiType;
use ac_protocol::v1::{
    session_event, ApprovalDecision, AssistantDelta, CompactionOccurred, PromptAttachment,
    SessionErrorEvent, SessionEvent, SessionState, TokenUsageUpdated, UserPromptRecorded,
};
use ac_providers::{
    AuthStrategy, CanonicalContentBlock, CanonicalMessage, CanonicalRole, FinishReason,
    ProviderError, ProviderRequest, ProviderRouter, ProviderStreamItem,
};
use ac_sandbox::{ApprovalPolicy, SecurityEventLog};
use ac_storage::Storage;
use ac_tools::{build_repo_map, git_diff, git_status, CheckpointStore, PreviewFeedbackStore};
use base64::Engine;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, mpsc, Notify};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

pub use commands::{
    expand_command_template, parse_slash_command, SlashCommandAction, SlashCommandMeta,
    SlashCommandRegistry, BUILTIN_COMMANDS,
};
pub use compaction::{
    classify_conversation_usage, compact_history, compact_history_with_instructions,
    compute_reserve_tokens, compute_scaled_reserve_tokens, estimate_conversation_tokens,
    estimate_message_tokens, find_recent_tail_split, format_context_usage_hud,
    is_safe_split_boundary, needs_compaction, phase1_prune_tool_results, verify_alternating_roles,
    verify_tool_pairs_intact, zcode_auto_compact_decision, AutoCompactDecision,
    AutoCompactPolicyConfig, AutoCompactReason, CompactionConfig, CompactionOutcome, Phase1Outcome,
    KEEP_TOKENS, MAX_CONSECUTIVE_AUTOCOMPACT_FAILURES, RESERVE_MIN, RESERVE_SHARE, SHRINK_STEPS,
};
pub use goal::{
    run_goal_loop, run_verification_commands, GoalConfig, GoalFinalStatus, GoalOutcome,
    DEFAULT_GOAL_MAX_ITERATIONS, DEFAULT_GOAL_TOKEN_BUDGET,
};
pub use memory::{
    jaccard_similarity, MemoryItem, MemoryStore, MemoryTier, UpsertOutcome,
    JACCARD_DEDUP_THRESHOLD, MAX_MEMORY_ENTRIES,
};
pub use optimizer::{
    apply_optimized_candidate, build_optimizer_instruction, count_words, extract_protected_tokens,
    max_output_words, optimize_prompt_local, verify_protected_tokens_preserved, OptimizedPrompt,
    MAX_OPTIMIZED_WORDS,
};
pub use plugins::{
    tool_pattern_matches_with_mode, HookAction, HookAuditEntry, HookContext, HookEvalOutcome,
    HookEvent, HookMatcher, HookMatcherGroup, HookMatcherMode, HookRule, PluginHookEngine,
    PluginManifest, PluginSource, WorkspaceHookBundleSnapshot, WorkspaceHookDefinition,
    WorkspaceHookScriptState, WorkspaceHooksConfig,
};
pub use project_rules::{load_project_rules, render_project_rules_block, LoadedRuleFile};
pub use recovery::{
    InterruptedToolStatus, RecoveryReport, ToolCallRecovery, MARKER_TOOL_NOT_STARTED,
    MARKER_TOOL_OUTCOME_UNKNOWN,
};
pub use skills::{
    load_skill_content, load_skill_content_with_extra_dirs, parse_skill_frontmatter,
    render_available_skills_xml, render_skills_list_report, scan_skills,
    scan_skills_with_extra_dirs, DiscoveredSkill, ParsedFrontmatter, MAX_DEPTH as SKILLS_MAX_DEPTH,
};
pub use subagents::{
    builtin_subagent_profiles, discover_subagent_profiles, explore_tool_schemas,
    parse_custom_agent_markdown, resolve_subagent_profile, tool_schemas_for_profile,
    ExploreOutcome, ExploreSubagent, ExploreSubagentConfig, SubagentOutcome, SubagentProfile,
    SubagentRequest, SubagentRunner, CODE_ALLOWED_TOOLS, DEFAULT_EXPLORE_MAX_STEPS,
    EXPLORE_ALLOWED_TOOLS, MAX_SUBAGENT_DEPTH, PLAN_ALLOWED_TOOLS, REVIEW_ALLOWED_TOOLS,
};
pub use tools_dispatch::{
    ApprovalBroker, EventEmitter, PreviewScreenshotRequester, PreviewScreenshotResult,
    RepeatToolTracker, TodoItem, ToolDispatcher, ToolExecutionOutput,
    REPEAT_TOOL_REMINDER_THRESHOLDS,
};

pub const DEFAULT_MAX_TOOL_STEPS: usize = 24;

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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboxItem {
    pub id: String,
    pub text: String,
    pub model_override: Option<String>,
    pub agent_mode: String,
    pub mode: InboxMode,
    #[serde(skip)]
    pub attachments: Vec<PromptAttachment>,
    pub created_at_ms: i64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct DurableInboxDisk {
    steer: VecDeque<InboxItem>,
    queue: VecDeque<InboxItem>,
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
                let _ = std::fs::write(p, bytes);
            }
        }
    }

    pub fn push(&self, item: InboxItem) {
        if let Ok(mut guard) = self.inner.lock() {
            match item.mode {
                InboxMode::Steer => guard.steer.push_back(item),
                InboxMode::Queue => guard.queue.push_back(item),
                InboxMode::Cancel => {
                    guard.steer.clear();
                    guard.queue.clear();
                }
            }
            self.persist_locked(&guard);
        }
        self.notify.notify_waiters();
    }

    pub fn drain_steers(&self) -> Vec<InboxItem> {
        let mut out = Vec::new();
        if let Ok(mut guard) = self.inner.lock() {
            while let Some(it) = guard.steer.pop_front() {
                out.push(it);
            }
            if !out.is_empty() {
                self.persist_locked(&guard);
            }
        }
        out
    }

    pub fn pop_next(&self) -> Option<InboxItem> {
        if let Ok(mut guard) = self.inner.lock() {
            let item = guard.steer.pop_front().or_else(|| guard.queue.pop_front());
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
            self.persist_locked(&guard);
        }
    }

    pub fn pending_len(&self) -> usize {
        self.inner
            .lock()
            .map(|g| g.steer.len() + g.queue.len())
            .unwrap_or(0)
    }

    pub fn notified(&self) -> tokio::sync::futures::Notified<'_> {
        self.notify.notified()
    }
}

#[derive(Debug, Clone)]
pub enum SubmissionOp {
    SubmitPrompt {
        text: String,
        model_override: Option<String>,
        agent_mode: String,
        attachments: Vec<PromptAttachment>,
        delivery: InboxMode,
    },
    CancelTurn,
    Compact {
        force: bool,
    },
    StartGoal(GoalConfig),
    RunExplore {
        query: String,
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
}

impl SessionConfig {
    pub fn default_system_prompt() -> String {
        "You are AndroidCode, an on-device mobile AI coding agent. Use the provided tools \
         precisely inside the workspace, prefer targeted apply_patch edits, keep responses concise, \
         and verify changes before concluding."
            .to_string()
    }
}

#[derive(Clone)]
pub struct SessionHandle {
    session_id: String,
    sq_tx: mpsc::Sender<SubmissionOp>,
    eq_tx: broadcast::Sender<SessionEvent>,
    inbox: DurableInbox,
    approval_broker: ApprovalBroker,
    active_cancel: Arc<Mutex<Option<CancellationToken>>>,
}

impl SessionHandle {
    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub fn subscribe(&self) -> broadcast::Receiver<SessionEvent> {
        self.eq_tx.subscribe()
    }

    pub fn approval_broker(&self) -> &ApprovalBroker {
        &self.approval_broker
    }

    pub fn inbox(&self) -> &DurableInbox {
        &self.inbox
    }

    pub async fn submit_prompt(
        &self,
        text: String,
        model_override: Option<String>,
        agent_mode: String,
        attachments: Vec<PromptAttachment>,
        delivery: InboxMode,
    ) -> Result<(), String> {
        if delivery == InboxMode::Cancel {
            return self.cancel_turn().await;
        }
        self.inbox.push(InboxItem {
            id: Uuid::now_v7().to_string(),
            text,
            model_override,
            agent_mode,
            mode: delivery,
            attachments,
            created_at_ms: Utc::now().timestamp_millis(),
        });
        Ok(())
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
        self.sq_tx
            .send(SubmissionOp::StartGoal(cfg))
            .await
            .map_err(|e| format!("send goal op: {e}"))
    }

    pub async fn run_explore(&self, query: String) -> Result<(), String> {
        self.sq_tx
            .send(SubmissionOp::RunExplore { query })
            .await
            .map_err(|e| format!("send explore op: {e}"))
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
    sq_rx: mpsc::Receiver<SubmissionOp>,
    inbox: DurableInbox,
    active_cancel: Arc<Mutex<Option<CancellationToken>>>,
    emitter: EventEmitter,
    llm: Arc<dyn LlmClient>,
    dispatcher: ToolDispatcher,
    commands: SlashCommandRegistry,
    history: Vec<CanonicalMessage>,
    active_skills: BTreeMap<String, String>,
    active_mode: String,
    prompts_in_session: u32,
    consecutive_compact_failures: u64,
}

impl SessionActor {
    pub fn spawn_with_screenshot(
        cfg: SessionConfig,
        deps: SessionActorDeps,
        screenshot_requester: Option<Arc<dyn PreviewScreenshotRequester>>,
    ) -> Result<(SessionHandle, RecoveryReport), String> {
        let recovery = ToolCallRecovery::recover_storage_session(&deps.storage, &cfg.session_id)?;

        let (sq_tx, sq_rx) = mpsc::channel(64);
        let (eq_tx, _) = broadcast::channel(512);
        let inbox_path = cfg
            .workspace_root
            .join(".androidcode")
            .join(format!("inbox-{}.json", cfg.session_id));
        let inbox = DurableInbox::new(Some(inbox_path));
        let active_cancel = Arc::new(Mutex::new(None));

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
        .with_subagent_runtime(Arc::clone(&deps.llm), subagent_cfg);

        let handle = SessionHandle {
            session_id: cfg.session_id.clone(),
            sq_tx,
            eq_tx,
            inbox: inbox.clone(),
            approval_broker: deps.approval_broker,
            active_cancel: Arc::clone(&active_cancel),
        };

        let actor = Self {
            cfg,
            sq_rx,
            inbox,
            active_cancel,
            emitter,
            llm: deps.llm,
            dispatcher,
            commands: SlashCommandRegistry::new(),
            history: Vec::new(),
            active_skills: BTreeMap::new(),
            active_mode: "build".to_string(),
            prompts_in_session: 0,
            consecutive_compact_failures: 0,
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
                                created_at_ms: Utc::now().timestamp_millis(),
                            })
                            .await;
                        }
                        Some(SubmissionOp::CancelTurn) => {
                            self.inbox.clear();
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
                        Some(SubmissionOp::RunExplore { query }) => {
                            let turn_id = Uuid::now_v7().to_string();
                            self.handle_explore(&turn_id, &query).await;
                        }
                        Some(SubmissionOp::Shutdown) | None => {
                            self.fold_session_economizer();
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

    fn fold_session_economizer(&mut self) {
        let catalog: Vec<String> = ac_tools::builtin_tool_definitions()
            .into_iter()
            .map(|t| t.name)
            .collect();
        self.dispatcher.tool_prune.fold_session(
            &catalog,
            &self.dispatcher.used_tools_in_session,
            self.prompts_in_session.max(1),
            Utc::now().timestamp(),
            &self.dispatcher.tool_prune_cfg,
        );
        self.dispatcher.persist_economizer_state();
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

        let repo_map = build_repo_map(&self.cfg.workspace_root, 700, 32);
        if !repo_map.rendered.is_empty() {
            parts.push(repo_map.rendered);
        }

        let plugin_skill_dirs = self.dispatcher.plugins.plugin_skill_dirs();
        let skills = scan_skills_with_extra_dirs(&self.cfg.workspace_root, &plugin_skill_dirs);
        let skills_xml = render_available_skills_xml(&skills);
        if !skills_xml.is_empty() {
            parts.push(skills_xml);
        }

        let (env_block, _) = self.dispatcher.env_distiller.render_block();
        if !env_block.is_empty() {
            parts.push(env_block);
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

    async fn handle_inbox_item(&mut self, item: InboxItem) {
        let turn_id = Uuid::now_v7().to_string();
        if let Some(ref model) = item.model_override {
            if !model.trim().is_empty() {
                self.cfg.model = model.trim().to_string();
                self.dispatcher.update_subagent_model(&self.cfg.model);
            }
        }
        if !item.agent_mode.trim().is_empty() {
            self.apply_mode(&item.agent_mode);
        }

        self.emitter.emit(
            &turn_id,
            "user_prompt",
            session_event::Detail::UserPrompt(UserPromptRecorded {
                text: item.text.clone(),
                agent_mode: self.active_mode.clone(),
            }),
        );

        // Handle built-in and custom slash commands
        if let Some(action) = self.commands.resolve(&self.cfg.workspace_root, &item.text) {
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
                    self.cfg.reasoning_effort = Some(effort.clone());
                    self.emit_final_assistant_text(
                        &turn_id,
                        &format!("Set reasoning effort to '{effort}'."),
                    );
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::NewSession => {
                    self.history.clear();
                    self.active_skills.clear();
                    self.dispatcher.activated_skills.clear();
                    self.dispatcher.repeat_tracker.reset();
                    self.dispatcher.turn_guard = TurnGuard::new(2);
                    self.consecutive_compact_failures = 0;
                    self.emit_final_assistant_text(&turn_id, "Cleared active conversation context.");
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::Rewind { checkpoint_id } => {
                    if let Some(cp_id) = checkpoint_id {
                        match self
                            .dispatcher
                            .checkpoint_store
                            .rollback(&cp_id, &self.cfg.workspace_root)
                        {
                            Ok(n) => {
                                let _ = self
                                    .emitter
                                    .storage
                                    .update_checkpoint_status(&cp_id, "rolled_back");
                                self.emit_final_assistant_text(
                                    &turn_id,
                                    &format!("Rolled back checkpoint {cp_id} ({n} files restored)."),
                                );
                            }
                            Err(e) => {
                                self.emit_final_assistant_text(
                                    &turn_id,
                                    &format!("Rollback failed for {cp_id}: {e}"),
                                );
                            }
                        }
                    } else {
                        self.emit_final_assistant_text(
                            &turn_id,
                            "Usage: /rewind <checkpoint_id>",
                        );
                    }
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::ListSkills => {
                    let active = self.active_skill_names();
                    let report = render_skills_list_report(&self.cfg.workspace_root, &active);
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
                SlashCommandAction::ListHooks => {
                    self.dispatcher.plugins.reload();
                    let report = self.dispatcher.plugins.format_hooks_report();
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
                        let role = match m.role {
                            CanonicalRole::User => "User",
                            CanonicalRole::Assistant => "Assistant",
                            CanonicalRole::System => "System",
                        };
                        md.push_str(&format!("## {role}\n\n"));
                        for b in &m.blocks {
                            if let CanonicalContentBlock::Text(t) = b {
                                md.push_str(t);
                                md.push_str("\n\n");
                            }
                        }
                    }
                    self.emit_final_assistant_text(&turn_id, &md);
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::SetPermission { mode } => {
                    match mode.as_str() {
                        "ask" => {
                            self.dispatcher.policy.read_only_mode = false;
                            self.dispatcher.policy.session_auto_approve_shell = false;
                            let _ = self
                                .emitter
                                .storage
                                .set_session_auto_approve(&self.cfg.session_id, false);
                        }
                        "session" => {
                            self.dispatcher.policy.read_only_mode = false;
                            self.dispatcher.policy.session_auto_approve_shell = true;
                            let _ = self
                                .emitter
                                .storage
                                .set_session_auto_approve(&self.cfg.session_id, true);
                        }
                        "readonly" => {
                            self.dispatcher.policy.read_only_mode = true;
                        }
                        _ => {}
                    }
                    self.emit_final_assistant_text(
                        &turn_id,
                        &format!("Updated permission policy to '{mode}'."),
                    );
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
                    return;
                }
                SlashCommandAction::SideQuestion { question } => {
                    let _ = self.run_ephemeral_side_question(&turn_id, &question).await;
                    self.emitter.emit_state(&turn_id, SessionState::Idle);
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
        self.dispatcher.policy.read_only_mode = matches!(m.as_str(), "plan" | "explore" | "ask");
    }

    fn emit_final_assistant_text(&self, turn_id: &str, text: &str) {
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

    async fn run_ephemeral_side_question(&self, turn_id: &str, question: &str) -> Result<(), String> {
        let cancel = CancellationToken::new();
        self.set_active_cancel(Some(cancel.clone()));
        self.emitter.emit_state(turn_id, SessionState::Streaming);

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
            session_id: Some(self.cfg.session_id.clone()),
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
        while let Some(res) = rx.recv().await {
            match res {
                Ok(ProviderStreamItem::TextDelta(t)) => {
                    self.emitter.emit(
                        turn_id,
                        "assistant_delta",
                        session_event::Detail::AssistantDelta(AssistantDelta {
                            text_chunk: t,
                            reasoning_chunk: String::new(),
                            is_final: false,
                        }),
                    );
                }
                Ok(ProviderStreamItem::Done { .. }) => {
                    self.emit_final_assistant_text(turn_id, "");
                    break;
                }
                Err(e) => {
                    self.set_active_cancel(None);
                    return Err(e.to_string());
                }
                _ => {}
            }
        }
        self.set_active_cancel(None);
        Ok(())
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
                emitter.emit(
                    &turn_id,
                    "goal_progress",
                    session_event::Detail::GoalProgress(ac_protocol::v1::GoalProgressEvent {
                        iteration: iter,
                        max_iterations: cfg.max_iterations,
                        status: "cancelled".into(),
                        verification_summary: last_verification,
                    }),
                );
                self.emitter.emit_state(&turn_id, SessionState::Cancelled);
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
                emitter.emit(
                    &turn_id,
                    "goal_progress",
                    session_event::Detail::GoalProgress(ac_protocol::v1::GoalProgressEvent {
                        iteration: iter,
                        max_iterations: cfg.max_iterations,
                        status: "cancelled".into(),
                        verification_summary: last_verification,
                    }),
                );
                self.emitter.emit_state(&turn_id, SessionState::Cancelled);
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
        let extra_instructions = if hook_out.injected_contexts.is_empty() {
            None
        } else {
            Some(hook_out.injected_contexts.join("\n"))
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
        let hud = format_context_usage_hud(&sys_prompt, &self.history, self.cfg.context_window);
        if outcome.compacted {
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
        self.prompts_in_session = self.prompts_in_session.saturating_add(1);
        self.dispatcher.begin_turn();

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
        for ctx_note in pre_prompt_out.injected_contexts {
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
            if att.kind == "image_jpeg" || att.kind == "image_png" {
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
                    }),
                );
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

            let mut rx = self.llm.spawn_stream(req, cancel.clone());
            let mut text_acc = String::new();
            let mut steer_filter = ported_engines::SteerAckStreamFilter::default();
            let mut reasoning_acc = String::new();
            let mut reasoning_sig: Option<String> = None;
            let mut tool_accum: BTreeMap<usize, (String, String, String)> = BTreeMap::new();
            let mut finish_reason = FinishReason::Stop;
            let mut step_usage = TokenUsageBreakdown::default();
            let mut retry_after_reactive_compact = false;

            while let Some(item_res) = rx.recv().await {
                match item_res {
                    Ok(ProviderStreamItem::TextDelta(t)) => {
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
                        self.dispatcher.finalize_turn_checkpoint(turn_id);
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
                        self.dispatcher.finalize_turn_checkpoint(turn_id);
                        let msg = err.to_string();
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

            // Token accounting via TokenEconomizer
            let eff = effective_tokens(step_usage, &self.cfg.model).round() as u64;
            let saved_cache = cache_saved_tokens(step_usage, &self.cfg.model);
            let input_total = step_usage
                .fresh_input_tokens
                .saturating_add(step_usage.cache_read_tokens)
                .saturating_add(step_usage.cache_write_tokens);
            turn_tokens_total =
                turn_tokens_total.saturating_add(eff.max(input_total + step_usage.output_tokens));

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

            // Execute requested tools sequentially (preserving deterministic checkpoint & approval order)
            let mut tool_result_blocks = Vec::with_capacity(tool_calls.len());
            let mut saved_by_spill_total = 0u64;

            for (cid, name, args) in tool_calls {
                let out = self
                    .dispatcher
                    .execute_tool(turn_id, &cid, &name, &args, cancel.clone())
                    .await;
                saved_by_spill_total = saved_by_spill_total.saturating_add(out.tokens_saved);
                tool_result_blocks.push(CanonicalContentBlock::ToolResult {
                    tool_use_id: cid,
                    content: out.content,
                    is_error: out.is_error,
                });
                tool_result_blocks.extend(out.extra_blocks);
            }

            if saved_by_spill_total > 0 {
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

        // Feed TokenEconomizer LoopGuard adaptive p90 envelope tracker on clean turn completion
        // and reset the per-task spiral window so unrelated future prompts don't accumulate false churn.
        if self.dispatcher.turn_guard.st.turns > 0 {
            let snap = self.dispatcher.turn_guard.st.snapshot();
            self.dispatcher
                .envelope_tracker
                .record_resolved(self.dispatcher.turn_guard.st.turns, snap);
            self.dispatcher.turn_guard.st = SpiralState::default();
        }
        self.dispatcher.persist_economizer_state();

        // Evaluate PostTurn lifecycle hooks
        let post_turn_ctx = HookContext {
            event: HookEvent::PostTurn,
            session_id: self.cfg.session_id.clone(),
            turn_id: turn_id.to_string(),
            agent_mode: self.active_mode.clone(),
            tool_name: None,
            tool_args: None,
            tool_output: None,
            prompt_text: Some(effective_prompt),
            is_error: false,
        };
        let _ = self
            .dispatcher
            .plugins
            .evaluate(&post_turn_ctx, self.dispatcher.sel.as_ref());

        // Finalize shadow checkpoint for this turn (if any mutating tool ran)
        self.dispatcher.finalize_turn_checkpoint(turn_id);
        if manages_cancel {
            self.emitter.emit_state(turn_id, SessionState::Idle);
            self.set_active_cancel(None);
        }

        Ok(turn_tokens_total)
    }

    /// Expands `@git`, `@errors`, `@repo`, and `@relative/file/path` context mentions safely
    /// within the workspace jail (redacting secrets and bounding injected context size).
    async fn resolve_context_mentions(&self, prompt_text: &str) -> String {
        let mut sections = Vec::new();
        let mut seen = std::collections::HashSet::new();

        for raw_token in prompt_text.split_whitespace() {
            let Some(after_at) = raw_token.strip_prefix('@') else {
                continue;
            };
            let cleaned = after_at.trim_end_matches(|c: char| {
                matches!(c, ',' | ';' | ':' | ')' | ']' | '}' | '!' | '?')
            });
            if cleaned.is_empty() || !seen.insert(cleaned.to_string()) || sections.len() >= 6 {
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
                    let map = build_repo_map(&self.cfg.workspace_root, 1500, 60);
                    if !map.rendered.is_empty() {
                        sections.push(map.rendered);
                    }
                }
                rel_path => {
                    if let Ok(canonical) = self
                        .dispatcher
                        .jail
                        .resolve_in_workspace(std::path::Path::new(rel_path))
                    {
                        if canonical.is_file() {
                            if let Ok(slice) =
                                self.dispatcher.backend.read_file(&canonical, None).await
                            {
                                let clipped: String = slice.content.chars().take(8000).collect();
                                sections.push(format!(
                                    "<mentioned_file path=\"{rel_path}\" lines=\"{}\">\n{}\n</mentioned_file>",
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
