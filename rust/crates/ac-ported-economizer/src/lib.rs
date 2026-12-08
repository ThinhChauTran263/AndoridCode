//! Exact 1:1 Rust port of Microsoft TokenEconomizer (MIT License).
//!
//! Covers:
//! - Cache-aware effective token pricing & honest amortized overhead ledger (`pricing`)
//! - Failure-loop intervention with SpiralState, adaptive p90 EnvelopeTracker & 2-tier gate (`loopguard`)
//! - Evidence-based tool pruning with prompt-cache quiet-window deferral (`toolprune`)
//! - LLM-free Micro-Skills environment fact lifecycle & learning (`microskills`)

pub mod gated;
pub mod loopguard;
pub mod microskills;
pub mod pricing;
pub mod toolprune;

pub use loopguard::{
    EnvelopeTracker, GuardAction, LoopGuardLevel, LoopGuardThresholds, SpiralState, TurnGuard,
};
pub use microskills::{EnvFact, EnvFactsDistiller, FactLifecycle, FactState};
pub use pricing::{
    approx_tokens, effective_tokens, fmt_tokens, normalize_provider_usage, resolve_model_weights,
    ModelWeights, ProviderPricingKind, TokenUsageBreakdown,
};
pub use toolprune::{ToolPruneConfig, ToolPruneState};
