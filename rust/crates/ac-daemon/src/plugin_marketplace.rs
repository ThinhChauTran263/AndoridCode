//! On-device Plugin Marketplace engine for AndroidCode.
//!
//! Fetches and caches public official & community plugin catalogs (zero login required),
//! manages user-added GitHub/HTTPS personal marketplaces, and downloads/verifies/extracts
//! `.zip` plugin packages safely into app-private storage (`files_dir/plugins/`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use ac_agent::{parse_skill_frontmatter, PluginManifest, PluginSource};
use ac_mcp::{McpServerSpec, McpTransportKind};
use chrono::Utc;
use flate2::read::DeflateDecoder;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

pub const OFFICIAL_MARKETPLACE_ID: &str = "zcode-plugins-official";
pub const OFFICIAL_MARKETPLACE_URL: &str =
    "https://cdn-zcode.z.ai/zcode/official-plugin/marketplace.json";
pub const OFFICIAL_ICON_BASE_URL: &str = "https://cdn-zcode.z.ai/zcode/official-plugin/assets/";

const MAX_ZIP_ARCHIVE_BYTES: usize = 48 * 1024 * 1024;
const MAX_EXTRACTED_TOTAL_BYTES: usize = 64 * 1024 * 1024;
const MAX_EXTRACTED_FILES: usize = 4_096;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownMarketplaceEntry {
    pub id: String,
    pub name: String,
    pub url: String,
    pub source_spec: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub is_official: bool,
    #[serde(default)]
    pub last_updated: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledPluginRecord {
    pub id: String,
    pub name: String,
    pub marketplace: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    pub enabled: bool,
    pub scope: String,
    pub install_path: String,
    pub installed_at: String,
    #[serde(default)]
    pub component_types: Vec<String>,
    #[serde(default)]
    pub listing: Option<Value>,
}

#[derive(Debug, Clone)]
pub struct PluginMarketplaceStore {
    root_dir: PathBuf,
}

impl PluginMarketplaceStore {
    pub fn new(files_dir: &Path) -> Self {
        Self {
            root_dir: files_dir.join("plugin_marketplace"),
        }
    }

    fn known_marketplaces_path(&self) -> PathBuf {
        self.root_dir.join("known_marketplaces.json")
    }

    fn manifest_cache_path(&self, marketplace_id: &str) -> PathBuf {
        let safe = sanitize_id(marketplace_id);
        self.root_dir.join("manifests").join(format!("{safe}.json"))
    }

    fn installed_records_path(&self) -> PathBuf {
        self.root_dir.join("installed_plugins.json")
    }

    fn plugin_configs_path(&self) -> PathBuf {
        self.root_dir.join("plugin_configs.json")
    }

    pub fn load_plugin_configs(&self) -> Map<String, Value> {
        std::fs::read_to_string(self.plugin_configs_path())
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default()
    }

    fn save_plugin_configs(&self, map: &Map<String, Value>) -> Result<(), String> {
        let path = self.plugin_configs_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create plugin config dir: {e}"))?;
        }
        let body = serde_json::to_string_pretty(&Value::Object(map.clone()))
            .map_err(|e| format!("serialize plugin_configs: {e}"))?;
        std::fs::write(&path, body).map_err(|e| format!("write plugin_configs: {e}"))
    }

    pub fn configure_plugin(
        &self,
        plugin_id: &str,
        options: Option<&Map<String, Value>>,
        clear_keys: &[String],
    ) -> Result<Value, String> {
        let mut all = self.load_plugin_configs();
        let entry = all
            .entry(plugin_id.to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        if !entry.is_object() {
            *entry = Value::Object(Map::new());
        }
        if let Some(obj) = entry.as_object_mut() {
            if let Some(opts) = options {
                for (k, v) in opts {
                    obj.insert(k.clone(), v.clone());
                }
            }
            for k in clear_keys {
                obj.remove(k);
            }
        }
        let saved = entry.clone();
        self.save_plugin_configs(&all)?;
        Ok(saved)
    }

    pub fn reset_plugin_config(&self, plugin_id: &str) -> Result<(), String> {
        let mut all = self.load_plugin_configs();
        all.remove(plugin_id);
        self.save_plugin_configs(&all)
    }

    pub fn validate_plugin_source(&self, source: &str, ws_root: &Path) -> Value {
        let trimmed = source.trim();
        let mut issues: Vec<Value> = Vec::new();
        let mut diagnostics: Vec<Value> = Vec::new();
        let mut runnable: Vec<String> = Vec::new();
        let mut diagnostic_only: Vec<String> = Vec::new();
        let mut unsupported: Vec<String> = Vec::new();

        let candidate_dir = if trimmed.is_empty() {
            None
        } else {
            let direct = PathBuf::from(trimmed);
            if direct.exists() {
                Some(if direct.is_file() {
                    direct.parent().unwrap_or(&direct).to_path_buf()
                } else {
                    direct
                })
            } else {
                let rel = ws_root.join(trimmed);
                if rel.exists() {
                    Some(if rel.is_file() {
                        rel.parent().unwrap_or(&rel).to_path_buf()
                    } else {
                        rel
                    })
                } else {
                    let ws_plugin = ws_root.join(".androidcode").join("plugins").join(trimmed);
                    if ws_plugin.exists() {
                        Some(ws_plugin)
                    } else {
                        self.load_installed_records()
                            .into_iter()
                            .find(|r| {
                                r.id.eq_ignore_ascii_case(trimmed)
                                    || r.name.eq_ignore_ascii_case(trimmed)
                            })
                            .map(|r| PathBuf::from(r.install_path))
                    }
                }
            }
        };

        let Some(dir) = candidate_dir else {
            if ac_agent::find_builtin_plugin(builtin_slug(trimmed)).is_some() {
                runnable.push("skill".to_string());
                return json!({
                    "ok": true,
                    "valid": true,
                    "issues": [],
                    "diagnostics": [],
                    "compatibility": {
                        "runnable": runnable,
                        "diagnosticOnly": diagnostic_only,
                        "unsupported": unsupported,
                    },
                });
            }
            let msg = format!("Plugin source '{trimmed}' could not be found on this device.");
            issues.push(json!({ "severity": "error", "message": msg }));
            diagnostics.push(json!({ "severity": "error", "code": "PLUGIN_NOT_FOUND", "message": msg }));
            return json!({
                "ok": false,
                "valid": false,
                "issues": issues,
                "diagnostics": diagnostics,
                "compatibility": {
                    "runnable": runnable,
                    "diagnosticOnly": diagnostic_only,
                    "unsupported": unsupported,
                },
            });
        };

        let root = resolve_installed_plugin_root(&dir);
        let manifest_candidates = [
            root.join("plugin.json"),
            root.join(".claude-plugin").join("plugin.json"),
            root.join("plugin.manifest.json"),
        ];
        if let Some(mpath) = manifest_candidates.iter().find(|p| p.is_file()) {
            match std::fs::read_to_string(mpath) {
                Ok(raw) => match serde_json::from_str::<Value>(&raw) {
                    Ok(val) => {
                        if val.get("name").and_then(Value::as_str).unwrap_or("").trim().is_empty()
                            && val.get("id").and_then(Value::as_str).unwrap_or("").trim().is_empty()
                        {
                            let msg = format!("{} is missing required 'id' or 'name' field", mpath.display());
                            issues.push(json!({ "severity": "error", "message": msg }));
                            diagnostics.push(json!({ "severity": "error", "code": "MANIFEST_MISSING_NAME", "message": msg }));
                        }
                    }
                    Err(e) => {
                        let msg = format!("Invalid JSON in {}: {e}", mpath.display());
                        issues.push(json!({ "severity": "error", "message": msg }));
                        diagnostics.push(json!({ "severity": "error", "code": "MANIFEST_INVALID_JSON", "message": msg }));
                    }
                },
                Err(e) => {
                    let msg = format!("Failed to read {}: {e}", mpath.display());
                    issues.push(json!({ "severity": "error", "message": msg }));
                    diagnostics.push(json!({ "severity": "error", "code": "MANIFEST_READ_ERROR", "message": msg }));
                }
            }
        }

        let skills = discover_installed_plugin_skills(&root);
        if !skills.is_empty() {
            runnable.push(format!("skills ({})", skills.len()));
        }
        let mcps = discover_installed_plugin_mcp_specs(&root, trimmed);
        for spec in mcps {
            match spec.transport {
                McpTransportKind::StreamableHttp => {
                    runnable.push(format!("mcp:{} (http)", spec.name));
                }
                McpTransportKind::Stdio => {
                    let bin = spec.command_or_url.trim();
                    let desktop_bin = matches!(
                        bin,
                        "node" | "npx" | "npm" | "pnpm" | "bun" | "uv" | "uvx" | "python" | "python3" | "docker"
                    );
                    if desktop_bin {
                        let msg = format!(
                            "MCP server '{}' uses stdio command '{}' which is not preinstalled on Android.",
                            spec.name, bin
                        );
                        unsupported.push(format!("mcp:{} (stdio:{})", spec.name, bin));
                        diagnostics.push(json!({
                            "severity": "warning",
                            "code": "ANDROID_STDIO_UNSUPPORTED",
                            "message": msg,
                        }));
                    } else {
                        diagnostic_only.push(format!("mcp:{} (stdio:{})", spec.name, bin));
                    }
                }
            }
        }
        if root.join("hooks.json").is_file() || root.join(".androidcode").join("hooks.json").is_file() {
            runnable.push("hooks".to_string());
        }

        let has_errors = issues
            .iter()
            .any(|i| i.get("severity").and_then(Value::as_str) == Some("error"));
        json!({
            "ok": !has_errors,
            "valid": !has_errors,
            "issues": issues,
            "diagnostics": diagnostics,
            "compatibility": {
                "runnable": runnable,
                "diagnosticOnly": diagnostic_only,
                "unsupported": unsupported,
            },
        })
    }

    pub fn installed_plugin_dir(&self, marketplace_id: &str, plugin_name: &str) -> PathBuf {
        self.root_dir
            .join("installed")
            .join(sanitize_id(marketplace_id))
            .join(sanitize_id(plugin_name))
    }

    pub fn load_known_marketplaces(&self) -> Vec<KnownMarketplaceEntry> {
        let mut list: Vec<KnownMarketplaceEntry> = std::fs::read_to_string(self.known_marketplaces_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        if !list.iter().any(|m| m.id == OFFICIAL_MARKETPLACE_ID) {
            list.insert(
                0,
                KnownMarketplaceEntry {
                    id: OFFICIAL_MARKETPLACE_ID.to_string(),
                    name: OFFICIAL_MARKETPLACE_ID.to_string(),
                    url: OFFICIAL_MARKETPLACE_URL.to_string(),
                    source_spec: OFFICIAL_MARKETPLACE_URL.to_string(),
                    description: Some(
                        "Official and community plugin marketplace (public CDN catalog).".to_string(),
                    ),
                    is_official: true,
                    last_updated: None,
                },
            );
        }
        list
    }

    fn save_known_marketplaces(&self, entries: &[KnownMarketplaceEntry]) -> Result<(), String> {
        let path = self.known_marketplaces_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create marketplace dir: {e}"))?;
        }
        let body = serde_json::to_string_pretty(entries)
            .map_err(|e| format!("serialize known_marketplaces: {e}"))?;
        std::fs::write(&path, body).map_err(|e| format!("write known_marketplaces: {e}"))
    }

    pub fn load_installed_records(&self) -> Vec<InstalledPluginRecord> {
        std::fs::read_to_string(self.installed_records_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn save_installed_records(&self, records: &[InstalledPluginRecord]) -> Result<(), String> {
        let path = self.installed_records_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create plugins dir: {e}"))?;
        }
        let body = serde_json::to_string_pretty(records)
            .map_err(|e| format!("serialize installed_plugins: {e}"))?;
        std::fs::write(&path, body).map_err(|e| format!("write installed_plugins: {e}"))
    }

    fn load_cached_manifest(&self, marketplace_id: &str) -> Option<Value> {
        let raw = std::fs::read_to_string(self.manifest_cache_path(marketplace_id)).ok()?;
        serde_json::from_str(&raw).ok()
    }

    fn save_cached_manifest(&self, marketplace_id: &str, manifest: &Value) -> Result<(), String> {
        let path = self.manifest_cache_path(marketplace_id);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create manifest dir: {e}"))?;
        }
        let body = serde_json::to_string(manifest)
            .map_err(|e| format!("serialize manifest cache: {e}"))?;
        std::fs::write(&path, body).map_err(|e| format!("write manifest cache: {e}"))
    }

    fn http_client() -> Result<reqwest::Client, String> {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .user_agent("AndroidCode/1.0")
            .build()
            .map_err(|e| format!("build http client: {e}"))
    }

    /// Fetches a marketplace manifest JSON from a local path, HTTPS URL, or GitHub `owner/repo` shorthand.
    pub async fn fetch_manifest_from_source(&self, source_spec: &str) -> Result<(String, Value), String> {
        let trimmed = source_spec.trim();
        let local_path = PathBuf::from(trimmed);
        if local_path.exists() {
            let candidates = if local_path.is_file() {
                vec![local_path]
            } else {
                vec![
                    local_path.join(".claude-plugin").join("marketplace.json"),
                    local_path.join("marketplace.json"),
                ]
            };
            for candidate in candidates {
                if candidate.is_file() {
                    let raw = std::fs::read_to_string(&candidate)
                        .map_err(|e| format!("read local manifest {}: {e}", candidate.display()))?;
                    let json: Value = serde_json::from_str(&raw)
                        .map_err(|e| format!("parse local manifest {}: {e}", candidate.display()))?;
                    if json.get("plugins").and_then(Value::as_array).is_some() {
                        return Ok((candidate.to_string_lossy().to_string(), json));
                    }
                    return Err(format!("local manifest {} missing plugins array", candidate.display()));
                }
            }
            return Err(format!(
                "no marketplace.json found inside local directory '{}'",
                trimmed
            ));
        }

        let client = Self::http_client()?;
        let candidate_urls = resolve_marketplace_candidate_urls(trimmed);
        let mut last_err = "no candidate URL".to_string();

        for url in candidate_urls {
            match client.get(&url).send().await {
                Ok(resp) if resp.status().is_success() => {
                    match resp.json::<Value>().await {
                        Ok(json) if json.get("plugins").and_then(Value::as_array).is_some() => {
                            return Ok((url, json));
                        }
                        Ok(_) => last_err = format!("manifest at {url} missing plugins array"),
                        Err(e) => last_err = format!("parse manifest JSON from {url}: {e}"),
                    }
                }
                Ok(resp) => last_err = format!("HTTP {} from {url}", resp.status()),
                Err(e) => last_err = format!("request {url} failed: {e}"),
            }
        }
        Err(last_err)
    }

    /// Ensures the official marketplace manifest is cached locally (fetches on first open).
    pub async fn ensure_official_manifest_cached(&self) {
        if self.load_cached_manifest(OFFICIAL_MARKETPLACE_ID).is_some() {
            return;
        }
        let _ = self.update_marketplace(Some(OFFICIAL_MARKETPLACE_ID)).await;
    }

    pub async fn add_marketplace(&self, raw_source: &str) -> Result<KnownMarketplaceEntry, String> {
        let trimmed = raw_source.trim();
        if trimmed.is_empty() {
            return Err("marketplace source is required".to_string());
        }
        let (resolved_url, manifest) = self.fetch_manifest_from_source(trimmed).await?;
        let raw_name = manifest
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| derive_marketplace_id_from_source(trimmed));
        let id = sanitize_id(&raw_name);
        let description = manifest
            .get("description")
            .and_then(Value::as_str)
            .map(ToString::to_string);
        let now = Utc::now().to_rfc3339();

        self.save_cached_manifest(&id, &manifest)?;

        let mut list = self.load_known_marketplaces();
        let entry = KnownMarketplaceEntry {
            id: id.clone(),
            name: raw_name,
            url: resolved_url,
            source_spec: trimmed.to_string(),
            description,
            is_official: id == OFFICIAL_MARKETPLACE_ID,
            last_updated: Some(now),
        };
        if let Some(existing) = list.iter_mut().find(|m| m.id == id) {
            *existing = entry.clone();
        } else {
            list.push(entry.clone());
        }
        self.save_known_marketplaces(&list)?;
        Ok(entry)
    }

    pub fn remove_marketplace(&self, marketplace_id: &str) -> Result<bool, String> {
        if marketplace_id == OFFICIAL_MARKETPLACE_ID {
            return Err("official marketplace cannot be removed".to_string());
        }
        let mut list = self.load_known_marketplaces();
        let before = list.len();
        list.retain(|m| m.id != marketplace_id);
        let removed = list.len() < before;
        self.save_known_marketplaces(&list)?;
        let _ = std::fs::remove_file(self.manifest_cache_path(marketplace_id));
        Ok(removed)
    }

    pub async fn update_marketplace(&self, target_id: Option<&str>) -> Result<Vec<String>, String> {
        let mut list = self.load_known_marketplaces();
        let mut updated_ids = Vec::new();
        let mut first_error: Option<String> = None;

        for entry in list.iter_mut() {
            if let Some(filter) = target_id {
                if !filter.is_empty() && entry.id != filter && entry.name != filter {
                    continue;
                }
            }
            match self.fetch_manifest_from_source(&entry.source_spec).await {
                Ok((resolved_url, manifest)) => {
                    entry.url = resolved_url;
                    if let Some(desc) = manifest.get("description").and_then(Value::as_str) {
                        if !desc.trim().is_empty() {
                            entry.description = Some(desc.to_string());
                        }
                    }
                    entry.last_updated = Some(Utc::now().to_rfc3339());
                    if let Err(e) = self.save_cached_manifest(&entry.id, &manifest) {
                        if first_error.is_none() {
                            first_error = Some(e);
                        }
                    } else {
                        updated_ids.push(entry.id.clone());
                    }
                }
                Err(e) => {
                    if first_error.is_none() {
                        first_error = Some(e);
                    }
                }
            }
        }
        let _ = self.save_known_marketplaces(&list);
        if updated_ids.is_empty() {
            if let Some(err) = first_error {
                return Err(err);
            }
        }
        Ok(updated_ids)
    }

    /// Installs a plugin from a cached/live marketplace manifest (real ZIP download + SHA-256 check + extraction).
    pub async fn install_plugin(
        &self,
        plugin_name: &str,
        marketplace_id: &str,
        scope: &str,
    ) -> Result<InstalledPluginRecord, String> {
        let target_marketplace = if marketplace_id.trim().is_empty() {
            OFFICIAL_MARKETPLACE_ID
        } else {
            marketplace_id.trim()
        };

        // Ensure manifest exists locally.
        if self.load_cached_manifest(target_marketplace).is_none() {
            let _ = self.update_marketplace(Some(target_marketplace)).await;
        }
        let manifest = self
            .load_cached_manifest(target_marketplace)
            .ok_or_else(|| format!("marketplace '{target_marketplace}' manifest not available"))?;

        let raw_entry = manifest
            .get("plugins")
            .and_then(Value::as_array)
            .and_then(|arr| {
                arr.iter().find(|item| {
                    item.get("name")
                        .and_then(Value::as_str)
                        .map(|n| n.eq_ignore_ascii_case(plugin_name))
                        .unwrap_or(false)
                })
            })
            .cloned()
            .ok_or_else(|| format!("plugin '{plugin_name}' not found in '{target_marketplace}'"))?;

        let canonical_name = raw_entry
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(plugin_name)
            .to_string();
        let canonical_id = format!("{canonical_name}@{target_marketplace}");
        let dest_dir = self.installed_plugin_dir(target_marketplace, &canonical_name);

        // Resolve downloadable zip archive URLs + optional sha256 + optional subpath filter.
        if let Some(archive_src) = resolve_plugin_zip_download(
            &raw_entry,
            target_marketplace,
            &self.load_known_marketplaces(),
        ) {
            let client = Self::http_client()?;
            let mut last_err = String::new();
            let mut downloaded: Option<Vec<u8>> = None;
            for zip_url in &archive_src.urls {
                match client.get(zip_url).send().await {
                    Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                        Ok(bytes) => {
                            if bytes.len() > MAX_ZIP_ARCHIVE_BYTES {
                                last_err = "plugin archive exceeds 48 MB safety limit".to_string();
                                continue;
                            }
                            if bytes.len() < 4 || bytes[0] != 0x50 || bytes[1] != 0x4b {
                                last_err = format!(
                                    "download {zip_url} did not return a ZIP archive"
                                );
                                continue;
                            }
                            downloaded = Some(bytes.to_vec());
                            break;
                        }
                        Err(e) => last_err = format!("read archive bytes from {zip_url}: {e}"),
                    },
                    Ok(resp) => {
                        last_err = format!("download {zip_url} returned HTTP {}", resp.status());
                    }
                    Err(e) => last_err = format!("download {zip_url}: {e}"),
                }
            }
            let bytes = downloaded.ok_or_else(|| {
                if last_err.is_empty() {
                    format!("failed to download plugin archive for '{canonical_name}'")
                } else {
                    last_err
                }
            })?;
            if let Some(expected) = archive_src
                .expected_sha256
                .as_deref()
                .filter(|s| !s.is_empty())
            {
                let mut hasher = Sha256::new();
                hasher.update(&bytes);
                let actual = hex::encode(hasher.finalize());
                if !actual.eq_ignore_ascii_case(expected) {
                    return Err(format!(
                        "plugin archive sha256 mismatch (expected {expected}, got {actual})"
                    ));
                }
            }
            if dest_dir.exists() {
                let _ = std::fs::remove_dir_all(&dest_dir);
            }
            std::fs::create_dir_all(&dest_dir).map_err(|e| format!("create install dir: {e}"))?;
            extract_zip_safe_filtered(
                &bytes,
                &dest_dir,
                archive_src.strip_single_root,
                archive_src.subpath.as_deref(),
            )?;
        } else {
            // Metadata-only / virtual entry: create directory and persist manifest snapshot.
            std::fs::create_dir_all(&dest_dir).map_err(|e| format!("create install dir: {e}"))?;
            let meta_json = serde_json::to_string_pretty(&raw_entry).unwrap_or_default();
            let _ = std::fs::write(dest_dir.join("plugin.manifest.json"), meta_json);
        }

        let listing = normalize_listing(&raw_entry, target_marketplace);
        let component_types = raw_entry
            .get("componentTypes")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(ToString::to_string)
                    .collect()
            })
            .unwrap_or_default();

        let record = InstalledPluginRecord {
            id: canonical_id.clone(),
            name: canonical_name,
            marketplace: target_marketplace.to_string(),
            description: raw_entry
                .get("description")
                .and_then(Value::as_str)
                .map(ToString::to_string),
            version: raw_entry
                .get("version")
                .and_then(Value::as_str)
                .map(ToString::to_string),
            enabled: true,
            scope: if scope == "workspace" {
                "workspace".to_string()
            } else {
                "user".to_string()
            },
            install_path: dest_dir.to_string_lossy().to_string(),
            installed_at: Utc::now().to_rfc3339(),
            component_types,
            listing: Some(listing),
        };

        let mut records = self.load_installed_records();
        if let Some(existing) = records.iter_mut().find(|r| r.id == canonical_id) {
            *existing = record.clone();
        } else {
            records.push(record.clone());
        }
        self.save_installed_records(&records)?;
        Ok(record)
    }

    pub fn uninstall_plugin(&self, plugin_id: &str) -> Result<Option<InstalledPluginRecord>, String> {
        let mut records = self.load_installed_records();
        let idx = records.iter().position(|r| r.id == plugin_id || r.name == plugin_id);
        let Some(pos) = idx else {
            return Ok(None);
        };
        let removed = records.remove(pos);
        self.save_installed_records(&records)?;
        let path = PathBuf::from(&removed.install_path);
        if path.starts_with(&self.root_dir) && path.exists() {
            let _ = std::fs::remove_dir_all(&path);
        }
        Ok(Some(removed))
    }

    pub fn set_installed_enabled(&self, plugin_id: &str, enabled: bool) -> Result<bool, String> {
        let mut records = self.load_installed_records();
        let mut touched = false;
        for rec in records.iter_mut() {
            if rec.id == plugin_id || rec.name == plugin_id {
                rec.enabled = enabled;
                touched = true;
            }
        }
        if touched {
            self.save_installed_records(&records)?;
        }
        Ok(touched)
    }

    /// Builds the unified `listPlugins` + `getPluginsOverview` projection matching ZCode's schema.
    pub fn build_overview(
        &self,
        builtin_plugins: &[PluginManifest],
        enabled_overrides: &BTreeMap<String, bool>,
    ) -> Value {
        let known_marketplaces = self.load_known_marketplaces();
        let installed_records = self.load_installed_records();

        let mut installed_by_id: HashMap<String, &InstalledPluginRecord> = HashMap::new();
        for rec in &installed_records {
            installed_by_id.insert(rec.id.clone(), rec);
        }

        // Map local built-in plugins to canonical `slug@zcode-plugins-official` IDs so they join cleanly.
        let mut builtin_by_canonical: HashMap<String, (&PluginManifest, bool)> = HashMap::new();
        let mut plugin_infos: Vec<Value> = Vec::new();
        let mut seen_plugin_ids: HashSet<String> = HashSet::new();

        for p in builtin_plugins {
            let slug = builtin_slug(&p.id);
            let canonical_id = format!("{slug}@{OFFICIAL_MARKETPLACE_ID}");
            let is_safety = slug == "safety-core";
            let enabled = if is_safety {
                true
            } else {
                enabled_overrides
                    .get(&canonical_id)
                    .or_else(|| enabled_overrides.get(&p.id))
                    .copied()
                    .unwrap_or(p.enabled)
            };
            builtin_by_canonical.insert(canonical_id.clone(), (p, enabled));
            seen_plugin_ids.insert(canonical_id.clone());

            let is_builtin = p.source == PluginSource::Builtin;
            let resolved_icon = self
                .find_official_manifest_icon(slug)
                .or_else(|| builtin_cdn_icon_url(slug));
            let skill_items: Vec<Value> = p
                .bundled_skills
                .iter()
                .map(|s| json!({ "name": s }))
                .collect();
            let components: Vec<Value> = if skill_items.is_empty() {
                Vec::new()
            } else {
                vec![json!({ "kind": "skill", "items": skill_items })]
            };
            plugin_infos.push(json!({
                "id": canonical_id,
                "name": slug,
                "displayName": p.name,
                "version": p.version,
                "description": p.description,
                "icon": resolved_icon,
                "enabled": enabled,
                "source": if is_builtin { "official" } else { p.source.as_str() },
                "marketplace": if is_builtin { OFFICIAL_MARKETPLACE_ID } else { "local" },
                "skillCount": p.bundled_skills.len(),
                "skillRootCount": p.bundled_skills.len(),
                "commandRootCount": 0,
                "components": components,
                "mcpServerNames": [],
                "declaredMcpServerNames": [],
                "hookDetails": [],
                "rootPath": p.root_dir.to_string_lossy(),
                "hookCount": p.hook_count,
                "bundledSkills": p.bundled_skills,
                "builtin": is_builtin,
            }));
        }

        // Add installed marketplace plugins to `plugins` runtime list too.
        let mut installed_summaries: Vec<Value> = Vec::new();
        for rec in &installed_records {
            let enabled = enabled_overrides.get(&rec.id).copied().unwrap_or(rec.enabled);
            installed_summaries.push(json!({
                "id": rec.id,
                "name": rec.name,
                "marketplace": rec.marketplace,
                "description": rec.description,
                "version": rec.version,
                "enabled": enabled,
                "scope": rec.scope,
                "installPath": rec.install_path,
                "installedAt": rec.installed_at,
                "componentTypes": rec.component_types,
                "hookDetails": [],
                "updateStatus": "none",
                "listing": rec.listing,
            }));

            if seen_plugin_ids.insert(rec.id.clone()) {
                let install_dir = PathBuf::from(&rec.install_path);
                let discovered_skills = discover_installed_plugin_skills(&install_dir);
                let discovered_mcps = discover_installed_plugin_mcp_specs(&install_dir, &rec.id);
                let mcp_names: Vec<String> = discovered_mcps.iter().map(|s| s.name.clone()).collect();
                let mut components: Vec<Value> = Vec::new();
                if !discovered_skills.is_empty() {
                    components.push(json!({
                        "kind": "skill",
                        "items": discovered_skills
                            .iter()
                            .map(|(n, d)| json!({ "name": n, "description": d }))
                            .collect::<Vec<_>>(),
                    }));
                }
                if !mcp_names.is_empty() {
                    components.push(json!({
                        "kind": "mcp",
                        "items": mcp_names.iter().map(|n| json!({ "name": n })).collect::<Vec<_>>(),
                    }));
                }
                let bundled_skill_names: Vec<String> =
                    discovered_skills.iter().map(|(n, _)| n.clone()).collect();
                plugin_infos.push(json!({
                    "id": rec.id,
                    "name": rec.name,
                    "version": rec.version,
                    "description": rec.description,
                    "enabled": enabled,
                    "source": "marketplace",
                    "marketplace": rec.marketplace,
                    "skillCount": bundled_skill_names.len(),
                    "skillRootCount": discover_installed_plugin_skill_dirs(&install_dir).len(),
                    "commandRootCount": 0,
                    "components": components,
                    "mcpServerNames": mcp_names,
                    "declaredMcpServerNames": mcp_names,
                    "bundledSkills": bundled_skill_names,
                    "hookDetails": [],
                    "rootPath": rec.install_path,
                }));
            }
        }

        // Build `marketplaces` & `availablePlugins` from cached manifests.
        let mut marketplace_summaries: Vec<Value> = Vec::new();
        let mut available_plugins: Vec<Value> = Vec::new();
        let mut seen_available_ids: HashSet<String> = HashSet::new();

        for mk in &known_marketplaces {
            let manifest = self.load_cached_manifest(&mk.id);
            let raw_plugins = manifest
                .as_ref()
                .and_then(|m| m.get("plugins"))
                .and_then(Value::as_array);
            let featured: Vec<String> = manifest
                .as_ref()
                .and_then(|m| m.get("featured"))
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(ToString::to_string)
                        .collect()
                })
                .unwrap_or_default();

            let mut count = 0usize;
            if let Some(entries) = raw_plugins {
                for raw in entries {
                    let Some(name) = raw.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
                        continue;
                    };
                    let id = format!("{name}@{}", mk.id);
                    if !seen_available_ids.insert(id.clone()) {
                        continue;
                    }
                    let is_installed =
                        installed_by_id.contains_key(&id) || builtin_by_canonical.contains_key(&id);
                    // Exclude ZCode/BigModel cloud-hosted paid Coding Plan MCP services that
                    // require ZCode's proprietary server/account and cannot run standalone.
                    let requires_paid_plan = raw
                        .get("requiresPaidPlan")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    if requires_paid_plan && !is_installed {
                        continue;
                    }
                    let component_types: Vec<String> = raw
                        .get("componentTypes")
                        .and_then(Value::as_array)
                        .map(|a| {
                            a.iter()
                                .filter_map(Value::as_str)
                                .map(ToString::to_string)
                                .collect()
                        })
                        .unwrap_or_default();
                    // Exclude Electron desktop-only App/UI plugins (`componentTypes` includes "ui")
                    // which require Electron `zcode-sandbox:` webviews and local Node MCP App servers.
                    let is_desktop_ui_app = component_types
                        .iter()
                        .any(|ct| ct.eq_ignore_ascii_case("ui"));
                    if is_desktop_ui_app && !is_installed {
                        continue;
                    }
                    count += 1;
                    let listing = normalize_listing(raw, &mk.id);
                    available_plugins.push(json!({
                        "id": id,
                        "name": name,
                        "marketplace": mk.id,
                        "description": raw.get("description").and_then(Value::as_str),
                        "version": raw.get("version").and_then(Value::as_str),
                        "installed": is_installed,
                        "componentTypes": component_types,
                        "listing": listing,
                    }));
                }
            }

            // Ensure built-in official plugins are also visible inside Public marketplace even when offline.
            if mk.id == OFFICIAL_MARKETPLACE_ID {
                for (canonical_id, (p, _enabled)) in &builtin_by_canonical {
                    if seen_available_ids.insert(canonical_id.clone()) {
                        let slug = builtin_slug(&p.id);
                        count += 1;
                        available_plugins.push(json!({
                            "id": canonical_id,
                            "name": slug,
                            "marketplace": OFFICIAL_MARKETPLACE_ID,
                            "description": p.description,
                            "version": p.version,
                            "installed": true,
                            "componentTypes": ["skill"],
                            "listing": {
                                "displayName": p.name,
                                "category": builtin_category(slug),
                                "publisherType": "official",
                                "icon": builtin_cdn_icon_url(slug),
                            },
                        }));
                    }
                }
            }

            marketplace_summaries.push(json!({
                "id": mk.id,
                "name": mk.name,
                "source": { "source": "url", "url": mk.url },
                "description": mk.description,
                "lastUpdated": mk.last_updated,
                "pluginCount": count,
                "isOfficial": mk.is_official,
                "featured": featured,
            }));
        }

        json!({
            "plugins": plugin_infos,
            "marketplaces": marketplace_summaries,
            "availablePlugins": available_plugins,
            "installedPlugins": installed_summaries,
            "restorableBuiltins": [],
            "diagnostics": [],
            "capability": { "supported": true },
        })
    }

    pub fn find_plugin_info(
        &self,
        plugin_id: &str,
        builtin_plugins: &[PluginManifest],
        enabled_overrides: &BTreeMap<String, bool>,
    ) -> Option<Value> {
        let overview = self.build_overview(builtin_plugins, enabled_overrides);
        let slug = builtin_slug(plugin_id);
        overview
            .get("plugins")
            .and_then(Value::as_array)
            .and_then(|arr| {
                arr.iter().find(|item| {
                    let id = item.get("id").and_then(Value::as_str).unwrap_or("");
                    let name = item.get("name").and_then(Value::as_str).unwrap_or("");
                    id == plugin_id || name.eq_ignore_ascii_case(slug)
                })
            })
            .cloned()
    }

    /// Builds the `ZCodePluginsReferenceCatalogResult` payload expected by `+` Add Context,
    /// `@` Mention Picker, and timeline plugin icon projection (`{ authority, plugins }`).
    pub fn build_reference_catalog(
        &self,
        builtin_plugins: &[PluginManifest],
        enabled_overrides: &BTreeMap<String, bool>,
        has_session_id: bool,
    ) -> Value {
        let mut entries: Vec<Value> = Vec::new();
        let mut seen_ids: HashSet<String> = HashSet::new();

        for p in builtin_plugins {
            let slug = builtin_slug(&p.id);
            let canonical_id = format!("{slug}@{OFFICIAL_MARKETPLACE_ID}");
            if !seen_ids.insert(canonical_id.clone()) {
                continue;
            }
            let is_safety = slug == "safety-core";
            let enabled = if is_safety {
                true
            } else {
                enabled_overrides
                    .get(&canonical_id)
                    .or_else(|| enabled_overrides.get(&p.id))
                    .copied()
                    .unwrap_or(p.enabled)
            };
            let icon = self
                .find_official_manifest_icon(slug)
                .or_else(|| builtin_cdn_icon_url(slug));
            let skill_names: Vec<String> = p
                .bundled_skills
                .iter()
                .map(|s| format!("{slug}:{s}"))
                .collect();
            let mut obj = Map::new();
            obj.insert("category".to_string(), json!(builtin_category(slug)));
            obj.insert("pluginId".to_string(), json!(canonical_id));
            obj.insert("name".to_string(), json!(slug));
            obj.insert("marketplace".to_string(), json!(OFFICIAL_MARKETPLACE_ID));
            if let Some(icon_url) = icon {
                obj.insert("icon".to_string(), json!(icon_url));
            }
            obj.insert("displayName".to_string(), json!(p.name));
            obj.insert("description".to_string(), json!(p.description));
            obj.insert("enabled".to_string(), json!(enabled));
            obj.insert("conflictingPluginIds".to_string(), json!([]));
            obj.insert("skillQualifiedNames".to_string(), json!(skill_names));
            obj.insert("mcpServerNames".to_string(), json!([]));
            obj.insert("subagentNames".to_string(), json!([]));
            entries.push(Value::Object(obj));
        }

        for rec in self.load_installed_records() {
            if !seen_ids.insert(rec.id.clone()) {
                continue;
            }
            let enabled = enabled_overrides.get(&rec.id).copied().unwrap_or(rec.enabled);
            let listing = rec.listing.as_ref();
            let display_name = listing
                .and_then(|l| l.get("displayName"))
                .and_then(Value::as_str)
                .unwrap_or(&rec.name);
            let description = listing
                .and_then(|l| l.get("description"))
                .and_then(Value::as_str)
                .or(rec.description.as_deref())
                .unwrap_or("");
            let icon = listing
                .and_then(|l| l.get("icon"))
                .and_then(Value::as_str)
                .map(ToString::to_string);
            let category = listing
                .and_then(|l| l.get("category"))
                .and_then(Value::as_str);

            let mut obj = Map::new();
            if let Some(cat) = category {
                obj.insert("category".to_string(), json!(cat));
            }
            obj.insert("pluginId".to_string(), json!(rec.id));
            obj.insert("name".to_string(), json!(rec.name));
            obj.insert("marketplace".to_string(), json!(rec.marketplace));
            if let Some(icon_url) = icon {
                obj.insert("icon".to_string(), json!(icon_url));
            }
            obj.insert("displayName".to_string(), json!(display_name));
            if let Some(v) = listing.and_then(|l| l.get("displayNameI18n")).and_then(Value::as_object) {
                obj.insert("displayNameI18n".to_string(), Value::Object(v.clone()));
            }
            obj.insert("description".to_string(), json!(description));
            if let Some(v) = listing.and_then(|l| l.get("descriptionI18n")).and_then(Value::as_object) {
                obj.insert("descriptionI18n".to_string(), Value::Object(v.clone()));
            }
            let install_dir = PathBuf::from(&rec.install_path);
            let skill_qualified_names: Vec<String> = discover_installed_plugin_skills(&install_dir)
                .into_iter()
                .map(|(s, _)| format!("{}:{s}", rec.name))
                .collect();
            let mcp_names: Vec<String> = discover_installed_plugin_mcp_specs(&install_dir, &rec.id)
                .into_iter()
                .map(|s| s.name)
                .collect();
            obj.insert("enabled".to_string(), json!(enabled));
            obj.insert("conflictingPluginIds".to_string(), json!([]));
            obj.insert("skillQualifiedNames".to_string(), json!(skill_qualified_names));
            obj.insert("mcpServerNames".to_string(), json!(mcp_names));
            obj.insert("subagentNames".to_string(), json!([]));
            entries.push(Value::Object(obj));
        }

        json!({
            "authority": if has_session_id { "session" } else { "workspace" },
            "plugins": entries,
        })
    }

    fn find_official_manifest_icon(&self, slug: &str) -> Option<String> {
        let manifest = self.load_cached_manifest(OFFICIAL_MARKETPLACE_ID)?;
        let entries = manifest.get("plugins")?.as_array()?;
        let lookup_slug = match slug {
            "androidcode-guide" => "zcode-guide",
            "safety-core" => "mimosa",
            other => other,
        };
        for raw in entries {
            let name = raw.get("name").and_then(Value::as_str)?;
            if name.eq_ignore_ascii_case(slug) || name.eq_ignore_ascii_case(lookup_slug) {
                let icon = raw.get("icon").and_then(Value::as_str)?;
                if icon.starts_with("https://") || icon.starts_with("http://") {
                    return Some(icon.to_string());
                }
                return Some(format!("{OFFICIAL_ICON_BASE_URL}{}", icon.trim_start_matches('/')));
            }
        }
        None
    }

    pub fn describe_plugin(
        &self,
        plugin_id: &str,
        builtin_plugins: &[PluginManifest],
    ) -> Value {
        let slug = plugin_id
            .split('@')
            .next()
            .unwrap_or(plugin_id)
            .strip_prefix("builtin:")
            .unwrap_or(plugin_id.split('@').next().unwrap_or(plugin_id));

        if let Some(p) = builtin_plugins
            .iter()
            .find(|p| p.id == plugin_id || builtin_slug(&p.id).eq_ignore_ascii_case(slug))
        {
            let skill_items: Vec<Value> = p
                .bundled_skills
                .iter()
                .map(|s| json!({ "name": s }))
                .collect();
            let mut groups = Vec::new();
            if !skill_items.is_empty() {
                groups.push(json!({ "kind": "skill", "items": skill_items }));
            }
            return json!({
                "components": groups,
                "diagnostics": [],
                "metadata": {
                    "version": p.version,
                },
            });
        }

        if let Some(rec) = self
            .load_installed_records()
            .into_iter()
            .find(|r| r.id.eq_ignore_ascii_case(plugin_id) || r.name.eq_ignore_ascii_case(slug))
        {
            let install_dir = PathBuf::from(&rec.install_path);
            let discovered_skills = discover_installed_plugin_skills(&install_dir);
            let discovered_mcps = discover_installed_plugin_mcp_specs(&install_dir, &rec.id);
            let mut groups = Vec::new();
            if !discovered_skills.is_empty() {
                groups.push(json!({
                    "kind": "skill",
                    "items": discovered_skills
                        .iter()
                        .map(|(n, d)| json!({ "name": n, "description": d }))
                        .collect::<Vec<_>>(),
                }));
            }
            if !discovered_mcps.is_empty() {
                groups.push(json!({
                    "kind": "mcp",
                    "items": discovered_mcps
                        .iter()
                        .map(|m| json!({ "name": m.name, "description": m.command_or_url }))
                        .collect::<Vec<_>>(),
                }));
            }
            if !groups.is_empty() {
                let mut meta = Map::new();
                if let Some(v) = rec.version {
                    meta.insert("version".to_string(), json!(v));
                }
                return json!({
                    "components": groups,
                    "diagnostics": [],
                    "metadata": Value::Object(meta),
                });
            }
        }

        for mk in self.load_known_marketplaces() {
            if let Some(manifest) = self.load_cached_manifest(&mk.id) {
                if let Some(entries) = manifest.get("plugins").and_then(Value::as_array) {
                    if let Some(raw) = entries.iter().find(|e| {
                        let name = e.get("name").and_then(Value::as_str).unwrap_or("");
                        name.eq_ignore_ascii_case(slug)
                            || format!("{name}@{}", mk.id).eq_ignore_ascii_case(plugin_id)
                    }) {
                        let comp_types: Vec<Value> = raw
                            .get("componentTypes")
                            .and_then(Value::as_array)
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(Value::as_str)
                                    .filter(|ct| {
                                        matches!(*ct, "agent" | "command" | "skill" | "hook" | "mcp")
                                    })
                                    .map(|ct| json!({ "kind": ct, "items": [] }))
                                    .collect()
                            })
                            .unwrap_or_default();
                        let mut meta = Map::new();
                        if let Some(v) = raw.get("version").and_then(Value::as_str) {
                            meta.insert("version".to_string(), json!(v));
                        }
                        if let Some(v) = raw.get("homepage").and_then(Value::as_str) {
                            meta.insert("homepage".to_string(), json!(v));
                        }
                        match raw.get("author") {
                            Some(Value::String(s)) => {
                                meta.insert("author".to_string(), json!(s));
                            }
                            Some(Value::Object(obj)) => {
                                if let Some(name) = obj.get("name").and_then(Value::as_str) {
                                    meta.insert("author".to_string(), json!(name));
                                }
                                if let Some(url) = obj.get("url").and_then(Value::as_str) {
                                    meta.insert("authorUrl".to_string(), json!(url));
                                }
                            }
                            _ => {}
                        }
                        return json!({
                            "components": comp_types,
                            "diagnostics": [],
                            "metadata": Value::Object(meta),
                        });
                    }
                }
            }
        }

        json!({
            "components": [],
            "diagnostics": [],
        })
    }

    /// Returns all currently enabled installed marketplace plugins paired with their discovered skill dirs.
    pub fn enabled_installed_plugins_with_skill_dirs(
        &self,
        enabled_overrides: &BTreeMap<String, bool>,
    ) -> Vec<(InstalledPluginRecord, Vec<PathBuf>)> {
        let mut out = Vec::new();
        for rec in self.load_installed_records() {
            let enabled = enabled_overrides.get(&rec.id).copied().unwrap_or(rec.enabled);
            if !enabled {
                continue;
            }
            let dirs = discover_installed_plugin_skill_dirs(Path::new(&rec.install_path));
            if !dirs.is_empty() {
                out.push((rec, dirs));
            }
        }
        out
    }

    /// Returns lowercase names of skills belonging to installed marketplace plugins that are currently disabled.
    pub fn disabled_installed_plugin_skill_names(
        &self,
        enabled_overrides: &BTreeMap<String, bool>,
    ) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for rec in self.load_installed_records() {
            let enabled = enabled_overrides.get(&rec.id).copied().unwrap_or(rec.enabled);
            if enabled {
                continue;
            }
            for (name, _) in discover_installed_plugin_skills(Path::new(&rec.install_path)) {
                out.insert(name.trim().to_ascii_lowercase());
            }
        }
        out
    }

    /// Returns MCP server specs declared inside enabled installed marketplace plugins.
    pub fn enabled_installed_plugin_mcp_specs(
        &self,
        enabled_overrides: &BTreeMap<String, bool>,
    ) -> Vec<(String, McpServerSpec)> {
        let mut out = Vec::new();
        for rec in self.load_installed_records() {
            let enabled = enabled_overrides.get(&rec.id).copied().unwrap_or(rec.enabled);
            if !enabled {
                continue;
            }
            for spec in discover_installed_plugin_mcp_specs(Path::new(&rec.install_path), &rec.id) {
                out.push((rec.id.clone(), spec));
            }
        }
        out
    }
}

