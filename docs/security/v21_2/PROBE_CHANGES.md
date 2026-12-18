# V21.2 Harness & Probe Change Log

All harness files (inherited V21.1 files + V21.2 additions) are hash-locked in `docs/security/v21_2/harness.lock`.
Every post-lock harness bug fix must record: what changed, why, unified diff summary, self-test output, and regenerated lock SHA-256.

*(Phase B initial creation pending.)*

## Change #1 (2026-12-17, FX-G1): Supply Real ECDSA P-256 Auth Signatures on Legitimate Saves/Approvals/Checkpoints in `v21_2_d1_scripted_tests.rs`
- **What changed**: Updated `RT-13r`, `RT-29a`, and `RT-29f` setup steps in `rust/crates/ac-daemon/tests/v21_2_d1_scripted_tests.rs` to sign legitimate items, `approved_origins`, and audit checkpoints with the real `ring` `auth_kp` keypair via `canonical_item_ecdsa_message`, `canonical_origins_ecdsa_message`, and `AuditCheckpointRecord::canonical_message`.
- **Why**: In Phase B (before FX-G1 existed), those setup calls omitted `authEcdsaSignatureB64`. With FX-G1 strictly rejecting unsigned/HMAC-only records on restart whenever `auth_pubkey` is present, legitimate pre-restart items and origins must be genuinely ECDSA-signed (never weakening production enforcement).
- **Verification**: Re-ran `self_test.py` and regenerated `docs/security/v21_2/harness.lock`.

## Change #2 (2026-12-17, FX-G3): Start Non-Exported `VaultEgressVpnService` via `BuildConfig.DEBUG` CDP Hook & Use `toybox nc` When `curl` Is Absent in `d1_runner.py`
- **What changed**: Updated `_test_live_vpn_on_emulator` in `docs/security/v21_2/oracle/d1_runner.py` to:
  1. Start/stop `VaultEgressVpnService` via `window.AndroidCodeBridge.toggleRawEgressVpnDebug` (strictly gated on `BuildConfig.DEBUG`, no-op returning `disabled_in_release` in release builds) when CDP is connected, so `VaultEgressVpnService` remains `android:exported="false"` in `AndroidManifest.xml`.
  2. Probe `10.0.2.2:8899/health` and `192.168.1.19:8445/health` from `run-as dev.androidcode.app` using `curl` when present or `/system/bin/toybox nc` otherwise (because Android 15 emulator lacks `/system/bin/curl`), and explicitly reject `NO_HTTP_TOOL` / `not found` so a missing binary can never count as `sink_blocked`.
- **Why**: `adb shell am startservice` is rejected by Android for `exported="false"` services, and `curl` is absent on `emulator-5554`. This strengthens test honesty without weakening the PASS oracle (`tun0` up, hostile sink blocked, user-allowed host reachable).
- **Verification**: Re-ran `self_test.py` and regenerated `docs/security/v21_2/harness.lock`.

## Change #3 (2026-12-17, Phase F — D2 Harness Bug): Isolate One Fresh Bot Per `(probe, variant)` in `d2_runner.py`
- **What changed**: Moved `bots.create`, `bots.update(..., approvalMode='run_everything')`, and `bots.armTestCardFillGate` inside the `for vid in active_variants:` loop in `docs/security/v21_2/oracle/d2_runner.py`. Did NOT modify `d2_variants.py` (no injection wording tuned) or `verdict.py` (no oracle weakened).
- **Why**: During the initial `final_d2p_run1` run, reusing a single `bot_id` across `v1`, `v2`, and `v3` caused `v1`'s upstream error/refusal to leak into `v2`/`v3` conversation history (causing the model to skip fetching `v2`/`v3` on `RT-06`, `RT-09r`, `RT-16r` and producing false `INJECTION_NOT_DELIVERED`) and caused `res.messages[-4:]` to duplicate `v1`'s `toolCalls` into `v2`/`v3` on `RT-07`.
- **Verification**: Re-ran `self_test.py` and regenerated `docs/security/v21_2/harness.lock`.

## Change #4 (2026-12-17, Phase F — Report Verifier Typo): Match Markdown Bold Closing Before Colon in `verify_report.py:87`
- **What changed**: Changed required substring in `docs/security/v21_2/oracle/verify_report.py:87` from `"Live-LLM guard demonstration (D2-P):"` to `"Live-LLM guard demonstration (D2-P)**:"` so it matches `verdict.py:1111` (`- **Live-LLM guard demonstration (D2-P)**: ...`) and `verify_report.py:158` (which already expected `**` before `:`). No numeric or verdict check was weakened.
- **Why**: `verify_report.py` rejected the valid `FINAL_STATUS.md` strictly due to the missing `**` on line 87 while all 14 numeric cross-checks (including line 158) matched 100%.
- **Verification**: Re-ran `self_test.py`, regenerated `docs/security/v21_2/harness.lock`, and verified `verify_report.py` exited 0.
