//! Local caching ESM CDN mirror (`EsmMirror` — Design Doc §1.6, P1-07).
//!
//! Layout:
//! - `<cache_dir>/index.sqlite` (`entries(url_key, sha256, size, content_type, last_access, origin_url)`)
//! - `<cache_dir>/blobs/<sha256[0..2]>/<sha256>` (content-addressable)
//!
//! Security & integrity invariants:
//! - Strict 3-host CDN allowlist (`esm.sh`, `cdn.jsdelivr.net`, `unpkg.com`).
//! - SHA-256 verified on every cache read (Invariant I-7): corrupt blob is deleted & redownloaded.
//! - Rewrites absolute/root CDN imports into `/npm/...` so all sub-imports stay on `PreviewHost`.
//! - 500 MB default LRU quota that never evicts hashes pinned by active workspace lock files.
//! - 15s upstream request timeout & 6-request concurrency semaphore.
//! - Offline fallback serves verified cache or returns `ESM_NOT_CACHED <spec>`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use chrono::Utc;
use regex::Regex;
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;

pub const ALLOWED_CDN_HOSTS: &[&str] = &["esm.sh", "cdn.jsdelivr.net", "unpkg.com"];
pub const DEFAULT_ESM_QUOTA_BYTES: u64 = 500 * 1024 * 1024;
pub const DEFAULT_ESM_TIMEOUT_SECS: u64 = 15;
pub const DEFAULT_ESM_MAX_CONCURRENT: usize = 6;

#[derive(Debug, Clone)]
pub struct EsmMirrorConfig {
    pub cache_dir: PathBuf,
    pub max_bytes: u64,
    pub request_timeout_secs: u64,
    pub max_concurrent_fetches: usize,
    /// Optional local mock HTTP base URL (strictly for integration tests).
    pub test_upstream_base: Option<String>,
}