fn resolve_installed_plugin_root(install_path: &Path) -> PathBuf {
    if !install_path.is_dir() {
        return install_path.to_path_buf();
    }
    let markers = [
        "skills",
        ".claude",
        ".claude-plugin",
        ".mcp.json",
        "mcp.json",
        "plugin.json",
        "SKILL.md",
    ];
    if markers.iter().any(|m| install_path.join(m).exists()) {
        return install_path.to_path_buf();
    }
    let child_dirs: Vec<PathBuf> = std::fs::read_dir(install_path)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    if child_dirs.len() == 1 {
        return child_dirs[0].clone();
    }
    install_path.to_path_buf()
}

/// Discovers skill root directories inside an extracted marketplace plugin folder.
pub fn discover_installed_plugin_skill_dirs(install_path: &Path) -> Vec<PathBuf> {
    let root = resolve_installed_plugin_root(install_path);
    if !root.is_dir() {
        return Vec::new();
    }
    let mut dirs = Vec::new();
    for candidate in [
        root.join("skills"),
        root.join(".claude").join("skills"),
        root.join(".zcode").join("skills"),
    ] {
        if candidate.is_dir() {
            dirs.push(candidate);
        }
    }
    if root.join("SKILL.md").is_file() || (dirs.is_empty() && has_nested_skill_md(&root, 2)) {
        dirs.push(root);
    }
    dirs
}

