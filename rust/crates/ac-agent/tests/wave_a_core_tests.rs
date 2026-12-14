//! Comprehensive Wave A end-to-end integration tests covering:
//! - Isolated `/btw` & `ask_side_question` side chat (zero main-timeline leaks)
//! - `DurableInbox` CRUD/reorder + `submit_steer`/`submit_queue`
//! - Parallel read-only tool batch execution (`DEFAULT_MAX_PARALLEL_TOOLS`)
//! - SQLite-backed `todowrite` / `todoread` + `AgentEvent::TodoUpdated`
//! - Credential-gated `memory_save` + `memory_forget`
//! - MCP resource tools (`list_mcp_resources`, `read_mcp_resource`), `/server:prompt` dispatch,
//!   and `mcp__*` ToolPrune folding (with 0-prompt session skip)
//! - TokenEconomizer frozen start context (`repo_map` + `env_block`), `/economizer` subcommands,
//!   `EnvelopeTracker` persistence + verified-only recording
//! - DeepSeek `RepeatToolGuard` canonical key-order deduplication, live `ToolInputPreview`,
//!   compact-aware atomic `/rewind`, `CrashDiagnostic`, `/optimize`, and `@session:` / `@file#L` mentions.

use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ac_agent::{
    AgentEvent, ApprovalBroker, DurableInbox, EventEmitter, InboxItem, InboxMode, LlmClient,
    MemoryStore, RepeatToolTracker, SessionActor, SessionActorDeps, SessionConfig,
    ToolDispatcher, DEFAULT_MAX_PARALLEL_TOOLS,
};
use ac_backend::{AndroidRuntimePaths, LocalPackBackend};
use ac_mcp::{McpClientManager, McpServerSpec, McpTransportKind};
use ac_ported_economizer::pricing::TokenUsageBreakdown;
use ac_ported_zcode::ZCodeApiType;
use ac_protocol::v1::{session_event, SessionEvent, SessionState};
use ac_providers::{
    AuthStrategy, CanonicalContentBlock, FinishReason, ProviderError, ProviderRequest,
    ProviderStreamItem,
};
use ac_sandbox::{ApprovalPolicy, SecurityEventLog};
use ac_storage::{ProviderProfileRecord, SessionRecord, Storage, WorkspaceRecord};
use ac_tools::{CheckpointStore, PreviewFeedbackStore};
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
    captured_requests: Mutex<Vec<ProviderRequest>>,
}

impl ScriptedLlm {
    fn new(scripts: Vec<Vec<StepResult>>) -> Arc<Self> {
        Arc::new(Self {
            scripts: Mutex::new(scripts.into_iter().collect()),
            captured_requests: Mutex::new(Vec::new()),
        })
    }

    fn captured(&self) -> Vec<ProviderRequest> {
        self.captured_requests
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }
}

