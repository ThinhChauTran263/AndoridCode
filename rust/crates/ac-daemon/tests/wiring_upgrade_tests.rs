use std::sync::Arc;
use std::time::Duration;

use ac_backend::{AndroidRuntimePaths, PackInstaller, PackManifest};
use ac_daemon::CoreDaemon;
use ac_protocol::v1::{
    client_envelope, server_envelope, ClientEnvelope, HelloRequest, PackInstallRequest,
    PackStatusListRequest, ServerEnvelope,
};
use ac_protocol::{read_frame, write_frame, PROTOCOL_VERSION};
use base64::Engine;
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tokio::net::{TcpListener, TcpStream};
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn live_pty_output_broadcasts_dev_server_ports_over_ipc() {
    let tmp = TempDir::new().expect("tempdir");
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app".into(),
        files_dir: tmp.path().join("files"),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: tmp.path().join("lib"),
    };
    let daemon = CoreDaemon::new(paths).expect("daemon");
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let shutdown = CancellationToken::new();

    let d_clone = Arc::clone(&daemon);
    let s_clone = shutdown.clone();
    tokio::spawn(async move {
        let _ = d_clone.serve_tcp(listener, s_clone).await;
    });

    let mut stream = TcpStream::connect(addr).await.expect("connect");
    write_frame(
        &mut stream,
        &ClientEnvelope {
            request_id: 1,
            payload: Some(client_envelope::Payload::Hello(HelloRequest {
                protocol_version: PROTOCOL_VERSION,
                client_build: "port-test".into(),
            })),
        },
    )
    .await
    .expect("hello");
    let _ack: ServerEnvelope = read_frame(&mut stream).await.expect("ack");

    // Simulate PTY output emitting a Vite dev server banner
    let detected = daemon
        .pty_manager
        .feed_output_for_ports("ws-vite", b"  VITE v6.0.0  ready in 180 ms\n  Local: http://localhost:5173/\n");
    assert_eq!(detected.len(), 1);
    assert_eq!(detected[0].port, 5173);

    // Connected IPC client must receive unsolicited DevServerPortsUpdated broadcast!
    let unsolicited: ServerEnvelope =
        tokio::time::timeout(Duration::from_secs(3), read_frame(&mut stream))
            .await
            .expect("timeout")
            .expect("frame");
    match unsolicited.payload {
        Some(server_envelope::Payload::DevServerPorts(ev)) => {
            assert_eq!(ev.workspace_id, "ws-vite");
            assert_eq!(ev.ports.len(), 1);
            assert_eq!(ev.ports[0].port, 5173);
            assert_eq!(ev.ports[0].url, "http://127.0.0.1:5173/");
        }
        other => panic!("expected DevServerPortsUpdated broadcast, got {other:?}"),
    }

    shutdown.cancel();
}

