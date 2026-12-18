//! C14 / P2-07 daemon wiring (RED first): the daemon is the production caller of
//! `ProotLinuxBackend::provision` -> `OciPuller`, reachable through the `proot.provision` RPC of the
//! `androidcode-extensions` channel. The registry is injected so the test needs no network; the RPC itself
//! always uses `HttpRegistry::docker_hub()`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};

use ac_backend::oci::{OciError, OciRegistry};
use ac_backend::{AndroidRuntimePaths, BackendErrorCode, BackendKind, RuntimeBackendStatus};
use ac_daemon::CoreDaemon;
use ac_zcode_bridge::{ChannelRouter, RpcValue};
use async_trait::async_trait;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tar::{Builder, EntryType, Header};
use tempfile::TempDir;

const CHANNEL: &str = "androidcode-extensions";

fn new_daemon() -> (TempDir, Arc<CoreDaemon>) {
    let tmp = TempDir::new().unwrap();
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app.sideload".into(),
        files_dir: tmp.path().join("files"),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: tmp.path().join("lib"),
    };
    (tmp, CoreDaemon::new(paths).unwrap())
}

fn digest_of(bytes: &[u8]) -> String {
    format!("sha256:{}", hex::encode(Sha256::digest(bytes)))
}

#[derive(Default)]
struct FakeRegistry {
    manifests: Mutex<HashMap<String, Vec<u8>>>,
    blobs: Mutex<HashMap<String, Vec<u8>>>,
    contacted: Mutex<u32>,
}

#[async_trait]
impl OciRegistry for FakeRegistry {
    async fn fetch_manifest(&self, _r: &str, reference: &str) -> Result<Vec<u8>, OciError> {
        *self.contacted.lock().unwrap() += 1;
        self.manifests
            .lock()
            .unwrap()
            .get(reference)
            .cloned()
            .ok_or_else(|| OciError::Registry(format!("404 manifest {reference}")))
    }

    async fn fetch_blob(
        &self,
        _r: &str,
        digest: &str,
        dest: &Path,
        offset: u64,
    ) -> Result<(), OciError> {
        let bytes = self
            .blobs
            .lock()
            .unwrap()
            .get(digest)
            .cloned()
            .ok_or_else(|| OciError::Registry(format!("404 blob {digest}")))?;
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dest)?;
        f.write_all(&bytes[offset as usize..])?;
        Ok(())
    }
}

fn registry_with_debian() -> Arc<FakeRegistry> {
    let mut t: Builder<Vec<u8>> = Builder::new(Vec::new());
    let mut h = Header::new_gnu();
    h.set_entry_type(EntryType::Regular);
    h.set_mode(0o644);
    let body = b"PRETTY_NAME=\"Debian GNU/Linux 13 (trixie)\"\n";
    h.set_size(body.len() as u64);
    h.set_uid(0);
    h.set_gid(0);
    h.set_mtime(0);
    t.append_data(&mut h, "etc/os-release", &body[..]).unwrap();
    let tar = t.into_inner().unwrap();
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(&tar).unwrap();
    let layer = e.finish().unwrap();
    let layer_digest = digest_of(&layer);
    let config = br#"{"architecture":"arm64","os":"linux","config":{"Env":[],"WorkingDir":"/","Cmd":["bash"],"User":"root"},"rootfs":{"type":"layers"}}"#.to_vec();
    let config_digest = digest_of(&config);
    let manifest = format!(
        r#"{{"schemaVersion":2,"mediaType":"application/vnd.oci.image.manifest.v1+json","config":{{"mediaType":"application/vnd.oci.image.config.v1+json","digest":"{config_digest}","size":{}}},"layers":[{{"mediaType":"application/vnd.oci.image.layer.v1.tar+gzip","digest":"{layer_digest}","size":{}}}]}}"#,
        config.len(),
        layer.len()
    )
    .into_bytes();
    let reg = FakeRegistry::default();
    reg.manifests
        .lock()
        .unwrap()
        .insert("trixie-slim".into(), manifest);
    {
        let mut b = reg.blobs.lock().unwrap();
        b.insert(config_digest, config);
        b.insert(layer_digest, layer);
    }
    Arc::new(reg)
}

async fn rpc(
    router: &ChannelRouter,
    method: &str,
    param: Value,
) -> Result<Value, (String, String)> {
    match router
        .call(CHANNEL, method, vec![RpcValue::from_json(param)])
        .await
    {
        Ok(v) => Ok(v.into_json()),
        Err(e) => Err((
            e.payload
                .code
                .as_ref()
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            e.payload.message.clone(),
        )),
    }
}

#[tokio::test]
async fn provision_proot_enables_the_backend_and_places_the_rootfs() {
    let (tmp, daemon) = new_daemon();
    assert!(daemon
        .backend_router
        .resolve(BackendKind::ProotLinux)
        .is_err());

    daemon
        .provision_proot(registry_with_debian(), "library/debian", "trixie-slim")
        .await
        .unwrap();

    let rootfs = tmp
        .path()
        .join("files/proot/debian-trixie/rootfs/etc/os-release");
    assert!(rootfs.is_file(), "rootfs missing at {rootfs:?}");
    let backend = daemon
        .backend_router
        .resolve(BackendKind::ProotLinux)
        .unwrap();
    assert!(
        matches!(
            backend.status().await,
            RuntimeBackendStatus::NeedsSetup { .. }
        ),
        "provisioned but ac-setup-debian not run: must be NeedsSetup"
    );
}

#[tokio::test]
async fn rpc_proot_provision_is_refused_for_play_without_touching_the_network_or_disk() {
    let (tmp, daemon) = new_daemon();
    let router = ChannelRouter::new(daemon.clone());
    let err = rpc(&router, "proot.provision", json!({ "flavor": "play" }))
        .await
        .unwrap_err();
    assert!(
        err.1.contains("sideload"),
        "error must say sideload-only (I-1): {err:?}"
    );
    assert!(daemon
        .backend_router
        .resolve(BackendKind::ProotLinux)
        .is_err());
    assert!(!tmp.path().join("files/proot").exists());
    assert!(!tmp.path().join("files/linux").exists());
}

#[tokio::test]
async fn provision_proot_in_play_daemon_state_is_refused_with_not_allowed_in_flavor() {
    let (_tmp, daemon) = new_daemon();
    let reg = registry_with_debian();
    let err = daemon
        .provision_proot_for_flavor(
            ac_backend::DistributionFlavor::Play,
            reg.clone(),
            "library/debian",
            "trixie-slim",
        )
        .await
        .unwrap_err();
    assert_eq!(err.code(), Some(BackendErrorCode::NotAllowedInFlavor));
    assert_eq!(
        *reg.contacted.lock().unwrap(),
        0,
        "play must not contact the registry"
    );
}
