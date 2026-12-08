pub mod credential_gate;
pub mod sel;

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
pub use sel::{SecurityEventEntry, SecurityEventLog};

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
    "use_skill",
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

impl ApprovalPolicy {
    /// Compiles this `ApprovalPolicy` into a composable OpenCode `Policy` tree
    /// (`defaults -> session override -> read-only override`).
    pub fn to_opencode_policy(&self) -> Policy {
        let mut defaults = Vec::with_capacity(READ_ONLY_TOOLS.len() + 2);
        // In-workspace file edits auto-approve when protected by Checkpoint
        defaults.push(PermissionRule::new("*", "*", PermissionEffect::Allow));
        defaults.push(PermissionRule::new("shell_exec", "*", PermissionEffect::Ask));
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

    /// Evaluates a tool invocation using OpenCode's ReDoS-free `permission_policy` engine
    /// (`Policy::override_with`, `wildcard_match`, and optional `ManagedPolicyStatement`s)
    /// layered with ZCode's bash read-only argv checker and leak-free `RefusalDiagnostic`s.
    pub fn evaluate_with_rules(
        &self,
        tool_name: &str,
        command_or_path: &str,
        outside_workspace: bool,
        extra_rules: &[PermissionRule],
        managed_policies: &[ManagedPolicyStatement],
    ) -> ApprovalRequirement {
        let opts = EvaluateOptions::current_platform();

        // 1. Optional enterprise/managed policy statements (tool.use deny outranks everything)
        if !managed_policies.is_empty() {
            let req = ManagedToolRequest {
                action: tool_name.to_string(),
                resources: vec![command_or_path.to_string()],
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

        if self.read_only_mode {
            let base = format!("tool '{tool_name}' blocked in read-only explore/plan mode");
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
            return ApprovalRequirement::NeedsApproval {
                risk: RiskLevel::High,
                reason: format!("mutation outside active workspace: {command_or_path}"),
            };
        }

        if tool_name == "shell_exec" {
            let high_risk = HIGH_RISK_SHELL_GLOBS
                .iter()
                .any(|glob| wildcard_match(command_or_path, glob, true))
                || is_dangerous_shell_argv(command_or_path);

            if high_risk {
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
        }

        let decision = evaluate_permission_policy(&policy, tool_name, command_or_path, &opts);
        match decision.effect {
            PermissionEffect::Allow => ApprovalRequirement::AutoApprove,
            PermissionEffect::Ask => ApprovalRequirement::NeedsApproval {
                risk: RiskLevel::Medium,
                reason: format!("shell command requires approval: {command_or_path}"),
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

    pub fn evaluate_tool(
        &self,
        tool_name: &str,
        command_or_path: &str,
        outside_workspace: bool,
    ) -> ApprovalRequirement {
        self.evaluate_with_rules(tool_name, command_or_path, outside_workspace, &[], &[])
    }
}

/// Formats a DeepSeek Harness sandbox denial & escalation hint notice via the
/// `rust-anything`-gated `ac-ported-deepseek::escalation` engine.
pub fn gated_sandbox_denial_notice(mode: &str, subject: &str) -> Result<String, String> {
    let denial = ac_ported_deepseek::escalation::sandbox_denial_marker(mode.to_string())?;
    let hint = ac_ported_deepseek::escalation::escalation_hint_marker(subject.to_string())?;
    Ok(format!("{denial}\n{hint}"))
}

/// Evaluates a DeepSeek Harness sandbox escalation decision via the
/// `rust-anything`-gated `ac-ported-deepseek::sandbox_policy` engine.
pub fn gated_evaluate_escalation(input: serde_json::Value) -> Result<serde_json::Value, String> {
    ac_ported_deepseek::sandbox_policy::evaluate_escalation_decision(input)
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
