//! Multi-role Subagents Engine:
//! - Built-in profiles: `explore` (strictly read-only), `plan` (read-only architect),
//!   `review` (read-only security/code reviewer), and `code` (workspace implementation).
//! - Custom workspace agents in `.androidcode/agents/*.md` and `.claude/agents/*.md`
//!   parsed via `ac_ported_zcode::gated::subagent_frontmatter`.
//! - Parallel subagent fan-out, workspace jail, secret redaction, max recursion depth,
//!   read-only inheritance, and linked cancellation propagation.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ac_backend::ExecutionBackend;
use ac_ported_zcode::gated::subagent_frontmatter::{
    parse_agent_frontmatter, split_markdown_frontmatter,
};
use ac_ported_zcode::ZCodeApiType;
use ac_protocol::v1::{
    session_event, AssistantDelta, SessionState, SubagentEvent, UserPromptRecorded,
};
use ac_providers::{
    AuthStrategy, CanonicalContentBlock, CanonicalMessage, CanonicalRole, FinishReason,
    ProviderRequest, ProviderStreamItem, ToolSchema,
};
use ac_sandbox::{
    neutralize_prompt_injection_markers, redact_secrets, ApprovalPolicy, SecurityEventLog,
    WorkspaceJail,
};
use ac_storage::SessionRecord;
use ac_tools::{builtin_tool_definitions, CheckpointStore, PreviewFeedbackStore};
use chrono::Utc;
use futures::future::join_all;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::crew::{lane_key_for, AdaptiveConcurrencyController};
use crate::memory::MemoryStore;
use crate::tools_dispatch::{ApprovalBroker, EventEmitter, ToolDispatcher};
use crate::LlmClient;

pub const EXPLORE_ALLOWED_TOOLS: &[&str] = &[
    "read_file",
    "glob",
    "grep",
    "git_status",
    "git_diff",
    "memory_query",
];

pub const PLAN_ALLOWED_TOOLS: &[&str] = &[
    "read_file",
    "list_dir",
    "repo_map",
    "glob",
    "grep",
    "git_status",
    "git_diff",
    "memory_query",
    "use_skill",
];

pub const REVIEW_ALLOWED_TOOLS: &[&str] = &[
    "read_file",
    "list_dir",
    "repo_map",
    "glob",
    "grep",
    "git_status",
    "git_diff",
    "memory_query",
    "preview_console_logs",
    "use_skill",
];

pub const CODE_ALLOWED_TOOLS: &[&str] = &[
    "read_file",
    "write_file",
    "apply_patch",
    "multi_edit",
    "list_dir",
    "repo_map",
    "glob",
    "grep",
    "shell_exec",
    "git_status",
    "git_diff",
    "todowrite",
    "memory_query",
    "use_skill",
];

pub const DEFAULT_EXPLORE_MAX_STEPS: usize = 8;
pub const MAX_SUBAGENT_DEPTH: usize = 3;

#[derive(Debug, Clone)]
pub struct ExploreSubagentConfig {
    pub preset_id: Option<String>,
    pub api_type: ZCodeApiType,
    pub base_url: String,
    pub model: String,
    pub auth: AuthStrategy,
    pub extra_headers: BTreeMap<String, String>,
    pub max_steps: usize,
}

