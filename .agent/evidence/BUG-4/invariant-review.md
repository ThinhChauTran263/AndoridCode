# BUG-4 (S0) — shell_exec trên workspace SSH — tự rà bất biến I-1..I-11

Phạm vi thay đổi: `rust/crates/ac-agent/src/tools_dispatch.rs`, test mới `rust/crates/ac-agent/tests/bug_4_remote_shell_exec_tests.rs`, `.agent/*` (tracking, D-008).
Nguồn: `invariant-scope-checks.log`, `before.log` (exit 101, 0/3), `after.log` (exit 0, 3/3), `gfast-*`, `gfull-*`, `gfull-clippy-set-diff.txt`.

| # | Kết quả | Căn cứ |
| --- | --- | --- |
| I-1 | Không ảnh hưởng | Không đụng Android/manifest/gradle/.so (`scope_grep_exit=1`). G-FULL: `check-play-compliance=0`, sideloadRelease `proot-count=0`. |
| I-2 | Không ảnh hưởng | Không đụng `AndroidManifest.xml` (`scope_grep_exit=1`). |
| I-3 | Không ảnh hưởng | Không thêm `.so`. NDK arm64-v8a + x86_64 build lại, `verify-16kb=0`. |
| I-4 | Đạt | Khóa test ở `.agent/tmp/ssh-test/` (git-ignored), truyền qua env. Test không chứa literal khóa (`secret_literal_exit=1`). Quét `.agent/evidence/**`: `token_grep_exit=1`, `pem_body_grep_exit=1`. |
| I-5 | Đạt | Trên workspace không `LOCAL_FS`: (1) `run_in_background` fail-closed `UnsupportedOnRemoteWorkspace` (không gọi `JobRegistry::spawn_background` → không có tiến trình cục bộ); (2) `workdir` kiểm bằng `WorkspaceFs::stat` trên cây remote, áp bằng `cd` trong shell remote; (3) shell chọn theo nơi chạy (`shell_invocation`, `tools_dispatch.rs:1563`), remote luôn `sh -c`. Hook và verify dùng cùng hàm. Chỉ còn 1 `cfg!(windows)` và nó nằm trong `shell_invocation`. |
| I-6 | Đạt | `workdir` remote đi qua `WsPath` (`resolve_ws_path_from_cwd`). Đường dẫn `..` bị fast-fail trước bước phê duyệt (`tools_dispatch.rs:2229`). `cd` dùng `shell_escape("./<rel>")`. |
| I-7 | Không ảnh hưởng | Không có tải xuống mới. |
| I-8 | Đạt | Test dùng `HostKeyPolicy::Strict` + `KnownHostsStore` (`bug_4_remote_shell_exec_tests.rs:84`). Không có đường bỏ qua. |
| I-9 | Đạt | Không đổi trait `ExecutionBackend`/`WorkspaceFs` (diff `ac-backend/src` = 0 dòng). Nhánh local (Windows `cmd /C`, POSIX `sh -c`/`-lc`) giữ nguyên hành vi. |
| I-10 | Không ảnh hưởng | Không đụng router. |
| I-11 | Không ảnh hưởng | Không đổi applicationId/flavor/targetSdk/khóa ký. |

Cổng: `cargo test --workspace` 636 pass / 0 fail / 1 ignored (có sẵn). Clippy workspace exit 101 và `cargo fmt --check` exit 1 là có sẵn (B-01/B-02/B-03): tập (file|message) clippy 445 = 445 so với P2-03, diff rỗng (`gfull-clippy-set-diff.exit=0`); `check-fmt-regressions` 0 drift mới. Stub-grep 0. Không thêm `#[ignore]`/`#[allow]`. Không sửa test cũ.

Giới hạn còn lại (không phải lỗi, là phạm vi P2-03 lát 2): job nền trên workspace remote chưa có đường thật, nên đang bị chặn có chủ đích. `job_output`/`job_list`/`job_kill` vẫn là registry cục bộ và sẽ được chuyển ở lát 2.
