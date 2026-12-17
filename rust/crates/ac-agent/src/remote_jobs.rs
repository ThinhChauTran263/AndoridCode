//! P2-03 lát 2: background shell jobs on a REMOTE workspace (no `Capabilities::LOCAL_FS`).
//!
//! The local [`ac_tools::JobRegistry`] spawns device processes, which is wrong on a remote
//! workspace (I-5). Here a job runs on the remote host instead:
//! - start: one `ExecutionBackend::exec_command` runs [`start_script`]. It creates
//!   `.androidcode/jobs/<job_id>/` in the workspace and starts the command under `setsid` (its own
//!   process group) with stdio redirected to files, then returns once the `pid` file exists;
//! - output/status: `stdout`, `stderr`, `exit`, `killed` are read through `WorkspaceFs` (SFTP);
//! - kill: [`kill_script`] writes the `killed` marker and sends `TERM` to the process group.
//!
//! Job ids are generated here and validated by [`is_valid_job_id`] before they are used in a path
//! or a script (I-6), and only ids present in this session's [`RemoteJobTable`] are accepted.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use ac_backend::ssh::shell_escape;
use ac_backend::{WorkspaceFs, WsPath};
use ac_tools::{BackgroundJobInfo, JobStatus};

/// Workspace-relative directory holding one sub-directory per remote background job.
pub const REMOTE_JOBS_DIR: &str = ".androidcode/jobs";
/// Exit code reported for a killed job (same convention as the local `JobRegistry`).
pub const KILLED_EXIT_CODE: i32 = 137;
/// Upper bound for one `job_output` read (matches the `job_output` tool schema maximum).
pub const MAX_OUTPUT_CHUNK: usize = 262_144;

/// One remote background job tracked by this session.
#[derive(Debug, Clone)]
pub struct RemoteJobEntry {
    pub job_id: String,
    pub command: String,
    pub cwd: String,
    pub status: JobStatus,
    pub exit_code: Option<i32>,
    pub started_at_ms: i64,
    pub finished_at_ms: Option<i64>,
    pub stdout_bytes: usize,
    pub stderr_bytes: usize,
}

impl RemoteJobEntry {
    pub fn new(job_id: String, command: String, cwd: String) -> Self {
        Self {
            job_id,
            command,
            cwd,
            status: JobStatus::Running,
            exit_code: None,
            started_at_ms: now_millis(),
            finished_at_ms: None,
            stdout_bytes: 0,
            stderr_bytes: 0,
        }
    }

    pub fn info(&self) -> BackgroundJobInfo {
        BackgroundJobInfo {
            job_id: self.job_id.clone(),
            command: self.command.clone(),
            cwd: self.cwd.clone(),
            status: self.status.clone(),
            exit_code: self.exit_code,
            error: None,
            started_at_ms: self.started_at_ms,
            finished_at_ms: self.finished_at_ms,
            stdout_bytes: self.stdout_bytes,
            stderr_bytes: self.stderr_bytes,
        }
    }

    /// Records a terminal state once; later observations never overwrite it.
    pub fn finish(&mut self, status: JobStatus, exit_code: Option<i32>) {
        if self.status == JobStatus::Running {
            self.status = status;
            self.exit_code = exit_code;
            self.finished_at_ms = Some(now_millis());
        }
    }
}

/// Session-scoped table of remote jobs (cheap to clone, shared with watchers).
#[derive(Debug, Clone, Default)]
pub struct RemoteJobTable {
    inner: Arc<Mutex<BTreeMap<String, RemoteJobEntry>>>,
}

impl RemoteJobTable {
    pub fn insert(&self, entry: RemoteJobEntry) {
        if let Ok(mut map) = self.inner.lock() {
            map.insert(entry.job_id.clone(), entry);
        }
    }

    pub fn get(&self, job_id: &str) -> Option<RemoteJobEntry> {
        self.inner.lock().ok()?.get(job_id).cloned()
    }

    /// Applies `f` to the entry and returns the updated copy.
    pub fn update(
        &self,
        job_id: &str,
        f: impl FnOnce(&mut RemoteJobEntry),
    ) -> Option<RemoteJobEntry> {
        let mut map = self.inner.lock().ok()?;
        let entry = map.get_mut(job_id)?;
        f(entry);
        Some(entry.clone())
    }

    /// All jobs, newest first.
    pub fn list(&self) -> Vec<RemoteJobEntry> {
        let Ok(map) = self.inner.lock() else {
            return Vec::new();
        };
        let mut v: Vec<RemoteJobEntry> = map.values().cloned().collect();
        v.sort_by_key(|e| std::cmp::Reverse(e.started_at_ms));
        v
    }

