# Provenance — `ac-ported-economizer`

- **Upstream Source**: `TokenEconomizer` (Microsoft)
- **License**: MIT License — `Copyright (c) 2026 Microsoft`
- **Porting Policy**: Exact 1:1 Rust port of portable zero-dependency algorithms (strictly isolated from staging directory; zero direct references).
- **Ported Modules**:
  - `pricing.rs` ← `tokeneconomizer/pricing.py` & `tokeneconomizer/plugin/accounting.py` (cache-aware effective tokens, model weight table, Anthropic vs OpenAI fresh-input normalization, amortized overhead ledger)
  - `loopguard.rs` ← `tokeneconomizer/loopguard/{state,rules,envelope,turn}.py` (SpiralState, MD5/SHA failure dedup, error & verify detection, adaptive p90 EnvelopeTracker, 2-tier cascade & hard backstop)
  - `toolprune.rs` ← `tokeneconomizer/toolprune/{stage,codex}.py` & `tokeneconomizer/plugin/fold.py` (unused session/prompt streak tracking, high-risk x3 factor, quiet-window deferred mutation protecting prompt cache)
  - `microskills.rs` ← `tokeneconomizer/microskills/{lifecycle,envfacts}.py` (K_PROMOTE=3, GAMMA=0.8, LAMBDA=5.0, FIRE_GATE=0.40, MAX_FACTS=4, MAX_TOKENS=150, LLM-free environment fact learning)
- **Skipped**: Host-specific CLI hook wrappers for external CLIs (Claude Code / Copilot CLI / Droid launchers) and benchmark-only external `aider`/`rtk` subprocess scripts.
