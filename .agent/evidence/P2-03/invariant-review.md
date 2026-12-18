# P2-03 lát 1 (search.rs + git.rs) — tự rà bất biến I-1..I-11

Phạm vi thay đổi: `ac-agent/src/tools_dispatch.rs`, `ac-tools/src/{git.rs,search.rs,lib.rs}`, 2 test P1-05 (TEST_CHANGED, D-007), test mới `ac-agent/tests/p2_03_remote_search_git_tools_tests.rs`, `.agent/DECISIONS.md`.
Nguồn: `invariant-scope-checks.log`, `grep-audit-remote-fns.log`, `remote-safe-classification.log`, `green-search-git.log`, log G-FULL `gfull-*`.

| # | Kết quả | Căn cứ |
| --- | --- | --- |
| I-1 | Không ảnh hưởng | Không đụng Android/manifest/gradle/.so (`scope_grep_exit=1`). Play compliance do G-FULL kiểm (`gfull-check-play-compliance.exit`). |
| I-2 | Không ảnh hưởng | Không đụng `AndroidManifest.xml` (`scope_grep_exit=1`). |
| I-3 | Không ảnh hưởng | Không thêm `.so`. Vẫn build lại NDK 16KB + `verify-16kb.ps1` (`gfull-verify-16kb.exit`). |
| I-4 | Đạt | Khóa test nằm ở `.agent/tmp/ssh-test/` (git-ignored), chỉ truyền qua biến môi trường, không in ra log. Quét secret: `gfull-secret-scan.log`. |
| I-5 | Đạt (lát 1) | Trên workspace không có `LOCAL_FS`, `list_dir`/`glob`/`grep`/`git_status`/`git_diff` đi qua `WorkspaceFs::list`/`search_text`/`git_exec`. Thân hàm remote (`tools_dispatch.rs:4043-4208` + `3229-3300`) có 0 lần gọi `std::fs`/`tokio::fs`/`WalkBuilder`/`Command::new`/`glob_files(` (`grep-audit-remote-fns.log`, `hits_exit=1`). Test live chứng minh file chỉ có trên remote được tìm thấy, file chỉ có ở placeholder cục bộ thì KHÔNG (`green-search-git.log`). Nhánh local giữ nguyên. |
| I-6 | Đạt | Mọi `path` remote đi qua `WsPath::parse` (`resolve_ws_path_from_cwd`). `list_dir ../etc` bị từ chối ngay (fast-fail mở rộng, D-007 mục 4) thay vì treo chờ phê duyệt. `SftpFs::guarded` vẫn chặn symlink thoát root (P2-02). |
| I-7 | Không ảnh hưởng | Không có tải xuống mới. |
| I-8 | Đạt | Test dùng `HostKeyPolicy::Strict` + `KnownHostsStore` nạp sẵn; không có đường bỏ qua (`invariant-scope-checks.log`). |
| I-9 | Đạt | Không đổi trait `ExecutionBackend`/`WorkspaceFs` (`ac-backend/src` không đổi). `git_status`/`git_diff` local giữ chữ ký, chỉ tách hàm thuần `git_status_args`/`parse_git_status_porcelain_v2`/`git_diff_args` dùng chung. |
| I-10 | Không ảnh hưởng | Không đụng router. |
| I-11 | Không ảnh hưởng | Không đổi applicationId/flavor/targetSdk/khóa ký. |

Luật chống làm giả: `remote_safe = true` chỉ cho 5 tool có test thật trên `SftpFs` (Docker openssh-server :22229, `ANDROIDCODE_TEST_SSH_REQUIRED=1`). 15 tool còn lại giữ `false` + `UnsupportedOnRemoteWorkspace` (D-007 mục 5). Không thêm `#[ignore]`/`#[allow(clippy)]`/`todo!` (`gfull-stub-grep.*`, `untracked_stub_grep_exit=1`). Test P1-05 đổi có lý do (TEST_CHANGED, D-007 mục 3).
