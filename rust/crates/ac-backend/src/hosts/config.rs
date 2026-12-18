//! `files/config/hosts.toml` (Design Doc §C.8): host list holding ONLY key references
//! (`key_ref = "keystore:ssh/<id>"`), never key material (Invariant I-4). Supports `ProxyJump`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::container::ImageRef;
use crate::ssh::{
    sanitize_key_id, EncryptedSshKeyStore, KnownHostsStore, SshAuth, SshConnectConfig,
};
use crate::BackendError;

pub const KEY_REF_PREFIX: &str = "keystore:ssh/";
const MAX_JUMP_DEPTH: usize = 8;
const CONTAINERS: [&str; 4] = ["auto", "none", "docker", "podman"];

/// Standard on-device locations (all under the app-private `files/` dir).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostsPaths {
    pub hosts_toml: PathBuf,
    pub known_hosts: PathBuf,
    pub ssh_secrets_dir: PathBuf,
}

impl HostsPaths {
    pub fn from_files_dir(files_dir: &Path) -> Self {
        Self {
            hosts_toml: files_dir.join("config").join("hosts.toml"),
            known_hosts: files_dir.join("config").join("known_hosts"),
            ssh_secrets_dir: files_dir.join("secrets").join("ssh"),
        }
    }
}

fn default_port() -> u16 {
    22
}
fn default_workdir() -> String {
    "~/androidcode/projects".into()
}
fn default_container() -> String {
    "auto".into()
}

/// One `[[host]]` entry. Holds no key material: the key is resolved through `key_ref` at connect time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostConfig {
    pub id: String,
    #[serde(default)]
    pub label: String,
    pub address: String,
    #[serde(default = "default_port")]
    pub port: u16,
    pub user: String,
    /// `keystore:ssh/<id>` or empty (passwordless / Tailscale SSH `none` auth).
    #[serde(default)]
    pub key_ref: String,
    /// Optional `ProxyJump`: id of another host in the same file.
    #[serde(default)]
    pub jump: String,
    #[serde(default = "default_workdir")]
    pub workdir: String,
    #[serde(default = "default_container")]
    pub container: String,
    /// Optional digest-pinned OCI image (`name@sha256:<64hex>`, I-7) run via `ContainerHost` on `hosts.connect`.
    #[serde(default)]
    pub container_image: String,
}

fn invalid(msg: impl Into<String>) -> BackendError {
    BackendError::Io(std::io::Error::new(
        std::io::ErrorKind::InvalidInput,
        msg.into(),
    ))
}

fn looks_like_secret(v: &str) -> bool {
    let up = v.to_ascii_uppercase();
    up.contains("PRIVATE KEY") || up.contains("-----BEGIN") || up.contains(concat!("PASS", "WORD="))
}

fn is_token(v: &str, extra: &[char]) -> bool {
    !v.is_empty()
        && !v.starts_with('-')
        && v.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') || extra.contains(&c)
        })
}

impl HostConfig {
    /// Validates a single entry (jump references are checked by [`HostsFile`]).
    pub fn validate(&self) -> Result<(), BackendError> {
        for (name, v) in [
            ("id", &self.id),
            ("label", &self.label),
            ("address", &self.address),
            ("user", &self.user),
            ("key_ref", &self.key_ref),
            ("jump", &self.jump),
            ("workdir", &self.workdir),
            ("container", &self.container),
            ("container_image", &self.container_image),
        ] {
            if looks_like_secret(v) {
                return Err(invalid(format!(
                    "hosts.toml field `{name}` looks like secret material; store keys in the keystore (I-4)"
                )));
            }
            if v.chars().any(|c| c.is_control()) {
                return Err(invalid(format!(
                    "hosts.toml field `{name}` contains control characters"
                )));
            }
        }
        if self.id.len() > 64 || !is_token(&self.id, &[]) || self.id.starts_with('.') {
            return Err(invalid(format!("invalid host id `{}`", self.id)));
        }
        if !is_token(&self.address, &[':', '[', ']']) {
            return Err(invalid(format!("invalid host address `{}`", self.address)));
        }
        if self.port == 0 {
            return Err(invalid("host port must be 1..=65535"));
        }
        if !is_token(&self.user, &['@']) {
            return Err(invalid(format!("invalid ssh user `{}`", self.user)));
        }
        if !self.key_ref.is_empty() {
            let Some(rest) = self.key_ref.strip_prefix(KEY_REF_PREFIX) else {
                return Err(invalid(format!(
                    "key_ref must be empty or `{KEY_REF_PREFIX}<id>` (no file paths / inline keys)"
                )));
            };
            sanitize_key_id(rest)?;
        }
        if !self.jump.is_empty() && self.jump == self.id {
            return Err(invalid("host cannot ProxyJump through itself"));
        }
        if !CONTAINERS.contains(&self.container.as_str()) {
            return Err(invalid(format!(
                "container must be one of {CONTAINERS:?}, got `{}`",
                self.container
            )));
        }
        let image_trimmed = self.container_image.trim();
        if !image_trimmed.is_empty() {
            let parsed = ImageRef::parse(image_trimmed)
                .map_err(|e| invalid(format!("invalid container_image: {e}")))?;
            if !parsed.is_pinned() {
                return Err(invalid(format!(
                    "container_image `{image_trimmed}` must be pinned by @sha256:<64hex> digest (I-7)"
                )));
            }
        }
        Ok(())
    }

    /// Key id inside [`EncryptedSshKeyStore`] (`None` when the host uses `none` auth).
    pub fn key_id(&self) -> Result<Option<String>, BackendError> {
        if self.key_ref.is_empty() {
            return Ok(None);
        }
        sanitize_key_id(&self.key_ref).map(Some)
    }
}

