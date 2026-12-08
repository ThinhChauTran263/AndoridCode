# AndroidCode — Nghiên cứu kiến trúc kỹ thuật

Lõi ứng dụng và toàn bộ agent harness viết bằng Rust, đóng trong APK. Kotlin + Compose chỉ lo UI và dịch vụ Android. Userland kiểu Termux chỉ chạy toolchain và dự án của người dùng. Không còn sidecar opencode/Bun.

## Mục lục

- [Kết luận nhanh](#kết-luận-nhanh)
- [1. Runtime Linux trên máy](#1-runtime-linux-trên-máy)
- [2. Ràng buộc Android và cách xử lý](#2-ràng-buộc-android-và-cách-xử-lý)
- [3. Stack app: Kotlin + Compose](#3-stack-app-kotlin--compose)
- [4. Lõi Rust](#4-lõi-rust)
  - [Phạm vi](#phạm-vi)
  - [Công cụ build](#công-cụ-build)
  - [Binding Kotlin và Rust](#binding-kotlin-và-rust)
  - [Quan hệ với userland](#quan-hệ-với-userland)
  - [Giấy phép khi port harness](#giấy-phép-khi-port-harness)
  - [Dự án tham khảo](#dự-án-tham-khảo)
- [5. Kiến trúc agent (native Rust)](#5-kiến-trúc-agent-native-rust)
- [6. Chạy và preview dự án](#6-chạy-và-preview-dự-án)
- [7. Kiến trúc đề xuất](#7-kiến-trúc-đề-xuất)
  - [Lộ trình MVP và thứ tự port](#lộ-trình-mvp-và-thứ-tự-port)
- [8. Rủi ro và câu hỏi mở](#8-rủi-ro-và-câu-hỏi-mở)
- [Nguồn](#nguồn)

## Kết luận nhanh

> **Khuyến nghị**
>
> Ba lớp rõ ràng: Kotlin + Compose cho UI và Foreground Service; một cdylib Rust chứa supervisor tiến trình, PTY, git, tìm kiếm, sandbox, và cả agent loop (provider, tool, MCP, skills, compaction); userland Termux build lại prefix riêng chỉ để chạy Node, Python, git, LSP, MCP server và dev server của dự án. Harness không chạy opencode/Bun như sidecar — mã nguồn opencode, ZCode, Kiro Crew được đọc để port ý tưởng và thuật toán sang Rust, kèm attribution. Tham chiếu chính cho harness Rust là codex-rs.

- Userland vẫn cần: targetSdk 28 để exec trong thư mục app, bootstrap Termux tự build, và xử lý phantom process killer.
- Agent nằm trong cùng tiến trình app (thư viện `.so`), nên không phụ thuộc Bun trên Android. Bun/Node chỉ còn là toolchain của dự án người dùng.
- Phase 1 nhắm vòng lặp agent tối thiểu + provider + tool file/shell, chạy được dự án Node và Python thuần. MCP, skills, compaction đi phase 2.

## 1. Runtime Linux trên máy

Quyết định vẫn là nhúng bootstrap Termux (không proot cho đường chính), nhưng vai trò thu hẹp: đây là môi trường chạy dự án, không phải nơi đặt agent.

| Phương án | Cách chạy | Ưu | Nhược |
| --- | --- | --- | --- |
| Termux bootstrap nhúng (đề xuất) | Giải nén vào `/data/data/<app>/files/usr`, exec trực tiếp, targetSdk 28 | Native bionic, có sẵn node, python, git, rg, LSP | Phải build lại toàn bộ gói với prefix riêng, tự host repo apt |
| proot / proot-distro | Chạy Ubuntu/Debian glibc qua ptrace | Có glibc, cài được gói Linux chuẩn | Chậm: một benchmark UnixBench cho thấy khoảng 44% chậm hơn native; Node khởi động chậm 2–3 lần |
| Mẹo native lib (jniLibs) | Đóng binary thành `lib<tên>.so`, exec từ `nativeLibraryDir` | Chạy được với targetSdk mới | Chỉ cho binary đóng sẵn trong APK; không cài thêm gói lúc chạy |
| chroot | Mount rootfs thật | Gần native, glibc | Cần root — loại khỏi đối tượng phổ thông |
| AndroidIDE / Code on the Go | Terminal và bootstrap kiểu Termux, tải Gradle/JDK qua `idesetup` | Chứng minh build Android trên máy là làm được | AndroidIDE đã archive (2024); Code on the Go là bản kế nhiệm |

### Build lại bootstrap với prefix riêng

```bash
# Trong repo termux-packages (chạy trên PC/CI, không phải trên máy)
# 1. Đổi package name trong scripts/properties.sh
TERMUX_APP__PACKAGE_NAME="dev.androidcode.app"
# 2. Build lại toàn bộ bootstrap với prefix mới
./scripts/run-docker.sh ./clean.sh
./scripts/run-docker.sh ./scripts/build-bootstraps.sh -f
```

Đường dẫn `/data/data/com.termux/...` bị cứng trong binary, nên không trộn gói của repo Termux chính thức với gói build cho package name của bạn. Bootstrap hiện tại build bằng NDK r28, đã hỗ trợ máy Android 15 dùng page 16 KB.

### Giấy phép Termux (GPLv3)

| Mục | Nội dung |
| --- | --- |
| termux-app | GPLv3-only. Copy code app (TermuxService, installer…) thì AndroidCode cũng phải GPLv3. |
| terminal-view, terminal-emulator | Apache-2.0 (ngoại lệ), dùng được trong app đóng nguồn, lấy qua JitPack. |
| termux-packages | Hạ tầng build Apache-2.0; mỗi gói theo license riêng. Phân phối binary GPL (bash, git…) thì phải kèm nguồn. |
| Gợi ý | Nếu open source thì có thể để toàn app GPLv3; nếu muốn đóng nguồn thì tự viết installer, chỉ dùng 2 lib Apache. Đây là gợi ý, không thay tư vấn pháp lý. |

## 2. Ràng buộc Android và cách xử lý

| Ràng buộc | Ảnh hưởng | Cách xử lý |
| --- | --- | --- |
| W^X / cấm exec (targetSdk ≥ 29) | Không exec được file tải về trong thư mục app | Giữ targetSdk 28 (vẫn cần cho toolchain userland). Lõi Rust là .so trong jniLibs, exec được cả với target mới |
| Phantom process killer (Android 12+) | Giết tiến trình con khi vượt 32, hoặc khi dùng CPU nhiều → dev server, build chết với signal 9 | Hướng dẫn người dùng chạy lệnh `device_config` qua adb / Wireless debugging |
| Tiến trình nền bị dừng | Toolchain, terminal, dev server chết khi app ra nền | Foreground service có notification + WakeLock, xin miễn tối ưu pin |
| Loại foreground service | App target 34+ phải khai báo type; Android 15 giới hạn dataSync 6 giờ/24 giờ | Với targetSdk 28 chưa bị bắt buộc; nếu sau này nâng target thì dùng `specialUse` |
| Bộ nhớ chia sẻ (/sdcard, SAF) | Theo Termux wiki, shared storage không hỗ trợ quyền exec, symlink → `node_modules`, venv hỏng | Dự án nằm trong app-private `$HOME`; chỉ dùng SAF để import/export |
| Pin, nhiệt, RAM | Build nặng làm máy nóng, LMK giết tiến trình | Giới hạn song song (`nice`, `-j2`), hiển thị nhiệt/RAM, khuyên máy 8 GB RAM trở lên (ước lượng, chưa đo) |

### Lệnh tắt phantom process killer

```bash
# Android 12L, 13 trở lên (qua adb hoặc Wireless debugging)
adb shell "/system/bin/device_config set_sync_disabled_for_tests persistent"
adb shell "/system/bin/device_config put activity_manager max_phantom_processes 2147483647"
adb shell "settings put global settings_enable_monitor_phantom_procs false"

# Android 12 (bản đầu): chỉ có lệnh max_phantom_processes, không tắt được việc kill do "excessive cpu"
# Kiểm tra lại
adb shell /system/bin/device_config get activity_manager max_phantom_processes
adb shell settings get global settings_enable_monitor_phantom_procs
```

> **Cảnh báo**
>
> Lệnh `set_sync_disabled_for_tests persistent` chặn Google Play Services ghi đè cấu hình, nhưng cũng chặn mọi cập nhật DeviceConfig từ xa khác. Onboarding nên ghi lại giá trị cũ và cho người dùng khôi phục.

## 3. Stack app: Kotlin + Compose

| Lớp | Đề xuất | Lý do / phương án khác |
| --- | --- | --- |
| Vỏ app | Kotlin + Jetpack Compose | Gần API hệ thống (service, process, WebView). Flutter/RN phải viết thêm cầu nối cho UniFFI và service |
| Chat agent | Compose gọi lõi Rust qua UniFFI | Không nhúng UI web của opencode. Phase 0 có thể dùng màn chat tối thiểu |
| Editor | Sora Editor (Rosemoe) | Native Android, TextMate + tree-sitter + LSP, LGPL-2.1. Phương án khác: CodeMirror 6 trong WebView |
| Monaco / code-server | Không khuyến nghị cho UI chính | Monaco không được thiết kế cho mobile (nhận định, chưa có benchmark); code-server cài được trên Termux nhưng là UI desktop |
| Terminal | termux terminal-view làm renderer; lõi Rust sở hữu PTY | terminal-view + terminal-emulator là Apache-2.0 |
| Git (UI) | gitoxide (`gix`) trong lõi Rust | Thuần Rust, tránh OpenSSL. Binary `git` trong userland vẫn dùng cho clone/đẩy, LFS, hook, SSH |

## 4. Lõi Rust

Lõi được compile trên PC/CI thành `libandroidcode.so`, đóng trong APK, load trong cùng tiến trình với app Kotlin (cùng UID). Đây không phải rustc chạy trên điện thoại — rustc trong userland chỉ dành cho dự án Rust của người dùng ở phase sau.

### Phạm vi

| Mô-đun | Việc làm | Ghi chú |
| --- | --- | --- |
| Agent loop | Gọi model, chọn tool, duyệt quyền, lặp đến khi xong | Port ý tưởng từ opencode / ZCode / Kiro Crew; tham chiếu cài đặt Rust của codex-rs |
| Provider | Client HTTP tới OpenAI/Codex, Claude, Gemini/Antigravity | Viết lại bằng Rust, tái dùng hợp đồng/cấu hình từ GraphRAG-AI (chưa xem chi tiết lớp này) |
| MCP client | Kết nối MCP stdio và HTTP | Dùng `rmcp` — SDK Rust chính thức, Apache-2.0, bật feature `client` |
| Skills | Đọc `SKILL.md` / catalog skill | `rmcp` có feature `skills-fs` (SEP-2640); cũng có thể port định dạng của opencode |
| Compaction | Rút gọn context khi cửa sổ đầy | Port thuật toán từ opencode (auto compact, `keep.tokens`) |
| Tool execution | Đọc/ghi file, sửa, shell, tìm kiếm | Shell chạy trong userland do Rust spawn và áp policy |
| Process supervisor | Spawn, đối env (`PREFIX`, `PATH`, `HOME`), đối thoại thoát, restart | Giữ cây tiến trình dưới Foreground Service |
| PTY | Mở terminal tương tác, resize, stdin/stdout | Bionic không export `openpty`; dùng `posix_openpt` / `grantpt` / `unlockpt` / `ptsname` |
| Git | Status, log, diff trong process; clone/đẩy qua `git` | `gix` + rustls/ring; tránh git2-rs/OpenSSL (lỗi chứng chỉ trên Android còn mở) |
| Search | Đi file theo gitignore, grep nội dung | Crate `ignore` + `grep_searcher` / `grep_regex` (cùng họ ripgrep). tantivy để phase sau: `flock` có thể lỗi ENOSYS |
| Sandbox lệnh | Giới hạn cwd, env, timeout, rlimit; hỏi duyệt trên UI | Sandbox Linux của Codex dùng bubblewrap + seccomp — chưa xác minh chạy được trên app Android không root |

### Công cụ build

```bash
# Cài target và công cụ (trên máy build / CI, không phải trên điện thoại)
rustup target add aarch64-linux-android x86_64-linux-android
cargo install cargo-ndk
# Ghim NDK r28 trở lên: mặc định căn 16 KB, khớp bootstrap Termux
export ANDROID_NDK_HOME=/path/to/ndk/28.x

# Build cdylib vào jniLibs (arm64 máy thật, x86_64 emulator)
cargo ndk -t arm64-v8a -t x86_64 -o app/src/main/jniLibs build --release

# Sinh binding Kotlin từ metadata trong .so (library mode)
cargo run --bin uniffi-bindgen -- generate \
  --library target/aarch64-linux-android/release/libandroidcode.so \
  --language kotlin --out-dir app/build/generated/uniffi
```

- Target chính: `aarch64-linux-android` (ánh xạ `arm64-v8a`). Thêm `x86_64-linux-android` cho emulator.
- `cargo-ndk` tự gán toolchain NDK. Với NDK ≤ 27 nó thêm `-Wl,-z,max-page-size=16384`; NDK r28+ đã căn 16 KB mặc định. Nên ghim r28+ để khớp bootstrap Termux.
- Kiểm tra: `llvm-readelf -lW libandroidcode.so | grep LOAD` — cột alignment nên là `0x4000` (16384).
- Công cụ khác: plugin Gradle `mozilla/rust-android-gradle` (bản 0.11 cần AGP 9). Ý kiến: bắt đầu bằng `cargo-ndk` + task Gradle, như tài liệu UniFFI gợi ý.

### Binding Kotlin và Rust

**UniFFI (đề xuất cho mặt điều khiển)**

- Sinh Kotlin từ annotation Rust: struct, enum, lỗi, hàm
- Đúng cách Mozilla dùng cho Firefox Android (application-services)
- Có async và callback; tài liệu yêu cầu JNA 5.12.0+ (`jna:...@aar`)

**JNI / jni-rs (dự phòng đường nóng)**

- Kiểm soát bộ nhớ và luồng byte chi tiết hơn
- Phù hợp stream PTY nếu callback UniFFI/JNA quá nặng
- Phải tự viết cầu nối, dễ sai

Tài liệu UniFFI Kotlin dùng JNA, mọi tham số được serialize qua biên giới. Ý kiến: API điều khiển (mở workspace, gửi prompt, git status, duyệt quyền) đi UniFFI; luồng PTY gửi theo lô, chỉ chuyển JNI nếu đo được nút thắt. UniFFI 0.33 có `uniffi-bindgen-kotlin-jni` thực nghiệm, nhanh hơn, chưa nên chốt làm mặc định.

### Quan hệ với userland

- Rust không thay userland: nó đặt `PREFIX`/`PATH`/`HOME`, rồi `fork`/`exec` binary trong bootstrap (bash, node, python, git, LSP, MCP server).
- Không còn sidecar agent. `opencode acp` / `opencode serve` không nằm trên đường chính.
- Kotlin không nói chuyện trực tiếp với toolchain: mọi lệnh đi qua lõi Rust.
- MCP server của dự án vẫn chạy trong userland; lõi Rust là MCP client (`rmcp`, transport stdio hoặc HTTP).
- LSP: Sora Editor có thể nối LSP; lõi Rust có thể spawn server và chuyển cổng/stdio — chi tiết để phase 2.

### Giấy phép khi port harness

| Nguồn | License | Khi port vào AndroidCode |
| --- | --- | --- |
| anomalyco/opencode | MIT, Copyright (c) 2025 opencode | Giữ bản quyền và toàn bộ MIT notice trong mọi bản sao hoặc phần đáng kể (thường là `LICENSE` / `NOTICE` / third-party notices) |
| zai-org/ZCode | Apache-2.0 (bản mẫu ghi Copyright 2026 Z.AI Co., Ltd) | Kèm bản Apache-2.0; file sửa phải ghi rõ đã sửa; giữ notice gốc; sao attribution trong NOTICE nếu repo có file NOTICE |
| kirodotdev/KiroCrew | Apache-2.0; NOTICE ghi Copyright Amazon.com, Inc. | Như trên, và giữ attribution từ `NOTICE` và `THIRD-PARTY-NOTICES` nếu dùng phần tương ứng |
| openai/codex (codex-rs) | Apache-2.0 | Nếu tham khảo hoặc port code, áp dụng cùng điều kiện Apache-2.0 và NOTICE của họ |
| modelcontextprotocol/rust-sdk (`rmcp`) | Apache-2.0 | Phụ thuộc crate, khai báo trong NOTICE của app |

Apache-2.0 cho phép thêm điều khoản riêng cho phần bạn viết, miễn là phần port vẫn tuân thủ mục 4 (kèm license, ghi file đã sửa, giữ notice, sao NOTICE). MIT và Apache-2.0 đều không cho quyền dùng thương hiệu: được nêu nguồn, không được tạo cảm giác sản phẩm là của họ. Đây là tóm tắt từ văn bản license, không phải tư vấn pháp lý.

### Dự án tham khảo

| Dự án | Tiêu đề | Chi tiết |
| --- | --- | --- |
| codex-rs | Harness agent viết sẵn bằng Rust | Nằm trong openai/codex, Apache-2.0. Có tool orchestrator (duyệt → sandbox → chạy), `codex-utils-pty`, git chủ yếu qua binary `git`. Đáng đọc đầu tiên khi thiết kế loop Rust. Tham chiếu chính. |
| Firefox / App Services | Rust + UniFFI trên Android quy mô lớn | mozilla/application-services: API UniFFI, compile thành `libmegazord.so`, Kotlin gọi qua JNA. Dùng được trong Firefox Android. |
| libsignal | Lõi Rust, bọc JNI/Java cho Android | signalapp/libsignal: protocol và crypto bằng Rust, xuất thư viện Java/Android. Ví dụ đường JNI thủ công, không phải UniFFI. |
| codex-termux | PTY trên Bionic | DioNanos/codex-termux mô tả shim `posix_openpt` vì Bionic thiếu ký hiệu `openpty`. Cùng chuỗi gọi với `pty.cpp` của Bionic. Repo cộng đồng, không phải upstream Codex. |

## 5. Kiến trúc agent (native Rust)

Agent là một crate trong lõi Rust, không phải tiến trình TypeScript/Bun. Mã opencode, ZCode, Kiro Crew là tài liệu thiết kế và nguồn để port, không chạy trực tiếp trên máy.

| Nguồn | Port gì sang Rust | Không port / lưu ý |
| --- | --- | --- |
| opencode | Vòng lặp tool, quyền, skills `SKILL.md`, auto compaction, cấu hình MCP | Không nhúng binary/TUI/Bun. License MIT, giữ notice |
| ZCode | Goal mode (`/goal`), subagent Explore chỉ đọc, preview/đối chiếu kết quả | CLI/TUI TypeScript (Node 24) không chạy trong app. Apache-2.0 |
| Kiro Crew | Memory, lessons, tự sinh skill, task dài, checkpoint | Gateway Python/Node và `kiro-cli` (cần tài khoản Kiro) không nằm trên đường chính. Apache-2.0 |
| codex-rs | Cấu trúc orchestrator, PTY, cách tách tool/sandbox | linux-sandbox (bubblewrap) có thể không dùng được trên Android không root |
| GraphRAG-AI | Hợp đồng provider, cách chọn model, nơi lưu key | Repo private, Python 3.11 + FastAPI + Neo4j + MCP 2.2.0; chưa đọc được file lớp provider |

### Provider và MCP

- Viết client Rust theo API từng nhà (OpenAI, Anthropic, Google). Mình chưa xác minh SDK Rust chính thức cho đủ ba nhà, nên chưa chốt crate.
- TLS: ưu tiên rustls + `ring`. Feature có sẵn `aws-lc-rs` từng lỗi khi build Android (ghi nhận trong issue gitoxide).
- `rmcp` là SDK MCP Rust chính thức (modelcontextprotocol/rust-sdk, crate `rmcp`, Apache-2.0, tokio). Client cần feature `client`; stdio dùng `transport-child-process`; HTTP dùng `transport-streamable-http-client-reqwest`. Nên chọn rustls, cân nhắc `reqwest-tls-no-provider` + `ring` trên Android.
- Neo4j/graph memory của GraphRAG nặng trên điện thoại (ý kiến). Nếu cần, gọi server qua MCP HTTP thay vì chạy Neo4j local.

## 6. Chạy và preview dự án

| Ngôn ngữ | Trên Termux arm64 | Phase |
| --- | --- | --- |
| Node.js / Bun | Tốt — `pkg install nodejs`, Bun qua TUR | 1 |
| Python | Tốt với code thuần; gói native dùng `pkg install python-numpy` thay vì pip | 1 |
| Go | Có gói `golang` | 2 |
| Rust (dự án người dùng) | Có gói `rust`, build chậm và nóng máy | 2 |
| Java / Gradle / Android | Có `openjdk-17`, `gradle`, `aapt2`; Code on the Go chứng minh build APK được | 3 |

1. **Agent (Rust) chạy dev server** — Ví dụ `npm run dev -- --host 127.0.0.1`, tiến trình do supervisor Rust giữ, nằm dưới foreground service.
2. **Phát hiện cổng** — Parse log (`Local: http://...:5173`) hoặc thử kết nối các cổng phổ biến.
3. **Preview trong WebView** — Cho phép cleartext tới 127.0.0.1 bằng network security config.
4. **Mở ra ngoài** — Mở bằng Chrome trên máy, hoặc bind 0.0.0.0 để xem trong LAN (chỉ mạng tin cậy).

## 7. Kiến trúc đề xuất

```mermaid
flowchart TB
  subgraph APK["AndroidCode APK (targetSdk 28, sideload)"]
    UI["Kotlin + Compose: file tree, chat, tabs"]
    ED["Sora Editor"]
    TV["termux terminal-view"]
    PV["WebView preview 127.0.0.1"]
    FGS["Foreground Service + WakeLock"]
    subgraph RS["Lõi Rust (cdylib, UniFFI)"]
      LOOP["Agent loop: tools, skills, compaction"]
      PROV["Provider clients\n(OpenAI/Codex, Claude, Gemini)"]
      MCP["MCP client (rmcp)"]
      SUP["Process supervisor + PTY + sandbox"]
      GIT["gitoxide + search (ignore, grep)"]
    end
  end
  subgraph UL["Userland Termux (chỉ toolchain + dự án người dùng)"]
    RT["node, python, go, rustc, bash, git"]
    LSP["LSP servers"]
    MCPS["MCP servers (stdio / HTTP)"]
    DEV["Dev server dự án"]
  end
  CLOUD["LLM API cloud"]
  UI --> LOOP
  FGS --> SUP
  TV --> SUP
  ED --> LSP
  LOOP --> PROV --> CLOUD
  LOOP --> MCP --> MCPS
  LOOP --> SUP
  LOOP --> GIT
  SUP --> RT
  SUP --> DEV
  PV --> DEV
```

### Danh sách thành phần

| Thành phần | Nội dung |
| --- | --- |
| Kotlin | Compose UI, Sora Editor, terminal-view, WebView, Foreground Service, sinh binding UniFFI |
| Rust core | Agent loop, provider, rmcp, skills, compaction, tool, supervisor, PTY, gitoxide, search, policy sandbox |
| Userland | Bootstrap Termux: bash, git, node, python, ripgrep, LSP, MCP server, dev server — không chứa agent |
| Mạng | HTTPS tới LLM; cleartext chỉ tới 127.0.0.1 cho preview |

### Lộ trình MVP và thứ tự port

Thời lượng phase 0 là ước lượng. Thứ tự port dưới đây là ý kiến: làm vòng lặp chạy được trước, rồi mới mang compaction và skill phức tạp.

1. **Phase 0 — Spike (1–2 tuần, ước lượng)** — `cargo-ndk` + UniFFI hello, giải nén bootstrap, Rust spawn `node -v` / `git --version`, mở PTY qua `posix_openpt` và vẽ lên terminal-view. Đo trên Android 12, 14, 15.
2. **Phase 1 — MVP agent + web/Node/Python** — Supervisor + policy cwd/timeout. Client provider tối thiểu (key API). Loop: chat → tool file/shell → duyệt quyền trên UI. gitoxide status + `git` clone/commit/push. Tìm kiếm `ignore`/`grep_searcher`. Sora Editor, preview WebView, Foreground Service, onboarding phantom killer. Port phần loop/tool cơ bản từ opencode và cấu trúc orchestrator của codex-rs.
3. **Phase 2 — Harness đầy đủ** — MCP client `rmcp` (stdio + HTTP). Skills và compaction port từ opencode. Chat Compose hoàn chỉnh, LSP TypeScript/Python, Go và Rust on-device, nhiều session.
4. **Phase 3 — Nâng cao** — Goal mode kiểu ZCode, memory/lessons kiểu Kiro Crew, Java/Gradle và build APK, proot-distro tùy chọn cho công cụ glibc.

## 8. Rủi ro và câu hỏi mở

Rủi ro:

- Port toàn bộ harness từ TypeScript/Python sang Rust là việc lớn; dễ lệch tính năng so với upstream. Ý kiến: đừng kỳ vọng xong ở phase 1.
- Tự duy trì kho gói Termux với prefix riêng vẫn là gánh nặng lâu dài (CI, bảo mật, ký repo).
- PTY trên Bionic cần tự viết `posix_openpt`; crate `portable-pty` có thể không gọi `openpty` được.
- UniFFI/JNA có thể chậm với stream PTY — chưa đo.
- `rmcp` + rustls/`ring` trên aarch64-linux-android chưa được mình chạy thử.
- git2-rs + OpenSSL từng lỗi chứng chỉ trên Android; `aws-lc-rs` từng lỗi khi build Android. Cần ghim TLS backend.
- bubblewrap/Landlock của Codex không chắc dùng được; sandbox thực tế ban đầu chỉ là policy + duyệt lệnh.
- Phantom killer và GPLv3 của termux-app vẫn như trước.
- Tuân thủ MIT/Apache khi port: thiếu NOTICE hoặc xóa bản quyền là rủi ro pháp lý.

Câu hỏi còn mở:

- Lớp provider trong GraphRAG-AI nằm ở đâu, hợp đồng ra sao, có OAuth không?
- Có SDK Rust chính thức nào cho Codex/OpenAI, Claude, Gemini mà nên dùng, hay tự viết client?
- Có cần Neo4j/graph memory trên máy, hay gọi GraphRAG từ server?
- UniFFI callback có đủ nhanh cho PTY, hay cần JNI? Phải đo ở phase 0.
- `gix` HTTPS/SSH + chứng chỉ hệ thống Android với rustls/`ring` đã chạy ổn chưa?

## Nguồn

- [termux-app LICENSE (GPLv3 + ngoại lệ Apache)](https://github.com/termux/termux-app/blob/master/LICENSE.md)
- [termux-packages LICENSE](https://github.com/termux/termux-packages/blob/master/LICENSE.md)
- [Build bootstrap / properties.sh](https://github.com/termux/termux-packages/blob/master/scripts/build-bootstraps.sh)
- [Termux: No more exec from data folder (#1072)](https://github.com/termux/termux-app/issues/1072)
- [Termux 16 KB page size](https://github.com/termux/termux-packages/issues/21688)
- [Phantom, cached and empty processes](https://github.com/agnostic-apollo/Android-Docs/blob/master/en%2Fdocs%2Fapps%2Fprocesses%2Fphantom-cached-and-empty-processes.md)
- [Foreground service timeouts](https://developer.android.com/develop/background-work/services/fgs/timeout)
- [Foreground service types](https://developer.android.com/develop/background-work/services/fgs/service-types)
- [Termux internal and external storage](https://wiki.termux.com/wiki/Internal_and_external_storage)
- [Benchmark proot-distro](https://github.com/termux/termux-packages/discussions/29944)
- [Code on the Go (kế nhiệm AndroidIDE)](https://github.com/appdevforall/CodeOnTheGo)
- [Support 16 KB page sizes](https://developer.android.com/guide/practices/page-sizes)
- [cargo-ndk](https://github.com/bbqsrc/cargo-ndk)
- [UniFFI Kotlin + Gradle + JNA](https://mozilla.github.io/uniffi-rs/latest/kotlin/gradle.html)
- [mozilla/rust-android-gradle](https://github.com/mozilla/rust-android-gradle/)
- [Firefox application-services (UniFFI trên Android)](https://mozilla.github.io/application-services/book/android-faqs.html)
- [signalapp/libsignal](https://github.com/signalapp/libsignal/)
- [openai/codex (codex-rs)](https://github.com/openai/codex)
- [codex-rs PTY utils](https://github.com/openai/codex/blob/main/codex-rs/utils/pty/README.md)
- [codex-rs linux-sandbox](https://github.com/openai/codex/blob/main/codex-rs/linux-sandbox/README.md)
- [Codex dùng git binary, ít dùng gix](https://github.com/GitoxideLabs/gitoxide/discussions/2873)
- [gitoxide: rustls + ring trên Android](https://github.com/GitoxideLabs/gitoxide/issues/2388)
- [git2-rs: lỗi SSL certificate trên Android](https://github.com/rust-lang/git2-rs/issues/920)
- [Crate ignore](https://docs.rs/ignore/latest/ignore/)
- [grep_searcher (libripgrep)](https://docs.rs/grep-searcher/latest/grep_searcher/)
- [tantivy flock ENOSYS trên Android](https://github.com/quickwit-oss/tantivy/issues/2480)
- [Bionic pty.cpp (posix_openpt)](https://android.googlesource.com/platform/bionic/+/refs/heads/main/libc/bionic/pty.cpp)
- [codex-termux: shim openpty](https://github.com/DioNanos/codex-termux/blob/main/patches/README.md)
- [isolatedProcess](https://developer.android.com/guide/topics/manifest/service-element)
- [rmcp — official Rust MCP SDK](https://crates.io/crates/rmcp)
- [modelcontextprotocol/rust-sdk](https://github.com/modelcontextprotocol/rust-sdk)
- [rmcp docs (feature client, transport)](https://docs.rs/rmcp/latest/rmcp/)
- [opencode LICENSE (MIT)](https://github.com/anomalyco/opencode/blob/HEAD/LICENSE)
- [ZCode LICENSE (Apache-2.0)](https://github.com/zai-org/ZCode/blob/main/LICENSE)
- [Kiro Crew LICENSE (Apache-2.0)](https://github.com/kirodotdev/KiroCrew/blob/main/LICENSE)
- [Kiro Crew NOTICE](https://github.com/kirodotdev/KiroCrew/blob/main/NOTICE)
- [Apache License 2.0 §4 Redistribution](https://www.apache.org/licenses/LICENSE-2.0)
- [codex LICENSE (Apache-2.0)](https://github.com/openai/codex/blob/main/LICENSE)
- [opencode skills / compaction](https://opencode.ai/docs/compaction)
- [Sora Editor docs](https://project-sora.github.io/sora-editor-docs/guide/getting-started)
- [Termux Libraries (terminal-view)](https://github.com/termux/termux-app/wiki/Termux-Libraries)
- [Termux Development Environments](https://wiki.termux.com/wiki/Development_Environments)
- [numpy trên Termux](https://github.com/termux/termux-packages/discussions/19126)
- [Network security configuration](https://developer.android.com/privacy-and-security/security-config)
- [Bun v1.3.14 (toolchain dự án, không phải agent)](https://github.com/oven-sh/bun/releases/tag/bun-v1.3.14)