    pub fn running_ids(&self) -> Vec<String> {
        self.list()
            .into_iter()
            .filter(|e| e.status == JobStatus::Running)
            .map(|e| e.job_id)
            .collect()
    }
}

/// `job_` followed by ASCII alphanumerics only: never a path separator, `..`, or shell syntax.
pub fn is_valid_job_id(job_id: &str) -> bool {
    match job_id.strip_prefix("job_") {
        Some(rest) => {
            !rest.is_empty() && rest.len() <= 64 && rest.bytes().all(|b| b.is_ascii_alphanumeric())
        }
        None => false,
    }
}

pub fn new_job_id() -> String {
    format!("job_{}", uuid::Uuid::now_v7().simple())
}

/// Workspace-relative job directory (caller must have validated `job_id`).
pub fn job_dir(job_id: &str) -> String {
    format!("{REMOTE_JOBS_DIR}/{job_id}")
}

/// Script run in the remote workspace root that starts `command` as a detached job.
///
/// The wrapper receives the job dir, workdir and command as positional arguments, so the user
/// command is never re-parsed by the outer shell. It writes `pid` (its own pid = process group id
/// under `setsid`), redirects stdout/stderr to files and writes `exit` atomically when done.
pub fn start_script(job_id: &str, workdir_rel: Option<&str>, command: &str) -> String {
    const WRAPPER: &str = r#"D="$1"; echo $$ > "$D/pid.tmp" && mv "$D/pid.tmp" "$D/pid"; cd "$2" 2> "$D/stderr" || { echo 1 > "$D/exit"; exit 1; }; sh -c "$3" > "$D/stdout" 2> "$D/stderr" < /dev/null; echo $? > "$D/exit.tmp"; mv "$D/exit.tmp" "$D/exit""#;
    let dir = shell_escape(&job_dir(job_id));
    let workdir = match workdir_rel {
        Some(rel) if !rel.is_empty() => format!("./{rel}"),
        _ => ".".to_string(),
    };
    format!(
        concat!(
            "mkdir -p {dir} || exit 1; D=\"$(pwd)\"/{dir}; ",
            "if command -v setsid >/dev/null 2>&1; then S=setsid; else S=; fi; ",
            "$S sh -c {wrapper} androidcode-job \"$D\" {workdir} {command} </dev/null >/dev/null 2>&1 & ",
            "i=0; while [ ! -s \"$D/pid\" ] && [ $i -lt 100 ]; do sleep 0.1; i=$((i+1)); done; ",
            "[ -s \"$D/pid\" ] || {{ echo 'background job did not start' >&2; exit 1; }}; ",
            "echo started"
        ),
        dir = dir,
        wrapper = shell_escape(WRAPPER),
        workdir = shell_escape(&workdir),
        command = shell_escape(command),
    )
}

/// Script that marks the job killed and sends `TERM` to its whole process group.
pub fn kill_script(job_id: &str) -> String {
    let dir = shell_escape(&job_dir(job_id));
    format!(
        concat!(
            "D={dir}; [ -s \"$D/pid\" ] || {{ echo 'no pid for job' >&2; exit 2; }}; ",
            "[ -f \"$D/exit\" ] && {{ echo already_exited; exit 0; }}; ",
            ": > \"$D/killed\"; P=$(cat \"$D/pid\"); ",
            "kill -TERM -\"$P\" 2>/dev/null || {{ pkill -TERM -P \"$P\" 2>/dev/null; kill -TERM \"$P\" 2>/dev/null; }}; ",
            "echo killed"
        ),
        dir = dir
    )
}

/// Parses the `exit` file written by the wrapper.
pub fn parse_exit_code(bytes: &[u8]) -> Option<i32> {
    std::str::from_utf8(bytes).ok()?.trim().parse().ok()
}

/// Returns the text from byte `cursor` (at most `max` bytes) and the next cursor. A multi-byte
/// UTF-8 character cut at the end is left for the next read instead of being mangled.
pub fn slice_output(bytes: &[u8], cursor: usize, max: usize) -> (String, usize) {
    let start = cursor.min(bytes.len());
    let end = start.saturating_add(max).min(bytes.len());
    let chunk = &bytes[start..end];
    match std::str::from_utf8(chunk) {
        Ok(s) => (s.to_string(), end),
        Err(e) if e.error_len().is_none() && e.valid_up_to() > 0 => {
            let used = e.valid_up_to();
            (
                String::from_utf8_lossy(&chunk[..used]).into_owned(),
                start + used,
            )
        }
        Err(_) => (String::from_utf8_lossy(chunk).into_owned(), end),
    }
}

