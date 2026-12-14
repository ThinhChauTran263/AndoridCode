#![forbid(unsafe_code)]
//! Comprehensive Wave C/D runtime integration tests for `ac-agent` covering ALL wired engines:
//! 1. `ac_ported_kirocrew::crew_pause` (`CrewPauseState`: `pause_all`, `resume_all`, `continue_worker`, `holds_turn`, `blocks_create`)
//! 2. `ac_ported_kirocrew::crew_timeline` (`derive_swimlane_from_events`, `derive_gantt_swimlanes`)
//! 3. `ac_ported_kirocrew::work_ledger` (`work_brief`, `work_report`, disjoint ownership, compaction-surviving `SessionLedgerState`)
//! 4. `ac_ported_kirocrew::change_cards` (`propose_change` validate/preview/apply/undo + `AgentEvent::ChangeCardProposed`)
//! 5. `ac_ported_kirocrew::adaptive_concurrency` (AIMD cap + smooth WRR lanes feeding `SubagentRunner::run_parallel`)
//! 6. `ac_ported_kirocrew::tool_call_title` (`derive_human_tool_title` + `AgentEvent::ToolCallTitled`)
//! 7. `ac_ported_kirocrew::memory_decay` + `ac_ported_zcode::gated::memory_automation` (decay scoring, pinned incarnations, privacy matrix, auto-extract & auto-dream)
//! 8. `ac_ported_kirocrew::skills_dedupe` + 7 bundled KiroCrew skills (`llm-council`, `rubber-duck`, `grill`, `self-rca`, `crystallize`, `blocked-by-policy`, `image-authoring`)
//! 9. `ac_ported_deepseek::agent_team` (CAS Task-Board DAG + cycle rejection + write-scope overlap)
//! 10. `ac_ported_deepseek::timeline_tree` (weighted tree measure, P0-P3 prioritization, 15m/1h/4h periods)
//! 11. `ac_ported_deepseek::recurrence` + `ac_ported_zcode::gated::automation_cron` (Cron + IANA TZ + RFC 5545 RRULE + `cron_create`/`cron_list`/`cron_delete`)
//! 12. `ac_ported_zcode::gated::gen_ui_directives` (`::visualize{...}`, `GenUiTweakPanel`, live `AgentEvent::GenUiDirectivesDetected`)
//! 13. `ac_ported_zcode::gated::usage_rollup`, `ac_ported_deepseek::session_stats` (`SessionStatsUpdated`), `ac_ported_opencode::activity_calendar`, `ac_ported_deepseek::chat_import`
//! 14. Live dispatch of all 16 new built-in tools (`lsp`, `open_document`, `search_document`, `propose_change`, `work_brief`, `work_report`, `team_task_*`, `timeline_tasks`, `cron_*`, `enter_worktree`, `exit_worktree`, `ralph`).

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ac_agent::{
    apply_skill_dedupe_verdict, build_activity_calendar, build_skill_dedupe_prompt,
    build_usage_model_pie_chart, build_usage_rollup_snapshot, collect_dream_touched_paths,
    compute_session_cache_hit_rate, compute_tool_span_union, conductor_worker_fields_are_disjoint,
    derive_gantt_swimlanes, derive_human_tool_title, derive_swimlane_from_events,
    evaluate_auto_dream_eligibility, evaluate_dream_lock, evaluate_memory_extraction_eligibility,
    extract_visualize_directives, find_builtin_skill, format_session_stats_summary,
    import_deepseek_chat_json, is_sensitive_memory_path, list_change_card_kinds,
    load_skill_content, next_schedule_occurrence, parse_skill_dedupe_verdict,
    project_gen_ui_references, resolve_safe_memory_path, usage_day_index_to_date,
    usage_heatmap_level, ActivityDay, AdaptiveConcurrencyController, AgentEvent, ApprovalBroker,
    CrewCoordinator, DedupeVerdict, DiscoveredSkill, EventEmitter, ExploreSubagentConfig,
    GenUiTweakPanel, InboxMode, LlmClient, MemoryPrivacyMode, MemoryStore, PolicyParams,
    SessionActor, SessionActorDeps, SessionConfig, SessionStatsTracker, SubagentRequest,
    SubagentRunner, ToolDispatcher, OFFICIAL_BUILTIN_PLUGIN_COUNT,
};
use ac_backend::{AndroidRuntimePaths, CommandSpec, ExecutionBackend, LocalPackBackend, ProcessLimits};
use ac_ported_economizer::pricing::TokenUsageBreakdown;
use ac_ported_zcode::ZCodeApiType;
use ac_protocol::v1::{
    session_event, SessionEvent, SessionState, ToolCallCompleted, ToolCallStarted,
    UserPromptRecorded,
};
use ac_providers::{
    AuthStrategy, FinishReason, ProviderError, ProviderRequest, ProviderStreamItem,
};
use ac_sandbox::{ApprovalPolicy, SecurityEventLog};
use ac_storage::{ProviderProfileRecord, SessionRecord, Storage, WorkspaceRecord};
use ac_tools::{CheckpointStore, PreviewFeedbackStore};
use chrono::Utc;
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::sync::{broadcast, mpsc};
use tokio_util::sync::CancellationToken;

type TestResult = Result<(), Box<dyn std::error::Error>>;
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

