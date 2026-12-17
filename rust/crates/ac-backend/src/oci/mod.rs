//! P2-07: `OciPuller` (Tier 2A, Design 3.1 / Appendix C.3), pure Rust.
//!
//! Flow: manifest (index -> `linux/arm64/v8`) -> config blob -> layers in order. Every blob is
//! SHA-256 verified while it is hashed in 64 KiB chunks and only then promoted into the
//! digest-addressed cache `blobs/` (resume via `.part` + `Range`). Layers are applied into a staging
//! dir (`layer::apply_layer`) that is renamed to `images/sha256-<config-digest>/` on success, so a
//! failed pull leaves nothing behind. `ENTRYPOINT`/`CMD` are never run; `image-config.json` only
//! records `Env`, `WorkingDir`, `Cmd`, `User`.

mod http;
mod layer;

pub use http::HttpRegistry;
pub use layer::{apply_layer, LayerStats};

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::{BackendError, BackendErrorCode};

#[derive(Debug, Error)]
pub enum OciError {
    #[error("oci io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("registry error: {0}")]
    Registry(String),
    #[error("invalid manifest: {0}")]
    Manifest(String),
    #[error("digest mismatch: expected {expected}, actual {actual}")]
    DigestMismatch { expected: String, actual: String },
    #[error("layer entry escapes the rootfs: {0}")]
    PathTraversal(String),
    #[error("invalid layer: {0}")]
    Layer(String),
}

impl From<OciError> for BackendError {
    fn from(e: OciError) -> Self {
        let message = e.to_string();
        match e {
            OciError::DigestMismatch { .. } | OciError::PathTraversal(_) => {
                BackendError::coded(BackendErrorCode::IntegrityFailed, message)
            }
            OciError::Io(io) => BackendError::Io(io),
            _ => BackendError::Exec(message),
        }
    }
}

/// Registry transport. `fetch_blob` must append `digest`'s bytes from `offset` to `dest`
/// (creating it); an `offset > 0` is a resume request.
#[async_trait]
pub trait OciRegistry: Send + Sync {
    async fn fetch_manifest(&self, repository: &str, reference: &str) -> Result<Vec<u8>, OciError>;
    async fn fetch_blob(
        &self,
        repository: &str,
        digest: &str,
        dest: &Path,
        offset: u64,
    ) -> Result<(), OciError>;
}

/// On-disk layout under `files/linux/`.
#[derive(Debug, Clone)]
pub struct OciLayout {
    root: PathBuf,
}

impl OciLayout {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }
    pub fn images_dir(&self) -> PathBuf {
        self.root.join("images")
    }
    pub fn blobs_dir(&self) -> PathBuf {
        self.root.join("blobs")
    }
    fn staging_dir(&self) -> PathBuf {
        self.root.join("staging")
    }
    fn blob_file_name(digest: &str) -> String {
        digest.replace(':', "-")
    }
    pub fn blob_path(&self, digest: &str) -> PathBuf {
        self.blobs_dir().join(Self::blob_file_name(digest))
    }
    pub fn partial_path(&self, digest: &str) -> PathBuf {
        self.blobs_dir()
            .join(format!("{}.part", Self::blob_file_name(digest)))
    }
    pub fn image_dir(&self, config_digest: &str) -> PathBuf {
        self.images_dir().join(Self::blob_file_name(config_digest))
    }
}

/// `Env`, `WorkingDir`, `Cmd`, `User` of the image (never executed).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageConfig {
    pub env: Vec<String>,
    pub working_dir: String,
    pub cmd: Vec<String>,
    pub user: String,
}

#[derive(Debug, Clone)]
pub struct PulledImage {
    pub config_digest: String,
    pub image_dir: PathBuf,
    pub rootfs_dir: PathBuf,
    pub config: ImageConfig,
}

/// `sha256:<64 lowercase hex>` -> the hex part. Also what keeps digests safe to use as file names.
fn parse_digest(digest: &str) -> Result<&str, OciError> {
    digest
        .strip_prefix("sha256:")
        .filter(|h| {
            h.len() == 64
                && h.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
        .ok_or_else(|| OciError::Manifest(format!("malformed digest '{digest}'")))
}

fn digest_bytes(bytes: &[u8]) -> String {
    format!("sha256:{}", hex::encode(Sha256::digest(bytes)))
}

/// Streaming SHA-256 of a file (64 KiB chunks).
fn digest_file(path: &Path) -> Result<String, OciError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(buf.get(..n).unwrap_or_default());
    }
    Ok(format!("sha256:{}", hex::encode(hasher.finalize())))
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, OciError> + Send + 'static,
) -> Result<T, OciError> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| OciError::Layer(format!("blocking task failed: {e}")))?
}

