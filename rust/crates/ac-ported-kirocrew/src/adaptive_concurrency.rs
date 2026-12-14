//! Deterministic AIMD concurrency scaling policy and smooth weighted round-robin
//! task-queue lane scheduler.
//!
//! Differential-test gated (`rust-anything gate` PASS) port of KiroCrew's
//! `adaptive/signals.py`, `adaptive/policy.py`, and `taskq/lanes.py`.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use serde::{Deserialize, Serialize};

// ── Signal constants ─────────────────────────────────────────────────────────

pub const SIGNAL_LOOP_LAG: &str = "loop_lag";
pub const SIGNAL_MEMORY: &str = "memory";
pub const SIGNAL_FDS: &str = "fds";
pub const SIGNAL_PROCS: &str = "procs";
pub const SIGNAL_START_LATENCY: &str = "start_latency";
pub const SIGNAL_TIMEOUTS: &str = "timeouts";
pub const SIGNAL_COMPLETION: &str = "completion_rate";
pub const SIGNAL_SLOW_KEYS: &str = "slow_keys";
pub const SIGNAL_GATE_FAILURES: &str = "gate_failures";
pub const SIGNAL_GATE_SLOW_INITS: &str = "gate_slow_inits";

pub const HEALTH_ACTIVE_SESSIONS: &str = "health_active_sessions";
pub const HEALTH_CRON_QUEUE: &str = "health_cron_queue";
pub const HEALTH_CPU: &str = "health_cpu";
pub const HEALTH_LOOP_LAG: &str = "health_loop_lag";
pub const HEALTH_SAMPLE_STALE: &str = "health_sample_stale";
pub const HEALTH_STALE_FLOOR_SECS: f64 = 15.0;
pub const HEALTH_STALE_CADENCE_MULTIPLE: f64 = 3.0;

pub const MODE_AIMD: &str = "aimd";
pub const MODE_FIXED: &str = "fixed";

pub const ACTION_HOLD: &str = "hold";
pub const ACTION_DECREASE: &str = "decrease";
pub const ACTION_INCREASE: &str = "increase";
pub const ACTION_PAUSE: &str = "pause";
pub const ACTION_PROBE: &str = "probe";
pub const ACTION_RESUME: &str = "resume";
pub const ACTION_FIXED: &str = "fixed";

pub const DEFAULT_INITIAL: i64 = 4;
pub const DEFAULT_FLOOR: i64 = 1;
pub const DEFAULT_GATE_CEILING: i64 = 8;
pub const DEFAULT_DECREASE_FACTOR: f64 = 0.5;
pub const DEFAULT_DECREASE_COOLDOWN_SECS: f64 = 30.0;
pub const DEFAULT_INCREASE_CLEAN_SECS: f64 = 30.0;
pub const DEFAULT_INCREASE_SUCCESSES: i64 = 20;
pub const DEFAULT_SLOW_START: bool = true;
pub const DEFAULT_SLOW_START_CLEAN_SECS: f64 = 5.0;
pub const DEFAULT_SLOW_START_SUCCESSES: i64 = 1;
pub const DEFAULT_SLOW_START_FACTOR: i64 = 2;
pub const DEFAULT_IDLE_RECOVERY_SECS: f64 = 60.0;

pub const SYSTEM_LANE: &str = "system";
pub const SUBAGENT_PREFIX: &str = "subagent:";
pub const PRINCIPAL_LANE_PREFIX: &str = "principal:";
pub const DEFAULT_WEIGHT: i64 = 1;
pub const MAX_WEIGHT: i64 = 64;

fn py_max_f64(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}

fn fmt_py_f0(v: f64) -> String {
    if v.is_nan() {
        return "nan".into();
    }
    if v.is_infinite() {
        return if v.is_sign_negative() { "-inf" } else { "inf" }.into();
    }
    format!("{:.0}", v.round_ties_even())
}

fn action_rank(action: &str) -> u8 {
    match action {
        ACTION_HOLD => 0,
        ACTION_INCREASE => 1,
        ACTION_DECREASE => 2,
        ACTION_RESUME => 3,
        ACTION_PROBE => 4,
        ACTION_PAUSE => 5,
        _ => 0,
    }
}

// ── Adaptive signals ─────────────────────────────────────────────────────────

/// Classifier thresholds (defaults match RFC §5.2 starting values).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Thresholds {
    pub lag_decrease_ms: f64,
    pub lag_increase_ms: f64,
    pub lag_severe_ms: f64,
    pub mem_pressure_mb: f64,
    pub mem_critical_mb: f64,
    pub fd_ratio: f64,
    pub proc_ratio: f64,
    pub timeout_rate: f64,
    pub timeout_min_events: i64,
    pub start_p95_ms: f64,
    pub completion_rate: f64,
    pub completion_min_admitted: i64,
    pub slow_keys: i64,
    pub gate_failures: i64,
    pub gate_failure_window_secs: f64,
    pub gate_slow_inits: i64,
    pub severe_samples: i64,
}

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            lag_decrease_ms: 250.0,
            lag_increase_ms: 100.0,
            lag_severe_ms: 2000.0,
            mem_pressure_mb: 4096.0,
            mem_critical_mb: 2048.0,
            fd_ratio: 0.8,
            proc_ratio: 0.9,
            timeout_rate: 0.2,
            timeout_min_events: 2,
            start_p95_ms: 30_000.0,
            completion_rate: 0.5,
            completion_min_admitted: 5,
            slow_keys: 2,
            gate_failures: 2,
            gate_failure_window_secs: 60.0,
            gate_slow_inits: 2,
            severe_samples: 2,
        }
    }
}

/// Daemon spawn-gate admission snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpawnGateStats {
    pub capacity: i64,
    pub floor: i64,
    pub ceiling: i64,
    pub in_flight: i64,
    pub queued: i64,
    pub successes: i64,
    pub failures: i64,
    pub neutral: i64,
    pub slow_inits: i64,
    pub failing_pools: i64,
    pub slow_init_pools: i64,
    pub failing_servers: i64,
    pub slow_init_servers: i64,
}

impl Default for SpawnGateStats {
    fn default() -> Self {
        Self {
            capacity: 0,
            floor: 1,
            ceiling: 8,
            in_flight: 0,
            queued: 0,
            successes: 0,
            failures: 0,
            neutral: 0,
            slow_inits: 0,
            failing_pools: -1,
            slow_init_pools: -1,
            failing_servers: -1,
            slow_init_servers: -1,
        }
    }
}

impl SpawnGateStats {
    #[must_use]
    pub const fn failing_spread(self) -> i64 {
        if self.failing_servers >= 0 {
            self.failing_servers
        } else {
            self.failing_pools
        }
    }

