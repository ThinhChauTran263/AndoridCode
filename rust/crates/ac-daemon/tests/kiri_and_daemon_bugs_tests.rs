use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ac_backend::{
    AndroidRuntimePaths, BackendError, BackendKind as CoreBackendKind, CommandSpec,
    KiriContainerConfig, LocalKiriBackend, PackInstaller, PackManifest, ProcessLimits,
};
use ac_daemon::CoreDaemon;
use ac_protocol::v1::{
    client_envelope, server_envelope, session_event, ApiFormat, AuthMode, BackendKind,
    ClientEnvelope, GitStatusRequest, HelloRequest, PackInstallRequest, PromptSubmitRequest,
    ProviderProfile, ProviderProfileUpsertRequest, PtyCreateRequest, PtyResizeRequest,
    ServerEnvelope, SessionCreateRequest, SubscribeRequest, WorkspaceCreateRequest,
};
use ac_protocol::{read_frame, write_frame, PROTOCOL_VERSION};
use base64::Engine;
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tokio::net::{TcpListener, TcpStream};
use tokio_util::sync::CancellationToken;

fn create_mock_kiri(dir: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let script = dir.join("daemon-mock-kiri.cmd");
        let body = "\
@echo off
if \"%~1\"==\"--version\" (
  echo kiri 1.2.0-daemon-mock
  exit /b 0
)
echo DAEMON_KIRI_RAN=%*
exit /b 0
";
        std::fs::write(&script, body).expect("write daemon-mock-kiri.cmd");
        script
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let script = dir.join("daemon-mock-kiri");
        let body = "\
#!/bin/sh
if [ \"$1\" = \"--version\" ]; then
  echo \"kiri 1.2.0-daemon-mock\"
  exit 0
fi
echo \"DAEMON_KIRI_RAN=$*\"
exit 0
";
        std::fs::write(&script, body).expect("write daemon-mock-kiri");
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))
            .expect("chmod daemon-mock-kiri");
        script
    }
}

fn new_daemon(tmp: &TempDir) -> Arc<CoreDaemon> {
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app".into(),
        files_dir: tmp.path().join("files"),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: tmp.path().join("lib"),
    };
    CoreDaemon::new(paths).expect("create daemon")
}