#[derive(Debug, Clone)]
pub struct ExploreOutcome {
    pub subagent_id: String,
    pub summary: String,
    pub steps_executed: usize,
    pub blocked_mutating_attempts: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubagentProfile {
    pub name: String,
    pub description: String,
    pub read_only: bool,
    pub allowed_tools: Vec<String>,
    pub model_override: Option<String>,
    pub max_steps: usize,
    pub mcp_servers: Vec<String>,
    pub system_prompt: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentRequest {
    pub role: String,
    pub task: String,
    pub max_steps: Option<usize>,
    pub model_override: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SubagentOutcome {
    pub subagent_id: String,
    pub role: String,
    pub read_only: bool,
    pub summary: String,
    pub steps_executed: usize,
    pub tools_executed: Vec<String>,
    pub blocked_mutating_attempts: usize,
    pub cancelled: bool,
    pub depth: usize,
}

fn is_tool_mutating(tool_name: &str) -> bool {
    matches!(
        tool_name,
        "write_file"
            | "file_write"
            | "file_edit"
            | "edit_file"
            | "apply_patch"
            | "multi_edit"
            | "shell_exec"
            | "git_commit"
            | "todowrite"
    ) || tool_name.starts_with("mcp__")
}

pub fn explore_tool_schemas() -> Vec<ToolSchema> {
    tool_schemas_for_allowlist(EXPLORE_ALLOWED_TOOLS, true)
}

pub fn tool_schemas_for_allowlist(allowlist: &[&str], read_only: bool) -> Vec<ToolSchema> {
    tool_schemas_for_allowlist_and_caps(allowlist, read_only, ac_backend::Capabilities::LOCAL_FS)
}

pub fn tool_schemas_for_allowlist_and_caps(
    allowlist: &[&str],
    read_only: bool,
    caps: ac_backend::Capabilities,
) -> Vec<ToolSchema> {
    let has_local_fs = caps.contains(ac_backend::Capabilities::LOCAL_FS);
    builtin_tool_definitions()
        .into_iter()
        .filter(|t| {
            if !has_local_fs && !t.remote_safe {
                return false;
            }
            if read_only && is_tool_mutating(&t.name) {
                return false;
            }
            allowlist.iter().any(|a| a.eq_ignore_ascii_case(&t.name))
        })
        .map(|t| ToolSchema {
            name: t.name,
            description: t.description,
            input_schema: t.input_schema,
        })
        .collect()
}

pub fn tool_schemas_for_profile(profile: &SubagentProfile) -> Vec<ToolSchema> {
    let refs: Vec<&str> = profile.allowed_tools.iter().map(String::as_str).collect();
    tool_schemas_for_allowlist(&refs, profile.read_only)
}

pub fn builtin_subagent_profiles() -> Vec<SubagentProfile> {
    vec![
        SubagentProfile {
            name: "explore".to_string(),
            description: "Strictly read-only codebase investigator for fast search and factual reports.".to_string(),
            read_only: true,
            allowed_tools: EXPLORE_ALLOWED_TOOLS.iter().map(|s| (*s).to_string()).collect(),
            model_override: None,
            max_steps: DEFAULT_EXPLORE_MAX_STEPS,
            mcp_servers: Vec::new(),
            system_prompt: "You are the Explore subagent. You are STRICTLY READ-ONLY. \
                Investigate the codebase using read_file, glob, grep, git_status, git_diff, and memory_query only. \
                Never attempt to write files or execute shell commands. Return a concise factual report with exact file paths."
                .to_string(),
            source: "builtin".to_string(),
        },
        SubagentProfile {
            name: "plan".to_string(),
            description: "Read-only software architect producing ordered, concrete implementation plans.".to_string(),
            read_only: true,
            allowed_tools: PLAN_ALLOWED_TOOLS.iter().map(|s| (*s).to_string()).collect(),
            model_override: None,
            max_steps: DEFAULT_EXPLORE_MAX_STEPS,
            mcp_servers: Vec::new(),
            system_prompt: "You are the Plan subagent. You are STRICTLY READ-ONLY. \
                Inspect the architecture, symbols, and existing patterns, then return a clear step-by-step \
                implementation plan with exact file paths, risks, and verification commands. Never edit files."
                .to_string(),
            source: "builtin".to_string(),
        },
        SubagentProfile {
            name: "review".to_string(),
            description: "Read-only code & security reviewer auditing diffs, invariants, and regressions.".to_string(),
            read_only: true,
            allowed_tools: REVIEW_ALLOWED_TOOLS.iter().map(|s| (*s).to_string()).collect(),
            model_override: None,
            max_steps: DEFAULT_EXPLORE_MAX_STEPS,
            mcp_servers: Vec::new(),
            system_prompt: "You are the Review subagent. You are STRICTLY READ-ONLY. \
                Audit diffs and source files for correctness bugs, security vulnerabilities, panics, \
                and missing tests. Report concrete findings with file paths and line numbers."
                .to_string(),
            source: "builtin".to_string(),
        },
        SubagentProfile {
            name: "code".to_string(),
            description: "Implementation subagent authorized to edit workspace files and run verification inside the workspace jail.".to_string(),
            read_only: false,
            allowed_tools: CODE_ALLOWED_TOOLS.iter().map(|s| (*s).to_string()).collect(),
            model_override: None,
            max_steps: 12,
            mcp_servers: Vec::new(),
            system_prompt: "You are the Code subagent. Implement the assigned subtask cleanly inside the active workspace, \
                prefer targeted apply_patch/multi_edit edits, and verify your changes before reporting back."
                .to_string(),
            source: "builtin".to_string(),
        },
    ]
}

/// Parses a custom `.androidcode/agents/<name>.md` agent profile using the gated ZCode
/// frontmatter parser (`ac_ported_zcode::gated::subagent_frontmatter`).
pub fn parse_custom_agent_markdown(
    markdown: &str,
    fallback_name: &str,
    source: &str,
) -> Result<SubagentProfile, String> {
    let split = split_markdown_frontmatter(markdown.to_string())?;
    let body_raw = split
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or(markdown)
        .trim();

    let (values, mcp_servers) = if let Some(fm) = split.get("frontmatter").and_then(Value::as_str) {
        let parsed = parse_agent_frontmatter(fm.to_string())?;
        let vals = parsed
            .get("values")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let mcps: Vec<String> = parsed
            .get("mcpServers")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        (vals, mcps)
    } else {
        (serde_json::Map::new(), Vec::new())
    };

    let name = values
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_name);
    let safe_name = neutralize_prompt_injection_markers(name);

    let description = values
        .get("description")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Custom workspace subagent");
    let safe_desc = neutralize_prompt_injection_markers(description);

    let model_override = values
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("inherit"))
        .map(str::to_string);

    let max_steps = values
        .get("maxSteps")
        .or_else(|| values.get("max_steps"))
        .or_else(|| values.get("maxTurns"))
        .and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f as u64)))
        .map(|n| (n as usize).clamp(1, 16))
        .unwrap_or(DEFAULT_EXPLORE_MAX_STEPS);

    // Parse allowed tools from array or comma-separated string
    let parsed_tools: Vec<String> = match values.get("tools") {
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        Some(Value::String(s)) => s
            .split(',')
            .map(|part| part.trim().to_string())
            .filter(|part| !part.is_empty())
            .collect(),
        _ => Vec::new(),
    };

    let explicit_readonly = values
        .get("readonly")
        .or_else(|| values.get("read_only"))
        .or_else(|| values.get("readOnly"))
        .and_then(Value::as_bool);
    let mode_hint = values
        .get("mode")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase());

    let read_only = if let Some(ro) = explicit_readonly {
        ro
    } else if matches!(mode_hint.as_deref(), Some("code" | "build" | "write")) {
        false
    } else if matches!(
        mode_hint.as_deref(),
        Some("explore" | "plan" | "review" | "readonly")
    ) {
        true
    } else if !parsed_tools.is_empty() {
        !parsed_tools.iter().any(|t| is_tool_mutating(t))
    } else {
        // Safe by default: custom agents without explicit write permission are read-only
        true
    };

    let allowed_tools: Vec<String> = if parsed_tools.is_empty() {
        if read_only {
            PLAN_ALLOWED_TOOLS
                .iter()
                .map(|s| (*s).to_string())
                .collect()
        } else {
            CODE_ALLOWED_TOOLS
                .iter()
                .map(|s| (*s).to_string())
                .collect()
        }
    } else if read_only {
        parsed_tools
            .into_iter()
            .filter(|t| !is_tool_mutating(t))
            .collect()
    } else {
        parsed_tools
    };

    let body_clean = neutralize_prompt_injection_markers(body_raw);
    let system_prompt = if body_clean.is_empty() {
        format!(
            "You are custom subagent '{safe_name}'. {safe_desc}. {}",
            if read_only {
                "You are strictly read-only and must not modify files."
            } else {
                "Work strictly inside the active workspace."
            }
        )
    } else {
        body_clean
    };

    Ok(SubagentProfile {
        name: safe_name,
        description: safe_desc,
        read_only,
        allowed_tools,
        model_override,
        max_steps,
        mcp_servers,
        system_prompt,
        source: source.to_string(),
    })
}

