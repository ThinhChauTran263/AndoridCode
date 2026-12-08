---
description: "Executable task list for AndroidCode Phase 0 Spike and Phase 1 MVP"
---

# Tasks: AndroidCode Phase 0 & Phase 1 MVP — On-Device Mobile AI Coding Workspace

**Input**: Design documents from `/specs/001-androidcode-mvp/`
**Prerequisites**: `plan.md`, `spec.md`, `research.md`, `data-model.md`, `contracts/ipc-protocol.md`, `contracts/provider-and-backend.md`, `quickstart.md`, and `.specify/memory/constitution.md`

**Tests**: MANDATORY per Constitution Principle II (Zero Regression Ping-Pong & Root-Cause Fixes) and Principle III (Evidence Before Assertions). Write behavioral/contract tests FIRST, confirm they FAIL before implementation, and run the full regression suite after every change.

**Installed-Skills Mandate (Principle V)**: Before implementing tasks in a domain, load its matching installed skill:
- Rust core tasks → `rust-patterns`, `rust-testing`
- Kotlin/Android architecture tasks → `android-clean-architecture`, `kotlin-patterns`, `kotlin-coroutines-flows`, `kotlin-testing`
- UI/UX tasks → `mobile-design-android`, `ui-ux-pro-max`, `baseline-ui`, `make-interfaces-feel-better`
- Security/sandbox/secret tasks → `security-review`, `security-audit`, `security-and-hardening`
- Verification & debugging → `poteto-mode` (`principle-prove-it-works`, `principle-fix-root-causes`), `verification-before-completion`, `systematic-debugging`

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on incomplete tasks)
- **[Story]**: Maps to User Stories in `spec.md` (`[US1]`–`[US5]`)
- Exact file paths are included in every task description.

---

## Phase 1: Setup (Shared Infrastructure & Constitutional Guardrails)

**Purpose**: Initialize monorepo scaffolding, structural invariant enforcement, Protobuf single source of truth, dual-flavor Android Gradle project, and CI pipelines.

- [ ] T001 Create monorepo directory skeleton (`proto/`, `rust/crates/`, `android/`, `packs/`, `scripts/`, `.github/workflows/`) per `specs/001-androidcode-mvp/plan.md`
- [ ] T002 Implement structural invariant checker enforcing zero references to `RepoPhanTich/`, zero hardcoded secrets or `/data/data/com.termux`, zero `/proc/net/tcp` usage, zero raw `fork()` in `ac-pty`, and zero `.debug` `applicationIdSuffix` on `sideload` in `scripts/check-invariants.ps1`
- [ ] T003 [P] Implement 16 KB ELF `PT_LOAD` (`0x4000`) alignment verifier using NDK `llvm-readelf -lW` in `scripts/verify-16kb.ps1`
- [ ] T004 [P] Define canonical Protobuf IPC schema (`Hello`, `SubmissionOp`, `ServerEvent`, `ApprovalRequest`, `Checkpoint`, `PtyAttach`, `PackInstall`, `PreviewConsoleEvent`) in `proto/androidcode.proto`
- [ ] T005 Initialize Rust Cargo workspace (`resolver = "2"`, shared lints, release strip/LTO profile) listing all crates in `rust/Cargo.toml`
- [ ] T006 [P] Initialize Android Gradle project with `minSdk = 28`, fixed `applicationId = "dev.androidcode.app"` (explicitly no `.debug` suffix on `sideload`), dual product flavors `sideload` (`targetSdk = 28`) and `play` (`targetSdk = 35`), and Square `Wire` Protobuf codegen in `android/settings.gradle.kts`, `android/build.gradle.kts`, and `android/app/build.gradle.kts`
- [ ] T007 [P] Create Gradle convention plugin wrapping `cargo-ndk` (`arm64-v8a`, `x86_64`), 16 KB check invocation, and `THIRD-PARTY-NOTICES` aggregation in `android/build-logic/build.gradle.kts`
- [ ] T008 [P] Add GitHub Actions CI workflow running `scripts/check-invariants.ps1`, `cargo test --workspace`, `cargo-ndk` cross-compile with NDK r28+, `scripts/verify-16kb.ps1`, and Kotlin unit tests in `.github/workflows/ci-rust-android.yml`

---

## Phase 2: Foundational (Blocking Prerequisites — MUST Complete Before User Stories)

