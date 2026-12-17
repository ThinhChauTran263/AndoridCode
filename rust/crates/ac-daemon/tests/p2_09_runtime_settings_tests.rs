//! P2-09: RPC backing Settings -> Runtime Environments / Storage and the Phantom Killer banner.
//!
//! Every assertion compares against real state: `ExecutionBackend::status()` of the routed
//! backends, bytes written to real temp directories, and the supervisor threshold constants.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use ac_backend::AndroidRuntimePaths;
use ac_daemon::supervisor::{PROCESS_COUNT_BLOCK_THRESHOLD, PROCESS_COUNT_WARN_THRESHOLD};
use ac_daemon::CoreDaemon;
use ac_protocol::v1::{
    client_envelope, server_envelope, ClientEnvelope, RuntimeStatusRequest, RuntimeStatusResponse,
    ServerEnvelope, StorageClearRequest, StorageUsageRequest, StorageUsageResponse,
};
use tempfile::TempDir;

fn new_daemon() -> (TempDir, Arc<CoreDaemon>) {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("tempdir: {e:?}"));
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app".into(),
        files_dir: tmp.path().join("files"),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: tmp.path().join("lib"),
    };
    let daemon = CoreDaemon::new(paths).unwrap_or_else(|e| panic!("create daemon: {e:?}"));
    (tmp, daemon)
}

async fn call(daemon: &CoreDaemon, payload: client_envelope::Payload) -> ServerEnvelope {
    daemon
        .dispatch_envelope(ClientEnvelope {
            request_id: 7,
            payload: Some(payload),
        })
        .await
}

async fn runtime_status(daemon: &CoreDaemon, flavor: &str) -> RuntimeStatusResponse {
    let env = call(
        daemon,
        client_envelope::Payload::RuntimeStatus(RuntimeStatusRequest {
            flavor: flavor.into(),
        }),
    )
    .await;
    match env.payload {
        Some(server_envelope::Payload::RuntimeStatus(r)) => r,
        other => panic!("expected RuntimeStatus response, got {other:?}"),
    }
}

async fn storage_usage(daemon: &CoreDaemon) -> StorageUsageResponse {
    let env = call(
        daemon,
        client_envelope::Payload::StorageUsage(StorageUsageRequest {}),
    )
    .await;
    match env.payload {
        Some(server_envelope::Payload::StorageUsage(r)) => r,
        other => panic!("expected StorageUsage response, got {other:?}"),
    }
}

fn write_bytes(path: &Path, len: usize) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap_or_else(|e| panic!("mkdir: {e:?}"));
    }
    fs::write(path, vec![b'x'; len]).unwrap_or_else(|e| panic!("write: {e:?}"));
}

fn bytes_of(resp: &StorageUsageResponse, group: &str) -> u64 {
    resp.groups
        .iter()
        .find(|g| g.group_id == group)
        .unwrap_or_else(|| panic!("group {group} missing"))
        .bytes
}

#[tokio::test]
async fn play_flavor_never_lists_proot_local_pack_or_termux() {
    let (_tmp, daemon) = new_daemon();
    let resp = runtime_status(&daemon, "play").await;
    let kinds: BTreeSet<String> = resp.backends.iter().map(|b| b.kind.clone()).collect();
    for hidden in [
        "local_pack",
        "external_termux",
        "proot_linux",
        "local_kiri",
        "cloud_sandbox",
    ] {
        assert!(
            !kinds.contains(hidden),
            "play response must not contain {hidden}: {kinds:?}"
        );
    }
    for shown in ["avf_linux", "remote_ssh"] {
        assert!(kinds.contains(shown), "play must list {shown}: {kinds:?}");
    }
}

#[tokio::test]
async fn sideload_reports_real_status_proot_unavailable_avf_matches_backend() {
    let (_tmp, daemon) = new_daemon();
    let resp = runtime_status(&daemon, "sideload").await;

    let proot = resp
        .backends
        .iter()
        .find(|b| b.kind == "proot_linux")
        .unwrap_or_else(|| panic!("sideload lists proot_linux"));
    assert_eq!(
        proot.state, "unavailable",
        "PRoot must not be faked as ready"
    );
    assert!(!proot.detail.is_empty(), "unavailable must carry a reason");

    let avf = resp
        .backends
        .iter()
        .find(|b| b.kind == "avf_linux")
        .unwrap_or_else(|| panic!("avf listed"));
    // C1 (D-021): AVF deferred for v1 -> always unavailable, with a reason.
    assert_eq!(
        avf.state, "unavailable",
        "AVF must be reported Unavailable (C1)"
    );
    assert!(
        !avf.detail.is_empty(),
        "AVF unavailable must carry a reason"
    );
    assert!(
        !resp.backends.iter().any(|b| b.kind == "cloud_sandbox"),
        "Cloud must be hidden (C6)"
    );

    let ssh = resp
        .backends
        .iter()
        .find(|b| b.kind == "remote_ssh")
        .unwrap_or_else(|| panic!("ssh listed"));
    assert_eq!(ssh.state, "unavailable", "no remote host configured");
}