/// Discovers built-in subagents (`explore`, `plan`, `review`, `code`) merged with custom
/// workspace profiles from `.androidcode/agents/*.md`, `.claude/agents/*.md`, and plugin agent dirs.
pub fn discover_subagent_profiles(
    workspace_root: &Path,
    extra_agent_dirs: &[PathBuf],
) -> Vec<SubagentProfile> {
    discover_subagent_profiles_inner(workspace_root, true, extra_agent_dirs)
}

/// `include_workspace_dirs = false` skips `workspace_root/.androidcode/agents` and
/// `workspace_root/.claude/agents` (a remote workspace has no local copy of them).
fn discover_subagent_profiles_inner(
    workspace_root: &Path,
    include_workspace_dirs: bool,
    extra_agent_dirs: &[PathBuf],
) -> Vec<SubagentProfile> {
    let mut by_name: BTreeMap<String, SubagentProfile> = BTreeMap::new();
    for builtin in builtin_subagent_profiles() {
        by_name.insert(builtin.name.to_ascii_lowercase(), builtin);
    }

    let ws_jail = WorkspaceJail::new(workspace_root.to_path_buf(), Vec::new()).ok();
    let workspace_dirs: Vec<PathBuf> = if include_workspace_dirs {
        vec![
            workspace_root.join(".androidcode").join("agents"),
            workspace_root.join(".claude").join("agents"),
        ]
    } else {
        Vec::new()
    };

    let mut candidate_dirs: Vec<(PathBuf, bool)> = Vec::new();
    for dir in extra_agent_dirs {
        candidate_dirs.push((dir.clone(), false));
    }
    for dir in workspace_dirs {
        candidate_dirs.push((dir, true));
    }

    for (dir, is_workspace_dir) in candidate_dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let extra_jail = if is_workspace_dir {
            None
        } else {
            WorkspaceJail::new(dir.clone(), Vec::new()).ok()
        };
        let mut paths: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("md"))
            })
            .collect();
        paths.sort();

        for path in paths {
            let resolved = if is_workspace_dir {
                if let Some(ref j) = ws_jail {
                    match j.resolve_in_workspace(&path) {
                        Ok(p) => p,
                        Err(_) => continue,
                    }
                } else {
                    path.clone()
                }
            } else if let Some(ref j) = extra_jail {
                match j.resolve_in_workspace(&path) {
                    Ok(p) => p,
                    Err(_) => continue,
                }
            } else {
                path.clone()
            };
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Ok(raw) = std::fs::read_to_string(&resolved) else {
                continue;
            };
            let source_label = if is_workspace_dir {
                path.strip_prefix(workspace_root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/")
            } else {
                path.to_string_lossy().to_string()
            };
            if let Ok(profile) = parse_custom_agent_markdown(&raw, stem, &source_label) {
                let key = profile.name.to_ascii_lowercase();
                // Built-in `explore` remains strictly read-only even if shadowed
                if key == "explore" && !profile.read_only {
                    continue;
                }
                by_name.insert(key, profile);
            }
        }
    }

    by_name.into_values().collect()
}

