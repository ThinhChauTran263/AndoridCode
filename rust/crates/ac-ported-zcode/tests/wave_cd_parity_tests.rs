//! Integration parity tests for ZCode Wave C/D differential-gated modules:
//! - `office_anchor`
//! - `gen_ui_directives`
//! - `worktree_policy`
//! - `usage_rollup`
//! - `memory_automation`

#![forbid(unsafe_code)]

use ac_ported_zcode::gated::{
    gen_ui_directives, memory_automation, office_anchor, usage_rollup, worktree_policy,
};
use serde_json::{Value, json};

#[test]
fn office_anchor_round_trips_and_validates_all_four_formats() {
    let round_trips = [
        ("docx", "p:14"),
        ("docx", "p:3-9"),
        ("docx", "t:2"),
        ("docx", "t:2/r3c1"),
        ("pptx", "slide:3"),
        ("pptx", "slide:2-4"),
        ("pptx", "slide:3/shape:hero-7"),
        ("pdf", "page:5"),
        ("pdf", "page:2-4"),
        ("xlsx", "Revenue"),
        ("xlsx", "Revenue!B2"),
        ("xlsx", "Revenue!B2:F9"),
        ("xlsx", "'Q3 data'!A1:C2"),
        ("xlsx", "'It''s'!A1"),
        ("xlsx", "报表.2026!A1"),
    ];
    for (kind, text) in round_trips {
        let Ok(parsed) = office_anchor::parse_locator(kind.into(), text.into()) else {
            panic!("expected parse_locator ok for ({kind}, {text})");
        };
        assert_eq!(
            office_anchor::format_locator(parsed),
            Ok(Value::String(text.into()))
        );
    }

    // Normalization parity
    let Ok(norm_xlsx) = office_anchor::parse_locator("xlsx".into(), "Sheet1!$C$5:$A$1".into())
    else {
        panic!("xlsx normalization failed");
    };
    assert_eq!(
        office_anchor::format_locator(norm_xlsx),
        Ok(Value::String("Sheet1!A1:C5".into()))
    );
    let Ok(norm_pdf) = office_anchor::parse_locator("pdf".into(), "PAGE:2-page:4".into()) else {
        panic!("pdf normalization failed");
    };
    assert_eq!(
        office_anchor::format_locator(norm_pdf),
        Ok(Value::String("page:2-4".into()))
    );

    // Anchor splitting with hashes inside filenames and sheet names
    assert_eq!(
        office_anchor::split_anchor("docs/q3 #1.docx#p:4".into()),
        Ok(json!({ "path": "docs/q3 #1.docx", "at": "p:4" }))
    );
    assert_eq!(
        office_anchor::split_anchor("model.xlsx#Sheet#2!A1".into()),
        Ok(json!({ "path": "model.xlsx", "at": "Sheet#2!A1" }))
    );
    assert_eq!(
        office_anchor::parse_anchor("deck.PPTX#slide:2/shape:title_1".into()),
        Ok(json!({
            "path": "deck.PPTX",
            "kind": "pptx",
            "locator": { "kind": "pptx", "from": 2, "to": 2, "shape": "title_1" }
        }))
    );
    assert_eq!(office_anchor::format_anchor("a.pdf".into(), None), Ok("a.pdf".into()));
    assert_eq!(
        office_anchor::format_anchor("a.pdf".into(), Some("page:3".into())),
        Ok("a.pdf#page:3".into())
    );

    // Column & cell boundary limits
    assert_eq!(office_anchor::column_name(1.0), Ok("A".into()));
    assert_eq!(office_anchor::column_name(26.0), Ok("Z".into()));
    assert_eq!(office_anchor::column_name(27.0), Ok("AA".into()));
    assert_eq!(office_anchor::column_name(16_384.0), Ok("XFD".into()));
    assert_eq!(
        office_anchor::parse_cell("xfd1048576".into()),
        Ok(Some(json!({ "row": 1_048_576, "col": 16_384 })))
    );
    assert_eq!(office_anchor::parse_cell("XFE1".into()), Ok(None));
    assert_eq!(office_anchor::format_sheet("A1".into()), Ok("'A1'".into()));

    // Error paths
    assert!(office_anchor::parse_locator("pdf".into(), "page:0".into()).is_err());
    assert!(office_anchor::parse_locator("pdf".into(), "page:4-2".into()).is_err());
    assert!(office_anchor::parse_locator("xlsx".into(), "'unclosed!A1".into()).is_err());
    assert!(office_anchor::split_anchor("notes.txt#1".into()).is_err());
}

