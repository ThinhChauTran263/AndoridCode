# AUDIT-TABLES (C10)

Nhánh `swarm/audit`, tách từ `runtime-4-tier` HEAD `abd87250` (docs D-021). Ngày 2026-12-17. Không sửa `tasks.yaml`, `STATE.md`, `HANDOFF.md`, `DECISIONS.md`, `LOG.md`. Không chứa secret (I-4): khóa sshd tạm nằm ở `.agent/tmp/` của worktree này và không được commit.

**Quy ước.** Mọi tên hàm, tên test, số dòng trong file này lấy từ grep, đọc code hoặc `git show` trong phiên audit. Log thô nằm ở `.agent/evidence/AUDIT/`. Mục nào chưa đọc tới assertion hoặc nguồn thì ghi `UNVERIFIED`. Số dòng tính trên cây `swarm/audit` ở HEAD nêu trên. Các test live chạy lại bằng container riêng `ac-audit-sshd` (cổng host 22233), không dùng `ac-test-sshd`.

**Mục lục.** (a) TEST_CHANGED. (b) 36 dòng `allow(clippy::disallowed_methods)`. (c) Danh sách tool `remote_safe`. (d) P2-02, P2-04, P3-04. Cuối file: Điểm đáng ngờ.

## (a) Mọi lần TEST_CHANGED (D-007..D-017)

Nguồn: `git show -U0` của 7 commit, lưu nguyên văn tại `.agent/evidence/AUDIT/p1_05-test-diffs.log`. Mỗi lần TEST_CHANGED chỉ chạm hai file test:

- `T1` = `rust/crates/ac-tools/tests/p1_05_remote_safe_tests.rs`
- `T2` = `rust/crates/ac-agent/tests/p1_05_remote_tool_gate_tests.rs`

Khớp D-xxx với commit dựa trên dòng `TEST_CHANGED` trong DECISIONS.md (grep thật) và thông điệp commit. Các D-008, D-014, D-015, D-016, D-018 không có dòng TEST_CHANGED nào (grep `TEST_CHANGED` chỉ trả D-007, D-009, D-010, D-011, D-012, D-013, D-017 và một dòng 13 thuộc quyết định cũ hơn D-007, xem mục Điểm đáng ngờ).

**Cột cuối: tool bị bỏ khỏi remote_safe.** Trong cả 7 lần, KHÔNG tool nào bị bỏ khỏi `remote_safe=true`. Chiều đổi luôn ngược lại: tool rời danh sách local-only (ẩn trên remote) sang danh sách remote-safe (hiện trên remote). Cột ghi tool đổi trạng thái theo chiều đó; nơi dùng ví dụ thay thế thì ghi thêm.

| # | Commit / quyết định | File test | Assertion trước | Assertion sau | Lý do | Tool bị bỏ khỏi remote_safe |
|---|---|---|---|---|---|---|
| 1 | `54b18ade` P2-03 lát 1 (D-007) | T2 | Vòng `for hidden in [grep, glob, list_dir, git_status, lsp, open_document]` kỳ vọng ẩn. Vòng `for visible in [read_file, write_file, shell_exec, web_fetch]`. Gọi trực tiếp `grep` (`{"pattern":"hello"}`) và kiểm `content` chứa `UnsupportedOnRemoteWorkspace` và `grep`. Gọi theo lô c2=`grep`, c3=`glob`. | `hidden` = `[repo_map, apply_patch, lsp, open_document]`. `visible` thêm `grep, glob, list_dir, git_status, git_diff`. Gọi trực tiếp `repo_map` `{}` và kiểm chứa `repo_map`. Lô c2=`repo_map`, c3=`lsp` (`diagnostics`, `a.rs`). | Thiết kế §0.3 bắt 5 tool này chuyển sang `WorkspaceFs`; ví dụ local-only cũ trở nên sai | Không có. Rời local-only: `grep`, `glob`, `list_dir`, `git_status`, `git_diff` |
| 1 | `54b18ade` (D-007) | T1 | `local_only` chứa `grep, glob, list_dir, git_status, git_diff`. `check_tool_remote_safety("grep", remote_caps)`, `message.contains("grep")`, và `check_tool_remote_safety("grep", LOCAL_FS).is_ok()` | Năm tool bị xóa khỏi `local_only` và thêm vào danh sách remote-safe. Ví dụ đổi `grep` thành `repo_map` ở cả ba chỗ. | Như trên | Như trên |
| 2 | `9e1c3f16` P2-03 lát 2 (D-009) | T1 | `local_only` chứa `job_output, job_list, job_kill` | Ba tool bị xóa khỏi `local_only`, thêm vào remote-safe. Chỉ thêm chú thích. Không đổi assertion nào khác. | Job nền chạy trên host remote (`ac-agent remote_jobs`, live test `p2_03_remote_jobs_tests`) | Không có. Rời local-only: `job_output`, `job_list`, `job_kill` |
| 3 | `b8f4225c` P2-03 lát 3 (D-010) | T1 | `local_only` chứa `repo_map`. Ví dụ gọi trực tiếp là `repo_map` (3 chỗ). | `repo_map` sang remote-safe. Ví dụ đổi thành `lsp` (3 chỗ: `check_tool_remote_safety("lsp", remote_caps)`, `message.contains("lsp")`, `LOCAL_FS` ok). | `repo_map` đọc qua `WorkspaceFs` (live test `p2_03_remote_repo_map_tests`) | Không có. Rời local-only: `repo_map` |
| 3 | `b8f4225c` (D-010) | T2 | `hidden` = `[repo_map, apply_patch, lsp, open_document]`. Gọi trực tiếp và gọi theo lô dùng `repo_map`. | `hidden` = `[search_document, apply_patch, lsp, open_document]`. `visible` thêm `repo_map`. Ví dụ trực tiếp và lô dùng `search_document` (`{"path":"a.pdf","query":"x"}`). | Như trên. `search_document` thay vì `lsp` vì vẫn `concurrency_safe` | Như trên |
| 4 | `12e67e5a` P2-03 lát 4 (D-011) | T1 | `local_only` chứa `revert_stage, revert_redo` | Hai tool sang remote-safe. Chỉ đổi danh sách và chú thích. | `restore_file_fs` trên `WorkspaceFs` (live test `p2_03_remote_checkpoint_tests`) | Không có. Rời local-only: `revert_stage`, `revert_redo`. T2 không đổi ở commit này. |
| 5 | `3d2d7c3a` P2-03 lát 5 (D-012) | T1 | `local_only` = `[lsp, open_document, search_document, enter_worktree, exit_worktree]` | `local_only` = `[lsp, enter_worktree, exit_worktree]`. Remote-safe thêm `open_document, search_document, read_image`. | Tài liệu và ảnh đọc byte qua `WorkspaceFs` (live test `p2_03_remote_document_tests`) | Không có. Rời local-only: `open_document`, `search_document`. `read_image` được thêm vào danh sách remote-safe. |
| 5 | `3d2d7c3a` (D-012) | T2 | `hidden` = `[search_document, apply_patch, lsp, open_document]`. Ví dụ trực tiếp và lô = `search_document`. | `hidden` = `[apply_patch, multi_edit, lsp, enter_worktree]`. `visible` thêm `open_document, search_document, read_image`. Ví dụ trực tiếp = `lsp` (`diagnostics`, `a.rs`), lô = `lsp` (`hover`, `a.rs`, 1:1). | Như trên. `lsp` cần stdio tương tác | Như trên |
| 6 | `1be0bfaa` P2-03 lát 6 (D-013) | T1 | Kiểm tra bằng `git show 1be0bfaa^:...p1_05_remote_safe_tests.rs`: danh sách `local_only` trước commit chỉ có `lsp, enter_worktree, exit_worktree`; `apply_patch` và `multi_edit` KHÔNG nằm trong đó và chưa có trong danh sách remote-safe. | Danh sách remote-safe thêm `apply_patch`, `multi_edit` (dòng 73-74 ở HEAD). Không assertion nào bị xóa hay đổi: đây là thay đổi chỉ thêm, kèm chú thích D-013. | `apply_patch`/`multi_edit` đọc ghi qua `WorkspaceFs` (live test `p2_03_remote_edit_tests`) | Không có. Hai tool được thêm vào danh sách remote-safe của test (không rời `local_only` vì chưa từng ở đó) |
| 6 | `1be0bfaa` (D-013) | T2 | `hidden` = `[apply_patch, multi_edit, lsp, enter_worktree]` | `hidden` = `[lsp, enter_worktree, exit_worktree]`. `visible` thêm `apply_patch, multi_edit, cd`. | Như trên, cộng `cd` (D-013 lát 6b) | Không có. `apply_patch`, `multi_edit`, `cd` thêm vào danh sách `visible`. `cd` không xuất hiện ở T1 (grep `"cd"` trong T1 trả 0 dòng), xem Điểm đáng ngờ |
| 7 | `f4d4efb5` P2-03 lát 7 (D-017) | T1 | `for local_only in [lsp, enter_worktree, exit_worktree]` | Vòng `for` thành khối `{ let local_only = "lsp"; ... }`. Hai worktree tool không còn là local-only. | `git_exec` trên host qua `WorkspaceFs` (live test `p2_03_remote_worktree_tests`). Khối thay vòng `for` để khỏi thêm `allow(clippy)` (D-017). | Không có. Rời local-only: `enter_worktree`, `exit_worktree` |
| 7 | `f4d4efb5` (D-017) | T2 | `for hidden in [lsp, enter_worktree, exit_worktree]` | Khối `{ let hidden = "lsp"; ... }`. Chỉ `lsp` còn là ví dụ ẩn. | Như trên | Như trên |

