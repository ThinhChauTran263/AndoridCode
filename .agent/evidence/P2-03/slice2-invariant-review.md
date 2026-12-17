# P2-03 lát 2 (jobs) — tự rà bất biến I-1..I-11

Phạm vi thay đổi: `ac-agent/src/remote_jobs.rs` (mới), `ac-agent/src/tools_dispatch.rs`, `ac-agent/src/lib.rs` (`pub mod remote_jobs` + dừng job remote khi CancelTurn/Shutdown), `ac-tools/src/lib.rs` (3 cờ `remote_safe`), test mới `ac-agent/tests/p2_03_remote_jobs_tests.rs`, `ac-tools/tests/p1_05_remote_safe_tests.rs` (TEST_CHANGED, D-009), `.agent/DECISIONS.md` (D-009).
Nguồn: `red-remote-jobs.log` (exit 101, 0/2), `green-remote-jobs.log` (2/2 live, 3/3 BUG-4, 4/4 unit), `slice2-remote-shell-probe.log`, `slice2-grep-audit.log`, `slice2-gfast-tests.log`, G-FULL ở `.agent/evidence/P2-03-S2/`.

| # | Kết quả | Căn cứ |
| --- | --- | --- |
| I-1 | Không ảnh hưởng | Không đụng Android/manifest/gradle/.so. G-FULL kiểm play compliance và việc sideloadRelease không có `libproot*`. |
| I-2 | Không ảnh hưởng | Không đụng `AndroidManifest.xml`. |
| I-3 | Không ảnh hưởng | Không thêm `.so`. NDK 16KB + `verify-16kb.ps1` chạy trong G-FULL. |
| I-4 | Đạt | Khóa test ở `.agent/tmp/ssh-test/` (git-ignored), chỉ truyền qua env, không in ra log. Quét secret do G-FULL chạy. |
| I-5 | Đạt | Trên workspace không `LOCAL_FS`: `shell_exec run_in_background` → `remote_job_start` (`ExecutionBackend::exec_command`, chạy trên host remote). `job_output`/`job_list` đọc qua `WorkspaceFs`. `job_kill`/`cancel`/CancelTurn/Shutdown → script kill qua backend. Không gọi `JobRegistry::spawn_background`/`kill_job`. Grep `remote_jobs.rs`: 0 `std::fs`/`tokio::fs`/`WalkBuilder`/`Command::new`/`job_registry` (`module_grep_exit=1`). Thân hàm remote trong dispatcher: 0 lần gọi (hit duy nhất là khai báo hàm LOCAL `spawn_background_job_watcher` ngay sau khối, ghi chú trong log). Test live xác nhận không có file nào xuất hiện trong placeholder cục bộ. |
| I-6 | Đạt | `job_id` do hệ thống sinh, dạng `job_[A-Za-z0-9]{1,64}`, được kiểm trước khi đưa vào path/script và phải có trong bảng của phiên. `../../etc/passwd` và `job_deadbeef` bị từ chối (test live). `workdir` vẫn đi qua `WsPath` + `stat` remote (BUG-4). Lệnh và workdir truyền cho script bằng `shell_escape` dưới dạng tham số vị trí. File job đọc qua `WsPath::parse` + `SftpFs::guarded`. |
| I-7 | Không ảnh hưởng | Không có tải xuống. |
| I-8 | Đạt | Test dùng `HostKeyPolicy::Strict` + `KnownHostsStore` nạp sẵn. Không có đường bỏ qua. |
| I-9 | Đạt | Không đổi trait `ExecutionBackend`/`WorkspaceFs` (`ac-backend/src` không đổi). Nhánh local của `job_*`/`cancel` giữ nguyên. `exec_job_output`/`exec_job_list` chuyển sang `async`, nhưng chỉ là hàm private của dispatcher. |
| I-10 | Không ảnh hưởng | Không đụng router. |
| I-11 | Không ảnh hưởng | Không đổi applicationId/flavor/targetSdk/khóa ký. |

Luật chống làm giả: `remote_safe = true` chỉ đặt cho `job_output`/`job_list`/`job_kill`, sau khi test live trên Docker openssh-server PASS (2/2: chạy trong workdir remote, stdout/stderr, cursor đơn điệu, exit code thật = 3, `job_list`, `job_kill` diệt cả process group (2 → 0 tiến trình `sleep`), `cancel`, từ chối id lạ). Sau test không còn tiến trình hay thư mục `ac-p2-03-jobs-*` trên host. TEST_CHANGED chỉ chuyển 3 tên tool từ danh sách local-only sang remote-safe trong `p1_05_remote_safe_tests.rs` (D-009 mục 5). Test BUG-4 không sửa.

Giới hạn còn lại (S3, ghi ở D-009 mục 7): `SessionHandle::job_registry()` chỉ thấy job cục bộ. `.androidcode/jobs/` trên host remote chưa tự dọn.
