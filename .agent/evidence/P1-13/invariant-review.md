# Invariant & Acceptance Review — P1-13 (Đợt 1 Full Checkpoint)

- **Date:** 2026-12-17
- **Status:** `NEEDS_DEVICE` (100% PASS on Vitest + Rust + NDK 16KB + Dual-Flavor Gradle + Play Compliance + Anti-Fake + `emulator-5554` live smoke & Chrome Tier 0; physical mid-range Android device timing pending per Anti-Fake Law #5)

## Invariant Checklist (I-1 .. I-11)

| # | Status | Evidence |
| --- | --- | --- |
| I-1 | PASS | `check-play-compliance.log`: `app-play-debug.apk` has 6 native libs, 0 `libproot*`/`libtalloc`, 0 `com.termux` perms/queries, `LOCAL_PACKS_ENABLED=false`, 0 violations. |
| I-2 | PASS | `com.termux` permissions & `<queries>` stay strictly in `android/app/src/sideload/AndroidManifest.xml`. |
| I-3 | PASS | `verify-16kb.log`: 4/4 ELF binaries (`arm64-v8a` & `x86_64`, `libandroidcode.so` + `libandroidcode_pty_helper.so`) PASS `p_align >= 0x4000`. |
| I-4 | PASS | `check-anti-fake.log` (107 files, 0 violations) + `EVIDENCE_SECRET_SCAN=CLEAN` across all `.agent/evidence/P1-13/` logs. |
| I-5 | PASS | `clippy-ac-tools.log` (`clippy::disallowed_methods` active) + `test-ac-agent-p1.log` (`remote_safe` gate PASS). |
| I-6 | PASS | `test-ac-backend.log` (`WsPath` & `LocalFs` traversal/symlink escape tests PASS). |
| I-7 | PASS | `test-ac-daemon.log` (`EsmMirror` SHA-256 tamper detection PASS) + `emulator-5554/live-browser-t0.log` (`corruptRedownloadDetected: true`). |
| I-8 | PASS | `HostKeyMismatch` error code & strict policy preserved (SSH transport scheduled for Đợt 2 `P2-01` after `HG-2`). |
| I-9 | PASS | All 18 crates compile & pass without breaking legacy `ExecutionBackend` callers (`test-ac-backend.log`, `test-ac-daemon.log`). |
| I-10 | PASS | `BackendKind::LocalKiri` remains `#[deprecated]`, `status() -> Unavailable`, never routed (`test-ac-backend.log`). |
| I-11 | PASS | `applicationId`, flavor names, `targetSdk`, and signing keys untouched pending `HG-0`. |

## Measured Emulator Acceptance (`emulator-5554`, Android 15 / API 35, x86_64, Chrome 124)

- **6 Fixtures (`tests/fixtures/t0/*`):** 15/15 Vitest PASS in `1.30s` (`react-tailwind-lucide`, `vue3-setup-pinia-router`, `react-router-zustand-recharts`, `preact-ts`, `static-site`, `nextjs-app` gracefully rejected with `suggestedTiers`).
- **APK Bundled Assets (`apk-preview-assets.log`):** Both `app-sideload-debug.apk` and `app-play-debug.apk` contain `assets/ui/preview-engine/esbuild.wasm` (13,978,850 B) and `assets/ui/preview-engine/tailwindcss-browser.js` (287,414 B).
- **Dual-Flavor Launch Smoke (`emulator-5554/acceptance-summary.log`):**
  - `REAL_CRASH_LINES(sideload)=0`
  - `REAL_CRASH_LINES(play)=0`
- **Live Chrome Tier 0 Acceptance (`emulator-5554/live-browser-t0.log`):**
  - `wasmStreamingOk = true`, `wasmArrayBufferFallbackOk = true`
  - `esbuildInitMs = 282 ms`, `coldBundleMs = 363 ms`, `coldFirstPaintMs = 1394 ms` (`<= 2000 ms`)
  - `warmOfflinePaintMs = 180 ms` (`<= 1000 ms`), `offlineCacheHits = 11 / 11`
  - `reactInstanceCount = 1` (cold & warm), `svgCount = 1`, `tailwindApplied = true`
  - `cspViolations = []`, `runtimeErrors = []`, `corruptRedownloadDetected = true`
  - Verdict: `P1_13_LIVE_VERDICT=PASS`

## Remaining Physical Device Requirement (Law 2.5)
- Run `scripts/spike/p1-13-device-acceptance.ps1 -DeviceSerial <MID_RANGE_PHONE_SERIAL>` on at least 1 physical mid-range Android phone to confirm `<= 2s` cold / `<= 1s` cached timing and promote `P1-13` from `NEEDS_DEVICE` to `DONE`.