#[tokio::test]
async fn daemon_routes_workspace_commands_via_backend_router_and_real_mock_kiri() {
    let tmp = TempDir::new().expect("tempdir");
    let daemon = new_daemon(&tmp);
    let mock_kiri = create_mock_kiri(tmp.path());

    daemon.configure_local_kiri(Some(LocalKiriBackend::new(KiriContainerConfig {
        enabled: true,
        binary_path: mock_kiri.to_string_lossy().into_owned(),
        image: "debian:bookworm-slim".into(),
        network_enabled: false,
        memory_limit_mb: Some(256),
    })));
    daemon.backend_router.set_prefer_local_kiri_for_avf(true);

    // Create 3 workspaces with distinct backend kinds via RPC
    let ws_local = daemon
        .dispatch_envelope(ClientEnvelope {
            request_id: 1,
            payload: Some(client_envelope::Payload::WorkspaceCreate(
                WorkspaceCreateRequest {
                    name: "Local WS".into(),
                    root_path: String::new(),
                    backend_kind: BackendKind::LocalPack as i32,
                },
            )),
        })
        .await;
    let Some(server_envelope::Payload::WorkspaceInfo(ws_local_info)) = ws_local.payload else {
        panic!("expected WorkspaceInfo for local");
    };

    let ws_avf = daemon
        .dispatch_envelope(ClientEnvelope {
            request_id: 2,
            payload: Some(client_envelope::Payload::WorkspaceCreate(
                WorkspaceCreateRequest {
                    name: "AVF Kiri WS".into(),
                    root_path: String::new(),
                    backend_kind: BackendKind::AvfLinux as i32,
                },
            )),
        })
        .await;
    let Some(server_envelope::Payload::WorkspaceInfo(ws_avf_info)) = ws_avf.payload else {
        panic!("expected WorkspaceInfo for avf");
    };

    let ws_ssh = daemon
        .dispatch_envelope(ClientEnvelope {
            request_id: 3,
            payload: Some(client_envelope::Payload::WorkspaceCreate(
                WorkspaceCreateRequest {
                    name: "Remote SSH WS".into(),
                    root_path: String::new(),
                    backend_kind: BackendKind::RemoteSsh as i32,
                },
            )),
        })
        .await;
    let Some(server_envelope::Payload::WorkspaceInfo(ws_ssh_info)) = ws_ssh.payload else {
        panic!("expected WorkspaceInfo for ssh");
    };

    // 1. Verify LocalPack routes to LocalPack
    let (_rec_lp, be_lp) = daemon
        .resolve_workspace_backend(&ws_local_info.id)
        .expect("resolve local");
    assert_eq!(be_lp.kind(), CoreBackendKind::LocalPack);

    // 2. Verify AvfLinux routes to real LocalKiriBackend and executes mock kiri script
    let (rec_avf, be_avf) = daemon
        .resolve_workspace_backend(&ws_avf_info.id)
        .expect("resolve avf");
    assert_eq!(be_avf.kind(), CoreBackendKind::LocalKiri);
    let out = be_avf
        .exec_command(
            CommandSpec {
                program: "npm".into(),
                args: vec!["test".into()],
                cwd: PathBuf::from(&rec_avf.root_path),
                extra_env: BTreeMap::new(),
                timeout: Duration::from_secs(10),
                limits: ProcessLimits::default(),
            },
            CancellationToken::new(),
        )
        .await
        .expect("avf kiri exec");
    assert_eq!(out.exit_code, 0);
    assert!(out.stdout.contains("DAEMON_KIRI_RAN=run --rm -v"));
    assert!(out.stdout.contains("--network=none"));
    assert!(out.stdout.contains("--memory=256m"));
    assert!(out.stdout.contains("npm test"));

    // 3. Verify unconfigured RemoteSsh fails closed (NEVER silently executes on LocalPack)
    let (rec_ssh, be_ssh) = daemon
        .resolve_workspace_backend(&ws_ssh_info.id)
        .expect("resolve ssh");
    let ssh_exec = be_ssh
        .exec_command(
            CommandSpec {
                program: "git".into(),
                args: vec!["status".into()],
                cwd: PathBuf::from(&rec_ssh.root_path),
                extra_env: BTreeMap::new(),
                timeout: Duration::from_secs(5),
                limits: ProcessLimits::default(),
            },
            CancellationToken::new(),
        )
        .await;
    assert!(matches!(ssh_exec, Err(BackendError::Unavailable(_))));

    // Also verify GitStatus RPC on unconfigured RemoteSsh surfaces GIT_ERROR instead of silently falling back
    let git_resp = daemon
        .dispatch_envelope(ClientEnvelope {
            request_id: 4,
            payload: Some(client_envelope::Payload::GitStatus(GitStatusRequest {
                workspace_id: ws_ssh_info.id.clone(),
            })),
        })
        .await;
    match git_resp.payload {
        Some(server_envelope::Payload::Error(err)) => {
            assert_eq!(err.code, "GIT_ERROR");
            assert!(
                err.message.to_ascii_lowercase().contains("unavailable")
                    || err.message.to_ascii_lowercase().contains("remote ssh"),
                "unexpected git error message: {}",
                err.message
            );
        }
        other => panic!("expected GIT_ERROR for unconfigured RemoteSsh, got {other:?}"),
    }

    // 4. Verify daemon exposes live backend & Kiri diagnostic info
    let statuses = daemon.probe_backends().await;
    let kiri_st = statuses
        .iter()
        .find(|s| s.kind == CoreBackendKind::LocalKiri)
        .expect("LocalKiri status");
    assert!(kiri_st.available);
    assert!(kiri_st.version_or_detail.contains("kiri 1.2.0-daemon-mock"));

    let diag_json = daemon.backend_diagnostics_json().await;
    assert!(diag_json.contains("local_kiri"));
    assert!(diag_json.contains("kiri 1.2.0-daemon-mock"));
}

