#![forbid(unsafe_code)]

use ac_ported_deepseek::hook_matcher::{
    matcher_diagnostic, matches_matcher, select_hook_groups, HookMatcherGroup, MatcherMode,
};
use ac_ported_deepseek::output_retention::{
    describe_omitted, prune_tool_result_blocks, resolve_prune_config,
    truncate_without_splitting_surrogate_pair, ItemRetainer, Omitted, TextRetainer,
    TextRetentionStrategy, PRUNE_MARKER,
};
use ac_ported_deepseek::repeat_guard::{
    canonicalize_tool_arguments, RepeatToolGuard, RepeatToolGuardConfig, GENTLE_REMINDER,
};
use serde_json::json;

#[test]
fn hook_matcher_dialects_and_invalid_regex_containment() {
    // ClaudeCode literal `A|B` is exact; Codex treats the same string as unanchored regex
    assert!(matches_matcher(
        Some("Read|Edit"),
        "Edit",
        MatcherMode::ClaudeCode
    ));
    assert!(!matches_matcher(
        Some("Read|Edit"),
        "EditFile",
        MatcherMode::ClaudeCode
    ));
    assert!(matches_matcher(
        Some("Read|Edit"),
        "EditFile",
        MatcherMode::Codex
    ));

    // Invalid regex never panics and yields stable diagnostic
    assert!(!matches_matcher(
        Some("(unclosed"),
        "Read",
        MatcherMode::ClaudeCode
    ));
    assert_eq!(
        matcher_diagnostic(Some("(unclosed"), MatcherMode::ClaudeCode).as_deref(),
        Some("invalid claude-code regex matcher \"(unclosed\"")
    );

    let groups = vec![
        HookMatcherGroup {
            matcher: Some("Read".into()),
            hooks: vec!["h1"],
        },
        HookMatcherGroup {
            matcher: Some("*".into()),
            hooks: vec!["h2"],
        },
        HookMatcherGroup {
            matcher: Some("Read".into()),
            hooks: vec![],
        },
    ];
    let matched = select_hook_groups(&groups, "Read", MatcherMode::ClaudeCode);
    assert_eq!(matched.len(), 2);
    assert_eq!(matched[0].hooks, vec!["h1"]);
    assert_eq!(matched[1].hooks, vec!["h2"]);
}

#[test]
fn output_retention_preserves_vietnamese_utf8_surrogates_and_rich_blocks() {
    // HeadTail byte retainer cuts cleanly on UTF-8 character boundaries (Vietnamese diacritics)
    let mut retainer = TextRetainer::new(TextRetentionStrategy::HeadTail {
        head_bytes: 10,
        tail_bytes: 10,
    });
    retainer.push_str("Xin chào Việt Nam — AndroidCode kiểm thử UTF-8 chuẩn xác!");
    let retained = retainer.finish();
    assert!(retained.truncated);
    assert!(!retained.text.contains('\u{FFFD}'));
    assert!(matches!(retained.omitted_bytes, Omitted::Exact { count } if count > 0));

    // Surrogate-safe UTF-16 truncation never splits 4-byte emoji
    let s = "hi😀ok";
    assert_eq!(truncate_without_splitting_surrogate_pair(s, 3), "hi");
    assert_eq!(truncate_without_splitting_surrogate_pair(s, 4), "hi😀");

    // ItemRetainer & omission phrasing
    let mut items = ItemRetainer::head(2);
    items.push("a");
    items.push("b");
    items.push("c");
    let out = items.finish();
    assert_eq!(out.items, vec!["a", "b"]);
    assert_eq!(describe_omitted(out.omitted, "lines"), "Omitted 1 lines.");

    // Deterministic tool-result middle pruner preserves non-text blocks
    let Ok(cfg) = resolve_prune_config(Some(80), Some(10), Some(10)) else {
        panic!("valid prune config");
    };
    let blocks = vec![
        json!({"type": "text", "text": "A".repeat(60)}),
        json!({"type": "image", "source": {"data": "abc"}}),
        json!({"type": "text", "text": "B".repeat(60)}),
    ];
    let Ok(Some(pruned)) = prune_tool_result_blocks(&blocks, cfg) else {
        panic!("must prune over-budget blocks");
    };
    assert_eq!(pruned[1]["type"], json!("image"));
    let joined_text: String = pruned
        .iter()
        .filter_map(|b| b.get("text").and_then(|t| t.as_str()))
        .collect();
    assert!(joined_text.starts_with("AAAAAAAAAA"));
    assert!(joined_text.contains(PRUNE_MARKER));
    assert!(joined_text.ends_with("BBBBBBBBBB"));
}

