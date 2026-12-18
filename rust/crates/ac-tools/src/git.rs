//! Git CLI wrapper (`git status --porcelain=v2 -z`, `git diff`, `git commit`) per ADR-08.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ac_backend::{CommandSpec, ExecutionBackend, FsError, ProcessLimits, WorkspaceFs, WsPath};
use ac_ported_zcode::gated::worktree_policy;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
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

/// Returns true if an `ExecutionBackend` error indicates the `git` binary is not installed
/// on this host (standard on stock Android without Termux or a Runtime Pack).
pub fn is_git_missing_error(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    lower.contains("no such file")
        || lower.contains("program not found")
        || lower.contains("not found")
        || lower.contains("cannot find the file")
        || lower.contains("enoent")
}

/// Probes whether a usable `git` executable is available on the target backend.
pub async fn probe_git_available(backend: &dyn ExecutionBackend, workspace_root: &Path) -> bool {
    let spec = CommandSpec {
        program: "git".into(),
        args: vec!["--version".into()],
        cwd: workspace_root.to_path_buf(),
        extra_env: BTreeMap::new(),
        timeout: Duration::from_secs(5),
        limits: ProcessLimits::default(),
    };
    matches!(
        backend.exec_command(spec, CancellationToken::new()).await,
        Ok(out) if out.exit_code == 0
    )
}

/// `git` arguments used by [`git_status`]; shared with the remote path (`WorkspaceFs::git_exec`).
pub fn git_status_args() -> Vec<String> {
    vec![
        "status".into(),
        "--porcelain=v2".into(),
        "--branch".into(),
        "-z".into(),
    ]
}

pub async fn git_status(
    backend: &dyn ExecutionBackend,
    workspace_root: &Path,
) -> Result<GitStatusSummary, String> {
    let spec = CommandSpec {
        program: "git".into(),
        args: git_status_args(),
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
    Ok(parse_git_status_porcelain_v2(&out.stdout))
}

/// Pure parser for `git status --porcelain=v2 --branch -z` output of a successful run (P2-03:
/// shared by the local backend path and the remote `WorkspaceFs::git_exec` path).
pub fn parse_git_status_porcelain_v2(stdout: &str) -> GitStatusSummary {
    let mut branch = String::from("HEAD");
    let mut changes = Vec::new();
    for entry in stdout.split('\0') {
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

    GitStatusSummary {
        is_git_repo: true,
        branch,
        changes,
    }
}

/// `git` arguments used by [`git_diff`]; shared with the remote path (`WorkspaceFs::git_exec`).
pub fn git_diff_args(relative_path: Option<&str>, staged: bool) -> Vec<String> {
    let mut args = vec!["diff".to_string()];
    if staged {
        args.push("--cached".into());
    }
    if let Some(p) = relative_path {
        if !p.is_empty() {
            args.push("--".into());
            args.push(p.to_string());
        }
    }
    args
}

pub async fn git_diff(
    backend: &dyn ExecutionBackend,
    workspace_root: &Path,
    relative_path: Option<&str>,
    staged: bool,
) -> Result<String, String> {
    let spec = CommandSpec {
        program: "git".into(),
        args: git_diff_args(relative_path, staged),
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

/// One Git worktree entry parsed via `ac_ported_zcode::gated::worktree_policy::parse_worktree_list_porcelain`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorktreeEntry {
    pub path: String,
    pub head: Option<String>,
    pub branch: Option<String>,
    pub bare: bool,
    pub prunable: bool,
}

/// Options for creating a new Git worktree respecting `.worktreeinclude` copy rules.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorktreeCreateOptions {
    pub worktree_path: PathBuf,
    pub branch: Option<String>,
    pub start_ref: Option<String>,
    pub create_branch: bool,
    pub apply_worktree_include: bool,
}

/// Outcome of [`git_worktree_create`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorktreeCreateResult {
    pub path: String,
    pub branch: Option<String>,
    pub copied_included_files: Vec<String>,
    pub warnings: Vec<String>,
}

/// Options for removing a Git worktree gated by `worktree_policy::evaluate_worktree_removal_policy`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorktreeRemoveOptions {
    pub worktree_path: PathBuf,
    pub force: bool,
    pub has_active_terminals: bool,
    pub active_task_ids: Vec<String>,
    pub confirmed_task_ids: Vec<String>,
    pub busy_session_ids: Vec<String>,
    pub source_missing: bool,
    pub leftover: bool,
}

