//! Ed25519 SSH key generation, OpenSSH import/export, and AES-256-GCM encrypted key storage
//! bridged to Android Keystore master keys (Design Doc §4.1, Invariant I-4).

use std::fmt;
use std::path::{Path, PathBuf};

use aes_gcm::aead::rand_core::RngCore;
use aes_gcm::aead::{Aead, KeyInit, OsRng};
use aes_gcm::{Aes256Gcm, Nonce};
use russh::keys::ssh_key::private::{Ed25519Keypair, KeypairData};
use russh::keys::ssh_key::{HashAlg, LineEnding, PrivateKey};
use zeroize::Zeroizing;

use crate::{BackendError, BackendErrorCode};

const BLOB_MAGIC: &[u8; 4] = b"ACSK";
const BLOB_VERSION: u8 = 1;
const NONCE_LEN: usize = 12;

/// Metadata returned when generating or importing an SSH key (contains NO private material).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshPublicKeyInfo {
    pub key_id: String,
    pub public_key_openssh: String,
    pub fingerprint_sha256: String,
    pub algorithm: String,
}

/// Newly generated Ed25519 SSH keypair (redacted `Debug`, zeroized OpenSSH PEM).
pub struct GeneratedSshKey {
    pub private_key: PrivateKey,
    pub public_key_openssh: String,
    pub fingerprint_sha256: String,
}

impl fmt::Debug for GeneratedSshKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GeneratedSshKey")
            .field("private_key", &"[REDACTED]")
            .field("fingerprint_sha256", &self.fingerprint_sha256)
            .finish()
    }
}

/// Generates a fresh Ed25519 SSH keypair using OS CSPRNG.
pub fn generate_ed25519_keypair(comment: &str) -> Result<GeneratedSshKey, BackendError> {
    let mut seed = Zeroizing::new([0u8; 32]);
    OsRng.fill_bytes(&mut *seed);
    let keypair = Ed25519Keypair::from_seed(&seed);
    let private_key = PrivateKey::new(KeypairData::Ed25519(keypair), comment)
        .map_err(|e| BackendError::Exec(format!("failed to construct Ed25519 private key: {e}")))?;
    let pub_key = private_key.public_key();
    let public_key_openssh = pub_key
        .to_openssh()
        .map_err(|e| BackendError::Exec(format!("failed to format OpenSSH public key: {e}")))?;
    let fingerprint_sha256 = pub_key.fingerprint(HashAlg::Sha256).to_string();
    Ok(GeneratedSshKey {
        private_key,
        public_key_openssh,
        fingerprint_sha256,
    })
}

/// Parses an OpenSSH/PKCS8/PEM private key (optionally encrypted with passphrase).
pub fn parse_openssh_private_key(
    pem: &str,
    passphrase: Option<&str>,
) -> Result<PrivateKey, BackendError> {
    russh::keys::decode_secret_key(pem, passphrase).map_err(|e| {
        BackendError::coded(
            BackendErrorCode::SetupRequired,
            format!("invalid SSH private key: {e}"),
        )
    })
}

/// Formats `key`'s public key and `SHA256:...` fingerprint.
pub fn public_key_info(key_id: &str, key: &PrivateKey) -> Result<SshPublicKeyInfo, BackendError> {
    let pub_key = key.public_key();
    let public_key_openssh = pub_key
        .to_openssh()
        .map_err(|e| BackendError::Exec(format!("failed to encode OpenSSH public key: {e}")))?;
    let fingerprint_sha256 = pub_key.fingerprint(HashAlg::Sha256).to_string();
    let algorithm = pub_key.algorithm().as_str().to_string();
    Ok(SshPublicKeyInfo {
        key_id: key_id.to_string(),
        public_key_openssh,
        fingerprint_sha256,
        algorithm,
    })
}

/// AES-256-GCM encrypted on-disk SSH private key store.
///
/// The 32-byte `master_key` is supplied by Android Keystore (`KeystoreSecretStore.kt`) via
/// `ac-android-jni` and held only in zeroized memory (never written to disk or logged, I-4).
#[derive(Clone)]
pub struct EncryptedSshKeyStore {
    secrets_dir: PathBuf,
    master_key: Zeroizing<[u8; 32]>,
}

