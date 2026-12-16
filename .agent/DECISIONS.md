# Technical Decisions (Append-Only)

## D-001 (2026-12-17) — Isolated Git Worktree for `runtime-4-tier`
- **Bối cảnh:** Working copy gốc `D:/VibeCodeProject/AndroidCode` đang ở nhánh `v21-hardening` với 4 file đang được sửa dở gần như đồng thời (mtime 02:17:57).
- **Quyết định:** Tạo linked git worktree tại `D:/VibeCodeProject/AndroidCode/.worktrees/runtime-4-tier` trên nhánh `runtime-4-tier` từ `bots` (`e164df20`), ignore `.worktrees/` qua `.git/info/exclude`.
- **Lý do:** Đảm bảo đúng yêu cầu rẽ nhánh `runtime-4-tier` từ `bots` mà không phá vỡ/xung đột với công việc đang chạy trên `v21-hardening`.
