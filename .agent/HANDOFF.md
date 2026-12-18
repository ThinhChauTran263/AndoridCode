# HANDOFF - AndroidCode Runtime 4 Tang (cap nhat 2026-12-17T21:46:24+07:00)

> **Worktree duy nhat duoc phep sua:** `D:\VibeCodeProject\AndroidCode\.worktrees\runtime-4-tier` (nhanh `runtime-4-tier`; HEAD truoc commit docs nay `2174ae09`).
> **TUYET DOI KHONG** sua repo goc, ma nguon (rust/, android/, web-ui/) hay nhanh swarm/* tu day. Chi agent tai lieu sua `.agent/*.md` va `.agent/tasks.yaml`.

## 0. HIEN TRANG HIEN TAI (uu tien hon cac muc 1-7 ben duoi, la lich su)

- CAP NHAT 2026-12-18T11:12+07:00: G-FULL-FINAL-6 tren HEAD fa40859eb PASS (chi cargo-fmt-all=1 va clippy-all-targets=101 la baseline BUG-10; fmt-regressions 0, clippy new_distinct=0, 385->200). Xem .agent/evidence/G-FULL-FINAL-6/REPORT.md. Tiep: P3-01 (B-C14-1) khi Docker engine chay; BUG-9 cho nguoi quyet; viet FINAL_REPORT.md.

- CAP NHAT 2026-12-18T10:57:15+07:00: BUG-17 (S1) va BUG-18 (S2) DONE (commit 7cae8a783, 07f2c407a). Dem lai tasks.yaml: tong 65 - ACCEPTED_BASELINE 1, DONE 55, DROPPED 3, IN_PROGRESS 1, NEEDS_DEVICE 4, OPEN 1. Tiep: G-FULL (gfull6.sh).

- CAP NHAT 2026-12-17T23:29:38+07:00: P3-01, P3-03, P4-03 DONE (xem D-032 va .agent/evidence/P4-03/live/LIVE-REPORT.md). P4-03 co Termux THAT tren emulator-5554 (da go sach). Con NEEDS_DEVICE: P0-06, P2-10, P3-05, P4-02, P4-05. RF8M718CK6F khong ket noi.

- Quyet dinh: D-031 - DROPPED P0-05, P2-08, P3-02; T2A = GO co dieu kien (EMULATOR_ACCEPTED); P0-04 va P0-08 DONE; bo php-wasm/kiri; baseline clippy+fmt duoc duyet.
- Task: ACCEPTED_BASELINE 1, DONE 48, DROPPED 3, NEEDS_DEVICE 5, OPEN 1, TODO 0. Khong con TODO da mo khoa; P4-05 NEEDS_DEVICE (PARTIAL_ACCEPTANCE, NO_T1_BENCHMARK): xem .agent/evidence/P4-05/ACCEPTANCE.md.
- BUG/FIX chua DONE: BUG-9 (S3, OPEN), BUG-10 (S3, ACCEPTED_BASELINE). BUG-9 CHUA SUA, can con nguoi chap nhan.
- Con nguoi can lam: xem `.agent/HUMAN_REQUEST.md`.
- **Swarm dang chay (theo dieu phoi):** ui-p3-03, p4-03-termux, p4-02-packkey, p2-10-wiring, p3-05-android-cleanup, proot-chain, clippy-baseline.
  - Quan sat luc ghi (git): swarm/p3-05 da gop (f87c5702 + 2174ae09); swarm/ui con 2 commit chua gop (tip 9c68bdc5); swarm/p4-02, swarm/p4-03b, swarm/proot-chain, swarm/p2-10 dang o 833df62d, chua co commit moi. Ten nhanh <-> agent la suy luan, doi chieu lai bang git branch.

**Viec dieu phoi can lam:**
1. Gop tung nhanh swarm/* vao runtime-4-tier (moi nhanh 1 merge commit); sau moi lan gop chay check-invariants, check-play-compliance, check-anti-fake va test crate lien quan.
2. Cap nhat tasks.yaml (DONE chi khi co bang chung cua swarm da gop), go co LICENSE_DECISION_PHP / KIRI_UNVERIFIED / NEEDS_HOST / PODMAN_UNVERIFIED khi P3-01, P3-03 xong (D-031).
3. Chay G-FULL cuoi cung tren runtime-4-tier.
4. Viet FINAL_REPORT.md (ghi ca rui ro arm64 tren may 16KB that chua thu, EMULATOR_ACCEPTED) va kiem toan muc 8 cua AndroidCode-Prompt-Trien-khai.md.
5. Go worktree swarm da gop bang git worktree remove (KHONG dung --force).

---

> **CẬP NHẬT TIẾP QUẢN 2026-12-17T12:49+07:00:** đã đóng **FIX-1** (hồi quy rustfmt, `DECISIONS.md` D-006). G-FAST nay BẮT BUỘC chạy `scripts/check-fmt-regressions.ps1`. Chú thích allowlist dùng mã ngắn `ALLOWLIST(runtime-4-tier): (a) P2-03 fs|list|search|git|spawn` / `(b) ckpt blobs|ckpt manifests|ckpt store|spill cache` (giữ cùng dòng, ≤ 100 ký tự). `rustfmt --check` qua stdin luôn exit 0 — phải đếm dòng `Diff in`. Mở **BUG-1 (S2)**. Task kế tiếp: **P2-02**.

---

## 1. Tài liệu nguồn sự thật (BẮT BUỘC đọc trước khi viết dòng code đầu tiên)

1. `AndroidCode-Ke-hoach-Runtime-4-Tang.md` (v1.1)
2. `AndroidCode-Thiet-ke-chi-tiet-4-Tang.md` (v1.1 — đặc biệt Phần 0.3, Phần 1.9, Phần 2.2, 2.5, Phần 4, Phần 5.1, Phụ lục C.6, C.8, C.9)
3. `.agent/DECISIONS.md` (nguyên văn `D-004` & `D-005` — cổng con người, quy tắc thiết bị, Chính sách sửa lỗi Mục 2B)
4. `.agent/COMMANDS.md` (toàn bộ lệnh build/test/NDK 16KB/Gradle/compliance đã xác minh trên Windows PowerShell 5.1)
5. `.agent/tasks.yaml` (backlog + trạng thái + DoD + danh sách evidence)
6. `.agent/DISCREPANCIES.md` (các lỗi pre-existing — KHÔNG trộn sửa vào task trừ khi thuộc BUG theo mục 2B)

---

## 2. Hiện trạng ĐÃ HOÀN THÀNH & ĐÃ COMMIT (20 tasks DONE + 2 spikes S10)

| Nhóm | Tasks DONE | Commit gần nhất / ghi chú |
| --- | --- | --- |
| Cổng đầu & S1 Bug | `HG0-01` (`ee4c9a35`), `BUG-WV` (`5a4bdb5c`) | `sideload` = `dev.androidcode.app.sideload`, `play` = `dev.androidcode.app`, giữ `namespace = dev.androidcode.app`. Dual-WebView thật PASS 4/4 (emulator-5554 + S10, cả 2 flavor). |
| Đợt 0 | `P0-01`, `P0-02`, `P0-03`, `P0-07` + **S10 spike `P0-04` & `P0-06`** (`3d94fbc3`) | `P0-04` PASS trong sandbox app S10 (Android 12/4KB ONLY — giữ `NEEDS_DEVICE` cho Android 17/16KB; KHÔNG kết luận Go cho `P2-06`/`P2-07`). `P0-06` đã đo default & unlimited, đã **khôi phục mặc định `device_config`** và dọn `files/spike_proot`. |
| Đợt 1 (100% DONE) | `P1-01` .. `P1-13` (`88ac870a`, `663a278e`) | 6 fixture `tests/fixtures/t0/*`, PreviewHost cổng riêng + EsmMirror + CSP nonce + cookie HttpOnly, Tier 0 WebView + Chrome PASS trên cả `emulator-5554` và S10 (`RF8M718CK6F`), `REAL_CRASH_LINES=0` cả 2 flavor. |
| Đợt 2 (khởi đầu) | **`P2-01`** (`1e0f513e`) | `rust/crates/ac-backend/src/ssh/{keys.rs,known_hosts.rs,session.rs,mod.rs}`: `russh 0.66.2` (`ring` backend, không dùng `aws-lc-rs`) + `russh-sftp 4.0.0` + `aes-gcm 0.10.3`. Xóa hoàn toàn `Command::new("ssh")` khỏi `backends.rs`. 30/30 test `ac-backend` PASS với Docker `openssh-server`, `cargo ndk` arm64-v8a + x86_64 16KB PASS (4/4 ELF), `check-anti-fake` 0 vi phạm. |

---

## 3. Danh sách ĐÚNG 10 TASK CÒN LẠI ĐƯỢC MỞ KHÓA (làm tuần tự, mỗi task 1 commit + evidence)

> **Lưu ý quan trọng:** KHÔNG tự mở các task bị khóa (`P2-06`, `P2-07`, `P2-08`, `P0-05`, `P0-08`, `P2-10`, `P3-02`, `P3-05`, `P4-02`, `P4-04`, `P4-05`).

1. **`P2-02` — `SftpFs` (`ac-backend/src/ssh/sftp_fs.rs`)**
   - Implement `WorkspaceFs` trên `SshCore::open_sftp()` (`russh-sftp 4.0.0`) + `SshCore::exec()`:
     - `read`, `write_atomic` (ghi file tạm cùng thư mục + `posix_rename` hoặc fallback `remove`+`rename`), `list` (bỏ qua `.git`, `node_modules`, `target`, `.venv`, `dist`; chặn symlink thoát root), `stat`, `remove` (hỗ trợ `recursive`), `rename`, `watch` (`inotifywait` hoặc polling `find -newer` 2s), `search_text` (`rg` fallback `grep -rnE` chạy trên host qua `SshCore::exec`), `git_exec` (`git` chạy trên host qua `SshCore::exec`), `content_hash_hint() -> false`.
     - Nối `RemoteSshBackend::workspace_fs()` (và `AvfLinuxBackend::workspace_fs()`) trả `Arc<SftpFs>` khi `ssh_core` sẵn sàng (thay `UnavailableWorkspaceFs`).
   - Test tự động với Docker `lscr.io/linuxserver/openssh-server` (xem mục 5).

2. **`P2-03` — Chuyển `ac-tools` sang `WorkspaceFs` / `ExecutionBackend::spawn()`**
   - Theo thứ tự Thiết kế mục 0.3: `search.rs` → `git.rs` → `jobs.rs` → `repo_map.rs` → `checkpoint.rs` → `formatters.rs` → `document.rs` → `lsp.rs` (và `patch.rs`/`multi_edit`/`read_image`/`cd` nếu chạm file workspace).
   - Cập nhật `is_remote_safe_tool()` + `ToolDefinition.remote_safe` trong `ac-tools/src/lib.rs` (và `ac-agent/src/tools_dispatch.rs`) cho các tool đã chuyển.
   - Bỏ các dòng `#[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): group (a) ...` ở những chỗ đã chuyển sang `WorkspaceFs`/`spawn()`. Tool nào giữ `remote_safe = false` (vd. `lsp` nếu cần stdio stream riêng hoặc `enter_worktree`/`exit_worktree`) phải ghi rõ lý do trong `.agent/DECISIONS.md` và vẫn trả `UnsupportedOnRemoteWorkspace`.
   - Test chạy tool trực tiếp trên `SftpFs` + Docker `openssh-server` (chứng minh không đọc/ghi nhầm ổ cục bộ).

3. **`P2-04` — `PortForwarder` + `RemotePortDetector`**
   - Implement trong `ac-backend/src/ssh/port_forward.rs` (hoặc mở rộng `ac-pty/src/port_detector.rs` + `ac-backend`):
     - `RemotePortDetector`: parse stdout/stderr dev server + polling định kỳ 3s (`ss -ltnH` Linux / `lsof -nP -iTCP -sTCP:LISTEN` macOS) qua `SshCore::exec`.
     - `PortForwarder`: mở `TcpListener` trên `127.0.0.1:<port>` (ưu tiên giữ cùng số cổng nếu trống, fallback cổng ngẫu nhiên), chuyển tiếp hai chiều qua `SshCore::open_direct_tcpip("127.0.0.1", remote_port, ...)`.
     - Nối `RemoteSshBackend::expose_port()` gọi `PortForwarder` thật.
   - Test live với Docker `openssh-server`: chạy HTTP + WebSocket echo/HMR server bên trong container → forward qua `PortForwarder` → client kết nối `127.0.0.1:<local_port>` verify HTTP 200 + WebSocket roundtrip!

4. **`P2-05` — `hosts.toml` + Probe năng lực + UI `Settings -> Hosts`**
   - Rust (`ac-backend/src/ssh/hosts.rs` + `ac-daemon/src/zcode_bridge_adapter.rs`):
     - `hosts.toml` tại `files/config/hosts.toml` đúng schema Phụ lục C.8 (CHỈ `key_ref = "keystore:ssh/<id>"`, TUYỆT ĐỐI không chứa secret — I-4).
     - Probe 1 lệnh đúng Phụ lục C.8 qua `SshCore::exec` → parse ra `HostProbeReport` + `Capabilities` (`NODE`, `PYTHON`, `DOCKER`, `GPU`, `tmux`, `disk_free_kb`, `cpus`, `os`, `arch`).
     - RPC endpoints dưới `androidcode-extensions` (`hosts.list`, `hosts.upsert`, `hosts.delete`, `hosts.probeKey`, `hosts.confirmTofu`, `hosts.testAndProbe`, `hosts.generateKey`, `hosts.getPublicKey`).
   - Web UI: màn hình **Settings → Hosts** (thêm/sửa/xóa host, hiển thị fingerprint TOFU xác nhận, nút Test Connection + kết quả probe, Copy Public Key). Chạy `pnpm build` + Vitest tests.

5. **`P2-09` — UI `Settings -> Runtime Environments` + `Settings -> Storage` + Banner**
   - `ac-daemon` RPC: `runtime.listBackends` (tôn trọng flavor: `play` ẩn T1/T2A — I-1), `runtime.storageBreakdown` (tính dung lượng thực tế theo nhóm: ESM cache, packs, linux/rootfs, images, projects, temp), `runtime.clearStorageGroup`.
   - Web UI:
     - **Settings → Runtime Environments** (trạng thái `Ready`/`NeedsSetup`/`Degraded`/`Unreachable`, nút thiết lập, chọn backend mặc định; **bản `play` tuyệt đối ẩn T1/T2A**, không có nút dẫn tải APK ngoài — I-1).
     - **Settings → Storage** (hiển thị theo nhóm + nút dọn).
     - **Workspace bar & Banners**: chip backend, process count / PSS, banner `process.killed_externally` (Phantom Killer hướng dẫn giảm concurrency / tắt giới hạn), banner `StorageLow`, card đề xuất chuyển tầng.

6. **`P3-01` — `ContainerRuntime` (`None | Docker | Podman | Kiri`) + `ContainerSpec`**
   - **Đã xác minh từ GitHub `libracoder/kiri` (2026-12-17):**
     - License: **`Apache-2.0`** (hợp lệ dùng/tích hợp).
     - CLI thực tế của `kiri`: nói giao thức Docker Engine API (`docker --context kiri run ...` VÀ subcommand trực tiếp `kiri run -d --name ... -v ... -w ... -p ...`, `kiri ps`, `kiri logs`, `kiri exec -it`, `kiri compose`, `kiri stop`, `kiri rm`). Lưu log xác minh vào `.agent/evidence/P3-01/kiri-verify.log`.
   - Implement `ContainerRuntime` + `ContainerSpec` + `NetworkPolicy` theo Phụ lục C.9 (`ac-backend/src/container.rs`), nối với `RemoteSshBackend` (`container = "auto | none | docker | podman | kiri"`).
   - Test thật trên Docker host (`docker --version` = 29.10.1 đã chạy sẵn) tạo container `ac-<ws>`, `exec`, publish `127.0.0.1`, rồi `rm -f` dọn sạch!

7. **`P3-03` — Tầng 0B: WASM Runtimes (`Pyodide`, `PGlite`, `sql.js`, `php-wasm`) + tool `run_wasm`**
   - Tạo Web Worker runtimes trong `web-ui/packages/preview-engine/src/wasm/` (hoạt động trên cả `play` và `sideload` — I-1).
   - Enforce **timeout 60s** (terminate Worker khi hết giờ), **output cap 1 MB**, kiểm tra integrity SHA-256 khi tải runtime từ mạng (I-7), tích hợp REPL trong Terminal và tool Agent `run_wasm(runtime, code, timeout_ms?)` (`remote_safe: true`).
   - Test Vitest (chạy Python / SQLite / Postgres SQL thật, test timeout, test output cap 1 MB).

8. **`P3-04` — Local-first + Sync (`ac-backend/src/sync.rs`)**
   - Đồng bộ 2 chiều giữa `LocalFs` và remote `WorkspaceFs` (`SftpFs`):
     - So SHA-256 theo lô (bỏ qua `node_modules`, `target`, `.venv`, `dist`, `.git/objects`).
     - Chỉ đẩy/kéo file thay đổi.
     - Khi xung đột (cả 2 bên sửa kể từ lần sync trước): **giữ nguyên bản trên host**, lưu bản còn lại thành `<name>.conflict-<timestamp>`, trả báo cáo xung đột rõ ràng.
   - Test tự động qua `SftpFs` + Docker `openssh-server`.

9. **`P4-01` — Nâng cấp `pack_installer.rs`**
   - Theo Thiết kế mục 2.2:
     - Nhúng **2 Ed25519 verifying key** (`current` + `next`) để xoay vòng không gián đoạn.
     - Kiểm tra `prefix` khớp `applicationId` (`dev.androidcode.app.sideload` → trả lỗi `PrefixMismatch` nếu sai), kiểm tra `abi`, `depends`, dung lượng trống ≥ 2× `uncompressed_size` (`StorageLow`), bỏ bit setuid/setgid, chặn symlink thoát prefix.
     - Atomic install dùng `files/var/ac-packs/journal.json` + `backup/` + smoke test + xóa journal/backup; nếu crash giữa chừng → hàm `recover_pending_journal()` tự động rollback về bản cũ.
     - Cảnh báo rõ khi chạy ở secondary user / work profile (`/data/user/<N>/` với `N != 0`).
     - Refcount file dùng chung khi gỡ pack.
   - Unit + integration tests: crash giữa chừng → rollback tự động, sai SHA-256 / sai chữ ký / `PrefixMismatch` / `StorageLow` / xoay key `current` → `next` / work-profile warning / refcount.

10. **`P4-03` — `ExternalTermuxBackend` qua `SshCore` + `RUN_COMMAND`**
    - Viết lại `ExternalTermuxBackend` trong `ac-backend/src/backends.rs` (xóa code cũ đọc thẳng thư mục `/data/data/com.termux/...` khác UID):
      - Mặc định qua `SshCore` tới `127.0.0.1:8022` + `SftpFs` (`~/androidcode/projects/<ws>`), PTY `tmux`, `PortForwarder`.
      - Phụ trợ `RUN_COMMAND` intent trong Kotlin (`android/app/src/sideload/java/.../TermuxRunCommandHelper.kt`) chỉ biên dịch trong flavor `sideload`.
      - Thêm `<uses-permission android:name="com.termux.permission.RUN_COMMAND"/>` và `<queries><package android:name="com.termux"/></queries>` **DUY NHẤT** trong `android/app/src/sideload/AndroidManifest.xml` (I-1, I-2).
    - Test tự động:
      1. Docker `openssh-server` giả lập Termux trên cổng `8022` (qua `SshCore` + `SftpFs` + `HostKeyMismatch`).
      2. Theo `DECISIONS.md D-005 #4`: được phép tải Termux APK chính thức từ GitHub release (kiểm SHA-256 trước khi cài — I-7) lên `emulator-5554` và `RF8M718CK6F`, kiểm chứng detection / intent, **GHI LOG cài và GỠ Termux khỏi cả 2 máy khi xong**.
      3. `scripts/check-play-compliance.ps1` PHẢI PASS 0 vi phạm (`play` APK không có quyền/queries `com.termux`).

---

## 4. Các Bất Biến & Luật Cứng (sẽ bị audit lại 100% khi hoàn thành)

- **I-1..I-11** nguyên văn từ Prompt:
  - `play` APK (`dev.androidcode.app`): ZERO `libproot*`, `libtalloc*`, `com.termux` permission/queries, tải/chạy ELF/pack/rootfs, nút dẫn tải APK ngoài.
  - `sideloadRelease` APK (`dev.androidcode.app.sideload`): ZERO `libproot*`/`libtalloc*` (lịch sử, trước P2-06; từ ccbf297b sideload có libproot* 16KB, bản play vẫn ZERO).
  - Mọi `.so` build với `-Wl,-z,max-page-size=16384`; `scripts/verify-16kb.ps1` PASS 100%.
  - ZERO secret trong code, git, `.agent/evidence/**`, log, test fixture (khóa test SSH sinh tạm trong `.agent/tmp/` đã gitignore).
  - `HostKeyMismatch` luôn chặn cứng, không có cờ bypass mặc định (I-8).
  - `BackendKind::LocalKiri` không bao giờ được router chọn (I-10).
- **Luật chống làm giả (Mục 2):**
  - Mọi task `DONE` phải có log lệnh thật (exit 0) trong `.agent/evidence/<TASK-ID>/` + commit SHA trong `.agent/tasks.yaml`.
  - Không `todo!()`, `unimplemented!()`, `#[ignore]`, `.skip`, `#[allow(clippy::...)]` mới (trừ allowlist có ghi chú theo quy định), không mock/stub trong production code.
  - Chạy `scripts/check-anti-fake.ps1 -RepoRoot <wt> -BaseRef bots` và `scripts/check-play-compliance.ps1` ở mỗi đợt / trước khi chốt.
- **Chính sách sửa lỗi Mục 2B:** Nếu phát sinh BUG/FIX, làm đủ 6 bước (`before.log` FAIL → `root_cause` → sửa tối thiểu → regression test PASS → G-FULL `after.log` → grep mẫu tương tự).

---

## 5. Hạ tầng máy host & thiết bị sẵn sàng

- **OS / Shell:** Windows PowerShell 5.1 (KHÔNG dùng `&&` / `||`; dùng `;` và kiểm `$LASTEXITCODE`).
- **Toolchain đã cài sẵn:**
  - `JAVA_HOME = C:\Program Files\Java\jdk-21`
  - `ANDROID_HOME = D:\Android\Sdk`
  - `ANDROID_NDK_HOME = D:\Android\Sdk\ndk\28.2.13676358`
  - `rustc 1.100.1`, `cargo-ndk`, `pnpm`, `node`, `docker 29.10.1`.
- **Docker OpenSSH server image ĐÃ PULL SẴN:** `lscr.io/linuxserver/openssh-server:latest` (57.3 MB).
  - Ephemeral key có thể tạo/tái sử dụng tại `.agent/tmp/ssh-test/id_ed25519` (đã `.gitignore`).
  - Khởi chạy container test nhanh:
    ```powershell
    $pub = (Get-Content '.agent\tmp\ssh-test\id_ed25519.pub' -Raw).Trim()
    docker rm -f ac-test-sshd 2>$null | Out-Null
    docker run -d --name ac-test-sshd -p 127.0.0.1:22229:2222 -e PUID=1000 -e PGID=1000 -e TZ=UTC -e USER_NAME=acdev -e PUBLIC_KEY="$pub" -e SUDO_ACCESS=false lscr.io/linuxserver/openssh-server:latest
    ```
  - Dọn sau khi test xong: `docker rm -f ac-test-sshd`.
- **Thiết bị ADB (LUÔN truyền `-s <serial>`, TUYỆT ĐỐI không dùng `emulator-5580`):**
  - `RF8M718CK6F` — Samsung Galaxy S10 (`SCV41`), Android 12 (API 31), `arm64-v8a`, 4KB. Lưu ý: `adb install` bị Play Protect scan ~50s; bật màn hình (`input keyevent KEYCODE_WAKEUP`) trước instrumentation test; KHÔNG gỡ app khác; nếu cài Termux test `P4-03` thì PHẢI gỡ lại & ghi log.
  - `emulator-5554` — Android 15 (API 35), `x86_64`, 4KB.
  - Khi chạy `am start` cho `sideload`, dùng `dev.androidcode.app.sideload/dev.androidcode.app.MainActivity` (vì `namespace` giữ nguyên `dev.androidcode.app`).

---

## 6. Kiểm tra cuối cùng trước khi báo cáo xong (cho lần audit lại)

1. `cargo fmt --check` (các crate đã chạm), `cargo clippy --lib -- -D warnings` cho `ac-backend`, `ac-tools`, `ac-zcode-bridge`, `ac-daemon`, `ac-pty`.
2. `cargo test -p ac-backend -p ac-tools -p ac-zcode-bridge -p ac-daemon` (kèm live Docker SSH tests).
3. `cargo ndk --platform 28 -t arm64-v8a -t x86_64` build `ac-android-jni` + `ac-pty-helper` với `-Wl,-z,max-page-size=16384`, rồi `scripts/verify-16kb.ps1` PASS 100%.
4. `web-ui`: `pnpm --filter @androidcode/preview-engine typecheck`, `pnpm --filter @androidcode/preview-engine test`, `pnpm build`.
5. `android`: `.\gradlew.bat --no-daemon testSideloadDebugUnitTest testPlayDebugUnitTest assembleSideloadDebug assemblePlayDebug assembleSideloadRelease` (hoặc kiểm tra `sideloadRelease` không có `libproot*`).
6. `scripts/check-play-compliance.ps1` PASS 0 vi phạm + `scripts/check-anti-fake.ps1 -BaseRef bots` PASS 0 vi phạm + quét secret toàn bộ `.agent/evidence/**`.
7. Cập nhật đầy đủ `.agent/tasks.yaml`, `.agent/LOG.md`, `.agent/STATE.md` và commit sạch (`git status` sạch).

---

## 7. Cập nhật tiến độ của agent tiếp quản (cập nhật sau mỗi task)
- 2026-12-17T13:24+07:00: **P2-02 DONE** (bằng chứng `.agent/evidence/P2-02/`). Mở **BUG-2 (S1)**: tool MCP chạy không qua phê duyệt (B-04). Theo 2B, BUG-2 được làm **trước P2-03**.
- Thứ tự tiếp theo: BUG-2 → P2-03 → P2-04 → P2-05 → P2-09 → P3-01 → P3-03 → P3-04 → P4-01 → P4-03; BUG-1 (S2) làm trước P2-10.
- Docker sshd test: container `openssh-server` vẫn chạy (để P2-03 dùng). Env: `ANDROIDCODE_TEST_SSH_PORT`, `ANDROIDCODE_TEST_SSH_KEY` (khóa nằm ở `.agent/tmp/`, không commit), `ANDROIDCODE_TEST_SSH_REQUIRED=1`. Dọn container khi kết thúc.
- Clippy `--workspace` đỏ do B-03 có sẵn: dùng cổng `-p <crate> --lib -- -D warnings` theo COMMANDS.md.

## CẬP NHẬT 2026-12-17T13:45+07:00 — BUG-2 DONE → tiếp tục từ P2-03
- BUG-2 (S1) đã sửa: sàn `Write` cho tool `mcp__*` + chuyển chế độ `/permission full` vào evaluator connector. B-04 đóng; workspace test 629/0.
- Bước kế tiếp: P2-03 → P2-04 → P2-05 → P2-09 → P3-01 → P3-03 → P3-04 → P4-01 → P4-03.
- Lưu ý: clippy `-p ac-agent --lib -D warnings` vẫn exit 101 do B-03 có sẵn (so tập lỗi với HEAD trước khi kết luận hồi quy); `cargo fmt --check` exit 1 do B-02 có sẵn — dùng `scripts/check-fmt-regressions.ps1`.

## CẬP NHẬT 2026-12-17T14:50+07:00 — BUG-3 DONE → tiếp tục từ P2-03
- BUG-3 (S0): trên workspace không `LOCAL_FS`, `read_file`/`write_file` (tool agent, daemon) giờ đi qua `ExecutionBackend::workspace_fs` (SftpFs); `RemoteSshBackend::read_file/write_file` legacy trả `UnsupportedOnRemoteWorkspace`. Test tích hợp: `ac-backend/tests/bug_3_remote_rw_tests.rs`, `ac-agent/tests/bug_3_remote_read_write_tool_tests.rs` (cần env Docker sshd).
- P2-03 lưu ý: `read_file`/`write_file` đã có đường remote thật → có thể là ứng viên `remote_safe = true` ĐẦU TIÊN, nhưng vẫn phải grep sạch `std::fs`/`tokio::fs`/`WalkBuilder`/`Command::new` trên đường chạy tool đó (đường local vẫn dùng `std::fs`; chỉ nhánh remote dùng WorkspaceFs).
- Clippy workspace: so tập (file|message) với `.agent/evidence/BUG-3/clippy-set-BUG-3-r2.txt` (445) trước khi kết luận hồi quy. Gradle từ bash: `./gradlew.bat` trong `android/`, KHÔNG dùng `cmd.exe //c`.
- Quét secret: dùng phương pháp ở `.agent/evidence/BUG-3/gfull-secret-scan-refined.log` (fixture `pem_scan.rs:105` chỉ có header PEM, sẽ khớp grep thô).

> **CẬP NHẬT 2026-12-17T15:25+07:00:** P2-03 lát 1 (search + git) đã commit, xem `tasks.yaml` → `P2-03.commits` và `DECISIONS.md` D-007. **Việc kế tiếp bắt buộc: BUG-4 (S0)**. Test tái hiện: `.agent/tmp/bug_4_remote_shell_exec_tests.rs`. Hướng sửa dự kiến: trên workspace không `LOCAL_FS` thì (1) `run_in_background` fail-closed `UnsupportedOnRemoteWorkspace` cho tới lát jobs.rs; (2) `workdir` qua `resolve_ws_path_from_cwd` + `WorkspaceFs::stat` (is_dir), lệnh thành `cd <rel> && <cmd>` (shell_escape); (3) shell = `sh -c` khi backend remote. Sau đó P2-03 lát 2 (jobs.rs → `spawn`), lát 3 repo_map, lát 4 checkpoint (chỉ nhóm a), lát 5 formatters/document/lsp. Chạy G-FULL bằng `bash .agent/tmp/gfull.sh <TASK-ID>` (git-ignored; nếu mất thì tạo lại theo COMMANDS.md). Docker sshd test: container `ac-test-sshd`, port 22229, key `.agent/tmp/ssh-test/id_ed25519`.

> **CẬP NHẬT 2026-12-17T15:38+07:00:** BUG-4 (S0) DONE, xem `tasks.yaml` → `BUG-4.commits` và `.agent/evidence/BUG-4/invariant-review.md`. Swarm (D-008): 5 worktree `.worktrees/swarm-{p2-04,p3-03,p3-04,p4-01,p4-03}` trên nhánh `swarm/*` tách từ `551280d8`. Agent con ghi đề xuất ở `.agent/evidence/<TASK>/REPORT.md` trong worktree của nó. Supervisor phải gộp từng nhánh vào `runtime-4-tier`, chạy lại G-FULL, rồi mới đặt DONE. **Việc kế tiếp: P2-03 lát 2** (jobs.rs). Hướng dự kiến (chưa xác minh): `nohup` + log trong `.androidcode/jobs/`, `job_output` đọc qua `WorkspaceFs`, `job_kill` qua SSH. Cho tới lúc đó `run_in_background` remote vẫn bị chặn có chủ đích.

> **CẬP NHẬT 2026-12-17T16:00+07:00:** P2-03 lát 2 (jobs) đã commit (job nền remote, D-009). Agent sau: tiếp tục P2-03 lát 3 theo Thiết kế §0.3; đọc báo cáo `swarm-p3-03`/`swarm-p4-03` (`.agent/evidence/<ID>/REPORT.md` trong từng worktree swarm) trước khi gộp; kiểm `git merge-tree` (P3-03 và P4-03 đã thử: sạch). Khóa test SSH ở `.agent/tmp/ssh-test/`, Docker sshd cổng 22229. Không chạy G-FULL song song với build swarm (B-08).

> **CẬP NHẬT 2026-12-17T16:16+07:00:** P2-03 lát 3 (repo_map, D-010) đã commit. Kế tiếp: lát 4 `checkpoint.rs`. Ghi chú: KHÔNG chạy `cargo fmt -p <crate>` (sẽ định dạng lại hàng chục file có drift sẵn, B-01/B-02); chỉ `rustfmt --edition 2021 <file>` cho file mình sửa rồi chạy `scripts/check-fmt-regressions.ps1`.

> **CẬP NHẬT 2026-12-17T16:30+07:00:** P2-03 lát 4 (checkpoint, D-011) đã commit (SHA trong `tasks.yaml` → `P2-03.commits`). Kế tiếp: lát 5 (`formatters.rs`/`document.rs`/`lsp.rs`), sau đó G-FULL. Swarm: 4 agent đang chạy (P4-01, P2-05, P3-01, P2-09). Mỗi agent có `.agent/evidence/<ID>/REPORT.md` trong worktree `swarm-*` của nó. Supervisor gộp từng nhánh vào `runtime-4-tier` sau khi kiểm `git merge-tree` + chạy lại test.

> **CẬP NHẬT 2026-12-17T16:42+07:00:** P2-03 lát 5 (D-012) đã commit. Kế tiếp: lát 6 `apply_patch`/`multi_edit` (đọc/ghi qua `WorkspaceFs`, giữ quan sát fs + replay), rồi `cd`/`enter_worktree`/`exit_worktree` (chuyển hoặc ghi lý do), sau đó G-FULL. Chú ý: `read_image` + đường dẫn ngoài workspace sẽ chờ phê duyệt (có sẵn), test live đừng dùng tổ hợp này.

> **CẬP NHẬT 2026-12-17T16:55+07:00:** P2-03 lát 6/6b (D-013) đã commit. Kế tiếp: lát 7 `enter_worktree`/`exit_worktree` (hiện `git_worktree_create` dùng backend + đường dẫn cục bộ; dựng lại qua `WorkspaceFs::git_exec`, `current_cwd` tương đối như `exec_cd_remote`), rồi G-FULL và đóng P2-03. Lưu ý test live: đường dẫn `../` trong patch/`workdir` làm cổng phê duyệt chờ người duyệt, đừng đưa vào test.

> **CẬP NHẬT 2026-12-17T17:25+07:00:** đã gộp 4 nhánh swarm (D-014). Kế tiếp: (1) gộp `swarm/p4-01`, `swarm/p2-05`, `swarm/p3-01`, `swarm/p2-09` khi có `REPORT.md` (worktree `.worktrees/swarm-*`, kiểm `git status` sạch trước khi gộp; xung đột hay gặp là các dòng `pub mod` liền kề); (2) P2-03 lát 7 `enter_worktree`/`exit_worktree`; (3) đóng P2-03 bằng G-FULL. Môi trường: ổ D: gần đầy, luôn `cargo ... -j 2`, đừng chạy `cargo test --workspace` khi còn agent khác đang build. Việc cần con người: quyết định giấy phép php-wasm (P3-03), cấp quyền `RUN_COMMAND` + cài Termux chính thức trên máy thật (P4-03), kiểm WebView thật cho `run_wasm`.

> **CẬP NHẬT 2026-12-17T17:45+07:00:** đã gộp P2-05 và P3-01 (D-015). Kế tiếp: gộp `swarm/p4-01` và `swarm/p2-09` khi có `REPORT.md`; P2-03 lát 7 (`enter_worktree`/`exit_worktree`) rồi G-FULL để đóng P2-03; sau đó P3-01/P2-05 cần người xác nhận trên máy/host. Test SSH: nếu thấy `UNREACHABLE` hoặc banner `Not allowed at this time` thì sshd đang phạt nguồn, chờ vài phút (không cấu hình lại container), dùng `-- --test-threads=1`.

> **CẬP NHẬT 2026-12-17T18:00+07:00:** đã gộp P2-09 (D-016). Còn hai việc: (1) P4-01: worktree `.worktrees/swarm-p4-01` chưa commit (`pack_installer.rs` sửa + thư mục `pack_installer/`, `tests/p4_01_*`, `.agent/evidence/P4-01/`); xem trạng thái thật rồi làm tiếp hoặc hoàn thiện ngay trong `runtime-4-tier`; (2) P2-03 lát 7 (`enter_worktree`/`exit_worktree`) rồi G-FULL đóng P2-03. Cần con người: xem màn Runtime Environments/Storage/Hosts trên `emulator-5554`, quyết định php-wasm, cấp quyền Termux `RUN_COMMAND`, host có Docker cho P3-01.

> **CẬP NHẬT 2026-12-17T18:40+07:00 (đã chỉnh 2026-12-17T19:09:15+07:00, D-022):** P2-03 DONE (D-017, D-018). Dòng cũ dặn thêm `PerSourcePenalties no` và `MaxStartups 100:30:200` cho `ac-test-sshd` ĐÃ BỎ: không có bằng chứng cho MaxStartups. Dựng/dựng lại container bằng `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/spike/ac-test-sshd.ps1` (cấu hình gốc của image + đúng 1 dòng `PerSourcePenaltyExemptList 172.17.0.0/16`, lý do ở D-022). BUG-1 đã đóng (D-019). BUG-5 (nc mồ côi, D-020) và nguyên nhân p2_05 (D-022) xem DECISIONS. Trạng thái các task còn lại: xem STATE.md.

> **CAP NHAT 2026-12-17T18:55+07:00:** BUG-1 DONE (D-019, DOD_PARTIAL do B-03). Task con lai bi khoa/NEEDS_DEVICE; viec tiep theo: dieu tra sshd-session ton dong (S3) roi bao cao cuoi.

> **CAP NHAT 2026-12-17T18:50+07:00:** BUG-5 DONE (D-020): harness P2-04 da don nc mo coi. Khong con BUG mo. Viec con lai: chay lai G-FULL cuoi, bao cao cuoi; task con lai bi khoa hoac NEEDS_DEVICE.

> **CAP NHAT 2026-12-17T19:40+07:00:** BUG-6 (S1) va BUG-7 (S2) DONE (D-023): da gop `swarm/bug67` -> dc286526. G-FULL tu nay PHAI co `scripts/verify-16kb.ps1 -ApkPath <apk sideload>,<apk play>` va `scripts/check-invariants.ps1` (xem COMMANDS.md). Nhanh swarm `audit`, `bug8`, `p301` van chay: chi gop khi co REPORT.md va `git status` worktree sach; kiem doc lap truoc khi gop. Con NEEDS_DEVICE: kiem APK release + may 16 KB that.

> **CAP NHAT 2026-12-17T19:55+07:00:** da gop `swarm/p301` (P3-01, D-024) -> b77b3eb4. Test Docker that can gateway `ac-p3-01-gw` (xem D-024 cach dung; Git Bash can `MSYS2_ENV_CONV_EXCL=ANDROIDCODE_TEST_DOCKER_WS_BASE`). Kiri da bo khoi `ContainerRuntime`; `LocalKiri` o router/backends van con (task rieng). Con chay: swarm `audit`, `bug8` (chi gop khi co REPORT va worktree sach, kiem doc lap truoc). Cuoi cung: don container `ac-p3-01-gw` bang `-Action Down`.

> **CAP NHAT 2026-12-17T20:15+07:00:** BUG-8 DONE (D-025): da gop `swarm/bug8` -> da95fb56 va `swarm/audit` -> ebd5f3bf. P4-01 da noi vao daemon (WIRING_PENDING go), PackInstaller cu da xoa. Khong con BUG mo. clippy -D warnings 101 la baseline B-03 (ac-agent type_complexity x3), khong phai hoi quy. Viec con: doc `.agent/AUDIT-TABLES.md` (14 diem dang ngo) va xu ly tung diem; kiem P4-01 tren thiet bi that (NEEDS_DEVICE); chay G-FULL cuoi + bao cao cuoi; don container `ac-p3-01-gw`.


> **CAP NHAT 2026-12-17T20:25+07:00:** FIX-2 DONE (D-026). Tiep tuc xu ly cac diem dang ngo con lai trong `.agent/AUDIT-TABLES.md` (diem 3 use_skill/delegate_subagent: doc nguon thu muc skill/subagent de biet doc dia app hay workspace). Docker `ac-test-sshd` :22229 va `ac-p3-01-gw` van chay, don khi ket thuc.


> **CAP NHAT 2026-12-17T20:35+07:00:** FIX-3 DONE (D-027). Viec tiep: FIX-4 cho delegate_subagent (discover_subagent_profiles + SubagentRunner dung std::fs tren workspace_root), roi cac diem dang ngo con lai trong AUDIT-TABLES. Docker `ac-test-sshd` :22229 va `ac-p3-01-gw` van chay, don khi ket thuc.


> **CAP NHAT 2026-12-17T20:45+07:00:** FIX-4 DONE (D-028). Viec tiep: xu ly cac diem dang ngo con lai trong `.agent/AUDIT-TABLES.md`, don `target/` (o D: 100 phan tram) roi chay G-FULL cuoi + bao cao cuoi; don container `ac-test-sshd` (:22229) va `ac-p3-01-gw`.


> **CAP NHAT 2026-12-17T20:55+07:00:** FIX-5 DONE (D-029). Viec tiep (S3): dua spill/economizer/crew ra files_dir cua app neu con quota, xem formatters (diem 4) va check_fs_observation_before_mutate tren nhanh remote (diem 13); don `target/` (o D: 100 phan tram), chay G-FULL cuoi + bao cao cuoi; don container `ac-test-sshd` (:22229) va `ac-p3-01-gw`.


> **CAP NHAT 2026-12-17T21:05+07:00:** Diem 4 va 13 dong (D-030). Con lai: diem 3 (S3, tuy chon), G-FULL cuoi + bao cao cuoi, don container `ac-test-sshd` (:22229) va `ac-p3-01-gw`.


> **CAP NHAT 2026-12-17T20:58+07:00:** G-FULL-FINAL xong. Viec con lai cho nguoi/agent sau: (1) 3 loi clippy type_complexity (B-03) o ac-agent; (2) diem 3 S3 (spill/economizer/crew dung workspace_root/.androidcode); (3) cac DoD NEEDS_DEVICE tren RF8M718CK6F.

## Cap nhat 2026-12-17T22:12+07:00
- Da gop het swarm/ui, p4-03b, p3-05, proot-chain (HEAD dc8c83dc + commit nay). P2-07 DONE, P4-04 DONE (EMULATOR_ACCEPTED, P4-04 WIRING_PENDING). P3-05 NEEDS_DEVICE (EMULATOR_BLOCKED: emulator-5554 khoa PIN). Con TODO: P2-10, P4-02, P4-05. Buoc tiep: P2-10 (BUG-1 S2 truoc), P4-02, P4-05, roi G-FULL cuoi + FINAL_REPORT.md.

## Cap nhat 2026-12-17T22:20+07:00
- P4-02 NEEDS_DEVICE (NEEDS_CI_RUN): packs.yml ghim SHA + smoke API 28/35 xong, check-workflow/check-repro PASS cuc bo; can chay workflow_dispatch tren GitHub. Con TODO: P2-10, P4-05.

## Cap nhat 2026-12-17T22:19
- P2-05 va P2-09 DONE theo C7 (EMULATOR_UI_VERIFIED; P2-05 WIRING_PENDING, P2-09 UI_PARTIAL). swarm/ui da gop. swarm/p2-10 dang co thay doi chua commit trong worktree swarm-p2-10 + container ac-p2-10-sshd: KHONG xoa khi chua xac minh tien trinh swarm da dung.

## Cap nhat 2026-12-17T22:27
- P2-10 NEEDS_DEVICE (PARTIAL_ACCEPTANCE): gop swarm/p2-10 (e329bee4), p2_10 wiring 5/5 tren Docker sshd that. Thieu FastAPI/Go/Rust trong PRoot, HMR that trong Browser app, S10. Chi tiet: .agent/evidence/P2-10/ACCEPTANCE.md. Con TODO: P4-05 (phu thuoc P4-02 NEEDS_CI_RUN).

## Cap nhat 2026-12-17T22:29
- P4-05 NEEDS_DEVICE (PARTIAL_ACCEPTANCE, NO_T1_BENCHMARK): chua co pack that nen khong co so do T1 de so voi T2A 5988 ms; P4-02 cho workflow_dispatch tren GitHub; P4-03 cho thiet bi. Chi tiet: .agent/evidence/P4-05/ACCEPTANCE.md. Khong con task TODO da mo khoa; viec con lai deu can con nguoi/thiet bi/CI.

## Cap nhat 2026-12-17T22:53
- G-FULL-FINAL-2 (HEAD 6c88213e): moi buoc exit 0 tru cargo-fmt-all (exit 1, drift B-02) va clippy --all-targets -D warnings (exit 101, baseline BUG-S3 ACCEPTED_BASELINE). Set-diff vs be7c09da: new_distinct=0 (plain va -D), fmt-regressions 0 drift moi. Da sua 1 dead_code (relay_port) o goc, khong them #[allow]. Chi tiet: .agent/evidence/G-FULL-FINAL-2/REPORT.md.

## 2026-12-18 (BUG-11 DONE, BUG-13 DONE, C15)
- C13: emulator-5554 cold-boot -wipe-data xong, het khoa PIN. Smoke play va sideload: REAL_CRASH_LINES=0, man hinh chinh + banner chua cau hinh model (anh onboarding-play.png, onboarding-sideload.png). Applicationid sideload = dev.androidcode.app.sideload.
- C15: sshd-session = 0 truoc va sau cargo test --workspace (781 pass/0 fail/1 ignored, HEAD 997a19493). BUG-12 khong mo. Ghi chu cu "sshd-session ton dong" da dong o BUG-5; ket noi ESTABLISHED con lai: 0 trong lan do nay.
- BUG-13: loi quoting PowerShell 5.1 trong ac-test-sshd.ps1 (exempt list khong bao gio duoc ghi) + thieu git trong container. Da sua (997a19493).

## 2026-12-18 (P2-10 tieu chi 2 co bang chung)
- S10 p004 PASS tren emulator-5554 (x86_64, API35, 4KB): proot+apt+node22+pnpm exit 0. Can them ban sao libtalloc.so.2 (DT_NEEDED cua libproot.so la libtalloc.so.2).
- S11ProotWorkloadSpikeTest (androidTestSideload, khong ship): FastAPI/uvicorn, Go 1.19.8, Rust 1.63/Cargo 1.65 (apt Debian bookworm) chay PASS trong tien trinh app; REAL_CRASH_LINES=0.
- Phat hien: adb shell run-as chay domain SELinux runas_app, khong co mang (apt Temporary failure resolving) du co nhom inet; phai chay qua instrumentation.
- P2-10 van NEEDS_DEVICE: con may that arm64 16KB, S10 RF8M718CK6F, HMR trong Browser app.

## 2026-12-18 (BUG-14 DONE, G-FULL chay lai)
- BUG-14 (b528ee4ef): type alias ConnectorTokenResolver thay 3 kieu phuc tap trong ac-agent; clippy workspace -D warnings exit 0 (B-03 dong).
- G-FULL sau sua: fmt-regressions 0, cargo ndk arm64+x86_64 exit 0, verify-16kb 20/20, web-ui preview-engine test 15/15 + build 0, gradle test + assemble 2 flavor 0, invariants/play-compliance/anti-fake 0, cargo test --workspace 781/0/1.
- Con lai: kiem tra sideloadRelease khong co libproot*, quet secret toan evidence, FINAL_REPORT.

## 2026-12-18 (redact + release check)
- Redact: chuoi mau AWS trong tai lieu (AKIA...EXAMPLE) trong 5 file JSON clippy BUG-S3 (clippy sao chep tu fixture test production_features_tests.rs/security_tests.rs) doi thanh AKIA-AWS-DOC-EXAMPLE-REDACTED; JSON van hop le; quet secret evidence = 0. Khong sua fixture ma nguon.
- Release: playRelease 0 libproot*/libtalloc*; sideloadRelease mang libproot/libtalloc/libandroid-shmem theo quyet dinh da chap nhan (DECISIONS D-031, muc sideloadRelease mang libproot CHON a); check-play-compliance (play release + -SideloadReleaseApkPath) exit 0; verify-16kb 20/20.
- Luu y: lan chay check-play-compliance dau (exit 1) do truyen sai tham so (APK sideload vao -ApkPath), da chay lai dung.

