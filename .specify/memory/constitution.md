<!--
Sync Impact Report
- Version change: template (0.0.0) -> 1.0.0 (Initial Ratification)
- Added principles:
  1. I. Zero Hardcoding & Typed Configuration (NON-NEGOTIABLE)
  2. II. Zero Regression Ping-Pong & Root-Cause Fixes (NON-NEGOTIABLE)
  3. III. Evidence Before Assertions (NON-NEGOTIABLE)
  4. IV. Strict Extraction Isolation & 1:1 Fidelity from RepoPhanTich/ (NON-NEGOTIABLE)
  5. V. Installed-Skills-First Execution (NON-NEGOTIABLE)
  6. VI. Multi-Process Android Resilience & Security-by-Default (NON-NEGOTIABLE)
  7. VII. Open Source License Hygiene & Backend Portability (NON-NEGOTIABLE)
- Added sections:
  - Architecture & Technology Constraints
  - Development Workflow & Quality Gates
  - Governance
- Removed sections: None
- Follow-up TODOs:
  - Drop extracted ZCode provider source into RepoPhanTich/ before executing Phase 1 Provider tasks.
  - Drop extracted GraphRAG-AI provider/OAuth source into RepoPhanTich/ when ready for GraphRAG integration.
-->

# AndroidCode Constitution

## Core Principles

### I. Zero Hardcoding & Typed Configuration (NON-NEGOTIABLE)

Production code MUST NOT hardcode secrets, API keys, OAuth tokens, model identifiers, provider base URLs, filesystem paths, timeout magic numbers, or user-facing strings inline across business logic. Every configurable value MUST resolve through a typed configuration object, validated constant registry, or localized resource (`strings.xml` for Vietnamese and English UI copy). Environment paths MUST derive dynamically from Android runtime directories (`filesDir`, `cacheDir`, `nativeLibraryDir`) and typed backend descriptors rather than literal path strings.

**Rationale**: Hardcoded paths and provider parameters break silently across devices, flavors (`sideload` vs `play`), and backends (`LocalPackBackend`, `AvfLinuxBackend`, `RemoteSshBackend`), and create accidental secret leaks.

### II. Zero Regression Ping-Pong & Root-Cause Fixes (NON-NEGOTIABLE)

Every bug fix MUST eliminate the root cause and MUST permanently block regression of previously fixed bugs ("fixing B must never resurrect A"):

1. Before writing a fix, reproduce the defect with an automated failing regression test that observes external behavior (never private implementation details).
2. Trace the fault to the first invalid decision or unhandled legitimate state rather than masking symptoms with silent catches, retries, or defensive caller patches.
3. Keep every regression test permanently in the automated suite and run the full affected regression suite after every change.
4. If two fixes sharing the same assumption fail the same gate, stop, state the premise explicitly, and test the premise before attempting a third fix.

**Rationale**: Mobile multi-process systems (IPC, PTY, streaming SSE, tool orchestration) easily fall into fix-A-break-B loops unless every fixed failure mode is locked into an automated behavioral invariant.

### III. Evidence Before Assertions (NON-NEGOTIABLE)

No task, fix, build, or gate MAY be declared complete, working, or passing without fresh, direct execution evidence from the actual artifact in the current state. Proxies ("it compiles", cached output, unverified assumptions, or skipped device checks) MUST NOT be reported as proof. Every verification claim MUST cite the exact command run and the observed exit status and output.

**Rationale**: Unverified claims hide subtle Android NDK, SELinux, 16 KB alignment, and IPC failures until they compound downstream.

### IV. Strict Extraction Isolation & 1:1 Fidelity from `RepoPhanTich/` (NON-NEGOTIABLE)

The directory `RepoPhanTich/` is strictly a local, untracked staging area (`.gitignore`d) holding extracted upstream or partner source repositories (such as ZCode API provider code and later GraphRAG-AI extractions):

1. Project build files (`Cargo.toml`, `settings.gradle.kts`, `build.gradle.kts`), source imports, scripts, and symlinks MUST NEVER link, include, or read directly from `RepoPhanTich/`.
2. Code adopted from `RepoPhanTich/` MUST be copied or ported into a dedicated, clearly attributed project directory (e.g., `rust/crates/ac-ported-zcode/`, `rust/crates/ac-ported-graphrag/`, or `ported/`).
3. Extracted logic, contracts, request/response schemas, constants, error handling, and edge cases MUST be reproduced with exact 1:1 behavioral fidelity verified by parity tests against reference fixtures. Ad-hoc "similar" custom rewrites that alter upstream behavior are FORBIDDEN.
4. Automated invariant checks (`scripts/check-invariants.ps1`) MUST fail CI and local verification if any project file references `RepoPhanTich/`.