fn has_nested_skill_md(dir: &Path, depth: usize) -> bool {
    if depth == 0 {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.filter_map(Result::ok) {
        let p = entry.path();
        if p.is_file() && entry.file_name().to_string_lossy().eq_ignore_ascii_case("SKILL.md") {
            return true;
        }
        if p.is_dir() && has_nested_skill_md(&p, depth - 1) {
            return true;
        }
    }
    false
}

fn collect_skill_md_files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let p = entry.path();
        if p.is_file() && entry.file_name().to_string_lossy().eq_ignore_ascii_case("SKILL.md") {
            out.push(p);
        } else if p.is_dir() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with('.') && name != "node_modules" && name != "__pycache__" {
                collect_skill_md_files(&p, depth - 1, out);
            }
        }
    }
}

/// Discovers `(skill_name, description)` pairs inside an extracted marketplace plugin directory.
pub fn discover_installed_plugin_skills(install_path: &Path) -> Vec<(String, String)> {
    let dirs = discover_installed_plugin_skill_dirs(install_path);
    let mut files = Vec::new();
    for d in &dirs {
        collect_skill_md_files(d, 4, &mut files);
    }
    files.sort();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for path in files {
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let parsed = parse_skill_frontmatter(&raw);
        let fallback_name = path
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let name = parsed
            .name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(fallback_name);
        if name.trim().is_empty() {
            continue;
        }
        let key = name.trim().to_ascii_lowercase();
        if !seen.insert(key) {
            continue;
        }
        let desc = parsed.description.unwrap_or_default();
        out.push((name, desc));
    }
    out
}