impl LlmClient for ScriptedLlm {
    fn spawn_stream(
        &self,
        req: ProviderRequest,
        _cancel: CancellationToken,
    ) -> mpsc::Receiver<StepResult> {
        if let Ok(mut cap) = self.captured_requests.lock() {
            cap.push(req);
        }
        let items = self
            .scripts
            .lock()
            .ok()
            .and_then(|mut q| q.pop_front())
            .unwrap_or_else(|| {
                vec![
                    Ok(ProviderStreamItem::TextDelta("default-ok".into())),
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

fn ok_text_script(text: &str) -> Vec<StepResult> {
    vec![
        Ok(ProviderStreamItem::TextDelta(text.to_string())),
        Ok(ProviderStreamItem::Usage(TokenUsageBreakdown {
            fresh_input_tokens: 120,
            cache_read_tokens: 40,
            cache_write_tokens: 10,
            cache_write_1h_tokens: 0,
            output_tokens: 30,
        })),
        Ok(ProviderStreamItem::Done {
            finish_reason: FinishReason::Stop,
        }),
    ]
}

fn setup_workspace_and_storage(session_id: &str) -> Result<TestHarness, Box<dyn std::error::Error>> {
    let tmp = TempDir::new()?;
    let files_dir = tmp.path().join("files");
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app".into(),
        files_dir: files_dir.clone(),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: tmp.path().join("lib"),
    };
    paths.ensure_layout()?;
    let ws_root = tmp.path().join("ws");
    std::fs::create_dir_all(&ws_root)?;
    let db_path = tmp.path().join("state.sqlite");
    let storage = Storage::open(&db_path)?;
    let now = Utc::now().timestamp_millis();
    storage.create_workspace(&WorkspaceRecord {
        id: "ws-wave-a".into(),
        name: "Wave A".into(),
        root_path: ws_root.display().to_string(),
        backend_kind: "local_pack".into(),
        created_at_ms: now,
        last_opened_at_ms: now,
    })?;
    storage.upsert_provider_profile(&ProviderProfileRecord {
        id: "prof-wave-a".into(),
        preset_id: "anthropic".into(),
        display_name: "Mock Anthropic".into(),
        provider_kind: "anthropic".into(),
        api_format: "anthropic_messages".into(),
        base_url: "http://127.0.0.1:1/v1".into(),
        auth_mode: "api_key".into(),
        credential_ref: "cred-ref".into(),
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
        workspace_id: "ws-wave-a".into(),
        provider_profile_id: "prof-wave-a".into(),
        title: "Wave A Session".into(),
        model_id: "claude-sonnet-4-6".into(),
        state: "idle".into(),
        last_seq_id: 0,
        input_tokens_total: 0,
        output_tokens_total: 0,
        cached_tokens_total: 0,
        saved_tokens_total: 0,
        context_window_limit: 128_000,
        session_auto_approve_shell: true,
        updated_at_ms: now,
    })?;
    let backend = Arc::new(LocalPackBackend::new(paths));
    let cp_store = Arc::new(CheckpointStore::new(tmp.path().join("checkpoints")));
    Ok((tmp, storage, backend, cp_store))
}

fn make_session_config(session_id: &str, ws_root: &Path) -> SessionConfig {
    SessionConfig {
        session_id: session_id.into(),
        workspace_id: "ws-wave-a".into(),
        workspace_root: ws_root.to_path_buf(),
        forbidden_roots: Vec::new(),
        preset_id: Some("mock".into()),
        api_type: ZCodeApiType::AnthropicMessages,
        base_url: "http://127.0.0.1:1".into(),
        model: "claude-sonnet-4-6".into(),
        auth: AuthStrategy::ApiKey {
            credential_ref: "cred-ref".into(),
        },
        context_window: 128_000,
        max_output_tokens: Some(4096),
        reasoning_effort: None,
        prompt_cache_enabled: true,
        extra_headers: BTreeMap::new(),
        max_tool_steps: 10,
        base_system_prompt: SessionConfig::default_system_prompt(),
        extra_skill_dirs: Vec::new(),
        disabled_skills: std::collections::BTreeSet::new(),
    }
}

async fn wait_for_idle(rx: &mut broadcast::Receiver<SessionEvent>) -> Result<Vec<SessionEvent>, String> {
    let mut collected = Vec::new();
    let deadline = tokio::time::sleep(Duration::from_secs(6));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            _ = &mut deadline => return Err("timed out waiting for SessionState::Idle".into()),
            ev = rx.recv() => {
                match ev {
                    Ok(event) => {
                        let is_idle = matches!(
                            event.detail,
                            Some(session_event::Detail::StateChanged(ref sc))
                                if sc.state == SessionState::Idle as i32
                        );
                        collected.push(event);
                        if is_idle {
                            return Ok(collected);
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(e) => return Err(format!("event channel closed: {e}")),
                }
            }
        }
    }
}

async fn wait_for_side_done(
    rx: &mut broadcast::Receiver<AgentEvent>,
) -> Result<(Vec<String>, String), String> {
    let mut deltas = Vec::new();
    let deadline = tokio::time::sleep(Duration::from_secs(6));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            _ = &mut deadline => return Err("timed out waiting for SideChatDone".into()),
            ev = rx.recv() => {
                match ev {
                    Ok(AgentEvent::SideChatDelta { text_chunk, .. }) => {
                        deltas.push(text_chunk);
                    }
                    Ok(AgentEvent::SideChatDone { full_text, .. }) => {
                        return Ok((deltas, full_text));
                    }
                    Ok(_) => continue,
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(e) => return Err(format!("agent event channel closed: {e}")),
                }
            }
        }
    }
}

#[tokio::test]
async fn side_chat_btw_and_ask_side_question_never_leak_to_main_timeline() -> TestResult {
    let (tmp, storage, backend, cp_store) = setup_workspace_and_storage("ses-side")?;
    let ws_root = tmp.path().join("ws");
    let llm = ScriptedLlm::new(vec![
        ok_text_script("Main turn one complete."),
        vec![
            Ok(ProviderStreamItem::TextDelta("Port ".into())),
            Ok(ProviderStreamItem::TextDelta("8080.".into())),
            Ok(ProviderStreamItem::Done {
                finish_reason: FinishReason::Stop,
            }),
        ],
        vec![
            Ok(ProviderStreamItem::TextDelta("By the way ".into())),
            Ok(ProviderStreamItem::TextDelta("answer.".into())),
            Ok(ProviderStreamItem::Done {
                finish_reason: FinishReason::Stop,
            }),
        ],
        ok_text_script("Main turn two complete."),
    ]);

    let deps = SessionActorDeps {
        storage: storage.clone(),
        backend,
        checkpoint_store: cp_store,
        preview_store: PreviewFeedbackStore::default(),
        memory_store: MemoryStore::new(None),
        mcp_manager: None,
        sel: None,
        llm: llm.clone(),
        approval_broker: ApprovalBroker::default(),
        policy: ApprovalPolicy {
            session_auto_approve_shell: true,
            ..ApprovalPolicy::default()
        },
    };
    let (handle, _) = SessionActor::spawn(make_session_config("ses-side", &ws_root), deps)?;
    let mut main_rx = handle.subscribe();
    let mut agent_rx = handle.subscribe_agent_events();

    // 1. Main turn 1
    handle
        .submit_queue("Hello main chat".into(), None, "build".into(), Vec::new())
        .await?;
    let _ = wait_for_idle(&mut main_rx).await?;
    let events_after_turn1 = storage.replay_events("ses-side", 0)?.len();

    // 2. Direct `ask_side_question` API
    let side_resp = handle
        .ask_side_question("What port is used?".into())
        .await?;
    assert_eq!(side_resp.answer, "Port 8080.");
    assert!(side_resp.error.is_none());
    let (deltas1, full1) = wait_for_side_done(&mut agent_rx).await?;
    assert_eq!(deltas1, vec!["Port ", "8080."]);
    assert_eq!(full1, "Port 8080.");

    // 3. `/btw` slash alias via inbox
    handle
        .submit_queue("/btw quick check".into(), None, "build".into(), Vec::new())
        .await?;
    let (deltas2, full2) = wait_for_side_done(&mut agent_rx).await?;
    assert_eq!(deltas2, vec!["By the way ", "answer."]);
    assert_eq!(full2, "By the way answer.");

    // Zero main-timeline SessionEvents emitted or stored for either side question!
    assert_eq!(
        storage.replay_events("ses-side", 0)?.len(),
        events_after_turn1,
        "side questions must NEVER write events onto the main session timeline"
    );
    assert!(
        main_rx.try_recv().is_err(),
        "side questions must NEVER broadcast main SessionEvents"
    );

    // 4. Subsequent main turn sees clean history without side-chat pollution
    handle
        .submit_queue("Follow-up main question".into(), None, "build".into(), Vec::new())
        .await?;
    let _ = wait_for_idle(&mut main_rx).await?;
    let reqs = llm.captured();
    assert_eq!(reqs.len(), 4);
    let last_req_text: String = reqs[3]
        .messages
        .iter()
        .flat_map(|m| m.blocks.iter())
        .filter_map(|b| match b {
            CanonicalContentBlock::Text(t) => Some(t.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!last_req_text.contains("What port is used?"));
    assert!(!last_req_text.contains("quick check"));
    assert!(!last_req_text.contains("Port 8080."));

    handle.shutdown().await;
    Ok(())
}

#[test]
fn durable_inbox_crud_reorder_and_atomic_persistence() -> TestResult {
    let tmp = TempDir::new()?;
    let path = tmp.path().join("inbox.json");
    let inbox = DurableInbox::new(Some(path.clone()));

    let mk = |id: &str, text: &str, mode: InboxMode| InboxItem {
        id: id.into(),
        text: text.into(),
        model_override: None,
        agent_mode: "build".into(),
        mode,
        attachments: Vec::new(),
        attachments_json: Vec::new(),
        source_command_id: None,
        client_id: None,
        input_origin: None,
        model_selection_json: None,
        plan_enabled: None,
        admission_seq: 0,
        created_at_ms: 1,
    };

    inbox.push(mk("q1", "first queued", InboxMode::Queue));
    inbox.push(mk("q2", "second queued", InboxMode::Queue));
    inbox.push(mk("q3", "third queued", InboxMode::Queue));
    inbox.push(mk("s1", "steer urgent", InboxMode::Steer));

    // Steer appears first in list_items()
    let listed: Vec<String> = inbox.list_items().into_iter().map(|i| i.id).collect();
    assert_eq!(listed, vec!["s1", "q1", "q2", "q3"]);

    // Update & reorder
    assert!(inbox.update_item("q2", "second edited".into()));
    assert!(!inbox.update_item("missing", "x".into()));
    assert!(inbox.reorder(&["q3".into(), "q1".into()]));
    let after_reorder: Vec<(String, String)> = inbox
        .list_items()
        .into_iter()
        .map(|i| (i.id, i.text))
        .collect();
    assert_eq!(
        after_reorder,
        vec![
            ("s1".into(), "steer urgent".into()),
            ("q3".into(), "third queued".into()),
            ("q1".into(), "first queued".into()),
            ("q2".into(), "second edited".into()),
        ]
    );

    // Remove item & reload from disk to verify atomic persistence
    assert!(inbox.remove_item("q1"));
    assert!(!inbox.remove_item("q1"));
    let reloaded = DurableInbox::new(Some(path));
    let reloaded_ids: Vec<String> = reloaded.list_items().into_iter().map(|i| i.id).collect();
    assert_eq!(reloaded_ids, vec!["s1", "q3", "q2"]);
    Ok(())
}

#[tokio::test]
async fn parallel_readonly_batch_todos_sqlite_and_memory_tools() -> TestResult {
    let (tmp, storage, backend, cp_store) = setup_workspace_and_storage("ses-tools")?;
    let ws_root = tmp.path().join("ws");
    std::fs::write(ws_root.join("a.txt"), "alpha\n")?;
    std::fs::write(ws_root.join("b.txt"), "beta\n")?;
    std::fs::write(ws_root.join("c.txt"), "gamma\n")?;

    let sel_path = tmp.path().join("sel.jsonl");
    let sel = Arc::new(Mutex::new(SecurityEventLog::open(sel_path, [7u8; 32])?));
    let (eq_tx, _) = broadcast::channel(128);
    let (agent_tx, mut agent_rx) = broadcast::channel(128);
    let emitter = EventEmitter {
        session_id: "ses-tools".into(),
        storage: storage.clone(),
        tx: eq_tx,
    };
    let mem = MemoryStore::new(Some(storage.clone()));

    let mut disp = ToolDispatcher::new(
        "ws-wave-a".into(),
        ws_root.clone(),
        Vec::new(),
        ApprovalPolicy {
            session_auto_approve_shell: true,
            ..ApprovalPolicy::default()
        },
        backend.clone(),
        cp_store.clone(),
        ApprovalBroker::default(),
        PreviewFeedbackStore::default(),
        mem.clone(),
        None,
        Some(sel.clone()),
        emitter.clone(),
    )?
    .with_agent_events(agent_tx.clone());

    // 1. Parallel read-only batch preserves exact call ordering
    let batch = vec![
        ("c1".into(), "read_file".into(), json!({"path": "a.txt"}).to_string()),
        ("c2".into(), "read_file".into(), json!({"path": "b.txt"}).to_string()),
        ("c3".into(), "read_file".into(), json!({"path": "c.txt"}).to_string()),
        ("c4".into(), "glob".into(), json!({"pattern": "*.txt"}).to_string()),
    ];
    let outs = disp
        .execute_tool_batch("t-batch", batch, DEFAULT_MAX_PARALLEL_TOOLS, CancellationToken::new())
        .await;
    assert_eq!(outs.len(), 4);
    assert_eq!(outs[0].0, "c1");
    assert!(outs[0].1.content.contains("alpha"));
    assert_eq!(outs[1].0, "c2");
    assert!(outs[1].1.content.contains("beta"));
    assert_eq!(outs[2].0, "c3");
    assert!(outs[2].1.content.contains("gamma"));
    assert_eq!(outs[3].0, "c4");
    assert!(outs[3].1.content.contains("a.txt"));

    // 2. todowrite persists to SQLite, emits TodoUpdated, and todoread reloads after restart
    let todo_out = disp
        .execute_tool(
            "t-todo",
            "c-todo",
            "todowrite",
            &json!({
                "items": [
                    {"id": "1", "content": "Wire economizer", "status": "completed", "priority": "high"},
                    {"id": "2", "content": "Run clippy", "status": "in_progress", "priority": "medium"}
                ]
            })
            .to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!todo_out.is_error);
    let mut saw_todo = false;
    while let Ok(Ok(ev)) = tokio::time::timeout(Duration::from_millis(500), agent_rx.recv()).await {
        if matches!(ev, AgentEvent::TodoUpdated { ref items, .. } if items.len() == 2) {
            saw_todo = true;
            break;
        }
    }
    assert!(saw_todo, "expected AgentEvent::TodoUpdated with 2 items");
    let db_todos = storage.list_session_todos("ses-tools")?;
    assert_eq!(db_todos.len(), 2);
    assert_eq!(db_todos[0].priority, "high");

    let mut disp2 = ToolDispatcher::new(
        "ws-wave-a".into(),
        ws_root.clone(),
        Vec::new(),
        ApprovalPolicy::default(),
        backend,
        cp_store,
        ApprovalBroker::default(),
        PreviewFeedbackStore::default(),
        mem,
        None,
        Some(sel.clone()),
        emitter,
    )?;
    let read_todo = disp2
        .execute_tool("t-todo2", "c-todo2", "todoread", "{}", CancellationToken::new())
        .await;
    assert!(!read_todo.is_error);
    assert!(read_todo.content.contains("Wire economizer"));
    assert!(read_todo.content.contains("Run clippy"));

    // 3. memory_save blocks credentials & logs SEL; clean memory saves & memory_forget deletes
    let blocked = disp2
        .execute_tool(
            "t-mem",
            "c-mem-bad",
            "memory_save",
            &json!({
                "title": "API Key",
                "content": "Use sk-ant-api03-ABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890abcd for prod"
            })
            .to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(blocked.is_error);
    assert!(blocked.content.contains("secret") || blocked.content.contains("credential"));
    {
        let sel_guard = sel.lock().map_err(|_| "sel lock poisoned")?;
        let sel_entries = sel_guard.query(20, Some("memory_credential_blocked"))?;
        assert!(!sel_entries.is_empty());
    }

    let saved = disp2
        .execute_tool(
            "t-mem",
            "c-mem-ok",
            "memory_save",
            &json!({
                "category": "convention",
                "title": "Formatting rule",
                "content": "Always run rustfmt before commit"
            })
            .to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!saved.is_error, "{}", saved.content);

    let queried = disp2
        .execute_tool(
            "t-mem",
            "c-mem-q",
            "memory_query",
            &json!({"query": "rustfmt"}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(queried.content.contains("Formatting rule"));

    let forgot = disp2
        .execute_tool(
            "t-mem",
            "c-mem-f",
            "memory_forget",
            &json!({"query": "rustfmt"}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!forgot.is_error, "{}", forgot.content);
    let queried_after = disp2
        .execute_tool(
            "t-mem",
            "c-mem-q2",
            "memory_query",
            &json!({"query": "rustfmt"}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(queried_after.content.contains("No matching memory"));
    Ok(())
}

async fn spawn_mock_mcp_http_server() -> Result<String, Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = vec![0u8; 16384];
                let Ok(n) = stream.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let req_str = String::from_utf8_lossy(&buf[..n]);
                let body_str = req_str.split("\r\n\r\n").nth(1).unwrap_or("{}");
                let req_val: serde_json::Value =
                    serde_json::from_str(body_str).unwrap_or_else(|_| json!({}));
                let id = req_val.get("id").cloned().unwrap_or_else(|| json!(1));
                let method = req_val.get("method").and_then(|v| v.as_str()).unwrap_or("");
                let result = match method {
                    "initialize" => json!({
                        "protocolVersion": "2024-11-05",
                        "capabilities": { "tools": {}, "resources": {}, "prompts": {} },
                        "serverInfo": { "name": "mock-mcp", "version": "1.0.0" }
                    }),
                    "tools/list" => json!({
                        "tools": [{
                            "name": "ping",
                            "description": "Ping demo MCP server",
                            "inputSchema": { "type": "object", "properties": {} }
                        }]
                    }),
                    "resources/list" => json!({
                        "resources": [{
                            "uri": "file:///spec.md",
                            "name": "Spec Doc",
                            "description": "Architecture spec",
                            "mimeType": "text/markdown"
                        }]
                    }),
                    "resources/read" => json!({
                        "contents": [{
                            "uri": "file:///spec.md",
                            "mimeType": "text/markdown",
                            "text": "# Spec Content\nAll systems go."
                        }]
                    }),
                    "prompts/list" => json!({
                        "prompts": [{
                            "name": "review",
                            "description": "Review target file",
                            "arguments": [{ "name": "target", "required": true }]
                        }]
                    }),
                    "prompts/get" => {
                        let target = req_val
                            .pointer("/params/arguments/target")
                            .and_then(|v| v.as_str())
                            .unwrap_or("unknown");
                        json!({
                            "description": "Review prompt",
                            "messages": [{
                                "role": "user",
                                "content": {
                                    "type": "text",
                                    "text": format!("Review {target} carefully for edge cases.")
                                }
                            }]
                        })
                    }
                    _ => json!({}),
                };
                let resp_body = json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": result
                })
                .to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    resp_body.len(),
                    resp_body
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });
    Ok(format!("http://{addr}/mcp"))
}

#[tokio::test]
async fn mcp_resources_tools_slash_prompt_and_toolprune_mcp_folding() -> TestResult {
    let url = spawn_mock_mcp_http_server().await?;
    let (tmp, storage, backend, cp_store) = setup_workspace_and_storage("ses-mcp")?;
    let ws_root = tmp.path().join("ws");

    let mcp = Arc::new(McpClientManager::new(None));
    mcp.register_server(McpServerSpec {
        id: "demo".into(),
        name: "demo".into(),
        transport: McpTransportKind::StreamableHttp,
        command_or_url: url,
        args: Vec::new(),
        env: BTreeMap::new(),
        headers: BTreeMap::new(),
        enabled: true,
    })
    .await;
    let _ = mcp.refresh_all_tools(&ws_root).await;

    let llm = ScriptedLlm::new(vec![ok_text_script("Reviewed auth.rs cleanly.")]);
    let deps = SessionActorDeps {
        storage: storage.clone(),
        backend: backend.clone(),
        checkpoint_store: cp_store.clone(),
        preview_store: PreviewFeedbackStore::default(),
        memory_store: MemoryStore::new(None),
        mcp_manager: Some(mcp.clone()),
        sel: None,
        llm: llm.clone(),
        approval_broker: ApprovalBroker::default(),
        policy: ApprovalPolicy {
            session_auto_approve_shell: true,
            ..ApprovalPolicy::default()
        },
    };
    let (handle, _) = SessionActor::spawn(make_session_config("ses-mcp", &ws_root), deps)?;
    let mut rx = handle.subscribe();

    // 1. Test `list_mcp_resources` and `read_mcp_resource` via ToolDispatcher
    let (eq_tx, _) = broadcast::channel(64);
    let mut disp = ToolDispatcher::new(
        "ws-wave-a".into(),
        ws_root.clone(),
        Vec::new(),
        ApprovalPolicy::default(),
        backend,
        cp_store,
        ApprovalBroker::default(),
        PreviewFeedbackStore::default(),
        MemoryStore::new(None),
        Some(mcp),
        None,
        EventEmitter {
            session_id: "ses-mcp".into(),
            storage: storage.clone(),
            tx: eq_tx,
        },
    )?;
    let list_res = disp
        .execute_tool("t-mcp", "c-list", "list_mcp_resources", "{}", CancellationToken::new())
        .await;
    assert!(!list_res.is_error, "{}", list_res.content);
    assert!(list_res.content.contains("file:///spec.md"));

    let read_res = disp
        .execute_tool(
            "t-mcp",
            "c-read",
            "read_mcp_resource",
            &json!({"server_id": "demo", "uri": "file:///spec.md"}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!read_res.is_error, "{}", read_res.content);
    assert!(read_res.content.contains("All systems go."));

    // 2. Test `/demo:review target=auth.rs` slash prompt dispatch
    handle
        .submit_queue("/demo:review target=auth.rs".into(), None, "build".into(), Vec::new())
        .await?;
    let _ = wait_for_idle(&mut rx).await?;
    let captured = llm.captured();
    assert_eq!(captured.len(), 1);
    let prompt_sent: String = captured[0]
        .messages
        .iter()
        .flat_map(|m| m.blocks.iter())
        .filter_map(|b| match b {
            CanonicalContentBlock::Text(t) => Some(t.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(prompt_sent.contains("Review auth.rs carefully"));

    // 3. `/new` folds ToolPrune INCLUDING `mcp__demo__ping` and writes economizer_ledger!
    handle
        .submit_queue("/new".into(), None, "build".into(), Vec::new())
        .await?;
    let _ = wait_for_idle(&mut rx).await?;
    let state_path = ws_root.join(".androidcode").join("economizer_state.json");
    let state_raw = std::fs::read_to_string(&state_path)?;
    assert!(
        state_raw.contains("mcp__demo__ping"),
        "ToolPrune must track mcp__* tools alongside builtins; got: {state_raw}"
    );
    let ledger_rows = storage.list_economizer_ledger(Some("ws-wave-a"), 10)?;
    assert_eq!(ledger_rows.len(), 1);
    assert_eq!(ledger_rows[0].session_id, "ses-mcp");

    // 4. Shutting down after `/new` (0 prompts since `/new`) must NOT fold a 0-prompt session!
    handle.shutdown().await;
    tokio::time::sleep(Duration::from_millis(120)).await;
    let ledger_after_zero = storage.list_economizer_ledger(Some("ws-wave-a"), 10)?;
    assert_eq!(
        ledger_after_zero.len(),
        1,
        "0-prompt sessions must be skipped during economizer fold"
    );
    Ok(())
}

#[tokio::test]
async fn economizer_frozen_context_slash_commands_and_envelope_persistence() -> TestResult {
    let (tmp, storage, backend, cp_store) = setup_workspace_and_storage("ses-econ")?;
    let ws_root = tmp.path().join("ws");
    std::fs::write(ws_root.join("alpha.rs"), "pub fn alpha_fn() {}\n")?;

    let llm = ScriptedLlm::new(vec![
        ok_text_script("Turn 1 ok."),
        ok_text_script("Turn 2 ok."),
        ok_text_script("Turn 3 ok after /new."),
    ]);
    let deps = SessionActorDeps {
        storage: storage.clone(),
        backend: backend.clone(),
        checkpoint_store: cp_store.clone(),
        preview_store: PreviewFeedbackStore::default(),
        memory_store: MemoryStore::new(None),
        mcp_manager: None,
        sel: None,
        llm: llm.clone(),
        approval_broker: ApprovalBroker::default(),
        policy: ApprovalPolicy {
            session_auto_approve_shell: true,
            ..ApprovalPolicy::default()
        },
    };
    let (handle, _) = SessionActor::spawn(make_session_config("ses-econ", &ws_root), deps)?;
    let mut rx = handle.subscribe();

    // Turn 1 captures frozen repo_map (with alpha.rs only)
    handle
        .submit_queue("First turn".into(), None, "build".into(), Vec::new())
        .await?;
    let _ = wait_for_idle(&mut rx).await?;

    // Create a brand new file mid-session -> turn 2 MUST still send the exact frozen repo_map!
    std::fs::write(ws_root.join("zeta_mid_session.rs"), "pub fn zeta_mid() {}\n")?;
    handle
        .submit_queue("Second turn".into(), None, "build".into(), Vec::new())
        .await?;
    let _ = wait_for_idle(&mut rx).await?;

    // Run `/economizer` subcommands
    for cmd in [
        "/economizer status",
        "/economizer explain",
        "/economizer microskills",
        "/economizer toolprune",
        "/economizer untool list_mcp_resources",
        "/economizer config level aggressive",
        "/economizer config budget 4",
    ] {
        handle
            .submit_queue(cmd.into(), None, "build".into(), Vec::new())
            .await?;
        let evs = wait_for_idle(&mut rx).await?;
        let text: String = evs
            .iter()
            .filter_map(|e| match &e.detail {
                Some(session_event::Detail::AssistantDelta(d)) => Some(d.text_chunk.as_str()),
                _ => None,
            })
            .collect();
        assert!(!text.trim().is_empty(), "empty response for {cmd}");
    }

    // `/new` refreshes the frozen context so turn 3 sees `zeta_mid_session.rs`!
    handle
        .submit_queue("/new".into(), None, "build".into(), Vec::new())
        .await?;
    let _ = wait_for_idle(&mut rx).await?;
    handle
        .submit_queue("Third turn".into(), None, "build".into(), Vec::new())
        .await?;
    let _ = wait_for_idle(&mut rx).await?;

    let reqs = llm.captured();
    assert_eq!(reqs.len(), 3);
    assert!(reqs[0].system_prompt.contains("alpha.rs"));
    assert!(
        !reqs[1].system_prompt.contains("zeta_mid_session.rs"),
        "frozen repo_map must NOT change mid-session and bust prompt cache"
    );
    assert!(
        reqs[2].system_prompt.contains("zeta_mid_session.rs"),
        "/new must refresh frozen start context for the new session"
    );

    // Reload ToolDispatcher from disk -> persisted config (aggressive level, budget 4, user_kept) survives!
    handle.shutdown().await;
    tokio::time::sleep(Duration::from_millis(80)).await;
    let (eq_tx, _) = broadcast::channel(32);
    let mut reloaded = ToolDispatcher::new(
        "ws-wave-a".into(),
        ws_root,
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
            session_id: "ses-econ".into(),
            storage,
            tx: eq_tx,
        },
    )?;
    assert_eq!(
        reloaded.envelope_tracker.level,
        ac_ported_economizer::LoopGuardLevel::Aggressive
    );
    assert_eq!(reloaded.turn_guard.nudge_budget, 4);
    assert!(reloaded.tool_prune.user_kept.contains("list_mcp_resources"));

    // Verify `record_turn_envelope` skips aborted turns and records clean turns
    reloaded.begin_turn();
    reloaded.turn_guard.whole.turns = 3;
    reloaded.turn_aborted = true;
    assert!(!reloaded.record_turn_envelope());
    assert!(reloaded.envelope_tracker.resolved_turns.is_empty());

    reloaded.begin_turn();
    reloaded.turn_guard.whole.turns = 3;
    assert!(reloaded.record_turn_envelope());
    assert_eq!(reloaded.envelope_tracker.resolved_turns, vec![3]);
    assert_eq!(reloaded.turn_guard.whole.turns, 0);
    Ok(())
}

#[tokio::test]
async fn repeat_guard_streaming_preview_atomic_rewind_crash_diag_optimize_and_mentions() -> TestResult
{
    // 1. DeepSeek RepeatToolGuard canonicalizes JSON key order
    let mut tracker = RepeatToolTracker::default();
    assert!(tracker.record("read_file", r#"{"a":1,"b":2}"#).is_none());
    assert!(tracker.record("read_file", r#"{"b":2,"a":1}"#).is_none());
    let third = tracker.record("read_file", r#"{"a": 1, "b": 2}"#);
    assert!(third.is_some(), "3rd canonical repeat must trigger reminder");

    let (tmp, storage, backend, cp_store) = setup_workspace_and_storage("ses-main")?;
    let ws_root = tmp.path().join("ws");
    std::fs::write(ws_root.join("note.txt"), "v0\n")?;
    std::fs::write(ws_root.join("lines.txt"), "L1-one\nL2-two\nL3-three\nL4-four\n")?;

    // Seed a second session for `@session:<id>` mention
    let now = Utc::now().timestamp_millis();
    storage.create_session(&SessionRecord {
        id: "ses_other_42".into(),
        workspace_id: "ws-wave-a".into(),
        provider_profile_id: "prof-wave-a".into(),
        title: "Prior Design Chat".into(),
        model_id: "claude-sonnet-4-6".into(),
        state: "idle".into(),
        last_seq_id: 0,
        input_tokens_total: 0,
        output_tokens_total: 0,
        cached_tokens_total: 0,
        saved_tokens_total: 0,
        context_window_limit: 128_000,
        session_auto_approve_shell: false,
        updated_at_ms: now,
    })?;
    let (other_tx, _) = broadcast::channel(16);
    let other_emitter = EventEmitter {
        session_id: "ses_other_42".into(),
        storage: storage.clone(),
        tx: other_tx,
    };
    other_emitter.emit(
        "t-prev",
        "user_prompt",
        session_event::Detail::UserPrompt(ac_protocol::v1::UserPromptRecorded {
            text: "Remember: API base is /v2/widgets".into(),
            agent_mode: "build".into(),
            attachment_refs_json: Vec::new(),
        }),
    );

    let llm = ScriptedLlm::new(vec![
        // Turn 1 step 1: streaming tool call deltas writing note.txt = "v1"
        vec![
            Ok(ProviderStreamItem::ToolCallDelta {
                index: 0,
                id: Some("call-w1".into()),
                name: Some("write_file".into()),
                arguments_fragment: r#"{"path":"note.txt","#.into(),
            }),
            Ok(ProviderStreamItem::ToolCallDelta {
                index: 0,
                id: None,
                name: None,
                arguments_fragment: r#""content":"v1\n"}"#.into(),
            }),
            Ok(ProviderStreamItem::Done {
                finish_reason: FinishReason::ToolUse,
            }),
        ],
        // Turn 1 step 2: done
        ok_text_script("Updated note.txt to v1."),
        // Turn 2: provider error -> triggers CrashDiagnostic
        vec![Err(ProviderError::Auth("upstream connection reset".into()))],
        // Turn 3: mentions check
        ok_text_script("Got mentions."),
    ]);

    let deps = SessionActorDeps {
        storage: storage.clone(),
        backend,
        checkpoint_store: cp_store,
        preview_store: PreviewFeedbackStore::default(),
        memory_store: MemoryStore::new(None),
        mcp_manager: None,
        sel: None,
        llm: llm.clone(),
        approval_broker: ApprovalBroker::default(),
        policy: ApprovalPolicy {
            session_auto_approve_shell: true,
            ..ApprovalPolicy::default()
        },
    };
    let (handle, _) = SessionActor::spawn(make_session_config("ses-main", &ws_root), deps)?;
    let mut main_rx = handle.subscribe();
    let mut agent_rx = handle.subscribe_agent_events();

    // Turn 1: live ToolInputPreview + file mutation + checkpoint creation
    handle
        .submit_queue("Write v1 to note.txt".into(), None, "build".into(), Vec::new())
        .await?;
    let turn1_evs = wait_for_idle(&mut main_rx).await?;
    assert_eq!(std::fs::read_to_string(ws_root.join("note.txt"))?, "v1\n");
    let cp_id = turn1_evs
        .iter()
        .find_map(|e| match &e.detail {
            Some(session_event::Detail::CheckpointCreated(c)) => Some(c.checkpoint_id.clone()),
            _ => None,
        })
        .ok_or("expected CheckpointCreated event on mutating turn")?;

    let mut saw_preview = false;
    while let Ok(ev) = agent_rx.try_recv() {
        if matches!(ev, AgentEvent::ToolInputPreview { ref tool_name, .. } if tool_name == "write_file")
        {
            saw_preview = true;
        }
    }
    assert!(saw_preview, "expected AgentEvent::ToolInputPreview while streaming tool args");

    // Atomic `/rewind <cp_id>` rewinds BOTH file AND transcript
    handle
        .submit_queue(format!("/rewind {cp_id}"), None, "build".into(), Vec::new())
        .await?;
    let rewind_evs = wait_for_idle(&mut main_rx).await?;
    assert_eq!(std::fs::read_to_string(ws_root.join("note.txt"))?, "v0\n");
    assert!(rewind_evs.iter().any(|e| matches!(
        e.detail,
        Some(session_event::Detail::ConversationTruncated(_))
    )));
    let mut saw_rewound = false;
    while let Ok(ev) = agent_rx.try_recv() {
        if matches!(
            ev,
            AgentEvent::SessionRewound {
                files_restored,
                messages_removed,
                ..
            } if files_restored >= 1 && messages_removed >= 1
        ) {
            saw_rewound = true;
        }
    }
    assert!(saw_rewound, "expected AgentEvent::SessionRewound with files + messages restored");

    // `/optimize` + `SessionHandle::optimize_prompt`
    let direct_opt = handle.optimize_prompt("please kindly fix `src/lib.rs` with --release");
    assert!(direct_opt.text.contains("`src/lib.rs`"));
    assert!(direct_opt.text.contains("--release"));
    handle
        .submit_queue(
            "/optimize please fix `src/lib.rs` right away".into(),
            None,
            "build".into(),
            Vec::new(),
        )
        .await?;
    let opt_evs = wait_for_idle(&mut main_rx).await?;
    let opt_text: String = opt_evs
        .iter()
        .filter_map(|e| match &e.detail {
            Some(session_event::Detail::AssistantDelta(d)) => Some(d.text_chunk.as_str()),
            _ => None,
        })
        .collect();
    assert!(opt_text.contains("Optimized prompt"));
    assert!(opt_text.contains("`src/lib.rs`"));

    // Turn 2: provider error emits CrashDiagnostic
    handle
        .submit_queue("Trigger provider crash".into(), None, "build".into(), Vec::new())
        .await?;
    let crash_deadline = tokio::time::sleep(Duration::from_secs(4));
    tokio::pin!(crash_deadline);
    let mut saw_crash_diag = false;
    loop {
        tokio::select! {
            _ = &mut crash_deadline => break,
            ev = agent_rx.recv() => {
                if let Ok(AgentEvent::CrashDiagnostic { source, .. }) = ev {
                    if source == "provider_stream" {
                        saw_crash_diag = true;
                        break;
                    }
                }
            }
        }
    }
    assert!(saw_crash_diag, "expected AgentEvent::CrashDiagnostic on provider error");
    // Drain error events from main_rx
    while main_rx.try_recv().is_ok() {}

    // Turn 3: `@session:<id>` + `@lines.txt#L2-L3` mentions
    handle
        .submit_queue(
            "Check @session:ses_other_42 and @lines.txt#L2-L3 please".into(),
            None,
            "build".into(),
            Vec::new(),
        )
        .await?;
    let _ = wait_for_idle(&mut main_rx).await?;

    let reqs = llm.captured();
    let last = reqs.last().ok_or("expected captured mention request")?;
    let joined: String = last
        .messages
        .iter()
        .flat_map(|m| m.blocks.iter())
        .filter_map(|b| match b {
            CanonicalContentBlock::Text(t) => Some(t.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(joined.contains("<mentioned_session id=\"ses_other_42\""), "{joined}");
    assert!(joined.contains("/v2/widgets"), "{joined}");
    assert!(joined.contains("range=\"L2-L3\""), "{joined}");
    assert!(joined.contains("L2-two"), "{joined}");
    assert!(joined.contains("L3-three"), "{joined}");
    assert!(!joined.contains("L4-four"), "line range must exclude L4: {joined}");

    handle.shutdown().await;
    Ok(())
}