impl EsmMirrorConfig {
    pub fn for_cache_dir(cache_dir: PathBuf) -> Self {
        Self {
            cache_dir,
            max_bytes: DEFAULT_ESM_QUOTA_BYTES,
            request_timeout_secs: DEFAULT_ESM_TIMEOUT_SECS,
            max_concurrent_fetches: DEFAULT_ESM_MAX_CONCURRENT,
            test_upstream_base: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct EsmFetchResult {
    pub bytes: Vec<u8>,
    pub content_type: String,
    pub sha256: String,
    pub from_cache: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum EsmMirrorError {
    #[error("forbidden upstream CDN host '{0}' (allowlist: esm.sh, cdn.jsdelivr.net, unpkg.com)")]
    DisallowedHost(String),
    #[error("invalid module spec: {0}")]
    InvalidSpec(String),
    #[error("ESM_NOT_CACHED {0}")]
    OfflineNotCached(String),
    #[error("upstream returned HTTP {status} for {url}")]
    UpstreamStatus { status: u16, url: String },
    #[error("storage error: {0}")]
    Storage(String),
}

/// Validates that `host` (case-insensitive, without port) is in the strict 3-CDN allowlist.
pub fn validate_cdn_host(host: &str) -> bool {
    let lower = host.trim().to_ascii_lowercase();
    ALLOWED_CDN_HOSTS.iter().any(|allowed| *allowed == lower)
}

/// Rewrites absolute CDN imports (`https://esm.sh/...`, `https://cdn.jsdelivr.net/...`,
/// `https://unpkg.com/...`) and origin-root ESM imports (`from "/v135/..."`, `import("/...")`)
/// to same-origin `/npm/...` paths served by `PreviewHost`.
pub fn rewrite_esm_cdn_imports(source: &str, origin_host: &str) -> String {
    let mut out = source.to_string();

    // 1. Rewrite explicit allowlisted CDN URLs inside single/double quotes.
    for host in ALLOWED_CDN_HOSTS {
        let https_prefix = format!("https://{host}/");
        let replacement = if *host == "esm.sh" {
            "/npm/".to_string()
        } else {
            format!("/npm/@cdn/{host}/")
        };
        out = out.replace(&https_prefix, &replacement);
    }

    // 2. Rewrite root-relative ESM imports/exports (`from "/..."`, `import "/..."`, `import("/...")`)
    // without touching already-rewritten `/npm/` paths.
    let prefix_for_origin = if origin_host.eq_ignore_ascii_case("esm.sh") {
        "/npm/".to_string()
    } else {
        format!("/npm/@cdn/{}/", origin_host.to_ascii_lowercase())
    };

    if let Ok(re) =
        Regex::new(r#"(?P<kw>\b(?:from|import)\s*\(?\s*)(?P<q>["'])/(?P<rest>[^"']+)(?P<q2>["'])"#)
    {
        out = re
            .replace_all(&out, |caps: &regex::Captures<'_>| {
                let kw = &caps["kw"];
                let q = &caps["q"];
                let rest = &caps["rest"];
                let q2 = &caps["q2"];
                if q != q2
                    || rest.starts_with("npm/")
                    || rest.starts_with("__ac/")
                    || rest.starts_with("bundle/")
                {
                    caps[0].to_string()
                } else {
                    format!("{kw}{q}{prefix_for_origin}{rest}{q2}")
                }
            })
            .into_owned();
    }

    out
}

/// Resolves `/npm/<spec>` into `(host, upstream_path_and_query, url_key)`.
/// Supports:
/// - `<pkg>@<ver>...` (defaults to `esm.sh`)
/// - `@cdn/<host>/<path>` (explicit allowlisted CDN host)
pub fn parse_npm_spec(
    raw_spec: &str,
    query: Option<&str>,
) -> Result<(String, String, String), EsmMirrorError> {
    let trimmed = raw_spec.trim_start_matches('/');
    if trimmed.is_empty() || trimmed.contains("..") || trimmed.contains('\\') {
        return Err(EsmMirrorError::InvalidSpec(raw_spec.to_string()));
    }

    let (host, path_part) = if let Some(rest) = trimmed.strip_prefix("@cdn/") {
        let Some((host, tail)) = rest.split_once('/') else {
            return Err(EsmMirrorError::InvalidSpec(raw_spec.to_string()));
        };
        if !validate_cdn_host(host) {
            return Err(EsmMirrorError::DisallowedHost(host.to_string()));
        }
        (host.to_ascii_lowercase(), tail.to_string())
    } else {
        ("esm.sh".to_string(), trimmed.to_string())
    };

    if path_part.is_empty() {
        return Err(EsmMirrorError::InvalidSpec(raw_spec.to_string()));
    }

    let full_path = match query {
        Some(q) if !q.is_empty() => format!("{path_part}?{q}"),
        _ => path_part,
    };
    let url_key = format!("{host}/{full_path}");
    Ok((host, full_path, url_key))
}

pub struct EsmMirror {
    cfg: EsmMirrorConfig,
    db: Mutex<Connection>,
    http: reqwest::Client,
    semaphore: Arc<Semaphore>,
    protected_hashes: RwLock<HashSet<String>>,
}

impl EsmMirror {
    pub fn open(cfg: EsmMirrorConfig) -> Result<Self, EsmMirrorError> {
        std::fs::create_dir_all(cfg.cache_dir.join("blobs"))
            .map_err(|e| EsmMirrorError::Storage(format!("create cache dir: {e}")))?;
        let db_path = cfg.cache_dir.join("index.sqlite");
        let conn = Connection::open(&db_path)
            .map_err(|e| EsmMirrorError::Storage(format!("open index.sqlite: {e}")))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS entries (
                 url_key      TEXT PRIMARY KEY,
                 sha256       TEXT NOT NULL,
                 size         INTEGER NOT NULL,
                 content_type TEXT NOT NULL,
                 last_access  INTEGER NOT NULL,
                 origin_url   TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_entries_last_access ON entries(last_access ASC);",
        )
        .map_err(|e| EsmMirrorError::Storage(format!("init schema: {e}")))?;

        let timeout = Duration::from_secs(cfg.request_timeout_secs.max(1));
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .map_err(|e| EsmMirrorError::Storage(format!("build http client: {e}")))?;

        let permits = cfg.max_concurrent_fetches.max(1);
        Ok(Self {
            cfg,
            db: Mutex::new(conn),
            http,
            semaphore: Arc::new(Semaphore::new(permits)),
            protected_hashes: RwLock::new(HashSet::new()),
        })
    }

    pub fn set_protected_hashes(&self, hashes: HashSet<String>) {
        if let Ok(mut guard) = self.protected_hashes.write() {
            *guard = hashes;
        }
    }

    fn blob_path(&self, sha256: &str) -> PathBuf {
        let prefix = if sha256.len() >= 2 {
            &sha256[..2]
        } else {
            "00"
        };
        self.cfg.cache_dir.join("blobs").join(prefix).join(sha256)
    }

    fn lookup_verified_cache(
        &self,
        url_key: &str,
    ) -> Result<Option<EsmFetchResult>, EsmMirrorError> {
        let row: Option<(String, String)> = {
            let conn = self
                .db
                .lock()
                .map_err(|_| EsmMirrorError::Storage("db lock poisoned".to_string()))?;
            conn.query_row(
                "SELECT sha256, content_type FROM entries WHERE url_key = ?1",
                params![url_key],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()
            .map_err(|e| EsmMirrorError::Storage(format!("query entry: {e}")))?
        };

        let Some((expected_sha, content_type)) = row else {
            return Ok(None);
        };

        let path = self.blob_path(&expected_sha);
        match std::fs::read(&path) {
            Ok(bytes) => {
                let actual_sha = hex::encode(Sha256::digest(&bytes));
                if actual_sha == expected_sha {
                    let now = Utc::now().timestamp_millis();
                    if let Ok(conn) = self.db.lock() {
                        let _ = conn.execute(
                            "UPDATE entries SET last_access = ?1 WHERE url_key = ?2",
                            params![now, url_key],
                        );
                    }
                    Ok(Some(EsmFetchResult {
                        bytes,
                        content_type,
                        sha256: expected_sha,
                        from_cache: true,
                    }))
                } else {
                    tracing::warn!(
                        url_key,
                        expected = %expected_sha,
                        actual = %actual_sha,
                        "EsmMirror detected corrupt cached blob (SHA-256 mismatch); deleting and redownloading"
                    );
                    let _ = std::fs::remove_file(&path);
                    if let Ok(conn) = self.db.lock() {
                        let _ = conn
                            .execute("DELETE FROM entries WHERE url_key = ?1", params![url_key]);
                    }
                    Ok(None)
                }
            }
            Err(_) => {
                if let Ok(conn) = self.db.lock() {
                    let _ =
                        conn.execute("DELETE FROM entries WHERE url_key = ?1", params![url_key]);
                }
                Ok(None)
            }
        }
    }

    fn store_blob_and_index(
        &self,
        url_key: &str,
        origin_url: &str,
        content_type: &str,
        bytes: &[u8],
    ) -> Result<String, EsmMirrorError> {
        let sha = hex::encode(Sha256::digest(bytes));
        let path = self.blob_path(&sha);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| EsmMirrorError::Storage(format!("mkdir blob dir: {e}")))?;
        }
        let tmp = path.with_extension(format!("tmp.{}", uuid::Uuid::now_v7()));
        std::fs::write(&tmp, bytes)
            .map_err(|e| EsmMirrorError::Storage(format!("write tmp blob: {e}")))?;
        if path.exists() {
            let _ = std::fs::remove_file(&path);
        }
        std::fs::rename(&tmp, &path)
            .map_err(|e| EsmMirrorError::Storage(format!("rename blob: {e}")))?;

        let now = Utc::now().timestamp_millis();
        let size = bytes.len() as i64;
        {
            let conn = self
                .db
                .lock()
                .map_err(|_| EsmMirrorError::Storage("db lock poisoned".to_string()))?;
            conn.execute(
                "INSERT INTO entries(url_key, sha256, size, content_type, last_access, origin_url)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(url_key) DO UPDATE SET
                   sha256 = excluded.sha256,
                   size = excluded.size,
                   content_type = excluded.content_type,
                   last_access = excluded.last_access,
                   origin_url = excluded.origin_url",
                params![url_key, &sha, size, content_type, now, origin_url],
            )
            .map_err(|e| EsmMirrorError::Storage(format!("upsert entry: {e}")))?;
        }

        self.evict_lru_if_needed()?;
        Ok(sha)
    }

    fn evict_lru_if_needed(&self) -> Result<(), EsmMirrorError> {
        let protected = self
            .protected_hashes
            .read()
            .map(|g| g.clone())
            .unwrap_or_default();

        let conn = self
            .db
            .lock()
            .map_err(|_| EsmMirrorError::Storage("db lock poisoned".to_string()))?;

        let mut total: u64 = conn
            .query_row("SELECT COALESCE(SUM(size), 0) FROM entries", [], |r| {
                r.get::<_, i64>(0)
            })
            .map_err(|e| EsmMirrorError::Storage(format!("sum cache size: {e}")))?
            .max(0) as u64;

        if total <= self.cfg.max_bytes {
            return Ok(());
        }

        let candidates: Vec<(String, String, u64)> = {
            let mut stmt = conn
                .prepare("SELECT url_key, sha256, size FROM entries ORDER BY last_access ASC")
                .map_err(|e| EsmMirrorError::Storage(format!("prepare lru: {e}")))?;
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?.max(0) as u64,
                    ))
                })
                .map_err(|e| EsmMirrorError::Storage(format!("query lru: {e}")))?;
            rows.flatten().collect()
        };

