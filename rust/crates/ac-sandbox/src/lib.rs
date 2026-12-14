#![forbid(unsafe_code)]

pub mod credential_gate;
pub mod sel;
pub mod wave_cd;

use std::path::{Component, Path, PathBuf};

pub use ac_ported_opencode::permission_policy::{
    self, evaluate as evaluate_permission_policy, evaluate_all as evaluate_permission_policy_all,
    has_deny as policy_has_deny, is_action_denied, managed_decision, managed_save_denied,
    managed_tool_policy, reachable_effects, wildcard_match, EvaluateOptions, ManagedEffect,
    ManagedPolicyStatement, ManagedToolDecision, ManagedToolRequest, PermissionEffect,
    PermissionRule, Policy,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use credential_gate::{
    annotate_refusal, build_refusal_diagnostic, case_distinct_names, contains_potential_secret,
    format_annotated_refusal, has_unclosed_pem_header, neutralize_prompt_injection_markers,
    redact_diagnostic_log, redact_secrets, refusal_diagnostic, refusal_rule_id, sha256_hex,
    RefusalDiagnostic, RefusalSpanShape,
};
pub use sel::{
    SecurityEventEntry, SecurityEventLog, SelVerificationReport, DEFAULT_SEL_MAX_BYTES,
};
pub use wave_cd::{
    audit_bash_exfiltration, audit_bash_exfiltration_for_platform, auto_review_policy_text,
    builtin_denied_rule_count, builtin_denied_rule_ids, builtin_denied_rules, canonicalize_ip,
    check_env_credential_access, check_imds_access, clamp_session_mode, classify_crewmate_entry,
    command_value_names_self_endpoint, compute_effective_denied_patterns, contains_fixed_credential,
    decode_shell_hook_output, default_own_host_names, deny_pattern_matches,
    describe_dropped_grant, describe_new_grant, diagnose_oauth_url_credential,
    evaluate_auto_review_verdict, evaluate_hardened_shell_command,
    evaluate_hardened_shell_command_with_options, evaluate_person_only_exemption,
    exception_applies, floor_enforced_builtin_command_ids, fmt_grant_duration,
    git_publish_floor_tags, is_crewmate_folder_marker, is_git_publish, is_plain_zip_file,
    is_push_to_protected_branch, is_safe_user_regex, merge_hook_decisions, normalize_shell_command,
    oauth_url_contains_credential, operand_targets_self_literal, parse_auto_review_decision,
    parse_central_directory, project_auto_review_transcript, proxyjump_targets_self_literal,
    remote_forward_targets_self_literal, rm_wipe_targets, rm_wipe_targets_nested,
    scan_exfiltration_urls, self_floor_can_fire, shell_tokens, should_auto_review_call,
    validate_crewmate_part_name, vet_archive_bytes, vet_archive_bytes_with_limits,
    vet_crewmate_archive_bytes, vet_zip_inventory_bytes, vet_zip_inventory_file, windows_self_kill,
    ActivationResult, ArchiveVetError, ArchiveVetReport, CentralDirEntry, CrewmateEntryKind,
    CrewmateVetError, DeniedCommandRule, DroppedGrant, EocdInfo, HardenedShellDecision,
    HardenedShellVerdict, OAuthUrlCredentialDiagnostic, OAuthUrlShapeProfile, OverridePolicy,
    OverrideStatus, PersonAskEvent, PersonAskVerdict, RenewResult, SafetyOverride, SelAuditEntry,
    ZipInventoryRejected, ZipRejectReason, ADHOC_TTL_DEFAULT_SECS, DEFAULT_MAX_CDIR_ENTRY_BYTES,
    MAX_TTL_SECS, RENEW_GRACE_SECS, WORKBOOK_MAX_EXPANDED_BYTES, WORKBOOK_MAX_MEMBERS,
};

#[derive(Debug, Error)]
pub enum SandboxError {
    #[error("forbidden path access denied: {0}")]
    ForbiddenPath(String),
    #[error("path escapes active workspace: {0}")]
    WorkspaceEscape(String),
    #[error("command forbidden by security policy: {0}")]
    ForbiddenCommand(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RiskLevel {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApprovalRequirement {
    AutoApprove,
    NeedsApproval { risk: RiskLevel, reason: String },
    Forbidden { reason: String },
}

#[derive(Debug, Clone)]
pub struct WorkspaceJail {
    workspace_root: PathBuf,
    forbidden_roots: Vec<PathBuf>,
}

impl WorkspaceJail {
    pub fn new(workspace_root: PathBuf, forbidden_roots: Vec<PathBuf>) -> Result<Self, SandboxError> {
        let canonical_ws = std::fs::canonicalize(&workspace_root)?;
        let mut canonical_forbidden = Vec::with_capacity(forbidden_roots.len());
        for f in forbidden_roots {
            if f.exists() {
                canonical_forbidden.push(std::fs::canonicalize(&f)?);
            } else {
                canonical_forbidden.push(normalize_lexical(&f));
            }
        }
        Ok(Self {
            workspace_root: canonical_ws,
            forbidden_roots: canonical_forbidden,
        })
    }

    pub fn workspace_root(&self) -> &Path {
        &self.workspace_root
    }

    /// Checks via `ac_ported_deepseek::path_boundary::is_temp_root_inside_workspace` whether
    /// `temp_root` resides inside this jail's canonical workspace root.
    pub fn is_temp_root_inside(&self, temp_root: &Path) -> bool {
        let ws_str = self.workspace_root.to_string_lossy();
        let tmp_str = temp_root.to_string_lossy();
        is_temp_root_inside_workspace(&ws_str, &tmp_str).unwrap_or(false)
    }

    /// Validates that a temporary/spill directory lies strictly inside the active workspace
    /// and outside any forbidden internal roots using both `WorkspaceJail` and
    /// `ac_ported_deepseek::path_boundary`.
    pub fn resolve_temp_in_workspace(&self, candidate: &Path) -> Result<PathBuf, SandboxError> {
        let resolved = self.resolve_in_workspace(candidate)?;
        if resolved.exists() && !self.is_temp_root_inside(&resolved) {
            return Err(SandboxError::WorkspaceEscape(resolved.display().to_string()));
        }
        Ok(resolved)
    }

    /// Resolves a relative or absolute path safely, catching symlink escapes and protecting
    /// internal app state (`$FILES/db`, `$FILES/run`, keystores).
    pub fn resolve_in_workspace(&self, candidate: &Path) -> Result<PathBuf, SandboxError> {
        let joined = if candidate.is_absolute() {
            candidate.to_path_buf()
        } else {
            self.workspace_root.join(candidate)
        };

        let resolved = resolve_existing_ancestor(&joined)?;

        for forbidden in &self.forbidden_roots {
            if resolved.starts_with(forbidden) {
                return Err(SandboxError::ForbiddenPath(resolved.display().to_string()));
            }
        }

        if !resolved.starts_with(&self.workspace_root) {
            return Err(SandboxError::WorkspaceEscape(
                resolved.display().to_string(),
            ));
        }

        Ok(resolved)
    }
}

fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(p) => out.push(p.as_os_str()),
            Component::RootDir => out.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(s) => out.push(s),
        }
    }
    out
}

fn resolve_existing_ancestor(path: &Path) -> Result<PathBuf, SandboxError> {
    if path.exists() || std::fs::symlink_metadata(path).is_ok() {
        return Ok(std::fs::canonicalize(path)?);
    }
    let mut missing_tail = Vec::new();
    let mut cur = path;
    while !cur.exists() {
        if let Some(name) = cur.file_name() {
            missing_tail.push(name.to_os_string());
        } else {
            break;
        }
        match cur.parent() {
            Some(parent) => cur = parent,
            None => break,
        }
    }
    let mut base = if cur.exists() {
        std::fs::canonicalize(cur)?
    } else {
        normalize_lexical(cur)
    };
    for part in missing_tail.into_iter().rev() {
        if part == ".." {
            base.pop();
        } else if part != "." {
            base.push(part);
        }
    }
    Ok(base)
}

#[derive(Debug, Clone, Default)]
pub struct ApprovalPolicy {
    pub session_auto_approve_shell: bool,
    pub read_only_mode: bool,
}

const READ_ONLY_TOOLS: &[&str] = &[
    "read_file",
    "list_dir",
    "repo_map",
    "glob",
    "grep",
    "git_status",
    "git_diff",
    "git_log",
    "lsp_diagnostics",
    "preview_console_logs",
    "preview_screenshot",
    "todoread",
    "memory_query",
    "ask_user",
    "use_skill",
    "list_mcp_resources",
    "read_mcp_resource",
    "web_fetch",
    "web_search",
    "job_output",
    "job_list",
    "tool_search",
    "present",
    "read_image",
    "session_search",
    "session_read",
    "lsp",
    "open_document",
    "search_document",
    "team_task_list",
    "cron_list",
];

const HIGH_RISK_SHELL_GLOBS: &[&str] = &[
    "*rm -rf*",
    "*rm -fr*",
    "*mkfs*",
    "*dd if=*",
    "*:(){:|:&};:*",
    "*chmod -r 777*",
    "*curl *",
    "*wget *",
    "*ssh *",
    "*scp *",
    "*nc *",
    "*git push --force*",
    "*git reset --hard*",
];

const DEFAULT_SANDBOX_DENIAL_SIGNATURES: &[&str] = &[
    "operation not permitted",
    "permission denied",
    "read-only file system",
    "eacces",
    "eperm",
    "sandbox",
];

/// Evaluates shell command safety via the `rust-anything`-gated ZCode read-only bash
/// policy callbacks (`sed -i`, `tar`, `docker`, `xargs`, `unzip`, `jq`, `gh`, etc.).
pub fn is_dangerous_shell_argv(command: &str) -> bool {
    let tokens: Vec<String> = command.split_whitespace().map(str::to_string).collect();
    let Some(first) = tokens.first() else {
        return false;
    };
    let bin = first
        .rsplit('/')
        .next()
        .unwrap_or(first)
        .rsplit('\\')
        .next()
        .unwrap_or(first)
        .to_ascii_lowercase();
    let args: Vec<String> = tokens.into_iter().skip(1).collect();
    let cmd = command.to_string();
    use ac_ported_zcode::gated::bash_readonly_policy as bp;
    let check = match bin.as_str() {
        "sed" => bp::sed_command_is_dangerous(cmd, args),
        "jq" => bp::jq_command_is_dangerous(cmd, args),
        "date" => bp::date_command_is_dangerous(cmd, args),
        "ps" => bp::ps_command_is_dangerous(cmd, args),
        "pyright" => bp::pyright_command_is_dangerous(cmd, args),
        "man" => bp::man_command_is_dangerous(cmd, args),
        "lsof" => bp::lsof_command_is_dangerous(cmd, args),
        "tput" => bp::tput_command_is_dangerous(cmd, args),
        "ss" => bp::ss_command_is_dangerous(cmd, args),
        "test" | "[" => bp::test_command_is_dangerous(cmd, args),
        "xargs" => bp::xargs_command_is_dangerous(cmd, args),
        "gh" => bp::gh_command_is_dangerous(cmd, args),
        "docker" => bp::docker_command_is_dangerous(cmd, args),
        "zipinfo" => bp::zipinfo_command_is_dangerous(cmd, args),
        "unzip" => bp::unzip_command_is_dangerous(cmd, args),
        "findstr" => bp::findstr_command_is_dangerous(cmd, args),
        "where" => bp::where_command_is_dangerous(cmd, args),
        "xxd" => bp::xxd_command_is_dangerous(cmd, args),
        "uniq" => bp::uniq_command_is_dangerous(cmd, args),
        "tar" => bp::tar_command_is_dangerous(cmd, args),
        _ => return false,
    };
    check.unwrap_or(true)
}

/// Checks whether a candidate temporary directory lies inside a workspace root using
/// the `rust-anything`-gated DeepSeek canonical path-boundary engine.
pub fn is_temp_root_inside_workspace(workspace_root: &str, temp_root: &str) -> Result<bool, String> {
    ac_ported_deepseek::path_boundary::is_temp_root_inside_workspace(
        workspace_root.to_string(),
        temp_root.to_string(),
    )
}

/// Checks whether a shell/runner spawn error object represents a runner binary spawn failure
/// (`ENOENT`/`EACCES` on a usable workdir) via `ac_ported_deepseek::sandbox_diagnostics`.
pub fn is_runner_spawn_failure(
    error: serde_json::Value,
    runner_program: Option<&str>,
    workdir: &str,
) -> bool {
    ac_ported_deepseek::sandbox_diagnostics::is_runner_spawn_failure(
        error,
        runner_program.map(str::to_string),
        workdir.to_string(),
    )
    .unwrap_or(false)
}

/// Detects whether a failed process stderr matches known sandbox denial signatures via
/// `ac_ported_deepseek::sandbox_diagnostics::matches_signature`.
pub fn matches_sandbox_denial_signature(
    exit_code: Option<i32>,
    stderr: &str,
    extra_signatures: &[&str],
) -> bool {
    let code_val = match exit_code {
        Some(c) => serde_json::Value::from(c),
        None => serde_json::Value::Null,
    };
    let mut signatures: Vec<String> = DEFAULT_SANDBOX_DENIAL_SIGNATURES
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    signatures.extend(extra_signatures.iter().map(|s| (*s).to_string()));
    ac_ported_deepseek::sandbox_diagnostics::matches_signature(
        code_val,
        stderr.to_string(),
        signatures,
    )
    .unwrap_or(false)
}

/// Returns the human-readable sandbox permissions description for `mode` via
/// `ac_ported_deepseek::escalation::sandbox_permissions_description`.
pub fn sandbox_permissions_description(mode: &str) -> Result<String, String> {
    ac_ported_deepseek::escalation::sandbox_permissions_description(mode.to_string())
}

/// Formats a combined DeepSeek escalation notice + KiroCrew leak-free `RefusalDiagnostic`.
pub fn format_escalation_notice(
    mode: &str,
    subject: &str,
    rule_id: &str,
    raw_detail: &str,
) -> String {
    let base = gated_sandbox_denial_notice(mode, subject)
        .unwrap_or_else(|_| format!("Sandbox policy ({mode}) denied {subject}."));
    format_annotated_refusal(&base, rule_id, "sandbox_policy", raw_detail)
}

/// Result of parsing a shell command via `ac_ported_opencode::shell_ast` into individual
/// subcommands across pipes, chains (`&&`, `||`, `;`), subshells, and PowerShell pipelines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellCommandAnalysis {
    pub is_opaque: bool,
    pub opaque_reason: Option<String>,
    pub subcommands: Vec<String>,
    pub save_patterns: Vec<String>,
    pub directories: Vec<String>,
}