/// Outcome of [`git_worktree_remove`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorktreeRemoveResult {
    pub removed: bool,
    pub worktree_path: String,
    pub policy_decision: Value,
    pub message: String,
}

/// Pure lease tracker wrapping `worktree_policy::{acquire_removal_lease, relax_removal_lease,
/// release_removal_lease, is_path_removing, should_block_session_operation}`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorktreeRemovalGate {
    leases: Vec<Value>,
}

impl WorktreeRemovalGate {
    pub fn leases(&self) -> &[Value] {
        &self.leases
    }

    pub fn is_removing(&self, path: &Path) -> bool {
        worktree_policy::is_path_removing(self.leases.clone(), path.to_string_lossy().into_owned())
            .unwrap_or(false)
    }

    pub fn should_block_session(&self, session_id: &str, cwd: Option<&Path>) -> bool {
        let cwd_val = match cwd {
            Some(p) => Value::String(p.to_string_lossy().into_owned()),
            None => Value::Null,
        };
        worktree_policy::should_block_session_operation(
            self.leases.clone(),
            session_id.to_string(),
            cwd_val,
        )
        .unwrap_or(false)
    }

    pub fn acquire(&mut self, worktree_root: &Path) -> Result<Value, String> {
        let out = worktree_policy::acquire_removal_lease(
            self.leases.clone(),
            worktree_root.to_string_lossy().into_owned(),
        )?;
        if let Some(arr) = out.get("leases").and_then(Value::as_array) {
            self.leases = arr.clone();
        }
        Ok(out)
    }

    pub fn relax(
        &mut self,
        worktree_root: &Path,
        released_session_ids: &[String],
    ) -> Result<(), String> {
        let out = worktree_policy::relax_removal_lease(
            self.leases.clone(),
            worktree_root.to_string_lossy().into_owned(),
            released_session_ids.to_vec(),
        )?;
        self.leases = out;
        Ok(())
    }

    pub fn release(&mut self, worktree_root: &Path) -> Result<(), String> {
        let out = worktree_policy::release_removal_lease(
            self.leases.clone(),
            worktree_root.to_string_lossy().into_owned(),
        )?;
        self.leases = out;
        Ok(())
    }
}

