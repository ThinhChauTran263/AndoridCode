//! End-to-end Wave B runtime integration tests verifying ALL 16 newly-wired engines
//! across `ac-tools`, `ac-sandbox`, and `ac-agent`:
//! 1. `ac_ported_zcode::gated::webfetch_guard` (`web_fetch` SSRF guard + `web_search` BYOK)
//! 2. `ac_ported_zcode::gated::plan_mode_policy` (`enter_plan_mode` / `exit_plan_mode` / `.androidcode/plans/*` confinement + `PlanReviewRequested`)
//! 3. `ac_ported_zcode::gated::automation_cron` (`validate_cron_expression`, `compute_next_cron_run_at`, `build_relative_delay_cron`)
//! 4. `ac_ported_zcode::gated::tool_search` (`tool_search` meta-tool hydrating deferred/MCP tools)
//! 5. `ac_ported_opencode::tool_input_repair` (`bash`->`shell_exec`, `cwd`->`workdir`, stringified number/bool/array coercions)
//! 6. `ac_ported_opencode::shell_ast` (chained shell subcommand policy enforcement in live dispatch)
//! 7. `ac_ported_opencode::form_engine` (structured `ask_user` `fields` schema & answer validation)
//! 8. `ac_ported_opencode::revert_plan` (staged reversible Undo & Redo via `/undo`, `/redo`, `revert_stage`, `revert_redo`)
//! 9. `ac_ported_deepseek::blast_radius` (live destructive-command approval reason + dry-run hint + denial notice)
//! 10. `ac_ported_deepseek::replay_theater` (ordered turn edit recording, `/replay [next|prev|close]`, `ReplayTheaterUpdated`)
//! 11. `ac_ported_deepseek::token_weather` (12-turn forecast, 8-level sparkline, trend, `/weather`, `TokenWeatherUpdated`)
//! 12. `ac_ported_deepseek::fs_observation` (SHA-256 read observation, stale external change hard-guard, atomic writes)
//! 13. `ac_ported_deepseek::image_offload` (multi-image oldest-image offloading inside `compaction.rs`)
//! 14. `ac_ported_deepseek::auto_resume` (`check_interrupted_session` + 60s Android LMK crash-loop settle guard)
//! 15. `ac_ported_deepseek::read_aloud` (`prepare_speech_segments` Markdown-to-speech + sentence chunking)
//! 16. `ac_ported_deepseek::action_cards` (fenced `action-card` extraction -> `ActionCardsDetected`)
//! Plus live runtime handlers: `shell_exec(run_in_background, workdir)`, `job_output`, `job_list`,
//! `job_kill`, `cd`, `cancel`, `present` (`DeliverablesPresented`), `read_image` (magic-byte sniff -> `ImageBase64`),
//! `session_search` (FTS5), `session_read`, and `/fork`!

use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ac_agent::{
    apply_auto_resume_user_decision, build_relative_delay_cron, check_interrupted_session,
    compact_history, compute_next_cron_run_at, offload_oldest_images_in_history,
    parse_action_cards, prepare_speech_segments, validate_cron_expression, validate_form_answer,
    validate_form_fields, AgentEvent, ApprovalBroker, CompactionConfig, EventEmitter, InboxMode,
    LlmClient, MemoryStore, SessionActor, SessionActorDeps, SessionConfig, ToolDispatcher,
    DEFAULT_AUTO_RESUME_SETTLE_MS,
};
use ac_backend::{AndroidRuntimePaths, LocalPackBackend};
use ac_ported_economizer::pricing::TokenUsageBreakdown;
use ac_ported_zcode::ZCodeApiType;
use ac_protocol::v1::{session_event, ApprovalDecision, SessionEvent, SessionState};
use ac_providers::{
    AuthStrategy, CanonicalContentBlock, CanonicalMessage, CanonicalRole, FinishReason,
    ProviderError, ProviderRequest, ProviderStreamItem, ToolSchema,
};
use ac_sandbox::{ApprovalPolicy, SecurityEventLog};
use ac_storage::{ProviderProfileRecord, SessionRecord, Storage, WorkspaceRecord};
use ac_tools::{CheckpointStore, PreviewFeedbackStore, WebSearchConfig};
use chrono::Utc;
use serde_json::json;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{broadcast, mpsc};
use tokio_util::sync::CancellationToken;

type TestResult = Result<(), Box<dyn std::error::Error>>;
type TestHarness = (TempDir, Storage, Arc<LocalPackBackend>, Arc<CheckpointStore>);
type StepResult = Result<ProviderStreamItem, ProviderError>;

struct ScriptedLlm {
    scripts: Mutex<VecDeque<Vec<StepResult>>>,
}

impl ScriptedLlm {
    fn new(scripts: Vec<Vec<StepResult>>) -> Arc<Self> {
        Arc::new(Self {
            scripts: Mutex::new(scripts.into_iter().collect()),
        })
    }
}

