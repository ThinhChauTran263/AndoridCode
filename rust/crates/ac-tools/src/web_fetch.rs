//! Live `web_fetch` (guarded by `ac_ported_zcode::gated::webfetch_guard` SSRF/CIDR/scheme/redirect
//! enforcement) and BYOK `web_search` (Tavily / Brave / Exa / SearXNG) HTTP clients.

#![forbid(unsafe_code)]

use std::sync::OnceLock;
use std::time::Duration;

use ac_ported_zcode::gated::webfetch_guard;
use regex::Regex;
use reqwest::redirect::Policy as RedirectPolicy;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use thiserror::Error;

pub const DEFAULT_FETCH_TIMEOUT_SECS: u64 = 20;
pub const MAX_FETCH_TIMEOUT_SECS: u64 = 60;
pub const DEFAULT_MAX_RESPONSE_BYTES: usize = 512 * 1024;
pub const MAX_RESPONSE_BYTES_CAP: usize = 2 * 1024 * 1024;
pub const MAX_REDIRECT_HOPS: usize = 5;
pub const DEFAULT_SEARCH_TIMEOUT_SECS: u64 = 15;
pub const MAX_SEARCH_RESULTS: usize = 20;

const USER_AGENT: &str = "AndroidCode/0.1 (+https://androidcode.dev)";

