//! ProcessSupervisor — process tree tracking by `ProcTag`, UID process-count guard against
//! Android Phantom Process Killer, `/proc/<pid>/smaps_rollup` PSS accounting, external SIGKILL
//! detection, and `.androidcode/services.toml` restart backoff (Design Doc §0.6, P1-06).

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};

use ac_backend::{ProcTag, WorkspaceFs, WsPath};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::events::{EventBus, EventSeverity, RuntimeEvent, RuntimeEventKind};

pub const PROCESS_COUNT_WARN_THRESHOLD: usize = 20;
pub const PROCESS_COUNT_BLOCK_THRESHOLD: usize = 28;
pub const DEFAULT_MEMORY_PRESSURE_PCT: u8 = 60;
pub const SERVICE_BACKOFF_INITIAL_SECS: u64 = 1;
pub const SERVICE_BACKOFF_MAX_SECS: u64 = 30;
pub const SERVICE_MAX_RETRIES: u32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum RestartPolicy {
    Never,
    #[default]
    OnFailure,
    Always,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceSpec {
    pub name: String,
    pub cmd: String,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub restart: RestartPolicy,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServicesConfig {
    #[serde(default)]
    pub service: Vec<ServiceSpec>,
}

impl ServicesConfig {
    pub fn parse_toml(raw: &str) -> Result<Self, String> {
        let cfg: Self = toml::from_str(raw).map_err(|e| format!("invalid services.toml: {e}"))?;
        for svc in &cfg.service {
            if svc.name.trim().is_empty() {
                return Err("service name in services.toml must not be empty".to_string());
            }
            if svc.cmd.trim().is_empty() {
                return Err(format!(
                    "service '{}' cmd in services.toml must not be empty",
                    svc.name
                ));
            }
        }
        Ok(cfg)
    }

    pub async fn load_from_fs(fs: &dyn WorkspaceFs) -> Result<Self, String> {
        let path = WsPath::parse(".androidcode/services.toml").map_err(|e| e.to_string())?;
        match fs.read(&path).await {
            Ok(bytes) => {
                let raw = String::from_utf8(bytes)
                    .map_err(|e| format!("services.toml is not valid UTF-8: {e}"))?;
                Self::parse_toml(&raw)
            }
            Err(_) => Ok(Self::default()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceRestartDecision {
    DoNotRestart,
    RestartAfter { delay_secs: u64, attempt: u32 },
    Exhausted { attempts: u32 },
}

#[derive(Debug, Default, Clone)]
pub struct ServiceRestartTracker {
    attempts: HashMap<String, u32>,
}

impl ServiceRestartTracker {
    pub fn record_exit(
        &mut self,
        service_name: &str,
        policy: RestartPolicy,
        exit_code: i32,
    ) -> ServiceRestartDecision {
        let should_restart = match policy {
            RestartPolicy::Never => false,
            RestartPolicy::OnFailure => exit_code != 0,
            RestartPolicy::Always => true,
        };
        if !should_restart {
            self.attempts.remove(service_name);
            return ServiceRestartDecision::DoNotRestart;
        }
        let next = self
            .attempts
            .get(service_name)
            .copied()
            .unwrap_or(0)
            .saturating_add(1);
        if next > SERVICE_MAX_RETRIES {
            return ServiceRestartDecision::Exhausted {
                attempts: SERVICE_MAX_RETRIES,
            };
        }
        self.attempts.insert(service_name.to_string(), next);
        let shift = next.saturating_sub(1).min(5);
        let delay = SERVICE_BACKOFF_INITIAL_SECS
            .saturating_mul(1u64 << shift)
            .min(SERVICE_BACKOFF_MAX_SECS);
        ServiceRestartDecision::RestartAfter {
            delay_secs: delay,
            attempt: next,
        }
    }

    pub fn reset(&mut self, service_name: &str) {
        self.attempts.remove(service_name);
    }

    pub fn attempts(&self, service_name: &str) -> u32 {
        self.attempts.get(service_name).copied().unwrap_or(0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpawnGateDecision {
    Allow { current_count: usize },
    Warn { current_count: usize },
    Block { current_count: usize },
}

#[derive(Debug, Clone)]
pub struct ManagedProcess {
    pub pid: u32,
    pub ws: String,
    pub backend: String,
    pub tag: ProcTag,
    pub started_at_ms: i64,
    pub supervisor_killed: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SupervisorSnapshot {
    pub active_managed_count: usize,
    pub last_uid_process_count: usize,
    pub last_total_pss_kb: u64,
    pub mem_total_kb: u64,
    /// Count of managed processes killed by SIGKILL without a supervisor-initiated kill
    /// (suspected Phantom Process Killer / LMK). Real signal from `record_exit`.
    #[serde(default)]
    pub external_kill_count: u64,
}

pub fn proc_tag_label(tag: &ProcTag) -> String {
    match tag {
        ProcTag::Agent => "agent".to_string(),
        ProcTag::Bot(id) => format!("bot:{id}"),
        ProcTag::User => "user".to_string(),
        ProcTag::Service(name) => format!("service:{name}"),
    }
}

/// Parses `(pid, ppid)` from Linux `/proc/<pid>/stat`, safely handling process names containing
/// spaces or nested parentheses by splitting at the LAST `')'`.
pub fn parse_proc_stat_pid_ppid(stat_content: &str) -> Option<(u32, u32)> {
    let trimmed = stat_content.trim();
    let open_paren = trimmed.find('(')?;
    let close_paren = trimmed.rfind(')')?;
    if close_paren <= open_paren {
        return None;
    }
    let pid: u32 = trimmed[..open_paren].trim().parse().ok()?;
    let after = trimmed[close_paren + 1..].trim();
    let mut fields = after.split_whitespace();
    let _state = fields.next()?;
    let ppid: u32 = fields.next()?.parse().ok()?;
    Some((pid, ppid))
}

/// Parses `Pss: <N> kB` from `/proc/<pid>/smaps_rollup`.
pub fn parse_smaps_rollup_pss_kb(content: &str) -> Option<u64> {
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("Pss:") {
            let num = rest.split_whitespace().next()?;
            return num.parse::<u64>().ok();
        }
    }
    None
}

/// Parses `MemTotal: <N> kB` from `/proc/meminfo`.
pub fn parse_meminfo_total_kb(content: &str) -> Option<u64> {
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            let num = rest.split_whitespace().next()?;
            return num.parse::<u64>().ok();
        }
    }
    None
}

/// Builds the full sorted process tree rooted at `root_pid` from `(pid, ppid)` edges.
pub fn build_descendant_pids(root_pid: u32, edges: &[(u32, u32)]) -> Vec<u32> {
    let mut children_by_parent: HashMap<u32, Vec<u32>> = HashMap::new();
    for &(pid, ppid) in edges {
        children_by_parent.entry(ppid).or_default().push(pid);
    }
    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();
    let mut out = Vec::new();
    visited.insert(root_pid);
    queue.push_back(root_pid);
    while let Some(cur) = queue.pop_front() {
        out.push(cur);
        if let Some(kids) = children_by_parent.get(&cur) {
            for &kid in kids {
                if visited.insert(kid) {
                    queue.push_back(kid);
                }
            }
        }
    }
    out.sort_unstable();
    out
}

#[derive(Debug, Clone, Default)]
pub struct ProcFsScan {
    pub uid_process_count: usize,
    pub edges: Vec<(u32, u32)>,
    pub pss_kb_by_pid: BTreeMap<u32, u64>,
    pub mem_total_kb: u64,
}

/// Live Linux/Android `/proc` snapshot for the current app UID.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub fn scan_current_uid_procfs() -> ProcFsScan {
    let my_uid = unsafe { libc::geteuid() };
    let mut uid_count = 0usize;
    let mut edges = Vec::new();
    let mut pss_map = BTreeMap::new();

    if let Ok(entries) = std::fs::read_dir("/proc") {
        for entry in entries.flatten() {
            let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            let proc_dir = entry.path();
            if let Ok(status) = std::fs::read_to_string(proc_dir.join("status")) {
                let proc_uid = status.lines().find_map(|l| {
                    let rest = l.strip_prefix("Uid:")?;
                    rest.split_whitespace().next()?.parse::<u32>().ok()
                });
                if proc_uid != Some(my_uid) {
                    continue;
                }
                uid_count += 1;
            } else {
                continue;
            }
            if let Ok(stat) = std::fs::read_to_string(proc_dir.join("stat")) {
                if let Some(edge) = parse_proc_stat_pid_ppid(&stat) {
                    edges.push(edge);
                }
            }
            if let Ok(smaps) = std::fs::read_to_string(proc_dir.join("smaps_rollup")) {
                if let Some(pss) = parse_smaps_rollup_pss_kb(&smaps) {
                    pss_map.insert(pid, pss);
                }
            }
        }
    }

    let mem_total_kb = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|s| parse_meminfo_total_kb(&s))
        .unwrap_or(0);

    ProcFsScan {
        uid_process_count: uid_count,
        edges,
        pss_kb_by_pid: pss_map,
        mem_total_kb,
    }
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
pub fn scan_current_uid_procfs() -> ProcFsScan {
    ProcFsScan::default()
}

pub struct ProcessSupervisor {
    event_bus: Arc<EventBus>,
    managed: Mutex<HashMap<u32, ManagedProcess>>,
    restarts: Mutex<ServiceRestartTracker>,
    snapshot: Mutex<SupervisorSnapshot>,
}

impl ProcessSupervisor {
    pub fn new(event_bus: Arc<EventBus>) -> Self {
        Self {
            event_bus,
            managed: Mutex::new(HashMap::new()),
            restarts: Mutex::new(ServiceRestartTracker::default()),
            snapshot: Mutex::new(SupervisorSnapshot::default()),
        }
    }

    pub fn event_bus(&self) -> &Arc<EventBus> {
        &self.event_bus
    }

    pub fn register_process(
        &self,
        pid: u32,
        ws: impl Into<String>,
        backend: impl Into<String>,
        tag: ProcTag,
    ) {
        if let Ok(mut guard) = self.managed.lock() {
            guard.insert(
                pid,
                ManagedProcess {
                    pid,
                    ws: ws.into(),
                    backend: backend.into(),
                    tag,
                    started_at_ms: Utc::now().timestamp_millis(),
                    supervisor_killed: false,
                },
            );
            if let Ok(mut snap) = self.snapshot.lock() {
                snap.active_managed_count = guard.len();
            }
        }
    }

    pub fn mark_supervisor_kill(&self, pid: u32) {
        if let Ok(mut guard) = self.managed.lock() {
            if let Some(proc_rec) = guard.get_mut(&pid) {
                proc_rec.supervisor_killed = true;
            }
        }
    }

    /// Records process exit and emits `process.killed_externally` if terminated by `SIGKILL` (9)
    /// without a supervisor-initiated kill (suspected Phantom Process Killer or Android LMK).
    pub fn record_exit(
        &self,
        pid: u32,
        exit_code: Option<i32>,
        signal: Option<i32>,
    ) -> RuntimeEvent {
        let removed = self.managed.lock().ok().and_then(|mut g| {
            let rec = g.remove(&pid);
            if let Ok(mut snap) = self.snapshot.lock() {
                snap.active_managed_count = g.len();
            }
            rec
        });

        let (ws, backend, tag_label, supervisor_killed) = match removed {
            Some(rec) => (
                rec.ws,
                rec.backend,
                proc_tag_label(&rec.tag),
                rec.supervisor_killed,
            ),
            None => (
                "unknown".to_string(),
                "unknown".to_string(),
                "unknown".to_string(),
                false,
            ),
        };

        let is_external_sigkill = signal == Some(9) && !supervisor_killed;
        if is_external_sigkill {
            if let Ok(mut snap) = self.snapshot.lock() {
                snap.external_kill_count = snap.external_kill_count.saturating_add(1);
            }
        }
        let event = if is_external_sigkill {
            RuntimeEvent::new(
                RuntimeEventKind::ProcessKilledExternally,
                ws,
                backend,
                EventSeverity::Error,
                format!("Process {pid} ({tag_label}) was terminated by SIGKILL from outside AndroidCode"),
            )
            .with_hint(
                "Android Phantom Process Killer or Low Memory Killer may have stopped this process. Reduce max_parallel_jobs in .androidcode/runtime.toml, disable child process restrictions in Developer Options, or switch heavy builds to Remote SSH.",
            )
            .with_meta(json!({
                "pid": pid,
                "exit_code": exit_code,
                "signal": signal,
                "tag": tag_label,
            }))
        } else {
            let severity = match exit_code {
                Some(0) | None => EventSeverity::Info,
                Some(_) => EventSeverity::Warn,
            };
            RuntimeEvent::new(
                RuntimeEventKind::ProcessExit,
                ws,
                backend,
                severity,
                format!(
                    "Process {pid} ({tag_label}) exited (code={exit_code:?}, signal={signal:?})"
                ),
            )
            .with_meta(json!({
                "pid": pid,
                "exit_code": exit_code,
                "signal": signal,
                "tag": tag_label,
            }))
        };

        self.event_bus.publish(event)
    }

    /// Evaluates UID process count against Phantom Process Killer guard thresholds (20 warn / 28 gate).
    pub fn evaluate_spawn_gate(
        &self,
        ws: &str,
        backend: &str,
        uid_process_count: usize,
        essential: bool,
    ) -> SpawnGateDecision {
        if let Ok(mut snap) = self.snapshot.lock() {
            snap.last_uid_process_count = uid_process_count;
        }
        if uid_process_count >= PROCESS_COUNT_BLOCK_THRESHOLD {
            let decision = if essential {
                SpawnGateDecision::Warn {
                    current_count: uid_process_count,
                }
            } else {
                SpawnGateDecision::Block {
                    current_count: uid_process_count,
                }
            };
            self.event_bus.publish(
                RuntimeEvent::new(
                    RuntimeEventKind::ResourcePressure,
                    ws,
                    backend,
                    EventSeverity::Error,
                    format!(
                        "UID process count ({uid_process_count}) reached safety gate ({PROCESS_COUNT_BLOCK_THRESHOLD}); non-essential spawns paused to avoid Phantom Process Killer"
                    ),
                )
                .with_hint("Wait for active tasks to finish or stop idle services before spawning more processes.")
                .with_meta(json!({
                    "kind": "process_count",
                    "count": uid_process_count,
                    "warn_threshold": PROCESS_COUNT_WARN_THRESHOLD,
                    "block_threshold": PROCESS_COUNT_BLOCK_THRESHOLD,
                })),
            );
            decision
        } else if uid_process_count >= PROCESS_COUNT_WARN_THRESHOLD {
            self.event_bus.publish(
                RuntimeEvent::new(
                    RuntimeEventKind::ResourcePressure,
                    ws,
                    backend,
                    EventSeverity::Warn,
                    format!(
                        "UID process count ({uid_process_count}) exceeded soft threshold ({PROCESS_COUNT_WARN_THRESHOLD})"
                    ),
                )
                .with_hint("Consider lowering max_parallel_jobs or stopping unused background services.")
                .with_meta(json!({
                    "kind": "process_count",
                    "count": uid_process_count,
                    "warn_threshold": PROCESS_COUNT_WARN_THRESHOLD,
                })),
            );
            SpawnGateDecision::Warn {
                current_count: uid_process_count,
            }
        } else {
            SpawnGateDecision::Allow {
                current_count: uid_process_count,
            }
        }
    }

    /// Evaluates summed PSS memory against `threshold_pct` (default 60%) of `MemTotal`.
    pub fn evaluate_memory_pressure(
        &self,
        ws: &str,
        backend: &str,
        total_pss_kb: u64,
        mem_total_kb: u64,
        threshold_pct: u8,
    ) -> bool {
        if let Ok(mut snap) = self.snapshot.lock() {
            snap.last_total_pss_kb = total_pss_kb;
            snap.mem_total_kb = mem_total_kb;
        }
        if mem_total_kb == 0 {
            return false;
        }
        let pct = total_pss_kb.saturating_mul(100) / mem_total_kb;
        if pct >= u64::from(threshold_pct) {
            self.event_bus.publish(
                RuntimeEvent::new(
                    RuntimeEventKind::ResourcePressure,
                    ws,
                    backend,
                    EventSeverity::Warn,
                    format!(
                        "Workspace memory PSS ({} MB, {pct}% of {} MB) exceeded {threshold_pct}% threshold",
                        total_pss_kb / 1024,
                        mem_total_kb / 1024
                    ),
                )
                .with_hint("Stop the heaviest running task or offload builds to a Remote SSH / Cloud Sandbox backend.")
                .with_meta(json!({
                    "kind": "memory_pss",
                    "pss_kb": total_pss_kb,
                    "mem_total_kb": mem_total_kb,
                    "percent": pct,
                    "threshold_pct": threshold_pct,
                })),
            );
            return true;
        }
        false
    }

    /// Aggregates PSS (in kB) for each managed root process tree grouped by its `ProcTag` label.
    pub fn group_pss_by_tag(
        &self,
        roots: &BTreeMap<u32, ProcTag>,
        edges: &[(u32, u32)],
        pid_pss_kb: &BTreeMap<u32, u64>,
    ) -> BTreeMap<String, u64> {
        let mut totals: BTreeMap<String, u64> = BTreeMap::new();
        for (&root_pid, tag) in roots {
            let tree = build_descendant_pids(root_pid, edges);
            let sum: u64 = tree
                .into_iter()
                .filter_map(|pid| pid_pss_kb.get(&pid).copied())
                .sum();
            *totals.entry(proc_tag_label(tag)).or_insert(0) += sum;
        }
        totals
    }

    pub fn record_service_exit(
        &self,
        service_name: &str,
        policy: RestartPolicy,
        exit_code: i32,
    ) -> ServiceRestartDecision {
        self.restarts
            .lock()
            .map(|mut t| t.record_exit(service_name, policy, exit_code))
            .unwrap_or(ServiceRestartDecision::DoNotRestart)
    }

    pub fn reset_service_restarts(&self, service_name: &str) {
        if let Ok(mut t) = self.restarts.lock() {
            t.reset(service_name);
        }
    }

    pub fn snapshot(&self) -> SupervisorSnapshot {
        self.snapshot.lock().map(|s| s.clone()).unwrap_or_default()
    }
}
