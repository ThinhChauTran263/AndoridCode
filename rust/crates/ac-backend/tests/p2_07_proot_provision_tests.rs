//! C14 / P2-07 wiring (RED first): `ProotLinuxBackend::provision` is the production caller of `OciPuller`.
//! It pulls the Debian image, places the rootfs where `ProotLayout` expects it and installs the guest
//! scripts. It never reports `Ready` by itself (that needs `ac-setup-debian` to write the marker) and it is
//! refused outright in the `play` flavor (I-1).

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use ac_backend::oci::{OciError, OciRegistry};
use ac_backend::proot::ProotLinuxBackend;
use ac_backend::{
    AndroidRuntimePaths, BackendErrorCode, BackendKind, BackendRouter, DistributionFlavor,
    ExecutionBackend, RuntimeBackendStatus,
};
use async_trait::async_trait;
use sha2::{Digest, Sha256};
use tar::{Builder, EntryType, Header};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn paths_in(root: &Path) -> AndroidRuntimePaths {
    AndroidRuntimePaths {
        app_id: "dev.androidcode.app.sideload".into(),
        files_dir: root.join("files"),
        cache_dir: root.join("cache"),
        native_lib_dir: root.join("lib"),
    }
}

fn digest_of(bytes: &[u8]) -> String {
    format!("sha256:{}", hex::encode(Sha256::digest(bytes)))
}

fn gz_layer(files: &[(&str, &[u8])]) -> TestResult<Vec<u8>> {
    let mut t: Builder<Vec<u8>> = Builder::new(Vec::new());
    for (path, data) in files {
        let mut h = Header::new_gnu();
        h.set_entry_type(EntryType::Regular);
        h.set_mode(0o644);
        h.set_size(data.len() as u64);
        h.set_uid(0);
        h.set_gid(0);
        h.set_mtime(0);
        t.append_data(&mut h, path, *data)?;
    }
    let tar = t.into_inner()?;
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(&tar)?;
    Ok(e.finish()?)
}

/// Locks a fake-registry mutex, surfacing poisoning as an `OciError` instead of panicking.
fn locked<T>(m: &Mutex<T>) -> Result<MutexGuard<'_, T>, OciError> {
    m.lock()
        .map_err(|e| OciError::Registry(format!("fake registry mutex poisoned: {e}")))
}

#[derive(Default)]
struct FakeRegistry {
    manifests: Mutex<HashMap<String, Vec<u8>>>,
    blobs: Mutex<HashMap<String, Vec<u8>>>,
    tamper: Mutex<Option<String>>,
    repos: Mutex<Vec<String>>,
}

#[async_trait]
impl OciRegistry for FakeRegistry {
    async fn fetch_manifest(&self, repository: &str, reference: &str) -> Result<Vec<u8>, OciError> {
        locked(&self.repos)?.push(repository.to_string());
        locked(&self.manifests)?
            .get(reference)
            .cloned()
            .ok_or_else(|| OciError::Registry(format!("404 manifest {reference}")))
    }

    async fn fetch_blob(
        &self,
        _repository: &str,
        digest: &str,
        dest: &Path,
        offset: u64,
    ) -> Result<(), OciError> {
        let mut bytes = locked(&self.blobs)?
            .get(digest)
            .cloned()
            .ok_or_else(|| OciError::Registry(format!("404 blob {digest}")))?;
        if locked(&self.tamper)?.as_deref() == Some(digest) {
            bytes[0] ^= 0xff;
        }
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dest)?;
        f.write_all(&bytes[offset as usize..])?;
        Ok(())
    }
}

/// Registers a one-layer image under tag `trixie-slim`; returns `(layer_digest)`.
fn registry_with_debian() -> TestResult<(Arc<FakeRegistry>, String)> {
    let layer = gz_layer(&[
        (
            "etc/os-release",
            b"PRETTY_NAME=\"Debian GNU/Linux 13 (trixie)\"\n",
        ),
        ("usr/bin/env", b"#!stub\n"),
    ])?;
    let layer_digest = digest_of(&layer);
    let config = br#"{"architecture":"arm64","os":"linux","config":{"Env":["PATH=/usr/bin"],"WorkingDir":"/","Cmd":["bash"],"User":"root"},"rootfs":{"type":"layers"}}"#.to_vec();
    let config_digest = digest_of(&config);
    let manifest = format!(
        r#"{{"schemaVersion":2,"mediaType":"application/vnd.oci.image.manifest.v1+json","config":{{"mediaType":"application/vnd.oci.image.config.v1+json","digest":"{config_digest}","size":{}}},"layers":[{{"mediaType":"application/vnd.oci.image.layer.v1.tar+gzip","digest":"{layer_digest}","size":{}}}]}}"#,
        config.len(),
        layer.len()
    )
    .into_bytes();
    let reg = FakeRegistry::default();
    locked(&reg.manifests)?.insert("trixie-slim".into(), manifest);
    {
        let mut b = locked(&reg.blobs)?;
        b.insert(config_digest, config);
        b.insert(layer_digest.clone(), layer);
    }
    Ok((Arc::new(reg), layer_digest))
}