/// Splits a shell command into individual executable subcommands and referenced directories
/// using OpenCode's differential-gated `shell_ast` parser (`parse_shell` / `scan_power_shell`).
pub fn analyze_shell_command(command: &str, cwd: &str) -> ShellCommandAnalysis {
    let undef = serde_json::json!({ "$undefined": true });
    let parsed = ac_ported_opencode::shell_ast::parse_shell(
        command.to_string(),
        "/bin/bash".to_string(),
        cwd.to_string(),
        undef,
    );
    match parsed {
        Ok(val) if val.get("kind").and_then(serde_json::Value::as_str) == Some("parsed") => {
            let mut subcommands = Vec::new();
            let mut save_patterns = Vec::new();
            if let Some(arr) = val.get("commands").and_then(serde_json::Value::as_array) {
                for item in arr {
                    if let Some(res) = item.get("resource").and_then(serde_json::Value::as_str) {
                        let trimmed = res.trim();
                        if !trimmed.is_empty() {
                            subcommands.push(trimmed.to_string());
                        }
                    }
                    if let Some(save) = item.get("save").and_then(serde_json::Value::as_str) {
                        save_patterns.push(save.to_string());
                    }
                }
            }
            let directories = val
                .get("directories")
                .and_then(serde_json::Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(serde_json::Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            ShellCommandAnalysis {
                is_opaque: false,
                opaque_reason: None,
                subcommands,
                save_patterns,
                directories,
            }
        }
        Ok(val) => {
            let reason = val
                .get("reason")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("opaque-command")
                .to_string();
            ShellCommandAnalysis {
                is_opaque: true,
                opaque_reason: Some(reason),
                subcommands: Vec::new(),
                save_patterns: Vec::new(),
                directories: Vec::new(),
            }
        }
        Err(err) => ShellCommandAnalysis {
            is_opaque: true,
            opaque_reason: Some(err),
            subcommands: Vec::new(),
            save_patterns: Vec::new(),
            directories: Vec::new(),
        },
    }
}

/// Evaluates shell permission requests (including opaque `UnverifiableError` rejection when
/// shell deny rules are active) via `ac_ported_opencode::shell_ast::classify_shell_permissions`.
pub fn classify_shell_permissions_for_policy(
    command: &str,
    cwd: &str,
    has_shell_deny: bool,
) -> Result<serde_json::Value, String> {
    ac_ported_opencode::shell_ast::classify_shell_permissions(serde_json::json!({
        "command": command,
        "program": "/bin/bash",
        "cwd": cwd,
        "hasShellDeny": has_shell_deny,
    }))
}

/// Structured destructive-command impact assessment returned by `classify_blast_radius`,
/// powered by `ac_ported_deepseek::blast_radius` + `ac_ported_opencode::shell_ast`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlastRadiusAssessment {
    pub kind: String,
    pub impact: String,
    pub command: String,
    pub risk: RiskLevel,
    pub delete_target: Option<String>,
    pub dry_run_hints: Vec<String>,
}

fn build_dry_run_hints(kind: &str, delete_target: Option<&str>) -> Vec<String> {
    match kind {
        "delete" => {
            let target = delete_target.unwrap_or(".");
            vec![
                format!("du -sh {target}"),
                format!("find {target} -maxdepth 3"),
            ]
        }
        "reset" => vec!["git status --short".to_string(), "git diff --stat".to_string()],
        "clean" => vec!["git clean -nd".to_string()],
        "force-push" => vec!["git log --oneline HEAD..@{u}".to_string()],
        "migrate" => vec![
            "inspect pending migrations with dry-run/status flag before applying".to_string(),
        ],
        _ => Vec::new(),
    }
}

fn classify_single_blast_radius(cmd: &str) -> Option<BlastRadiusAssessment> {
    let raw = ac_ported_deepseek::blast_radius::classify_blast_radius(cmd.to_string())
        .ok()
        .flatten()?;
    let kind = raw
        .get("kind")
        .and_then(serde_json::Value::as_str)?
        .to_string();
    let impact = raw
        .get("what")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("destructive command")
        .to_string();
    let delete_target = if kind == "delete" {
        ac_ported_deepseek::blast_radius::extract_delete_target(cmd.to_string())
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
    } else {
        None
    };
    let dry_run_hints = build_dry_run_hints(&kind, delete_target.as_deref());
    Some(BlastRadiusAssessment {
        kind,
        impact,
        command: cmd.to_string(),
        risk: RiskLevel::High,
        delete_target,
        dry_run_hints,
    })
}

/// Classifies whether `cmd` (including any subcommand inside pipes/chains) is a destructive
/// command via `ac_ported_deepseek::blast_radius`, returning structured impact + dry-run hints.
pub fn classify_blast_radius(cmd: &str) -> Option<BlastRadiusAssessment> {
    let analysis = analyze_shell_command(cmd, ".");
    for sub in &analysis.subcommands {
        if let Some(found) = classify_single_blast_radius(sub) {
            return Some(found);
        }
    }
    classify_single_blast_radius(cmd)
}

/// Parses dry-run command output into a bounded Blast Radius impact report via
/// `ac_ported_deepseek::blast_radius::parse_blast_radius_report`.
pub fn parse_blast_radius_report(
    kind: &str,
    what: &str,
    command: &str,
    cwd: &str,
    primary_stdout: &str,
    secondary_stdout: Option<&str>,
) -> Result<serde_json::Value, String> {
    ac_ported_deepseek::blast_radius::parse_blast_radius_report(
        kind.to_string(),
        what.to_string(),
        command.to_string(),
        cwd.to_string(),
        primary_stdout.to_string(),
        secondary_stdout.map(str::to_string),
    )
}

/// Formats the canonical Blast Radius user-denial notice via
/// `ac_ported_deepseek::blast_radius::format_blast_radius_deny`.
pub fn format_blast_radius_deny(summary: &str) -> String {
    ac_ported_deepseek::blast_radius::format_blast_radius_deny(summary.to_string())
        .unwrap_or_else(|_| format!("Blast Radius held this command: {summary}."))
}

/// Returns true iff `path` is a workspace-relative plan artifact strictly inside
/// `.androidcode/plans/*` (no parent traversal, no absolute path, non-empty plan filename).
pub fn is_plan_artifact_path(path: &str) -> bool {
    let normalized = path.trim().replace('\\', "/");
    let mut trimmed = normalized.as_str();
    while let Some(rest) = trimmed.strip_prefix("./") {
        trimmed = rest;
    }
    if trimmed.is_empty() || trimmed.starts_with('/') {
        return false;
    }
    // Reject Windows drive-prefixed paths like `C:/...`
    if trimmed.as_bytes().get(1) == Some(&b':') {
        return false;
    }
    if trimmed.split('/').any(|seg| seg == "..") {
        return false;
    }
    match trimmed.strip_prefix(".androidcode/plans/") {
        Some(tail) => !tail.is_empty() && !tail.ends_with('/'),
        None => false,
    }
}

fn canonical_plan_transition_name(tool_name: &str) -> Option<&'static str> {
    match tool_name {
        "enter_plan_mode" | "EnterPlanMode" => {
            Some(ac_ported_zcode::gated::plan_mode_policy::ENTER_PLAN_MODE_TOOL_NAME)
        }
        "exit_plan_mode" | "ExitPlanMode" => {
            Some(ac_ported_zcode::gated::plan_mode_policy::EXIT_PLAN_MODE_TOOL_NAME)
        }
        _ => None,
    }
}

