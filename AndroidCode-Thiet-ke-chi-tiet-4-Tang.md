# AndroidCode — Thiết kế Chi tiết Runtime 4 Tầng (Đặc tả Triển khai v1.2 — cập nhật theo hiện trạng sau Đợt 0–4)

> **Quan hệ tài liệu:** Đi kèm [AndroidCode-Ke-hoach-Runtime-4-Tang.md](file:///d:/VibeCodeProject/AndroidCode/AndroidCode-Ke-hoach-Runtime-4-Tang.md) (**v1.2**). Tài liệu Kế hoạch trả lời *làm gì / vì sao / khi nào*; tài liệu này trả lời *làm thế nào* — thành phần, interface, luồng dữ liệu, ánh xạ vào codebase hiện có, cấu hình, xử lý lỗi và kiểm thử của từng tầng.
>
> **Ngày lập:** 2026-12-17 · **Phiên bản:** v1.2 (cập nhật 2026-12-18 theo hiện trạng sau Đợt 0–4, xem Phụ lục D; v1.1 từng chốt cho Đợt 0–1 — đã đối chiếu trực tiếp với `rust/Cargo.toml`, `ac-backend`, `ac-tools`, `build.gradle.kts`, `AndroidManifest.xml`) · **Nhánh:** `bots`
>
> **Quy ước:**
> - *(đề xuất)* — interface / tên file / tên struct mới, tích hợp dần với code hiện có (`ac-backend/src/lib.rs`, `router.rs`, `backends.rs`, `local_pack.rs`, `pack_installer.rs`, `ac-pty/src/port_detector.rs`).
> - **cần kiểm chứng** — hành vi phụ thuộc thiết bị / phiên bản Android / dịch vụ bên ngoài, xác nhận ở **Đợt 0 (Spike)**.
> - *(ước lượng)* — con số mục tiêu, chưa đo.

---

## Mục lục

- [Phần 0 — Nền tảng chung cho cả 4 tầng & Ánh xạ Codebase](#phần-0--nền-tảng-chung-cho-cả-4-tầng--ánh-xạ-codebase)
- [Phần 1 — Tầng 0: Instant Preview & WASM Runtime](#phần-1--tầng-0-instant-preview--wasm-runtime)
- [Phần 2 — Tầng 1: Fast Native Runtime Pack](#phần-2--tầng-1-fast-native-runtime-pack)
- [Phần 3 — Tầng 2: Universal Linux (PRoot + AVF)](#phần-3--tầng-2-universal-linux-proot--avf)
- [Phần 4 — Tầng 3: Remote SSH & Cloud Sandbox](#phần-4--tầng-3-remote-ssh--cloud-sandbox)
- [Phần 5 — Giao diện, Kiểm thử & Danh mục công việc](#phần-5--giao-diện-kiểm-thử--danh-mục-công-việc)
- [Phụ lục C — Chi tiết triển khai tham chiếu](#phụ-lục-c--chi-tiết-triển-khai-tham-chiếu)

---

## Phần 0 — Nền tảng chung cho cả 4 tầng & Ánh xạ Codebase

### 0.1. Các thành phần dùng chung

```mermaid
flowchart LR
  subgraph APP["Android App (Kotlin + web-ui)"]
    UI["Chat · Terminal · File Viewer · Settings"]
    PE["PreviewEngine (web-ui)"]
    WV["Preview WebView (origin riêng)"]
  end
  subgraph CORE["ac-daemon (Rust, tiến trình :core)"]
    RT["BackendRouter + ProjectDetector"]
    SUP["ProcessSupervisor"]
    FS["WorkspaceFs (LocalFs / SftpFs / CloudFs)"]
    PD["PortDetector + RemotePortDetector"]
    PH["PreviewHost + EsmMirror"]
    EV["EventBus → Agent/Bots"]
    SEC["SecretStore bridge (Android Keystore)"]
  end
  subgraph BE["ExecutionBackend"]
    T0["InstantBackend (T0/T0B)"]
    T1["LocalPack / ExternalTermux (T1)"]
    T2["ProotLinux / AvfLinux (T2)"]
    T3["RemoteSsh / CloudSandbox (T3)"]
  end
  UI --> RT
  RT --> BE
  BE --> SUP
  SUP --> PD --> WV
  PE --> PH --> WV
  BE --> FS
  SUP --> EV
  WV --> EV
```

| Thành phần | Trách nhiệm | Vị trí *(đề xuất)* |
| --- | --- | --- |
| `BackendRouter` | Chọn backend cho mỗi workspace / mỗi lệnh dựa trên `ProjectDetector`, flavor, trạng thái backend và cấu hình người dùng | `ac-backend/src/router.rs` (mở rộng) |
| `ProjectDetector` | Phân loại dự án từ file trong workspace → `ProjectKind` + danh sách tầng ưu tiên | `ac-backend/src/detect.rs` |
| `ExecutionBackend` | Trait chung: chuẩn bị môi trường, spawn process, mở PTY, cung cấp `WorkspaceFs`, port-forward | `ac-backend/src/lib.rs` (mở rộng tương thích dần) |
| `WorkspaceFs` | Lớp truy cập file thống nhất (`LocalFs`, `SftpFs`, `CloudFs`) + thao tác phía server (`search_text`, `git_exec`) | `ac-backend/src/fs/` |
| `SshCore` | Transport SSH/SFTP thuần Rust (`russh` + `russh-sftp`) dùng chung cho T1-Termux, T2B AVF, T3 Remote | `ac-backend/src/ssh/` |
| `ProcessSupervisor` | Theo dõi cây tiến trình, gắn nhãn (Agent / Bot / User / Service), đếm process, PSS, kill-tree, restart service | `ac-daemon/src/supervisor.rs` |
| `PortDetector` | Đã có — mở rộng nhận sự kiện từ backend remote | `ac-pty/src/port_detector.rs` |
| `PreviewHost` + `EsmMirror` | Phục vụ bundle Tầng 0 ở cổng TCP riêng, mirror ESM (`/npm/*`), nhận sự kiện console | `ac-daemon/src/preview/` |
| `EventBus` | Chuẩn hóa sự kiện (lỗi build, lỗi runtime, port mở, process bị kill) gửi về Agent / Bots | `ac-daemon/src/events.rs` |

### 0.2. Đối chiếu Codebase hiện tại & Chiến lược chuyển đổi không gãy build

1. **Tận dụng dependency có sẵn trong [rust/Cargo.toml](file:///d:/VibeCodeProject/AndroidCode/rust/Cargo.toml#L29-L66):**
   - **Đã có sẵn:** `reqwest` (rustls-webpki-roots, stream, json), `rusqlite` (bundled), `ed25519-dalek`, `sha2`, `tar`, `flate2`, `zstd`, `tokio`, `tokio-tungstenite`, `zeroize`, `ignore`, `grep-searcher`, `grep-regex`, `tempfile`.
   - **Cần thêm mới:** `russh`, `russh-sftp`, `bitflags`, `toml` (đều thuần Rust, biên dịch tốt cho `aarch64-linux-android` & `x86_64-linux-android` chuẩn 16KB).
2. **Chuyển đổi trait [ExecutionBackend](file:///d:/VibeCodeProject/AndroidCode/rust/crates/ac-backend/src/lib.rs#L198-L212) theo kiểu tương thích dần:**
   - Trait hiện tại đang có 5 hàm (`kind`, `build_child_env`, `exec_command`, `read_file`, `write_file`) được gọi xuyên suốt 18 crate workspace.
   - Ở Đợt 1–2: **giữ nguyên chữ ký cũ làm adapter** (gọi ủy quyền sang `spawn()` & `workspace_fs()` mới) cho đến khi toàn bộ caller trong `ac-daemon`, `ac-agent`, `ac-zcode-bridge` chuyển xong rồi mới dọn bỏ hàm cũ.
3. **Kiểm kê thực tế I/O cục bộ & tiến trình trực tiếp trong `rust/crates/ac-tools/src/`:**
   - Rà soát trực tiếp mã nguồn `ac-tools/src/` ghi nhận **34 lời gọi `std::fs`/`tokio::fs`** (`checkpoint.rs`: 19, `git.rs`: 5, `formatters.rs`: 4, `document.rs`: 2, `spill.rs`: 2, `lsp.rs`: 1, `repo_map.rs`: 1), cộng **3 chỗ `ignore::WalkBuilder`** (`search.rs`) và **3 chỗ `Command::new`** (`jobs.rs`: 2, `lsp.rs`: 1). (`lib.rs` và `patch.rs` đã đi qua `ExecutionBackend` hoặc xử lý thuần chuỗi, không gọi `std::fs` trực tiếp.)
   - Với `LocalFs` (T0/T1/T2A), `grep-searcher` + `ignore` tiếp tục chạy native tốc độ tối đa.
   - Với `SftpFs` / `CloudFs` (T1-Termux/T2B/T3), **KHÔNG kéo từng file qua SFTP để grep hay tính `git status`** → bắt buộc cung cấp `search_text()` (gọi `rg`/`grep` trực tiếp trên host qua exec channel) và `git_exec()` (gọi `git` trực tiếp trên host), chỉ dùng SFTP cho `read` / `write_atomic` / `list` / `stat`. Toàn bộ các file còn lại trong `ac-tools` tuân theo lộ trình chuyển đổi & rào chắn ở mục 0.3.
4. **Cấu hình Android Manifest & Gradle hiện có:**
   - [AndroidManifest.xml#L85-L88](file:///d:/VibeCodeProject/AndroidCode/android/app/src/main/AndroidManifest.xml#L85-L88) đã đặt sẵn `android:allowBackup="false"` và `android:largeHeap="true"` (tiện dọn dòng `<package android:name="com.android.documentsui" />` bị lặp ở L76–L77).
   - Mọi quyền & `<queries>` riêng cho Termux (`com.termux`, `com.termux.permission.RUN_COMMAND`) đặt **độc lập trong `android/app/src/sideload/AndroidManifest.xml`**, không đưa vào manifest chung để bản `play` sạch quyền tuyệt đối.
   - [build.gradle.kts#L76-L79](file:///d:/VibeCodeProject/AndroidCode/android/app/build.gradle.kts#L76-L79) hiện đang bật `useLegacyPackaging = true` cho cả 2 flavor vì `libandroidcode_pty_helper.so`. Giữ cấu hình này cho `sideload`; chỉ tắt ở `play` sau khi bản `play` không còn gọi local PTY helper.

### 0.3. Interface Rust *(đề xuất — tích hợp dần với `ac-backend/src/lib.rs`)*

```rust
// ac-backend/src/lib.rs
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackendKind {
    Instant,          // T0 / T0B
    LocalPack,        // T1
    #[deprecated(note = "kiri cần namespace/cgroup/pivot_root — không chạy được trên Android chưa root")]
    LocalKiri,        // CHỈ giữ để không gãy build; router không bao giờ chọn. kiri thật = ContainerRuntime::Kiri trên host T2B/T3
    ExternalTermux,   // T1
    ProotLinux,       // T2A
    AvfLinux,         // T2B
    RemoteSsh,        // T3
    CloudSandbox,     // T3
}

bitflags::bitflags! {
    pub struct Capabilities: u32 {
        const SPA_PREVIEW    = 1 << 0;  // chạy SPA không cần install
        const NODE           = 1 << 1;
        const PYTHON         = 1 << 2;
        const GLIBC          = 1 << 3;  // chạy binary linux-*-gnu
        const APT            = 1 << 4;
        const DOCKER         = 1 << 5;
        const NATIVE_SPEED   = 1 << 6;  // không tốn ptrace
        const OFFLINE        = 1 << 7;
        const PLAY_ALLOWED   = 1 << 8;  // được phép trong flavor play
        const GPU            = 1 << 9;
        const PERSISTENT_PTY = 1 << 10; // phiên sống sót khi mất mạng (tmux)
        const LOCAL_FS       = 1 << 11; // workspace nằm trên máy
    }
}

#[derive(Clone, Debug, serde::Serialize)]
pub enum BackendStatus {
    Unavailable { reason: String },              // flavor không cho phép, thiết bị không hỗ trợ
    NeedsSetup  { steps: Vec<SetupStep> },       // ví dụ: chưa tải rootfs, chưa cài sshd trong VM
    Installing  { progress: f32, stage: String },
    Ready,
    Degraded    { warnings: Vec<String> },       // ví dụ: chưa tắt child process restrictions
    Error       { code: BackendErrorCode, message: String },
}

pub struct SpawnRequest {
    pub argv: Vec<String>,
    pub cwd: WsPath,                      // đường dẫn tương đối trong workspace
    pub env: BTreeMap<String, String>,    // đã merge env backend + workspace + secrets
    pub tag: ProcTag,                     // Agent | Bot(id) | User | Service(name)
    pub limits: ResourceHints,            // max_parallel_jobs, node_heap_mb, timeout
    pub pty: Option<PtySize>,
}

#[async_trait::async_trait]
pub trait ExecutionBackend: Send + Sync {
    fn kind(&self) -> BackendKind;
    fn capabilities(&self) -> Capabilities;
    async fn status(&self) -> BackendStatus;
    async fn prepare(&self, ws: &WorkspaceRef, progress: ProgressSink) -> Result<(), BackendError>;
    async fn spawn(&self, req: SpawnRequest) -> Result<ProcessHandle, BackendError>;
    fn workspace_fs(&self, ws: &WorkspaceRef) -> Arc<dyn WorkspaceFs>;
    /// Trả về endpoint cục bộ (127.0.0.1:port) mà WebView mở được.
    async fn expose_port(&self, ws: &WorkspaceRef, port: u16) -> Result<LocalEndpoint, BackendError>;
    async fn shutdown(&self, ws: &WorkspaceRef) -> Result<(), BackendError>;
}

#[async_trait::async_trait]
pub trait WorkspaceFs: Send + Sync {
    async fn read(&self, p: &WsPath) -> Result<Vec<u8>, FsError>;
    async fn write_atomic(&self, p: &WsPath, data: &[u8]) -> Result<(), FsError>; // ghi tmp + rename
    async fn list(&self, p: &WsPath, depth: u8) -> Result<Vec<FsEntry>, FsError>;
    async fn stat(&self, p: &WsPath) -> Result<FsEntry, FsError>;
    async fn remove(&self, p: &WsPath, recursive: bool) -> Result<(), FsError>;
    async fn rename(&self, from: &WsPath, to: &WsPath) -> Result<(), FsError>;
    async fn watch(&self, p: &WsPath) -> Result<FsWatchStream, FsError>; // SftpFs: inotifywait hoặc polling
    /// Tìm kiếm nội dung chạy sát dữ liệu (LocalFs: grep-searcher; SftpFs/CloudFs: `rg`/`grep` qua exec).
    async fn search_text(&self, query: &SearchQuery) -> Result<Vec<SearchMatch>, FsError>;
    /// Thực thi lệnh `git` phía chứa workspace (tránh chạy git cục bộ lên cây file remote).
    async fn git_exec(&self, args: &[String]) -> Result<CommandOutput, FsError>;
    fn content_hash_hint(&self) -> bool; // backend tính hash phía server được không
}
```

**Quy tắc bất biến:**
- `BackendKind::LocalKiri`: `status()` luôn trả `Unavailable`, router loại khỏi danh sách ứng viên; các `match` cũ thêm `#[allow(deprecated)]` cho đến khi xóa hẳn biến thể này.
- **Mọi thao tác lên file *của workspace* và tiến trình *trong workspace*** (đọc, ghi, liệt kê, tìm kiếm, git, checkpoint, format, LSP, background job) **phải đi qua `WorkspaceFs` / `ExecutionBackend::spawn()`**. Lộ trình chuyển **34 lời gọi `std::fs`/`tokio::fs` + 3 `WalkBuilder` + 3 `Command::new`** trong `ac-tools/src/`:
  1. **Phân loại từng vị trí:**
     - *(a) Chạm file/tiến trình của workspace → bắt buộc chuyển sang `WorkspaceFs` / `spawn()`*: `search.rs` (3 `WalkBuilder`), `git.rs` (5 `std::fs` → `git_exec`), `checkpoint.rs` (phần đọc/ghi file workspace trong 19 chỗ `std::fs`), `formatters.rs` (4 `std::fs`), `document.rs` (2 `std::fs`), `repo_map.rs` (1 `std::fs`), `lsp.rs` (1 `tokio::fs` + 1 `Command::new`), `jobs.rs` (2 `Command::new`).
     - *(b) File nội bộ của app → được giữ `std::fs`*: `spill.rs` (2 `std::fs` ghi output tràn vào cache app) và phần lưu blob/manifest trong kho checkpoint nội bộ của `checkpoint.rs` — đường dẫn bắt buộc lấy từ thư mục dữ liệu của app, **không** suy ra từ gốc workspace.
  2. **Thứ tự chuyển:** `search.rs` (`search_text`) → `git.rs` (`git_exec`) → `jobs.rs` (`spawn`) → `repo_map.rs` → `checkpoint.rs` → `formatters.rs` / `document.rs` / `lsp.rs`.
  3. **Rào chắn trong thời gian chuyển:** khi backend của workspace **không** có `Capabilities::LOCAL_FS`, tool nào chưa chuyển xong phải trả `BackendErrorCode::UnsupportedOnRemoteWorkspace` (kèm tên tool) thay vì âm thầm đọc/ghi ổ cục bộ. Đăng ký tool khai báo cờ `remote_safe: bool`; router ẩn tool `remote_safe = false` khỏi Agent khi workspace ở xa.
  4. **Chặn tái phát:** thêm lint CI (`clippy::disallowed_methods` cho `std::fs::*`, `tokio::fs::*`, `std::process::Command::new` trong `ac-tools`, có allowlist tường minh cho nhóm *(b)*).
- `WsPath` luôn chuẩn hóa, từ chối `..` thoát khỏi gốc workspace và từ chối đường dẫn tuyệt đối.
- `ProcessHandle` cung cấp `stdout/stderr` dạng stream, `wait()`, `kill_tree(signal)`, `pid_hint()`.

### 0.4. `ProjectDetector` — bảng luật phân loại

Đọc tối đa ~50 file "dấu hiệu" ở gốc workspace và 1 cấp con; kết quả lưu cache `.androidcode/detect.json` (vô hiệu khi file dấu hiệu đổi hash).

| Tín hiệu | `ProjectKind` | Tầng ưu tiên — `sideload` | Tầng ưu tiên — `play` |
| --- | --- | --- | --- |
| `index.html` + (`vite.config.*` hoặc dep `react`/`vue`/`svelte`/`preact`), **không** có dep SSR | `WebSpa` | T0 → T1 → T2 → T3 | T0 → T2B → T3 |
| Dep `next`, `nuxt`, `@sveltejs/kit`, `@remix-run/*`, `astro` (output server) | `WebSsr` | T1 → T2B → T2A → T3 | T2B → T3 |
| `package.json` có `express`/`fastify`/`hono`/`koa`/`@nestjs/core` | `NodeServer` | T1 → T2 → T3 | T2B → T3 |
| `requirements.txt` / `pyproject.toml` + `fastapi`/`django`/`flask` | `PythonServer` | T1 → T2 → T3 | T2B → T3 |
| Chỉ file `.py` / `.ipynb`, không có web framework | `PythonScript` | T1 → T0B → T2 | T0B → T2B → T3 |
| `go.mod` | `Go` | T2B → T2A → T3 | T2B → T3 |
| `Cargo.toml` (không phải crate Android) | `Rust` | T2B → T2A → T3 | T2B → T3 |
| `composer.json` / `artisan` | `Php` | T2 → T3 (php-wasm cho script đơn) | T0B → T2B → T3 |
| `pom.xml` / `build.gradle*` **không** có plugin `com.android.*` | `Jvm` | T2B → T2A → T3 | T2B → T3 |
| Plugin `com.android.application` / `pubspec.yaml` có `flutter` / `*.xcodeproj` | `MobileBuild` | T3 | T3 |
| `Dockerfile` / `compose.yaml` là trọng tâm (lệnh yêu cầu `docker`) | `Container` | T3 → T2B (nếu `DOCKER` đã kiểm chứng) | T3 → T2B |
| Chỉ `*.html/css/js` tĩnh | `StaticSite` | T0 | T0 |
| Không khớp | `Unknown` | Hỏi người dùng | Hỏi người dùng |

Một workspace có thể có nhiều `ProjectKind` (monorepo: `apps/web` là `WebSpa`, `apps/api` là `PythonServer`) → detector trả về danh sách theo thư mục con; router chọn backend theo **thư mục của lệnh**.

### 0.5. Thuật toán định tuyến & cấu hình workspace

```text
fn route(ws, intent) -> RouteDecision:
    # intent: Preview | RunCommand(argv) | Install | Service(name) | AgentTool
    cfg = ws.runtime_config()                         # .androidcode/runtime.toml
    if cfg.backend != "auto":
        b = registry.get(cfg.backend)
        return Use(b) if b.status == Ready else AskSetup(b)

    kinds      = detector.detect(ws, intent.cwd)
    candidates = preferred_tiers(kinds, flavor)       # bảng 0.4
    required   = required_caps(kinds, intent)         # ví dụ: Go → GLIBC; docker → DOCKER
    for b in candidates:
        if flavor == Play and !b.caps.contains(PLAY_ALLOWED): continue
        if !b.caps.contains(required): continue
        if b.status in {Ready, Degraded}: return Use(b)
    for b in candidates:
        if b.status == NeedsSetup: return Suggest(b, b.setup_steps)   # người dùng xác nhận
    return SuggestRemote()                            # gợi ý thêm host SSH / Cloud
```

**Leo thang tự động có xác nhận:** khi một lệnh ở T1 thất bại với *chữ ký lỗi* đã biết (mục 2.4), router đề xuất "Chạy lại trong Debian (T2A)?" và ghi kết quả vào `.androidcode/compat.json` để lần sau chọn thẳng.

```toml
# <workspace>/.androidcode/runtime.toml
[runtime]
backend   = "auto"          # auto | instant | local-pack | termux | proot | avf | ssh:<host-id> | cloud:<provider>
sync_mode = "remote-first"  # remote-first | local-first (chỉ áp dụng backend không có LOCAL_FS)

[runtime.limits]
max_parallel_jobs = 2       # → CARGO_BUILD_JOBS, MAKEFLAGS, GOFLAGS=-p, pnpm --child-concurrency / --workspace-concurrency
node_heap_mb      = 1024    # → NODE_OPTIONS=--max-old-space-size
command_timeout_s = 900

[runtime.preview]
auto_open_ports = true
ignore_ports    = [9229]    # ví dụ: cổng debugger

[runtime.env]               # biến không bí mật; secrets lấy từ Keystore, không ghi ở đây
VITE_API_URL = "http://127.0.0.1:8000"
```

### 0.6. `ProcessSupervisor`

- **Theo dõi cây tiến trình:** mỗi `spawn` chạy trong process group riêng (`setsid`); supervisor quét `/proc/<pid>/stat` định kỳ 2 giây để dựng cây và gom theo `ProcTag`.
- **Đếm process (chống Phantom Process Killer):** đếm mọi tiến trình con cùng UID của app (kể cả dưới PRoot). Ngưỡng *(đề xuất)*: `≥ 20` → cảnh báo mềm; `≥ 28` → chặn spawn mới không thiết yếu (Agent phải chờ hoặc người dùng xác nhận).
- **Bộ nhớ:** đọc `/proc/<pid>/smaps_rollup` (PSS) — cộng theo nhóm; vượt ngưỡng (mặc định 60% `MemTotal`) → cảnh báo + đề xuất dừng tác vụ nặng nhất / chuyển T3.
- **Phát hiện bị giết từ bên ngoài:** process kết thúc với `SIGKILL` mà supervisor không gửi → phát sự kiện `process.killed_externally` (nghi Phantom Killer / LMK) → hiển thị banner hướng dẫn.
- **Service:** dịch vụ khai báo trong `.androidcode/services.toml` (Redis, Postgres, API server) được giám sát với `restart = "on-failure"`, backoff 1s → 30s, tối đa 5 lần.

```toml
# <workspace>/.androidcode/services.toml
[[service]]
name    = "api"
cmd     = "uvicorn app.main:app --host 127.0.0.1 --port 8000 --reload"
cwd     = "apps/api"
restart = "on-failure"

[[service]]
name    = "redis"
cmd     = "redis-server --save '' --appendonly no --port 6379"
restart = "always"
```

### 0.7. Sự kiện gửi về Agent / Bots (`EventBus`) & Mã lỗi chuẩn

```json
{
  "v": 1,
  "type": "preview.runtime_error",
  "ws": "ws_8f2c",
  "backend": "instant",
  "ts": "2026-12-17T01:20:11+07:00",
  "severity": "error",
  "message": "Cannot read properties of undefined (reading 'map')",
  "location": { "file": "src/components/TodoList.tsx", "line": 14, "col": 22 },
  "stack": "TodoList@src/components/TodoList.tsx:14:22\n...",
  "count": 3,
  "hint": null
}
```

| `type` | Nguồn | Ghi chú |
| --- | --- | --- |
| `build.error` / `build.ok` | T0 bundler, `tsc`, `vite build` | Đã map về file gốc qua sourcemap |
| `preview.runtime_error` / `preview.console` | Console bridge (T0) hoặc dev server (T1–T3) | Gộp trùng theo `message+file+line` trong 2 giây |
| `process.exit` / `process.killed_externally` | Supervisor | Kèm exit code, signal, tag |
| `port.opened` / `port.closed` | PortDetector / remote detector | Kèm URL cục bộ đã forward |
| `backend.status_changed` | Router | Ví dụ: VM AVF mất kết nối |
| `resource.pressure` | Supervisor | process count / PSS vượt ngưỡng |

**Giới hạn để không phình context Agent:** tối đa 20 sự kiện mỗi lần build/chạy, stack cắt còn 15 dòng, output terminal gửi kèm tối đa 4 KB cuối (đã che secrets).

| `BackendErrorCode` | Ý nghĩa | Hành động UI mặc định |
| --- | --- | --- |
| `NotAllowedInFlavor` | Tính năng bị tắt trong bản `play` | Ẩn mục, không hiển thị nút |
| `SetupRequired` | Cần tải rootfs / pack / cấu hình SSH | Mở trình hướng dẫn |
| `IntegrityFailed` | Sai SHA-256 / chữ ký | Xóa file tải, báo lỗi, không retry tự động |
| `StorageLow` | Không đủ dung lượng | Mở màn hình Storage |
| `KilledBySystem` | Bị Phantom Killer / LMK giết | Banner hướng dẫn + đề xuất giảm job |
| `Unreachable` | Host / VM không kết nối được | Retry backoff, nút "Mở Terminal" (AVF) |
| `HostKeyMismatch` | Khóa host SSH thay đổi | **Chặn cứng**, yêu cầu người dùng xác nhận thủ công |
| `UnsupportedProject` | Dự án vượt phạm vi tầng (ví dụ Next.js ở T0) | Đề xuất tầng khác |
| `UnsupportedOnRemoteWorkspace` | Tool chưa chuyển sang `WorkspaceFs` / `spawn()` mà workspace đang ở xa (T1-Termux/T2B/T3) | Ẩn tool khỏi Agent; nếu người dùng gọi tay thì báo rõ tên tool |

---

## Phần 1 — Tầng 0: Instant Preview & WASM Runtime

### 1.1. Mục tiêu & phạm vi

| | Nội dung |
| --- | --- |
| **Mục tiêu** | Mở preview tương tác của SPA trong **≤ 2 giây** (lần đầu, đã có mạng) và **≤ 1 giây** (đã cache), **không** cần Node/Linux/Termux |
| **Flavor** | `play` + `sideload` |
| **Hỗ trợ** | React 18/19, Preact, Vue 3 (SFC, `<script setup>`), Svelte 5 (*giai đoạn sau*), TS/TSX/JSX, CSS / CSS Modules, Tailwind v3/v4, asset tĩnh (ảnh, font, JSON), router phía client |
| **Không hỗ trợ** | SSR (Next/Nuxt/SvelteKit/Remix), API routes, gói native addon, API Node (`fs`, `child_process`, `net`), plugin Vite tùy biến, PostCSS plugin ngoài Tailwind |
| **Tầng 0B** | Python (Pyodide), Postgres (PGlite), SQLite (sql.js), PHP (php-wasm) — chạy trong Web Worker |

### 1.2. Kiến trúc thành phần

```mermaid
flowchart TB
  subgraph WEBUI["web-ui (WebView chính của app)"]
    ENG["InstantWebPreviewEngine"]
    W1["Bundler Worker (esbuild-wasm)"]
    W2["SFC Worker (@vue/compiler-sfc)"]
    VFS["VirtualFS snapshot (Map path→bytes+hash)"]
  end
  subgraph DAEMON["ac-daemon"]
    PH["PreviewHost :<preview-port> (tách cổng khỏi ws_bridge)\nphục vụ /, /bundle/*, /__ac/*, /npm/* (EsmMirror), /__ac/events"]
    LOCK["preview-lock.json resolver"]
  end
  subgraph PV["Preview WebView (origin riêng)"]
    PAGE["index.html + importmap (nonce) + bundle"]
    SHIM["ac-preview-shim.js (bắt lỗi, HMR nhẹ)"]
  end
  NET["esm.sh / jsDelivr / unpkg"]

  ENG -->|đọc file qua WorkspaceFs| VFS
  ENG --> W1 & W2
  W1 -->|bundle.js + sourcemap| PH
  ENG -->|deps từ package.json| LOCK --> PH
  PH -->|EsmMirror cache miss| NET
  PAGE -->|import 'react' → /npm/*| PH
  PH --> PAGE
  SHIM -->|lỗi, console → /__ac/events| PH --> ENG
```

**Vì sao bundle trong `web-ui` mà không trong Preview WebView:** WebView preview chỉ nhận kết quả đã build; nếu code người dùng làm treo trang, Worker bundler và UI chính không bị ảnh hưởng. Preview luôn có thể bị hủy và tạo lại.

### 1.3. Cấu trúc mã nguồn *(đề xuất)*

```text
web-ui/packages/preview-engine/
  src/
    engine.ts              # điều phối: detect → snapshot → build → publish → watch
    detect.ts              # tìm entry (index.html, src/main.*), framework, Tailwind
    vfs.ts                 # VirtualFS + diff theo hash
    transformer.ts         # interface Transformer (esbuild-wasm v1; mở rộng oxc sau)
    workers/
      bundler.worker.ts    # esbuild-wasm initialize() (ArrayBuffer fallback nếu thiếu MIME wasm) + build()
      sfc.worker.ts        # @vue/compiler-sfc
    plugins/
      vfs-plugin.ts        # onResolve/onLoad đọc từ VirtualFS
      bare-external.ts     # đánh dấu import 'pkg' là external → importmap
      vue-plugin.ts        # .vue → gọi sfc.worker
      css-plugin.ts        # .css, .module.css, ?url, ?raw
      asset-plugin.ts      # ảnh/font → URL /__ac/asset/<hash>
      env-plugin.ts        # import.meta.env.* (VITE_*)
    importmap.ts           # sinh importmap từ preview-lock.json (hỗ trợ ≥ 2 CDN fallback)
    shim/ac-preview-shim.ts
  assets/                  # đóng vào APK: esbuild.wasm, tailwind browser build, compiler-sfc
rust/crates/ac-daemon/src/preview/
  host.rs                  # PreviewHost: phục vụ /, /bundle/*, /__ac/*, /npm/* trên cổng TCP riêng
  esm_mirror.rs            # /npm/* proxy + cache (gắn thẳng vào router PreviewHost)
  lock.rs                  # resolve semver → exact version (registry metadata)
  events.rs                # WebSocket console bridge
```

### 1.4. Pipeline build & `esbuild-wasm` trên `WebViewAssetLoader`

| Bước | Việc làm | Ngân sách thời gian *(ước lượng, máy tầm trung)* |
| --- | --- | --- |
| 1. Detect | Tìm entry: ưu tiên `index.html` → `<script type="module" src>`; nếu không có, thử `src/main.{tsx,ts,jsx,js}`; nhận diện framework từ `package.json` | < 20 ms |
| 2. Snapshot | Đọc file text/asset qua `WorkspaceFs` (bỏ `node_modules`, `dist`, `.git`), tính hash, chỉ gửi file đổi sang Worker | 50–150 ms (lần đầu) |
| 3. Resolve deps | Đọc `dependencies` → tra `preview-lock.json`; thiếu thì gọi `lock.rs` resolve version chính xác | 0 ms (đã lock) / 200–600 ms (mạng) |
| 4. Bundle | `esbuild.build({ bundle: true, write: false, format: "esm", splitting: false, sourcemap: "external", jsx: "automatic", target: "es2020", plugins })` — bare import để external | 150–500 ms |
| 5. Publish | Đẩy `index.html` đã viết lại (chèn importmap + shim + CSS), `bundle.js`, sourcemap lên `PreviewHost` | < 30 ms |
| 6. Load | Preview WebView tải trang; module ESM tải từ `EsmMirror` trên cùng `<preview-port>` (cache cục bộ) | 200–800 ms |

**Ghi chú triển khai trên Android WebView:**
- Vì `web-ui` nạp qua `WebViewAssetLoader` (`https://appassets.androidplatform.net/...`), cần đảm bảo asset `.wasm` trả đúng `Content-Type: application/wasm` **và** dùng fallback `WebAssembly.compile(await res.arrayBuffer())` truyền `wasmModule` vào `esbuild.initialize({ wasmModule, worker: false })` để tránh lỗi `instantiateStreaming` trên một số bản Android WebView cũ.
- Khởi tạo Worker esbuild **một lần** (lazy sau first-paint), dùng `context()` + `rebuild()` cho rebuild tăng dần.
- `esbuild.wasm` đóng sẵn trong `assets/` (~3–4 MB sau khi nén zip trong APK) → không tải mã thực thi từ mạng, sạch chính sách Play.

### 1.5. Phân giải thư viện npm — `preview-lock.json` & importmap

```json
// <workspace>/.androidcode/preview-lock.json
{
  "v": 1,
  "cdn": "esm.sh",
  "target": "es2022",
  "shared": ["react", "react-dom", "vue"],
  "packages": {
    "react":        { "version": "19.0.0" },
    "react-dom":    { "version": "19.0.0" },
    "lucide-react": { "version": "0.468.0" },
    "zustand":      { "version": "5.0.2" }
  }
}
```

**Quy tắc sinh importmap:**
1. Gói trong `shared` (`react`, `react-dom`, `vue`, `@emotion/react`...) được map về **một URL duy nhất**.
2. Gói còn lại gắn `?external=react,react-dom,vue&target=es2022` để không kéo bản peer thứ hai.
3. Sinh prefix map cho subpath (`react-dom/client`, `react/jsx-runtime`, `dayjs/plugin/utc`).
4. Dev build (`?dev`) khi preview để có thông báo lỗi React đầy đủ; đóng gói cú pháp CDN trong `importmap.ts` để tự fallback từ `esm.sh` sang `cdn.jsdelivr.net` khi CDN chính lỗi/chậm.

### 1.6. `EsmMirror` trong `ac-daemon`

| Endpoint (phục vụ trên `PreviewHost :<preview-port>`) | Chức năng |
| --- | --- |
| `GET /npm/<spec>` | Trả module ESM; cache-first; cache miss → tải từ CDN, viết lại import tuyệt đối của CDN thành `/npm/...` để mọi sub-import đi qua mirror |
| `GET /__ac/lock/resolve?pkg=<name>&range=<semver>` | Tra metadata registry → version chính xác (chỉ gọi từ `web-ui` / daemon nội bộ) |
| `POST /__ac/cache/prefetch` | Tải trước dependency khi mở workspace (chạy nền, Wi-Fi) |
| `DELETE /__ac/cache` | Xóa cache (gọi từ màn hình Storage) |

**Bố cục cache:** `files/cache/npm-esm/index.sqlite` (`url_key → {sha256, size, content_type, last_access, origin_url}`) + `blobs/ab/abcdef…` (content-addressable, dùng chung giữa workspace).

**Chính sách:**
- **Allowlist host:** chỉ `esm.sh`, `cdn.jsdelivr.net`, `unpkg.com`.
- **Integrity:** lần tải đầu ghi SHA-256 vào `index.sqlite`; lần phục vụ sau kiểm tra lại hash blob → sai thì xóa và tải lại.
- **Quota:** mặc định 500 MB, dọn LRU theo `last_access`; không xóa blob đang được lock của workspace mở gần nhất.
- **Offline:** mạng lỗi → phục vụ từ cache; thiếu module → trả `ESM_NOT_CACHED <spec>`.
- **Timeout:** 15 giây mỗi request CDN, tối đa 6 request song song.

### 1.7. Vue 3 SFC, CSS & Tailwind

- **Vue 3 SFC:** `sfc.worker.ts` chạy `parse()` → `compileScript({ id, inlineTemplate: true })` → `compileStyle({ scoped, id })`; `lang="ts"` chuyển qua esbuild transform; map `vue` về bản **runtime-only**.
- **CSS & Tailwind:**
  - `import './x.css'` → module JS chèn `<style>`, viết lại `url()` về `/__ac/asset/<hash>`.
  - `*.module.css` → esbuild `local-css`.
  - Tailwind v4 (`@import "tailwindcss"`) → `@tailwindcss/browser` đóng sẵn trong `assets/`.
  - Tailwind v3 (`@tailwind base;`) → runtime compiler với `theme`/`content` tĩnh (plugin tùy biến / Sass → cảnh báo + đề xuất T1/T2).

### 1.8. Shim preview, vòng phản hồi về Agent & Cô lập bảo mật

- `ac-preview-shim.js` được chèn trước bundle: bắt `error`, `unhandledrejection`, `console.error`/`warn` → gửi qua WebSocket `ws://127.0.0.1:<preview-port>/__ac/events?token=<token>` → `source-map-js` map ngược về `src/...` → đẩy về Agent.
- Sửa file → rebuild → gửi `{"type":"reload"}`; sửa CSS-only → thay `<style>` không reload. React Fast Refresh ngoài phạm vi v1.
- **Cô lập — mọi thứ trang preview cần đều phục vụ trên cùng `preview-port`:** `PreviewHost` bind **cổng TCP riêng trên `127.0.0.1`** (tách origin khỏi `ws_bridge` của `ac-daemon`; kiểm tra `res/xml/network_security_config.xml` cho phép cleartext `127.0.0.1`) và gắn chung router cho `/`, `/bundle/*`, `/__ac/asset/*`, **`/npm/*` (EsmMirror)**, `/__ac/events` (WebSocket). Vì vậy importmap luôn trỏ `http://127.0.0.1:<preview-port>/npm/...`, không bao giờ trỏ sang cổng daemon.
- **Token & API daemon:** cookie `HttpOnly; SameSite=Strict` chứa token phiên cho `PreviewHost`; đồng thời cả HTTP API lẫn WebSocket handshake của `ws_bridge` trong `ac-daemon` bắt buộc kiểm tra Bearer token **và** từ chối mọi request có `Origin` là origin preview.
- **WebView:** tắt `addJavascriptInterface`, `setAllowFileAccess`, `setAllowContentAccess`; chặn điều hướng ra ngoài origin preview (link ngoài → hỏi rồi mở trình duyệt hệ thống).
- **CSP (gửi bằng HTTP header, sinh `nonce` mới mỗi lần tải trang):**
  ```text
  default-src 'self';
  script-src  'self' 'nonce-<n>';
  style-src   'self' 'unsafe-inline';
  img-src     'self' data: blob: https:;
  font-src    'self' data: https:;
  worker-src  'self' blob:;
  connect-src 'self' ws://127.0.0.1:<preview-port> http://127.0.0.1:* https: wss:;
  frame-src   'none'; object-src 'none'; base-uri 'self'
  ```
  - `<script type="importmap">` và `ac-preview-shim.js` (inline) **phải mang `nonce`**, nếu không trình duyệt chặn → preview trắng trang.
  - `style-src 'unsafe-inline'` cần cho CSS chèn runtime (Tailwind browser, `<style scoped>`).
  - `connect-src` mở `http://127.0.0.1:*` + `https:` để app người dùng gọi API backend dev (vd. FastAPI `:8000`) và API thật (cổng `ws_bridge` của daemon vẫn được chặn bằng Bearer token + `Origin` check); bật **"Chặn mạng"** cho workspace → rút còn `'self' ws://127.0.0.1:<preview-port>`.
  - Không bật `'unsafe-eval'` mặc định; thư viện nào cần (hiếm) → bật theo workspace kèm cảnh báo.

### 1.9. Tầng 0B — WASM runtime (Đợt 3)

| Runtime | Gói | Vị trí chạy | Workspace | Ghi chú |
| --- | --- | --- | --- | --- |
| **Python** | Pyodide | Web Worker | Đồng bộ file `.py` + dữ liệu từ `WorkspaceFs` vào FS ảo; ghi ngược file mới/đổi | Chỉ pure-Python / wheel Pyodide; không `subprocess` |
| **Postgres** | PGlite | Web Worker | IndexedDB (`idb://<ws-id>`) + xuất/nhập `.sql` | 1 kết nối, phù hợp học/thử |
| **SQLite** | sql.js | Web Worker | Đọc/ghi `.db` qua `WorkspaceFs` | Ghi file khi đóng phiên hoặc theo lệnh |
| **PHP** | php-wasm | Web Worker | Mount workspace vào FS ảo | Script & app PHP nhỏ; Laravel → T2/T3 |

- Timeout mặc định 60 s (`worker.terminate()`), giới hạn output 1 MB; hiển thị REPL (`python>`, `psql>`) trong tab Terminal và tool `run_wasm` cho Agent.

### 1.10. Kiểm thử & nghiệm thu Tầng 0

| Nhóm | Ca kiểm thử |
| --- | --- |
| **Fixture** (`tests/fixtures/t0/`) | `react-tailwind-lucide` (nhiều component, Tailwind v4), `vue3-setup-pinia-router`, `react-router-zustand-recharts`, `preact-ts`, `static-site`, `nextjs-app` (từ chối có đề xuất) |
| **Hiệu năng** | `detect → first paint` ≤ 2 s (lần đầu có mạng) / ≤ 1 s (cache) trên emulator + 1 máy thật tầm trung |
| **Đúng đắn** | `window.__AC_REACT_COUNT === 1`, không *invalid hook call*; `.wasm` tải thành công trên WebView cũ; importmap + shim vượt CSP không lỗi |
| **Offline & Integrity** | Chế độ máy bay vẫn mở được từ cache; sửa 1 blob → phát hiện sai SHA-256 và tải lại |
| **Phản hồi lỗi & Bảo mật** | Lỗi runtime map đúng dòng gốc, gộp trùng 2 s; preview không gọi được API/`ws_bridge` daemon, WS sai token bị chặn |

---

## Phần 2 — Tầng 1: Fast Native Runtime Pack

### 2.1. Mục tiêu & phạm vi
- **Mục tiêu:** Chạy `git`, `node`, `pnpm`, `python` ở tốc độ native (0% `ptrace`) cho dự án JS/TS/Python trên bản **`sideload`** (`targetSdk = 28`).
- **Hai đường:** `LocalPackBackend` (pack tự build, 1 chạm) và `ExternalTermuxBackend` (tận dụng Termux có sẵn qua `SshCore` hoặc `RUN_COMMAND`).
- **Giới hạn:** Bionic libc → binary `linux-arm64-gnu` không chạy; không có `apt`.

### 2.2. Định dạng Pack & Luồng cài đặt nguyên tử

**Tên file:** `pack-<name>-<version>-<abi>.tar.zst` + `.manifest.json` + `.sig` (Ed25519 trên bytes của `manifest.json`; nhúng **2 public key** `current` + `next` trong APK để xoay vòng).

```json
{
  "format": 1,
  "name": "pack-node",
  "version": "22.12.0-ac1",
  "abi": "arm64-v8a",
  "prefix": "/data/data/dev.androidcode.app.sideload/files/usr",
  "min_app_version": 412,
  "depends": ["pack-base>=1.4"],
  "archive": { "sha256": "9f1c…", "size": 41873920, "uncompressed_size": 162004992 },
  "files_count": 3812,
  "page_size_verified": 16384,
  "provides": ["node", "npm", "npx", "corepack", "pnpm", "esbuild"],
  "created": "2026-12-20T08:00:00Z"
}
```

- **Luồng cài nguyên tử (`pack_installer.rs`):** verify Ed25519 `index.json` + `manifest.json` → kiểm tra `prefix` khớp `applicationId`, `abi`, `depends`, dung lượng trống ≥ 2× `uncompressed_size` → tải `Range` resume + SHA-256 streaming → giải nén vào `files/staging/` (chặn path traversal, bỏ setuid, chặn symlink thoát khỏi prefix) → ghi `files/var/ac-packs/journal.json` → move bản cũ sang `backup/` → rename sang `usr/` → smoke test (`node --version`) → xóa journal & backup. Nếu crash giữa chừng, lần khởi động sau tự đọc journal rollback.
- **Work profile / user phụ:** kiểm tra `Process.myUserHandle()` và đường dẫn thực (`/data/user/<N>/...`); v1 chỉ hỗ trợ user 0 và cảnh báo rõ nếu ở user phụ.
- **Python trong pack:** xem Phụ lục C.7.

### 2.3. Biến môi trường & Pipeline CI (GitHub Actions)

- **Biến môi trường chính:** `PREFIX`, `PATH`, `HOME`, `TMPDIR`, `LD_PRELOAD=$PREFIX/lib/libtermux-exec-ld-preload.so`, `SSL_CERT_FILE`, `ESBUILD_BINARY_PATH=$PREFIX/bin/esbuild`, `PNPM_HOME`, `npm_config_build_from_source=false`, `CARGO_BUILD_JOBS`, `MAKEFLAGS`, `NODE_OPTIONS=--max-old-space-size=<node_heap_mb>`.
- **CI (`.github/workflows/packs.yml`):** matrix `[aarch64, x86_64]`, checkout `termux/termux-packages @ <tag cố định>`, đặt package name `dev.androidcode.app.sideload`, build với `LDFLAGS+=" -Wl,-z,max-page-size=16384"`, kiểm tra `p_align ≥ 16384` trên mọi ELF, smoke test emulator API 28 + API 35, nén `tar --sort=name --mtime=@0 | zstd -19`, ký Ed25519 (khóa lưu GitHub Environment yêu cầu duyệt).

### 2.4. Xử lý gói native `android-arm64` & Chữ ký leo thang sang T2A

| Gói | Xử lý tự động |
| --- | --- |
| `esbuild` | `ESBUILD_BINARY_PATH=$PREFIX/bin/esbuild` |
| `rollup` (Vite ≤ 6) | `.androidcode/overrides.json` → `npm:@rollup/wasm-node@<major>` |
| `rolldown` / `@tailwindcss/oxide` / `lightningcss` | Dùng bản WASM nếu có hoặc đề xuất T2A (**cần kiểm chứng** ở Đợt 0) |
| `sharp`, `better-sqlite3`, `bcrypt`, `prisma`, `playwright` | Đề xuất thay thế thuần JS/WASM hoặc chuyển T2A / T3 |

- **Chữ ký lỗi trên stderr:** `Illegal instruction`, `Cannot find module '@rollup/rollup-android-arm64'`, `No prebuilt binaries found`, `cannot locate symbol`, thiếu `/lib/ld-linux-aarch64.so.1`, `gyp ERR!` → router đề xuất chạy lại trong Debian (T2A) và lưu vào `.androidcode/compat.json`.

### 2.5. `ExternalTermuxBackend` (viết lại thay stub cũ)
- Khai báo `<package android:name="com.termux" />` và `<uses-permission android:name="com.termux.permission.RUN_COMMAND"/>` **chỉ trong `android/app/src/sideload/AndroidManifest.xml`**.
- **Mặc định (SSH qua `SshCore` tới `127.0.0.1:8022`):** hiển thị lệnh copy 1 chạm cài `openssh` + `tmux` + chèn public key → dùng chung `SftpFs` (Remote-first `~/androidcode/projects/<ws>`), PTY `tmux`, `PortForwarder`.
- **Phụ trợ (`RUN_COMMAND` intent):** chỉ dùng kiểm tra trạng thái / khởi động `sshd` khi người dùng bật `allow-external-apps = true`. Chi tiết lệnh và intent xem Phụ lục C.6.

### 2.6. Kiểm thử & nghiệm thu Tầng 1
- Cài 3 pack trên máy sạch; kill giữa lúc giải nén → tự rollback; sai SHA-256 / sai khóa ký / `PrefixMismatch` → từ chối.
- `git clone`, `pnpm create vite` + `pnpm install` + `pnpm dev`, `python -m venv` + FastAPI.
- `pnpm install` trên cùng repo React/Vue nhanh hơn T2A ≥ 3× (cùng máy).
- Termux SSH kết nối ổn định, đổi host key → `HostKeyMismatch`; work profile → cảnh báo đúng.

---

## Phần 3 — Tầng 2: Universal Linux (PRoot + AVF)

### 3.1. Tầng 2A — `ProotLinuxBackend` (`sideload`, Android 9 → 17)

1. **Bố cục lưu trữ:**
   - `files/linux/distros/debian-trixie/rootfs/` + `ac-distro.json`
   - `files/linux/images/sha256-<config-digest>/rootfs/` + `image-config.json` (OCI images)
   - `files/linux/fake-proc/` (`loadavg`, `stat`, `uptime`, `version`, `vmstat`), `files/linux/tmp/`
2. **Lệnh khởi chạy PRoot:** chạy `$NATIVE_LIB_DIR/libproot.so` với `PROOT_LOADER`, `PROOT_TMP_DIR`, `LD_LIBRARY_PATH`, `--kill-on-exit --link2symlink --sysvipc -0 -L --kernel-release=6.1.0-androidcode`, bind `fake-proc/*` và `$WORKSPACE:/workspace`; fallback `PROOT_NO_SECCOMP=1` lưu trong `compat.json`. Lệnh đầy đủ và bảng cờ xem **Phụ lục C.1**.
3. **Thiết lập Debian (`ac-setup-debian.sh`) & `ac-install`:** ghi `/etc/resolv.conf` từ `ConnectivityManager`, cấu hình `APT::Sandbox::User "root";` + bỏ doc/man, cài gói nền và bộ công thức `ac-install <node|python|go|rust|java|php|postgres|redis|bun>` kiểm SHA-256. Script và bảng đầy đủ xem **Phụ lục C.2**.
4. **`OciPuller` thuần Rust (ý tưởng từ `libracoder/kiri`):** kéo token ẩn danh (hoặc auth Keystore) → chọn manifest `linux/arm64/v8` → tải config + layer (resume `Range`, kiểm digest streaming, cache theo digest tại `files/linux/blobs/`) → xử lý `.wh.<name>`, `.wh..wh..opq`, hard link, bỏ device/FIFO/setuid, chặn path traversal → staging rồi rename. Pseudo-code xem **Phụ lục C.3**.
5. **Quản lý tiến trình, RAM, dung lượng & cổng:**
   - Tổng process = `1 (proot tracer) + số process guest`; `ProcessSupervisor` giám sát liên tục.
   - Chạy tuần tự tác vụ `install`/`build` nặng trên cùng workspace; dùng `pnpm --child-concurrency=2` (so sánh `--link2symlink` vs `package-import-method=copy` ở Đợt 0); lưu `node_modules` trong `files/` (cấm `/sdcard`).
   - Kiểm tra dung lượng trống ≥ 2× kích thước ước tính trước khi cài (`StorageLow`; bảng dung lượng xem **Phụ lục C.5**).
   - PRoot dùng chung network namespace với app → dev server lắng nghe `127.0.0.1:<port>` được `PortDetector` phát hiện trực tiếp.

### 3.2. Tầng 2B — `AvfLinuxBackend` (`play` + `sideload`, máy Android 15+ có Linux Terminal)
- **Không điều khiển VM:** app chỉ là SSH client thuần Rust (`SshCore` → `127.0.0.1:2222`), phát hiện qua TCP + xác thực host key đã ghim, hiển thị nút đề xuất cho người dùng xác nhận.
- **Điều kiện sống còn (Go/No-go Đợt 0):** nếu app Terminal hệ thống **không chuyển tiếp được cổng SSH** cho app bên thứ ba, T2B **không khả thi** → rút khỏi lộ trình, chỉ giữ dạng hướng dẫn người dùng tự chạy trong Terminal; xem **Phụ lục C.4**.
- **Lệnh setup copy 1 chạm trong Terminal:** cài `openssh-server` + `tmux`, thêm public key vào `~/.ssh/authorized_keys`, cấu hình `Port 2222` + `PasswordAuthentication no` trong `/etc/ssh/sshd_config.d/androidcode.conf` (chi tiết & vòng đời xem Phụ lục C.4).
- **Workspace:** Remote-first qua `SftpFs` (`~/projects/<ws>`) + `search_text()`/`git_exec()` chạy trong VM; phiên dài bọc trong `tmux`.
- **Docker / `kiri`:** chỉ bật `Capabilities::DOCKER` khi probe chạy thành công `docker run --rm hello-world` trong VM (xác nhận Go/No-go ở Đợt 0).

### 3.3. Kiểm thử & nghiệm thu Tầng 2
- **T2A:** `nativeLibraryDir/libproot.so --version` chạy được trên API 28, 30, 34, 35, 37 & máy 16KB; kéo `debian:trixie-slim` đúng digest (sai digest → `IntegrityFailed`); `apt install`, `pnpm create vite` (React + Vue) có HMR, FastAPI, `go build`, `cargo build`; kiểm chứng whiteout OCI; đếm process đỉnh + cảnh báo + đóng workspace không còn tiến trình con.
- **T2B:** App không có quyền hệ thống kết nối `russh` vào VM qua port forwarding (Pixel Android 16/17); `vite dev` preview được qua forward; probe Docker trả đúng trạng thái; hoạt động trên cả bản `play`.

---

## Phần 4 — Tầng 3: Remote SSH & Cloud Sandbox

### 4.1. `SshCore` thuần Rust (`russh` + `russh-sftp`, dùng chung cho T1-Termux, T2B, T3)
- **Thay thế hoàn toàn `Command::new("ssh")` trong [backends.rs#L656](file:///d:/VibeCodeProject/AndroidCode/rust/crates/ac-backend/src/backends.rs#L656):** biên dịch thẳng `russh` + `russh-sftp` vào `libandroidcode.so` → chạy độc lập trên cả bản `play`.
- **Ghép kênh & bền vững:** 1 kết nối TCP/SSH mỗi host cho nhiều channel (PTY, exec, SFTP, `direct-tcpip`); keepalive 15 s; backoff reconnect 1 → 2 → 5 → 10 → 30 s; tự `tmux attach` sau reconnect.
- **Bảo mật khóa:** sinh khóa Ed25519 trong Rust → mã hóa khóa riêng bằng **AES-256-GCM** với master key trong Android Keystore ([KeystoreSecretStore.kt](file:///d:/VibeCodeProject/AndroidCode/android/app/src/main/java/dev/androidcode/app/core/KeystoreSecretStore.kt)) → lưu blob mã hóa trong `files/secrets/` (`android:allowBackup="false"`). Hỗ trợ nhập khóa OpenSSH và xuất public key.
- **Xác thực host:** TOFU hiển thị fingerprint `SHA256:…` lần đầu → lưu `known_hosts` riêng; đổi khóa → `HostKeyMismatch` **chặn cứng**.

### 4.2. Cấu hình host, Probe năng lực & Tailscale
- Cấu hình lưu tại `files/config/hosts.toml` (chỉ chứa tham chiếu `key_ref = "keystore:ssh/<id>"`, không chứa secret), hỗ trợ `ProxyJump`, `workdir`, `container = "auto | none | docker | podman | kiri"`. Mẫu `hosts.toml` và lệnh probe 1 dòng xem **Phụ lục C.8**.
- **Tailscale:** dùng app Tailscale Android (VPN hệ thống) và hostname MagicDNS trực tiếp; kiểm chứng thêm tương thích Tailscale SSH với `russh`.

### 4.3. `SftpFs`, Đồng bộ Workspace & `PortForwarder`
- **Remote-first (mặc định):** `read` / `write_atomic` (tmp + rename) / `list` (bỏ qua `node_modules`, `.git`, `target`, `.venv`, `dist`) qua `russh-sftp`; `watch()` dùng `inotifywait` hoặc polling `find -newer` 2 s; **`search_text()` dùng `rg`/`grep` và `git_exec()` dùng `git` chạy trực tiếp trên host qua exec channel**.
- **Local-first + Sync (Đợt 3):** so hash theo lô (`sha256sum`) chỉ đẩy file đổi; xung đột giữ bản host + lưu `.conflict-<ts>`.
- **`RemotePortDetector` + `PortForwarder`:** kết hợp parse output dev server + quét định kỳ 3 s (`ss -ltnH` Linux / `lsof` macOS) → mở listener `127.0.0.1:<port>` (ưu tiên giữ cùng số cổng nếu trống) chuyển qua channel `direct-tcpip` → hỗ trợ trọn WebSocket/HMR trên Browser của app.

### 4.4. Container trên host (`docker` / `podman` / `kiri`) & `CloudSandboxBackend`
- Trait `ContainerRuntime` (`None`, `Docker`, `Podman`, `Kiri`) với `ContainerSpec` và trait `CloudSandboxProvider` (`e2b` / `daytona`): chi tiết struct/trait, lệnh container và vòng đời `pause`/`destroy` xem **Phụ lục C.9**.
- Riêng `libracoder/kiri`: kiểm chứng subcommand/API & giấy phép trước khi viết adapter; API key Cloud lưu Keystore; cảnh báo rõ nếu URL preview là công khai.

### 4.5. Kiểm thử & nghiệm thu Tầng 3
- Kết nối Linux (Ubuntu/Debian), macOS, WSL2 qua LAN & Tailscale + ProxyJump; không cần binary `ssh` trên máy (pass trên bản `play`).
- Đổi host key → chặn; khóa riêng không lọt log/backup; mất mạng → reconnect + `tmux` giữ tiến trình.
- Agent sửa file qua `SftpFs`, tìm kiếm bằng `search_text()`, chạy `vite dev` từ xa có WebSocket HMR qua `PortForwarder`; tool chưa `remote_safe` trả đúng `UnsupportedOnRemoteWorkspace`.
- Container Docker cô lập theo workspace; Cloud Sandbox đủ vòng đời `create → exec → pause → resume → destroy`; mạng yếu 3G giả lập (300 ms, 2% loss) vẫn dùng ổn.

---

## Phần 5 — Giao diện, Kiểm thử & Danh mục công việc

### 5.1. Màn hình UI & Tool cho Code Agent / Bots

| Màn hình | Nội dung | Flavor |
| --- | --- | --- |
| **Settings → Runtime Environments** | Trạng thái từng backend (`Ready`/`NeedsSetup`/`Degraded`/`Unreachable`), nút cài/thiết lập, backend mặc định | Ẩn T1/T2A ở `play` |
| **Trình hướng dẫn thiết lập** | Từng bước copy lệnh 1 chạm + kiểm tra tự động (Termux SSH, AVF, Remote SSH, Cloud) | Cả hai |
| **Settings → Hosts** | Thêm/sửa host, fingerprint TOFU, test connection, kết quả probe, copy public key | Cả hai |
| **Settings → Storage** | Dung lượng theo nhóm (rootfs, OCI image, pack, cache ESM, pnpm store, dự án), nút dọn | Cả hai |
| **Thanh workspace & Banner** | Chip backend hiện tại, trạng thái sync, process count / PSS, cổng mở; banner Phantom Killer / StorageLow / đề xuất chuyển tầng | Cả hai |

**Tool chuẩn cho Code Agent & Bots:** `runtime_status()`, `run_command(cmd, cwd, timeout, background)`, `start_service(name)` / `stop_service(name)`, `preview(path?)`, `get_preview_errors(since)`, `install_toolchain(tool, version)`, `suggest_backend(reason)`.

### 5.2. Đo lường (telemetry ẩn danh, opt-in) & Ma trận kiểm thử

- **Chỉ số đo (không thu thập code, tên file, lệnh, hay địa chỉ host):** thời gian preview T0 (lần đầu/cache), tỉ lệ thành công `install` theo chữ ký lỗi, tần suất `process.killed_externally` theo đời Android/OEM, tỉ lệ leo thang tầng, độ ổn định reconnect SSH.

| Thiết bị | T0 | T1 | T2A | T2B | T3 |
| --- | --- | --- | --- | --- | --- |
| Emulator x86_64 API 28 | ✅ | ✅ | ✅ | — | ✅ |
| Emulator API 35 / 16KB | ✅ | ✅ | ✅ | — | ✅ |
| Máy thật 4 GB RAM, Android 12 | ✅ | ✅ | ✅ | — | ✅ |
| Samsung (One UI) / Xiaomi (HyperOS) | ✅ | ✅ | ✅ | — | ✅ |
| Pixel Android 16/17 (Linux Terminal) | ✅ | ✅ | ✅ | ✅ | ✅ |
| Bản `play` | ✅ | ẩn | ẩn | ✅ | ✅ |

### 5.3. Danh mục công việc & ước lượng *(person-week, ước lượng thô cho 1 kỹ sư)*

| Hạng mục | Đợt | Ước lượng |
| --- | --- | --- |
| Đợt 0: Spike kiểm chứng (PRoot Android 17/16KB, `russh` → AVF, đếm process `pnpm` + `vite`, PoC `esbuild-wasm` + `.wasm` MIME, Developer Verification) | 0 | 1–2 |
| Nền tảng: mở rộng tương thích dần `ExecutionBackend`, `WorkspaceFs` + `LocalFs`, `ProjectDetector`, router, `runtime.toml`, cờ `remote_safe` cho `ac-tools` | 1 | 2–3 |
| `ProcessSupervisor` + `EventBus` + schema sự kiện | 1–2 | 1.5–2 |
| T0: `preview-engine` (`esbuild-wasm`, `Transformer`, plugins, `importmap`, shim) | 1 | 3–4 |
| T0: `PreviewHost` (cổng riêng, CSP + nonce) + `EsmMirror` (`index.sqlite`, SHA-256, LRU) + lock resolver | 1 | 2 |
| T0: Vue SFC + Tailwind v3/v4 | 1 | 1.5 |
| T2A: build `libproot.so` 16KB + `useLegacyPackaging` + kiểm thử thiết bị | 2 | 1.5–2 |
| T2A: `ProotLinuxBackend` + setup script + `ac-install` + `OciPuller` | 2 | 4–5 |
| `SshCore` (`russh`, `russh-sftp`, Keystore AES-256-GCM, TOFU `known_hosts`, reconnect) | 2 | 2–3 |
| `SftpFs` (kèm `search_text`/`git_exec` phía server) + chuyển dần `ac-tools` + `PortForwarder` + `RemotePortDetector` | 2 | 2.5–3 |
| T2B: luồng thiết lập AVF + probe; T3: UI Hosts + container runtime | 2–3 | 3 |
| T0B: Pyodide + PGlite + sql.js (+ php-wasm) | 3 | 2–3 |
| T3: Cloud adapter (Daytona/E2B) + Local-first Sync | 3 | 4–5 |
| T1: CI pack (`dev.androidcode.app.sideload`) + `pack_installer` journal/rollback + `ExternalTermuxBackend` (SSH/`RUN_COMMAND` tách manifest sideload) | 4 | 4–5 |
| UI: Runtime Environments / Storage / Setup Wizards / Banners | 1–4 | 3–4 |
| **Tổng (gồm Đợt 0)** | | **~38–53 person-week** *(+20–30% dự phòng tương thích OEM)* |

### 5.4. Bảng rủi ro kỹ thuật & giảm thiểu

| Rủi ro | Tầng | Mức | Giảm thiểu |
| --- | --- | --- | --- |
| CDN ESM thay đổi / chậm | T0 | Trung bình | Abstraction CDN trong `importmap.ts` (≥ 2 CDN fallback), cache bất biến SHA-256 |
| `.wasm` lỗi `instantiateStreaming` trên WebViewAssetLoader | T0 | Thấp | Đặt MIME `application/wasm` + fallback `WebAssembly.compile(ArrayBuffer)` |
| Gói npm thiếu binding `android-arm64` | T1 | Cao | Override WASM, leo thang có xác nhận sang T2A, bảng chữ ký lỗi |
| Chi phí bảo trì CI pack (CVE, Node/Python mới) | T1 | Cao | Đẩy xuống Đợt 4, CI tự động + lịch cố định |
| PRoot không ổn định trên Android 17 / máy 16KB | T2A | Cao | Đợt 0 Go/No-go trên máy thật, theo dõi upstream `termux/proot` |
| Phantom Process Killer giết tiến trình | T1/T2A | Cao | `ProcessSupervisor`, `--child-concurrency=2` / `CARGO_BUILD_JOBS=2`, hướng dẫn tắt giới hạn, đề xuất T3 |
| App thường không kết nối được VM AVF | T2B | Cao | Đợt 0 Go/No-go; nếu No-go → rút T2B, dùng T3 thay thế |
| 34 chỗ `std::fs`/`tokio::fs` + `WalkBuilder`/`Command::new` trong `ac-tools` đọc/ghi nhầm cục bộ khi workspace ở xa | T2B/T3 | Cao | Chạy `search_text()` & `git_exec()` phía host; chuyển dần sang `WorkspaceFs`/`spawn()`; chặn bằng `remote_safe` + `UnsupportedOnRemoteWorkspace` + lint CI |
| Android Developer Verification ảnh hưởng cài `sideload` | T1/T2A | Cao | Hoàn tất xác minh & đăng ký `applicationId` + khóa ký sớm ở Đợt 0; bản `play` + T3 là dự phòng |

---

## Phụ lục C — Chi tiết triển khai tham chiếu

> Chi tiết đủ để code trực tiếp; Phần 1–4 là bản tóm tắt. Mọi chỗ ghi **cần kiểm chứng** vẫn giữ nguyên hiệu lực.

### C.1. Lệnh khởi chạy PRoot & giải thích cờ

```bash
PROOT_LOADER="$NATIVE_LIB_DIR/libproot-loader.so" \
PROOT_TMP_DIR="$FILES/linux/tmp" \
LD_LIBRARY_PATH="$NATIVE_LIB_DIR" \
"$NATIVE_LIB_DIR/libproot.so" \
  --kill-on-exit \
  --link2symlink \
  --sysvipc \
  -0 \
  -L \
  --kernel-release=6.1.0-androidcode \
  -r "$ROOTFS" \
  -b /dev -b /proc -b /sys \
  -b /dev/urandom:/dev/random \
  -b "$FILES/linux/tmp:/dev/shm" \
  -b "$FILES/linux/fake-proc/loadavg:/proc/loadavg" \
  -b "$FILES/linux/fake-proc/stat:/proc/stat" \
  -b "$FILES/linux/fake-proc/uptime:/proc/uptime" \
  -b "$FILES/linux/fake-proc/version:/proc/version" \
  -b "$FILES/linux/fake-proc/vmstat:/proc/vmstat" \
  -b "$WORKSPACE:/workspace" \
  -w /workspace \
  /usr/bin/env -i \
    HOME=/root USER=root TERM=xterm-256color LANG=C.UTF-8 \
    PATH=/usr/local/bin:/usr/bin:/bin:/usr/local/sbin:/usr/sbin:/sbin \
    TMPDIR=/tmp \
    <env từ runtime.toml + image-config + limits> \
    /bin/bash -l
```

| Cờ | Lý do |
| --- | --- |
| `--kill-on-exit` | Thoát PRoot thì giết toàn bộ tiến trình guest → không để process mồ côi bị tính vào Phantom Killer |
| `--link2symlink` | Android chặn `link()` trong dữ liệu app; giả lập hard link (cần cho `dpkg`, `git`, `pnpm`) |
| `--sysvipc` | Giả lập System V IPC (Postgres, một số công cụ build cần) |
| `-0` | Giả root (`apt`, `dpkg` yêu cầu uid 0) |
| `-L` | Sửa lỗi lstat/symlink cho một số trường hợp |
| `fake-proc/*` | Android hạn chế đọc một số file `/proc` → `top`, `node os.loadavg()`, `ps` lỗi nếu không giả lập |
| `LD_LIBRARY_PATH` | `libproot.so` cần `libtalloc.so` cùng thư mục |

- **Fallback tương thích:** nếu khởi chạy lỗi trên một số kernel → thử lại với `PROOT_NO_SECCOMP=1` (tắt tăng tốc seccomp, chậm hơn) và ghi vào `compat.json` theo model máy.
- Cờ chính xác **cần đối chiếu** với phiên bản `termux/proot` đã build (một số cờ chỉ có ở fork Termux).

### C.2. Script `ac-setup-debian.sh` & bảng `ac-install`

**Script thiết lập** (`ac-setup-debian.sh`, chạy một lần trong PRoot, có version để chạy lại khi cập nhật):

```bash
set -euo pipefail
# 1. DNS & hosts: Android không có /etc/resolv.conf → app ghi từ ConnectivityManager.getLinkProperties().dnsServers
cat > /etc/resolv.conf <<'EOF'
nameserver <dns-1-từ-Android>
nameserver 1.1.1.1
EOF
printf '127.0.0.1 localhost\n::1 localhost\n' > /etc/hosts

# 2. apt trong PRoot: tắt hạ quyền sang user _apt (không hoạt động dưới PRoot)
echo 'APT::Sandbox::User "root";' > /etc/apt/apt.conf.d/01-androidcode-sandbox
# 3. Giảm dung lượng: không cài doc/man/locale thừa
cat > /etc/dpkg/dpkg.cfg.d/01-androidcode-nodoc <<'EOF'
path-exclude /usr/share/doc/*
path-exclude /usr/share/man/*
path-exclude /usr/share/info/*
EOF
# 4. Gói nền
apt-get update
apt-get install -y --no-install-recommends ca-certificates curl git openssh-client \
  procps less nano xz-utils unzip tmux
# 5. Đánh dấu hoàn tất
echo '{"setup_version": 3}' > /etc/androidcode-setup.json
```

#### Công thức cài toolchain (`ac-install`)

Lệnh tiện ích `ac-install <tool> [version]` (script trong rootfs) để Agent/Bots và người dùng cài toolchain thống nhất, có kiểm tra checksum:

| Tool | Nguồn | Ghi chú |
| --- | --- | --- |
| `node 22` | Tarball chính thức `node-v22.x-linux-arm64.tar.xz` + kiểm `SHASUMS256.txt` | Cài vào `/opt/node-22`, symlink `/usr/local/bin`; `corepack enable` cho `pnpm` |
| `python` | `apt install python3 python3-venv python3-pip` (hoặc `uv` cho phiên bản khác) | Wheel `manylinux_aarch64` dùng được |
| `go 1.23` | Tarball chính thức `go1.23.x.linux-arm64.tar.gz` + SHA-256 | `GOFLAGS=-p=<jobs>` |
| `rust` | `rustup` (`aarch64-unknown-linux-gnu`) | `CARGO_BUILD_JOBS=<jobs>`; build lớn rất chậm → khuyến nghị T3 |
| `java 21` | `apt install openjdk-21-jdk-headless` | JVM tốn RAM; đặt `-Xmx` theo giới hạn |
| `php` | `apt install php-cli php-mbstring php-xml composer` | |
| `postgres`, `redis` | `apt install postgresql redis-server` | Chạy dạng service trong `services.toml`, bind `127.0.0.1` |
| `bun` | Release chính thức `bun-linux-aarch64` | **Cần kiểm chứng** dưới PRoot |

### C.3. Pseudo-code `OciPuller`

```text
pull("docker.io/library/node:22-slim", platform = linux/arm64/v8):
  1. Auth: GET https://auth.docker.io/token?service=registry.docker.io&scope=repository:library/node:pull  (ẩn danh)
  2. GET /v2/library/node/manifests/22-slim
       Accept: application/vnd.oci.image.index.v1+json, application/vnd.docker.distribution.manifest.list.v2+json,
               application/vnd.oci.image.manifest.v1+json, application/vnd.docker.distribution.manifest.v2+json
  3. Nếu là index → chọn manifest có platform {os: linux, architecture: arm64, variant: v8|∅}
  4. GET config blob → kiểm sha256 == digest → lưu image-config.json (Env, WorkingDir, Cmd, User)
  5. Với mỗi layer (theo thứ tự):
       GET blob (resume Range) → sha256 streaming == digest → giải nén gzip/zstd → áp dụng tar:
         - ".wh.<name>"        → xóa <name> trong rootfs
         - ".wh..wh..opq"      → xóa toàn bộ nội dung thư mục hiện có trước khi áp layer
         - hard link           → copy file (hoặc symlink nếu dùng --link2symlink)
         - thiết bị/FIFO        → bỏ qua
         - setuid/setgid       → bỏ bit
         - đường dẫn tuyệt đối/".." → chặn (path traversal)
  6. Ghi rootfs vào images/sha256-<config-digest>/ (staging rồi rename)
```

- **Cache layer** theo digest để nhiều image dùng chung base layer không tải lại (lưu `files/linux/blobs/`), dọn khi không image nào tham chiếu.
- **Giới hạn:** Docker Hub giới hạn số lần pull ẩn danh → hiển thị lỗi rõ ràng, hỗ trợ đăng nhập tùy chọn (token lưu Keystore), hỗ trợ GHCR/mirror.
- Không chạy `ENTRYPOINT`/`CMD` tự động; dùng `Env` + `WorkingDir` làm môi trường mặc định của shell.

### C.4. Luồng kết nối AVF, lệnh trong VM & vòng đời

```mermaid
sequenceDiagram
  participant U as Người dùng
  participant APP as AndroidCode
  participant TERM as App Terminal (hệ thống)
  participant VM as Debian VM
  U->>TERM: Bật "Linux development environment", mở Terminal
  APP->>U: Hiển thị lệnh cài sshd + public key (copy 1 chạm)
  U->>VM: Dán lệnh (cài openssh-server, authorized_keys, sshd cổng 2222)
  VM-->>TERM: Cổng 2222 đang lắng nghe
  TERM->>U: Hỏi cho phép chuyển tiếp cổng (port forwarding)
  U->>TERM: Cho phép
  APP->>VM: SSH 127.0.0.1:2222 (ghim host key)
  APP->>VM: SFTP / exec / PTY (Remote-first: ~/projects/<ws>)
  VM-->>APP: Dev server mở :5173 → Terminal chuyển tiếp → WebView mở 127.0.0.1:5173
```

> Toàn bộ hành vi port forwarding của app Terminal (tự động hay hỏi từng cổng, cổng thấp hơn 1024 có được không, VM có tiếp tục chạy khi Terminal ở nền không) **cần kiểm chứng** trên Android 16/17 ở Đợt 0. Nếu không chuyển tiếp được cổng SSH → T2B **không khả thi** cho app bên thứ ba và chỉ còn là "hướng dẫn người dùng tự chạy".

#### Lệnh thiết lập trong VM

```bash
sudo apt-get update && sudo apt-get install -y openssh-server tmux && \
mkdir -p ~/.ssh && echo 'ssh-ed25519 AAAA… androidcode-avf' >> ~/.ssh/authorized_keys && \
chmod 700 ~/.ssh && chmod 600 ~/.ssh/authorized_keys && \
printf 'Port 2222\nPasswordAuthentication no\nListenAddress 0.0.0.0\n' | sudo tee /etc/ssh/sshd_config.d/androidcode.conf && \
sudo systemctl enable --now ssh && sudo systemctl restart ssh
```

- `ListenAddress` cần lắng nghe trên interface mà Terminal chuyển tiếp (**cần kiểm chứng**: có thể chỉ cần `127.0.0.1` trong VM).
- `PasswordAuthentication no` → chỉ khóa của AndroidCode vào được.

#### Phát hiện & vòng đời

- `probe_backends()`: thử TCP `127.0.0.1:2222` (timeout 500 ms) → nếu mở, SSH handshake và so host key đã ghim → `Ready`; không mở → `NeedsSetup` (lần đầu) hoặc `Unreachable` (đã từng thiết lập).
- `Unreachable` → nút **"Mở Terminal"** (intent mở app Terminal hệ thống — tên package/activity **cần kiểm chứng** theo từng bản Android) + tự thử lại mỗi 5 s trong 1 phút.
- Phiên dài chạy trong `tmux` trong VM → mất kết nối không mất tiến trình; kết nối lại thì `tmux attach`.
- Keepalive SSH 15 s; mất 3 lần liên tiếp → `backend.status_changed: unreachable`.

### C.5. Bảng dung lượng Tầng 2A *(ước lượng)*

| Thành phần | Dung lượng |
| --- | --- |
| Debian slim sau thiết lập | 150–250 MB |
| + Node 22 + pnpm | +150 MB |
| + Python venv có FastAPI | +80 MB |
| + Go toolchain | +300 MB |
| + Rust toolchain | +800 MB – 1.2 GB |
| Mỗi dự án JS (`node_modules`) | 200–800 MB |

Kiểm tra dung lượng trống **trước** mỗi lần cài (≥ 2× kích thước ước tính) → không đủ thì `StorageLow`.

### C.6. `ExternalTermuxBackend` — chi tiết lệnh & `RUN_COMMAND`

**Cơ chế (a) — SSH tới `sshd` của Termux (mặc định):**
1. App tạo khóa Ed25519 riêng cho Termux, hiển thị lệnh 1 chạm (copy vào Termux):
   ```bash
   pkg install -y openssh tmux && mkdir -p ~/.ssh && \
   echo 'ssh-ed25519 AAAA… androidcode' >> ~/.ssh/authorized_keys && \
   chmod 600 ~/.ssh/authorized_keys && sshd
   ```
2. App kết nối `127.0.0.1:8022` (user tùy ý — sshd của Termux không kiểm tra user), ghim host key lần đầu.
3. Workspace ở chế độ **Remote-first**: `~/androidcode/projects/<ws>` trong Termux; Agent/Bots đọc ghi qua SFTP (dùng lại toàn bộ `SftpFs` của T3).
4. Phiên dài chạy trong `tmux` để sống sót khi AndroidCode bị dừng.
5. Nhắc người dùng: Termux cần được loại khỏi tối ưu pin và bật wake-lock (`termux-wake-lock`) khi chạy tác vụ dài.

**Cơ chế (b) — Intent `com.termux.RUN_COMMAND` (lệnh một lần):**
- Khai báo `<uses-permission android:name="com.termux.permission.RUN_COMMAND"/>` (chỉ trong `src/sideload/AndroidManifest.xml`); người dùng phải cấp quyền và đặt `allow-external-apps = true` trong `~/.termux/termux.properties`.
- Gửi `com.termux.RUN_COMMAND_PATH`, `RUN_COMMAND_ARGUMENTS`, `RUN_COMMAND_WORKDIR`, `RUN_COMMAND_BACKGROUND=true` + `PendingIntent` nhận kết quả (stdout/stderr/exit code có giới hạn kích thước).
- Dùng cho: kiểm tra phiên bản, `sshd` tự khởi động khi chưa chạy (`RUN_COMMAND_PATH=$PREFIX/bin/sshd`). Không dùng cho PTY tương tác.

> Termux bản F-Droid/GitHub và bản trên Google Play khác nhau về hành vi/phiên bản — **cần kiểm chứng** cả hai; ghi rõ bản được hỗ trợ trong hướng dẫn.

### C.7. Python trong pack

- `pip` cài wheel pure-Python bình thường; wheel có extension C → pip build từ nguồn → cần `clang` (gói `pack-build` tùy chọn, *giai đoạn sau*) hoặc chuyển T2A.
- Khuyến nghị tạo venv trong workspace: `python -m venv .venv` (bộ nhớ nội bộ).
- Gói phổ biến cần native (`numpy`, `pandas`, `pydantic-core`, `uvloop`) → **cần kiểm chứng** khả năng có wheel/gói Termux tương ứng; nếu không, ghi trong bảng tương thích và đề xuất T2A.

### C.8. `hosts.toml` & lệnh probe host

```toml
# files/config/hosts.toml  (không chứa bí mật)
[[host]]
id          = "pc-home"
label       = "PC ở nhà"
address     = "my-pc.tailnet-name.ts.net"   # hoặc IP / domain
port        = 22
user        = "dev"
key_ref     = "keystore:ssh/pc-home"         # tham chiếu khóa trong SecretStore
jump        = ""                             # tùy chọn: ProxyJump qua host khác
workdir     = "~/androidcode/projects"
container   = "auto"                         # auto | none | docker | podman | kiri
```

**Tailscale:** người dùng cài app Tailscale cho Android (VPN của hệ thống) → AndroidCode chỉ cần dùng hostname MagicDNS như mạng bình thường; không tích hợp SDK Tailscale ở v1. Hỗ trợ thêm Tailscale SSH (xác thực do Tailscale quản lý) nếu host bật — **cần kiểm chứng** tương thích với `russh`.

#### Probe năng lực host

Khi thêm host / mở workspace, chạy một lệnh probe duy nhất qua exec channel:

```bash
sh -c 'echo "os=$(uname -s) arch=$(uname -m)"; \
  for t in git node pnpm bun python3 go cargo java php docker podman kiri tmux nvidia-smi; do \
    p=$(command -v $t 2>/dev/null) && echo "tool=$t path=$p"; done; \
  docker info --format "docker_ok={{.ServerVersion}}" 2>/dev/null; \
  df -Pk "$HOME" | tail -1 | awk "{print \"disk_free_kb=\"\$4}"; \
  nproc 2>/dev/null | sed "s/^/cpus=/"'
```

Kết quả → `Capabilities` của host (ví dụ có `docker_ok` → `DOCKER`; có `nvidia-smi` → `GPU`) và hiển thị trong màn hình Host. Thiếu `tmux` → gợi ý cài để có phiên bền.

### C.9. `ContainerSpec` & `CloudSandboxProvider`

Trait trừu tượng để không khóa vào một runtime:

```rust
pub enum ContainerRuntime { None, Docker, Podman, Kiri }

pub struct ContainerSpec {
    pub image: String,              // "node:22", "python:3.12"
    pub workdir_bind: String,       // "<workdir>/<ws>:/workspace"
    pub ports: Vec<u16>,            // publish 127.0.0.1:<p>:<p>
    pub env: BTreeMap<String, String>,
    pub cpu_limit: Option<f32>,
    pub mem_limit_mb: Option<u32>,
    pub network: NetworkPolicy,     // Default | None
}
```

| Runtime | Lệnh tạo container (ví dụ) |
| --- | --- |
| Docker / Podman | `docker run -d --name ac-<ws> -v <workdir>/<ws>:/workspace -w /workspace -p 127.0.0.1:5173:5173 --cpus 2 --memory 2g <image> sleep infinity`, sau đó `docker exec -it ac-<ws> bash` cho PTY |
| `kiri` | Subcommand / API tương đương — **cần kiểm chứng** từ repo `libracoder/kiri` (tên lệnh, cách bind thư mục, publish cổng, giấy phép) trước khi viết adapter |

- `container = "auto"`: dùng container nếu dự án có `Dockerfile`/`devcontainer.json` hoặc người dùng bật "Cô lập workspace"; ngược lại chạy thẳng trên host.
- Có `.devcontainer/devcontainer.json` → đọc `image` / `forwardPorts` / `postCreateCommand` (hỗ trợ tập con, *giai đoạn sau*).

#### `CloudSandboxBackend`

```rust
#[async_trait::async_trait]
pub trait CloudSandboxProvider: Send + Sync {
    fn id(&self) -> &'static str;                                   // "e2b" | "daytona"
    async fn create(&self, spec: &SandboxSpec) -> Result<SandboxId, CloudError>;
    async fn resume(&self, id: &SandboxId) -> Result<(), CloudError>;
    async fn pause(&self, id: &SandboxId) -> Result<(), CloudError>;  // khi rảnh, tiết kiệm chi phí
    async fn destroy(&self, id: &SandboxId) -> Result<(), CloudError>;
    async fn exec(&self, id: &SandboxId, req: SpawnRequest) -> Result<ProcessHandle, CloudError>;
    fn fs(&self, id: &SandboxId) -> Arc<dyn WorkspaceFs>;
    async fn expose_port(&self, id: &SandboxId, port: u16) -> Result<PublicOrTunnelUrl, CloudError>;
}
```

- **E2B / Daytona:** gọi qua API của nhà cung cấp bằng API key người dùng nhập (lưu SecretStore). Mỗi nhà cung cấp có cách cấp URL preview cho cổng riêng — adapter chuẩn hóa thành `expose_port`. Chi tiết endpoint / SDK **cần kiểm chứng** với tài liệu hiện hành của từng bên.
- **Vòng đời & chi phí:** tự `pause` sau 15 phút không hoạt động (cấu hình được); hiển thị trạng thái + ước tính thời gian chạy trong phiên; nút "Hủy sandbox" xóa dữ liệu.
- **Dữ liệu:** workspace nằm trong sandbox (Remote-first); khuyến nghị đẩy git thường xuyên; cảnh báo khi sandbox sắp bị nhà cung cấp xóa theo chính sách lưu trữ.
- **Preview URL công khai:** nếu nhà cung cấp cấp URL công khai, cảnh báo người dùng rằng ai có link đều mở được; ưu tiên cơ chế có token nếu có.


## Phụ lục D — Nhật ký thay đổi v1.1 → v1.2 (hiện trạng sau Đợt 0–4)

Ngày: 2026-12-18. Căn cứ: `.agent/DECISIONS.md` (D-021, D-031, D-032, D-033), `.agent/tasks.yaml`, `FINAL_REPORT.md`. Khi mục bên dưới mâu thuẫn với phần thân tài liệu, mục này thắng.

| # | Thay đổi | Mục bị ảnh hưởng | Căn cứ |
| --- | --- | --- | --- |
| 1 | `AvfLinuxBackend` và `CloudSandboxProvider`/`CloudFs` hoãn khỏi v1: giữ trait và enum, không có provider; UI ẩn Cloud, AVF báo `Unavailable` kèm lý do. Các đoạn mô tả luồng AVF (C.4) và Cloud (C.9) là thiết kế tham chiếu cho v2, không phải hiện trạng | Phần 3 (AVF), Phần 4.4, C.4, C.9 | D-031 C1/C6 |
| 2 | `ProotLinuxBackend` đã triển khai (`proot.rs`: layout launch, fake /proc, `ac-setup-debian.sh`, `ac-install` kiểm SHA-256, fallback `PROOT_NO_SECCOMP`, fail-closed ở play); `BackendKind::ProotLinux` chỉ được router chọn sau `set_proot_linux(Some(..))` | Phần 3, C.1, C.2 | P2-06 |
| 3 | `OciPuller` đã triển khai thuần Rust (`oci/`: Range resume, digest streaming, whiteout, chặn path traversal, staging rồi rename) nhưng chưa có caller production | Phần 3, C.3 | P2-07, `FINAL_REPORT.md` mục 4 |
| 4 | 6 file `libproot*`/`libtalloc*` (+ `libandroid-shmem`) nằm trong `src/sideload/jniLibs/`; bản play bị cấm bởi `check-play-compliance.ps1` | Phần 3, mục 0.4 | D-033 |
| 5 | `WorkspaceFs` đã chuyển trong `ac-tools`; `SshCore`, `PortForwarder`, `SftpFs::search_text`/`git_exec` đã có test với Docker sshd thật | Phần 0.3, Phần 4 | P2-01..P2-04 |
| 6 | `ContainerRuntime` chỉ hỗ trợ `Docker` (đã test thật) và `Podman` (chưa thử); `Kiri` không có adapter, `pull_command` trả lệnh rỗng và fail-closed; `ContainerHost` chưa có caller production | 4.4, C.9 | P3-01, D-031 C8 |
| 7 | Bỏ `php-wasm` khỏi Tầng 0B; Python (Pyodide), Postgres (PGlite), SQLite (sql.js) đã chạy trong WebView | Phần 0 (bảng tầng), 489, 667 | D-031 C7, P3-03 |
| 8 | Sync Local-first: `plan_sync` thuần, hash host theo lô (`sha256sum`/`shasum`), xung đột giữ bản host và lưu `<path>.conflict-<unix_ms>` | 4.5 | P3-04 |
| 9 | `pack_installer` mới (`AtomicPackInstaller`, `PackKeys`): journal, backup, rollback, 2 khóa Ed25519, `PrefixMismatch`, `SecondaryUser`, refcount file chung. Cảnh báo user phụ phía Kotlin chưa có | 2.6, Đợt 4 | P4-01 |
| 10 | Termux 8022 qua `SshCore` và `RUN_COMMAND` đã chạy trên Termux thật (v0.119.0-beta.3, SHA-256 khớp); quyền và `<queries>` chỉ ở `src/sideload/AndroidManifest.xml` | Đợt 4 | P4-03 |
| 11 | Leo thang sang ProotLinux khi khớp chữ ký lỗi glibc: hàm có và test, chưa nối vào router chạy thật | 2.6 | P4-04 |
| 12 | BUG-9 (S3): `ToolDispatcher::new` giữ nguyên cho v1; BUG-10: baseline clippy/fmt chấp nhận, cổng chỉ chặn lỗi mới | 0.3 | D-031, D-033 |