/// Local and remote background jobs of the session, as one list for UI events.
pub fn all_job_infos(
    local: &ac_tools::JobRegistry,
    remote: &RemoteJobTable,
) -> Vec<BackgroundJobInfo> {
    let mut jobs = local.list_jobs();
    jobs.extend(remote.list().iter().map(RemoteJobEntry::info));
    jobs.sort_by_key(|j| std::cmp::Reverse(j.started_at_ms));
    jobs
}

/// Reads a job file through `WorkspaceFs`; a missing file is empty (the job has not written it yet).
pub async fn read_job_file(fs: &dyn WorkspaceFs, job_id: &str, name: &str) -> Vec<u8> {
    match WsPath::parse(&format!("{}/{name}", job_dir(job_id))) {
        Ok(p) => fs.read(&p).await.unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

async fn job_file_size(fs: &dyn WorkspaceFs, job_id: &str, name: &str) -> Option<usize> {
    let p = WsPath::parse(&format!("{}/{name}", job_dir(job_id))).ok()?;
    let entry = fs.stat(&p).await.ok()?;
    usize::try_from(entry.size).ok()
}

/// Refreshes sizes and terminal state of `job_id` from the remote job directory.
/// The `killed` marker wins over `exit`: the kill script only writes it while no `exit` existed.
pub async fn refresh(
    fs: &dyn WorkspaceFs,
    table: &RemoteJobTable,
    job_id: &str,
) -> Option<RemoteJobEntry> {
    let entry = table.get(job_id)?;
    let stdout_bytes = job_file_size(fs, job_id, "stdout").await.unwrap_or(0);
    let stderr_bytes = job_file_size(fs, job_id, "stderr").await.unwrap_or(0);
    let mut terminal = None;
    if entry.status == JobStatus::Running {
        if job_file_size(fs, job_id, "killed").await.is_some() {
            terminal = Some((JobStatus::Killed, Some(KILLED_EXIT_CODE)));
        } else if let Some(code) = parse_exit_code(&read_job_file(fs, job_id, "exit").await) {
            terminal = Some((JobStatus::Completed, Some(code)));
        }
    }
    table.update(job_id, |e| {
        e.stdout_bytes = stdout_bytes;
        e.stderr_bytes = stderr_bytes;
        if let Some((status, code)) = terminal {
            e.finish(status, code);
        }
    })
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_ids_are_validated_before_use() {
        assert!(is_valid_job_id(&new_job_id()));
        for bad in [
            "",
            "job_",
            "job_../x",
            "../../etc/passwd",
            "job_a b",
            "job_a;rm",
            "x_abc",
        ] {
            assert!(!is_valid_job_id(bad), "{bad:?} must be rejected");
        }
    }

    #[test]
    fn scripts_quote_command_and_workdir_as_single_arguments() {
        let s = start_script("job_abc", Some("sub dir"), "echo 'x' && exit 3");
        assert!(s.contains(&shell_escape("echo 'x' && exit 3")));
        assert!(s.contains(&shell_escape("./sub dir")));
        assert!(s.contains(".androidcode/jobs/job_abc"));
        let root = start_script("job_abc", None, "true");
        assert!(root.contains(" . ") || root.contains("'.'"));
        let k = kill_script("job_abc");
        assert!(k.contains("kill -TERM -"));
        assert!(k.contains("killed"));
    }

    #[test]
    fn exit_code_and_output_slicing() {
        assert_eq!(parse_exit_code(b"3\n"), Some(3));
        assert_eq!(parse_exit_code(b""), None);
        assert_eq!(slice_output(b"hello", 0, 3), ("hel".to_string(), 3));
        assert_eq!(slice_output(b"hello", 3, 100), ("lo".to_string(), 5));
        assert_eq!(slice_output(b"hello", 9, 100), (String::new(), 5));
        // "é" is 2 bytes; a cut in the middle is deferred to the next read.
        let bytes = "aé".as_bytes();
        assert_eq!(slice_output(bytes, 0, 2), ("a".to_string(), 1));
        assert_eq!(slice_output(bytes, 1, 2), ("é".to_string(), 3));
    }

    #[test]
    fn finish_is_recorded_once() {
        let mut e = RemoteJobEntry::new("job_1".into(), "true".into(), ".".into());
        e.finish(JobStatus::Killed, Some(KILLED_EXIT_CODE));
        e.finish(JobStatus::Completed, Some(0));
        assert_eq!(e.status, JobStatus::Killed);
        assert_eq!(e.exit_code, Some(KILLED_EXIT_CODE));
    }
}