/// Evaluates `enter_plan_mode` / `exit_plan_mode` transitions via ZCode's differential-gated
/// `ac_ported_zcode::gated::plan_mode_policy::resolve_plan_mode_transition_permission`.
pub fn resolve_plan_mode_transition(
    tool_name: &str,
    active_mode: &str,
    plan_enabled: Option<bool>,
) -> Result<Option<serde_json::Value>, String> {
    let mapped = canonical_plan_transition_name(tool_name).unwrap_or(tool_name);
    let mut ctx = serde_json::json!({
        "toolName": mapped,
        "mode": active_mode,
    });
    if let Some(enabled) = plan_enabled {
        ctx["planEnabled"] = serde_json::Value::Bool(enabled);
    }
    ac_ported_zcode::gated::plan_mode_policy::resolve_plan_mode_transition_permission(ctx)
}

fn is_file_write_tool(tool_name: &str) -> bool {
    matches!(
        tool_name,
        "write_file" | "file_write" | "apply_patch" | "multi_edit" | "edit_file" | "file_edit"
    )
}

fn all_targets_are_plan_artifacts(command_or_path: &str) -> bool {
    let trimmed = command_or_path.trim();
    if trimmed.is_empty() {
        return false;
    }
    let parts: Vec<&str> = trimmed
        .split(", ")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    !parts.is_empty() && parts.into_iter().all(is_plan_artifact_path)
}