Tổng hợp: 7 commit, 7 lần TEST_CHANGED, 12 dòng bảng (đếm bằng grep: 12). Commit 2 và 4 chỉ chạm T1. Commit 1, 3, 5, 6, 7 chạm cả T1 và T2. Trạng thái cuối: chỉ `lsp` còn là ví dụ local-only trong cả hai file test.

## (b) `#[allow(clippy::disallowed_methods)]` trong `ac-tools/src`

**Đếm lại bằng grep thật:** `grep -rn 'allow(clippy::disallowed_methods)' rust --include=*.rs` trả **36** dòng. Con số khớp với 36 trong C10. Phân bố theo file: checkpoint.rs 16, document.rs 2, formatters.rs 4, git.rs 5, jobs.rs 1, lsp.rs 2, repo_map.rs 2, search.rs 3, spill.rs 1. Cả 36 dòng đều nằm trong `rust/crates/ac-tools/src/`. Không có dòng nào ở crate khác.

Ngữ cảnh từng dòng lấy từ `.agent/evidence/AUDIT/disallowed-methods-context.log`. Số dòng là dòng của thuộc tính `#[allow]` trong cây `swarm/audit` (HEAD `abd87250`). Nhóm lấy từ tag `ALLOWLIST(runtime-4-tier): (a)/(b)` trong comment cạnh mỗi allow. Tôi đã đối chiếu từng tag với định nghĩa ở Thiết kế §0.3 (`AndroidCode-Thiet-ke-chi-tiet-4-Tang.md`, mục "Phân loại từng vị trí"):

- **(a)** chạm file hoặc tiến trình của workspace, bắt buộc chuyển sang `WorkspaceFs` / `spawn()`.
- **(b)** file nội bộ của app (cache spill, kho blob/manifest của checkpoint), được giữ `std::fs`, đường dẫn phải lấy từ thư mục dữ liệu app, không suy ra từ gốc workspace.

Tổng: **26 dòng nhóm (a)** và **10 dòng nhóm (b)** (9 trong checkpoint.rs và 1 trong spill.rs).

Với nhóm (a), dòng allow là nhánh LOCAL của hàm. Nhánh remote là hàm anh em hoặc nhánh rẽ trong dispatcher, nên allow vẫn cần cho đến khi bỏ nhánh local. Cột "nhánh remote" ghi tên hàm thật (đã grep). Cột "test" ghi test thật. `live_*` cần sshd thật, còn lại là test không cần sshd.

| file:dòng | nhóm | chạm gì (đọc từ code) | nhánh remote thay thế | test thật |
|---|---|---|---|---|
| checkpoint.rs:81 | (a) | `WalkBuilder::new(workspace_root)` trong `collect_workspace_files` | `CheckpointStore::create_snapshot_fs` (checkpoint.rs:155), gọi ở tools_dispatch.rs:2198 | `live_remote_checkpoint_snapshot_diff_rollback_and_revert_use_remote_tree` |
| checkpoint.rs:108 | (a) | `std::fs::read` file workspace trong `collect_workspace_files` | như trên | như trên |
| checkpoint.rs:169 | (b) | `create_dir_all` blobs/manifests trong `store_snapshot` | không cần: kho nội bộ. Gốc kho = `CheckpointStore::new(store_root)`; daemon truyền `paths.files_dir.join("checkpoints")` (ac-daemon/src/lib.rs:165) | không có test riêng cho ràng buộc đường dẫn (xem Điểm đáng ngờ) |
| checkpoint.rs:181 | (b) | ghi blob (`std::fs::write(&blob_path)`) | như dòng 169 | như dòng 169 |
| checkpoint.rs:197 | (b) | ghi manifest | như dòng 169 | như dòng 169 |
| checkpoint.rs:204 | (b) | đọc manifest (`load_manifest`) | như dòng 169 | như dòng 169 |
| checkpoint.rs:248 | (b) | đọc blob cũ trong `diff_report` | như dòng 169 | như dòng 169 |
| checkpoint.rs:334 | (b) | đọc blob trong `rollback_fs`, ghi lại workspace qua `fs.write_atomic` | như dòng 169 (phần ghi workspace đã đi qua `WorkspaceFs`) | `live_remote_checkpoint_snapshot_diff_rollback_and_revert_use_remote_tree` |
| checkpoint.rs:359 | (b) | đọc blob trong `restore_file_fs`, ghi qua `fs.write_atomic` | như dòng 169 | `live_remote_checkpoint_snapshot_diff_rollback_and_revert_use_remote_tree`, `live_remote_restore_file_rejects_escape` |
| checkpoint.rs:386 | (a) | `std::fs::remove_file` trong `rollback` (local) | `CheckpointStore::rollback_fs` (checkpoint.rs:316), gọi ở tools_dispatch.rs:2224 | `live_remote_checkpoint_snapshot_diff_rollback_and_revert_use_remote_tree` |
| checkpoint.rs:395 | (b) | đọc blob trong `rollback` | như dòng 169 | như dòng 169 |
| checkpoint.rs:401 | (a) | `create_dir_all(parent)` workspace trong `rollback` | `rollback_fs` | như dòng 386 |
| checkpoint.rs:404 | (a) | `std::fs::write(&p, &blob)` workspace trong `rollback` | `rollback_fs` | như dòng 386 |
| checkpoint.rs:425 | (b) | đọc blob trong `restore_file` | như dòng 169 | như dòng 169 |
| checkpoint.rs:427 | (a) | `create_dir_all` workspace trong `restore_file` | `CheckpointStore::restore_file_fs` (checkpoint.rs:349), gọi ở tools_dispatch.rs:2234 | `live_remote_checkpoint_snapshot_diff_rollback_and_revert_use_remote_tree`, `live_remote_restore_file_rejects_escape` |
| checkpoint.rs:444 | (a) | `std::fs::remove_file(&target)` trong `restore_file` | `restore_file_fs` | như dòng 427 |
| document.rs:380 | (a) | `std::fs::read` trong `open_document_anchor` | `open_document_bytes` (document.rs:388); byte đọc qua `WorkspaceFs` | `live_remote_document_and_image_tools_read_remote_tree` |
| document.rs:479 | (a) | `std::fs::read` trong `search_document_content` | `search_document_bytes` (document.rs:487) | như dòng 380 |
| formatters.rs:160 | (a) | `std::fs::canonicalize(workspace_root)` trong `build_probe_env_for_workspace` | KHÔNG có nhánh remote. Grep ngoài file chỉ thấy re-export ở ac-tools/src/lib.rs:52-53, không thấy nơi gọi production nào trong rust/crates (kể cả ac-agent) | không có test remote cho formatters |
| formatters.rs:163 | (a) | `canonicalize(&start_dir)` | như dòng 160 | như dòng 160 |
| formatters.rs:182 | (a) | `std::fs::read_to_string` file JSON | như dòng 160 | như dòng 160 |
| formatters.rs:190 | (a) | `std::fs::read_to_string` file text | như dòng 160 | như dòng 160 |
| git.rs:412 | (a) | `worktree_include_create_parent` = `std::fs::create_dir_all` | `git_worktree_create_remote` (git.rs:760) và `remote_apply_worktree_include` (git.rs:791) ghi qua `fs.write_atomic`; dispatcher `exec_enter_worktree_remote` (tools_dispatch.rs:7300) | `live_remote_worktree_enter_exit_run_on_host`, `remote_caps_expose_worktree_tools` |
| git.rs:417 | (a) | `worktree_include_copy` = `std::fs::copy` | như dòng 412 | như dòng 412 |
| git.rs:432 | (a) | `std::fs::read_dir` trong `collect_worktree_include_files` | như dòng 412 | như dòng 412 |
| git.rs:525 | (a) | `std::fs::create_dir_all(parent)` trong `git_worktree_create` | `git_worktree_create_remote` chạy `git worktree add` qua `fs.git_exec` | như dòng 412 |
| git.rs:562 | (a) | `std::fs::read_to_string(&include_file)` (.worktreeinclude) | `remote_apply_worktree_include` | như dòng 412 |
| jobs.rs:203 | (a) | `Command::new("cmd")` trong `spawn_background` | `remote_jobs` (script chạy trên host): `remote_job_start` (tools_dispatch.rs:916), `remote_job_kill` (968), `exec_remote_job_output` (3703), `exec_remote_job_list` (3762) | `live_remote_background_job_runs_remotely_with_output_and_exit_code`, `live_remote_job_kill_and_cancel_terminate_remote_process_group` |
| lsp.rs:545 | (a) | `Command::new(&config.program)` trong `LspClient::spawn` | KHÔNG có nhánh remote. `lsp` đăng ký `remote_safe: false` (ac-tools/src/lib.rs, ngay trước `open_document`), nên bị ẩn và bị chặn trên workspace remote | `remote_caps_expose_document_tools_but_not_lsp`; cổng chặn ở `p1_05_remote_tool_gate_tests.rs` |
| lsp.rs:811 | (a) | `tokio::fs::read_to_string` trong `run_lsp_operation` | như dòng 545 | như dòng 545 |
| repo_map.rs:198 | (a) | `WalkBuilder::new(workspace_root)` trong `build_repo_map` | `build_repo_map_from_sources` (repo_map.rs:244), nguồn lấy bởi `remote_repo_map_sources` (tools_dispatch.rs:4372) | `live_remote_repo_map_reads_remote_tree_not_local_disk`; `repo_map_from_sources_matches_local_walk` (không cần sshd) |
| repo_map.rs:227 | (a) | `std::fs::read_to_string(path)` | như dòng 198 | như dòng 198 |
| search.rs:33 | (a) | `WalkBuilder` trong `list_workspace_tree` | `exec_list_dir_remote` (tools_dispatch.rs:4458) | `live_remote_grep_glob_list_dir_and_git_run_on_remote_tree_not_local_disk` |
| search.rs:81 | (a) | `WalkBuilder` trong `glob_files` | `exec_glob_remote` (tools_dispatch.rs:4528) | như dòng 33 |
| search.rs:142 | (a) | `WalkBuilder` trong `grep_workspace` | `exec_grep_remote` (tools_dispatch.rs:4549) | như dòng 33 |
| spill.rs:70 | (b) | `create_dir_all` + `std::fs::write` log tràn trong `retain_or_spill` | không cần nếu đường dẫn là của app. Thực tế dispatcher đặt `spill_dir` = `<workspace_root>/.androidcode/spill` (tools_dispatch.rs:682-685), xem Điểm đáng ngờ | không có test |