#[derive(Debug, Error)]
pub enum WebFetchError {
    #[error("invalid URL: {0}")]
    InvalidUrl(String),
    #[error("egress blocked by SSRF guard: {0}")]
    EgressBlocked(String),
    #[error("unsafe redirect blocked: {0}")]
    UnsafeRedirect(String),
    #[error("too many redirects (limit {0})")]
    TooManyRedirects(usize),
    #[error("request timed out after {0}s")]
    Timeout(u64),
    #[error("HTTP request failed: {0}")]
    Http(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebFetchRequest {
    pub url: String,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
    #[serde(default)]
    pub max_bytes: Option<usize>,
    /// Output format: `"markdown"` (default), `"text"`, or `"raw"`.
    #[serde(default)]
    pub format: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebFetchResponse {
    pub requested_url: String,
    pub final_url: String,
    pub status_code: u16,
    pub content_type: String,
    pub title: Option<String>,
    pub content: String,
    pub bytes_read: usize,
    pub truncated: bool,
    pub redirects_followed: usize,
}

/// Validates and normalizes a `web_fetch` URL synchronously through ZCode's differential-gated
/// `webfetch_guard` (scheme check, URL length cap, credential rejection, HTTP->HTTPS upgrade,
/// and private/loopback/link-local/NAT64 literal egress block).
pub fn validate_web_fetch_url(raw_url: &str) -> Result<String, WebFetchError> {
    let normalized = webfetch_guard::normalize_web_fetch_url(raw_url.to_string()).map_err(|e| {
        if e.contains("egress") || e.contains("non-public") || e.contains("public hostname") {
            WebFetchError::EgressBlocked(e)
        } else {
            WebFetchError::InvalidUrl(e)
        }
    })?;

    webfetch_guard::assert_web_fetch_literal_egress(normalized.clone())
        .map_err(WebFetchError::EgressBlocked)?;

    Ok(normalized)
}

fn extract_host_and_port(url_str: &str) -> Option<(String, u16)> {
    let (scheme, rest) = url_str.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let hostport = authority
        .rsplit_once('@')
        .map(|(_, hp)| hp)
        .unwrap_or(authority);
    let default_port = if scheme.eq_ignore_ascii_case("http") {
        80u16
    } else {
        443u16
    };
    if let Some(after_open) = hostport.strip_prefix('[') {
        let end = after_open.find(']')?;
        let host = &after_open[..end];
        let port = after_open[end + 1..]
            .strip_prefix(':')
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(default_port);
        return Some((host.to_string(), port));
    }
    if let Some((host, port_s)) = hostport.rsplit_once(':') {
        if let Ok(port) = port_s.parse::<u16>() {
            return Some((host.to_string(), port));
        }
    }
    Some((hostport.to_string(), default_port))
}

async fn verify_dns_egress(url_str: &str) -> Result<(), WebFetchError> {
    webfetch_guard::assert_web_fetch_literal_egress(url_str.to_string())
        .map_err(WebFetchError::EgressBlocked)?;

    let Some((host, port)) = extract_host_and_port(url_str) else {
        return Err(WebFetchError::InvalidUrl(format!(
            "cannot extract host from URL: {}",
            safe_redacted_url(url_str)
        )));
    };

    if webfetch_guard::is_web_fetch_ip_literal(host.clone()).unwrap_or(false) {
        let is_pub = webfetch_guard::is_public_ip_address(host.clone()).unwrap_or(false);
        if !is_pub {
            return Err(WebFetchError::EgressBlocked(format!(
                "non-public IP literal blocked: {host}"
            )));
        }
        return Ok(());
    }

    let resolved = tokio::net::lookup_host((host.as_str(), port))
        .await
        .map_err(|e| WebFetchError::Http(format!("DNS lookup failed for '{host}': {e}")))?;

    let mut checked_any = false;
    for addr in resolved {
        checked_any = true;
        let ip_str = addr.ip().to_string();
        let is_pub = webfetch_guard::is_public_ip_address(ip_str.clone()).unwrap_or(false);
        let reason = webfetch_guard::get_public_egress_ip_block_reason(ip_str.clone())
            .ok()
            .flatten();
        if !is_pub || reason.is_some() {
            let detail = reason
                .and_then(|v| v.get("reason").and_then(Value::as_str).map(str::to_string))
                .unwrap_or_else(|| "non-public IP address".to_string());
            return Err(WebFetchError::EgressBlocked(format!(
                "DNS for '{host}' resolved to blocked address {ip_str} ({detail})"
            )));
        }
    }

    if !checked_any {
        return Err(WebFetchError::Http(format!(
            "DNS lookup for '{host}' returned no addresses"
        )));
    }
    Ok(())
}

fn safe_redacted_url(raw: &str) -> String {
    webfetch_guard::redact_url_credentials(raw.to_string()).unwrap_or_else(|_| raw.to_string())
}

/// Fetches a public HTTP(S) URL using ZCode's `webfetch_guard` SSRF/private-IP/scheme/redirect
/// guards, bounded streaming body read, and clean HTML-to-Markdown extraction.
pub async fn web_fetch(req: &WebFetchRequest) -> Result<WebFetchResponse, WebFetchError> {
    let normalized = validate_web_fetch_url(&req.url)?;
    let timeout_secs = req
        .timeout_secs
        .unwrap_or(DEFAULT_FETCH_TIMEOUT_SECS)
        .clamp(1, MAX_FETCH_TIMEOUT_SECS);
    let max_bytes = req
        .max_bytes
        .unwrap_or(DEFAULT_MAX_RESPONSE_BYTES)
        .clamp(1024, MAX_RESPONSE_BYTES_CAP);
    let format_mode = req
        .format
        .as_deref()
        .unwrap_or("markdown")
        .trim()
        .to_ascii_lowercase();

    let client = reqwest::Client::builder()
        .redirect(RedirectPolicy::none())
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent(USER_AGENT)
        .build()
        .map_err(|e| WebFetchError::Http(format!("build http client: {e}")))?;

    let mut current_url = normalized.clone();
    let mut redirects_followed = 0usize;

    let mut resp = loop {
        verify_dns_egress(&current_url).await?;

        let response = client
            .get(&current_url)
            .header(
                reqwest::header::ACCEPT,
                "text/markdown, text/html;q=0.9, text/plain;q=0.8, application/json;q=0.7, */*;q=0.1",
            )
            .send()
            .await
            .map_err(|e| {
                if e.is_timeout() {
                    WebFetchError::Timeout(timeout_secs)
                } else {
                    WebFetchError::Http(format!("{e} (url={})", safe_redacted_url(&current_url)))
                }
            })?;

        let status = response.status();
        if status.is_redirection() {
            if redirects_followed >= MAX_REDIRECT_HOPS {
                return Err(WebFetchError::TooManyRedirects(MAX_REDIRECT_HOPS));
            }
            let Some(loc_hdr) = response.headers().get(reqwest::header::LOCATION) else {
                break response;
            };
            let loc_str = loc_hdr.to_str().map_err(|_| {
                WebFetchError::UnsafeRedirect("non-UTF-8 Location header".to_string())
            })?;
            let next_url = webfetch_guard::resolve_redirect_url(
                loc_str.to_string(),
                current_url.clone(),
            )
            .map_err(WebFetchError::UnsafeRedirect)?;

            let permitted =
                webfetch_guard::is_permitted_redirect(current_url.clone(), next_url.clone())
                    .map_err(WebFetchError::UnsafeRedirect)?;
            if !permitted {
                return Err(WebFetchError::UnsafeRedirect(format!(
                    "cross-origin or unsafe redirect blocked: {} -> {}",
                    safe_redacted_url(&current_url),
                    safe_redacted_url(&next_url)
                )));
            }
            webfetch_guard::assert_web_fetch_literal_egress(next_url.clone())
                .map_err(WebFetchError::EgressBlocked)?;
            current_url = next_url;
            redirects_followed += 1;
            continue;
        }
        break response;
    };

    let status_code = resp.status().as_u16();
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_string();

    let mut body = Vec::new();
    let mut truncated = false;
    while let Some(chunk) = resp.chunk().await.map_err(|e| {
        if e.is_timeout() {
            WebFetchError::Timeout(timeout_secs)
        } else {
            WebFetchError::Http(format!("read response body: {e}"))
        }
    })? {
        let remaining = max_bytes.saturating_sub(body.len());
        if chunk.len() > remaining {
            body.extend_from_slice(&chunk[..remaining]);
            truncated = true;
            break;
        }
        body.extend_from_slice(&chunk);
    }

    let bytes_read = body.len();
    let raw_text = String::from_utf8_lossy(&body).into_owned();
    let ct_lower = content_type.to_ascii_lowercase();

    let (title, content) = if format_mode == "raw" {
        (None, raw_text)
    } else if ct_lower.contains("html") || ct_lower.contains("xhtml") {
        let (t, md) = html_to_markdown(&raw_text);
        if format_mode == "text" {
            (t, strip_markdown_decorations(&md))
        } else {
            (t, md)
        }
    } else if ct_lower.contains("json") {
        let pretty = serde_json::from_str::<Value>(&raw_text)
            .ok()
            .and_then(|v| serde_json::to_string_pretty(&v).ok())
            .unwrap_or(raw_text);
        (None, pretty)
    } else {
        (None, raw_text)
    };

    Ok(WebFetchResponse {
        requested_url: safe_redacted_url(&normalized),
        final_url: safe_redacted_url(&current_url),
        status_code,
        content_type,
        title,
        content,
        bytes_read,
        truncated,
        redirects_followed,
    })
}

fn compile_re(cell: &'static OnceLock<Option<Regex>>, pattern: &str) -> Option<&'static Regex> {
    cell.get_or_init(|| Regex::new(pattern).ok()).as_ref()
}

/// Converts raw HTML into clean readable Markdown + extracts `<title>` if present.
pub fn html_to_markdown(html: &str) -> (Option<String>, String) {
    static RE_TITLE: OnceLock<Option<Regex>> = OnceLock::new();
    static RE_COMMENT: OnceLock<Option<Regex>> = OnceLock::new();
    static RE_STRIP_BLOCKS: OnceLock<Option<Regex>> = OnceLock::new();
    static RE_PRE: OnceLock<Option<Regex>> = OnceLock::new();
    static RE_CODE: OnceLock<Option<Regex>> = OnceLock::new();
    static RE_LINK: OnceLock<Option<Regex>> = OnceLock::new();
    static RE_HEADING: OnceLock<Option<Regex>> = OnceLock::new();
    static RE_LI: OnceLock<Option<Regex>> = OnceLock::new();
    static RE_BLOCKQUOTE: OnceLock<Option<Regex>> = OnceLock::new();
    static RE_BR_BLOCK: OnceLock<Option<Regex>> = OnceLock::new();
    static RE_ANY_TAG: OnceLock<Option<Regex>> = OnceLock::new();
    static RE_MULTI_NL: OnceLock<Option<Regex>> = OnceLock::new();

    let title = compile_re(&RE_TITLE, r"(?is)<title[^>]*>(.*?)</title>")
        .and_then(|re| re.captures(html))
        .and_then(|c| c.get(1))
        .map(|m| decode_html_entities(m.as_str()).trim().to_string())
        .filter(|s| !s.is_empty());

    let mut s = html.replace("\r\n", "\n").replace('\r', "\n");

    if let Some(re) = compile_re(&RE_COMMENT, r"(?s)<!--.*?-->") {
        s = re.replace_all(&s, "").into_owned();
    }
    if let Some(re) = compile_re(
        &RE_STRIP_BLOCKS,
        r"(?is)<(script|style|noscript|svg|template|head)[^>]*>.*?</\s*(script|style|noscript|svg|template|head)\s*>",
    ) {
        s = re.replace_all(&s, "\n").into_owned();
    }
    if let Some(re) = compile_re(&RE_PRE, r"(?is)<pre[^>]*>(.*?)</pre>") {
        s = re
            .replace_all(&s, |caps: &regex::Captures<'_>| {
                let inner = caps.get(1).map(|m| m.as_str()).unwrap_or("");
                let stripped = compile_re(&RE_ANY_TAG, r"(?s)<[^>]+>")
                    .map(|tag_re| tag_re.replace_all(inner, "").into_owned())
                    .unwrap_or_else(|| inner.to_string());
                format!("\n```\n{}\n```\n", decode_html_entities(stripped.trim()))
            })
            .into_owned();
    }
    if let Some(re) = compile_re(&RE_CODE, r"(?is)<code[^>]*>(.*?)</code>") {
        s = re
            .replace_all(&s, |caps: &regex::Captures<'_>| {
                let inner = caps.get(1).map(|m| m.as_str()).unwrap_or("");
                format!("`{}`", decode_html_entities(inner.trim()))
            })
            .into_owned();
    }
    if let Some(re) = compile_re(
        &RE_LINK,
        r#"(?is)<a\s+[^>]*href\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))[^>]*>(.*?)</a>"#,
    ) {
        s = re
            .replace_all(&s, |caps: &regex::Captures<'_>| {
                let href = caps
                    .get(1)
                    .or_else(|| caps.get(2))
                    .or_else(|| caps.get(3))
                    .map(|m| m.as_str().trim())
                    .unwrap_or("");
                let raw_label = caps.get(4).map(|m| m.as_str()).unwrap_or("");
                let clean_label = compile_re(&RE_ANY_TAG, r"(?s)<[^>]+>")
                    .map(|tag_re| tag_re.replace_all(raw_label, "").into_owned())
                    .unwrap_or_else(|| raw_label.to_string());
                let label = decode_html_entities(clean_label.trim());
                if label.is_empty() {
                    href.to_string()
                } else if href.is_empty() || href.starts_with("javascript:") {
                    label
                } else {
                    format!("[{label}]({href})")
                }
            })
            .into_owned();
    }
    if let Some(re) = compile_re(&RE_HEADING, r"(?is)<h([1-6])[^>]*>(.*?)</h[1-6]>") {
        s = re
            .replace_all(&s, |caps: &regex::Captures<'_>| {
                let lvl = caps
                    .get(1)
                    .and_then(|m| m.as_str().parse::<usize>().ok())
                    .unwrap_or(1)
                    .clamp(1, 6);
                let inner = caps.get(2).map(|m| m.as_str()).unwrap_or("");
                let clean = compile_re(&RE_ANY_TAG, r"(?s)<[^>]+>")
                    .map(|tag_re| tag_re.replace_all(inner, "").into_owned())
                    .unwrap_or_else(|| inner.to_string());
                let hashes = "#".repeat(lvl);
                format!("\n\n{hashes} {}\n\n", decode_html_entities(clean.trim()))
            })
            .into_owned();
    }
    if let Some(re) = compile_re(&RE_LI, r"(?is)<li[^>]*>") {
        s = re.replace_all(&s, "\n- ").into_owned();
    }
    if let Some(re) = compile_re(&RE_BLOCKQUOTE, r"(?is)<blockquote[^>]*>") {
        s = re.replace_all(&s, "\n> ").into_owned();
    }
    if let Some(re) = compile_re(
        &RE_BR_BLOCK,
        r"(?is)</?(?:p|div|section|article|main|header|footer|nav|aside|ul|ol|table|tr|hr|br)[^>]*>",
    ) {
        s = re.replace_all(&s, "\n").into_owned();
    }
    if let Some(re) = compile_re(&RE_ANY_TAG, r"(?s)<[^>]+>") {
        s = re.replace_all(&s, "").into_owned();
    }

