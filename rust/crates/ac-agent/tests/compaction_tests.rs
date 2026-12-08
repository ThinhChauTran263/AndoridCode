use ac_agent::{
    compact_history, compute_reserve_tokens, needs_compaction, phase1_prune_tool_results,
    verify_tool_pairs_intact, CompactionConfig, KEEP_TOKENS, RESERVE_MIN, RESERVE_SHARE,
    SHRINK_STEPS,
};
use ac_providers::{CanonicalContentBlock, CanonicalMessage, CanonicalRole, ProviderError};

fn make_tool_pair(id: &str, result_size: usize) -> (CanonicalMessage, CanonicalMessage) {
    let call = CanonicalMessage {
        role: CanonicalRole::Assistant,
        blocks: vec![CanonicalContentBlock::ToolCall {
            id: id.to_string(),
            name: "read_file".into(),
            arguments: r#"{"path":"big.log"}"#.into(),
        }],
    };
    let res = CanonicalMessage {
        role: CanonicalRole::User,
        blocks: vec![CanonicalContentBlock::ToolResult {
            tool_use_id: id.to_string(),
            content: "X".repeat(result_size),
            is_error: false,
        }],
    };
    (call, res)
}

#[test]
fn reserve_tokens_obey_share_and_minimum_constants() {
    assert_eq!(KEEP_TOKENS, 15_000);
    assert_eq!(RESERVE_MIN, 16_000);
    assert!((RESERVE_SHARE - 0.15).abs() < 1e-9);
    assert_eq!(SHRINK_STEPS, [0.85, 0.7, 0.5, 0.35]);

    // 200k * 0.15 = 30_000 > 16_000
    assert_eq!(compute_reserve_tokens(200_000, RESERVE_SHARE, RESERVE_MIN), 30_000);
    // 64k * 0.15 = 9_600 -> floored at 16_000
    assert_eq!(compute_reserve_tokens(64_000, RESERVE_SHARE, RESERVE_MIN), 16_000);
}

#[test]
fn phase1_prunes_old_tool_results_and_protects_recent_tail() {
    let mut msgs = Vec::new();
    // Old huge tool result (20_000 chars -> pruned by Phase 1)
    let (c_old, r_old) = make_tool_pair("old_1", 20_000);
    msgs.push(CanonicalMessage {
        role: CanonicalRole::User,
        blocks: vec![CanonicalContentBlock::Text("Start".into())],
    });
    msgs.push(c_old);
    msgs.push(r_old);

    // Recent large tool result inside protected tail
    let (c_new, r_new) = make_tool_pair("new_1", 12_000);
    msgs.push(c_new);
    msgs.push(r_new);

    assert!(verify_tool_pairs_intact(&msgs));

    // Keep last 4_000 tokens (fits new_1 ~3_000 tokens, excludes old_1)
    let p1 = phase1_prune_tool_results("sys", &mut msgs, 4_000);
    assert_eq!(p1.pruned_blocks, 1);
    assert!(p1.chars_saved > 10_000);
    assert!(p1.tokens_after < p1.tokens_before);

    // Verify old_1 was pruned while new_1 remained untouched
    let CanonicalContentBlock::ToolResult { content: old_c, .. } = &msgs[2].blocks[0] else {
        panic!("expected old tool result");
    };
    assert!(old_c.contains("tool result middle pruned"));

    let CanonicalContentBlock::ToolResult { content: new_c, .. } = &msgs[4].blocks[0] else {
        panic!("expected new tool result");
    };
    assert_eq!(new_c.len(), 12_000);
    assert!(verify_tool_pairs_intact(&msgs));
}

#[tokio::test]
async fn phase2_five_level_shrink_and_never_splits_tool_pairs() {
    let mut msgs = Vec::new();
    for i in 0..18 {
        msgs.push(CanonicalMessage {
            role: CanonicalRole::User,
            blocks: vec![CanonicalContentBlock::Text(format!(
                "Step {i}: {}",
                "word ".repeat(300)
            ))],
        });
        let (c, r) = make_tool_pair(&format!("tool_{i}"), 4_000);
        msgs.push(c);
        msgs.push(r);
        msgs.push(CanonicalMessage {
            role: CanonicalRole::Assistant,
            blocks: vec![CanonicalContentBlock::Text(format!("Completed step {i}"))],
        });
    }
    assert!(verify_tool_pairs_intact(&msgs));

    let cfg = CompactionConfig {
        context_window: 24_000,
        keep_tokens: 3_500,
        reserve_share: RESERVE_SHARE,
        reserve_min: 4_000,
    };
    assert!(needs_compaction("sys", &msgs, &cfg));

    let mut seen_factors = Vec::new();
    let outcome = compact_history("sys", msgs, &cfg, false, |_prompt, level, factor| {
        seen_factors.push((level, factor));
        async move {
            // Simulate context window overflow until shrink level 3 (factor 0.5)
            if level < 3 {
                Err(ProviderError::ContextWindowExceeded("too long".into()))
            } else {
                Ok("Summary: completed steps 0..N with files verified.".to_string())
            }
        }
    })
    .await;

    assert!(outcome.compacted);
    assert_eq!(outcome.shrink_level_used, 3);
    assert!((outcome.shrink_factor_used - 0.5).abs() < 1e-9);
    assert_eq!(
        seen_factors,
        vec![(0, 1.0), (1, 0.85), (2, 0.7), (3, 0.5)]
    );
    assert!(outcome.tokens_after < outcome.tokens_before);
    assert!(
        verify_tool_pairs_intact(&outcome.messages),
        "compaction must NEVER split tool_use / tool_result pairs"
    );

    // First message must be the KV-cache-preserving summary wrapper
    let CanonicalContentBlock::Text(ref first_text) = outcome.messages[0].blocks[0] else {
        panic!("expected text summary block");
    };
    assert!(first_text.contains("<compaction_summary>"));
}