#[test]
fn repeat_tool_guard_canonicalizes_and_escalates_at_thresholds() {
    assert_eq!(
        canonicalize_tool_arguments(&json!({"b": 1, "a": {"y": 2, "x": 3}})),
        canonicalize_tool_arguments(&json!({"a": {"x": 3, "y": 2}, "b": 1}))
    );

    // Fail-loud config validation
    assert!(RepeatToolGuard::new(RepeatToolGuardConfig {
        thresholds: vec![],
        ..Default::default()
    })
    .is_err());
    assert!(RepeatToolGuard::new(RepeatToolGuardConfig {
        thresholds: vec![1, 3],
        ..Default::default()
    })
    .is_err());

    let Ok(mut guard) = RepeatToolGuard::new(RepeatToolGuardConfig {
        thresholds: vec![2, 4],
        restart_count_after: vec!["write_*".into()],
        ..Default::default()
    }) else {
        panic!("valid guard");
    };

    let args_a = json!({"path": "src/lib.rs", "offset": 0});
    let args_b = json!({"offset": 0, "path": "src/lib.rs"});
    assert!(guard.observe("read_file", &args_a, false).is_none());
    let Some(gentle) = guard.observe("read_file", &args_b, false) else {
        panic!("threshold 2 fires gentle reminder");
    };
    assert!(!gentle.is_detailed);
    assert_eq!(gentle.text, GENTLE_REMINDER);
    assert!(guard.observe("read_file", &args_a, false).is_none());
    let Some(detailed) = guard.observe("read_file", &args_b, false) else {
        panic!("threshold 4 fires detailed reminder");
    };
    assert!(detailed.is_detailed);
    assert!(detailed.text.contains("consecutive_calls: 4"));

    // Successful restart_count_after tool resets the chain
    assert!(guard.observe("write_file", &json!({}), false).is_none());
    assert!(guard.observe("read_file", &args_a, false).is_none());
}