pub fn resolve_subagent_profile(
    workspace_root: &Path,
    role_or_name: &str,
    extra_agent_dirs: &[PathBuf],
) -> Option<SubagentProfile> {
    let target = role_or_name.trim().to_ascii_lowercase();
    discover_subagent_profiles(workspace_root, extra_agent_dirs)
        .into_iter()
        .find(|p| p.name.to_ascii_lowercase() == target)
}

/// Upper bound on remote agent markdown files read per lookup (each read is an SFTP round trip).
const MAX_REMOTE_AGENT_FILES: usize = 100;

/// FIX-4 (I-5): like [`discover_subagent_profiles`] for a workspace without `LOCAL_FS`. Custom
/// profiles (`.androidcode/agents/*.md`, `.claude/agents/*.md`) are read from the HOST through
/// `WorkspaceFs`; the local placeholder directory is never scanned. Built-in profiles and plugin
/// agent dirs belong to the app, so they still come from the app side.
pub async fn discover_subagent_profiles_remote(
    fs: &dyn ac_backend::WorkspaceFs,
    extra_agent_dirs: &[PathBuf],
) -> Vec<SubagentProfile> {
    let mut by_name: BTreeMap<String, SubagentProfile> =
        discover_subagent_profiles_inner(Path::new(""), false, extra_agent_dirs)
            .into_iter()
            .map(|p| (p.name.to_ascii_lowercase(), p))
            .collect();
    let mut reads = 0usize;
    for dir in [".androidcode/agents", ".claude/agents"] {
        let Ok(dir_path) = ac_backend::WsPath::parse(dir) else {
            continue;
        };
        let Ok(entries) = fs.list(&dir_path, 1).await else {
            continue;
        };
        let mut files: Vec<ac_backend::FsEntry> = entries
            .into_iter()
            .filter(|e| {
                !e.is_dir
                    && !e.is_symlink
                    && e.path.as_str().to_ascii_lowercase().ends_with(".md")
            })
            .collect();
        files.sort_by(|a, b| a.path.as_str().cmp(b.path.as_str()));
        for entry in files {
            if reads >= MAX_REMOTE_AGENT_FILES {
                return by_name.into_values().collect();
            }
            reads += 1;
            let rel = entry.path.as_str().to_string();
            let file_name = rel.rsplit('/').next().unwrap_or("");
            let stem = file_name
                .get(..file_name.len().saturating_sub(3))
                .unwrap_or(file_name);
            if stem.is_empty() {
                continue;
            }
            let Ok(bytes) = fs.read(&entry.path).await else {
                continue;
            };
            let raw = String::from_utf8_lossy(&bytes).into_owned();
            if let Ok(profile) = parse_custom_agent_markdown(&raw, stem, &rel) {
                let key = profile.name.to_ascii_lowercase();
                // Built-in `explore` remains strictly read-only even if shadowed
                if key == "explore" && !profile.read_only {
                    continue;
                }
                by_name.insert(key, profile);
            }
        }
    }
    by_name.into_values().collect()
}

pub async fn resolve_subagent_profile_remote(
    fs: &dyn ac_backend::WorkspaceFs,
    role_or_name: &str,
    extra_agent_dirs: &[PathBuf],
) -> Option<SubagentProfile> {
    let target = role_or_name.trim().to_ascii_lowercase();
    discover_subagent_profiles_remote(fs, extra_agent_dirs)
        .await
        .into_iter()
        .find(|p| p.name.to_ascii_lowercase() == target)
}

/// Multi-role Subagent Runner enforcing workspace jail, secret redaction, max recursion depth,
/// read-only inheritance, cancellation propagation, and parallel fan-out.
#[derive(Clone)]
pub struct SubagentRunner {
    workspace_id: String,
    workspace_root: PathBuf,
    forbidden_roots: Vec<PathBuf>,
    backend: Arc<dyn ExecutionBackend>,
    checkpoint_store: Arc<CheckpointStore>,
    approval_broker: ApprovalBroker,
    policy: ApprovalPolicy,
    preview_store: PreviewFeedbackStore,
    memory_store: MemoryStore,
    sel: Option<Arc<Mutex<SecurityEventLog>>>,
    llm: Arc<dyn LlmClient>,
    emitter: EventEmitter,
    current_depth: usize,
    max_depth: usize,
    parent_read_only: bool,
    extra_agent_dirs: Vec<PathBuf>,
    concurrency: AdaptiveConcurrencyController,
    subagent_cancels: Option<Arc<Mutex<HashMap<String, CancellationToken>>>>,
}