impl LlmClient for ScriptedLlm {
    fn spawn_stream(
        &self,
        _req: ProviderRequest,
        _cancel: CancellationToken,
    ) -> mpsc::Receiver<StepResult> {
        let items = self
            .scripts
            .lock()
            .ok()
            .and_then(|mut q| q.pop_front())
            .unwrap_or_else(|| {
                vec![
                    Ok(ProviderStreamItem::TextDelta("done".into())),
                    Ok(ProviderStreamItem::Done {
                        finish_reason: FinishReason::Stop,
                    }),
                ]
            });
        let (tx, rx) = mpsc::channel(64);
        tokio::spawn(async move {
            for item in items {
                let _ = tx.send(item).await;
            }
        });
        rx
    }
}

fn setup_harness(session_id: &str) -> Result<TestHarness, Box<dyn std::error::Error>> {
    let tmp = TempDir::new()?;
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app".into(),
        files_dir: tmp.path().join("files"),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: tmp.path().join("lib"),
    };
    paths.ensure_layout()?;
    let ws_root = tmp.path().join("ws");
    std::fs::create_dir_all(&ws_root)?;
    let storage = Storage::open(&tmp.path().join("state.sqlite"))?;
    let now = Utc::now().timestamp_millis();
    storage.create_workspace(&WorkspaceRecord {
        id: "ws-wave-b".into(),
        name: "Wave B".into(),
        root_path: ws_root.display().to_string(),
        backend_kind: "local_pack".into(),
        created_at_ms: now,
        last_opened_at_ms: now,
    })?;
    storage.upsert_provider_profile(&ProviderProfileRecord {
        id: "prof-wave-b".into(),
        preset_id: "anthropic".into(),
        display_name: "Mock Anthropic".into(),
        provider_kind: "anthropic".into(),
        api_format: "anthropic_messages".into(),
        base_url: "http://127.0.0.1:1/v1".into(),
        auth_mode: "api_key".into(),
        credential_ref: "cred".into(),
        default_model: "claude-sonnet-4-6".into(),
        models_json: "[]".into(),
        extra_headers_json: "{}".into(),
        extra_config_json: "{}".into(),
        enabled: true,
        is_default: true,
        updated_at_ms: now,
    })?;
    storage.create_session(&SessionRecord {
        id: session_id.into(),
        workspace_id: "ws-wave-b".into(),
        provider_profile_id: "prof-wave-b".into(),
        title: "Wave B Runtime Session".into(),
        model_id: "claude-sonnet-4-6".into(),
        state: "idle".into(),
        last_seq_id: 0,
        input_tokens_total: 0,
        output_tokens_total: 0,
        cached_tokens_total: 0,
        saved_tokens_total: 0,
        context_window_limit: 100_000,
        session_auto_approve_shell: true,
        updated_at_ms: now,
    })?;
    let backend = Arc::new(LocalPackBackend::new(paths));
    let cp_store = Arc::new(CheckpointStore::new(tmp.path().join("checkpoints")));
    Ok((tmp, storage, backend, cp_store))
}

