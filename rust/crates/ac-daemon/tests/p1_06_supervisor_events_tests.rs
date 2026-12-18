//! P1-06 tests: ProcessSupervisor (process tree, UID process count gates 20/28, PSS parsing & 60%
//! pressure, external SIGKILL detection, services.toml parser + backoff 1s->30s max 5 retries)
//! and EventBus schema v1 (all event types, 2s deduplication by message+file+line, 20-event /
//! 15-stack-line / 4KB secret-redacted terminal tail caps).

use std::collections::BTreeMap;
use std::sync::Arc;

use ac_backend::ProcTag;
use ac_daemon::events::{
    EventBus, EventLocation, EventSeverity, RuntimeEvent, RuntimeEventKind,
    MAX_AGENT_CONTEXT_EVENTS, MAX_STACK_LINES, MAX_TERMINAL_TAIL_BYTES,
    RUNTIME_EVENT_SCHEMA_VERSION,
};
use ac_daemon::supervisor::{
    build_descendant_pids, parse_meminfo_total_kb, parse_proc_stat_pid_ppid,
    parse_smaps_rollup_pss_kb, ProcessSupervisor, RestartPolicy, ServiceRestartDecision,
    ServiceRestartTracker, ServicesConfig, SpawnGateDecision, DEFAULT_MEMORY_PRESSURE_PCT,
    PROCESS_COUNT_BLOCK_THRESHOLD, PROCESS_COUNT_WARN_THRESHOLD,
};

#[test]
fn event_bus_schema_v1_dedups_within_2s_and_caps_agent_context_with_secret_redaction() {
    let bus = EventBus::new(64);
    let secret = "sk-proj-superSecretTokenValue1234567890abcdef";

    let mk_err = |msg: &str, line: u32| {
        let mut stack_lines = Vec::new();
        for i in 1..=30 {
            stack_lines.push(format!("frame{i}@src/App.tsx:{i}:1 token={secret}"));
        }
        let big_tail = format!("{}END_MARKER token={secret}", "x".repeat(6000));
        RuntimeEvent::new(
            RuntimeEventKind::PreviewRuntimeError,
            "ws_8f2c",
            "instant",
            EventSeverity::Error,
            format!("{msg} {secret}"),
        )
        .with_location(EventLocation {
            file: "src/components/TodoList.tsx".to_string(),
            line,
            col: 22,
        })
        .with_stack(stack_lines.join("\n"))
        .with_terminal_tail(big_tail)
    };

    // Publish 3 identical errors inside 2s window -> deduped into 1 event with count=3.
    let e1 = bus.publish_at(mk_err("Cannot read properties of undefined", 14), 10_000);
    assert_eq!(e1.v, RUNTIME_EVENT_SCHEMA_VERSION);
    assert_eq!(e1.count, 1);
    let e2 = bus.publish_at(mk_err("Cannot read properties of undefined", 14), 10_500);
    assert_eq!(e2.count, 2);
    let e3 = bus.publish_at(mk_err("Cannot read properties of undefined", 14), 11_900);
    assert_eq!(e3.count, 3);

    // Same error AFTER 2s window -> starts a new event entry with count=1.
    let e4 = bus.publish_at(mk_err("Cannot read properties of undefined", 14), 14_500);
    assert_eq!(e4.count, 1);

    // Verify JSON schema v1 field names & secret redaction & stack/tail caps.
    let json = serde_json::to_value(&e3).expect("serialize runtime event");
    assert_eq!(json["v"], 1);
    assert_eq!(json["type"], "preview.runtime_error");
    assert_eq!(json["ws"], "ws_8f2c");
    assert_eq!(json["backend"], "instant");
    assert_eq!(json["severity"], "error");
    assert_eq!(json["count"], 3);
    assert_eq!(json["location"]["file"], "src/components/TodoList.tsx");
    assert_eq!(json["location"]["line"], 14);
    assert!(!e3.message.contains(secret), "secret leaked in message");
    let stack = e3.stack.as_deref().unwrap_or("");
    assert!(!stack.contains(secret), "secret leaked in stack");
    // 15 kept frames + 1 omitted footer line at most.
    assert!(
        stack.lines().count() <= MAX_STACK_LINES + 1,
        "stack lines exceeded cap: {}",
        stack.lines().count()
    );
    let tail = e3.terminal_tail.as_deref().unwrap_or("");
    assert!(!tail.contains(secret), "secret leaked in terminal_tail");
    assert!(
        tail.len() <= MAX_TERMINAL_TAIL_BYTES,
        "terminal_tail exceeded 4KB: {}",
        tail.len()
    );
    assert!(
        tail.contains("END_MARKER"),
        "tail should preserve newest bytes"
    );

    // Publish 30 distinct events -> agent context must cap at MAX_AGENT_CONTEXT_EVENTS (20).
    for i in 0..30u32 {
        bus.publish_at(
            RuntimeEvent::new(
                RuntimeEventKind::BuildError,
                "ws_cap",
                "instant",
                EventSeverity::Error,
                format!("error #{i}"),
            ),
            20_000 + i64::from(i) * 10,
        );
    }
    let ctx = bus.recent_for_agent("ws_cap", None);
    assert_eq!(ctx.len(), MAX_AGENT_CONTEXT_EVENTS);
    assert_eq!(ctx.last().map(|e| e.message.as_str()), Some("error #29"));
}

