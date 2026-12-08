//! Thermal, memory, and network resource guard for 6-8 GB Android devices.
//!
//! Reacts to `notify_system_state(thermal_status, network_available, avail_mem_mb)`:
//! - Enforces degraded mode when `available_memory_mb < 600` or `thermal_status >= 2` (MODERATE).
//! - Caps grep threads, parallel build jobs, Node heap (`512 MB` -> `384 MB`), and PTY ring size.
//! - Broadcasts `SystemHealthEvent` to connected UI clients.

use std::sync::{Arc, RwLock};

use ac_backend::LocalPackBackend;
use ac_protocol::v1::SystemHealthEvent;
use ac_pty::{DEGRADED_RING_BUFFER_BYTES, DEFAULT_RING_BUFFER_BYTES};
use tokio::sync::broadcast;

pub const THERMAL_STATUS_NONE: u32 = 0;
pub const THERMAL_STATUS_LIGHT: u32 = 1;
pub const THERMAL_STATUS_MODERATE: u32 = 2;
pub const THERMAL_STATUS_SEVERE: u32 = 3;
pub const LOW_MEMORY_THRESHOLD_MB: u32 = 600;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceBudget {
    pub degraded_mode: bool,
    pub max_grep_threads: usize,
    pub max_parallel_jobs: u32,
    pub node_max_old_space_mb: u32,
    pub pty_ring_buffer_bytes: usize,
}

#[derive(Debug, Clone)]
pub struct SystemHealthSnapshot {
    pub thermal_status: u32,
    pub network_available: bool,
    pub available_memory_mb: u32,
    pub degraded_mode_active: bool,
    pub warning_code: String,
    pub budget: ResourceBudget,
}

impl Default for SystemHealthSnapshot {
    fn default() -> Self {
        Self {
            thermal_status: THERMAL_STATUS_NONE,
            network_available: true,
            available_memory_mb: 2048,
            degraded_mode_active: false,
            warning_code: String::new(),
            budget: ResourceBudget {
                degraded_mode: false,
                max_grep_threads: 4,
                max_parallel_jobs: 2,
                node_max_old_space_mb: 512,
                pty_ring_buffer_bytes: DEFAULT_RING_BUFFER_BYTES,
            },
        }
    }
}

#[derive(Clone)]
pub struct ResourceGuard {
    state: Arc<RwLock<SystemHealthSnapshot>>,
    backend: Arc<LocalPackBackend>,
    health_tx: broadcast::Sender<SystemHealthEvent>,
}

impl ResourceGuard {
    pub fn new(backend: Arc<LocalPackBackend>) -> Self {
        let (health_tx, _) = broadcast::channel(64);
        Self {
            state: Arc::new(RwLock::new(SystemHealthSnapshot::default())),
            backend,
            health_tx,
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<SystemHealthEvent> {
        self.health_tx.subscribe()
    }

    pub fn snapshot(&self) -> SystemHealthSnapshot {
        self.state
            .read()
            .map(|s| s.clone())
            .unwrap_or_default()
    }

    pub fn evaluate_budget(
        thermal_status: u32,
        avail_mem_mb: u32,
    ) -> (bool, ResourceBudget, &'static str) {
        let thermal_hot = thermal_status >= THERMAL_STATUS_MODERATE;
        let low_mem = avail_mem_mb < LOW_MEMORY_THRESHOLD_MB;
        let degraded = thermal_hot || low_mem;

        let warning_code = if thermal_status >= THERMAL_STATUS_SEVERE {
            "THERMAL_THROTTLE"
        } else if low_mem {
            "LOW_MEMORY"
        } else if thermal_hot {
            "THERMAL_THROTTLE"
        } else {
            ""
        };

        let budget = if degraded {
            ResourceBudget {
                degraded_mode: true,
                max_grep_threads: if thermal_status >= THERMAL_STATUS_SEVERE { 1 } else { 2 },
                max_parallel_jobs: 1,
                node_max_old_space_mb: 384,
                pty_ring_buffer_bytes: DEGRADED_RING_BUFFER_BYTES,
            }
        } else {
            ResourceBudget {
                degraded_mode: false,
                max_grep_threads: 4,
                max_parallel_jobs: 2,
                node_max_old_space_mb: 512,
                pty_ring_buffer_bytes: DEFAULT_RING_BUFFER_BYTES,
            }
        };

        (degraded, budget, warning_code)
    }

    /// Updates runtime health state, adjusts `LocalPackBackend` degraded-mode memory caps,
    /// and broadcasts a `SystemHealthEvent` to all connected clients.
    pub fn notify_system_state(
        &self,
        thermal_status: u32,
        network_available: bool,
        avail_mem_mb: u32,
    ) -> SystemHealthEvent {
        let (degraded, budget, primary_warning) =
            Self::evaluate_budget(thermal_status, avail_mem_mb);

        let warning_code = if !primary_warning.is_empty() {
            primary_warning.to_string()
        } else if !network_available {
            "NETWORK_OFFLINE".to_string()
        } else {
            String::new()
        };

        self.backend.set_degraded_mode(degraded);

        let snap = SystemHealthSnapshot {
            thermal_status,
            network_available,
            available_memory_mb: avail_mem_mb,
            degraded_mode_active: degraded,
            warning_code: warning_code.clone(),
            budget,
        };
        if let Ok(mut guard) = self.state.write() {
            *guard = snap;
        }

        let ev = SystemHealthEvent {
            thermal_status,
            network_available,
            available_memory_mb: avail_mem_mb,
            degraded_mode_active: degraded,
            warning_code,
        };
        let _ = self.health_tx.send(ev.clone());
        ev
    }
}
