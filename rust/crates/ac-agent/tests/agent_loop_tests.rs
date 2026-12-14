use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ac_agent::{
    run_goal_loop, ApprovalBroker, ExploreSubagent, ExploreSubagentConfig, GoalConfig,
    GoalFinalStatus, InboxMode, LlmClient, MemoryStore, RepeatToolTracker, RouterLlmClient,
    SessionActor, SessionActorDeps, SessionConfig, ToolCallRecovery, MARKER_TOOL_NOT_STARTED,
    MARKER_TOOL_OUTCOME_UNKNOWN,
};
use ac_backend::{AndroidRuntimePaths, LocalPackBackend};
use ac_ported_economizer::pricing::TokenUsageBreakdown;
use ac_ported_zcode::ZCodeApiType;
use ac_protocol::v1::{
    session_event, ApprovalDecision, ApprovalRequested, SessionEvent, SessionState,
    ToolCallStarted,
};
use ac_providers::{
    AuthStrategy, CanonicalContentBlock, CanonicalMessage, CanonicalRole, FinishReason,
    ProviderError, ProviderRequest, ProviderRouter, ProviderStreamItem, SecretStore,
};
use ac_sandbox::{ApprovalPolicy, SecurityEventLog};
use ac_storage::{ProviderProfileRecord, SessionRecord, Storage, WorkspaceRecord};
use ac_tools::{CheckpointStore, PreviewFeedbackStore};
use chrono::Utc;
use prost::Message;
use serde_json::json;
use tempfile::TempDir;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

type MockResponseFn = Box<
    dyn Fn(&ProviderRequest, usize) -> Vec<Result<ProviderStreamItem, ProviderError>> + Send + Sync,
>;

struct ScriptedLlm {
    calls: Arc<Mutex<Vec<ProviderRequest>>>,
    responder: MockResponseFn,
}

impl ScriptedLlm {
    fn new(responder: MockResponseFn) -> Self {
        Self {
            calls: Arc::new(Mutex::new(Vec::new())),
            responder,
        }
    }

    fn call_count(&self) -> usize {
        self.calls.lock().map(|c| c.len()).unwrap_or(0)
    }

    fn recorded_requests(&self) -> Vec<ProviderRequest> {
        self.calls.lock().map(|c| c.clone()).unwrap_or_default()
    }
}

impl LlmClient for ScriptedLlm {
    fn spawn_stream(
        &self,
        req: ProviderRequest,
        _cancel: CancellationToken,
    ) -> mpsc::Receiver<Result<ProviderStreamItem, ProviderError>> {
        let idx = {
            let mut g = self.calls.lock().expect("lock calls");
            let i = g.len();
            g.push(req.clone());
            i
        };
        let items = (self.responder)(&req, idx);
        let (tx, rx) = mpsc::channel(64);
        tokio::spawn(async move {
            for item in items {
                let _ = tx.send(item).await;
            }
        });
        rx
    }
}

struct TestHarness {
    _tmp: TempDir,
    ws_root: std::path::PathBuf,
    storage: Storage,
    backend: Arc<LocalPackBackend>,
    checkpoints: Arc<CheckpointStore>,
    sel: Arc<Mutex<SecurityEventLog>>,
    session_id: String,
    workspace_id: String,
}