**Purpose**: Core protocol framing, SQLite WAL persistence, `ExecutionBackend` trait, `:core` Foreground Service process with thin JNI, `core.sock` IPC server/client, secret & CA cert bootstrapping, and localized resource setup.

**⚠️ CRITICAL**: No user story work can begin until Phase 2 passes `cargo test` and `scripts/check-invariants.ps1`.

- [ ] T009 [P] Write contract tests for Protobuf length-prefixed framing (`MAX_FRAME_BYTES = 16 MiB` limit rejection, `Hello`/`HelloAck` handshake, `SO_PEERCRED` UID enforcement) in `rust/crates/ac-protocol/tests/framing_tests.rs`
- [ ] T010 Implement `prost` codegen (`build.rs`) and length-prefixed frame codec with typed error enum in `rust/crates/ac-protocol/src/lib.rs`
- [ ] T011 [P] Write behavioral persistence and replay tests covering all 8 tables, foreign-key cascades, WAL concurrency, and `Subscribe(after_seq_id)` lossless replay in `rust/crates/ac-storage/tests/storage_tests.rs`
- [ ] T012 Implement SQLite WAL schema and idempotent migrations matching exact constraints from `data-model.md` (`workspaces` `backend_kind IN ('local_pack','external_termux','avf_linux','remote_ssh')`, `provider_profiles` `provider_kind IN ('zcode','openai','anthropic','gemini','custom_openai','graphrag')` & `auth_mode IN ('api_key','oauth_pkce','custom_header')`, `agent_sessions` `state` enum, `session_events` monotonic `seq_id` index, `approval_requests`, `turn_checkpoints`, `runtime_packs` `signature_verified IN (0,1)`, `terminal_tabs`) in `rust/crates/ac-storage/src/migrations.rs` and `rust/crates/ac-storage/src/repo.rs`
- [ ] T013 [P] Define typed `AppConfig`, `AndroidRuntimePaths` (no hardcoded paths), and `ExecutionBackend` trait (`LocalPack | ExternalTermux | AvfLinux | RemoteSsh`) per `contracts/provider-and-backend.md` in `rust/crates/ac-backend/src/lib.rs`
- [ ] T014 Implement in-memory `SecretStore` (`secrecy`/`zeroize`) and `TlsCertBundle` (`webpki-roots` merged with pushed DER CA certs) in `rust/crates/ac-daemon/src/security.rs`
- [ ] T015 Implement `UnixListener` server (`0700` dir, `0600` socket, `SO_PEERCRED` check, `Subscribe` replay, `SCM_RIGHTS` channel) and standalone host binary entrypoint `androidcode-cored` in `rust/crates/ac-daemon/src/server.rs` and `rust/crates/ac-daemon/src/main.rs`
- [ ] T016 Implement thin JNI lifecycle bridge (`nativeStartCore`, `nativeStopCore`, `nativePushCaCertsDer`, `nativePutSecret`, `nativeDeleteSecret`, `nativeNotifySystemState`) zeroing Kotlin secret byte buffers immediately after ingestion in `rust/crates/ac-android-jni/src/lib.rs`
- [ ] T017 Implement `CoreForegroundService` declared with `android:process=":core"` and `android:extractNativeLibs="true"`, exporting `KeyStore("AndroidCAStore")` certs and Android Keystore secrets to `CoreNativeBridge`, plus WakeLock idle release (15 min) in `android/app/src/main/AndroidManifest.xml` and `android/app/src/main/java/dev/androidcode/app/core/CoreForegroundService.kt`
- [ ] T018 [P] Implement `:ui` `LocalSocket` Protobuf client (`LocalSocketAddress.Namespace.FILESYSTEM`) with auto-reconnect, `after_seq_id` cursor replay, and `getAncillaryFileDescriptors()` support in `android/app/src/main/java/dev/androidcode/app/ipc/CoreIpcClient.kt`
- [ ] T019 [P] Initialize bilingual base string resources (English + Vietnamese) and application theme foundation in `android/app/src/main/res/values/strings.xml` and `android/app/src/main/res/values-vi/strings.xml`

**Checkpoint**: Foundation ready — `androidcode-cored` runs on PC, `:ui` ↔ `:core` Protobuf ping-pong passes on Android, and `scripts/check-invariants.ps1` is green.

---

