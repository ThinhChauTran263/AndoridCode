//! BUG-8: daemon wiring of the journaled P4-01 installer (`AtomicPackInstaller`).
//!
//! `PackInstall` RPC flow: load a signed catalog -> verify every descriptor (manifest signature and
//! the `depends`/size/url signature) -> resolve `depends` (dependency first, cycles rejected) ->
//! check free space for the whole plan BEFORE any download -> download with HTTP Range resume into a
//! `.part` file -> verify SHA-256 before the archive is used (I-7) -> install through the journal.
//!
//! Descriptor = `PackManifestV2` fields plus `download_url`, `size_bytes`, `installed_bytes`,
//! `depends` and `meta_signature_b64`, signed by the same trusted keys over
//! `androidcode-pack-meta-v1\n{name}\n{version}\n{sha256}\n{size}\n{installed}\n{depends,}\n{url}\n`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ac_backend::pack_installer::{
    AtomicPackInstaller, InstallLayout, PackInstallError, PackKeys, PackManifestV2,
};
use ac_protocol::v1::{server_envelope, PackInstallProgress, PackInstallRequest, ServerEnvelope};
use ac_storage::RuntimePackRecord;
use chrono::Utc;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use crate::handlers::error_envelope;
use crate::CoreDaemon;

const VALID_PACKS: &[&str] = &[
    "base",
    "node",
    "python",
    "lsp-web",
    "lsp-py",
    "go",
    "rust",
    "jdk17-gradle",
];
const MAX_CATALOG_BYTES: usize = 4 * 1024 * 1024;
const MAX_DEPENDENCY_DEPTH: usize = 64;
const CHUNK_TIMEOUT: Duration = Duration::from_secs(60);
const PROGRESS_STEP_BYTES: u64 = 256 * 1024;

/// Failure with a stable machine-readable code (`error_message` starts with `CODE:`).
#[derive(Debug, Clone)]
pub struct PackFlowError {
    pub code: &'static str,
    pub message: String,
    pub bytes_total: u64,
}

impl PackFlowError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            bytes_total: 0,
        }
    }

    pub fn render(&self) -> String {
        format!("{}: {}", self.code, self.message)
    }

    fn in_pack(mut self, name: &str, total: u64) -> Self {
        self.message = format!("pack '{name}': {}", self.message);
        self.bytes_total = total;
        self
    }
}

impl std::fmt::Display for PackFlowError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.render())
    }
}

impl std::error::Error for PackFlowError {}

fn io_err(e: std::io::Error) -> PackFlowError {
    PackFlowError::new("IO_ERROR", e.to_string())
}

fn map_install_error(e: &PackInstallError) -> PackFlowError {
    match e {
        PackInstallError::Sha256Mismatch { .. } => {
            PackFlowError::new("SHA256_MISMATCH", e.to_string())
        }
        PackInstallError::Signature => {
            PackFlowError::new("SIGNATURE_INVALID", format!("Ed25519 {e}"))
        }
        PackInstallError::PrefixMismatch { .. } => {
            PackFlowError::new("PREFIX_MISMATCH", e.to_string())
        }
        PackInstallError::SecondaryUser { .. } => {
            PackFlowError::new("SECONDARY_USER", e.to_string())
        }
        PackInstallError::PathTraversal(_) | PackInstallError::UnsupportedEntry(_) => {
            PackFlowError::new("ARCHIVE_REJECTED", e.to_string())
        }
        PackInstallError::SharedFileConflict { .. } => {
            PackFlowError::new("SHARED_FILE_CONFLICT", e.to_string())
        }
        PackInstallError::InvalidKey => PackFlowError::new("TRUST_KEY_INVALID", e.to_string()),
        _ => PackFlowError::new("INSTALL_FAILED", e.to_string()),
    }
}

/// Runs a blocking installer call off the async runtime.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, PackInstallError> + Send + 'static,
) -> Result<T, PackFlowError> {
    match tokio::task::spawn_blocking(f).await {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(e)) => Err(map_install_error(&e)),
        Err(join) => Err(PackFlowError::new(
            "INSTALL_TASK_FAILED",
            format!("pack installer task failed: {join}"),
        )),
    }
}

// ------------------------------------------------------------------ catalog