const REPO: &str = "library/debian";
const TAG: &str = "trixie-slim";

#[tokio::test]
async fn provision_places_rootfs_installs_guest_scripts_and_is_not_ready_yet() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let backend = ProotLinuxBackend::new(paths_in(tmp.path()), DistributionFlavor::Sideload);
    let (reg, _) = registry_with_debian()?;

    backend.provision(reg.clone(), REPO, TAG).await?;

    let rootfs = backend.layout().rootfs();
    assert!(
        rootfs.join("etc/os-release").is_file(),
        "rootfs not placed at ProotLayout::rootfs()"
    );
    assert!(rootfs.join("usr/local/bin/ac-setup-debian").is_file());
    assert!(rootfs.join("usr/local/bin/ac-install").is_file());
    assert_eq!(locked(&reg.repos)?[0], REPO);
    // The setup marker is written by ac-setup-debian inside the guest, never by provision().
    assert!(!backend.layout().setup_marker().exists());
    assert!(
        matches!(
            backend.status().await,
            RuntimeBackendStatus::NeedsSetup { .. }
        ),
        "provisioned-but-not-setup must stay NeedsSetup, never a fake Ready"
    );
    Ok(())
}

#[tokio::test]
async fn provision_is_idempotent_and_replaces_a_stale_rootfs() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let backend = ProotLinuxBackend::new(paths_in(tmp.path()), DistributionFlavor::Sideload);
    let (reg, _) = registry_with_debian()?;
    backend.provision(reg.clone(), REPO, TAG).await?;
    fs::write(backend.layout().rootfs().join("stale"), b"x")?;

    backend.provision(reg, REPO, TAG).await?;

    assert!(backend.layout().rootfs().join("etc/os-release").is_file());
    assert!(!backend.layout().rootfs().join("stale").exists());
    Ok(())
}

#[tokio::test]
async fn provision_is_refused_in_play_and_touches_nothing() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let backend = ProotLinuxBackend::new(paths_in(tmp.path()), DistributionFlavor::Play);
    let (reg, _) = registry_with_debian()?;

    let Err(err) = backend.provision(reg.clone(), REPO, TAG).await else {
        return Err("expected provision to be refused in the play flavor".into());
    };

    assert_eq!(err.code(), Some(BackendErrorCode::NotAllowedInFlavor));
    assert!(
        locked(&reg.repos)?.is_empty(),
        "play must not even contact the registry (I-1)"
    );
    assert!(!tmp.path().join("files").exists());
    Ok(())
}

#[tokio::test]
async fn tampered_layer_fails_integrity_and_leaves_no_rootfs() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let backend = ProotLinuxBackend::new(paths_in(tmp.path()), DistributionFlavor::Sideload);
    let (reg, layer_digest) = registry_with_debian()?;
    *locked(&reg.tamper)? = Some(layer_digest);

    let Err(err) = backend.provision(reg, REPO, TAG).await else {
        return Err("expected IntegrityFailed for a tampered layer".into());
    };

    assert_eq!(
        err.code(),
        Some(BackendErrorCode::IntegrityFailed),
        "I-7: {err}"
    );
    assert!(!backend.layout().rootfs().exists());
    Ok(())
}

#[test]
fn router_enables_proot_only_for_sideload() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let paths = paths_in(tmp.path());
    let router = BackendRouter::new(paths.clone());
    assert!(router.resolve(BackendKind::ProotLinux).is_err());

    let Err(err) = router.enable_proot_linux(paths.clone(), DistributionFlavor::Play) else {
        return Err("expected enable_proot_linux to be refused in the play flavor".into());
    };
    assert_eq!(err.code(), Some(BackendErrorCode::NotAllowedInFlavor));
    assert!(router.resolve(BackendKind::ProotLinux).is_err());

    router.enable_proot_linux(paths, DistributionFlavor::Sideload)?;
    assert_eq!(
        router.resolve(BackendKind::ProotLinux)?.kind(),
        BackendKind::ProotLinux
    );
    Ok(())
}