**Rationale**: Direct coupling to staging folders breaks reproducible builds and leaks third-party repos into git history, while loose custom rewrites introduce subtle protocol and auth bugs.

### V. Installed-Skills-First Execution (NON-NEGOTIABLE)

Whenever work touches a domain covered by installed agent skills, contributors and AI agents MUST load and apply those skills before designing, coding, reviewing, or verifying, instead of improvising from scratch:

- **Planning & Spec Governance**: `speckit-constitution`, `speckit-specify`, `speckit-clarify`, `speckit-plan`, `speckit-tasks`, `speckit-analyze`, `speckit-implement`.
- **Engineering Discipline & Orchestration**: `poteto-mode` / `pstack` full (`setup-pstack`, `arena`, `interrogate`, `principle-*`), `verification-before-completion`, `systematic-debugging`, `superpowers-test-driven-development`.
- **Android / Kotlin / Rust**: `android-clean-architecture`, `kotlin-patterns`, `kotlin-coroutines-flows`, `kotlin-testing`, `rust-patterns`, `rust-testing`.
- **UI / UX**: `mobile-design-android`, `ui-ux-pro-max`, `baseline-ui`, `make-interfaces-feel-better`, `improve-ui`.
- **Security**: `security-review`, `security-audit`, `security-and-hardening`.

**Rationale**: Proven domain skills encode checklists, failure modes, and verification standards that prevent avoidable architectural, UI, and security defects.

### VI. Multi-Process Android Resilience & Security-by-Default (NON-NEGOTIABLE)

The Android runtime architecture MUST uphold these structural invariants:

1. **Three-Zone Isolation**: `:ui` (Kotlin + Jetpack Compose + Sora Editor + Termux `terminal-view` + WebView) MUST run in a separate process from `:core` (`android:process=":core"` Foreground Service hosting `libandroidcode.so`), and userland processes MUST spawn via `posix_spawn` through `libandroidcode_pty_helper.so` (`extractNativeLibs="true"`, `minSdk = 28`)—NEVER raw `fork()` inside an ART JVM + Tokio process.
2. **Typed IPC & Zero-Copy PTY**: `:ui` ↔ `:core` communication MUST use length-prefixed Protobuf (`prost` + Square `Wire`) over `${filesDir}/run/core.sock` (`0700` dir, `0600` socket, `SO_PEERCRED` UID verification) with monotonic `seq_id` replay and `SCM_RIGHTS` FD passing for PTY streams.
3. **Immutable Prefix & 16 KB Alignment**: `applicationId` MUST stay permanently fixed at `dev.androidcode.app` with NO `.debug` suffix on the `sideload` flavor. Every compiled `.so` and userland ELF binary MUST pass 16 KB `PT_LOAD` alignment (`0x4000`) built with NDK r28+.
4. **Defense-in-Depth**: Secrets reside exclusively in Android Keystore and zeroized Rust memory (`env` allowlist scrubbing before child spawn). Every shell command or out-of-workspace mutation MUST pass `ToolOrchestrator` (`ApprovalPolicy`). Runtime packs MUST verify Ed25519 signature + SHA-256 before extraction. Dev server detection MUST NOT read SELinux-restricted `/proc/net/tcp`.

**Rationale**: These invariants eliminate ART `fork()` deadlocks, UI OOM crash contagion, Phantom Process Killer kills of the agent core, 16 KB Android 15+ crashes, and silent secret leaks.

### VII. Open Source License Hygiene & Backend Portability (NON-NEGOTIABLE)

AndroidCode is licensed under **Apache-2.0** (Open Source):

1. Zero source code MAY be copied from GPLv3-only `termux-app`. Only Apache-2.0 `terminal-view`/`terminal-emulator` and LGPL-2.1 `sora-editor` MAY be integrated, with full attribution and complete `THIRD-PARTY-NOTICES` generated in CI for all ported algorithms (`opencode` MIT, `ZCode` Apache-2.0, `Kiro Crew` Apache-2.0, `codex-rs` Apache-2.0, `rmcp` Apache-2.0, `kiri` Apache-2.0) and published build sources for GPL binaries distributed in Runtime Packs.
2. All agent tools MUST execute through the `ExecutionBackend` trait so the single codebase supports `LocalPackBackend` (Phase 1 `sideload` flavor, `targetSdk 28`), `ExternalTermuxBackend`, `AvfLinuxBackend` (Android 15/16 Linux Terminal Debian VM + `kiri`), and `RemoteSshBackend` (VPS/PC + `kiri` sandbox, Phase 3 `play` flavor, `targetSdk 35+`).

**Rationale**: License violations create legal release blockers, while isolating execution behind `ExecutionBackend` protects the project against future Android sideload restrictions.

## Architecture & Technology Constraints