#[derive(Debug, Clone, Deserialize)]
pub struct PackDescriptor {
    #[serde(flatten)]
    pub manifest: PackManifestV2,
    pub download_url: String,
    pub size_bytes: u64,
    #[serde(default)]
    pub installed_bytes: u64,
    #[serde(default)]
    pub depends: Vec<String>,
    pub meta_signature_b64: String,
}

impl PackDescriptor {
    pub fn meta_payload(&self) -> Vec<u8> {
        format!(
            "androidcode-pack-meta-v1\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n",
            self.manifest.pack_name,
            self.manifest.version,
            self.manifest.sha256.to_ascii_lowercase(),
            self.size_bytes,
            self.installed_bytes,
            self.depends.join(","),
            self.download_url
        )
        .into_bytes()
    }

    fn name(&self) -> &str {
        &self.manifest.pack_name
    }

    fn part_path(&self, packs_dir: &Path) -> PathBuf {
        packs_dir.join(format!(
            "{}-{}.tar.zst.part",
            self.manifest.pack_name, self.manifest.version
        ))
    }

    fn archive_path(&self, packs_dir: &Path) -> PathBuf {
        packs_dir.join(format!(
            "{}-{}.tar.zst",
            self.manifest.pack_name, self.manifest.version
        ))
    }
}

#[derive(Debug, Clone)]
pub struct Catalog {
    pub packs: BTreeMap<String, PackDescriptor>,
    /// True when the source was a bare descriptor rather than `{"packs": [...]}`.
    pub single: bool,
}

pub fn parse_catalog(text: &str) -> Result<Catalog, PackFlowError> {
    let invalid = |e: serde_json::Error| {
        PackFlowError::new("CATALOG_INVALID", format!("invalid pack catalog: {e}"))
    };
    let value: serde_json::Value = serde_json::from_str(text).map_err(invalid)?;
    let list = value.get("packs").and_then(|v| v.as_array()).cloned();
    let (items, single) = match list {
        Some(items) => (items, false),
        None => (vec![value], true),
    };
    let mut packs = BTreeMap::new();
    for item in items {
        let desc: PackDescriptor = serde_json::from_value(item).map_err(invalid)?;
        let name = desc.manifest.pack_name.clone();
        if packs.insert(name.clone(), desc).is_some() {
            return Err(PackFlowError::new(
                "CATALOG_INVALID",
                format!("duplicate pack '{name}' in catalog"),
            ));
        }
    }
    Ok(Catalog { packs, single })
}

fn safe_token(s: &str, extra: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
}

/// Signature checks that gate everything else: names are path-safe, the manifest signature and the
/// `depends`/size/url signature both verify against the current or next trusted key.
fn verify_descriptor(d: &PackDescriptor, keys: &PackKeys) -> Result<(), PackFlowError> {
    if !safe_token(&d.manifest.pack_name, "._-") || !safe_token(&d.manifest.version, "._-+") {
        return Err(PackFlowError::new(
            "CATALOG_INVALID",
            "pack name or version contains unsupported characters",
        ));
    }
    if keys
        .verify(&d.manifest.signing_payload(), &d.manifest.signature_b64)
        .is_err()
    {
        return Err(PackFlowError::new(
            "SIGNATURE_INVALID",
            format!(
                "Ed25519 pack signature does not verify for '{}' -- rejecting tampered pack",
                d.name()
            ),
        ));
    }
    if keys
        .verify(&d.meta_payload(), &d.meta_signature_b64)
        .is_err()
    {
        return Err(PackFlowError::new(
            "META_SIGNATURE_INVALID",
            format!(
                "Ed25519 descriptor signature (depends/size/url) does not verify for '{}'",
                d.name()
            ),
        ));
    }
    Ok(())
}

fn visit(
    cat: &Catalog,
    keys: &PackKeys,
    name: &str,
    stack: &mut Vec<String>,
    done: &mut BTreeSet<String>,
    out: &mut Vec<PackDescriptor>,
) -> Result<(), PackFlowError> {
    if done.contains(name) {
        return Ok(());
    }
    if let Some(pos) = stack.iter().position(|s| s == name) {
        let mut path: Vec<&str> = stack[pos..].iter().map(String::as_str).collect();
        path.push(name);
        return Err(PackFlowError::new(
            "DEPENDENCY_CYCLE",
            format!("dependency cycle: {}", path.join(" -> ")),
        ));
    }
    if stack.len() >= MAX_DEPENDENCY_DEPTH {
        return Err(PackFlowError::new(
            "DEPENDENCY_CYCLE",
            "dependency chain is too deep",
        ));
    }
    let Some(d) = cat.packs.get(name) else {
        let parent = stack.last().map(String::as_str).unwrap_or("<root>");
        return Err(PackFlowError::new(
            "MISSING_DEPENDENCY",
            format!("pack '{parent}' depends on '{name}' which is not in the catalog"),
        ));
    };
    verify_descriptor(d, keys)?;
    stack.push(name.to_string());
    for dep in &d.depends {
        visit(cat, keys, dep, stack, done, out)?;
    }
    stack.pop();
    done.insert(name.to_string());
    out.push(d.clone());
    Ok(())
}