impl SubagentRunner {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        workspace_id: String,
        workspace_root: PathBuf,
        forbidden_roots: Vec<PathBuf>,
        backend: Arc<dyn ExecutionBackend>,
        checkpoint_store: Arc<CheckpointStore>,
        approval_broker: ApprovalBroker,
        policy: ApprovalPolicy,
        preview_store: PreviewFeedbackStore,
        memory_store: MemoryStore,
        sel: Option<Arc<Mutex<SecurityEventLog>>>,
        llm: Arc<dyn LlmClient>,
        emitter: EventEmitter,
    ) -> Self {
        let parent_read_only = policy.read_only_mode;
        Self {
            workspace_id,
            workspace_root,
            forbidden_roots,
            backend,
            checkpoint_store,
            approval_broker,
            policy,
            preview_store,
            memory_store,
            sel,
            llm,
            emitter,
            current_depth: 0,
            max_depth: MAX_SUBAGENT_DEPTH,
            parent_read_only,
            extra_agent_dirs: Vec::new(),
            concurrency: AdaptiveConcurrencyController::default(),
            subagent_cancels: None,
        }
    }

    pub fn with_cancel_registry(
        mut self,
        cancels: Arc<Mutex<HashMap<String, CancellationToken>>>,
    ) -> Self {
        self.subagent_cancels = Some(cancels);
        self
    }

    pub fn with_adaptive_concurrency(mut self, concurrency: AdaptiveConcurrencyController) -> Self {
        self.concurrency = concurrency;
        self
    }

    pub fn adaptive_concurrency(&self) -> &AdaptiveConcurrencyController {
        &self.concurrency
    }

    pub fn with_depth(mut self, current_depth: usize, max_depth: usize) -> Self {
        self.current_depth = current_depth;
        self.max_depth = max_depth.max(1);
        self
    }

    pub fn with_parent_read_only(mut self, read_only: bool) -> Self {
        self.parent_read_only = read_only;
        self
    }

    pub fn with_extra_agent_dirs(mut self, dirs: Vec<PathBuf>) -> Self {
        self.extra_agent_dirs = dirs;
        self
    }

    pub async fn run(
        &self,
        parent_turn_id: &str,
        request: &SubagentRequest,
        cfg: &ExploreSubagentConfig,
        cancel: CancellationToken,
    ) -> Result<SubagentOutcome, String> {
        self.run_with_context(parent_turn_id, None, None, request, cfg, cancel)
            .await
    }

    pub async fn run_with_context(
        &self,
        parent_turn_id: &str,
        parent_tool_call_id: Option<&str>,
        description: Option<&str>,
        request: &SubagentRequest,
        cfg: &ExploreSubagentConfig,
        cancel: CancellationToken,
    ) -> Result<SubagentOutcome, String> {
        if self.current_depth >= self.max_depth {
            return Err(format!(
                "Max subagent recursion depth ({}) exceeded (current depth={})",
                self.max_depth, self.current_depth
            ));
        }

        let resolved = if self
            .backend
            .capabilities()
            .contains(ac_backend::Capabilities::LOCAL_FS)
        {
            resolve_subagent_profile(&self.workspace_root, &request.role, &self.extra_agent_dirs)
        } else {
            let ws_ref = ac_backend::WorkspaceRef::new(
                self.workspace_id.clone(),
                self.workspace_root.clone(),
            );
            let fs = self.backend.workspace_fs(&ws_ref);
            resolve_subagent_profile_remote(fs.as_ref(), &request.role, &self.extra_agent_dirs)
                .await
        };
        let profile = resolved
            .ok_or_else(|| format!("Unknown subagent role or profile '{}'", request.role))?;

        if self.parent_read_only && !profile.read_only {
            return Err(format!(
                "Read-only parent session cannot spawn mutating subagent '{}'",
                profile.name
            ));
        }

        let _ = WorkspaceJail::new(self.workspace_root.clone(), self.forbidden_roots.clone())
            .map_err(|e| format!("subagent jail init failed: {e}"))?;

        let child_cancel = cancel.child_token();
        let subagent_id = format!("sub-{}-{}", profile.name, Uuid::now_v7());
        let parent_call_id = parent_tool_call_id.unwrap_or("").to_string();
        let title = description
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(redact_secrets)
            .unwrap_or_else(|| {
                let first_line = redact_secrets(&request.task)
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .unwrap_or(&profile.name)
                    .to_string();
                first_line.chars().take(72).collect()
            });

        if let Some(ref reg) = self.subagent_cancels {
            if let Ok(mut map) = reg.lock() {
                map.insert(subagent_id.clone(), child_cancel.clone());
            }
        }

        let model = request
            .model_override
            .clone()
            .or_else(|| profile.model_override.clone())
            .unwrap_or_else(|| cfg.model.clone());
        let child_turn_id = format!("subturn-{}", Uuid::now_v7());
        let child_mode = if profile.read_only {
            "explore".to_string()
        } else {
            "build".to_string()
        };

        // Create a real child SQLite session so ZCode's SubagentSessionSidePane can subscribe
        // to `subagent_id` and stream this subagent's own prompt, tool calls, and response live.
        let parent_sess = self
            .emitter
            .storage
            .get_session(&self.emitter.session_id)
            .ok()
            .flatten();
        let child_session_persisted = if let Some(ref ps) = parent_sess {
            let now = Utc::now().timestamp_millis();
            let child_rec = SessionRecord {
                id: subagent_id.clone(),
                workspace_id: ps.workspace_id.clone(),
                provider_profile_id: ps.provider_profile_id.clone(),
                model_id: model.clone(),
                title: title.clone(),
                state: "streaming".to_string(),
                last_seq_id: 0,
                input_tokens_total: 0,
                output_tokens_total: 0,
                cached_tokens_total: 0,
                saved_tokens_total: 0,
                context_window_limit: ps.context_window_limit,
                session_auto_approve_shell: !profile.read_only && ps.session_auto_approve_shell,
                updated_at_ms: now,
            };
            if self.emitter.storage.create_session(&child_rec).is_ok() {
                let _ = self
                    .emitter
                    .storage
                    .mark_session_as_subagent(&subagent_id, &self.emitter.session_id);
                true
            } else {
                false
            }
        } else {
            false
        };

        let child_emitter = if child_session_persisted {
            let ce = EventEmitter {
                session_id: subagent_id.clone(),
                storage: self.emitter.storage.clone(),
                tx: self.emitter.tx.clone(),
            };
            ce.emit(
                &child_turn_id,
                "user_prompt",
                session_event::Detail::UserPrompt(UserPromptRecorded {
                    text: redact_secrets(&request.task),
                    agent_mode: child_mode.clone(),
                    attachment_refs_json: Vec::new(),
                }),
            );
            ce.emit_state(&child_turn_id, SessionState::Streaming);
            Some(ce)
        } else {
            None
        };

        self.emitter.emit(
            parent_turn_id,
            "subagent",
            session_event::Detail::Subagent(SubagentEvent {
                subagent_id: subagent_id.clone(),
                role: profile.name.clone(),
                status: "started".to_string(),
                summary: title.clone(),
                parent_tool_call_id: parent_call_id.clone(),
                title: title.clone(),
            }),
        );

        let sub_policy = ApprovalPolicy {
            session_auto_approve_shell: if profile.read_only {
                false
            } else {
                self.policy.session_auto_approve_shell
            },
            read_only_mode: profile.read_only,
        };

        let dispatcher_emitter = child_emitter
            .clone()
            .unwrap_or_else(|| self.emitter.clone());
        let mut dispatcher = match ToolDispatcher::new(
            self.workspace_id.clone(),
            self.workspace_root.clone(),
            self.forbidden_roots.clone(),
            sub_policy,
            Arc::clone(&self.backend),
            Arc::clone(&self.checkpoint_store),
            self.approval_broker.clone(),
            self.preview_store.clone(),
            self.memory_store.clone(),
            None,
            self.sel.clone(),
            dispatcher_emitter,
        ) {
            Ok(d) => d,
            Err(e) => {
                if let Some(ref reg) = self.subagent_cancels {
                    if let Ok(mut map) = reg.lock() {
                        map.remove(&subagent_id);
                    }
                }
                if let Some(ref ce) = child_emitter {
                    ce.emit_state(&child_turn_id, SessionState::Error);
                }
                return Err(e);
            }
        };
        dispatcher.active_mode = child_mode;
        dispatcher.subagent_depth = self.current_depth + 1;
        dispatcher.begin_turn();

        let tools = tool_schemas_for_profile(&profile);
        let max_steps = request
            .max_steps
            .unwrap_or(profile.max_steps.min(cfg.max_steps.max(1)))
            .clamp(1, 16);

        let mut messages = vec![CanonicalMessage {
            role: CanonicalRole::User,
            blocks: vec![CanonicalContentBlock::Text(request.task.clone())],
        }];

        let mut steps_executed = 0usize;
        let mut blocked_mutating_attempts = 0usize;
        let mut tools_executed = Vec::new();
        let mut final_text = String::new();
        let mut was_cancelled = false;

        for _ in 0..max_steps {
            if child_cancel.is_cancelled() {
                was_cancelled = true;
                break;
            }
            steps_executed += 1;

            let req = ProviderRequest {
                preset_id: cfg.preset_id.clone(),
                api_type: cfg.api_type,
                base_url: cfg.base_url.clone(),
                model: model.clone(),
                auth: cfg.auth.clone(),
                session_id: Some(subagent_id.clone()),
                system_prompt: profile.system_prompt.clone(),
                messages: messages.clone(),
                tools: tools.clone(),
                temperature: Some(0.0),
                max_output_tokens: Some(4096),
                reasoning_effort: None,
                prompt_cache_enabled: true,
                extra_headers: cfg.extra_headers.clone(),
            };

            let mut rx = self.llm.spawn_stream(req, child_cancel.clone());
            let mut text_buf = String::new();
            let mut tool_accum: BTreeMap<usize, (String, String, String)> = BTreeMap::new();
            let mut finish_reason = FinishReason::Stop;

            while let Some(item_res) = tokio::select! {
                _ = child_cancel.cancelled() => {
                    was_cancelled = true;
                    None
                }
                item = rx.recv() => item,
            } {
                match item_res {
                    Ok(ProviderStreamItem::ReasoningDelta(r)) => {
                        if let Some(ref ce) = child_emitter {
                            if !r.is_empty() {
                                ce.emit(
                                    &child_turn_id,
                                    "assistant_delta",
                                    session_event::Detail::AssistantDelta(AssistantDelta {
                                        text_chunk: String::new(),
                                        reasoning_chunk: redact_secrets(&r),
                                        is_final: false,
                                    }),
                                );
                            }
                        }
                    }
                    Ok(ProviderStreamItem::TextDelta(t)) => {
                        text_buf.push_str(&t);
                        if let Some(ref ce) = child_emitter {
                            if !t.is_empty() {
                                ce.emit(
                                    &child_turn_id,
                                    "assistant_delta",
                                    session_event::Detail::AssistantDelta(AssistantDelta {
                                        text_chunk: redact_secrets(&t),
                                        reasoning_chunk: String::new(),
                                        is_final: false,
                                    }),
                                );
                            }
                        }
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
                    Ok(ProviderStreamItem::Done { finish_reason: fr }) => {
                        finish_reason = fr;
                        break;
                    }
                    Ok(_) => {}
                    Err(ac_providers::ProviderError::Cancelled) => {
                        was_cancelled = true;
                        break;
                    }
                    Err(e) => {
                        let safe_err = redact_secrets(&e.to_string());
                        if let Some(ref reg) = self.subagent_cancels {
                            if let Ok(mut map) = reg.lock() {
                                map.remove(&subagent_id);
                            }
                        }
                        if let Some(ref ce) = child_emitter {
                            ce.emit_state(&child_turn_id, SessionState::Error);
                        }
                        self.emitter.emit(
                            parent_turn_id,
                            "subagent",
                            session_event::Detail::Subagent(SubagentEvent {
                                subagent_id: subagent_id.clone(),
                                role: profile.name.clone(),
                                status: "failed".to_string(),
                                summary: format!("Subagent '{}' error: {safe_err}", profile.name),
                                parent_tool_call_id: parent_call_id.clone(),
                                title: title.clone(),
                            }),
                        );
                        return Err(format!("subagent '{}' LLM error: {safe_err}", profile.name));
                    }
                }
            }

            if was_cancelled {
                break;
            }

            if let Some(ref ce) = child_emitter {
                ce.emit(
                    &child_turn_id,
                    "assistant_delta",
                    session_event::Detail::AssistantDelta(AssistantDelta {
                        text_chunk: String::new(),
                        reasoning_chunk: String::new(),
                        is_final: true,
                    }),
                );
            }

            let mut assistant_blocks = Vec::new();
            if !text_buf.is_empty() {
                final_text = text_buf.clone();
                assistant_blocks.push(CanonicalContentBlock::Text(text_buf));
            }
            let tool_calls: Vec<(String, String, String)> = tool_accum
                .into_values()
                .map(|(id, name, args)| {
                    let cid = if id.is_empty() {
                        format!("sub_{}", Uuid::now_v7())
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
            messages.push(CanonicalMessage {
                role: CanonicalRole::Assistant,
                blocks: assistant_blocks,
            });

            if tool_calls.is_empty() && finish_reason != FinishReason::ToolUse {
                break;
            }

            let mut result_blocks = Vec::with_capacity(tool_calls.len());
            for (cid, name, args) in tool_calls {
                if child_cancel.is_cancelled() {
                    was_cancelled = true;
                    break;
                }
                let allowed = profile
                    .allowed_tools
                    .iter()
                    .any(|t| t.eq_ignore_ascii_case(&name))
                    && !(profile.read_only && is_tool_mutating(&name));
                if !allowed {
                    if is_tool_mutating(&name) || profile.read_only {
                        blocked_mutating_attempts += 1;
                    }
                    result_blocks.push(CanonicalContentBlock::ToolResult {
                        tool_use_id: cid,
                        content: format!(
                            "FORBIDDEN: Tool '{name}' is not permitted for subagent '{}' (read_only={}).",
                            profile.name, profile.read_only
                        ),
                        is_error: true,
                    });
                    continue;
                }
                tools_executed.push(name.clone());
                let exec_turn = if child_emitter.is_some() {
                    child_turn_id.as_str()
                } else {
                    parent_turn_id
                };
                let out = dispatcher
                    .execute_tool(exec_turn, &cid, &name, &args, child_cancel.clone())
                    .await;
                result_blocks.push(CanonicalContentBlock::ToolResult {
                    tool_use_id: cid,
                    content: redact_secrets(&out.content),
                    is_error: out.is_error,
                });
            }

            if was_cancelled {
                break;
            }

            messages.push(CanonicalMessage {
                role: CanonicalRole::User,
                blocks: result_blocks,
            });
        }

        if let Some(ref reg) = self.subagent_cancels {
            if let Ok(mut map) = reg.lock() {
                map.remove(&subagent_id);
            }
        }

        if !profile.read_only {
            dispatcher
                .finalize_turn_checkpoint(&format!("{parent_turn_id}-{subagent_id}"))
                .await;
        }

        let safe_summary = redact_secrets(&final_text);
        let status = if was_cancelled {
            "cancelled"
        } else {
            "completed"
        };

        if let Some(ref ce) = child_emitter {
            ce.emit_state(
                &child_turn_id,
                if was_cancelled {
                    SessionState::Cancelled
                } else {
                    SessionState::Idle
                },
            );
        }

        self.emitter.emit(
            parent_turn_id,
            "subagent",
            session_event::Detail::Subagent(SubagentEvent {
                subagent_id: subagent_id.clone(),
                role: profile.name.clone(),
                status: status.to_string(),
                summary: safe_summary.chars().take(240).collect(),
                parent_tool_call_id: parent_call_id,
                title,
            }),
        );

        Ok(SubagentOutcome {
            subagent_id,
            role: profile.name,
            read_only: profile.read_only,
            summary: safe_summary,
            steps_executed,
            tools_executed,
            blocked_mutating_attempts,
            cancelled: was_cancelled,
            depth: self.current_depth + 1,
        })
    }

    /// Fans out multiple subagent requests concurrently with isolated dispatchers,
    /// shared cancellation propagation, smooth WRR lane scheduling (`LaneScheduler`),
    /// and AIMD adaptive concurrency cap (`AdaptivePolicy::exec_cap`).
    pub async fn run_parallel(
        &self,
        parent_turn_id: &str,
        requests: Vec<SubagentRequest>,
        cfg: &ExploreSubagentConfig,
        cancel: CancellationToken,
    ) -> Vec<Result<SubagentOutcome, String>> {
        let total = requests.len();
        if total == 0 {
            return Vec::new();
        }

        // Smooth weighted round-robin interleaving across subagent role lanes
        let indexed: Vec<(usize, SubagentRequest)> = requests.into_iter().enumerate().collect();
        let ordered = self
            .concurrency
            .schedule_lanes(&indexed, |(_, req)| lane_key_for(Some(&req.role)));

        // AIMD dynamic concurrency ceiling (falls back to 1 when paused under pressure)
        let permit_cap = if self.concurrency.paused() {
            1
        } else {
            self.concurrency.exec_cap().max(1)
        };
        let semaphore = Arc::new(tokio::sync::Semaphore::new(permit_cap));

        let futs = ordered.into_iter().map(|(orig_idx, req)| {
            let runner = self.clone();
            let cfg_clone = cfg.clone();
            let turn = parent_turn_id.to_string();
            let tok = cancel.child_token();
            let sem = Arc::clone(&semaphore);
            async move {
                let res = match sem.acquire_owned().await {
                    Ok(_permit) => runner.run(&turn, &req, &cfg_clone, tok).await,
                    Err(_) => Err("adaptive concurrency semaphore closed".to_string()),
                };
                (orig_idx, res)
            }
        });

        let completed = join_all(futs).await;
        let mut results: Vec<Option<Result<SubagentOutcome, String>>> =
            (0..total).map(|_| None).collect();
        for (idx, res) in completed {
            if let Some(slot) = results.get_mut(idx) {
                *slot = Some(res);
            }
        }
        results
            .into_iter()
            .map(|opt| opt.unwrap_or_else(|| Err("subagent task did not complete".to_string())))
            .collect()
    }
}

/// Preserved strictly read-only `ExploreSubagent` facade for backwards compatibility.
pub struct ExploreSubagent {
    runner: SubagentRunner,
}

impl ExploreSubagent {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        workspace_id: String,
        workspace_root: PathBuf,
        forbidden_roots: Vec<PathBuf>,
        backend: Arc<dyn ExecutionBackend>,
        checkpoint_store: Arc<CheckpointStore>,
        preview_store: PreviewFeedbackStore,
        memory_store: MemoryStore,
        llm: Arc<dyn LlmClient>,
        emitter: EventEmitter,
    ) -> Self {
        let runner = SubagentRunner::new(
            workspace_id,
            workspace_root,
            forbidden_roots,
            backend,
            checkpoint_store,
            ApprovalBroker::default(),
            ApprovalPolicy {
                session_auto_approve_shell: false,
                read_only_mode: true,
            },
            preview_store,
            memory_store,
            None,
            llm,
            emitter,
        );
        Self { runner }
    }

    /// Runs an isolated, strictly read-only exploration loop. Any attempt by the LLM to call a
    /// mutating tool (`write_file`, `apply_patch`, `shell_exec`, etc.) is rejected immediately.
    pub async fn run(
        &self,
        parent_turn_id: &str,
        query: &str,
        cfg: &ExploreSubagentConfig,
        cancel: CancellationToken,
    ) -> Result<ExploreOutcome, String> {
        let req = SubagentRequest {
            role: "explore".to_string(),
            task: query.to_string(),
            max_steps: Some(cfg.max_steps),
            model_override: None,
        };
        let out = self.runner.run(parent_turn_id, &req, cfg, cancel).await?;
        Ok(ExploreOutcome {
            subagent_id: out.subagent_id,
            summary: out.summary,
            steps_executed: out.steps_executed,
            blocked_mutating_attempts: out.blocked_mutating_attempts,
        })
    }
}