- **App Shell (`:ui` & `:core` FGS)**: Kotlin + Jetpack Compose, Sora Editor (`editor` + `language-textmate` + `editor-lsp`), Termux `terminal-view` + patched Apache-2.0 `terminal-emulator`, WebView preview (`127.0.0.1` cleartext-only, `allowFileAccess=false`).
- **Core Engine (`:core` & Desktop/Remote Daemon)**: Rust workspace (12 crates + ported provider crates under `rust/crates/ac-ported-*`), compiled both to `libandroidcode.so` (`cdylib`, `aarch64-linux-android` & `x86_64-linux-android`) and standalone `androidcode-cored` for PC testing and Remote SSH/AVF execution.
- **IPC & Persistence**: Protobuf (`proto/androidcode.proto`, `prost` + Square `Wire`), SQLite WAL (`rusqlite` bundled), shadow Git tree checkpoints for 1-tap rollback.
- **Provider Strategy**: Thin Rust HTTP/SSE layer (`reqwest` + `rustls`/`ring` + `webpki-roots` + in-memory `AndroidCAStore` certs). Phase 1 integrates the exact **ZCode API provider** ported from `RepoPhanTich/` alongside OpenAI/Anthropic/Gemini; **GraphRAG-AI** provider/OAuth integrates directly once extracted into `RepoPhanTich/`.
- **Userland Packaging**: Curated Runtime Packs (`pack-base` with `libtermux-exec-ld-preload.so`, `pack-node` with `esbuild` `android-arm64`, `pack-python`) built via GitHub Actions Docker `termux-packages` and hosted on GitHub Releases with Ed25519 signatures.
- **Phase 1 Project Runtime Scope**: Locked strictly to Web/Node.js (Vite, React/TS, Express/Hono) and pure Python (FastAPI, Flask, scripts); Go, on-device Rust, Java/Gradle, AVF + `kiri`, and Remote SSH + `kiri` proceed in Phases 2–3.
- **Internationalization**: All UI strings externalized in `strings.xml` for Vietnamese (`values-vi`) and English (`values`) from Phase 1.

## Development Workflow & Quality Gates

1. **Spec-Driven Sequence**: Every milestone follows `/speckit-specify` → `/speckit-clarify` (if needed) → `/speckit-plan` → `/speckit-tasks` → `/speckit-analyze` → `/speckit-implement`.
2. **Verifiable Units & Hard Exit Gates**: Work is sequenced into small, independently verifiable units. Phase advancement is FORBIDDEN until 100% of the current phase's Hard Exit Gate passes with recorded real-artifact evidence.
3. **Mandatory Structural Gate (`scripts/check-invariants.ps1`)**: Runs on every PR and before completion to verify:
   - Zero references to `RepoPhanTich/` outside `.gitignore` and governance docs.
   - Zero hardcoded secrets or forbidden APIs (`/proc/net/tcp`, raw `fork()` in `ac-pty`, `.debug` `applicationIdSuffix` on `sideload`).
   - 16 KB `PT_LOAD` alignment (`0x4000`) on all compiled `.so` artifacts when NDK outputs exist.
   - Complete `THIRD-PARTY-NOTICES` sync.
4. **Testing Pyramid**:
   - **Layer 1 (PC Rust Fast Suite)**: `cargo test --workspace` + parity fixtures for ported ZCode/GraphRAG providers + security/sandbox escape tests (< 2 min).
   - **Layer 2 (Android Build & Contract Suite)**: Protobuf Wire/prost sync, Kotlin unit tests, `cargo-ndk` 16 KB check, Android instrumentation tests on 16 KB API 35 emulator.
   - **Layer 3 (Real Device & Eval Suite)**: Physical Android device verification (Phase 0/1 gates) + 10-task Agent Eval Suite on `androidcode-cored`.

## Governance

This Constitution supersedes ad-hoc practices, chat preferences, and undocumented shortcuts across all AndroidCode development.

- **Amendment Procedure**: Any principle modification requires an explicit amendment PR updating `.specify/memory/constitution.md`, documenting rationale and migration impact in the Sync Impact Report, and bumping the version per Semantic Versioning (`MAJOR` for incompatible principle removals/redefinitions, `MINOR` for new principles or material expansions, `PATCH` for clarifications).
- **Compliance Review**: Every `/speckit-plan`, `/speckit-analyze`, and code review MUST verify alignment against Principles I–VII. Any constitution violation is automatically `CRITICAL` and blocks implementation until resolved.
- **Runtime Guidance**: Architectural deep dives live in `AndroidCode-Ke-hoach-tong-the.md` and `AndroidCode-Kien-truc-ky-thuat.md`; active feature specifications, plans, contracts, and task checklists live under `specs/`.

**Version**: 1.0.0 | **Ratified**: 2026-12-08 | **Last Amended**: 2026-12-08
