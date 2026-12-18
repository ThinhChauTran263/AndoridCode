//! C14 / P2-07 daemon wiring (RED first): the daemon is the production caller of
//! `ProotLinuxBackend::provision` -> `OciPuller`, reachable through the `proot.provision` RPC of the
//! `androidcode-extensions` channel. The registry is injected so the test needs no network; the RPC itself
//! always uses `HttpRegistry::docker_hub()`.

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use ac_backend::oci::{OciError, OciRegistry};
use ac_backend::{AndroidRuntimePaths, BackendErrorCode, BackendKind, RuntimeBackendStatus};
use ac_daemon::CoreDaemon;
use ac_zcode_bridge::{ChannelRouter, RpcValue};
use async_trait::async_trait;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tar::{Builder, EntryType, Header};
use tempfile::TempDir;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const CHANNEL: &str = "androidcode-extensions";

fn lock<T>(m: &Mutex<T>) -> TestResult<MutexGuard<'_, T>> {
    m.lock()
        .map_err(|e| -> Box<dyn std::error::Error> { format!("mutex poisoned: {e}").into() })
}

fn oci_lock<T>(m: &Mutex<T>) -> Result<MutexGuard<'_, T>, OciError> {
    m.lock()
        .map_err(|e| OciError::Registry(format!("mutex poisoned: {e}")))
}

fn new_daemon() -> TestResult<(TempDir, Arc<CoreDaemon>)> {
    let tmp = TempDir::new()?;
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app.sideload".into(),
        files_dir: tmp.path().join("files"),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: tmp.path().join("lib"),
    };
    let daemon = CoreDaemon::new(paths)?;
    Ok((tmp, daemon))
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
        *oci_lock(&self.contacted)? += 1;
        oci_lock(&self.manifests)?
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
        let bytes = oci_lock(&self.blobs)?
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

fn registry_with_debian() -> TestResult<Arc<FakeRegistry>> {
    let mut t: Builder<Vec<u8>> = Builder::new(Vec::new());
    let mut h = Header::new_gnu();
    h.set_entry_type(EntryType::Regular);
    h.set_mode(0o644);
    let body = b"PRETTY_NAME=\"Debian GNU/Linux 13 (trixie)\"\n";
    h.set_size(body.len() as u64);
    h.set_uid(0);
    h.set_gid(0);
    h.set_mtime(0);
    t.append_data(&mut h, "etc/os-release", &body[..])?;
    let tar = t.into_inner()?;
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(&tar)?;
    let layer = e.finish()?;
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
    lock(&reg.manifests)?.insert("trixie-slim".into(), manifest);
    {
        let mut b = lock(&reg.blobs)?;
        b.insert(config_digest, config);
        b.insert(layer_digest, layer);
    }
    Ok(Arc::new(reg))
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
async fn provision_proot_enables_the_backend_and_places_the_rootfs() -> TestResult {
    let (tmp, daemon) = new_daemon()?;
    assert!(daemon
        .backend_router
        .resolve(BackendKind::ProotLinux)
        .is_err());

    daemon
        .provision_proot(registry_with_debian()?, "library/debian", "trixie-slim")
        .await?;

    let rootfs = tmp
        .path()
        .join("files/proot/debian-trixie/rootfs/etc/os-release");
    assert!(rootfs.is_file(), "rootfs missing at {rootfs:?}");
    let backend = daemon.backend_router.resolve(BackendKind::ProotLinux)?;
    assert!(
        matches!(
            backend.status().await,
            RuntimeBackendStatus::NeedsSetup { .. }
        ),
        "provisioned but ac-setup-debian not run: must be NeedsSetup"
    );
    Ok(())
}

#[tokio::test]
async fn rpc_proot_provision_is_refused_for_play_without_touching_the_network_or_disk() -> TestResult
{
    let (tmp, daemon) = new_daemon()?;
    let router = ChannelRouter::new(daemon.clone());
    let Err(err) = rpc(&router, "proot.provision", json!({ "flavor": "play" })).await else {
        return Err("expected proot.provision to be refused for play".into());
    };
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
    Ok(())
}

#[tokio::test]
async fn provision_proot_in_play_daemon_state_is_refused_with_not_allowed_in_flavor() -> TestResult
{
    let (_tmp, daemon) = new_daemon()?;
    let reg = registry_with_debian()?;
    let Err(err) = daemon
        .provision_proot_for_flavor(
            ac_backend::DistributionFlavor::Play,
            reg.clone(),
            "library/debian",
            "trixie-slim",
        )
        .await
    else {
        return Err("expected provision_proot_for_flavor(Play) to be refused".into());
    };
    assert_eq!(err.code(), Some(BackendErrorCode::NotAllowedInFlavor));
    assert_eq!(
        *lock(&reg.contacted)?,
        0,
        "play must not contact the registry"
    );
    Ok(())
}
