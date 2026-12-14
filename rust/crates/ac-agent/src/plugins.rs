#![forbid(unsafe_code)]
//! On-device Plugin & Lifecycle Hook Engine for AndroidCode.
//!
//! Discovers workspace plugins (`.androidcode/plugins/*/plugin.json`), user plugins, and
//! declarative hook definitions (`.androidcode/hooks.json`), merges them with mandatory
//! built-in safety hooks (credential pre-gate, bash read-only policy, secret redaction),
//! and evaluates hooks deterministically across `PreToolUse`, `PostToolUse`, `PrePrompt`,
//! `PostTurn`, and `OnCompact`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub use ac_ported_deepseek::hook_matcher::{
    matcher_diagnostic, matches_matcher, select_hook_groups, HookMatcherGroup,
    MatcherMode as HookMatcherMode,
};
pub use ac_ported_zcode::gated::hook_config::{
    build_workspace_hook_bundle_snapshot, identify_workspace_hook_script_path,
    resolve_workspace_hook_runtime_root, workspace_hook_review_item_id,
    CanonicalWorkspaceHookEntry, WorkspaceHookBundleSnapshot, WorkspaceHookDefinition,
    WorkspaceHookRuntimeRoot, WorkspaceHookScriptState, WorkspaceHookSourceInput,
    WorkspaceHooksConfig,
};
use ac_sandbox::{
    case_distinct_names, contains_potential_secret, format_annotated_refusal,
    is_dangerous_shell_argv, is_plan_artifact_path, neutralize_prompt_injection_markers,
    redact_secrets, sha256_hex, wildcard_match, SecurityEventLog, WorkspaceJail,
};
use chrono::Utc;
use regex::Regex;
use serde::{Deserialize, Serialize};

pub const MAX_AUDIT_ENTRIES: usize = 256;

/// A user-configured shell/process hook persisted by `Settings -> Hooks` (`hooks_state.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserCommandHook {
    pub id: String,
    pub event: String,
    #[serde(default)]
    pub matcher: Option<String>,
    #[serde(default = "default_hook_type")]
    pub hook_type: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default = "default_hook_timeout_secs")]
    pub timeout_secs: u64,
    #[serde(default = "default_true_bool")]
    pub enabled: bool,
}

fn default_hook_type() -> String {
    "command".to_string()
}

fn default_hook_timeout_secs() -> u64 {
    10
}

fn default_true_bool() -> bool {
    true
}