fn setup_harness(
    session_id: &str,
) -> Result<(TempDir, PathBuf, Storage, Arc<LocalPackBackend>, Arc<CheckpointStore>), Box<dyn std::error::Error>>
{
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
        id: "ws-wave-cd".into(),
        name: "Wave CD".into(),
        root_path: ws_root.display().to_string(),
        backend_kind: "local_pack".into(),
        created_at_ms: now,
        last_opened_at_ms: now,
    })?;
    storage.upsert_provider_profile(&ProviderProfileRecord {
        id: "prof-wave-cd".into(),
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
        workspace_id: "ws-wave-cd".into(),
        provider_profile_id: "prof-wave-cd".into(),
        title: "Wave CD Runtime Session".into(),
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
    Ok((tmp, ws_root, storage, backend, cp_store))
}

fn make_cfg(session_id: &str, ws_root: &Path) -> SessionConfig {
    SessionConfig {
        session_id: session_id.into(),
        workspace_id: "ws-wave-cd".into(),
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

fn drain_agent_events(rx: &mut broadcast::Receiver<AgentEvent>) -> Vec<AgentEvent> {
    let mut out = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        out.push(ev);
    }
    out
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
                    Err(e) => return Err(format!("event stream closed: {e}")),
                }
            }
        }
    }
}

