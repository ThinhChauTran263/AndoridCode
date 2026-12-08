use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use regex::Regex;
use tokio::net::TcpStream;

/// Common local development server ports probed over 127.0.0.1 (SELinux-safe loopback probe).
pub const COMMON_DEV_PORTS: &[u16] = &[
    3000, 3001, 4173, 4200, 5000, 5173, 5174, 8000, 8080, 8888,
];

pub const LOOPBACK_PROBE_TIMEOUT: Duration = Duration::from_millis(25);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedPort {
    pub port: u16,
    pub url: String,
    pub label: String,
    pub verified_listening: bool,
}

pub struct PortDetector {
    url_regex: Regex,
    listen_regex: Regex,
    discovered: BTreeMap<u16, DetectedPort>,
}

impl Default for PortDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl PortDetector {
    pub fn new() -> Self {
        // Matches Vite / Next / Uvicorn / Flask / Express / generic loopback URLs
        let url_regex = Regex::new(
            r"(?i)https?://(?:127\.0\.0\.1|localhost|0\.0\.0\.0|\[::1\]):(\d{2,5})(/[^\s\x1b]*)?",
        )
        .unwrap_or_else(|_| unreachable!("static regex"));
        let listen_regex =
            Regex::new(r"(?i)(?:listening\s+on|running\s+on|port)\s*(?:https?://[^:\s]+)?[:\s]+(\d{2,5})")
                .unwrap_or_else(|_| unreachable!("static regex"));
        Self {
            url_regex,
            listen_regex,
            discovered: BTreeMap::new(),
        }
    }

    /// Incrementally scans a live PTY output chunk and records newly discovered localhost dev ports.
    pub fn feed_chunk(&mut self, log_chunk: &str) -> Vec<DetectedPort> {
        let mut newly = Vec::new();
        for (port, path) in self.parse_ports_from_log(log_chunk) {
            let normalized_path = if path.starts_with('/') {
                path
            } else {
                format!("/{path}")
            };
            let entry = DetectedPort {
                port,
                url: format!("http://127.0.0.1:{port}{normalized_path}"),
                label: format!("127.0.0.1:{port}"),
                verified_listening: true,
            };
            if let std::collections::btree_map::Entry::Vacant(e) = self.discovered.entry(port) {
                e.insert(entry.clone());
                newly.push(entry);
            }
        }
        newly
    }

    /// Returns all currently tracked dev-server ports sorted by port number.
    pub fn list(&self) -> Vec<DetectedPort> {
        self.discovered.values().cloned().collect()
    }

    /// Layer 1: Extract candidate ports and optional paths from PTY log lines.
    pub fn parse_ports_from_log(&self, log_chunk: &str) -> Vec<(u16, String)> {
        let mut seen = BTreeSet::new();
        let mut results = Vec::new();

        for cap in self.url_regex.captures_iter(log_chunk) {
            if let Ok(port) = cap[1].parse::<u16>() {
                if port >= 1024 && seen.insert(port) {
                    let path = cap.get(2).map(|m| m.as_str()).unwrap_or("/");
                    results.push((port, path.to_string()));
                }
            }
        }

        for cap in self.listen_regex.captures_iter(log_chunk) {
            if let Ok(port) = cap[1].parse::<u16>() {
                if port >= 1024 && seen.insert(port) {
                    results.push((port, "/".to_string()));
                }
            }
        }

        results
    }

    /// Layer 2: SELinux-safe active TCP connect probe on 127.0.0.1.
    pub async fn probe_loopback_port(port: u16) -> bool {
        let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
        matches!(
            tokio::time::timeout(LOOPBACK_PROBE_TIMEOUT, TcpStream::connect(addr)).await,
            Ok(Ok(_))
        )
    }

    /// Combines log hints + explicit port hints + common dev ports and verifies active listeners.
    pub async fn detect_active_ports(
        &self,
        log_chunk: &str,
        explicit_hints: &[u16],
        include_common: bool,
    ) -> Vec<DetectedPort> {
        let parsed = self.parse_ports_from_log(log_chunk);
        let mut candidates: BTreeSet<u16> = BTreeSet::new();
        let mut path_map = std::collections::HashMap::new();

        for (port, path) in parsed {
            candidates.insert(port);
            path_map.insert(port, path);
        }
        for &p in explicit_hints {
            if p >= 1024 {
                candidates.insert(p);
            }
        }
        if include_common {
            for &p in COMMON_DEV_PORTS {
                candidates.insert(p);
            }
        }

        let mut handles = Vec::with_capacity(candidates.len());
        for port in candidates {
            let path = path_map
                .get(&port)
                .cloned()
                .unwrap_or_else(|| "/".to_string());
            handles.push(tokio::spawn(async move {
                let open = Self::probe_loopback_port(port).await;
                (port, path, open)
            }));
        }

        let mut active = Vec::new();
        for h in handles {
            if let Ok((port, path, true)) = h.await {
                let normalized_path = if path.starts_with('/') {
                    path
                } else {
                    format!("/{path}")
                };
                active.push(DetectedPort {
                    port,
                    url: format!("http://127.0.0.1:{port}{normalized_path}"),
                    label: format!("127.0.0.1:{port}"),
                    verified_listening: true,
                });
            }
        }
        active.sort_by_key(|p| p.port);
        active
    }
}
