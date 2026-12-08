//! Differential-test gated (`rust-anything gate` PASS) pure-Rust ports of
//! Microsoft TokenEconomizer core subsystems:
//! - [`core`]: `tokeneconomizer/` (`pricing.py`, `ledger.py`, `config.py`) — 433/433 + 46 held-out
//! - [`toolprune`]: `tokeneconomizer/toolprune/` — 36/36
//! - [`loopguard`]: `tokeneconomizer/loopguard/` — 1,020/1,020 + 377 held-out
//! - [`microskills`]: `tokeneconomizer/microskills/` — 1,110/1,110 + 570 held-out

pub mod accounting;
pub mod core;
pub mod loopguard;
pub mod microskills;
pub mod pynum;
pub mod toolprune;
