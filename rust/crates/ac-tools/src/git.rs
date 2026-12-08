//! Git CLI wrapper (`git status --porcelain=v2 -z`, `git diff`, `git commit`) per ADR-08.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use ac_backend::{CommandSpec, ExecutionBackend, ProcessLimits};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GitFileStatus {
    pub relative_path: String,
    pub index_status: String,
    pub worktree_status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitStatusSummary {
    pub is_git_repo: bool,
    pub branch: String,
    pub changes: Vec<GitFileStatus>,
}

pub async fn git_status(
    backend: &dyn ExecutionBackend,
    workspace_root: &Path,
) -> Result<GitStatusSummary, String> {
    let spec = CommandSpec {
        program: "git".into(),
        args: vec![
            "status".into(),
            "--porcelain=v2".into(),
            "--branch".into(),
            "-z".into(),
        ],
        cwd: workspace_root.to_path_buf(),
        extra_env: BTreeMap::new(),
        timeout: Duration::from_secs(15),
        limits: ProcessLimits::default(),
    };
    let out = backend
        .exec_command(spec, CancellationToken::new())
        .await
        .map_err(|e| e.to_string())?;

    if out.exit_code != 0 {
        return Ok(GitStatusSummary {
            is_git_repo: false,
            branch: String::new(),
            changes: Vec::new(),
        });
    }

    let mut branch = String::from("HEAD");
    let mut changes = Vec::new();
    for entry in out.stdout.split('\0') {
        if entry.is_empty() {
            continue;
        }
        if let Some(b) = entry.strip_prefix("# branch.head ") {
            branch = b.to_string();
        } else if entry.starts_with("1 ") || entry.starts_with("2 ") {
            let parts: Vec<&str> = entry.splitn(9, ' ').collect();
            if parts.len() >= 9 {
                let xy = parts[1];
                let idx = xy.chars().next().unwrap_or('.').to_string();
                let wt = xy.chars().nth(1).unwrap_or('.').to_string();
                changes.push(GitFileStatus {
                    relative_path: parts[8].to_string(),
                    index_status: idx,
                    worktree_status: wt,
                });
            }
        } else if let Some(path) = entry.strip_prefix("? ") {
            changes.push(GitFileStatus {
                relative_path: path.to_string(),
                index_status: "?".into(),
                worktree_status: "?".into(),
            });
        }
    }

    Ok(GitStatusSummary {
        is_git_repo: true,
        branch,
        changes,
    })
}

pub async fn git_diff(
    backend: &dyn ExecutionBackend,
    workspace_root: &Path,
    relative_path: Option<&str>,
    staged: bool,
) -> Result<String, String> {
    let mut args = vec!["diff".into()];
    if staged {
        args.push("--cached".into());
    }
    if let Some(p) = relative_path {
        if !p.is_empty() {
            args.push("--".into());
            args.push(p.to_string());
        }
    }
    let spec = CommandSpec {
        program: "git".into(),
        args,
        cwd: workspace_root.to_path_buf(),
        extra_env: BTreeMap::new(),
        timeout: Duration::from_secs(15),
        limits: ProcessLimits::default(),
    };
    let out = backend
        .exec_command(spec, CancellationToken::new())
        .await
        .map_err(|e| e.to_string())?;
    Ok(out.stdout)
}

pub async fn git_commit(
    backend: &dyn ExecutionBackend,
    workspace_root: &Path,
    message: &str,
    paths: &[String],
) -> Result<(bool, String, String), String> {
    let mut add_args = vec!["add".into()];
    if paths.is_empty() {
        add_args.push("-A".into());
    } else {
        add_args.push("--".into());
        add_args.extend(paths.iter().cloned());
    }
    let add_out = backend
        .exec_command(
            CommandSpec {
                program: "git".into(),
                args: add_args,
                cwd: workspace_root.to_path_buf(),
                extra_env: BTreeMap::new(),
                timeout: Duration::from_secs(15),
                limits: ProcessLimits::default(),
            },
            CancellationToken::new(),
        )
        .await
        .map_err(|e| e.to_string())?;
    if add_out.exit_code != 0 {
        return Ok((false, String::new(), add_out.stderr));
    }

    let commit_out = backend
        .exec_command(
            CommandSpec {
                program: "git".into(),
                args: vec!["commit".into(), "-m".into(), message.to_string()],
                cwd: workspace_root.to_path_buf(),
                extra_env: BTreeMap::new(),
                timeout: Duration::from_secs(20),
                limits: ProcessLimits::default(),
            },
            CancellationToken::new(),
        )
        .await
        .map_err(|e| e.to_string())?;

    if commit_out.exit_code != 0 {
        return Ok((
            false,
            String::new(),
            format!("{}\n{}", commit_out.stdout, commit_out.stderr),
        ));
    }

    let rev = backend
        .exec_command(
            CommandSpec {
                program: "git".into(),
                args: vec!["rev-parse".into(), "--short".into(), "HEAD".into()],
                cwd: workspace_root.to_path_buf(),
                extra_env: BTreeMap::new(),
                timeout: Duration::from_secs(5),
                limits: ProcessLimits::default(),
            },
            CancellationToken::new(),
        )
        .await
        .map_err(|e| e.to_string())?;

    Ok((true, rev.stdout.trim().to_string(), commit_out.stdout))
}
