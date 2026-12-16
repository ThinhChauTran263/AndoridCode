# Technical Decisions (Append-Only)

## D-001 (2026-12-17) — Isolated Git Worktree for `runtime-4-tier`
- **Bối cảnh:** Working copy gốc `D:/VibeCodeProject/AndroidCode` đang ở nhánh `v21-hardening` với 4 file đang được sửa dở gần như đồng thời (mtime 02:17:57).
- **Quyết định:** Tạo linked git worktree tại `D:/VibeCodeProject/AndroidCode/.worktrees/runtime-4-tier` trên nhánh `runtime-4-tier` từ `bots` (`e164df20`), ignore `.worktrees/` qua `.git/info/exclude`.
- **Lý do:** Đảm bảo đúng yêu cầu rẽ nhánh `runtime-4-tier` từ `bots` mà không phá vỡ/xung đột với công việc đang chạy trên `v21-hardening`.

## D-002 (2026-12-17) — Cập nhật 2 test cũ của `LocalKiri` theo Bất biến I-10 & Đặt tên `RuntimeBackendStatus` (P1-01)
- **Bối cảnh:**
  1. Hai test cũ `rust/crates/ac-backend/tests/kiri_router_e2e_tests.rs` (L330-338, L405-433) và `rust/crates/ac-daemon/tests/kiri_and_daemon_bugs_tests.rs` (L141-165, L209-219) được viết trước bản Kế hoạch v1.1 và khẳng định `BackendRouter` cho phép chọn `BackendKind::LocalKiri` và định tuyến `AvfLinux` sang `LocalKiri`.
  2. `rust/crates/ac-backend/src/router.rs:25` đã tồn tại `pub struct BackendStatus` dùng cho `probe_backends()`.
- **Quyết định:**
  1. Theo **Bất biến I-10** ("`BackendKind::LocalKiri` không bao giờ được router chọn"), **Kế hoạch 5.3 / 8 #7**, và **Thiết kế 0.3** ("`BackendKind::LocalKiri`: `status()` luôn trả `Unavailable`, router loại khỏi danh sách ứng viên"): đánh dấu `#[deprecated]` cho `BackendKind::LocalKiri`, ép `status()` và `resolve(LocalKiri)` luôn trả `Unavailable`, vô hiệu hóa việc chuyển hướng `AvfLinux`/`LocalPack` sang `LocalKiri`, và cập nhật 2 test cũ trên để khẳng định đúng hành vi I-10 (gắn cờ `TEST_CHANGED` vào `P1-01` theo Luật 2.2).
  2. Theo **Bất biến I-9** (tương thích dần không phá caller cũ): giữ nguyên `pub struct BackendStatus` cho `probe_backends()` và đặt tên enum mới ở trait `ExecutionBackend::status()` là `pub enum RuntimeBackendStatus`.