    #[must_use]
    pub const fn slow_init_spread(self) -> i64 {
        if self.slow_init_servers >= 0 {
            self.slow_init_servers
        } else {
            self.slow_init_pools
        }
    }
}

/// One periodic controller observation of the host and both admission points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub t: f64,
    pub loop_lag_ms: f64,
    pub rss_mb: f64,
    pub free_mem_mb: f64,
    pub fd_count: i64,
    pub fd_limit: i64,
    pub proc_count: i64,
    pub proc_limit: i64,
    pub start_latency_p50_ms: f64,
    pub start_latency_p95_ms: f64,
    pub attributable_timeout_rate: f64,
    pub attributable_timeouts: i64,
    pub completion_rate: f64,
    pub admitted_in_window: i64,
    pub completions: i64,
    pub slow_or_failing_keys: i64,
    pub per_provider_429: BTreeMap<String, i64>,
    pub spawn_gate: SpawnGateStats,
    pub gate_failures_in_window: i64,
    pub running: i64,
    pub queued: i64,
    pub healthy_in_flight: i64,
    pub progressing: i64,
    pub saturating: i64,
    pub saturating_demand: i64,
    pub active_sessions: i64,
    pub cron_queue_depth: i64,
    pub cpu_pressure: f64,
    pub observed_at: f64,
}

impl Default for Sample {
    fn default() -> Self {
        Self {
            t: 0.0,
            loop_lag_ms: 0.0,
            rss_mb: -1.0,
            free_mem_mb: -1.0,
            fd_count: -1,
            fd_limit: 0,
            proc_count: -1,
            proc_limit: 0,
            start_latency_p50_ms: 0.0,
            start_latency_p95_ms: 0.0,
            attributable_timeout_rate: 0.0,
            attributable_timeouts: 0,
            completion_rate: 1.0,
            admitted_in_window: 0,
            completions: 0,
            slow_or_failing_keys: 0,
            per_provider_429: BTreeMap::new(),
            spawn_gate: SpawnGateStats::default(),
            gate_failures_in_window: 0,
            running: 0,
            queued: 0,
            healthy_in_flight: 0,
            progressing: 0,
            saturating: -1,
            saturating_demand: -1,
            active_sessions: -1,
            cron_queue_depth: -1,
            cpu_pressure: -1.0,
            observed_at: -1.0,
        }
    }
}

impl Sample {
    #[must_use]
    pub fn age_secs(&self) -> f64 {
        if self.observed_at < 0.0 {
            0.0
        } else {
            py_max_f64(0.0, self.t - self.observed_at)
        }
    }

    #[must_use]
    pub const fn demand(&self) -> i64 {
        self.running + self.queued
    }

    #[must_use]
    pub const fn at_cap_running(&self) -> i64 {
        if self.saturating >= 0 {
            self.saturating
        } else {
            self.running
        }
    }

    #[must_use]
    pub const fn at_cap_demand(&self) -> i64 {
        if self.saturating_demand >= 0 {
            self.saturating_demand
        } else {
            self.demand()
        }
    }
}

/// Pure host-pressure classification for one `Sample`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PressureReport {
    pub signals: BTreeSet<String>,
    pub corroborated: bool,
    pub severe: bool,
    pub clear_for_increase: bool,
    pub throttled_providers: BTreeSet<String>,
    pub gate_clear_for_increase: bool,
}

impl PressureReport {
    #[must_use]
    pub fn any(&self) -> bool {
        !self.signals.is_empty()
    }

    /// Signals the execution cap reads: work evidence only (excludes `loop_lag` and `memory`).
    #[must_use]
    pub fn exec_signals(&self) -> Vec<&str> {
        self.signals
            .iter()
            .map(String::as_str)
            .filter(|&s| s != SIGNAL_LOOP_LAG && s != SIGNAL_MEMORY)
            .collect()
    }

    #[must_use]
    pub fn exec_corroborated(&self) -> bool {
        self.exec_signals().len() >= 2
    }

    /// Signals the spawn gate reads (excludes gateway `loop_lag`).
    #[must_use]
    pub fn gate_signals(&self) -> Vec<&str> {
        self.signals
            .iter()
            .map(String::as_str)
            .filter(|&s| s != SIGNAL_LOOP_LAG)
            .collect()
    }

    #[must_use]
    pub fn gate_corroborated(&self) -> bool {
        let gs = self.gate_signals();
        gs.iter().any(|&s| {
            matches!(s, SIGNAL_MEMORY | SIGNAL_GATE_FAILURES | SIGNAL_GATE_SLOW_INITS)
        }) || gs.len() >= 2
    }

    #[must_use]
    pub fn gate_severe(&self) -> bool {
        self.signals.contains(SIGNAL_MEMORY)
    }
}

fn spans_pools(pools: i64, th: &Thresholds) -> bool {
    pools < 0 || pools >= th.slow_keys
}