impl fmt::Debug for EncryptedSshKeyStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EncryptedSshKeyStore")
            .field("secrets_dir", &self.secrets_dir)
            .field("master_key", &"[REDACTED]")
            .finish()
    }
}

impl EncryptedSshKeyStore {
    pub fn new(secrets_dir: PathBuf, master_key: [u8; 32]) -> Self {
        Self {
            secrets_dir,
            master_key: Zeroizing::new(master_key),
        }
    }

    /// Derives a 32-byte master key from an arbitrary Keystore-decrypted secret slice via SHA-256.
    pub fn from_keystore_secret(secrets_dir: PathBuf, keystore_secret: &[u8]) -> Self {
        use sha2::{Digest, Sha256};
        let digest = Sha256::digest(keystore_secret);
        let mut key = [0u8; 32];
        key.copy_from_slice(&digest);
        Self::new(secrets_dir, key)
    }

    pub fn secrets_dir(&self) -> &Path {
        &self.secrets_dir
    }

    /// Generates a new Ed25519 key, encrypts its private OpenSSH PEM with AES-256-GCM, and saves
    /// the encrypted blob + public key under `secrets_dir`.
    pub fn generate_and_store(
        &self,
        key_id: &str,
        comment: &str,
    ) -> Result<SshPublicKeyInfo, BackendError> {
        let generated = generate_ed25519_keypair(comment)?;
        self.store_private_key(key_id, &generated.private_key)
    }

    /// Imports an existing OpenSSH private key PEM and encrypts it with AES-256-GCM.
    pub fn import_and_store(
        &self,
        key_id: &str,
        pem: &str,
        passphrase: Option<&str>,
    ) -> Result<SshPublicKeyInfo, BackendError> {
        let key = parse_openssh_private_key(pem, passphrase)?;
        self.store_private_key(key_id, &key)
    }

    /// Encrypts and atomically persists `key` under `secrets_dir`.
    pub fn store_private_key(
        &self,
        key_id: &str,
        key: &PrivateKey,
    ) -> Result<SshPublicKeyInfo, BackendError> {
        let safe_id = sanitize_key_id(key_id)?;
        std::fs::create_dir_all(&self.secrets_dir)?;
        let pem = key
            .to_openssh(LineEnding::LF)
            .map_err(|e| BackendError::Exec(format!("failed to serialize OpenSSH key: {e}")))?;

        let blob = encrypt_aes256_gcm(&self.master_key, pem.as_bytes())?;
        let enc_path = self.enc_path(&safe_id);
        let tmp_path = self.secrets_dir.join(format!(".ssh_{safe_id}.enc.tmp"));
        std::fs::write(&tmp_path, &blob)?;
        set_private_permissions(&tmp_path);
        std::fs::rename(&tmp_path, &enc_path)?;
        set_private_permissions(&enc_path);

        let info = public_key_info(&safe_id, key)?;
        let pub_path = self.pub_path(&safe_id);
        std::fs::write(&pub_path, format!("{}\n", info.public_key_openssh))?;
        Ok(info)
    }

