# P2-03 lát 3 (repo_map) — tự rà bất biến I-1..I-11

Phạm vi thay đổi: `ac-tools/src/repo_map.rs` (tách lõi thuần `build_repo_map_from_sources` + `is_repo_map_candidate`), `ac-tools/src/lib.rs` (re-export, `repo_map` `remote_safe = true`, bỏ khỏi danh sách local-only), `ac-agent/src/tools_dispatch.rs` (`run_repo_map`, `remote_repo_map_sources`, `workspace_repo_map`), `ac-agent/src/lib.rs` (repo map cố định đầu phiên, `/clear`, `@repo` dùng `workspace_repo_map`; cờ `frozen_repo_map_pending`), test mới `ac-agent/tests/p2_03_remote_repo_map_tests.rs`, TEST_CHANGED `ac-tools/tests/p1_05_remote_safe_tests.rs` + `ac-agent/tests/p1_05_remote_tool_gate_tests.rs` (D-010).
Nguồn: `red-repo-map.log` (exit 101, chưa có API), `green-repo-map.log` (3/3 live + `upgrade_tests` 4/4 + P1-05 5/5), `slice3-fmt-regressions.log` (exit 0), `slice3-grep-audit.log`, `slice3-gfast-tests.log` (104/0/1 ignored có sẵn), G-FULL ở `.agent/evidence/P2-03-S3/`.

| # | Kết quả | Căn cứ |
| --- | --- | --- |
| I-1 | Không ảnh hưởng | Không đụng Android/manifest/gradle/.so. G-FULL kiểm play compliance và việc sideloadRelease không có `libproot*`. |
| I-2 | Không ảnh hưởng | Không đụng `AndroidManifest.xml`. |
| I-3 | Không ảnh hưởng | Không thêm `.so`. NDK 16KB + `verify-16kb.ps1` chạy trong G-FULL. |
| I-4 | Đạt | Khóa test ở `.agent/tmp/ssh-test/` (git-ignored), chỉ truyền qua env. Quét secret do G-FULL chạy. |
| I-5 | Đạt | Trên workspace không `LOCAL_FS`, file nguồn được liệt kê qua `WorkspaceFs::list` và đọc qua `WorkspaceFs::read`. Grep: lõi thuần và `is_repo_map_candidate` có 0 `std::fs`/`tokio::fs`/`WalkBuilder`/`Command::new`. Trong `remote_repo_map_sources` + `workspace_repo_map`, hit duy nhất là `build_repo_map(&self.workspace_root…)` trong nhánh `!uses_remote_workspace_fs()` (LOCAL_FS). Lời gọi `build_repo_map(&cfg.workspace_root…)` ở `ac-agent/src/lib.rs` chỉ chạy khi workspace có `LOCAL_FS` (`frozen_repo_map_pending == false`). Test live: map chứa symbol remote và KHÔNG chứa `local_only_symbol` của placeholder cục bộ, cả ở tool lẫn ở `workspace_repo_map`. |
| I-6 | Đạt | Đường dẫn lấy từ `FsEntry.path` (`WsPath` đã kiểm). `SftpFs::list` bỏ symlink trỏ ra ngoài gốc. Đọc qua `SftpFs::guarded`. |
| I-7 | Không ảnh hưởng | Không có tải xuống. |
| I-8 | Đạt | Test dùng `HostKeyPolicy::Strict` + `KnownHostsStore` nạp sẵn. |
| I-9 | Đạt | Không đổi trait `ExecutionBackend`/`WorkspaceFs` (`ac-backend/src` không đổi). `build_repo_map(root, …)` giữ nguyên chữ ký và hành vi; test `repo_map_from_sources_matches_local_walk` chứng minh map cục bộ trùng với lõi thuần; `upgrade_tests` (repo_map cục bộ) PASS. |
| I-10 | Không ảnh hưởng | Không đụng router. |
| I-11 | Không ảnh hưởng | Không đổi applicationId/flavor/targetSdk/khóa ký. |

Luật chống làm giả: `remote_safe = true` chỉ đặt cho `repo_map`, sau khi test live trên Docker openssh-server PASS. Test kiểm: có `src/lib.rs`, `web/app.ts` và symbol; bỏ `node_modules/`, `build/`, `.md`; xếp hạng chéo file (`lib.rs` đứng trước `util.rs`); không đọc đĩa cục bộ. Thư mục test trên host được `rm -rf` cuối test. TEST_CHANGED chỉ đổi ví dụ "tool chỉ chạy cục bộ" từ `repo_map` sang `lsp`/`search_document` (vẫn local-only), rồi thêm `repo_map` vào danh sách remote-safe/hiển thị (D-010 mục 5). Không thêm `#[ignore]` hay `allow` mới. `cargo fmt` lỡ định dạng lại các file ngoài phạm vi; các thay đổi đó đã được hoàn tác bằng `git checkout` trước khi commit, và fmt-regressions PASS.

Giới hạn còn lại (S3, D-010 mục 6): đường remote không đọc `.gitignore`, giống `glob` remote ở lát 1.