/// Pure classifier: one `Sample` + `Thresholds` -> `PressureReport`.
#[must_use]
pub fn classify(sample: &Sample, th: &Thresholds) -> PressureReport {
    let mut signals = BTreeSet::new();
    let mut severe = false;

    if sample.loop_lag_ms >= th.lag_decrease_ms {
        signals.insert(SIGNAL_LOOP_LAG.to_string());
    }
    if sample.loop_lag_ms >= th.lag_severe_ms {
        severe = true;
    }
    if sample.free_mem_mb >= 0.0
        && th.mem_critical_mb > 0.0
        && sample.free_mem_mb <= th.mem_critical_mb
    {
        signals.insert(SIGNAL_MEMORY.to_string());
        severe = true;
    }
    if sample.fd_limit > 0
        && sample.fd_count >= 0
        && (sample.fd_count as f64) >= th.fd_ratio * (sample.fd_limit as f64)
    {
        signals.insert(SIGNAL_FDS.to_string());
    }
    if sample.proc_limit > 0
        && sample.proc_count >= 0
        && (sample.proc_count as f64) >= th.proc_ratio * (sample.proc_limit as f64)
    {
        signals.insert(SIGNAL_PROCS.to_string());
    }
    if th.start_p95_ms > 0.0 && sample.start_latency_p95_ms >= th.start_p95_ms {
        signals.insert(SIGNAL_START_LATENCY.to_string());
    }
    if sample.attributable_timeouts >= th.timeout_min_events
        && th.timeout_rate > 0.0
        && sample.attributable_timeout_rate >= th.timeout_rate
    {
        signals.insert(SIGNAL_TIMEOUTS.to_string());
    }
    if sample.admitted_in_window >= th.completion_min_admitted
        && sample.completion_rate < th.completion_rate
    {
        signals.insert(SIGNAL_COMPLETION.to_string());
    }
    if th.slow_keys > 0 && sample.slow_or_failing_keys >= th.slow_keys {
        signals.insert(SIGNAL_SLOW_KEYS.to_string());
    }
    if th.gate_failures > 0
        && sample.gate_failures_in_window >= th.gate_failures
        && spans_pools(sample.spawn_gate.failing_spread(), th)
    {
        signals.insert(SIGNAL_GATE_FAILURES.to_string());
    }
    if th.gate_slow_inits > 0
        && sample.spawn_gate.slow_inits >= th.gate_slow_inits
        && spans_pools(sample.spawn_gate.slow_init_spread(), th)
    {
        signals.insert(SIGNAL_GATE_SLOW_INITS.to_string());
    }

    let corroborated = signals.contains(SIGNAL_LOOP_LAG)
        || signals.contains(SIGNAL_MEMORY)
        || signals.len() >= 2;
    let mem_ok = sample.free_mem_mb < 0.0
        || th.mem_pressure_mb <= 0.0
        || sample.free_mem_mb >= th.mem_pressure_mb;
    let clear = signals.is_empty() && sample.loop_lag_ms < th.lag_increase_ms && mem_ok;
    let gate_clear = !signals.iter().any(|s| s != SIGNAL_LOOP_LAG) && mem_ok;
    let throttled_providers = sample
        .per_provider_429
        .iter()
        .filter(|&(_, &c)| c > 0)
        .map(|(k, _)| k.clone())
        .collect();

    PressureReport {
        signals,
        corroborated,
        severe,
        clear_for_increase: clear,
        throttled_providers,
        gate_clear_for_increase: gate_clear,
    }
}

/// Health telemetry thresholds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HealthThresholds {
    pub active_sessions: i64,
    pub cron_queue_depth: i64,
    pub cpu_pressure: f64,
    pub loop_lag_ms: f64,
    pub sample_max_age_secs: f64,
}

impl Default for HealthThresholds {
    fn default() -> Self {
        Self {
            active_sessions: 16,
            cron_queue_depth: 8,
            cpu_pressure: 0.9,
            loop_lag_ms: 250.0,
            sample_max_age_secs: HEALTH_STALE_FLOOR_SECS,
        }
    }
}

impl HealthThresholds {
    #[must_use]
    pub fn for_cadence(sample_secs: f64) -> Self {
        Self {
            sample_max_age_secs: py_max_f64(
                HEALTH_STALE_FLOOR_SECS,
                HEALTH_STALE_CADENCE_MULTIPLE * sample_secs,
            ),
            ..Self::default()
        }
    }
}

/// Evaluated host health telemetry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HealthTelemetry {
    pub signals: BTreeSet<String>,
    pub stale: bool,
    pub age_secs: f64,
    pub cron_collision_suspected: bool,
    pub renderer_suspected: bool,
}

/// Evaluate health telemetry flags for one `Sample`.
#[must_use]
pub fn health_telemetry(
    sample: &Sample,
    th: &HealthThresholds,
    now: Option<f64>,
) -> HealthTelemetry {
    let mut signals = BTreeSet::new();
    if sample.active_sessions >= 0
        && th.active_sessions > 0
        && sample.active_sessions >= th.active_sessions
    {
        signals.insert(HEALTH_ACTIVE_SESSIONS.to_string());
    }
    if sample.cron_queue_depth >= 0
        && th.cron_queue_depth > 0
        && sample.cron_queue_depth >= th.cron_queue_depth
    {
        signals.insert(HEALTH_CRON_QUEUE.to_string());
    }
    if sample.cpu_pressure >= 0.0
        && th.cpu_pressure > 0.0
        && sample.cpu_pressure >= th.cpu_pressure
    {
        signals.insert(HEALTH_CPU.to_string());
    }
    if th.loop_lag_ms > 0.0 && sample.loop_lag_ms >= th.loop_lag_ms {
        signals.insert(HEALTH_LOOP_LAG.to_string());
    }

    let mut age = sample.age_secs();
    if let Some(n) = now
        && sample.observed_at >= 0.0
    {
        age = py_max_f64(0.0, n - sample.observed_at);
    }
    let stale = th.sample_max_age_secs > 0.0 && age > th.sample_max_age_secs;
    if stale {
        signals.insert(HEALTH_SAMPLE_STALE.to_string());
    }
    let contention = signals.contains(HEALTH_CPU) || signals.contains(HEALTH_LOOP_LAG);
    let cron_collision_suspected = !stale && signals.contains(HEALTH_CRON_QUEUE) && contention;
    let renderer_suspected =
        !stale && signals.contains(HEALTH_ACTIVE_SESSIONS) && signals.contains(HEALTH_LOOP_LAG);

    HealthTelemetry {
        signals,
        stale,
        age_secs: age,
        cron_collision_suspected,
        renderer_suspected,
    }
}

// ── AIMD Policy ──────────────────────────────────────────────────────────────

/// Policy parameters for `AdaptivePolicy`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PolicyParams {
    pub exec_ceiling: i64,
    pub exec_initial: Option<i64>,
    pub floor: i64,
    pub gate_initial: i64,
    pub gate_floor: i64,
    pub gate_ceiling: i64,
    pub decrease_factor: f64,
    pub decrease_cooldown_secs: f64,
    pub increase_clean_secs: f64,
    pub increase_successes: i64,
    pub slow_start: bool,
    pub slow_start_clean_secs: f64,
    pub slow_start_successes: i64,
    pub slow_start_factor: i64,
    pub idle_recovery_secs: f64,
    pub mode: String,
    pub thresholds: Thresholds,
}