/// Parsed `hosts.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostsFile {
    #[serde(rename = "host", default)]
    pub hosts: Vec<HostConfig>,
}

impl HostsFile {
    pub fn parse(raw: &str) -> Result<Self, BackendError> {
        let file: Self =
            toml::from_str(raw).map_err(|e| invalid(format!("hosts.toml parse error: {e}")))?;
        file.validate()?;
        Ok(file)
    }

    pub fn to_toml(&self) -> Result<String, BackendError> {
        self.validate()?;
        let body = toml::to_string_pretty(self)
            .map_err(|e| invalid(format!("hosts.toml encode error: {e}")))?;
        Ok(format!(
            "# AndroidCode hosts (Design Doc C.8). No secrets: keys live in the keystore via key_ref.\n{body}"
        ))
    }

    pub fn get(&self, id: &str) -> Option<&HostConfig> {
        self.hosts.iter().find(|h| h.id == id)
    }

    /// Validates every entry, id uniqueness and the ProxyJump graph (existing targets, no cycles).
    pub fn validate(&self) -> Result<(), BackendError> {
        for (i, h) in self.hosts.iter().enumerate() {
            h.validate()?;
            if self.hosts[..i].iter().any(|o| o.id == h.id) {
                return Err(invalid(format!("duplicate host id `{}`", h.id)));
            }
        }
        for h in &self.hosts {
            self.jump_chain(&h.id)?;
        }
        Ok(())
    }

    /// Returns `[id, jump, jump-of-jump, ...]`, rejecting unknown targets and cycles.
    pub fn jump_chain(&self, id: &str) -> Result<Vec<&HostConfig>, BackendError> {
        let mut chain: Vec<&HostConfig> = Vec::new();
        let mut cur = self
            .get(id)
            .ok_or_else(|| invalid(format!("unknown host id `{id}`")))?;
        loop {
            if chain.iter().any(|c| c.id == cur.id) {
                return Err(invalid(format!("ProxyJump cycle through `{}`", cur.id)));
            }
            chain.push(cur);
            if chain.len() > MAX_JUMP_DEPTH {
                return Err(invalid("ProxyJump chain too deep"));
            }
            if cur.jump.is_empty() {
                return Ok(chain);
            }
            let next = cur.jump.as_str();
            cur = self.get(next).ok_or_else(|| {
                invalid(format!(
                    "host `{}` jumps through unknown host `{next}`",
                    cur.id
                ))
            })?;
        }
    }

    /// Inserts or replaces (by id); the file is left untouched when the result would be invalid.
    pub fn upsert(&mut self, host: HostConfig) -> Result<(), BackendError> {
        let mut next = self.clone();
        match next.hosts.iter_mut().find(|h| h.id == host.id) {
            Some(slot) => *slot = host,
            None => next.hosts.push(host),
        }
        next.validate()?;
        *self = next;
        Ok(())
    }

    /// Removes a host; refuses while another host still jumps through it.
    pub fn remove(&mut self, id: &str) -> Result<bool, BackendError> {
        if let Some(user) = self.hosts.iter().find(|h| h.jump == id) {
            return Err(invalid(format!(
                "host `{}` still jumps through `{id}`",
                user.id
            )));
        }
        let before = self.hosts.len();
        self.hosts.retain(|h| h.id != id);
        Ok(self.hosts.len() != before)
    }
}

/// Load/save `hosts.toml` atomically (temp file + rename).
#[derive(Debug, Clone)]
pub struct HostsConfigStore {
    path: PathBuf,
}

impl HostsConfigStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> Result<HostsFile, BackendError> {
        if !self.path.is_file() {
            return Ok(HostsFile::default());
        }
        HostsFile::parse(&std::fs::read_to_string(&self.path)?)
    }

    pub fn save(&self, file: &HostsFile) -> Result<(), BackendError> {
        let body = file.to_toml()?;
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = self.path.with_extension("toml.tmp");
        std::fs::write(&tmp, body.as_bytes())?;
        std::fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

fn single_config(
    host: &HostConfig,
    key_store: &Arc<EncryptedSshKeyStore>,
    known_hosts: &Arc<KnownHostsStore>,
) -> Result<SshConnectConfig, BackendError> {
    let auth = match host.key_id()? {
        Some(key_id) => SshAuth::KeyStoreRef {
            store: key_store.clone(),
            key_id,
        },
        None => SshAuth::None,
    };
    // Strict: unknown hosts are refused until the user confirms the TOFU fingerprint (I-8).
    Ok(SshConnectConfig::new(
        host.address.clone(),
        host.port,
        host.user.clone(),
        auth,
        known_hosts.clone(),
    ))
}

/// Resolves `id` (and its ProxyJump chain) into an [`SshConnectConfig`] with `Strict` host-key policy.
pub fn build_connect_config(
    file: &HostsFile,
    id: &str,
    key_store: Arc<EncryptedSshKeyStore>,
    known_hosts: Arc<KnownHostsStore>,
) -> Result<SshConnectConfig, BackendError> {
    let chain = file.jump_chain(id)?;
    let mut cfg: Option<SshConnectConfig> = None;
    for host in chain.iter().rev() {
        let mut this = single_config(host, &key_store, &known_hosts)?;
        if let Some(jump) = cfg.take() {
            this = this.with_jump(jump);
        }
        cfg = Some(this);
    }
    cfg.ok_or_else(|| invalid(format!("unknown host id `{id}`")))
}