#[test]
fn gen_ui_directives_projects_references_code_ranges_and_tweak_registry() {
    // Markdown code exclusion + UTF-16 offset preservation with astral emoji
    let doc = "Intro 😀 `::visualize{path=\"/tmp/ignored-1.html\"}` ::visualize{path=\"/tmp/chart-1.html\" title=\"Q3\" mode=wide} and \u{E200}visualize\u{E202}{\"path\":\"/tmp/pua-2.html\"}\u{E201} end";
    let Ok(parts) = gen_ui_directives::project_gen_ui_references(doc.into(), true) else {
        panic!("project_gen_ui_references failed");
    };
    assert_eq!(parts.len(), 5);
    assert_eq!(parts[1]["kind"], "ui");
    assert_eq!(parts[1]["reference"]["path"], "/tmp/chart-1.html");
    assert_eq!(parts[1]["reference"]["title"], "Q3");
    assert_eq!(parts[1]["reference"]["mode"], "wide");
    // UTF-16 offset accounts for surrogate pair of 😀 (2 code units)
    let expected_offset = "Intro 😀 `::visualize{path=\"/tmp/ignored-1.html\"}` "
        .encode_utf16()
        .count();
    assert_eq!(expected_offset, 51);
    assert_eq!(parts[1]["offset"], expected_offset);
    assert_eq!(parts[3]["kind"], "ui");
    assert_eq!(parts[3]["reference"]["path"], "/tmp/pua-2.html");

    // Streaming unclosed JSON & prefix hiding
    let Ok(streaming) = gen_ui_directives::project_gen_ui_references(
        "Answer ::visualize{\"path\":\"/tmp/chart-1.html\", \"title\":\"hi".into(),
        false,
    ) else {
        panic!("streaming json failed");
    };
    assert_eq!(
        streaming,
        vec![
            json!({ "kind": "text", "text": "Answer " }),
            json!({ "kind": "pending" }),
        ]
    );
    let Ok(pua_prefix) =
        gen_ui_directives::project_gen_ui_references("Tail \u{E200}vis".into(), false)
    else {
        panic!("pua prefix failed");
    };
    assert_eq!(pua_prefix, vec![json!({ "kind": "text", "text": "Tail " })]);

    // Model-tolerant directive syntax (single/triple colons + smart quotes + newline break)
    let Ok(tolerant) = gen_ui_directives::extract_assistant_directives(
        ":::code-comment{path=\u{201C}/src/a.ts\u{201D} line=12}".into(),
        "code-comment".into(),
        json!({ "allowSingleColon": true, "allowSmartQuotes": true, "allowTripleColon": true }),
    ) else {
        panic!("tolerant directive extraction failed");
    };
    assert_eq!(tolerant.len(), 1);
    assert_eq!(tolerant[0]["parameters"]["path"], "/src/a.ts");
    assert_eq!(tolerant[0]["parameters"]["line"], "12");

    // Tweak registry lifecycle: register -> update -> select -> groups -> annotation -> dispose
    let s0 = json!({ "registrations": [], "selection": null });
    let reg = |id: &str, tid: &str, cb: &str, val: i64| {
        json!({
            "type": "register",
            "registrationId": id,
            "annotationControls": {
                "controlsMode": "replace",
                "controls": [{
                    "type": "range",
                    "callback": cb,
                    "label": "Size",
                    "currentValue": val,
                    "min": 0,
                    "max": 10,
                    "step": 1
                }]
            },
            "targets": [{
                "id": tid,
                "label": "Card",
                "selector": ".card",
                "tagName": "div",
                "rect": { "x": 0, "y": 0, "width": 120, "height": 80 }
            }]
        })
    };
    let Ok(step1) = gen_ui_directives::reduce_gen_ui_tweak_message(s0, reg("r1", "t1", "size", 3))
    else {
        panic!("register r1 failed");
    };
    let s1 = step1["state"].clone();
    // Duplicate callback rejected
    assert!(gen_ui_directives::reduce_gen_ui_tweak_message(s1.clone(), reg("r2", "t2", "size", 5)).is_err());

    let Ok(step2) = gen_ui_directives::reduce_gen_ui_tweak_message(
        s1,
        json!({ "type": "select", "registrationId": "r1", "targetId": "t1" }),
    ) else {
        panic!("select failed");
    };
    let s2 = step2["state"].clone();
    assert_eq!(s2["selection"], json!({ "registrationId": "r1", "targetId": "t1" }));

    let Ok(groups) = gen_ui_directives::project_gen_ui_tweak_groups(s2.clone()) else {
        panic!("groups projection failed");
    };
    assert_eq!(
        gen_ui_directives::extract_gen_ui_original_tweak_values(groups),
        Ok(json!({ "size": 3 }))
    );

    let Ok(ann) = gen_ui_directives::build_gen_ui_tweak_annotation(s2.clone(), json!({ "size": 8 }))
    else {
        panic!("annotation build failed");
    };
    assert_eq!(ann["changes"][0]["annotationControlChanges"][0]["previousValue"], 3);
    assert_eq!(ann["changes"][0]["annotationControlChanges"][0]["value"], 8);

    let Ok(step3) = gen_ui_directives::reduce_gen_ui_tweak_message(
        s2,
        json!({ "type": "dispose", "registrationId": "r1" }),
    ) else {
        panic!("dispose failed");
    };
    assert_eq!(step3["state"]["registrations"], json!([]));
    assert_eq!(step3["state"]["selection"], Value::Null);
}