fn setup_harness() -> TestHarness {
    let tmp = TempDir::new().expect("tempdir");
    let files_dir = tmp.path().join("files");
    let cache_dir = tmp.path().join("cache");
    let native_dir = tmp.path().join("lib");
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app".into(),
        files_dir: files_dir.clone(),
        cache_dir,
        native_lib_dir: native_dir,
    };
    paths.ensure_layout().expect("ensure layout");

    let ws_root = paths.projects_dir().join("demo");
    std::fs::create_dir_all(&ws_root).expect("create ws");
    std::fs::write(ws_root.join("app.txt"), "hello world\nline two\n").expect("seed file");

    let storage = Storage::open_in_memory().expect("sqlite");
    let ws_id = "ws-1".to_string();
    let prof_id = "prof-1".to_string();
    let sess_id = "sess-1".to_string();

    storage
        .create_workspace(&WorkspaceRecord {
            id: ws_id.clone(),
            name: "demo".into(),
            root_path: ws_root.display().to_string(),
            backend_kind: "local_pack".into(),
            created_at_ms: 1,
            last_opened_at_ms: 1,
        })
        .expect("create ws rec");
    storage
        .upsert_provider_profile(&ProviderProfileRecord {
            id: prof_id.clone(),
            preset_id: "anthropic".into(),
            display_name: "Test".into(),
            provider_kind: "anthropic".into(),
            api_format: "anthropic_messages".into(),
            base_url: "http://127.0.0.1:1/v1".into(),
            auth_mode: "api_key".into(),
            credential_ref: "test_ref".into(),
            default_model: "claude-sonnet-5-5".into(),
            models_json: "[]".into(),
            extra_headers_json: "{}".into(),
            extra_config_json: "{}".into(),
            enabled: true,
            is_default: true,
            updated_at_ms: 1,
        })
        .expect("profile");
    storage
        .create_session(&SessionRecord {
            id: sess_id.clone(),
            workspace_id: ws_id.clone(),
            provider_profile_id: prof_id,
            model_id: "claude-sonnet-5-5".into(),
            title: "Test Session".into(),
            state: "idle".into(),
            last_seq_id: 0,
            input_tokens_total: 0,
            output_tokens_total: 0,
            cached_tokens_total: 0,
            saved_tokens_total: 0,
            context_window_limit: 200_000,
            session_auto_approve_shell: false,
            updated_at_ms: 1,
        })
        .expect("session");

    let backend = Arc::new(LocalPackBackend::new(paths.clone()));
    let checkpoints = Arc::new(CheckpointStore::new(files_dir.join("checkpoints")));
    let sel_path = files_dir.join("db").join("sel.jsonl");
    let sel = Arc::new(Mutex::new(
        SecurityEventLog::open(sel_path, [7u8; 32]).expect("open sel"),
    ));

    TestHarness {
        _tmp: tmp,
        ws_root,
        storage,
        backend,
        checkpoints,
        sel,
        session_id: sess_id,
        workspace_id: ws_id,
    }
}

fn base_session_config(h: &TestHarness) -> SessionConfig {
    SessionConfig {
        session_id: h.session_id.clone(),
        workspace_id: h.workspace_id.clone(),
        workspace_root: h.ws_root.clone(),
        forbidden_roots: Vec::new(),
        preset_id: Some("anthropic".into()),
        api_type: ZCodeApiType::AnthropicMessages,
        base_url: "http://127.0.0.1:1/v1".into(),
        model: "claude-sonnet-5-5".into(),
        auth: AuthStrategy::ApiKey {
            credential_ref: "test_ref".into(),
        },
        context_window: 200_000,
        max_output_tokens: Some(4096),
        reasoning_effort: None,
        prompt_cache_enabled: true,
        extra_headers: BTreeMap::new(),
        max_tool_steps: 12,
        base_system_prompt: SessionConfig::default_system_prompt(),
        extra_skill_dirs: Vec::new(),
        disabled_skills: std::collections::BTreeSet::new(),
    }
}