impl PolicyParams {
    #[must_use]
    pub fn with_exec_ceiling(exec_ceiling: i64) -> Self {
        Self {
            exec_ceiling,
            exec_initial: None,
            floor: DEFAULT_FLOOR,
            gate_initial: DEFAULT_INITIAL,
            gate_floor: DEFAULT_FLOOR,
            gate_ceiling: DEFAULT_GATE_CEILING,
            decrease_factor: DEFAULT_DECREASE_FACTOR,
            decrease_cooldown_secs: DEFAULT_DECREASE_COOLDOWN_SECS,
            increase_clean_secs: DEFAULT_INCREASE_CLEAN_SECS,
            increase_successes: DEFAULT_INCREASE_SUCCESSES,
            slow_start: DEFAULT_SLOW_START,
            slow_start_clean_secs: DEFAULT_SLOW_START_CLEAN_SECS,
            slow_start_successes: DEFAULT_SLOW_START_SUCCESSES,
            slow_start_factor: DEFAULT_SLOW_START_FACTOR,
            idle_recovery_secs: DEFAULT_IDLE_RECOVERY_SECS,
            mode: MODE_AIMD.to_string(),
            thresholds: Thresholds::default(),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.mode != MODE_AIMD && self.mode != MODE_FIXED {
            return Err(format!("mode must be aimd or fixed, got {}", self.mode));
        }
        if self.floor < 1 || self.gate_floor < 1 {
            return Err("floor must be >= 1".into());
        }
        if self.exec_ceiling < 1 {
            return Err("exec_ceiling must be >= 1".into());
        }
        if self.decrease_factor <= 0.0
            || self.decrease_factor >= 1.0
            || self.decrease_factor.is_nan()
        {
            return Err("decrease_factor must be in (0, 1)".into());
        }
        if self.slow_start_factor < 2 {
            return Err("slow_start_factor must be >= 2".into());
        }
        if self.idle_recovery_secs <= 0.0 || self.idle_recovery_secs.is_nan() {
            return Err("idle_recovery_secs must be > 0".into());
        }
        Ok(())
    }

    #[must_use]
    pub fn exec_floor(&self) -> i64 {
        self.floor.min(self.exec_ceiling)
    }

    #[must_use]
    pub fn exec_start(&self) -> i64 {
        let init = self.exec_initial.unwrap_or(self.exec_ceiling);
        init.clamp(self.exec_floor(), self.exec_ceiling)
    }

    #[must_use]
    pub fn gate_start(&self) -> i64 {
        self.gate_initial
            .clamp(self.gate_floor, self.gate_floor.max(self.gate_ceiling))
    }
}

/// What the actuators should apply after one sample.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decision {
    pub effective_exec_cap: i64,
    pub spawn_gate_capacity: i64,
    pub paused: bool,
    pub probing: bool,
    pub action: String,
    pub reason: String,
    pub signals: Vec<String>,
    pub throttled_providers: Vec<String>,
    pub changed: bool,
}

/// Record of the last execution-cap decrease.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LastCut {
    pub t: f64,
    pub action: String,
    pub reason: String,
    pub signals: Vec<String>,
}

/// Read-only policy state snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PolicySnapshot {
    pub mode: String,
    pub effective_exec_cap: i64,
    pub exec_ceiling: i64,
    pub exec_floor: i64,
    pub slow_start: bool,
    pub spawn_gate_capacity: i64,
    pub gate_ceiling: i64,
    pub gate_floor: i64,
    pub paused: bool,
    pub probing: bool,
    pub last_cut: Option<LastCut>,
    pub last_exec_pressure_t: Option<f64>,
    pub decisions: i64,
    pub last: Option<Decision>,
}

fn decrease_target(cap: i64, healthy: i64, floor: i64, factor: f64) -> i64 {
    if cap <= floor {
        return floor;
    }
    let scaled = ((cap as f64) * factor).ceil() as i64;
    scaled.max(healthy).min(cap - 1).max(floor)
}

/// Deterministic two-track AIMD concurrency scaling state machine.
#[derive(Debug, Clone)]
pub struct AdaptivePolicy {
    p: PolicyParams,
    exec_cap: i64,
    gate_cap: i64,
    paused: bool,
    probing: bool,
    severe_streak: i64,
    slow_start_retired: bool,
    slow_start: bool,
    last_exec_decrease_at: f64,
    last_gate_decrease_at: f64,
    last_exec_increase_at: f64,
    last_gate_increase_at: f64,
    last_gate_pressure_at: f64,
    last_exec_pressure_at: f64,
    last_busy_at: f64,
    last_cut: Option<LastCut>,
    exec_success_base: i64,
    gate_success_base: i64,
    probe_base: Option<i64>,
    gate_failure_history: VecDeque<(f64, i64)>,
    last: Option<Decision>,
    decisions: i64,
}

impl AdaptivePolicy {
    pub fn new(params: PolicyParams) -> Result<Self, String> {
        params.validate()?;
        let exec_cap = params.exec_start();
        let gate_cap = params.gate_start();
        let slow_start = params.slow_start;
        Ok(Self {
            p: params,
            exec_cap,
            gate_cap,
            paused: false,
            probing: false,
            severe_streak: 0,
            slow_start_retired: false,
            slow_start,
            last_exec_decrease_at: f64::NEG_INFINITY,
            last_gate_decrease_at: f64::NEG_INFINITY,
            last_exec_increase_at: f64::NEG_INFINITY,
            last_gate_increase_at: f64::NEG_INFINITY,
            last_gate_pressure_at: f64::NEG_INFINITY,
            last_exec_pressure_at: f64::NEG_INFINITY,
            last_busy_at: f64::NEG_INFINITY,
            last_cut: None,
            exec_success_base: 0,
            gate_success_base: 0,
            probe_base: None,
            gate_failure_history: VecDeque::new(),
            last: None,
            decisions: 0,
        })
    }

    #[must_use]
    pub const fn exec_cap(&self) -> i64 {
        self.exec_cap
    }

    #[must_use]
    pub const fn gate_cap(&self) -> i64 {
        self.gate_cap
    }

    #[must_use]
    pub const fn paused(&self) -> bool {
        self.paused
    }

    #[must_use]
    pub const fn slow_start(&self) -> bool {
        self.slow_start
    }

    #[must_use]
    pub fn last_decision(&self) -> Option<&Decision> {
        self.last.as_ref()
    }

    pub fn update_params(&mut self, params: PolicyParams) -> Result<(), String> {
        params.validate()?;
        let old_ceiling = self.p.exec_ceiling;
        self.p = params;
        self.slow_start = self.p.slow_start && !self.slow_start_retired;
        let mut ec = self.exec_cap;
        if self.p.exec_ceiling > old_ceiling && ec >= old_ceiling {
            ec = self.p.exec_ceiling;
        }
        self.exec_cap = ec.clamp(self.p.exec_floor(), self.p.exec_ceiling);
        self.gate_cap = self
            .gate_cap
            .clamp(self.p.gate_floor, self.p.gate_floor.max(self.p.gate_ceiling));
        Ok(())
    }

