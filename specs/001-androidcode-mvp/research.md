# Phase 0 Research & Architectural Decisions: AndroidCode MVP

**Feature**: `001-androidcode-mvp` | **Date**: 2026-12-08

## 1. Three-Zone Process Topology (`:ui` / `:core` FGS / `posix_spawn` Helper)

- **Decision**: Separate the Android app into (1) `:ui` main process (Compose, Sora Editor, Termux `terminal-view`, WebView), (2) `:core` process (`android:process=":core"` `CoreForegroundService` loading `libandroidcode.so`), and (3) `libandroidcode_pty_helper.so` (`jniLibs`, `extractNativeLibs="true"`) invoked via `posix_spawn`.
- **Rationale**:
  - A manifest-declared `:core` process is managed by `ActivityManager` and is exempt from Android 12+ `PhantomProcessList` kills (unlike standalone native child daemons).
  - Isolating `:ui` prevents WebView/Sora OOMs or UI crashes from killing running agent turns, PTYs, or dev servers.
  - Bionic provides `<spawn.h>` (`posix_spawn`) starting at API 28 (`minSdk = 28`). Using `posix_spawn` on a zero-alloc helper binary eliminates calling `fork()` inside a multi-threaded ART JVM + Tokio process, preventing malloc/Scudo/Bionic mutex deadlocks.
- **Alternatives Considered**:
  - Single-process `cdylib` inside `:ui` (rejected: UI crash kills agent/dev servers; `fork()` deadlock risk).
  - Standalone `libandroidcode_cored.so` spawned via `ProcessBuilder` (rejected: counted as phantom process and killed under Android 12+ limits before user disables child-process restrictions).

## 2. IPC Transport & Zero-Copy Terminal Streaming

- **Decision**: Communicate between `:ui` and `:core` over `${filesDir}/run/core.sock` (`0700` dir, `0600` socket, `SO_PEERCRED` UID verification) using length-prefixed Protobuf (`prost` Rust + Square `Wire` Kotlin) with monotonic `seq_id` replay, and pass PTY `socketpair` FDs once via `SCM_RIGHTS` (`sendfd` Rust → `LocalSocket.getAncillaryFileDescriptors()` Android).
- **Rationale**:
  - Avoids Binder's 1 MB transaction limit for large diffs/tool outputs.
  - Eliminates UniFFI/JNA serialization overhead and JNA `.aar` dependency; `:core` Kotlin uses only ~5 thin JNI lifecycle methods (`startCore`, `stopCore`, `pushCaCerts`, `pushSecrets`, `notifySystemState`).
  - `ac-daemon` compiles identically into `androidcode-cored` for host-PC integration testing and Phase 3 Remote SSH execution.
  - Termux `TerminalSession` (Apache-2.0) is patched cleanly in `android/terminal-emulator-ext/` to bind directly to the received `FileDescriptor`, achieving 60 fps terminal throughput while Rust tees a copy into a 512 KB ring buffer.
- **Alternatives Considered**:
  - UniFFI + JNA callbacks for PTY & control plane (rejected: double serialization across `:ui` ↔ `:core`, JNA overhead on terminal streams).
  - Abstract namespace Unix sockets (rejected: weaker isolation than app-private filesystem sockets on Android).

## 3. Dev Server Port Detection Under Android 10–16 SELinux

- **Decision**: Detect listening dev server ports via a 3-layer SELinux-safe pipeline: (1) PTY output regex parser (Vite, Next, Express, Uvicorn, Flask, generic loopback URLs), (2) fast active TCP `connect()` probe (< 5 ms) against `127.0.0.1` for parsed + common dev ports, and (3) explicit user/agent port selection.
- **Rationale**: Verified that Android 10–16 SELinux (`proc_net_tcp_udp` / `neverallow`) blocks `untrusted_app` from reading `/proc/net/tcp` regardless of whether `targetSdkVersion` is 28 or 35.
- **Alternatives Considered**:
  - Parsing `/proc/net/tcp` and `/proc/net/tcp6` (rejected: hard SELinux denial on Android 10–16).
  - `LD_PRELOAD` hooking `bind()`/`listen()` (rejected: fragile across Bionic/Node/Python runtimes compared to regex + loopback probe).

## 4. Curated Runtime Packs, `libtermux-exec`, and `android-arm64` Ecosystem Traps

