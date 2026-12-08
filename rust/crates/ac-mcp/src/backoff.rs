//! Exponential backoff policies for MCP server reconnection.
//!
//! - `ConnectionDrop`: 1s .. 10s (1, 2, 4, 8, 10, 10, ...)
//! - `ColdStart`: 2s .. 2048s (2, 4, 8, 16, ..., 2048, 2048, ...)

use std::time::{Duration, Instant};

pub const DROP_INITIAL_SECS: u64 = 1;
pub const DROP_MAX_SECS: u64 = 10;
pub const COLD_START_INITIAL_SECS: u64 = 2;
pub const COLD_START_MAX_SECS: u64 = 2048;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackoffKind {
    ConnectionDrop,
    ColdStart,
}

impl BackoffKind {
    pub fn initial_secs(self) -> u64 {
        match self {
            Self::ConnectionDrop => DROP_INITIAL_SECS,
            Self::ColdStart => COLD_START_INITIAL_SECS,
        }
    }

    pub fn max_secs(self) -> u64 {
        match self {
            Self::ConnectionDrop => DROP_MAX_SECS,
            Self::ColdStart => COLD_START_MAX_SECS,
        }
    }

    /// Computes exact deterministic backoff duration for 0-based `attempt`.
    pub fn delay_for_attempt(self, attempt: u32) -> Duration {
        let shift = attempt.min(20);
        let secs = self
            .initial_secs()
            .saturating_mul(1u64 << shift)
            .min(self.max_secs());
        Duration::from_secs(secs)
    }
}

#[derive(Debug, Clone)]
pub struct ReconnectBackoff {
    kind: BackoffKind,
    attempts: u32,
    next_allowed_at: Option<Instant>,
}

impl ReconnectBackoff {
    pub fn new(kind: BackoffKind) -> Self {
        Self {
            kind,
            attempts: 0,
            next_allowed_at: None,
        }
    }

    pub fn kind(&self) -> BackoffKind {
        self.kind
    }

    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    pub fn set_kind(&mut self, kind: BackoffKind) {
        if self.kind != kind {
            self.kind = kind;
            self.attempts = 0;
            self.next_allowed_at = None;
        }
    }

    pub fn next_delay(&mut self) -> Duration {
        let delay = self.kind.delay_for_attempt(self.attempts);
        self.attempts = self.attempts.saturating_add(1);
        delay
    }

    pub fn record_failure(&mut self, now: Instant) -> Duration {
        let delay = self.next_delay();
        self.next_allowed_at = Some(now + delay);
        delay
    }

    pub fn record_success(&mut self) {
        self.attempts = 0;
        self.next_allowed_at = None;
        // After a successful initial connection, future drops use faster drop backoff.
        self.kind = BackoffKind::ConnectionDrop;
    }

    pub fn reset(&mut self) {
        self.attempts = 0;
        self.next_allowed_at = None;
    }

    pub fn can_attempt_now(&self, now: Instant) -> bool {
        self.next_allowed_at.map(|t| now >= t).unwrap_or(true)
    }

    pub fn remaining_delay(&self, now: Instant) -> Duration {
        match self.next_allowed_at {
            Some(t) if t > now => t - now,
            _ => Duration::ZERO,
        }
    }
}