    #[must_use]
    pub fn snapshot(&self) -> PolicySnapshot {
        PolicySnapshot {
            mode: self.p.mode.clone(),
            effective_exec_cap: self.exec_cap,
            exec_ceiling: self.p.exec_ceiling,
            exec_floor: self.p.exec_floor(),
            slow_start: self.slow_start,
            spawn_gate_capacity: self.gate_cap,
            gate_ceiling: self.p.gate_ceiling,
            gate_floor: self.p.gate_floor,
            paused: self.paused,
            probing: self.probing,
            last_cut: self.last_cut.clone(),
            last_exec_pressure_t: if self.last_exec_pressure_at == f64::NEG_INFINITY {
                None
            } else {
                Some(self.last_exec_pressure_at)
            },
            decisions: self.decisions,
            last: self.last.clone(),
        }
    }

    /// Observe one periodic sample and return the resulting concurrency decision.
    pub fn observe(&mut self, mut sample: Sample) -> Decision {
        self.decisions += 1;
        if self.p.mode == MODE_FIXED {
            self.paused = false;
            self.probing = false;
            self.exec_cap = self.p.exec_start();
            self.gate_cap = self.p.gate_start();
            return self.emit(
                ACTION_FIXED,
                "fixed mode: caps pinned at their initial values".into(),
                None,
            );
        }

        sample.gate_failures_in_window = self.windowed_gate_failures(&sample);
        self.rebase_dropped_gate_successes(&sample);
        let report = classify(&sample, &self.p.thresholds);
        let now = sample.t;
        if self.last_exec_increase_at == f64::NEG_INFINITY {
            self.last_exec_increase_at = now;
            self.last_gate_increase_at = now;
        }
        if !report.gate_signals().is_empty() {
            self.last_gate_pressure_at = now;
        }
        if !report.exec_signals().is_empty() {
            self.last_exec_pressure_at = now;
        }
        if sample.demand() > 0 {
            self.last_busy_at = now;
        }
        self.severe_streak = if report.gate_severe() {
            self.severe_streak + 1
        } else {
            0
        };
        if report.corroborated {
            self.retire_slow_start();
        }

        let (exec_action, exec_note) = self.exec_step(&sample, &report);
        let (gate_action, gate_note) = self.gate_step(&sample, &report);
        let action = if action_rank(gate_action) > action_rank(exec_action) {
            gate_action
        } else {
            exec_action
        };
        let mut moved = Vec::new();
        if exec_action != ACTION_HOLD {
            moved.push(exec_note.clone());
        }
        if gate_action != ACTION_HOLD {
            moved.push(gate_note.clone());
        }
        let reason = if moved.is_empty() {
            let gate_news = self.paused || (report.any() && report.exec_signals().is_empty());
            if gate_news { gate_note } else { exec_note }
        } else if exec_action == ACTION_DECREASE && gate_action == ACTION_DECREASE {
            let sigs: Vec<&str> = report.signals.iter().map(String::as_str).collect();
            format!("corroborated pressure: {}", sigs.join(","))
        } else {
            moved.join("; ")
        };
        self.emit(action, reason, Some(&report))
    }

    fn retire_slow_start(&mut self) {
        self.slow_start_retired = true;
        self.slow_start = false;
    }

    fn windowed_gate_failures(&mut self, sample: &Sample) -> i64 {
        let cum = sample.spawn_gate.failures;
        let now = sample.t;
        let window = self.p.thresholds.gate_failure_window_secs;
        if let Some(&(_, last_cum)) = self.gate_failure_history.back()
            && cum < last_cum
        {
            self.gate_failure_history.clear();
        }
        self.gate_failure_history.push_back((now, cum));
        while self.gate_failure_history.len() > 1 && self.gate_failure_history[1].0 <= now - window
        {
            self.gate_failure_history.pop_front();
        }
        let base = self.gate_failure_history.front().map_or(cum, |x| x.1);
        (cum - base).max(0)
    }

    fn rebase_dropped_gate_successes(&mut self, sample: &Sample) {
        let g = &sample.spawn_gate;
        if g.capacity <= 0 && g.successes == 0 && g.failures == 0 && g.neutral == 0 {
            return;
        }
        if g.successes < self.gate_success_base {
            self.gate_success_base = g.successes;
        }
    }

    fn idle_for(&self, sample: &Sample, since_pressure: f64) -> f64 {
        if sample.demand() > 0 {
            return 0.0;
        }
        let mut since = py_max_f64(since_pressure, self.last_busy_at);
        if since == f64::NEG_INFINITY {
            since = self.last_exec_increase_at;
        }
        py_max_f64(0.0, sample.t - since)
    }

    fn exec_step(&mut self, sample: &Sample, report: &PressureReport) -> (&'static str, String) {
        let now = sample.t;
        if report.exec_corroborated() {
            if now - self.last_exec_decrease_at < self.p.decrease_cooldown_secs {
                return (ACTION_HOLD, "pressure inside the decrease cooldown".into());
            }
            let new_exec = decrease_target(
                self.exec_cap,
                sample.healthy_in_flight,
                self.p.exec_floor(),
                self.p.decrease_factor,
            );
            if new_exec == self.exec_cap {
                return (
                    ACTION_HOLD,
                    "pressure at the floor; nothing left to cut".into(),
                );
            }
            self.exec_cap = new_exec;
            self.last_exec_decrease_at = now;
            self.exec_success_base = sample.completions;
            let sigs: Vec<String> = report.exec_signals().into_iter().map(str::to_string).collect();
            let reason = format!("corroborated pressure: {}", sigs.join(","));
            self.last_cut = Some(LastCut {
                t: sample.t,
                action: ACTION_DECREASE.to_string(),
                reason: reason.clone(),
                signals: sigs,
            });
            return (ACTION_DECREASE, reason);
        }
        if !report.exec_signals().is_empty() {
            return (ACTION_HOLD, "single uncorroborated signal".into());
        }
        self.exec_maybe_increase(sample, report)
    }