/// Lists Git worktrees in `workspace_root` using `git worktree list --porcelain -z` parsed
/// via `ac_ported_zcode::gated::worktree_policy::parse_worktree_list_porcelain`.
pub async fn git_worktree_list(
    backend: &dyn ExecutionBackend,
    workspace_root: &Path,
) -> Result<Vec<WorktreeEntry>, String> {
    let spec = CommandSpec {
        program: "git".into(),
        args: vec![
            "worktree".into(),
            "list".into(),
            "--porcelain".into(),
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
        return Err(format!(
            "git worktree list failed (exit {}): {}",
            out.exit_code,
            out.stderr.trim()
        ));
    }
    let records = worktree_policy::parse_worktree_list_porcelain(out.stdout)?;
    let mut entries = Vec::with_capacity(records.len());
    for rec in records {
        let path = rec
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if path.is_empty() {
            continue;
        }
        entries.push(WorktreeEntry {
            path,
            head: rec.get("head").and_then(Value::as_str).map(str::to_string),
            branch: rec
                .get("branchName")
                .and_then(Value::as_str)
                .map(str::to_string),
            bare: rec.get("bare").and_then(Value::as_bool).unwrap_or(false),
            prunable: rec
                .get("prunable")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        });
    }
    Ok(entries)
}

#[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (a) P2-03 fs
fn worktree_include_create_parent(parent: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(parent)
}

#[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (a) P2-03 fs
fn worktree_include_copy(src: &Path, dest: &Path) -> std::io::Result<u64> {
    std::fs::copy(src, dest)
}

fn collect_worktree_include_files(source_root: &Path, rules: &[Value]) -> Vec<(PathBuf, String)> {
    let mut matched = Vec::new();
    let mut stack = vec![source_root.to_path_buf()];
    let mut visited = 0usize;

    while let Some(dir) = stack.pop() {
        if visited > 4096 {
            break;
        }
        visited += 1;
        #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (a) P2-03 fs
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry_res in entries {
            let Ok(entry) = entry_res else { continue };
            let name = entry.file_name();
            let name_s = name.to_string_lossy();
            if name_s == ".git" {
                continue;
            }
            let path = entry.path();
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            let Ok(rel) = path.strip_prefix(source_root) else {
                continue;
            };
            let rel_norm = rel.to_string_lossy().replace('\\', "/");
            if ft.is_dir() {
                stack.push(path);
            } else if ft.is_file()
                && worktree_policy::matches_worktree_include(
                    rules.to_vec(),
                    rel_norm.clone(),
                    false,
                )
                .unwrap_or(false)
            {
                matched.push((path, rel_norm));
            }
        }
    }
    matched.sort_by(|a, b| a.1.cmp(&b.1));
    matched
}

fn git_cli_path_string(path: &Path) -> String {
    let raw = path.to_string_lossy();
    if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        stripped.to_string()
    } else {
        raw.into_owned()
    }
}

/// Builds the `git worktree add` argument list shared by the local and the remote create paths.
fn worktree_add_args(opts: &WorktreeCreateOptions, wt_arg: &str) -> Vec<String> {
    let wt_arg = wt_arg.to_string();
    let mut args = vec!["worktree".into(), "add".into()];
    if let Some(ref br) = opts.branch {
        let trimmed = br.trim();
        if !trimmed.is_empty() {
            if opts.create_branch {
                args.push("-b".into());
                args.push(trimmed.to_string());
                args.push(wt_arg.clone());
                if let Some(ref start) = opts.start_ref {
                    if !start.trim().is_empty() {
                        args.push(start.trim().to_string());
                    }
                }
            } else {
                args.push(wt_arg.clone());
                args.push(trimmed.to_string());
            }
        } else {
            args.push("--detach".into());
            args.push(wt_arg.clone());
        }
    } else {
        args.push("--detach".into());
        args.push(wt_arg.clone());
        if let Some(ref start) = opts.start_ref {
            if !start.trim().is_empty() {
                args.push(start.trim().to_string());
            }
        }
    }
    args
}

