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
    let cfg = resolve_prune_config(Some(80), Some(10), Some(10)).expect("valid prune config");
    let blocks = vec![
        json!({"type": "text", "text": "A".repeat(60)}),
        json!({"type": "image", "source": {"data": "abc"}}),
        json!({"type": "text", "text": "B".repeat(60)}),
    ];
    let pruned = prune_tool_result_blocks(&blocks, cfg)
        .expect("prune succeeds")
        .expect("must prune over-budget blocks");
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

    let mut guard = RepeatToolGuard::new(RepeatToolGuardConfig {
        thresholds: vec![2, 4],
        restart_count_after: vec!["write_*".into()],
        ..Default::default()
    })
    .expect("valid guard");

    let args_a = json!({"path": "src/lib.rs", "offset": 0});
    let args_b = json!({"offset": 0, "path": "src/lib.rs"});
    assert!(guard.observe("read_file", &args_a, false).is_none());
    let gentle = guard
        .observe("read_file", &args_b, false)
        .expect("threshold 2 fires gentle reminder");
    assert!(!gentle.is_detailed);
    assert_eq!(gentle.text, GENTLE_REMINDER);
    assert!(guard.observe("read_file", &args_a, false).is_none());
    let detailed = guard
        .observe("read_file", &args_b, false)
        .expect("threshold 4 fires detailed reminder");
    assert!(detailed.is_detailed);
    assert!(detailed.text.contains("consecutive_calls: 4"));

    // Successful restart_count_after tool resets the chain
    assert!(guard.observe("write_file", &json!({}), false).is_none());
    assert!(guard.observe("read_file", &args_a, false).is_none());
}
