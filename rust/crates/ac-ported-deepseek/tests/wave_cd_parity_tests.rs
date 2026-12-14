#![forbid(unsafe_code)]

use ac_ported_deepseek::{
    agent_team, auto_review, chat_import, hook_codec, js, recurrence, session_stats, timeline_tree,
};
use serde_json::json;

#[test]
fn agent_team_dag_cas_and_write_scope_overlap_parity() {
    assert_eq!(
        agent_team::write_scope("./src\\feature///".into()),
        Ok("src/feature".into())
    );
    assert!(agent_team::write_scope("../escape".into()).is_err());

    let state = json!({
        "enabled": true,
        "id": "lead",
        "tasks": [],
        "nextTaskNumber": 1
    });
    let Ok(created_a) = agent_team::create_team_task(
        state.clone(),
        10.0,
        json!({
            "subject": "Core API",
            "description": "Implement backend endpoint",
            "writeScopes": ["src", "./src/"]
        }),
    ) else {
        panic!("create_team_task A failed");
    };
    assert_eq!(created_a["ok"], json!(true));
    assert_eq!(created_a["task"]["writeScopes"], json!(["src"]));

    let Ok(state) = agent_team::apply_team_task_snapshot(state, created_a["task"].clone()) else {
        panic!("apply task A failed");
    };

    let Ok(claimed_a) = agent_team::update_team_task(
        state.clone(),
        "worker-1".into(),
        "alpha".into(),
        "lead".into(),
        "lead".into(),
        json!({ "taskId": "task-1", "expectedRevision": 1, "action": "claim" }),
        json!([]),
    ) else {
        panic!("claim A failed");
    };
    assert_eq!(claimed_a["ok"], json!(true));
    assert_eq!(claimed_a["task"]["revision"], json!(2));
    let Ok(state) = agent_team::apply_team_task_snapshot(state, claimed_a["task"].clone()) else {
        panic!("apply claimed A failed");
    };

    let Ok(created_b) = agent_team::create_team_task(
        state.clone(),
        10.0,
        json!({
            "subject": "Child feature",
            "description": "Depends on task-1",
            "blockedBy": ["task-1"],
            "writeScopes": ["src/sub"]
        }),
    ) else {
        panic!("create_team_task B failed");
    };
    assert_eq!(created_b["view"]["ready"], json!(false));
    assert_eq!(
        created_b["view"]["writeScopeWarnings"],
        json!(["write scopes overlap with task-1"])
    );
    let Ok(state) = agent_team::apply_team_task_snapshot(state, created_b["task"].clone()) else {
        panic!("apply task B failed");
    };

    // Cycle detection rejects task-1 depending on task-2
    let Ok(cycle_attempt) = agent_team::update_team_task(
        state,
        "lead".into(),
        "lead".into(),
        "lead".into(),
        "lead".into(),
        json!({
            "taskId": "task-1",
            "expectedRevision": 2,
            "action": "set_dependencies",
            "blockedBy": ["task-2"]
        }),
        json!([]),
    ) else {
        panic!("cycle update call failed");
    };
    assert_eq!(cycle_attempt["ok"], json!(false));
    assert_eq!(cycle_attempt["code"], json!("TEAM_TASK_DEPENDENCY_CYCLE"));
}

#[test]
fn timeline_tree_weighted_progress_p0_and_rollup_periods_parity() {
    let Ok(mut tasks) = timeline_tree::patch_tasks(
        json!([]),
        json!([
            {"id": "root", "title": "Milestone"},
            {"id": "child-a", "title": "Part A", "parent": "root", "done": [1, 2], "timeShare": 2},
            {"id": "child-b", "title": "Part B", "parent": "root", "done": [1, 1], "timeShare": 2}
        ]),
        60_000.0,
        50.0,
        js::undefined(),
    ) else {
        panic!("patch_tasks failed");
    };
    tasks[0]["priority"] = json!("P0");

    let Ok(measured) = timeline_tree::measure_all(json!(tasks), json!(true)) else {
        panic!("measure_all failed");
    };
    // root has child-a (50% of timeShare 2 = 1) + child-b (100% of timeShare 2 = 2) => 3/4 = 0.75
    let root_entry = measured
        .iter()
        .find(|entry| entry.get(0) == Some(&json!("root")))
        .and_then(|entry| entry.get(1));
    let Some(root_metrics) = root_entry else {
        panic!("missing root measurement");
    };
    assert_eq!(root_metrics["progress"], json!(0.75));

    let Ok(p0s) = timeline_tree::priorities_of(json!(tasks)) else {
        panic!("priorities_of failed");
    };
    assert!(
        p0s.iter()
            .any(|pair| pair.get(0) == Some(&json!("root")) && pair.get(1) == Some(&json!("P0")))
    );

    // Default rollup periods: 15m -> 1h -> 4h (factors [4, 4] from 15m)
    let Ok(periods) = timeline_tree::report_periods(json!({
        "intervalMs": timeline_tree::DEFAULT_REPORT_INTERVAL_MS,
        "rollupFactors": timeline_tree::DEFAULT_REPORT_ROLLUP_FACTORS
    })) else {
        panic!("report_periods failed");
    };
    assert_eq!(periods, vec![900_000.0, 3_600_000.0, 14_400_000.0]);
    assert_eq!(timeline_tree::format_period(900_000.0), Ok("15m".into()));
    assert_eq!(timeline_tree::format_period(3_600_000.0), Ok("1h".into()));
    assert_eq!(timeline_tree::format_period(14_400_000.0), Ok("4h".into()));
}

