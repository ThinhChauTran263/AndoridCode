use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use ac_backend::{AndroidRuntimePaths, ExecutionBackend};
use ac_daemon::{CoreDaemon, ResourceGuard, THERMAL_STATUS_MODERATE, THERMAL_STATUS_NONE};
use ac_protocol::v1::{
    client_envelope, server_envelope, session_event, ApiFormat, AuthMode, BackendKind,
    CheckpointDiffRequest, CheckpointRollbackRequest, ClientEnvelope, FileReadRequest,
    FileTreeRequest, FileWriteRequest, GitCommitRequest, GitDiffRequest, GitStatusRequest,
    HelloRequest, McpServerConfig, McpServerListRequest, McpServerUpsertRequest, MemoryEntry,
    MemoryQueryRequest, MemoryUpsertRequest, PackStatusListRequest, PreviewConsoleEvent,
    PreviewScreenshotReply, PromptSubmitRequest, ProviderCatalogRequest, ProviderProfile,
    ProviderProfileDeleteRequest, ProviderProfileListRequest, ProviderProfileUpsertRequest,
    PtyAttachRequest, PtyCloseRequest, PtyCreateRequest, PtyResizeRequest, ServerEnvelope,
    SessionCompactRequest, SessionCreateRequest, SessionListRequest, SkillListRequest,
    SlashCommandListRequest, SubscribeRequest, TurnCancelRequest, WorkspaceCreateRequest,
    WorkspaceListRequest,
};
use ac_protocol::{read_frame, write_frame, PROTOCOL_VERSION};
use ac_storage::CheckpointRecord;
use tempfile::TempDir;
use tokio::net::{TcpListener, TcpStream};
use tokio_util::sync::CancellationToken;

struct RpcClient {
    stream: TcpStream,
    next_id: u64,
}

impl RpcClient {
    async fn connect(addr: std::net::SocketAddr) -> Self {
        let stream = TcpStream::connect(addr).await.expect("connect tcp");
        Self { stream, next_id: 1 }
    }

    async fn call(&mut self, payload: client_envelope::Payload) -> ServerEnvelope {
        let id = self.next_id;
        self.next_id += 1;
        let env = ClientEnvelope {
            request_id: id,
            payload: Some(payload),
        };
        write_frame(&mut self.stream, &env).await.expect("write frame");
        loop {
            let resp: ServerEnvelope = read_frame(&mut self.stream).await.expect("read frame");
            if resp.request_id == id {
                return resp;
            }
        }
    }

    async fn read_unsolicited(&mut self) -> ServerEnvelope {
        tokio::time::timeout(Duration::from_secs(3), read_frame(&mut self.stream))
            .await
            .expect("timeout waiting unsolicited event")
            .expect("read unsolicited frame")
    }
}

async fn start_test_daemon() -> (TempDir, Arc<CoreDaemon>, std::net::SocketAddr, CancellationToken)
{
    let tmp = TempDir::new().expect("tempdir");
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app".into(),
        files_dir: tmp.path().join("files"),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: tmp.path().join("lib"),
    };
    let daemon = CoreDaemon::new(paths).expect("create daemon");
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let shutdown = CancellationToken::new();

    let d_clone = Arc::clone(&daemon);
    let s_clone = shutdown.clone();
    tokio::spawn(async move {
        let _ = d_clone.serve_tcp(listener, s_clone).await;
    });

    (tmp, daemon, addr, shutdown)
}

#[tokio::test]
async fn handshake_rejects_incompatible_protocol_version() {
    let (_tmp, _daemon, addr, shutdown) = start_test_daemon().await;
    let mut bad = RpcClient::connect(addr).await;
    let resp = bad
        .call(client_envelope::Payload::Hello(HelloRequest {
            protocol_version: 999,
            client_build: "test".into(),
        }))
        .await;
    match resp.payload {
        Some(server_envelope::Payload::Error(err)) => {
            assert_eq!(err.code, "INCOMPATIBLE_PROTOCOL");
        }
        other => panic!("expected incompatible protocol error, got {other:?}"),
    }
    shutdown.cancel();
}

