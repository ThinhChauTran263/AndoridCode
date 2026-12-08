# AndroidCode — Kiến trúc Hệ thống & Kế hoạch Triển khai Tổng thể (Master Plan)

> Tài liệu này nâng cấp nghiên cứu nền tảng trong [AndroidCode-Kien-truc-ky-thuat.md](file:///D:/VibeCodeProject/AndroidCode/AndroidCode-Kien-truc-ky-thuat.md) thành một thiết kế kiến trúc cấp production và lộ trình triển khai chi tiết từ Phase 0 đến phát hành. Mọi quyết định kỹ thuật đều dựa trên ràng buộc vật lý của Android 12–17 (AOSP, Bionic, SELinux, 16 KB page size, LMK, Phantom Process Killer), vòng đời ứng dụng di động và chi phí vận hành thực tế cho đội ngũ tinh gọn.

## Mục lục

- [1. Tóm tắt điều hành & 10 Quyết định Kiến trúc Bất biến (ADRs)](#1-tóm-tắt-điều-hành--10-quyết-định-kiến-trúc-bất-biến-adrs)
- [2. Kiến trúc Hệ thống & Tô-pô Tiến trình](#2-kiến-trúc-hệ-thống--tô-pô-tiến-trình)
  - [2.1. Sơ đồ kiến trúc tổng thể](#21-sơ-đồ-kiến-trúc-tổng-thể)
  - [2.2. Ma trận phục hồi lỗi & vòng đời di động](#22-ma-trận-phục-hồi-lỗi--vòng-đời-di-động)
  - [2.3. Ngân sách tài nguyên Mobile (RAM / CPU / Nhiệt / Pin)](#23-ngân-sách-tài-nguyên-mobile-ram--cpu--nhiệt--pin)
- [3. Thiết kế Chi tiết Từng Phân hệ](#3-thiết-kế-chi-tiết-từng-phân-hệ)
  - [3.1. Giao thức IPC `:ui` ↔ `:core` và Kênh truyền PTY Zero-Copy](#31-giao-thức-ipc-ui--core-và-kênh-truyền-pty-zero-copy)
  - [3.2. Cấu trúc Monorepo & 12 Crate Rust lõi](#32-cấu-trúc-monorepo--12-crate-rust-lõi)
  - [3.3. Lõi Agent, Persistence, Compaction & Checkpoint Rollback](#33-lõi-agent-persistence-compaction--checkpoint-rollback)
  - [3.4. Provider Layer, TLS Android 14+ & Bảo mật Secret](#34-provider-layer-tls-android-14--bảo-mật-secret)
  - [3.5. Userland, Curated Runtime Packs & Bẫy `android-arm64`](#35-userland-curated-runtime-packs--bẫy-android-arm64)
  - [3.6. LSP Multiplexer & WebView-to-Agent Feedback Loop](#36-lsp-multiplexer--webview-to-agent-feedback-loop)
  - [3.7. Trải nghiệm UI/UX Mobile-First (Kotlin + Compose)](#37-trải-nghiệm-uiux-mobile-first-kotlin--compose)
- [4. Mô hình An ninh & Tuân thủ Giấy phép](#4-mô-hình-an-ninh--tuân-thủ-giấy-phép)
- [5. Lộ trình Triển khai Chi tiết (Phase 0 → Phase 4)](#5-lộ-trình-triển-khai-chi-tiết-phase-0--phase-4)
- [6. Chiến lược Kiểm thử, Eval & CI/CD](#6-chiến-lược-kiểm-thử-eval--cicd)
- [7. Các Quyết định Đã Chốt & Kỷ luật Dự án](#7-các-quyết-định-đã-chốt--kỷ-luật-dự-án)

---

## 1. Tóm tắt điều hành & 10 Quyết định Kiến trúc Bất biến (ADRs)

Thiết kế gốc đã đi đúng ở quyết định quan trọng nhất: **loại bỏ sidecar Bun/opencode, viết lõi agent bằng Rust**. Để biến thiết kế đó thành sản phẩm sống sót được ngoài đời thực trên Android, toàn bộ hệ thống xoay quanh 10 quyết định kiến trúc sau:

| ID | Quyết định | Lý do kỹ thuật & Phương án bị loại |
| --- | --- | --- |
| **ADR-01** | **Tách 3 vùng tiến trình**: `:ui` (Compose/Sora/WebView) ↔ `:core` (`ForegroundService` với `android:process=":core"` nạp `libandroidcode.so`) → `userland` spawn qua **`libandroidcode_pty_helper.so` bằng `posix_spawn`**. | Loại phương án nạp `.so` chung tiến trình UI (UI/WebView OOM sẽ giết luôn agent & dev server; `fork()` trong tiến trình có ART JVM + Tokio gây deadlock lock `malloc`/Scudo). Loại luôn phương án chạy `cored` như tiến trình con thuần túy (vì sẽ bị tính là *phantom process*). `android:process=":core"` là tiến trình quản lý chính thức của `ActivityManager`, **miễn nhiễm hoàn toàn với Phantom Process Killer**. |
| **ADR-02** | **IPC qua Unix Domain Socket (`files/run/core.sock`, `0600` + `SO_PEERCRED`) dùng Protobuf length-prefixed (`prost` Rust + Square `Wire` Kotlin) + truyền PTY `fd` bằng `SCM_RIGHTS`**. | Loại UniFFI/JNA cho mặt điều khiển & hot path (tránh phụ thuộc JNA `.aar`, serialize lặp qua 2 ranh giới tiến trình, và nút thắt PTY stream). Loại Binder/AIDL cho payload lớn (giới hạn buffer giao dịch 1 MB). `:core` Kotlin chỉ gọi đúng ~5 hàm JNI mỏng để khởi động/đóng server Rust. Đồng thời toàn bộ `ac-daemon` biên dịch được thành binary `androidcode-cored` chạy trực tiếp trên PC để test nhanh và tái dùng làm Remote SSH server. |
| **ADR-03** | **Một xương sống agent duy nhất theo mô hình `SQ`/`EQ` (Submission Queue / Event Queue) + `ToolOrchestrator` kiểu `codex-rs`**. | Loại phương án ghép cơ học 4 kiến trúc (`opencode` + `ZCode` + `Kiro Crew` + `codex-rs`). Mọi lệnh đi vào `SQ`, mọi trạng thái streaming/tool/diff/approval chảy ra `EQ` có `seq_id` tuần tự để UI nối lại không mất dữ liệu. Chỉ port **tính năng** (`SKILL.md`, compaction, `/goal`, lessons) lên trên event loop thống nhất này. |
| **ADR-04** | **Đặt trait `ExecutionBackend` ngay từ Phase 1 + Build 2 Flavor APK (`sideload` targetSdk 28 ưu tiên Phase 1 và `play` targetSdk 35+ ở Phase 3)**. | Gồm 4 backend: `LocalPackBackend` (sideload, targetSdk 28 — ưu tiên Phase 1), `ExternalTermuxBackend`, `AvfLinuxBackend` (Android 15/16 Linux Terminal VM Debian + `kiri`, không cần root/Termux), và `RemoteSshBackend` (VPS/PC + `kiri` container sandbox, 100% hợp lệ Google Play targetSdk 35+). |
| **ADR-05** | **Curated Runtime Packs đóng băng (tarball ký Ed25519 + SHA-256) thay vì vận hành full `apt` distro ở Phase 1; bắt buộc nhúng `libtermux-exec-ld-preload.so`**. | `build-bootstraps.sh` chỉ có công cụ tối thiểu, tự host full `apt` repo với prefix riêng là hố đen bảo trì. Phase 1 chỉ build CI 3 gói đóng băng (`base`, `node`, `python`). Bắt buộc inject `LD_PRELOAD=$PREFIX/lib/libtermux-exec-ld-preload.so` cho tiến trình con userland để viết lại shebang `#!/usr/bin/env` và `#!/bin/sh`. |
| **ADR-06** | **SQLite WAL (`rusqlite` bundled) + Snapshot/Checkpoint Diff ngay từ Phase 1**. | Điện thoại liên tục chuyển nền, đổi 4G↔Wi-Fi, bị OS thu hồi Activity. Mọi event `EQ`, pending approval, và snapshot trước mỗi turn sửa file đều lưu xuống SQLite/shadow git tree để: (1) khôi phục phiên tức thì sau reconnect, (2) **1-tap Diff Review & Rollback** trên màn hình nhỏ. |
| **ADR-07** | **Provider Layer chuẩn hóa (tích hợp trước API Provider trích xuất chính xác từ ZCode, sau đó ghép hợp đồng GraphRAG-AI) trên `reqwest` + `rustls`/`ring` + `webpki-roots` kết hợp export `AndroidCAStore` in-memory**. | Mọi code trích xuất từ `RepoPhanTich/` được copy/port chính xác vào thư mục riêng trong dự án (cấm nối trực tiếp hay viết tự chế lệch hành vi). Đọc `KeyStore("AndroidCAStore")` phía Kotlin `:core` lúc khởi động rồi truyền PEM vào bộ nhớ Rust giải quyết gọn Android 14+ APEX CA certs (`/apex/com.android.conscrypt/cacerts`) và proxy doanh nghiệp. |
| **ADR-08** | **Dùng `git` CLI ở Phase 1, trì hoãn `gitoxide` (`gix`); dùng `ignore` + `grep-searcher` trong Rust**. | `git` binary đã bắt buộc có trong userland cho clone/push/SSH/hooks/LFS. Gọi `git status --porcelain=v2 -z` mất ~10–20 ms, tránh phình `.so` và lỗi edge case của `gix`. File walk + grep vẫn chạy trực tiếp trong Rust bằng họ crate ripgrep để đạt tốc độ native và không tốn overhead spawn process. |
| **ADR-09** | **LSP Multiplexer tập trung trong `:core` + Cầu nối lỗi Console/Screenshot từ WebView về Agent**. | 1 tiến trình LSP duy nhất (ví dụ `typescript-language-server` hoặc `basedpyright`) phục vụ cả Sora Editor (`editor-lsp` qua socket) lẫn tool `lsp_diagnostics` của Agent (giảm 50% RAM). WebView đẩy lỗi `console.error` / uncaught exception / HTTP 5xx và screenshot về cho Agent tự sửa lỗi runtime. |
| **ADR-10** | **Giấy phép Open Source (Apache-2.0) & Kỷ luật Packaging rõ ràng từ đầu**. | Không sao chép bất kỳ dòng code nào từ `termux-app` (GPLv3-only). Chỉ dùng `terminal-view`/`terminal-emulator` (Apache-2.0) và `sora-editor` (LGPL-2.1). Công khai repo nguồn/script cho các binary GPL trong Runtime Packs. Tự động sinh `THIRD-PARTY-NOTICES` đầy đủ cho `opencode` (MIT), `ZCode`, `Kiro Crew`, `codex-rs`, `rmcp`, `kiri` (Apache-2.0). |

---

## 2. Kiến trúc Hệ thống & Tô-pô Tiến trình

### 2.1. Sơ đồ kiến trúc tổng thể

```mermaid
flowchart TB
  subgraph UIP["Process 1: :ui (Main Android Process — Crash/OOM Isolated)"]
    COMPOSE["Jetpack Compose UI\n(Chat, Diff Sheet, Approval, File Tree)"]
    SORA["Sora Editor\n(TextMate + editor-lsp)"]
    TERM["termux terminal-view\n(Patch TerminalSession nhận raw FD)"]
    WV["WebView Preview 127.0.0.1\n(Console/Error/Screenshot Bridge)"]
    IPC_C["LocalSocket Client\n(Protobuf Wire + SCM_RIGHTS)"]
  end

  subgraph COREP["Process 2: :core (android:process=':core' FGS — Miễn nhiễm Phantom Killer)"]
    FGS["CoreForegroundService\n(Notification, WakeLock, Keystore, CA Store, Thermal)"]
    JNI["ac-android-jni (~100 LOC)"]
    subgraph RS["libandroidcode.so (Rust Tokio Runtime = ac-daemon)"]
      IPC_S["UnixListener core.sock\n(0600 + SO_PEERCRED)"]
      AGENT["ac-agent: SQ/EQ Loop\nSkills + Compaction + Goal"]
      ORCH["ac-sandbox: ToolOrchestrator\nPolicy + Approval + rlimit"]
      TOOLS["ac-tools: File/Patch/Grep/Git"]
      LSP_M["LSP Multiplexer\n(1 Server -> Editor + Agent)"]
      PTY_M["ac-pty + Process Supervisor\n(Socketpair Tee + Log/TCP Port Probe)"]
      MCP["ac-mcp (rmcp: stdio + HTTP)"]
      PROV["ac-providers (reqwest + rustls/ring)"]
      DB["ac-storage (SQLite WAL + Checkpoints)"]
    end
  end

  HELPER["libandroidcode_pty_helper.so\n(jniLibs, extractNativeLibs=true,\nposix_spawn, zero-alloc)"]

  subgraph UL["Userland ($FILES/usr — Curated Packs + libtermux-exec)"]
    BIN["bash, git, node, python, go..."]
    LSPS["ts-language-server / basedpyright"]
    MCPS["Local MCP Servers (stdio)"]
    DEV["User Dev Server (Vite/Next/FastAPI)"]
  end

  SSH["RemoteSshBackend\n(VPS / PC chạy androidcode-cored)"]
  CLOUD["LLM APIs\n(OpenAI/Codex, Anthropic, Gemini, GraphRAG)"]

  COMPOSE --> IPC_C
  WV <--> IPC_C
  IPC_C <-->|"core.sock (Protobuf)"| IPC_S
  PTY_M -.->|"SCM_RIGHTS (FD trực tiếp)"| TERM
  SORA <-->|"lsp.sock (JSON-RPC)"| LSP_M

  FGS --> JNI --> RS
  IPC_S <--> AGENT
  AGENT <--> DB
  AGENT --> PROV --> CLOUD
  AGENT --> ORCH
  ORCH --> TOOLS
  ORCH --> PTY_M
  ORCH --> MCP --> MCPS
  AGENT <--> LSP_M

  PTY_M -->|"posix_spawn"| HELPER -->|"LD_PRELOAD=termux-exec"| BIN
  HELPER --> DEV
  LSP_M -->|"posix_spawn"| LSPS
  WV <-->|"HTTP 127.0.0.1"| DEV
  AGENT -.->|"Trait ExecutionBackend"| SSH
```

### 2.2. Ma trận phục hồi lỗi & vòng đời di động

| Sự cố thực tế trên Android | Điều gì xảy ra trong kiến trúc này | Hành vi người dùng nhìn thấy |
| --- | --- | --- |
| **Android thu hồi Activity khi chuyển app khác** | `:core` FGS giữ nguyên `libandroidcode.so`, agent loop, PTY, dev server. Event tiếp tục ghi vào SQLite kèm `seq_id`. | Mở lại app → `:ui` nối `core.sock`, gửi `ReplayFrom(last_seq_id)`, nhận lại FD terminal qua `SCM_RIGHTS`. Không đứt mạch chat hay terminal. |
| **WebView hoặc Sora Editor bị crash/OOM** | Chỉ `:ui` chết. `:core` vẫn sống nguyên vẹn. | App khởi động lại `:ui` trong < 1s, tự nối lại phiên agent đang chạy dở. |
| **Đổi mạng Wi-Fi ↔ 4G/5G giữa chừng khi LLM đang stream** | `ac-providers` nhận EOF/reset, giữ nguyên partial state, tự retry với exponential backoff (hoặc tạm dừng chờ `ConnectivityManager` báo có mạng từ FGS). | Hiển thị badge *"Mất mạng — đang chờ nối lại..."*, không làm hỏng trạng thái turn hay mất context. |
| **Phantom Process Killer giết tiến trình con (`node`/`vite`)** | Supervisor đọc `waitpid` thấy `WIFSIGNALED && WTERMSIG == SIGKILL` (exit 137) kèm dấu hiệu không phải do user cancel/timeout. | Hiện banner chẩn đoán trực tiếp: trên **Android 13+** mở thẳng `Settings.ACTION_APPLICATION_DEVELOPMENT_SETTINGS` hướng dẫn bật *"Disable child process restrictions"*; trên **Android 12** hiện hướng dẫn ADB Wireless Debugging. |
| **OS giết cả `:core` (máy cạn RAM trầm trọng)** | Toàn bộ lịch sử turn, pending approval, danh sách file đã sửa và checkpoint đều đã `fsync` trong SQLite WAL. | Mở lại app → phục hồi toàn bộ hội thoại, trạng thái dở dang đánh dấu `Interrupted`, người dùng bấm **Tiếp tục** hoặc **Hoàn tác Checkpoint**. |

### 2.3. Ngân sách tài nguyên Mobile (RAM / CPU / Nhiệt / Pin)

Thiết bị chuẩn mục tiêu là máy **8 GB RAM** (`arm64-v8a`), có chế độ tiết kiệm cho máy **6 GB RAM**:

| Thành phần | Ngân sách RAM (8 GB) | Chế độ tiết kiệm (6 GB / Thermal ≥ Moderate) |
| --- | --- | --- |
| `:ui` (Compose + Sora + TerminalView) | 120 – 180 MB | Giảm scrollback terminal từ 5.000 → 1.500 dòng; đóng tab editor ẩn. |
| WebView Preview (Chromium renderer riêng) | 150 – 250 MB | Chỉ khởi tạo WebView khi user mở tab Preview; destroy khi nền > 60s. |
| `:core` (FGS Kotlin + `libandroidcode.so` + SQLite) | 45 – 85 MB | Giới hạn kích thước ring buffer PTY (512 KB/tab), thu gọn LRU cache file. |
| Userland (Dev server Node/Python + 1 LSP) | 250 – 500 MB | Tự set `NODE_OPTIONS=--max-old-space-size=512`, `UV_THREADPOOL_SIZE=2`; tắt LSP khi RAM khả dụng < 600 MB. |
| **Tổng dấu chân đồng thời** | **~565 – 1.015 MB** | **~350 – 550 MB** (an toàn dưới ngưỡng LMK của đa số máy Android). |

**Kiểm soát nhiệt & pin chủ động:**
- `CoreForegroundService` lắng nghe `PowerManager.addThermalStatusListener` (API 29+) và đẩy `ThermalLevel` vào `:core`.
- Khi chạm `THERMAL_STATUS_MODERATE` / `SEVERE`: Rust tự động hạ số luồng `grep`, giới hạn song song build (`MAKEFLAGS=-j2`, `CARGO_BUILD_JOBS=2`), chèn cảnh báo nhẹ trên thanh trạng thái.
- Khi không có agent turn chạy, không có dev server đang mở, và terminal rảnh quá 15 phút: giải phóng `PARTIAL_WAKE_LOCK` để không hút pin qua đêm.

---

## 3. Thiết kế Chi tiết Từng Phân hệ

### 3.1. Giao thức IPC `:ui` ↔ `:core` và Kênh truyền PTY Zero-Copy

1. **Kênh điều khiển (`core.sock`)**:
   - Đường dẫn: `${filesDir}/run/core.sock` (thư mục `run/` chmod `0700`, socket chmod `0600`). Không dùng abstract namespace để tránh bị app khác kết nối; Rust vẫn kiểm tra `getsockopt(SO_PEERCRED)` xác nhận `cred.uid == getuid()` trước khi chấp nhận kết nối.
   - Framing: `[u32 big-endian length][Protobuf message]` (dùng `prost` phía Rust và Square `Wire` phía Kotlin — sinh từ một file duy nhất `proto/androidcode.proto`, không phụ thuộc reflection, gọn nhẹ cho Android).
   - **Mọi `Event` gửi ra đều mang `seq_id: u64`** lưu trong bảng `session_events` của SQLite. Khi `:ui` reconnect, chỉ cần gửi `Subscribe { session_id, after_seq_id }` để đồng bộ không mất một token nào.

2. **Kênh dữ liệu PTY Zero-Copy (`SCM_RIGHTS`)**:
   - Khi `:ui` mở tab terminal hoặc đính kèm phiên PTY sẵn có, `:ui` gửi `PtyAttach { pty_id }`.
   - `:core` không nhồi byte terminal qua Protobuf. Thay vào đó, `ac-pty` giữ `master_fd` thật của PTY và tạo một `socketpair(AF_UNIX, SOCK_STREAM)` gắn với vòng đọc bất đồng bộ:
     - Mọi byte từ `master_fd` được Rust **tee** vào 2 nơi: (a) ring buffer 512 KB trong bộ nhớ (để Agent đọc output terminal hoặc `:ui` mới mở xem lại lịch sử gần nhất), và (b) ghi thẳng ra đầu A của `socketpair`.
     - Rust gửi đầu B của `socketpair` sang `:ui` một lần duy nhất qua `SCM_RIGHTS` (dùng crate `sendfd` trên stable Rust).
   - Phía `:ui`, `android.net.LocalSocket.getAncillaryFileDescriptors()` nhận ngay `FileDescriptor`, đưa thẳng vào bản patch nhỏ của `TerminalSession` (Apache-2.0) để `TerminalView` đọc/ghi trực tiếp bằng kernel fd.
   - Lệnh `resize(cols, rows)` và `signal(SIGINT)` vẫn đi qua `core.sock` → Rust gọi `ioctl(master_fd, TIOCSWINSZ, ...)` / `kill(-pgid, SIGINT)`.

3. **Khởi tạo tiến trình con an toàn với `libandroidcode_pty_helper.so`**:
   - Biến một binary C/Rust siêu gọn (~150 dòng, không allocator runtime, căn trang 16 KB bằng NDK r28+) thành `app/src/main/jniLibs/<abi>/libandroidcode_pty_helper.so`, bật `android:extractNativeLibs="true"` trong Manifest.
   - `ac-pty` mở PTY master bằng `posix_openpt(O_RDWR | O_NOCTTY | O_CLOEXEC)` → `grantpt` → `unlockpt` → lấy đường dẫn slave bằng **`ptsname_r`** (an toàn đa luồng, không dùng `ptsname`) → mở `slave_fd` **trước khi spawn** → dùng **`posix_spawn`** khởi chạy `${nativeLibraryDir}/libandroidcode_pty_helper.so` và truyền `slave_fd`, `cwd`, `argv`, `env` sạch.
   - Helper thực hiện đúng 5 syscall: `setsid()` → `ioctl(slave_fd, TIOCSCTTY, 0)` → `dup2` (0, 1, 2) → `chdir(cwd)` → `execve(target, argv, env)`.
   - Kết quả: **0 lần gọi `fork()` bên trong process chứa ART JVM + Tokio**, triệt tiêu vĩnh viễn nguy cơ deadlock.

### 3.2. Cấu trúc Monorepo & 12 Crate Rust lõi

```text
AndroidCode/
├── proto/
│   └── androidcode.proto          # Nguồn chân lý duy nhất cho IPC (Rust prost + Kotlin Wire)
├── rust/
│   ├── Cargo.toml                 # Cargo workspace (resolver = "2")
│   └── crates/
│       ├── ac-protocol/           # Sinh từ proto + helper framing + version negotiation
│       ├── ac-storage/            # SQLite WAL (rusqlite bundled), migrations, event log, checkpoints
│       ├── ac-backend/            # Trait ExecutionBackend + LocalPack / ExternalTermux / RemoteSsh
│       ├── ac-pty/                # PTY manager, socketpair tee, log parser + 127.0.0.1 port probe
│       ├── ac-pty-helper/         # Binary độc lập -> libandroidcode_pty_helper.so
│       ├── ac-providers/          # Thin SSE clients (OpenAI/Codex, Anthropic, Gemini, GraphRAG)
│       ├── ac-tools/              # Built-in tools: read, write, apply_patch, glob, grep, shell, git
│       ├── ac-sandbox/            # ToolOrchestrator, ApprovalPolicy, path jail, env scrub, rlimit
│       ├── ac-mcp/                # Official rmcp client (stdio + Streamable HTTP)
│       ├── ac-agent/              # SQ/EQ state machine, compaction, SKILL.md, Goal/Explore/Lessons
│       ├── ac-daemon/             # Unix socket server, LSP multiplexer, binary androidcode-cored
│       └── ac-android-jni/        # Cdylib mỏng (~100 LOC) -> libandroidcode.so cho :core FGS
├── android/
│   ├── app/                       # Kotlin + Compose UI, CoreForegroundService (:core), WebView
│   ├── terminal-emulator-ext/     # Wrapper/patch Apache-2.0 cho Termux TerminalSession nhận custom FD
│   └── build-logic/               # Gradle tasks: cargo-ndk (16 KB verify), Wire proto, notice gen
├── packs/
│   ├── termux-packages-overlay/   # Patch tối thiểu đổi prefix + danh sách curated packages
│   └── scripts/                   # CI build tarball, verify 16KB ELF, ký Ed25519, tạo manifest.json
├── evals/
│   └── tasks/                     # Bộ 10 bài toán coding tự động đo tỷ lệ pass của agent
└── docs/
    ├── AndroidCode-Kien-truc-ky-thuat.md
    └── AndroidCode-Ke-hoach-tong-the.md
```

**Lợi thế kỹ thuật của layout này:** 11/12 crate biên dịch và chạy test tự nhiên trên Linux/macOS/Windows PC. Chỉ duy nhất `ac-android-jni` và `android/` phụ thuộc Android SDK/NDK. Tốc độ lặp khi phát triển lõi agent nhanh gấp ~10 lần so với phải build APK đẩy lên điện thoại mỗi lần sửa code.

### 3.3. Lõi Agent, Persistence, Compaction & Checkpoint Rollback

1. **Vòng lặp `SQ` / `EQ` (`ac-agent`)**:
   - Mọi tương tác (gửi prompt, duyệt lệnh, hủy turn, đổi model, hoàn tác) đẩy vào `SubmissionQueue`.
   - Mỗi `SessionActor` xử lý tuần tự theo state machine tường minh: `Idle` → `Thinking/Streaming` → `ToolPendingApproval` → `ToolExecuting` → `ObservingDiagnostics` → `Idle` / `Cancelled` / `Error`.
   - Hủy giữa chừng (`TurnCancel`): kích `CancellationToken` hủy ngay HTTP SSE stream, gửi `SIGTERM` (sau 2s thì `SIGKILL`) tới toàn bộ process group (`-pgid`) của lệnh shell đang chạy, ghi nhận trạng thái sạch vào SQLite.

2. **Bộ công cụ lõi tối ưu cho LLM (`ac-tools`)**:
   - `read_file` (hỗ trợ `offset`/`limit` dòng + hash dòng để phát hiện stale edit).
   - `apply_patch` (ưu tiên patch thống nhất kiểu `codex-rs` / search-replace exact + fuzzy nhẹ thay vì bắt model viết lại cả file 800 dòng — tiết kiệm 60–80% output token và tăng tốc độ phản hồi trên 4G).
   - `glob` & `grep` (dùng crate `ignore` + `grep-searcher`, tôn trọng `.gitignore`, giới hạn byte output chống tràn context).
   - `shell_exec` (chạy qua `ExecutionBackend`, giới hạn timeout, cắt gọn output đầu/cuối nếu vượt ngưỡng, lưu full log vào file tạm cho model đọc thêm nếu cần).
   - `git_status` / `git_diff` / `git_log` (wrapper mỏng gọi binary `git` với `--porcelain=v2 -z`).
   - `lsp_diagnostics` & `preview_inspect` (đọc lỗi biên dịch/type từ LSP Multiplexer + lỗi console/screenshot từ WebView).

3. **Hệ thống Checkpoint & 1-Tap Rollback (sống còn trên mobile)**:
   - Trước mỗi turn có công cụ sửa file, Rust tạo một snapshot nhẹ trong một shadow Git object store riêng (`.androidcode/checkpoints/` hoặc dùng `git write-tree` không làm bẩn lịch sử commit thật của repo người dùng!).
   - UI hiển thị thẻ diff gọn gàng sau mỗi turn: `+42 / -15 trong 3 file` kèm 1 nút **Hoàn tác turn này** (khôi phục chính xác cây file về trạng thái trước turn, an toàn kể cả khi repo chưa từng `git init`).

4. **Compaction & Skills (`SKILL.md`)**:
   - **Auto-Compaction**: Theo dõi token thực tế (từ trường `usage` của provider + ước lượng bảo thủ cho tool output). Khi đạt ~75% cửa sổ context: (1) prune trước các tool output cũ đã được tóm tắt (giữ nguyên `keep_recent_tokens`), (2) nếu vẫn cao, gọi 1 bước tóm tắt có cấu trúc (mục tiêu, file đã sửa, quyết định kiến trúc, lỗi còn mở, bước kế tiếp) rồi ghi thành `CompactionBoundary` trong SQLite (lịch sử gốc vẫn còn trong DB để user cuộn lên xem).
   - **Skills (`SKILL.md`)**: Quét thư mục dự án (`.androidcode/skills/`, `.agents/skills/`) và toàn cục (`$HOME/.androidcode/skills/`). Chỉ nạp `name` + `description` vào system prompt (~30 token/skill); chỉ đọc toàn văn `SKILL.md` khi task khớp — tránh đốt context window.

### 3.4. Provider Layer, TLS Android 14+ & Bảo mật Secret

1. **Unified `LlmProvider` Trait (`ac-providers`)**:
   - 3 adapter HTTP/SSE thuần Rust trên `reqwest` (`default-features = false`, `rustls-tls-webpki-roots` + `ring`, `stream`, `gzip`, `http2`) + `eventsource-stream`:
     - **OpenAI / Codex**: hỗ trợ Responses API và Chat Completions (bao gồm base URL tùy chỉnh cho local/OpenRouter/proxy).
     - **Anthropic (Claude)**: Messages API, hỗ trợ đầy đủ `cache_control` (ephemeral prompt caching giảm mạnh chi phí), `thinking` blocks, tool streaming.
     - **Google (Gemini)**: `streamGenerateContent?alt=sse`, hỗ trợ `thoughtSignature` và function calling chuẩn.
     - **GraphRAG-AI Bridge**: thiết kế `AuthStrategy` pluggable (`ApiKey`, `BearerOAuth { refresh_callback }`) để gắn hợp đồng provider/OAuth từ `GraphRAG-AI` sau khi rà soát repo đó; các năng lực GraphRAG/Neo4j nặng nối qua **MCP Streamable HTTP** thay vì chạy Neo4j trên điện thoại.

2. **Chứng chỉ TLS trên Android 14/15/16/17**:
   - Mặc định nạp sẵn `webpki-roots` (Mozilla CA bundle) → hoạt động 100% ổn định cho OpenAI/Anthropic/Google/GitHub ngay cả khi hệ thống CA của Android thay đổi.
   - Khi `CoreForegroundService` khởi động, Kotlin đọc `KeyStore.getInstance("AndroidCAStore")` (Android tự tổng hợp cả `/apex/com.android.conscrypt/cacerts` lẫn User CA / Proxy doanh nghiệp) xuất thành danh sách DER/PEM byte trong RAM, đẩy qua hàm JNI khởi tạo sang `rustls::RootCertStore` của Rust. Không cần gọi lại JNI trên từng kết nối mạng.

3. **Quản lý Secret không rò rỉ**:
   - API key, OAuth refresh token, SSH passphrase chỉ lưu trong Android Keystore (`AES-256-GCM` qua Jetpack Security / EncryptedFile ở `:core`).
   - Khi `:core` khởi động, Kotlin truyền secret qua bộ nhớ vào `ac-providers` (bọc bằng crate `secrecy` / `zeroize`).
   - Trước khi `ac-pty` hay `ac-sandbox` spawn bất kỳ tiến trình userland nào, **env scrubber** xây dựng danh sách môi trường theo kiểu *allowlist* (`HOME`, `PREFIX`, `PATH`, `TMPDIR`, `TERM`, `LANG`, `SSL_CERT_FILE`, `LD_PRELOAD`), tuyệt đối không kế thừa env nhạy cảm từ process cha.

### 3.5. Userland, Curated Runtime Packs & Bẫy `android-arm64`

1. **Bố cục thư mục trong `/data/data/<applicationId>/files/`**:
   ```text
   files/
   ├── usr/            # $PREFIX — giải nén từ curated runtime packs (base, node, python...)
   ├── home/           # $HOME — chứa projects/, .ssh/, .gitconfig, .androidcode/
   ├── run/            # chmod 0700 — core.sock, lsp-*.sock
   ├── db/             # androidcode.db (SQLite WAL)
   └── tmp/            # $TMPDIR
   cache/              # Tải tarball pack, npm/pip cache (OS có thể dọn khi thiếu dung lượng)
   ```
   > **Cảnh báo cấu hình Gradle tối quan trọng:** Bản `debug` của flavor `sideload` **KHÔNG ĐƯỢC** gắn `applicationIdSuffix = ".debug"`, vì prefix `/data/data/<applicationId>/files/usr` bị đóng cứng trong toàn bộ binary Termux. Nếu cần cài song song bản dev và prod thì chỉ đổi prefix trong một bản build pack riêng, hoặc dùng một `applicationId` cố định duy nhất trong suốt Phase 0–1.

2. **Chiến lược Curated Runtime Packs (thay cho full `apt` ở Phase 1)**:
   - Dùng fork tối giản của `termux-packages` trên GitHub Actions, biên dịch với `TERMUX_APP__PACKAGE_NAME="<chốt trước>"` và NDK r28+ (bắt buộc chạy script CI kiểm tra mọi file `.so`/binary có `LOAD` alignment `0x4000`).
   - Đóng thành các gói `.tar.zst` độc lập có file `manifest.json` (version, ABI `arm64-v8a` / `x86_64`, kích thước, `sha256`, chữ ký **Ed25519**):
     - `pack-base` (~35–45 MB): `bash`, `coreutils`, `findutils`, `sed`, `gawk`, `tar`, `gzip`, `unzip`, `git`, `openssh`, `curl`, `ca-certificates`, **`termux-exec`**.
     - `pack-node` (~25–35 MB): `nodejs-lts`, `npm`, `pnpm` (chạy trên node), `esbuild` native `android-arm64` đã kiểm chứng.
     - `pack-python` (~30–40 MB): `python` 3.12+, `pip`, `uv` (nếu build ổn định trên Bionic), `pytest`, `ruff`.
     - Phase 2–3 mới thêm tùy chọn: `pack-lsp-web`, `pack-lsp-py`, `pack-go`, `pack-rust`, `pack-jdk17-gradle`.
   - Quy trình cài đặt trên điện thoại: tải vào `cache/` → verify Ed25519 + SHA-256 → giải nén vào thư mục staging → áp dụng `SYMLINKS.txt` + `chmod 0755` → đổi tên nguyên tử (atomic) và ghi version vào SQLite.

3. **Xử lý trước các bẫy thực chiến trên `android-arm64` (Node/Python)**:
   - **Shebang (`#!/usr/bin/env node`, `#!/bin/sh`)**: Bắt buộc gán `LD_PRELOAD=$PREFIX/lib/libtermux-exec-ld-preload.so` (kiểm tra đúng tên file sinh ra từ gói `termux-exec` đã build) trong mọi shell/command userland.
   - **Native binary của ecosystem JS (`esbuild`, `rollup`, `swc`, `lightningcss`, `tailwindcss v4`)**: Trên Termux `android-arm64`, một số gói npm mới không có prebuilt cho `android-arm64` hoặc build chống glibc. Kế hoạch cần xử lý sẵn:
     - Gói `pack-node` cài sẵn binary `esbuild` biên dịch cho `android-arm64` và export `ESBUILD_BINARY_PATH=$PREFIX/bin/esbuild`.
     - Cung cấp bộ project template chuẩn (Vite + React/TS, Express/Hono, FastAPI) đã kiểm thử chạy trơn tru trên `android-arm64`, và lưu vào `SKILL.md` tích hợp sẵn hướng dẫn fallback `@rollup/wasm-node` khi gặp lỗi native binding.
   - **Chứng chỉ SSL cho `git`, `curl`, `node`, `python`**: Tự động export `SSL_CERT_FILE=$PREFIX/etc/tls/cert.pem`, `NODE_EXTRA_CA_CERTS`, `GIT_SSL_CAINFO` đồng bộ trong env userland để `git clone`, `npm install`, `pip install` không gặp lỗi verify cert.

### 3.6. LSP Multiplexer & WebView-to-Agent Feedback Loop

Hai cơ chế tạo ra sự khác biệt vượt trội so với mọi app terminal + AI thông thường trên Android:

1. **LSP Multiplexer trong `:core` (tiết kiệm 50% RAM + Agent biết lỗi kiểu tức thì)**:
   - `:core` spawn 1 server LSP duy nhất cho workspace (ví dụ `typescript-language-server --stdio` hoặc `basedpyright-langserver --stdio`).
   - `:core` mở một socket cục bộ cho Sora Editor (`editor-lsp`) kết nối, chuyển tiếp JSON-RPC cho các sự kiện gõ phím (`didOpen`, `didChange`, `completion`, `hover`, `definition`).
   - Đồng thời `:core` lưu cache `publishDiagnostics` theo từng URI. Ngay sau khi Agent dùng `apply_patch`, Rust đẩy `didChange`/`didSave` tới LSP, đợi debounce ~400 ms rồi trả kèm danh sách lỗi type/syntax mới phát sinh ngay trong kết quả tool! Agent tự sửa lỗi biên dịch trong 1 nhịp mà không cần chạy `tsc` hay `npm run build` nặng nề.

2. **Phát hiện Dev Server Port (an toàn SELinux Android 10–17) + Cầu nối WebView-to-Agent**:
   - **Lưu ý SELinux**: Từ Android 10+, SELinux (`proc_net_tcp_udp`) **chặn `untrusted_app` đọc `/proc/net/tcp` kể cả với `targetSdk 28`**. Vì vậy `ac-pty` phát hiện cổng bằng **3 lớp thuần hợp lệ**: (1) parser regex trên luồng output PTY (`Local: http://...:5173`, `listening on :3000`, `Uvicorn running on...`), (2) active TCP `connect()` probe siêu nhanh (< 5 ms) lên `127.0.0.1` cho danh sách cổng dev phổ biến + cổng vừa parse được để xác nhận cổng thực sự đang `LISTEN`, và (3) cho phép user/agent chỉ định cổng tường minh (`PORT` env hoặc thanh chọn cổng trên Preview).
   - `WebView` preview (cấu hình `network_security_config.xml` **chỉ** cho phép cleartext tới `127.0.0.1` và `localhost`, tắt hoàn toàn `allowFileAccess` và `allowUniversalAccessFromFileURLs`) gắn `WebChromeClient.onConsoleMessage` và `WebViewClient.onReceivedHttpError` gửi thẳng về `:core` qua `core.sock`.
   - Agent có 2 tool `preview_console_logs` và `preview_screenshot` (chụp bitmap WebView resize gọn ~720px gửi lên model multimodal) → **tạo thành vòng lặp tự kiểm chứng UI hoàn chỉnh ngay trên điện thoại**.

### 3.7. Trải nghiệm UI/UX Mobile-First (Kotlin + Compose)

Một IDE desktop thu nhỏ sẽ thất bại trên màn hình 6 inch. Giao diện được thiết kế theo triết lý **Agent-first, Diff-first, Một tay thao tác được**:

- **Điện thoại (Compact width)**: 4 không gian rõ ràng chuyển nhanh bằng thanh điều hướng gọn (hoặc vuốt ngang có khóa vùng kéo khi đang dùng Editor/Terminal):
  1. **Agent**: Hội thoại streaming Markdown, thẻ tool thu gọn được, xem Diff inline ngay trong tin nhắn, **Approval Bottom Sheet** (hiện rõ lệnh/thư mục/rủi ro + 3 nút: *Cho phép lần này*, *Cho phép trong phiên*, *Từ chối*), và thanh trạng thái tiến trình sống (model, token %, nhiệt độ/RAM, nút Stop đỏ lớn).
  2. **Code**: File tree drawer + Sora Editor (TextMate + LSP + Diff gutter) + **Toolbar phím lập trình cố định trên bàn phím ảo** (`Tab`, `{ }`, `( )`, `[ ]`, `/`, `|`, `=`, mũi tên trái/phải).
  3. **Terminal**: `termux terminal-view` đa tab + hàng Extra Keys (`ESC`, `CTRL`, `ALT`, `TAB`, mũi tên, `PGUP/PGDN`), hiển thị chip các dev server đang chạy.
  4. **Preview**: WebView `127.0.0.1:<port>`, nút chuyển nhanh cổng, nút mở bằng Chrome ngoài, bảng mini xem Console Errors và nút *"Gửi lỗi này cho Agent sửa"*.
- **Tablet / Máy gập / Samsung DeX (Expanded width)**: Tự động mở layout 2–3 cột song song (Agent + Code/Preview + Terminal dưới đáy) dùng `WindowSizeClass`.

---

## 4. Mô hình An ninh & Tuân thủ Giấy phép

### 4.1. Threat Model cho Coding Agent trên Android

| Bề mặt tấn công | Biện pháp phòng vệ bắt buộc |
| --- | --- |
| **Prompt Injection từ repo lạ / trang web / MCP server** | Mọi lệnh shell thay đổi hệ thống, lệnh mạng ra ngoài (`curl`, `wget`, `ssh`), hoặc ghi file ngoài thư mục workspace đều đi qua `ToolOrchestrator` và **bắt buộc hỏi duyệt trên UI** (mặc định không có auto-approve toàn cục cho shell). |
| **Symlink Escape / Path Traversal** | Mọi tool đọc/ghi file canonicalize đường dẫn thật (`fs::canonicalize` cả thư mục cha), từ chối mọi đường dẫn thoát khỏi `$WORKSPACE` (trừ khi user duyệt tường minh), cấm truy cập vào `$FILES/db/` và `$FILES/run/`. |
| **Rò rỉ API Key / SSH Key** | Secret nằm trong Android Keystore + RAM Rust (`zeroize`), **env scrubber** chặn hoàn toàn việc truyền secret vào tiến trình con. Bật bộ lọc redaction cơ bản trước khi hiển thị log ra màn hình/gửi telemetry lỗi. |
| **Tiến trình con cạn kiệt tài nguyên (fork bomb / runaway build)** | Gán `setpgid(0, 0)` cho mỗi lệnh shell, áp `setrlimit` (`RLIMIT_NPROC`, `RLIMIT_FSIZE`, `RLIMIT_AS` phù hợp), timeout mặc định 120s, hủy toàn bộ process group `kill(-pgid, SIGKILL)` khi quá hạn. |
| **Giả mạo Runtime Pack / MITM** | Mọi gói `.tar.zst` bắt buộc xác thực chữ ký **Ed25519** (public key đóng cứng trong binary Rust) + khớp `SHA-256` trước khi giải nén. |
| **Truy cập trái phép `core.sock` hoặc WebView** | `core.sock` nằm trong app-private `0700`/`0600` + kiểm tra `SO_PEERCRED` UID. WebView tắt `file://`, chỉ cho cleartext `127.0.0.1`, có thể gắn nonce header nếu mở preview ra LAN. |

### 4.2. Ma trận Tuân thủ Giấy phép (License Compliance)

| Thành phần | License | Quy tắc thực thi trong AndroidCode |
| --- | --- | --- |
| `termux-app` | GPLv3-only | **Cấm sao chép code.** Tự viết toàn bộ installer pack, Foreground Service, UI. |
| `terminal-view`, `terminal-emulator` | Apache-2.0 | Dùng hợp lệ (cả đóng nguồn); giữ nguyên bản quyền Apache-2.0 và ghi chú file đã chỉnh sửa (patch `TerminalSession`). |
| `sora-editor` | LGPL-2.1 | Nếu AndroidCode mở nguồn (GPLv3/LGPL): đơn giản. Nếu **đóng nguồn**: (1) thêm `-keep class io.github.rosemoe.** { *; }` trong R8/ProGuard, (2) không cài khóa anti-tamper chặn user tự re-sign APK, (3) cung cấp link nguồn Sora + hướng dẫn thay thế lib trong màn hình Licenses. |
| Binary trong Runtime Packs (`bash`, `git`, `coreutils`...) | GPLv2/v3, MIT, BSD... | Phân phối binary GPL bắt buộc kèm công khai nguồn tương ứng (Written Offer / link tới repo `termux-packages-overlay` + tarball source trên GitHub Releases). |
| `opencode` (MIT), `ZCode`, `Kiro Crew`, `codex-rs`, `rmcp` (Apache-2.0) | MIT / Apache-2.0 | Mọi file có port thuật toán ghi rõ header attribution; tự động gom đầy đủ `LICENSE` và `NOTICE` vào màn hình *Open Source Licenses* trong APK (kèm kiểm tra trong CI). |

---

## 5. Lộ trình Triển khai Chi tiết (Phase 0 → Phase 4)

Nguyên tắc thực thi: **Mỗi Phase có Cổng vượt bắt buộc (Hard Exit Gate)**. Chưa pass 100% tiêu chí cổng trên máy thật thì không được chuyển Phase.

### Phase 0 — Technical De-Risking Spike (2 tuần)

*Mục tiêu: Chứng minh mọi giả định vật lý trên phần cứng Android thật trước khi viết 1 dòng code agent.*

- **Tuần 1 — Chuỗi build & IPC lõi**:
  - Khởi tạo monorepo (`proto/`, `rust/`, `android/`), thiết lập `cargo-ndk` + NDK r28+ + Square `Wire` + `prost`.
  - Biên dịch `libandroidcode.so` và `libandroidcode_pty_helper.so` cho `arm64-v8a` và `x86_64`; viết script kiểm tra `llvm-readelf -lW` xác nhận alignment `0x4000` (16 KB).
  - Dựng `CoreForegroundService` (`android:process=":core"`), mở `core.sock` (`0600` + `SO_PEERCRED`), ping-pong Protobuf ổn định giữa `:ui` và `:core`.
- **Tuần 2 — Userland, PTY Zero-Copy & Dev Server**:
  - Build thử `pack-base` + `pack-node` (kèm `libtermux-exec-ld-preload.so` và `esbuild`) cho `applicationId` đã chốt.
  - Thử nghiệm hoàn chỉnh: `:core` gọi `posix_spawn(libandroidcode_pty_helper.so)` → chạy `bash` → truyền `socketpair` FD qua `SCM_RIGHTS` vào `TerminalView` đã patch → gõ phím, resize khi bật bàn phím ảo, xả 10 MB output (`yes | head -n 500000`) đo độ mượt 60fps.
  - Chạy thực tế `npm create vite` + `npm run dev` trong userland, phát hiện port qua log parser + TCP probe `127.0.0.1`, mở hiển thị trên `WebView` `127.0.0.1`.

> **Hard Exit Gate Phase 0 (trên ít nhất 2 máy thật Android 13/14/15, trong đó có 1 emulator/máy 16 KB page):**
> 1. `llvm-readelf` báo 16 KB alignment cho 100% file `.so`.
> 2. Xả output terminal tốc độ cao không rớt khung hình, không OOM, không deadlock khi lặp `spawn`/`kill` 200 lần liên tiếp.
> 3. Cố tình `Process.killProcess` tiến trình `:ui` → `:core` và Vite dev server vẫn sống, mở lại app tự gắn lại PTY cũ.
> 4. `npm run dev` chạy được nhờ `libtermux-exec`, WebView mở được app Vite và bắt được `console.error`.

---

### Phase 1 — Vertical Slice & MVP Coding Agent (5–6 tuần)

*Mục tiêu: Có app dùng hàng ngày để tạo, sửa, chạy và preview dự án Node/TypeScript và Python ngay trên điện thoại.*

- **Tuần 3–4 — Lõi Agent & Persistence (`ac-storage`, `ac-providers`, `ac-agent`, `ac-tools`)**:
  - Thiết kế schema SQLite WAL (`sessions`, `events`, `checkpoints`, `approvals`, `settings`).
  - Viết `ac-providers`: streaming SSE cho OpenAI/Codex, Anthropic (+ prompt caching), Gemini; nối CA bundle từ `AndroidCAStore` + `webpki-roots`; quản lý secret bằng Android Keystore.
  - Dựng vòng lặp `SQ`/`EQ` + `ToolOrchestrator` (`ac-sandbox`) với 6 built-in tools: `read_file`, `write_file`, `apply_patch`, `glob`/`grep`, `shell_exec`, `git` CLI wrapper.
  - Viết hệ thống Checkpoint trước mỗi turn + lệnh hoàn tác 1 chạm.
  - **100% logic phần này chạy integration test pass trên PC trước khi nối lên Android UI.**
- **Tuần 5–6 — Giao diện Mobile-First & Runtime Pack Installer**:
  - Xây trình cài đặt runtime packs (`pack-base`, `pack-node`, `pack-python`) có progress bar, verify Ed25519 + SHA-256, phục hồi khi rớt mạng tải dở.
  - Dựng 4 màn hình Compose: Chat Agent (streaming + Diff card + Approval Bottom Sheet + nút Undo), Sora Editor (TextMate + phím tắt lập trình), Terminal đa tab, WebView Preview (kèm cầu nối console error + screenshot gửi cho Agent).
- **Tuần 7–8 — Onboarding OS & Ổn định thực chiến**:
  - Flow onboarding hướng dẫn tắt Phantom Process Killer (deep-link Developer Options trên Android 13+, fallback ADB trên Android 12) và xin miễn tối ưu pin.
  - Tích hợp SAF Import/Export project (copy vào/ra `$HOME/projects`, không chạy trực tiếp trên `/sdcard`).
  - Đưa app vào sử dụng thực tế (dogfooding) xây trọn 1 web app React/Vite và 1 API FastAPI trực tiếp trên điện thoại.

> **Hard Exit Gate Phase 1:**
> 1. Hoàn thành end-to-end trên máy thật không cần PC: tạo project Vite + FastAPI bằng prompt → agent tự cài gói, sửa lỗi console WebView, preview chạy được → user bấm Undo Checkpoint quay lại trạng thái cũ sạch sẽ.
> 2. Ngắt Wi-Fi/bật chế độ máy bay giữa lúc stream + đổi app 5 phút → quay lại khôi phục nguyên vẹn không mất dữ liệu.
> 3. Bộ 5 bài test tự động trên PC cho `ac-agent` + `ac-sandbox` đạt 100% pass (kể cả test symlink escape và env secret leak).

---

### Phase 2 — Harness Đầy đủ & Trí tuệ IDE (4–5 tuần)

*Mục tiêu: Đạt đẳng cấp harness ngang công cụ desktop (`codex-rs` / `opencode`) với chi phí RAM tối ưu cho mobile.*

- **MCP Client (`ac-mcp`)**: Tích hợp `rmcp` hỗ trợ cả `stdio` (spawn qua `ac-sandbox`) và `Streamable HTTP` (để gọi các dịch vụ nặng như `GraphRAG-AI`/Neo4j ở server). UI quản lý danh sách MCP server, bật/tắt theo workspace, hiển thị trạng thái kết nối.
- **Skills (`SKILL.md`) & Auto-Compaction**: Progressive loader cho `SKILL.md` (tương thích định dạng `opencode`/Agent Skills); auto-compaction theo ngưỡng token thực tế + hiển thị đồng hồ context window trên UI.
- **LSP Multiplexer**: Chạy `typescript-language-server` và `basedpyright` trong `:core`, cấp socket cho Sora Editor (`editor-lsp`) đồng thời bơm diagnostics trực tiếp vào vòng lặp Agent sau mỗi `apply_patch`.
- **Quản lý phiên & Tài nguyên**: Hỗ trợ nhiều session song song, quản lý SSH key (tạo Ed25519 key trong app để copy lên GitHub/GitLab), Thermal & RAM throttling tự động, bố cục 2 cột cho Tablet/DeX.

> **Hard Exit Gate Phase 2:**
> 1. Phiên hội thoại dài > 80 lượt tự động compact mượt, không tràn context, không lặp tool vô hạn.
> 2. Kết nối thành công ít nhất 1 MCP `stdio` local và 1 MCP `Streamable HTTP` remote.
> 3. Tổng RAM ổn định < 1 GB khi mở cùng lúc Sora Editor + LSP TypeScript + Vite dev server + WebView trên máy 8 GB.

---

### Phase 3 — Dual Backend (`RemoteSshBackend`, `AvfLinuxBackend` + `kiri`) & Tính năng Nâng cao (4–6 tuần)

*Mục tiêu: Mở khóa khả năng phân phối trên Google Play (`play` flavor), chạy container Linux thật (`kiri`) trên AVF & Remote Server, và mở rộng sức mạnh agent cho tác vụ dài.*

- **Triển khai `RemoteSshBackend` + `kiri` Container Sandbox + Flavor `play` (`targetSdk 35+`)**:
  - Dùng `russh` (thuần Rust, không OpenSSL) kết nối SSH tới VPS/Mac/PC của người dùng, tự động tải/khởi chạy binary `androidcode-cored` (cùng mã nguồn Rust!), tùy chọn cô lập mỗi workspace trong container **`kiri`** (khởi động vài ms, idle ~15 MB RAM, hỗ trợ `kiri share` preview tunnel) và chuyển tiếp Unix socket + cổng dev server về WebView điện thoại.
  - Flavor `play` không chứa Termux bootstrap, đạt chuẩn `targetSdk 35+`, 16 KB page, Foreground Service `specialUse`/`connectedDevice` hợp lệ Google Play.
- **Triển khai `AvfLinuxBackend` (Android 15/16 Linux Terminal VM + `kiri`)**:
  - Cho các máy hỗ trợ AVF/pKVM có sẵn app hệ thống *Linux Terminal* (Debian ARM64 VM): nối thẳng AndroidCode vào VM Debian qua `127.0.0.1`/SSH localhost → chạy glibc thật, `apt` Debian, và `kiri` container (Postgres/Redis/Docker-compatible) ngay trên điện thoại không cần root, không cần `targetSdk 28`, không dính Phantom Process Killer.
- **`ExternalTermuxBackend` (tùy chọn)**: Cho người dùng đã cài Termux F-Droid nối vào môi trường Termux có sẵn.
- **Tính năng Agent nâng cao** (port ý tưởng từ `ZCode` & `Kiro Crew` lên trên khung `SQ`/`EQ`):
  - **Goal Mode (`/goal`)**: Chạy vòng lặp tự kiểm chứng theo tiêu chí hoàn thành (test pass / build xanh / 0 console error) có giới hạn ngân sách token & số bước tối đa.
  - **Read-only Explore Subagent**: Subagent chỉ được cấp tool đọc (`read`/`glob`/`grep`/`git_log`), dùng model nhẹ/rẻ hơn để khảo sát codebase lớn mà không làm loãng context chính.
  - **Workspace Memory / Lessons**: Lưu bài học đặc thù của dự án (lệnh build, quy ước, lỗi hay gặp) vào `.androidcode/memory.md` / SQLite FTS5.
- **Mở rộng Runtime Packs**: Bổ sung `pack-go`, `pack-rust`, và tùy chọn `pack-jdk17-gradle` (cho người dùng máy 12 GB+ RAM muốn build Android/JVM).

> **Hard Exit Gate Phase 3:**
> 1. Cùng một giao diện AndroidCode chuyển mượt giữa workspace *Local trên máy* và workspace *Remote SSH* (kể cả preview web chạy trên server từ xa trong WebView).
> 2. Bản `play` pass đầy đủ kiểm tra Android 15/16/17 (16 KB page, `targetSdk 35+`, không dùng API cấm).

---

### Phase 4 — Hardening, Security Audit & Release Engineering (2–3 tuần)

- **Chaos & Endurance Testing**: Kịch bản tự động chạy liên tục 2 giờ (chuyển app nền/nổi, giết `:ui`, tắt/mở mạng, chạy build nặng kích hoạt thermal throttling).
- **Security & License Audit**:
  - Kiểm tra rò rỉ secret trong logcat, SQLite dump, env tiến trình con.
  - Tự động hóa sinh `THIRD-PARTY-NOTICES` từ `cargo-about` + Gradle license plugin + manifest runtime packs.
  - Kiểm tra quy tắc R8/ProGuard của `sora-editor` (LGPL-2.1).
- **Tối ưu phân phối**: Tách APK theo ABI (`arm64-v8a` riêng thay vì nhồi `x86_64`, giữ dung lượng APK nền < 25–35 MB trước khi tải packs), tự động hóa release pipeline ký APK + ký `manifest.json` packs bằng Ed25519, hỗ trợ cập nhật qua Obtainium / GitHub Releases (và Google Play cho flavor `play`).

---

## 6. Chiến lược Kiểm thử, Eval & CI/CD

| Tầng kiểm thử | Phạm vi & Công cụ | Mục tiêu |
| --- | --- | --- |
| **Tầng 1: Rust Core trên PC (chạy mỗi PR, < 2 phút)** | `cargo test` toàn workspace (`ac-agent`, `ac-tools`, `ac-sandbox`, `ac-storage`, `ac-providers` với mock SSE server, `ac-pty` trên Linux). | Bao phủ 80% logic phức tạp nhất mà không cần khởi động Android Emulator. |
| **Tầng 2: Android Build & 16 KB Gate (chạy mỗi PR)** | `cargo-ndk` + `llvm-readelf` check alignment `0x4000`, `wire` proto sync check, Kotlin unit tests, Android Instrumentation tests trên emulator `x86_64` (API 35 16 KB image). | Chặn ngay lỗi vỡ ABI, lệch schema Protobuf, lỗi align 16 KB, hoặc lỗi IPC `SCM_RIGHTS`. |
| **Tầng 3: Agent Eval Suite (chạy trước mỗi milestone)** | 10 bài toán lập trình thật chạy trên `androidcode-cored` (fix bug React/Vite, thêm endpoint FastAPI + pytest, refactor đa file, xử lý merge/diff lỗi, tự sửa lỗi runtime từ log console). | Đo **pass rate**, **số token tiêu thụ**, và **tỷ lệ hỏng patch** — tránh cải lùi chất lượng khi đổi prompt hay compaction. |
| **Tầng 4: Device Matrix (trước khi release)** | Máy thật Android 12 (test ADB Phantom Killer), Android 14/15/16 `arm64-v8a` (6 GB và 8–12 GB RAM). | Xác nhận thực tế về nhiệt, pin, LMK và tương thích bàn phím mềm (Gboard/Samsung Keyboard). |

---

## 7. Các Quyết định Đã Chốt & Kỷ luật Dự án

Toàn bộ các quyết định nền tảng đã được chủ dự án phê duyệt và khóa vào SpecKit Constitution (`.specify/memory/constitution.md`):

| Hạng mục | Giá trị đã chốt |
| --- | --- |
| **Stack cốt lõi** | Kotlin + Jetpack Compose (`:ui`) + Rust (`:core` `libandroidcode.so`, `androidcode-cored`, `libandroidcode_pty_helper.so`) |
| **`applicationId` cố định** | `dev.androidcode.app` (không gắn `.debug` suffix cho bản `sideload`) |
| **Ưu tiên Backend & Flavors** | Dựng sẵn 2 flavor Gradle (`sideload` `targetSdk 28`, `play` `targetSdk 35+`); triển khai **Local Sideload** ở Phase 1, **Remote SSH + `AvfLinuxBackend` + `kiri`** ở Phase 3 |
| **Giấy phép** | Open Source (**Apache-2.0** cho mã nguồn AndroidCode; tuân thủ đầy đủ MIT/Apache-2.0/LGPL-2.1/GPLv3) |
| **Provider & `GraphRAG-AI`** | Tích hợp trước API Provider trích xuất chính xác từ **ZCode**; bổ sung hợp đồng/OAuth từ **GraphRAG-AI** ngay khi được trích xuất vào `RepoPhanTich/` |
| **Build & Host Runtime Packs** | GitHub Actions (Docker `termux-packages`, NDK r28+, verify 16 KB ELF, ký Ed25519) + GitHub Releases |
| **IPC, Policy, i18n, Runtime Phase 1** | Protobuf (`prost` + Square `Wire`) trên `core.sock` + `SCM_RIGHTS`; read-only tự chạy, shell/out-of-workspace hỏi duyệt; i18n Việt + Anh; Phase 1 khóa Web/Node.js + Python thuần |
| **Mức Android tối thiểu** | `minSdk = 28` (bắt buộc cho Bionic `<spawn.h>` `posix_spawn`); khuyến cáo Android 13+, 8 GB RAM, `arm64-v8a` |

### Năm luật bất thành văn (được mã hóa thành SpecKit Constitution & CI Gates)

1. **Không Hardcode**: Cấm ghi cứng đường dẫn tuyệt đối, URL, secret, model ID, hay cấu hình môi trường rải rác trong code; mọi giá trị cấu hình đi qua tầng config/constants có kiểu tường minh.
2. **Không Tái Diễn Lỗi Cũ Khi Fix Lỗi Mới (Zero Regression Ping-Pong)**: Mọi bug fix bắt buộc có **regression test tự động chứng minh lỗi trước khi sửa** và phải chạy toàn bộ regression suite sau khi sửa — không bao giờ sửa B làm sống lại A.
3. **Không Khẳng Định Khi Chưa Có Bằng Chứng (Prove It Works)**: Mọi tuyên bố "đã chạy / đã fix / đã pass" bắt buộc đi kèm lệnh thực thi và kết quả đo thực tế mới nhất.
4. **Cách Ly Tuyệt Đối & Port Chính Xác Từ `RepoPhanTich/`**: Thư mục `RepoPhanTich/` chỉ là nguồn tham khảo/trích xuất cục bộ (nằm trong `.gitignore`). **Cấm tuyệt đối nối trực tiếp** (`path` dependency, Cargo member, Gradle include, symlink, import) từ mã dự án vào `RepoPhanTich/`. Code trích xuất phải được copy/port **chính xác 1:1** vào thư mục riêng trong dự án (ví dụ `rust/crates/ac-ported-*` hoặc `ported/`) kèm attribution và test đối chiếu — **không tự viết lại kiểu tương tự/tự chế** làm sai lệch hành vi gốc.
5. **Ưu Tiên Dùng Đúng Skill Đã Cài**: Luôn kích hoạt và tuân thủ skill chuyên biệt tương ứng thay vì tự làm thủ công (`pstack` / `poteto-mode` full, `speckit-*`, UI/UX skills như `mobile-design-android`/`ui-ux-pro-max`/`baseline-ui`, Security skills như `security-review`/`security-audit`, `rust-patterns`/`rust-testing`, `kotlin-patterns`/`kotlin-testing`, `android-clean-architecture`, `verification-before-completion`).
