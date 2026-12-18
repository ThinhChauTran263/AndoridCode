//! P2-05: `hosts.*` methods of the `androidcode-extensions` channel (Settings -> Hosts).
//!
//! Thin glue over `ac_backend::hosts`. `hosts.toml` never holds secrets (I-4): private keys stay in
//! the AES-GCM keystore whose master secret is pushed by Android Keystore into the in-memory
//! `SecretStore` under [`SSH_MASTER_SECRET_REF`]. A changed host key is a hard block (I-8): no method
//! here overwrites a pinned fingerprint.

use std::sync::Arc;
use std::time::Duration;

use ac_backend::{
    check_host_key, host_public_key, test_host_connection, BackendError, BackendErrorCode,
    EncryptedSshKeyStore, HostConfig, HostKeyState, HostsConfigStore, HostsPaths, KnownHostsStore,
    SshPublicKeyInfo, KEY_REF_PREFIX,
};
use ac_zcode_bridge::{RpcError, RpcValue};
use serde_json::{json, Value};

use crate::CoreDaemon;

/// `SecretStore` entry holding the Keystore-derived master secret of the SSH key store.
pub const SSH_MASTER_SECRET_REF: &str = "ssh:master";

const KEY_CHECK_TIMEOUT: Duration = Duration::from_secs(10);
const TEST_TIMEOUT: Duration = Duration::from_secs(30);

pub(crate) fn map_err(err: BackendError) -> RpcError {
    match err {
        BackendError::Coded { code, message } => {
            let tag = match code {
                BackendErrorCode::HostKeyMismatch => "HOST_KEY_MISMATCH",
                BackendErrorCode::SetupRequired => "SETUP_REQUIRED",
                BackendErrorCode::Unreachable => "UNREACHABLE",
                _ => "BACKEND_ERROR",
            };
            RpcError::with_code("HostsError", message, tag)
        }
        other => RpcError::with_code("HostsError", other.to_string(), "BACKEND_ERROR"),
    }
}

pub(crate) fn required<'a>(param: &'a Value, key: &str) -> Result<&'a str, RpcError> {
    param
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| RpcError::invalid_params(format!("missing `{key}`")))
}

fn paths(daemon: &CoreDaemon) -> HostsPaths {
    HostsPaths::from_files_dir(&daemon.paths.files_dir)
}

pub(crate) fn key_store(daemon: &CoreDaemon) -> Result<EncryptedSshKeyStore, RpcError> {
    let secret = daemon
        .secrets
        .get(SSH_MASTER_SECRET_REF)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            RpcError::with_code(
                "HostsError",
                "SSH keystore secret is not available yet",
                "SETUP_REQUIRED",
            )
        })?;
    Ok(EncryptedSshKeyStore::from_keystore_secret(
        paths(daemon).ssh_secrets_dir,
        secret.as_bytes(),
    ))
}

pub(crate) fn config_store(daemon: &CoreDaemon) -> HostsConfigStore {
    HostsConfigStore::new(paths(daemon).hosts_toml)
}

pub(crate) fn known_hosts(daemon: &CoreDaemon) -> Result<KnownHostsStore, RpcError> {
    KnownHostsStore::open(paths(daemon).known_hosts).map_err(map_err)
}

fn to_value<T: serde::Serialize>(v: &T) -> Result<Value, RpcError> {
    serde_json::to_value(v).map_err(|e| RpcError::internal(e.to_string()))
}

fn public_key_json(info: &SshPublicKeyInfo) -> Value {
    json!({
        "keyId": info.key_id,
        "publicKeyOpenssh": info.public_key_openssh,
        "fingerprintSha256": info.fingerprint_sha256,
        "algorithm": info.algorithm,
    })
}

fn find_host(daemon: &CoreDaemon, id: &str) -> Result<HostConfig, RpcError> {
    config_store(daemon)
        .load()
        .map_err(map_err)?
        .get(id)
        .cloned()
        .ok_or_else(|| RpcError::invalid_params(format!("unknown host id `{id}`")))
}

fn list_value(daemon: &CoreDaemon) -> Result<Value, RpcError> {
    let file = config_store(daemon).load().map_err(map_err)?;
    let known = known_hosts(daemon)?;
    let mut hosts = Vec::new();
    for h in &file.hosts {
        let mut v = to_value(h)?;
        let pinned = known.get(&h.address, h.port).map(|e| e.fingerprint_sha256);
        if let Some(obj) = v.as_object_mut() {
            obj.insert("pinnedFingerprint".into(), json!(pinned));
        }
        hosts.push(v);
    }
    Ok(json!({ "hosts": hosts, "keyRefPrefix": KEY_REF_PREFIX }))
}

