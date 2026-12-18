# P4-03 — ExternalTermuxBackend qua SshCore + RUN_COMMAND (sideload) — REPORT

- Nhánh: `swarm/p4-03` (tách từ `551280d8`), worktree `D:\VibeCodeProject\AndroidCode\.worktrees\swarm-p4-03`.
- Trạng thái: **DONE (phần host/CI)** + **NEEDS_DEVICE** (kiểm thử RUN_COMMAND/Termux thật trên máy, xem mục 6).

## 1. Tóm tắt

- `ExternalTermuxBackend` được viết lại và tách sang module riêng `ac_backend::termux` (không còn spawn tiến trình
  local trong prefix Termux). Mặc định nó đi qua `SshCore` tới `127.0.0.1:8022` (`TERMUX_SSHD_DEFAULT_PORT`, port là
  tham số của `termux_connect_config`), host key luôn `HostKeyPolicy::Strict` → đổi khóa = `HostKeyMismatch` chặn cứng (I-8).
- `exec_command` gọi `SshCore::exec` (`cd <root> && <argv đã shell_escape>`). `workspace_fs` trả `SftpFs` gốc tại
  `remote_workspace_root` (mặc định `/data/data/com.termux/files/home/androidcode/projects`), dùng cùng mẫu với
  `RemoteSshBackend::with_ssh_core` + `workspace_fs`.
- Chưa gắn `SshCore` → `exec_command` trả `SetupRequired`, `status()` trả `NeedsSetup` kèm lệnh 1 chạm.
  KHÔNG fallback spawn local (test kiểm marker file không được tạo).
- `status()` khi đã gắn: TCP probe 500 ms → `Ready` / `Error{Unreachable}` (thông báo gợi ý khởi động `sshd`/RUN_COMMAND).
- Phụ trợ RUN_COMMAND (Phụ lục C.6 cơ chế b):
  - Rust `termux::run_command`: hằng số intent, `TermuxRunCommand::{start_sshd, version_probe}`,
    `termux_setup_command(pubkey)` (kiểm charset/kiểu khóa nghiêm ngặt, từ chối quote/newline).
  - Kotlin `TermuxRunCommandBridge` CHỈ ở source set `src/sideload/`: build intent tới
    `com.termux/.app.RunCommandService`, kiểm Termux đã cài + quyền đã cấp, trả kết quả typed, không throw.
- Manifest: `com.termux.permission.RUN_COMMAND` + `<queries><package com.termux/></queries>` CHỈ ở
  `android/app/src/sideload/AndroidManifest.xml` (I-2).

Ghi chú tương thích (I-9): `ExternalTermuxBackend::new(prefix, home)` giữ chữ ký cũ cho router/daemon/test hiện có;
`is_available()` = có `SshCore` HOẶC prefix legacy có `bin/` (router `resolve` vẫn dùng). Legacy `read_file`/`write_file`
fail closed (`UnsupportedOnRemoteWorkspace`) khi đã gắn SSH; trước khi gắn chỉ chạm đúng path local được truyền
(giữ `phase3_backends_tests`). `backends.rs` chỉ bị xóa khối ExternalTermux cũ + `pub use crate::termux::ExternalTermuxBackend;`
— `RemoteSshBackend`/`AvfLinuxBackend` không bị đụng.

## 2. File đổi

| File | Loại |
|---|---|
| `rust/crates/ac-backend/src/termux/mod.rs` | mới (230 dòng) — backend + `termux_connect_config` |
| `rust/crates/ac-backend/src/termux/run_command.rs` | mới (83) — RUN_COMMAND spec + setup command |
| `rust/crates/ac-backend/src/backends.rs` | xóa khối ExternalTermux cũ (−162), thêm re-export |
| `rust/crates/ac-backend/src/lib.rs` | `pub mod termux;` |
| `rust/crates/ac-backend/tests/p4_03_external_termux_tests.rs` | mới (161) — unit/offline |
| `rust/crates/ac-backend/tests/p4_03_termux_live_tests.rs` | mới (181) — tích hợp Docker sshd thật |
| `android/app/src/sideload/AndroidManifest.xml` | +permission, +queries |
| `android/app/src/sideload/java/dev/androidcode/app/termux/TermuxRunCommandBridge.kt` | mới (109) |
| `android/app/src/testSideload/java/dev/androidcode/app/termux/TermuxRunCommandSpecTest.kt` | mới (63) |
| `.agent/evidence/P4-03/*` | log + exit, `needs-device-termux.sh`, REPORT này |