#[test]
fn worktree_policy_covers_layout_include_porcelain_inventory_and_removal_gate() {
    assert_eq!(
        worktree_policy::resolve_managed_worktree_root("/data/user".into()),
        Ok("/data/user/.zcode/worktrees".into())
    );
    assert_eq!(
        worktree_policy::parse_managed_worktree_path(
            "/data/.zcode/worktrees".into(),
            "/data/.zcode/worktrees/0f3a/android-app/rust/src".into()
        ),
        Ok(Some(json!({
            "managedRoot": "/data/.zcode/worktrees",
            "bucket": "0f3a",
            "name": "android-app",
            "worktreeRoot": "/data/.zcode/worktrees/0f3a/android-app",
            "relativePath": "rust/src"
        })))
    );

    // Map project roots into worktree while excluding cwd
    assert_eq!(
        worktree_policy::map_project_roots_into_worktree(
            vec!["/src/repo".into(), "/src/repo/app".into(), "/ext/lib".into()],
            json!({
                "sourceRoot": "/src/repo",
                "worktreeRoot": "/wt/0f3a/repo",
                "cwd": "/wt/0f3a/repo/app"
            })
        ),
        Ok(vec!["/wt/0f3a/repo".into(), "/ext/lib".into()])
    );

    // Porcelain parsing
    let porcelain = "worktree /repo\0HEAD aaa111\0branch refs/heads/main\0\0worktree /wt/0f3a/repo\0HEAD bbb222\0prunable gone\0\0";
    let Ok(parsed) = worktree_policy::parse_worktree_list_porcelain(porcelain.into()) else {
        panic!("parse_worktree_list_porcelain failed");
    };
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0]["branchName"], "main");
    assert_eq!(parsed[1]["prunable"], true);

    // .worktreeinclude parser & matcher
    let Ok(rules) = worktree_policy::parse_worktree_include_rules(
        "# ignore comments\n.env*\n!.env.example\napps/**/secrets/*.json\nbuild/\n".into(),
    ) else {
        panic!("parse_worktree_include_rules failed");
    };
    assert_eq!(
        worktree_policy::matches_worktree_include(rules.clone(), ".env.local".into(), false),
        Ok(true)
    );
    assert_eq!(
        worktree_policy::matches_worktree_include(rules.clone(), ".env.example".into(), false),
        Ok(false)
    );
    assert_eq!(
        worktree_policy::matches_worktree_include(
            rules.clone(),
            "apps/web/v2/secrets/prod.json".into(),
            false
        ),
        Ok(true)
    );
    assert_eq!(
        worktree_policy::matches_worktree_include(rules, "build/out.js".into(), false),
        Ok(true)
    );

    // Inventory grouping & sorting (unassigned last, entries newest first)
    let Ok(grouped) = worktree_policy::group_and_sort_worktree_inventory(
        json!([
            { "path": "/wt/1", "state": "ok", "createdAt": 100, "project": null, "removal": null },
            { "path": "/wt/2", "state": "ok", "createdAt": 200, "project": { "id": "p2", "name": "Zeta" }, "removal": null },
            { "path": "/wt/3", "state": "ok", "createdAt": 500, "project": { "id": "p2", "name": "Zeta" }, "removal": null },
            { "path": "/wt/4", "state": "ok", "createdAt": 50, "project": { "id": "p1", "name": "Alpha" }, "removal": null }
        ]),
        "Unassigned".into(),
    ) else {
        panic!("group_and_sort_worktree_inventory failed");
    };
    assert_eq!(grouped[0]["name"], "Alpha");
    assert_eq!(grouped[1]["name"], "Zeta");
    assert_eq!(grouped[1]["entries"][0]["path"], "/wt/3");
    assert_eq!(grouped[2]["key"], "__unassigned__");

    // Removal policy: source-missing ignores confirmedTaskIds, leftover skips task guard
    let Ok(source_missing_with_task) = worktree_policy::evaluate_worktree_removal_policy(json!({
        "target": { "worktreeRoot": "/wt/0f3a/repo", "queueKey": "/wt/0f3a/repo", "sourceMissing": true, "leftover": false },
        "creating": false,
        "alreadyRemoving": false,
        "force": true,
        "confirmedTaskIds": ["t1"],
        "taskIds": ["t1"],
        "hasTerminals": false,
        "dirty": null,
        "sessionCloseError": null,
        "busySessionIds": [],
        "releasedSessionIds": []
    })) else {
        panic!("source-missing policy failed");
    };
    assert_eq!(source_missing_with_task["error"]["detail"], "tasks");

    let Ok(leftover_ok) = worktree_policy::evaluate_worktree_removal_policy(json!({
        "target": { "worktreeRoot": "/wt/0f3a/repo", "queueKey": "/wt/0f3a/repo", "sourceMissing": true, "leftover": true },
        "creating": false,
        "alreadyRemoving": false,
        "force": false,
        "confirmedTaskIds": [],
        "taskIds": ["t1"],
        "hasTerminals": false,
        "dirty": null,
        "sessionCloseError": null,
        "busySessionIds": [],
        "releasedSessionIds": ["t1"]
    })) else {
        panic!("leftover policy failed");
    };
    assert_eq!(leftover_ok["ok"], true);
}

