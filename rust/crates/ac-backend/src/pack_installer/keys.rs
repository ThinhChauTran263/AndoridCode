//! Dual-key signature verification and pre-extraction checks (I-7).

use std::fs::File;
use std::io::Read;
use std::path::Path;

use base64::Engine;
use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};

use super::types::{InstallLayout, KeySlot, PackInstallError, PackManifestV2};

/// Trusted pack signing keys: `current` plus an optional `next` key so a
/// rotation can ship packs signed by the new key before the old one retires.
#[derive(Debug, Clone)]
pub struct PackKeys {
    current: VerifyingKey,
    next: Option<VerifyingKey>,
}

impl PackKeys {
    pub fn new(current: [u8; 32], next: Option<[u8; 32]>) -> Result<Self, PackInstallError> {
        let parse =
            |b: &[u8; 32]| VerifyingKey::from_bytes(b).map_err(|_| PackInstallError::InvalidKey);
        let current = parse(&current)?;
        let next = next.as_ref().map(parse).transpose()?;
        Ok(Self { current, next })
    }

    /// Production trust anchors: the embedded `pack-current` + `pack-next` public keys (P4-02).
    /// This is the only constructor the app uses by default; tests inject other keys via `new`.
    pub fn production() -> Result<Self, PackInstallError> {
        Self::from_spki_pem(PRODUCTION_CURRENT_PEM, Some(PRODUCTION_NEXT_PEM))
    }

    /// Parse Ed25519 SubjectPublicKeyInfo PEM public keys (`-----BEGIN PUBLIC KEY-----`).
    pub fn from_spki_pem(current: &str, next: Option<&str>) -> Result<Self, PackInstallError> {
        let current = parse_spki_pem(current)?;
        let next = next.map(parse_spki_pem).transpose()?;
        Self::new(current, next)
    }

    pub fn current_key_bytes(&self) -> [u8; 32] {
        self.current.to_bytes()
    }

    pub fn next_key_bytes(&self) -> Option<[u8; 32]> {
        self.next.as_ref().map(VerifyingKey::to_bytes)
    }

    pub fn verify(&self, payload: &[u8], signature_b64: &str) -> Result<KeySlot, PackInstallError> {
        let raw = base64::engine::general_purpose::STANDARD
            .decode(signature_b64.trim())
            .map_err(|_| PackInstallError::Signature)?;
        let sig = Signature::from_slice(&raw).map_err(|_| PackInstallError::Signature)?;
        if self.current.verify_strict(payload, &sig).is_ok() {
            return Ok(KeySlot::Current);
        }
        match &self.next {
            Some(next) if next.verify_strict(payload, &sig).is_ok() => Ok(KeySlot::Next),
            _ => Err(PackInstallError::Signature),
        }
    }
}

const PRODUCTION_CURRENT_PEM: &str = include_str!("../../keys/pack-current.pub.pem");
const PRODUCTION_NEXT_PEM: &str = include_str!("../../keys/pack-next.pub.pem");

/// DER prefix of an Ed25519 SubjectPublicKeyInfo (RFC 8410); the 32 raw key bytes follow.
const ED25519_SPKI_PREFIX: [u8; 12] = [
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
];

fn parse_spki_pem(pem: &str) -> Result<[u8; 32], PackInstallError> {
    const BEGIN: &str = "-----BEGIN PUBLIC KEY-----";
    const END: &str = "-----END PUBLIC KEY-----";
    let trimmed = pem.trim();
    let body = trimmed
        .strip_prefix(BEGIN)
        .and_then(|s| s.strip_suffix(END))
        .ok_or(PackInstallError::InvalidKey)?;
    let compact: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    let der = base64::engine::general_purpose::STANDARD
        .decode(compact)
        .map_err(|_| PackInstallError::InvalidKey)?;
    if der.len() != ED25519_SPKI_PREFIX.len() + 32 || !der.starts_with(&ED25519_SPKI_PREFIX) {
        return Err(PackInstallError::InvalidKey);
    }
    <[u8; 32]>::try_from(&der[ED25519_SPKI_PREFIX.len()..])
        .map_err(|_| PackInstallError::InvalidKey)
}

fn is_token(s: &str, extra: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
}

fn validate_manifest(m: &PackManifestV2) -> Result<(), PackInstallError> {
    let bad = |field: &str| Err(PackInstallError::InvalidManifest(field.to_string()));
    if !is_token(&m.pack_name, "._-") {
        return bad("pack_name");
    }
    if !is_token(&m.version, "._-+") {
        return bad("version");
    }
    if !is_token(&m.abi, "._-") {
        return bad("abi");
    }
    if m.prefix.is_empty() || m.prefix.contains(['\n', '\r']) {
        return bad("prefix");
    }
    if m.sha256.len() != 64 || !m.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        return bad("sha256");
    }
    Ok(())
}

/// Every check that must pass before the archive is opened for extraction:
/// primary user, manifest shape, signature (current or next key), build
/// prefix, then the archive SHA-256.
pub(super) fn verify_pack(
    keys: &PackKeys,
    layout: &InstallLayout,
    m: &PackManifestV2,
    archive: &Path,
) -> Result<KeySlot, PackInstallError> {
    if layout.android_user_id != 0 {
        return Err(PackInstallError::SecondaryUser {
            user_id: layout.android_user_id,
        });
    }
    validate_manifest(m)?;
    let slot = keys.verify(&m.signing_payload(), &m.signature_b64)?;
    if m.prefix != layout.expected_prefix {
        return Err(PackInstallError::PrefixMismatch {
            expected: layout.expected_prefix.clone(),
            actual: m.prefix.clone(),
        });
    }
    let actual = sha256_file(archive)?;
    if !actual.eq_ignore_ascii_case(&m.sha256) {
        return Err(PackInstallError::Sha256Mismatch {
            expected: m.sha256.to_ascii_lowercase(),
            actual,
        });
    }
    Ok(slot)
}

fn sha256_file(path: &Path) -> Result<String, PackInstallError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}