impl ApprovalPolicy {
    /// Compiles this `ApprovalPolicy` into a composable OpenCode `Policy` tree
    /// (`defaults -> session override -> read-only override`).
    pub fn to_opencode_policy(&self) -> Policy {
        let mut defaults = Vec::with_capacity(READ_ONLY_TOOLS.len() + 2);
        // In-workspace file edits auto-approve when protected by Checkpoint
        defaults.push(PermissionRule::new("*", "*", PermissionEffect::Allow));
        defaults.push(PermissionRule::new("shell_exec", "*", PermissionEffect::Ask));
        // MCP tools act on external services that no checkpoint can roll back, so they always ask.
        defaults.push(PermissionRule::new("mcp__*", "*", PermissionEffect::Ask));
        for &ro in READ_ONLY_TOOLS {
            defaults.push(PermissionRule::new(ro, "*", PermissionEffect::Allow));
        }

        let mut policy = Policy::from_rules(defaults);

        if self.session_auto_approve_shell {
            policy = policy.override_with(vec![PermissionRule::new(
                "shell_exec",
                "*",
                PermissionEffect::Allow,
            )]);
        }

        if self.read_only_mode {
            let mut ro_rules = vec![PermissionRule::new("*", "*", PermissionEffect::Deny)];
            for &ro in READ_ONLY_TOOLS {
                ro_rules.push(PermissionRule::new(ro, "*", PermissionEffect::Allow));
            }
            policy = policy.override_with(ro_rules);
        }

        policy
    }

