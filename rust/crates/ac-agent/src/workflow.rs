#![forbid(unsafe_code)]
//! On-device Dynamic Workflow Engine (`/workflow`) for AndroidCode.
//!
//! Validates causal stage DAGs (cycle detection, unknown dependency rejection, stage & turn
//! budget bounds) and executes multi-stage workflows (`explore` -> `plan` -> `build` -> `review`)
//! in topological dependency order with pre-mutation checkpoints, deterministic verification
//! commands, failure propagation, cancellation, and Markdown progress reporting.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use ac_backend::ExecutionBackend;
use ac_sandbox::{neutralize_prompt_injection_markers, redact_secrets};
use ac_tools::CheckpointStore;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::goal::run_verification_commands;

pub const MAX_WORKFLOW_STAGES: usize = 12;
pub const DEFAULT_MAX_TOTAL_TURNS: u32 = 48;
pub const DEFAULT_STAGE_BUDGET_TURNS: u32 = 8;
const MAX_UPSTREAM_SUMMARY_CHARS: usize = 3_000;

fn default_workflow_id() -> String {
    format!("dwf-{}", Uuid::now_v7())
}

fn default_max_stages() -> usize {
    MAX_WORKFLOW_STAGES
}

fn default_max_total_turns() -> u32 {
    DEFAULT_MAX_TOTAL_TURNS
}

fn default_stage_budget_turns() -> u32 {
    DEFAULT_STAGE_BUDGET_TURNS
}

/// Execution role / permission mode for a single workflow stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowAgentRole {
    Explore,
    Plan,
    #[serde(alias = "code")]
    Build,
    Review,
}

impl WorkflowAgentRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Explore => "explore",
            Self::Plan => "plan",
            Self::Build => "build",
            Self::Review => "review",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "explore" => Ok(Self::Explore),
            "plan" => Ok(Self::Plan),
            "build" | "code" => Ok(Self::Build),
            "review" => Ok(Self::Review),
            other => Err(format!(
                "invalid workflow stage role '{other}' (expected explore|plan|build|review)"
            )),
        }
    }

    /// Returns true if this role is allowed to modify workspace files or run mutating tools.
    pub fn is_mutating(self) -> bool {
        matches!(self, Self::Build)
    }

    /// Maps the workflow stage role to the `SessionActor` mode string enforcing read-only vs build.
    pub fn session_mode_str(self) -> &'static str {
        match self {
            Self::Explore => "explore",
            Self::Plan | Self::Review => "plan",
            Self::Build => "build",
        }
    }
}

/// Declarative definition of one stage in a causal workflow DAG.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowStage {
    pub id: String,
    pub title: String,
    #[serde(alias = "agent_mode")]
    pub role: WorkflowAgentRole,
    pub prompt: String,
    #[serde(default)]
    pub depends_on: Vec<String>,
    #[serde(default)]
    pub verification_cmd: Option<String>,
    #[serde(default = "default_stage_budget_turns")]
    pub budget_turns: u32,
    #[serde(default)]
    pub continue_on_failure: bool,
}

impl WorkflowStage {
    pub fn agent_mode(&self) -> &'static str {
        self.role.as_str()
    }
}

/// Complete declarative specification of a dynamic workflow run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowSpec {
    #[serde(default = "default_workflow_id")]
    pub id: String,
    pub title: String,
    pub objective: String,
    pub stages: Vec<WorkflowStage>,
    #[serde(default = "default_max_stages")]
    pub max_stages: usize,
    #[serde(default = "default_max_total_turns")]
    pub max_total_turns: u32,
}