## Phase 3: User Story 1 — Isolated Background Runtime & Interactive Mobile Terminal (Priority: P1) 🎯 Phase 0 Spike & Core Runtime

**Goal**: Deliver verified curated runtime packs (`base`, `node`, `python`), zero-fork-deadlock `posix_spawn` PTY execution, `SCM_RIGHTS` zero-copy `TerminalView`, crash-isolated `:core` survival, and forced-kill (`SIGKILL`) diagnostics.

**Independent Test**: Install `pack-base` + `pack-node`, start a Vite dev server in Terminal, force-kill `:ui` (`adb shell am kill`), reopen the app, verify server stays alive and Terminal reattaches within 2 seconds; run 500,000-line burst and 200 spawn/kill cycles with zero deadlocks.

### Tests for User Story 1 (Write FIRST — Confirm FAIL Before Implementation)

- [ ] T020 [P] [US1] Write behavioral PTY soak test (200 consecutive spawn/terminate cycles verifying zero deadlocks and zero zombie processes, plus `SIGKILL` exit 137 detection) in `rust/crates/ac-pty/tests/pty_soak_tests.rs`
- [ ] T021 [P] [US1] Write `SCM_RIGHTS` FD passing and 512 KB ring-buffer tee replay test in `rust/crates/ac-pty/tests/scm_rights_tests.rs`
- [ ] T022 [P] [US1] Write cryptographic Runtime Pack installer tests verifying Ed25519 signature pass, tampered-pack rejection + temp cleanup, and interrupted download atomic rollback in `rust/crates/ac-backend/tests/pack_installer_tests.rs`

### Implementation for User Story 1

- [ ] T023 [P] [US1] Implement zero-allocation standalone helper executable (`setsid`, `ioctl(TIOCSCTTY)`, `dup2`, `chdir`, `execve`) compiled as `libandroidcode_pty_helper.so` (16 KB aligned) in `rust/crates/ac-pty-helper/src/main.rs`
- [ ] T024 [US1] Implement `PtyManager` using `posix_openpt` + `grantpt` + `unlockpt` + `ptsname_r` + `posix_spawn(libandroidcode_pty_helper.so)`, `socketpair` tee ring-buffer, `ioctl(TIOCSWINSZ)`, process-group signaling (`kill(-pgid)`), and `WTERMSIG == SIGKILL` phantom-kill classifier in `rust/crates/ac-pty/src/lib.rs`
- [ ] T025 [US1] Implement `LocalPackBackend` (allowlisted child env injecting `PREFIX`, `HOME`, `PATH`, `TMPDIR`, `SSL_CERT_FILE`, `NODE_EXTRA_CA_CERTS`, `GIT_SSL_CAINFO`, `LD_PRELOAD=$PREFIX/lib/libtermux-exec-ld-preload.so`, `ESBUILD_BINARY_PATH=$PREFIX/bin/esbuild`) and Ed25519 + SHA-256 atomic `.tar.zst` pack installer in `rust/crates/ac-backend/src/local_pack.rs` and `rust/crates/ac-backend/src/pack_installer.rs`
- [ ] T026 [P] [US1] Create custom-prefix `termux-packages` overlay (`TERMUX_APP__PACKAGE_NAME="dev.androidcode.app"`), curated pack manifests (`pack-base`, `pack-node`, `pack-python`), Ed25519 signing script, and GitHub Actions workflow in `packs/termux-packages-overlay/`, `packs/scripts/build-packs.sh`, and `.github/workflows/build-runtime-packs.yml`
- [ ] T027 [P] [US1] Integrate Apache-2.0 Termux `terminal-view` and patch `TerminalSession` cleanly to adopt an externally supplied `FileDescriptor` from `SCM_RIGHTS` (with full Apache-2.0 modification notices) in `android/terminal-emulator-ext/src/main/java/dev/androidcode/terminal/ExternalFdTerminalSession.kt`
- [ ] T028 [US1] Build Compose multi-tab Terminal screen (60fps `TerminalView`, Vietnamese IME compatibility, Extra Keys bar `ESC/CTRL/ALT/TAB/Arrows/PGUP/PGDN`, phantom-kill diagnostic banner, and Runtime Pack Installer sheet) using `mobile-design-android` skill in `android/app/src/main/java/dev/androidcode/app/ui/terminal/TerminalScreen.kt` and `android/app/src/sideload/java/dev/androidcode/app/packs/PackSetupSheet.kt`
- [ ] T029 [US1] Execute **Phase 0 Hard Exit Gate** on emulator/physical Android device (`verify-16kb.ps1`, 500k-line burst, 200 spawn/kill soak, `:ui` kill survival, `npm create vite` + `npm run dev` with `libtermux-exec`) and record command evidence per `specs/001-androidcode-mvp/quickstart.md`