/// Dispatches `hosts.*`; every other method name is `method_not_found`.
pub async fn call(daemon: &CoreDaemon, method: &str, param: &Value) -> Result<RpcValue, RpcError> {
    let value = match method {
        "hosts.list" => list_value(daemon)?,
        "hosts.save" => {
            let raw = param
                .get("host")
                .cloned()
                .ok_or_else(|| RpcError::invalid_params("missing `host`"))?;
            let host: HostConfig = serde_json::from_value(raw)
                .map_err(|e| RpcError::invalid_params(format!("invalid host: {e}")))?;
            let store = config_store(daemon);
            let mut file = store.load().map_err(map_err)?;
            file.upsert(host).map_err(map_err)?;
            store.save(&file).map_err(map_err)?;
            list_value(daemon)?
        }
        "hosts.remove" => {
            let id = required(param, "id")?;
            let store = config_store(daemon);
            let mut file = store.load().map_err(map_err)?;
            file.remove(id).map_err(map_err)?;
            store.save(&file).map_err(map_err)?;
            list_value(daemon)?
        }
        "hosts.checkHostKey" => {
            let host = find_host(daemon, required(param, "id")?)?;
            let known = known_hosts(daemon)?;
            let check = check_host_key(&known, &host.address, host.port, KEY_CHECK_TIMEOUT)
                .await
                .map_err(map_err)?;
            to_value(&check)?
        }
        "hosts.trustHostKey" => {
            let host = find_host(daemon, required(param, "id")?)?;
            let shown = required(param, "fingerprint")?;
            let known = known_hosts(daemon)?;
            let check = check_host_key(&known, &host.address, host.port, KEY_CHECK_TIMEOUT)
                .await
                .map_err(map_err)?;
            if check.state == HostKeyState::Mismatch {
                return Err(map_err(BackendError::coded(
                    BackendErrorCode::HostKeyMismatch,
                    format!(
                        "host key mismatch for {}:{}: pinned {}, server presented {}",
                        host.address,
                        host.port,
                        check.expected_fingerprint.unwrap_or_default(),
                        check.fingerprint_sha256
                    ),
                )));
            }
            if check.fingerprint_sha256 != shown {
                return Err(RpcError::invalid_params(
                    "host key changed since it was shown; check it again",
                ));
            }
            known
                .pin_host_key(
                    &host.address,
                    host.port,
                    &check.key_type,
                    &check.fingerprint_sha256,
                )
                .map_err(map_err)?;
            json!({ "pinned": true, "fingerprintSha256": check.fingerprint_sha256 })
        }
        "hosts.test" => {
            let id = required(param, "id")?;
            let file = config_store(daemon).load().map_err(map_err)?;
            let store = Arc::new(key_store(daemon)?);
            let known = Arc::new(known_hosts(daemon)?);
            let report = test_host_connection(&file, id, store, known, TEST_TIMEOUT)
                .await
                .map_err(map_err)?;
            to_value(&report)?
        }
        "hosts.publicKey" => {
            let host = find_host(daemon, required(param, "id")?)?;
            let info = host_public_key(&host, &key_store(daemon)?).map_err(map_err)?;
            public_key_json(&info)
        }
        "hosts.generateKey" => {
            let host = find_host(daemon, required(param, "id")?)?;
            let key_id = host
                .key_id()
                .map_err(map_err)?
                .ok_or_else(|| RpcError::invalid_params("host has no key_ref"))?;
            let store = key_store(daemon)?;
            if !store.has_key(&key_id) {
                store
                    .generate_and_store(&key_id, &format!("androidcode-{}", host.id))
                    .map_err(map_err)?;
            }
            let info = host_public_key(&host, &store).map_err(map_err)?;
            public_key_json(&info)
        }
        "hosts.connect" => crate::remote_hosts::connect(daemon, param).await?,
        "hosts.disconnect" => crate::remote_hosts::disconnect(daemon, param).await?,
        "sync.run" => crate::sync_termux_rpc::sync_run(daemon, param).await?,
        "termux.setup" => crate::sync_termux_rpc::termux_setup(daemon, param).await?,
        "proot.provision" => crate::runtime_settings::proot_provision(daemon, param).await?,
        m if m.starts_with("escalation.") => {
            crate::runtime_settings::escalation_call(daemon, m, param).await?
        }
        _ => return Err(RpcError::method_not_found(method)),
    };
    Ok(RpcValue::from_json(value))
}
