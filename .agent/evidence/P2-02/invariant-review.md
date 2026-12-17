# P2-02 — Tự rà bất biến I-1..I-11 (2026-12-17T13:24+07:00)

Nguồn: các log thô trong thư mục này; lệnh grep chạy trên working tree trước commit.

| # | Kết quả | Bằng chứng |
| --- | --- | --- |
| I-1 | PASS. P2-02 không sửa `android/`. `app-play-debug.apk` có 0 mục `libproot`/`libtalloc`. | `gfull-check-play-compliance.log`, `gfull-summary.txt` |
| I-2 | PASS. Không sửa manifest nào. | `git status` (chỉ `rust/crates/ac-backend/**`) |
| I-3 | PASS. `cargo ndk` arm64-v8a + x86_64 với 16KB; `verify-16kb.ps1` PASS. | `gfull-ndk-jni.log`, `gfull-ndk-pty.log`, `gfull-verify-16kb.log` |
| I-4 | PASS. Khóa test do Docker sinh, nằm ngoài repo, đọc qua env `ANDROIDCODE_TEST_SSH_KEY` rồi mã hóa vào `TempDir` (AES-GCM). Quét secret `.agent/evidence/**`: 0 khớp. | `secret-scan.log` |
| I-5 | PASS. `grep std::fs|tokio::fs|WalkBuilder|Command::new` trên `ssh/sftp_fs.rs` + `ssh/sftp_remote_cmd.rs`: exit 1 (0 khớp). File đi qua SFTP; `search_text`/`git_exec` chạy trên host qua `SshCore::exec` với `shell_escape`. | `grep-i5-sftp.log` |
| I-6 | PASS. Mọi path dùng `WsPath`; tổ tiên sâu nhất đang tồn tại được server `realpath` (canonicalize) và phải nằm trong gốc canonical → `FsError::PathEscape`. Test live phủ `..`, path tuyệt đối, symlink trỏ ra ngoài. | `live-run1-*.log`, `live-run2-*.log` |
| I-7 | N/A. Code P2-02 không tải gì từ mạng. (`host-apk-add-git-ripgrep.log` chỉ là bước dựng container test.) | — |
| I-8 | PASS. Không đổi. `RemoteSshBackend` vẫn dùng `HostKeyPolicy::Strict`; test pin host key qua TOFU. | `backends.rs:764` |
| I-9 | PASS. Chữ ký trait `ExecutionBackend`/`WorkspaceFs` không đổi (grep diff: 0 dòng trait). Chỉ thêm override `workspace_fs()` cho backend SSH để trả `SftpFs`. Toàn workspace vẫn biên dịch; 627 test pass. | `gfull-cargo-test-workspace.log` |
| I-10 | PASS. Diff không thêm `LocalKiri`. | grep exit 1 |
| I-11 | PASS. P2-02 không đổi `applicationId`/flavor/`targetSdk`/khóa ký. Diff `build.gradle.kts` so với `e164df20` đến từ HG0-01 (`ee4c9a35`), đã có cổng con người. | `git log e164df20..HEAD -- android/app/build.gradle.kts` |

## Luật chống làm giả
- Test đỏ trước: `red-test.log` (`E0432 unresolved import ac_backend::SftpFs`).
- Test live trên Docker `openssh-server` thật, 2 cấu hình host: busybox grep + không có git (`live-run1`), ripgrep + git (`live-run2`) → mỗi lần 2/2 pass.
- Không có `#[allow]`/`#[ignore]` mới, cũng không có `todo!`/`unimplemented!`/mock/stub trong code mới (grep exit 1).

## Lỗi có sẵn (không do P2-02)
- B-04: `mcp_live_discovery_schema_injection_execution_and_health_diagnostics` FAIL cả ở baseline P0-02 (trước nhánh) → mở **BUG-2**.
- B-03: clippy `--workspace` (`--lib` và `--all-targets`) exit 101 do `type_complexity` trong ac-agent (`e5b16e54`, trước `e164df20`) và `expect_used` ở test. Cổng clippy theo `COMMANDS.md` (`-p ac-backend --lib -- -D warnings`): **exit 0** (`gfull-cargo-clippy-ac-backend-lib.exit`).
