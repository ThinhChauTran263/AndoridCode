//! Shared builder for the signed pack descriptor wire format that `PackInstall` consumes (BUG-8).
//!
//! The legacy daemon tests used the old flat `PackManifest`; they now build the same descriptor the
//! production flow verifies: a `PackManifestV2` signature plus a descriptor (`size`, `installed`,
//! `depends`, `url`) signature, both made with the one trusted Ed25519 key.

use ac_backend::pack_installer::PackManifestV2;
use base64::Engine;
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};

const PREFIX: &str = "/data/data/dev.androidcode.app/files/usr";

/// Bare (single-pack) signed descriptor for `archive`, served from `download_url`, no `depends`.
pub fn signed_descriptor(
    key: &SigningKey,
    name: &str,
    version: &str,
    archive: &[u8],
    download_url: &str,
    installed_bytes: u64,
) -> serde_json::Value {
    let b64 = base64::engine::general_purpose::STANDARD;
    let sha = hex::encode(Sha256::digest(archive));
    let mut manifest = PackManifestV2 {
        pack_name: name.into(),
        version: version.into(),
        abi: "arm64-v8a".into(),
        prefix: PREFIX.into(),
        sha256: sha.clone(),
        signature_b64: String::new(),
    };
    manifest.signature_b64 = b64.encode(key.sign(&manifest.signing_payload()).to_bytes());
    let size = archive.len() as u64;
    let meta = format!(
        "androidcode-pack-meta-v1\n{name}\n{version}\n{sha}\n{size}\n{installed_bytes}\n\n{download_url}\n"
    );
    serde_json::json!({
        "pack_name": manifest.pack_name,
        "version": manifest.version,
        "abi": manifest.abi,
        "prefix": manifest.prefix,
        "sha256": manifest.sha256,
        "signature_b64": manifest.signature_b64,
        "download_url": download_url,
        "size_bytes": size,
        "installed_bytes": installed_bytes,
        "depends": Vec::<String>::new(),
        "meta_signature_b64": b64.encode(key.sign(meta.as_bytes()).to_bytes()),
    })
}
