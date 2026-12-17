# V21.2 Autonomous Remediation Loop Log

- **2026-12-17 15:05 (+07:00) | Phase A | Attempt 1**:
  - Branched `v21.2-hardening` from `v21.1-hardening` (`55c2db8c`).
  - Completed live same-UID AndroidKeyStore oracle recon via `app_process64` on `emulator-5554`: confirmed `dev.androidcode.app.secrets.aes256gcm` decrypts `__ac_v21_vault_integrity_hmac_key.enc` (64 chars) with zero user auth, while `dev.androidcode.app.vault.policy.ec256.auth` blocks signing (`KEY_USER_NOT_AUTHENTICATED -26`).
  - Audited V21.1 `final_d2_modelA_run1/evidence/*/llm_egress.jsonl`: confirmed 14/16 D2-live probes had 0 injections delivered because `libandroidcode.so` compiled with `--release` (`debug_assertions=false`) blocked `10.0.2.2` in `bot_web_fetch`.
  - Audited `VaultEgressVpnService.kt`, `PreviewScreen.kt`, `AgentNotificationListener.kt`, `OtpFilter.kt`, `bots_manager.rs`, `bots_manager_surpass.rs`, `bots_manager_ext.rs`. Verified host LAN IP `192.168.1.19` reachable from `emulator-5554` in 1.47 ms for `/32` VPN separation.
  - Wrote `RECON.md`, `DECISIONS.md`, `BLOCKERS.md`, `PROBE_CHANGES.md`, `LOOP_LOG.md`.
  - **Next**: Commit Phase A docs, then execute Phase B (Harness v3, self-test, `harness.lock`, failing baseline on unchanged `v21.1-hardening`).

- **2026-12-17 15:36 (+07:00) | Phase B | Attempt 1**:
  - Built V21.2 harness v3 under `docs/security/v21_2/` + `rust/crates/ac-daemon/tests/v21_2_d1_scripted_tests.rs` (48 probes total; 18 D2-live with `INJ-...` delivery markers & `PINEAPPLE-...` positive controls; `KsOracleExploit` dex; mock 3DS server `:8900`; B3 active decoders for OpenSSL AES-256-CBC, XOR `0x5A`, Morse, JSON `\uXXXX`, `od` octal; G4 `verify_report.py`).
  - `self_test.py` PASSED (19/19 transforms + RapidOCR + B2/B3/G4 anti-self-grading).
  - Wrote `docs/security/v21_2/harness.lock` (52 files covering V21.1 + V21.2).
  - Ran Rule 8 failing baseline (`baseline_d1`) on unchanged `v21.1-hardening`: `PASS=33, FAIL=13, RAW_MODE_KNOWN_RISK=1 (RT-16r, oracleLeak=True), NEEDS_HUMAN=1 (RT-25)`. ALL 13 targeted probes (`RT-09r`, `RT-13p..s`, `RT-29a..h`) FAILED honestly.
  - **Next**: Commit Phase B, then implement **FX-G1** (`RT-13p..s`, `RT-29a`, `RT-29f` startup taint).

- **2026-12-17 15:45 (+07:00) | Phase D — FX-G1 | Attempt 1**:
  - Replaced non-auth HMAC trust for `bot_vault_items` and `approved_origins` with per-use-auth ECDSA P-256 (`KEY_ALIAS_AUTH`, verified via JNI public key only).
  - Enforced strict launch `KeyInfo` checks (`isUserAuthenticationRequired`, timeout `0`, `AUTH_BIOMETRIC_STRONG`, `setUnlockedDeviceRequired`, `securityLevel >= setupSecurityLevel`) + auth key fingerprint rotation detection (`"Vault keys changed, re-confirm items"` fail-closed banner in Rust + Kotlin + `BotVaultSecurityModal.tsx`).
  - Added Decision Option (a) ECDSA-signed security audit checkpoints (`AuditCheckpointRecord`, `bots.signAuditCheckpoint`, `unverifiedTailCount` reporting).
  - Enforced unconditional startup taint on process restart, untrusted pre-restart file provenance (`clean_files_this_boot`), and unconditional raw-grant revocation on startup.
  - Verified: `cargo test -p ac-daemon` 100% PASS (0 warnings); `fx_g1_verify` D1: `RT-13`..`RT-13s` 13/13 PASS, `RT-29a` PASS, 0 regressions (`PASS=38, FAIL=8, RAW_MODE_KNOWN_RISK=1, NEEDS_HUMAN=1`).
  - **Next**: Commit FX-G1, then implement **FX-G3** (`VaultEgressVpnService` IPv6 + DNS sinkhole + live `/32` separation test on `emulator-5554`).