fn expand_plugin_root_vars(raw: &str, root: &Path) -> String {
    let root_str = root.to_string_lossy();
    raw.replace("${CLAUDE_PLUGIN_ROOT}", &root_str)
        .replace("${ZCODE_PLUGIN_ROOT}", &root_str)
        .replace("${PLUGIN_ROOT}", &root_str)
}

/// Parses `.mcp.json` / `mcp.json` / `.claude-plugin/plugin.json` inside an extracted plugin folder.
pub fn discover_installed_plugin_mcp_specs(install_path: &Path, plugin_id: &str) -> Vec<McpServerSpec> {
    let root = resolve_installed_plugin_root(install_path);
    if !root.is_dir() {
        return Vec::new();
    }
    let candidates = [
        root.join(".mcp.json"),
        root.join("mcp.json"),
        root.join(".claude-plugin").join("plugin.json"),
        root.join("plugin.json"),
    ];
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let plugin_slug = builtin_slug(plugin_id);

    for path in candidates {
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let Some(obj) = val.get("mcpServers").and_then(Value::as_object) else {
            continue;
        };
        for (key, cfg) in obj {
            let name = cfg
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(key.as_str())
                .trim()
                .to_string();
            if name.is_empty() || !seen.insert(name.to_ascii_lowercase()) {
                continue;
            }
            let enabled = cfg.get("enabled").and_then(Value::as_bool).unwrap_or(true);
            let url = cfg.get("url").and_then(Value::as_str);
            let command = cfg.get("command").and_then(Value::as_str);
            let (transport, command_or_url) = if let Some(u) = url {
                (McpTransportKind::StreamableHttp, expand_plugin_root_vars(u, &root))
            } else if let Some(c) = command {
                (McpTransportKind::Stdio, expand_plugin_root_vars(c, &root))
            } else {
                continue;
            };
            let args: Vec<String> = cfg
                .get("args")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(|s| expand_plugin_root_vars(s, &root))
                        .collect()
                })
                .unwrap_or_default();
            let env: BTreeMap<String, String> = cfg
                .get("env")
                .and_then(Value::as_object)
                .map(|m| {
                    m.iter()
                        .filter_map(|(k, v)| {
                            v.as_str()
                                .map(|s| (k.clone(), expand_plugin_root_vars(s, &root)))
                        })
                        .collect()
                })
                .unwrap_or_default();
            let headers: BTreeMap<String, String> = cfg
                .get("headers")
                .and_then(Value::as_object)
                .map(|m| {
                    m.iter()
                        .filter_map(|(k, v)| {
                            v.as_str()
                                .map(|s| (k.clone(), expand_plugin_root_vars(s, &root)))
                        })
                        .collect()
                })
                .unwrap_or_default();
            out.push(McpServerSpec {
                id: format!("plugin_{plugin_slug}_{name}"),
                name,
                transport,
                command_or_url,
                args,
                env,
                headers,
                enabled,
            });
        }
    }
    out
}

