//! Shared fixtures for P4-01 pack_installer tests. Keys are generated at
//! runtime from a fresh seed; no private key material is stored in the repo.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use ac_backend::pack_installer::{
    AtomicPackInstaller, InstallHooks, InstallLayout, JournalPhase, PackInstallError, PackKeys,
    PackManifestV2,
};
use base64::Engine;
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

pub const PREFIX: &str = "/data/data/dev.androidcode.app.sideload/files/usr";

pub fn must<T, E: std::fmt::Debug>(r: Result<T, E>, ctx: &str) -> T {
    match r {
        Ok(v) => v,
        Err(e) => panic!("{ctx}: {e:?}"),
    }
}

pub fn runtime_seed(tag: &str) -> [u8; 32] {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let local = 0u8;
    let mut h = Sha256::new();
    h.update(tag.as_bytes());
    h.update(n.to_le_bytes());
    h.update(nanos.to_le_bytes());
    h.update(std::process::id().to_le_bytes());
    h.update(format!("{:p}", &local).as_bytes());
    h.finalize().into()
}

pub fn keypair(tag: &str) -> SigningKey {
    SigningKey::from_bytes(&runtime_seed(tag))
}

/// Builds a `.tar.zst` with raw header names so traversal entries can be forged.
pub fn build_archive(path: &Path, entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut tar_bytes = Vec::new();
    {
        let mut b = tar::Builder::new(&mut tar_bytes);
        for (name, data) in entries {
            let mut header = tar::Header::new_gnu();
            {
                let raw = &mut header.as_old_mut().name;
                let nb = name.as_bytes();
                assert!(nb.len() < raw.len(), "fixture name too long");
                raw[..nb.len()].copy_from_slice(nb);
            }
            header.set_size(data.len() as u64);
            header.set_mode(0o755);
            header.set_entry_type(tar::EntryType::Regular);
            header.set_cksum();
            must(b.append(&header, *data), "tar append");
        }
        must(b.finish(), "tar finish");
    }
    let compressed = must(zstd::stream::encode_all(&tar_bytes[..], 3), "zstd");
    must(std::fs::write(path, &compressed), "write archive");
    compressed
}

pub fn sign_manifest(key: &SigningKey, mut m: PackManifestV2) -> PackManifestV2 {
    let sig = key.sign(&m.signing_payload());
    m.signature_b64 = base64::engine::general_purpose::STANDARD.encode(sig.to_bytes());
    m
}

pub fn manifest_for(name: &str, version: &str, prefix: &str, archive: &[u8]) -> PackManifestV2 {
    PackManifestV2 {
        pack_name: name.into(),
        version: version.into(),
        abi: "arm64-v8a".into(),
        prefix: prefix.into(),
        sha256: hex::encode(Sha256::digest(archive)),
        signature_b64: String::new(),
    }
}

/// Recursively snapshots a directory as `relative/path -> bytes`.
pub fn snapshot(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, cur: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let Ok(rd) = std::fs::read_dir(cur) else {
            return;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                let rel = must(p.strip_prefix(root), "strip")
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, must(std::fs::read(&p), "read snapshot"));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

pub struct CrashAfter(pub JournalPhase);

impl InstallHooks for CrashAfter {
    fn after_phase(&self, phase: JournalPhase) -> Result<(), PackInstallError> {
        if phase == self.0 {
            Err(PackInstallError::Interrupted(phase))
        } else {
            Ok(())
        }
    }
}

pub struct Env {
    pub tmp: TempDir,
    pub current: SigningKey,
    pub next: SigningKey,
}

impl Env {
    pub fn new() -> Self {
        Self {
            tmp: must(tempfile::tempdir(), "tempdir"),
            current: keypair("current"),
            next: keypair("next"),
        }
    }

    pub fn prefix(&self) -> PathBuf {
        self.tmp.path().join("usr")
    }

    pub fn state(&self) -> PathBuf {
        self.tmp.path().join("pack-state")
    }

    pub fn keys(&self) -> PackKeys {
        let next = self.next.verifying_key().to_bytes();
        must(
            PackKeys::new(self.current.verifying_key().to_bytes(), Some(next)),
            "keys",
        )
    }

    pub fn layout(&self, user_id: u32) -> InstallLayout {
        InstallLayout {
            prefix_dir: self.prefix(),
            state_dir: self.state(),
            expected_prefix: PREFIX.into(),
            android_user_id: user_id,
        }
    }

    pub fn installer(&self) -> AtomicPackInstaller {
        must(
            AtomicPackInstaller::new(self.keys(), self.layout(0)),
            "installer",
        )
    }

    /// Writes a pack archive signed by `key` and returns its path + manifest.
    pub fn pack(
        &self,
        key: &SigningKey,
        name: &str,
        version: &str,
        entries: &[(&str, &[u8])],
    ) -> (PathBuf, PackManifestV2) {
        let path = self.tmp.path().join(format!("{name}-{version}.tar.zst"));
        let bytes = build_archive(&path, entries);
        (
            path,
            sign_manifest(key, manifest_for(name, version, PREFIX, &bytes)),
        )
    }
}