/// Creates a Git worktree (`git worktree add`) and copies any files matched by
/// `<workspace_root>/.worktreeinclude` using `ac_ported_zcode::gated::worktree_policy`.
pub async fn git_worktree_create(
    backend: &dyn ExecutionBackend,
    workspace_root: &Path,
    opts: &WorktreeCreateOptions,
) -> Result<WorktreeCreateResult, String> {
    if let Some(parent) = opts.worktree_path.parent() {
        #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (a) P2-03 git
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create worktree parent directory: {e}"))?;
    }

    let wt_arg = git_cli_path_string(&opts.worktree_path);
    let args = worktree_add_args(opts, &wt_arg);

    let out = backend
        .exec_command(
            CommandSpec {
                program: "git".into(),
                args,
                cwd: workspace_root.to_path_buf(),
                extra_env: BTreeMap::new(),
                timeout: Duration::from_secs(30),
                limits: ProcessLimits::default(),
            },
            CancellationToken::new(),
        )
        .await
        .map_err(|e| e.to_string())?;

    if out.exit_code != 0 {
        return Err(format!(
            "git worktree add failed (exit {}): {}",
            out.exit_code,
            out.stderr.trim()
        ));
    }

    let mut copied_included_files = Vec::new();
    let mut warnings = Vec::new();

    if opts.apply_worktree_include {
        let include_file = workspace_root.join(".worktreeinclude");
        if include_file.is_file() {
            #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (a) P2-03 fs
            match std::fs::read_to_string(&include_file) {
                Ok(raw) => match worktree_policy::parse_worktree_include_rules(raw) {
                    Ok(rules) if !rules.is_empty() => {
                        for (src_path, rel_norm) in
                            collect_worktree_include_files(workspace_root, &rules)
                        {
                            let dest = opts.worktree_path.join(&rel_norm);
                            if dest.exists() {
                                continue;
                            }
                            if let Some(parent) = dest.parent() {
                                if let Err(e) = worktree_include_create_parent(parent) {
                                    warnings.push(format!(
                                        "failed creating parent for .worktreeinclude '{rel_norm}': {e}"
                                    ));
                                    continue;
                                }
                            }
                            match worktree_include_copy(&src_path, &dest) {
                                Ok(_) => copied_included_files.push(rel_norm),
                                Err(e) => warnings.push(format!(
                                    "failed copying .worktreeinclude '{rel_norm}': {e}"
                                )),
                            }
                        }
                    }
                    Ok(_) => {}
                    Err(e) => warnings.push(format!("failed parsing .worktreeinclude: {e}")),
                },
                Err(e) => warnings.push(format!("failed reading .worktreeinclude: {e}")),
            }
        }
    }

    Ok(WorktreeCreateResult {
        path: opts.worktree_path.to_string_lossy().into_owned(),
        branch: opts.branch.clone(),
        copied_included_files,
        warnings,
    })
}

/// Evaluates ZCode's `worktree_policy::evaluate_worktree_removal_policy` + removal lease gate
/// and executes `git worktree remove` only when permitted by policy.
pub async fn git_worktree_remove(
    backend: &dyn ExecutionBackend,
    workspace_root: &Path,
    opts: &WorktreeRemoveOptions,
    gate: &mut WorktreeRemovalGate,
) -> Result<WorktreeRemoveResult, String> {
    // Check dirty status of the target worktree when source is present
    let dirty_val = if opts.source_missing {
        Value::Bool(false)
    } else if opts.worktree_path.exists() {
        match git_status(backend, &opts.worktree_path).await {
            Ok(st) if st.is_git_repo => Value::Bool(!st.changes.is_empty()),
            _ => Value::Null,
        }
    } else {
        Value::Bool(false)
    };
    let exec = GitRunner::Backend(backend, workspace_root);
    git_worktree_remove_with_dirty(&exec, opts, gate, dirty_val).await
}

/// Where the `git` of a worktree operation runs: through an `ExecutionBackend` (local workspace)
/// or through `WorkspaceFs::git_exec` (workspace without `LOCAL_FS`, P2-03 lát 7).
enum GitRunner<'a> {
    Backend(&'a dyn ExecutionBackend, &'a Path),
    Fs(&'a dyn WorkspaceFs),
}

struct GitRun {
    ok: bool,
    code: String,
    stderr: String,
}

impl GitRunner<'_> {
    async fn git(&self, args: Vec<String>) -> Result<GitRun, String> {
        match self {
            GitRunner::Backend(backend, workspace_root) => {
                let out = backend
                    .exec_command(
                        CommandSpec {
                            program: "git".into(),
                            args,
                            cwd: workspace_root.to_path_buf(),
                            extra_env: BTreeMap::new(),
                            timeout: Duration::from_secs(30),
                            limits: ProcessLimits::default(),
                        },
                        CancellationToken::new(),
                    )
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(GitRun {
                    ok: out.exit_code == 0,
                    code: out.exit_code.to_string(),
                    stderr: out.stderr,
                })
            }
            GitRunner::Fs(fs) => {
                let out = fs.git_exec(&args).await.map_err(|e| e.to_string())?;
                Ok(GitRun {
                    ok: out.exit_code == 0,
                    code: out.exit_code.to_string(),
                    stderr: out.stderr,
                })
            }
        }
    }
}