#[tokio::test]
async fn daemon_concurrent_ensure_session_handle_spawns_single_actor() {
    let tmp = TempDir::new().expect("tempdir");
    let daemon = new_daemon(&tmp);

    daemon.put_secret("cred_conc", "demo-token".into());
    let _ = daemon
        .dispatch_envelope(ClientEnvelope {
            request_id: 1,
            payload: Some(client_envelope::Payload::ProviderProfileUpsert(
                ProviderProfileUpsertRequest {
                    profile: Some(ProviderProfile {
                        id: "prof-conc".into(),
                        preset_id: "anthropic".into(),
                        display_name: "Anthropic".into(),
                        base_url: "https://api.anthropic.com".into(),
                        api_format: ApiFormat::AnthropicMessages as i32,
                        auth_mode: AuthMode::ApiKey as i32,
                        credential_ref: "cred_conc".into(),
                        selected_model_id: "claude-sonnet-5-5".into(),
                        enabled: true,
                        is_default: true,
                        models: Vec::new(),
                        extra_headers: std::collections::HashMap::new(),
                        has_secret_stored: false,
                    }),
                },
            )),
        })
        .await;

    let ws_resp = daemon
        .dispatch_envelope(ClientEnvelope {
            request_id: 2,
            payload: Some(client_envelope::Payload::WorkspaceCreate(
                WorkspaceCreateRequest {
                    name: "Conc WS".into(),
                    root_path: String::new(),
                    backend_kind: BackendKind::LocalPack as i32,
                },
            )),
        })
        .await;
    let Some(server_envelope::Payload::WorkspaceInfo(ws)) = ws_resp.payload else {
        panic!("expected workspace");
    };

    let sess_resp = daemon
        .dispatch_envelope(ClientEnvelope {
            request_id: 3,
            payload: Some(client_envelope::Payload::SessionCreate(
                SessionCreateRequest {
                    workspace_id: ws.id,
                    provider_profile_id: "prof-conc".into(),
                    model_id: "claude-sonnet-5-5".into(),
                    title: "Concurrent".into(),
                },
            )),
        })
        .await;
    let Some(server_envelope::Payload::SessionInfo(sess)) = sess_resp.payload else {
        panic!("expected session");
    };

    // Evict cached actor so all concurrent callers race to initialize it
    daemon.shutdown_sessions().await;
    assert!(daemon.sessions.read().await.is_empty());

    let mut tasks = Vec::new();
    for _ in 0..8 {
        let d = Arc::clone(&daemon);
        let sid = sess.id.clone();
        tasks.push(tokio::spawn(async move {
            d.ensure_session_handle(&sid).await
        }));
    }
    for t in tasks {
        t.await.expect("join").expect("ensure handle");
    }
    assert_eq!(daemon.sessions.read().await.len(), 1);
    daemon.shutdown_sessions().await;
}