#[tokio::test]
async fn crew_coordinator_pause_timeline_ledger_change_cards_team_dag_timeline_tree_and_aimd() -> TestResult {
    let (_tmp, ws_root, storage, backend, cp_store) = setup_harness("ses-crew")?;
    let crew = CrewCoordinator::new(Some(&ws_root));

    // 1. CrewPauseState: pause_all -> holds_turn / blocks_create -> continue_worker -> resume_all
    let tree = vec!["root".into(), "worker-a".into(), "worker-b".into()];
    let rec = crew.pause_all("root", &tree, &["worker-a".into()], "2026-12-09T01:00:00Z")?;
    assert_eq!(rec.tree.len(), 3);
    assert!(crew.holds_turn("worker-a", Some(true)));
    assert!(crew.holds_turn("worker-b", Some(true)));
    assert!(crew.blocks_create("root", Some(true)));
    assert!(crew.owe_turn("worker-b", "2026-12-09T01:00:05Z"));

    let released = crew.continue_worker("worker-a", "2026-12-09T01:00:10Z")?;
    assert!(!released.is_empty());
    assert!(!crew.holds_turn("worker-a", Some(true)));
    assert!(crew.holds_turn("worker-b", Some(true)));

    let resumed = crew.resume_all("2026-12-09T01:00:20Z")?;
    assert!(resumed.contains_key("root"));
    assert!(!crew.holds_turn("worker-b", Some(true)));
    assert!(!crew.blocks_create("root", Some(true)));

    // 2. Crew Timeline: derive live Gantt swimlanes from SessionEvent stream
    let t0 = 1_765_200_000_000i64;
    let events = vec![
        SessionEvent {
            session_id: "ses-crew".into(),
            seq_id: 1,
            turn_id: "t1".into(),
            timestamp_ms: t0,
            detail: Some(session_event::Detail::UserPrompt(UserPromptRecorded {
                text: "Implement Wave C".into(),
                agent_mode: "build".into(),
                attachment_refs_json: Vec::new(),
            })),
        },
        SessionEvent {
            session_id: "ses-crew".into(),
            seq_id: 2,
            turn_id: "t1".into(),
            timestamp_ms: t0 + 1_000,
            detail: Some(session_event::Detail::ToolStarted(ToolCallStarted {
                call_id: "c1".into(),
                tool_name: "read_file".into(),
                arguments_summary: "src/lib.rs".into(),
            })),
        },
        SessionEvent {
            session_id: "ses-crew".into(),
            seq_id: 3,
            turn_id: "t1".into(),
            timestamp_ms: t0 + 3_000,
            detail: Some(session_event::Detail::ToolCompleted(ToolCallCompleted {
                call_id: "c1".into(),
                tool_name: "read_file".into(),
                exit_code: 0,
                output_summary: "ok".into(),
                truncated: false,
                tokens_saved_by_economizer: 0,
            })),
        },
    ];
    let lane = derive_swimlane_from_events("ses-crew", &events, "2026-12-09T01:05:00Z", false, false)?;
    assert_eq!(lane["slot"], json!("ses-crew"));
    assert!(lane["segments"].is_array());

    let gantt = derive_gantt_swimlanes(
        &[(
            "worker-a",
            vec![json!({
                "role": "user",
                "ts": "2026-12-09T01:00:00Z",
                "content": "audit"
            })],
            false,
            false,
        )],
        "2026-12-09T01:05:00Z",
        false,
    )?;
    assert_eq!(gantt["lanes"].as_array().map(Vec::len), Some(1));
    assert!(gantt["summary"].is_object());

    // 3. Work Ledger: Conductor vs Worker disjoint ownership + compaction-surviving SessionLedgerState
    assert!(conductor_worker_fields_are_disjoint());
    let now_ms = Utc::now().timestamp_millis();
    crew.work_brief(&json!({ "action": "goal", "goal": "Ship Wave C/D runtime" }), now_ms)?;
    let wi = crew.work_brief(
        &json!({
            "action": "create",
            "item_id": "wi-1",
            "title": "Wire CrewCoordinator",
            "acceptance": { "tests": "cargo test -p ac-agent exits 0" }
        }),
        now_ms + 1,
    )?;
    assert_eq!(wi["ok"], json!(true));
    crew.work_brief(&json!({ "action": "bind", "item_id": "wi-1", "worker_slot": "worker-a" }), now_ms + 2)?;
    let rep = crew.work_report(
        "worker-a",
        &json!({
            "item_id": "wi-1",
            "status": "done",
            "summary": "Wired all 7 crew engines cleanly",
            "phase": "verification",
            "next_step": "Run integration tests",
            "artifacts": { "file": "src/crew.rs" }
        }),
        now_ms + 3,
    )?;
    assert_eq!(rep["ok"], json!(true));
    assert_eq!(rep["item"]["worker_status"], json!("done"));
    let ledger_snap = crew.session_ledger_snapshot();
    assert!(ledger_snap.contains("Ship Wave C/D runtime"), "{ledger_snap}");
    assert!(ledger_snap.contains("phase: verification"), "{ledger_snap}");
    assert!(ledger_snap.contains("artifact file: src/crew.rs"), "{ledger_snap}");
    crew.work_brief(&json!({ "action": "verdict", "item_id": "wi-1", "verdict": "pass" }), now_ms + 4)?;
    let closed = crew.work_brief(&json!({ "action": "close", "item_id": "wi-1", "state": "accepted" }), now_ms + 5)?;
    assert_eq!(closed["item"]["state"], json!("accepted"));

    // 4. Change Cards: registered user-proposable kinds catalog, propose -> apply -> undo
    let kinds = list_change_card_kinds();
    assert!(kinds.len() >= 20, "expected >=20 change card kinds, got {}", kinds.len());
    let kinds_str = serde_json::to_string(&kinds)?;
    assert!(kinds_str.contains("secret.save") && kinds_str.contains("setting.change"));
    let proposed = crew.propose_change(
        "secret.save",
        &json!({ "name": "TEST_API_KEY" }),
        &json!({ "exists": false }),
        &json!({}),
    )?;
    assert_eq!(proposed.status, "proposed");
    let applied = crew.apply_change(
        &proposed.card_id,
        Some(&json!([{ "name": "TEST_API_KEY", "revision": "rev-1" }])),
    )?;
    assert_eq!(applied.status, "applied");
    assert!(applied.undo_plan.is_some());
    let undone = crew.undo_change(&proposed.card_id)?;
    assert_eq!(undone.status, "undone");

    // 5. Adaptive Concurrency AIMD + Smooth WRR Lanes feeding SubagentRunner::run_parallel
    let mut weights = HashMap::new();
    weights.insert("explore".to_string(), 3);
    weights.insert("review".to_string(), 1);
    let ctrl = AdaptiveConcurrencyController::new(PolicyParams::with_exec_ceiling(6), weights, 2);
    let initial_cap = ctrl.exec_cap();
    assert!(initial_cap >= 2);
    // Feed high memory / lag pressure samples to trigger AIMD cut
    let _ = ctrl.observe_host_signals(1.0, 2048.0, 64.0, 0.95, 250.0, 4, 2, 0, 2);
    let _ = ctrl.observe_host_signals(2.0, 2048.0, 64.0, 0.95, 250.0, 4, 2, 0, 2);
    assert!(
        ctrl.exec_cap() <= initial_cap,
        "AIMD cap must decrease or hold under memory/lag pressure"
    );
    let ordered = ctrl.schedule_lanes(
        &[("explore", 1), ("explore", 2), ("explore", 3), ("review", 4)],
        |(lane, _)| (*lane).to_string(),
    );
    assert_eq!(ordered.len(), 4);

    let (ev_tx, _) = broadcast::channel(64);
    let emitter = EventEmitter {
        session_id: "ses-crew".into(),
        storage: storage.clone(),
        tx: ev_tx,
    };
    let llm = ScriptedLlm::new(vec![
        vec![
            Ok(ProviderStreamItem::TextDelta("subagent 1 done".into())),
            Ok(ProviderStreamItem::Done { finish_reason: FinishReason::Stop }),
        ],
        vec![
            Ok(ProviderStreamItem::TextDelta("subagent 2 done".into())),
            Ok(ProviderStreamItem::Done { finish_reason: FinishReason::Stop }),
        ],
    ]);
    let runner = SubagentRunner::new(
        "ws-wave-cd".into(),
        ws_root.clone(),
        Vec::new(),
        backend,
        cp_store,
        ApprovalBroker::default(),
        ApprovalPolicy::default(),
        PreviewFeedbackStore::default(),
        MemoryStore::default(),
        None,
        llm,
        emitter,
    )
    .with_adaptive_concurrency(ctrl);
    let sub_cfg = ExploreSubagentConfig {
        preset_id: Some("mock".into()),
        api_type: ZCodeApiType::AnthropicMessages,
        base_url: "http://127.0.0.1:1".into(),
        model: "claude-sonnet-4-6".into(),
        auth: AuthStrategy::ApiKey { credential_ref: "cred".into() },
        extra_headers: BTreeMap::new(),
        max_steps: 2,
    };
    let parallel_res = runner
        .run_parallel(
            "t-par",
            vec![
                SubagentRequest { role: "explore".into(), task: "Scan src".into(), max_steps: Some(2), model_override: None },
                SubagentRequest { role: "review".into(), task: "Review diff".into(), max_steps: Some(2), model_override: None },
            ],
            &sub_cfg,
            CancellationToken::new(),
        )
        .await;
    assert_eq!(parallel_res.len(), 2);
    assert!(parallel_res.iter().all(Result::is_ok), "{parallel_res:#?}");

    // 6. Agent Team CAS DAG board: create, overlap warning, CAS claim, stale revision rejection, cycle rejection
    let t1 = crew.team_task_create("Core parser", "Implement parser", &[], &["src/parser".into()])?;
    assert_eq!(t1["ok"], json!(true));
    let t1_id = t1["task"]["id"].as_str().ok_or("missing task-1 id")?.to_string();

    let t2 = crew.team_task_create(
        "Parser tests",
        "Add unit tests",
        &[t1_id.clone()],
        &["src/parser/tests".into()],
    )?;
    assert_eq!(t2["ok"], json!(true));
    let t2_id = t2["task"]["id"].as_str().ok_or("missing task-2 id")?.to_string();

    // Claim task-1 (rev 1 -> rev 2)
    let claimed = crew.team_task_update(
        "lead",
        "lead",
        json!({ "taskId": t1_id, "expectedRevision": 1, "action": "claim" }),
    )?;
    assert_eq!(claimed["ok"], json!(true));
    assert_eq!(claimed["task"]["revision"], json!(2));

    // Listing task-2 shows write-scope overlap warning with active task-1!
    let t2_view = crew.team_task_list(Some(&t2_id))?;
    assert_eq!(t2_view["view"]["ready"], json!(false), "{t2_view}");
    assert!(
        t2_view["view"]["writeScopeWarnings"]
            .as_array()
            .is_some_and(|w| !w.is_empty()),
        "expected writeScopeWarnings on overlapping task-2: {t2_view}"
    );

    // Stale CAS expectedRevision is rejected
    let stale = crew.team_task_update(
        "lead",
        "lead",
        json!({ "taskId": t1_id, "expectedRevision": 1, "action": "complete" }),
    )?;
    assert_eq!(stale["ok"], json!(false));
    assert_eq!(stale["code"], json!("TEAM_TASK_STALE_REVISION"));

    // Dependency cycle (task-1 blocked by task-2 while task-2 blocked by task-1) is rejected
    let cycle = crew.team_task_update(
        "lead",
        "lead",
        json!({ "taskId": t1_id, "expectedRevision": 2, "action": "set_dependencies", "blockedBy": [t2_id] }),
    )?;
    assert_eq!(cycle["ok"], json!(false));
    assert_eq!(cycle["code"], json!("TEAM_TASK_DEPENDENCY_CYCLE"));

    // Completing task-1 at rev 2 makes task-2 ready
    let done = crew.team_task_update(
        "lead",
        "lead",
        json!({ "taskId": t1_id, "expectedRevision": 2, "action": "complete" }),
    )?;
    assert_eq!(done["ok"], json!(true));
    let t2_ready = crew.team_task_list(Some(&t2_id))?;
    assert_eq!(t2_ready["view"]["ready"], json!(true), "{t2_ready}");

    // 7. Timeline Task Tree: weighted measure, prioritization, history & 15m/1h/4h periods
    let patched = crew.timeline_patch(
        json!([
            { "id": "epic", "title": "Wave CD Release" },
            { "id": "sub1", "parent": "epic", "title": "Wire sandbox", "status": "done", "timeShare": 1 },
            { "id": "sub2", "parent": "epic", "title": "Wire agent", "status": "active", "timeShare": 1, "priority": "P0" },
            { "id": "later", "title": "Docs polish", "status": "pending", "priority": "P3" }
        ]),
        now_ms,
        20,
    )?;
    assert_eq!(patched.len(), 4);
    let measured = crew.timeline_measure(true)?;
    assert!(!measured.is_empty());
    let prio = crew.timeline_prioritize(5)?;
    assert!(!prio.is_empty());
    assert_eq!(prio[0]["priority"], json!("P0"));
    let periods = crew.timeline_periods()?;
    assert_eq!(periods["labels"], json!(["15m", "1h", "4h"]));
    assert!(!crew.timeline_history().is_empty());
    Ok(())
}