impl UserCommandHook {
    pub fn from_bridge_json(v: &serde_json::Value) -> Option<Self> {
        let obj = v.as_object()?;
        // Skip non-editable built-in projections that `loadHooks` returns
        if obj.get("editable").and_then(serde_json::Value::as_bool) == Some(false) {
            return None;
        }
        let command = obj
            .get("command")
            .and_then(serde_json::Value::as_str)?
            .trim()
            .to_string();
        if command.is_empty() {
            return None;
        }
        let id = obj
            .get("id")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| format!("user-hook-{}", sha256_hex(command.as_bytes())));
        let event = obj
            .get("event")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("PreToolUse")
            .trim()
            .to_string();
        let matcher = obj
            .get("matcher")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let hook_type = obj
            .get("type")
            .or_else(|| obj.get("hookType"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("command")
            .trim()
            .to_ascii_lowercase();
        let args = obj
            .get("args")
            .and_then(serde_json::Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let timeout_secs = obj
            .get("timeout")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(10)
            .clamp(1, 30);
        let enabled = obj
            .get("enabled")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(true);
        Some(Self {
            id,
            event,
            matcher,
            hook_type,
            command,
            args,
            timeout_secs,
            enabled,
        })
    }

    pub fn matches(&self, event: HookEvent, tool_name: Option<&str>, is_error: bool) -> bool {
        if !self.enabled {
            return false;
        }
        let norm_ev = self.event.trim().to_ascii_lowercase();
        let event_ok = match event {
            HookEvent::PreToolUse => {
                matches!(norm_ev.as_str(), "pretooluse" | "pre_tool_use")
            }
            HookEvent::PostToolUse => {
                if is_error && matches!(norm_ev.as_str(), "posttoolusefailure" | "post_tool_use_failure") {
                    true
                } else {
                    matches!(norm_ev.as_str(), "posttooluse" | "post_tool_use")
                }
            }
            HookEvent::PrePrompt => {
                matches!(
                    norm_ev.as_str(),
                    "userpromptsubmit" | "user_prompt_submit" | "preprompt" | "pre_prompt"
                )
            }
            HookEvent::PostTurn => {
                matches!(norm_ev.as_str(), "stop" | "postturn" | "post_turn")
            }
            HookEvent::OnCompact => {
                matches!(norm_ev.as_str(), "oncompact" | "on_compact" | "precompact" | "pre_compact")
            }
        };
        if !event_ok {
            return false;
        }
        if let Some(ref pat) = self.matcher {
            let trimmed = pat.trim();
            if !trimmed.is_empty() && trimmed != "*" {
                let Some(tname) = tool_name else {
                    return false;
                };
                if !tool_pattern_matches_with_mode(trimmed, tname, HookMatcherMode::ClaudeCode) {
                    return false;
                }
            }
        }
        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum HookEvent {
    #[serde(alias = "pre_tool_use", alias = "PreToolUse")]
    PreToolUse,
    #[serde(alias = "post_tool_use", alias = "PostToolUse")]
    PostToolUse,
    #[serde(alias = "pre_prompt", alias = "PrePrompt")]
    PrePrompt,
    #[serde(alias = "post_turn", alias = "PostTurn")]
    PostTurn,
    #[serde(alias = "on_compact", alias = "OnCompact")]
    OnCompact,
}

impl HookEvent {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PreToolUse => "PreToolUse",
            Self::PostToolUse => "PostToolUse",
            Self::PrePrompt => "PrePrompt",
            Self::PostTurn => "PostTurn",
            Self::OnCompact => "OnCompact",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum HookAction {
    Allow,
    Deny {
        reason: String,
    },
    InjectContext {
        text: String,
    },
    Redact {
        #[serde(default)]
        pattern: Option<String>,
        #[serde(default)]
        replacement: Option<String>,
    },
    Audit {
        tag: String,
        #[serde(default)]
        message: Option<String>,
    },
}

impl HookAction {
    pub fn kind_str(&self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Deny { .. } => "deny",
            Self::InjectContext { .. } => "inject_context",
            Self::Redact { .. } => "redact",
            Self::Audit { .. } => "audit",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookMatcher {
    /// Matches tool names: exact name, pipe-separated (`write_file|apply_patch`),
    /// wildcard (`mcp__*`, `*`), or regex prefixed with `re:`.
    #[serde(default)]
    pub tool_pattern: Option<String>,
    /// Optional regex matched against tool arguments (or prompt text in `PrePrompt`).
    #[serde(default)]
    pub arg_pattern: Option<String>,
    /// Optional regex matched against tool output in `PostToolUse`.
    #[serde(default)]
    pub output_pattern: Option<String>,
    /// Optional list of agent modes (`build`, `plan`, `explore`, `ask`, `goal`). Empty = all modes.
    #[serde(default)]
    pub modes: Vec<String>,
}

impl HookMatcher {
    pub fn matches(&self, ctx: &HookContext) -> bool {
        self.matches_with_mode(ctx, HookMatcherMode::ClaudeCode)
    }

    /// Evaluates this matcher using DeepSeek's `hook_matcher` dialect (`ClaudeCode` exact
    /// literal-pipe vs `Codex` unanchored regex, with safe invalid-regex containment).
    pub fn matches_with_mode(&self, ctx: &HookContext, mode: HookMatcherMode) -> bool {
        if !self.modes.is_empty()
            && !self
                .modes
                .iter()
                .any(|m| m.eq_ignore_ascii_case(ctx.agent_mode.trim()))
        {
            return false;
        }

        if let Some(ref tp) = self.tool_pattern {
            let Some(ref tool) = ctx.tool_name else {
                return false;
            };
            if !tool_pattern_matches_with_mode(tp, tool, mode) {
                return false;
            }
        }

        if let Some(ref ap) = self.arg_pattern {
            let hay = ctx
                .tool_args
                .as_deref()
                .or(ctx.prompt_text.as_deref())
                .unwrap_or("");
            if !matches_matcher(Some(ap), hay, HookMatcherMode::Codex) {
                return false;
            }
        }

        if let Some(ref op) = self.output_pattern {
            let hay = ctx.tool_output.as_deref().unwrap_or("");
            if !matches_matcher(Some(op), hay, HookMatcherMode::Codex) {
                return false;
            }
        }

        true
    }

    /// Validates configured tool/arg/output patterns via `ac_ported_deepseek::hook_matcher::matcher_diagnostic`.
    pub fn validate(&self, mode: HookMatcherMode) -> Vec<String> {
        let mut issues = Vec::new();
        if let Some(ref tp) = self.tool_pattern {
            let trimmed = tp.trim();
            if let Some(re_pat) = trimmed.strip_prefix("codex:") {
                if let Some(diag) = matcher_diagnostic(Some(re_pat), HookMatcherMode::Codex) {
                    issues.push(diag);
                }
            } else if let Some(re_pat) = trimmed.strip_prefix("re:") {
                if let Some(diag) = matcher_diagnostic(Some(re_pat), HookMatcherMode::Codex) {
                    issues.push(diag);
                }
            } else if !trimmed.contains('*') {
                if let Some(diag) = matcher_diagnostic(Some(trimmed), mode) {
                    issues.push(diag);
                }
            }
        }
        if let Some(ref ap) = self.arg_pattern {
            if let Some(diag) = matcher_diagnostic(Some(ap), HookMatcherMode::Codex) {
                issues.push(diag);
            }
        }
        if let Some(ref op) = self.output_pattern {
            if let Some(diag) = matcher_diagnostic(Some(op), HookMatcherMode::Codex) {
                issues.push(diag);
            }
        }
        issues
    }
}

/// Matches a tool name against a hook pattern supporting:
/// - `*` / empty (match-all)
/// - `codex:<regex>` or `re:<regex>` (Codex unanchored regex via `hook_matcher`)
/// - glob wildcards (`mcp__*`, `*_edit`) via ReDoS-free `ac_sandbox::wildcard_match`
/// - ClaudeCode literal-pipe (`write_file|apply_patch`) or regex (`^mcp__.*`) via `hook_matcher`
pub fn tool_pattern_matches_with_mode(
    pattern: &str,
    tool_name: &str,
    mode: HookMatcherMode,
) -> bool {
    let trimmed = pattern.trim();
    if trimmed.is_empty() || trimmed == "*" {
        return matches_matcher(Some("*"), tool_name, mode);
    }
    if let Some(re_pat) = trimmed.strip_prefix("codex:") {
        return matches_matcher(Some(re_pat), tool_name, HookMatcherMode::Codex);
    }
    if let Some(re_pat) = trimmed.strip_prefix("re:") {
        return matches_matcher(Some(re_pat), tool_name, HookMatcherMode::Codex);
    }
    if trimmed.contains('*') && !trimmed.starts_with('^') && !trimmed.contains(".*") {
        return trimmed
            .split('|')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .any(|p| wildcard_match(tool_name, p, true));
    }
    matches_matcher(Some(trimmed), tool_name, mode)
}

fn default_true() -> bool {
    true
}

fn default_priority() -> i32 {
    100
}

fn default_plugin_source_id() -> String {
    "hooks.json".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookRule {
    pub id: String,
    #[serde(default = "default_plugin_source_id")]
    pub plugin_id: String,
    pub event: HookEvent,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_priority")]
    pub priority: i32,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub matcher: HookMatcher,
    #[serde(flatten)]
    pub action: HookAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginSource {
    Builtin,
    Workspace,
    User,
}

impl PluginSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Builtin => "builtin",
            Self::Workspace => "workspace",
            Self::User => "user",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PluginManifestDisk {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default = "default_true")]
    enabled: bool,
    #[serde(default)]
    hooks: Vec<HookRule>,
    #[serde(default)]
    skills_dirs: Vec<String>,
    #[serde(default)]
    agents_dirs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct HooksFileDisk {
    #[serde(default)]
    hooks: Vec<HookRule>,
    #[serde(default)]
    workspace_hooks: Option<WorkspaceHooksConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub enabled: bool,
    pub source: PluginSource,
    pub root_dir: PathBuf,
    pub hook_count: usize,
    pub skills_dirs: Vec<PathBuf>,
    pub agents_dirs: Vec<PathBuf>,
    #[serde(default)]
    pub bundled_skills: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct HookContext {
    pub event: HookEvent,
    pub session_id: String,
    pub turn_id: String,
    pub agent_mode: String,
    pub tool_name: Option<String>,
    pub tool_args: Option<String>,
    pub tool_output: Option<String>,
    pub prompt_text: Option<String>,
    pub is_error: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HookAuditEntry {
    pub timestamp_ms: i64,
    pub hook_id: String,
    pub plugin_id: String,
    pub event: HookEvent,
    pub tag: String,
    pub message: String,
    pub tool_name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct HookEvalOutcome {
    pub allowed: bool,
    pub deny_reason: Option<String>,
    pub denied_by_hook: Option<String>,
    pub injected_contexts: Vec<String>,
    pub transformed_text: Option<String>,
    pub redacted: bool,
    pub audits: Vec<HookAuditEntry>,
    pub matched_hooks: Vec<String>,
}

impl HookEvalOutcome {
    fn allow_default() -> Self {
        Self {
            allowed: true,
            deny_reason: None,
            denied_by_hook: None,
            injected_contexts: Vec::new(),
            transformed_text: None,
            redacted: false,
            audits: Vec::new(),
            matched_hooks: Vec::new(),
        }
    }
}

/// Canonical alias for plugin & hook discovery/management.
pub type PluginRegistry = PluginHookEngine;

#[derive(Clone)]
pub struct PluginHookEngine {
    plugins: Vec<PluginManifest>,
    hooks: Vec<HookRule>,
    matcher_diagnostics: Vec<String>,
    workspace_hook_snapshot: Option<WorkspaceHookBundleSnapshot>,
    audit_log: Arc<Mutex<Vec<HookAuditEntry>>>,
    workspace_root: PathBuf,
    user_root: Option<PathBuf>,
}

impl PluginHookEngine {
    /// Discovers built-in safety hooks, optional user-level plugins/hooks (`<user_root>`),
    /// workspace plugins/hooks (`.androidcode/plugins/*/plugin.json`, `.androidcode/hooks.json`),
    /// and ZCode-compatible workspace hook trust bundles (`.androidcode/workspace-hooks.json`,
    /// `.zcode/config.json`, or `workspace_hooks` inside `.androidcode/hooks.json`).
    pub fn discover(workspace_root: &Path, user_root: Option<&Path>) -> Self {
        let mut plugins = vec![PluginManifest {
            id: "builtin:safety-core".to_string(),
            name: "AndroidCode Safety Core".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            description: "Built-in credential pre-gate, bash read-only policy, and secret redaction hooks.".to_string(),
            enabled: true,
            source: PluginSource::Builtin,
            root_dir: workspace_root.to_path_buf(),
            hook_count: 3,
            skills_dirs: Vec::new(),
            agents_dirs: Vec::new(),
            bundled_skills: Vec::new(),
        }];

        for builtin in crate::builtin_plugins::official_builtin_plugins() {
            let bundled_skills: Vec<String> =
                crate::builtin_plugins::bundled_skills_for_plugin(builtin.id)
                    .into_iter()
                    .map(|s| s.name.to_string())
                    .collect();
            plugins.push(PluginManifest {
                id: builtin.id.to_string(),
                name: builtin.name.to_string(),
                version: builtin.version.to_string(),
                description: builtin.description.to_string(),
                enabled: true,
                source: PluginSource::Builtin,
                root_dir: PathBuf::from(format!("builtin://{}", builtin.id)),
                hook_count: 0,
                skills_dirs: Vec::new(),
                agents_dirs: Vec::new(),
                bundled_skills,
            });
        }

        let mut hooks = builtin_safety_hook_descriptors();

        if let Some(u_root) = user_root {
            load_plugins_from_root(u_root, PluginSource::User, None, &mut plugins, &mut hooks);
            load_hooks_file(
                &u_root.join("hooks.json"),
                "user:hooks.json",
                None,
                &mut hooks,
            );
        }

        let ws_ac_dir = workspace_root.join(".androidcode");
        let jail = WorkspaceJail::new(workspace_root.to_path_buf(), Vec::new()).ok();
        load_plugins_from_root(
            &ws_ac_dir,
            PluginSource::Workspace,
            jail.as_ref(),
            &mut plugins,
            &mut hooks,
        );
        load_hooks_file(
            &ws_ac_dir.join("hooks.json"),
            "workspace:hooks.json",
            jail.as_ref(),
            &mut hooks,
        );

        sort_hooks(&mut hooks);
        let matcher_diagnostics = collect_matcher_diagnostics(&hooks);
        let workspace_hook_snapshot =
            discover_workspace_hook_trust_bundle(workspace_root, jail.as_ref());

        Self {
            plugins,
            hooks,
            matcher_diagnostics,
            workspace_hook_snapshot,
            audit_log: Arc::new(Mutex::new(Vec::new())),
            workspace_root: workspace_root.to_path_buf(),
            user_root: user_root.map(Path::to_path_buf),
        }
    }

    /// Re-scans workspace and user plugin/hook files while preserving audit history.
    pub fn reload(&mut self) {
        let fresh = Self::discover(&self.workspace_root, self.user_root.as_deref());
        self.plugins = fresh.plugins;
        self.hooks = fresh.hooks;
        self.matcher_diagnostics = fresh.matcher_diagnostics;
        self.workspace_hook_snapshot = fresh.workspace_hook_snapshot;
    }

    /// Programmatically registers an additional hook rule (sorted by priority).
    pub fn register_hook(&mut self, rule: HookRule) {
        for diag in rule.matcher.validate(HookMatcherMode::ClaudeCode) {
            self.matcher_diagnostics
                .push(format!("{}: {diag}", rule.id));
        }
        self.hooks.push(rule);
        sort_hooks(&mut self.hooks);
    }

    pub fn matcher_diagnostics(&self) -> &[String] {
        &self.matcher_diagnostics
    }

    pub fn workspace_hook_snapshot(&self) -> Option<&WorkspaceHookBundleSnapshot> {
        self.workspace_hook_snapshot.as_ref()
    }

    pub fn workspace_hook_bundle_digest(&self) -> Option<&str> {
        self.workspace_hook_snapshot
            .as_ref()
            .map(|s| s.bundle_digest.as_str())
    }

    /// Validates a ZCode workspace hook entry script via `ac_ported_zcode::gated::hook_config`
    /// and `WorkspaceJail`, rejecting path traversal, shell metacharacters, and escapes.
    pub fn validate_workspace_hook_script(
        &self,
        hook: &WorkspaceHookDefinition,
    ) -> Result<Option<PathBuf>, String> {
        let Some(rel) = identify_workspace_hook_script_path(hook, false) else {
            return Ok(None);
        };
        let jail = WorkspaceJail::new(self.workspace_root.clone(), Vec::new())
            .map_err(|e| format!("workspace jail error: {e}"))?;
        let resolved = jail
            .resolve_in_workspace(Path::new(&rel))
            .map_err(|e| format!("hook script rejected by workspace jail: {e}"))?;
        Ok(Some(resolved))
    }

    pub fn plugins(&self) -> &[PluginManifest] {
        &self.plugins
    }

    /// Finds a discovered plugin by ID or display name (case-insensitive).
    pub fn find_plugin(&self, query: &str) -> Option<&PluginManifest> {
        let trimmed = query.trim();
        let stripped = trimmed
            .strip_prefix("builtin:")
            .or_else(|| trimmed.strip_prefix("plugin:"))
            .unwrap_or(trimmed);
        self.plugins.iter().find(|p| {
            p.id.eq_ignore_ascii_case(trimmed)
                || p.id.eq_ignore_ascii_case(stripped)
                || p.name.eq_ignore_ascii_case(trimmed)
                || p.name.eq_ignore_ascii_case(stripped)
        })
    }

    pub fn hooks(&self) -> &[HookRule] {
        &self.hooks
    }

    pub fn audit_entries(&self) -> Vec<HookAuditEntry> {
        self.audit_log
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn plugin_skill_dirs(&self) -> Vec<PathBuf> {
        self.plugins
            .iter()
            .filter(|p| p.enabled)
            .flat_map(|p| p.skills_dirs.iter().cloned())
            .collect()
    }

    pub fn plugin_agent_dirs(&self) -> Vec<PathBuf> {
        self.plugins
            .iter()
            .filter(|p| p.enabled)
            .flat_map(|p| p.agents_dirs.iter().cloned())
            .collect()
    }

    fn record_audit(
        &self,
        entry: HookAuditEntry,
        outcome: &mut HookEvalOutcome,
        ctx: &HookContext,
        sel: Option<&Arc<Mutex<SecurityEventLog>>>,
    ) {
        if let Some(sel_arc) = sel {
            if let Ok(mut sel_guard) = sel_arc.lock() {
                let _ = sel_guard.append(
                    &format!("hook:{}", entry.tag),
                    &ctx.session_id,
                    entry.tool_name.as_deref().unwrap_or("session"),
                    &entry.message,
                    if outcome.allowed { "audit" } else { "deny" },
                );
            }
        }
        if let Ok(mut log) = self.audit_log.lock() {
            if log.len() >= MAX_AUDIT_ENTRIES {
                let drain = log.len() + 1 - MAX_AUDIT_ENTRIES;
                log.drain(..drain);
            }
            log.push(entry.clone());
        }
        outcome.audits.push(entry);
    }

    /// Evaluates built-in safety hooks and all matching user/workspace hooks for `ctx`.
    pub fn evaluate(
        &self,
        ctx: &HookContext,
        sel: Option<&Arc<Mutex<SecurityEventLog>>>,
    ) -> HookEvalOutcome {
        let mut outcome = HookEvalOutcome::allow_default();
        let mut working_text = match ctx.event {
            HookEvent::PostToolUse => ctx.tool_output.clone(),
            HookEvent::PrePrompt => ctx.prompt_text.clone(),
            _ => None,
        };

        // 1. Built-in non-bypassable safety hooks
        self.run_builtin_safety_hooks(ctx, &mut working_text, &mut outcome, sel);
        if !outcome.allowed {
            return outcome;
        }

        // 2. Declarative plugin & hooks.json rules in priority order
        for rule in &self.hooks {
            if !rule.enabled || rule.event != ctx.event || rule.plugin_id == "builtin:safety-core" {
                continue;
            }
            let effective_ctx = HookContext {
                tool_output: if ctx.event == HookEvent::PostToolUse {
                    working_text.clone()
                } else {
                    ctx.tool_output.clone()
                },
                prompt_text: if ctx.event == HookEvent::PrePrompt {
                    working_text.clone()
                } else {
                    ctx.prompt_text.clone()
                },
                ..ctx.clone()
            };
            if !rule.matcher.matches(&effective_ctx) {
                continue;
            }
            outcome.matched_hooks.push(rule.id.clone());

            match &rule.action {
                HookAction::Allow => {}
                HookAction::Deny { reason } => {
                    let safe_reason = redact_secrets(reason);
                    outcome.allowed = false;
                    outcome.deny_reason = Some(safe_reason.clone());
                    outcome.denied_by_hook = Some(rule.id.clone());
                    let entry = HookAuditEntry {
                        timestamp_ms: Utc::now().timestamp_millis(),
                        hook_id: rule.id.clone(),
                        plugin_id: rule.plugin_id.clone(),
                        event: ctx.event,
                        tag: "hook_deny".to_string(),
                        message: safe_reason,
                        tool_name: ctx.tool_name.clone(),
                    };
                    self.record_audit(entry, &mut outcome, ctx, sel);
                    return outcome;
                }
                HookAction::InjectContext { text } => {
                    let safe = neutralize_prompt_injection_markers(&redact_secrets(text.trim()));
                    if !safe.is_empty() {
                        outcome.injected_contexts.push(safe);
                    }
                }
                HookAction::Redact {
                    pattern,
                    replacement,
                } => {
                    if let Some(ref mut current) = working_text {
                        let repl = replacement.as_deref().unwrap_or("[REDACTED_BY_HOOK]");
                        let updated = if let Some(pat) = pattern.as_deref() {
                            match Regex::new(pat) {
                                Ok(re) => re.replace_all(current, repl).into_owned(),
                                Err(_) => current.clone(),
                            }
                        } else {
                            redact_secrets(current)
                        };
                        if updated != *current {
                            *current = updated;
                            outcome.redacted = true;
                        }
                    }
                }
                HookAction::Audit { tag, message } => {
                    let detail = message
                        .as_deref()
                        .map(redact_secrets)
                        .unwrap_or_else(|| {
                            format!(
                                "Hook '{}' observed {} on {:?}",
                                rule.id,
                                ctx.event.as_str(),
                                ctx.tool_name
                            )
                        });
                    let entry = HookAuditEntry {
                        timestamp_ms: Utc::now().timestamp_millis(),
                        hook_id: rule.id.clone(),
                        plugin_id: rule.plugin_id.clone(),
                        event: ctx.event,
                        tag: tag.clone(),
                        message: detail,
                        tool_name: ctx.tool_name.clone(),
                    };
                    self.record_audit(entry, &mut outcome, ctx, sel);
                }
            }
        }

        if outcome.redacted {
            outcome.transformed_text = working_text;
        }
        outcome
    }

    fn run_builtin_safety_hooks(
        &self,
        ctx: &HookContext,
        working_text: &mut Option<String>,
        outcome: &mut HookEvalOutcome,
        sel: Option<&Arc<Mutex<SecurityEventLog>>>,
    ) {
        match ctx.event {
            HookEvent::PreToolUse => {
                let tool = ctx.tool_name.as_deref().unwrap_or("");
                let args = ctx.tool_args.as_deref().unwrap_or("");

                // 1) Built-in credential pre-gate
                if contains_potential_secret(args.as_bytes()) {
                    outcome
                        .matched_hooks
                        .push("builtin:credential-pre-gate".to_string());
                    let is_outbound_shell = tool == "shell_exec" && is_outbound_shell_command(args);
                    let is_exfil_surface =
                        tool.starts_with("mcp__") || tool == "git_commit" || is_outbound_shell;

                    if is_exfil_surface {
                        let base_reason = format!(
                            "Credential pre-gate blocked potential secret exposure in '{tool}' arguments."
                        );
                        let reason = format_annotated_refusal(
                            &base_reason,
                            "credential-pre-gate.exfil",
                            "plugin_hook_engine",
                            args,
                        );
                        outcome.allowed = false;
                        outcome.deny_reason = Some(reason.clone());
                        outcome.denied_by_hook = Some("builtin:credential-pre-gate".to_string());
                        self.record_audit(
                            HookAuditEntry {
                                timestamp_ms: Utc::now().timestamp_millis(),
                                hook_id: "builtin:credential-pre-gate".to_string(),
                                plugin_id: "builtin:safety-core".to_string(),
                                event: HookEvent::PreToolUse,
                                tag: "credential_blocked".to_string(),
                                message: reason,
                                tool_name: Some(tool.to_string()),
                            },
                            outcome,
                            ctx,
                            sel,
                        );
                        return;
                    }

                    self.record_audit(
                        HookAuditEntry {
                            timestamp_ms: Utc::now().timestamp_millis(),
                            hook_id: "builtin:credential-pre-gate".to_string(),
                            plugin_id: "builtin:safety-core".to_string(),
                            event: HookEvent::PreToolUse,
                            tag: "credential_detected".to_string(),
                            message: format!(
                                "Credential pre-gate detected potential secret in '{tool}' arguments."
                            ),
                            tool_name: Some(tool.to_string()),
                        },
                        outcome,
                        ctx,
                        sel,
                    );
                }

                // 2) Built-in bash read-only & dangerous argv policy
                let mode_lower = ctx.agent_mode.trim().to_ascii_lowercase();
                let is_readonly_mode = matches!(mode_lower.as_str(), "plan" | "explore" | "ask");
                let allowed_plan_artifact_write = mode_lower == "plan"
                    && is_allowed_plan_artifact_write(tool, args);
                if is_readonly_mode && is_mutating_tool_name(tool) && !allowed_plan_artifact_write {
                    outcome
                        .matched_hooks
                        .push("builtin:bash-readonly-policy".to_string());
                    let base_reason = format!(
                        "Mutating tool '{}' is forbidden in read-only mode '{}'.",
                        tool, ctx.agent_mode
                    );
                    let reason = format_annotated_refusal(
                        &base_reason,
                        "readonly-mode.mutating-tool",
                        "plugin_hook_engine",
                        tool,
                    );
                    outcome.allowed = false;
                    outcome.deny_reason = Some(reason.clone());
                    outcome.denied_by_hook = Some("builtin:bash-readonly-policy".to_string());
                    self.record_audit(
                        HookAuditEntry {
                            timestamp_ms: Utc::now().timestamp_millis(),
                            hook_id: "builtin:bash-readonly-policy".to_string(),
                            plugin_id: "builtin:safety-core".to_string(),
                            event: HookEvent::PreToolUse,
                            tag: "readonly_blocked".to_string(),
                            message: reason,
                            tool_name: Some(tool.to_string()),
                        },
                        outcome,
                        ctx,
                        sel,
                    );
                    return;
                }

                if tool == "shell_exec" {
                    let cmd = extract_shell_command_from_args(args);
                    if is_dangerous_shell_argv(&cmd) || case_distinct_names(&cmd).is_some() {
                        outcome
                            .matched_hooks
                            .push("builtin:bash-readonly-policy".to_string());
                        self.record_audit(
                            HookAuditEntry {
                                timestamp_ms: Utc::now().timestamp_millis(),
                                hook_id: "builtin:bash-readonly-policy".to_string(),
                                plugin_id: "builtin:safety-core".to_string(),
                                event: HookEvent::PreToolUse,
                                tag: "dangerous_bash_argv".to_string(),
                                message: format!(
                                    "Bash policy flagged high-risk command: {}",
                                    redact_secrets(&cmd)
                                ),
                                tool_name: Some(tool.to_string()),
                            },
                            outcome,
                            ctx,
                            sel,
                        );
                    }
                }
            }
            HookEvent::PostToolUse => {
                // 3) Built-in secret redaction hook
                if let Some(ref mut text) = working_text {
                    if contains_potential_secret(text.as_bytes()) {
                        let scrubbed = redact_secrets(text);
                        if scrubbed != *text {
                            *text = scrubbed;
                            outcome.redacted = true;
                            outcome
                                .matched_hooks
                                .push("builtin:secret-redaction".to_string());
                            self.record_audit(
                                HookAuditEntry {
                                    timestamp_ms: Utc::now().timestamp_millis(),
                                    hook_id: "builtin:secret-redaction".to_string(),
                                    plugin_id: "builtin:safety-core".to_string(),
                                    event: HookEvent::PostToolUse,
                                    tag: "secret_redacted".to_string(),
                                    message: format!(
                                        "Scrubbed secret material from '{}' tool output.",
                                        ctx.tool_name.as_deref().unwrap_or("unknown")
                                    ),
                                    tool_name: ctx.tool_name.clone(),
                                },
                                outcome,
                                ctx,
                                sel,
                            );
                        }
                    }
                }
            }
            _ => {}
        }
    }

    pub fn format_plugins_report(&self) -> String {
        let builtin_count = self
            .plugins
            .iter()
            .filter(|p| p.source == PluginSource::Builtin)
            .count();
        let custom_count = self.plugins.len().saturating_sub(builtin_count);
        let mut out = format!(
            "Loaded plugins ({} total: {} built-in, {} workspace/user):\n",
            self.plugins.len(),
            builtin_count,
            custom_count
        );
        for p in &self.plugins {
            let state = if p.enabled { "enabled" } else { "disabled" };
            let skill_count = p.bundled_skills.len();
            let skills_label = if skill_count == 1 { "skill" } else { "skills" };
            out.push_str(&format!(
                "- {} ({}) v{} [{} | {}] ({} hooks, {} {}): {}\n",
                p.name,
                p.id,
                p.version,
                p.source.as_str(),
                state,
                p.hook_count,
                skill_count,
                skills_label,
                p.description
            ));
        }
        out.push_str("Use `/plugin <name>` or `/skill <name>` to activate a plugin's skill.");
        out
    }

    pub fn format_hooks_report(&self) -> String {
        let mut out = format!("Registered lifecycle hooks ({}):\n", self.hooks.len());
        for h in &self.hooks {
            let state = if h.enabled { "on" } else { "off" };
            let tool_scope = h.matcher.tool_pattern.as_deref().unwrap_or("*");
            out.push_str(&format!(
                "- [{}] {} ({}, prio={}, tool={}, action={}, plugin={}): {}\n",
                h.event.as_str(),
                h.id,
                state,
                h.priority,
                tool_scope,
                h.action.kind_str(),
                h.plugin_id,
                h.description
            ));
        }
        if let Some(ref snap) = self.workspace_hook_snapshot {
            out.push_str(&format!(
                "\nWorkspace hook trust bundle ({} entries, sha256={}):\n",
                snap.hooks.len(),
                snap.bundle_digest
            ));
            for entry in &snap.hooks {
                let script_info = match &entry.script_entry {
                    Some(se) => format!(" script={} ({:?})", se.path, se.state),
                    None => String::new(),
                };
                out.push_str(&format!(
                    "- [{}] {} (enabled={}, timeout={}ms){}\n",
                    entry.event,
                    entry.review_item_id,
                    entry.gates.configured_enabled,
                    entry.resolved_timeout_ms,
                    script_info
                ));
            }
        }
        if !self.matcher_diagnostics.is_empty() {
            out.push_str("\nHook matcher diagnostics:\n");
            for diag in &self.matcher_diagnostics {
                out.push_str(&format!("- {diag}\n"));
            }
        }
        let audits = self.audit_entries();
        if !audits.is_empty() {
            out.push_str(&format!("\nRecent hook audits ({}):\n", audits.len()));
            for a in audits.iter().rev().take(10) {
                out.push_str(&format!(
                    "- [{} | {}] {}: {}\n",
                    a.event.as_str(),
                    a.tag,
                    a.hook_id,
                    a.message
                ));
            }
        }
        out
    }
}

fn builtin_safety_hook_descriptors() -> Vec<HookRule> {
    vec![
        HookRule {
            id: "builtin:credential-pre-gate".to_string(),
            plugin_id: "builtin:safety-core".to_string(),
            event: HookEvent::PreToolUse,
            enabled: true,
            priority: -100,
            description: "Blocks credential exfiltration on MCP, git_commit, and outbound shell commands; audits secret sightings.".to_string(),
            matcher: HookMatcher::default(),
            action: HookAction::Audit {
                tag: "credential_pre_gate".to_string(),
                message: None,
            },
        },
        HookRule {
            id: "builtin:bash-readonly-policy".to_string(),
            plugin_id: "builtin:safety-core".to_string(),
            event: HookEvent::PreToolUse,
            enabled: true,
            priority: -90,
            description: "Enforces read-only tool restrictions in plan/explore/ask modes and audits dangerous bash argvs.".to_string(),
            matcher: HookMatcher::default(),
            action: HookAction::Audit {
                tag: "bash_readonly_policy".to_string(),
                message: None,
            },
        },
        HookRule {
            id: "builtin:secret-redaction".to_string(),
            plugin_id: "builtin:safety-core".to_string(),
            event: HookEvent::PostToolUse,
            enabled: true,
            priority: -80,
            description: "Scrubs leaked credentials and private keys from tool output before LLM visibility.".to_string(),
            matcher: HookMatcher::default(),
            action: HookAction::Redact {
                pattern: None,
                replacement: Some("[REDACTED_SECRET]".to_string()),
            },
        },
    ]
}

fn is_mutating_tool_name(tool: &str) -> bool {
    matches!(
        tool,
        "write_file"
            | "file_write"
            | "file_edit"
            | "edit_file"
            | "apply_patch"
            | "multi_edit"
            | "shell_exec"
            | "git_commit"
            | "todowrite"
            | "job_kill"
            | "revert_stage"
            | "revert_redo"
    ) || tool.starts_with("mcp__")
}

/// Checks whether a file-writing tool invocation strictly targets `.androidcode/plans/*`
/// artifacts under ZCode's `plan_mode_policy`.
fn is_allowed_plan_artifact_write(tool: &str, raw_args: &str) -> bool {
    if !matches!(
        tool,
        "write_file" | "file_write" | "file_edit" | "edit_file" | "multi_edit" | "apply_patch"
    ) {
        return false;
    }
    let Ok(v) = serde_json::from_str::<serde_json::Value>(raw_args) else {
        return false;
    };
    let mut paths: Vec<&str> = Vec::new();
    if let Some(p) = v
        .get("path")
        .or_else(|| v.get("file_path"))
        .and_then(serde_json::Value::as_str)
    {
        if !p.trim().is_empty() {
            paths.push(p);
        }
    }
    if let Some(patch_text) = v.get("patch").and_then(serde_json::Value::as_str) {
        for line in patch_text.lines() {
            let trimmed = line.trim();
            for prefix in [
                "*** Add File:",
                "*** Update File:",
                "*** Delete File:",
                "*** Move to:",
            ] {
                if let Some(rest) = trimmed.strip_prefix(prefix) {
                    let target = rest.trim();
                    if !target.is_empty() {
                        paths.push(target);
                    }
                }
            }
        }
    }
    !paths.is_empty() && paths.into_iter().all(is_plan_artifact_path)
}

fn extract_shell_command_from_args(raw_args: &str) -> String {
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(raw_args) {
        if let Some(cmd) = v.get("command").and_then(serde_json::Value::as_str) {
            return cmd.to_string();
        }
    }
    raw_args.to_string()
}

fn is_outbound_shell_command(raw_args: &str) -> bool {
    let cmd = extract_shell_command_from_args(raw_args).to_ascii_lowercase();
    cmd.contains("curl ")
        || cmd.contains("wget ")
        || cmd.contains("ssh ")
        || cmd.contains("scp ")
        || cmd.contains("nc ")
        || cmd.contains("http://")
        || cmd.contains("https://")
}

fn load_plugins_from_root(
    config_root: &Path,
    source: PluginSource,
    jail: Option<&WorkspaceJail>,
    plugins: &mut Vec<PluginManifest>,
    hooks: &mut Vec<HookRule>,
) {
    let plugins_dir = config_root.join("plugins");
    let Ok(entries) = std::fs::read_dir(&plugins_dir) else {
        return;
    };

    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();

    for dir in dirs {
        let manifest_path = dir.join("plugin.json");
        if !manifest_path.is_file() {
            continue;
        }
        let resolved_manifest = if let Some(j) = jail {
            match j.resolve_in_workspace(&manifest_path) {
                Ok(p) => p,
                Err(_) => continue,
            }
        } else {
            manifest_path
        };

        let Ok(raw) = std::fs::read_to_string(&resolved_manifest) else {
            continue;
        };
        let Ok(parsed) = serde_json::from_str::<PluginManifestDisk>(&raw) else {
            continue;
        };

        let fallback_id = dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("unnamed-plugin")
            .to_string();
        let plugin_id = parsed
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(fallback_id);
        let name = parsed
            .name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| plugin_id.clone());
        let version = parsed
            .version
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "0.1.0".to_string());
        let description = parsed
            .description
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Custom AndroidCode plugin".to_string());

        let hook_count = parsed.hooks.len();
        if parsed.enabled {
            for mut h in parsed.hooks {
                h.plugin_id = plugin_id.clone();
                if h.priority < 0 {
                    // User/workspace hooks cannot preempt built-in safety hooks (< 0)
                    h.priority = 0;
                }
                hooks.push(h);
            }
        }

        let skills_dirs: Vec<PathBuf> = parsed
            .skills_dirs
            .into_iter()
            .filter_map(|rel| {
                let candidate = dir.join(rel);
                if let Some(j) = jail {
                    j.resolve_in_workspace(&candidate).ok()
                } else {
                    Some(candidate)
                }
            })
            .collect();

        let agents_dirs: Vec<PathBuf> = parsed
            .agents_dirs
            .into_iter()
            .filter_map(|rel| {
                let candidate = dir.join(rel);
                if let Some(j) = jail {
                    j.resolve_in_workspace(&candidate).ok()
                } else {
                    Some(candidate)
                }
            })
            .collect();

        plugins.push(PluginManifest {
            id: plugin_id,
            name: neutralize_prompt_injection_markers(&name),
            version,
            description: neutralize_prompt_injection_markers(&description),
            enabled: parsed.enabled,
            source,
            root_dir: dir,
            hook_count,
            skills_dirs,
            agents_dirs,
            bundled_skills: Vec::new(),
        });
    }
}

fn load_hooks_file(
    path: &Path,
    plugin_id: &str,
    jail: Option<&WorkspaceJail>,
    hooks: &mut Vec<HookRule>,
) {
    if !path.is_file() {
        return;
    }
    let resolved = if let Some(j) = jail {
        match j.resolve_in_workspace(path) {
            Ok(p) => p,
            Err(_) => return,
        }
    } else {
        path.to_path_buf()
    };
    let Ok(raw) = std::fs::read_to_string(&resolved) else {
        return;
    };

    // Accept either `{ "hooks": [...] }` or a bare JSON array `[...]`
    let parsed_rules: Vec<HookRule> = if let Ok(wrapper) = serde_json::from_str::<HooksFileDisk>(&raw)
    {
        wrapper.hooks
    } else if let Ok(arr) = serde_json::from_str::<Vec<HookRule>>(&raw) {
        arr
    } else {
        return;
    };

    for mut rule in parsed_rules {
        if rule.plugin_id.trim().is_empty() || rule.plugin_id == "hooks.json" {
            rule.plugin_id = plugin_id.to_string();
        }
        if rule.priority < 0 {
            rule.priority = 0;
        }
        hooks.push(rule);
    }
}

fn sort_hooks(hooks: &mut [HookRule]) {
    hooks.sort_by(|a, b| {
        a.priority
            .cmp(&b.priority)
            .then_with(|| a.plugin_id.cmp(&b.plugin_id))
            .then_with(|| a.id.cmp(&b.id))
    });
}

fn collect_matcher_diagnostics(hooks: &[HookRule]) -> Vec<String> {
    let mut diags = Vec::new();
    for h in hooks {
        for msg in h.matcher.validate(HookMatcherMode::ClaudeCode) {
            diags.push(format!("{}: {msg}", h.id));
        }
    }
    diags
}

/// Discovers ZCode-compatible workspace hook configurations (`.androidcode/workspace-hooks.json`,
/// `.zcode/config.json`, or `workspace_hooks` inside `.androidcode/hooks.json`), validates script
/// paths inside `WorkspaceJail`, hashes direct entry scripts with SHA-256, and produces a
/// canonical `WorkspaceHookBundleSnapshot` via `ac_ported_zcode::gated::hook_config`.
fn discover_workspace_hook_trust_bundle(
    workspace_root: &Path,
    jail: Option<&WorkspaceJail>,
) -> Option<WorkspaceHookBundleSnapshot> {
    let candidates = [
        (
            workspace_root.join(".androidcode").join("workspace-hooks.json"),
            ".androidcode/workspace-hooks.json",
            false,
        ),
        (
            workspace_root.join(".androidcode").join("hooks.json"),
            ".androidcode/hooks.json",
            true,
        ),
        (
            workspace_root.join(".zcode").join("config.json"),
            ".zcode/config.json",
            false,
        ),
    ];

    let mut sources: Vec<WorkspaceHookSourceInput> = Vec::new();
    for (idx, (path, rel, embedded_in_hooks)) in candidates.iter().enumerate() {
        if !path.is_file() {
            continue;
        }
        let resolved = if let Some(j) = jail {
            match j.resolve_in_workspace(path) {
                Ok(p) => p,
                Err(_) => continue,
            }
        } else {
            path.clone()
        };
        let Ok(raw) = std::fs::read_to_string(&resolved) else {
            continue;
        };
        let parsed: Option<WorkspaceHooksConfig> = if *embedded_in_hooks {
            serde_json::from_str::<HooksFileDisk>(&raw)
                .ok()
                .and_then(|d| d.workspace_hooks)
        } else if let Ok(cfg) = serde_json::from_str::<WorkspaceHooksConfig>(&raw) {
            if cfg.events.is_empty() {
                // Also support `{ "hooks": { "enabled": ..., "events": ... } }` envelope
                serde_json::from_str::<serde_json::Value>(&raw)
                    .ok()
                    .and_then(|v| v.get("hooks").cloned())
                    .and_then(|h| serde_json::from_value::<WorkspaceHooksConfig>(h).ok())
                    .filter(|c| !c.events.is_empty())
            } else {
                Some(cfg)
            }
        } else {
            None
        };
        if let Some(hooks_cfg) = parsed {
            if !hooks_cfg.events.is_empty() {
                sources.push(WorkspaceHookSourceInput {
                    source_relative_path: (*rel).to_string(),
                    discovery_order: idx,
                    config_file_kind: (*rel).to_string(),
                    explicit_project_config: true,
                    editable: true,
                    hooks: hooks_cfg,
                });
            }
        }
    }

    if sources.is_empty() {
        return None;
    }

    let root_refs: Vec<Option<&WorkspaceHooksConfig>> =
        sources.iter().map(|s| Some(&s.hooks)).collect();
    let runtime_root = resolve_workspace_hook_runtime_root(&root_refs);

    let mut script_states: BTreeMap<String, WorkspaceHookScriptState> = BTreeMap::new();
    for (source_file_index, source) in sources.iter().enumerate() {
        for (event, matchers) in &source.hooks.events {
            for (matcher_index, matcher_cfg) in matchers.iter().enumerate() {
                for (hook_index, hook) in matcher_cfg.hooks.iter().enumerate() {
                    let review_id = workspace_hook_review_item_id(
                        source_file_index,
                        event,
                        matcher_index,
                        hook_index,
                    );
                    if let Some(script_rel) = identify_workspace_hook_script_path(hook, false) {
                        let state = match jail
                            .map(|j| j.resolve_in_workspace(Path::new(&script_rel)))
                            .unwrap_or_else(|| Ok(workspace_root.join(&script_rel)))
                        {
                            Ok(resolved_script) => {
                                if !resolved_script.exists() {
                                    WorkspaceHookScriptState::Missing
                                } else if resolved_script.is_file() {
                                    match std::fs::read(&resolved_script) {
                                        Ok(bytes) => WorkspaceHookScriptState::File {
                                            sha256: sha256_hex(&bytes),
                                        },
                                        Err(_) => WorkspaceHookScriptState::Unverifiable,
                                    }
                                } else {
                                    WorkspaceHookScriptState::Unverifiable
                                }
                            }
                            Err(_) => WorkspaceHookScriptState::Unverifiable,
                        };
                        script_states.insert(review_id, state);
                    }
                }
            }
        }
    }

    let ws_identity = workspace_root.to_string_lossy().replace('\\', "/");
    build_workspace_hook_bundle_snapshot(&ws_identity, &sources, &runtime_root, &script_states, false)
}