#[tokio::test]
async fn full_tool_execution_checkpoint_creation_and_rollback() {
    let h = setup_harness();
    let llm = Arc::new(ScriptedLlm::new(Box::new(|_req, idx| match idx {
        0 => vec![
            Ok(ProviderStreamItem::ToolCallDelta {
                index: 0,
                id: Some("call_patch".into()),
                name: Some("apply_patch".into()),
                arguments_fragment: json!({
                    "path": "app.txt",
                    "search": "hello world",
                    "replace": "hello androidcode"
                })
                .to_string(),
            }),
            Ok(ProviderStreamItem::ToolCallDelta {
                index: 1,
                id: Some("call_write".into()),
                name: Some("write_file".into()),
                arguments_fragment: json!({
                    "path": "created.txt",
                    "content": "brand new file\n"
                })
                .to_string(),
            }),
            Ok(ProviderStreamItem::Usage(TokenUsageBreakdown {
                fresh_input_tokens: 100,
                cache_read_tokens: 500,
                cache_write_tokens: 0,
                cache_write_1h_tokens: 0,
                output_tokens: 50,
            })),
            Ok(ProviderStreamItem::Done {
                finish_reason: FinishReason::ToolUse,
            }),
        ],
        _ => vec![
            Ok(ProviderStreamItem::TextDelta("All edits applied cleanly.".into())),
            Ok(ProviderStreamItem::Usage(TokenUsageBreakdown {
                fresh_input_tokens: 120,
                cache_read_tokens: 600,
                cache_write_tokens: 0,
                cache_write_1h_tokens: 0,
                output_tokens: 20,
            })),
            Ok(ProviderStreamItem::Done {
                finish_reason: FinishReason::Stop,
            }),
        ],
    })));

    let (handle, recovery) = SessionActor::spawn(
        base_session_config(&h),
        SessionActorDeps {
            storage: h.storage.clone(),
            backend: h.backend.clone(),
            checkpoint_store: h.checkpoints.clone(),
            preview_store: PreviewFeedbackStore::default(),
            memory_store: MemoryStore::new(Some(h.storage.clone())),
            mcp_manager: None,
            sel: Some(h.sel.clone()),
            llm: llm.clone(),
            approval_broker: ApprovalBroker::default(),
            policy: ApprovalPolicy::default(),
        },
    )
    .expect("spawn actor");
    assert!(!recovery.had_repairs());

    let mut rx = handle.subscribe();
    handle
        .submit_prompt(
            "Update app.txt and add created.txt".into(),
            None,
            "build".into(),
            Vec::new(),
            InboxMode::Queue,
        )
        .await
        .expect("submit");

    let mut checkpoint_id = None;
    let mut saw_idle = false;
    let mut saw_tokens = false;

    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Ok(ev)) = tokio::time::timeout(Duration::from_millis(500), rx.recv()).await {
            match ev.detail {
                Some(session_event::Detail::CheckpointCreated(cp)) => {
                    assert_eq!(cp.files_changed, 2);
                    checkpoint_id = Some(cp.checkpoint_id);
                }
                Some(session_event::Detail::TokenUsage(tu)) => {
                    if tu.saved_tokens > 0 {
                        saw_tokens = true;
                    }
                }
                Some(session_event::Detail::StateChanged(sc))
                    if sc.state == SessionState::Idle as i32 =>
                {
                    saw_idle = true;
                    break;
                }
                _ => {}
            }
        }
    }

    assert!(saw_idle, "turn should finish idle");
    assert!(saw_tokens, "economizer cache token savings should be emitted");
    let cp_id = checkpoint_id.expect("CheckpointCreated must be emitted");

    assert_eq!(
        std::fs::read_to_string(h.ws_root.join("app.txt")).expect("read patched"),
        "hello androidcode\nline two\n"
    );
    assert!(h.ws_root.join("created.txt").exists());

    // Verify 1-tap checkpoint rollback restores exact pre-turn files and deletes created file
    let restored = h
        .checkpoints
        .rollback(&cp_id, &h.ws_root)
        .expect("rollback");
    assert_eq!(restored, 2);
    assert_eq!(
        std::fs::read_to_string(h.ws_root.join("app.txt")).expect("read rolled back"),
        "hello world\nline two\n"
    );
    assert!(!h.ws_root.join("created.txt").exists());

    handle.shutdown().await;
}