    /// Evaluates a tool invocation using OpenCode's ReDoS-free `permission_policy` engine,
    /// `shell_ast` subcommand splitting, DeepSeek `blast_radius`, ZCode `plan_mode_policy`
    /// (allowing writes ONLY inside `.androidcode/plans/*` while in `plan` mode), and
    /// ZCode's bash read-only argv checker + leak-free `RefusalDiagnostic`s.
    pub fn evaluate_with_mode_and_rules(
        &self,
        tool_name: &str,
        command_or_path: &str,
        outside_workspace: bool,
        mode: Option<&str>,
        extra_rules: &[PermissionRule],
        managed_policies: &[ManagedPolicyStatement],
    ) -> ApprovalRequirement {
        let opts = EvaluateOptions::current_platform();
        let active_mode = mode.unwrap_or(if self.read_only_mode {
            "readonly"
        } else {
            "build"
        });

        // 0. ZCode `plan_mode_policy` transition tools (`enter_plan_mode` / `exit_plan_mode`)
        if canonical_plan_transition_name(tool_name).is_some() {
            let plan_flag = mode.map(|m| m.eq_ignore_ascii_case("plan"));
            if let Ok(Some(decision)) =
                resolve_plan_mode_transition(tool_name, active_mode, plan_flag)
            {
                let behavior = decision
                    .get("behavior")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("deny");
                let reason = decision
                    .get("reason")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("plan mode transition denied");
                let rule_id = decision
                    .get("ruleId")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("mode.plan.transition");
                return match behavior {
                    "allow" => ApprovalRequirement::AutoApprove,
                    _ => ApprovalRequirement::Forbidden {
                        reason: format_annotated_refusal(
                            &format!("{reason} [{rule_id}]"),
                            rule_id,
                            "plan_mode_policy",
                            tool_name,
                        ),
                    },
                };
            }
            return ApprovalRequirement::AutoApprove;
        }

        // 1. Optional enterprise/managed policy statements (tool.use deny outranks everything).
        //    For `shell_exec`, evaluate BOTH full command and EVERY AST-parsed subcommand!
        if !managed_policies.is_empty() {
            let mut resources = vec![command_or_path.to_string()];
            if tool_name == "shell_exec" {
                let analysis = analyze_shell_command(command_or_path, ".");
                for sub in analysis.subcommands {
                    if !resources.iter().any(|r| r == &sub) {
                        resources.push(sub);
                    }
                }
            }
            let req = ManagedToolRequest {
                action: tool_name.to_string(),
                resources,
                save: Vec::new(),
                metadata: None,
            };
            if let Some(decision) = managed_tool_policy(managed_policies, &req, &opts) {
                match decision {
                    ManagedToolDecision::Deny { message } => {
                        let base = message.unwrap_or_else(|| {
                            format!("tool '{tool_name}' denied by managed policy")
                        });
                        return ApprovalRequirement::Forbidden {
                            reason: format_annotated_refusal(
                                &base,
                                "managed-policy.deny",
                                "approval_policy",
                                command_or_path,
                            ),
                        };
                    }
                    ManagedToolDecision::Ask => {
                        return ApprovalRequirement::NeedsApproval {
                            risk: RiskLevel::Medium,
                            reason: format!("managed policy requires approval for '{tool_name}'"),
                        };
                    }
                }
            }
        }

        // 2. Composable OpenCode Policy evaluation (with optional workspace/session override rules)
        let mut policy = self.to_opencode_policy();
        if !extra_rules.is_empty() {
            policy = policy.override_with(extra_rules.to_vec());
        }

        if READ_ONLY_TOOLS.contains(&tool_name) && !outside_workspace {
            let rule = evaluate_permission_policy(&policy, tool_name, command_or_path, &opts);
            return match rule.effect {
                PermissionEffect::Allow => ApprovalRequirement::AutoApprove,
                PermissionEffect::Ask => ApprovalRequirement::NeedsApproval {
                    risk: RiskLevel::Low,
                    reason: format!("policy requires approval for '{tool_name}'"),
                },
                PermissionEffect::Deny => ApprovalRequirement::Forbidden {
                    reason: format_annotated_refusal(
                        &format!("tool '{tool_name}' denied by permission policy"),
                        "permission-policy.deny",
                        "approval_policy",
                        command_or_path,
                    ),
                },
            };
        }

        // 3. Plan mode policy: allows writing ONLY inside `.androidcode/plans/*` while blocking
        //    edits to workspace source files and blocking shell/external mutations.
        if active_mode.eq_ignore_ascii_case("plan") {
            if is_file_write_tool(tool_name)
                && !outside_workspace
                && all_targets_are_plan_artifacts(command_or_path)
            {
                if !extra_rules.is_empty() {
                    let custom_policy = Policy::from_rules(vec![PermissionRule::new(
                        "*",
                        "*",
                        PermissionEffect::Allow,
                    )])
                    .override_with(extra_rules.to_vec());
                    let rule =
                        evaluate_permission_policy(&custom_policy, tool_name, command_or_path, &opts);
                    if rule.effect == PermissionEffect::Deny {
                        return ApprovalRequirement::Forbidden {
                            reason: format_annotated_refusal(
                                &format!("tool '{tool_name}' denied by permission policy"),
                                "permission-policy.deny",
                                "approval_policy",
                                command_or_path,
                            ),
                        };
                    }
                }
                return ApprovalRequirement::AutoApprove;
            }
            let base = if is_file_write_tool(tool_name) {
                format!(
                    "tool '{tool_name}' forbidden in plan mode: writes are restricted strictly to '.androidcode/plans/*' (blocked '{command_or_path}')"
                )
            } else {
                format!("tool '{tool_name}' forbidden in plan mode")
            };
            return ApprovalRequirement::Forbidden {
                reason: format_annotated_refusal(
                    &base,
                    "mode.plan.write-restricted",
                    "plan_mode_policy",
                    command_or_path,
                ),
            };
        }

        if self.read_only_mode
            || active_mode.eq_ignore_ascii_case("explore")
            || active_mode.eq_ignore_ascii_case("ask")
            || active_mode.eq_ignore_ascii_case("readonly")
        {
            let base = format!("tool '{tool_name}' forbidden in read-only '{active_mode}' mode");
            return ApprovalRequirement::Forbidden {
                reason: format_annotated_refusal(
                    &base,
                    "readonly-mode.blocked",
                    "approval_policy",
                    command_or_path,
                ),
            };
        }

        if outside_workspace {
            if tool_name == "cd" {
                return ApprovalRequirement::Forbidden {
                    reason: format_annotated_refusal(
                        &format!("cd outside workspace jail is forbidden: '{command_or_path}'"),
                        "jail.cd-outside-workspace",
                        "approval_policy",
                        command_or_path,
                    ),
                };
            }
            return ApprovalRequirement::NeedsApproval {
                risk: RiskLevel::High,
                reason: format!("mutation outside active workspace: {command_or_path}"),
            };
        }

        // 4. Hardened shell security + Shell AST splitting + per-subcommand policy, high-risk, argv, and Blast Radius check
        if tool_name == "shell_exec" {
            let hardened = evaluate_hardened_shell_command(command_or_path);
            if hardened.has_hard_security_floor() {
                let reason = hardened.refusal_diagnostic.unwrap_or_else(|| {
                    format_annotated_refusal(
                        "shell command blocked by hardened exfiltration/self-protection floor",
                        "shell-security.hard-floor",
                        "shell_security",
                        command_or_path,
                    )
                });
                return ApprovalRequirement::Forbidden { reason };
            }

            let analysis = analyze_shell_command(command_or_path, ".");
            let has_shell_deny = policy_has_deny(&policy, "shell_exec");

            if analysis.is_opaque {
                let reason_tag = analysis
                    .opaque_reason
                    .as_deref()
                    .unwrap_or("dynamic-execution");
                if let Ok(classified) =
                    classify_shell_permissions_for_policy(command_or_path, ".", has_shell_deny)
                {
                    if classified.get("ok").and_then(serde_json::Value::as_bool) == Some(false) {
                        let msg = classified
                            .get("message")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("opaque shell command denied by shell deny policy");
                        return ApprovalRequirement::Forbidden {
                            reason: format_annotated_refusal(
                                msg,
                                "shell.unverifiable-opaque",
                                "approval_policy",
                                command_or_path,
                            ),
                        };
                    }
                }
                let base = format!(
                    "opaque/dynamic shell command ({reason_tag}) requires explicit approval: {command_or_path}"
                );
                return ApprovalRequirement::NeedsApproval {
                    risk: RiskLevel::High,
                    reason: format_annotated_refusal(
                        &base,
                        "shell.opaque",
                        "approval_policy",
                        command_or_path,
                    ),
                };
            }

            let subcommands: Vec<&str> = if analysis.subcommands.is_empty() {
                vec![command_or_path]
            } else {
                analysis.subcommands.iter().map(String::as_str).collect()
            };

            let mut any_ask: Option<String> = None;

            for sub in &subcommands {
                let sub_decision = evaluate_permission_policy(&policy, "shell_exec", sub, &opts);
                if sub_decision.effect == PermissionEffect::Deny {
                    return ApprovalRequirement::Forbidden {
                        reason: format_annotated_refusal(
                            &format!("shell subcommand '{sub}' denied by permission policy"),
                            "permission-policy.deny",
                            "approval_policy",
                            sub,
                        ),
                    };
                }

                if let Some(br) = classify_single_blast_radius(sub) {
                    let hints = if br.dry_run_hints.is_empty() {
                        String::new()
                    } else {
                        format!(" | dry-run: {}", br.dry_run_hints.join("; "))
                    };
                    let base = format!(
                        "Blast Radius [{}] ({}) requires explicit approval for subcommand `{}`{}",
                        br.kind, br.impact, br.command, hints
                    );
                    return ApprovalRequirement::NeedsApproval {
                        risk: RiskLevel::High,
                        reason: format_annotated_refusal(
                            &base,
                            "shell.blast-radius",
                            "approval_policy",
                            sub,
                        ),
                    };
                }

                let sub_high_risk = HIGH_RISK_SHELL_GLOBS
                    .iter()
                    .any(|glob| wildcard_match(sub, glob, true))
                    || is_dangerous_shell_argv(sub);

                if sub_high_risk {
                    let mut base = format!(
                        "high-risk shell subcommand requires explicit approval: {sub}"
                    );
                    if case_distinct_names(sub).is_some() {
                        base.push_str(ac_ported_kirocrew::security_diagnostics::CASE_NAME_HINT);
                    }
                    return ApprovalRequirement::NeedsApproval {
                        risk: RiskLevel::High,
                        reason: format_annotated_refusal(
                            &base,
                            "shell.high-risk",
                            "approval_policy",
                            sub,
                        ),
                    };
                }

                if sub_decision.effect == PermissionEffect::Ask && any_ask.is_none() {
                    any_ask = Some((*sub).to_string());
                }
            }

            // Defense-in-depth on full command string (e.g. fork bomb syntax or full-line deny)
            let full_decision =
                evaluate_permission_policy(&policy, "shell_exec", command_or_path, &opts);
            if full_decision.effect == PermissionEffect::Deny {
                return ApprovalRequirement::Forbidden {
                    reason: format_annotated_refusal(
                        "tool 'shell_exec' denied by permission policy",
                        "permission-policy.deny",
                        "approval_policy",
                        command_or_path,
                    ),
                };
            }
            if let Some(br) = classify_single_blast_radius(command_or_path) {
                let hints = if br.dry_run_hints.is_empty() {
                    String::new()
                } else {
                    format!(" | dry-run: {}", br.dry_run_hints.join("; "))
                };
                let base = format!(
                    "Blast Radius [{}] ({}) requires explicit approval: {}{}",
                    br.kind, br.impact, br.command, hints
                );
                return ApprovalRequirement::NeedsApproval {
                    risk: RiskLevel::High,
                    reason: format_annotated_refusal(
                        &base,
                        "shell.blast-radius",
                        "approval_policy",
                        command_or_path,
                    ),
                };
            }
            if HIGH_RISK_SHELL_GLOBS
                .iter()
                .any(|glob| wildcard_match(command_or_path, glob, true))
            {
                let mut base = format!(
                    "high-risk shell command requires explicit approval: {command_or_path}"
                );
                if case_distinct_names(command_or_path).is_some() {
                    base.push_str(ac_ported_kirocrew::security_diagnostics::CASE_NAME_HINT);
                }
                return ApprovalRequirement::NeedsApproval {
                    risk: RiskLevel::High,
                    reason: format_annotated_refusal(
                        &base,
                        "shell.high-risk",
                        "approval_policy",
                        command_or_path,
                    ),
                };
            }
            // Non-bypassable KiroCrew shell_security catch-all (obfuscated/nested rm wipe,
            // git publish protected-branch floor, and all 118 built-in denied command rules).
            if !hardened.allowed {
                let reason = hardened.refusal_diagnostic.unwrap_or_else(|| {
                    format_annotated_refusal(
                        "shell command denied by built-in hardened shell security rule",
                        "shell-security.denied",
                        "shell_security",
                        command_or_path,
                    )
                });
                return ApprovalRequirement::Forbidden { reason };
            }
            if let Some(ask_sub) = any_ask {
                return ApprovalRequirement::NeedsApproval {
                    risk: RiskLevel::Medium,
                    reason: format!("'shell_exec' requires approval: {ask_sub}"),
                };
            }
            return match full_decision.effect {
                PermissionEffect::Allow => ApprovalRequirement::AutoApprove,
                PermissionEffect::Ask => ApprovalRequirement::NeedsApproval {
                    risk: RiskLevel::Medium,
                    reason: format!("'shell_exec' requires approval: {command_or_path}"),
                },
                PermissionEffect::Deny => ApprovalRequirement::Forbidden {
                    reason: format_annotated_refusal(
                        "tool 'shell_exec' denied by permission policy",
                        "permission-policy.deny",
                        "approval_policy",
                        command_or_path,
                    ),
                },
            };
        }

        let decision = evaluate_permission_policy(&policy, tool_name, command_or_path, &opts);
        match decision.effect {
            PermissionEffect::Allow => ApprovalRequirement::AutoApprove,
            PermissionEffect::Ask => ApprovalRequirement::NeedsApproval {
                risk: RiskLevel::Medium,
                reason: format!("'{tool_name}' requires approval: {command_or_path}"),
            },
            PermissionEffect::Deny => ApprovalRequirement::Forbidden {
                reason: format_annotated_refusal(
                    &format!("tool '{tool_name}' denied by permission policy"),
                    "permission-policy.deny",
                    "approval_policy",
                    command_or_path,
                ),
            },
        }
    }