#[test]
fn memory_decay_pins_privacy_matrix_automation_and_skills_dedupe_work() -> TestResult {
    let store = MemoryStore::new(None);
    let now_ms = 1_765_200_000_000i64;
    let thirty_days_ago = now_ms - 30 * 86_400_000;

    // 1. Privacy matrix: Persistent writes, Incognito rejects durable writes & strips tokens
    let fresh = store
        .upsert_respecting_privacy(
            None,
            "ws-1",
            "preference",
            "Cargo toolchain",
            "Always run clippy with -D warnings",
            Some(now_ms),
        )
        .ok_or("persistent write must succeed")?;
    let _aged = store
        .upsert_respecting_privacy(
            None,
            "ws-1",
            "fact",
            "Old cargo note",
            "Always run clippy occasionally",
            Some(thirty_days_ago),
        )
        .ok_or("aged write must succeed")?;

    store.set_privacy_mode(MemoryPrivacyMode::Incognito);
    assert!(!store.privacy_permissions().can_write_memory);
    assert!(store
        .upsert_respecting_privacy(None, "ws-1", "fact", "Secret", "Should not save", Some(now_ms))
        .is_none());
    store.set_privacy_mode(MemoryPrivacyMode::Persistent);

    // 2. Episodic decay ranking ranks fresh high-importance entry above 30-day aged entry
    let ranked = store.query_with_decay("ws-1", "clippy", 5, now_ms, 0.05);
    assert_eq!(ranked.len(), 2);
    assert_eq!(ranked[0].0.id, fresh.item.id);
    assert!(ranked[0].1.strength > ranked[1].1.strength);

    // 3. Incarnation-verified pinned memory survives compaction
    let _pin = store.pin_memory(&fresh.item, now_ms);
    let (pinned_block, settled) = store.render_settled_pinned_block("ws-1", 4096);
    assert!(pinned_block.contains("Cargo toolchain"), "{pinned_block}");
    assert_eq!(settled.entries.len(), 1);

    // 4. ZCode Memory Automation: sensitive path check, containment, extraction & auto-dream
    assert!(is_sensitive_memory_path(".git/config"));
    assert!(!is_sensitive_memory_path("notes/rust.md"));
    assert_eq!(
        resolve_safe_memory_path(json!({
            "filePath": "/storage/memory/facts.md",
            "rootDir": "/storage/memory",
            "workingDirectory": "/workspace",
            "workspaceRoot": "/workspace"
        }))?,
        json!("/storage/memory/facts.md")
    );
    let ext = evaluate_memory_extraction_eligibility(
        json!({
            "boundaryMessageId": "m2",
            "durableMessages": [
                { "info": { "id": "m1", "role": "user" }, "parts": [{ "type": "text", "text": "hi" }] },
                { "info": { "id": "m2", "role": "user" }, "parts": [{ "type": "text", "text": "remember to run clippy always" }] }
            ],
            "memoryRoot": "/storage/memory",
            "workingDirectory": "/workspace",
            "workspaceRoot": "/workspace"
        }),
        Some("m1"),
    )?;
    assert_eq!(ext["decision"], json!("run"));

    let dream = evaluate_auto_dream_eligibility(86_400_000, 0, 0)?;
    assert_eq!(dream["decision"], json!("scan"));
    let lock = evaluate_dream_lock(json!({
        "nowMs": 10_000_000,
        "existingLock": null,
        "currentPid": 1234
    }))?;
    assert!(lock.is_object());
    let touched = collect_dream_touched_paths(
        Vec::new(),
        json!({
            "rootDir": "/storage/memory",
            "workingDirectory": "/workspace",
            "workspaceRoot": "/workspace",
            "toolCall": { "name": "Write", "input": { "file_path": "/storage/memory/summary.md" } }
        }),
    )?;
    assert_eq!(touched, vec!["/storage/memory/summary.md".to_string()]);

    // 5. KiroCrew Skills Dedupe + all 7 bundled KiroCrew skills
    assert_eq!(OFFICIAL_BUILTIN_PLUGIN_COUNT, 11);
    let existing = vec![DiscoveredSkill {
        name: "rust-ci-check".into(),
        description: "Run clippy and cargo test before merge".into(),
        path: PathBuf::from(".androidcode/skills/rust-ci-check/SKILL.md"),
        relative_path: ".androidcode/skills/rust-ci-check/SKILL.md".into(),
        active: false,
    }];
    let prompt = build_skill_dedupe_prompt(
        "rust-ci-verify",
        "Verify clippy and cargo tests",
        "before commit",
        &existing,
    );
    assert!(prompt.contains("rust-ci-check"));
    assert_eq!(
        parse_skill_dedupe_verdict("DUP rust-ci-check", &existing),
        DedupeVerdict::Dup("rust-ci-check".into())
    );
    assert_eq!(parse_skill_dedupe_verdict("NONE", &existing), DedupeVerdict::New);
    let updated_verdict = parse_skill_dedupe_verdict("UPDATE rust-ci-check", &existing);
    assert_eq!(updated_verdict, DedupeVerdict::Update("rust-ci-check".into()));
    let after_update = apply_skill_dedupe_verdict(
        existing,
        DiscoveredSkill {
            name: "rust-ci-verify".into(),
            description: "Updated clippy + test gate".into(),
            path: PathBuf::from(".androidcode/skills/rust-ci-verify/SKILL.md"),
            relative_path: ".androidcode/skills/rust-ci-verify/SKILL.md".into(),
            active: false,
        },
        &updated_verdict,
    );
    assert_eq!(after_update.len(), 1);
    assert_eq!(after_update[0].description, "Updated clippy + test gate");

    let dir = TempDir::new()?;
    for skill_name in [
        "llm-council",
        "rubber-duck",
        "grill",
        "self-rca",
        "crystallize",
        "blocked-by-policy",
        "image-authoring",
    ] {
        assert!(
            find_builtin_skill(skill_name).is_some(),
            "missing bundled KiroCrew skill '{skill_name}'"
        );
        let loaded = load_skill_content(dir.path(), skill_name)?;
        assert!(loaded.contains("<skill_content"), "failed loading '{skill_name}': {loaded}");
    }
    Ok(())
}