#[tokio::test]
async fn shell_approval_flow_allow_once_deny_and_allow_session_with_sel_audit() {
    let h = setup_harness();
    let llm = Arc::new(ScriptedLlm::new(Box::new(|_req, idx| match idx {
        0 => vec![
            Ok(ProviderStreamItem::ToolCallDelta {
                index: 0,
                id: Some("sh_1".into()),
                name: Some("shell_exec".into()),
                arguments_fragment: json!({ "command": "echo first_ok" }).to_string(),
            }),
            Ok(ProviderStreamItem::Done {
                finish_reason: FinishReason::ToolUse,
            }),
        ],
        1 => vec![
            Ok(ProviderStreamItem::ToolCallDelta {
                index: 0,
                id: Some("sh_2".into()),
                name: Some("shell_exec".into()),
                arguments_fragment: json!({ "command": "echo second_denied" }).to_string(),
            }),
            Ok(ProviderStreamItem::Done {
                finish_reason: FinishReason::ToolUse,
            }),
        ],
        2 => vec![
            Ok(ProviderStreamItem::ToolCallDelta {
                index: 0,
                id: Some("sh_3".into()),
                name: Some("shell_exec".into()),
                arguments_fragment: json!({ "command": "echo third_session" }).to_string(),
            }),
            Ok(ProviderStreamItem::Done {
                finish_reason: FinishReason::ToolUse,
            }),
        ],
        3 => vec![
            // Fourth command should auto-approve without emitting ApprovalRequested!
            Ok(ProviderStreamItem::ToolCallDelta {
                index: 0,
                id: Some("sh_4".into()),
                name: Some("shell_exec".into()),
                arguments_fragment: json!({ "command": "echo fourth_auto" }).to_string(),
            }),
            Ok(ProviderStreamItem::Done {
                finish_reason: FinishReason::ToolUse,
            }),
        ],
        _ => vec![
            Ok(ProviderStreamItem::TextDelta("Shell sequence complete.".into())),
            Ok(ProviderStreamItem::Done {
                finish_reason: FinishReason::Stop,
            }),
        ],
    })));

    let (handle, _) = SessionActor::spawn(
        base_session_config(&h),
        SessionActorDeps {
            storage: h.storage.clone(),
            backend: h.backend.clone(),
            checkpoint_store: h.checkpoints.clone(),
            preview_store: PreviewFeedbackStore::default(),
            memory_store: MemoryStore::new(Some(h.storage.clone())),
            mcp_manager: None,
            sel: Some(h.sel.clone()),
            llm: llm.clone(),
            approval_broker: ApprovalBroker::default(),
            policy: ApprovalPolicy::default(),
        },
    )
    .expect("spawn");

    let mut rx = handle.subscribe();
    handle
        .submit_prompt(
            "Run shell sequence".into(),
            None,
            "build".into(),
            Vec::new(),
            InboxMode::Queue,
        )
        .await
        .expect("submit");

    let mut approvals_seen = 0usize;
    let mut denied_result_seen = false;
    let mut fourth_completed = false;

    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while tokio::time::Instant::now() < deadline {
        let Ok(Ok(ev)) = tokio::time::timeout(Duration::from_millis(500), rx.recv()).await else {
            continue;
        };
        match ev.detail {
            Some(session_event::Detail::ApprovalRequested(ar)) => {
                approvals_seen += 1;
                let decision = match approvals_seen {
                    1 => ApprovalDecision::AllowOnce,
                    2 => ApprovalDecision::Deny,
                    _ => ApprovalDecision::AllowSession,
                };
                assert!(handle.resolve_approval(&ar.request_id, decision));
            }
            Some(session_event::Detail::ToolCompleted(tc)) => {
                if tc.call_id == "sh_2" && tc.output_summary.contains("User denied") {
                    denied_result_seen = true;
                }
                if tc.call_id == "sh_4" && tc.exit_code == 0 {
                    fourth_completed = true;
                }
            }
            Some(session_event::Detail::StateChanged(sc))
                if sc.state == SessionState::Idle as i32 =>
            {
                break;
            }
            _ => {}
        }
    }

    assert_eq!(
        approvals_seen, 3,
        "4th shell command must auto-approve after AllowSession"
    );
    assert!(denied_result_seen);
    assert!(fourth_completed);
    assert!(
        h.sel.lock().expect("sel").verify_chain().expect("verify"),
        "SEL hash chain must remain tamper-evident"
    );

    handle.shutdown().await;
}