impl WorkflowSpec {
    /// Builds the canonical 4-stage Explore -> Plan -> Build -> Review workflow for `/workflow <task>`.
    pub fn default_for_task(task: &str) -> Self {
        let objective = task.trim().to_string();
        let short_title: String = objective.chars().take(72).collect();
        let title = if short_title.is_empty() {
            "Dynamic Workflow".to_string()
        } else {
            format!("Workflow: {short_title}")
        };

        Self {
            id: default_workflow_id(),
            title,
            objective: objective.clone(),
            stages: vec![
                WorkflowStage {
                    id: "explore".to_string(),
                    title: "Explore workspace and constraints".to_string(),
                    role: WorkflowAgentRole::Explore,
                    prompt: format!(
                        "Explore the repository for task: {objective}\n\
                         Read relevant files, build/test configuration, and conventions without editing anything. \
                         Return concrete file paths (`path:line`), key symbols, and the verification command(s) for this repo."
                    ),
                    depends_on: Vec::new(),
                    verification_cmd: None,
                    budget_turns: 6,
                    continue_on_failure: false,
                },
                WorkflowStage {
                    id: "plan".to_string(),
                    title: "Design step-by-step implementation plan".to_string(),
                    role: WorkflowAgentRole::Plan,
                    prompt: format!(
                        "Using the exploration findings, design a concise, concrete implementation plan for: {objective}\n\
                         List exact files to create/edit, edge cases, error paths, and how to verify correctness. Do not edit files."
                    ),
                    depends_on: vec!["explore".to_string()],
                    verification_cmd: None,
                    budget_turns: 4,
                    continue_on_failure: false,
                },
                WorkflowStage {
                    id: "build".to_string(),
                    title: "Implement planned changes".to_string(),
                    role: WorkflowAgentRole::Build,
                    prompt: format!(
                        "Implement the planned changes for: {objective}\n\
                         Apply targeted, clean edits inside the workspace, include tests for edge cases, \
                         and run the relevant build/test checks before concluding."
                    ),
                    depends_on: vec!["plan".to_string()],
                    verification_cmd: None,
                    budget_turns: 12,
                    continue_on_failure: false,
                },
                WorkflowStage {
                    id: "review".to_string(),
                    title: "Verify and independently review changes".to_string(),
                    role: WorkflowAgentRole::Review,
                    prompt: format!(
                        "Perform an independent read-only review of the completed changes for: {objective}\n\
                         Inspect `git_status`, `git_diff`, and edited files. Do not modify files. \
                         Report concrete verified checks, any remaining bugs or regressions with `path:line`, and anything not covered."
                    ),
                    depends_on: vec!["build".to_string()],
                    verification_cmd: None,
                    budget_turns: 6,
                    continue_on_failure: false,
                },
            ],
            max_stages: MAX_WORKFLOW_STAGES,
            max_total_turns: DEFAULT_MAX_TOTAL_TURNS,
        }
    }

    /// Parses a custom workflow specification from JSON.
    pub fn from_json(raw: &str) -> Result<Self, String> {
        serde_json::from_str::<Self>(raw).map_err(|e| format!("invalid workflow JSON spec: {e}"))
    }
}

/// Static validation errors rejected before any stage executes.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WorkflowValidationError {
    #[error("workflow must contain at least one stage")]
    EmptyStages,
    #[error("workflow has {count} stages, exceeding maximum allowed ({max})")]
    TooManyStages { count: usize, max: usize },
    #[error("stage at index {index} has an empty id")]
    EmptyStageId { index: usize },
    #[error("duplicate workflow stage id '{id}'")]
    DuplicateStageId { id: String },
    #[error("stage '{stage_id}' depends on unknown stage '{missing_dep}'")]
    UnknownDependency {
        stage_id: String,
        missing_dep: String,
    },
    #[error("stage '{stage_id}' cannot depend on itself")]
    SelfDependency { stage_id: String },
    #[error("dependency cycle detected involving stages: {}", cycle_nodes.join(", "))]
    CycleDetected { cycle_nodes: Vec<String> },
    #[error("stage '{stage_id}' must have budget_turns >= 1")]
    InvalidStageBudget { stage_id: String },
    #[error("total stage budget ({total_turns} turns) exceeds max_total_turns ({max_total_turns})")]
    TotalTurnsBudgetExceeded {
        total_turns: u32,
        max_total_turns: u32,
    },
}

/// Validated, topologically sorted execution plan derived from a `WorkflowSpec`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowPlan {
    pub spec: WorkflowSpec,
    /// Deterministic topological execution order of stage IDs.
    pub execution_order: Vec<String>,
    /// Causal waves (layer 0 = roots with no deps, layer k = stages depending only on < k).
    pub layers: Vec<Vec<String>>,
    pub total_budget_turns: u32,
}