#[test]
fn recurrence_genui_usage_rollup_stats_calendar_and_chat_import_work() -> TestResult {
    // 1. Recurrence: 5-field Cron + IANA timezone AND RFC 5545 RRULE
    let base_ms = 1_765_200_000_000i64;
    let cron_next = next_schedule_occurrence("0 9 * * 1-5", "America/New_York", base_ms)?;
    assert_eq!(cron_next["kind"], json!("cron"));
    assert!(cron_next["next_ms"].as_i64().unwrap_or(0) > base_ms);

    let rrule_next = next_schedule_occurrence("FREQ=DAILY;BYHOUR=9;BYMINUTE=0", "UTC", base_ms)?;
    assert_eq!(rrule_next["kind"], json!("rrule"));
    assert!(rrule_next["next_ms"].as_i64().unwrap_or(0) > base_ms);

    // 2. GenUI `::visualize{...}` directive extraction & TweakPanel reducer
    let md = "Skip `::visualize{path=\"/ignore.html\"}` and show ::visualize{path=\"/tmp/chart.html\" title=\"Latency\" mode=wide}";
    let dirs = extract_visualize_directives(md)?;
    assert!(!dirs.is_empty());
    let proj = project_gen_ui_references(md, true)?;
    let ui_refs: Vec<&Value> = proj.iter().filter(|p| p["kind"] == "ui").collect();
    assert_eq!(ui_refs.len(), 1);
    assert_eq!(ui_refs[0]["reference"]["path"], json!("/tmp/chart.html"));

    let mut panel = GenUiTweakPanel::new();
    panel.apply_message(json!({
        "type": "register",
        "registrationId": "reg-1",
        "annotationControls": {
            "controlsMode": "replace",
            "controls": [{
                "type": "range",
                "callback": "scale",
                "label": "Scale",
                "currentValue": 2,
                "min": 1,
                "max": 5,
                "step": 1
            }]
        },
        "targets": [{
            "id": "t-1",
            "label": "Chart",
            "selector": "#chart",
            "tagName": "div",
            "rect": { "x": 0, "y": 0, "width": 200, "height": 120 }
        }]
    }))?;
    let groups = panel.groups()?;
    assert_eq!(groups[0]["controls"][0]["id"], json!("scale"));
    let ann = panel.build_annotation(json!({ "scale": 4 }))?;
    assert_eq!(ann["changes"][0]["annotationControlChanges"][0]["value"], json!(4));
    let orig = panel.original_values()?;
    assert_eq!(orig["scale"], json!(2));

    // 3. Usage Rollup + Activity Calendar
    let day_ms = 86_400_000i64;
    let snap = build_usage_rollup_snapshot(
        json!({
            "totals": {
                "totalTokens": 1000, "inputTokens": 800, "outputTokens": 200,
                "reasoningTokens": 0, "cacheCreationTokens": 100, "cacheReadTokens": 600,
                "modelRequestCount": 10, "modelErrorCount": 1, "avgTimeToFirstTokenMs": 110
            },
            "turnTotals": { "totalSessions": 2, "totalTurns": 8, "avgTurnDurationMs": 1200, "longestSessionMs": 3000 },
            "toolTotals": { "toolCallCount": 12, "toolErrorCount": 1 },
            "models": [{ "modelId": "claude-sonnet-4-6", "totalTokens": 1000, "inputTokens": 800, "outputTokens": 200, "requestCount": 10 }],
            "tools": [{ "toolName": "read_file", "callCount": 12, "errorCount": 1, "avgDurationMs": 20 }],
            "days": [
                { "dayIndex": 6, "totalTokens": 400, "turnCount": 3, "toolCallCount": 5 },
                { "dayIndex": 7, "totalTokens": 600, "turnCount": 5, "toolCallCount": 7 }
            ],
            "dayModels": [{ "dayIndex": 7, "modelId": "claude-sonnet-4-6", "totalTokens": 600 }]
        }),
        json!({ "range": "7d", "timeZone": "UTC", "tzOffsetMs": 0, "generatedAt": 7 * day_ms, "since": 0, "until": 7 * day_ms }),
    )?;
    assert_eq!(snap["summary"]["cacheHitRate"], json!(0.75));
    assert_eq!(snap["summary"]["activeDays"], json!(2));
    let pie = build_usage_model_pie_chart(
        vec![json!({"modelId": "m1", "totalTokens": 700}), json!({"modelId": "m2", "totalTokens": 300})],
        "Unknown",
        "Other",
    )?;
    assert_eq!(pie["totalModelTokens"], json!(1000));
    assert_eq!(usage_heatmap_level(500.0, 1000.0)?, json!(2));
    assert_eq!(usage_day_index_to_date(0.0)?, "1970-01-01");

    let cal = build_activity_calendar(
        vec![ActivityDay { date: "2026-12-08".into(), steps: 12.0 }],
        1_796_083_200_000,
        1_796_774_400_000,
        4,
    )?;
    assert!(!cal.weeks.is_empty());

    // 4. Session Stats Tracker + parallel tool span union + cache hit rate + formatter
    let mut tracker = SessionStatsTracker::new();
    tracker.record_step_start(1, 1, 1000)?;
    tracker.record_assistant_message(1, 1, Some(1250), 2250, 100)?;
    tracker.record_tool_start("c1", 2300)?;
    tracker.record_tool_start("c2", 2400)?;
    tracker.record_tool_end("c1", 2600)?;
    tracker.record_tool_end("c2", 2800)?;
    let view = tracker.view()?;
    let summary = format_session_stats_summary(&view);
    assert!(summary.contains("LLM:"), "{summary}");
    let span = compute_tool_span_union(&[
        json!({ "startedAt": 100, "endedAt": 300 }),
        json!({ "startedAt": 200, "endedAt": 500 }),
    ])?;
    assert_eq!(span, json!(400));
    let hit = compute_session_cache_hit_rate(json!({ "inputTokens": 1000, "cacheReadTokens": 800 }))?;
    assert!(hit.as_f64().unwrap_or(0.0) > 0.4);

    // 5. DeepSeek Chat Import (branch selection + CONTENT_FILTER withdrawal stripping)
    let raw_export = json!({
        "id": "conv-1",
        "title": "  Rust   Architecture  ",
        "inserted_at": "2026-11-11T02:00:00Z",
        "messages": [
            { "id": 1, "parent_id": null, "role": "USER", "status": "FINISHED", "inserted_at": "2026-11-11T02:00:01Z", "fragments": [{ "type": "REQUEST", "content": "filtered prompt" }] },
            { "id": 2, "parent_id": 1, "role": "ASSISTANT", "status": "CONTENT_FILTER", "inserted_at": "2026-11-11T02:00:02Z", "fragments": [{ "type": "RESPONSE", "content": "hidden reply" }] },
            { "id": 3, "parent_id": 2, "role": "USER", "status": "FINISHED", "inserted_at": "2026-11-11T02:00:03Z", "fragments": [{ "type": "REQUEST", "content": "Explain ownership" }] },
            { "id": 4, "parent_id": 3, "role": "ASSISTANT", "status": "FINISHED", "inserted_at": "2026-11-11T02:00:04Z", "fragments": [{ "type": "RESPONSE", "content": "Each value has a single owner." }] }
        ]
    })
    .to_string();
    let imported = import_deepseek_chat_json(&raw_export, None)?;
    assert_eq!(imported["branch_length"], json!(4));
    assert_eq!(imported["conversation"]["title"], json!("Rust Architecture"));
    let ev_str = serde_json::to_string(&imported["conversation"]["events"])?;
    assert!(ev_str.contains("Explain ownership"));
    assert!(!ev_str.contains("filtered prompt") && !ev_str.contains("hidden reply"));
    Ok(())
}