#[tokio::test]
async fn daemon_resubscribe_deduplicates_events_and_abrupt_disconnect_stays_healthy() {
    let tmp = TempDir::new().expect("tempdir");
    let daemon = new_daemon(&tmp);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let shutdown = CancellationToken::new();

    let d_srv = Arc::clone(&daemon);
    let s_srv = shutdown.clone();
    tokio::spawn(async move {
        let _ = d_srv.serve_tcp(listener, s_srv).await;
    });

    // Setup provider, workspace, and session
    daemon.put_secret("cred_dedup", "demo-token".into());
    let _ = daemon
        .dispatch_envelope(ClientEnvelope {
            request_id: 1,
            payload: Some(client_envelope::Payload::ProviderProfileUpsert(
                ProviderProfileUpsertRequest {
                    profile: Some(ProviderProfile {
                        id: "prof-dedup".into(),
                        preset_id: "anthropic".into(),
                        display_name: "Anthropic".into(),
                        base_url: "https://api.anthropic.com".into(),
                        api_format: ApiFormat::AnthropicMessages as i32,
                        auth_mode: AuthMode::ApiKey as i32,
                        credential_ref: "cred_dedup".into(),
                        selected_model_id: "claude-sonnet-5-5".into(),
                        enabled: true,
                        is_default: true,
                        models: Vec::new(),
                        extra_headers: std::collections::HashMap::new(),
                        has_secret_stored: false,
                    }),
                },
            )),
        })
        .await;
    let ws_resp = daemon
        .dispatch_envelope(ClientEnvelope {
            request_id: 2,
            payload: Some(client_envelope::Payload::WorkspaceCreate(
                WorkspaceCreateRequest {
                    name: "Dedup WS".into(),
                    root_path: String::new(),
                    backend_kind: BackendKind::LocalPack as i32,
                },
            )),
        })
        .await;
    let Some(server_envelope::Payload::WorkspaceInfo(ws)) = ws_resp.payload else {
        panic!("expected ws");
    };
    let sess_resp = daemon
        .dispatch_envelope(ClientEnvelope {
            request_id: 3,
            payload: Some(client_envelope::Payload::SessionCreate(
                SessionCreateRequest {
                    workspace_id: ws.id,
                    provider_profile_id: "prof-dedup".into(),
                    model_id: "claude-sonnet-5-5".into(),
                    title: "Dedup".into(),
                },
            )),
        })
        .await;
    let Some(server_envelope::Payload::SessionInfo(sess)) = sess_resp.payload else {
        panic!("expected sess");
    };

    // Connect client, handshake, and Subscribe TWICE to the same session
    let mut stream = TcpStream::connect(addr).await.expect("connect");
    write_frame(
        &mut stream,
        &ClientEnvelope {
            request_id: 1,
            payload: Some(client_envelope::Payload::Hello(HelloRequest {
                protocol_version: PROTOCOL_VERSION,
                client_build: "dedup-test".into(),
            })),
        },
    )
    .await
    .expect("hello");
    let _ack: ServerEnvelope = read_frame(&mut stream).await.expect("hello ack");

    for req_id in [2u64, 3u64] {
        write_frame(
            &mut stream,
            &ClientEnvelope {
                request_id: req_id,
                payload: Some(client_envelope::Payload::Subscribe(SubscribeRequest {
                    session_id: sess.id.clone(),
                    after_seq_id: 0,
                })),
            },
        )
        .await
        .expect("sub");
        let sub_ack: ServerEnvelope = read_frame(&mut stream).await.expect("sub ack");
        assert_eq!(sub_ack.request_id, req_id);
    }

    // Submit /help and verify AssistantDelta is delivered ONCE (not duplicated!)
    write_frame(
        &mut stream,
        &ClientEnvelope {
            request_id: 4,
            payload: Some(client_envelope::Payload::PromptSubmit(
                PromptSubmitRequest {
                    session_id: sess.id.clone(),
                    text: "/help".into(),
                    model_override: String::new(),
                    agent_mode: "build".into(),
                    attachments: Vec::new(),
                },
            )),
        },
    )
    .await
    .expect("submit");

    let mut help_delta_count = 0usize;
    let deadline = tokio::time::Instant::now() + Duration::from_millis(600);
    while tokio::time::Instant::now() < deadline {
        match tokio::time::timeout(Duration::from_millis(120), read_frame::<_, ServerEnvelope>(&mut stream)).await {
            Ok(Ok(env)) => {
                if let Some(server_envelope::Payload::SessionEvent(se)) = env.payload {
                    if let Some(session_event::Detail::AssistantDelta(ad)) = se.detail {
                        if ad.text_chunk.contains("/compact") {
                            help_delta_count += 1;
                        }
                    }
                }
            }
            _ => break,
        }
    }
    assert_eq!(
        help_delta_count, 1,
        "re-subscribing on the same connection must not duplicate SessionEvents"
    );

    // Abruptly drop client connection and verify a subsequent client connects cleanly
    drop(stream);
    let mut stream2 = TcpStream::connect(addr).await.expect("connect2");
    write_frame(
        &mut stream2,
        &ClientEnvelope {
            request_id: 10,
            payload: Some(client_envelope::Payload::Hello(HelloRequest {
                protocol_version: PROTOCOL_VERSION,
                client_build: "after-drop".into(),
            })),
        },
    )
    .await
    .expect("hello2");
    let ack2: ServerEnvelope = read_frame(&mut stream2).await.expect("ack2");
    assert!(matches!(ack2.payload, Some(server_envelope::Payload::HelloAck(_))));

    daemon.shutdown_sessions().await;
    shutdown.cancel();
}

