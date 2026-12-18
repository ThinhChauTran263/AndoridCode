//! `ContainerSpec` and its validation. Everything in this module is pure: no I/O.

use std::collections::BTreeMap;

use crate::fs::WsPath;

use super::ContainerError;

/// Where the workspace root is bind-mounted inside every container.
pub const WORKSPACE_MOUNT_TARGET: &str = "/workspace";

/// Label put on every container this crate creates, so they can be told apart from user ones.
pub const MANAGED_LABEL: &str = "androidcode.managed=1";

fn invalid(what: &str, why: &str) -> ContainerError {
    ContainerError::InvalidSpec(format!("{what}: {why}"))
}

/// A container image reference.
///
/// I-7 (digest policy): a reference is *pinned* when it carries `@sha256:<64 lowercase hex>`.
/// Pinned references are content-addressed, so the runtime verifies the bytes it pulls. Mutable
/// tags (`node:22`) are refused by default (`ImagePolicy::RequireDigest`) and only allowed when
/// the caller opts in with `ImagePolicy::AllowMutableTag`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageRef {
    reference: String,
    digest_at: Option<usize>,
}

impl ImageRef {
    /// Parses a reference, rejecting anything that is not a plain image name (no whitespace, no
    /// shell metacharacters, no leading `-`, malformed digests).
    pub fn parse(raw: &str) -> Result<Self, ContainerError> {
        let bad = |why: &str| invalid(&format!("image reference {raw:?}"), why);
        if raw.is_empty() || raw.starts_with('-') {
            return Err(bad("empty or option-like"));
        }
        let allowed = |b: u8| {
            b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'-' | b':' | b'@')
        };
        if !raw.bytes().all(allowed) {
            return Err(bad("contains characters outside [A-Za-z0-9/._:@-]"));
        }
        match raw.split_once('@') {
            None => Ok(Self {
                reference: raw.to_string(),
                digest_at: None,
            }),
            Some((name, digest)) => {
                if name.is_empty() || digest.contains('@') {
                    return Err(bad("malformed name@digest"));
                }
                let Some(hex) = digest.strip_prefix("sha256:") else {
                    return Err(bad("only sha256 digests are accepted"));
                };
                let lower_hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
                if hex.len() != 64 || !hex.bytes().all(lower_hex) {
                    return Err(bad("sha256 digest must be 64 lowercase hex characters"));
                }
                Ok(Self {
                    reference: raw.to_string(),
                    digest_at: Some(name.len() + 1),
                })
            }
        }
    }

    pub fn as_str(&self) -> &str {
        &self.reference
    }

    /// `true` when the reference carries a sha256 digest.
    pub fn is_pinned(&self) -> bool {
        self.digest_at.is_some()
    }

    /// The `sha256:<hex>` digest, when pinned.
    pub fn digest(&self) -> Option<&str> {
        self.digest_at.and_then(|i| self.reference.get(i..))
    }
}

/// I-7 policy for an image used by a spec.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImagePolicy {
    /// The image must be pinned by digest (default).
    #[default]
    RequireDigest,
    /// A mutable tag is accepted (explicit opt-in).
    AllowMutableTag,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NetworkPolicy {
    /// Runtime default network.
    #[default]
    Default,
    /// `--network none`.
    None,
}

/// A bind mount of a path *inside the workspace* (I-6: the source is a `WsPath`, never a free
/// host path) onto `target` in the container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerMount {
    pub source: WsPath,
    pub target: String,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContainerSpec {
    pub name: String,
    pub image: ImageRef,
    pub image_policy: ImagePolicy,
    /// Absolute path of the workspace root on the (remote) host. Mounted at `/workspace`.
    pub workspace_root: String,
    pub mounts: Vec<ContainerMount>,
    pub workdir: String,
    pub env: BTreeMap<String, String>,
    /// Published on `127.0.0.1` only (`127.0.0.1:p:p`).
    pub ports: Vec<u16>,
    pub cpu_limit: Option<f32>,
    pub mem_limit_mb: Option<u64>,
    pub network: NetworkPolicy,
}

