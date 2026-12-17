mod extract;
mod installer;
mod keys;
mod store;
mod types;

pub use installer::AtomicPackInstaller;
pub use keys::PackKeys;
pub use types::{
    InstallHooks, InstallLayout, InstallReport, JournalPhase, KeySlot, NoHooks, PackInstallError,
    PackManifestV2, RecoveryOutcome,
};

use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use base64::Engine;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::BackendError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackManifest {
    pub pack_name: String,
    pub version: String,
    pub abi: String,
    pub sha256: String,
    pub ed25519_signature_b64: String,
    pub download_url: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct PackInstallOutcome {
    pub pack_name: String,
    pub version: String,
    pub sha256: String,
    pub installed_bytes: u64,
    pub files_extracted: usize,
}

pub struct PackInstaller {
    verifying_key: VerifyingKey,
    prefix_dir: PathBuf,
    staging_root: PathBuf,
}

impl PackInstaller {
    pub fn new(
        public_key_bytes: [u8; 32],
        prefix_dir: PathBuf,
        staging_root: PathBuf,
    ) -> Result<Self, BackendError> {
        let verifying_key = VerifyingKey::from_bytes(&public_key_bytes)
            .map_err(|e| BackendError::PackVerification(format!("invalid public key: {e}")))?;
        Ok(Self {
            verifying_key,
            prefix_dir,
            staging_root,
        })
    }

    pub fn canonical_signing_payload(manifest: &PackManifest) -> Vec<u8> {
        format!(
            "androidcode-pack-v1\n{}\n{}\n{}\n{}\n",
            manifest.pack_name,
            manifest.version,
            manifest.abi,
            manifest.sha256.to_ascii_lowercase()
        )
        .into_bytes()
    }

    pub fn verify_manifest_and_archive(
        &self,
        manifest: &PackManifest,
        archive_path: &Path,
    ) -> Result<String, BackendError> {
        let sig_bytes = base64::engine::general_purpose::STANDARD
            .decode(manifest.ed25519_signature_b64.trim())
            .map_err(|e| {
                BackendError::PackVerification(format!("invalid base64 signature: {e}"))
            })?;
        let signature = Signature::from_slice(&sig_bytes).map_err(|e| {
            BackendError::PackVerification(format!("invalid ed25519 signature: {e}"))
        })?;

        let signing_payload = Self::canonical_signing_payload(manifest);
        self.verifying_key
            .verify(&signing_payload, &signature)
            .map_err(|_| {
                BackendError::PackVerification(
                    "Ed25519 signature verification failed -- rejecting tampered pack".to_string(),
                )
            })?;

        let mut file = File::open(archive_path)?;
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        let actual_sha = hex::encode(hasher.finalize());
        if !actual_sha.eq_ignore_ascii_case(&manifest.sha256) {
            return Err(BackendError::PackVerification(format!(
                "SHA-256 mismatch: expected {}, got {}",
                manifest.sha256, actual_sha
            )));
        }

        Ok(actual_sha)
    }

    /// Atomically verifies and extracts a `.tar.zst` runtime pack into `$PREFIX`.
    /// On ANY error, deletes temporary staging files and leaves existing `$PREFIX` untouched.
    pub fn install_from_archive(
        &self,
        manifest: &PackManifest,
        archive_path: &Path,
    ) -> Result<PackInstallOutcome, BackendError> {
        let verified_sha = match self.verify_manifest_and_archive(manifest, archive_path) {
            Ok(sha) => sha,
            Err(e) => {
                let _ = std::fs::remove_file(archive_path);
                return Err(e);
            }
        };

        let stage_dir = self.staging_root.join(format!(
            "{}-{}.staging",
            manifest.pack_name, manifest.version
        ));
        if stage_dir.exists() {
            std::fs::remove_dir_all(&stage_dir)?;
        }
        std::fs::create_dir_all(&stage_dir)?;

        let extract_result = Self::extract_zstd_tar_safely(archive_path, &stage_dir);
        let (files_extracted, installed_bytes) = match extract_result {
            Ok(stats) => stats,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&stage_dir);
                return Err(e);
            }
        };

        // Apply SYMLINKS.txt if present inside staging
        let symlinks_file = stage_dir.join("SYMLINKS.txt");
        if symlinks_file.exists() {
            if let Err(e) = Self::apply_symlinks_manifest(&stage_dir, &symlinks_file) {
                let _ = std::fs::remove_dir_all(&stage_dir);
                return Err(e);
            }
            let _ = std::fs::remove_file(&symlinks_file);
        }

        // Promote staged tree into prefix_dir
        std::fs::create_dir_all(&self.prefix_dir)?;
        if let Err(e) = Self::merge_tree(&stage_dir, &self.prefix_dir) {
            let _ = std::fs::remove_dir_all(&stage_dir);
            return Err(e);
        }
        let _ = std::fs::remove_dir_all(&stage_dir);

        Ok(PackInstallOutcome {
            pack_name: manifest.pack_name.clone(),
            version: manifest.version.clone(),
            sha256: verified_sha,
            installed_bytes,
            files_extracted,
        })
    }

    fn validate_relative_path(path: &Path) -> Result<(), BackendError> {
        for comp in path.components() {
            match comp {
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return Err(BackendError::PackVerification(format!(
                        "tar slip path traversal rejected: {}",
                        path.display()
                    )));
                }
                Component::CurDir | Component::Normal(_) => {}
            }
        }
        Ok(())
    }

    fn extract_zstd_tar_safely(
        archive_path: &Path,
        dest: &Path,
    ) -> Result<(usize, u64), BackendError> {
        let file = File::open(archive_path)?;
        let decoder = zstd::stream::read::Decoder::new(file)?;
        let mut archive = tar::Archive::new(decoder);

        let mut count = 0usize;
        let mut total_bytes = 0u64;

        for entry_res in archive.entries()? {
            let mut entry = entry_res?;
            let rel_path = entry.path()?.into_owned();
            Self::validate_relative_path(&rel_path)?;
            let out_path = dest.join(&rel_path);
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let size = entry.size();
            entry.unpack(&out_path)?;
            count += 1;
            total_bytes = total_bytes.saturating_add(size);
        }

        Ok((count, total_bytes))
    }

    fn apply_symlinks_manifest(stage_dir: &Path, symlinks_file: &Path) -> Result<(), BackendError> {
        let content = std::fs::read_to_string(symlinks_file)?;
        for raw_line in content.lines() {
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some((target, link_rel)) = line.split_once('←') {
                let link_rel_path = Path::new(link_rel);
                Self::validate_relative_path(link_rel_path)?;
                let link_abs = stage_dir.join(link_rel_path);
                if let Some(parent) = link_abs.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                if link_abs.exists() {
                    let _ = std::fs::remove_file(&link_abs);
                }
                #[cfg(unix)]
                {
                    std::os::unix::fs::symlink(target, &link_abs)?;
                }
                #[cfg(not(unix))]
                {
                    let _ = target;
                }
            }
        }
        Ok(())
    }

    fn merge_tree(src: &Path, dst: &Path) -> Result<(), BackendError> {
        for entry in std::fs::read_dir(src)? {
            let entry = entry?;
            let src_path = entry.path();
            let dst_path = dst.join(entry.file_name());
            let meta = std::fs::symlink_metadata(&src_path)?;
            if meta.is_dir() {
                std::fs::create_dir_all(&dst_path)?;
                Self::merge_tree(&src_path, &dst_path)?;
            } else {
                if dst_path.exists() || std::fs::symlink_metadata(&dst_path).is_ok() {
                    let _ = std::fs::remove_file(&dst_path);
                }
                if std::fs::rename(&src_path, &dst_path).is_err() {
                    std::fs::copy(&src_path, &dst_path)?;
                    let _ = std::fs::remove_file(&src_path);
                }
            }
        }
        Ok(())
    }
}