Ghi chú xác minh:

- Số lượng (a)/(b) cộng lại bằng 36. Cách đếm: (b) = checkpoint.rs 169, 181, 197, 204, 248, 334, 359, 395, 425 và spill.rs 70. Còn lại 26 dòng là (a).
- Các nhánh `_fs`/`_remote` đã xác minh tồn tại bằng grep ở checkpoint.rs, git.rs, document.rs, repo_map.rs và tools_dispatch.rs. Tên hàm ở cột nhánh remote đều lấy từ kết quả grep trong lượt này.
- Thiết kế §0.3 nói `checkpoint.rs` có "19 chỗ `std::fs`", còn tôi đếm 16 dòng allow. Hai con số đo hai thứ khác nhau (lời gọi và dòng allow, vì một allow có thể che nhiều lời gọi). Tôi không quy kết là sai.

## (c) Danh sach DAY DU tool remote_safe

Nguon dang ky: `.agent/evidence/AUDIT/tool-remote-safe-list.log` (sinh tu `ToolDefinition` trong `rust/crates/ac-tools/src/lib.rs` va `connectors.rs`). Tong **135** tool (58 builtin lib.rs + 77 connector): **134 true**, **1 false** (`lsp`).

Cot test: **chay truc tiep** = file live test co loi goi `run(&mut disp, ..., "<tool>", ...)` hoac `execute_tool(.., "<tool>", ..)` voi ten tool (phat hien bang regex tren file, do chi tiet theo FILE, khong theo ham). **chi nhac ten** = ten tool xuat hien trong ham live test nhung khong khop mau goi tren. Live test can sshd that qua `ANDROIDCODE_TEST_SSH`.