## 2026-12-18 (C14: P2-05 + P2-07 noi day)
- Da xong: P2-05 phia Kotlin (SshMasterSecret) va P2-07 phia Rust/JNI. Xem LOG.md cung ngay va .agent/evidence/C14/.
- Viec tiep theo (D-035 C14): P3-01 noi ContainerHost vao RemoteSshBackend::spawn khi bat container; P4-04 noi propose_escalation vao BackendRouter; P4-01 android_user_id that + canh bao user phu tren UI. Moi muc can caller trong luong that + test that; khong lam duoc thi IN_PROGRESS + BLOCKERS.
- Can chay tren emulator: HostsSettingsUiTest (P2-05) de go WIRING_PENDING. Lenh: ./gradlew.bat :app:connectedSideloadDebugAndroidTest voi -s emulator-5554.
- Cho ro: OciPuller chi chon linux/arm64/v8, nen tren emulator x86_64 provision se bao khong co manifest phu hop; day la han che da biet, chua sua.

## 2026-12-18 (C14: P4-04 noi day)
- Xong: de xuat leo thang T1->T2A tu lenh that bai that, RPC escalation.list/confirm/dismiss. Xem LOG.md cung ngay, evidence .agent/evidence/C14/p4-04-*.log.
- Con thieu: UI Android goi escalation.list/confirm (UI_PENDING). Tiep theo: P3-01 roi P4-01 trong C14.