    let decoded = decode_html_entities(&s);
    let normalized_lines: Vec<String> = decoded
        .lines()
        .map(|l| {
            let trimmed = l.trim();
            if trimmed.is_empty() {
                String::new()
            } else {
                collapse_spaces(trimmed)
            }
        })
        .collect();
    let joined = normalized_lines.join("\n");
    let compact = compile_re(&RE_MULTI_NL, r"\n{3,}")
        .map(|re| re.replace_all(&joined, "\n\n").into_owned())
        .unwrap_or(joined);

    (title, compact.trim().to_string())
}

fn collapse_spaces(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut prev_ws = false;
    for ch in line.chars() {
        if ch == ' ' || ch == '\t' {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = false;
        }
    }
    out
}

fn strip_markdown_decorations(md: &str) -> String {
    static RE_MD_LINK: OnceLock<Option<Regex>> = OnceLock::new();
    let s = compile_re(&RE_MD_LINK, r"\[([^\]]+)\]\([^)]+\)")
        .map(|re| re.replace_all(md, "$1").into_owned())
        .unwrap_or_else(|| md.to_string());
    s.replace("```", "").replace('`', "")
}

fn decode_html_entities(input: &str) -> String {
    static RE_ENTITY: OnceLock<Option<Regex>> = OnceLock::new();
    let Some(re) = compile_re(
        &RE_ENTITY,
        r"&(?:#x([0-9a-fA-F]+)|#([0-9]+)|(amp|lt|gt|quot|apos|nbsp|mdash|ndash|hellip|copy));",
    ) else {
        return input.to_string();
    };
    re.replace_all(input, |caps: &regex::Captures<'_>| {
        if let Some(hex_m) = caps.get(1) {
            if let Ok(code) = u32::from_str_radix(hex_m.as_str(), 16) {
                if let Some(ch) = char::from_u32(code) {
                    return ch.to_string();
                }
            }
        }
        if let Some(dec_m) = caps.get(2) {
            if let Ok(code) = dec_m.as_str().parse::<u32>() {
                if let Some(ch) = char::from_u32(code) {
                    return ch.to_string();
                }
            }
        }
        match caps.get(3).map(|m| m.as_str()) {
            Some("amp") => "&",
            Some("lt") => "<",
            Some("gt") => ">",
            Some("quot") => "\"",
            Some("apos") => "'",
            Some("nbsp") => " ",
            Some("mdash") => "—",
            Some("ndash") => "–",
            Some("hellip") => "…",
            Some("copy") => "©",
            _ => "",
        }
        .to_string()
    })
    .into_owned()
}