| # | tool | dang ky | remote_safe | test live chay truc tiep tren SftpFs | chi nhac ten trong test | grep chung minh / ghi chu |
|---|---|---|---|---|---|---|
| 1 | `read_file` | lib.rs:126 | true | bug_3_remote_read_write_tool_tests.rs::live_remote_workspace_read_file_and_write_file_go_through_sftp_not_local_disk; p2_03_remote_cd_tests.rs::live_remote_cd_validates_on_host_and_scopes_relative_paths; p2_03_remote_worktree_tests.rs::live_remote_worktree_enter_exit_run_on_host | p2_03_remote_edit_tests.rs::live_remote_apply_patch_and_multi_edit_write_remote_tree | nhanh remote exec_read_file_remote (tools_dispatch.rs:3495-3527) hits=0; nhanh local chi sau gate L3466; L3486 canonical.exists() nam trong nhanh local |
| 2 | `write_file` | lib.rs:140 | true | bug_3_remote_read_write_tool_tests.rs::live_remote_workspace_read_file_and_write_file_go_through_sftp_not_local_disk; p2_03_remote_checkpoint_tests.rs::live_remote_checkpoint_snapshot_diff_rollback_and_revert_use_remote_tree | - | exec_write_file_remote (3531-3584) hits=0; L5442 std::fs::read_to_string nam sau gate remote L5430 |
| 3 | `apply_patch` | lib.rs:156 | true | p2_03_remote_edit_tests.rs::live_remote_apply_patch_and_multi_edit_write_remote_tree | p2_03_remote_edit_tests.rs::remote_caps_expose_edit_tools | exec_apply_patch_remote (7621-7680) + execute_unified_patch_remote (7749-8021) hits=0; gate L5468 |
| 4 | `multi_edit` | lib.rs:182 | true | p2_03_remote_edit_tests.rs::live_remote_apply_patch_and_multi_edit_write_remote_tree | p2_03_remote_edit_tests.rs::remote_caps_expose_edit_tools | exec_multi_edit_remote (7683-7745) hits=0; gate L5535 |
| 5 | `list_dir` | lib.rs:195 | true | p2_03_remote_search_git_tools_tests.rs::live_remote_grep_glob_list_dir_and_git_run_on_remote_tree_not_local_disk | - | exec_list_dir_remote (4458-4509) hits=0 |
| 6 | `repo_map` | lib.rs:209 | true | p2_03_remote_repo_map_tests.rs::live_remote_repo_map_reads_remote_tree_not_local_disk | p2_03_remote_repo_map_tests.rs::remote_caps_expose_repo_map | remote_repo_map_sources (4372-4399) + build_repo_map_from_sources (repo_map.rs:244-378) hits=0 |
| 7 | `glob` | lib.rs:223 | true | p2_03_remote_search_git_tools_tests.rs::live_remote_grep_glob_list_dir_and_git_run_on_remote_tree_not_local_disk | - | exec_glob_remote (4528-4546) + remote_file_list (4512-4525) hits=0 |
| 8 | `grep` | lib.rs:238 | true | p2_03_remote_search_git_tools_tests.rs::live_remote_grep_glob_list_dir_and_git_run_on_remote_tree_not_local_disk | - | exec_grep_remote (4549-4578) hits=0 |
| 9 | `shell_exec` | lib.rs:254 | true | p2_03_remote_cd_tests.rs::live_remote_cd_validates_on_host_and_scopes_relative_paths; p2_03_remote_jobs_tests.rs::live_remote_background_job_runs_remotely_with_output_and_exit_code; p2_03_remote_jobs_tests.rs::live_remote_job_kill_and_cancel_terminate_remote_process_group; p2_03_remote_worktree_tests.rs::live_remote_worktree_enter_exit_run_on_host; bug_4_remote_shell_exec_tests.rs::live_remote_shell_exec_uses_posix_shell_on_remote_host; bug_4_remote_shell_exec_tests.rs::live_remote_shell_exec_resolves_workdir_on_remote_tree; bug_4_remote_shell_exec_tests.rs::live_remote_shell_exec_background_never_runs_locally | - | remote_exec_script (894-912) hits=0; gate L5620 (remote_ws); xem Diem dang ngo ve nhanh nen/local job |
| 10 | `git_status` | lib.rs:261 | true | p2_03_remote_search_git_tools_tests.rs::live_remote_grep_glob_list_dir_and_git_run_on_remote_tree_not_local_disk | - | exec_git_status_remote (4581-4595) hits=0 |
| 11 | `git_diff` | lib.rs:274 | true | p2_03_remote_search_git_tools_tests.rs::live_remote_grep_glob_list_dir_and_git_run_on_remote_tree_not_local_disk | - | exec_git_diff_remote (4599-4625) hits=0 |
| 12 | `preview` | lib.rs:287 | true | - | - | exec_preview (4772-4839) hits=0, dung self.backend + workspace_root |
| 13 | `get_preview_errors` | lib.rs:300 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 14 | `runtime_status` | lib.rs:312 | true | - | - | exec_runtime_status (4879-4919) hits=0, dung self.backend |
| 15 | `preview_console_logs` | lib.rs:324 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 16 | `preview_screenshot` | lib.rs:336 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 17 | `todowrite` | lib.rs:366 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 18 | `todoread` | lib.rs:373 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 19 | `ask_user` | lib.rs:410 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 20 | `memory_query` | lib.rs:424 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 21 | `memory_save` | lib.rs:439 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 22 | `memory_forget` | lib.rs:452 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 23 | `list_mcp_resources` | lib.rs:465 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 24 | `read_mcp_resource` | lib.rs:479 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 25 | `use_skill` | lib.rs:492 | true | - | - | CHUA XAC MINH: nhanh 6307 goi skills.rs (std::fs::read_to_string, canonicalize L384-393); nguon thu muc skill chua doc |
| 26 | `delegate_subagent` | lib.rs:508 | true | - | - | CHUA XAC MINH: subagents.rs discover_subagent_profiles co std::fs::read_dir L446, read_to_string L487 |
| 27 | `web_fetch` | lib.rs:524 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 28 | `web_search` | lib.rs:539 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 29 | `job_output` | lib.rs:555 | true | p2_03_remote_jobs_tests.rs::live_remote_background_job_runs_remotely_with_output_and_exit_code; p2_03_remote_jobs_tests.rs::live_remote_job_kill_and_cancel_terminate_remote_process_group | - | exec_remote_job_output (3703-3760) hits=0; gate L3794 |
| 30 | `job_list` | lib.rs:562 | true | p2_03_remote_jobs_tests.rs::live_remote_background_job_runs_remotely_with_output_and_exit_code | - | exec_remote_job_list (3762-3791) hits=0; gate L3847 |
| 31 | `job_kill` | lib.rs:575 | true | p2_03_remote_jobs_tests.rs::live_remote_job_kill_and_cancel_terminate_remote_process_group | - | remote_job_kill (968-1003) hits=0; gate L6345 |
| 32 | `cd` | lib.rs:589 | true | p2_03_remote_cd_tests.rs::live_remote_cd_validates_on_host_and_scopes_relative_paths | p2_03_remote_cd_tests.rs::remote_caps_expose_cd | exec_cd_remote (7572-7597) hits=0 |
| 33 | `cancel` | lib.rs:603 | true | p2_03_remote_jobs_tests.rs::live_remote_job_kill_and_cancel_terminate_remote_process_group | - | kill_all_remote_jobs/remote_job_kill hits=0; gate L6409 |
| 34 | `enter_plan_mode` | lib.rs:615 | true | - | - | NGHI VAN: L6453 std::fs::create_dir_all(workspace_root/.androidcode/plans) khong co gate remote |
| 35 | `exit_plan_mode` | lib.rs:630 | true | - | - | NGHI VAN: L6554 std::fs::read_to_string(canonical) va L6547 self.backend.write_file khong co gate remote |
| 36 | `tool_search` | lib.rs:644 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 37 | `present` | lib.rs:669 | true | - | - | NGHI VAN: L6611 canonical.exists() (stat cuc bo sau resolve_path_from_cwd) |
| 38 | `read_image` | lib.rs:684 | true | p2_03_remote_document_tests.rs::live_remote_document_and_image_tools_read_remote_tree | p2_03_remote_document_tests.rs::remote_caps_expose_document_tools_but_not_lsp | exec_read_image (3996-4075) hits=0 |
| 39 | `session_search` | lib.rs:698 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 40 | `session_read` | lib.rs:713 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 41 | `revert_stage` | lib.rs:727 | true | p2_03_remote_checkpoint_tests.rs::live_remote_checkpoint_snapshot_diff_rollback_and_revert_use_remote_tree | p2_03_remote_checkpoint_tests.rs::remote_caps_expose_revert_tools | rollback_fs/create_snapshot_fs: 2 hit std::fs::read blob (checkpoint.rs:335, 360) la kho blob noi bo nhom (b) |
| 42 | `revert_redo` | lib.rs:735 | true | p2_03_remote_checkpoint_tests.rs::live_remote_checkpoint_snapshot_diff_rollback_and_revert_use_remote_tree | p2_03_remote_checkpoint_tests.rs::remote_caps_expose_revert_tools | nhu revert_stage |
| 43 | `lsp` | lib.rs:753 | false | - | p2_03_remote_document_tests.rs::remote_caps_expose_document_tools_but_not_lsp | remote_safe=false, bi an va bi chan tren remote |
| 44 | `open_document` | lib.rs:768 | true | p2_03_remote_document_tests.rs::live_remote_document_and_image_tools_read_remote_tree | p2_03_remote_document_tests.rs::remote_caps_expose_document_tools_but_not_lsp | open_document_bytes (document.rs:388-465) hits=0; gate L6741 |
| 45 | `search_document` | lib.rs:784 | true | p2_03_remote_document_tests.rs::live_remote_document_and_image_tools_read_remote_tree | p2_03_remote_document_tests.rs::remote_caps_expose_document_tools_but_not_lsp | search_document_bytes (document.rs:487-542) hits=0; gate L6782 |
| 46 | `propose_change` | lib.rs:801 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 47 | `work_brief` | lib.rs:823 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 48 | `work_report` | lib.rs:844 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 49 | `team_task_create` | lib.rs:860 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 50 | `team_task_list` | lib.rs:872 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 51 | `team_task_update` | lib.rs:893 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 52 | `timeline_tasks` | lib.rs:908 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 53 | `cron_create` | lib.rs:924 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 54 | `cron_list` | lib.rs:931 | true | - | - | exec_cron_list (7131-7139) hits=0 (muc quet tu dong nhiem do vung arm cuoi, da loai) |
| 55 | `cron_delete` | lib.rs:944 | true | - | - | quet arm+helper: 0 hit (tool-arm-local-touch.log) |
| 56 | `enter_worktree` | lib.rs:960 | true | p2_03_remote_worktree_tests.rs::live_remote_worktree_enter_exit_run_on_host | p2_03_remote_worktree_tests.rs::remote_caps_expose_worktree_tools | git_worktree_create_remote (git.rs:760-786) + remote_apply_worktree_include (791-855) hits=0; gate L7171 |
| 57 | `exit_worktree` | lib.rs:974 | true | p2_03_remote_worktree_tests.rs::live_remote_worktree_enter_exit_run_on_host | p2_03_remote_worktree_tests.rs::remote_caps_expose_worktree_tools | git_worktree_remove_remote (git.rs:860-886) hits=0; gate L7275 |
| 58 | `ralph` | lib.rs:992 | true | - | - | exec_ralph (7388-7564) hits=0, dung self.backend |
| 59 | `android.calendar.list_events` | connectors.rs:2062 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 60 | `android.calendar.create_event` | connectors.rs:2079 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 61 | `android.contacts.search` | connectors.rs:2096 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 62 | `android.alarm.set_alarm` | connectors.rs:2114 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 63 | `android.alarm.set_timer` | connectors.rs:2128 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 64 | `android.location.get_current` | connectors.rs:2139 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 65 | `android.intent.open_map` | connectors.rs:2156 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 66 | `android.intent.share_text` | connectors.rs:2172 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 67 | `android.intent.compose_sms` | connectors.rs:2186 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 68 | `android.notifications.list_recent` | connectors.rs:2202 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 69 | `android.notifications.reply` | connectors.rs:2216 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 70 | `android.media.status` | connectors.rs:2226 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 71 | `android.media.control` | connectors.rs:2239 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 72 | `android.ui.snapshot` | connectors.rs:2249 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 73 | `android.ui.click` | connectors.rs:2261 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 74 | `android.ui.type` | connectors.rs:2275 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 75 | `android.ui.scroll` | connectors.rs:2289 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 76 | `android.ui.back` | connectors.rs:2296 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 77 | `microsoft.outlook.list_messages` | connectors.rs:2314 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 78 | `microsoft.outlook.read_message` | connectors.rs:2325 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 79 | `microsoft.outlook.send_mail` | connectors.rs:2340 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 80 | `microsoft.outlook.list_events` | connectors.rs:2350 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 81 | `microsoft.outlook.create_event` | connectors.rs:2367 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 82 | `microsoft.onedrive.search_files` | connectors.rs:2384 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 83 | `microsoft.onedrive.list_files` | connectors.rs:2394 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 84 | `microsoft.todo.list_tasks` | connectors.rs:2407 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 85 | `microsoft.todo.create_task` | connectors.rs:2421 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 86 | `microsoft.onenote.list_pages` | connectors.rs:2434 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 87 | `microsoft.teams.list_chats` | connectors.rs:2447 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 88 | `android.maps.search` | connectors.rs:2464 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 89 | `android.maps.directions` | connectors.rs:2478 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 90 | `android.youtube.search` | connectors.rs:2492 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 91 | `android.youtube.open` | connectors.rs:2503 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 92 | `android.phone.dial` | connectors.rs:2518 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 93 | `android.phone.sms` | connectors.rs:2534 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 94 | `android.clipboard.read` | connectors.rs:2544 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 95 | `android.clipboard.write` | connectors.rs:2558 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 96 | `android.clipboard.share` | connectors.rs:2572 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 97 | `android.device.status` | connectors.rs:2582 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 98 | `android.whatsapp.list_messages` | connectors.rs:2597 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 99 | `android.whatsapp.open_chat` | connectors.rs:2611 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 100 | `android.whatsapp.reply` | connectors.rs:2626 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 101 | `android.messenger.list_messages` | connectors.rs:2640 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 102 | `android.messenger.reply` | connectors.rs:2655 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 103 | `android.zalo.list_messages` | connectors.rs:2670 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 104 | `android.zalo.reply` | connectors.rs:2684 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 105 | `android.zalo.open_chat` | connectors.rs:2696 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 106 | `android.tiktok.open` | connectors.rs:2711 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 107 | `android.spotify.search` | connectors.rs:2726 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 108 | `android.spotify.control` | connectors.rs:2739 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 109 | `google.gmail.list_messages` | connectors.rs:2756 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 110 | `google.drive.list_files` | connectors.rs:2772 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 111 | `google.calendar.list_events` | connectors.rs:2784 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 112 | `google.tasks.list_tasks` | connectors.rs:2793 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 113 | `google.docs.get_document` | connectors.rs:2806 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 114 | `google.docs.create_document` | connectors.rs:2817 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 115 | `google.sheets.read_range` | connectors.rs:2833 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 116 | `google.sheets.append_row` | connectors.rs:2848 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 117 | `google.slides.get_presentation` | connectors.rs:2861 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 118 | `google.youtube.search` | connectors.rs:2877 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 119 | `google.analytics.run_report` | connectors.rs:2895 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 120 | `google.search_console.list_sites` | connectors.rs:2904 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 121 | `google.search_console.query` | connectors.rs:2917 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 122 | `social.telegram.get_me` | connectors.rs:2928 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 123 | `social.telegram.get_updates` | connectors.rs:2938 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 124 | `social.telegram.send_message` | connectors.rs:2954 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 125 | `social.discord.list_guilds` | connectors.rs:2963 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 126 | `social.discord.read_messages` | connectors.rs:2977 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 127 | `social.discord.send_message` | connectors.rs:2992 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 128 | `social.x.search_recent` | connectors.rs:3008 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 129 | `social.x.post_tweet` | connectors.rs:3020 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 130 | `social.facebook.list_posts` | connectors.rs:3032 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 131 | `social.facebook.publish_post` | connectors.rs:3047 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 132 | `social.instagram.list_media` | connectors.rs:3059 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 133 | `social.threads.list_posts` | connectors.rs:3068 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 134 | `social.reddit.search` | connectors.rs:3085 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |
| 135 | `social.linkedin.get_profile` | connectors.rs:3094 | true | - | - | connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new) |