## 2026-12-18 (C14: P3-01 mot phan)
- Xong phan thuan; xem BLOCKERS B-C14-1. Neu Docker Desktop chay lai: chay scripts/p3-01-docker-gateway.ps1 -Action Up, dat ANDROIDCODE_TEST_DOCKER_REQUIRED=1 va cac bien in ra (tren Git Bash dat MSYS2_ENV_CONV_EXCL=ANDROIDCODE_TEST_DOCKER_WS_BASE), chay cargo test -p ac-backend --test c14_p3_01_container_spawn_tests; sau do -Action Down.
- Tiep theo trong C14: P4-01.

## 2026-12-18 (C14: P4-01)
- Xong phan code/test don vi cua P4-01. Can kiem tren emulator voi user phu: adb -s emulator-5554 shell pm create-user test, am switch-user, mo Runtime Packs, chup banner; sau do go user (pm remove-user) va ghi log.
- C14 het. Tiep theo theo D-036: P3-05, P2-10, G-FULL cuoi.

## 2026-12-18 (D-036: BUG-15 + P3-05 DONE)
- BUG-15 DONE @ f326aab99; P3-05 DONE (EMULATOR_ACCEPTED, DEPENDENCY_OPEN_P3-01) o commit nay. Evidence: .agent/evidence/BUG-15/, .agent/evidence/P3-05/{REPORT-D036.md,live/,smoke/}.
- Cach chup lai anh: chay connected{Sideload,Play}DebugAndroidTest voi -Pandroid.testInstrumentationRunnerArguments.class=dev.androidcode.app.ui.OnboardingShotUiTest (hoac RuntimeEnvironmentsShotUiTest), song song theo doi logcat tag UI_SHOT va screencap moi dong (vong lap host, xem LOG 2026-12-18).
- Tiep theo theo D-036: P2-10 (vite dev + HMR trong Browser app tren emulator-5554), roi G-FULL cuoi + FINAL_REPORT. P3-01 van cho con nguoi (B-C14-1) va Docker engine (rc=124).