impl ContainerSpec {
    pub fn for_workspace(name: &str, image: ImageRef, workspace_root: &str) -> Self {
        Self {
            name: name.to_string(),
            image,
            image_policy: ImagePolicy::RequireDigest,
            workspace_root: workspace_root.to_string(),
            mounts: Vec::new(),
            workdir: WORKSPACE_MOUNT_TARGET.to_string(),
            env: BTreeMap::new(),
            ports: Vec::new(),
            cpu_limit: None,
            mem_limit_mb: None,
            network: NetworkPolicy::Default,
        }
    }

    /// Workspace root without trailing slashes.
    pub(crate) fn root(&self) -> &str {
        self.workspace_root.trim_end_matches('/')
    }

    /// Absolute host path of a mount source (`<root>` or `<root>/<relative>`).
    pub(crate) fn host_source(&self, mount: &ContainerMount) -> String {
        if mount.source.is_root() {
            self.root().to_string()
        } else {
            format!("{}/{}", self.root(), mount.source.as_str())
        }
    }

    /// Pure validation of every field that ends up on a command line.
    pub fn validate(&self) -> Result<(), ContainerError> {
        validate_name(&self.name)?;
        check_abs_path("workspace_root", &self.workspace_root)?;
        if self.root().is_empty() {
            return Err(invalid("workspace_root", "must not be the filesystem root"));
        }
        check_abs_path("workdir", &self.workdir)?;
        for m in &self.mounts {
            check_abs_path("mount target", &m.target)?;
            let src = m.source.as_str();
            if src.contains(':') || src.chars().any(char::is_control) {
                return Err(invalid(
                    "mount source",
                    &format!("{src:?} contains ':' or a control character"),
                ));
            }
        }
        for (k, v) in &self.env {
            if !valid_env_key(k) {
                return Err(invalid(
                    "env key",
                    &format!("{k:?} is not [A-Za-z_][A-Za-z0-9_]*"),
                ));
            }
            if v.contains('\0') {
                return Err(invalid("env value", &format!("value of {k} contains NUL")));
            }
        }
        if self.ports.contains(&0) {
            return Err(invalid("ports", "port 0 is not allowed"));
        }
        if let Some(c) = self.cpu_limit {
            if !c.is_finite() || c <= 0.0 {
                return Err(invalid("cpu_limit", "must be a finite number > 0"));
            }
        }
        if self.mem_limit_mb == Some(0) {
            return Err(invalid("mem_limit_mb", "must be > 0"));
        }
        Ok(())
    }
}

/// Container name: `[A-Za-z0-9][A-Za-z0-9_.-]{0,127}` (never option-like).
pub(crate) fn validate_name(name: &str) -> Result<(), ContainerError> {
    let mut bytes = name.bytes();
    let first_ok = bytes.next().is_some_and(|b| b.is_ascii_alphanumeric());
    let rest_ok = name
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'));
    if !first_ok || !rest_ok || name.len() > 128 {
        return Err(invalid(
            "container name",
            &format!("{name:?} must match [A-Za-z0-9][A-Za-z0-9_.-]{{0,127}}"),
        ));
    }
    Ok(())
}

fn valid_env_key(key: &str) -> bool {
    let mut chars = key.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn check_abs_path(label: &str, path: &str) -> Result<(), ContainerError> {
    if !path.starts_with('/') || path == "/" {
        return Err(invalid(
            label,
            &format!("{path:?} must be an absolute path below /"),
        ));
    }
    if path.contains(':') || path.chars().any(char::is_control) {
        return Err(invalid(
            label,
            &format!("{path:?} contains ':' or a control character"),
        ));
    }
    if path.split('/').any(|seg| seg == "..") {
        return Err(invalid(label, &format!("{path:?} contains a '..' segment")));
    }
    Ok(())
}