        for (url_key, sha, size) in candidates {
            if total <= self.cfg.max_bytes {
                break;
            }
            if protected.contains(&sha) {
                continue;
            }
            let _ = conn.execute("DELETE FROM entries WHERE url_key = ?1", params![&url_key]);
            total = total.saturating_sub(size);

            let still_ref: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM entries WHERE sha256 = ?1",
                    params![&sha],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if still_ref == 0 {
                let _ = std::fs::remove_file(self.blob_path(&sha));
            }
        }
        Ok(())
    }

    pub async fn fetch_module(
        &self,
        raw_spec: &str,
        query: Option<&str>,
    ) -> Result<EsmFetchResult, EsmMirrorError> {
        let (host, full_path, url_key) = parse_npm_spec(raw_spec, query)?;

        if let Some(hit) = self.lookup_verified_cache(&url_key)? {
            return Ok(hit);
        }

        let upstream_url = match &self.cfg.test_upstream_base {
            Some(base) => format!("{}/{}", base.trim_end_matches('/'), full_path),
            None => format!("https://{host}/{full_path}"),
        };

        let _permit = self
            .semaphore
            .acquire()
            .await
            .map_err(|_| EsmMirrorError::Storage("semaphore closed".to_string()))?;

        // Re-check cache after acquiring semaphore in case a peer request populated it.
        if let Some(hit) = self.lookup_verified_cache(&url_key)? {
            return Ok(hit);
        }

        let resp = match self.http.get(&upstream_url).send().await {
            Ok(r) => r,
            Err(_) => {
                let spec_display = match query {
                    Some(q) if !q.is_empty() => format!("{raw_spec}?{q}"),
                    _ => raw_spec.to_string(),
                };
                return Err(EsmMirrorError::OfflineNotCached(spec_display));
            }
        };

        if !resp.status().is_success() {
            return Err(EsmMirrorError::UpstreamStatus {
                status: resp.status().as_u16(),
                url: upstream_url,
            });
        }

        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("application/javascript; charset=utf-8")
            .to_string();

        let raw_bytes = resp
            .bytes()
            .await
            .map_err(|_| EsmMirrorError::OfflineNotCached(raw_spec.to_string()))?;

        let final_bytes = if is_javascript_content_type(&content_type) {
            let text = String::from_utf8_lossy(&raw_bytes);
            rewrite_esm_cdn_imports(&text, &host).into_bytes()
        } else {
            raw_bytes.to_vec()
        };

        let sha =
            self.store_blob_and_index(&url_key, &upstream_url, &content_type, &final_bytes)?;
        Ok(EsmFetchResult {
            bytes: final_bytes,
            content_type,
            sha256: sha,
            from_cache: false,
        })
    }

    pub fn has_cached_key(&self, url_key: &str) -> Result<bool, EsmMirrorError> {
        let conn = self
            .db
            .lock()
            .map_err(|_| EsmMirrorError::Storage("db lock poisoned".to_string()))?;
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM entries WHERE url_key = ?1",
                params![url_key],
                |r| r.get(0),
            )
            .map_err(|e| EsmMirrorError::Storage(format!("count entry: {e}")))?;
        Ok(count > 0)
    }

    pub fn total_cached_bytes(&self) -> Result<u64, EsmMirrorError> {
        let conn = self
            .db
            .lock()
            .map_err(|_| EsmMirrorError::Storage("db lock poisoned".to_string()))?;
        let total: i64 = conn
            .query_row("SELECT COALESCE(SUM(size), 0) FROM entries", [], |r| {
                r.get(0)
            })
            .map_err(|e| EsmMirrorError::Storage(format!("sum size: {e}")))?;
        Ok(total.max(0) as u64)
    }

    pub fn clear_cache(&self) -> Result<(), EsmMirrorError> {
        {
            let conn = self
                .db
                .lock()
                .map_err(|_| EsmMirrorError::Storage("db lock poisoned".to_string()))?;
            conn.execute("DELETE FROM entries", [])
                .map_err(|e| EsmMirrorError::Storage(format!("clear db: {e}")))?;
        }
        let blobs_dir = self.cfg.cache_dir.join("blobs");
        if blobs_dir.exists() {
            let _ = std::fs::remove_dir_all(&blobs_dir);
        }
        std::fs::create_dir_all(&blobs_dir)
            .map_err(|e| EsmMirrorError::Storage(format!("recreate blobs dir: {e}")))?;
        Ok(())
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cfg.cache_dir
    }
}

fn is_javascript_content_type(ct: &str) -> bool {
    let lower = ct.to_ascii_lowercase();
    lower.contains("javascript") || lower.contains("ecmascript") || lower.contains("typescript")
}