    /// Evaluates a tool invocation using OpenCode's ReDoS-free `permission_policy` engine
    /// (`Policy::override_with`, `wildcard_match`, and optional `ManagedPolicyStatement`s)
    /// layered with OpenCode `shell_ast`, DeepSeek `blast_radius`, ZCode bash read-only argv
    /// checker, ZCode `plan_mode_policy`, and leak-free `RefusalDiagnostic`s.
    pub fn evaluate_with_rules(
        &self,
        tool_name: &str,
        command_or_path: &str,
        outside_workspace: bool,
        extra_rules: &[PermissionRule],
        managed_policies: &[ManagedPolicyStatement],
    ) -> ApprovalRequirement {
        self.evaluate_with_mode_and_rules(
            tool_name,
            command_or_path,
            outside_workspace,
            None,
            extra_rules,
            managed_policies,
        )
    }

    pub fn evaluate_tool_in_mode(
        &self,
        tool_name: &str,
        command_or_path: &str,
        outside_workspace: bool,
        mode: &str,
    ) -> ApprovalRequirement {
        self.evaluate_with_mode_and_rules(
            tool_name,
            command_or_path,
            outside_workspace,
            Some(mode),
            &[],
            &[],
        )
    }

    pub fn evaluate_tool(
        &self,
        tool_name: &str,
        command_or_path: &str,
        outside_workspace: bool,
    ) -> ApprovalRequirement {
        self.evaluate_with_rules(tool_name, command_or_path, outside_workspace, &[], &[])
    }

    /// Activates an expiring YOLO safety-override grant via `ac_ported_kirocrew::safety_override`,
    /// bounded by `MAX_TTL_SECS` (24h) and enterprise `OverridePolicy` caps.
    /// When the grant is accepted, updates `self.session_auto_approve_shell = true`.
    pub fn grant_expiring_yolo(
        &mut self,
        override_state: &mut SafetyOverride,
        ttl_secs: Option<i64>,
        source: &str,
        now_mono: f64,
        activated_at_iso: &str,
    ) -> ActivationResult {
        let res = override_state.activate(source, ttl_secs, now_mono, activated_at_iso);
        if res.active {
            self.session_auto_approve_shell = true;
        }
        res
    }

    /// Renews an active YOLO grant or reactivates one that lapsed within the 5-minute grace window.
    pub fn renew_yolo(
        &mut self,
        override_state: &mut SafetyOverride,
        source: &str,
        now_mono: f64,
    ) -> RenewResult {
        let res = override_state.renew(source, now_mono);
        if res.renewed {
            self.session_auto_approve_shell = true;
        }
        res
    }

    /// Immediately revokes any active YOLO override and closes the 5-minute renew grace window.
    pub fn revoke_yolo(
        &mut self,
        override_state: &mut SafetyOverride,
        source: &str,
        now_mono: f64,
    ) {
        override_state.deactivate(source, now_mono);
        self.session_auto_approve_shell = false;
    }

    /// Returns the point-in-time YOLO grant status (performing lazy expiry if TTL elapsed).
    pub fn yolo_status(
        &self,
        override_state: &mut SafetyOverride,
        now_mono: f64,
    ) -> OverrideStatus {
        override_state.status(now_mono)
    }

    /// Evaluates a tool invocation while honoring an active expiring `SafetyOverride` YOLO grant
    /// AND enforcing non-bypassable person-only exemptions (`aws_first_use`, org web ask rules)
    /// and hardened `Forbidden` / `RiskLevel::High` floors.
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate_with_safety_override(
        &self,
        tool_name: &str,
        command_or_path: &str,
        outside_workspace: bool,
        mode: Option<&str>,
        extra_rules: &[PermissionRule],
        managed_policies: &[ManagedPolicyStatement],
        override_state: Option<&mut SafetyOverride>,
        now_mono: f64,
        person_event: Option<&PersonAskEvent>,
    ) -> ApprovalRequirement {
        let base = self.evaluate_with_mode_and_rules(
            tool_name,
            command_or_path,
            outside_workspace,
            mode,
            extra_rules,
            managed_policies,
        );
        let Some(ov) = override_state else {
            return base;
        };
        let default_event = PersonAskEvent {
            harness_tool_id: tool_name.to_string(),
            ..PersonAskEvent::default()
        };
        let ev = person_event.unwrap_or(&default_event);
        let exemption = evaluate_person_only_exemption(ev);
        match base {
            ApprovalRequirement::NeedsApproval { risk, reason } => {
                if exemption.requires_person() {
                    let note = if exemption.card_notice.is_empty() {
                        "Auto-approve not applied: person confirmation required by policy."
                            .to_string()
                    } else {
                        exemption.card_notice.clone()
                    };
                    return ApprovalRequirement::NeedsApproval {
                        risk,
                        reason: format!("{reason} ({note})"),
                    };
                }
                // High-risk destructive / blast-radius calls remain gated even under YOLO
                if risk == RiskLevel::High {
                    return ApprovalRequirement::NeedsApproval { risk, reason };
                }
                if ov.may_auto_approve(now_mono, ev) {
                    ApprovalRequirement::AutoApprove
                } else {
                    ApprovalRequirement::NeedsApproval { risk, reason }
                }
            }
            ApprovalRequirement::AutoApprove => {
                // Even if base policy auto-approved, person-only exemption MUST still hold for a human!
                if exemption.requires_person() {
                    let note = if exemption.card_notice.is_empty() {
                        "Auto-approve not applied: person confirmation required by policy."
                            .to_string()
                    } else {
                        exemption.card_notice.clone()
                    };
                    ApprovalRequirement::NeedsApproval {
                        risk: RiskLevel::Medium,
                        reason: note,
                    }
                } else {
                    ApprovalRequirement::AutoApprove
                }
            }
            other => other,
        }
    }