**Checkpoint**: Phase 0 Hard Exit Gate passed with recorded evidence — User Story 1 is independently functional and verified.

---

## Phase 4: User Story 2 — Conversational AI Coding Agent with ZCode Provider, Explicit Approval & 1-Tap Rollback (Priority: P1) 🎯 Phase 1 Core MVP

**Goal**: Deliver the complete `SQ`/`EQ` AI agent loop backed by the exact 1:1 ZCode API provider (plus OpenAI/Anthropic/Gemini and GraphRAG-AI auth slot), explicit `ApprovalPolicy` bottom sheet, targeted `apply_patch` edits, shadow Git 1-tap rollback, and lossless reconnect.

**Independent Test**: On PC (`androidcode-cored`) and physical Android device, configure ZCode API credentials, prompt the agent to create/edit a multi-file Node.js or Python project, approve/deny a shell command via the Approval Sheet, verify inline diff accuracy, and tap Undo Checkpoint to restore files 100%.

### Tests for User Story 2 (Write FIRST — Confirm FAIL Before Implementation)

- [ ] T030 [P] [US2] Write ZCode provider 1:1 behavioral parity test suite using golden request/header/SSE/tool-call/error fixtures derived from extracted ZCode source (copied into test fixtures, zero reference to `RepoPhanTich/`) in `rust/crates/ac-ported-zcode/tests/parity_tests.rs`
- [ ] T031 [P] [US2] Write sandbox security tests proving rejection of path traversal, symlink escape to `$FILES/db` and `$FILES/run`, secret leakage in child process env/logs, runaway process-group timeout termination, and `ApprovalPolicy` gating (`AllowOnce`, `AllowSession`, `Deny`) in `rust/crates/ac-sandbox/tests/security_tests.rs`
- [ ] T032 [P] [US2] Write shadow Git checkpoint and 1-tap rollback tests covering both initialized Git repos (verifying user `.git` history is untouched) and non-Git workspaces in `rust/crates/ac-tools/tests/checkpoint_tests.rs`
- [ ] T033 [P] [US2] Write `SessionActor` `SQ`/`EQ` end-to-end tests against a local mock SSE provider covering streaming deltas, tool execution, cancellation within 2 seconds, and network-drop recovery/replay in `rust/crates/ac-agent/tests/agent_loop_tests.rs`

### Implementation for User Story 2

- [ ] T034 [US2] Extract and port the ZCode API provider 1:1 from `RepoPhanTich/` into an isolated crate with `PROVENANCE.md` and Apache-2.0 notice (zero custom behavioral rewrites; blocked until user drops ZCode source into `RepoPhanTich/`) in `rust/crates/ac-ported-zcode/src/lib.rs` and `rust/crates/ac-ported-zcode/PROVENANCE.md`
- [ ] T035 [US2] Implement unified `LlmProvider` trait, `AuthStrategy` (`ApiKey`, `OAuthPkce` slot for future `ac-ported-graphrag/`, `CustomHeader`), shared `reqwest` (`rustls` + `ring` + `webpki-roots` + `AndroidCAStore`), ZCode wrapper, and OpenAI/Anthropic/Gemini SSE adapters in `rust/crates/ac-providers/src/lib.rs`
- [ ] T036 [US2] Implement `ToolOrchestrator`, `ApprovalPolicy` (read-only auto-approve; shell & out-of-workspace ask), canonical path jail, allowlist env scrubber, secret redactor, and `setpgid`/`setrlimit` timeout enforcer (using `security-review` skill) in `rust/crates/ac-sandbox/src/lib.rs`
- [ ] T037 [US2] Implement core built-in tools (`read_file` with line ranges/hashes, `write_file`, `apply_patch` unified/fuzzy patcher, `glob`/`grep` via `ignore` + `grep-searcher`, `shell_exec`) and isolated shadow Git checkpoint manager in `rust/crates/ac-tools/src/lib.rs` and `rust/crates/ac-tools/src/checkpoint.rs`
- [ ] T038 [US2] Implement `SessionActor` (`SQ`/`EQ` state machine, persistent SQLite event emission with `seq_id`, `CancellationToken` propagating to SSE + `kill(-pgid)`, network-drop pause/retry, token accounting) in `rust/crates/ac-agent/src/lib.rs`
- [ ] T039 [US2] Wire `ac-agent`, `ac-providers`, `ac-sandbox`, and `ac-tools` into `ac-daemon` `core.sock` handlers in `rust/crates/ac-daemon/src/handlers.rs`
- [ ] T040 [US2] Build Compose Agent Chat UI (streaming Markdown, collapsible tool cards, inline Diff summary with 1-tap Undo Checkpoint button, Approval Bottom Sheet with `Allow Once / Allow Session / Deny`, Stop button, and Provider/Keystore Settings screen) using `mobile-design-android` and `ui-ux-pro-max` skills in `android/app/src/main/java/dev/androidcode/app/ui/chat/ChatScreen.kt`, `android/app/src/main/java/dev/androidcode/app/ui/chat/ApprovalSheet.kt`, and `android/app/src/main/java/dev/androidcode/app/ui/settings/ProviderSettingsScreen.kt`

