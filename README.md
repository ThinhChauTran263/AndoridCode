# AndroidCode

An open-source, on-device mobile AI coding workspace (ADE) for Android phones, tablets, and foldables—built with a crash-isolated Jetpack Compose `:ui` shell, a native Rust `:core` agent engine, and verified on-device Linux userland Runtime Packs.

- **License**: Apache License 2.0 ([LICENSE](LICENSE) · [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES))
- **Application ID**: `dev.androidcode.app` (fixed across builds; no `.debug` suffix on `sideload`)
- **Distribution Flavors**: `sideload` (`targetSdk = 28`, on-device Runtime Packs) and `play` (`targetSdk = 35`, scaffolded for Phase 3 AVF Linux Terminal & Remote SSH backends)
- **Languages**: English (`values`) and Vietnamese (`values-vi`)

---

## Architecture: Three-Zone Isolation

AndroidCode isolates UI rendering, the stateful agent engine, and userland child processes into separate OS execution boundaries to prevent ART `fork()` deadlocks, UI OOM crash contagion, and background session loss:

```text
+-------------------------------------------------------------------+
| :ui Process (Kotlin + Jetpack Compose + Material 3)               |
|  - Agent Chat, Sora Editor, Terminal (terminal-emulator-ext),     |
|    Hardened localhost WebView Preview, Provider Settings          |
+----------------------------+--------------------------------------+
                             |  ${filesDir}/run/core.sock
                             |  (0700 dir / 0600 sock / SO_PEERCRED)
                             |  - Control plane: u32 BE length-prefixed
                             |    Protobuf (prost <-> Square Wire)
                             |  - PTY data plane: zero-copy SCM_RIGHTS FD
+----------------------------v--------------------------------------+
| :core Process (Android Foreground Service -> libandroidcode.so)   |
|  - Rust workspace (14 crates, Tokio + SQLite WAL + rustls/ring)   |
|  - SQ/EQ SessionActor, ToolOrchestrator, Shadow Git Checkpoints   |
|  - 37 BYOK Providers, TokenEconomizer, MCP Client, Skills, Memory |
+----------------------------+--------------------------------------+
                             |  posix_spawn (NEVER raw fork() in ART)
                             v
+-------------------------------------------------------------------+
| Userland Process Zone (libandroidcode_pty_helper.so)              |
|  - Curated Runtime Packs in /data/data/dev.androidcode.app/       |
|    files/usr (pack-base, pack-node, pack-python)                  |
|  - Allowlisted environment (secrets scrubbed), libtermux-exec     |
+-------------------------------------------------------------------+
```

The same Rust core also compiles to a standalone host/remote daemon binary (`androidcode-cored`) supporting Unix domain sockets and `127.0.0.1` TCP loopback for fast desktop testing and future Phase 3 `AvfLinuxBackend` / `RemoteSshBackend` (`libracoder/kiri`) execution behind the `ExecutionBackend` trait.

---

## Key Capabilities

### 37 BYOK Providers & Model Management
- **100% Bring-Your-Own-Key (BYOK)**: 37 built-in provider presets grouped by ecosystem (`Zhipu`, `Global`, `OpenCode`, `Other`) plus unlimited custom providers—with zero proprietary OAuth account lock-in or third-party gateway redirection.
- **5 Wire Formats**: Anthropic Messages (`/v1/messages`), OpenAI Chat Completions, OpenAI Responses, Google Generative AI, and Google Interactions.
- **Typed Config Resolution**: 5-layer model configuration overlay resolver with Restricted CEL `model-option-map` evaluation, context-window / vision / tools capability metadata, per-model toggles, and live latency-measured connection testing.
- **Unified TLS Stack**: `reqwest` + `rustls` (`ring` + `webpki-roots`) augmented at runtime with DER certificates exported from Android `AndroidCAStore` for corporate/custom CAs without OpenSSL bloat.