#[tokio::test]
async fn pack_install_rpc_verifies_ed25519_extracts_and_rejects_tampered() {
    let tmp = TempDir::new().expect("tempdir");
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app".into(),
        files_dir: tmp.path().join("files"),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: tmp.path().join("lib"),
    };
    let daemon = CoreDaemon::new(paths.clone()).expect("daemon");

    // Generate deterministic Ed25519 signing key & install its pubkey into files/pack-pubkey.hex
    let signing_key = SigningKey::from_bytes(&[7u8; 32]);
    let pubkey_hex = hex::encode(signing_key.verifying_key().to_bytes());
    std::fs::write(paths.files_dir.join("pack-pubkey.hex"), &pubkey_hex).expect("write pubkey");

    // Build a real .tar.zst runtime pack containing bin/demo-tool
    let archive_path = tmp.path().join("base-1.0.0.tar.zst");
    {
        let file = std::fs::File::create(&archive_path).expect("create zst");
        let encoder = zstd::stream::write::Encoder::new(file, 3).expect("zstd");
        let mut tar_builder = tar::Builder::new(encoder);
        let payload = b"#!/system/bin/sh\necho ok\n";
        let mut header = tar::Header::new_gnu();
        header.set_size(payload.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        tar_builder
            .append_data(&mut header, "bin/demo-tool", &payload[..])
            .expect("append");
        let encoder = tar_builder.into_inner().expect("finish tar");
        encoder.finish().expect("finish zstd");
    }

    let archive_bytes = std::fs::read(&archive_path).expect("read zst");
    let sha256 = hex::encode(Sha256::digest(&archive_bytes));

    let mut manifest = PackManifest {
        pack_name: "base".into(),
        version: "1.0.0".into(),
        abi: "arm64-v8a".into(),
        sha256,
        ed25519_signature_b64: String::new(),
        download_url: archive_path.to_string_lossy().into(),
        size_bytes: archive_bytes.len() as u64,
    };
    let sig = signing_key.sign(&PackInstaller::canonical_signing_payload(&manifest));
    manifest.ed25519_signature_b64 = base64::engine::general_purpose::STANDARD.encode(sig.to_bytes());

    let manifest_path = tmp.path().join("base-manifest.json");
    std::fs::write(
        &manifest_path,
        serde_json::to_string_pretty(&manifest).expect("json"),
    )
    .expect("write manifest");

    // 1. Valid signed pack installs atomically into $PREFIX and records installed status in SQLite
    let resp = daemon
        .dispatch_envelope(ClientEnvelope {
            request_id: 10,
            payload: Some(client_envelope::Payload::PackInstall(PackInstallRequest {
                pack_name: "base".into(),
                manifest_url_override: manifest_path.to_string_lossy().into(),
            })),
        })
        .await;
    match resp.payload {
        Some(server_envelope::Payload::PackInstallProgress(p)) => {
            assert_eq!(p.stage, "installed", "err={}", p.error_message);
            assert!(p.error_message.is_empty());
        }
        other => panic!("expected PackInstallProgress installed, got {other:?}"),
    }
    assert!(paths.prefix_dir().join("bin/demo-tool").exists());

    let status_resp = daemon
        .dispatch_envelope(ClientEnvelope {
            request_id: 11,
            payload: Some(client_envelope::Payload::PackStatusList(
                PackStatusListRequest {},
            )),
        })
        .await;
    let Some(server_envelope::Payload::PackStatusList(list)) = status_resp.payload else {
        panic!("expected pack list");
    };
    let base_pack = list
        .packs
        .iter()
        .find(|p| p.pack_name == "base")
        .expect("base pack");
    assert_eq!(base_pack.install_state, "installed");
    assert!(base_pack.signature_verified);

    // 2. Tampered signature must fail cleanly and NOT overwrite
    let mut bad_manifest = manifest.clone();
    bad_manifest.pack_name = "node".into();
    let bad_path = tmp.path().join("bad-manifest.json");
    std::fs::write(
        &bad_path,
        serde_json::to_string(&bad_manifest).expect("json"),
    )
    .expect("write bad");
    let bad_resp = daemon
        .dispatch_envelope(ClientEnvelope {
            request_id: 12,
            payload: Some(client_envelope::Payload::PackInstall(PackInstallRequest {
                pack_name: "node".into(),
                manifest_url_override: bad_path.to_string_lossy().into(),
            })),
        })
        .await;
    match bad_resp.payload {
        Some(server_envelope::Payload::PackInstallProgress(p)) => {
            assert_eq!(p.stage, "failed");
            assert!(p.error_message.contains("Ed25519"));
        }
        other => panic!("expected failed PackInstallProgress, got {other:?}"),
    }
}

#[test]
fn starter_workspace_provisioning_is_idempotent() {
    let tmp = TempDir::new().expect("tempdir");
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app".into(),
        files_dir: tmp.path().join("files"),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: tmp.path().join("lib"),
    };
    let daemon = CoreDaemon::new(paths).expect("daemon");
    let first = daemon.ensure_starter_workspace().expect("first");
    assert!(first.is_some());
    let second = daemon.ensure_starter_workspace().expect("second");
    assert!(second.is_none());

    let workspaces = daemon.storage.list_workspaces().expect("list");
    assert_eq!(workspaces.len(), 1);
    let root = std::path::PathBuf::from(&workspaces[0].root_path);
    assert!(root.join("src/index.ts").is_file());
    assert!(root.join("src/main.py").is_file());
    assert!(root.join(".androidcode/rules/coding.md").is_file());
}