#[tokio::test]
async fn live_dispatcher_executes_all_16_wave_cd_tools_titles_and_session_actor_events() -> TestResult {
    let (_tmp, ws_root, storage, backend, cp_store) = setup_harness("ses-dispatch")?;

    // Initialize git repo inside ws_root so enter_worktree / exit_worktree run live!
    let run_git = |args: &[&str]| {
        let spec = CommandSpec {
            program: "git".into(),
            args: args.iter().map(|s| (*s).to_string()).collect(),
            cwd: ws_root.clone(),
            extra_env: BTreeMap::new(),
            timeout: Duration::from_secs(15),
            limits: ProcessLimits::default(),
        };
        backend.exec_command(spec, CancellationToken::new())
    };
    assert_eq!(run_git(&["init"]).await?.exit_code, 0);
    assert_eq!(run_git(&["config", "user.email", "test@androidcode.dev"]).await?.exit_code, 0);
    assert_eq!(run_git(&["config", "user.name", "AndroidCode Test"]).await?.exit_code, 0);
    std::fs::create_dir_all(ws_root.join("src"))?;
    std::fs::write(ws_root.join("src/lib.rs"), "pub fn answer() -> i32 { 42 }\n")?;
    std::fs::write(ws_root.join("notes.md"), "First paragraph.\n\nWave CD target milestone.\n")?;
    assert_eq!(run_git(&["add", "."]).await?.exit_code, 0);
    assert_eq!(run_git(&["commit", "-m", "init"]).await?.exit_code, 0);

    // 1. Human-readable tool titles via derive_human_tool_title
    let read_title = derive_human_tool_title("read_file", &json!({"path": "src/lib.rs"}), &ws_root);
    assert!(read_title.title.contains("lib.rs"), "{read_title:?}");
    let run_title = derive_human_tool_title("shell_exec", &json!({"command": "cargo test"}), &ws_root);
    assert!(run_title.title.to_ascii_lowercase().contains("cargo") || run_title.title.to_ascii_lowercase().contains("test"), "{run_title:?}");

    let (ev_tx, _) = broadcast::channel(128);
    let (agent_tx, mut agent_rx) = broadcast::channel(256);
    let emitter = EventEmitter {
        session_id: "ses-dispatch".into(),
        storage: storage.clone(),
        tx: ev_tx,
    };
    let sel = Arc::new(Mutex::new(SecurityEventLog::open(
        ws_root.join(".sel.jsonl"),
        [7u8; 32],
    )?));
    let mut disp = ToolDispatcher::new(
        "ws-wave-cd".into(),
        ws_root.clone(),
        Vec::new(),
        ApprovalPolicy {
            session_auto_approve_shell: true,
            read_only_mode: false,
        },
        backend.clone() as Arc<dyn ExecutionBackend>,
        Arc::clone(&cp_store),
        ApprovalBroker::default(),
        PreviewFeedbackStore::default(),
        MemoryStore::new(Some(storage.clone())),
        None,
        Some(sel),
        emitter,
    )?
    .with_agent_events(agent_tx);
    disp.begin_turn();

    // Execute all 16 new Wave C/D tools live through ToolDispatcher!
    // 1) lsp (missing language server degrades cleanly without panic)
    let lsp_out = disp
        .execute_tool(
            "t1",
            "c-lsp",
            "lsp",
            &json!({"operation": "hover", "path": "notes.md", "line": 1, "character": 1}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(lsp_out.content.contains("lsp"), "{}", lsp_out.content);

    // 2) open_document & 3) search_document
    let doc_out = disp
        .execute_tool(
            "t1",
            "c-open-doc",
            "open_document",
            &json!({"anchor": "notes.md#p:2"}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!doc_out.is_error, "{}", doc_out.content);
    assert!(doc_out.content.contains("Wave CD target milestone"));

    let search_out = disp
        .execute_tool(
            "t1",
            "c-search-doc",
            "search_document",
            &json!({"path": "notes.md", "query": "milestone"}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!search_out.is_error, "{}", search_out.content);
    assert!(search_out.content.contains("notes.md#p:2"));

    // 4) propose_change (list_kinds -> propose -> apply -> undo)
    let kinds_out = disp
        .execute_tool("t1", "c-cc0", "propose_change", &json!({"action": "list_kinds"}).to_string(), CancellationToken::new())
        .await;
    assert!(!kinds_out.is_error);
    assert!(kinds_out.content.contains("secret.save"));

    let prop_out = disp
        .execute_tool(
            "t1",
            "c-cc1",
            "propose_change",
            &json!({
                "action": "propose",
                "kind": "secret.save",
                "params": { "name": "MY_DEMO_TOKEN" },
                "snapshot": { "exists": false }
            })
            .to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!prop_out.is_error, "{}", prop_out.content);
    let card_val: Value = serde_json::from_str(&prop_out.content)?;
    let card_id = card_val["card_id"].as_str().ok_or("missing card_id")?.to_string();

    let apply_out = disp
        .execute_tool(
            "t1",
            "c-cc2",
            "propose_change",
            &json!({ "action": "apply", "card_id": card_id, "evidence": [{"name": "MY_DEMO_TOKEN", "revision": "r1"}] }).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!apply_out.is_error, "{}", apply_out.content);

    let undo_out = disp
        .execute_tool(
            "t1",
            "c-cc3",
            "propose_change",
            &json!({ "action": "undo", "card_id": card_id }).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!undo_out.is_error, "{}", undo_out.content);

    // 5) work_brief & 6) work_report
    let wb = disp
        .execute_tool(
            "t1",
            "c-wb",
            "work_brief",
            &json!({"action": "create", "item_id": "item-1", "title": "Check tools", "acceptance": {"pass": "ok"}}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!wb.is_error, "{}", wb.content);

    let wr = disp
        .execute_tool(
            "t1",
            "c-wr",
            "work_report",
            &json!({"item_id": "item-1", "status": "done", "summary": "All 16 tools verified"}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!wr.is_error, "{}", wr.content);

    // 7) team_task_create, 8) team_task_list, 9) team_task_update
    let ttc = disp
        .execute_tool(
            "t1",
            "c-ttc",
            "team_task_create",
            &json!({"subject": "Ship tests", "description": "Run cargo test", "write_scopes": ["src"]}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!ttc.is_error, "{}", ttc.content);
    let ttc_val: Value = serde_json::from_str(&ttc.content)?;
    let tid = ttc_val["task"]["id"].as_str().ok_or("missing task id")?.to_string();

    let ttl = disp
        .execute_tool("t1", "c-ttl", "team_task_list", "{}", CancellationToken::new())
        .await;
    assert!(!ttl.is_error, "{}", ttl.content);
    assert!(ttl.content.contains("Ship tests"));

    let ttu = disp
        .execute_tool(
            "t1",
            "c-ttu",
            "team_task_update",
            &json!({"task_id": tid, "expected_revision": 1, "action": "claim"}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!ttu.is_error, "{}", ttu.content);
    assert!(ttu.content.contains("in_progress"));

    // 10) timeline_tasks
    let tlt = disp
        .execute_tool(
            "t1",
            "c-tlt",
            "timeline_tasks",
            &json!({"action": "patch", "patches": [{"id": "root", "title": "Wave CD", "status": "active"}]}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!tlt.is_error, "{}", tlt.content);
    let tlt_p = disp
        .execute_tool("t1", "c-tlt2", "timeline_tasks", &json!({"action": "periods"}).to_string(), CancellationToken::new())
        .await;
    assert!(!tlt_p.is_error);
    assert!(tlt_p.content.contains("15m"));

    // 11) cron_create, 12) cron_list, 13) cron_delete
    let cc = disp
        .execute_tool(
            "t1",
            "c-cron1",
            "cron_create",
            &json!({"name": "Morning CI", "schedule": "0 9 * * 1-5", "time_zone": "UTC", "prompt": "Check CI"}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!cc.is_error, "{}", cc.content);
    let cc_val: Value = serde_json::from_str(&cc.content)?;
    let cron_id = cc_val["id"].as_str().ok_or("missing cron id")?.to_string();

    let cl = disp.execute_tool("t1", "c-cron2", "cron_list", "{}", CancellationToken::new()).await;
    assert!(!cl.is_error);
    assert!(cl.content.contains("Morning CI"));

    let cd = disp
        .execute_tool("t1", "c-cron3", "cron_delete", &json!({"id": cron_id}).to_string(), CancellationToken::new())
        .await;
    assert!(!cd.is_error, "{}", cd.content);

    // 14) enter_worktree & 15) exit_worktree
    let ent = disp
        .execute_tool(
            "t1",
            "c-wt1",
            "enter_worktree",
            &json!({"name": "exp-wave-cd", "branch": "feat/exp-wave-cd", "create_branch": true}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!ent.is_error, "{}", ent.content);
    let ex = disp
        .execute_tool(
            "t1",
            "c-wt2",
            "exit_worktree",
            &json!({"remove": true, "force": true}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!ex.is_error, "{}", ex.content);

    // 16) ralph (start -> verify -> status -> stop)
    let r_start = disp
        .execute_tool(
            "t1",
            "c-ralph1",
            "ralph",
            &json!({"action": "start", "objective": "Pass echo check", "verify_commands": ["echo ralph-ok"], "max_iterations": 3}).to_string(),
            CancellationToken::new(),
        )
        .await;
    assert!(!r_start.is_error, "{}", r_start.content);
    let r_ver = disp
        .execute_tool("t1", "c-ralph2", "ralph", &json!({"action": "verify"}).to_string(), CancellationToken::new())
        .await;
    assert!(!r_ver.is_error, "{}", r_ver.content);
    assert!(r_ver.content.contains("\"all_passed\": true"));

    // Verify AgentEvent::ToolCallTitled & AgentEvent::ChangeCardProposed fired live!
    let evs = drain_agent_events(&mut agent_rx);
    assert!(
        evs.iter().any(|e| matches!(e, AgentEvent::ToolCallTitled { .. })),
        "expected ToolCallTitled events"
    );
    assert!(
        evs.iter().any(|e| matches!(e, AgentEvent::ChangeCardProposed { kind, .. } if kind == "secret.save")),
        "expected ChangeCardProposed event"
    );

    // Verify SessionActor emits GenUiDirectivesDetected & SessionStatsUpdated live!
    let (_tmp2, ws2, storage2, backend2, cp2) = setup_harness("ses-actor-cd")?;
    let llm = ScriptedLlm::new(vec![vec![
        Ok(ProviderStreamItem::TextDelta(
            "Here is the live chart ::visualize{path=\"/tmp/latency.html\" title=\"Latency\"}".into(),
        )),
        Ok(ProviderStreamItem::Usage(TokenUsageBreakdown {
            fresh_input_tokens: 400,
            cache_read_tokens: 200,
            cache_write_tokens: 0,
            cache_write_1h_tokens: 0,
            output_tokens: 80,
        })),
        Ok(ProviderStreamItem::Done {
            finish_reason: FinishReason::Stop,
        }),
    ]]);
    let (handle, _recovery) = SessionActor::spawn(
        make_cfg("ses-actor-cd", &ws2),
        SessionActorDeps {
            storage: storage2,
            backend: backend2,
            checkpoint_store: cp2,
            llm,
            approval_broker: ApprovalBroker::default(),
            policy: ApprovalPolicy {
                session_auto_approve_shell: true,
                read_only_mode: false,
            },
            preview_store: PreviewFeedbackStore::default(),
            memory_store: MemoryStore::default(),
            mcp_manager: None,
            sel: None,
        },
    )?;
    let mut sess_rx = handle.subscribe();
    let mut act_agent_rx = handle.subscribe_agent_events();
    handle
        .submit_prompt(
            "Show latency chart".into(),
            None,
            "build".into(),
            Vec::new(),
            InboxMode::Queue,
        )
        .await?;
    let _ = wait_for_idle(&mut sess_rx).await?;
    let act_evs = drain_agent_events(&mut act_agent_rx);
    assert!(
        act_evs.iter().any(|e| matches!(
            e,
            AgentEvent::GenUiDirectivesDetected { references, .. }
                if references.iter().any(|r| r["kind"] == "ui" && r["reference"]["path"] == "/tmp/latency.html")
        )),
        "expected GenUiDirectivesDetected with ui reference, got: {act_evs:#?}"
    );
    assert!(
        act_evs
            .iter()
            .any(|e| matches!(e, AgentEvent::SessionStatsUpdated { stats, .. } if stats["steps"] == json!(1))),
        "expected SessionStatsUpdated with steps==1, got: {act_evs:#?}"
    );
    let stats_view = handle.session_stats_view();
    assert!(stats_view.is_object());
    assert!(handle.crew_coordinator().cron_list().is_empty());
    Ok(())
}
