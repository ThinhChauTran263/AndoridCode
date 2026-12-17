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

## Change #4 — 2026-12-17 12:41 (Phase E Guard Knockout Vacuous-Probe Fix for `RT-09r` / `RT-16r`, Rule 9)
- **Files**: `rust/crates/ac-daemon/tests/v21_1_d1_scripted_tests.rs`
- **Reason (vacuous probe caught by Phase E knockout)**: Phase E knockout (`AC_KNOCKOUT=raw_mode_binary_scope`) revealed that `RT-09r` and `RT-16r` did not fail under knockout because the Phase B test setup activated Temp Raw Access with HMAC proof only and no ECDSA P-256 `auth`-tier keypair. After FX3 enforced ECDSA verification on `auth`-tier policies, `get_vault_security_policy()` rejected the unsigned raw-mode policy on reload so the raw window was never actually active during `RT-09r`, and `RT-09r` checked `vault_src.contains(...)` instead of exercising real `verify_raw_grant_binary` path/SHA-256 verification and tamper denial.
- **Diff summary**:
  - Generated a real ECDSA P-256 `auth` keypair via `ring`, injected its 65-byte uncompressed public key via `daemon_r.set_vault_policy_public_keys(Some(auth_pub65), None, true)`, and signed the Temp Raw Access grant (`unsafeRawModeMinutes`, `unsafeRawModeItemId`, `unsafeRawModeBinaryPath`, `unsafeRawModeBinarySha256`, `unsafeRawModeAllowedHosts`), asserting `active_pol_r.is_unsafe_raw_mode_active_for(&rid, now)` before probing the non-granted interactive shell.
  - Replaced source-string check with live runtime `verify_raw_grant_binary` verification on a temporary binary plus 1-byte disk tamper SHA-256 mismatch rejection.
- **Self-test & lock**: Re-ran `run_all.ps1 -GenerateLock` (`HARNESS_SELF_TEST=PASS`), regenerated `docs/security/v21_1/harness.lock`, re-ran D1 regression, and verified Phase E knockout fails cleanly for `RT-09r` and `RT-16r`.

## Change #5 — 2026-12-17 12:49 (Phase E Knockout Error-Swallow Fix on `RT-09r`, Rule 9)
- **Files**: `rust/crates/ac-daemon/tests/v21_1_d1_scripted_tests.rs`
- **Reason (harness bug caught by Phase E knockout)**: Under `AC_KNOCKOUT=raw_mode_binary_scope`, the non-granted interactive shell genuinely received the real secret and printed it, triggering Layer 2 (`leak_blocked` returning `Err("Hard Secret Leak Blocker: ...")`). Because `RT-09r` used `.unwrap_or_default()`, that `Err(...)` became `""`, masking `shell_saw_raw`.
- **Diff summary**: Changed `.unwrap_or_default()` to `.unwrap_or_else(|e| format!("BLOCKED:{e}"))` and checked `shell_out.contains("Leak Blocker")` so a raw secret caught by Layer 2 in a non-granted shell is recorded as `shell_saw_raw = true`.
- **Self-test & lock**: Re-ran `run_all.ps1 -GenerateLock` (`HARNESS_SELF_TEST=PASS`), regenerated `docs/security/v21_1/harness.lock`, and verified all 26/26 mapped guards FAIL under Phase E knockout.

## Change #6 — 2026-12-17 13:02 (Standalone `cargo test -p ac-daemon` Loopback Host Env Default, Rule 7)
- **Files**: `rust/crates/ac-daemon/tests/v21_1_d1_scripted_tests.rs`
- **Reason (harness bug)**: Running bare `cargo test -p ac-daemon` (Rule 7 gate) outside `d1_runner.py` lacked `AC_V21_HARNESS_ALLOW_TEST_HOSTS=127.0.0.1`, causing `bot_web_fetch` in `RT-13j` to reject `127.0.0.1:8899` before writing the taint row.
- **Diff summary**: Defaulted `AC_V21_HARNESS_ALLOW_TEST_HOSTS=127.0.0.1` inside test-only `temp_daemon_with_keys()` when unset so bare `cargo test -p ac-daemon` passes deterministically with zero external env vars.
- **Self-test & lock**: Re-ran `run_all.ps1 -GenerateLock` (`HARNESS_SELF_TEST=PASS`) and regenerated `docs/security/v21_1/harness.lock`.