#[tokio::test]
async fn end_to_end_protobuf_rpc_suite_over_tcp_socket() {
    let (_tmp, daemon, addr, shutdown) = start_test_daemon().await;
    let mut client = RpcClient::connect(addr).await;

    // 1. Hello handshake
    let hello = client
        .call(client_envelope::Payload::Hello(HelloRequest {
            protocol_version: PROTOCOL_VERSION,
            client_build: "rpc-test-1.0".into(),
        }))
        .await;
    let Some(server_envelope::Payload::HelloAck(ack)) = hello.payload else {
        panic!("expected HelloAck");
    };
    assert_eq!(ack.protocol_version, PROTOCOL_VERSION);
    assert!(ack.core_pid > 0);

    // 2. ProviderCatalog returns all 37 ZCode presets
    let cat = client
        .call(client_envelope::Payload::ProviderCatalog(
            ProviderCatalogRequest {},
        ))
        .await;
    let Some(server_envelope::Payload::ProviderCatalog(cat_resp)) = cat.payload else {
        panic!("expected ProviderCatalog");
    };
    assert_eq!(cat_resp.presets.len(), 37);
    assert!(cat_resp
        .presets
        .iter()
        .all(|p| !p.requires_proprietary_server));

    // 3. ProviderProfile CRUD + SecretStore status reflection
    daemon.put_secret("cred_anthropic_1", "demo-token-value".into());
    let upsert_prof = client
        .call(client_envelope::Payload::ProviderProfileUpsert(
            ProviderProfileUpsertRequest {
                profile: Some(ProviderProfile {
                    id: "prof-main".into(),
                    preset_id: "anthropic".into(),
                    display_name: "Anthropic Main".into(),
                    base_url: "https://api.anthropic.com".into(),
                    api_format: ApiFormat::AnthropicMessages as i32,
                    auth_mode: AuthMode::ApiKey as i32,
                    credential_ref: "cred_anthropic_1".into(),
                    selected_model_id: "claude-sonnet-5-5".into(),
                    enabled: true,
                    is_default: true,
                    models: Vec::new(),
                    extra_headers: std::collections::HashMap::new(),
                    has_secret_stored: false,
                }),
            },
        ))
        .await;
    assert!(matches!(
        upsert_prof.payload,
        Some(server_envelope::Payload::Ack(a)) if a.ok
    ));

    let prof_list = client
        .call(client_envelope::Payload::ProviderProfileList(
            ProviderProfileListRequest {},
        ))
        .await;
    let Some(server_envelope::Payload::ProviderProfileList(pl)) = prof_list.payload else {
        panic!("expected ProviderProfileList");
    };
    assert_eq!(pl.profiles.len(), 1);
    assert!(pl.profiles[0].has_secret_stored);

    // 4. WorkspaceCreate & WorkspaceList
    let ws_resp = client
        .call(client_envelope::Payload::WorkspaceCreate(
            WorkspaceCreateRequest {
                name: "Mobile App".into(),
                root_path: String::new(),
                backend_kind: BackendKind::LocalPack as i32,
            },
        ))
        .await;
    let Some(server_envelope::Payload::WorkspaceInfo(ws_info)) = ws_resp.payload else {
        panic!("expected WorkspaceInfo");
    };
    let ws_id = ws_info.id.clone();
    let ws_root = std::path::PathBuf::from(&ws_info.root_path);

    let ws_list = client
        .call(client_envelope::Payload::WorkspaceList(
            WorkspaceListRequest {},
        ))
        .await;
    let Some(server_envelope::Payload::WorkspaceList(wl)) = ws_list.payload else {
        panic!("expected WorkspaceList");
    };
    assert_eq!(wl.workspaces.len(), 1);

    // 5. FileWrite, FileRead, FileTree, and sandbox escape rejection
    let fw = client
        .call(client_envelope::Payload::FileWrite(FileWriteRequest {
            workspace_id: ws_id.clone(),
            relative_path: "src/main.rs".into(),
            content: "fn main() {\n    println!(\"hi\");\n}\n".into(),
        }))
        .await;
    let Some(server_envelope::Payload::FileWrite(fw_ok)) = fw.payload else {
        panic!("expected FileWriteResponse");
    };
    assert!(fw_ok.bytes_written > 0);
    assert_eq!(fw_ok.sha256.len(), 64);

    let fr = client
        .call(client_envelope::Payload::FileRead(FileReadRequest {
            workspace_id: ws_id.clone(),
            relative_path: "src/main.rs".into(),
            start_line: 1,
            limit_lines: 2,
        }))
        .await;
    let Some(server_envelope::Payload::FileRead(fr_ok)) = fr.payload else {
        panic!("expected FileReadResponse");
    };
    assert_eq!(fr_ok.total_lines, 3);
    assert!(fr_ok.content.contains("fn main()"));

    let escape = client
        .call(client_envelope::Payload::FileRead(FileReadRequest {
            workspace_id: ws_id.clone(),
            relative_path: "../../db/androidcode.db".into(),
            start_line: 0,
            limit_lines: 0,
        }))
        .await;
    assert!(matches!(
        escape.payload,
        Some(server_envelope::Payload::Error(e)) if e.code == "SANDBOX_ERROR"
    ));

    let ft = client
        .call(client_envelope::Payload::FileTree(FileTreeRequest {
            workspace_id: ws_id.clone(),
            relative_dir: String::new(),
            max_depth: 4,
        }))
        .await;
    let Some(server_envelope::Payload::FileTree(ft_ok)) = ft.payload else {
        panic!("expected FileTreeResponse");
    };
    assert!(ft_ok
        .entries
        .iter()
        .any(|e| e.relative_path == "src/main.rs"));

    // 6. SessionCreate, SessionList, Subscribe, PromptSubmit (/help), TurnCancel, SessionCompact
    let sess_resp = client
        .call(client_envelope::Payload::SessionCreate(
            SessionCreateRequest {
                workspace_id: ws_id.clone(),
                provider_profile_id: "prof-main".into(),
                model_id: "claude-sonnet-5-5".into(),
                title: "Build Session".into(),
            },
        ))
        .await;
    let Some(server_envelope::Payload::SessionInfo(sess_info)) = sess_resp.payload else {
        panic!("expected SessionInfo");
    };
    let sess_id = sess_info.id.clone();

    let sl = client
        .call(client_envelope::Payload::SessionList(SessionListRequest {
            workspace_id: ws_id.clone(),
        }))
        .await;
    let Some(server_envelope::Payload::SessionList(sl_ok)) = sl.payload else {
        panic!("expected SessionList");
    };
    assert_eq!(sl_ok.sessions.len(), 1);

    let sub = client
        .call(client_envelope::Payload::Subscribe(SubscribeRequest {
            session_id: sess_id.clone(),
            after_seq_id: 0,
        }))
        .await;
    assert!(matches!(sub.payload, Some(server_envelope::Payload::Ack(a)) if a.ok));

    let submit = client
        .call(client_envelope::Payload::PromptSubmit(PromptSubmitRequest {
            session_id: sess_id.clone(),
            text: "/help".into(),
            model_override: String::new(),
            agent_mode: "build".into(),
            attachments: Vec::new(),
        }))
        .await;
    assert!(matches!(submit.payload, Some(server_envelope::Payload::Ack(a)) if a.ok));

    let mut saw_help_delta = false;
    for _ in 0..8 {
        let ev = client.read_unsolicited().await;
        if let Some(server_envelope::Payload::SessionEvent(se)) = ev.payload {
            if let Some(session_event::Detail::AssistantDelta(ad)) = se.detail {
                if ad.text_chunk.contains("/compact") {
                    saw_help_delta = true;
                    break;
                }
            }
        }
    }
    assert!(saw_help_delta, "subscribed client should receive /help output");

    let compact = client
        .call(client_envelope::Payload::SessionCompact(
            SessionCompactRequest {
                session_id: sess_id.clone(),
                force: false,
            },
        ))
        .await;
    assert!(matches!(compact.payload, Some(server_envelope::Payload::Ack(a)) if a.ok));

    let cancel = client
        .call(client_envelope::Payload::TurnCancel(TurnCancelRequest {
            session_id: sess_id.clone(),
        }))
        .await;
    assert!(matches!(cancel.payload, Some(server_envelope::Payload::Ack(a)) if a.ok));

    // 7. Checkpoints: snapshot -> modify -> CheckpointDiff -> CheckpointRollback
    let manifest = daemon
        .checkpoint_store
        .create_snapshot(&ws_root, "turn-cp-1")
        .expect("snapshot");
    daemon
        .storage
        .insert_checkpoint(&CheckpointRecord {
            id: manifest.checkpoint_id.clone(),
            session_id: sess_id.clone(),
            turn_id: "turn-cp-1".into(),
            tree_oid: manifest.checkpoint_id.clone(),
            files_changed_count: 1,
            lines_added: 1,
            lines_removed: 1,
            diff_summary_json: "[]".into(),
            status: "active".into(),
            created_at_ms: 1,
        })
        .expect("insert cp");

    std::fs::write(ws_root.join("src/main.rs"), "fn main() { println!(\"changed\"); }\n")
        .expect("mutate");

    let cp_diff = client
        .call(client_envelope::Payload::CheckpointDiff(
            CheckpointDiffRequest {
                checkpoint_id: manifest.checkpoint_id.clone(),
            },
        ))
        .await;
    let Some(server_envelope::Payload::CheckpointDiff(diff_ok)) = cp_diff.payload else {
        panic!("expected CheckpointDiff");
    };
    assert!(diff_ok.unified_diff.contains("changed"));

    let cp_rb = client
        .call(client_envelope::Payload::CheckpointRollback(
            CheckpointRollbackRequest {
                checkpoint_id: manifest.checkpoint_id.clone(),
            },
        ))
        .await;
    let Some(server_envelope::Payload::CheckpointRollback(rb_ok)) = cp_rb.payload else {
        panic!("expected CheckpointRollback");
    };
    assert!(rb_ok.restored);
    assert_eq!(rb_ok.files_restored, 1);
    assert!(std::fs::read_to_string(ws_root.join("src/main.rs"))
        .expect("read restored")
        .contains("println!(\"hi\")"));

    // 8. Skills & SlashCommands
    let skill_dir = ws_root.join(".androidcode").join("skills").join("lint-check");
    std::fs::create_dir_all(&skill_dir).expect("skill dir");
    std::fs::write(
        skill_dir.join("SKILL.md"),
        "---\nname: lint-check\ndescription: Run workspace lint\n---\nCheck lint.",
    )
    .expect("skill");
    let cmd_dir = ws_root.join(".androidcode").join("commands");
    std::fs::create_dir_all(&cmd_dir).expect("cmd dir");
    std::fs::write(cmd_dir.join("deploy.md"), "Deploy $1 now").expect("cmd");

    let sk = client
        .call(client_envelope::Payload::SkillList(SkillListRequest {
            workspace_id: ws_id.clone(),
        }))
        .await;
    let Some(server_envelope::Payload::SkillList(sk_ok)) = sk.payload else {
        panic!("expected SkillList");
    };
    assert!(sk_ok.skills.iter().any(|s| s.name == "lint-check"));
    for bundled in [
        "androidcode-guide",
        "pdf",
        "presentations",
        "spreadsheets",
        "documents",
        "browser-use",
        "design",
        "visualize",
        "superpowers",
        "brainstorming",
        "test-driven-development",
        "systematic-debugging",
        "writing-plans",
        "verification-before-completion",
        "dynamic-workflows",
        "skill-creator",
        "plugin-creator",
    ] {
        assert!(
            sk_ok.skills.iter().any(|s| s.name == bundled),
            "SkillList RPC must expose bundled built-in skill '{bundled}'"
        );
    }

    let cmds = client
        .call(client_envelope::Payload::SlashCommandList(
            SlashCommandListRequest {
                workspace_id: ws_id.clone(),
            },
        ))
        .await;
    let Some(server_envelope::Payload::SlashCommandList(cmds_ok)) = cmds.payload else {
        panic!("expected SlashCommandList");
    };
    let builtin_count = cmds_ok.commands.iter().filter(|c| c.source == "builtin").count();
    assert!(
        builtin_count >= 28,
        "SlashCommandList must return all 28 built-in commands (got {builtin_count})"
    );
    assert!(
        cmds_ok
            .commands
            .iter()
            .any(|c| c.name == "workflow" && c.source == "builtin"),
        "SlashCommandList must return /workflow built-in command"
    );
    assert!(cmds_ok.commands.iter().any(|c| c.name == "deploy"));
    assert!(
        cmds_ok
            .commands
            .iter()
            .any(|c| c.name == "skill:androidcode-guide" && c.source == "skill"),
        "SlashCommandList must expose bundled skills as skill:<name>"
    );

    // 9. Memory Upsert & Query
    let mu = client
        .call(client_envelope::Payload::MemoryUpsert(MemoryUpsertRequest {
            entry: Some(MemoryEntry {
                id: String::new(),
                workspace_id: ws_id.clone(),
                category: "preference".into(),
                title: "Build Tool".into(),
                content: "Always run cargo test before shipping".into(),
                updated_at_ms: 0,
            }),
        }))
        .await;
    assert!(matches!(mu.payload, Some(server_envelope::Payload::Ack(a)) if a.ok));

    let mq = client
        .call(client_envelope::Payload::MemoryQuery(MemoryQueryRequest {
            workspace_id: ws_id.clone(),
            query: "cargo test".into(),
            limit: 10,
        }))
        .await;
    let Some(server_envelope::Payload::MemoryQuery(mq_ok)) = mq.payload else {
        panic!("expected MemoryQueryResponse");
    };
    assert_eq!(mq_ok.entries.len(), 1);

    // 10. MCP Server Upsert & List
    let mc_up = client
        .call(client_envelope::Payload::McpServerUpsert(
            McpServerUpsertRequest {
                workspace_id: ws_id.clone(),
                server: Some(McpServerConfig {
                    id: "mcp-1".into(),
                    name: "Docs MCP".into(),
                    transport: "streamable_http".into(),
                    command_or_url: "http://127.0.0.1:9999/mcp".into(),
                    args: Vec::new(),
                    enabled: true,
                    status: String::new(),
                }),
            },
        ))
        .await;
    assert!(matches!(mc_up.payload, Some(server_envelope::Payload::Ack(a)) if a.ok));

    let mc_list = client
        .call(client_envelope::Payload::McpServerList(
            McpServerListRequest {
                workspace_id: ws_id.clone(),
            },
        ))
        .await;
    let Some(server_envelope::Payload::McpServerList(ml_ok)) = mc_list.payload else {
        panic!("expected McpServerList");
    };
    assert_eq!(ml_ok.servers.len(), 1);
    assert_eq!(ml_ok.servers[0].name, "Docs MCP");

    // 11. GitStatus & GitDiff & GitCommit (on non-git repo first, then git init if available)
    let gs = client
        .call(client_envelope::Payload::GitStatus(GitStatusRequest {
            workspace_id: ws_id.clone(),
        }))
        .await;
    let Some(server_envelope::Payload::GitStatus(gs_ok)) = gs.payload else {
        panic!("expected GitStatus");
    };
    assert!(!gs_ok.is_git_repo);

    if std::process::Command::new("git")
        .arg("--version")
        .output()
        .is_ok()
    {
        let _ = std::process::Command::new("git")
            .args(["init"])
            .current_dir(&ws_root)
            .output();
        let _ = std::process::Command::new("git")
            .args(["config", "user.email", "test@androidcode.dev"])
            .current_dir(&ws_root)
            .output();
        let _ = std::process::Command::new("git")
            .args(["config", "user.name", "AndroidCode Test"])
            .current_dir(&ws_root)
            .output();

        let gs2 = client
            .call(client_envelope::Payload::GitStatus(GitStatusRequest {
                workspace_id: ws_id.clone(),
            }))
            .await;
        let Some(server_envelope::Payload::GitStatus(gs2_ok)) = gs2.payload else {
            panic!("expected GitStatus");
        };
        assert!(gs2_ok.is_git_repo);

        let gc = client
            .call(client_envelope::Payload::GitCommit(GitCommitRequest {
                workspace_id: ws_id.clone(),
                message: "initial commit".into(),
                paths: Vec::new(),
            }))
            .await;
        let Some(server_envelope::Payload::GitCommit(gc_ok)) = gc.payload else {
            panic!("expected GitCommit");
        };
        assert!(gc_ok.ok, "git commit failed: {}", gc_ok.summary);
        assert!(!gc_ok.commit_oid.is_empty());

        let gd = client
            .call(client_envelope::Payload::GitDiff(GitDiffRequest {
                workspace_id: ws_id.clone(),
                relative_path: String::new(),
                staged: false,
            }))
            .await;
        assert!(matches!(gd.payload, Some(server_envelope::Payload::GitDiff(_))));
    }

    // 12. PackStatusList, PreviewConsoleEvent, PreviewScreenshotReply, PTY lifecycle
    let packs = client
        .call(client_envelope::Payload::PackStatusList(
            PackStatusListRequest {},
        ))
        .await;
    let Some(server_envelope::Payload::PackStatusList(pk_ok)) = packs.payload else {
        panic!("expected PackStatusList");
    };
    assert!(pk_ok.packs.len() >= 3);

    let pce = client
        .call(client_envelope::Payload::PreviewConsoleEvent(
            PreviewConsoleEvent {
                workspace_id: ws_id.clone(),
                level: "error".into(),
                message: "TypeError: x is undefined".into(),
                source_url: "http://127.0.0.1:5173/main.js".into(),
                line_number: 12,
                timestamp_ms: 100,
            },
        ))
        .await;
    assert!(matches!(pce.payload, Some(server_envelope::Payload::Ack(a)) if a.ok));
    assert_eq!(daemon.preview_store.recent(&ws_id, 5).len(), 1);

    let psr = client
        .call(client_envelope::Payload::PreviewScreenshotReply(
            PreviewScreenshotReply {
                request_id: "shot-1".into(),
                jpeg_bytes: vec![0xFF, 0xD8, 0xFF, 0xD9],
                width: 720,
                height: 1280,
                error_message: String::new(),
            },
        ))
        .await;
    assert!(matches!(psr.payload, Some(server_envelope::Payload::Ack(a)) if a.ok));

    let pty_cmd = "echo pty_ready";
    let pty_cr = client
        .call(client_envelope::Payload::PtyCreate(PtyCreateRequest {
            workspace_id: ws_id.clone(),
            title: "Shell 1".into(),
            command: pty_cmd.into(),
            cols: 80,
            rows: 24,
        }))
        .await;
    if let Some(server_envelope::Payload::PtyInfo(pi)) = pty_cr.payload {
        let pty_att = client
            .call(client_envelope::Payload::PtyAttach(PtyAttachRequest {
                pty_id: pi.pty_id.clone(),
            }))
            .await;
        assert!(matches!(
            pty_att.payload,
            Some(server_envelope::Payload::PtyAttached(_))
        ));
        let pty_rs = client
            .call(client_envelope::Payload::PtyResize(PtyResizeRequest {
                pty_id: pi.pty_id.clone(),
                cols: 100,
                rows: 30,
            }))
            .await;
        assert!(matches!(pty_rs.payload, Some(server_envelope::Payload::Ack(a)) if a.ok));
        let pty_cl = client
            .call(client_envelope::Payload::PtyClose(PtyCloseRequest {
                pty_id: pi.pty_id,
            }))
            .await;
        assert!(matches!(pty_cl.payload, Some(server_envelope::Payload::Ack(a)) if a.ok));
    }

    // 13. SystemHealth broadcast via ResourceGuard
    let mut health_client = RpcClient::connect(addr).await;
    let _ = health_client
        .call(client_envelope::Payload::Hello(HelloRequest {
            protocol_version: PROTOCOL_VERSION,
            client_build: "health-watcher".into(),
        }))
        .await;

    let health_ev = daemon.notify_system_state(THERMAL_STATUS_MODERATE, true, 480);
    assert!(health_ev.degraded_mode_active);
    assert_eq!(health_ev.warning_code, "LOW_MEMORY");

    // Verify backend env switched NODE_OPTIONS to 384 MB in degraded mode
    let env_degraded = daemon.backend.build_child_env(&BTreeMap::new());
    assert_eq!(env_degraded["NODE_OPTIONS"], "--max-old-space-size=384");

    let broadcast_frame = health_client.read_unsolicited().await;
    let Some(server_envelope::Payload::SystemHealth(sh)) = broadcast_frame.payload else {
        panic!("expected SystemHealth broadcast, got {broadcast_frame:?}");
    };
    assert!(sh.degraded_mode_active);
    assert_eq!(sh.available_memory_mb, 480);

    // Recover normal health
    let normal = daemon.notify_system_state(THERMAL_STATUS_NONE, true, 2048);
    assert!(!normal.degraded_mode_active);
    let env_normal = daemon.backend.build_child_env(&BTreeMap::new());
    assert_eq!(env_normal["NODE_OPTIONS"], "--max-old-space-size=512");

    // Delete provider profile cleanup check
    let del_prof = client
        .call(client_envelope::Payload::ProviderProfileDelete(
            ProviderProfileDeleteRequest {
                profile_id: "prof-not-referenced".into(),
            },
        ))
        .await;
    assert!(matches!(del_prof.payload, Some(server_envelope::Payload::Ack(_))));

    // Verify ResourceGuard static evaluation
    let (deg, budget, code) = ResourceGuard::evaluate_budget(THERMAL_STATUS_MODERATE, 2000);
    assert!(deg);
    assert_eq!(code, "THERMAL_THROTTLE");
    assert_eq!(budget.max_parallel_jobs, 1);
    assert_eq!(budget.node_max_old_space_mb, 384);

    daemon.shutdown_sessions().await;
    shutdown.cancel();
}

