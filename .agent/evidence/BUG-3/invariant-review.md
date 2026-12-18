# BUG-3 — rà soát bất biến I-1..I-11

Phạm vi thay đổi: `ac-backend/src/backends.rs` (legacy `read_file`/`write_file` của `RemoteSshBackend` fail-closed), `ac-backend/src/lib.rs` (`FileSlice::from_bytes`), `ac-backend/src/local_pack.rs` (dùng lại `from_bytes`), `ac-agent/src/tools_dispatch.rs` (tool `read_file`/`write_file` qua `WorkspaceFs` khi thiếu `LOCAL_FS`), `ac-daemon/src/handlers.rs` (`FileRead`/`FileWrite` qua `WorkspaceFs`), 2 test tích hợp mới.

| # | Kết quả | Ghi chú |
| --- | --- | --- |
| I-1 | PASS | Không đụng Android/manifest; `check-play-compliance` exit 0. |
| I-2 | PASS | Không đổi manifest. |
| I-3 | PASS | Không thêm `.so`; `verify-16kb` exit 0. |
| I-4 | PASS | Khóa test ở `.agent/tmp/` (git-ignored), mã hóa vào `TempDir`; quét evidence: 0 token, 0 thân khóa PEM (3 file chỉ có header PEM mẫu của fixture `pem_scan.rs:105`). |
| I-5 | PASS (đây là lỗi được sửa) | Workspace không `LOCAL_FS` đọc/ghi qua `WorkspaceFs` (SftpFs); legacy path-I/O của `RemoteSshBackend` trả `UnsupportedOnRemoteWorkspace`, không còn chạm ổ cục bộ. Chứng minh bằng 2 test Docker sshd thật. |
| I-6 | PASS | Đường dẫn remote qua `WsPath::parse` (từ chối `..`, tuyệt đối ngoài gốc); dispatcher fail-fast trước khi xin phê duyệt nếu path bị từ chối. |
| I-7 | N/A | Không thêm tải xuống. |
| I-8 | PASS | Test dùng `HostKeyPolicy::Strict` + pin host key; không đổi logic host key. |
| I-9 | PASS | Không đổi chữ ký trait `ExecutionBackend`; backend local giữ nguyên hành vi (`read_local_file_slice` chỉ refactor sang `FileSlice::from_bytes`, cùng sha256/total_lines). |
| I-10 | N/A | Không đụng router. |
| I-11 | PASS | Không đổi applicationId/flavor/targetSdk/khóa ký. |

Không sửa test cũ, không thêm `#[ignore]`/`#[allow(clippy::...)]`; test mới không dùng `expect()` (không thêm lỗi vào tập `expect_used` của workspace).