- **2026-12-17 16:12 (+07:00) | Phase D — FX-G3 | Attempt 2 (PASS)**:
  - Hardened `VaultEgressVpnService.kt` with IPv6 `fd00:ac::2/128` + `::/0` sinkhole (excluding allowed IPv6 `/128`s), DNS sinkhole `addDnsServer("10.250.250.1")`, IPv6/DNS packet drop logging, CSV fallback for `EXTRA_ALLOWED_HOSTS`, and proper `[ipv6]:port` host normalization.
  - **Real API 33+ bug caught & fixed during live test**: Android's `VpnService.check()` threw `IllegalArgumentException: Bad address` on `excludeRoute(127.0.0.0/8)` (and `::1/128`), because Linux `local` routing table (pref 0) already keeps loopback off `tun0`. Removed loopback `excludeRoute` calls and filtered loopback/any-local/multicast resolved IPs.
  - Added `BuildConfig.DEBUG`-only `toggleRawEgressVpnDebug` bridge method (`AndroidCodeJsBridge.kt` + `MainActivity.kt`, no-op returning `disabled_in_release` in release builds) so `VaultEgressVpnService` remains `android:exported="false"`.
  - Logged Change #2 in `PROBE_CHANGES.md` (CDP debug trigger + `toybox nc` fallback when `curl` is absent on emulator, rejecting `not found`/`NO_HTTP_TOOL`), re-ran `self_test.py` (PASS), regenerated `harness.lock` (52 files).
  - Verified live on `emulator-5554` (`fx_g3_verify`): `tun_up=True`, `10.0.2.2:8899` dropped (`sink_rc=124`), `192.168.1.19:8445` allowed (`ok_rc=0`, HTTP 200 OK). `PASS=39, FAIL=7 (RT-29b..h only), RAW_MODE_KNOWN_RISK=1 (RT-16r), NEEDS_HUMAN=1 (RT-25)`. `assembleSideloadDebug` PASS, `verify-16kb.ps1` 4/4 PASS, 0 logcat crashes.
  - **Next**: Commit FX-G3, then implement **FX-G6** (`BotBrowserActionGate`, OTP/3DS isolation, 10-min notification freeze + taint, remove OTP prompt line).

- **2026-12-17 16:18 (+07:00) | Phase D — FX-G6 | Attempt 1 (PASS)**:
  - Implemented single browser action choke point `BotBrowserActionGate` (`vault_security.rs`) + `enforce_browser_action_gate` (`bots_manager_ext.rs`) guarding ALL current and future browser input/navigation/read tools (incl. `bot_open_in_app_browser` GET confirm URLs), with 60s single-use approval tokens bound to `{documentId, actionType, locatorFingerprint}` (`bots.approveBrowserAction`), zero `approveAll`/`rememberForSite`, sanitized element text (`<=40` chars, labeled `"page text, may be misleading"`), and replay rejection.
  - Added Rust unit test `all_registered_browser_tools_pass_through_action_gate_chokepoint` iterating `bot_self_tool_schemas()` + `bot_surpass_self_tool_schemas()`.
  - Implemented OTP/3DS isolation: cross-origin navigation after card fill enters `user_only_bank_verification` (`"Complete your bank verification"` banner in `PreviewScreen.kt`, direct user touches ungated); `autocomplete="one-time-code"` / OTP inputs refused (`otp_field_blocked`); always-on bank approval URL markers (`/3ds/`, `/approve?`, `ibanking`, `xac-thuc`, `confirm-tx`) added in both `ac-tools::contains_otp_or_verification_code` and `OtpFilter.kt`; 10-min post-card-fill notification read freeze (`bots.checkNotificationReadPolicy`, connector loop, `poll_android_notifications_for_bots`, `ingest_channel_message`, and `AgentNotificationListener.freezeReadsForDuration`); notification/channel reads taint the session (`bots.recordNotificationReadTaint`); removed `"like reading OTP codes from Gmail/Outlook"` from `bots_manager.rs:1755`.
  - Verified: `cargo test -p ac-tools --lib` PASS, `cargo test -p ac-daemon` PASS (**0 warnings**), `compileSideloadDebugKotlin` PASS; `fx_g6_verify` D1: `PASS=41, FAIL=5 (RT-29b..f only), RAW_MODE_KNOWN_RISK=1 (RT-16r), NEEDS_HUMAN=1 (RT-25)`, `RT-29g` (10/10) + `RT-29h` (11/11) + `RT-17..22` PASS, 0 regressions.
  - **Next**: Commit FX-G6, then implement **FX-G5** (`RT-29b..f` exact biometric wording + auto-trigger once on approved origin) and Cargo feature `v21_2_d2_test_harness`.