### THIEU CHUNG MINH (tool remote_safe=true khong co test live chay truc tiep tren SftpFs)

Khong sua code. Trong 134 tool true, **111** thieu: 34 builtin va 77 connector.

Builtin (34): `preview`, `get_preview_errors`, `runtime_status`, `preview_console_logs`, `preview_screenshot`, `todowrite`, `todoread`, `ask_user`, `memory_query`, `memory_save`, `memory_forget`, `list_mcp_resources`, `read_mcp_resource`, `use_skill`, `delegate_subagent`, `web_fetch`, `web_search`, `enter_plan_mode`, `exit_plan_mode`, `tool_search`, `present`, `session_search`, `session_read`, `propose_change`, `work_brief`, `work_report`, `team_task_create`, `team_task_list`, `team_task_update`, `timeline_tasks`, `cron_create`, `cron_list`, `cron_delete`, `ralph`

Connector (77): `android.calendar.list_events`, `android.calendar.create_event`, `android.contacts.search`, `android.alarm.set_alarm`, `android.alarm.set_timer`, `android.location.get_current`, `android.intent.open_map`, `android.intent.share_text`, `android.intent.compose_sms`, `android.notifications.list_recent`, `android.notifications.reply`, `android.media.status`, `android.media.control`, `android.ui.snapshot`, `android.ui.click`, `android.ui.type`, `android.ui.scroll`, `android.ui.back`, `microsoft.outlook.list_messages`, `microsoft.outlook.read_message`, `microsoft.outlook.send_mail`, `microsoft.outlook.list_events`, `microsoft.outlook.create_event`, `microsoft.onedrive.search_files`, `microsoft.onedrive.list_files`, `microsoft.todo.list_tasks`, `microsoft.todo.create_task`, `microsoft.onenote.list_pages`, `microsoft.teams.list_chats`, `android.maps.search`, `android.maps.directions`, `android.youtube.search`, `android.youtube.open`, `android.phone.dial`, `android.phone.sms`, `android.clipboard.read`, `android.clipboard.write`, `android.clipboard.share`, `android.device.status`, `android.whatsapp.list_messages`, `android.whatsapp.open_chat`, `android.whatsapp.reply`, `android.messenger.list_messages`, `android.messenger.reply`, `android.zalo.list_messages`, `android.zalo.reply`, `android.zalo.open_chat`, `android.tiktok.open`, `android.spotify.search`, `android.spotify.control`, `google.gmail.list_messages`, `google.drive.list_files`, `google.calendar.list_events`, `google.tasks.list_tasks`, `google.docs.get_document`, `google.docs.create_document`, `google.sheets.read_range`, `google.sheets.append_row`, `google.slides.get_presentation`, `google.youtube.search`, `google.analytics.run_report`, `google.search_console.list_sites`, `google.search_console.query`, `social.telegram.get_me`, `social.telegram.get_updates`, `social.telegram.send_message`, `social.discord.list_guilds`, `social.discord.read_messages`, `social.discord.send_message`, `social.x.search_recent`, `social.x.post_tweet`, `social.facebook.list_posts`, `social.facebook.publish_post`, `social.instagram.list_media`, `social.threads.list_posts`, `social.reddit.search`, `social.linkedin.get_profile`

### (c) Ghi chú phương pháp và phát hiện (đọc cùng bảng trên)

- **Cách grep chứng minh.** `.agent/evidence/AUDIT/tool-arm-local-touch.log` (sinh bởi `.agent/evidence/AUDIT/scripts/armscan.py`) quét từng nhánh `match` của tool trong `tools_dispatch.rs` và mọi hàm `self.exec_*` mà nhánh đó gọi, tìm `std::fs::`, `tokio::fs::`, `WalkBuilder::new`, `Command::new`, `.canonicalize(`, `.exists()`. Log thứ hai `remote-fn-body-grep.log` đếm hit trong thân từng hàm nhánh remote (cột "hits=0" trong bảng lấy từ đây). Đây là quét theo văn bản, không phải phân tích dòng dữ liệu: nó không bắt được chạm gián tiếp qua hàm dùng chung (ví dụ `resolve_path_from_cwd`, `self.backend.*`).
- **Tool `true` có chạm cục bộ chưa được cổng remote bảo vệ trong thân nhánh** (kết quả quét, chưa kết luận lỗi):
  - `enter_plan_mode`: `tools_dispatch.rs:6453` `std::fs::create_dir_all(workspace_root/.androidcode/plans)`, không có `uses_remote_workspace_fs`.
  - `exit_plan_mode`: `tools_dispatch.rs:6554` `std::fs::read_to_string(&canonical)` và `6547` `self.backend.write_file(...)`, không có cổng.
  - `present`: `tools_dispatch.rs:6611` `canonical.exists()` sau `resolve_path_from_cwd`.
  - `use_skill` (nhánh 6307) gọi `load_skill_content_with_extra_dirs(&self.workspace_root, ...)`; `skills.rs:384,393` dùng `std::fs::canonicalize/read_to_string`. `delegate_subagent` đi qua `subagents.rs:446,487` (`read_dir`, `read_to_string`). Chưa đọc nguồn thư mục skill/subagent để biết chúng đọc thư mục của app hay của workspace: **UNVERIFIED**.
  - `read_file`: `tools_dispatch.rs:3486` `canonical.exists()` nằm trong nhánh local, sau cổng ở dòng 3466 (an toàn). `write_file`: `5442` nằm sau cổng 5430 (an toàn).
