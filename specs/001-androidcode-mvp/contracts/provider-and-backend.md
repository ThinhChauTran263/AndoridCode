# Interface Contract: Provider Layer (ZCode 1:1 Port + GraphRAG Slot) & `ExecutionBackend`

**Feature**: `001-androidcode-mvp` | **Constitutional Basis**: Principles I, IV, VI, VII

---

## 1. Strict `RepoPhanTich/` Extraction & Porting Contract

Per Constitution Principle IV:
- `D:\VibeCodeProject\AndroidCode\RepoPhanTich` is strictly a local, untracked staging directory (`.gitignore`d).
- **Zero** Cargo dependencies, Gradle includes, scripts, or runtime paths MAY reference `RepoPhanTich/`.
- Every adopted component MUST live in a dedicated crate under `rust/crates/ac-ported-<source>/` containing:
  1. `PROVENANCE.md`: source repo name, commit hash/version, license (`Apache-2.0` / `MIT`), list of ported source files, and exact mapping to Rust modules.
  2. `LICENSE` / `NOTICE` excerpts folded into root `THIRD-PARTY-NOTICES`.
  3. `tests/parity/`: recorded golden request/response/SSE fixtures derived directly from the extracted source to assert 1:1 behavioral equivalence (headers, endpoint paths, payload field names, tool-call JSON framing, streaming chunk assembly, retry/error codes).

### 1.1 Phase 1 Priority: `rust/crates/ac-ported-zcode/`
- **Trigger**: User places extracted ZCode provider source into `RepoPhanTich/`.
- **Rule**: Read the exact ZCode API provider source files from `RepoPhanTich/`, port the exact request schema, auth header rules, streaming parser, model list/defaults, tool-call format, and error handling 1:1 into `ac-ported-zcode` without inventing custom alternatives.
- **Adapter**: `ac-providers` wraps `ac-ported-zcode` behind the unified `LlmProvider` trait so `ac-agent` never branches on provider internals.

### 1.2 Reserved Slot: `rust/crates/ac-ported-graphrag/`
- **Trigger**: User extracts the GraphRAG-AI provider/OAuth module into `RepoPhanTich/`.
- **Contract Slot**: `ac-providers` exposes `AuthStrategy` supporting both `ApiKey` and `BearerOAuth { token_provider: Arc<dyn OAuthTokenSource> }` from Day 1, so plugging in `ac-ported-graphrag` requires zero redesign of `ac-agent`, `ac-storage`, or Android Keystore secret flow.

---

## 2. Unified `LlmProvider` Trait (`rust/crates/ac-providers/`)

```rust
pub enum AuthStrategy {
    ApiKey { credential_ref: String },
    OAuthPkce { credential_ref: String, refresh_ref: Option<String> },
    CustomHeader { header_name: String, credential_ref: String },
}

pub struct ProviderRequest {
    pub profile_id: String,
    pub model: String,
    pub system_prompt: String,
    pub messages: Vec<CanonicalMessage>,
    pub tools: Vec<ToolSchema>,
    pub temperature: Option<f32>,
    pub max_output_tokens: Option<u32>,
    pub prompt_cache_enabled: bool,
}

pub enum ProviderStreamItem {
    TextDelta(String),
    ReasoningDelta(String),
    ToolCallDelta { index: usize, id: Option<String>, name: Option<String>, arguments_fragment: String },
    Usage { input_tokens: u64, output_tokens: u64, cache_read_tokens: u64 },
    Done { finish_reason: FinishReason },
}

#[async_trait]
pub trait LlmProvider: Send + Sync {
    fn kind(&self) -> ProviderKind;
    async fn stream_completion(
        &self,
        req: ProviderRequest,
        cancel: CancellationToken,
    ) -> Result<BoxStream<'static, Result<ProviderStreamItem, ProviderError>>, ProviderError>;
    async fn health_check(&self, cancel: CancellationToken) -> Result<ProviderHealth, ProviderError>;
}
```

TLS Requirement:
- Every provider client MUST share a single `reqwest::Client` built with `rustls` + `ring` + `webpki-roots` merged with the DER certificates pushed from Android `KeyStore("AndroidCAStore")`.

---

## 3. `ExecutionBackend` Trait (`rust/crates/ac-backend/`)

Isolates `ac-tools`, `ac-pty`, and `ac-agent` from where commands and files execute:

```rust
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub extra_env: BTreeMap<String, String>,
    pub timeout: Duration,
    pub rlimits: ProcessLimits,
}

#[async_trait]
pub trait ExecutionBackend: Send + Sync {
    fn kind(&self) -> BackendKind; // LocalPack | ExternalTermux | AvfLinux | RemoteSsh
    async fn exec_command(
        &self,
        spec: CommandSpec,
        cancel: CancellationToken,
    ) -> Result<CommandOutput, BackendError>;
    async fn spawn_pty(
        &self,
        spec: PtySpec,
    ) -> Result<PtyHandle, BackendError>;
    async fn read_file(&self, canonical_path: &Path, range: Option<LineRange>) -> Result<FileSlice, BackendError>;
    async fn write_file(&self, canonical_path: &Path, content: &[u8]) -> Result<(), BackendError>;
    async fn detect_listening_ports(&self, hints: &[u16]) -> Result<Vec<u16>, BackendError>;
}
```

- **Phase 1 Implementation**: `LocalPackBackend` (spawns via `posix_spawn(libandroidcode_pty_helper.so)` with allowlisted env including `PREFIX`, `HOME`, `PATH`, `TMPDIR`, `SSL_CERT_FILE`, `LD_PRELOAD=$PREFIX/lib/libtermux-exec-ld-preload.so`, `ESBUILD_BINARY_PATH`).
- **Phase 3 Implementations (zero changes to `ac-agent` or `ac-tools`)**:
  - `AvfLinuxBackend`: connects over `127.0.0.1`/SSH to Android 15/16 Linux Terminal Debian VM with optional `kiri` container isolation.
  - `RemoteSshBackend`: connects via `russh` to user's PC/VPS running `androidcode-cored` + optional `kiri` container sandbox.
  - `ExternalTermuxBackend`: optional bridge for users with F-Droid Termux installed.