#[tokio::test]
async fn runtime_status_exposes_supervisor_thresholds() {
    let (_tmp, daemon) = new_daemon();
    let resp = runtime_status(&daemon, "play").await;
    assert_eq!(
        resp.process_warn_threshold as usize,
        PROCESS_COUNT_WARN_THRESHOLD
    );
    assert_eq!(
        resp.process_block_threshold as usize,
        PROCESS_COUNT_BLOCK_THRESHOLD
    );
    assert_eq!(
        resp.uid_process_count as usize,
        daemon.supervisor.snapshot().last_uid_process_count
    );
}

#[tokio::test]
async fn storage_usage_measures_real_directories() {
    let (tmp, daemon) = new_daemon();
    let files = tmp.path().join("files");
    let cache = tmp.path().join("cache");
    write_bytes(&files.join("linux/distros/debian/rootfs.bin"), 1000);
    write_bytes(&files.join("linux/images/img1/layer.bin"), 300);
    write_bytes(&files.join("linux/blobs/sha256-aa"), 200);
    write_bytes(&files.join("usr/bin/tool"), 500);
    write_bytes(&cache.join("packs/base.tar"), 100);
    write_bytes(&files.join("home/.local/share/pnpm/store/v3/f1"), 700);
    write_bytes(&files.join("home/projects/app/a.txt"), 40);
    write_bytes(&files.join("cache/npm-esm/blobs/ab/abcdef"), 2048);

    let resp = storage_usage(&daemon).await;
    assert_eq!(bytes_of(&resp, "rootfs"), 1000);
    assert_eq!(bytes_of(&resp, "oci_image"), 500);
    assert_eq!(bytes_of(&resp, "packs"), 600);
    assert_eq!(bytes_of(&resp, "pnpm_store"), 700);
    assert_eq!(bytes_of(&resp, "projects"), 40);
    assert!(bytes_of(&resp, "esm_cache") >= 2048);

    let esm = resp
        .groups
        .iter()
        .find(|g| g.group_id == "esm_cache")
        .unwrap_or_else(|| panic!("esm"));
    assert!(esm.clearable);
    let projects = resp
        .groups
        .iter()
        .find(|g| g.group_id == "projects")
        .unwrap_or_else(|| panic!("projects"));
    assert!(!projects.clearable, "user projects must never be clearable");

    #[cfg(unix)]
    assert!(resp.free_known && resp.total_bytes >= resp.free_bytes && resp.total_bytes > 0);
    #[cfg(not(unix))]
    assert!(
        !resp.free_known,
        "free space must not be fabricated when statvfs is unavailable"
    );
}

#[tokio::test]
async fn storage_clear_only_removes_esm_cache() {
    let (tmp, daemon) = new_daemon();
    let files = tmp.path().join("files");
    let blob = files.join("cache/npm-esm/blobs/ab/abcdef");
    let project_file = files.join("home/projects/app/a.txt");
    write_bytes(&blob, 512);
    write_bytes(&project_file, 40);

    let env = call(
        &daemon,
        client_envelope::Payload::StorageClear(StorageClearRequest {
            group_id: "esm_cache".into(),
        }),
    )
    .await;
    match env.payload {
        Some(server_envelope::Payload::Ack(a)) => assert!(a.ok, "clear esm_cache: {}", a.detail),
        other => panic!("expected ack, got {other:?}"),
    }
    assert!(!blob.exists(), "cached blob must be removed");

    for forbidden in [
        "projects",
        "rootfs",
        "packs",
        "pnpm_store",
        "oci_image",
        "nope",
    ] {
        let env = call(
            &daemon,
            client_envelope::Payload::StorageClear(StorageClearRequest {
                group_id: forbidden.into(),
            }),
        )
        .await;
        match env.payload {
            Some(server_envelope::Payload::Error(e)) => assert_eq!(e.code, "NOT_CLEARABLE"),
            other => panic!("{forbidden}: expected NOT_CLEARABLE, got {other:?}"),
        }
    }
    assert!(
        project_file.exists(),
        "project data must survive clear requests"
    );
}

/// C1 (D-021): AVF is deferred in v1. The UI row must be `unavailable` with the deferral reason,
/// never `needs_setup`/`ready`, in every flavor that lists it.
#[tokio::test]
async fn avf_is_reported_unavailable_with_deferral_reason_in_every_flavor() {
    let (_tmp, daemon) = new_daemon();
    for flavor in ["play", "sideload"] {
        let resp = runtime_status(&daemon, flavor).await;
        let avf = resp
            .backends
            .iter()
            .find(|b| b.kind == "avf_linux")
            .unwrap_or_else(|| panic!("{flavor}: avf_linux must still be listed"));
        assert_eq!(
            avf.state, "unavailable",
            "{flavor}: AVF must be unavailable"
        );
        assert!(
            avf.detail.contains("hoãn v1") && avf.detail.contains("Tầng 3 SSH thay thế"),
            "{flavor}: AVF reason must carry the deferral text, got {:?}",
            avf.detail
        );
        assert!(
            avf.steps.is_empty(),
            "{flavor}: no setup steps for a deferred backend"
        );
    }
}

/// C6 (D-021): Cloud is deferred in v1 and hidden from the Runtime settings in every flavor.
#[tokio::test]
async fn cloud_sandbox_is_hidden_in_every_flavor() {
    let (_tmp, daemon) = new_daemon();
    for flavor in ["play", "sideload"] {
        let resp = runtime_status(&daemon, flavor).await;
        assert!(
            resp.backends.iter().all(|b| b.kind != "cloud_sandbox"),
            "{flavor}: cloud_sandbox must not be listed"
        );
    }
}
