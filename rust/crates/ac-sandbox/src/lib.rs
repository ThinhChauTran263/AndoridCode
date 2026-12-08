pub mod credential_gate;
pub mod sel;

use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use credential_gate::{
    contains_potential_secret, neutralize_prompt_injection_markers, redact_diagnostic_log,
    redact_secrets,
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
];

const HIGH_RISK_SHELL_PATTERNS: &[&str] = &[
    "rm -rf",
    "rm -fr",
    "mkfs",
    "dd if=",
    ":(){:|:&};:",
    "chmod -R 777",
    "curl ",
    "wget ",
    "ssh ",
    "scp ",
    "nc ",
    "git push --force",
    "git reset --hard",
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

impl ApprovalPolicy {
    pub fn evaluate_tool(
        &self,
        tool_name: &str,
        command_or_path: &str,
        outside_workspace: bool,
    ) -> ApprovalRequirement {
        if READ_ONLY_TOOLS.contains(&tool_name) && !outside_workspace {
            return ApprovalRequirement::AutoApprove;
        }

        if self.read_only_mode {
            return ApprovalRequirement::Forbidden {
                reason: format!("tool '{tool_name}' blocked in read-only explore/plan mode"),
            };
        }

        if outside_workspace {
            return ApprovalRequirement::NeedsApproval {
                risk: RiskLevel::High,
                reason: format!("mutation outside active workspace: {command_or_path}"),
            };
        }

        if tool_name == "shell_exec" {
            let lower = command_or_path.to_ascii_lowercase();
            let high_risk = HIGH_RISK_SHELL_PATTERNS
                .iter()
                .any(|pat| lower.contains(pat))
                || is_dangerous_shell_argv(command_or_path);

            if high_risk {
                return ApprovalRequirement::NeedsApproval {
                    risk: RiskLevel::High,
                    reason: format!("high-risk shell command requires explicit approval: {command_or_path}"),
                };
            }

            if self.session_auto_approve_shell {
                return ApprovalRequirement::AutoApprove;
            }

            return ApprovalRequirement::NeedsApproval {
                risk: RiskLevel::Medium,
                reason: format!("shell command requires approval: {command_or_path}"),
            };
        }

        // In-workspace file edits (write_file, apply_patch, git_commit) auto-approve when protected by Checkpoint
        ApprovalRequirement::AutoApprove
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
    fn deepseek_path_boundary_and_escalation_policy_work() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("tmp");
        std::fs::create_dir_all(&nested).unwrap();
        assert!(
            is_temp_root_inside_workspace(
                dir.path().to_str().unwrap(),
                nested.to_str().unwrap()
            )
            .unwrap()
        );
        let notice = gated_sandbox_denial_notice("workspace-write", "command").unwrap();
        assert!(notice.contains("workspace-write"));
        assert!(notice.contains("sandbox_permissions"));
    }
}
