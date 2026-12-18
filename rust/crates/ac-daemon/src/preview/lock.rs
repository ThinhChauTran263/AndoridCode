//! Semver range -> exact version resolver writing `<workspace>/.androidcode/preview-lock.json`
//! strictly through `WorkspaceFs` (Design Doc §1.5, P1-07, Invariant I-5).

use std::collections::BTreeMap;
use std::time::Duration;

use ac_backend::{WorkspaceFs, WsPath};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const DEFAULT_PREVIEW_CDN: &str = "esm.sh";
pub const DEFAULT_PREVIEW_TARGET: &str = "es2022";
pub const DEFAULT_SHARED_PACKAGES: &[&str] = &["react", "react-dom", "vue"];
pub const DEFAULT_NPM_REGISTRY_BASE: &str = "https://registry.npmjs.org";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockPackageEntry {
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreviewLock {
    pub v: u32,
    pub cdn: String,
    pub target: String,
    pub shared: Vec<String>,
    pub packages: BTreeMap<String, LockPackageEntry>,
}

impl Default for PreviewLock {
    fn default() -> Self {
        Self {
            v: 1,
            cdn: DEFAULT_PREVIEW_CDN.to_string(),
            target: DEFAULT_PREVIEW_TARGET.to_string(),
            shared: DEFAULT_SHARED_PACKAGES
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            packages: BTreeMap::new(),
        }
    }
}

impl PreviewLock {
    pub async fn load_from_fs(fs: &dyn WorkspaceFs) -> Result<Option<Self>, String> {
        let path = WsPath::parse(".androidcode/preview-lock.json").map_err(|e| e.to_string())?;
        match fs.read(&path).await {
            Ok(bytes) => {
                let lock: Self = serde_json::from_slice(&bytes)
                    .map_err(|e| format!("parse preview-lock.json: {e}"))?;
                Ok(Some(lock))
            }
            Err(_) => Ok(None),
        }
    }

    pub async fn save_to_fs(&self, fs: &dyn WorkspaceFs) -> Result<(), String> {
        let path = WsPath::parse(".androidcode/preview-lock.json").map_err(|e| e.to_string())?;
        let json = serde_json::to_vec_pretty(self)
            .map_err(|e| format!("serialize preview-lock.json: {e}"))?;
        fs.write_atomic(&path, &json)
            .await
            .map_err(|e| format!("write preview-lock.json: {e}"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct SemVer {
    major: u64,
    minor: u64,
    patch: u64,
}

fn parse_stable_semver(raw: &str) -> Option<SemVer> {
    let cleaned = raw.trim().trim_start_matches('v');
    if cleaned.contains('-') || cleaned.contains('+') {
        return None;
    }
    let mut parts = cleaned.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(SemVer {
        major,
        minor,
        patch,
    })
}

fn satisfies_single_clause(v: SemVer, clause: &str) -> bool {
    let c = clause.trim();
    if c.is_empty() || c == "*" || c.eq_ignore_ascii_case("latest") {
        return true;
    }
    if let Some(rest) = c.strip_prefix('^') {
        let Some(base) = parse_stable_semver(rest) else {
            return false;
        };
        if v < base {
            return false;
        }
        if base.major > 0 {
            return v.major == base.major;
        }
        if base.minor > 0 {
            return v.major == 0 && v.minor == base.minor;
        }
        return v == base;
    }
    if let Some(rest) = c.strip_prefix('~') {
        let Some(base) = parse_stable_semver(rest) else {
            return false;
        };
        return v >= base && v.major == base.major && v.minor == base.minor;
    }
    if let Some(rest) = c.strip_prefix(">=") {
        return parse_stable_semver(rest).is_some_and(|b| v >= b);
    }
    if let Some(rest) = c.strip_prefix("<=") {
        return parse_stable_semver(rest).is_some_and(|b| v <= b);
    }
    if let Some(rest) = c.strip_prefix('>') {
        return parse_stable_semver(rest).is_some_and(|b| v > b);
    }
    if let Some(rest) = c.strip_prefix('<') {
        return parse_stable_semver(rest).is_some_and(|b| v < b);
    }
    if let Some(rest) = c.strip_prefix('=') {
        return parse_stable_semver(rest).is_some_and(|b| v == b);
    }
    parse_stable_semver(c).is_some_and(|b| v == b)
}

fn satisfies_range(v: SemVer, range: &str) -> bool {
    range.split("||").any(|branch| {
        let clauses: Vec<&str> = branch.split_whitespace().collect();
        !clauses.is_empty() && clauses.iter().all(|c| satisfies_single_clause(v, c))
    })
}

/// Picks the highest stable semver from `versions` matching `range`, falling back to `latest_tag`.
pub fn resolve_semver_from_versions(
    range: &str,
    versions: &[String],
    latest_tag: Option<&str>,
) -> Option<String> {
    let trimmed = range.trim();
    if trimmed.is_empty() || trimmed == "*" || trimmed.eq_ignore_ascii_case("latest") {
        if let Some(latest) = latest_tag {
            return Some(latest.to_string());
        }
    }
    if parse_stable_semver(trimmed).is_some() && versions.iter().any(|v| v == trimmed) {
        return Some(trimmed.to_string());
    }

    let mut best: Option<(SemVer, String)> = None;
    for raw in versions {
        let Some(parsed) = parse_stable_semver(raw) else {
            continue;
        };
        if satisfies_range(parsed, trimmed) {
            match &best {
                Some((cur, _)) if *cur >= parsed => {}
                _ => best = Some((parsed, raw.clone())),
            }
        }
    }
    best.map(|(_, s)| s)
        .or_else(|| latest_tag.map(str::to_string))
}

pub struct LockResolver {
    registry_base: String,
    http: reqwest::Client,
}

impl Default for LockResolver {
    fn default() -> Self {
        Self::with_registry_base(DEFAULT_NPM_REGISTRY_BASE.to_string())
    }
}

impl LockResolver {
    pub fn with_registry_base(registry_base: String) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            registry_base,
            http,
        }
    }

    pub async fn resolve_package(&self, pkg: &str, range: &str) -> Result<String, String> {
        let trimmed = range.trim();
        // Fast path: already pinned to exact semver (no ^ ~ > < * ||).
        if parse_stable_semver(trimmed).is_some() {
            return Ok(trimmed.to_string());
        }
        let encoded_pkg = pkg.replace('/', "%2F");
        let url = format!(
            "{}/{}",
            self.registry_base.trim_end_matches('/'),
            encoded_pkg
        );
        let resp = self
            .http
            .get(&url)
            .header(
                "accept",
                "application/vnd.npm.install-v1+json, application/json",
            )
            .send()
            .await
            .map_err(|e| format!("fetch npm registry metadata for '{pkg}': {e}"))?;
        if !resp.status().is_success() {
            return Err(format!(
                "npm registry returned HTTP {} for '{pkg}'",
                resp.status().as_u16()
            ));
        }
        let meta: Value = resp
            .json()
            .await
            .map_err(|e| format!("parse registry JSON for '{pkg}': {e}"))?;
        let latest = meta
            .get("dist-tags")
            .and_then(|d| d.get("latest"))
            .and_then(Value::as_str);
        let versions: Vec<String> = meta
            .get("versions")
            .and_then(Value::as_object)
            .map(|obj| obj.keys().cloned().collect())
            .unwrap_or_default();
        resolve_semver_from_versions(trimmed, &versions, latest)
            .ok_or_else(|| format!("no matching version for '{pkg}@{trimmed}'"))
    }

    /// Resolves missing/changed dependencies and persists `.androidcode/preview-lock.json` via `WorkspaceFs`.
    pub async fn resolve_and_save(
        &self,
        fs: &dyn WorkspaceFs,
        dependencies: &BTreeMap<String, String>,
    ) -> Result<PreviewLock, String> {
        let mut lock = PreviewLock::load_from_fs(fs).await?.unwrap_or_default();
        for (pkg, range) in dependencies {
            let exact = self.resolve_package(pkg, range).await?;
            lock.packages
                .insert(pkg.clone(), LockPackageEntry { version: exact });
        }
        lock.save_to_fs(fs).await?;
        Ok(lock)
    }
}