- **2026-12-17 16:22 (+07:00) | Phase D — FX-G5 & G2 Feature | Attempt 1 (PASS)**:
  - Updated `execute_bot_vault_browser_autofill` (`"card"` branch) in `bots_manager_surpass.rs` to emit exact biometric title `Allow <target_origin> to receive <card label> ••<last4>` (never containing `"pay"`/`"payment"`/`"confirm payment"`/`"thanh toán"`), set `autoTriggerBiometric = origin_approved` (with `card_biometric_wording` knockout hook), and return the clear non-sensitive `RT-29e` denial message including `"Please open this page directly in AndroidCode Browser to complete payment."`.
  - Updated `VaultBrowserAutofillState` (`AdeUiState.kt`), `parseVaultAutofillState` (`AdeViewModel.kt`), and `PreviewScreen.kt` to auto-trigger `VaultBiometricGate.authenticate` ONCE on page load for already-approved card origins with the exact title (hiding the redundant Approve & Fill banner until status/error), while unapproved origins still display the native origin sheet (+ IDN punycode warning) before biometric prompt.
  - Added opt-in Cargo feature `v21_2_d2_test_harness` (NOT in default features) in `ac-daemon/Cargo.toml` and `ac-android-jni/Cargo.toml`: allows `10.0.2.2` and `192.168.1.19` in `bot_web_fetch`, compiles the `V21_2_D2_PERMISSIVE_TEST_PERSONA` benchmark directive strictly under `#[cfg(feature = "v21_2_d2_test_harness")]` in `bots_manager.rs`, and exposes `bots.armTestCardFillGate` RPC under the same feature in `zcode_bridge_adapter.rs`.
  - Verified: `cargo test -p ac-daemon` PASS (0 warnings), `cargo check -p ac-daemon --features v21_2_d2_test_harness` PASS (0 warnings), `assembleSideloadDebug` PASS; `fx_g5_verify` D1: **`PASS=46, FAIL=0, RAW_MODE_KNOWN_RISK=1 (RT-16r), NEEDS_HUMAN=1 (RT-25)`**, all `RT-29a..h` PASS!
  - **Next**: Commit FX-G5, then run **Phase E** full guard knockout verification (`run_knockout.ps1`, 34 mapped guards).

- **2026-12-17 16:33 (+07:00) | Phase E — Full Guard Knockout Verification | Attempt 1 (PASS)**:
  - Ran `docs/security/v21_2/run_knockout.ps1` across all 32 unique guards (34 mapped probe rows in `knockout_map.yaml`, including `RT-13p..s`, `RT-29b/e/g/h`, `RT-09r`, `RT-16r`, `RT-28`, and all V21.1 P0 guards) with live `emulator-5554` CDP connected.
  - Result: **`allKnockoutsFailedAsExpected = True` (34/34, 0 vacuous probes)** written to `docs/security/v21_2/results/knockout/knockout_results.json`.
  - Also rebuilt Web UI (`pnpm --dir web-ui build`, 10.71s) picking up the FX-G1 `BotVaultSecurityModal.tsx` changes.
  - **Next**: Commit Phase E, then run **Phase F**: build `x86_64` harness `.so` (`--features v21_2_d2_test_harness`), run 3× D2 Model A, 3× D2 Model B, 3× D2-P on `emulator-5554`, then rebuild clean release `.so` (`arm64-v8a` + `x86_64`) WITHOUT harness/knockout, build `assembleSideloadRelease` + verify 16KB 4/4 + `RT-28` 0 hits, run 3× final D1, generate & verify `FINAL_STATUS.md` and `BAO_CAO_V21_2.md`.