## 3. Lệnh + exit (log thô trong thư mục này)

Env test SSH: `ANDROIDCODE_TEST_SSH_PORT=22229 ANDROIDCODE_TEST_SSH_REQUIRED=1 ANDROIDCODE_TEST_SSH_KEY=<runtime-4-tier>/.agent/tmp/ssh-test/id_ed25519`.

| Bước | Lệnh | Exit | Log |
|---|---|---|---|
| RED | `cargo test -p ac-backend --test p4_03_external_termux_tests` (trước khi có code: thiếu `ac_backend::termux`, `with_ssh_core`, `is_ssh_attached`) | 101 | `red.log` |
| GREEN | `cargo test -p ac-backend --test p4_03_external_termux_tests --test p4_03_termux_live_tests` → 4 + 2 passed | 0 | `green.log` |
| G-FAST | `cargo test -p ac-backend` (14 binary `test result: ok`, 0 failed, 0 ignored) | 0 | `cargo-test-ac-backend.log` |
| G-FAST | `cargo clippy -p ac-backend --all-targets -- -D warnings` | 101 | `clippy-ac-backend.log` |
| baseline | cùng lệnh trên `git archive 551280d8` | 101 | `clippy-baseline-551280d8.log` |
| so sánh | `diff clippy-baseline-errors.txt clippy-head-errors.txt` (13 dòng lỗi giống hệt, toàn ở test cũ: `expect_used`, `LocalKiri` deprecated, `type_complexity`) | 0 | `clippy-diff.txt` |
| G-FAST | `scripts/check-fmt-regressions.ps1` → PASS, 0 drift mới | 0 | `fmt-regressions.log` |
| check | `cargo check --workspace --all-targets` / `cargo check -p ac-daemon --all-targets` | 0 / 0 | `cargo-check-*.log` |
| Gradle | `gradlew.bat --no-daemon testSideloadDebugUnitTest testPlayDebugUnitTest assembleSideloadDebug assemblePlayDebug` (TermuxRunCommandSpecTest 4/4, 0 fail) | 0 | `gradle.log`, `TEST-...TermuxRunCommandSpecTest.xml` |
| A3 | `check-play-compliance.ps1 -ApkPath app-play-debug.apk` → PASS, 0 violations | 0 | `play-compliance.log` |
| A3 | `aapt2 dump xmltree` play debug: số dòng `com.termux|RUN_COMMAND` = 0; sideload debug: có permission + queries | — | `apk-manifest-dump.log` |
| I-2 | `grep -rnE 'com\.termux|RUN_COMMAND' android/app/src/main android/app/src/play` | 1 (không khớp) | `grep-main-play-termux.log` |
| anti-stub | grep diff vs `551280d8` cho `todo!(`/`unimplemented!(`/`#[ignore]`/`@Ignore`/`allow(clippy`/`TODO`/`FIXME` | 1 (sạch) | `anti-stub-grep.log` |

Ghi chú: `red.log` được chạy khi unit + live còn chung một file; sau đó tách làm 2 file để mỗi file ≤250 dòng và chuyển
sang `?` (không `expect`) để không thêm lỗi clippy mới — nội dung test không đổi.
Chữ `termux` (không phải `com.termux`) vẫn có sẵn trong `main` từ trước (nhãn UI `runtime_termux_*`, map enum
`external_termux`, `termux-exec`) — không phải quyền/queries, không do task này thêm.

## 4. Test tích hợp SSH

- Dùng container Docker THẬT `ac-test-sshd` (`127.0.0.1:22229`, OpenSSH) **đóng vai Termux `sshd`**; port 8022 là
  mặc định sản phẩm, test truyền port qua env. Container không bị dừng/cấu hình lại.
- Live test: TOFU pin host key → `ExternalTermuxBackend::with_ssh_core` → `status()==Ready` → exec
  (`ANDROIDCODE_BACKEND=external_termux`, cwd = thư mục remote) → `SftpFs` write/read → `cat` qua exec thấy cùng file.
