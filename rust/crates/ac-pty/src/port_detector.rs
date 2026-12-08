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
const MAX_PARTIAL_LINE_BYTES: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedPort {
    pub port: u16,
    pub url: String,
    pub label: String,
    pub verified_listening: bool,
}

/// Strips ANSI CSI, OSC, and 2-byte ESC escape sequences so colored banners (such as
/// Vite bolding the port number inside `http://localhost:\x1b[1m5173\x1b[22m/`) match cleanly.
pub fn strip_ansi_escapes(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] == 0x1B {
            i += 1;
            if i >= bytes.len() {
                break;
            }
            match bytes[i] {
                b'[' => {
                    // CSI: ESC [ <params/intermediates> <final 0x40..=0x7E>
                    i += 1;
                    while i < bytes.len() {
                        let b = bytes[i];
                        i += 1;
                        if (0x40..=0x7E).contains(&b) {
                            break;
                        }
                    }
                }
                b']' | b'P' | b'_' | b'^' | b'X' => {
                    // OSC / DCS / APC / PM / SOS: terminated by BEL (0x07) or ST (ESC \)
                    i += 1;
                    while i < bytes.len() {
                        if bytes[i] == 0x07 {
                            i += 1;
                            break;
                        }
                        if bytes[i] == 0x1B && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                            i += 2;
                            break;
                        }
                        i += 1;
                    }
                }
                b'(' | b')' | b'*' | b'+' | b'#' => {
                    // 3-byte charset designation
                    i = (i + 2).min(bytes.len());
                }
                _ => {
                    // 2-byte escape sequence
                    i += 1;
                }
            }
        } else {
            // Preserve valid UTF-8 characters safely
            let ch = input[i..].chars().next().unwrap_or('\u{FFFD}');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

pub struct PortDetector {
    url_regex: Regex,
    listen_regex: Regex,
    discovered: BTreeMap<u16, DetectedPort>,
    partial_line: String,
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
            r#"(?i)(https?)://(?:127\.0\.0\.1|localhost|0\.0\.0\.0|\[::1\]):(\d{2,5})(/[^\s\x1b)\],;'"<>]*)?"#,
        )
        .unwrap_or_else(|_| unreachable!("static regex"));
        let listen_regex = Regex::new(
            r"(?i)(?:listening\s+on|running\s+on|port)\s*(?:https?://[^:\s]+)?[:\s]+(\d{2,5})",
        )
        .unwrap_or_else(|_| unreachable!("static regex"));
        Self {
            url_regex,
            listen_regex,
            discovered: BTreeMap::new(),
            partial_line: String::new(),
        }
    }

    /// Incrementally scans a live PTY output chunk (stripping ANSI escapes and reassembling
    /// lines split across chunk boundaries) and records newly discovered localhost dev ports.
    pub fn feed_chunk(&mut self, log_chunk: &str) -> Vec<DetectedPort> {
        let clean = strip_ansi_escapes(log_chunk);
        let combined = if self.partial_line.is_empty() {
            clean
        } else {
            let mut s = std::mem::take(&mut self.partial_line);
            s.push_str(&clean);
            s
        };

        // Keep trailing incomplete line (capped at MAX_PARTIAL_LINE_BYTES on a char boundary)
        if let Some(pos) = combined.rfind(['\n', '\r']) {
            let tail = &combined[pos + 1..];
            self.partial_line = tail_utf8_capped(tail, MAX_PARTIAL_LINE_BYTES);
        } else {
            self.partial_line = tail_utf8_capped(&combined, MAX_PARTIAL_LINE_BYTES);
        }

        let mut newly = Vec::new();
        for (scheme, port, path) in self.parse_ports_with_scheme(&combined) {
            let normalized_path = if path.starts_with('/') {
                path
            } else {
                format!("/{path}")
            };
            let entry = DetectedPort {
                port,
                url: format!("{scheme}://127.0.0.1:{port}{normalized_path}"),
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

    fn parse_ports_with_scheme(&self, log_chunk: &str) -> Vec<(String, u16, String)> {
        let clean = strip_ansi_escapes(log_chunk);
        let mut seen = BTreeSet::new();
        let mut results = Vec::new();

        for cap in self.url_regex.captures_iter(&clean) {
            if let Ok(port) = cap[2].parse::<u16>() {
                if port >= 1024 && seen.insert(port) {
                    let scheme = cap[1].to_ascii_lowercase();
                    let path = cap.get(3).map(|m| m.as_str()).unwrap_or("/");
                    results.push((scheme, port, path.to_string()));
                }
            }
        }

        for cap in self.listen_regex.captures_iter(&clean) {
            if let Ok(port) = cap[1].parse::<u16>() {
                if port >= 1024 && seen.insert(port) {
                    results.push(("http".to_string(), port, "/".to_string()));
                }
            }
        }

        results
    }

    /// Layer 1: Extract candidate ports and optional paths from PTY log lines.
    pub fn parse_ports_from_log(&self, log_chunk: &str) -> Vec<(u16, String)> {
        self.parse_ports_with_scheme(log_chunk)
            .into_iter()
            .map(|(_scheme, port, path)| (port, path))
            .collect()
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
        let parsed = self.parse_ports_with_scheme(log_chunk);
        let mut candidates: BTreeSet<u16> = BTreeSet::new();
        let mut meta_map: std::collections::HashMap<u16, (String, String)> =
            std::collections::HashMap::new();

        for (scheme, port, path) in parsed {
            candidates.insert(port);
            meta_map.insert(port, (scheme, path));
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
            let (scheme, path) = meta_map
                .get(&port)
                .cloned()
                .unwrap_or_else(|| ("http".to_string(), "/".to_string()));
            handles.push(tokio::spawn(async move {
                let open = Self::probe_loopback_port(port).await;
                (scheme, port, path, open)
            }));
        }

        let mut active = Vec::new();
        for h in handles {
            if let Ok((scheme, port, path, true)) = h.await {
                let normalized_path = if path.starts_with('/') {
                    path
                } else {
                    format!("/{path}")
                };
                active.push(DetectedPort {
                    port,
                    url: format!("{scheme}://127.0.0.1:{port}{normalized_path}"),
                    label: format!("127.0.0.1:{port}"),
                    verified_listening: true,
                });
            }
        }
        active.sort_by_key(|p| p.port);
        active
    }
}

fn tail_utf8_capped(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut start = s.len().saturating_sub(max_bytes);
    while start < s.len() && !s.is_char_boundary(start) {
        start += 1;
    }
    s[start..].to_string()
}