**Checkpoint**: User Stories 1 and 2 work end-to-end; PC Rust suite and ZCode parity tests pass 100%.

---

## Phase 5: User Story 3 — Mobile Code Editor, Git Workflow & Project Import/Export (Priority: P2)

**Goal**: Provide comfortable mobile code browsing/editing with Sora Editor + programming symbol bar, reliable Git status/diff/commit via userland `git` CLI, and safe SAF import/export between shared storage and `$HOME/projects/`.

**Independent Test**: Import a project folder from shared storage via SAF, open a `.ts` and `.py` file in Sora Editor, edit using the symbol toolbar, inspect Git status/diff, commit locally, and export back to shared storage.

### Tests for User Story 3 (Write FIRST — Confirm FAIL Before Implementation)

- [ ] T041 [P] [US3] Write behavioral tests for `git` CLI wrapper (`git status --porcelain=v2 -z`, `git diff`, `git commit`, non-Git repo graceful handling) in `rust/crates/ac-tools/tests/git_cli_tests.rs`
- [ ] T042 [P] [US3] Write unit tests for SAF workspace import/export path sanitization and private-storage isolation in `android/app/src/test/java/dev/androidcode/app/storage/SafProjectTransferTest.kt`

### Implementation for User Story 3

- [ ] T043 [P] [US3] Implement `git_status`, `git_diff`, `git_log`, and `git_commit` wrappers executing userland `git` through `ExecutionBackend` in `rust/crates/ac-tools/src/git.rs`
- [ ] T044 [US3] Integrate Sora Editor (`io.github.rosemoe:editor` + `language-textmate` + R8 `-keep` rules for LGPL-2.1 compliance), file tree drawer, Git status/diff sheet, and fixed soft-keyboard programming toolbar (`Tab`, `{ }`, `( )`, `[ ]`, `/`, `|`, `=`, cursor arrows) in `android/app/src/main/java/dev/androidcode/app/ui/editor/CodeEditorScreen.kt` and `android/app/proguard-rules.pro`
- [ ] T045 [US3] Implement SAF `ACTION_OPEN_DOCUMENT_TREE` import/export manager copying files cleanly into/out of `${filesDir}/home/projects/` in `android/app/src/main/java/dev/androidcode/app/storage/SafProjectTransfer.kt`

**Checkpoint**: User Story 3 independently passes file editing, Git workflow, and SAF transfer verification.

---

## Phase 6: User Story 4 — Live Local Web Preview with Runtime Error Feedback to Agent (Priority: P2)

**Goal**: Automatically detect listening dev server ports (SELinux-safe), render in a hardened loopback WebView, capture JS console and HTTP errors, and expose `preview_console_logs` and `preview_screenshot` tools to the Agent.

**Independent Test**: Run a Vite app in workspace, confirm automatic port detection and in-app WebView load, inject an uncaught JS error, verify capture in the console drawer, and trigger the agent to read the error and repair the app.

### Tests for User Story 4 (Write FIRST — Confirm FAIL Before Implementation)