#[test]
fn wave_b_blast_radius_replay_theater_token_weather_and_fs_observation_parity() {
    use ac_ported_deepseek::blast_radius::{
        classify_blast_radius, extract_delete_target, format_blast_radius_deny,
        parse_blast_radius_report,
    };
    use ac_ported_deepseek::fs_observation::{
        decide_delete_intent, decide_edit_intent, decide_write_intent, replay_observation_gate,
    };
    use ac_ported_deepseek::replay_theater::{
        diff_lines, format_replay_hint, is_edit_tool, reduce_replay_theater, step_replay_index,
    };
    use ac_ported_deepseek::token_weather::{
        append_reading, forecast_band, format_weather_band, short_tokens, sparkline, trend,
    };

    // Blast Radius classifier + dry-run parser
    let Ok(Some(risk)) = classify_blast_radius("rm -rf ./build".into()) else {
        panic!("expected delete risk");
    };
    assert_eq!(risk["kind"], json!("delete"));
    assert_eq!(
        extract_delete_target("rm -rf ./build".into()),
        Ok(json!("./build"))
    );
    assert_eq!(classify_blast_radius("cargo check".into()), Ok(None));
    let Ok(report) = parse_blast_radius_report(
        "delete".into(),
        "delete files recursively".into(),
        "rm -rf ./build".into(),
        "/repo".into(),
        "1.2M\t./build\n".into(),
        Some("./build/a\n./build/b\n".into()),
    ) else {
        panic!("report");
    };
    assert_eq!(
        report["summary"],
        json!("delete 2 file(s) (1.2M) under ./build")
    );
    assert_eq!(
        format_blast_radius_deny("delete 2 file(s)".into()),
        Ok("Blast Radius held this command: the user pressed Cancel. It would have: delete 2 file(s).".into())
    );

    // Replay Theater diff & state machine
    assert_eq!(is_edit_tool("Edit".into()), Ok(true));
    assert_eq!(is_edit_tool("Write".into()), Ok(true));
    assert_eq!(is_edit_tool("Bash".into()), Ok(false));
    assert_eq!(
        diff_lines("a\nb\nc".into(), "a\nx\nc".into()),
        Ok(vec![
            json!({"sign": "-", "line": "b"}),
            json!({"sign": "+", "line": "x"})
        ])
    );
    assert_eq!(step_replay_index(0.0, 1.0, 3.0), Ok(1.0));
    assert_eq!(
        format_replay_hint(2.0),
        Ok("2 edits this turn — press r or type /replay".into())
    );
    let Ok(state) = reduce_replay_theater(json!([
        {"type": "turn.start"},
        {"type": "tool.call", "tool": "Edit", "file_path": "a.rs", "old_string": "x", "new_string": "y"},
        {"type": "turn.complete"},
        {"type": "open", "isPlaced": true}
    ])) else {
        panic!("replay reducer");
    };
    assert_eq!(state["open"], json!(true));
    assert_eq!(state["placed"], json!(true));
    assert_eq!(state["replay"].as_array().map(Vec::len), Some(1));

    // Token Weather bands, sparkline & trend
    assert_eq!(forecast_band(15.0).map(|v| v["word"].clone()), Ok(json!("Clear")));
    assert_eq!(forecast_band(80.0).map(|v| v["word"].clone()), Ok(json!("Storm")));
    assert_eq!(short_tokens(125_400.0), Ok("125.4k".into()));
    let Ok(h1) = append_reading(json!([]), 10_000.0, 100_000.0, None) else {
        panic!("append 1");
    };
    let Ok(h2) = append_reading(json!(h1), 40_000.0, 100_000.0, None) else {
        panic!("append 2");
    };
    assert_eq!(sparkline(h2.clone()), Ok("▂█".into()));
    assert_eq!(trend(h2.clone()), Ok("  ▲ +30k last turn".into()));
    let Ok(Some(band)) = format_weather_band(json!(h2), 80.0) else {
        panic!("weather band");
    };
    assert_eq!(band["word"], json!("Cloudy"));
    assert_eq!(band["sparkline"], json!("▂█"));

    // 3-state FS observation policy guard
    assert_eq!(
        decide_write_intent(None),
        Ok(json!({"kind": "createIfAbsent"}))
    );
    assert_eq!(
        decide_write_intent(Some(json!({"kind": "present", "version": "v7"}))),
        Ok(json!({"kind": "replaceIfVersion", "version": "v7"}))
    );
    assert!(decide_edit_intent("f.rs".into(), None, true).is_err());
    assert!(decide_delete_intent("f.rs".into(), Some(json!({"kind": "absent"})), true).is_err());
    let Ok(replayed) = replay_observation_gate(json!([
        {"op": "editIntent", "owner": "s1", "target": {"targetKey": "k1", "displayPath": "f.rs"}},
        {"op": "observe", "owner": "s1", "target": {"targetKey": "k1", "displayPath": "f.rs"}, "observation": {"kind": "present", "version": "v1"}},
        {"op": "editIntent", "owner": "s1", "target": {"targetKey": "k1", "displayPath": "f.rs"}}
    ])) else {
        panic!("replay gate");
    };
    assert_eq!(replayed[0]["code"], json!("FS_NOT_OBSERVED"));
    assert_eq!(replayed[2]["ok"], json!(true));
    assert_eq!(replayed[2]["version"], json!("v1"));
}