#[test]
fn usage_rollup_matches_upstream_kpi_streaks_heatmap_trend_and_pie() {
    let day_ms = 86_400_000i64;
    let until = 10 * day_ms;
    let Ok(snap) = usage_rollup::build_app_usage_snapshot(
        json!({
            "totals": {
                "totalTokens": 2100,
                "inputTokens": 0,
                "outputTokens": 400,
                "reasoningTokens": 100,
                "cacheCreationTokens": 200,
                "cacheReadTokens": 600,
                "modelRequestCount": 8,
                "modelErrorCount": 1,
                "avgTimeToFirstTokenMs": 250
            },
            "turnTotals": {
                "totalSessions": 2,
                "totalTurns": 5,
                "avgTurnDurationMs": 2000,
                "longestSessionMs": 9000
            },
            "toolTotals": { "toolCallCount": 10, "toolErrorCount": 1 },
            "models": [
                { "modelId": "glm-5", "totalTokens": 1500, "inputTokens": 1200, "outputTokens": 300, "requestCount": 6 },
                { "modelId": "claude-sonnet", "totalTokens": 600, "inputTokens": 500, "outputTokens": 100, "requestCount": 2 }
            ],
            "tools": [
                { "toolName": "Bash", "callCount": 10, "errorCount": 1, "avgDurationMs": 120 }
            ],
            "days": [
                { "dayIndex": 1, "totalTokens": 100, "turnCount": 1, "toolCallCount": 1 },
                { "dayIndex": 2, "totalTokens": 300, "turnCount": 1, "toolCallCount": 2 },
                { "dayIndex": 4, "totalTokens": 200, "turnCount": 1, "toolCallCount": 1 },
                { "dayIndex": 5, "totalTokens": 800, "turnCount": 1, "toolCallCount": 3 },
                { "dayIndex": 6, "totalTokens": 700, "turnCount": 1, "toolCallCount": 3 }
            ],
            "dayModels": [
                { "dayIndex": 5, "modelId": "glm-5", "totalTokens": 500 },
                { "dayIndex": 5, "modelId": "glm-5", "totalTokens": 300 }
            ]
        }),
        json!({
            "range": "all",
            "timeZone": "UTC",
            "tzOffsetMs": 0,
            "generatedAt": until,
            "since": 0,
            "until": until
        }),
    ) else {
        panic!("build_app_usage_snapshot failed");
    };

    // cacheDenom falls back to cacheCreation + cacheRead when inputTokens == 0: 600 / 800 = 0.75
    assert_eq!(snap["summary"]["cacheHitRate"], 0.75);
    assert_eq!(snap["summary"]["activeDays"], 5);
    assert_eq!(snap["summary"]["currentStreakDays"], 0);
    assert_eq!(snap["summary"]["longestStreakDays"], 3);
    assert_eq!(snap["summary"]["peakDayTokens"], 800);
    assert_eq!(snap["heatmap"]["startDate"], "1970-01-02");
    assert_eq!(snap["heatmap"]["endDate"], "1970-01-11");
    // 10 days -> 2 weeks (7 + 3 padded with 4 nulls)
    assert_eq!(snap["heatmap"]["weeks"].as_array().map(Vec::len), Some(2));
    assert_eq!(snap["heatmap"]["weeks"][1]["days"][3], Value::Null);

    // Trend rollup & pie chart merge into Other beyond 6 models
    let Ok(trend) = usage_rollup::build_app_usage_daily_model_trend_rollup(
        vec![json!({"modelId": "glm-5", "totalTokens": 800})],
        vec![json!({
            "date": "2026-07-16",
            "models": [
                {"modelId": "glm-5", "totalTokens": 800},
                {"modelId": "tail-model", "totalTokens": 400}
            ]
        })],
        "Unknown".into(),
    ) else {
        panic!("trend rollup failed");
    };
    assert_eq!(trend["maxTokens"], 800);
    assert_eq!(trend["chartData"][0]["total"], 1200);

    assert_eq!(
        usage_rollup::is_coding_plan_model_provider_id("account:zai-individual-coding-plan".into()),
        Ok(true)
    );
    assert_eq!(
        usage_rollup::is_coding_plan_model_provider_id("openai".into()),
        Ok(false)
    );
}