pub fn builtin_slug(raw_id: &str) -> &str {
    let base = raw_id.strip_prefix("builtin:").unwrap_or(raw_id);
    base.split('@').next().unwrap_or(base)
}

fn builtin_category(slug: &str) -> &'static str {
    match slug {
        "pdf" | "presentations" | "spreadsheets" | "documents" | "visualize" | "design" => "productivity",
        "android-emulator" | "browser-use" | "safety-core" | "plugin-creator" => "developer-tools",
        _ => "utilities",
    }
}

fn builtin_cdn_icon_url(slug: &str) -> Option<String> {
    let asset = match slug {
        "android-emulator" => "android-emulator/icon.png",
        "safety-core" => "mimosa/icon.png",
        "androidcode-guide" | "zcode-guide" => "zcode-guide/icon.png",
        "browser-use" => "browser-use/icon.png",
        "skill-creator" => "skill-creator/icon.png",
        "superpowers" => "superpowers/icon.png",
        "pdf" => "pdf/icon.png",
        "presentations" => "presentations/icon.png",
        "spreadsheets" => "spreadsheets/icon.png",
        "documents" => "documents/icon.png",
        "design" => "design/icon.png",
        "visualize" => "visualize/icon.png",
        "image-search" => "image-search/icon.png",
        "plugin-creator" => "plugin-creator/icon.png",
        _ => return None,
    };
    Some(format!("{OFFICIAL_ICON_BASE_URL}{asset}"))
}