#[tokio::test]
async fn daemon_pty_clamps_dimensions_closes_on_shutdown_and_rejects_mismatched_pack_name() {
    let tmp = TempDir::new().expect("tempdir");
    let daemon = new_daemon(&tmp);

    let ws_resp = daemon
        .dispatch_envelope(ClientEnvelope {
            request_id: 1,
            payload: Some(client_envelope::Payload::WorkspaceCreate(
                WorkspaceCreateRequest {
                    name: "PTY Clamp WS".into(),
                    root_path: String::new(),
                    backend_kind: BackendKind::LocalPack as i32,
                },
            )),
        })
        .await;
    let Some(server_envelope::Payload::WorkspaceInfo(ws)) = ws_resp.payload else {
        panic!("expected ws");
    };

    // Extreme u32 values that would wrap to 0 under raw `as u16` cast
    let pty_resp = daemon
        .dispatch_envelope(ClientEnvelope {
            request_id: 2,
            payload: Some(client_envelope::Payload::PtyCreate(PtyCreateRequest {
                workspace_id: ws.id,
                title: "Overflow Test".into(),
                command: "echo clamp_ok".into(),
                cols: 65_536,
                rows: 65_536,
            })),
        })
        .await;
    if let Some(server_envelope::Payload::PtyInfo(pi)) = pty_resp.payload {
        let rs = daemon
            .dispatch_envelope(ClientEnvelope {
                request_id: 3,
                payload: Some(client_envelope::Payload::PtyResize(PtyResizeRequest {
                    pty_id: pi.pty_id,
                    cols: 131_072,
                    rows: 0,
                })),
            })
            .await;
        assert!(matches!(rs.payload, Some(server_envelope::Payload::Ack(a)) if a.ok));
        daemon.shutdown_sessions().await;
        assert!(
            daemon.pty_manager.list_sessions().is_empty(),
            "shutdown_sessions must close all active PTY sessions"
        );
    }

    // Mismatched pack name check: legitimately signed "base" manifest requested as "node" must fail
    let signing_key = SigningKey::from_bytes(&[9u8; 32]);
    std::fs::write(
        daemon.paths.files_dir.join("pack-pubkey.hex"),
        hex::encode(signing_key.verifying_key().to_bytes()),
    )
    .expect("pubkey");

    let arch_path = tmp.path().join("base.tar.zst");
    std::fs::write(&arch_path, b"dummy").expect("arch");
    let mut manifest = PackManifest {
        pack_name: "base".into(),
        version: "1.0.0".into(),
        abi: "arm64-v8a".into(),
        sha256: hex::encode(Sha256::digest(b"dummy")),
        ed25519_signature_b64: String::new(),
        download_url: arch_path.to_string_lossy().into_owned(),
        size_bytes: 5,
    };
    let sig = signing_key.sign(&PackInstaller::canonical_signing_payload(&manifest));
    manifest.ed25519_signature_b64 = base64::engine::general_purpose::STANDARD.encode(sig.to_bytes());
    let manifest_path = tmp.path().join("base-manifest.json");
    std::fs::write(
        &manifest_path,
        serde_json::to_string(&manifest).expect("json"),
    )
    .expect("write manifest");

    let mismatch_resp = daemon
        .dispatch_envelope(ClientEnvelope {
            request_id: 4,
            payload: Some(client_envelope::Payload::PackInstall(PackInstallRequest {
                pack_name: "node".into(),
                manifest_url_override: manifest_path.to_string_lossy().into_owned(),
            })),
        })
        .await;
    match mismatch_resp.payload {
        Some(server_envelope::Payload::PackInstallProgress(p)) => {
            assert_eq!(p.stage, "failed");
            assert!(
                p.error_message.contains("mismatch"),
                "expected mismatch error, got: {}",
                p.error_message
            );
        }
        other => panic!("expected failed PackInstallProgress, got {other:?}"),
    }
}