impl WorkflowPlan {
    /// Validates `spec` (bounds, unique IDs, known dependencies, acyclicity, turn budgets)
    /// and produces a deterministic topological execution plan via Kahn's algorithm.
    pub fn validate(mut spec: WorkflowSpec) -> Result<Self, WorkflowValidationError> {
        if spec.stages.is_empty() {
            return Err(WorkflowValidationError::EmptyStages);
        }

        let effective_max_stages = if spec.max_stages == 0 {
            MAX_WORKFLOW_STAGES
        } else {
            spec.max_stages.min(MAX_WORKFLOW_STAGES)
        };
        if spec.max_stages > MAX_WORKFLOW_STAGES {
            return Err(WorkflowValidationError::TooManyStages {
                count: spec.stages.len().max(spec.max_stages),
                max: MAX_WORKFLOW_STAGES,
            });
        }
        if spec.stages.len() > effective_max_stages {
            return Err(WorkflowValidationError::TooManyStages {
                count: spec.stages.len(),
                max: effective_max_stages,
            });
        }

        if spec.id.trim().is_empty() {
            spec.id = default_workflow_id();
        }
        if spec.max_total_turns == 0 {
            spec.max_total_turns = DEFAULT_MAX_TOTAL_TURNS;
        }

        let mut decl_index: BTreeMap<String, usize> = BTreeMap::new();
        let mut total_budget_turns = 0u32;

        for (idx, stage) in spec.stages.iter_mut().enumerate() {
            stage.id = stage.id.trim().to_string();
            if stage.id.is_empty() {
                return Err(WorkflowValidationError::EmptyStageId { index: idx });
            }
            if decl_index.insert(stage.id.clone(), idx).is_some() {
                return Err(WorkflowValidationError::DuplicateStageId {
                    id: stage.id.clone(),
                });
            }
            if stage.budget_turns == 0 {
                return Err(WorkflowValidationError::InvalidStageBudget {
                    stage_id: stage.id.clone(),
                });
            }
            total_budget_turns = total_budget_turns.saturating_add(stage.budget_turns);
        }

        if total_budget_turns > spec.max_total_turns {
            return Err(WorkflowValidationError::TotalTurnsBudgetExceeded {
                total_turns: total_budget_turns,
                max_total_turns: spec.max_total_turns,
            });
        }

        // Build adjacency + in-degree maps while validating every dependency edge
        let mut in_degree: BTreeMap<String, usize> = BTreeMap::new();
        let mut dependents: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for stage in &spec.stages {
            in_degree.insert(stage.id.clone(), 0);
            dependents.insert(stage.id.clone(), Vec::new());
        }

        for stage in &mut spec.stages {
            let mut dedup_deps = BTreeSet::new();
            let mut normalized_deps = Vec::with_capacity(stage.depends_on.len());
            for raw_dep in &stage.depends_on {
                let dep = raw_dep.trim().to_string();
                if dep == stage.id {
                    return Err(WorkflowValidationError::SelfDependency {
                        stage_id: stage.id.clone(),
                    });
                }
                if !decl_index.contains_key(&dep) {
                    return Err(WorkflowValidationError::UnknownDependency {
                        stage_id: stage.id.clone(),
                        missing_dep: dep,
                    });
                }
                if dedup_deps.insert(dep.clone()) {
                    normalized_deps.push(dep.clone());
                    if let Some(deg) = in_degree.get_mut(&stage.id) {
                        *deg += 1;
                    }
                    if let Some(children) = dependents.get_mut(&dep) {
                        children.push(stage.id.clone());
                    }
                }
            }
            stage.depends_on = normalized_deps;
        }

        // Deterministic Kahn's topological sort grouped into causal layers
        let mut current_wave: BTreeSet<(usize, String)> = BTreeSet::new();
        for (id, &deg) in &in_degree {
            if deg == 0 {
                let idx = decl_index.get(id).copied().unwrap_or(0);
                current_wave.insert((idx, id.clone()));
            }
        }

        let mut execution_order = Vec::with_capacity(spec.stages.len());
        let mut layers = Vec::new();

        while !current_wave.is_empty() {
            let mut wave_ids = Vec::with_capacity(current_wave.len());
            let mut next_wave: BTreeSet<(usize, String)> = BTreeSet::new();

            for (_, id) in current_wave {
                wave_ids.push(id.clone());
                execution_order.push(id.clone());
                if let Some(children) = dependents.get(&id) {
                    for child in children {
                        if let Some(deg) = in_degree.get_mut(child) {
                            *deg = deg.saturating_sub(1);
                            if *deg == 0 {
                                let child_idx = decl_index.get(child).copied().unwrap_or(0);
                                next_wave.insert((child_idx, child.clone()));
                            }
                        }
                    }
                }
            }

            layers.push(wave_ids);
            current_wave = next_wave;
        }

        if execution_order.len() < spec.stages.len() {
            let mut cycle_nodes: Vec<(usize, String)> = in_degree
                .into_iter()
                .filter(|(_, deg)| *deg > 0)
                .map(|(id, _)| (decl_index.get(&id).copied().unwrap_or(0), id))
                .collect();
            cycle_nodes.sort_by_key(|(idx, _)| *idx);
            return Err(WorkflowValidationError::CycleDetected {
                cycle_nodes: cycle_nodes.into_iter().map(|(_, id)| id).collect(),
            });
        }

        Ok(Self {
            spec,
            execution_order,
            layers,
            total_budget_turns,
        })
    }