- **Decision**: Build 3 frozen, Ed25519-signed `.tar.zst` packs (`pack-base`, `pack-node`, `pack-python`) via GitHub Actions Docker using a custom-prefix `termux-packages` overlay (`dev.androidcode.app`, NDK r28+, verified 16 KB `PT_LOAD` alignment `0x4000`), hosted on GitHub Releases. Inject `LD_PRELOAD=$PREFIX/lib/libtermux-exec-ld-preload.so` and `ESBUILD_BINARY_PATH=$PREFIX/bin/esbuild` into child userland environments.
- **Rationale**:
  - Self-hosting a full `apt` distro for a custom prefix creates unsustainable ABI maintenance overhead in Phase 1.
  - Without `libtermux-exec`, standard scripts (`#!/usr/bin/env node`, `#!/bin/sh`) fail immediately with `ENOENT` on Android.
  - Pre-bundling an `android-arm64` `esbuild` binary and tested project templates avoids the most common Vite/Rollup native binary breakages on Termux.
  - Sideload `debug` builds MUST NOT add `applicationIdSuffix = ".debug"` because `/data/data/dev.androidcode.app/files/usr` is compiled into every pack binary.
- **Alternatives Considered**:
  - Full custom `apt` mirror in Phase 1 (rejected: distro maintenance bottleneck).
  - `proot-distro` primary path (rejected: ~44% CPU overhead and 2–3x slower Node startup).

## 5. Exact ZCode Provider Port, GraphRAG-AI Slot, and Android 14+ TLS

- **Decision**: Port the ZCode API provider 1:1 from `RepoPhanTich/` into `rust/crates/ac-ported-zcode/` (verified with parity test fixtures, zero direct build reference to `RepoPhanTich/`), wrap it alongside OpenAI/Anthropic/Gemini behind a unified `LlmProvider` trait in `ac-providers` on `reqwest` (`rustls` + `ring` + `webpki-roots`), and push DER/PEM CA certs from Kotlin `KeyStore("AndroidCAStore")` into Rust memory at `:core` startup. Keep a clean `AuthStrategy` + `ac-ported-graphrag/` slot for GraphRAG-AI extraction.
- **Rationale**:
  - Preserves exact ZCode contract behavior per Constitution Principle IV without custom drift.
  - `webpki-roots` + in-memory `AndroidCAStore` cleanly handles Android 14+ APEX CA store (`/apex/com.android.conscrypt/cacerts`) and user/corporate proxies without `aws-lc-rs` or `openssl-sys` NDK build issues.
- **Alternatives Considered**:
  - Unofficial third-party Rust LLM SDKs (rejected: fragmented auth/streaming/cancellation support and risk of diverging from ZCode/GraphRAG contracts).
  - `rustls-native-certs` alone (rejected: unreliable with Android 14+ APEX certs).

## 6. Agent Backbone, Persistence, and 1-Tap Rollback

- **Decision**: Adopt a single `codex-rs`-style `SubmissionQueue`/`EventQueue` + `ToolOrchestrator` backbone backed by SQLite WAL (`rusqlite` bundled) and an isolated shadow Git object store (`git write-tree` / snapshot tree under `${filesDir}/home/.androidcode/checkpoints/`) for 1-tap turn rollback. Use `git` CLI in Phase 1 and defer `gitoxide` (`gix`).
- **Rationale**:
  - Unifying on one Rust-idiomatic state machine avoids Franken-harness complexity from merging 4 upstream designs.
  - Shadow checkpoints work even on non-Git workspaces without polluting user commit history.
  - Deferring `gix` avoids binary bloat and Android TLS edge cases while `git` CLI is already required in `pack-base`.
- **Alternatives Considered**:
  - Direct `gix` integration in Phase 1 (rejected: premature complexity; `codex-rs` itself relies primarily on `git` binary).

## 7. Future Backend Portability (`AvfLinuxBackend` + `RemoteSshBackend` + `kiri`)

- **Decision**: Define `ExecutionBackend` trait in `ac-backend` from Phase 1 and prepare dual Gradle flavors (`sideload` `targetSdk = 28`, `play` `targetSdk = 35`) in Phase 0 so Phase 3 can plug in `AvfLinuxBackend` (Android 15/16 Linux Terminal Debian VM + `kiri`) and `RemoteSshBackend` (VPS/PC running `androidcode-cored` + `kiri` container sandbox) without modifying `ac-agent` or `:ui`.
- **Rationale**: Verified that `libracoder/kiri` cannot run directly inside a non-root Android app due to SELinux blocking `clone3` namespaces, `OverlayFS`, and cgroups v2, but CAN run cleanly inside Android 15/16's pKVM Linux Terminal VM and on Remote SSH hosts.
- **Alternatives Considered**:
  - Embedding container syscalls directly inside the APK (rejected: impossible without root under Android SELinux).