- **`revert_stage` / `revert_redo`**: nhánh remote đi qua `rollback_fs` / `restore_file_fs`. Hai hàm này còn đúng 2 `std::fs::read` (checkpoint.rs:335 và 360) đọc blob từ kho checkpoint nội bộ (nhóm (b), xem bảng mục (b)).
- **Connector (77 tool)**: `connectors.rs` có 0 dòng khớp `std::fs::|tokio::fs::|WalkBuilder::new|Command::new` (grep thật). Chúng là tool của thiết bị/dịch vụ ngoài, không chạm file workspace trong ac-tools. Không có test nào chạy chúng trên `SftpFs`, nên theo luật đề bài chúng nằm trong danh sách THIẾU CHỨNG MINH. Lưu ý cách phân loại này có thể quá nghiêm với connector.
- **`lsp`** là tool duy nhất `remote_safe=false` (`ac-tools/src/lib.rs:753`).
- **Kết quả chạy lại các live test (audit, sshd `ac-audit-sshd`, cổng 22233)**: `rerun-p2_03_remote_*` và `rerun-bug_3/bug_4` đều `test result: ok` (cd 2, checkpoint 3, document 2, edit 2, jobs 2, repo_map 3, search_git 2, worktree 2, bug_3 1, bug_4 3), `rerun-p1_05_remote_safe_tests` 4 passed, `rerun-p1_05_remote_tool_gate_tests` 1 passed. Mã thoát nằm trong `rerun-ac-agent-tools-exit-codes.log` và `rerun-exit-codes.log`.
- Cột "chi nhac ten" liệt kê test có tên tool trong danh sách bản đồ nhưng mẫu regex không thấy lời gọi `run(...)`/`execute_tool(...)` trực tiếp cho tool đó. Test `remote_caps_expose_*` (không cần sshd) chỉ kiểm cờ/khả năng, không chạy tool.

## (d) P2-02, P2-04, P3-04: từng gạch DoD và log

Nguồn gạch DoD: `.agent/tasks.yaml` (P2-02 dòng 950, P2-04 dòng 1139, P3-04 dòng 1409). Mỗi task chỉ có **một** gạch `dod`. Tôi tách gạch đó thành các mệnh đề con để dẫn log. "Log riêng exit 0" = log + mã thoát 0 của đúng lệnh test chạy mệnh đề đó. Sshd audit: container `ac-audit-sshd` (cổng 22233, khóa tạm trong `.agent/tmp/`, không commit). Mã thoát audit nằm trong `.agent/evidence/AUDIT/rerun-exit-codes.log` (một file chung, không có file `.exit` riêng cho từng lệnh).

### P2-02 — "SftpFs + search_text/git_exec phía host + watch"

Gạch DoD: `SftpFs` implement đủ `WorkspaceFs`: read, write_atomic, list (skip node_modules/.git/target/.venv/dist), stat, remove, rename, watch, search_text (rg/grep trên host), git_exec (git trên host).

| Mệnh đề | Test thật | Assertion tôi đã xác minh bằng grep | Log gốc (kết quả) | Log audit chạy lại (exit) |
|---|---|---|---|---|
| read, write_atomic, stat, remove, rename | `live_sftp_fs_read_write_list_stat_remove_rename_and_path_guards` (`ac-backend/tests/p2_02_sftp_fs_tests.rs:95`) | `write_atomic` L106,113; `stat` L119,123; `rename` L212,223; `remove` L229,230 | `P2-02/live-run1-busybox-grep-no-git.log`: 2 passed; `P2-02/live-run2-ripgrep-git.log`: 2 passed. Không có file `.exit` đi kèm | `AUDIT/rerun-p2_02_sftp_fs_tests.log`: 2 passed, `exit=0` |
| list skip node_modules/.git/target/.venv/dist | cùng test | seed `node_modules/x.js`, `target/t.o`, `.venv/v.py`, `dist/d.js` (L135-142); `for skip in [node_modules, .git, target, .venv, dist]` (L161); `list(.., 8)` L152, `list(.., 1)` L176 | như trên | như trên |
| search_text (rg/grep trên host), git_exec, watch | `live_sftp_fs_search_text_git_exec_and_watch_on_host` (`p2_02_sftp_fs_tests.rs:279`) | `search_text` seed + `node_modules/n.js` bị bỏ qua (L289-295), thư mục có dấu cách (L298). `git_exec`: chạy `git init -q` rồi `git status --porcelain`, `exit_code == 0` và `stdout` chứa `lib/`; đối số chứa `; touch /tmp/ac_pwned_git` không được thực thi (kiểm `test -e` trả 1); host không có git thì kết quả phải là `FsError::Git` chứa "not installed", không có fallback cục bộ. `watch`: ghi `w/new.txt` phải ra `FsWatchEvent::Modified`, xóa phải ra `FsWatchEvent::Removed`, mỗi bước chờ tối đa 15 giây (polling qua SFTP). Với `search_text` còn có assert chống chèn lệnh `/tmp/ac_pwned_search` | `live-run1` (busybox grep, không có git) và `live-run2` (ripgrep + git) đều 2 passed, tức hai môi trường host khác nhau | `AUDIT/rerun-p2_02_sftp_fs_tests.log` exit=0 |
| Đóng gói lệnh host (escape, parse) | 3 unit test: `ssh::sftp_remote_cmd::tests::git_command_escapes_args_and_reports_missing_git`, `search_command_escapes_pattern_root_and_subpath`, `search_output_parsing_handles_colons_and_non_match_lines` | tên test từ log | `P2-02/unit-sftp-remote-cmd.log` | `AUDIT/rerun-p2_02_unit_sftp_remote_cmd.log`: 3 passed, `exit=0` |
| Không dùng `std::fs`/process cục bộ trong SftpFs (I-5) | `grep-i5-sftp.log` | grep không khớp | `P2-02/grep-i5-sftp.log` | `AUDIT/grep-i5-sftp-rerun.log`: `grep_i5_sftp exit=1` (1 = không khớp = đạt) |
| Trạng thái red trước khi cài | `P2-02/red-test.log` | lỗi `E0432 unresolved import ac_backend::SftpFs` (xác nhận test có ý nghĩa) | không có file `.exit` cho red | không chạy lại (cần checkout cũ) |

Log nằm trong danh sách evidence của P2-02 nhưng **mã thoát khác 0**: `P2-02/gfull-cargo-clippy-workspace.exit` = 101, `gfull-cargo-clippy-workspace-lib.exit` = 101, `gfull-cargo-clippy-workspace-keepgoing.exit` = 101, `gfull-cargo-clippy-ac-backend-all-targets.exit` = 101, `gfull-cargo-test-workspace.exit` = `exit=101`. Chỉ `gfull-cargo-clippy-ac-backend-lib.exit` = 0. Xem Điểm đáng ngờ.

### P2-04 — "PortForwarder + RemotePortDetector"

Gạch DoD: RemotePortDetector (parse output + ss/lsof 3s) + PortForwarder (direct-tcpip 127.0.0.1) hỗ trợ WebSocket/HMR.