    /// Evaluates whether an elevated sandbox mode request can be granted relative to this
    /// policy's effective sandbox mode (`read-only` vs `workspace-write`).
    pub fn evaluate_escalation(
        &self,
        requested_mode: Option<&str>,
        justification: Option<&str>,
        subject: &str,
        approver_outcome: Option<&str>,
        workspace_root: Option<&Path>,
    ) -> Result<EscalationEvaluationResult, String> {
        let effective_mode = if self.read_only_mode {
            "read-only"
        } else {
            "workspace-write"
        };
        let input = EscalationEvaluationInput {
            requested_mode: requested_mode.map(str::to_string),
            effective_mode: effective_mode.to_string(),
            justification: justification.map(str::to_string),
            subject: subject.to_string(),
            has_approver: approver_outcome.is_some(),
            has_agent: true,
            approver_outcome: approver_outcome.map(str::to_string),
            environment_name: Some("AndroidCode Workspace".to_string()),
            environment_directory: workspace_root.map(|p| p.to_string_lossy().to_string()),
        };
        evaluate_sandbox_escalation(&input)
    }
}

/// Formats a DeepSeek Harness sandbox denial & escalation hint notice via the
/// `rust-anything`-gated `ac-ported-deepseek::escalation` engine.
pub fn gated_sandbox_denial_notice(mode: &str, subject: &str) -> Result<String, String> {
    let denial = ac_ported_deepseek::escalation::sandbox_denial_marker(mode.to_string())?;
    let hint = ac_ported_deepseek::escalation::escalation_hint_marker(subject.to_string())?;
    Ok(format!("{denial}\n{hint}"))
}

/// Structured diagnostic for process/runner spawn failures built on top of
/// `ac_ported_deepseek::sandbox_diagnostics::is_runner_spawn_failure`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunnerSpawnDiagnosis {
    pub is_runner_failure: bool,
    pub error_code: Option<String>,
    pub runner_program: Option<String>,
    pub workdir: String,
    pub message: String,
}

/// Diagnoses a `std::io::Error` encountered when spawning a command/runner process, classifying
/// whether the error is a runner binary spawn failure (`ENOENT`/`EACCES` on a valid workdir)
/// via `ac_ported_deepseek::sandbox_diagnostics::is_runner_spawn_failure`.
pub fn diagnose_runner_spawn_error(
    io_err: &std::io::Error,
    runner_program: Option<&str>,
    workdir: &Path,
) -> RunnerSpawnDiagnosis {
    let code = match io_err.kind() {
        std::io::ErrorKind::NotFound => Some("ENOENT"),
        std::io::ErrorKind::PermissionDenied => Some("EACCES"),
        _ => None,
    };
    let workdir_str = workdir.to_string_lossy().to_string();
    let mut err_obj = serde_json::json!({
        "message": io_err.to_string(),
    });
    if let Some(c) = code {
        err_obj["code"] = serde_json::Value::String(c.to_string());
    }
    if let Some(prog) = runner_program {
        err_obj["syscall"] = serde_json::Value::String(format!("spawn {prog}"));
        err_obj["path"] = serde_json::Value::String(prog.to_string());
    }
    let is_runner_failure = is_runner_spawn_failure(err_obj, runner_program, &workdir_str);
    RunnerSpawnDiagnosis {
        is_runner_failure,
        error_code: code.map(str::to_string),
        runner_program: runner_program.map(str::to_string),
        workdir: workdir_str,
        message: io_err.to_string(),
    }
}

/// Structured input for evaluating sandbox escalation requests via
/// `ac_ported_deepseek::sandbox_policy::evaluate_escalation_decision`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EscalationEvaluationInput {
    pub requested_mode: Option<String>,
    pub effective_mode: String,
    pub justification: Option<String>,
    pub subject: String,
    pub has_approver: bool,
    pub has_agent: bool,
    pub approver_outcome: Option<String>,
    pub environment_name: Option<String>,
    pub environment_directory: Option<String>,
}

/// Typed result of `evaluate_sandbox_escalation`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EscalationEvaluationResult {
    pub ok: bool,
    pub granted_mode: Option<String>,
    pub code: Option<String>,
    pub message: Option<String>,
    pub raw: serde_json::Value,
}

/// Evaluates a sandbox escalation request using the gated DeepSeek sandbox policy engine
/// (`ac_ported_deepseek::sandbox_policy::evaluate_escalation_decision`).
pub fn evaluate_sandbox_escalation(
    input: &EscalationEvaluationInput,
) -> Result<EscalationEvaluationResult, String> {
    let mut payload = serde_json::json!({
        "effectiveMode": input.effective_mode,
        "subject": input.subject,
        "hasApprover": input.has_approver,
        "hasAgent": input.has_agent,
    });
    if let Some(req_mode) = &input.requested_mode {
        payload["requestedMode"] = serde_json::Value::String(req_mode.clone());
    }
    if let Some(just) = &input.justification {
        payload["justification"] = serde_json::Value::String(just.clone());
    }
    if let Some(outcome) = &input.approver_outcome {
        payload["approverOutcome"] = serde_json::Value::String(outcome.clone());
    }
    if input.environment_name.is_some() || input.environment_directory.is_some() {
        payload["environment"] = serde_json::json!({
            "name": input.environment_name.clone().unwrap_or_default(),
            "directory": input.environment_directory.clone().unwrap_or_default(),
        });
    }

    let raw = gated_evaluate_escalation(payload)?;
    let ok = raw.get("ok").and_then(serde_json::Value::as_bool).unwrap_or(false);
    let granted_mode = raw
        .get("grantedMode")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    let code = raw
        .get("code")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    let message = raw
        .get("message")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    Ok(EscalationEvaluationResult {
        ok,
        granted_mode,
        code,
        message,
        raw,
    })
}

/// Evaluates a DeepSeek Harness sandbox escalation decision via the
/// `rust-anything`-gated `ac_ported_deepseek::sandbox_policy` engine.
pub fn gated_evaluate_escalation(input: serde_json::Value) -> Result<serde_json::Value, String> {
    ac_ported_deepseek::sandbox_policy::evaluate_escalation_decision(input)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedPermissionRulePayload {
    pub permission: String,
    pub pattern: String,
    pub effect: String,
}

pub fn permission_effect_to_str(effect: PermissionEffect) -> &'static str {
    match effect {
        PermissionEffect::Allow => "allow",
        PermissionEffect::Ask => "ask",
        PermissionEffect::Deny => "deny",
    }
}

