//! P2-10 (C4): `sync.run` (local-first sync over the connected host) and `termux.setup`
//! (sideload-only one-tap Termux `sshd` setup) methods of the `androidcode-extensions` channel.
//!
//! Files on both ends go through `WorkspaceFs` only (I-5): `LocalFs` on the device, `SftpFs` on the host.

use std::path::PathBuf;

use ac_backend::sync::{sync_local_first, SshSha256Hasher, SyncReport};
use ac_backend::termux::{
    termux_setup_command, TermuxRunCommand, RUN_COMMAND_PERMISSION, TERMUX_DEFAULT_PREFIX,
    TERMUX_PACKAGE, TERMUX_SSHD_DEFAULT_PORT,
};
use ac_backend::{LocalFs, RuntimeConfig, SftpFs, SyncMode, WsPath};
use ac_zcode_bridge::RpcError;
use serde_json::{json, Value};

use crate::hosts_rpc::{key_store, map_err, required};
use crate::remote_hosts::require_sideload;
use crate::CoreDaemon;

/// Key id (inside the AES-GCM keystore) of the device key authorised in Termux `authorized_keys`.
const TERMUX_KEY_ID: &str = "termux-sshd";

fn names(paths: &[WsPath]) -> Vec<&str> {
    paths.iter().map(WsPath::as_str).collect()
}

fn report_json(r: &SyncReport) -> Value {
    let conflicts: Vec<Value> = r
        .conflicts
        .iter()
        .map(|c| {
            json!({
                "path": c.path.as_str(),
                "conflictCopy": c.conflict_copy.as_str(),
                "hostDeleted": c.host_deleted,
            })
        })
        .collect();
    json!({
        "pushed": names(&r.pushed),
        "pulled": names(&r.pulled),
        "deletedHost": names(&r.deleted_host),
        "deletedLocal": names(&r.deleted_local),
        "conflicts": conflicts,
        "unchanged": r.unchanged,
        "hostHasher": r.host_hasher,
        "hostHashBatches": r.host_hash_batches,
    })
}

fn sync_err(code: &str, message: impl Into<String>) -> RpcError {
    RpcError::with_code("SyncError", message, code)
}

/// `sync.run { workspaceId, hostId? }`: one local-first pass for a `local-first` workspace.
pub async fn sync_run(daemon: &CoreDaemon, param: &Value) -> Result<Value, RpcError> {
    let ws_id = required(param, "workspaceId")?;
    let rec = daemon
        .storage
        .get_workspace(ws_id)
        .map_err(|e| RpcError::internal(e.to_string()))?
        .ok_or_else(|| RpcError::invalid_params(format!("unknown workspace `{ws_id}`")))?;
    let local = LocalFs::new(PathBuf::from(&rec.root_path));
    let cfg = RuntimeConfig::load(&local).await.map_err(map_err)?;
    if cfg.runtime.sync_mode != SyncMode::LocalFirst {
        return Err(sync_err(
            "SYNC_MODE",
            format!("workspace `{ws_id}` is remote-first; set sync_mode = \"local-first\" in .androidcode/runtime.toml"),
        ));
    }
    let host_id = param.get("hostId").and_then(Value::as_str);
    let target = daemon
        .remote_hosts
        .target_for(ws_id, host_id)
        .await
        .ok_or_else(|| {
            sync_err(
                "SETUP_REQUIRED",
                format!("no connected host for workspace `{ws_id}`; call hosts.connect first"),
            )
        })?;
    let host_fs = SftpFs::new(target.core.clone(), target.root.clone());
    let hasher = SshSha256Hasher::new(target.core, target.root);
    let report = sync_local_first(&local, &host_fs, &hasher)
        .await
        .map_err(|e| sync_err("SYNC_FAILED", e.to_string()))?;
    Ok(report_json(&report))
}

/// `termux.setup { flavor }`: device public key + the one-tap Termux command and RUN_COMMAND specs.
pub async fn termux_setup(daemon: &CoreDaemon, param: &Value) -> Result<Value, RpcError> {
    require_sideload(param)?;
    let store = key_store(daemon)?;
    if !store.has_key(TERMUX_KEY_ID) {
        store
            .generate_and_store(TERMUX_KEY_ID, "androidcode-termux")
            .map_err(map_err)?;
    }
    let public_key = store.read_public_key(TERMUX_KEY_ID).map_err(map_err)?;
    let public_key = public_key.trim();
    let setup_command = termux_setup_command(public_key).map_err(map_err)?;
    let spec = |c: &TermuxRunCommand| {
        serde_json::to_value(c).map_err(|e| RpcError::internal(e.to_string()))
    };
    Ok(json!({
        "publicKeyOpenssh": public_key,
        "setupCommand": setup_command,
        "startSshd": spec(&TermuxRunCommand::start_sshd(TERMUX_DEFAULT_PREFIX))?,
        "versionProbe": spec(&TermuxRunCommand::version_probe(TERMUX_DEFAULT_PREFIX))?,
        "sshPort": TERMUX_SSHD_DEFAULT_PORT,
        "package": TERMUX_PACKAGE,
        "permission": RUN_COMMAND_PERMISSION,
    }))
}