/// Install order for `requested`: every dependency before its dependent, requested pack last.
pub fn resolve_plan(
    cat: &Catalog,
    keys: &PackKeys,
    requested: &str,
) -> Result<Vec<PackDescriptor>, PackFlowError> {
    if !cat.packs.contains_key(requested) {
        if cat.single {
            if let Some(declared) = cat.packs.keys().next() {
                return Err(PackFlowError::new(
                    "PACK_MISMATCH",
                    format!(
                        "pack manifest mismatch: requested '{requested}' but manifest declares '{declared}'"
                    ),
                ));
            }
        }
        return Err(PackFlowError::new(
            "PACK_NOT_FOUND",
            format!("pack '{requested}' is not in the catalog"),
        ));
    }
    let mut out = Vec::new();
    visit(
        cat,
        keys,
        requested,
        &mut Vec::new(),
        &mut BTreeSet::new(),
        &mut out,
    )?;
    Ok(out)
}

// ------------------------------------------------------------------ free space

#[cfg(unix)]
pub fn available_space(path: &Path) -> std::io::Result<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::new(ErrorKind::InvalidInput, "path contains NUL"))?;
    // SAFETY: `statvfs` is plain-old-data and fully written by a successful libc call.
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `c` is a valid NUL-terminated path and `st` is a valid out-pointer.
    let rc = unsafe { libc::statvfs(c.as_ptr(), &mut st) };
    if rc != 0 {
        return Err(std::io::Error::last_os_error());
    }
    let bytes = u128::from(st.f_bavail).saturating_mul(u128::from(st.f_frsize));
    Ok(u64::try_from(bytes).unwrap_or(u64::MAX))
}

#[cfg(windows)]
pub fn available_space(path: &Path) -> std::io::Result<u64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            directory: *const u16,
            free_to_caller: *mut u64,
            total: *mut u64,
            total_free: *mut u64,
        ) -> i32;
    }
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
    // SAFETY: `wide` is NUL-terminated and the three out-pointers are valid for the call.
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, &mut total, &mut free) };
    if ok == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(avail)
}

#[cfg(not(any(unix, windows)))]
pub fn available_space(_path: &Path) -> std::io::Result<u64> {
    Err(std::io::Error::new(
        ErrorKind::Unsupported,
        "free space query is not supported on this platform",
    ))
}