#[test]
fn recurrence_cron_rrule_and_iana_dst_parity() {
    // IANA alias canonicalization
    assert_eq!(
        recurrence::canonicalize_time_zone("US/Eastern".into()),
        Ok(json!({ "kind": "accepted", "timeZone": "America/New_York" }))
    );

    // DST spring-forward gap in America/New_York (2026-03-08 02:30 local does not exist)
    assert_eq!(
        recurrence::resolve_local_instant(
            json!({
                "year": 2026, "month": 3, "day": 8,
                "hour": 2, "minute": 30, "second": 0, "millisecond": 0
            }),
            "America/New_York".into(),
        ),
        Ok(None)
    );

    // 5-field Cron: every 15 minutes in UTC
    let Ok(base) = recurrence::four_digit_year_epoch("2026-06-01T10:07:00.000Z".into()) else {
        panic!("epoch parse failed");
    };
    let Some(base_ms) = base["epoch"].as_f64() else {
        panic!("missing epoch");
    };
    assert_eq!(
        recurrence::cron_next("*/15 * * * *".into(), "UTC".into(), base_ms),
        Ok(json!({
            "kind": "accepted",
            "nextScheduledAt": "2026-06-01T10:15:00.000Z"
        }))
    );

    // RFC 5545 RRULE: daily count=3 starting 2026-06-01T09:00:00Z
    let Ok(parsed_rrule) = recurrence::rrule_parse(
        "DTSTART:20260601T090000Z\nRRULE:FREQ=DAILY;COUNT=3".into(),
        true,
    ) else {
        panic!("rrule_parse failed");
    };
    assert_eq!(parsed_rrule["kind"], json!("accepted"));
    assert_eq!(
        recurrence::rrule_next(
            "DTSTART:20260601T090000Z\nRRULE:FREQ=DAILY;COUNT=3".into(),
            base_ms
        ),
        Ok(json!({
            "kind": "accepted",
            "nextScheduledAt": "2026-06-02T09:00:00.000Z"
        }))
    );
}

#[test]
fn auto_review_verdict_matrix_and_decision_parser_parity() {
    assert!(auto_review::parse_decision(r#"{"risk":"low","decision":"allow"}"#.into()).is_ok());
    assert!(auto_review::parse_decision(r#"{"risk":"high","decision":"allow"}"#.into()).is_err());

    let Ok(verdict_ask) = auto_review::resolve_review_verdict(json!({
        "toolName": "shell",
        "lifecycleAborted": false,
        "reviewOk": true,
        "decision": { "risk": "medium", "decision": "deny", "reason": "unscoped deletion" },
        "approvalPolicy": "ask",
        "downstream": { "kind": "allow" }
    })) else {
        panic!("resolve_review_verdict failed");
    };
    assert_eq!(verdict_ask["kind"], json!("ask"));
    assert_eq!(
        verdict_ask["displayReason"]["en"],
        json!("Auto review denied this call: unscoped deletion")
    );

    let Ok(verdict_fail_closed) = auto_review::resolve_review_verdict(json!({
        "toolName": "shell",
        "lifecycleAborted": false,
        "reviewOk": false,
        "errorMessage": "network unreachable",
        "approvalPolicy": "ask"
    })) else {
        panic!("fail-closed verdict failed");
    };
    assert_eq!(verdict_fail_closed["kind"], json!("deny"));
    assert_eq!(
        verdict_fail_closed["info"]["code"],
        json!(auto_review::AUTO_REVIEW_FAILED_CODE)
    );
}

#[test]
fn hook_codec_decode_and_merge_precedence_parity() {
    let Ok(h_allow) = hook_codec::parse_hook_output(
        Some(0.0),
        r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"allow","additionalContext":"audit ok"}}"#.into(),
        String::new(),
        Some("PreToolUse".into()),
    ) else {
        panic!("parse allow failed");
    };
    let Ok(h_ask) = hook_codec::parse_hook_output(
        Some(0.0),
        r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"ask","permissionDecisionReason":"verify target"}}"#.into(),
        String::new(),
        Some("PreToolUse".into()),
    ) else {
        panic!("parse ask failed");
    };
    let Ok(h_block) = hook_codec::parse_hook_output(
        Some(2.0),
        r#"{"decision":"approve"}"#.into(),
        "blocked by security hook".into(),
        Some("PreToolUse".into()),
    ) else {
        panic!("parse exit-2 block failed");
    };

    let Ok(ask_merged) = hook_codec::merge_hook_outputs(json!([h_allow.clone(), h_ask.clone()]))
    else {
        panic!("merge allow+ask failed");
    };
    assert_eq!(ask_merged["decision"], json!("ask"));
    assert_eq!(ask_merged["reason"], json!("verify target"));
    assert_eq!(ask_merged["additionalContext"], json!(["audit ok"]));

    let Ok(deny_merged) = hook_codec::merge_hook_outputs(json!([h_allow, h_ask, h_block])) else {
        panic!("merge deny failed");
    };
    assert_eq!(deny_merged["decision"], json!("deny"));
    assert_eq!(deny_merged["reason"], json!("blocked by security hook"));
}

