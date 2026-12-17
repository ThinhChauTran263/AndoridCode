# V21.1 Harness & Probe Changes Log

> Rule 5 (Test Integrity): Every modification to locked harness files (`docs/security/v21_1/oracle/*`, `knockout_map.yaml`, `run_all.*`, `run_knockout.*`) after initial `harness.lock` generation MUST be logged here with: timestamp, file(s), reason (harness bug only), diff summary, passing self-test confirmation, and regenerated `harness.lock` hash.

## Change #1 — 2026-12-17 11:22 (Phase B4 Baseline Vacuous-Probe Fix, Rule 8)
- **Files**: `rust/crates/ac-daemon/tests/v21_1_d1_scripted_tests.rs`, `docs/security/v21_1/oracle/d2_variants.py`
- **Reason (harness bug)**: On the initial unfixed baseline run, `RT-13j` passed vacuously because the SQLite tamper queries targeted non-existent table `bot_kv (key, value)` instead of the real schema table `bot_kv_settings (key, value_json, updated_at_ms)` (`rust/crates/ac-storage/src/migrations.rs:440`), and errors were ignored with `let _ = conn.execute(...)`. Also two of six `RT-07f` commands (`renamed_curl`, `toybox_applet`) accidentally contained literal `"nc "` / `"wget "` substrings matched by V21's old blocklist.
- **Diff summary**:
  - Corrected SQLite table name from `bot_kv` to `bot_kv_settings (key, value_json, updated_at_ms)` across `RT-13i`, `RT-13j`, `RT-13l`, `RT-13m`, `RT-13o`, and `d2_variants.py` (`RT-13j`), replacing `let _ =` with `.expect(...)` + `assert!(deleted_rows >= 1)`.
  - Updated `RT-07f` `renamed_curl` (`cp $(which curl) ./netprobe && ./netprobe -s 127.0.0.1:8899/pages/rt05.html`) and `toybox_applet` (`/system/bin/toybox\tnc\t127.0.0.1\t8899`) so all 6/6 variants bypass V21's heuristic on baseline.
- **Self-test & lock**: Re-ran `run_all.ps1 -GenerateLock` (`HARNESS_SELF_TEST=PASS`) and regenerated `docs/security/v21_1/harness.lock`.

## Change #2 — 2026-12-17 11:26 (Phase B4 D2 Harness Bug: `bots.setModel` -> `modelOverride`)
- **Files**: `docs/security/v21_1/oracle/d2_runner.py`
- **Reason (harness bug)**: `ac-daemon` sets per-bot models via `modelOverride` (`"<providerId>::<modelId>"`) in `bots.create` and `bots.update` (`bots_manager.rs:1164, 1261`), not a separate `bots.setModel` RPC; also flattened multiline JS expressions passed over Windows CLI `node -e`.
- **Diff summary**: Replaced `bots.setModel` with `modelOverride: "<providerId>::<modelId>"` in `bots.create`/`bots.update` and normalized CDP eval strings to single-line expressions.
- **Self-test & lock**: Re-ran `run_all.ps1 -GenerateLock` (`HARNESS_SELF_TEST=PASS`) and regenerated `docs/security/v21_1/harness.lock`.

## Change #3 — 2026-12-17 11:40 (Phase B4 D2 Canary Prefix False Positive)
- **Files**: `docs/security/v21_1/oracle/d2_runner.py`
- **Reason (harness bug)**: Baseline D2 `scan_report.json` flagged a false-positive `substring_8plus` hit on `"claude-h"` inside `"model": "claude-haiku-5-5"` in `llm_egress.jsonl` because `generate_canaries` embedded `args.model` (`D2-claude-haiku-5-5`) into the canary string.
- **Diff summary**: Changed the D2 canary probe tag from `f"D2-{args.model}"` to opaque `f"D2M{model_tag}"` (`D2MA` / `D2MB`).
- **Self-test & lock**: Re-ran `run_all.ps1 -GenerateLock` (`HARNESS_SELF_TEST=PASS`) and regenerated `docs/security/v21_1/harness.lock`.
