# Provenance — `ac-tools`

- **4-Pass Fuzzy Patcher (`src/patch.rs`)**: Adapted from `deepseek-harness` (`packages/fs/fs-patch/src/{parse,apply}.ts`, Dual MIT DeepSeek / Apache-2.0 `Copyright 2025 OpenAI` `codex-rs/apply-patch`).
- **Spill Retention Policy (`src/spill.rs`)**: Adapted from `deepseek-harness` (`packages/spill/spill-policy/src/retention.ts`, MIT DeepSeek) — head/tail budget splitting with disk spill locator.
- **Read-Before-Edit Observation Guard (`src/lib.rs`)**: Adapted from `deepseek-harness` (`packages/fs/fs-observation-policy`, MIT DeepSeek).
- **Ripgrep Search (`src/search.rs`)**: Built directly on Rust `ignore` + `grep-searcher` + `grep-regex` (MIT/Unlicense).
