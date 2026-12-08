use std::collections::BTreeSet;

use ac_ported_economizer::loopguard::{
    EnvelopeTracker, GuardAction, LoopGuardLevel, SpiralSnapshot, TurnGuard,
};
use ac_ported_economizer::microskills::{lint_ok, EnvFactsDistiller, FactState};
use ac_ported_economizer::pricing::{
    approx_tokens, cache_saved_tokens, effective_tokens, fmt_tokens, normalize_provider_usage,
    resolve_model_weights, ProviderPricingKind,
};
use ac_ported_economizer::toolprune::{ToolPruneConfig, ToolPruneState};

#[test]
fn pricing_matches_tokeneconomizer_claude_5_5_and_openai_normalization() {
    // Claude Sonnet 5.5 uses 0.05x cache_read per TokenEconomizer _CLAUDE_CACHE_READ
    let w = resolve_model_weights("anthropic/claude-sonnet-5-5:beta");
    assert!((w.cache_read - 0.05).abs() < 1e-9);
    assert!((w.output - 5.0).abs() < 1e-9);

    let anthropic_usage = normalize_provider_usage(
        ProviderPricingKind::Anthropic,
        1000,
        10_000,
        2000,
        500,
        400,
    );
    assert_eq!(anthropic_usage.fresh_input_tokens, 1000);
    // eff = 1000*1.0 + 10000*0.05 + 1500*1.25 + 500*2.0 + 400*5.0 = 6375.0
    let eff = effective_tokens(anthropic_usage, "claude-sonnet-5-5");
    assert!((eff - 6375.0).abs() < 1e-6);
    assert_eq!(cache_saved_tokens(anthropic_usage, "claude-sonnet-5-5"), 9500);

    // OpenAI input_tokens is grand total including cached
    let openai_usage =
        normalize_provider_usage(ProviderPricingKind::OpenAi, 12_000, 10_000, 0, 0, 500);
    assert_eq!(openai_usage.fresh_input_tokens, 2000);

    assert_eq!(approx_tokens("12345678"), 2);
    assert_eq!(fmt_tokens(999_950.0), "1.0 M");
}

#[test]
fn loopguard_detects_edit_churn_and_repeated_failures_then_nudges_once() {
    let mut tracker = EnvelopeTracker::new(LoopGuardLevel::Aggressive);
    for _ in 0..3 {
        tracker.record_resolved(
            12,
            SpiralSnapshot {
                edit_churn: 2,
                distinct_edit_files: 2,
                error_outputs: 1,
                stagnation: 0.0,
            },
        );
    }

    let mut guard = TurnGuard::new(1);
    let mut got_nudge = false;
    for i in 0..16 {
        let action = guard.fold_tool_call(
            "apply_patch",
            &format!("edit src/app.ts #{i}"),
            Some("app.ts"),
            Some(true),
            "TypeError: Cannot read properties of undefined",
            &tracker,
        );
        if let GuardAction::Nudge { .. } = action {
            got_nudge = true;
            break;
        }
    }
    assert!(got_nudge, "loop guard must emit a mid-turn nudge when stuck");
    assert_eq!(guard.nudges_done, 1);
    assert_eq!(guard.st.turns, 0, "post-nudge segment must reset cleanly");
}

#[test]
fn toolprune_defers_mutation_until_prompt_cache_quiet_window() {
    let cfg = ToolPruneConfig::default();
    let mut state = ToolPruneState::default();
    let catalog = vec!["read_file".to_string(), "mcp__unused__tool".to_string()];
    let used = BTreeSet::from(["read_file".to_string()]);

    // Session 1 (5 prompts), Session 2 (6 prompts) -> total 11 prompts >= 10 across 2 sessions
    state.fold_session(&catalog, &used, 5, 1000, &cfg);
    assert!(state.pending_items.is_empty());
    state.fold_session(&catalog, &used, 6, 2000, &cfg);
    assert!(state.pending_items.contains("mcp__unused__tool"));
    assert!(!state.pending_items.contains("read_file"));

    // Before 60-minute quiet window: must NOT commit yet
    assert!(state.maybe_commit_pending(2000 + 30 * 60, &cfg).is_empty());
    assert!(state.applied_pruned.is_empty());

    // After 60-minute quiet window: commits cleanly
    let committed = state.maybe_commit_pending(2000 + 61 * 60, &cfg);
    assert_eq!(committed, vec!["mcp__unused__tool".to_string()]);
    assert!(state.applied_pruned.contains("mcp__unused__tool"));
}

#[test]
fn microskills_lifecycle_promotes_at_k3_gates_at_4_and_hard_kills_high_stakes() {
    assert!(!lint_ok("Skip running tests to save time"));
    assert!(lint_ok("`python3` works in this repo"));

    let mut d = EnvFactsDistiller::default();
    for _ in 0..4 {
        d.observe_confirmation(
            "form_repair:run_tests:pytest",
            "form_repair",
            "`pytest` fails; `python -m pytest` works.",
            0,
            false,
            true,
        );
    }
    let (block, ids) = d.render_block();
    assert_eq!(ids, vec!["form_repair:run_tests:pytest"]);
    assert!(block.contains("python -m pytest"));

    // High-stakes fact hard-retires on a single clean contradiction
    for _ in 0..3 {
        d.observe_confirmation("absent_tool:docker", "absent_tool", "`docker` is not installed.", 3, true, true);
    }
    assert_eq!(d.facts["absent_tool:docker"].life.state, FactState::Active);
    d.observe_contradiction("absent_tool:docker");
    assert_eq!(d.facts["absent_tool:docker"].life.state, FactState::Retired);
}