    pub fn stage(&self, id: &str) -> Option<&WorkflowStage> {
        self.spec.stages.iter().find(|s| s.id == id)
    }
}

/// Lifecycle status of an individual workflow stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageStatus {
    Pending,
    Running,
    Succeeded,
    Failed,
    Skipped,
}

impl StageStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
        }
    }

    pub fn checkbox(self) -> &'static str {
        match self {
            Self::Pending => "[ ]",
            Self::Running => "[~]",
            Self::Succeeded => "[x]",
            Self::Failed => "[!]",
            Self::Skipped => "[-]",
        }
    }
}

/// Runtime state & recorded evidence for one stage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageRunRecord {
    pub stage_id: String,
    pub title: String,
    pub role: WorkflowAgentRole,
    pub depends_on: Vec<String>,
    pub status: StageStatus,
    pub checkpoint_id: Option<String>,
    pub tokens_used: u64,
    pub output_summary: String,
    pub verification_summary: Option<String>,
    pub error: Option<String>,
    pub started_at_ms: Option<i64>,
    pub finished_at_ms: Option<i64>,
}

/// Terminal or live status of an entire workflow run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowStatus {
    Pending,
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

impl WorkflowStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }
}

/// Complete observable state of an active or completed workflow DAG run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowRunState {
    pub run_id: String,
    pub title: String,
    pub objective: String,
    pub status: WorkflowStatus,
    pub execution_order: Vec<String>,
    pub layers: Vec<Vec<String>>,
    pub stages: BTreeMap<String, StageRunRecord>,
    pub total_tokens_used: u64,
    pub started_at_ms: i64,
    pub finished_at_ms: Option<i64>,
    pub cancel_requested: bool,
}

impl WorkflowRunState {
    pub fn from_plan(plan: &WorkflowPlan) -> Self {
        let mut stages = BTreeMap::new();
        for stage in &plan.spec.stages {
            stages.insert(
                stage.id.clone(),
                StageRunRecord {
                    stage_id: stage.id.clone(),
                    title: stage.title.clone(),
                    role: stage.role,
                    depends_on: stage.depends_on.clone(),
                    status: StageStatus::Pending,
                    checkpoint_id: None,
                    tokens_used: 0,
                    output_summary: String::new(),
                    verification_summary: None,
                    error: None,
                    started_at_ms: None,
                    finished_at_ms: None,
                },
            );
        }

        Self {
            run_id: plan.spec.id.clone(),
            title: plan.spec.title.clone(),
            objective: plan.spec.objective.clone(),
            status: WorkflowStatus::Pending,
            execution_order: plan.execution_order.clone(),
            layers: plan.layers.clone(),
            stages,
            total_tokens_used: 0,
            started_at_ms: Utc::now().timestamp_millis(),
            finished_at_ms: None,
            cancel_requested: false,
        }
    }

    pub fn stage_record(&self, id: &str) -> Option<&StageRunRecord> {
        self.stages.get(id)
    }