    /// Decrypts and parses a stored SSH private key into memory.
    pub fn load_private_key(&self, key_id: &str) -> Result<PrivateKey, BackendError> {
        let safe_id = sanitize_key_id(key_id)?;
        let enc_path = self.enc_path(&safe_id);
        let blob = std::fs::read(&enc_path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                BackendError::coded(
                    BackendErrorCode::SetupRequired,
                    format!("SSH key '{safe_id}' not found in encrypted store"),
                )
            } else {
                BackendError::Io(e)
            }
        })?;
        let plaintext = Zeroizing::new(decrypt_aes256_gcm(&self.master_key, &blob)?);
        let pem_str = std::str::from_utf8(&plaintext).map_err(|_| {
            BackendError::coded(
                BackendErrorCode::IntegrityFailed,
                format!("decrypted SSH key '{safe_id}' is not valid UTF-8"),
            )
        })?;
        parse_openssh_private_key(pem_str, None)
    }

    /// Reads the stored OpenSSH public key line without decrypting the private key.
    pub fn read_public_key(&self, key_id: &str) -> Result<String, BackendError> {
        let safe_id = sanitize_key_id(key_id)?;
        let raw = std::fs::read_to_string(self.pub_path(&safe_id))?;
        Ok(raw.trim().to_string())
    }

    pub fn has_key(&self, key_id: &str) -> bool {
        sanitize_key_id(key_id)
            .map(|id| self.enc_path(&id).is_file())
            .unwrap_or(false)
    }

    pub fn delete_key(&self, key_id: &str) -> Result<(), BackendError> {
        let safe_id = sanitize_key_id(key_id)?;
        for path in [self.enc_path(&safe_id), self.pub_path(&safe_id)] {
            if path.exists() {
                std::fs::remove_file(path)?;
            }
        }
        Ok(())
    }

    pub fn list_key_ids(&self) -> Result<Vec<String>, BackendError> {
        if !self.secrets_dir.exists() {
            return Ok(Vec::new());
        }
        let mut ids = Vec::new();
        for entry in std::fs::read_dir(&self.secrets_dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(stem) = name
                .strip_prefix("ssh_")
                .and_then(|s| s.strip_suffix(".enc"))
            {
                ids.push(stem.to_string());
            }
        }
        ids.sort();
        Ok(ids)
    }

    fn enc_path(&self, safe_id: &str) -> PathBuf {
        self.secrets_dir.join(format!("ssh_{safe_id}.enc"))
    }

    fn pub_path(&self, safe_id: &str) -> PathBuf {
        self.secrets_dir.join(format!("ssh_{safe_id}.pub"))
    }
}

/// Sanitizes key identifiers such as `"keystore:ssh/pc-home"` or `"pc-home"` to safe file stems.
pub fn sanitize_key_id(raw: &str) -> Result<String, BackendError> {
    let trimmed = raw
        .trim()
        .trim_start_matches("keystore:ssh/")
        .trim_start_matches("ssh/");
    let cleaned: String = trimmed
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() || cleaned.contains("..") {
        return Err(BackendError::coded(
            BackendErrorCode::SetupRequired,
            format!("invalid SSH key id '{raw}'"),
        ));
    }
    Ok(cleaned)
}

fn encrypt_aes256_gcm(master_key: &[u8; 32], plaintext: &[u8]) -> Result<Vec<u8>, BackendError> {
    let cipher = Aes256Gcm::new_from_slice(master_key)
        .map_err(|e| BackendError::Exec(format!("failed to initialize AES-256-GCM: {e}")))?;
    let mut nonce_bytes = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, plaintext)
        .map_err(|e| BackendError::Exec(format!("AES-256-GCM encryption failed: {e}")))?;

    let mut out = Vec::with_capacity(BLOB_MAGIC.len() + 1 + NONCE_LEN + ciphertext.len());
    out.extend_from_slice(BLOB_MAGIC);
    out.push(BLOB_VERSION);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

fn decrypt_aes256_gcm(master_key: &[u8; 32], blob: &[u8]) -> Result<Vec<u8>, BackendError> {
    let header_len = BLOB_MAGIC.len() + 1 + NONCE_LEN;
    if blob.len() <= header_len || &blob[..4] != BLOB_MAGIC || blob[4] != BLOB_VERSION {
        return Err(BackendError::coded(
            BackendErrorCode::IntegrityFailed,
            "corrupt or unrecognized encrypted SSH key blob",
        ));
    }
    let nonce = Nonce::from_slice(&blob[5..5 + NONCE_LEN]);
    let ciphertext = &blob[5 + NONCE_LEN..];
    let cipher = Aes256Gcm::new_from_slice(master_key)
        .map_err(|e| BackendError::Exec(format!("failed to initialize AES-256-GCM: {e}")))?;
    cipher.decrypt(nonce, ciphertext).map_err(|_| {
        BackendError::coded(
            BackendErrorCode::IntegrityFailed,
            "failed to decrypt SSH key (wrong Keystore master key or tampered blob)",
        )
    })
}

fn set_private_permissions(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}