## 2026-12-18 (D-036: P2-10 HMR + BUG-16 mo)
- P2-10: HMR that trong Browser app PASS tren emulator-5554; van NEEDS_DEVICE. Cach chay lai: stage rootfs/node/libs vao files/spike_proot (xem LOG cung ngay), am instrument S10#p004 roi S12 (dev.androidcode.app.sideload.test/androidx.test.runner.AndroidJUnitRunner).
- BUG-16 (S2) OPEN, can sua proot.rs (process group + killpg hoac thu cay theo PPid khi huy/timeout). Lam truoc G-FULL cuoi.
- Don dep con lai tren emulator: files/spike_proot cua dev.androidcode.app.sideload va /data/local/tmp/ac_stage (xoa khi xong P2-10/BUG-16).

## 2026-12-18 (BUG-16 DONE)
- Sua o proot.rs (process group + killpg). Cach chay lai test tren emulator: cargo ndk --platform 28 -t x86_64 test --no-run -p ac-backend --test bug_16_proot_tree_kill_tests; file chay o rust/target/x86_64-linux-android/debug/build/ac-backend/<hash>/out/ (khong phai deps/); push /data/local/tmp va chay. Ca real_proot can env ANDROIDCODE_TEST_REAL_PROOT_LIBS/_ROOTFS va chay qua run-as voi rootfs da dung (S10 p004).
- Emulator da don sach artefact cua P2-10/BUG-16. Tiep theo: G-FULL cuoi + FINAL_REPORT theo D-036.