    /// Renders a concise Markdown DAG status card for `/workflow status` and live progress.
    pub fn render_status_markdown(&self) -> String {
        let mut out = format!(
            "## {} (`{}`)\n**Status:** `{}` | **Tokens:** {}\n**Objective:** {}\n\n### Stage DAG\n",
            self.title,
            self.run_id,
            self.status.as_str(),
            self.total_tokens_used,
            self.objective
        );

        for (idx, id) in self.execution_order.iter().enumerate() {
            if let Some(rec) = self.stages.get(id) {
                let deps = if rec.depends_on.is_empty() {
                    "none".to_string()
                } else {
                    rec.depends_on.join(", ")
                };
                let cp = rec
                    .checkpoint_id
                    .as_deref()
                    .map(|c| format!(" | checkpoint=`{c}`"))
                    .unwrap_or_default();
                out.push_str(&format!(
                    "- {} **{}. {}** (`{}` · `{}` · deps: `{}` · `{}`{})",
                    rec.status.checkbox(),
                    idx + 1,
                    rec.title,
                    rec.stage_id,
                    rec.role.as_str(),
                    deps,
                    rec.status.as_str(),
                    cp
                ));
                if let Some(ref err) = rec.error {
                    out.push_str(&format!(" — {}", redact_secrets(err)));
                }
                out.push('\n');
            }
        }
        out
    }

    /// Renders the final structured workflow completion report (Verified / Failed / Skipped / Checkpoints).
    pub fn render_final_report_markdown(&self) -> String {
        let mut out = self.render_status_markdown();

        let succeeded: Vec<&StageRunRecord> = self
            .execution_order
            .iter()
            .filter_map(|id| self.stages.get(id))
            .filter(|r| r.status == StageStatus::Succeeded)
            .collect();
        let failed: Vec<&StageRunRecord> = self
            .execution_order
            .iter()
            .filter_map(|id| self.stages.get(id))
            .filter(|r| r.status == StageStatus::Failed)
            .collect();
        let skipped: Vec<&StageRunRecord> = self
            .execution_order
            .iter()
            .filter_map(|id| self.stages.get(id))
            .filter(|r| r.status == StageStatus::Skipped)
            .collect();

        out.push_str(&format!(
            "\n### Summary\n- Succeeded: {}/{}\n- Failed: {}\n- Skipped / Not Covered: {}\n",
            succeeded.len(),
            self.execution_order.len(),
            failed.len(),
            skipped.len()
        ));

        let checkpoints: Vec<(&str, &str)> = self
            .execution_order
            .iter()
            .filter_map(|id| self.stages.get(id))
            .filter_map(|r| {
                r.checkpoint_id
                    .as_deref()
                    .map(|cp| (r.stage_id.as_str(), cp))
            })
            .collect();
        if !checkpoints.is_empty() {
            out.push_str("\n### Checkpoints\n");
            for (stage_id, cp_id) in checkpoints {
                out.push_str(&format!(
                    "- Stage `{stage_id}` pre-mutation snapshot: `{cp_id}` (restore with `/rewind {cp_id}`)\n"
                ));
            }
        }

        let verified_checks: Vec<(&str, &str)> = self
            .execution_order
            .iter()
            .filter_map(|id| self.stages.get(id))
            .filter_map(|r| {
                r.verification_summary
                    .as_deref()
                    .map(|v| (r.stage_id.as_str(), v))
            })
            .collect();
        if !verified_checks.is_empty() {
            out.push_str("\n### Verification Gates\n");
            for (stage_id, summary) in verified_checks {
                let compact: String = redact_secrets(summary).chars().take(400).collect();
                out.push_str(&format!("- `{stage_id}`: {compact}\n"));
            }
        }

        out
    }
}

/// Result returned by executing one workflow stage through an LLM/tool runtime.
#[derive(Debug, Clone)]
pub struct StageExecutionOutput {
    pub summary: String,
    pub tokens_used: u64,
}

/// Pluggable stage execution boundary (implemented by `SessionActor` and unit test mocks).
#[async_trait::async_trait]
pub trait WorkflowStageExecutor: Send {
    async fn execute_stage(
        &mut self,
        stage: &WorkflowStage,
        composed_prompt: &str,
        stage_index: usize,
        total_stages: usize,
        cancel: CancellationToken,
    ) -> Result<StageExecutionOutput, String>;

    fn on_progress(&mut self, _state: &WorkflowRunState, _markdown_update: &str) {}
}

