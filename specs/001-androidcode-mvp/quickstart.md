# Quickstart & Hard Exit Gate Validation Guide: AndroidCode MVP

**Feature**: `001-androidcode-mvp` | **Constitutional Basis**: Principle III (Evidence Before Assertions)

This guide lists the exact, runnable verification steps required to prove each milestone works before advancing phases.

---

## 1. Prerequisites on Development PC (Windows / Linux)

1. **Git & Rust**:
   - `git --version`
   - `rustc --version` (>= 1.89) and `rustup target add aarch64-linux-android x86_64-linux-android`
   - `cargo install cargo-ndk`
2. **Android Build & Test Toolchain** *(Android Studio GUI is optional — Android Command-line Tools + SDK + NDK r28+ are sufficient)*:
   - JDK 21 (`java -version`)
   - Android SDK `platform-tools` (`adb`), `platforms;android-35`, `build-tools;35.0.0`, **`ndk;28.x`**
   - Environment variables: `ANDROID_HOME`, `ANDROID_NDK_HOME`, `JAVA_HOME`
   - Physical Android 13–15 `arm64-v8a` device with USB/Wireless Debugging (preferred for real hardware tests), OR Android Emulator (`system-images;android-35;google_apis;x86_64` / 16 KB page image) if no physical phone is attached.
3. **Extraction Staging**:
   - Place extracted ZCode API provider repo into `D:\VibeCodeProject\AndroidCode\RepoPhanTich\` before executing Phase 1 Provider porting tasks.

---

## 2. Structural Invariant Gate (Run on Every Change)

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check-invariants.ps1
```

Expected passing output:
- `0` project references to `RepoPhanTich/` outside `.gitignore` and governance docs.
- `0` occurrences of `/proc/net/tcp`, raw `fork()` inside `ac-pty`, or `.debug` `applicationIdSuffix` on `sideload`.
- `0` hardcoded API keys or literal `/data/data/com.termux` paths.
- `100%` of compiled `.so` binaries pass `llvm-readelf -lW` `LOAD` alignment `0x4000` (16 KB).

---

## 3. Layer 1 Validation — PC Rust Core & Parity Tests (No Emulator Needed)

```powershell
cargo test --manifest-path rust\Cargo.toml --workspace
```

Must verify:
- Protobuf framing + `SO_PEERCRED` peer check + event replay from SQLite WAL (`ac-protocol`, `ac-storage`).
- ZCode provider 1:1 golden fixture parity (`ac-ported-zcode`).
- Sandbox path traversal / symlink escape rejection + env secret scrubbing + `ApprovalPolicy` enforcement (`ac-sandbox`).
- 1-tap shadow Git checkpoint creation and lossless multi-file rollback on both Git and non-Git workspaces (`ac-storage` / `ac-tools`).
- Agent `SQ`/`EQ` streaming, cancellation within 2s, and error recovery against mock SSE server (`ac-agent`).

---

## 4. Phase 0 Hard Exit Gate — Physical Device / Emulator Verification

1. Build native libraries and sideload APK:
   ```powershell
   cargo ndk -t arm64-v8a -t x86_64 -o android\app\src\main\jniLibs build --release --manifest-path rust\Cargo.toml -p ac-android-jni -p ac-pty-helper
   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-16kb.ps1
   .\android\gradlew.bat :app:assembleSideloadDebug
   adb install -r android\app\build\outputs\apk\sideload\debug\app-sideload-debug.apk
   ```
2. **Gate 0.1 (16 KB Alignment)**: `verify-16kb.ps1` reports `PASS (0x4000)` for `libandroidcode.so`, `libandroidcode_pty_helper.so`, and pack ELF binaries.
3. **Gate 0.2 (Terminal Stress & Spawn Safety)**: Run `yes | head -n 500000` inside `TerminalView` (smooth scrolling, zero crash) and run the 200-iteration `spawn`/`kill` soak test (0 deadlocks, 0 zombies).
4. **Gate 0.3 (Crash Isolation)**: Start Vite dev server (`npm run dev`), run `adb shell am kill dev.androidcode.app` (or kill `:ui` PID), reopen app → Vite remains reachable on `127.0.0.1:5173` and `TerminalView` reattaches within 2s.
5. **Gate 0.4 (`libtermux-exec` + WebView Loop)**: `npm create vite` + `npm run dev` executes cleanly without `/usr/bin/env` errors, port is detected via log + TCP probe, WebView renders the app and forwards an injected `console.error` to `:core`.

---

## 5. Phase 1 Hard Exit Gate — Full End-to-End Mobile MVP

1. Fresh install on physical Android 13–15 device (no PC attached after install).
2. Complete onboarding, configure ZCode API provider key, and install `pack-base`, `pack-node`, `pack-python` (confirm Ed25519 signature verification passes and a tampered test pack is rejected).
3. Prompt the agent to scaffold a Vite React/TS app and a FastAPI service; approve shell commands via Approval Sheet; inject a console error and verify the agent reads `preview_console_logs` and repairs it.
4. Trigger 1-tap Turn Rollback and confirm exact file restoration.
5. Toggle Airplane mode mid-stream and background the app for 5 minutes; confirm zero data loss and clean recovery.
6. Switch app language between Vietnamese and English; confirm zero missing or hardcoded strings.
7. Measure total memory via `adb shell dumpsys meminfo` across `:ui`, `:core`, WebView, and child processes: confirm `< 1.0 GB` on 8 GB device.
