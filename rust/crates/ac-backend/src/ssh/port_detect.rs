//! `RemotePortDetector`: discovers TCP ports listening on the remote host over the multiplexed
//! SSH connection (`ss` -> `netstat` -> `lsof` fallback chain), polled every [`DETECT_INTERVAL`].
//! Also parses dev-server banners (`http://localhost:5173/`, `ws://127.0.0.1:24678`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use super::session::SshCore;
use crate::BackendError;

/// Poll period of the background detector (Design Doc §4.3).
pub const DETECT_INTERVAL: Duration = Duration::from_secs(3);
const DETECT_EXEC_TIMEOUT: Duration = Duration::from_secs(10);
const LISTEN_CMD: &str =
    "ss -ltn 2>/dev/null || netstat -ltn 2>/dev/null || lsof -nP -iTCP -sTCP:LISTEN 2>/dev/null";

/// Difference between two consecutive listening-port snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PortDelta {
    pub opened: Vec<u16>,
    pub closed: Vec<u16>,
}

impl PortDelta {
    pub fn between(old: &BTreeSet<u16>, new: &BTreeSet<u16>) -> Self {
        Self {
            opened: new.difference(old).copied().collect(),
            closed: old.difference(new).copied().collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.opened.is_empty() && self.closed.is_empty()
    }
}

fn is_local_host(host: &str) -> bool {
    let h = host.split('%').next().unwrap_or(host);
    matches!(
        h,
        "" | "*" | "0.0.0.0" | "::" | "[::]" | "::1" | "[::1]" | "localhost"
    ) || h.starts_with("127.")
}

fn local_port(token: &str) -> Option<u16> {
    let (host, port) = token.rsplit_once(':')?;
    if !is_local_host(host) {
        return None;
    }
    port.parse::<u16>().ok().filter(|p| *p != 0)
}

/// Parses `ss -ltn` / `netstat -ltn` / `lsof -iTCP -sTCP:LISTEN` output into the set of ports
/// bound to loopback or a wildcard address (ports bound to a specific external IP are skipped
/// because `direct-tcpip` to `127.0.0.1` could not reach them).
pub fn parse_listen_ports(output: &str) -> BTreeSet<u16> {
    output
        .lines()
        .filter(|line| {
            line.split_whitespace()
                .any(|t| t == "LISTEN" || t == "(LISTEN)")
        })
        .filter_map(|line| {
            let token = line.split_whitespace().find(|t| t.contains(':'))?;
            local_port(token)
        })
        .collect()
}

fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut it = input.chars();
    while let Some(c) = it.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('[') => {
                for n in it.by_ref() {
                    if ('\u{40}'..='\u{7e}').contains(&n) {
                        break;
                    }
                }
            }
            Some(']') => loop {
                match it.next() {
                    None | Some('\u{7}') => break,
                    Some('\u{1b}') => {
                        it.next();
                        break;
                    }
                    Some(_) => {}
                }
            },
            _ => {}
        }
    }
    out
}

fn url_port(authority: &str) -> Option<u16> {
    let (host, rest) = authority.rsplit_once(':')?;
    if !(matches!(host, "localhost" | "0.0.0.0" | "[::1]") || host.starts_with("127.")) {
        return None;
    }
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse::<u16>().ok().filter(|p| *p != 0)
}

/// Extracts loopback ports from dev-server banners (`http|https|ws|wss://<loopback>:<port>`),
/// tolerating ANSI colouring such as Vite's bold port number.
pub fn parse_url_ports(output: &str) -> BTreeSet<u16> {
    let clean = strip_ansi(output);
    let mut found = BTreeSet::new();
    let mut rest = clean.as_str();
    while let Some(i) = rest.find("://") {
        let after = &rest[i + 3..];
        let scheme = rest[..i]
            .rsplit(|c: char| !c.is_ascii_alphabetic())
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(scheme.as_str(), "http" | "https" | "ws" | "wss") {
            let authority = after
                .split(|c: char| matches!(c, '/' | '?' | '#') || c.is_whitespace())
                .next()
                .unwrap_or("");
            if let Some(p) = url_port(authority) {
                found.insert(p);
            }
        }
        rest = after;
    }
    found
}

/// Polls the remote listening-port table and reports opened/closed ports.
pub struct RemotePortDetector {
    core: Arc<SshCore>,
    interval: Duration,
    ports: BTreeSet<u16>,
}

impl RemotePortDetector {
    pub fn new(core: Arc<SshCore>) -> Self {
        Self {
            core,
            interval: DETECT_INTERVAL,
            ports: BTreeSet::new(),
        }
    }

    pub fn with_interval(mut self, interval: Duration) -> Self {
        self.interval = interval;
        self
    }

    /// Ports seen listening at the last successful poll.
    pub fn ports(&self) -> &BTreeSet<u16> {
        &self.ports
    }

    /// Runs one remote probe and returns the delta against the previous snapshot.
    pub async fn poll_once(&mut self) -> Result<PortDelta, BackendError> {
        let out = self
            .core
            .exec(
                LISTEN_CMD,
                &BTreeMap::new(),
                DETECT_EXEC_TIMEOUT,
                CancellationToken::new(),
            )
            .await?;
        if out.timed_out || out.cancelled || (out.exit_code != 0 && out.stdout.trim().is_empty()) {
            return Err(BackendError::Exec(format!(
                "remote port probe failed (exit {}, timed_out {}): {}",
                out.exit_code,
                out.timed_out,
                out.stderr.trim()
            )));
        }
        let now = parse_listen_ports(&out.stdout);
        let delta = PortDelta::between(&self.ports, &now);
        self.ports = now;
        Ok(delta)
    }

    /// Polls every `interval` until `cancel` fires or the receiver is dropped; only non-empty
    /// deltas are sent. Transient probe errors are skipped and retried on the next tick.
    pub fn spawn(
        mut self,
        tx: UnboundedSender<PortDelta>,
        cancel: CancellationToken,
    ) -> JoinHandle<()> {
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    () = cancel.cancelled() => break,
                    () = tokio::time::sleep(self.interval) => {}
                }
                let polled = tokio::select! {
                    () = cancel.cancelled() => break,
                    r = self.poll_once() => r,
                };
                if let Ok(delta) = polled {
                    if !delta.is_empty() && tx.send(delta).is_err() {
                        break;
                    }
                }
            }
        })
    }
}