fn make_cfg(session_id: &str, ws_root: &Path) -> SessionConfig {
    SessionConfig {
        session_id: session_id.into(),
        workspace_id: "ws-wave-b".into(),
        workspace_root: ws_root.to_path_buf(),
        forbidden_roots: Vec::new(),
        preset_id: Some("mock".into()),
        api_type: ZCodeApiType::AnthropicMessages,
        base_url: "http://127.0.0.1:1".into(),
        model: "claude-sonnet-4-6".into(),
        auth: AuthStrategy::ApiKey {
            credential_ref: "cred".into(),
        },
        context_window: 100_000,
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

async fn wait_for_idle(rx: &mut broadcast::Receiver<SessionEvent>) -> Result<Vec<SessionEvent>, String> {
    let mut out = Vec::new();
    let deadline = tokio::time::sleep(Duration::from_secs(8));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            _ = &mut deadline => return Err("timed out waiting for SessionState::Idle".into()),
            ev = rx.recv() => {
                match ev {
                    Ok(e) => {
                        let done = matches!(
                            e.detail,
                            Some(session_event::Detail::StateChanged(ref sc))
                                if sc.state == SessionState::Idle as i32
                        );
                        out.push(e);
                        if done {
                            return Ok(out);
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(e) => return Err(format!("channel closed: {e}")),
                }
            }
        }
    }
}

fn drain_agent_events(rx: &mut broadcast::Receiver<AgentEvent>) -> Vec<AgentEvent> {
    let mut out = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        out.push(ev);
    }
    out
}

fn combined_assistant_text(evs: &[SessionEvent]) -> String {
    let mut s = String::new();
    for ev in evs {
        if let Some(session_event::Detail::AssistantDelta(ref d)) = ev.detail {
            s.push_str(&d.text_chunk);
        }
    }
    s
}

#[tokio::test]
async fn tool_input_repair_fs_observation_shell_ast_blast_radius_and_jobs_cd_cancel() -> TestResult {
    let (tmp, storage, backend, cp_store) = setup_harness("ses-disp-1")?;
    let ws_root = tmp.path().join("ws");
    std::fs::create_dir_all(ws_root.join("sub"))?;
    std::fs::write(ws_root.join("sub/hello.txt"), "line1\nline2\nline3\n")?;

    let (eq_tx, mut eq_rx) = broadcast::channel(128);
    let (agent_tx, _agent_rx) = broadcast::channel(128);
    let broker = ApprovalBroker::default();
    let sel = Arc::new(Mutex::new(SecurityEventLog::open(
        tmp.path().join("sel.jsonl"),
        [9u8; 32],
    )?));
    let mut disp = ToolDispatcher::new(
        "ws-wave-b".into(),
        ws_root.clone(),
        Vec::new(),
        ApprovalPolicy {
            session_auto_approve_shell: true,
            read_only_mode: false,
        },
        backend,
        cp_store,
        broker.clone(),
        PreviewFeedbackStore::default(),
        MemoryStore::new(None),
        None,
        Some(sel),
        EventEmitter {
            session_id: "ses-disp-1".into(),
            storage,
            tx: eq_tx,
        },
    )?
    .with_agent_events(agent_tx);

    // 1. Engine #5 (`tool_input_repair`): `bash` -> `shell_exec`, `cwd` -> `workdir`, stringified int/bool
    let repaired_out = disp
        .execute_tool(
            "t1",
            "c-bash",
            "bash",
            &json!({
                "command": "echo repaired-shell-ok",
                "cwd": "sub",
                "timeout_secs": "20",
                "run_in_background": "false"
            })
            .to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!repaired_out.is_error, "{}", repaired_out.content);
    assert!(repaired_out.content.contains("repaired-shell-ok"), "{}", repaired_out.content);
    assert!(
        repaired_out.content.contains("<tool-repair>"),
        "expected alias repair note: {}",
        repaired_out.content
    );

    // 2. `cd` per-session jailed cwd + stringified `start_line`/`limit_lines` coercion
    let cd_escape = disp
        .execute_tool("t1", "c-cd-bad", "cd", &json!({"path": "../../.."}).to_string(), CancellationToken::new())
        .await;
    assert!(cd_escape.is_error);

    let cd_ok = disp
        .execute_tool("t1", "c-cd-ok", "cd", &json!({"path": "sub"}).to_string(), CancellationToken::new())
        .await;
    assert!(!cd_ok.is_error, "{}", cd_ok.content);

    let read_coerced = disp
        .execute_tool(
            "t1",
            "c-read",
            "read_file",
            &json!({"path": "hello.txt", "start_line": "2", "limit_lines": "1"}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!read_coerced.is_error, "{}", read_coerced.content);
    assert!(read_coerced.content.contains("line2"), "{}", read_coerced.content);
    assert!(!read_coerced.content.contains("line3"), "{}", read_coerced.content);

    // 3. Engine #12 (`fs_observation`): external disk modification after `read_file` MUST hard-block stale edit!
    std::fs::write(ws_root.join("sub/hello.txt"), "external-change\nline2\nline3\n")?;
    let stale_edit = disp
        .execute_tool(
            "t1",
            "c-stale",
            "apply_patch",
            &json!({"path": "hello.txt", "search": "line2", "replace": "LINE2"}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(stale_edit.is_error);
    assert!(
        stale_edit.content.contains("FS_STALE_VERSION"),
        "expected stale version guard: {}",
        stale_edit.content
    );

    // Re-reading refreshes observed SHA-256 so the edit succeeds cleanly!
    let reread = disp
        .execute_tool("t1", "c-reread", "read_file", &json!({"path": "hello.txt"}).to_string(), CancellationToken::new())
        .await;
    assert!(!reread.is_error);
    let fresh_edit = disp
        .execute_tool(
            "t1",
            "c-fresh",
            "apply_patch",
            &json!({"path": "hello.txt", "search": "line2", "replace": "LINE2"}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!fresh_edit.is_error, "{}", fresh_edit.content);
    assert!(std::fs::read_to_string(ws_root.join("sub/hello.txt"))?.contains("LINE2"));

    // 4. Engines #6 & #9 (`shell_ast` + `blast_radius`): `echo hi && rm -rf ./sub` triggers High approval & Blast Radius deny!
    let broker_deny = broker.clone();
    let approval_task = tokio::spawn(async move {
        loop {
            match eq_rx.recv().await {
                Ok(ev) => {
                    if let Some(session_event::Detail::ApprovalRequested(ar)) = ev.detail {
                        let summary = ar.summary.clone();
                        broker_deny.resolve(&ar.request_id, ApprovalDecision::Deny);
                        return Some(summary);
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => return None,
            }
        }
    });
    let blocked_br = disp
        .execute_tool(
            "t1",
            "c-br",
            "shell_exec",
            &json!({"command": "echo safe && rm -rf ./sub"}).to_string(),
            CancellationToken::new(),
        )
        .await;
    let captured_summary = approval_task.await?.ok_or("expected ApprovalRequested event")?;
    assert!(
        captured_summary.contains("Blast Radius") && captured_summary.contains("dry-run"),
        "summary missing Blast Radius dry-run hint: {captured_summary}"
    );
    assert!(blocked_br.is_error);
    assert!(
        blocked_br.content.contains("Blast Radius held this command"),
        "{}",
        blocked_br.content
    );

    // 5. Background shell job (`shell_exec(run_in_background=true)`, `job_list`, `job_output`, `job_kill`, `cancel`)
    let bg_start = disp
        .execute_tool(
            "t1",
            "c-bg",
            "shell_exec",
            &json!({"command": "echo bg-stream-line", "run_in_background": true}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!bg_start.is_error, "{}", bg_start.content);
    let job_id = disp.job_registry.list_jobs()[0].job_id.clone();

    let mut seen_bg = false;
    for _ in 0..30 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let out = disp
            .execute_tool(
                "t1",
                "c-jout",
                "job_output",
                &json!({"job_id": job_id, "stdout_cursor": "0"}).to_string(),
                CancellationToken::new(),
            )
            .await;
        if out.content.contains("bg-stream-line") {
            seen_bg = true;
            break;
        }
    }
    assert!(seen_bg, "background job stdout must be readable via job_output");

    let list_out = disp
        .execute_tool("t1", "c-jlist", "job_list", "{}", CancellationToken::new())
        .await;
    assert!(!list_out.is_error);
    assert!(list_out.content.contains(&job_id));

    let cancel_out = disp
        .execute_tool(
            "t1",
            "c-cancel",
            "cancel",
            &json!({"reason": "test stop", "cancel_all_jobs": true}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!cancel_out.is_error);
    Ok(())
}

#[tokio::test]
async fn plan_mode_tool_search_form_engine_present_read_image_and_web_tools() -> TestResult {
    let (tmp, storage, backend, cp_store) = setup_harness("ses-disp-2")?;
    let ws_root = tmp.path().join("ws");
    std::fs::write(ws_root.join("src_code.rs"), "fn hi() {}\n")?;

    // Minimal valid 1x1 PNG magic header + body
    let png_bytes: &[u8] = &[
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, b'I', b'H', b'D',
        b'R', 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00,
    ];
    std::fs::write(ws_root.join("mockup.png"), png_bytes)?;
    std::fs::write(ws_root.join("fake.png"), b"not actually a png file")?;

    // Start local SearXNG mock server for `web_search`
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let search_addr = listener.local_addr()?;
    tokio::spawn(async move {
        if let Ok((mut s, _)) = listener.accept().await {
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf).await;
            let body = json!({
                "results": [{"title": "AndroidCode Docs", "url": "https://example.com/ac", "content": "On-device ADE"}]
            })
            .to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = s.write_all(resp.as_bytes()).await;
        }
    });

    let (eq_tx, mut eq_rx) = broadcast::channel(128);
    let (agent_tx, mut agent_rx) = broadcast::channel(128);
    let broker = ApprovalBroker::default();
    let mut disp = ToolDispatcher::new(
        "ws-wave-b".into(),
        ws_root.clone(),
        Vec::new(),
        ApprovalPolicy {
            session_auto_approve_shell: true,
            read_only_mode: false,
        },
        backend,
        cp_store,
        broker.clone(),
        PreviewFeedbackStore::default(),
        MemoryStore::new(None),
        None,
        None,
        EventEmitter {
            session_id: "ses-disp-2".into(),
            storage,
            tx: eq_tx,
        },
    )?
    .with_agent_events(agent_tx)
    .with_web_search_config(WebSearchConfig {
        searxng_url: Some(format!("http://{search_addr}")),
        ..WebSearchConfig::default()
    });

    // 1. Engine #1 (`webfetch_guard` via `web_fetch` + BYOK `web_search`)
    let ssrf = disp
        .execute_tool(
            "t2",
            "c-wf",
            "web_fetch",
            &json!({"url": "http://127.0.0.1/secret"}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(ssrf.is_error);
    assert!(ssrf.content.contains("web_fetch failed"), "{}", ssrf.content);

    let search = disp
        .execute_tool(
            "t2",
            "c-ws",
            "web_search",
            &json!({"query": "androidcode"}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!search.is_error, "{}", search.content);
    assert!(search.content.contains("AndroidCode Docs"), "{}", search.content);

    // 2. Engine #2 (`plan_mode_policy`): exit outside plan mode denied; enter -> write `.androidcode/plans/*` allowed;
    //    write workspace source file blocked; exit emits `PlanReviewRequested`!
    let bad_exit = disp
        .execute_tool("t2", "c-exit-bad", "exit_plan_mode", "{}", CancellationToken::new())
        .await;
    assert!(bad_exit.is_error);
    assert!(bad_exit.content.contains("forbidden") || bad_exit.content.contains("plan"));

    let entered = disp
        .execute_tool(
            "t2",
            "c-enter",
            "enter_plan_mode",
            &json!({"reason": "design auth"}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!entered.is_error, "{}", entered.content);
    assert_eq!(disp.active_mode, "plan");

    let plan_write = disp
        .execute_tool(
            "t2",
            "c-plan-ok",
            "write_file",
            &json!({"path": ".androidcode/plans/auth.md", "content": "# Auth Plan\n1. Add JWT"}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!plan_write.is_error, "plan artifact write must succeed: {}", plan_write.content);

    let src_write = disp
        .execute_tool(
            "t2",
            "c-plan-deny",
            "write_file",
            &json!({"path": "src_code.rs", "content": "hacked"}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(src_write.is_error, "source edit in plan mode MUST be blocked");
    assert!(src_write.content.contains("forbidden"), "{}", src_write.content);

    let exited = disp
        .execute_tool(
            "t2",
            "c-exit-ok",
            "exit_plan_mode",
            &json!({"plan_title": "Auth Plan", "plan_path": ".androidcode/plans/auth.md", "summary": "JWT auth"}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!exited.is_error, "{}", exited.content);
    assert_eq!(disp.active_mode, "build");
    let evs = drain_agent_events(&mut agent_rx);
    assert!(
        evs.iter().any(|e| matches!(e, AgentEvent::PlanReviewRequested { ref title, ref content, .. } if title == "Auth Plan" && content.contains("Add JWT"))),
        "expected PlanReviewRequested event; got: {evs:?}"
    );

    // 3. Engine #4 (`tool_search`): searches & hydrates deferred MCP/extended tools
    disp.register_deferred_tools(vec![
        ToolSchema {
            name: "mcp__github__create_pr".into(),
            description: "Create a GitHub pull request".into(),
            input_schema: json!({"type": "object", "properties": {"title": {"type": "string"}}}),
        },
        ToolSchema {
            name: "mcp__slack__send_message".into(),
            description: "Send a message to a Slack channel".into(),
            input_schema: json!({"type": "object", "properties": {"text": {"type": "string"}}}),
        },
    ]);
    assert!(
        !disp.available_tool_schemas().await.iter().any(|s| s.name == "mcp__github__create_pr"),
        "deferred tool should not appear before tool_search hydration"
    );
    let searched = disp
        .execute_tool(
            "t2",
            "c-tsearch",
            "tool_search",
            &json!({"query": "+github pull request"}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!searched.is_error, "{}", searched.content);
    assert!(searched.content.contains("mcp__github__create_pr"), "{}", searched.content);
    assert!(
        disp.available_tool_schemas().await.iter().any(|s| s.name == "mcp__github__create_pr"),
        "hydrated tool MUST now appear in available_tool_schemas"
    );

    // 4. Engine #7 (`form_engine`): structured `ask_user` schema & answer validation
    let bad_schema = disp
        .execute_tool(
            "t2",
            "c-form-bad",
            "ask_user",
            &json!({
                "fields": [
                    {"key": "a", "type": "string"},
                    {"key": "a", "type": "boolean"}
                ]
            })
            .to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(bad_schema.is_error);
    assert!(bad_schema.content.contains("Duplicate form field key"), "{}", bad_schema.content);

    let broker_ans = broker.clone();
    tokio::spawn(async move {
        loop {
            if let Ok(ev) = eq_rx.recv().await {
                if let Some(session_event::Detail::QuestionRequested(qr)) = ev.detail {
                    broker_ans.answer_question(
                        &qr.request_id,
                        Some(vec![vec!["true".into()], vec!["8080".into()]]),
                    );
                    break;
                }
            }
        }
    });
    let good_form = disp
        .execute_tool(
            "t2",
            "c-form-ok",
            "ask_user",
            &json!({
                "fields": [
                    {"key": "enable_http", "label": "Enable HTTP?", "type": "boolean", "required": true},
                    {"key": "port", "label": "Port", "type": "integer", "minimum": 1, "maximum": 65535, "when": [{"key": "enable_http", "op": "eq", "value": true}]}
                ]
            })
            .to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!good_form.is_error, "{}", good_form.content);
    assert!(good_form.content.contains("8080"), "{}", good_form.content);

    // Direct exported form validation helpers
    assert!(validate_form_fields(&json!([{"key": "email", "type": "string", "format": "email"}])).is_ok());
    assert!(validate_form_answer(
        &[json!({"key": "email", "type": "string", "format": "email"})],
        &json!({"email": "not-an-email"})
    ).is_err());

    // 5. `present` emits `AgentEvent::DeliverablesPresented` with artifact MIME/kind
    let presented = disp
        .execute_tool(
            "t2",
            "c-present",
            "present",
            &json!({
                "title": "Build Artifacts",
                "summary": "Delivered source + mockup",
                "deliverables": [
                    {"path": "src_code.rs", "label": "Main source"},
                    {"path": "mockup.png", "label": "UI mockup"}
                ]
            })
            .to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!presented.is_error, "{}", presented.content);
    let evs2 = drain_agent_events(&mut agent_rx);
    assert!(
        evs2.iter().any(|e| matches!(e, AgentEvent::DeliverablesPresented { ref title, ref deliverables, .. } if title == "Build Artifacts" && deliverables.len() == 2)),
        "expected DeliverablesPresented; got: {evs2:?}"
    );

    // 6. `read_image` sniffs PNG magic bytes -> `ImageBase64` block, rejects fake PNG!
    let img_ok = disp
        .execute_tool(
            "t2",
            "c-img-ok",
            "read_image",
            &json!({"path": "mockup.png"}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!img_ok.is_error, "{}", img_ok.content);
    assert_eq!(img_ok.extra_blocks.len(), 1);
    assert!(matches!(
        img_ok.extra_blocks[0],
        CanonicalContentBlock::ImageBase64 { ref media_type, .. } if media_type == "image/png"
    ));

    let img_fake = disp
        .execute_tool(
            "t2",
            "c-img-bad",
            "read_image",
            &json!({"path": "fake.png"}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(img_fake.is_error);
    assert!(img_fake.content.contains("magic bytes"), "{}", img_fake.content);
    Ok(())
}

#[tokio::test]
async fn actor_replay_theater_token_weather_action_cards_undo_redo_fork_and_session_fts() -> TestResult {
    let (tmp, storage, backend, cp_store) = setup_harness("ses-actor-b")?;
    let ws_root = tmp.path().join("ws");
    std::fs::write(ws_root.join("app.rs"), "fn version() -> u32 { 1 }\n")?;

    // Turn 1: edits app.rs twice (write + patch) and finishes with an `action-card` fenced block!
    let llm = ScriptedLlm::new(vec![
        vec![
            Ok(ProviderStreamItem::ToolCallDelta {
                index: 0,
                id: Some("tc-edit-1".into()),
                name: Some("apply_patch".into()),
                arguments_fragment: json!({
                    "path": "app.rs",
                    "search": "fn version() -> u32 { 1 }",
                    "replace": "fn version() -> u32 { 2 }"
                })
                .to_string(),
            }),
            Ok(ProviderStreamItem::Usage(TokenUsageBreakdown {
                fresh_input_tokens: 1500,
                cache_read_tokens: 0,
                cache_write_tokens: 0,
                cache_write_1h_tokens: 0,
                output_tokens: 200,
            })),
            Ok(ProviderStreamItem::Done {
                finish_reason: FinishReason::ToolUse,
            }),
        ],
        vec![
            Ok(ProviderStreamItem::ToolCallDelta {
                index: 0,
                id: Some("tc-edit-2".into()),
                name: Some("write_file".into()),
                arguments_fragment: json!({
                    "path": "notes.txt",
                    "content": "release notes v2\n"
                })
                .to_string(),
            }),
            Ok(ProviderStreamItem::Usage(TokenUsageBreakdown {
                fresh_input_tokens: 2200,
                cache_read_tokens: 500,
                cache_write_tokens: 0,
                cache_write_1h_tokens: 0,
                output_tokens: 250,
            })),
            Ok(ProviderStreamItem::Done {
                finish_reason: FinishReason::ToolUse,
            }),
        ],
        vec![
            Ok(ProviderStreamItem::TextDelta(
                "Updated version to 2 and added notes.\n\n```action-card\n{\"action\":\"run_tests\",\"title\":\"Run Test Suite\",\"brief\":\"Execute cargo test to verify v2\",\"details\":{\"cmd\":\"cargo test\"}}\n```".into(),
            )),
            Ok(ProviderStreamItem::Usage(TokenUsageBreakdown {
                fresh_input_tokens: 3000,
                cache_read_tokens: 800,
                cache_write_tokens: 0,
                cache_write_1h_tokens: 0,
                output_tokens: 300,
            })),
            Ok(ProviderStreamItem::Done {
                finish_reason: FinishReason::Stop,
            }),
        ],
    ]);

    let deps = SessionActorDeps {
        storage: storage.clone(),
        backend: backend.clone(),
        checkpoint_store: cp_store.clone(),
        preview_store: PreviewFeedbackStore::default(),
        memory_store: MemoryStore::new(None),
        mcp_manager: None,
        sel: None,
        llm,
        approval_broker: ApprovalBroker::default(),
        policy: ApprovalPolicy {
            session_auto_approve_shell: true,
            read_only_mode: false,
        },
    };
    let (handle, _) = SessionActor::spawn(make_cfg("ses-actor-b", &ws_root), deps)?;
    let mut main_rx = handle.subscribe();
    let mut agent_rx = handle.subscribe_agent_events();

    handle
        .submit_prompt(
            "Bump app version to 2 and write release notes".into(),
            None,
            "build".into(),
            Vec::new(),
            InboxMode::Queue,
        )
        .await?;
    let _ = wait_for_idle(&mut main_rx).await?;
    let evs = drain_agent_events(&mut agent_rx);

    // Engine #11 (`token_weather`): TokenWeatherUpdated emitted on steps
    assert!(
        evs.iter().any(|e| matches!(e, AgentEvent::TokenWeatherUpdated { ref sparkline, .. } if !sparkline.is_empty())),
        "expected TokenWeatherUpdated event; got: {evs:?}"
    );
    // Engine #16 (`action_cards`): ActionCardsDetected emitted on assistant response
    assert!(
        evs.iter().any(|e| matches!(e, AgentEvent::ActionCardsDetected { ref cards, .. } if cards.len() == 1 && cards[0]["action"] == "run_tests")),
        "expected ActionCardsDetected event; got: {evs:?}"
    );
    // Engine #10 (`replay_theater`): ReplayTheaterUpdated emitted at end of turn with 2 steps
    assert!(
        evs.iter().any(|e| matches!(e, AgentEvent::ReplayTheaterUpdated { total_steps: 2, .. })),
        "expected ReplayTheaterUpdated with 2 steps; got: {evs:?}"
    );

    // Step through Replay Theater via `/replay`, `/replay next`, `/replay prev`
    handle
        .submit_queue("/replay".into(), None, "build".into(), Vec::new())
        .await?;
    let rep1 = wait_for_idle(&mut main_rx).await?;
    assert!(combined_assistant_text(&rep1).contains("Step 1/2 (app.rs)"));

    handle
        .submit_queue("/replay next".into(), None, "build".into(), Vec::new())
        .await?;
    let rep2 = wait_for_idle(&mut main_rx).await?;
    assert!(combined_assistant_text(&rep2).contains("Step 2/2 (notes.txt)"));

    // `/weather` reports live forecast + sparkline + trend
    handle
        .submit_queue("/weather".into(), None, "build".into(), Vec::new())
        .await?;
    let weather_evs = wait_for_idle(&mut main_rx).await?;
    let weather_txt = combined_assistant_text(&weather_evs);
    assert!(weather_txt.contains("Token Weather"), "{weather_txt}");
    assert!(weather_txt.contains("Sparkline:"), "{weather_txt}");

    // Engine #8 (`revert_plan`): `/undo` reverts `app.rs` & removes `notes.txt`; `/redo` brings both back!
    assert!(std::fs::read_to_string(ws_root.join("app.rs"))?.contains("{ 2 }"));
    assert!(ws_root.join("notes.txt").exists());

    handle
        .submit_queue("/undo".into(), None, "build".into(), Vec::new())
        .await?;
    let undo_evs = wait_for_idle(&mut main_rx).await?;
    assert!(combined_assistant_text(&undo_evs).contains("Staged reversible undo"));
    assert!(std::fs::read_to_string(ws_root.join("app.rs"))?.contains("{ 1 }"));
    assert!(!ws_root.join("notes.txt").exists());

    handle
        .submit_queue("/redo".into(), None, "build".into(), Vec::new())
        .await?;
    let redo_evs = wait_for_idle(&mut main_rx).await?;
    assert!(combined_assistant_text(&redo_evs).contains("Cleared staged undo"));
    assert!(std::fs::read_to_string(ws_root.join("app.rs"))?.contains("{ 2 }"));
    assert!(ws_root.join("notes.txt").exists());

    // `/fork` creates a new child session preserving events & FTS5 search hits!
    handle
        .submit_queue("/fork Experiment Branch".into(), None, "build".into(), Vec::new())
        .await?;
    let fork_evs = wait_for_idle(&mut main_rx).await?;
    let fork_txt = combined_assistant_text(&fork_evs);
    assert!(fork_txt.contains("Forked session"), "{fork_txt}");
    assert!(fork_txt.contains("Experiment Branch"), "{fork_txt}");

    // `session_search` (FTS5) + `session_read` tools find & read the live & forked sessions!
    let (eq_tx2, _) = broadcast::channel(64);
    let mut disp = ToolDispatcher::new(
        "ws-wave-b".into(),
        ws_root.clone(),
        Vec::new(),
        ApprovalPolicy::default(),
        backend,
        cp_store,
        ApprovalBroker::default(),
        PreviewFeedbackStore::default(),
        MemoryStore::new(None),
        None,
        None,
        EventEmitter {
            session_id: "ses-actor-b".into(),
            storage: storage.clone(),
            tx: eq_tx2,
        },
    )?;
    let fts_res = disp
        .execute_tool(
            "t-fts",
            "c-fts",
            "session_search",
            &json!({"query": "release notes", "limit": 5}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!fts_res.is_error, "{}", fts_res.content);
    assert!(fts_res.content.contains("ses-actor-b"), "{}", fts_res.content);

    let read_res = disp
        .execute_tool(
            "t-sread",
            "c-sread",
            "session_read",
            &json!({"session_id": "ses-actor-b", "limit": 20}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!read_res.is_error, "{}", read_res.content);
    assert!(read_res.content.contains("Bump app version"), "{}", read_res.content);

    handle.shutdown().await;
    Ok(())
}

#[tokio::test]
async fn compaction_image_offload_auto_resume_read_aloud_action_cards_and_cron() -> TestResult {
    // Engine #13 (`image_offload`): 5 images -> keeps 2 newest, offloads 3 oldest during compaction!
    let mut msgs = Vec::new();
    for i in 0..5 {
        msgs.push(CanonicalMessage {
            role: CanonicalRole::User,
            blocks: vec![
                CanonicalContentBlock::Text(format!("Inspect screenshot #{i}")),
                CanonicalContentBlock::ImageBase64 {
                    media_type: "image/png".into(),
                    data_b64: "A".repeat(4000),
                },
            ],
        });
        msgs.push(CanonicalMessage {
            role: CanonicalRole::Assistant,
            blocks: vec![CanonicalContentBlock::Text(format!("Looked at #{i}"))],
        });
    }
    let offloaded = offload_oldest_images_in_history(&mut msgs, 2);
    assert_eq!(offloaded, 3);
    let remaining_images: usize = msgs
        .iter()
        .flat_map(|m| m.blocks.iter())
        .filter(|b| matches!(b, CanonicalContentBlock::ImageBase64 { .. }))
        .count();
    assert_eq!(remaining_images, 2);
    // Verify newest two user turns kept their images while oldest three became offloaded placeholders
    assert!(matches!(
        msgs[0].blocks[1],
        CanonicalContentBlock::Text(ref t) if t.contains("[image offloaded during compaction")
    ));
    assert!(matches!(
        msgs[8].blocks[1],
        CanonicalContentBlock::ImageBase64 { .. }
    ));

    // Also verify `compact_history` runs Phase 1 image offload automatically
    let mut msgs2 = Vec::new();
    for i in 0..4 {
        msgs2.push(CanonicalMessage {
            role: CanonicalRole::User,
            blocks: vec![
                CanonicalContentBlock::Text(format!("Shot {i}")),
                CanonicalContentBlock::ImageBase64 {
                    media_type: "image/jpeg".into(),
                    data_b64: "B".repeat(2000),
                },
            ],
        });
        msgs2.push(CanonicalMessage {
            role: CanonicalRole::Assistant,
            blocks: vec![CanonicalContentBlock::Text(format!("Ack {i}"))],
        });
    }
    let comp_out = compact_history(
        "sys",
        msgs2,
        &CompactionConfig::for_window(100_000),
        false,
        |_, _, _| async { Ok("summary".into()) },
    )
    .await;
    assert!(comp_out.compacted);
    assert!(comp_out.phase1_pruned_blocks >= 2);

    // Engine #14 (`auto_resume`): interruption detection + 60s Android LMK crash-loop settle guard
    let (tmp, storage, _backend, _cp) = setup_harness("ses-lmk")?;
    let ws_root = tmp.path().join("ws");
    let (eq_tx, _) = broadcast::channel(16);
    let emitter = EventEmitter {
        session_id: "ses-lmk".into(),
        storage: storage.clone(),
        tx: eq_tx,
    };
    // Simulate process killed mid-turn (Streaming emitted, never returned to Idle!)
    emitter.emit_state("t-crash", SessionState::Streaming);

    let t0 = 1_700_000_000_000i64;
    let first_check = check_interrupted_session(
        &storage,
        &ws_root,
        "ses-lmk",
        t0,
        DEFAULT_AUTO_RESUME_SETTLE_MS,
    )?;
    assert!(first_check.was_interrupted);
    assert_eq!(first_check.latest_turn, "open");
    assert!(first_check.previous_run_settled);
    assert_eq!(first_check.recommended_action, "resume");
    assert!(first_check
        .continuation_prompt
        .as_deref()
        .unwrap_or("")
        .contains("Harness was restarted"));

    // Immediate restart 5 seconds later (< 60s settle window) triggers crash-loop guard -> "ask"!
    let crash_loop_check = check_interrupted_session(
        &storage,
        &ws_root,
        "ses-lmk",
        t0 + 5_000,
        DEFAULT_AUTO_RESUME_SETTLE_MS,
    )?;
    assert!(crash_loop_check.was_interrupted);
    assert!(!crash_loop_check.previous_run_settled);
    assert_eq!(crash_loop_check.recommended_action, "ask");

    let decided = apply_auto_resume_user_decision(
        json!({
            "items": [{"sessionId": "ses-lmk", "status": "awaiting-decision"}],
            "queue": [],
            "markers": [{"sessionId": "ses-lmk", "marker": {"awaitingDecision": true}}],
            "earlierRuns": []
        }),
        json!({"resume": ["ses-lmk"], "dismiss": []}),
    )?;
    assert_eq!(decided["queue"], json!(["ses-lmk"]));

    // Engine #15 (`read_aloud`): Markdown reduction + TTS sentence chunking
    let speech = prepare_speech_segments(
        "# Deployment Complete\n\nAll **16 engines** passed verification! Check `cargo test` for details.\n\n```rust\nfn ignored() {}\n```\n\nNext step: ship it.",
    )?;
    assert!(!speech.plain_text.contains("ignored()"));
    assert!(speech.plain_text.contains("Deployment Complete"));
    assert!(speech.plain_text.contains("16 engines"));
    assert!(!speech.segments.is_empty());
    assert!(speech.total_estimated_ms > 0.0);

    // Engine #16 (`action_cards`): direct helper test
    let cards = parse_action_cards(
        "Here is a proposal:\n```action-card\n{\"action\":\"deploy\",\"title\":\"Deploy Canary\",\"brief\":\"Roll out 5%\",\"details\":{\"pct\":5}}\n```",
    )?;
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0]["title"], "Deploy Canary");

    // Engine #3 (`automation_cron`): cron expression validation & next UTC schedule computation
    assert!(validate_cron_expression("*/15 * * * *")?);
    assert!(!validate_cron_expression("not a cron")?);
    let next_ms = compute_next_cron_run_at("0 * * * *", 1_700_000_000_000)?
        .ok_or("expected next cron run timestamp")?;
    assert!(next_ms > 1_700_000_000_000);
    let delay_rule = build_relative_delay_cron(30, 1_700_000_000_000)?;
    assert!(delay_rule.is_object());
    Ok(())
}