- [ ] T046 [P] [US4] Write behavioral tests for 3-layer SELinux-safe dev server port detection (PTY log regex for Vite/Express/Uvicorn/Flask + active `127.0.0.1` TCP probe < 5 ms, verifying zero `/proc/net/tcp` access) in `rust/crates/ac-pty/tests/port_detector_tests.rs`
- [ ] T047 [P] [US4] Write agent tool tests for `preview_console_logs` ring-buffer retrieval and `preview_screenshot` round-trip request/reply in `rust/crates/ac-tools/tests/preview_tools_tests.rs`

### Implementation for User Story 4

- [ ] T048 [P] [US4] Implement SELinux-safe PTY log parser + fast `127.0.0.1` TCP connect probe emitting `DevServerPortsUpdated` in `rust/crates/ac-pty/src/port_detector.rs`
- [ ] T049 [P] [US4] Implement `preview_console_logs` and `preview_screenshot` agent tools wired to `:core` preview buffer in `rust/crates/ac-tools/src/preview.rs`
- [ ] T050 [US4] Configure `network_security_config.xml` (cleartext restricted exclusively to `127.0.0.1` and `localhost`) and build hardened WebView Preview screen (`allowFileAccess = false`, `allowUniversalAccessFromFileURLs = false`, `WebChromeClient.onConsoleMessage`, `onReceivedHttpError`, bitmap screenshot capture scaled to 720px, external Chrome handoff, and *"Send error to Agent"* button) in `android/app/src/main/res/xml/network_security_config.xml` and `android/app/src/main/java/dev/androidcode/app/ui/preview/WebPreviewScreen.kt`

**Checkpoint**: User Story 4 closes the full Edit → Run → Preview → Console Error → Agent Auto-Fix loop on-device.

---

## Phase 7: User Story 5 — Bilingual Interface, Guided Onboarding & Thermal/RAM Safeguards (Priority: P3)

**Goal**: Deliver complete Vietnamese/English localization, low-friction 60-second onboarding tailored to Android version and OEM (`Build.MANUFACTURER`), and active thermal/memory throttling for 6–8 GB devices.

**Independent Test**: Toggle app language between Vietnamese and English verifying zero missing keys; run onboarding on Android 13+ vs Android 12 verifying deep-link/ADB steps without blocking sample workspace exploration; simulate thermal status Moderate/Severe and verify concurrency reduction.

### Tests for User Story 5 (Write FIRST — Confirm FAIL Before Implementation)

- [ ] T051 [P] [US5] Write automated string resource parity test verifying 100% key match between `values/strings.xml` and `values-vi/strings.xml` and zero hardcoded UI text in Compose screens in `android/app/src/test/java/dev/androidcode/app/i18n/LocalizationParityTest.kt`
- [ ] T052 [P] [US5] Write unit tests for thermal and low-memory throttling policy (`NODE_OPTIONS`, `UV_THREADPOOL_SIZE`, `MAKEFLAGS=-j2`, grep thread cap) in `rust/crates/ac-daemon/tests/resource_guard_tests.rs`

### Implementation for User Story 5

- [ ] T053 [P] [US5] Complete all Vietnamese and English string translations and in-app language switcher (`AppCompatDelegate.setApplicationLocales`) in `android/app/src/main/res/values/strings.xml`, `android/app/src/main/res/values-vi/strings.xml`, and `android/app/src/main/java/dev/androidcode/app/ui/settings/LanguageSettings.kt`
- [ ] T054 [US5] Implement 60-second non-blocking Onboarding flow with sample workspace, background pack download trigger, Android 13+ `ACTION_APPLICATION_DEVELOPMENT_SETTINGS` deep-link, Android 12 ADB fallback, and OEM battery guidance (`Xiaomi`, `Samsung`, `Oppo`, `Vivo`) in `android/app/src/sideload/java/dev/androidcode/app/onboarding/OnboardingScreen.kt`
- [ ] T055 [US5] Wire `PowerManager.addThermalStatusListener` (API 29+) and `ActivityManager.MemoryInfo` from `CoreForegroundService` into `ac-daemon` resource guard (enforcing < 600 MB degraded mode and `NODE_OPTIONS=--max-old-space-size=512`) in `android/app/src/main/java/dev/androidcode/app/core/SystemHealthMonitor.kt` and `rust/crates/ac-daemon/src/resource_guard.rs`

**Checkpoint**: All 5 user stories are independently functional and verified.

---