fn unique_suffix() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!(
        "{}-{nanos}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

struct ManifestDoc {
    config_digest: String,
    layers: Vec<String>,
}

fn parse_manifest(bytes: &[u8]) -> Result<ManifestDoc, OciError> {
    let v: Value = serde_json::from_slice(bytes).map_err(|e| OciError::Manifest(e.to_string()))?;
    let config_digest = v
        .get("config")
        .and_then(|c| c.get("digest"))
        .and_then(Value::as_str)
        .ok_or_else(|| OciError::Manifest("missing config digest".into()))?;
    parse_digest(config_digest)?;
    let mut layers = Vec::new();
    for l in v
        .get("layers")
        .and_then(Value::as_array)
        .ok_or_else(|| OciError::Manifest("missing layers".into()))?
    {
        let d = l
            .get("digest")
            .and_then(Value::as_str)
            .ok_or_else(|| OciError::Manifest("layer without digest".into()))?;
        parse_digest(d)?;
        layers.push(d.to_string());
    }
    Ok(ManifestDoc {
        config_digest: config_digest.to_string(),
        layers,
    })
}

fn parse_config(bytes: &[u8]) -> Result<ImageConfig, OciError> {
    let v: Value = serde_json::from_slice(bytes).map_err(|e| OciError::Manifest(e.to_string()))?;
    let cfg = v.get("config");
    let text = |key: &str| {
        cfg.and_then(|c| c.get(key))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let list = |key: &str| -> Vec<String> {
        cfg.and_then(|c| c.get(key))
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|s| s.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };
    Ok(ImageConfig {
        env: list("Env"),
        working_dir: text("WorkingDir"),
        cmd: list("Cmd"),
        user: text("User"),
    })
}

/// A digest used as the manifest reference pins the exact bytes.
fn verify_if_digest(reference: &str, bytes: &[u8]) -> Result<(), OciError> {
    if reference.starts_with("sha256:") {
        parse_digest(reference)?;
        let actual = digest_bytes(bytes);
        if actual != reference {
            return Err(OciError::DigestMismatch {
                expected: reference.to_string(),
                actual,
            });
        }
    }
    Ok(())
}

fn is_arm64_linux(m: &Value) -> bool {
    let Some(p) = m.get("platform") else {
        return false;
    };
    let field = |k: &str| p.get(k).and_then(Value::as_str);
    field("os") == Some("linux")
        && field("architecture") == Some("arm64")
        && matches!(field("variant"), None | Some("v8"))
}

pub struct OciPuller {
    layout: OciLayout,
    registry: Arc<dyn OciRegistry>,
}

impl OciPuller {
    pub fn new(layout: OciLayout, registry: Arc<dyn OciRegistry>) -> Self {
        Self { layout, registry }
    }

    /// Pulls `repository:reference` (tag or `sha256:` digest) for `linux/arm64/v8`.
    pub async fn pull(&self, repository: &str, reference: &str) -> Result<PulledImage, OciError> {
        let manifest = self.resolve_manifest(repository, reference).await?;
        let doc = parse_manifest(&manifest)?;
        let image_dir = self.layout.image_dir(&doc.config_digest);
        let rootfs_dir = image_dir.join("rootfs");

        if rootfs_dir.is_dir() {
            if let Some(config) = fs::read(image_dir.join("image-config.json"))
                .ok()
                .and_then(|b| serde_json::from_slice::<ImageConfig>(&b).ok())
            {
                return Ok(PulledImage {
                    config_digest: doc.config_digest,
                    image_dir,
                    rootfs_dir,
                    config,
                });
            }
        }

        let staging = self.layout.staging_dir().join(unique_suffix());
        fs::create_dir_all(&staging)?;
        let built = self.build(repository, &staging, &doc, &manifest).await;
        let config = match built.and_then(|config| {
            fs::create_dir_all(self.layout.images_dir())?;
            if image_dir.exists() {
                fs::remove_dir_all(&image_dir)?;
            }
            fs::rename(&staging, &image_dir)?;
            Ok(config)
        }) {
            Ok(config) => config,
            Err(e) => {
                let _ = fs::remove_dir_all(&staging);
                return Err(e);
            }
        };
        Ok(PulledImage {
            config_digest: doc.config_digest,
            image_dir,
            rootfs_dir,
            config,
        })
    }

    async fn resolve_manifest(
        &self,
        repository: &str,
        reference: &str,
    ) -> Result<Vec<u8>, OciError> {
        let bytes = self.registry.fetch_manifest(repository, reference).await?;
        verify_if_digest(reference, &bytes)?;
        let v: Value =
            serde_json::from_slice(&bytes).map_err(|e| OciError::Manifest(e.to_string()))?;
        let Some(list) = v.get("manifests").and_then(Value::as_array) else {
            return Ok(bytes);
        };
        let pick = list
            .iter()
            .find(|m| is_arm64_linux(m))
            .and_then(|m| m.get("digest"))
            .and_then(Value::as_str)
            .ok_or_else(|| OciError::Manifest("index has no linux/arm64/v8 manifest".into()))?;
        parse_digest(pick)?;
        let image = self.registry.fetch_manifest(repository, pick).await?;
        verify_if_digest(pick, &image)?;
        Ok(image)
    }

    async fn build(
        &self,
        repository: &str,
        staging: &Path,
        doc: &ManifestDoc,
        manifest: &[u8],
    ) -> Result<ImageConfig, OciError> {
        let config_blob = self.ensure_blob(repository, &doc.config_digest).await?;
        let config = parse_config(&fs::read(config_blob)?)?;
        let rootfs = staging.join("rootfs");
        fs::create_dir_all(&rootfs)?;
        for digest in &doc.layers {
            let blob = self.ensure_blob(repository, digest).await?;
            let root = rootfs.clone();
            blocking(move || apply_layer(&blob, &root)).await?;
        }
        let json =
            serde_json::to_vec_pretty(&config).map_err(|e| OciError::Layer(e.to_string()))?;
        fs::write(staging.join("image-config.json"), json)?;
        fs::write(staging.join("image-manifest.json"), manifest)?;
        Ok(config)
    }

    /// Returns the cached blob, downloading (and resuming) + verifying it first when absent.
    async fn ensure_blob(&self, repository: &str, digest: &str) -> Result<PathBuf, OciError> {
        parse_digest(digest)?;
        let blob = self.layout.blob_path(digest);
        if blob.is_file() {
            return Ok(blob);
        }
        fs::create_dir_all(self.layout.blobs_dir())?;
        let part = self.layout.partial_path(digest);
        let mut offset = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        loop {
            self.registry
                .fetch_blob(repository, digest, &part, offset)
                .await?;
            let hashed = part.clone();
            let actual = blocking(move || digest_file(&hashed)).await?;
            if actual == digest {
                fs::rename(&part, &blob)?;
                return Ok(blob);
            }
            let _ = fs::remove_file(&part);
            if offset == 0 {
                return Err(OciError::DigestMismatch {
                    expected: digest.to_string(),
                    actual,
                });
            }
            offset = 0; // resumed prefix was bad: retry once from scratch
        }
    }

    /// Deletes cached blobs that no pulled image references. Call when no pull is in flight.
    pub fn gc_blobs(&self) -> Result<usize, OciError> {
        let mut keep = HashSet::new();
        if let Ok(images) = fs::read_dir(self.layout.images_dir()) {
            for image in images.flatten() {
                let Ok(bytes) = fs::read(image.path().join("image-manifest.json")) else {
                    continue;
                };
                if let Ok(doc) = parse_manifest(&bytes) {
                    keep.insert(OciLayout::blob_file_name(&doc.config_digest));
                    keep.extend(doc.layers.iter().map(|d| OciLayout::blob_file_name(d)));
                }
            }
        }
        let Ok(blobs) = fs::read_dir(self.layout.blobs_dir()) else {
            return Ok(0);
        };
        let mut removed = 0;
        for blob in blobs.flatten() {
            let name = blob.file_name().to_string_lossy().into_owned();
            if name.ends_with(".part") || keep.contains(&name) {
                continue;
            }
            fs::remove_file(blob.path())?;
            removed += 1;
        }
        Ok(removed)
    }
}