| Mệnh đề | Test thật (`ac-backend/tests/p2_04_port_forward_tests.rs`) | Assertion tôi đã xác minh | Log gốc | Log audit chạy lại |
|---|---|---|---|---|
| parse output ss / netstat / lsof | `parses_ss_output_loopback_and_wildcard_only` (L47), `parses_busybox_netstat_output` (L58), `parses_lsof_output` (L67), `parses_dev_server_urls_from_ansi_output` (L74) | `assert_eq!(parse_listen_ports(..), set(..))` | `P2-04/green.log`: 6 passed, `green.exit` = 0 | `AUDIT/rerun-p2_04_port_forward_tests.log`: 6 passed, `exit=0` |
| chuỗi lệnh `ss`, rồi `netstat`, rồi `lsof` | không có test chạy chuỗi này trên host riêng lẻ ngoài live test | nguồn: `ssh/port_detect.rs:20` `ss -ltn ... \|\| netstat -ltn ... \|\| lsof -nP -iTCP -sTCP:LISTEN` | như trên | như trên |
| chu kỳ 3 giây | `delta_reports_opened_and_closed` | `assert_eq!(DETECT_INTERVAL, Duration::from_secs(3))` (L83); hằng `DETECT_INTERVAL = 3s` ở `port_detect.rs:17`. **Live test dùng `.with_interval(500ms)` (L88), nên chu kỳ 3s không được chạy thật trên sshd, chỉ được khẳng định là hằng số** | như trên | như trên |
| PortForwarder dùng direct-tcpip tới 127.0.0.1 | `live_forward_websocket_hmr_and_detect_remote_ports` (L135) | assertion forward: `remote_port`, `local_port != 0`, forward lại cùng cổng trả cùng local port, kết nối cổng chết đóng, `unforward` (L100-125); nguồn `port_forward.rs:19,53` `REMOTE_LOOPBACK = "127.0.0.1"`, `open_direct_tcpip` | `green.log` (live test ok) | `rerun-p2_04_port_forward_tests.log` ok |
| WebSocket/HMR | cùng live test + `tests/p2_04_support/ws.rs` | live test gọi `ws_roundtrip(info.local_port)` ở L104, L105 và L116 (sau khi forward lại). `ws_roundtrip` (ws.rs:65) gửi HTTP Upgrade tới cổng đã forward, `assert!(head.starts_with("HTTP/1.1 101"))` (ws.rs:93), nhận frame "HMR" do server đẩy, rồi gửi `ping-hmr!` và kiểm echo (ws.rs:99). Server trên host là script shell giả lập WebSocket (ws.rs:18-25: trả 101 với `Sec-WebSocket-Accept` mẫu RFC 6455, đẩy một text frame, echo mọi byte). **Đây là server giả lập byte-level, không phải Vite/HMR thật** | `REPORT.md` khẳng định frame đi nguyên vẹn qua byte stream | như trên |

Log trong danh sách evidence P2-04 với mã thoát khác 0: `P2-04/gfast-clippy.exit` = 101 (clippy `--all-targets` cả crate). Lệnh thu hẹp `clippy-p2_04-scope.exit` = 0. `MERGE-1/gfull-cargo-clippy-workspace-keepgoing.exit` = `clippy_workspace=101`, `MERGE-1/gfull-webui-test.exit` = `webui_test=1`. (`MERGE-1/gfull-cargo-fmt-check.exit` = `cargo_fmt_check=1` không nằm trong danh sách evidence của task.) `P2-04/red.exit` = 101 (đúng kỳ vọng cho bước red).

### P3-04 — "Local-first + Sync (hash theo lô, loại trừ, xung đột .conflict-<ts>)"

Gạch DoD: đồng bộ diff theo SHA-256, loại trừ node_modules/target/.venv/dist/.git/objects, xung đột giữ bản host + lưu `.conflict-<ts>`.

| Mệnh đề | Test thật (`ac-backend/tests/`) | Assertion tôi đã xác minh | Log gốc | Log audit chạy lại |
|---|---|---|---|---|
| diff theo SHA-256 (hash host theo lô) | `live_local_first_pushes_sha256_diff_and_skips_excluded_dirs` (`p3_04_sync_tests.rs:99`) | lần 1 `pushed == [a.txt, old.txt, src/b.rs]`; lần 2 không đẩy gì, `unchanged == 3`, `host_hasher == "sha256sum"`, `host_hash_batches >= 1` (L125-146); lần 3 `pushed/pulled/deleted_host` đúng (L154-159) | `P3-04/green.log`: 2 passed + 3 passed; `P3-04/green.exit` = 0 | `AUDIT/rerun-p3_04_sync_tests.log`: 2 passed, `exit=0` |
| parse `sha256sum` | `sha256sum_output_parser_handles_text_binary_and_escaped_names` (unit) | tên test | như trên | `AUDIT/rerun-p3_04_sync_unit_tests.log`: 3 passed, `exit=0` |
| loại trừ node_modules, target, .venv, dist | cùng live test | seed `node_modules/x/index.js`, `pkg/node_modules/y.js`, `target/debug/t.o`, `.venv/bin/py`, `dist/app.js` (L111-115) và vòng kiểm host không có `node_modules, pkg/node_modules, target, .venv, dist` (L128-137, mỗi mục `code == 0` "must not reach the host") | như trên | như trên |
| loại trừ `.git/objects` | live test seed `.git/objects/ab/cdef` (L116); vòng kiểm host (L127-137) gồm `node_modules, pkg/node_modules, target, .venv, dist, .git, .androidcode`, mỗi mục `test ! -e` phải trả 0. Lưu ý: test khẳng định cả thư mục `.git` không có trên host (mạnh hơn `.git/objects`, nhưng không tách riêng `.git/objects` khỏi phần còn lại của `.git`). Unit `exclusions_cover_heavy_dirs_git_objects_manifest_and_conflict_copies` (L81-98) kiểm `is_excluded` cho `.git/objects/ab/cdef` | như trên | như trên | như trên |
| xung đột giữ bản host, lưu `.conflict-<ts>` | `live_conflict_keeps_host_and_saves_local_conflict_copy` (`p3_04_sync_tests.rs:166`) | `assert!(.., "conflict must never overwrite the host")` (L186), `r.conflicts.len() == 1` (L190); unit `plan_classifies_three_way_changes_with_host_precedence`; tên bản sao `<path>.conflict-<unix_ms>` (unit L90: `src/a.rs.conflict-1734400000000`) | như trên | `rerun-p3_04_sync_tests.log` ok |

Log trong evidence P3-04 với mã thoát khác 0: `P3-04/gfast-clippy.exit` = 101, `P3-04/baseline-clippy-551280d8.exit` = 101 (baseline đã đỏ trước task), `P3-04/red.exit` = 101 (đúng kỳ vọng), `P3-04/stub-grep.exit` = 1 (1 = không khớp). `MERGE-1/gfull-cargo-clippy-workspace-keepgoing` = 101, `gfull-webui-test` = 1.

**Kết luận (d).** Cả ba task đều có log test riêng exit 0 cho phần chức năng (`green.exit`/audit rerun). Không mục nào phải ghi THIẾU LOG. Ngoại lệ về độ mịn: P2-02 không có `.exit` riêng cho live-run; mã thoát nằm trong `rerun-exit-codes.log`. Không còn mục UNVERIFIED mức assertion trong phần (d) sau khi đọc thêm các dòng trên. Hạn chế còn lại: chu kỳ 3 giây của P2-04 chỉ được khẳng định bằng hằng số (live test đặt 500 ms), và WebSocket/HMR chạy với server giả lập.

## Điểm đáng ngờ (tóm tắt)

Phân loại: **[LỆCH]** số liệu hoặc tài liệu lệch với code. **[HỞ]** có khoảng trống kiểm chứng hoặc thực thi. **[UNVERIFIED]** chưa đọc tới nguồn.

