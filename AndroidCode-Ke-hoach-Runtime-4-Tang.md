# AndroidCode — Kế hoạch Kiến trúc Runtime 4 Tầng (Chạy Mọi Ngôn Ngữ & Framework trên Android 9 → 17)

> **Mục đích tài liệu:** Bản kế hoạch kiến trúc & lộ trình triển khai (**v1.1 — chốt cho Đợt 0–1**) giúp **AndroidCode** (Code Agent, Omni-Bots, Group Rooms, Terminal, Browser Preview) cài đặt và chạy được **mọi ngôn ngữ, thư viện và framework** (React, Vue, Next.js, Nuxt, Angular, Svelte, Tailwind, Node.js/Bun, Python/FastAPI/Django, Go, Rust, PHP/Laravel, Java, C/C++, SQLite/Redis/Postgres, Docker...) xuyên suốt **Android 9 → Android 17 (API 28 → 37)**, đồng thời giữ ranh giới tuân thủ tuyệt đối giữa bản **Google Play (`play`)** và bản **APK cài trực tiếp (`sideload`)**.
>
> **Ngày lập:** 2026-12-17 · **Phiên bản:** v1.2 (cập nhật 2026-12-18 theo hiện trạng sau Đợt 0–4, xem Phụ lục C; v1.1 từng chốt cho Đợt 0–1 — đã qua phản biện kỹ thuật & đối chiếu trực tiếp codebase, xem *Phụ lục A*) · **Nhánh:** `bots`
> **Tài liệu đi kèm:** [AndroidCode-Thiet-ke-chi-tiet-4-Tang.md](file:///d:/VibeCodeProject/AndroidCode/AndroidCode-Thiet-ke-chi-tiet-4-Tang.md) *(đặc tả triển khai v1.1 Rust/Kotlin/Web UI + Phụ lục C)* · **Tài liệu nền:** [AndroidCode-Ke-hoach-tong-the.md](file:///d:/VibeCodeProject/AndroidCode/AndroidCode-Ke-hoach-tong-the.md), [AndroidCode-Kien-truc-ky-thuat.md](file:///d:/VibeCodeProject/AndroidCode/AndroidCode-Kien-truc-ky-thuat.md), [packs/README.md](file:///d:/VibeCodeProject/AndroidCode/packs/README.md).
>
> **Quy ước:** Các con số hiệu năng/tương thích đánh dấu *(ước lượng)* chưa được đo trên thiết bị của dự án; các khẳng định đánh dấu **cần kiểm chứng** sẽ được xác nhận ở **Đợt 0 (Spike)** trước khi cam kết.

---

## Mục lục

- [1. Tóm tắt điều hành & Hiện trạng trong codebase](#1-tóm-tắt-điều-hành--hiện-trạng-trong-codebase)
  - [1.1. Bài toán thực tế](#11-bài-toán-thực-tế)
  - [1.2. Phần móng ĐÃ CÓ SẴN trong `AndroidCode`](#12-phần-móng-đã-có-sẵn-trong-androidcode)
- [2. Kiến trúc Tổng thể 4 Tầng & Phân tách 2 Bản Phát Hành (`play` vs `sideload`)](#2-kiến-trúc-tổng-thể-4-tầng--phân-tách-2-bản-phát-hành-play-vs-sideload)
  - [2.1. Sơ đồ kiến trúc định tuyến 4 Tầng](#21-sơ-đồ-kiến-trúc-định-tuyến-4-tầng)
  - [2.2. Ma trận tính năng chính xác giữa 2 bản phát hành](#22-ma-trận-tính-năng-chính-xác-giữa-2-bản-phát-hành)
- [3. Ma trận Tương thích Android 9 → 17 & Ràng buộc Phân phối](#3-ma-trận-tương-thích-android-9--17--ràng-buộc-phân-phối)
  - [3.1. Ma trận tương thích hệ điều hành (API 28 → 37)](#31-ma-trận-tương-thích-hệ-điều-hành-api-28--37)
  - [3.2. Ràng buộc đóng gói native: `useLegacyPackaging` & `libandroidcode_pty_helper.so`](#32-ràng-buộc-đóng-gói-native-uselegacypackaging--libandroidcode_pty_helperso)
  - [3.3. Android developer verification (rủi ro phân phối bản `sideload`)](#33-android-developer-verification-rủi-ro-phân-phối-bản-sideload)
- [4. Thiết kế Chi tiết Từng Tầng](#4-thiết-kế-chi-tiết-từng-tầng)
  - [4.1. Tầng 0 — Instant Preview & WASM Runtime (1–2 giây, hợp lệ Play)](#41-tầng-0--instant-preview--wasm-runtime-12-giây-hợp-lệ-play)
  - [4.2. Tầng 1 — Fast Native Runtime Pack (`LocalPackBackend` & `ExternalTermuxBackend`)](#42-tầng-1--fast-native-runtime-pack-localpackbackend--externaltermuxbackend)
  - [4.3. Tầng 2 — Universal Linux (`ProotLinuxBackend` + `AvfLinuxBackend`)](#43-tầng-2--universal-linux-prootlinuxbackend--avflinuxbackend)
  - [4.4. Tầng 3 — Remote SSH & Cloud Sandbox (`RemoteSshBackend` + `Kiri`)](#44-tầng-3--remote-ssh--cloud-sandbox-remotesshbackend--kiri)
  - [4.5. Đồng bộ Workspace giữa App và Backend ngoài (Termux / AVF / Remote / Cloud)](#45-đồng-bộ-workspace-giữa-app-và-backend-ngoài-termux--avf--remote--cloud)
- [5. Đánh giá Thực tế: Benchmark, Hạn chế, Luật Google Play, Bảo mật & Vai trò của `libracoder/kiri`](#5-đánh-giá-thực-tế-benchmark-hạn-chế-luật-google-play-bảo-mật--vai-trò-của-libracoderkiri)
  - [5.1. So sánh hiệu năng & đánh đổi giữa các phương án](#51-so-sánh-hiệu-năng--đánh-đổi-giữa-các-phương-án)
  - [5.2. 8 Hạn chế thật cần công khai rõ ràng](#52-8-hạn-chế-thật-cần-công-khai-rõ-ràng)
  - [5.3. Đánh giá chính xác repo `https://github.com/libracoder/kiri`](#53-đánh-giá-chính-xác-repo-httpsgithubcomlibracoderkiri)
  - [5.4. Bảo mật & Quản lý dung lượng](#54-bảo-mật--quản-lý-dung-lượng)
- [6. Hệ sinh thái Repo Mã nguồn mở Tham chiếu](#6-hệ-sinh-thái-repo-mã-nguồn-mở-tham-chiếu)
- [7. Lộ trình Triển khai 5 Đợt (Đợt 0 → 4) & Tiêu chí Nghiệm thu](#7-lộ-trình-triển-khai-5-đợt-đợt-0--4--tiêu-chí-nghiệm-thu)
- [8. Quyết định Kiến trúc đã chốt & Câu hỏi còn mở](#8-quyết-định-kiến-trúc-đã-chốt--câu-hỏi-còn-mở)
- [Phụ lục A — Nhật ký thay đổi v1.0 → v1.1 (chốt cho Đợt 0–1)](#phụ-lục-a--nhật-ký-thay-đổi-v10--v11-chốt-cho-đợt-01)
- [Phụ lục C — Nhật ký thay đổi v1.1 → v1.2 (hiện trạng sau Đợt 0–4)](#phụ-lục-c--nhật-ký-thay-đổi-v11--v12-hiện-trạng-sau-đợt-04)
- [Phụ lục B — Nguồn tham khảo](#phụ-lục-b--nguồn-tham-khảo)

---

## 1. Tóm tắt điều hành & Hiện trạng trong codebase

### 1.1. Bài toán thực tế
Hiện tại trên AndroidCode, AI Agent và Bots đã viết/sửa mã nguồn, quản lý workspace, chạy terminal cơ bản và mở file HTML tĩnh trong Browser tích hợp. Tuy nhiên, khi người dùng yêu cầu tạo và chạy các dự án dùng **framework hiện đại (React, Vue, Next.js, Nuxt, Tailwind, TypeScript)** hoặc **backend đa ngôn ngữ (Python, Go, Rust, PHP, Java, Postgres, Redis...)**, app gặp 5 bài toán đồng thời:

1. **Tốc độ mở preview lần đầu:** Không thể bắt người mới đợi 3–5 phút tải Linux + `npm install` chỉ để chạy thử 1 ứng dụng React/Vue.
2. **Hiệu năng I/O trên mobile:** PRoot dùng `ptrace` nên chậm đáng kể với tác vụ nhiều syscall / nhiều file nhỏ như `npm install` — *(ước lượng)* 5×–10× so với native hoặc VM AVF; sẽ đo thật ở Đợt 0.
3. **Rào cản hệ điều hành Android 9 → 17:** W^X (`targetSdk ≥ 29`), Phantom Process Killer (Android 12+), 16KB page size (Google Play yêu cầu app `targetSdk ≥ 35` hỗ trợ 16KB; thiết bị 16KB xuất hiện từ Android 15), Safer Dynamic Code Loading mở rộng sang `.so` (chỉ khi `targetSdk ≥ 37`), và áp lực RAM / LMK trên máy 4–6 GB.
4. **Ranh giới pháp lý Google Play:** Chính sách *Device and Network Abuse (Downloading Executable Code)* cấm app đăng trên CH Play tự tải binary ELF / Linux rootfs từ server ngoài về thực thi sau khi cài.
5. **Ranh giới phân phối bản `sideload`:** Từ **30/9/2026**, chương trình **Android developer verification** có hiệu lực tại Brazil, Indonesia, Singapore, Thái Lan và sẽ mở rộng **toàn cầu từ tháng 1/2027** — APK cài trên thiết bị certified phải đến từ nhà phát triển đã xác minh danh tính (chi tiết ở mục 3.3).

### 1.2. Phần móng ĐÃ CÓ SẴN trong `AndroidCode` (đối chiếu trực tiếp mã nguồn)

| Thành phần | Vị trí trong repo | Trạng thái thực tế |
| --- | --- | --- |
| Tách 2 flavor APK (`sideload` targetSdk 28 / `play` targetSdk 35) + `useLegacyPackaging = true` | [build.gradle.kts](file:///d:/VibeCodeProject/AndroidCode/android/app/build.gradle.kts#L32-L79) | **Đã có sẵn** (`LOCAL_PACKS_ENABLED` = `true`/`false`; đang bật `useLegacyPackaging` chung cho cả 2 bản vì `libandroidcode_pty_helper.so`) |
| Trait `ExecutionBackend` & `BackendRouter` định tuyến theo workspace | [lib.rs](file:///d:/VibeCodeProject/AndroidCode/rust/crates/ac-backend/src/lib.rs#L198-L212), [router.rs](file:///d:/VibeCodeProject/AndroidCode/rust/crates/ac-backend/src/router.rs) | **Đã có sẵn** (`probe_backends()`, `WorkspaceRoutedBackend`); cần mở rộng tương thích dần sang `spawn()` + `WorkspaceFs` |
| `LocalPackBackend` | [local_pack.rs](file:///d:/VibeCodeProject/AndroidCode/rust/crates/ac-backend/src/local_pack.rs) | **Đã có lõi chạy** (build env, safe extra env, atomic write); chưa xuất bản pack `.tar.zst` |
| `AvfLinuxBackend`, `RemoteSshBackend`, `ExternalTermuxBackend`, `LocalKiriBackend` | [backends.rs](file:///d:/VibeCodeProject/AndroidCode/rust/crates/ac-backend/src/backends.rs#L248-L665) | **Mới là khung stub — chưa chạy thật được trên Android:** `AvfLinux`/`RemoteSsh` đang gọi `Command::new("ssh")` (Android không có `/system/bin/ssh`) và đọc/ghi file cục bộ thay vì SFTP; `ExternalTermux` đang đọc thẳng thư mục khác UID (`EACCES`). Cần viết lại qua **`russh` + `russh-sftp`** & `WorkspaceFs` ở Đợt 2/4 |
| Trình xác thực & giải nén Pack ký Ed25519 + SHA-256 | [pack_installer.rs](file:///d:/VibeCodeProject/AndroidCode/rust/crates/ac-backend/src/pack_installer.rs), [handlers.rs](file:///d:/VibeCodeProject/AndroidCode/rust/crates/ac-daemon/src/handlers.rs#L1598-L1625) | **Đã có lõi verify & unpack**, cần nâng cấp journal/rollback + 2 public key xoay vòng ở Đợt 4 |
| Phát hiện Dev Server Port (`3000`, `5173`, `8000`, `8080`...) SELinux-safe | [port_detector.rs](file:///d:/VibeCodeProject/AndroidCode/rust/crates/ac-pty/src/port_detector.rs) | **Đã có sẵn** (lọc ANSI + loopback probe) |
| Browser tích hợp & Universal File Viewer | [PreviewScreen.kt](file:///d:/VibeCodeProject/AndroidCode/android/app/src/main/java/dev/androidcode/app/presentation/preview/PreviewScreen.kt), [BotUniversalFileViewerModal.tsx](file:///d:/VibeCodeProject/AndroidCode/web-ui/packages/ui/src/bots/BotUniversalFileViewerModal.tsx) | **Đã có sẵn**, cần nối Tầng 0 Bundler + auto-open URL dev server |
| Thư viện Rust lõi sẵn trong workspace (`reqwest` rustls, `rusqlite` bundled, `ed25519-dalek`, `sha2`, `tar`, `flate2`, `zstd`, `tokio-tungstenite`, `zeroize`) | [Cargo.toml](file:///d:/VibeCodeProject/AndroidCode/rust/Cargo.toml#L29-L66) | **Đã có sẵn** — đủ nền cho `PreviewHost`, `EsmMirror`, `OciPuller`; chỉ cần thêm `russh`, `russh-sftp`, `bitflags`, `toml` |
| Tiến trình `:core` Foreground Service, `allowBackup=false`, `largeHeap=true` & kiểm tra 16KB ELF | [CoreForegroundService.kt](file:///d:/VibeCodeProject/AndroidCode/android/app/src/main/java/dev/androidcode/app/core/CoreForegroundService.kt), [AndroidManifest.xml](file:///d:/VibeCodeProject/AndroidCode/android/app/src/main/AndroidManifest.xml#L85-L88), [verify-16kb.ps1](file:///d:/VibeCodeProject/AndroidCode/scripts/verify-16kb.ps1) | **Đã có sẵn** (`4/4 ELF PASS`). ⚠️ FGS giúp tiến trình chính ít bị LMK/freezer giết, **nhưng KHÔNG miễn Phantom Process Killer** — killer đếm tiến trình con trên toàn hệ thống, kể cả của app có FGS (xem 3.1, 4.3.1) |

---

## 2. Kiến trúc Tổng thể 4 Tầng & Phân tách 2 Bản Phát Hành (`play` vs `sideload`)

### 2.1. Sơ đồ kiến trúc định tuyến 4 Tầng

```mermaid
flowchart TB
  USER["Code Agent · Omni-Bots · Group Rooms · Terminal UI"]
  ROUTER["BackendRouter & ProjectDetector\n(rust/crates/ac-backend/src/router.rs)"]

  subgraph T0["Tầng 0: Instant Preview & WASM (Play + Sideload · Android 9-17)"]
    ESB["SPA React / Vue / TS / Tailwind\n(esbuild-wasm + @vue/compiler-sfc sau interface Transformer)"]
    WASM["Tầng 0B: WASM Runtimes\n(Pyodide Python · PGlite Postgres · sql.js · php-wasm)"]
  end

  subgraph T1["Tầng 1: Fast Native Pack (Sideload only · 0% ptrace tax)"]
    LP["LocalPackBackend ($PREFIX/bin)\nnodejs-lts · pnpm · native esbuild · python · git"]
    ET["ExternalTermuxBackend\n(SSH tới Termux sshd:8022 hoặc RUN_COMMAND)"]
  end

  subgraph T2["Tầng 2: Universal Linux (Đủ mọi ngôn ngữ glibc)"]
    PROOT["Tầng 2A: ProotLinuxBackend (Sideload · Android 9-17)\nlibproot.so (16KB, useLegacyPackaging) + Debian ARM64 / OCI Image"]
    AVF["Tầng 2B: AvfLinuxBackend (Play + Sideload · Android 15+ có Linux Terminal)\nDebian VM do người dùng bật · app nối bằng russh + russh-sftp"]
  end

  subgraph T3["Tầng 3: Remote SSH & Cloud Sandbox (Play + Sideload · Android 9-17)"]
    SSH["RemoteSshBackend & CloudSandboxBackend (russh + russh-sftp)\nPC cá nhân (Tailscale/SSH) · VPS · Daytona/E2B + Docker/Kiri"]
  end

  PORT["PortDetector & SSH PortForwarder (127.0.0.1)"]
  PREV["In-App Browser Preview + Console/Sourcemap Feedback về Agent"]

  USER --> ROUTER
  ROUTER -->|"Web SPA React/Vue (1-2s)"| T0
  ROUTER -->|"JS/TS/Python tốc độ native (Sideload)"| T1
  ROUTER -->|"Dự án glibc/apt mọi ngôn ngữ"| T2
  ROUTER -->|"Docker (Android 9-16) / GPU / Build nặng"| T3

  T0 --> PREV
  T1 --> PORT --> PREV
  T2 --> PORT
  T3 -->|"direct-tcpip Port Forward"| PORT
```

### 2.2. Ma trận tính năng chính xác giữa 2 bản phát hành

> **Nguyên tắc sống còn:** Không bao giờ nhét tính năng tự tải binary ELF/rootfs ngoài vào bản `play`, không nhét quyền Termux vào manifest bản `play`, và không đặt nút dẫn tải APK ngoài bên trong bản `play` để tránh rủi ro từ chối/khóa tài khoản Google Play Developer.

| Tầng / Năng lực | Bản **`sideload`** (APK trên web/GitHub · `targetSdk = 28`) | Bản **`play`** (Google Play Store · `targetSdk = 35`, nâng lên 37 khi Play yêu cầu) |
| --- | --- | --- |
| **Tầng 0 — Instant SPA React / Vue / Svelte / TS / Tailwind / HTML** | **Bật** (offline sau cache, 1–2 giây) | **Bật** (bundler đóng sẵn trong `assets/` của APK, chạy trong WebView) |
| **Tầng 0B — Python (`Pyodide`), Postgres (`PGlite`), SQLite (`sql.js`), PHP (`php-wasm`)** | **Bật** (tùy chọn) | **Bật** (WASM chạy trong sandbox WebView, không truy cập trực tiếp Android API — rà lại chính sách trước khi phát hành) |
| **Tầng 1 — Fast Native Pack (`node`/`pnpm`/`esbuild`/`python`) & Termux** | **Bật** (không tốn overhead `ptrace`) | **Tắt** (`LOCAL_PACKS_ENABLED = false`; ẩn quyền Termux khỏi manifest) |
| **Tầng 2A — `ProotLinuxBackend` (`libproot.so` 16KB + Debian ARM64)** | **Bật** (Android 9–17; bắt buộc `useLegacyPackaging`, xem 3.2) | **Tắt** (tránh vi phạm *Downloading Executable Code*) |
| **Tầng 2B — `AvfLinuxBackend` (Debian VM của Android)** | **Bật** khi người dùng đã bật Linux Terminal + cài `sshd` trong VM | **Bật** (cùng điều kiện — app chỉ là SSH client thuần Rust `russh`, không điều khiển VM) |
| **Tầng 3 — `RemoteSshBackend` (PC Tailscale/SSH + Cloud Sandbox)** | **Bật** (100% ngôn ngữ + Docker + GPU) | **Bật** (mô hình Replit/Codespaces, chạy 100% qua `russh` + `russh-sftp`) |
| **Phân phối** | Nhà phát triển **phải hoàn tất Android developer verification** và đăng ký package + khóa ký, nếu không APK có thể bị chặn/đẩy vào *Advanced Flow* trên máy certified | Qua Play Console |
| **`applicationId`** | **Chốt ngay trong Đợt 0** — đề xuất `dev.androidcode.app.sideload` để 2 bản cài song song không xung đột chữ ký. Prefix của pack Tầng 1 gắn cứng vào ID này (xem 4.2) | `dev.androidcode.app` |

---

## 3. Ma trận Tương thích Android 9 → 17 & Ràng buộc Phân phối

### 3.1. Ma trận tương thích hệ điều hành (API 28 → 37)

Một bộ binary biên dịch chuẩn **16KB (`-Wl,-z,max-page-size=16384`)** chạy được cả trên máy **4KB** (16KB là bội số của 4KB). Vì vậy chỉ cần **1 chuỗi build** cho mỗi ABI (`arm64-v8a`, `x86_64`).

| Đời Android | Rào cản hệ điều hành & phần cứng | Cách 4 Tầng thích ứng | Khả năng chạy thực tế |
| --- | --- | --- | --- |
| **Android 9 (API 28)** | Chưa có W^X với `execve()`, chưa có Phantom Killer, chưa có 16KB. | Sideload: T0 + T1 + T2A + T3.<br>Play: T0 + T3. | **Sideload**: ~95% local *(ước lượng)* + 100% với T3.<br>**Play**: Web/WASM local + 100% với T3. |
| **Android 10 – 11 (API 29 – 30)** | W^X cấm `execve()` file trong thư mục ghi được nếu `targetSdk ≥ 29`. Chưa có Phantom Killer. | Sideload (`targetSdk 28`) chạy T1 & T2A bình thường.<br>`libproot.so` luôn nằm trong `jniLibs/` và chạy từ `nativeLibraryDir` (bắt buộc `useLegacyPackaging`, xem 3.2). | Như Android 9. |
| **Android 12 – 14 (API 31 – 34)** | **Phantom Process Killer**: hệ thống giết tiến trình con khi **tổng số phantom process trên toàn máy** vượt ngưỡng (mặc định 32) — **kể cả khi app có FGS**; kèm giới hạn CPU cho process nền. SELinux chặn đọc `/proc/net/tcp`. | 1) Giảm **số process** (không chỉ thread): `CARGO_BUILD_JOBS=2`, `MAKEFLAGS=-j2`, `pnpm --child-concurrency=2`, `pnpm --workspace-concurrency=1`, không chạy nhiều dev server/watcher cùng lúc, ưu tiên worker dạng thread (`vitest --pool=threads`).<br>2) Bộ đếm process + cảnh báo sớm (4.3.1).<br>3) **Hướng dẫn tắt giới hạn**: Android 14+ → Developer Options → *Disable child process restrictions*; Android 12/12L/13 → cần PC: `adb shell device_config set_sync_disabled_for_tests persistent` + `adb shell device_config put activity_manager max_phantom_processes 2147483647`.<br>4) Dò port qua loopback TCP ([port_detector.rs](file:///d:/VibeCodeProject/AndroidCode/rust/crates/ac-pty/src/port_detector.rs)). | Ổn định nếu người dùng đã tắt giới hạn. Nếu chưa, dự án nhiều process (Next dev, monorepo, test song song) vẫn có rủi ro bị giết → đề xuất T3. |
| **Android 15 – 16 (API 35 – 36)** | Thiết bị **16KB page size** bắt đầu xuất hiện; Play yêu cầu app `targetSdk ≥ 35` hỗ trợ 16KB. **Linux Terminal (AVF, Debian VM)** có trên một số máy (Pixel, vài flagship có pKVM) — **nhiều máy OEM không có**. | Toàn bộ `.so` kiểm chứng qua [verify-16kb.ps1](file:///d:/VibeCodeProject/AndroidCode/scripts/verify-16kb.ps1) **và chạy thử trên máy/emulator 16KB thật**. Máy có Linux Terminal + `sshd` đã cấu hình → đề xuất T2B. Không có → Sideload dùng T1/T2A; Play dùng T0 + T3. | Máy có AVF: gần 100% ngôn ngữ local (Docker trong VM: **cần kiểm chứng**). Máy không có: như Android 12–14. |
| **Android 17 (API 37)** | 1) **Safer Dynamic Code Loading mở rộng sang native:** khi app **`targetSdk ≥ 37`**, mọi `.so` nạp bằng `System.load()` phải được đánh dấu **read-only**, nếu không sẽ ném `UnsatisfiedLinkError`.<br>2) Thay đổi bionic/loader (`execveat`) — **cần kiểm chứng** ảnh hưởng tới PRoot.<br>3) Áp lực bộ nhớ/LMK theo app — **cần dẫn nguồn chính thức** trước khi coi là ràng buộc cứng.<br>4) Linux Terminal tiếp tục được nâng cấp (kernel, Docker) — **cần kiểm chứng**. | 1) Bản `sideload` (28) và `play` (35) **hiện chưa bị ảnh hưởng**. Khi nâng `play` lên 37: chỉ nạp `.so` qua `System.loadLibrary` từ `nativeLibraryDir`; nếu buộc phải `System.load()` file trong `files/` thì `chmod 0444` trước khi nạp.<br>2) Dùng `termux/proot` bản mới nhất, chạy test trên **máy Android 17 thật** ở Đợt 0.<br>3) Biện pháp chính: giới hạn số tiến trình nặng đồng thời + theo dõi PSS tổng; `--max-old-space-size` chỉ là biện pháp phụ.<br>4) Ưu tiên chạy trong VM khi có. | Máy Android 17 có AVF: kỳ vọng cao nhất cho local; mức hỗ trợ Docker xác nhận sau spike. |

### 3.2. Ràng buộc đóng gói native: `useLegacyPackaging` & `libandroidcode_pty_helper.so`

Để **chạy `libproot.so` (và `libandroidcode_pty_helper.so`) như file thực thi** từ `applicationInfo.nativeLibraryDir`, file phải thực sự được giải nén ra ổ đĩa sau khi cài. Với AGP hiện đại (`minSdk ≥ 23`), mặc định `.so` giữ không nén trong APK → **`nativeLibraryDir` có thể rỗng**.

- **Hiện trạng trong [build.gradle.kts#L76-L79](file:///d:/VibeCodeProject/AndroidCode/android/app/build.gradle.kts#L76-L79):** dự án **đang bật `useLegacyPackaging = true` cho cả 2 flavor** vì `ac-pty` gọi [libandroidcode_pty_helper.so](file:///d:/VibeCodeProject/AndroidCode/rust/crates/ac-backend/src/lib.rs#L96-L98) trên ổ đĩa.
- **Quyết định đóng gói:**
  - **Bản `sideload`:** **bắt buộc giữ `useLegacyPackaging = true`** (cho cả `libproot.so` lẫn `libandroidcode_pty_helper.so`).
  - **Bản `play`:** giữ `useLegacyPackaging = true` chừng nào bản `play` vẫn còn dùng `libandroidcode_pty_helper.so` cục bộ; chỉ chuyển sang `useLegacyPackaging = false` (giảm dung lượng cài đặt trên Play) **sau khi** tách hẳn local PTY helper khỏi bản `play` (bản `play` mở PTY 100% qua `russh` hoặc WASM REPL).

```kotlin
// android/app/build.gradle.kts — sideload: LUÔN giữ true (libproot.so + libandroidcode_pty_helper.so).
// play: chỉ thêm selector withFlavor("distribution" to "play") đặt false SAU KHI bản play bỏ hẳn libandroidcode_pty_helper.so.
androidComponents {
    onVariants(selector().withFlavor("distribution" to "sideload")) { variant ->
        variant.packaging.jniLibs.useLegacyPackaging.set(true)
    }
}
```

- Mọi binary thực thi đặt trong `jniLibs/` bắt buộc đặt tên `lib*.so` thì Android installer mới giải nén vào `nativeLibraryDir`.
- Thêm test tự động trên máy thật: sau khi cài APK, `nativeLibraryDir/libproot.so` tồn tại và chạy được `--version`.

### 3.3. Android developer verification (rủi ro phân phối bản `sideload`)

- **Hiệu lực:** từ **30/9/2026** tại Brazil, Indonesia, Singapore, **Thái Lan** cho thiết bị certified; bắt đầu triển khai **toàn cầu từ tháng 1/2027** và mở rộng dần trong vài tháng tới mọi nguồn cài trên thiết bị certified.
- **Advanced Flow:** người dùng nâng cao vẫn cài được app chưa đăng ký bằng cách bật trong Developer Options, nhưng phải khởi động lại máy và chờ 24 giờ → hướng dẫn cài trên web phải nêu rõ, và không coi đây là kênh phân phối chính.
- **Ảnh hưởng:** APK `sideload` của nhà phát triển chưa xác minh bị đẩy vào luồng cài hạn chế (*Advanced Flow*) hoặc chặn cài → toàn bộ chiến lược phân phối bản `sideload` phụ thuộc vào việc này.
- **Việc cần làm (đưa vào Đợt 0):**
  1. Hoàn tất xác minh danh tính nhà phát triển (Play Console hoặc Android Developer Console) và **đăng ký `applicationId` + khóa ký** của bản `sideload`.
  2. Quản lý Release Signing Key `sideload` như tài sản sống còn: lưu offline/HSM, quy trình sao lưu & xoay vòng — mất khóa đồng nghĩa không phát hành cập nhật được.
  3. Theo dõi các luồng cài đặt nâng cao / tài khoản giới hạn thiết bị (loại tài khoản *limited distribution* cho dev/OSS — số thiết bị tối đa đối chiếu lại tài liệu chính thức) của Google để cập nhật hướng dẫn cài trên web.
  4. Kế hoạch dự phòng: nếu bản `sideload` bị hạn chế ở thị trường nào, người dùng vẫn có bản `play` + T0 + T3 (+ T2B nếu máy có AVF).
- **Nguồn:** [Android developer verification](https://developer.android.com/developer-verification/guides), [Expanding Android developer verification in 2027](https://developer.android.com/blog/posts/android-developer-verification-2027).

---

## 4. Thiết kế Chi tiết Từng Tầng

> Đặc tả triển khai đầy đủ (interface Rust, pipeline, cấu hình, lệnh, kiểm thử, ước lượng công việc) nằm ở tài liệu đi kèm: [AndroidCode-Thiet-ke-chi-tiet-4-Tang.md](file:///d:/VibeCodeProject/AndroidCode/AndroidCode-Thiet-ke-chi-tiet-4-Tang.md). Mục này tóm tắt các quyết định chính.

### 4.1. Tầng 0 — Instant Preview & WASM Runtime (1–2 giây, hợp lệ Play)

**Mục tiêu:** Xóa bỏ độ trễ cài đặt ban đầu. Khi AI Agent hoặc Bot vừa tạo 1 dự án **SPA** React, Vue, Svelte, TypeScript, Tailwind (nhiều file `App.tsx`, `components/*.tsx`, `App.vue`, `styles.css`, `package.json`), người dùng bấm **Preview / Run** là chạy tương tác thật trong **1–2 giây**.

**Phạm vi (chốt rõ):**
- **Hỗ trợ:** SPA client-side kiểu Vite (`index.html` + `src/main.*`, `App.vue`), client router (React Router, Vue Router), thư viện ESM thuần.
- **Không hỗ trợ ở Tầng 0:** Next.js / Nuxt / SvelteKit / Remix (cần SSR/API routes), gói native addon, API Node (`fs`, `child_process`). Router tự phát hiện (`next.config.*`, `nuxt.config.*`, dep `next`/`nuxt`) → đề xuất T1 / T2 / T3 thay vì báo lỗi khó hiểu.

#### Kiến trúc kỹ thuật chính
1. **Virtual Bundler trong `web-ui` + `PreviewHost` / `EsmMirror` trong `ac-daemon`:**
   - **Khởi đầu (đã chốt): `esbuild-wasm`** (bundle + resolve + transform) chạy trong Web Worker, **đóng sẵn trong `assets/` của APK** (không tải từ mạng; đảm bảo `WebViewAssetLoader` trả đúng `application/wasm` hoặc fallback `ArrayBuffer`). Đặt sau interface `Transformer` để sau này có thể bổ sung `oxc_transformer` native nếu cần tối ưu bước transform.
   - **Vue 3 SFC:** `@vue/compiler-sfc` chạy trong Worker riêng.
   - **CSS & Tailwind:** Tailwind browser/runtime compiler đóng sẵn local + CSS Modules / inline injection.
   - **Phân giải thư viện npm (`lucide-react`, `framer-motion`, `recharts`, `pinia`, `vue-router`, `zustand`, `three`, `dayjs`...):**
     - Đọc `package.json` → pin version chính xác vào `.androidcode/preview-lock.json` → sinh `importmap` trỏ qua `http://127.0.0.1:<preview-port>/npm/<pkg>@<exact-version>`.
     - Dùng `?external=react,react-dom,vue` để chỉ tồn tại **1 instance React/Vue duy nhất** (tránh lỗi *invalid hook call*).
     - Cache content-addressable `files/cache/npm-esm/` với quota LRU (mặc định 500 MB), kiểm tra **SHA-256** trước khi phục vụ, chỉ cho phép allowlist CDN (`esm.sh`, `cdn.jsdelivr.net`, `unpkg.com`).
2. **Mở rộng WASM đa ngôn ngữ (Tầng 0B — Đợt 3):**
   - **Python (`Pyodide`)**, **Postgres (`PGlite`)**, **SQLite (`sql.js`)**, **PHP (`php-wasm`)** chạy trong Web Worker.
3. **Vòng phản hồi về Agent & Cô lập origin:**
   - `ac-preview-shim.js` gom lỗi runtime/console → map ngược sourcemap về `src/...` → gộp trùng → đẩy về Agent.
   - Preview chạy trên **cổng TCP & origin riêng** (`http://127.0.0.1:<preview-port>`), không `addJavascriptInterface`, có session token + CSP chặn gọi ngược API daemon.

---

### 4.2. Tầng 1 — Fast Native Runtime Pack (`LocalPackBackend` & `ExternalTermuxBackend`)

**Mục tiêu:** Không tốn overhead `ptrace` cho phần lớn dự án thực tế (React/Vue/Next/Vite/Express/FastAPI) trên bản `sideload`.

1. **`ExternalTermuxBackend` — tận dụng Termux có sẵn (không tốn công CI):**
   - AndroidCode và Termux khác UID → **không đọc/chạy trực tiếp** `/data/data/com.termux/files/usr` (code stub hiện có ở [backends.rs#L248-L340](file:///d:/VibeCodeProject/AndroidCode/rust/crates/ac-backend/src/backends.rs#L248-L340) phải viết lại).
   - **2 cơ chế hợp lệ:**
     - **(a) SSH qua `russh` tới `sshd` của Termux (`127.0.0.1:8022`, khuyến nghị):** dùng lại trọn bộ `SshCore` (PTY, `SftpFs`, port-forward).
     - **(b) Intent `com.termux.RUN_COMMAND`:** chỉ cho lệnh 1 lần / khởi động `sshd`; khai báo quyền và `<queries>` **chỉ trong `src/sideload/AndroidManifest.xml`** (giữ bản `play` sạch quyền).
   - Workspace theo mục 4.5 (mặc định Remote-first trong Termux).
2. **`LocalPackBackend` — đường 1-chạm tự chủ hoàn toàn (Đợt 4):**
   - 3 gói đóng băng ký **Ed25519 + SHA-256** (`pack-base`, `pack-node`, `pack-python`, có journal rollback & 2 khóa xoay vòng), build với `LDFLAGS="-Wl,-z,max-page-size=16384"`.
   - **Prefix gắn cứng vào `applicationId` bản `sideload`** (đề xuất `dev.androidcode.app.sideload` → `/data/data/dev.androidcode.app.sideload/files/usr`), chốt cố định trước khi build pack.
   - **Work profile / user phụ (`/data/user/10/...`):** v1 chỉ hỗ trợ user chính, phát hiện sớm và cảnh báo/chuyển sang PRoot hoặc Remote.
3. **Bẫy `Vite 6–8 / Rolldown` trên `android-arm64`:** export `ESBUILD_BINARY_PATH`, tự áp override `@rollup/wasm-node` khi cần, leo thang có xác nhận sang T2A khi khớp chữ ký lỗi glibc/native addon.

---

### 4.3. Tầng 2 — Universal Linux (`ProotLinuxBackend` + `AvfLinuxBackend`)

**Mục tiêu:** Vượt giới hạn `Bionic` — chạy được **mọi ngôn ngữ `glibc` và trình quản lý gói Linux thật (`apt`/`apk`)**.

#### 4.3.1. Tầng 2A — `ProotLinuxBackend` (Bản `sideload`, Android 9 → 17)
1. **Đóng gói binary chuẩn W^X + 16KB:**
   - Biên dịch từ `termux/proot` (bản mới nhất) bằng NDK r28+ với `-Wl,-z,max-page-size=16384` cho `arm64-v8a` & `x86_64` (`libproot.so`, `libproot-loader.so`, `libtalloc.so`) trong `jniLibs/`, bắt buộc `useLegacyPackaging = true`.
   - Khởi chạy với `--kill-on-exit`, `--link2symlink`, `--sysvipc`, `-0`, `-L`, `fake-proc/*`, fallback `PROOT_NO_SECCOMP=1` nếu kernel kén.
   - **Kiểm chứng ở Đợt 0:** PRoot chạy ổn trên máy **Android 17 thật** và máy **16KB thật**.
2. **Rootfs mặc định Debian ARM64 (`glibc`, đã chốt) + `OciPuller`:**
   - Mặc định `debian:trixie-slim` / `bookworm-slim` (`glibc`, ~30 MB nén) để đạt tương thích tối đa với binary `linux-arm64-gnu` và wheel `manylinux`; Alpine (`musl`, ~5 MB) là tùy chọn.
   - `OciPuller` viết bằng Rust (ý tưởng từ `libracoder/kiri`) kéo image ARM64 từ Docker Hub/GHCR, kiểm digest từng layer, xử lý whiteout (`.wh.*`, `.wh..wh..opq`) & hard link.
3. **Chống Phantom Process Killer & quản lý RAM (đã đính chính chuẩn):**
   - Lưu `node_modules` / `target` / `.venv` trong `files/home/projects/...` (cấm `/sdcard`).
   - Giới hạn **process song song**: `CARGO_BUILD_JOBS=2`, `MAKEFLAGS=-j2`, `pnpm --child-concurrency=2`, `pnpm --workspace-concurrency=1`; ưu tiên `pnpm` (so sánh `--link2symlink` vs `package-import-method=copy` ở Đợt 0).
   - `ProcessSupervisor` đếm tổng tiến trình cùng UID (`≥ 20` cảnh báo, `≥ 28` chặn spawn mới không thiết yếu), theo dõi tổng PSS, và hiển thị banner hướng dẫn tắt *child process restrictions* khi phát hiện bị `SIGKILL` từ ngoài.

#### 4.3.2. Tầng 2B — `AvfLinuxBackend` (Cả `play` & `sideload`, máy có Linux Terminal)
- App bên thứ ba **không có quyền `MANAGE_VIRTUAL_MACHINE`** để tự bật/tạo VM → AndroidCode đóng vai **SSH client thuần Rust (`russh` + `russh-sftp`)** kết nối tới `sshd` (cổng `2222`) trong Debian VM do người dùng bật + port forwarding của app Terminal.
- `probe_backends()` chỉ **phát hiện** và hiển thị đề xuất (không tự chuyển ngầm).
- Workspace mặc định **Remote-first** qua `SftpFs` (mục 4.5).
- Docker/`kiri` trong VM chỉ bật `Capabilities::DOCKER` khi probe thật chạy được `docker run --rm hello-world` (xác nhận ở Đợt 0).

---

### 4.4. Tầng 3 — Remote SSH & Cloud Sandbox (`RemoteSshBackend` + `Kiri`)

**Mục tiêu:** Phủ trọn **5% cuối cùng** (Docker trên Android 9–16, GPU CUDA ML, build Flutter/Android APK nặng, monorepo lớn), đồng thời là cột trụ giúp bản **Google Play** chạy được **100% mọi ngôn ngữ** trên mọi đời Android 9–17.

1. **`SshCore` thuần Rust (`russh` + `russh-sftp`, dùng chung cho T1-Termux, T2B AVF và T3):**
   - Thay thế hoàn toàn `Command::new("ssh")` trong [backends.rs#L656](file:///d:/VibeCodeProject/AndroidCode/rust/crates/ac-backend/src/backends.rs#L656) → chạy mượt trên cả bản `play` không có binary `ssh`.
   - Khóa Ed25519 bọc bằng **AES-256-GCM** với master key trong Android Keystore ([KeystoreSecretStore.kt](file:///d:/VibeCodeProject/AndroidCode/android/app/src/main/java/dev/androidcode/app/core/KeystoreSecretStore.kt)); TOFU `known_hosts` và **chặn cứng** khi `HostKeyMismatch`; `direct-tcpip` tự forward cổng dev server về Browser của app.
2. **Cô lập workspace bằng Docker / Podman / `libracoder/kiri` trên host Linux (và AVF nếu Go):**
   - Chuẩn hóa qua `ContainerRuntime` trait, kiểm chứng subcommand & license thực tế của `libracoder/kiri` trước khi viết adapter.
3. **Cloud Sandbox 1-chạm (Đợt 3):**
   - Adapter `CloudSandboxProvider` cho **Daytona (`daytonaio/daytona`)** / **E2B (`e2b-dev/e2b`)** (người dùng nhập API key vào Keystore), tự `pause` khi rảnh để tiết kiệm chi phí.

---

### 4.5. Đồng bộ Workspace giữa App và Backend ngoài (Termux / AVF / Remote / Cloud)

**Vấn đề kiến trúc:** Workspace nội bộ nằm ở `files/home/projects/...`; Termux, AVF VM, Remote SSH và Cloud đều không đọc được thư mục này (code stub cũ ở [backends.rs#L476-L581](file:///d:/VibeCodeProject/AndroidCode/rust/crates/ac-backend/src/backends.rs#L476-L581) đang đọc/ghi nhầm ổ đĩa điện thoại).

**Hai chế độ (cấu hình theo workspace trong `.androidcode/runtime.toml`):**

| Chế độ | Nguồn sự thật | Cách hoạt động | Phù hợp |
| --- | --- | --- | --- |
| **A. Remote-first** *(mặc định cho T2B / T3 / Termux)* | Thư mục trên backend (`~/projects/<ws>`) | Agent / Bots / File Viewer đọc–ghi qua **`SftpFs`**; riêng **`grep` và `git` chạy trực tiếp phía server** qua exec channel (tránh kéo cả repo qua SFTP); cache đọc cục bộ cho editor. | Dự án lớn, nhiều `node_modules` / `target` |
| **B. Local-first + Sync** *(Đợt 3)* | `files/home/projects/...` trên điện thoại | Đồng bộ theo sự kiện hoặc trước lệnh chạy: đẩy diff theo SHA-256 qua SFTP, loại trừ `node_modules`, `target`, `.venv`, `dist`, `.git/objects`. Xung đột giữ bản host + lưu `.conflict-<ts>`. | Dự án nhỏ muốn sửa offline |

---

## 5. Đánh giá Thực tế: Benchmark, Hạn chế, Luật Google Play, Bảo mật & Vai trò của `libracoder/kiri`

### 5.1. So sánh hiệu năng & đánh đổi giữa các phương án

> Số liệu dưới đây là **ước lượng định hướng**, chưa đo trên thiết bị của dự án; sẽ thay bằng số đo thật sau Đợt 0 và Đợt 4.

| Tiêu chí | Tầng 0 (Web/WASM) | Tầng 1 (Native Pack) | Tầng 2A (PRoot Debian) | Tầng 2B (AVF Debian VM) | Tầng 3 (Remote/Cloud) |
| --- | --- | --- | --- | --- | --- |
| **Thời gian mở lần đầu** | **1–2 giây** | 30–60 giây tải pack | 45–90 giây tải rootfs | Tự cài VM một lần (vài phút); kết nối sau đó 2–5 giây | 2–5 giây kết nối |
| **Tốc độ `npm/pnpm install`** | **Tức thì** (ESM cache) | **Nhanh (1×)** | **Chậm (5×–10×)** | **Nhanh (~1.1×)** | **Rất nhanh (CPU PC/Server)** |
| **Tương thích `glibc` / mọi ngôn ngữ** | SPA web + Python/SQL/PHP WASM | Hạn chế (Bionic) | **~95% Linux ARM64** | **~99% Linux ARM64** | **100% (kể cả x86_64/GPU)** |
| **Chạy Docker** | Không | Không | Không (kernel chặn) | **Có thể — cần kiểm chứng** | **Có** |
| **Hợp lệ Google Play** | **Có** | **Không** (chỉ Sideload) | **Không** (chỉ Sideload) | **Có** (app chỉ là SSH client `russh`) | **Có** |
| **Công bảo trì lâu dài** | Thấp | **Cao** (tự build CI) | Thấp (kéo `apt` Debian) | Rất thấp (Google duy trì) nhưng phụ thuộc người dùng cấu hình | Thấp |

### 5.2. 8 Hạn chế thật cần công khai rõ ràng
1. **PRoot chậm trên tác vụ nhiều file nhỏ:** Giảm nhẹ bằng Tầng 0 (SPA tức thì), ưu tiên `pnpm` + lưu trong `files/`, ưu tiên AVF khi có, và bật Tầng 1 khi cần.
2. **Bản `play` trên máy không có AVF:** Không chạy được offline các ngôn ngữ biên dịch native (Go, Rust, Java, Next.js SSR, Docker) — người dùng dùng Tầng 0 (Web/WASM) hoặc nối Tầng 3 (Remote SSH / Cloud).
3. **Không cài đè APK Sideload lên bản Google Play được:** Khác chữ ký *Play App Signing* và lệch `targetSdk`. Khi thương mại hóa 2 kênh bắt buộc dùng **tài khoản Pro dùng chung (account-based)**; bản Sideload dùng `applicationId` riêng (chốt ở Đợt 0).
4. **Docker local trên máy chưa root:** Không khả thi trực tiếp trên Android; chỉ có thể trong VM AVF (nếu kiểm chứng được) hoặc qua Tầng 3.
5. **Giới hạn RAM trên máy 4–6 GB:** Không thể chạy đồng thời WebView nặng + `tsc` + `cargo build` lớn mà không bị LMK giết tiến trình; phải giới hạn tiến trình song song hoặc đẩy sang Tầng 3.
6. **Build Native Mobile (Android APK / Flutter / iOS) & GUI Desktop:** Không phù hợp chạy trong PRoot → chỉ khuyến nghị qua Tầng 3.
7. **Phantom Process Killer không tránh được hoàn toàn bằng code:** Trên Android 12–13 cần `adb` từ PC để tắt; Android 14+ cần bật tùy chọn trong Developer Options. Nếu chưa tắt, dự án nhiều process có thể bị giết giữa chừng.
8. **Phân phối Sideload phụ thuộc Android developer verification:** Có hiệu lực từ 30/9/2026 (4 nước gồm Thái Lan) và toàn cầu từ 1/2027; nếu chưa xác minh, APK có thể bị chặn/hạn chế cài trên thiết bị certified.

### 5.3. Đánh giá chính xác repo `https://github.com/libracoder/kiri`
- **Không dùng `kiri` làm container trực tiếp trên Android chưa root:** Lõi `kiri` tạo container bằng `clone3` + `CLONE_INTO_CGROUP` + Linux namespaces + `mount(overlayfs)` + `pivot_root` — bị SELinux sandbox của Android chặn với app thường (Android 9–17).
- **2 cách tận dụng giá trị cao nhất từ `libracoder/kiri`:**
  1. **Tham khảo / tái dùng lớp kéo & giải nén OCI Image thuần Rust** để kéo Docker image ARM64 về làm rootfs chạy qua `libproot.so` (Tầng 2A).
  2. **Dùng chính binary `kiri` làm container runtime nhẹ** ở nơi có Linux kernel thật: **VM AVF** (nếu kiểm chứng được) và **Remote Linux Host (Tầng 3)**.
- Kiểm chứng lại subcommand / API thực tế và giấy phép của `kiri` trước khi tích hợp.

### 5.4. Bảo mật & Quản lý dung lượng
- **Bảo mật khi Agent tự chạy code:**
  - Duyệt lệnh 3 chế độ theo workspace (*Hỏi mọi lệnh / Allowlist / Tự động*); lệnh rủi ro (`rm` ngoài workspace, `curl | sh`, sửa hệ thống rootfs, đọc file khóa) luôn bắt xác nhận.
  - Secrets (API key, SSH key) chỉ nằm trong Android Keystore, không đi vào context Agent/log/backup (`android:allowBackup="false"`), tự mask trong terminal output.
  - Mạng: T2A không cô lập mạng theo tiến trình được (ghi rõ UI); T3/Cloud dùng network policy của sandbox; có nút chặn mạng ở tầng router/proxy cho từng workspace.
  - Chuỗi cung ứng: pin version + SHA-256 (T0), chữ ký Ed25519 (pack/rootfs), digest từng layer (OCI). Preview chạy origin riêng không có bridge đặc quyền.
- **Quản lý dung lượng:**
  - Màn hình **Storage** trong Settings hiển thị dung lượng theo nhóm (rootfs Debian, OCI images, pack, cache ESM, pnpm store, `node_modules`/`.venv`/`target` theo từng dự án) + nút dọn từng mục.
  - Quota mặc định cho cache (500 MB), cảnh báo khi bộ nhớ trống < 2 GB, gợi ý `pnpm store prune` và dọn `node_modules` dự án không mở > 30 ngày (hỏi trước).

---

## 6. Hệ sinh thái Repo Mã nguồn mở Tham chiếu

| Thành phần | Repo / Công nghệ chuẩn | Vai trò áp dụng trong `AndroidCode` |
| --- | --- | --- |
| Instant Web Bundler | `evanw/esbuild` (`esbuild-wasm`), `oxc-project/oxc` (Rust), `vuejs/core` (`@vue/compiler-sfc`), `codesandbox/sandpack` | Tầng 0: biên dịch SPA React/Vue/TS/Tailwind trong 1–2 giây, hợp lệ Play Store |
| WASM Python & DB | `pyodide/pyodide`, `electric-sql/pglite` | Tầng 0B: chạy Python & PostgreSQL offline trên bản Play |
| Embedded Linux PRoot | `termux/proot`, `termux/proot-distro`, `Xed-Editor/Xed-Editor`, `Acode-Foundation/Acode` | Tầng 2A: đóng gói `libproot.so` 16KB trong `jniLibs/`, chạy Debian/Alpine ARM64 |
| SSH/SFTP thuần Rust | `warp-tech/russh`, `russh-sftp` | `SshCore` dùng chung cho T1-Termux, T2B AVF và T3 Remote (không phụ thuộc binary `ssh`) |
| Native Fast Pack | `termux/termux-packages`, `termux/termux-exec` | Tầng 1: build gói native `base` + `node` + `python` chuẩn 16KB cho Sideload |
| OCI / Container & Cloud | `libracoder/kiri`, `daytonaio/daytona`, `e2b-dev/e2b` | Tầng 2A (OCI unpacker) + Tầng 2B/Tầng 3 (container nhẹ & Cloud Sandbox 1-chạm) |
| Termux interop | `termux/termux-app` (`RUN_COMMAND` intent), `openssh` trong Termux | Tầng 1: `ExternalTermuxBackend` qua SSH `127.0.0.1:8022` hoặc intent |

---

## 7. Lộ trình Triển khai 5 Đợt (Đợt 0 → 4) & Tiêu chí Nghiệm thu

Nguyên tắc sắp xếp: **kiểm chứng giả định rủi ro trước khi cam kết (Đợt 0)** → **giá trị người dùng thấy ngay cao nhất / công bảo trì thấp nhất trước (Đợt 1)** → **chạy song song Tầng 2 & Tầng 3 `russh`/`russh-sftp` (Đợt 2)** → **hoàn thiện Play + Sync (Đợt 3)** → **tối ưu tốc độ Sideload bằng Native Pack CI (Đợt 4)**.

### Đợt 0 — Spike kiểm chứng giả định *(1–2 tuần, bắt buộc trước Đợt 2)*
- **Công việc chính:**
  1. **PRoot + Debian** trên **máy Android 17 thật** và máy **16KB page size**: `apt install`, `node`, `pnpm install` (so sánh `--link2symlink` vs `package-import-method=copy`); xác nhận `useLegacyPackaging` làm `libproot.so` chạy được từ `nativeLibraryDir`.
  2. **AVF:** trên Pixel có Linux Terminal — cài `sshd`, bật port forwarding, kết nối thử bằng `russh` từ app **không có quyền hệ thống**; thử Docker trong VM.
  3. **Đo số process đỉnh** khi chạy `pnpm install` (với `--child-concurrency=2`) + `vite dev` trong PRoot; **benchmark** `pnpm install` trên cùng 1 repo: PRoot vs Termux native vs AVF.
  4. **Phân phối:** khởi động Android developer verification; chốt `applicationId` bản `sideload` (`dev.androidcode.app.sideload`); chốt quy trình quản lý Release Keystore.
  5. **Tầng 0 PoC:** `esbuild-wasm` trong WebView (kiểm tra `WebViewAssetLoader` MIME `application/wasm`) + esm.sh `?external` đảm bảo chỉ 1 bản React.
- **Tiêu chí nghiệm thu (DoD):**
  - Báo cáo spike với kết luận **Go / No-go** cho: PRoot trên Android 17, kết nối `russh` tới AVF VM, Docker trong VM.
  - Số process đỉnh thực tế và số benchmark thật thay cho số ước lượng ở mục 5.1.
  - Trạng thái xác minh nhà phát triển + `applicationId` đã chốt.

### Đợt 1 — Tầng 0: Instant SPA React / Vue / TypeScript / Tailwind Preview *(Ưu tiên #1 — dùng chung Play & Sideload)*
- **Công việc chính:**
  1. Xây module `InstantWebPreviewEngine` (`esbuild-wasm` + `@vue/compiler-sfc` đóng trong `assets/` sau interface `Transformer`) + `PreviewHost` / `EsmMirror` (`index.sqlite`, pin version `preview-lock.json`, `?external=react,react-dom,vue`, quota LRU 500 MB, SHA-256 integrity) trong `ac-daemon`.
  2. `ProjectDetector` nhận diện SPA → nút **Run Live Preview** trên chat & File Viewer; nhận diện Next/Nuxt → đề xuất backend phù hợp.
  3. Shim bắt lỗi console/runtime → map ngược sourcemap → gộp trùng đẩy về Agent; cô lập origin riêng + session token.
- **Tiêu chí nghiệm thu (DoD):**
  - Tạo & chạy 1 app **React + Tailwind + `lucide-react`** nhiều component và 1 app **Vue 3 (`<script setup>`)** trong `≤ 2 giây` trên emulator **và ít nhất 1 máy thật tầm trung**.
  - `window.__AC_REACT_COUNT === 1` (không lỗi *invalid hook call*).
  - Bật chế độ máy bay sau lần tải đầu → mở lại vẫn chạy offline từ cache.
  - Dự án Next.js được nhận diện và hiển thị đề xuất thay vì crash.
  - `REAL_CRASH_LINES = 0`, pass cả 2 bản `sideload` và `play`.

### Đợt 2 — Tầng 2 (2A + 2B) ‖ song song Tầng 3 SSH cơ bản (`russh` + `russh-sftp`)
- **Nhánh A — Tầng 2:**
  1. Biên dịch `libproot.so`, `libproot-loader.so`, `libtalloc.so` (NDK r28+, cờ 16KB) cho `arm64-v8a` & `x86_64` → `jniLibs/`, giữ `useLegacyPackaging = true` cho `sideload`, `verify-16kb.ps1` **100% PASS**.
  2. Thêm `BackendKind::ProotLinux` và `ProotLinuxBackend` + bộ tải & xác thực **Debian ARM64** (tùy chọn Alpine + `OciPuller`).
  3. `ProcessSupervisor` (đếm process, theo dõi PSS, banner hướng dẫn tắt *child process restrictions*, chặn `npm install` trên `/sdcard`).
  4. `AvfLinuxBackend` dạng SSH client dùng `SshCore` (`russh`) + trình hướng dẫn cài `sshd` trong VM.
  5. Màn hình **Runtime Environments** (ẩn PRoot ở bản `play`, giữ AVF cho cả 2 bản) + màn hình **Storage** (mục 5.4).
  6. Nối PTY Terminal, Code Agent, Bots và `PortDetector` → tự mở Browser khi Vite/Next/FastAPI mở cổng `localhost`.
- **Nhánh B — Tầng 3 SSH cơ bản & `WorkspaceFs`:**
  1. Viết `SshCore` bằng **`russh` + `russh-sftp`** (xóa hoàn toàn `Command::new("ssh")` trong `backends.rs`), lưu khóa Ed25519 bọc AES-256-GCM trong Keystore, TOFU `known_hosts`, `PortForwarder` (`direct-tcpip`) + `RemotePortDetector`.
  2. Mở rộng `ExecutionBackend` (tương thích dần 18 crate) + trait `WorkspaceFs` (`LocalFs`, `SftpFs`, kèm `search_text()` & `git_exec()` chạy phía server), chế độ **Remote-first**, và cờ `remote_safe` + `UnsupportedOnRemoteWorkspace` cho các tool chưa migrate xong trong `ac-tools`.
  3. UI **Settings → Hosts** (thêm/test/gán backend theo workspace/Bot).
- **Tiêu chí nghiệm thu (DoD):**
  - Sideload trên emulator **và máy thật Android 12 (4 GB RAM) + máy Android 16/17**: `pnpm create vite` (1 React + 1 Vue), `pnpm install`, `pnpm dev --host 127.0.0.1`, `PortDetector` bắt cổng `5173`, mở trên Browser trong app có HMR thật.
  - Chạy 1 API **Python FastAPI** và 1 lệnh biên dịch **Go/Rust** trong PRoot Debian.
  - Kết nối 1 host SSH Linux từ cả bản **`play`** lẫn `sideload`: Agent sửa file qua `SftpFs`, grep/git phía server, chạy `vite` từ xa, preview có HMR mượt trên Browser của app.
  - `verify-16kb.ps1` pass toàn bộ `.so`, `REAL_CRASH_LINES = 0`.

### Đợt 3 — Cloud Sandbox + `kiri` + Tầng 0B WASM + Local-first Sync *(Hoàn thiện bản Play)*
- **Công việc chính:**
  1. Adapter `CloudSandboxProvider` (Daytona / E2B) cho người dùng bản Play không có PC riêng.
  2. Chuẩn hóa tích hợp Docker / Podman / `libracoder/kiri` trên host Linux (và VM AVF nếu Đợt 0 kết luận Go).
  3. Bổ sung **Pyodide (Python WASM)** + **PGlite (Postgres WASM)** + `sql.js` vào Tầng 0B.
  4. Chế độ **Local-first + Sync** (mục 4.5).
- **Tiêu chí nghiệm thu (DoD):**
  - Chạy `docker` / `vite` trên Cloud Sandbox từ bản `play`, preview trong app.
  - Chạy script Python (`numpy`/`sqlite`) & truy vấn Postgres WASM offline trên bản `play`.
  - Sửa file offline ở chế độ Local-first, có mạng lại tự đồng bộ, xử lý đúng xung đột.

### Đợt 4 — Tầng 1: Fast Native Runtime Pack *(Tối ưu tốc độ cho Sideload)*
- **Công việc chính:**
  1. Viết lại `ExternalTermuxBackend` dùng `SshCore` tới `sshd` Termux (`127.0.0.1:8022`) hoặc intent `RUN_COMMAND` (khai báo quyền riêng trong `src/sideload/AndroidManifest.xml`).
  2. Workflow GitHub Actions tự build, quét 16KB và ký Ed25519 (2 khóa xoay vòng) cho `pack-base`, `pack-node`, `pack-python` với prefix của **`applicationId` bản `sideload`** + nâng cấp `pack_installer.rs` có journal/rollback.
  3. `BackendRouter` tự chọn đường Native (`LocalPack`) cho `git`/`node`/`pnpm`/`python`, leo thang có xác nhận sang `ProotLinux` khi khớp chữ ký lỗi glibc/native addon.
- **Tiêu chí nghiệm thu (DoD):**
  - Benchmark `pnpm install` trên cùng repo React/Vue: Tầng 1 nhanh hơn Tầng 2A ít nhất **3×** (so với số đo thật ở Đợt 0).
  - Từ chối gói giả mạo (sai chữ ký Ed25519 / SHA-256 / `PrefixMismatch`), kill giữa chừng tự rollback sạch.
  - Cảnh báo đúng khi chạy ở user phụ / work profile.

### Ma trận thiết bị nghiệm thu (áp dụng mọi đợt)

| Thiết bị | Mục đích |
| --- | --- |
| `emulator-5554` (x86_64) | CI / regression nhanh |
| Máy thật 4 GB RAM, Android 12 | Phantom Process Killer + LMK |
| Samsung (One UI) & Xiaomi (HyperOS/MIUI) | Cơ chế giết app nền / tối ưu pin đặc thù OEM |
| Pixel Android 16/17 có Linux Terminal | AVF (`russh` + port-forward), hành vi Android 17 |
| Máy hoặc emulator **16KB page size** | Kiểm chứng ELF alignment khi chạy thật |

---

## 8. Quyết định Kiến trúc đã chốt & Câu hỏi còn mở

**Đã chốt (v1.1 cho Đợt 0–1; v1.2 cập nhật theo hiện trạng 2026-12-18, các mục 8–15 là bổ sung v1.2):**
1. **Giữ 2 flavor `play` / `sideload`** với tài khoản Pro dùng chung; bản `sideload` tách `applicationId` riêng (đề xuất `dev.androidcode.app.sideload`, chốt ở Đợt 0) và hoàn tất Android developer verification.
2. **Tầng 0 khởi đầu bằng `esbuild-wasm` + `@vue/compiler-sfc`** đóng sẵn trong `assets/` sau interface `Transformer`; `oxc` native là tối ưu về sau.
3. **Tầng 2A mặc định Debian ARM64 (`glibc`)**, Alpine là tùy chọn.
4. **Mọi kết nối SSH/SFTP (T1-Termux, T2B AVF, T3 Remote) dùng chung `SshCore` thuần Rust (`russh` + `russh-sftp`)** — loại bỏ hoàn toàn `Command::new("ssh")`.
5. **Workspace cho backend ngoài mặc định Remote-first** qua `WorkspaceFs` / `SftpFs`, kèm `search_text()` & `git_exec()` chạy phía server; mọi tool chạm workspace phải đi qua `WorkspaceFs`/`spawn()` (cờ `remote_safe` + `UnsupportedOnRemoteWorkspace` trong lúc chuyển đổi `ac-tools`).
6. **Quyền Termux tách riêng vào `src/sideload/AndroidManifest.xml`**; `useLegacyPackaging` ở bản `play` chỉ tắt sau khi bản `play` không còn gọi `libandroidcode_pty_helper.so`.
7. **`BackendKind::LocalKiri`** đánh dấu `#[deprecated]`, `status() -> Unavailable` (chỉ giữ tương thích build); `kiri` chỉ dùng làm `ContainerRuntime::Kiri` trên host Linux (T2B/T3) và tham khảo lớp kéo/giải nén OCI cho T2A.
8. **(v1.2) Tầng 2B AVF và Cloud Sandbox hoãn khỏi v1** (D-031 C1/C6): P0-05, P2-08, P3-02 là DROPPED. Giữ trait, không có provider; UI ẩn mục Cloud, AVF hiển thị `Unavailable` kèm lý do.
9. **(v1.2) Tầng 2A PRoot = GO có điều kiện** (D-031 C2, EMULATOR_ACCEPTED): libproot chạy trên AVD API 37 (4 KB và 16 KB) và Galaxy S10 (arm64, API 31). Workload Debian x86_64 trên AVD 16 KB lỗi SIGBUS (rootfs x86_64 cần 4 KB); arm64 trên máy 16 KB thật chưa thử.
10. **(v1.2) Bỏ `php-wasm` và adapter `kiri` khỏi v1** (D-031 C7/C8): giấy phép php-wasm chưa rõ, kiri không chạy được trên Android và CLI chưa xác minh. Container trên host chỉ hỗ trợ Docker (đã thử thật) và Podman (chưa thử). PHP chạy qua SSH/PRoot.
11. **(v1.2) Bản sideload mang đúng 6 file `libproot*`/`libtalloc*`** (+ `libandroid-shmem`), cả debug lẫn release, tất cả 16 KB PASS (D-033). Bản `play` mang 0 file như vậy (I-1).
12. **(v1.2) `WorkspaceFs` đã được chuyển** cho các tool trong `ac-tools` (P2-03, cờ `remote_safe` chỉ đặt khi có test thật trên `SftpFs`); `Command::new("ssh")` đã bị loại (P2-01).
13. **(v1.2) BUG-9 (S3) chấp nhận cho v1** (D-033): `ToolDispatcher::new` giữ nguyên; `spill_dir`, `economizer_*`, `CrewCoordinator` dùng `workspace_root/.androidcode`, trên workspace remote là thư mục placeholder cục bộ. Backlog v2.
14. **(v1.2) Cổng chất lượng**: baseline clippy (BUG-10) và rustfmt drift (B-02) được chấp nhận; cổng chỉ chặn lỗi mới (`check-fmt-regressions.ps1`, set-diff clippy).
15. **(v1.2) Đợt 4**: `pack_installer` có journal/rollback/2 khóa/PrefixMismatch (P4-01), Termux 8022 đã chạy thật (P4-03); build pack CI (P4-02) và benchmark T1 so với T2A (P4-05) chờ chạy `packs.yml` trên GitHub.

**Câu hỏi còn mở (trả lời sau Đợt 0):**
1. PRoot có ổn định trên Android 17 thật và máy 16KB không?
2. App thường có kết nối `russh` vào VM AVF ổn định qua port forwarding không? Docker trong VM có chạy được không?
3. Số process đỉnh thực tế khi chạy `pnpm install --child-concurrency=2` + `vite dev` — có vượt 32 không, và `--link2symlink` hay `package-import-method=copy` nhanh hơn?
4. Có cung cấp gói Cloud Sandbox trả phí cho bản Play không (ảnh hưởng chi phí vận hành và mô hình tài khoản)?

---

## Phụ lục A — Nhật ký thay đổi v1.0 → v1.1 (chốt cho Đợt 0–1)

| # | Phiên bản | Thay đổi | Mục |
| --- | --- | --- | --- |
| 1 | v1.1 | Thêm rủi ro **Android developer verification** cho bản `sideload` (30/9/2026 tại 4 nước gồm Thái Lan, 1/2027 toàn cầu) | 1.1, 2.2, 3.3, 5.2, Đợt 0 |
| 2 | v1.1 | Đính chính: FGS **không** miễn Phantom Process Killer; thread/socket env vars không giảm process; `--max-old-space-size` chỉ giới hạn heap từng tiến trình | 1.2, 3.1, 4.3.1 |
| 3 | v1.1 | Đính chính AVF: app thường không điều khiển VM → `AvfLinuxBackend` là SSH client, phát hiện chứ không tự chuyển; Docker/kernel đánh dấu cần kiểm chứng | 2.1, 2.2, 3.1, 4.3.2, 5.1 |
| 4 | v1.1 | Đính chính Safer Dynamic Code Loading Android 17: `.so` phải read-only khi `targetSdk ≥ 37` | 3.1 |
| 5 | v1.1 | Thêm yêu cầu `useLegacyPackaging` cho `libproot.so`; đính chính `ExternalTermuxBackend` khác UID; cố định prefix theo `applicationId` sideload + cảnh báo work profile | 3.2, 4.2, 4.3.1 |
| 6 | v1.1 | Thêm thiết kế **Đồng bộ Workspace** (`Remote-first` / `Local-first`), giới hạn Tầng 0 ở SPA + `?external=react` + LRU/SHA-256, Bảo mật & Storage, Đợt 0 (Spike) + Ma trận thiết bị thật | 4.1, 4.5, 5.4, 7 |
| 7 | v1.1 *(codebase)* | **Đối chiếu codebase:** chỉ rõ `AvfLinuxBackend`/`RemoteSshBackend` hiện đang gọi `Command::new("ssh")` + đọc/ghi cục bộ → bắt buộc thay bằng `SshCore` thuần Rust (`russh` + `russh-sftp`) + `WorkspaceFs` (`search_text()`/`git_exec()` phía server) + rào chắn `remote_safe` cho `ac-tools`; gắn `#[deprecated]` cho `BackendKind::LocalKiri` | 1.2, 2.1, 4.4, 4.5, Đợt 2, 8 |
| 8 | v1.1 *(codebase)* | **Đối chiếu `build.gradle.kts` & `AndroidManifest.xml`:** làm rõ `useLegacyPackaging = true` hiện đang phục vụ cả `libandroidcode_pty_helper.so`; tách quyền Termux riêng vào `src/sideload/AndroidManifest.xml`; kiểm tra MIME `.wasm` + `ArrayBuffer` fallback + CSP/nonce trên cùng `preview-port`; thêm `pnpm --child-concurrency=2` & benchmark `--link2symlink` vs `copy`. *(Bản v1.2 sẽ phát hành sau khi có số đo thật từ Đợt 0.)* | 1.2, 3.1, 3.2, 4.1, 4.2, Đợt 0 |

## Phụ lục B — Nguồn tham khảo
- Android developer verification — https://developer.android.com/developer-verification/guides
- Expanding Android developer verification in 2027 — https://developer.android.com/blog/posts/android-developer-verification-2027
- Android 17 Beta 4 (Safer Dynamic Code Loading cho native library) — https://developer.android.com/blog/posts/the-fourth-beta-of-android-17
- Termux `RUN_COMMAND` intent — https://github.com/termux/termux-app/wiki/RUN_COMMAND-Intent
- Termux: Phantom Process Killer — https://github.com/termux/termux-app/issues/2366


## Phụ lục C — Nhật ký thay đổi v1.1 → v1.2 (hiện trạng sau Đợt 0–4)

Ngày: 2026-12-18. Nguồn sự thật: `.agent/DECISIONS.md` (D-021, D-031, D-032, D-033), `.agent/tasks.yaml`, `FINAL_REPORT.md`.

| # | Phiên bản | Thay đổi | Mục | Căn cứ |
| --- | --- | --- | --- | --- |
| 1 | v1.2 | AVF (`AvfLinuxBackend`) và Cloud Sandbox hoãn khỏi v1; P0-05, P2-08, P3-02 = DROPPED | 2.1, 4.3, 4.4, 7 (Đợt 2, 3), 8 | D-031 C1/C6 |
| 2 | v1.2 | PRoot (T2A) = GO có điều kiện, gắn cờ EMULATOR_ACCEPTED; ghi rõ workload Debian x86_64 trên AVD 16 KB lỗi SIGBUS và arm64 16 KB thật chưa thử | 4.3, 5.1, 7 (Đợt 0, 2) | D-031 C2, `docs/spike/REPORT-dot0.md` |
| 3 | v1.2 | Bỏ `php-wasm` khỏi Tầng 0B và bỏ adapter `kiri`; giữ Docker, Podman chưa thử | 4.4, 5.3, 7 (Đợt 3) | D-031 C7/C8, P3-01 |
| 4 | v1.2 | Bản sideload có 6 file `libproot*`/`libtalloc*` (+ `libandroid-shmem`) ở cả debug và release; `play` = 0 | 3.1, 3.2, 7 (Đợt 2) | D-033, `G-FULL-FINAL-3/proot-entries-in-apks.log` |
| 5 | v1.2 | `WorkspaceFs`/`SftpFs`/`SshCore` (russh + russh-sftp) đã triển khai; `Command::new("ssh")` đã bị loại; `remote_safe` chỉ đặt khi có test thật | 4.4, 4.5, 7 (Đợt 2) | P2-01..P2-04 |
| 6 | v1.2 | Local-first Sync (manifest, xung đột `.conflict-<ts>`) đã triển khai và test trên Docker sshd thật | 4.5, 7 (Đợt 3) | P3-04 |
| 7 | v1.2 | Pyodide, PGlite, sql.js đã chạy trong WebView (wasm-runtime 20/20, `WasmReplUiTest` 1/1 trên emulator-5554) | 4.1, 7 (Đợt 3) | P3-03 |
| 8 | v1.2 | Đợt 4: `pack_installer` journal/rollback/2 khóa/PrefixMismatch; Termux 8022 và RUN_COMMAND chạy thật; build pack CI và benchmark T1 chưa chạy | 4.2, 7 (Đợt 4) | P4-01, P4-03, P4-02, P4-05 |
| 9 | v1.2 | Ghi nhận BUG-9 (S3, chấp nhận v1) và BUG-10 (baseline clippy/fmt) | 8 | D-031, D-033 |
| 10 | v1.2 | Phần chưa nối dây: `OciPuller`, `ContainerHost`, leo thang P4-04, cảnh báo user phụ phía Kotlin | 7 (Đợt 2, 3, 4) | `FINAL_REPORT.md` mục 4 |