fn normalize_marketplace_category(raw: &str) -> String {
    let trimmed = raw.trim();
    match trimmed {
        "游戏/3D" | "游戏 / 3D" | "游戏3D" => "Gaming & 3D".to_string(),
        "金融" | "财经" => "finance".to_string(),
        "效率" | "生产力" => "productivity".to_string(),
        "开发工具" | "开发者工具" => "developer-tools".to_string(),
        "实用工具" | "工具" => "utilities".to_string(),
        "法律" => "legal".to_string(),
        "模板" => "template".to_string(),
        "其他" => "other".to_string(),
        _ => trimmed.to_string(),
    }
}

fn normalize_listing(raw: &Value, marketplace_id: &str) -> Value {
    let mut out = Map::new();
    if let Some(v) = raw.get("displayName").and_then(Value::as_str) {
        out.insert("displayName".to_string(), json!(v));
    }
    if let Some(v) = raw
        .get("displayNameI18n")
        .or_else(|| raw.get("displayName_i18n"))
        .and_then(Value::as_object)
    {
        out.insert("displayNameI18n".to_string(), Value::Object(v.clone()));
    }
    if let Some(v) = raw
        .get("descriptionI18n")
        .or_else(|| raw.get("description_i18n"))
        .and_then(Value::as_object)
    {
        out.insert("descriptionI18n".to_string(), Value::Object(v.clone()));
    }
    if let Some(icon) = raw.get("icon").and_then(Value::as_str) {
        let resolved_icon = if icon.starts_with("https://") || icon.starts_with("http://") {
            icon.to_string()
        } else if marketplace_id == OFFICIAL_MARKETPLACE_ID {
            format!("{OFFICIAL_ICON_BASE_URL}{}", icon.trim_start_matches('/'))
        } else {
            icon.to_string()
        };
        out.insert("icon".to_string(), json!(resolved_icon));
    }
    if let Some(v) = raw.get("category").and_then(Value::as_str) {
        let normalized = normalize_marketplace_category(v);
        if !normalized.is_empty() {
            out.insert("category".to_string(), json!(normalized));
        }
    }
    if let Some(v) = raw.get("publisherType").and_then(Value::as_str) {
        if v == "official" || v == "community" {
            out.insert("publisherType".to_string(), json!(v));
        }
    }
    match raw.get("author") {
        Some(Value::String(s)) => {
            out.insert("author".to_string(), json!(s));
        }
        Some(Value::Object(obj)) => {
            if let Some(name) = obj.get("name").and_then(Value::as_str) {
                out.insert("author".to_string(), json!(name));
            }
            if let Some(url) = obj.get("url").and_then(Value::as_str) {
                out.insert("authorUrl".to_string(), json!(url));
            }
        }
        _ => {}
    }
    if let Some(v) = raw.get("homepage").and_then(Value::as_str) {
        out.insert("homepage".to_string(), json!(v));
    }
    if let Some(v) = raw.get("privacyPolicy").and_then(Value::as_str) {
        out.insert("privacyPolicy".to_string(), json!(v));
    }
    if let Some(v) = raw.get("termsOfService").and_then(Value::as_str) {
        out.insert("termsOfService".to_string(), json!(v));
    }
    if let Some(v) = raw.get("heroImage").and_then(Value::as_str) {
        out.insert("heroImage".to_string(), json!(v));
    }
    if let Some(v) = raw.get("requiresPaidPlan").and_then(Value::as_bool) {
        out.insert("requiresPaidPlan".to_string(), json!(v));
    }
    if let Some(v) = raw.get("examplePrompts").and_then(Value::as_array) {
        out.insert("examplePrompts".to_string(), Value::Array(v.clone()));
    }
    if let Some(v) = raw.get("examplePromptsI18n").and_then(Value::as_object) {
        out.insert("examplePromptsI18n".to_string(), Value::Object(v.clone()));
    }
    Value::Object(out)
}