### Agent Harness & Token Efficiency
- **Durable SQ/EQ Session Engine**: SQLite WAL event-sourced session log with monotonic `seq_id` replay on `:ui` reconnect, durable busy-send inbox (`steer`, `queue`, `cancel`), and `ToolCallRecovery` crash repair.
- **Safe Editing & 1-Tap Rollback**: Read-before-edit observation guard, 4-pass fuzzy `apply_patch` (`seek_sequence`), and automatic shadow Git tree checkpoints before mutating turns with unified diff inspection and 1-tap rollback.
- **TokenEconomizer & Auto-Compaction**: Cache-aware effective token pricing, `LoopGuard` / `SpiralState` / `EnvelopeTracker` runaway protection, prompt-cache-preserving `ToolPruneState`, LLM-free `EnvFactsDistiller`, and two-phase auto-compaction that never splits `tool_use`/`tool_result` pairs.
- **Extensible Workflows**: Goal Mode iterative build/verify/fix loop, read-only Explore subagent, recursive `SKILL.md` scanner, built-in & `.androidcode/commands/*.md` slash commands, bounded workspace memory/lessons store, and `stdio` / `streamable_http` MCP client with offline tool caching and backoff.

### Adaptive Phone, Tablet & iPad-Class UI
- **Compact Phones (`<600dp`)**: Single-row top bar (`topbar-single` with workspace/session switcher, active model pill, health indicator, settings), unified `72dp` modal navigation drawer, and 4-tab bottom bar (`Agent`, `Code`, `Terminal`, `Preview`).
- **Tablets, Foldables & Large Screens (`>=600dp` / `>=840dp`)**: Persistent `72dp` NavigationRail paired with an adaptive split pane (Agent Chat side-by-side with Code Editor, Terminal, or Live Preview) that preserves active streams across orientation and window resizes.
- **Mobile-First Developer Tools**:
  - **Code Editor**: Sora Editor (`editor` + `language-textmate`) with file tree, Git status/diff/commit sheet, SAF workspace import/export, and an IME-aware programming symbol toolbar.
  - **Terminal**: Multi-tab Apache-2.0 VT100/ANSI-256 terminal (`terminal-emulator-ext`) fed directly by `SCM_RIGHTS` file descriptors, touch Extra Keys bar (`ESC`, sticky `CTRL`/`ALT`, `TAB`, arrows, `HOME`/`END`/`PGUP`/`PGDN`), and Phantom Process Killer (`SIGKILL`) guidance.
  - **Live Preview**: Loopback WebView with auto-detected dev-server port chips, console & HTTP error capture, 720px JPEG screenshot capture for visual agent debugging, and a 1-tap **Send error to Agent** action.

### Curated Runtime Packs
Optional, cryptographically signed userland packs installed into `/data/data/dev.androidcode.app/files/usr` (`sideload` flavor):
- **`pack-base`**: `bash`, `coreutils`, `git`, `openssh`, `curl`, `ca-certificates`, `libtermux-exec-ld-preload.so` (shebang rewrite for `/usr/bin/env`).
- **`pack-node`**: `nodejs-lts`, `npm`, `pnpm`, and native Android `esbuild` (`ESBUILD_BINARY_PATH`).
- **`pack-python`**: `python`, `pip`, `pytest`, `ruff`.

Every `.tar.zst` archive is verified for **Ed25519 signature + SHA-256 digest** and tar-slip path safety in an isolated staging directory before atomic promotion into `$PREFIX`. See [packs/README.md](packs/README.md) for manifest schema, prefix rules, and reproducible build instructions.

---

## Security & Platform Invariants

AndroidCode enforces structural security guarantees automatically via `scripts/check-invariants.ps1` and CI:

| Invariant | Enforcement Mechanism |
| --- | --- |
| **Secret Protection** | API keys stored exclusively in Android Keystore (`AES/GCM/NoPadding`), zeroed (`fill(0)` / `Zeroize`) immediately on JNI handoff, held in zeroized Rust memory, and stripped from child environments via strict allowlisting. |
| **Credential Pre-Gate & Audit Log** | Single-pass linear-time regex credential gate redacts secrets before logging or display; tamper-evident HMAC-SHA256 hash-chained Security Event Log (`SEL`) records security decisions. |
| **Tool & Filesystem Sandboxing** | Canonical `WorkspaceJail` blocks path traversal and symlink escapes; `ToolOrchestrator` / `ApprovalPolicy` gates shell commands and out-of-workspace mutations (`Allow Once` / `Allow Session` / `Deny`). |
| **Private IPC Boundary** | `${filesDir}/run` (`0700`) + `core.sock` (`0600`) with `SO_PEERCRED` UID verification rejecting any non-matching peer UID. |
| **Network & WebView Hardening** | `network_security_config.xml` forbids cleartext globally except `localhost` and `127.0.0.1`; WebView disables `allowFileAccess` and `allowContentAccess`. |
| **Android 10–16 SELinux Compliance** | Dev-server port detection uses stdout log parsing plus loopback TCP connect probes—never SELinux-restricted kernel socket tables. |
| **16 KB Page-Size Compliance** | Every native `.so` (`libandroidcode.so`, `libandroidcode_pty_helper.so`) and Runtime Pack ELF binary is built with NDK r28+ and `-Wl,-z,max-page-size=16384`, verified by `llvm-readelf -lW` (`PT_LOAD` alignment `>= 0x4000`). |
| **Zero Raw `fork()` in ART** | All userland processes launch via Bionic `posix_spawn` (`minSdk = 28`) through `libandroidcode_pty_helper.so` (`android:extractNativeLibs="true"`). |

---

## Repository Layout

```text
AndroidCode/
├── LICENSE                         # Apache License 2.0
├── THIRD-PARTY-NOTICES             # Upstream attributions, LGPL-2.1 & GPL written offer
├── proto/
│   └── androidcode.proto           # Single source of truth for :ui <-> :core IPC
├── rust/
│   ├── Cargo.toml                  # 14-crate workspace
│   └── crates/
│       ├── ac-protocol/            # Prost generated types + u32 BE framing
│       ├── ac-storage/             # SQLite WAL store, event log, shadow Git checkpoints
│       ├── ac-backend/             # ExecutionBackend, LocalPackBackend, PackInstaller
│       ├── ac-pty/                 # PTY master, posix_spawn, socketpair tee, port probe
│       ├── ac-pty-helper/          # Standalone spawn helper -> libandroidcode_pty_helper.so
│       ├── ac-ported-zcode/        # 1:1 Rust port of ZCode BYOK catalog, resolver, CEL, wire
│       ├── ac-ported-economizer/   # 1:1 Rust port of TokenEconomizer
│       ├── ac-providers/           # Unified LlmProvider (Anthropic, OpenAI, Gemini, ZCode)
│       ├── ac-sandbox/             # Credential pre-gate, SEL audit log, WorkspaceJail, policy
│       ├── ac-tools/               # Read/write, 4-pass apply_patch, ripgrep search, spill
│       ├── ac-mcp/                 # MCP JSON-RPC 2.0 client (stdio + streamable_http)
│       ├── ac-agent/               # SessionActor, compaction, Goal Mode, skills, commands, memory
│       ├── ac-daemon/              # Unix/TCP RPC server + androidcode-cored CLI binary
│       └── ac-android-jni/         # Thin 6-method JNI bridge -> libandroidcode.so
├── android/
│   ├── app/                        # Compose UI, Sora Editor, WebView, CoreForegroundService
│   └── terminal-emulator-ext/      # Apache-2.0 VT100/ANSI-256 terminal adopting SCM_RIGHTS FD
├── packs/
│   ├── README.md                   # Runtime Pack architecture, manifest schema & verification
│   ├── termux-packages-overlay/    # Custom prefix config (dev.androidcode.app) + 16 KB LDFLAGS
│   └── scripts/                    # build-packs.sh (16 KB verified) & sign-pack.py (Ed25519)
├── scripts/
│   ├── check-invariants.ps1        # Structural invariant gate
│   └── verify-16kb.ps1             # llvm-readelf 16 KB PT_LOAD alignment verifier
└── .github/workflows/
    ├── ci-rust-android.yml         # Rust tests, NDK builds, 16 KB check, Android unit tests & APKs
    └── build-runtime-packs.yml     # Pack build, 16 KB verification, Ed25519 signing & release upload
```