#[test]
fn tool_call_recovery_repairs_unknown_and_not_started_markers() {
    let h = setup_harness();

    // Simulate a crash leaving one tool in-flight and one tool awaiting approval
    let started_ev = SessionEvent {
        seq_id: 0,
        session_id: h.session_id.clone(),
        turn_id: "turn-crash".into(),
        timestamp_ms: Utc::now().timestamp_millis(),
        detail: Some(session_event::Detail::ToolStarted(ToolCallStarted {
            call_id: "call_inflight".into(),
            tool_name: "shell_exec".into(),
            arguments_summary: "npm test".into(),
        })),
    };
    h.storage
        .append_event(
            &h.session_id,
            "turn-crash",
            "tool_started",
            &started_ev.encode_to_vec(),
        )
        .expect("append started");

    let approval_ev = SessionEvent {
        seq_id: 0,
        session_id: h.session_id.clone(),
        turn_id: "turn-crash".into(),
        timestamp_ms: Utc::now().timestamp_millis(),
        detail: Some(session_event::Detail::ApprovalRequested(ApprovalRequested {
            request_id: "req_pending".into(),
            tool_name: "shell_exec".into(),
            summary: "rm -rf build".into(),
            cwd: h.ws_root.display().to_string(),
            risk_level: 3,
        })),
    };
    h.storage
        .append_event(
            &h.session_id,
            "turn-crash",
            "approval_requested",
            &approval_ev.encode_to_vec(),
        )
        .expect("append approval");

    let report = ToolCallRecovery::recover_storage_session(&h.storage, &h.session_id)
        .expect("recover session");
    assert_eq!(report.repaired_unknown, vec!["call_inflight".to_string()]);
    assert_eq!(report.repaired_not_started, vec!["req_pending".to_string()]);
    assert_eq!(report.synthetic_events_recorded, 2);

    let replayed = h.storage.replay_events(&h.session_id, 0).expect("replay");
    let decoded: Vec<SessionEvent> = replayed
        .iter()
        .filter_map(|r| SessionEvent::decode(r.payload_proto.as_slice()).ok())
        .collect();
    assert!(decoded.iter().any(|e| matches!(
        &e.detail,
        Some(session_event::Detail::ToolCompleted(tc))
            if tc.call_id == "call_inflight" && tc.output_summary.contains(MARKER_TOOL_OUTCOME_UNKNOWN)
    )));
    assert!(decoded.iter().any(|e| matches!(
        &e.detail,
        Some(session_event::Detail::ToolCompleted(tc))
            if tc.call_id == "req_pending" && tc.output_summary.contains(MARKER_TOOL_NOT_STARTED)
    )));

    // Also test in-memory CanonicalMessage repair
    let mut msgs = vec![CanonicalMessage {
        role: CanonicalRole::Assistant,
        blocks: vec![
            CanonicalContentBlock::ToolCall {
                id: "c1".into(),
                name: "shell_exec".into(),
                arguments: "{}".into(),
            },
            CanonicalContentBlock::ToolCall {
                id: "c2".into(),
                name: "shell_exec".into(),
                arguments: "{}".into(),
            },
        ],
    }];
    let not_started = std::collections::BTreeSet::from(["c2".to_string()]);
    let mem_rep = ToolCallRecovery::repair_messages(&mut msgs, &not_started);
    assert_eq!(mem_rep.repaired_unknown, vec!["c1".to_string()]);
    assert_eq!(mem_rep.repaired_not_started, vec!["c2".to_string()]);
    assert_eq!(msgs.len(), 2);
}