    fn exec_maybe_increase(
        &mut self,
        sample: &Sample,
        report: &PressureReport,
    ) -> (&'static str, String) {
        let now = sample.t;
        let window = if self.slow_start {
            self.p.slow_start_clean_secs
        } else {
            self.p.increase_clean_secs
        };
        let exec_successes = sample.completions - self.exec_success_base;
        if now - self.last_exec_pressure_at < window {
            return (ACTION_HOLD, "clear; waiting out the clean window".into());
        }
        if now - self.last_exec_increase_at < window {
            return (ACTION_HOLD, "clear; one increase per window".into());
        }
        let target = self.p.exec_ceiling;
        let required = if self.slow_start {
            self.p.slow_start_successes.max(1)
        } else {
            self.p.increase_successes.min(self.exec_cap).max(1)
        };
        let completion_earned = exec_successes >= required;
        let progress_probe = sample.progressing > 0
            && sample.queued > 0
            && sample.at_cap_running() >= self.exec_cap
            && report.throttled_providers.is_empty();
        if self.exec_cap < target
            && (completion_earned || progress_probe)
            && sample.at_cap_demand() >= self.exec_cap
        {
            let probed = !completion_earned;
            self.exec_cap = if probed {
                target.min(self.exec_cap + 1)
            } else {
                self.step_up(self.exec_cap, target)
            };
            self.exec_success_base = sample.completions;
            self.last_exec_increase_at = now;
            if probed {
                return (ACTION_INCREASE, "fresh progress earned one exec probe".into());
            }
            if self.slow_start {
                return (
                    ACTION_INCREASE,
                    format!(
                        "clean window earned x{} (slow start)",
                        self.p.slow_start_factor
                    ),
                );
            }
            return (ACTION_INCREASE, "clean window earned +1".into());
        }
        let idle_secs = self.idle_for(sample, self.last_exec_pressure_at);
        if self.exec_cap < self.p.exec_start().min(target) && idle_secs >= self.p.idle_recovery_secs
        {
            self.exec_cap += 1;
            self.exec_success_base = sample.completions;
            self.last_exec_increase_at = now;
            return (
                ACTION_INCREASE,
                format!(
                    "idle and clear for {}s: +1 toward the fresh-start cap {}",
                    fmt_py_f0(idle_secs),
                    self.p.exec_start()
                ),
            );
        }
        (ACTION_HOLD, self.hold_reason(sample, exec_successes))
    }

    fn hold_reason(&self, sample: &Sample, exec_successes: i64) -> String {
        let cap = self.exec_cap;
        if cap >= self.p.exec_ceiling {
            return "clear; exec cap at the ceiling".into();
        }
        if sample.demand() <= 0 && cap < self.p.exec_start() {
            let wait = py_max_f64(
                0.0,
                self.p.idle_recovery_secs - self.idle_for(sample, self.last_exec_pressure_at),
            );
            return format!(
                "idle; restoring toward {} in {}s",
                self.p.exec_start(),
                fmt_py_f0(wait)
            );
        }
        if sample.demand() < cap {
            return format!(
                "clear; no demand at the cap ({} running or queued < {})",
                sample.demand(),
                cap
            );
        }
        let required = if self.slow_start {
            self.p.slow_start_successes.max(1)
        } else {
            self.p.increase_successes.min(cap).max(1)
        };
        format!(
            "clear; increase not yet earned ({}/{required} completions since the last change)",
            exec_successes.max(0)
        )
    }

    fn gate_step(&mut self, sample: &Sample, report: &PressureReport) -> (&'static str, String) {
        let now = sample.t;
        if self.paused {
            return self.gate_while_paused(sample, report);
        }
        if self.severe_streak >= self.p.thresholds.severe_samples {
            let why = format!("severe pressure for {} samples", self.severe_streak);
            self.paused = true;
            self.probing = false;
            self.retire_slow_start();
            let old_gate = self.gate_cap;
            self.gate_cap = self.p.gate_floor;
            self.last_gate_decrease_at = now;
            if self.gate_cap != old_gate {
                self.gate_success_base = sample.spawn_gate.successes;
            }
            return (ACTION_PAUSE, format!("spawn gate paused: {why}"));
        }
        if report.gate_corroborated() {
            if now - self.last_gate_decrease_at < self.p.decrease_cooldown_secs {
                return (ACTION_HOLD, "pressure inside the decrease cooldown".into());
            }
            let new_gate =
                decrease_target(self.gate_cap, 0, self.p.gate_floor, self.p.decrease_factor);
            if new_gate == self.gate_cap {
                return (
                    ACTION_HOLD,
                    "pressure at the floor; nothing left to cut".into(),
                );
            }
            self.gate_cap = new_gate;
            self.last_gate_decrease_at = now;
            self.gate_success_base = sample.spawn_gate.successes;
            return (
                ACTION_DECREASE,
                format!(
                    "spawn gate: corroborated pressure: {}",
                    report.gate_signals().join(",")
                ),
            );
        }
        if !report.gate_signals().is_empty() {
            return (ACTION_HOLD, "single uncorroborated signal".into());
        }
        self.gate_maybe_increase(sample, report)
    }

    fn gate_maybe_increase(
        &mut self,
        sample: &Sample,
        report: &PressureReport,
    ) -> (&'static str, String) {
        let now = sample.t;
        if !report.gate_clear_for_increase {
            return (ACTION_HOLD, "clear but inside the hysteresis band".into());
        }
        let window = if self.slow_start {
            self.p.slow_start_clean_secs
        } else {
            self.p.increase_clean_secs
        };
        if now - self.last_gate_pressure_at < window {
            return (ACTION_HOLD, "clear; waiting out the clean window".into());
        }
        if now - self.last_gate_increase_at < window {
            return (ACTION_HOLD, "clear; one increase per window".into());
        }
        let gate = &sample.spawn_gate;
        let gate_successes = gate.successes - self.gate_success_base;
        let gate_demand = gate.queued > 0 || gate.in_flight >= self.gate_cap;
        if self.gate_cap < self.p.gate_ceiling
            && gate_successes >= self.p.increase_successes.max(1)
            && gate_demand
        {
            let before = self.gate_cap;
            self.gate_cap = self.step_up(self.gate_cap, self.p.gate_ceiling);
            self.gate_success_base = gate.successes;
            self.last_gate_increase_at = now;
            return (
                ACTION_INCREASE,
                format!(
                    "spawn gate target {before} -> {} on backend inits",
                    self.gate_cap
                ),
            );
        }
        let quiet = now - py_max_f64(self.last_gate_pressure_at, self.last_gate_decrease_at);
        if self.gate_cap < self.p.gate_start() && quiet >= self.p.idle_recovery_secs {
            let before = self.gate_cap;
            self.gate_cap = before + 1;
            self.gate_success_base = gate.successes;
            self.last_gate_increase_at = now;
            return (
                ACTION_INCREASE,
                format!(
                    "spawn gate {before} -> {}: none of its signals for {}s, toward its fresh-start {}",
                    self.gate_cap,
                    fmt_py_f0(quiet),
                    self.p.gate_start()
                ),
            );
        }
        (ACTION_HOLD, "clear; spawn gate holds".into())
    }