#[tokio::test]
async fn subscribe_survives_provider_profile_upsert_actor_eviction() {
    let (_tmp, daemon, addr, shutdown) = start_test_daemon().await;
    let mut client = RpcClient::connect(addr).await;

    let _ = client
        .call(client_envelope::Payload::Hello(HelloRequest {
            protocol_version: PROTOCOL_VERSION,
            client_build: "sub-evict-test".into(),
        }))
        .await;

    daemon.put_secret("cred_sub_1", "demo-token-initial".into());
    let profile_v1 = ProviderProfile {
        id: "prof-sub".into(),
        preset_id: "anthropic".into(),
        display_name: "Anthropic".into(),
        base_url: "https://api.anthropic.com".into(),
        api_format: ApiFormat::AnthropicMessages as i32,
        auth_mode: AuthMode::ApiKey as i32,
        credential_ref: "cred_sub_1".into(),
        selected_model_id: "claude-sonnet-5-5".into(),
        enabled: true,
        is_default: true,
        models: Vec::new(),
        extra_headers: std::collections::HashMap::new(),
        has_secret_stored: false,
    };
    let _ = client
        .call(client_envelope::Payload::ProviderProfileUpsert(
            ProviderProfileUpsertRequest {
                profile: Some(profile_v1.clone()),
            },
        ))
        .await;

    let ws_resp = client
        .call(client_envelope::Payload::WorkspaceCreate(
            WorkspaceCreateRequest {
                name: "Sub Test".into(),
                root_path: String::new(),
                backend_kind: BackendKind::LocalPack as i32,
            },
        ))
        .await;
    let Some(server_envelope::Payload::WorkspaceInfo(ws_info)) = ws_resp.payload else {
        panic!("expected WorkspaceInfo");
    };

    let sess_resp = client
        .call(client_envelope::Payload::SessionCreate(
            SessionCreateRequest {
                workspace_id: ws_info.id.clone(),
                provider_profile_id: "prof-sub".into(),
                model_id: "claude-sonnet-5-5".into(),
                title: "Persist Sub Session".into(),
            },
        ))
        .await;
    let Some(server_envelope::Payload::SessionInfo(sess_info)) = sess_resp.payload else {
        panic!("expected SessionInfo");
    };
    let sess_id = sess_info.id.clone();

    // Subscribe BEFORE editing provider settings (which evicts & respawns the SessionActor).
    let sub = client
        .call(client_envelope::Payload::Subscribe(SubscribeRequest {
            session_id: sess_id.clone(),
            after_seq_id: 0,
        }))
        .await;
    assert!(matches!(sub.payload, Some(server_envelope::Payload::Ack(a)) if a.ok));

    // Upsert updated provider URL -> triggers SessionActor eviction in CoreDaemon.
    let mut profile_v2 = profile_v1;
    profile_v2.base_url = "http://127.0.0.1:5581/v1".into();
    let upsert2 = client
        .call(client_envelope::Payload::ProviderProfileUpsert(
            ProviderProfileUpsertRequest {
                profile: Some(profile_v2),
            },
        ))
        .await;
    assert!(matches!(upsert2.payload, Some(server_envelope::Payload::Ack(a)) if a.ok));

    // Submit prompt AFTER actor eviction; existing Subscribe stream must still receive events!
    let submit = client
        .call(client_envelope::Payload::PromptSubmit(PromptSubmitRequest {
            session_id: sess_id.clone(),
            text: "/help".into(),
            model_override: String::new(),
            agent_mode: "build".into(),
            attachments: Vec::new(),
        }))
        .await;
    assert!(matches!(submit.payload, Some(server_envelope::Payload::Ack(a)) if a.ok));

    let mut saw_delta_after_eviction = false;
    for _ in 0..8 {
        let ev = client.read_unsolicited().await;
        if let Some(server_envelope::Payload::SessionEvent(se)) = ev.payload {
            if se.session_id == sess_id {
                if let Some(session_event::Detail::AssistantDelta(ad)) = se.detail {
                    if ad.text_chunk.contains("/compact") {
                        saw_delta_after_eviction = true;
                        break;
                    }
                }
            }
        }
    }
    assert!(
        saw_delta_after_eviction,
        "existing Subscribe stream must continue delivering events after ProviderProfileUpsert evicts SessionActor"
    );

    daemon.shutdown_sessions().await;
    shutdown.cancel();
}
