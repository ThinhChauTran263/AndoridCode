# Implementation Plan: AndroidCode Phase 0 & Phase 1 MVP — On-Device Mobile AI Coding Workspace

**Branch**: `001-androidcode-mvp` | **Date**: 2026-12-08 | **Spec**: [spec.md](file:///D:/VibeCodeProject/AndroidCode/specs/001-androidcode-mvp/spec.md)

**Input**: Feature specification from `/specs/001-androidcode-mvp/spec.md`

## Summary

Deliver Phase 0 (Technical De-Risking Spike) and Phase 1 (MVP On-Device Mobile AI Coding IDE) for AndroidCode using a crash-isolated three-zone architecture: Kotlin + Jetpack Compose (`:ui`), a dedicated Android Foreground Service (`android:process=":core"`) hosting a native Rust engine (`libandroidcode.so`), and a zero-allocation `posix_spawn` helper (`libandroidcode_pty_helper.so`) launching curated local Termux runtime packs (`base`, `node`, `python` with `libtermux-exec`). Communication runs over a private filesystem Unix domain socket (`core.sock`) using length-prefixed Protobuf (`prost` + Square `Wire`) with `SCM_RIGHTS` FD passing for zero-copy terminal rendering. The agent core uses a `codex-rs`-inspired Submission/Event Queue (`SQ`/`EQ`) persisted in SQLite WAL with shadow Git checkpoints for 1-tap rollback, integrating the exact ZCode API provider ported from `RepoPhanTich/` into an isolated crate while keeping a clean slot for GraphRAG-AI and future `AvfLinuxBackend`/`RemoteSshBackend` + `kiri` execution backends.

## Technical Context

**Language/Version**: Kotlin 2.1+ (JVM 21 / Android Gradle Plugin 8.7+) for `:ui` and `:core` service host; Rust 1.89+ (workspace edition 2021/2024, compiled with NDK r28+ for `aarch64-linux-android` & `x86_64-linux-android`, plus host PC target for `androidcode-cored`).

**Primary Dependencies**:
- **Android UI & OS**: Jetpack Compose (Material 3), `io.github.rosemoe:editor` + `language-textmate` (Sora Editor, LGPL-2.1), `termux-app` Apache-2.0 `terminal-view` + patched `terminal-emulator` module, Square `Wire` (Protobuf Kotlin), AndroidX Security/Keystore, Android WebView.
- **Rust Core**: `tokio`, `prost`, `rusqlite` (bundled SQLite WAL), `reqwest` (`rustls-tls-webpki-roots` + `ring`, no OpenSSL / no `aws-lc-rs`), `eventsource-stream`, `ignore`, `grep-searcher`, `grep-regex`, `sendfd`, `nix` / `libc`, `ed25519-dalek`, `sha2`, `secrecy` / `zeroize`, `jni` (thin `:core` lifecycle entrypoint only).
- **Userland Runtime Packs**: Custom-prefix `termux-packages` fork built via GitHub Actions Docker (`dev.androidcode.app`), providing `pack-base` (`bash`, `coreutils`, `git`, `openssh`, `curl`, `ca-certificates`, `termux-exec`), `pack-node` (`nodejs-lts`, `npm`, `pnpm`, `esbuild` `android-arm64`), and `pack-python` (`python`, `pip`, `pytest`, `ruff`).

**Storage**: Local SQLite database in WAL mode (`${filesDir}/db/androidcode.db`) for workspaces, sessions, sequenced events, approval audit records, checkpoint metadata, provider profiles (metadata only), and pack state; Android Keystore (`AES-256-GCM`) for secrets; isolated shadow Git object store (`${filesDir}/home/.androidcode/checkpoints/`) for 1-tap rollback snapshots; private app storage (`${filesDir}/home/projects/`) for executable workspaces.

**Testing**:
- **PC Rust Fast Suite**: `cargo test --workspace` (unit, behavioral, security/sandbox escape, ZCode parity fixtures, mock SSE streaming, SQLite recovery tests).
- **Structural Invariant Suite**: `scripts/check-invariants.ps1` (RepoPhanTich isolation, zero hardcoding checks, forbidden API checks, 16 KB ELF alignment verification via `llvm-readelf`).
- **Android Suite**: JUnit 5 / Kotlin unit tests, Wire/prost schema compatibility tests, Android Instrumentation tests on API 35 16 KB emulator (`x86_64`) and physical `arm64-v8a` Android 13–15 device.

**Target Platform**: Android 9.0+ (`minSdk = 28`, required for Bionic `<spawn.h>` `posix_spawn`), dual Gradle flavors prepared in Phase 0 (`sideload` with `targetSdk = 28` prioritized in Phase 1; `play` with `targetSdk = 35` scaffolded for Phase 3), ABI targets `arm64-v8a` (primary physical) and `x86_64` (emulator); plus Linux/Windows/macOS host PC build of `androidcode-cored` for fast testing and future remote daemon use.

**Project Type**: Multi-process Android mobile IDE application backed by a native Rust daemon library and curated Linux userland runtime packs.

**Performance Goals**:
- UI-to-Core reconnection and event replay within 2 seconds after UI process restart.
- Terminal rendering smooth at 60 fps under 500,000-line output bursts via `SCM_RIGHTS` direct FD streaming.
- Zero deadlocks across 200 consecutive shell spawn/terminate cycles.
- Dev server loopback TCP probe completes in under 5 ms.
- Cancellation of active SSE stream and child process group completes within 2 seconds.

**Constraints**:
- Fixed `applicationId = dev.androidcode.app` with NO `.debug` suffix on `sideload` flavor.
- 16 KB ELF `PT_LOAD` alignment (`0x4000`) on 100% of `.so` and userland binaries.
- Concurrent RAM budget under 1.0 GB on 8 GB devices (< 600 MB in memory-saving / thermal degraded mode).
- No `/proc/net/tcp` reads (SELinux blocked on Android 10–16); no raw `fork()` inside `:core` ART JVM + Tokio process.
- Zero direct links or builds against `RepoPhanTich/`; exact 1:1 port of ZCode API provider into `rust/crates/ac-ported-zcode/`.
- Bilingual Vietnamese (`values-vi`) and English (`values`) externalized strings; Apache-2.0 Open Source license hygiene.

**Scale/Scope**: Single-developer mobile IDE workspace handling multi-file Web/Node.js and pure Python projects in Phase 1 (4 mobile UI views: Agent, Code, Terminal, Preview + Settings/Onboarding; 13 Rust crates including `ac-ported-zcode`; 3 curated runtime packs).

## Constitution Check

*GATE: Evaluated before Phase 0 research and re-verified after Phase 1 design.*

| Principle | Gate Status | Compliance Mechanism |
| --- | --- | --- |
| **I. Zero Hardcoding & Typed Configuration** | PASS | All paths resolve from `AndroidRuntimePaths` (`filesDir`/`cacheDir`/`nativeLibraryDir`); all providers/models/timeouts load from typed `AppConfig` & `ProviderProfile`; all UI copy lives in `values/strings.xml` + `values-vi/strings.xml`. |
| **II. Zero Regression Ping-Pong & Root-Cause Fixes** | PASS | Behavioral test suite covers every user story and invariant; every bug fix requires a failing behavioral regression test first and full regression suite pass before completion. |
| **III. Evidence Before Assertions** | PASS | `quickstart.md` defines exact runnable commands and exit criteria for every Phase 0 and Phase 1 Hard Exit Gate. |
| **IV. Strict Extraction Isolation (`RepoPhanTich/`)** | PASS | `RepoPhanTich/` is `.gitignore`d; ZCode provider ports 1:1 into `rust/crates/ac-ported-zcode/` with parity fixtures; `scripts/check-invariants.ps1` rejects any project reference to `RepoPhanTich/`. |
| **V. Installed-Skills-First Execution** | PASS | Domain work explicitly routed to installed skills (`poteto-mode`/`pstack`, `speckit-*`, `mobile-design-android`/`ui-ux-pro-max`/`baseline-ui`, `security-review`/`security-audit`, `rust-patterns`/`rust-testing`, `kotlin-patterns`/`android-clean-architecture`, `verification-before-completion`). |
| **VI. Multi-Process Android Resilience & Security** | PASS | `:ui` + `:core` FGS + `posix_spawn(libandroidcode_pty_helper.so)`, `core.sock` (`0600` + `SO_PEERCRED`), `SCM_RIGHTS`, Keystore + `zeroize` + env allowlist scrubber, Ed25519 pack verification, 16 KB ELF gate, no `/proc/net/tcp`. |
| **VII. Open Source License Hygiene & Backend Portability** | PASS | Apache-2.0 codebase, zero `termux-app` GPLv3 code copied, automated `THIRD-PARTY-NOTICES`, `ExecutionBackend` trait ready for `LocalPackBackend`, `ExternalTermuxBackend`, `AvfLinuxBackend` + `kiri`, and `RemoteSshBackend` + `kiri`. |

**Post-Design Re-Check**: All 7 principles remain PASS after `research.md`, `data-model.md`, and `contracts/` design. Zero unjustified violations.

## Project Structure

### Documentation (this feature)

```text
specs/001-androidcode-mvp/
├── plan.md                                 # This implementation plan
├── research.md                             # Resolved technical decisions & tradeoffs
├── data-model.md                           # Entities, SQLite WAL schema, state machines
├── quickstart.md                           # Runnable verification & Hard Exit Gate guide
├── checklists/
│   └── requirements.md                     # Spec quality validation checklist
├── contracts/
│   ├── ipc-protocol.md                     # core.sock Protobuf, SCM_RIGHTS, thin JNI
│   └── provider-and-backend.md             # LlmProvider, ZCode 1:1 port, ExecutionBackend
└── tasks.md                                # Executable task list (/speckit-tasks output)
```

### Source Code (repository root)

```text
AndroidCode/
├── .gitignore                              # Isolates RepoPhanTich/, targets, builds, secrets
├── .specify/                               # SpecKit governance, templates, PS scripts
├── proto/
│   └── androidcode.proto                   # Single source of truth for :ui <-> :core IPC
├── scripts/
│   ├── check-invariants.ps1                # Structural gate (RepoPhanTich, hardcode, 16KB)
│   └── verify-16kb.ps1                     # llvm-readelf PT_LOAD 0x4000 alignment checker
├── rust/
│   ├── Cargo.toml                          # Workspace (resolver = "2")
│   └── crates/
│       ├── ac-protocol/                    # Generated prost types + length-prefixed framing
│       ├── ac-storage/                     # SQLite WAL migrations, event log, checkpoints
│       ├── ac-backend/                     # ExecutionBackend trait + LocalPackBackend (Phase 1)
│       ├── ac-pty/                         # PTY master, posix_spawn, socketpair tee, port probe
│       ├── ac-pty-helper/                  # Standalone binary -> libandroidcode_pty_helper.so
│       ├── ac-ported-zcode/                # Exact 1:1 ported ZCode API provider + parity tests
│       ├── ac-providers/                   # Unified LlmProvider (ZCode, OpenAI, Claude, Gemini, slot for GraphRAG)
│       ├── ac-tools/                       # read, write, apply_patch, glob, grep, shell, git, preview
│       ├── ac-sandbox/                     # ToolOrchestrator, ApprovalPolicy, path jail, env scrubber
│       ├── ac-agent/                       # SQ/EQ SessionActor, streaming, turn checkpoints
│       ├── ac-daemon/                      # Unix socket server, binary androidcode-cored (PC/Remote)
│       └── ac-android-jni/                 # Thin ~100 LOC cdylib -> libandroidcode.so (:core FGS)
├── android/
│   ├── settings.gradle.kts
│   ├── build.gradle.kts
│   ├── build-logic/                        # cargo-ndk build, 16KB check, Wire proto, notices
│   ├── terminal-emulator-ext/              # Patched Apache-2.0 TerminalSession accepting raw FD
│   └── app/
│       ├── build.gradle.kts                # Dual flavors: sideload (targetSdk 28), play (targetSdk 35)
│       └── src/
│           ├── main/                       # Shared Kotlin + Compose UI, Sora, WebView, CoreFGS (:core)
│           │   ├── res/values/strings.xml          # English strings
│           │   ├── res/values-vi/strings.xml       # Vietnamese strings
│           │   └── res/xml/network_security_config.xml
│           ├── sideload/                   # LocalPackInstaller, Phantom Killer onboarding
│           └── play/                       # Scaffolded flavor stub for Phase 3 SSH/AVF
├── packs/
│   ├── termux-packages-overlay/            # Prefix dev.androidcode.app + curated package list
│   ├── keys/                               # Ed25519 public verification key (private key in CI secrets)
│   └── scripts/                            # GitHub Actions pack build, 16KB verify, sign, manifest
└── .github/
    └── workflows/
        ├── ci-rust-android.yml             # PC Rust tests, invariants, cargo-ndk, 16KB check
        └── build-runtime-packs.yml         # Docker termux-packages -> GitHub Releases
```

**Structure Decision**: Monorepo with strict separation between shared Protobuf contracts (`proto/`), PC-testable Rust core (`rust/crates/`), dual-flavor Android app (`android/`), CI-built runtime packs (`packs/`), and an untracked local extraction staging directory (`RepoPhanTich/`, never referenced by any build file). 12 of 13 Rust crates run and pass full behavioral tests natively on Windows/Linux PC without requiring an Android emulator.

## Complexity Tracking

No Constitution Check violations require exception justification. All multi-process, IPC, and crate boundaries are directly mandated by Principles IV, VI, and VII to resolve measured Android OS constraints (ART `fork()` deadlocks, Phantom Process Killer, 16 KB page alignment, SELinux restrictions, and `RepoPhanTich/` isolation).