#[test]
fn memory_automation_enforces_extraction_gates_dream_timing_locks_and_paths() {
    // Path containment & sensitive segment defense
    assert_eq!(
        memory_automation::contains_sensitive_memory_path_segment("sub/\u{200C}.GIT.:ads/x.md".into()),
        Ok(true)
    );
    assert_eq!(
        memory_automation::resolve_safe_memory_file_path(json!({
            "filePath": "/storage/memory/facts/db.md",
            "rootDir": "/storage/memory",
            "workingDirectory": "/workspace",
            "workspaceRoot": "/workspace"
        })),
        Ok(Value::String("/storage/memory/facts/db.md".into()))
    );
    assert_eq!(
        memory_automation::resolve_safe_memory_file_path(json!({
            "filePath": "/storage/memory/.git/config",
            "rootDir": "/storage/memory",
            "workingDirectory": "/workspace",
            "workspaceRoot": "/workspace"
        })),
        Ok(Value::Null)
    );

    // Extraction gate: hidden announcement excluded from messageCount, interrupt_marker counted
    let Ok(decision) = memory_automation::evaluate_memory_extraction(
        json!({
            "boundaryMessageId": "m4",
            "durableMessages": [
                { "info": { "id": "cursor", "role": "user" }, "parts": [{ "type": "text", "text": "already extracted" }] },
                {
                    "info": {
                        "id": "ann",
                        "role": "user",
                        "synthetic": true,
                        "visibility": "model-only",
                        "semantics": { "kind": "system_reminder", "source": "environment", "uiVisibility": "hidden" }
                    },
                    "parts": [{ "type": "text", "text": "<system-reminder>env</system-reminder>" }]
                },
                { "info": { "id": "prose", "role": "user" }, "parts": [{ "type": "text", "text": "remember the durable preference" }] },
                {
                    "info": {
                        "id": "intr",
                        "role": "user",
                        "synthetic": true,
                        "visibility": "model-only",
                        "semantics": { "kind": "system_reminder", "source": "interrupt_marker", "uiVisibility": "hidden" }
                    },
                    "parts": [{ "type": "text", "text": "<system-reminder>interrupt</system-reminder>" }]
                }
            ],
            "memoryRoot": "/storage/memory",
            "workingDirectory": "/workspace",
            "workspaceRoot": "/workspace"
        }),
        Some("cursor".into()),
    ) else {
        panic!("evaluate_memory_extraction failed");
    };
    assert_eq!(decision, json!({ "decision": "run", "messageCount": 2 }));

    // Cursor advancement policy
    assert_eq!(
        memory_automation::advance_extraction_cursor(
            Value::Null,
            Value::String("m9".into()),
            "run".into(),
            "success".into(),
            false
        ),
        Ok(Value::String("m9".into()))
    );
    assert_eq!(
        memory_automation::advance_extraction_cursor(
            Value::Null,
            Value::String("m9".into()),
            "run".into(),
            "aborted".into(),
            false
        ),
        Ok(Value::Null)
    );

    // Auto-dream 24h interval checked before 10m scan throttle
    let now = 200_000_000.0;
    let day = 86_400_000.0;
    let ten_min = 600_000.0;
    assert_eq!(
        memory_automation::evaluate_auto_dream_timing(json!({
            "lastConsolidatedAtMs": now - day + 1.0,
            "lastScanAtMs": now - ten_min - 1.0,
            "nowMs": now
        })),
        Ok(json!({ "decision": "skip", "reason": "minimum-interval" }))
    );
    assert_eq!(
        memory_automation::evaluate_auto_dream_timing(json!({
            "lastConsolidatedAtMs": now - day,
            "lastScanAtMs": now - ten_min + 1.0,
            "nowMs": now
        })),
        Ok(json!({ "decision": "skip", "reason": "scan-throttled" }))
    );
    assert_eq!(
        memory_automation::evaluate_auto_dream_timing(json!({
            "lastConsolidatedAtMs": now - day,
            "lastScanAtMs": now - ten_min,
            "nowMs": now
        })),
        Ok(json!({ "decision": "scan" }))
    );

    // Dream lock eligibility & touched path collector
    assert_eq!(
        memory_automation::evaluate_dream_lock_acquisition(json!({
            "priorMtimeMs": now - 1000.0,
            "priorPid": 1234,
            "priorPidAlive": true,
            "nowMs": now,
            "currentPid": 5678,
            "readbackPid": 5678
        })),
        Ok(json!({ "acquired": false, "priorMtimeMs": null }))
    );
    assert_eq!(
        memory_automation::collect_dream_touched_paths(
            vec!["/storage/memory/fact.md".into()],
            json!({
                "rootDir": "/storage/memory",
                "toolCall": {
                    "name": "Bash",
                    "input": { "command": "rm -f /storage/memory/old.md /storage/memory/fact.md /workspace/outside.md" }
                },
                "workingDirectory": "/workspace",
                "workspaceRoot": "/workspace"
            })
        ),
        Ok(vec![
            "/storage/memory/fact.md".into(),
            "/storage/memory/old.md".into(),
        ])
    );
}