#[test]
fn wave_b_image_offload_auto_resume_read_aloud_and_action_cards_parity() {
    use ac_ported_deepseek::action_cards::{
        action_card_fences, action_card_projection_fold, ACTION_CARD_FENCE,
    };
    use ac_ported_deepseek::auto_resume::{
        is_run_settled, plan_startup_scan, turn_projection_apply, turn_projection_init,
        validate_auto_resume_record, was_interrupted, DEFAULT_SETTLE_MS,
    };
    use ac_ported_deepseek::image_offload::{
        offload_message_images, project_image_offload, select_oldest_offload_targets,
    };
    use ac_ported_deepseek::read_aloud::{segment_speech, speech_estimate_ms, speech_text};

    // Image Offload
    let Ok(offloaded) = offload_message_images(
        json!({"content": [{"type": "image", "id": "i0"}, {"type": "image", "id": "i1"}]}),
        vec![0.0],
    ) else {
        panic!("offload");
    };
    assert_eq!(offloaded["content"][0]["offloaded"], json!(true));
    assert!(offloaded["content"][1].get("offloaded").is_none());
    let ctx = json!({
        "nodes": [0], "baseSeq": 0, "messages": [],
        "events": [
            {"type": "user/message", "seq": 0, "data": {"id": "u0", "content": [{"type": "image"}]}}
        ]
    });
    assert!(project_image_offload(json!({"targets": [{"seq": 0, "imageIndexes": [0]}]}), ctx.clone()).is_ok());
    assert_eq!(
        select_oldest_offload_targets(ctx, vec![0.0], 1.0),
        Ok(vec![json!({"seq": 0, "imageIndexes": [0]})])
    );

    // Session Auto-Resume (LMK interruption classifier + 60s crash-loop guard)
    let Ok(init) = turn_projection_init() else {
        panic!("turn init");
    };
    let Ok(running) = turn_projection_apply(init, json!({"type": "turn/start", "seq": 1, "data": {"turn": 1}})) else {
        panic!("turn start");
    };
    assert_eq!(was_interrupted(running), Ok(true));
    assert_eq!(is_run_settled(1_000.0, None, 50_000.0, DEFAULT_SETTLE_MS as f64), Ok(false));
    assert_eq!(is_run_settled(1_000.0, None, 70_000.0, DEFAULT_SETTLE_MS as f64), Ok(true));
    assert!(plan_startup_scan(
        true,
        json!({"policy": "resume", "unsettledPolicy": "ask"}),
        vec![json!({"sessionId": "s1", "marker": {"title": "Fix bug"}})],
        vec![],
    )
    .is_ok());
    assert_eq!(
        validate_auto_resume_record("marker".into(), json!({"title": "Fix bug"})),
        Ok(true)
    );

    // Read-Aloud (Markdown-to-speech + CJK/Latin sentence chunker)
    assert_eq!(
        speech_text("# Title\n\nHello **world**! `code` and $E = mc^2$.".into()),
        Ok("Title\nHello world! code and E = mc^2.".into())
    );
    assert_eq!(speech_estimate_ms("你好。".into()), Ok(700.0));
    let Ok(segs) = segment_speech(
        "第一句。第二句。第三句。".into(),
        json!({"targetMs": 1500, "maxCharacters": 50}),
    ) else {
        panic!("segments");
    };
    assert!(!segs.is_empty());

    // Action Cards (fence parser + decision projection)
    assert_eq!(ACTION_CARD_FENCE, "action-card");
    let md = "Try this:\n```action-card\n{\"action\":\"run\",\"title\":\"Run\",\"brief\":\"Execute\",\"details\":{}}\n```\n";
    let Ok(fences) = action_card_fences(md.into()) else {
        panic!("fences");
    };
    assert_eq!(fences.len(), 1);
    let Ok(folded) = action_card_projection_fold(
        json!({}),
        0.0,
        json!([
            {"type": "assistant/message", "seq": 0, "data": {"turn": 1, "message": {"id": "m1", "content": [{"type": "text", "text": md}]}}}
        ]),
    ) else {
        panic!("fold");
    };
    assert_eq!(folded["view"]["proposals"]["m1"]["title"], json!("Run"));
}