#[test]
fn session_stats_tool_span_union_ttft_and_cache_hit_parity() {
    // Overlapping intervals [10, 40], [20, 60], [100, 130] => union = (60-10) + (130-100) = 80
    let Ok(union_ms) = session_stats::tool_span_union(json!([
        { "startedAt": 10, "endedAt": 40 },
        { "startedAt": 20, "endedAt": 60 },
        { "startedAt": 100, "endedAt": 130 }
    ])) else {
        panic!("tool_span_union failed");
    };
    assert_eq!(union_ms, json!(80));

    // TTFT from stream chunks
    assert_eq!(
        session_stats::assistant_stream_first_token_time(json!([
            { "type": "chunk", "time": 100, "chunk": { "type": "text-delta", "index": 0, "text": "" } },
            { "type": "chunk", "time": 245, "chunk": { "type": "text-delta", "index": 0, "text": "Hello" } }
        ])),
        Ok(json!(245))
    );

    // Cache hit rate & short formatters: 750 / (250 + 750) = 0.75
    let Ok(hit) = session_stats::cache_hit_rate(json!({
        "inputTokens": 250,
        "cacheReadTokens": 750
    })) else {
        panic!("cache_hit_rate failed");
    };
    assert_eq!(hit, json!(0.75));
    assert_eq!(
        session_stats::format_percent(Some(0.75)),
        Ok("75.00%".into())
    );
    assert_eq!(
        session_stats::format_tps(Some(42.5)),
        Ok("42.5 tok/s".into())
    );
}

#[test]
fn chat_import_branch_selection_and_content_filter_stripping_parity() {
    let export_file = json!({
        "id": "conv-1",
        "title": "   Imported\x1b[31m Chat  ",
        "inserted_at": "2026-11-11T02:00:00Z",
        "current_message_id": 5,
        "messages": [
            {
                "id": 1,
                "parent_id": null,
                "role": "USER",
                "status": "FINISHED",
                "inserted_at": "2026-11-11T02:00:01Z",
                "fragments": [{ "type": "REQUEST", "content": "withdrawn question" }]
            },
            {
                "id": 2,
                "parent_id": 1,
                "role": "ASSISTANT",
                "status": "FINISHED",
                "inserted_at": "2026-11-11T02:01:00Z",
                "fragments": [{ "type": "RESPONSE", "content": "Old branch" }]
            },
            {
                "id": 3,
                "parent_id": 1,
                "role": "ASSISTANT",
                "status": "CONTENT_FILTER",
                "inserted_at": "2026-11-11T02:02:00Z",
                "fragments": [{ "type": "RESPONSE", "content": "Filtered response" }]
            },
            {
                "id": 4,
                "parent_id": 3,
                "role": "USER",
                "status": "FINISHED",
                "inserted_at": "2026-11-11T02:03:00Z",
                "fragments": [{ "type": "REQUEST", "content": "kept question" }]
            },
            {
                "id": 5,
                "parent_id": 4,
                "role": "ASSISTANT",
                "status": "FINISHED",
                "inserted_at": "2026-11-11T02:04:00Z",
                "fragments": [{ "type": "RESPONSE", "content": "kept answer" }]
            }
        ]
    });

    let Ok(branch) = chat_import::select_branch(export_file.clone()) else {
        panic!("select_branch failed");
    };
    let branch_ids: Vec<u64> = branch.iter().filter_map(|m| m["id"].as_u64()).collect();
    assert_eq!(branch_ids, vec![1, 3, 4, 5]);

    let Ok(converted) = chat_import::convert_conversation(export_file, json!({ "maxTitleBytes": 80 }))
    else {
        panic!("convert_conversation failed");
    };
    let Some(events) = converted["events"].as_array() else {
        panic!("expected events array");
    };
    let serialized = serde_json::to_string(events).unwrap_or_default();
    assert!(!serialized.contains("withdrawn question"));
    assert!(!serialized.contains("Filtered response"));
    assert!(serialized.contains("kept question"));
    assert!(serialized.contains("kept answer"));
    assert!(
        events
            .iter()
            .any(|e| e["type"] == json!("session/title") && e["data"]["title"] == json!("Imported Chat"))
    );
}