// =========================================================================
// BYOK Web Search (Tavily / Brave / Exa / SearXNG)
// =========================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebSearchProvider {
    Tavily,
    Brave,
    Exa,
    Searxng,
}

impl WebSearchProvider {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Tavily => "tavily",
            Self::Brave => "brave",
            Self::Exa => "exa",
            Self::Searxng => "searxng",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "tavily" => Some(Self::Tavily),
            "brave" | "brave_search" => Some(Self::Brave),
            "exa" => Some(Self::Exa),
            "searxng" | "searx" => Some(Self::Searxng),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WebSearchConfig {
    pub tavily_api_key: Option<String>,
    pub tavily_base_url: Option<String>,
    pub brave_api_key: Option<String>,
    pub brave_base_url: Option<String>,
    pub exa_api_key: Option<String>,
    pub exa_base_url: Option<String>,
    pub searxng_url: Option<String>,
}

impl WebSearchConfig {
    pub fn from_env() -> Self {
        let non_empty = |key: &str| {
            std::env::var(key)
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        Self {
            tavily_api_key: non_empty("TAVILY_API_KEY"),
            tavily_base_url: non_empty("TAVILY_BASE_URL"),
            brave_api_key: non_empty("BRAVE_API_KEY").or_else(|| non_empty("BRAVE_SEARCH_API_KEY")),
            brave_base_url: non_empty("BRAVE_SEARCH_BASE_URL"),
            exa_api_key: non_empty("EXA_API_KEY"),
            exa_base_url: non_empty("EXA_BASE_URL"),
            searxng_url: non_empty("SEARXNG_URL").or_else(|| non_empty("SEARXNG_BASE_URL")),
        }
    }

    pub fn resolve_provider(&self, preferred: Option<WebSearchProvider>) -> Option<WebSearchProvider> {
        if let Some(p) = preferred {
            let configured = match p {
                WebSearchProvider::Tavily => self.tavily_api_key.is_some(),
                WebSearchProvider::Brave => self.brave_api_key.is_some(),
                WebSearchProvider::Exa => self.exa_api_key.is_some(),
                WebSearchProvider::Searxng => self.searxng_url.is_some(),
            };
            if configured {
                return Some(p);
            }
            return None;
        }
        if self.tavily_api_key.is_some() {
            Some(WebSearchProvider::Tavily)
        } else if self.brave_api_key.is_some() {
            Some(WebSearchProvider::Brave)
        } else if self.exa_api_key.is_some() {
            Some(WebSearchProvider::Exa)
        } else if self.searxng_url.is_some() {
            Some(WebSearchProvider::Searxng)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebSearchRequest {
    pub query: String,
    #[serde(default)]
    pub max_results: Option<usize>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WebSearchResultItem {
    pub title: String,
    pub url: String,
    pub snippet: String,
    #[serde(default)]
    pub published_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebSearchResponse {
    pub provider: String,
    pub query: String,
    pub results: Vec<WebSearchResultItem>,
}

#[derive(Debug, Error)]
pub enum WebSearchError {
    #[error("web_search is not configured: {0}")]
    NotConfigured(String),
    #[error("invalid query: {0}")]
    InvalidQuery(String),
    #[error("search request failed: {0}")]
    Http(String),
}

fn percent_encode_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Runs a BYOK web search using environment-configured providers (Tavily / Brave / Exa / SearXNG).
pub async fn web_search(req: &WebSearchRequest) -> Result<WebSearchResponse, WebSearchError> {
    let cfg = WebSearchConfig::from_env();
    web_search_with_config(req, &cfg).await
}

/// Runs a BYOK web search using an explicit `WebSearchConfig`.
pub async fn web_search_with_config(
    req: &WebSearchRequest,
    cfg: &WebSearchConfig,
) -> Result<WebSearchResponse, WebSearchError> {
    let query = req.query.trim();
    if query.is_empty() {
        return Err(WebSearchError::InvalidQuery(
            "query must not be empty".to_string(),
        ));
    }

    let preferred = match req.provider.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => match WebSearchProvider::parse(raw) {
            Some(p) => Some(p),
            None => {
                return Err(WebSearchError::NotConfigured(format!(
                    "unknown search provider '{raw}'. Supported providers: tavily, brave, exa, searxng."
                )));
            }
        },
        None => None,
    };

    let Some(provider) = cfg.resolve_provider(preferred) else {
        let hint = match preferred {
            Some(WebSearchProvider::Tavily) => "Set TAVILY_API_KEY in environment or provider settings.",
            Some(WebSearchProvider::Brave) => "Set BRAVE_API_KEY (or BRAVE_SEARCH_API_KEY) in environment or settings.",
            Some(WebSearchProvider::Exa) => "Set EXA_API_KEY in environment or provider settings.",
            Some(WebSearchProvider::Searxng) => "Set SEARXNG_URL (e.g. https://search.example.com) in environment or settings.",
            None => "Configure one BYOK search provider via TAVILY_API_KEY, BRAVE_API_KEY, EXA_API_KEY, or SEARXNG_URL.",
        };
        return Err(WebSearchError::NotConfigured(hint.to_string()));
    };

    let max_results = req.max_results.unwrap_or(5).clamp(1, MAX_SEARCH_RESULTS);
    let timeout_secs = req
        .timeout_secs
        .unwrap_or(DEFAULT_SEARCH_TIMEOUT_SECS)
        .clamp(1, 30);

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent(USER_AGENT)
        .build()
        .map_err(|e| WebSearchError::Http(format!("build http client: {e}")))?;

    let payload: Value = match provider {
        WebSearchProvider::Tavily => {
            let api_key = cfg.tavily_api_key.as_deref().unwrap_or("");
            let base = cfg
                .tavily_base_url
                .as_deref()
                .unwrap_or("https://api.tavily.com/search");
            let resp = client
                .post(base)
                .json(&json!({
                    "api_key": api_key,
                    "query": query,
                    "max_results": max_results,
                    "search_depth": "basic"
                }))
                .send()
                .await
                .map_err(|e| WebSearchError::Http(format!("tavily request: {e}")))?;
            if !resp.status().is_success() {
                return Err(WebSearchError::Http(format!(
                    "tavily returned HTTP {}",
                    resp.status()
                )));
            }
            resp.json::<Value>()
                .await
                .map_err(|e| WebSearchError::Http(format!("tavily JSON parse: {e}")))?
        }
        WebSearchProvider::Brave => {
            let api_key = cfg.brave_api_key.as_deref().unwrap_or("");
            let base = cfg
                .brave_base_url
                .as_deref()
                .unwrap_or("https://api.search.brave.com/res/v1/web/search");
            let url = format!(
                "{base}?q={}&count={max_results}",
                percent_encode_query(query)
            );
            let resp = client
                .get(&url)
                .header("X-Subscription-Token", api_key)
                .header(reqwest::header::ACCEPT, "application/json")
                .send()
                .await
                .map_err(|e| WebSearchError::Http(format!("brave request: {e}")))?;
            if !resp.status().is_success() {
                return Err(WebSearchError::Http(format!(
                    "brave returned HTTP {}",
                    resp.status()
                )));
            }
            resp.json::<Value>()
                .await
                .map_err(|e| WebSearchError::Http(format!("brave JSON parse: {e}")))?
        }
        WebSearchProvider::Exa => {
            let api_key = cfg.exa_api_key.as_deref().unwrap_or("");
            let base = cfg
                .exa_base_url
                .as_deref()
                .unwrap_or("https://api.exa.ai/search");
            let resp = client
                .post(base)
                .header("x-api-key", api_key)
                .json(&json!({
                    "query": query,
                    "numResults": max_results,
                    "contents": { "highlights": true }
                }))
                .send()
                .await
                .map_err(|e| WebSearchError::Http(format!("exa request: {e}")))?;
            if !resp.status().is_success() {
                return Err(WebSearchError::Http(format!(
                    "exa returned HTTP {}",
                    resp.status()
                )));
            }
            resp.json::<Value>()
                .await
                .map_err(|e| WebSearchError::Http(format!("exa JSON parse: {e}")))?
        }
        WebSearchProvider::Searxng => {
            let base = cfg
                .searxng_url
                .as_deref()
                .unwrap_or("")
                .trim_end_matches('/');
            let endpoint = if base.ends_with("/search") {
                base.to_string()
            } else {
                format!("{base}/search")
            };
            let url = format!(
                "{endpoint}?q={}&format=json",
                percent_encode_query(query)
            );
            let resp = client
                .get(&url)
                .header(reqwest::header::ACCEPT, "application/json")
                .send()
                .await
                .map_err(|e| WebSearchError::Http(format!("searxng request: {e}")))?;
            if !resp.status().is_success() {
                return Err(WebSearchError::Http(format!(
                    "searxng returned HTTP {}",
                    resp.status()
                )));
            }
            resp.json::<Value>()
                .await
                .map_err(|e| WebSearchError::Http(format!("searxng JSON parse: {e}")))?
        }
    };

    let results = parse_search_results(provider, &payload, max_results);
    Ok(WebSearchResponse {
        provider: provider.as_str().to_string(),
        query: query.to_string(),
        results,
    })
}

fn parse_search_results(
    provider: WebSearchProvider,
    payload: &Value,
    max_results: usize,
) -> Vec<WebSearchResultItem> {
    let items_opt = match provider {
        WebSearchProvider::Brave => payload
            .pointer("/web/results")
            .and_then(Value::as_array),
        WebSearchProvider::Tavily | WebSearchProvider::Exa | WebSearchProvider::Searxng => {
            payload.get("results").and_then(Value::as_array)
        }
    };
    let Some(items) = items_opt else {
        return Vec::new();
    };
    items
        .iter()
        .take(max_results)
        .filter_map(|item| {
            let url = item.get("url").and_then(Value::as_str)?.trim().to_string();
            if url.is_empty() {
                return None;
            }
            let title = item
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or(&url)
                .trim()
                .to_string();
            let snippet = item
                .get("content")
                .or_else(|| item.get("description"))
                .or_else(|| item.get("text"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| {
                    item.get("highlights")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter_map(Value::as_str)
                                .collect::<Vec<_>>()
                                .join(" … ")
                        })
                })
                .unwrap_or_default()
                .trim()
                .to_string();
            let published_date = item
                .get("publishedDate")
                .or_else(|| item.get("published_date"))
                .or_else(|| item.get("age"))
                .and_then(Value::as_str)
                .map(str::to_string);
            Some(WebSearchResultItem {
                title,
                url: safe_redacted_url(&url),
                snippet,
                published_date,
            })
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn webfetch_guard_blocks_ssrf_and_upgrades_http() {
        assert_eq!(
            validate_web_fetch_url("http://example.com/docs").unwrap(),
            "https://example.com/docs"
        );
        assert!(validate_web_fetch_url("http://127.0.0.1:8080/admin").is_err());
        assert!(validate_web_fetch_url("https://169.254.169.254/latest/meta-data/").is_err());
        assert!(validate_web_fetch_url("https://[::1]/secret").is_err());
        assert!(validate_web_fetch_url("https://[64:ff9b::10.0.0.1]/").is_err());
        assert!(validate_web_fetch_url("file:///etc/passwd").is_err());
        assert!(validate_web_fetch_url("https://user:pass@example.com/").is_err());
        assert!(validate_web_fetch_url("http://localhost:3000/").is_err());
    }

    #[test]
    fn html_to_markdown_extracts_clean_content_and_strips_scripts() {
        let html = r#"<html><head><title>API Docs &amp; Guide</title><style>.a{color:red}</style></head>
        <body><h1>Hello</h1><script>alert('xss')</script>
        <p>Visit <a href="https://example.com">Example</a> &mdash; <code>cargo test</code></p>
        <ul><li>One</li><li>Two</li></ul></body></html>"#;
        let (title, md) = html_to_markdown(html);
        assert_eq!(title.as_deref(), Some("API Docs & Guide"));
        assert!(md.contains("# Hello"), "{md}");
        assert!(md.contains("[Example](https://example.com)"), "{md}");
        assert!(md.contains("`cargo test`"), "{md}");
        assert!(md.contains("- One"), "{md}");
        assert!(!md.contains("alert("), "{md}");
        assert!(!md.contains("color:red"), "{md}");
    }

    #[tokio::test]
    async fn web_search_reports_actionable_error_when_unconfigured() {
        let cfg = WebSearchConfig::default();
        let req = WebSearchRequest {
            query: "rust async".into(),
            max_results: Some(3),
            provider: None,
            timeout_secs: Some(5),
        };
        let err = web_search_with_config(&req, &cfg).await.unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("TAVILY_API_KEY"), "{msg}");
        assert!(msg.contains("SEARXNG_URL"), "{msg}");
    }
}