/// Composes the causal prompt handed to a stage, forwarding bounded summaries of its upstream dependencies.
pub fn compose_stage_prompt(
    spec: &WorkflowSpec,
    stage: &WorkflowStage,
    state: &WorkflowRunState,
    stage_index: usize,
    total_stages: usize,
) -> String {
    let role_rule = match stage.role {
        WorkflowAgentRole::Explore => {
            "Role: EXPLORE (strictly read-only). Inspect code and report grounded `path:line` evidence; do not edit files."
        }
        WorkflowAgentRole::Plan => {
            "Role: PLAN (strictly read-only). Produce a concrete step-by-step plan grounded in exploration findings; do not edit files."
        }
        WorkflowAgentRole::Build => {
            "Role: BUILD (mutating enabled; pre-stage checkpoint captured). Apply clean, minimal workspace edits and verify them."
        }
        WorkflowAgentRole::Review => {
            "Role: REVIEW (strictly read-only fresh-eyes check). Audit diffs and tests; confirm what passed vs what is uncovered; do not edit files."
        }
    };

    let mut prompt = format!(
        "Dynamic Workflow Stage {}/{} — {} (`{}`)\n\
         Workflow Objective: {}\n\
         {}\n\
         Turn Budget: {} steps\n",
        stage_index + 1,
        total_stages,
        stage.title,
        stage.id,
        spec.objective,
        role_rule,
        stage.budget_turns
    );

    if !stage.depends_on.is_empty() {
        prompt.push_str("\n<upstream_stage_outputs>\n");
        for dep_id in &stage.depends_on {
            if let Some(rec) = state.stages.get(dep_id) {
                let clipped: String = neutralize_prompt_injection_markers(&redact_secrets(
                    rec.output_summary.trim(),
                ))
                .chars()
                .take(MAX_UPSTREAM_SUMMARY_CHARS)
                .collect();
                prompt.push_str(&format!(
                    "## Upstream `{}` ({}, status={}):\n{}\n",
                    rec.stage_id,
                    rec.role.as_str(),
                    rec.status.as_str(),
                    if clipped.is_empty() {
                        "(no text summary)"
                    } else {
                        &clipped
                    }
                ));
                if let Some(ref v) = rec.verification_summary {
                    let v_clip: String = redact_secrets(v).chars().take(600).collect();
                    prompt.push_str(&format!("Verification output: {v_clip}\n"));
                }
            }
        }
        prompt.push_str("</upstream_stage_outputs>\n");
    }

    if let Some(ref cmd) = stage.verification_cmd {
        if !cmd.trim().is_empty() {
            prompt.push_str(&format!(
                "\nDeterministic post-stage verification gate: `{}`\n",
                cmd.trim()
            ));
        }
    }

    prompt.push_str("\nStage Instructions:\n");
    prompt.push_str(stage.prompt.trim());
    prompt
}

/// Executes a validated `WorkflowPlan` in causal topological order.
pub struct WorkflowRunner;