async fn git_worktree_remove_with_dirty(
    exec: &GitRunner<'_>,
    opts: &WorktreeRemoveOptions,
    gate: &mut WorktreeRemovalGate,
    dirty_val: Value,
) -> Result<WorktreeRemoveResult, String> {
    let wt_str = git_cli_path_string(&opts.worktree_path);
    let already_removing = gate.is_removing(&opts.worktree_path);

    let policy_input = json!({
        "target": {
            "path": wt_str,
            "sourceMissing": opts.source_missing,
            "leftover": opts.leftover,
        },
        "creating": false,
        "alreadyRemoving": already_removing,
        "force": opts.force,
        "confirmedTaskIds": opts.confirmed_task_ids,
        "taskIds": opts.active_task_ids,
        "hasTerminals": opts.has_active_terminals,
        "dirty": dirty_val,
        "sessionCloseError": Value::Null,
        "busySessionIds": opts.busy_session_ids,
        "releasedSessionIds": [],
    });

    let decision = worktree_policy::evaluate_worktree_removal_policy(policy_input)?;
    let ok = decision.get("ok").and_then(Value::as_bool).unwrap_or(false);
    if !ok {
        let code = decision
            .pointer("/error/code")
            .and_then(Value::as_str)
            .unwrap_or("worktree-remove-denied");
        let detail = decision
            .pointer("/error/detail")
            .and_then(Value::as_str)
            .unwrap_or("");
        let msg = if detail.is_empty() {
            format!("Worktree removal blocked by policy ({code}) for '{wt_str}'")
        } else {
            format!("Worktree removal blocked by policy ({code}: {detail}) for '{wt_str}'")
        };
        return Ok(WorktreeRemoveResult {
            removed: false,
            worktree_path: wt_str,
            policy_decision: decision,
            message: msg,
        });
    }

    let _ = gate.acquire(&opts.worktree_path)?;
    let mut args = vec!["worktree".into(), "remove".into()];
    if opts.force {
        args.push("--force".into());
    }
    args.push(wt_str.clone());

    let out = exec.git(args).await;

    let _ = gate.release(&opts.worktree_path);

    let out = out?;
    if !out.ok {
        return Err(format!(
            "git worktree remove failed (exit {}): {}",
            out.code,
            out.stderr.trim()
        ));
    }

    Ok(WorktreeRemoveResult {
        removed: true,
        worktree_path: wt_str.clone(),
        policy_decision: decision,
        message: format!("Removed worktree '{wt_str}'."),
    })
}

/// P2-03 lát 7: creates a Git worktree on a workspace WITHOUT `LOCAL_FS` (SSH host). `git` runs on
/// the host via `WorkspaceFs::git_exec` (cwd = workspace root), `worktree` is workspace-relative
/// (I-6) and `.worktreeinclude` files are copied through `WorkspaceFs` (I-5); the local disk is
/// never touched. `opts.worktree_path` is ignored.
pub async fn git_worktree_create_remote(
    fs: &dyn WorkspaceFs,
    worktree: &WsPath,
    opts: &WorktreeCreateOptions,
) -> Result<WorktreeCreateResult, String> {
    let args = worktree_add_args(opts, worktree.as_str());
    let out = fs.git_exec(&args).await.map_err(|e| e.to_string())?;
    if out.exit_code != 0 {
        return Err(format!(
            "git worktree add failed (exit {}): {}",
            out.exit_code,
            out.stderr.trim()
        ));
    }
    let mut copied_included_files = Vec::new();
    let mut warnings = Vec::new();
    if opts.apply_worktree_include {
        remote_apply_worktree_include(fs, worktree, &mut copied_included_files, &mut warnings)
            .await;
    }
    Ok(WorktreeCreateResult {
        path: worktree.as_str().to_string(),
        branch: opts.branch.clone(),
        copied_included_files,
        warnings,
    })
}

