//! Remote host management for Settings -> Hosts: `hosts.toml` (no secrets), TOFU host-key check,
//! single-command capability probe and public-key export (P2-05).

pub mod config;
pub mod probe;

pub use config::{
    build_connect_config, HostConfig, HostsConfigStore, HostsFile, HostsPaths, KEY_REF_PREFIX,
};
pub use probe::{
    check_host_key, parse_probe_output, probe_command, test_host_connection, HostKeyCheck,
    HostKeyState, HostTestReport, ProbeReport,
};

use crate::ssh::{public_key_info, EncryptedSshKeyStore, SshPublicKeyInfo};
use crate::{BackendError, BackendErrorCode};

/// OpenSSH public key (+ SHA256 fingerprint) of the key referenced by `host.key_ref`, for the
/// "Copy public key" button. The private key never leaves the keystore.
pub fn host_public_key(
    host: &HostConfig,
    store: &EncryptedSshKeyStore,
) -> Result<SshPublicKeyInfo, BackendError> {
    let key_id = host.key_id()?.ok_or_else(|| {
        BackendError::coded(
            BackendErrorCode::SetupRequired,
            format!("host `{}` has no key_ref", host.id),
        )
    })?;
    let key = store.load_private_key(&key_id)?;
    public_key_info(&key_id, &key)
}