    fn gate_while_paused(
        &mut self,
        sample: &Sample,
        report: &PressureReport,
    ) -> (&'static str, String) {
        if report.gate_severe() {
            if self.probing {
                self.probing = false;
                return (
                    ACTION_PAUSE,
                    "spawn gate probe met severe pressure; re-paused".into(),
                );
            }
            return (ACTION_HOLD, "spawn gate paused: severe pressure persists".into());
        }
        if !self.probing {
            self.probing = true;
            self.probe_base = Some(sample.completions);
            return (
                ACTION_PROBE,
                "severe pressure cleared; spawn gate probing".into(),
            );
        }
        if report.gate_corroborated() {
            self.probing = false;
            self.last_gate_decrease_at = sample.t;
            return (
                ACTION_PAUSE,
                "spawn gate probe met corroborated pressure; re-paused".into(),
            );
        }
        let base = self.probe_base.unwrap_or(sample.completions);
        let probe_done = sample.completions > base && report.gate_signals().is_empty();
        let idle_secs = self.idle_for(sample, self.last_gate_pressure_at);
        let idle_done = !probe_done
            && report.gate_clear_for_increase
            && idle_secs >= self.p.idle_recovery_secs;
        if !(probe_done || idle_done) {
            return (ACTION_HOLD, "spawn gate probe in flight".into());
        }
        self.paused = false;
        self.probing = false;
        self.probe_base = None;
        self.last_gate_increase_at = sample.t;
        if idle_done {
            return (
                ACTION_RESUME,
                format!(
                    "idle and clear for {}s with no probe result; spawn gate resumes at its floor",
                    fmt_py_f0(idle_secs)
                ),
            );
        }
        let old_gate = self.gate_cap;
        self.gate_cap = (self.p.gate_floor + 1).clamp(self.p.gate_floor, self.p.gate_ceiling);
        if self.gate_cap != old_gate {
            self.gate_success_base = sample.spawn_gate.successes;
        }
        (
            ACTION_RESUME,
            "probe completed; spawn gate resumes at floor + 1".into(),
        )
    }

    fn step_up(&self, cap: i64, ceiling: i64) -> i64 {
        if self.slow_start {
            ceiling.min((cap + 1).max(cap.saturating_mul(self.p.slow_start_factor)))
        } else {
            ceiling.min(cap + 1)
        }
    }

    fn emit(&mut self, action: &str, reason: String, report: Option<&PressureReport>) -> Decision {
        let changed = self.last.as_ref().is_none_or(|prev| {
            prev.effective_exec_cap != self.exec_cap
                || prev.spawn_gate_capacity != self.gate_cap
                || prev.paused != self.paused
        });
        let dec = Decision {
            effective_exec_cap: self.exec_cap,
            spawn_gate_capacity: self.gate_cap,
            paused: self.paused,
            probing: self.probing,
            action: action.to_string(),
            reason,
            signals: report
                .map(|r| r.signals.iter().cloned().collect())
                .unwrap_or_default(),
            throttled_providers: report
                .map(|r| r.throttled_providers.iter().cloned().collect())
                .unwrap_or_default(),
            changed,
        };
        self.last = Some(dec.clone());
        dec
    }
}

// ── Smooth weighted round-robin lane scheduler ───────────────────────────────

/// Map a root session key to its fairness lane (`system` for automation/empty keys).
#[must_use]
pub fn lane_key_for(session_key: Option<&str>) -> String {
    let key = session_key.unwrap_or("");
    if key.is_empty()
        || key == "_hb"
        || key == "_bg"
        || key.starts_with("cron:")
        || key.starts_with("cron_")
        || key.starts_with("hook:")
        || key.starts_with("webhook:")
    {
        SYSTEM_LANE.to_string()
    } else {
        key.to_string()
    }
}

/// Returns true iff `lane` is the shared automation `system` lane.
#[must_use]
pub fn is_system_lane(lane: &str) -> bool {
    lane == SYSTEM_LANE
}

/// Clamp a weight integer to `1..=MAX_WEIGHT` (64).
#[must_use]
pub const fn clamp_weight(value: i64) -> i64 {
    if value < 1 {
        1
    } else if value > MAX_WEIGHT {
        MAX_WEIGHT
    } else {
        value
    }
}

/// Resolve a lane's effective weight from explicit weights, system weight, or default 1.
#[must_use]
pub fn lane_weight(lane: &str, weights: &HashMap<String, i64>, system_weight: i64) -> i64 {
    if let Some(&w) = weights.get(lane) {
        return clamp_weight(w);
    }
    if is_system_lane(lane) {
        return clamp_weight(system_weight);
    }
    DEFAULT_WEIGHT
}

/// Per-lane weight and running credit snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaneCreditSnapshot {
    pub weight: i64,
    pub credit: i64,
}

/// Smooth weighted round-robin scheduler over task-queue lanes.
#[derive(Debug, Clone, Default)]
pub struct LaneScheduler {
    weights: HashMap<String, i64>,
    system_weight: i64,
    credit: HashMap<String, i64>,
}

impl LaneScheduler {
    #[must_use]
    pub fn new(weights: HashMap<String, i64>, system_weight: i64) -> Self {
        Self {
            weights,
            system_weight,
            credit: HashMap::new(),
        }
    }

    #[must_use]
    pub fn weight_of(&self, lane: &str) -> i64 {
        lane_weight(lane, &self.weights, self.system_weight)
    }

    /// Choose the next contending lane; ties break toward the earliest lane in `contending`.
    pub fn pick<S: AsRef<str>>(&mut self, contending: &[S]) -> Option<String> {
        let mut lanes: Vec<String> = Vec::new();
        for raw in contending {
            let s = raw.as_ref();
            if !lanes.iter().any(|existing| existing == s) {
                lanes.push(s.to_string());
            }
        }
        if lanes.is_empty() {
            return None;
        }
        let mut total = 0i64;
        for lane in &lanes {
            let w = self.weight_of(lane);
            total += w;
            *self.credit.entry(lane.clone()).or_insert(0) += w;
        }
        let mut best_idx = 0usize;
        let mut best_score = (self.credit[&lanes[0]], 0i64);
        for (i, lane) in lanes.iter().enumerate().skip(1) {
            let sc = (self.credit[lane], -(i as i64));
            if sc > best_score {
                best_score = sc;
                best_idx = i;
            }
        }
        let chosen = lanes[best_idx].clone();
        if let Some(c) = self.credit.get_mut(&chosen) {
            *c -= total;
        }
        Some(chosen)
    }

    /// Drop idle lanes from running credit balance so they start even when they return.
    pub fn forget<S: AsRef<str>>(&mut self, lanes: &[S]) {
        for lane in lanes {
            self.credit.remove(lane.as_ref());
        }
    }