#[test]
fn repeat_tool_reminder_triggers_at_3_5_8() {
    let mut tracker = RepeatToolTracker::default();
    let fired: Vec<u32> = (1..=9)
        .filter_map(|n| {
            tracker
                .record("read_file", r#"{"path":"app.txt"}"#)
                .map(|msg| {
                    assert!(msg.contains("repeat_tool_reminder"));
                    n
                })
        })
        .collect();
    assert_eq!(fired, vec![3, 5, 8]);
}

#[tokio::test]
async fn durable_inbox_steer_queue_and_cancel() {
    let h = setup_harness();
    let llm = Arc::new(ScriptedLlm::new(Box::new(|_req, idx| match idx {
        0 => vec![
            Ok(ProviderStreamItem::ToolCallDelta {
                index: 0,
                id: Some("r1".into()),
                name: Some("read_file".into()),
                arguments_fragment: json!({ "path": "app.txt" }).to_string(),
            }),
            Ok(ProviderStreamItem::Done {
                finish_reason: FinishReason::ToolUse,
            }),
        ],
        _ => vec![
            Ok(ProviderStreamItem::TextDelta(format!("Done call {idx}"))),
            Ok(ProviderStreamItem::Done {
                finish_reason: FinishReason::Stop,
            }),
        ],
    })));

    let (handle, _) = SessionActor::spawn(
        base_session_config(&h),
        SessionActorDeps {
            storage: h.storage.clone(),
            backend: h.backend.clone(),
            checkpoint_store: h.checkpoints.clone(),
            preview_store: PreviewFeedbackStore::default(),
            memory_store: MemoryStore::default(),
            mcp_manager: None,
            sel: None,
            llm: llm.clone(),
            approval_broker: ApprovalBroker::default(),
            policy: ApprovalPolicy::default(),
        },
    )
    .expect("spawn");

    let mut rx = handle.subscribe();
    handle
        .submit_prompt("Turn one".into(), None, "build".into(), Vec::new(), InboxMode::Queue)
        .await
        .expect("submit 1");
    handle
        .submit_prompt(
            "Steer hint mid-turn".into(),
            None,
            "build".into(),
            Vec::new(),
            InboxMode::Steer,
        )
        .await
        .expect("steer");
    handle
        .submit_prompt("Queued turn two".into(), None, "build".into(), Vec::new(), InboxMode::Queue)
        .await
        .expect("queue 2");

    let mut idle_count = 0usize;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline && idle_count < 2 {
        if let Ok(Ok(ev)) = tokio::time::timeout(Duration::from_millis(300), rx.recv()).await {
            if matches!(
                ev.detail,
                Some(session_event::Detail::StateChanged(sc)) if sc.state == SessionState::Idle as i32
            ) {
                idle_count += 1;
            }
        }
    }

    assert!(llm.call_count() >= 3);
    let reqs = llm.recorded_requests();
    let saw_steer_injected = reqs.iter().any(|r| {
        r.messages.iter().any(|m| {
            m.blocks.iter().any(|b| {
                matches!(b, CanonicalContentBlock::Text(t) if t.contains("Steer hint mid-turn"))
            })
        })
    });
    assert!(saw_steer_injected, "steer message must be delivered to LLM");

    handle.cancel_turn().await.expect("cancel");
    assert_eq!(handle.inbox().pending_len(), 0);
    handle.shutdown().await;
}

#[tokio::test]
async fn explore_subagent_is_strictly_read_only() {
    let h = setup_harness();
    let llm = Arc::new(ScriptedLlm::new(Box::new(|req, idx| {
        // Verify write_file and shell_exec are NOT even exposed in Explore schemas
        assert!(!req.tools.iter().any(|t| t.name == "write_file"));
        assert!(!req.tools.iter().any(|t| t.name == "shell_exec"));

        match idx {
            0 => vec![
                Ok(ProviderStreamItem::ToolCallDelta {
                    index: 0,
                    id: Some("e1".into()),
                    name: Some("read_file".into()),
                    arguments_fragment: json!({ "path": "app.txt" }).to_string(),
                }),
                Ok(ProviderStreamItem::ToolCallDelta {
                    index: 1,
                    id: Some("e2".into()),
                    name: Some("write_file".into()), // Hallucinated mutating tool
                    arguments_fragment: json!({ "path": "hack.txt", "content": "nope" }).to_string(),
                }),
                Ok(ProviderStreamItem::Done {
                    finish_reason: FinishReason::ToolUse,
                }),
            ],
            _ => vec![
                Ok(ProviderStreamItem::TextDelta("Explored app.txt safely.".into())),
                Ok(ProviderStreamItem::Done {
                    finish_reason: FinishReason::Stop,
                }),
            ],
        }
    })));

    let (eq_tx, _) = tokio::sync::broadcast::channel(64);
    let emitter = ac_agent::EventEmitter {
        session_id: h.session_id.clone(),
        storage: h.storage.clone(),
        tx: eq_tx,
    };

    let sub = ExploreSubagent::new(
        h.workspace_id.clone(),
        h.ws_root.clone(),
        Vec::new(),
        h.backend.clone(),
        h.checkpoints.clone(),
        PreviewFeedbackStore::default(),
        MemoryStore::default(),
        llm,
        emitter,
    );

    let outcome = sub
        .run(
            "t-exp",
            "Find greetings in workspace",
            &ExploreSubagentConfig {
                preset_id: None,
                api_type: ZCodeApiType::AnthropicMessages,
                base_url: "http://127.0.0.1:1/v1".into(),
                model: "claude-sonnet-5-5".into(),
                auth: AuthStrategy::ApiKey {
                    credential_ref: "ref".into(),
                },
                extra_headers: BTreeMap::new(),
                max_steps: 4,
            },
            CancellationToken::new(),
        )
        .await
        .expect("explore run");

    assert_eq!(outcome.blocked_mutating_attempts, 1);
    assert!(!h.ws_root.join("hack.txt").exists());
    assert!(outcome.summary.contains("Explored app.txt"));
}

#[tokio::test]
async fn goal_mode_iterates_until_verification_passes_and_respects_budget() {
    let h = setup_harness();
    let (eq_tx, mut eq_rx) = tokio::sync::broadcast::channel(64);
    let emitter = ac_agent::EventEmitter {
        session_id: h.session_id.clone(),
        storage: h.storage.clone(),
        tx: eq_tx,
    };

    let ws_for_turn = h.ws_root.clone();
    let verify_cmd = if cfg!(windows) {
        "if exist goal_ok.txt (exit /b 0) else (echo missing goal_ok.txt & exit /b 1)"
    } else {
        "test -f goal_ok.txt"
    };

    let outcome = run_goal_loop(
        "goal-t1",
        GoalConfig {
            objective: "Create goal_ok.txt".into(),
            verification_commands: vec![verify_cmd.to_string()],
            max_iterations: 4,
            max_token_budget: 50_000,
        },
        h.backend.as_ref(),
        &h.ws_root,
        &emitter,
        CancellationToken::new(),
        move |iter, _prompt| {
            let ws = ws_for_turn.clone();
            async move {
                // Fail on iteration 1, fix on iteration 2
                if iter == 2 {
                    std::fs::write(ws.join("goal_ok.txt"), "passed").expect("write ok");
                }
                Ok(1_000)
            }
        },
    )
    .await;

    assert_eq!(outcome.status, GoalFinalStatus::Succeeded);
    assert_eq!(outcome.iterations_run, 2);
    assert_eq!(outcome.tokens_consumed, 2_000);

    let mut statuses = Vec::new();
    while let Ok(ev) = eq_rx.try_recv() {
        if let Some(session_event::Detail::GoalProgress(gp)) = ev.detail {
            statuses.push(gp.status);
        }
    }
    assert!(statuses.contains(&"retrying".to_string()));
    assert!(statuses.contains(&"succeeded".to_string()));

    // Verify token budget ceiling stops runaway loop
    let fail_cmd = if cfg!(windows) { "exit /b 1" } else { "false" };
    let budget_out = run_goal_loop(
        "goal-t2",
        GoalConfig {
            objective: "Impossible".into(),
            verification_commands: vec![fail_cmd.to_string()],
            max_iterations: 10,
            max_token_budget: 500,
        },
        h.backend.as_ref(),
        &h.ws_root,
        &emitter,
        CancellationToken::new(),
        |_iter, _prompt| async { Ok(600) },
    )
    .await;
    assert_eq!(budget_out.status, GoalFinalStatus::BudgetExceeded);
}

/// Optional live local proxy E2E test reading ONLY untracked `../../../.env.test` if present.
#[tokio::test]
async fn optional_live_proxy_session_actor_e2e_when_env_test_present() {
    let env_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
        .join(".env.test");
    if !env_path.exists() {
        return;
    }

    let raw = std::fs::read_to_string(&env_path).expect("read .env.test");
    let mut cfg_map = BTreeMap::new();
    for line in raw.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = l.split_once('=') {
            cfg_map.insert(k.trim().to_string(), v.trim().to_string());
        }
    }

    let Some(base_url) = cfg_map.get("ANDROIDCODE_TEST_BASE_URL").cloned() else {
        return;
    };
    let Some(api_key) = cfg_map.get("ANDROIDCODE_TEST_API_KEY").cloned() else {
        return;
    };
    let model = cfg_map
        .get("ANDROIDCODE_TEST_MODELS")
        .and_then(|m| m.split(',').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("claude-sonnet-5-5")
        .to_string();

    let h = setup_harness();
    let secrets = SecretStore::default();
    secrets.put("live_proxy_ref", api_key);
    let router = ProviderRouter::new(secrets).expect("router");
    let llm = Arc::new(RouterLlmClient::new(router));

    let mut scfg = base_session_config(&h);
    scfg.base_url = base_url;
    scfg.model = model;
    scfg.auth = AuthStrategy::ApiKey {
        credential_ref: "live_proxy_ref".into(),
    };

    let (handle, _) = SessionActor::spawn(
        scfg,
        SessionActorDeps {
            storage: h.storage.clone(),
            backend: h.backend.clone(),
            checkpoint_store: h.checkpoints.clone(),
            preview_store: PreviewFeedbackStore::default(),
            memory_store: MemoryStore::default(),
            mcp_manager: None,
            sel: Some(h.sel.clone()),
            llm,
            approval_broker: ApprovalBroker::default(),
            policy: ApprovalPolicy::default(),
        },
    )
    .expect("spawn live actor");

    let mut rx = handle.subscribe();
    handle
        .submit_prompt(
            "Use read_file on app.txt and reply with its first two words.".into(),
            None,
            "build".into(),
            Vec::new(),
            InboxMode::Queue,
        )
        .await
        .expect("submit");

    let mut text = String::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(45);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Ok(ev)) = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await {
            match ev.detail {
                Some(session_event::Detail::AssistantDelta(d)) => text.push_str(&d.text_chunk),
                Some(session_event::Detail::StateChanged(s))
                    if s.state == SessionState::Idle as i32
                        || s.state == SessionState::Error as i32 =>
                {
                    break;
                }
                _ => {}
            }
        }
    }

    assert!(!text.trim().is_empty(), "live proxy agent turn returned empty text");
    handle.shutdown().await;
}