---

## Build & Test

### Prerequisites
- **Rust**: `rustc >= 1.89`, targets `aarch64-linux-android` and `x86_64-linux-android`, plus `cargo-ndk`.
- **Android Toolchain**: JDK 21 (bytecode target JVM 17), Android SDK (`platforms;android-35`, `build-tools;35.0.0`), and **Android NDK r28+** (`ANDROID_HOME`, `ANDROID_NDK_HOME`).
- **Python**: Python 3.10+ (for Runtime Pack signing/verification scripts; `cryptography` recommended with pure-Python Ed25519 fallback included).

### 1. Structural Invariant Check
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check-invariants.ps1
```

### 2. Rust Host Unit & Integration Tests
```bash
cargo test --manifest-path rust/Cargo.toml --workspace
```

### 3. Cross-Compile Native Android Binaries (16 KB Page Aligned)
Build `libandroidcode.so` (`cdylib`) and `libandroidcode_pty_helper.so` (`ac-pty-helper` binary packaged in `jniLibs` with `extractNativeLibs="true"`) for `arm64-v8a` and `x86_64`:

```bash
cd rust
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-z,common-page-size=16384"
export CARGO_TARGET_X86_64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-z,common-page-size=16384"

# Core JNI shared library -> android/app/src/main/jniLibs/{arm64-v8a,x86_64}/libandroidcode.so
cargo ndk --platform 28 -t arm64-v8a -t x86_64 \
  -o ../android/app/src/main/jniLibs \
  build --release --package ac-android-jni

# PTY spawn helper executable packaged as libandroidcode_pty_helper.so
cargo ndk --platform 28 -t arm64-v8a -t x86_64 build --release --package ac-pty-helper
cp target/aarch64-linux-android/release/ac-pty-helper \
  ../android/app/src/main/jniLibs/arm64-v8a/libandroidcode_pty_helper.so
cp target/x86_64-linux-android/release/ac-pty-helper \
  ../android/app/src/main/jniLibs/x86_64/libandroidcode_pty_helper.so
cd ..
```

### 4. Verify 16 KB ELF Page Alignment
On Windows (PowerShell):
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-16kb.ps1
```

On Linux / macOS / CI using NDK `llvm-readelf`:
```bash
READELF="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-readelf"
for bin in android/app/src/main/jniLibs/*/*.so; do
  echo "Checking $bin"
  "$READELF" -lW "$bin" | awk '/^\s*LOAD\s+/ {
    align = strtonum($NF);
    if (align < 16384 || (align % 16384) != 0) {
      printf("FAIL: %s LOAD align %s (< 0x4000)\n", FILENAME, $NF);
      exit 1;
    }
  }'
done
```

### 5. Android Unit Tests & APK Builds (`sideload` and `play`)
On Linux / macOS:
```bash
cd android
./gradlew testSideloadDebugUnitTest assembleSideloadDebug assemblePlayDebug
```

On Windows (PowerShell):
```powershell
cd android
.\gradlew.bat testSideloadDebugUnitTest assembleSideloadDebug assemblePlayDebug
```

Built APKs:
- `android/app/build/outputs/apk/sideload/debug/app-sideload-debug.apk` (`targetSdk = 28`, local Runtime Packs)
- `android/app/build/outputs/apk/play/debug/app-play-debug.apk` (`targetSdk = 35`, Phase 3 AVF/SSH flavor)

### 6. Runtime Pack Signing Self-Test
```bash
python packs/scripts/sign-pack.py --self-test
```

---

## License & Attributions

AndroidCode is released under the [Apache License, Version 2.0](LICENSE).
Complete third-party copyright notices, LGPL-2.1 relinking instructions for Sora Editor, our zero-GPLv3-`termux-app` attestation, and the Written Offer for GPLv2/GPLv3 source code of userland Runtime Packs are documented in [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES).