    /// Merge per-lane FIFO queues into one smooth weighted dispatch order up to `limit`.
    pub fn interleave<T: Clone>(
        &mut self,
        by_lane: &[(String, Vec<T>)],
        limit: usize,
    ) -> Vec<T> {
        let mut cursors: Vec<(String, usize, usize)> = by_lane
            .iter()
            .enumerate()
            .filter(|(_, (_, rows))| !rows.is_empty())
            .map(|(idx, (lane, _))| (lane.clone(), idx, 0usize))
            .collect();
        let mut out = Vec::new();
        while !cursors.is_empty() && out.len() < limit {
            let order: Vec<&str> = cursors.iter().map(|(l, _, _)| l.as_str()).collect();
            let Some(chosen) = self.pick(&order) else {
                break;
            };
            if let Some(pos) = cursors.iter().position(|(l, _, _)| l == &chosen) {
                let (_, lane_idx, cur) = cursors[pos];
                out.push(by_lane[lane_idx].1[cur].clone());
                if cur + 1 >= by_lane[lane_idx].1.len() {
                    cursors.remove(pos);
                } else {
                    cursors[pos].2 = cur + 1;
                }
            }
        }
        out
    }

    /// Pick the index of the next eligible entry from an arrival-ordered FIFO window.
    pub fn pick_index<T, F, E>(&mut self, entries: &[T], mut lane_of: F, mut eligible: E) -> Option<usize>
    where
        F: FnMut(&T) -> String,
        E: FnMut(&T) -> bool,
    {
        let mut order: Vec<String> = Vec::new();
        let mut heads: HashMap<String, usize> = HashMap::new();
        for (idx, entry) in entries.iter().enumerate() {
            if !eligible(entry) {
                continue;
            }
            let lane = lane_of(entry);
            if let std::collections::hash_map::Entry::Vacant(e) = heads.entry(lane.clone()) {
                e.insert(idx);
                order.push(lane);
            }
        }
        let chosen = self.pick(&order)?;
        heads.get(&chosen).copied()
    }

    #[must_use]
    pub fn snapshot(&self) -> BTreeMap<String, LaneCreditSnapshot> {
        self.credit
            .iter()
            .map(|(lane, &credit)| {
                (
                    lane.clone(),
                    LaneCreditSnapshot {
                        weight: self.weight_of(lane),
                        credit,
                    },
                )
            })
            .collect()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn aimd_exec_decrease_respects_healthy_floor_and_recovers() {
        let mut policy = AdaptivePolicy::new(PolicyParams::with_exec_ceiling(10)).unwrap();
        let mut s0 = Sample {
            t: 0.0,
            running: 10,
            healthy_in_flight: 6,
            fd_count: 900,
            fd_limit: 1000,
            proc_count: 950,
            proc_limit: 1000,
            free_mem_mb: 8192.0,
            ..Sample::default()
        };
        let d0 = policy.observe(s0.clone());
        assert_eq!(d0.action, ACTION_DECREASE);
        assert_eq!(d0.effective_exec_cap, 6);
        assert!(!policy.slow_start());

        // Inside 30s cooldown -> hold
        s0.t = 10.0;
        let d1 = policy.observe(s0.clone());
        assert_eq!(d1.action, ACTION_HOLD);
        assert_eq!(d1.effective_exec_cap, 6);

        // After cooldown with lower healthy_in_flight -> halves 6 -> 3
        s0.t = 35.0;
        s0.healthy_in_flight = 2;
        let d2 = policy.observe(s0);
        assert_eq!(d2.action, ACTION_DECREASE);
        assert_eq!(d2.effective_exec_cap, 3);

        // Clean congestion avoidance +1 after 30s and 3 completions (min(20, cap))
        let d3 = policy.observe(Sample {
            t: 70.0,
            running: 3,
            queued: 2,
            completions: 3,
            free_mem_mb: 8192.0,
            ..Sample::default()
        });
        assert_eq!(d3.action, ACTION_INCREASE);
        assert_eq!(d3.effective_exec_cap, 4);

        // Idle recovery +1 after 60s idle
        let d4 = policy.observe(Sample {
            t: 140.0,
            running: 0,
            queued: 0,
            completions: 3,
            free_mem_mb: 8192.0,
            ..Sample::default()
        });
        assert_eq!(d4.action, ACTION_INCREASE);
        assert_eq!(d4.effective_exec_cap, 5);
    }

    #[test]
    fn spawn_gate_pauses_on_two_severe_memory_samples_and_resumes_on_probe() {
        let mut policy = AdaptivePolicy::new(PolicyParams::with_exec_ceiling(8)).unwrap();
        let d1 = policy.observe(Sample {
            t: 0.0,
            free_mem_mb: 1024.0,
            ..Sample::default()
        });
        assert!(!d1.paused);
        let d2 = policy.observe(Sample {
            t: 5.0,
            free_mem_mb: 1024.0,
            ..Sample::default()
        });
        assert_eq!(d2.action, ACTION_PAUSE);
        assert!(d2.paused);
        assert_eq!(d2.spawn_gate_capacity, 1);
        assert_eq!(d2.effective_exec_cap, 8); // exec cap untouched by host-only memory!

        let d3 = policy.observe(Sample {
            t: 10.0,
            free_mem_mb: 6000.0,
            completions: 0,
            ..Sample::default()
        });
        assert_eq!(d3.action, ACTION_PROBE);
        assert!(d3.probing);

        let d4 = policy.observe(Sample {
            t: 15.0,
            free_mem_mb: 6000.0,
            completions: 1,
            ..Sample::default()
        });
        assert_eq!(d4.action, ACTION_RESUME);
        assert!(!d4.paused);
        assert_eq!(d4.spawn_gate_capacity, 2);
    }

    #[test]
    fn lane_scheduler_smooth_weighted_round_robin_matches_exact_order() {
        assert_eq!(lane_key_for(None), SYSTEM_LANE);
        assert_eq!(lane_key_for(Some("cron:nightly")), SYSTEM_LANE);
        assert_eq!(lane_key_for(Some("_hb")), SYSTEM_LANE);
        assert_eq!(lane_key_for(Some("chat-1")), "chat-1");

        let mut weights = HashMap::new();
        weights.insert("alpha".to_string(), 3);
        weights.insert("beta".to_string(), 1);
        let mut sched = LaneScheduler::new(weights, 1);
        let picks: Vec<String> = (0..5)
            .map(|_| sched.pick(&["alpha", "beta", "system"]).unwrap())
            .collect();
        // Smooth WRR with weights 3:1:1 spreads alpha smoothly instead of bursting
        assert_eq!(picks, vec!["alpha", "beta", "alpha", "system", "alpha"]);
        assert_eq!(sched.snapshot()["alpha"].credit, 0);
        assert_eq!(sched.snapshot()["beta"].credit, 0);
        assert_eq!(sched.snapshot()["system"].credit, 0);
    }
}