/// Fails closed: an unreadable free-space figure rejects the install like a full disk.
fn ensure_space(dirs: &[&Path], required: u64) -> Result<(), PackFlowError> {
    for dir in dirs {
        let free = available_space(dir).map_err(|e| {
            PackFlowError::new(
                "INSUFFICIENT_STORAGE",
                format!("cannot determine free space of {}: {e}", dir.display()),
            )
        })?;
        if free < required {
            return Err(PackFlowError::new(
                "INSUFFICIENT_STORAGE",
                format!("need {required} bytes free but only {free} bytes are available"),
            ));
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ download (Range / resume)

fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(30))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

fn is_http(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

async fn load_text(client: &reqwest::Client, src: &str) -> Result<String, PackFlowError> {
    let unavailable = |e: String| PackFlowError::new("CATALOG_UNAVAILABLE", e);
    if is_http(src) {
        let resp = client
            .get(src)
            .timeout(Duration::from_secs(60))
            .send()
            .await
            .map_err(|e| unavailable(format!("manifest download error: {e}")))?;
        if !resp.status().is_success() {
            return Err(unavailable(format!("manifest HTTP {}", resp.status())));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| unavailable(format!("manifest body read error: {e}")))?;
        if bytes.len() > MAX_CATALOG_BYTES {
            return Err(unavailable("manifest is too large".into()));
        }
        return String::from_utf8(bytes.to_vec())
            .map_err(|_| unavailable("manifest is not valid UTF-8".into()));
    }
    let path = src.strip_prefix("file://").unwrap_or(src);
    tokio::fs::read_to_string(path)
        .await
        .map_err(|e| unavailable(format!("read manifest failed: {e}")))
}

fn parse_content_range_start(v: &str) -> Option<u64> {
    v.trim()
        .strip_prefix("bytes ")?
        .split('-')
        .next()?
        .parse()
        .ok()
}

async fn file_len(path: &Path) -> Result<u64, PackFlowError> {
    match tokio::fs::metadata(path).await {
        Ok(m) => Ok(m.len()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(0),
        Err(e) => Err(io_err(e)),
    }
}

async fn remove_quiet(path: &Path) {
    let _ = tokio::fs::remove_file(path).await;
}

/// Brings `part` to exactly `d.size_bytes` bytes: resumes from an existing partial file with a
/// `Range` request, restarts when the server ignores Range, and keeps the partial file when the
/// connection drops so the next attempt can continue.
async fn fetch_archive(
    client: &reqwest::Client,
    d: &PackDescriptor,
    part: &Path,
    progress: &(dyn Fn(u64, u64) + Send + Sync),
) -> Result<(), PackFlowError> {
    let total = d.size_bytes;
    let mut have = file_len(part).await?;
    if have > total {
        remove_quiet(part).await;
        have = 0;
    }
    if have < total {
        if is_http(&d.download_url) {
            http_fetch(client, &d.download_url, part, have, total, progress).await?;
        } else {
            let src = d
                .download_url
                .strip_prefix("file://")
                .unwrap_or(&d.download_url);
            tokio::fs::copy(src, part).await.map_err(|e| {
                PackFlowError::new(
                    "DOWNLOAD_FAILED",
                    format!("stage local pack archive failed: {e}"),
                )
            })?;
        }
    }
    let len = file_len(part).await?;
    if len > total {
        remove_quiet(part).await;
        return Err(PackFlowError::new(
            "DOWNLOAD_SIZE_MISMATCH",
            format!("downloaded {len} bytes but the signed size is {total}"),
        ));
    }
    if len < total {
        return Err(PackFlowError::new(
            "DOWNLOAD_INTERRUPTED",
            format!("downloaded {len} of {total} bytes; retry to resume"),
        ));
    }
    progress(total, total);
    Ok(())
}

async fn http_fetch(
    client: &reqwest::Client,
    url: &str,
    part: &Path,
    have: u64,
    total: u64,
    progress: &(dyn Fn(u64, u64) + Send + Sync),
) -> Result<(), PackFlowError> {
    let failed = |e: String| PackFlowError::new("DOWNLOAD_FAILED", e);
    let mut req = client.get(url);
    if have > 0 {
        req = req.header(reqwest::header::RANGE, format!("bytes={have}-"));
    }
    let mut resp = req
        .send()
        .await
        .map_err(|e| failed(format!("archive download error: {e}")))?;
    let status = resp.status();
    let mut file;
    let mut done;
    if status == reqwest::StatusCode::PARTIAL_CONTENT && have > 0 {
        let start = resp
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_range_start);
        if start != Some(have) {
            remove_quiet(part).await;
            return Err(failed(
                "server answered with an unexpected Content-Range".into(),
            ));
        }
        file = tokio::fs::OpenOptions::new()
            .append(true)
            .open(part)
            .await
            .map_err(io_err)?;
        done = have;
    } else if status == reqwest::StatusCode::OK {
        file = tokio::fs::File::create(part).await.map_err(io_err)?;
        done = 0;
    } else if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
        remove_quiet(part).await;
        return Err(PackFlowError::new(
            "DOWNLOAD_RESTART",
            "server rejected the resume range; partial file discarded, retry",
        ));
    } else {
        return Err(failed(format!("archive HTTP {status}")));
    }
    let mut reported = done;
    loop {
        match tokio::time::timeout(CHUNK_TIMEOUT, resp.chunk()).await {
            Err(_) => {
                let _ = file.flush().await;
                return Err(PackFlowError::new(
                    "DOWNLOAD_INTERRUPTED",
                    format!("download stalled after {done} of {total} bytes; retry to resume"),
                ));
            }
            Ok(Err(e)) => {
                let _ = file.flush().await;
                let _ = file.sync_all().await;
                return Err(PackFlowError::new(
                    "DOWNLOAD_INTERRUPTED",
                    format!("connection lost after {done} of {total} bytes: {e}"),
                ));
            }
            Ok(Ok(None)) => break,
            Ok(Ok(Some(chunk))) => {
                done = done.saturating_add(chunk.len() as u64);
                if done > total {
                    drop(file);
                    remove_quiet(part).await;
                    return Err(PackFlowError::new(
                        "DOWNLOAD_SIZE_MISMATCH",
                        format!("server sent more than the signed size of {total} bytes"),
                    ));
                }
                file.write_all(&chunk).await.map_err(io_err)?;
                if done - reported >= PROGRESS_STEP_BYTES {
                    reported = done;
                    progress(done, total);
                }
            }
        }
    }
    file.flush().await.map_err(io_err)?;
    file.sync_all().await.map_err(io_err)?;
    Ok(())
}

async fn sha256_file(path: &Path) -> Result<String, PackFlowError> {
    let p = path.to_path_buf();
    let res = tokio::task::spawn_blocking(move || -> std::io::Result<String> {
        let mut f = File::open(p)?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        Ok(hex::encode(hasher.finalize()))
    })
    .await;
    match res {
        Ok(Ok(s)) => Ok(s),
        Ok(Err(e)) => Err(io_err(e)),
        Err(join) => Err(PackFlowError::new(
            "INSTALL_TASK_FAILED",
            format!("hash task failed: {join}"),
        )),
    }
}

// ------------------------------------------------------------------ RPC entry point

#[cfg(debug_assertions)]
fn read_key_hex(env_name: &str, file: PathBuf) -> Option<String> {
    std::env::var(env_name)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::fs::read_to_string(file).ok())
}

fn decode_key(hex_str: &str) -> Option<[u8; 32]> {
    hex::decode(hex_str.trim()).ok()?.try_into().ok()
}

/// Pure trust-anchor selection (P4-02). No override => the embedded production `current` + `next`
/// keys. An override (debug builds only, see `resolve_pack_keys`) replaces both slots; a `next`
/// override without a `current` one is rejected rather than silently mixed with production keys.
#[cfg_attr(not(debug_assertions), allow(dead_code))]
fn select_pack_keys(
    current_hex: Option<&str>,
    next_hex: Option<&str>,
) -> Result<PackKeys, PackFlowError> {
    let invalid = || PackFlowError::new("TRUST_KEY_INVALID", "pack verifying key is not valid");
    let Some(current_hex) = current_hex else {
        if next_hex.is_some() {
            return Err(invalid());
        }
        return PackKeys::production().map_err(|e| map_install_error(&e));
    };
    let current = decode_key(current_hex).ok_or_else(invalid)?;
    let next = match next_hex {
        Some(h) => Some(decode_key(h).ok_or_else(invalid)?),
        None => None,
    };
    PackKeys::new(current, next).map_err(|e| map_install_error(&e))
}

impl CoreDaemon {
    /// Trusted keys. Release builds always use the embedded production keys (`pack-current` +
    /// `pack-next`). Debug/test builds may override them with `pack-pubkey.hex` /
    /// `pack-pubkey-next.hex` (or the matching env vars) so tests inject throw-away keys; that
    /// override path is compiled out of release builds and never weakens the production path.
    fn resolve_pack_keys(&self) -> Result<PackKeys, PackFlowError> {
        if let Some(pinned) = self.pack_verifying_pubkey.read().ok().and_then(|g| *g) {
            return PackKeys::new(pinned, None).map_err(|e| map_install_error(&e));
        }
        #[cfg(debug_assertions)]
        {
            let current_hex = read_key_hex(
                "ANDROIDCODE_PACK_PUBKEY_HEX",
                self.paths.files_dir.join("pack-pubkey.hex"),
            );
            let next_hex = read_key_hex(
                "ANDROIDCODE_PACK_PUBKEY_NEXT_HEX",
                self.paths.files_dir.join("pack-pubkey-next.hex"),
            );
            select_pack_keys(current_hex.as_deref(), next_hex.as_deref())
        }
        #[cfg(not(debug_assertions))]
        {
            PackKeys::production().map_err(|e| map_install_error(&e))
        }
    }

    /// Packs are built for `/data/data/<app_id>/files/usr`; only Android user 0 may install.
    fn pack_install_layout(&self) -> InstallLayout {
        let android_user_id = std::env::var("ANDROIDCODE_ANDROID_USER_ID")
            .ok()
            .and_then(|v| v.trim().parse::<u32>().ok())
            .unwrap_or(0);
        InstallLayout {
            prefix_dir: self.paths.prefix_dir(),
            state_dir: self.paths.files_dir.join("pack-state"),
            expected_prefix: format!("/data/data/{}/files/usr", self.paths.app_id),
            android_user_id,
        }
    }

    fn pack_failed(&self, req_id: u64, pack: &str, err: &PackFlowError) -> ServerEnvelope {
        let mut env = self.emit_pack_progress(PackInstallProgress {
            pack_name: pack.to_string(),
            stage: "failed".into(),
            bytes_done: 0,
            bytes_total: err.bytes_total,
            error_message: err.render(),
        });
        env.request_id = req_id;
        env
    }

    fn pack_stage(&self, pack: &str, stage: &str, done: u64, total: u64) -> ServerEnvelope {
        self.emit_pack_progress(PackInstallProgress {
            pack_name: pack.to_string(),
            stage: stage.into(),
            bytes_done: done,
            bytes_total: total,
            error_message: String::new(),
        })
    }

    pub(crate) async fn handle_pack_install(
        &self,
        req_id: u64,
        req: PackInstallRequest,
    ) -> ServerEnvelope {
        if !VALID_PACKS.contains(&req.pack_name.as_str()) {
            return error_envelope(
                req_id,
                "INVALID_ARGUMENT",
                format!("unsupported runtime pack '{}'", req.pack_name),
                false,
            );
        }
        let manifest_src = req.manifest_url_override.trim().to_string();
        if !self.resource_guard.snapshot().network_available && manifest_src.is_empty() {
            let err = PackFlowError::new(
                "NETWORK_OFFLINE",
                "cannot download runtime pack while offline",
            );
            return self.pack_failed(req_id, &req.pack_name, &err);
        }
        if manifest_src.is_empty() {
            let mut env = self.emit_pack_progress(PackInstallProgress {
                pack_name: req.pack_name,
                stage: "verifying".into(),
                bytes_done: 0,
                bytes_total: 0,
                error_message:
                    "Configure signed pack manifest URL or provide local signed manifest path."
                        .into(),
            });
            env.request_id = req_id;
            return env;
        }

        let _serialized = self.pack_install_lock.lock().await;
        match self.run_pack_install(req_id, &req, &manifest_src).await {
            Ok(env) => env,
            Err(err) => self.pack_failed(req_id, &req.pack_name, &err),
        }
    }

    async fn run_pack_install(
        &self,
        req_id: u64,
        req: &PackInstallRequest,
        manifest_src: &str,
    ) -> Result<ServerEnvelope, PackFlowError> {
        let keys = self.resolve_pack_keys()?;
        let client = http_client();
        let catalog = parse_catalog(&load_text(&client, manifest_src).await?)?;
        let plan = resolve_plan(&catalog, &keys, &req.pack_name)?;

        let installer = Arc::new(
            AtomicPackInstaller::new(keys, self.pack_install_layout())
                .map_err(|e| map_install_error(&e))?,
        );
        let recover = Arc::clone(&installer);
        blocking(move || recover.recover()).await?;

        // Dependencies already installed at the signed version are skipped; the requested pack is
        // always (re)installed.
        let mut todo = Vec::new();
        for (idx, d) in plan.iter().enumerate() {
            let is_target = idx + 1 == plan.len();
            let current = installer
                .installed_version(d.name())
                .map_err(|e| map_install_error(&e))?;
            if !is_target && current.as_deref() == Some(d.manifest.version.as_str()) {
                continue;
            }
            todo.push(d.clone());
        }

        let packs_dir = self.paths.cache_dir.join("packs");
        tokio::fs::create_dir_all(&packs_dir)
            .await
            .map_err(io_err)?;

        // Whole-plan free space check BEFORE the first byte is downloaded. Cache and install roots
        // usually share one volume, so each must hold archives plus extracted files.
        let mut required: u64 = 0;
        for d in &todo {
            let kept = file_len(&d.part_path(&packs_dir)).await?.min(d.size_bytes);
            required = required
                .saturating_add(d.size_bytes.saturating_sub(kept))
                .saturating_add(d.installed_bytes);
        }
        ensure_space(
            &[packs_dir.as_path(), self.paths.files_dir.as_path()],
            required,
        )
        .map_err(|mut e| {
            e.bytes_total = required;
            e
        })?;

        let mut last: Option<ServerEnvelope> = None;
        for d in todo {
            let name = d.name().to_string();
            let total = d.size_bytes;
            let part = d.part_path(&packs_dir);
            let archive = d.archive_path(&packs_dir);
            self.pack_stage(&name, "downloading", 0, total);

            let tx = self.broadcast_tx.clone();
            let progress_name = name.clone();
            let progress = move |done: u64, total: u64| {
                let _ = tx.send(ServerEnvelope {
                    request_id: 0,
                    payload: Some(server_envelope::Payload::PackInstallProgress(
                        PackInstallProgress {
                            pack_name: progress_name.clone(),
                            stage: "downloading".into(),
                            bytes_done: done,
                            bytes_total: total,
                            error_message: String::new(),
                        },
                    )),
                });
            };
            fetch_archive(&client, &d, &part, &progress)
                .await
                .map_err(|e| e.in_pack(&name, total))?;

            self.pack_stage(&name, "verifying", total, total);
            let actual = sha256_file(&part).await?;
            if !actual.eq_ignore_ascii_case(&d.manifest.sha256) {
                remove_quiet(&part).await;
                return Err(PackFlowError::new(
                    "SHA256_MISMATCH",
                    format!(
                        "expected {}, actual {actual}",
                        d.manifest.sha256.to_ascii_lowercase()
                    ),
                )
                .in_pack(&name, total));
            }
            tokio::fs::rename(&part, &archive).await.map_err(io_err)?;

            let inst = Arc::clone(&installer);
            let manifest = d.manifest.clone();
            let archive_for_install = archive.clone();
            let result = blocking(move || inst.install(&manifest, &archive_for_install)).await;
            remove_quiet(&archive).await;
            result.map_err(|e| e.in_pack(&name, total))?;

            self.storage
                .upsert_runtime_pack(&RuntimePackRecord {
                    pack_name: name.clone(),
                    version: d.manifest.version.clone(),
                    abi: d.manifest.abi.clone(),
                    sha256: d.manifest.sha256.to_ascii_lowercase(),
                    signature_verified: true,
                    install_state: "installed".into(),
                    installed_bytes: d.installed_bytes,
                    updated_at_ms: Utc::now().timestamp_millis(),
                })
                .map_err(|e| {
                    PackFlowError::new("STORAGE_ERROR", e.to_string()).in_pack(&name, total)
                })?;

            let mut env = self.pack_stage(&name, "installed", d.installed_bytes, d.installed_bytes);
            env.request_id = req_id;
            last = Some(env);
        }
        last.ok_or_else(|| PackFlowError::new("INSTALL_FAILED", "empty install plan"))
    }
}

#[cfg(test)]
mod p4_02_key_selection_tests {
    use super::select_pack_keys;
    use ac_backend::pack_installer::PackKeys;

    const TEST_HEX: &str = "8a88e3dd7409f195fd52db2d3cba5d72ca6709bf1d94121bf3748801b40f6f5c";

    #[test]
    fn no_override_selects_embedded_production_keys() {
        let production = PackKeys::production();
        let selected = select_pack_keys(None, None);
        assert!(production.is_ok() && selected.is_ok());
        if let (Ok(p), Ok(s)) = (production, selected) {
            assert_eq!(p.current_key_bytes(), s.current_key_bytes());
            assert_eq!(p.next_key_bytes(), s.next_key_bytes());
            assert!(s.next_key_bytes().is_some());
        }
    }

    #[test]
    fn explicit_override_replaces_both_production_slots() {
        let selected = select_pack_keys(Some(TEST_HEX), None);
        let production = PackKeys::production();
        assert!(selected.is_ok() && production.is_ok());
        if let (Ok(s), Ok(p)) = (selected, production) {
            assert_ne!(s.current_key_bytes(), p.current_key_bytes());
            assert_eq!(s.next_key_bytes(), None);
        }
    }

    #[test]
    fn next_override_without_current_or_bad_hex_is_rejected() {
        assert!(select_pack_keys(None, Some(TEST_HEX)).is_err());
        assert!(select_pack_keys(Some("zz"), None).is_err());
        assert!(select_pack_keys(Some(TEST_HEX), Some("00")).is_err());
    }
}
