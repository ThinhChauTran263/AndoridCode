pub mod credential_gate;
pub mod sel;

use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use credential_gate::{
    contains_potential_secret, neutralize_prompt_injection_markers, redact_secrets,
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

#[derive(Debug, Clone)]
pub struct ApprovalPolicy {
    pub session_auto_approve_shell: bool,
    pub read_only_mode: bool,
}

impl Default for ApprovalPolicy {
    fn default() -> Self {
        Self {
            session_auto_approve_shell: false,
            read_only_mode: false,
        }
    }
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
                .any(|pat| lower.contains(pat));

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