/// Upper bound on workspace entries examined for `.worktreeinclude` matches on a remote host.
const REMOTE_INCLUDE_SCAN_LIMIT: usize = 50_000;

async fn remote_apply_worktree_include(
    fs: &dyn WorkspaceFs,
    worktree: &WsPath,
    copied: &mut Vec<String>,
    warnings: &mut Vec<String>,
) {
    let Ok(include_path) = WsPath::parse(".worktreeinclude") else {
        return;
    };
    let raw = match fs.read(&include_path).await {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(FsError::NotFound(_)) => return,
        Err(e) => {
            warnings.push(format!("failed reading .worktreeinclude: {e}"));
            return;
        }
    };
    let rules = match worktree_policy::parse_worktree_include_rules(raw) {
        Ok(rules) if !rules.is_empty() => rules,
        Ok(_) => return,
        Err(e) => {
            warnings.push(format!("failed parsing .worktreeinclude: {e}"));
            return;
        }
    };
    let entries = match fs.list(&WsPath::root(), u8::MAX).await {
        Ok(entries) => entries,
        Err(e) => {
            warnings.push(format!("failed listing workspace for .worktreeinclude: {e}"));
            return;
        }
    };
    let wt_prefix = format!("{}/", worktree.as_str());
    let mut matched: Vec<String> = entries
        .iter()
        .take(REMOTE_INCLUDE_SCAN_LIMIT)
        .filter(|e| !e.is_dir && !e.is_symlink)
        .map(|e| e.path.as_str().to_string())
        .filter(|rel| !rel.starts_with(".androidcode/") && !rel.starts_with(&wt_prefix))
        .filter(|rel| {
            worktree_policy::matches_worktree_include(rules.to_vec(), rel.clone(), false)
                .unwrap_or(false)
        })
        .collect();
    matched.sort();
    for rel in matched {
        let (Ok(src), Ok(dest)) = (
            WsPath::parse(&rel),
            WsPath::parse(&format!("{}{}", wt_prefix, rel)),
        ) else {
            warnings.push(format!("skipped .worktreeinclude '{rel}': invalid path"));
            continue;
        };
        if fs.stat(&dest).await.is_ok() {
            continue;
        }
        match fs.read(&src).await {
            Ok(bytes) => match fs.write_atomic(&dest, &bytes).await {
                Ok(()) => copied.push(rel),
                Err(e) => warnings.push(format!("failed copying .worktreeinclude '{rel}': {e}")),
            },
            Err(e) => warnings.push(format!("failed reading .worktreeinclude '{rel}': {e}")),
        }
    }
}

/// P2-03 lát 7: removes a Git worktree on a workspace WITHOUT `LOCAL_FS`. The dirty check and the
/// removal both run on the host (`git -C <worktree> status`, `git worktree remove`) under the same
/// policy and lease gate as [`git_worktree_remove`]. `opts.worktree_path` must hold `worktree`.
pub async fn git_worktree_remove_remote(
    fs: &dyn WorkspaceFs,
    worktree: &WsPath,
    opts: &WorktreeRemoveOptions,
    gate: &mut WorktreeRemovalGate,
) -> Result<WorktreeRemoveResult, String> {
    let dirty_val = if opts.source_missing {
        Value::Bool(false)
    } else {
        match fs.stat(worktree).await {
            Ok(entry) if entry.is_dir => {
                let mut args = vec!["-C".to_string(), worktree.as_str().to_string()];
                args.extend(git_status_args());
                match fs.git_exec(&args).await {
                    Ok(out) if out.exit_code == 0 => {
                        let st = parse_git_status_porcelain_v2(&out.stdout);
                        Value::Bool(!st.changes.is_empty())
                    }
                    _ => Value::Null,
                }
            }
            _ => Value::Bool(false),
        }
    };
    let exec = GitRunner::Fs(fs);
    git_worktree_remove_with_dirty(&exec, opts, gate, dirty_val).await
}