pub fn parse_permission_effect(raw: &str) -> Option<PermissionEffect> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "allow" => Some(PermissionEffect::Allow),
        "ask" => Some(PermissionEffect::Ask),
        "deny" => Some(PermissionEffect::Deny),
        _ => None,
    }
}

pub fn rule_to_saved_payload(rule: &PermissionRule) -> SavedPermissionRulePayload {
    SavedPermissionRulePayload {
        permission: rule.action.clone(),
        pattern: rule.resource.clone(),
        effect: permission_effect_to_str(rule.effect).to_string(),
    }
}

pub fn rule_from_saved_payload(payload: &SavedPermissionRulePayload) -> Option<PermissionRule> {
    let effect = parse_permission_effect(&payload.effect)?;
    Some(PermissionRule::new(
        payload.permission.clone(),
        payload.pattern.clone(),
        effect,
    ))
}

pub fn save_permission_rules_to_json(rules: &[PermissionRule]) -> Result<String, SandboxError> {
    let payloads: Vec<SavedPermissionRulePayload> = rules.iter().map(rule_to_saved_payload).collect();
    serde_json::to_string_pretty(&payloads)
        .map_err(|e| SandboxError::Io(std::io::Error::other(format!("serialize permission rules: {e}"))))
}

pub fn load_permission_rules_from_json(raw: &str) -> Result<Vec<PermissionRule>, SandboxError> {
    let payloads: Vec<SavedPermissionRulePayload> = serde_json::from_str(raw)
        .map_err(|e| SandboxError::Io(std::io::Error::other(format!("parse permission rules: {e}"))))?;
    let mut rules = Vec::with_capacity(payloads.len());
    for p in payloads {
        if let Some(rule) = rule_from_saved_payload(&p) {
            rules.push(rule);
        }
    }
    Ok(rules)
}

/// Atomically persists `PermissionRule` entries to a JSON file using temp-file + rename.
pub fn save_permission_rules_file(path: &Path, rules: &[PermissionRule]) -> Result<(), SandboxError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = save_permission_rules_to_json(rules)?;
    let tmp_path = path.with_extension("json.tmp");
    std::fs::write(&tmp_path, json.as_bytes())?;
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
    std::fs::rename(&tmp_path, path)?;
    Ok(())
}

/// Loads persisted `PermissionRule` entries from a JSON file (returning empty Vec if absent).
pub fn load_permission_rules_file(path: &Path) -> Result<Vec<PermissionRule>, SandboxError> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = std::fs::read_to_string(path)?;
    load_permission_rules_from_json(&raw)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod gated_policy_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn zcode_bash_policy_flags_dangerous_in_place_and_archive_commands() {
        assert!(is_dangerous_shell_argv("sed -i s/a/b/ file.txt"));
        assert!(!is_dangerous_shell_argv("sed -n 1,5p file.txt"));
        assert!(is_dangerous_shell_argv("docker --host tcp://1.2.3.4:2375 ps"));
        assert!(is_dangerous_shell_argv("tar -xf archive.tar"));
        let policy = ApprovalPolicy {
            session_auto_approve_shell: true,
            read_only_mode: false,
        };
        assert!(matches!(
            policy.evaluate_tool("shell_exec", "sed -i s/foo/bar/ src/lib.rs", false),
            ApprovalRequirement::NeedsApproval { risk: RiskLevel::High, .. }
        ));
    }

    #[test]
    fn deepseek_path_boundary_diagnostics_and_escalation_policy_work() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("tmp");
        std::fs::create_dir_all(&nested).unwrap();
        let jail = WorkspaceJail::new(dir.path().to_path_buf(), Vec::new()).unwrap();
        assert!(jail.is_temp_root_inside(&nested));
        assert!(jail.resolve_temp_in_workspace(&nested).is_ok());

        let notice = format_escalation_notice("workspace-write", "command", "sandbox.denied", "cat /etc/shadow");
        assert!(notice.contains("workspace-write"));
        assert!(notice.contains("sandbox_permissions"));
        assert!(notice.contains("Refusal diagnostic: rule=sandbox.denied"));
        assert!(!notice.contains("/etc/shadow"));
        assert_eq!(refusal_rule_id(&notice), "sandbox.denied");

        assert!(matches_sandbox_denial_signature(
            Some(1),
            "EACCES: permission denied on /etc/hosts",
            &[]
        ));
        assert!(!matches_sandbox_denial_signature(Some(0), "permission denied", &[]));
        assert!(is_runner_spawn_failure(
            json!({"code": "ENOENT", "syscall": "spawn node", "path": "node"}),
            Some("node"),
            dir.path().to_str().unwrap(),
        ));
        assert!(sandbox_permissions_description("workspace-write").is_ok());
    }

    #[test]
    fn kirocrew_pem_scan_bare_secret_entropy_and_opencode_permission_policy_work() {
        // 1. O(n) PEM scan handles repeated unclosed headers safely and scrubs them
        let unclosed = format!(
            "{}-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEA1234567890abcdef\nplain_after\n",
            "-----BEGIN PRIVATE KEY-----\n".repeat(16)
        );
        assert!(has_unclosed_pem_header(&unclosed));
        let scrubbed_pem = redact_secrets(&unclosed);
        assert!(!scrubbed_pem.contains("BEGIN RSA PRIVATE KEY"));
        assert!(!scrubbed_pem.contains("MIIEowIBAAKCAQEA1234567890abcdef"));
        assert!(scrubbed_pem.contains("plain_after"));

        // 2. 7-gate bare 40-char AWS secret detector catches unlabelled secret & ignores git SHAs
        let bare_secret = "wJalrXUtnFEMI/K7MDENG/bPxRfiCYz9Q2K8H4M7";
        assert!(contains_potential_secret(bare_secret.as_bytes()));
        let scrubbed_bare = redact_secrets(&format!("secret={bare_secret}"));
        assert_eq!(scrubbed_bare, "secret=[REDACTED_SECRET]");
        let git_sha = "0123456789abcdef0123456789abcdef01234567";
        assert!(!contains_potential_secret(git_sha.as_bytes()));
        assert_eq!(redact_secrets(git_sha), git_sha);

        // 3. OpenCode permission_policy rule overrides & managed policy statements
        let policy = ApprovalPolicy {
            session_auto_approve_shell: true,
            read_only_mode: false,
        };
        let extra = vec![PermissionRule::new("write_file", "*.env", PermissionEffect::Deny)];
        assert!(matches!(
            policy.evaluate_with_rules("write_file", "prod.env", false, &extra, &[]),
            ApprovalRequirement::Forbidden { .. }
        ));
        assert_eq!(
            policy.evaluate_with_rules("write_file", "src/lib.rs", false, &extra, &[]),
            ApprovalRequirement::AutoApprove
        );

        let managed = vec![ManagedPolicyStatement {
            action: "tool.use".into(),
            resource: "shell_exec:npm publish *".into(),
            effect: ManagedEffect::Deny,
            message: Some("Publishing blocked by org policy".into()),
        }];
        let res = policy.evaluate_with_rules("shell_exec", "npm publish --access public", false, &[], &managed);
        assert!(matches!(res, ApprovalRequirement::Forbidden { ref reason } if reason.contains("org policy") && reason.contains("managed-policy.deny")));
    }
}