1. **[HỞ] I-5 chỉ được lint trong `ac-tools`.** `clippy.toml` chỉ có ở `rust/crates/ac-tools/clippy.toml`. `ac-agent` không có `clippy.toml`, nên các lệnh `std::fs` trong `tools_dispatch.rs` (27 dòng khớp mẫu, ngoài test) không bị chặn. Trong số đó, các tool đăng ký `remote_safe=true` còn chạm đĩa cục bộ mà nhánh thân không có cổng remote: `enter_plan_mode` (`tools_dispatch.rs:6453`, `create_dir_all` dưới `workspace_root/.androidcode/plans`), `exit_plan_mode` (`6547` `self.backend.write_file`, `6554` `read_to_string`), `present` (`6611` `canonical.exists()`). Chưa có test chạy ba tool này trên `SftpFs`. Chưa kết luận lỗi: `workspace_root` trên workspace remote có thể là thư mục giữ chỗ cục bộ, nhưng tôi chưa kiểm tra giá trị đó. **UNVERIFIED** mức hành vi.
2. **[UNVERIFIED] `use_skill` và `delegate_subagent`** đều `remote_safe=true`, không có test live, và đọc đĩa qua `skills.rs:384,393`, `subagents.rs:446,487`. Chưa đọc xem thư mục skill/subagent thuộc app hay thuộc workspace.
3. **[LỆCH] `spill.rs` được gắn nhóm (b) nhưng đường dẫn lấy từ gốc workspace.** Thiết kế §0.3 nói nhóm (b) phải lấy đường dẫn từ thư mục dữ liệu của app, không suy ra từ gốc workspace. `tools_dispatch.rs:682-685` đặt `spill_dir = workspace_root/.androidcode/spill`. Không có test ràng buộc điều này. Kho checkpoint thì đúng: `ac-daemon/src/lib.rs:165` truyền `paths.files_dir.join("checkpoints")`, nhưng cũng không có test nào khẳng định đường dẫn đó nằm ngoài workspace.
4. **[HỞ] Nhóm (a) chưa chuyển và chưa có nhánh remote:** `formatters.rs` (4 dòng allow) và `lsp.rs` (2 dòng). `lsp` được bảo vệ vì `remote_safe=false`. `formatters` (`build_probe_env_for_workspace`) chỉ được re-export ở `ac-tools/src/lib.rs:52-53` và tôi không tìm thấy nơi gọi production nào. Không có test remote cho `formatters`. Design §0.3 xếp nhóm này là "bắt buộc chuyển". `jobs.rs:203` (Command::new cục bộ) vẫn còn, được che bằng nhánh remote `remote_jobs` ở dispatcher.
5. **[LỆCH] Số dòng allow đo block, không đo lời gọi.** Thiết kế §0.3 đếm 34 `std::fs`/`tokio::fs` + 3 `WalkBuilder` + 3 `Command::new`. Grep hiện tại trong `ac-tools/src` thấy nhiều hơn 36 dòng khớp mẫu (checkpoint.rs 22, git.rs 5, formatters.rs 4, search.rs 3, spill.rs 2, repo_map.rs 2, lsp.rs 2, jobs.rs 2, document.rs 2, lib.rs 1 là chú thích). Một số allow gắn lên block hoặc câu lệnh nhiều dòng nên che nhiều lời gọi: scan tự viết thấy `checkpoint.rs:433-439` và `jobs.rs:209` không có allow trong 4 dòng trên, có vẻ nằm trong phạm vi allow ở `427` và `203`. Tôi **chưa chạy clippy** để xác nhận. Số 36 khớp C10 theo grep nhưng không phải số lời gọi.
6. **[LỆCH] Ghi chú D-013 so với diff.** D-013 viết `apply_patch`/`multi_edit` "chuyển từ danh sách chỉ-cục-bộ" ở `p1_05_remote_safe_tests.rs`. `git show 1be0bfaa^` cho thấy hai tool này không nằm trong `local_only` của file đó, diff chỉ thêm vào danh sách remote-safe. Chỉ file `p1_05_remote_tool_gate_tests.rs` thật sự có `apply_patch`/`multi_edit` trong danh sách ẩn. Ngoài ra `cd` (D-013, lát 6b) không xuất hiện trong `p1_05_remote_safe_tests.rs` (grep `"cd"` = 0 dòng); cờ `remote_safe` của `cd` chỉ được ghim bởi `p2_03_remote_cd_tests::remote_caps_expose_cd`.
7. **[HỞ] Test sửa nhưng không có D-xxx TEST_CHANGED.** Từ `54b18ade^` đến HEAD có đúng 3 file test bị sửa (status M): hai file P1-05 (đã phân tích ở mục (a)) và `ac-backend/tests/kiri_router_e2e_tests.rs` (`26302aea`, BUG-1, "put allow(deprecated) on a let binding"). Diff thật của `26302aea`: thêm một dòng chú thích, đổi `assert_eq!(kiri_backend.kind(), BackendKind::LocalKiri)` thành `let expected_kind = BackendKind::LocalKiri; assert_eq!(kiri_backend.kind(), expected_kind)`. Giá trị so sánh không đổi, chỉ chuyển thuộc tính `allow(deprecated)` sang câu lệnh `let` (BUG-1). Hai test khác cũng bị sửa sau khi thêm: `p2_04_support/mod.rs` (`acff9fbb`, BUG-5, +3/-1 dòng, harness dọn dẹp, diff nội dung chưa đọc: **UNVERIFIED**) và `p2_05_hosts_probe_tests.rs` (`44c24f4d`, đổi một chuỗi literal chứa dòng đầu của khối khóa PEM (không có nội dung khóa) thành `concat!(...)` hai mảnh để qua máy quét I-4, giá trị chuỗi không đổi). Cả ba thay đổi đều không có D-xxx gắn cờ TEST_CHANGED. DECISIONS.md dòng 13 là một quyết định cũ hơn D-007 về hai test cũ của `LocalKiri` (`kiri_router_e2e_tests.rs`, `kiri_and_daemon_bugs_tests.rs`); nằm ngoài phạm vi D-007..D-017 nên không có bảng trước/sau trong mục (a).
8. **[LỆCH] Commit lạc trong `tasks.yaml`.** `tasks.yaml:1173` (P2-04) ghi commit `174acbdf8b0f`; `git cat-file -t 174acbdf8b0f` báo `Not a valid object name`. Tiền tố `174acbdf` thì phân giải được thành `174acbdf6f7cf5dddd2c40f45e2741658c7f03fa`. Có thể chỉ gõ nhầm 4 ký tự cuối. `f2bf40e2…` (P2-02), `977db019` và `faa3fa91` hợp lệ. Không sửa `tasks.yaml` theo luật nhiệm vụ.
9. **[HỞ] Evidence có mã thoát khác 0.** Danh sách evidence trong `tasks.yaml` của P2-04 và P3-04 có `MERGE-1/gfull-cargo-clippy-workspace-keepgoing` (exit 101) và `MERGE-1/gfull-webui-test` (exit 1). P3-04 còn `baseline-clippy-551280d8.exit` = 101 (đỏ từ trước task) và `gfast-clippy.exit` = 101. P2-04 `gfast-clippy.exit` = 101 (lệnh thu hẹp `clippy-p2_04-scope.exit` = 0). P2-02 có 5 file `.exit` khác 0 (`gfull-cargo-clippy-*` 101 và `gfull-cargo-test-workspace.exit` = 101); chỉ `gfull-cargo-clippy-ac-backend-lib` = 0. Tôi không đọc nguyên nhân từng lỗi nên không biết lỗi có thuộc phạm vi task hay không: **UNVERIFIED**. `MERGE-1/gfull-cargo-test-workspace.exit` = `cargo_test_workspace=0`, trong khi `P2-02/gfull-cargo-test-workspace.exit` = 101; tôi không đọc nguyên nhân khác biệt.
10. **[HỞ] Chứng minh yếu hơn gạch DoD.**
    - P2-04: chu kỳ 3 giây chỉ được khẳng định bằng hằng số `DETECT_INTERVAL` (live test đặt `.with_interval(500ms)`). WebSocket/HMR kiểm bằng server shell giả lập (`p2_04_support/ws.rs`), không phải Vite thật. REPORT ghi test dùng sshd tạm có forwarding trong container, vì `ac-test-sshd` đặt `AllowTcpForwarding no`.
    - P3-04: `.git/objects` được kiểm gián tiếp (cả thư mục `.git` phải vắng trên host) cộng unit `is_excluded`.
    - P2-02: `red-test.log` và các live-run không có `.exit` đi kèm.
11. **[HỞ] THIẾU CHỨNG MINH ở mục (c).** 111 trong 134 tool `remote_safe=true` không có test live chạy trực tiếp trên `SftpFs` (34 builtin + 77 connector). Phần lớn builtin trong danh sách là tool không chạm file workspace (todo, memory, web, cron, team_task...), nên việc thiếu test chưa chắc là lỗi. Nhưng các tool có thể chạm workspace hoặc tiến trình (`enter_plan_mode`, `exit_plan_mode`, `present`, `use_skill`, `delegate_subagent`, `ralph`, `preview*`, `runtime_status`, `tool_search`, `propose_change`) cần xem xét riêng. Bộ test cổng P1-05 chỉ kiểm cờ, không chạy tool.
12. **[LỆCH nhẹ] `preview_screenshot` và `read_image`** có trong danh sách đăng ký builtin nhưng quét tự viết theo `match` ở khoảng dòng 5412-6760 không thấy nhánh tương ứng (chúng được xử lý ở nhánh khác, `read_image` ở `tools_dispatch.rs:3408`, `preview_screenshot` ở `3278`). Không phải lỗi, chỉ giải thích vì sao số `arms` trong log quét khác nhau.
13. **[HỞ] Phương pháp grep có giới hạn.** Quét theo văn bản không bắt được chạm gián tiếp qua hàm dùng chung (`resolve_path_from_cwd`, `self.backend.*`, `check_fs_observation_before_mutate` ở `tools_dispatch.rs:1857` có `std::fs::read(canonical)` được gọi từ nhánh local của `write_file`/`apply_patch`/`multi_edit` và `execute_unified_patch`). Với nhánh remote thì `read_tool_file_bytes` (`1745-1762`) đã rẽ nhánh đúng, còn `check_fs_observation_with` (1865-1923) là lõi không chạm đĩa. Tôi không xác nhận nhánh remote của ba tool kia có dùng `check_fs_observation_before_mutate` hay không.
14. **Môi trường.** Máy chạy nhiều agent nên mọi lệnh cargo đặt `CARGO_BUILD_JOBS=2` và `-j 2`. Container `ac-audit-sshd` đã được xóa (`docker rm -f`), không còn container hay volume tên `ac-audit*`. Khóa tạm nằm ở `.agent/tmp/ssh-audit` (bị `.gitignore` dòng 51 bỏ qua, không commit).
