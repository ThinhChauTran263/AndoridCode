# V21.1 Autonomous Remediation Loop Log

| Timestamp (UTC+7) | Phase / Item | Attempt | Status | Evidence / Commit | Next Action |
| :--- | :--- | :---: | :--- | :--- | :--- |
| 2026-12-17 10:55 | Phase A (F8 Branch Hygiene) | 1 | DONE | Created `ui/vault-sheet-120hz` at `91dd209e` (cherry-pick to `bots` conflicted on V21 files); created `v21.1-hardening` from `v21-hardening` and reverted `91dd209e` (`09cd9025`). | Complete Phase A code-wide sweep & write `RECON.md`, `DECISIONS.md`. |
| 2026-12-17 11:08 | Phase A (Code-Wide Sweep) | 1 | DONE | Audited Rust, Kotlin, and TS; documented confirmed F1–F9 and 7 new findings (`F10`–`F16`) in `RECON.md`, plus design choices in `DECISIONS.md`. | Commit Phase A docs on `v21.1-hardening` and proceed to Phase B (Harness v2 + self-test + baseline). |
| 2026-12-17 11:41 | Phase B (Harness v2 + Self-Test + Lock + Baseline) | 1 | DONE | Built 36-probe Harness v2 (`oracle/`, `knockout_map.yaml`, `v21_1_d1_scripted_tests.rs`, `llm_egress_tap.py`), passed self-test (18/18 encodings, 7/7 channels, copied-D1 rejected as `NOT_RUN`), locked `harness.lock`, confirmed 13/13 new probes FAIL on `baseline_d1` and live `baseline_d2` captured 76 live LLM calls with `provider_request_id`. | Commit Phase B and start Phase D fix loop: `FX2 -> FX3 -> FX1 -> FX6 -> FX7 -> FX5 -> F10+`. |