- Thư mục remote `ac-p4-03-<nanos>` tạo và `rm -rf` trong test; kiểm sau chạy: `docker exec ac-test-sshd ls -d /config/ac-p4-03-*` → 0.
- HostKeyMismatch: pin fingerprint giả → `exec_command` trả `BackendError::Coded{HostKeyMismatch}` (I-8).
- Không dùng mock thay test tích hợp.

## 5. Tự rà bất biến

| | Kết quả |
|---|---|
| I-1 | Play APK không có Termux/RUN_COMMAND (compliance PASS, aapt2 = 0); không thêm `.so`/ELF/tải mạng. |
| I-2 | Permission + `<queries>` chỉ ở `src/sideload/AndroidManifest.xml`; Kotlin RUN_COMMAND chỉ ở `src/sideload/` (+ test `src/testSideload/`). |
| I-3 | Không áp dụng (không đổi pack/ELF). |
| I-4 | Không ghi secret; khóa test chỉ đọc từ path env, nhập vào `EncryptedSshKeyStore` trong TempDir; log không chứa khóa. |
| I-5 | Đã gắn SSH → legacy path I/O fail closed, file workspace qua SFTP. |
| I-6/I-7 | Không áp dụng. |
| I-8 | `termux_connect_config` cố định `Strict`; test live chứng minh `HostKeyMismatch` chặn cứng. |
| I-9 | Giữ 5 method legacy của trait và chữ ký `ExternalTermuxBackend::new`; router/daemon không sửa. |
| I-10 | Router không đổi; không chọn `LocalKiri`. |
| I-11 | Không đổi applicationId (`dev.androidcode.app` / `.sideload`), flavor, targetSdk (35/28), khóa ký. |

## 6. NEEDS_DEVICE

- `adb devices`: chỉ `emulator-5554` online; `RF8M718CK6F` không kết nối; `emulator-5580` offline (bỏ qua).
- KHÔNG cài Termux: DoD phía SSH đã chứng minh bằng sshd thật trên host; phần RUN_COMMAND cần người dùng cấp quyền
  "Run commands in Termux environment" và bật `allow-external-apps = true` → không tự làm được, không giả DONE.
  Không có lệnh ADB nào thay đổi trạng thái máy (chỉ `adb devices`) → không có log cài/gỡ.
- Chuẩn bị: `.agent/evidence/P4-03/needs-device-termux.sh <serial>` (từ chối serial khác `RF8M718CK6F`/`emulator-5554`,
  ghi log, liệt kê bước thủ công, nhắc gỡ sau kiểm thử).
- Còn thiếu cho nghiệm thu thiết bị: (1) Termux chính thức kiểm SHA-256; (2) cấp quyền + allow-external-apps;
  (3) `TermuxRunCommandBridge.dispatch(startSshd())` → `sshd` lên 8022; (4) app kết nối `SshCore` 127.0.0.1:8022;
  (5) gỡ Termux + app khỏi cả 2 máy, lưu log gỡ.

## 7. Đề xuất cập nhật (cho main/coordinator — agent này không sửa các file đó)

- `tasks.yaml`: P4-03 → `done_host` / NEEDS_DEVICE (RUN_COMMAND trên máy thật); commit SHA của nhánh `swarm/p4-03`.
- `LOG.md`/`STATE.md`: ExternalTermux = SSH qua `SshCore` (8022), RUN_COMMAND sideload-only, compliance PASS.
- `HANDOFF.md`: nối `ExternalTermuxBackend::with_ssh_core` vào daemon/router (hiện router vẫn dựng bằng `new(prefix, home)`
  từ `ANDROIDCODE_EXTERNAL_TERMUX_PREFIX`, nên chưa có SshCore → exec trả `SetupRequired`); cần luồng UI: sinh khóa →
  hiển thị `termux_setup_command` → TOFU pin → `set_external_termux(with_ssh_core(..))`. `probe_backends` vẫn báo
  termux theo prefix `bin/` — nên chuyển sang TCP probe 8022 (thuộc `router.rs`, ngoài phạm vi file của task).
- Bridge Kotlin chưa được gọi từ UI (chưa có điểm nối JNI/IPC cho RUN_COMMAND) — đề xuất task tiếp theo.