#[test]
fn supervisor_counts_processes_detects_external_sigkill_and_parses_procfs_pss() {
    let bus = Arc::new(EventBus::new(64));
    let sup = ProcessSupervisor::new(Arc::clone(&bus));

    // Process count gates: <20 Allow, >=20 Warn, >=28 Block (for non-essential).
    assert!(matches!(
        sup.evaluate_spawn_gate("ws1", "proot", 12, false),
        SpawnGateDecision::Allow { current_count: 12 }
    ));
    assert!(matches!(
        sup.evaluate_spawn_gate("ws1", "proot", PROCESS_COUNT_WARN_THRESHOLD, false),
        SpawnGateDecision::Warn { current_count: 20 }
    ));
    assert!(matches!(
        sup.evaluate_spawn_gate("ws1", "proot", PROCESS_COUNT_BLOCK_THRESHOLD, false),
        SpawnGateDecision::Block { current_count: 28 }
    ));
    // Essential spawn (e.g. user-confirmed) warns instead of hard blocking.
    assert!(matches!(
        sup.evaluate_spawn_gate("ws1", "proot", PROCESS_COUNT_BLOCK_THRESHOLD, true),
        SpawnGateDecision::Warn { current_count: 28 }
    ));

    // Register two processes: one killed externally by SIGKILL (9), one killed by supervisor.
    sup.register_process(1001, "ws1", "proot", ProcTag::Agent);
    sup.register_process(1002, "ws1", "proot", ProcTag::User);
    sup.mark_supervisor_kill(1002);

    let ev_ext = sup.record_exit(1001, None, Some(9));
    assert_eq!(ev_ext.event_type, RuntimeEventKind::ProcessKilledExternally);
    assert!(ev_ext.hint.is_some());

    let ev_sup = sup.record_exit(1002, None, Some(9));
    assert_eq!(ev_sup.event_type, RuntimeEventKind::ProcessExit);

    // /proc/<pid>/stat parser handles comm with spaces and parentheses.
    let stat_line = "4242 (node (worker) 1) S 1001 4242 1001 0 -1 4194304";
    assert_eq!(parse_proc_stat_pid_ppid(stat_line), Some((4242, 1001)));

    let edges = vec![(1001, 1), (4242, 1001), (4243, 4242), (9999, 1)];
    let tree = build_descendant_pids(1001, &edges);
    assert_eq!(tree, vec![1001, 4242, 4243]);

    // /proc/<pid>/smaps_rollup & /proc/meminfo parsers + 60% pressure trigger.
    let smaps = "55c92b000000-7ffd00000000 ---p 00000000 00:00 0 [rollup]\nRss: 3500000 kB\nPss: 3100000 kB\n";
    let meminfo = "MemTotal:       5000000 kB\nMemFree:        1000000 kB\n";
    let pss = parse_smaps_rollup_pss_kb(smaps).expect("pss");
    let total = parse_meminfo_total_kb(meminfo).expect("memtotal");
    assert_eq!(pss, 3_100_000);
    assert_eq!(total, 5_000_000);
    assert!(sup.evaluate_memory_pressure("ws1", "proot", pss, total, DEFAULT_MEMORY_PRESSURE_PCT));

    let mut roots = BTreeMap::new();
    roots.insert(1001u32, ProcTag::Agent);
    let mut pss_map = BTreeMap::new();
    pss_map.insert(1001u32, 100_000);
    pss_map.insert(4242u32, 200_000);
    pss_map.insert(4243u32, 50_000);
    let grouped = sup.group_pss_by_tag(&roots, &edges, &pss_map);
    assert_eq!(grouped.get("agent").copied(), Some(350_000));
}

#[test]
fn services_toml_parses_and_restart_backoff_caps_at_30s_and_5_retries() {
    let raw = r#"
[[service]]
name    = "api"
cmd     = "uvicorn app.main:app --host 127.0.0.1 --port 8000 --reload"
cwd     = "apps/api"
restart = "on-failure"

[[service]]
name    = "redis"
cmd     = "redis-server --save '' --appendonly no --port 6379"
restart = "always"
"#;
    let cfg = ServicesConfig::parse_toml(raw).expect("parse services.toml");
    assert_eq!(cfg.service.len(), 2);
    assert_eq!(cfg.service[0].name, "api");
    assert_eq!(cfg.service[0].cwd.as_deref(), Some("apps/api"));
    assert_eq!(cfg.service[0].restart, RestartPolicy::OnFailure);
    assert_eq!(cfg.service[1].restart, RestartPolicy::Always);

    let mut tracker = ServiceRestartTracker::default();
    // Clean exit 0 with on-failure does NOT restart.
    assert_eq!(
        tracker.record_exit("api", RestartPolicy::OnFailure, 0),
        ServiceRestartDecision::DoNotRestart
    );
    // Clean exit 0 with always DOES restart (attempt 1 -> 1s).
    assert_eq!(
        tracker.record_exit("redis", RestartPolicy::Always, 0),
        ServiceRestartDecision::RestartAfter {
            delay_secs: 1,
            attempt: 1
        }
    );

    // 5 consecutive failures -> backoff 1s, 2s, 4s, 8s, 16s; 6th -> Exhausted.
    let expected = [1u64, 2, 4, 8, 16];
    for (idx, secs) in expected.iter().enumerate() {
        assert_eq!(
            tracker.record_exit("api", RestartPolicy::OnFailure, 1),
            ServiceRestartDecision::RestartAfter {
                delay_secs: *secs,
                attempt: (idx + 1) as u32
            }
        );
    }
    assert_eq!(
        tracker.record_exit("api", RestartPolicy::OnFailure, 1),
        ServiceRestartDecision::Exhausted { attempts: 5 }
    );
}