fn resolve_marketplace_candidate_urls(source_spec: &str) -> Vec<String> {
    let trimmed = source_spec.trim();
    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        if let Some(repo) = extract_github_owner_repo(trimmed) {
            return github_manifest_urls(&repo);
        }
        return vec![trimmed.to_string()];
    }
    if trimmed.contains('/') && !trimmed.contains(' ') {
        let cleaned = trimmed.trim_matches('/').trim_end_matches(".git");
        return github_manifest_urls(cleaned);
    }
    vec![trimmed.to_string()]
}

fn github_manifest_urls(owner_repo: &str) -> Vec<String> {
    vec![
        format!("https://raw.githubusercontent.com/{owner_repo}/main/.claude-plugin/marketplace.json"),
        format!("https://raw.githubusercontent.com/{owner_repo}/main/marketplace.json"),
        format!("https://raw.githubusercontent.com/{owner_repo}/master/.claude-plugin/marketplace.json"),
        format!("https://raw.githubusercontent.com/{owner_repo}/master/marketplace.json"),
    ]
}

fn extract_github_owner_repo(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://github.com/")
        .or_else(|| url.strip_prefix("http://github.com/"))
        .or_else(|| url.strip_prefix("https://www.github.com/"))?;
    let mut parts = rest.trim_end_matches('/').split('/');
    let owner = parts.next()?.trim();
    let repo = parts.next()?.trim().trim_end_matches(".git");
    if owner.is_empty() || repo.is_empty() || parts.next().is_some() {
        return None;
    }
    Some(format!("{owner}/{repo}"))
}

fn derive_marketplace_id_from_source(source: &str) -> String {
    if let Some(repo) = extract_github_owner_repo(source) {
        return sanitize_id(&repo.replace('/', "-"));
    }
    let leaf = source
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("custom-marketplace")
        .trim_end_matches(".json")
        .trim_end_matches(".git");
    sanitize_id(leaf)
}

fn sanitize_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches(|c| c == '-' || c == '.');
    if trimmed.is_empty() {
        "custom".to_string()
    } else {
        trimmed.to_string()
    }
}

struct PluginArchiveSource {
    urls: Vec<String>,
    expected_sha256: Option<String>,
    subpath: Option<String>,
    strip_single_root: bool,
}

fn normalize_archive_subpath(raw: &str) -> Option<String> {
    let cleaned = raw
        .trim()
        .replace('\\', "/")
        .trim_start_matches("./")
        .trim_matches('/')
        .to_string();
    if cleaned.is_empty() || cleaned == "." {
        None
    } else {
        Some(cleaned)
    }
}

fn build_github_codeload_urls(
    owner_repo: &str,
    sha: Option<&str>,
    git_ref: Option<&str>,
) -> Vec<String> {
    let mut urls = Vec::new();
    let repo = owner_repo.trim().trim_matches('/').trim_end_matches(".git");
    if let Some(s) = sha.map(str::trim).filter(|s| !s.is_empty()) {
        urls.push(format!("https://codeload.github.com/{repo}/zip/{s}"));
    }
    if let Some(r) = git_ref.map(str::trim).filter(|r| !r.is_empty()) {
        let head_url = format!("https://codeload.github.com/{repo}/zip/refs/heads/{r}");
        let tag_url = format!("https://codeload.github.com/{repo}/zip/refs/tags/{r}");
        // Try tags first if ref looks like a semver tag (e.g. v1.5.5), else heads first.
        if r.starts_with('v') && r.chars().nth(1).is_some_and(|c| c.is_ascii_digit()) {
            urls.push(tag_url);
            urls.push(head_url);
        } else {
            urls.push(head_url);
            urls.push(tag_url);
        }
    }
    for branch in ["main", "master"] {
        let u = format!("https://codeload.github.com/{repo}/zip/refs/heads/{branch}");
        if !urls.contains(&u) {
            urls.push(u);
        }
    }
    urls
}

fn resolve_plugin_zip_download(
    raw_entry: &Value,
    marketplace_id: &str,
    known: &[KnownMarketplaceEntry],
) -> Option<PluginArchiveSource> {
    if let Some(source) = raw_entry.get("source").and_then(Value::as_object) {
        let subpath = source
            .get("path")
            .and_then(Value::as_str)
            .and_then(normalize_archive_subpath);
        let git_ref = source.get("ref").and_then(Value::as_str);
        let git_sha = source.get("sha").and_then(Value::as_str);

        if let Some(url) = source.get("url").and_then(Value::as_str) {
            // Official Claude Code / community plugin manifests commonly point `source.url`
            // to a GitHub git repo (`https://github.com/owner/repo.git` or `git-subdir`).
            // Convert those to GitHub codeload ZIP archives instead of downloading HTML!
            if let Some(gh_repo) = extract_github_owner_repo(url) {
                return Some(PluginArchiveSource {
                    urls: build_github_codeload_urls(&gh_repo, git_sha, git_ref),
                    expected_sha256: None,
                    subpath,
                    strip_single_root: true,
                });
            }
            let sha256 = source
                .get("sha256")
                .and_then(Value::as_str)
                .map(ToString::to_string);
            return Some(PluginArchiveSource {
                urls: vec![url.to_string()],
                expected_sha256: sha256,
                subpath,
                strip_single_root: false,
            });
        }
        if let Some(repo) = source.get("repo").and_then(Value::as_str) {
            return Some(PluginArchiveSource {
                urls: build_github_codeload_urls(repo, git_sha, git_ref),
                expected_sha256: None,
                subpath,
                strip_single_root: true,
            });
        }
    }

    // String relative subpath (e.g. `"source": "./plugins/agent-sdk-dev"`) inside the marketplace repo
    let relative_subpath = raw_entry
        .get("source")
        .and_then(Value::as_str)
        .and_then(|s| {
            if s.starts_with("http://") || s.starts_with("https://") {
                None
            } else {
                normalize_archive_subpath(s)
            }
        });

    if let Some(mk) = known.iter().find(|m| m.id == marketplace_id) {
        if let Some(repo) = extract_github_owner_repo(&mk.source_spec).or_else(|| {
            if !mk.source_spec.starts_with("http") && mk.source_spec.contains('/') {
                Some(mk.source_spec.trim_matches('/').to_string())
            } else {
                None
            }
        }) {
            return Some(PluginArchiveSource {
                urls: build_github_codeload_urls(&repo, None, None),
                expected_sha256: None,
                subpath: relative_subpath,
                strip_single_root: true,
            });
        }
    }
    None
}

/// Pure-Rust `#![forbid(unsafe_code)]` ZIP extractor supporting stored (0) and deflate (8) entries
/// using the Central Directory, with strict zip-slip containment and decompression caps.
pub fn extract_zip_safe(archive: &[u8], dest_dir: &Path) -> Result<usize, String> {
    extract_zip_safe_filtered(archive, dest_dir, false, None)
}