impl WorkflowRunner {
    pub async fn run<E: WorkflowStageExecutor>(
        plan: &WorkflowPlan,
        backend: &dyn ExecutionBackend,
        workspace_root: &Path,
        checkpoint_store: &CheckpointStore,
        cancel: CancellationToken,
        executor: &mut E,
    ) -> WorkflowRunState {
        let mut state = WorkflowRunState::from_plan(plan);
        state.status = WorkflowStatus::Running;
        let total = plan.execution_order.len();

        let start_md = format!(
            "Starting dynamic workflow **{}** (`{}` · {} stages, budget {} turns)...\n\n{}\n",
            state.title,
            state.run_id,
            total,
            plan.total_budget_turns,
            state.render_status_markdown()
        );
        executor.on_progress(&state, &start_md);

        for (idx, stage_id) in plan.execution_order.iter().enumerate() {
            let Some(stage) = plan.stage(stage_id) else {
                continue;
            };

            if cancel.is_cancelled() {
                mark_remaining_cancelled(&mut state, &plan.execution_order[idx..]);
                let report = state.render_final_report_markdown();
                executor.on_progress(&state, &format!("\nWorkflow cancelled.\n\n{report}"));
                return state;
            }

            // Failure propagation: skip if any upstream dependency failed or was skipped
            let failed_dep = stage.depends_on.iter().find(|dep_id| {
                state.stages.get(*dep_id).is_some_and(|dep| {
                    matches!(dep.status, StageStatus::Failed | StageStatus::Skipped)
                })
            });
            if let Some(dep_id) = failed_dep {
                if !stage.continue_on_failure {
                    if let Some(rec) = state.stages.get_mut(&stage.id) {
                        rec.status = StageStatus::Skipped;
                        rec.error = Some(format!(
                            "Skipped because upstream stage '{dep_id}' did not succeed."
                        ));
                        rec.finished_at_ms = Some(Utc::now().timestamp_millis());
                    }
                    executor.on_progress(
                        &state,
                        &format!(
                            "\n- [-] Stage {}/{}: **{}** (`{}`) skipped (upstream `{dep_id}` failed).\n",
                            idx + 1,
                            total,
                            stage.title,
                            stage.id
                        ),
                    );
                    continue;
                }
            }

            // Capture pre-mutation shadow checkpoint before Build stages
            let mut checkpoint_id = None;
            if stage.role.is_mutating() {
                let cp_turn = format!("{}-{}", state.run_id, stage.id);
                // P2-03 lát 4: a workspace without LOCAL_FS is snapshotted through WorkspaceFs.
                let snapshot = if backend
                    .capabilities()
                    .contains(ac_backend::Capabilities::LOCAL_FS)
                {
                    checkpoint_store.create_snapshot(workspace_root, &cp_turn)
                } else {
                    let ws_ref = ac_backend::WorkspaceRef::new(
                        state.run_id.clone(),
                        workspace_root.to_path_buf(),
                    );
                    let fs = backend.workspace_fs(&ws_ref);
                    checkpoint_store
                        .create_snapshot_fs(fs.as_ref(), &cp_turn)
                        .await
                };
                if let Ok(manifest) = snapshot {
                    checkpoint_id = Some(manifest.checkpoint_id);
                }
            }

            if let Some(rec) = state.stages.get_mut(&stage.id) {
                rec.status = StageStatus::Running;
                rec.checkpoint_id = checkpoint_id.clone();
                rec.started_at_ms = Some(Utc::now().timestamp_millis());
            }

            let cp_note = checkpoint_id
                .as_deref()
                .map(|c| format!(" · checkpoint `{c}`"))
                .unwrap_or_default();
            executor.on_progress(
                &state,
                &format!(
                    "\n### Stage {}/{}: {} (`{}` · `{}`{})\n",
                    idx + 1,
                    total,
                    stage.title,
                    stage.id,
                    stage.role.as_str(),
                    cp_note
                ),
            );

            let composed_prompt = compose_stage_prompt(&plan.spec, stage, &state, idx, total);

            let exec_res = executor
                .execute_stage(stage, &composed_prompt, idx, total, cancel.clone())
                .await;

            if cancel.is_cancelled() {
                if let Some(rec) = state.stages.get_mut(&stage.id) {
                    rec.status = StageStatus::Skipped;
                    rec.error = Some("Cancelled while running.".to_string());
                    rec.finished_at_ms = Some(Utc::now().timestamp_millis());
                }
                if idx + 1 < plan.execution_order.len() {
                    mark_remaining_cancelled(&mut state, &plan.execution_order[idx + 1..]);
                } else {
                    state.status = WorkflowStatus::Cancelled;
                    state.cancel_requested = true;
                    state.finished_at_ms = Some(Utc::now().timestamp_millis());
                }
                let report = state.render_final_report_markdown();
                executor.on_progress(&state, &format!("\nWorkflow cancelled.\n\n{report}"));
                return state;
            }

            match exec_res {
                Ok(out) => {
                    state.total_tokens_used =
                        state.total_tokens_used.saturating_add(out.tokens_used);
                    let mut stage_passed = true;
                    let mut verify_summary = None;
                    let mut stage_error = None;

                    if let Some(ref cmd) = stage.verification_cmd {
                        let trimmed_cmd = cmd.trim();
                        if !trimmed_cmd.is_empty() {
                            let report = run_verification_commands(
                                backend,
                                workspace_root,
                                &[trimmed_cmd.to_string()],
                                cancel.clone(),
                            )
                            .await;
                            verify_summary = Some(report.summary.clone());

                            if cancel.is_cancelled() {
                                if let Some(rec) = state.stages.get_mut(&stage.id) {
                                    rec.tokens_used = out.tokens_used;
                                    rec.output_summary = out.summary;
                                    rec.verification_summary = verify_summary;
                                    rec.status = StageStatus::Skipped;
                                    rec.error = Some("Cancelled during verification.".to_string());
                                    rec.finished_at_ms = Some(Utc::now().timestamp_millis());
                                }
                                if idx + 1 < plan.execution_order.len() {
                                    mark_remaining_cancelled(
                                        &mut state,
                                        &plan.execution_order[idx + 1..],
                                    );
                                } else {
                                    state.status = WorkflowStatus::Cancelled;
                                    state.cancel_requested = true;
                                    state.finished_at_ms = Some(Utc::now().timestamp_millis());
                                }
                                let final_md = state.render_final_report_markdown();
                                executor.on_progress(
                                    &state,
                                    &format!("\nWorkflow cancelled.\n\n{final_md}"),
                                );
                                return state;
                            }

                            if !report.all_passed {
                                stage_passed = false;
                                stage_error = Some(format!(
                                    "Verification gate `{trimmed_cmd}` failed: {}",
                                    redact_secrets(&report.summary)
                                        .chars()
                                        .take(280)
                                        .collect::<String>()
                                ));
                            }
                        }
                    }

                    if let Some(rec) = state.stages.get_mut(&stage.id) {
                        rec.tokens_used = out.tokens_used;
                        rec.output_summary = out.summary;
                        rec.verification_summary = verify_summary;
                        rec.error = stage_error.clone();
                        rec.status = if stage_passed {
                            StageStatus::Succeeded
                        } else {
                            StageStatus::Failed
                        };
                        rec.finished_at_ms = Some(Utc::now().timestamp_millis());
                    }

                    if stage_passed {
                        executor.on_progress(
                            &state,
                            &format!(
                                "\n- [x] Stage `{}` succeeded ({} tokens).\n",
                                stage.id, out.tokens_used
                            ),
                        );
                    } else {
                        let rollback_hint = checkpoint_id
                            .as_deref()
                            .map(|c| format!(" (use `/rewind {c}` to restore pre-stage state)"))
                            .unwrap_or_default();
                        executor.on_progress(
                            &state,
                            &format!(
                                "\n- [!] Stage `{}` failed verification{}: {}\n",
                                stage.id,
                                rollback_hint,
                                stage_error.unwrap_or_default()
                            ),
                        );
                    }
                }
                Err(err) => {
                    let safe_err = redact_secrets(&err);
                    if let Some(rec) = state.stages.get_mut(&stage.id) {
                        rec.status = StageStatus::Failed;
                        rec.error = Some(safe_err.clone());
                        rec.finished_at_ms = Some(Utc::now().timestamp_millis());
                    }
                    let rollback_hint = checkpoint_id
                        .as_deref()
                        .map(|c| format!(" (use `/rewind {c}` to restore pre-stage state)"))
                        .unwrap_or_default();
                    executor.on_progress(
                        &state,
                        &format!(
                            "\n- [!] Stage `{}` failed{}: {safe_err}\n",
                            stage.id, rollback_hint
                        ),
                    );
                }
            }
        }

        let any_failed = state
            .stages
            .values()
            .any(|r| r.status == StageStatus::Failed);
        state.status = if any_failed {
            WorkflowStatus::Failed
        } else {
            WorkflowStatus::Succeeded
        };
        state.finished_at_ms = Some(Utc::now().timestamp_millis());

        let final_report = state.render_final_report_markdown();
        executor.on_progress(&state, &format!("\n---\n{final_report}"));
        state
    }
}

fn mark_remaining_cancelled(state: &mut WorkflowRunState, remaining_ids: &[String]) {
    let now = Utc::now().timestamp_millis();
    for id in remaining_ids {
        if let Some(rec) = state.stages.get_mut(id) {
            if matches!(rec.status, StageStatus::Pending | StageStatus::Running) {
                rec.status = StageStatus::Skipped;
                rec.error = Some("Cancelled before completion.".to_string());
                rec.finished_at_ms = Some(now);
            }
        }
    }
    state.status = WorkflowStatus::Cancelled;
    state.cancel_requested = true;
    state.finished_at_ms = Some(now);
}