## Phase 8: Polish, Security Audit & Phase 1 Hard Exit Gate

**Purpose**: Cross-cutting security audit, UI polish, license notice generation, and end-to-end physical device proof.

- [ ] T056 [P] Generate and verify complete `THIRD-PARTY-NOTICES` (covering Apache-2.0, MIT, LGPL-2.1 `sora-editor`, `termux` Apache-2.0 libs, ZCode attribution, and published build-source references for GPL binaries in packs) and expose in-app Open Source Licenses screen in `THIRD-PARTY-NOTICES` and `android/app/src/main/java/dev/androidcode/app/ui/settings/LicensesScreen.kt`
- [ ] T057 [P] Run full security review pass using `security-review` and `security-audit` skills checking secret redaction in logcat/SQLite, `SO_PEERCRED` enforcement, WebView isolation, Ed25519 pack verification, and `RepoPhanTich/` isolation
- [ ] T058 [P] Run UI polish pass using `baseline-ui` and `make-interfaces-feel-better` skills across Compact (phone 6-inch) and Expanded (tablet/DeX `WindowSizeClass`) layouts in `android/app/src/main/java/dev/androidcode/app/ui/MainNavigation.kt`
- [ ] T059 Execute full `scripts/check-invariants.ps1`, full `cargo test --workspace`, Kotlin tests, and **Phase 1 Hard Exit Gate** on physical Android device per `specs/001-androidcode-mvp/quickstart.md` (recording exact `dumpsys meminfo`, test outputs, and end-to-end Vite + FastAPI + Rollback proof)

---

## Dependencies & Execution Order

### Phase Dependencies
- **Phase 1 (Setup)**: Starts immediately.
- **Phase 2 (Foundational)**: Depends on Phase 1; **BLOCKS** all user stories (`US1`–`US5`).
- **Phase 3 (`US1` — Phase 0 Spike & Runtime)**: Starts after Phase 2; must pass **Phase 0 Hard Exit Gate (`T029`)** before proceeding to Phase 1 device milestones.
- **Phase 4 (`US2` — AI Agent + ZCode Provider)**: Rust core tasks (`T030`–`T039`) can run in parallel on PC immediately after Phase 2 (with `T034` gated on user dropping ZCode source into `RepoPhanTich/`); end-to-end Android verification joins after `US1`.
- **Phase 5 (`US3` — Editor/Git/SAF)** & **Phase 6 (`US4` — Live Preview/Console Bridge)**: Depend on Phase 2 (and integrate with `US1`/`US2`); can execute in parallel.
- **Phase 7 (`US5` — i18n/Onboarding/Thermal)**: Depends on Phase 2 and final UI screens from `US1`–`US4`.
- **Phase 8 (Polish & Phase 1 Hard Exit Gate)**: Depends on `US1`–`US5` completion.

### Parallel Opportunities
- Setup: `T003`, `T004`, `T006`, `T007`, `T008` run in parallel after `T001`.
- Foundational: `T009`, `T011`, `T013`, `T018`, `T019` run in parallel.
- Within every User Story: all `[P]` test tasks run in parallel BEFORE implementation; Rust crate work and Android UI work run in parallel once `proto/androidcode.proto` is locked.

## Implementation Strategy

### Incremental Delivery & MVP First
1. **Milestone 0 (Phase 0 Spike)**: Complete Phase 1 + Phase 2 + Phase 3 (`US1`) → Pass **Phase 0 Hard Exit Gate (`T029`)** on real Android hardware.
2. **Milestone 1 (Core Agent MVP)**: Complete Phase 4 (`US2`) with exact ZCode 1:1 provider port → Verify end-to-end on PC (`androidcode-cored`) and Android.
3. **Milestone 2 (Complete Mobile IDE MVP)**: Add Phase 5 (`US3`), Phase 6 (`US4`), Phase 7 (`US5`), and Phase 8 → Pass **Phase 1 Hard Exit Gate (`T059`)**.
4. **Future Milestones (Phase 2 & 3 per Master Plan)**: MCP (`rmcp`), `SKILL.md`, Auto-Compaction, LSP Multiplexer, `ac-ported-graphrag/`, `AvfLinuxBackend` + `kiri`, and `RemoteSshBackend` + `kiri` (`play` flavor) will each follow their own `/speckit-specify` → `/speckit-plan` → `/speckit-tasks` cycle.
