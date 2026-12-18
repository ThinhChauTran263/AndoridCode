//! Live background shell job registry with bounded ring-buffered stdout/stderr cursors,
//! non-blocking incremental output reads, listing, and process termination.

#![deny(unsafe_code)]

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::sync::oneshot;
use uuid::Uuid;

pub const DEFAULT_JOB_RING_BYTES: usize = 256 * 1024;
pub const DEFAULT_MAX_RETAINED_JOBS: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Running,
    Completed,
    Killed,
    Failed,
}

impl JobStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Killed => "killed",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackgroundJobInfo {
    pub job_id: String,
    pub command: String,
    pub cwd: String,
    pub status: JobStatus,
    pub exit_code: Option<i32>,
    pub error: Option<String>,
    pub started_at_ms: i64,
    pub finished_at_ms: Option<i64>,
    pub stdout_bytes: usize,
    pub stderr_bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobOutputChunk {
    pub job_id: String,
    pub status: JobStatus,
    pub running: bool,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub next_stdout_cursor: usize,
    pub next_stderr_cursor: usize,
    pub stdout_dropped_bytes: usize,
    pub stderr_dropped_bytes: usize,
}

#[derive(Debug)]
struct ByteRingBuffer {
    cap: usize,
    buf: VecDeque<u8>,
    /// Total bytes appended since stream start (monotonic cursor).
    total_written: usize,
}

impl ByteRingBuffer {
    fn new(cap: usize) -> Self {
        Self {
            cap: cap.max(1024),
            buf: VecDeque::new(),
            total_written: 0,
        }
    }

    fn push_bytes(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        self.total_written = self.total_written.saturating_add(bytes.len());
        if bytes.len() >= self.cap {
            self.buf.clear();
            let start = bytes.len() - self.cap;
            self.buf.extend(&bytes[start..]);
            return;
        }
        let overflow = self
            .buf
            .len()
            .saturating_add(bytes.len())
            .saturating_sub(self.cap);
        for _ in 0..overflow {
            let _ = self.buf.pop_front();
        }
        self.buf.extend(bytes);
    }

    /// Reads bytes starting from monotonic `cursor`, capping output at `max_bytes`.
    /// Returns `(text, next_cursor, dropped_bytes)`.
    fn read_from(&self, cursor: usize, max_bytes: usize) -> (String, usize, usize) {
        let base_offset = self.total_written.saturating_sub(self.buf.len());
        let (effective_cursor, dropped) = if cursor < base_offset {
            (base_offset, base_offset - cursor)
        } else {
            (cursor.min(self.total_written), 0)
        };
        let start_in_buf = effective_cursor.saturating_sub(base_offset);
        let avail = self.buf.len().saturating_sub(start_in_buf);
        let take = avail.min(max_bytes.max(1));
        let mut raw = Vec::with_capacity(take);
        for idx in start_in_buf..(start_in_buf + take) {
            if let Some(&b) = self.buf.get(idx) {
                raw.push(b);
            }
        }
        let next_cursor = effective_cursor.saturating_add(raw.len());
        let text = String::from_utf8_lossy(&raw).into_owned();
        (text, next_cursor, dropped)
    }
}

struct JobEntry {
    job_id: String,
    command: String,
    cwd: String,
    status: JobStatus,
    exit_code: Option<i32>,
    error: Option<String>,
    started_at_ms: i64,
    finished_at_ms: Option<i64>,
    stdout: ByteRingBuffer,
    stderr: ByteRingBuffer,
    kill_tx: Option<oneshot::Sender<()>>,
}

impl JobEntry {
    fn info(&self) -> BackgroundJobInfo {
        BackgroundJobInfo {
            job_id: self.job_id.clone(),
            command: self.command.clone(),
            cwd: self.cwd.clone(),
            status: self.status.clone(),
            exit_code: self.exit_code,
            error: self.error.clone(),
            started_at_ms: self.started_at_ms,
            finished_at_ms: self.finished_at_ms,
            stdout_bytes: self.stdout.total_written,
            stderr_bytes: self.stderr.total_written,
        }
    }
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Clone)]
pub struct JobRegistry {
    inner: Arc<Mutex<HashMap<String, JobEntry>>>,
    ring_bytes: usize,
    max_retained: usize,
}