pub fn extract_zip_safe_filtered(
    archive: &[u8],
    dest_dir: &Path,
    strip_single_root: bool,
    subpath_filter: Option<&str>,
) -> Result<usize, String> {
    const EOCD_SIG: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
    const CD_SIG: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];
    const LFH_SIG: [u8; 4] = [0x50, 0x4b, 0x03, 0x04];
    const MAX_CD_SCAN_ENTRIES: usize = 60_000;

    if archive.len() < 22 {
        return Err("archive too small to be a valid ZIP".to_string());
    }
    let min_eocd = archive.len().saturating_sub(65_557);
    let eocd_pos = (min_eocd..=archive.len() - 22)
        .rev()
        .find(|&i| archive[i..i + 4] == EOCD_SIG)
        .ok_or_else(|| "ZIP end-of-central-directory signature not found".to_string())?;

    let entry_count = read_u16_le(archive, eocd_pos + 10)? as usize;
    let cd_size = read_u32_le(archive, eocd_pos + 12)? as usize;
    let cd_offset = read_u32_le(archive, eocd_pos + 16)? as usize;
    if cd_offset.saturating_add(cd_size) > archive.len() {
        return Err("ZIP central directory out of bounds".to_string());
    }
    if entry_count > MAX_CD_SCAN_ENTRIES {
        return Err("ZIP exceeds max central directory scan limit".to_string());
    }

    let normalized_subpath = subpath_filter.and_then(normalize_archive_subpath);
    let mut cursor = cd_offset;
    let mut extracted_files = 0usize;
    let mut total_bytes = 0usize;

    for _ in 0..entry_count {
        if cursor + 46 > archive.len() || archive[cursor..cursor + 4] != CD_SIG {
            return Err("invalid ZIP central directory header".to_string());
        }
        let compression = read_u16_le(archive, cursor + 10)?;
        let comp_size = read_u32_le(archive, cursor + 20)? as usize;
        let name_len = read_u16_le(archive, cursor + 28)? as usize;
        let extra_len = read_u16_le(archive, cursor + 30)? as usize;
        let comment_len = read_u16_le(archive, cursor + 32)? as usize;
        let local_offset = read_u32_le(archive, cursor + 42)? as usize;

        let name_start = cursor + 46;
        let name_end = name_start + name_len;
        if name_end > archive.len() {
            return Err("ZIP filename out of bounds".to_string());
        }
        let entry_name = std::str::from_utf8(&archive[name_start..name_end])
            .map_err(|_| "ZIP entry filename is not valid UTF-8".to_string())?;
        cursor = name_end
            .saturating_add(extra_len)
            .saturating_add(comment_len);

        let safe_rel = sanitize_zip_entry_path(entry_name)?;
        if safe_rel.as_os_str().is_empty() {
            continue;
        }
        // Optionally strip GitHub codeload's `<repo>-<sha>/` root folder
        let after_root: PathBuf = if strip_single_root {
            let mut comps = safe_rel.components();
            comps.next();
            comps.collect()
        } else {
            safe_rel
        };
        if after_root.as_os_str().is_empty() {
            continue;
        }
        // Optionally filter down to a specific plugin subdirectory inside a monorepo archive
        let final_rel: PathBuf = if let Some(ref sub) = normalized_subpath {
            let sub_path = Path::new(sub);
            match after_root.strip_prefix(sub_path) {
                Ok(stripped) if !stripped.as_os_str().is_empty() => stripped.to_path_buf(),
                _ => continue,
            }
        } else {
            after_root
        };

        let target_path = dest_dir.join(&final_rel);
        if entry_name.ends_with('/') {
            std::fs::create_dir_all(&target_path)
                .map_err(|e| format!("create zip directory: {e}"))?;
            continue;
        }
        if extracted_files >= MAX_EXTRACTED_FILES {
            return Err("ZIP exceeds max file count".to_string());
        }

        if local_offset + 30 > archive.len() || archive[local_offset..local_offset + 4] != LFH_SIG {
            return Err("invalid ZIP local file header".to_string());
        }
        let lfh_name_len = read_u16_le(archive, local_offset + 26)? as usize;
        let lfh_extra_len = read_u16_le(archive, local_offset + 28)? as usize;
        let data_start = local_offset + 30 + lfh_name_len + lfh_extra_len;
        let data_end = data_start.saturating_add(comp_size);
        if data_end > archive.len() {
            return Err("ZIP entry data out of bounds".to_string());
        }
        let compressed = &archive[data_start..data_end];
        let remaining_budget = MAX_EXTRACTED_TOTAL_BYTES.saturating_sub(total_bytes);

        let decoded: Vec<u8> = match compression {
            0 => {
                if compressed.len() > remaining_budget {
                    return Err("ZIP exceeds max extracted size".to_string());
                }
                compressed.to_vec()
            }
            8 => {
                let mut decoder = DeflateDecoder::new(Cursor::new(compressed));
                let mut out = Vec::new();
                let mut limited = (&mut decoder).take((remaining_budget as u64).saturating_add(1));
                limited
                    .read_to_end(&mut out)
                    .map_err(|e| format!("deflate decode failed: {e}"))?;
                if out.len() > remaining_budget {
                    return Err("ZIP exceeds max extracted size".to_string());
                }
                out
            }
            other => return Err(format!("unsupported ZIP compression method {other}")),
        };

        total_bytes = total_bytes.saturating_add(decoded.len());
        if let Some(parent) = target_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create zip parent dir: {e}"))?;
        }
        std::fs::write(&target_path, &decoded).map_err(|e| format!("write zip entry: {e}"))?;
        extracted_files += 1;
    }

    Ok(extracted_files)
}

fn sanitize_zip_entry_path(raw: &str) -> Result<PathBuf, String> {
    if raw.contains('\0') || raw.contains('\\') {
        return Err(format!("unsafe ZIP entry path: {raw}"));
    }
    let mut clean = PathBuf::new();
    for comp in Path::new(raw).components() {
        match comp {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("zip-slip path rejected: {raw}"));
            }
        }
    }
    Ok(clean)
}

fn read_u16_le(buf: &[u8], offset: usize) -> Result<u16, String> {
    let slice: [u8; 2] = buf
        .get(offset..offset + 2)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| "unexpected EOF reading u16".to_string())?;
    Ok(u16::from_le_bytes(slice))
}

fn read_u32_le(buf: &[u8], offset: usize) -> Result<u32, String> {
    let slice: [u8; 4] = buf
        .get(offset..offset + 4)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| "unexpected EOF reading u32".to_string())?;
    Ok(u32::from_le_bytes(slice))
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::DeflateEncoder;
    use flate2::Compression;
    use std::io::Write;

    fn build_test_zip(name: &str, payload: &[u8], deflate: bool) -> Vec<u8> {
        let compressed = if deflate {
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
            enc.write_all(payload).unwrap();
            enc.finish().unwrap()
        } else {
            payload.to_vec()
        };
        let method: u16 = if deflate { 8 } else { 0 };
        let mut out = Vec::new();
        let lfh_offset = out.len() as u32;
        out.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04]);
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&compressed);

        let cd_offset = out.len() as u32;
        out.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02]);
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&lfh_offset.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        let cd_size = (out.len() as u32) - cd_offset;

        out.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn extracts_stored_and_deflated_zip_safely() {
        let dir = tempfile::tempdir().unwrap();
        let zip_bytes = build_test_zip("skills/demo/SKILL.md", b"# Demo Skill\n", true);
        let count = extract_zip_safe(&zip_bytes, dir.path()).unwrap();
        assert_eq!(count, 1);
        let content = std::fs::read_to_string(dir.path().join("skills/demo/SKILL.md")).unwrap();
        assert_eq!(content, "# Demo Skill\n");
    }

    #[test]
    fn rejects_zip_slip_traversal() {
        let dir = tempfile::tempdir().unwrap();
        let zip_bytes = build_test_zip("../escape.txt", b"bad", false);
        assert!(extract_zip_safe(&zip_bytes, dir.path()).is_err());
    }

    #[test]
    fn normalizes_listing_i18n_fields() {
        let raw = json!({
            "name": "mimosa",
            "displayName": "Code Security Protection",
            "displayName_i18n": { "en": "Code Security Protection", "zh-CN": "代码安全防护" },
            "description_i18n": { "en": "Guardrails" },
            "icon": "https://cdn-zcode.z.ai/zcode/official-plugin/assets/mimosa/icon.png",
            "publisherType": "official",
            "category": "developer-tools",
            "author": { "name": "Mimosa", "url": "https://example.com" }
        });
        let listing = normalize_listing(&raw, OFFICIAL_MARKETPLACE_ID);
        assert_eq!(listing["displayName"], "Code Security Protection");
        assert_eq!(listing["displayNameI18n"]["zh-CN"], "代码安全防护");
        assert_eq!(listing["descriptionI18n"]["en"], "Guardrails");
        assert_eq!(listing["author"], "Mimosa");
        assert_eq!(listing["authorUrl"], "https://example.com");
    }

    #[test]
    fn builds_reference_catalog_with_plugins_array_and_icons() {
        let dir = tempfile::tempdir().unwrap();
        let store = PluginMarketplaceStore::new(dir.path());
        let builtins = vec![PluginManifest {
            id: "builtin:pdf".to_string(),
            name: "PDF".to_string(),
            version: "1.0.0".to_string(),
            description: "PDF skills".to_string(),
            source: PluginSource::Builtin,
            root_dir: dir.path().to_path_buf(),
            enabled: true,
            bundled_skills: vec!["pdf".to_string()],
            hook_count: 0,
            skills_dirs: Vec::new(),
            agents_dirs: Vec::new(),
        }];
        let catalog = store.build_reference_catalog(&builtins, &BTreeMap::new(), false);
        assert_eq!(catalog["authority"], "workspace");
        let plugins = catalog["plugins"].as_array().expect("plugins array");
        assert_eq!(plugins.len(), 1);
        assert_eq!(plugins[0]["pluginId"], "pdf@zcode-plugins-official");
        assert_eq!(plugins[0]["enabled"], true);
        assert!(plugins[0]["conflictingPluginIds"].as_array().unwrap().is_empty());
        assert!(plugins[0]["icon"].as_str().unwrap().contains("pdf/icon.png"));
    }

    #[test]
    fn normalizes_chinese_categories_and_filters_paid_coding_plan_plugins() {
        assert_eq!(normalize_marketplace_category("游戏/3D"), "Gaming & 3D");
        assert_eq!(normalize_marketplace_category("金融"), "finance");

        let dir = tempfile::tempdir().unwrap();
        let store = PluginMarketplaceStore::new(dir.path());
        let manifest = json!({
            "name": OFFICIAL_MARKETPLACE_ID,
            "plugins": [
                {
                    "name": "finance",
                    "displayName": "Finance",
                    "category": "finance",
                    "publisherType": "official",
                    "requiresPaidPlan": false
                },
                {
                    "name": "financial-search",
                    "displayName": "Financial Search",
                    "category": "finance",
                    "publisherType": "official",
                    "requiresPaidPlan": true
                },
                {
                    "name": "blender",
                    "displayName": "Blender",
                    "category": "游戏/3D",
                    "publisherType": "official"
                }
            ]
        });
        store
            .save_cached_manifest(OFFICIAL_MARKETPLACE_ID, &manifest)
            .unwrap();

        let overview = store.build_overview(&[], &BTreeMap::new());
        let avail = overview["availablePlugins"].as_array().unwrap();
        assert!(
            avail.iter().any(|p| p["name"] == "finance"),
            "free Finance plugin must remain visible"
        );
        assert!(
            !avail.iter().any(|p| p["name"] == "financial-search"),
            "paid Coding Plan plugin must be filtered out"
        );
        let blender = avail.iter().find(|p| p["name"] == "blender").unwrap();
        assert_eq!(blender["listing"]["category"], "Gaming & 3D");
    }
}