impl Default for JobRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl JobRegistry {
    pub fn new() -> Self {
        Self::with_limits(DEFAULT_JOB_RING_BYTES, DEFAULT_MAX_RETAINED_JOBS)
    }

    pub fn with_limits(ring_bytes: usize, max_retained: usize) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            ring_bytes: ring_bytes.max(1024),
            max_retained: max_retained.max(4),
        }
    }

    /// Spawns a shell command in the background with ring-buffered stdout/stderr streams.
    pub fn spawn_background(
        &self,
        command: &str,
        cwd: &Path,
        extra_env: BTreeMap<String, String>,
    ) -> Result<BackgroundJobInfo, String> {
        #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (a) P2-03 spawn
        let mut cmd = if cfg!(windows) {
            let mut c = Command::new("cmd");
            c.args(["/C", command]);
            c
        } else {
            let mut c = Command::new("sh");
            c.args(["-c", command]);
            c
        };

        cmd.current_dir(cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        for (k, v) in extra_env {
            cmd.env(k, v);
        }

        // V21.3 H1: Enforce PR_SET_NO_NEW_PRIVS + seccomp-BPF blocking Binder ioctl
        // (`_IOC_TYPE == 'b'` / 0x6200) strictly inside spawned background shell children.
        #[cfg(any(target_os = "android", target_os = "linux"))]
        {
            #[repr(C)]
            struct SockFilter {
                code: u16,
                jt: u8,
                jf: u8,
                k: u32,
            }
            #[repr(C)]
            struct SockFprog {
                len: u16,
                filter: *const SockFilter,
            }
            #[cfg(target_arch = "x86_64")]
            const ARCH: u32 = 0xC000_003E;
            #[cfg(target_arch = "x86_64")]
            const SYS_IOCTL: u32 = 16;
            #[cfg(target_arch = "aarch64")]
            const ARCH: u32 = 0xC000_00B7;
            #[cfg(target_arch = "aarch64")]
            const SYS_IOCTL: u32 = 29;
            #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
            // SAFETY: Only invokes async-signal-safe `prctl` before exec in the forked child.
            #[allow(unsafe_code)]
            unsafe {
                cmd.pre_exec(|| {
                    const PR_SET_SECCOMP: libc::c_int = 22;
                    const PR_SET_NO_NEW_PRIVS: libc::c_int = 38;
                    const SECCOMP_MODE_FILTER: libc::c_ulong = 2;
                    let filter: [SockFilter; 9] = [
                        SockFilter { code: 0x20, jt: 0, jf: 0, k: 4 },
                        SockFilter { code: 0x15, jt: 0, jf: 5, k: ARCH },
                        SockFilter { code: 0x20, jt: 0, jf: 0, k: 0 },
                        SockFilter { code: 0x15, jt: 0, jf: 4, k: SYS_IOCTL },
                        SockFilter { code: 0x20, jt: 0, jf: 0, k: 24 },
                        SockFilter { code: 0x54, jt: 0, jf: 0, k: 0x0000_FF00 },
                        SockFilter { code: 0x15, jt: 0, jf: 1, k: 0x0000_6200 },
                        SockFilter { code: 0x06, jt: 0, jf: 0, k: 0x0005_0001 },
                        SockFilter { code: 0x06, jt: 0, jf: 0, k: 0x7fff_0000 },
                    ];
                    if libc::prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    let prog = SockFprog {
                        len: filter.len() as u16,
                        filter: filter.as_ptr(),
                    };
                    if libc::prctl(
                        PR_SET_SECCOMP,
                        SECCOMP_MODE_FILTER,
                        &prog as *const SockFprog as libc::c_ulong,
                        0,
                        0,
                    ) != 0
                    {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("failed to spawn background job: {e}"))?;

        let stdout_pipe = child.stdout.take();
        let stderr_pipe = child.stderr.take();
        let (kill_tx, kill_rx) = oneshot::channel::<()>();

        let job_id = format!("job_{}", Uuid::now_v7().simple());
        let entry = JobEntry {
            job_id: job_id.clone(),
            command: command.to_string(),
            cwd: cwd.display().to_string(),
            status: JobStatus::Running,
            exit_code: None,
            error: None,
            started_at_ms: now_millis(),
            finished_at_ms: None,
            stdout: ByteRingBuffer::new(self.ring_bytes),
            stderr: ByteRingBuffer::new(self.ring_bytes),
            kill_tx: Some(kill_tx),
        };
        let info = entry.info();

        {
            let mut map = self
                .inner
                .lock()
                .map_err(|_| "job registry lock poisoned".to_string())?;
            Self::prune_finished_locked(&mut map, self.max_retained);
            map.insert(job_id.clone(), entry);
        }

        // Background stdout reader
        if let Some(mut out) = stdout_pipe {
            let inner = Arc::clone(&self.inner);
            let jid = job_id.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                loop {
                    match out.read(&mut buf).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            if let Ok(mut guard) = inner.lock() {
                                if let Some(job) = guard.get_mut(&jid) {
                                    job.stdout.push_bytes(&buf[..n]);
                                }
                            }
                        }
                    }
                }
            });
        }

        // Background stderr reader
        if let Some(mut err) = stderr_pipe {
            let inner = Arc::clone(&self.inner);
            let jid = job_id.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                loop {
                    match err.read(&mut buf).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            if let Ok(mut guard) = inner.lock() {
                                if let Some(job) = guard.get_mut(&jid) {
                                    job.stderr.push_bytes(&buf[..n]);
                                }
                            }
                        }
                    }
                }
            });
        }

        // Background exit / kill monitor
        let inner = Arc::clone(&self.inner);
        let jid = job_id;
        tokio::spawn(async move {
            tokio::select! {
                _ = kill_rx => {
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    if let Ok(mut guard) = inner.lock() {
                        if let Some(job) = guard.get_mut(&jid) {
                            job.status = JobStatus::Killed;
                            job.exit_code = Some(137);
                            job.finished_at_ms = Some(now_millis());
                            job.kill_tx = None;
                        }
                    }
                }
                wait_res = child.wait() => {
                    if let Ok(mut guard) = inner.lock() {
                        if let Some(job) = guard.get_mut(&jid) {
                            job.finished_at_ms = Some(now_millis());
                            job.kill_tx = None;
                            match wait_res {
                                Ok(status) => {
                                    job.status = JobStatus::Completed;
                                    job.exit_code = status.code().or(Some(-1));
                                }
                                Err(e) => {
                                    job.status = JobStatus::Failed;
                                    job.error = Some(e.to_string());
                                }
                            }
                        }
                    }
                }
            }
        });

        Ok(info)
    }

    fn prune_finished_locked(map: &mut HashMap<String, JobEntry>, max_retained: usize) {
        if map.len() < max_retained {
            return;
        }
        let mut finished: Vec<(String, i64)> = map
            .iter()
            .filter(|(_, e)| e.status != JobStatus::Running)
            .map(|(k, e)| (k.clone(), e.finished_at_ms.unwrap_or(e.started_at_ms)))
            .collect();
        finished.sort_by_key(|(_, ts)| *ts);
        let to_drop = map.len().saturating_sub(max_retained.saturating_sub(1));
        for (k, _) in finished.into_iter().take(to_drop) {
            map.remove(&k);
        }
    }

    /// Reads incremental stdout & stderr output for `job_id` starting at the given monotonic cursors.
    pub fn read_output(
        &self,
        job_id: &str,
        stdout_cursor: usize,
        stderr_cursor: usize,
        max_bytes: usize,
    ) -> Result<JobOutputChunk, String> {
        let map = self
            .inner
            .lock()
            .map_err(|_| "job registry lock poisoned".to_string())?;
        let Some(job) = map.get(job_id) else {
            return Err(format!("background job '{job_id}' not found"));
        };
        let cap = max_bytes.clamp(64, self.ring_bytes);
        let (stdout, next_stdout_cursor, stdout_dropped_bytes) =
            job.stdout.read_from(stdout_cursor, cap);
        let (stderr, next_stderr_cursor, stderr_dropped_bytes) =
            job.stderr.read_from(stderr_cursor, cap);
        Ok(JobOutputChunk {
            job_id: job.job_id.clone(),
            status: job.status.clone(),
            running: job.status == JobStatus::Running,
            exit_code: job.exit_code,
            stdout,
            stderr,
            next_stdout_cursor,
            next_stderr_cursor,
            stdout_dropped_bytes,
            stderr_dropped_bytes,
        })
    }

    /// Lists all tracked background jobs ordered newest-first.
    pub fn list_jobs(&self) -> Vec<BackgroundJobInfo> {
        let Ok(map) = self.inner.lock() else {
            return Vec::new();
        };
        let mut list: Vec<BackgroundJobInfo> = map.values().map(JobEntry::info).collect();
        list.sort_by_key(|a| std::cmp::Reverse(a.started_at_ms));
        list
    }

    /// Terminates a running background job by ID.
    pub fn kill_job(&self, job_id: &str) -> Result<BackgroundJobInfo, String> {
        let mut map = self
            .inner
            .lock()
            .map_err(|_| "job registry lock poisoned".to_string())?;
        let Some(job) = map.get_mut(job_id) else {
            return Err(format!("background job '{job_id}' not found"));
        };
        if let Some(tx) = job.kill_tx.take() {
            let _ = tx.send(());
            job.status = JobStatus::Killed;
            job.exit_code = Some(137);
            job.finished_at_ms = Some(now_millis());
        }
        Ok(job.info())
    }

    /// Kills all currently running background jobs and returns the number terminated.
    pub fn kill_all(&self) -> usize {
        let Ok(mut map) = self.inner.lock() else {
            return 0;
        };
        let mut killed = 0usize;
        for job in map.values_mut() {
            if let Some(tx) = job.kill_tx.take() {
                let _ = tx.send(());
                job.status = JobStatus::Killed;
                job.exit_code = Some(137);
                job.finished_at_ms = Some(now_millis());
                killed += 1;
            }
        }
        killed
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn spawns_reads_incremental_cursors_lists_and_kills_jobs() {
        let dir = tempfile::tempdir().unwrap();
        let reg = JobRegistry::with_limits(4096, 8);

        let info = reg
            .spawn_background("echo hello-wave-b", dir.path(), BTreeMap::new())
            .unwrap();
        assert!(info.job_id.starts_with("job_"));

        // Wait briefly for completion
        let mut combined = String::new();
        let mut cursor = 0usize;
        for _ in 0..30 {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let chunk = reg.read_output(&info.job_id, cursor, 0, 2048).unwrap();
            combined.push_str(&chunk.stdout);
            cursor = chunk.next_stdout_cursor;
            if !chunk.running && combined.contains("hello-wave-b") {
                break;
            }
        }
        assert!(combined.contains("hello-wave-b"), "got: {combined}");

        // Incremental read from updated cursor returns empty
        let tail = reg.read_output(&info.job_id, cursor, 0, 2048).unwrap();
        assert!(tail.stdout.is_empty());

        let jobs = reg.list_jobs();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].job_id, info.job_id);

        // Long-running job killed cleanly
        let sleep_cmd = if cfg!(windows) {
            "ping -n 10 127.0.0.1 >nul"
        } else {
            "sleep 10"
        };
        let long_job = reg
            .spawn_background(sleep_cmd, dir.path(), BTreeMap::new())
            .unwrap();
        let killed = reg.kill_job(&long_job.job_id).unwrap();
        assert_eq!(killed.status, JobStatus::Killed);
    }

    #[test]
    fn ring_buffer_tracks_dropped_bytes_on_wrap() {
        let mut ring = ByteRingBuffer::new(1024);
        let payload = vec![b'a'; 1500];
        ring.push_bytes(&payload);
        let (text, next_cursor, dropped) = ring.read_from(0, 2048);
        assert_eq!(dropped, 476);
        assert_eq!(text.len(), 1024);
        assert_eq!(next_cursor, 1500);
    }
}
