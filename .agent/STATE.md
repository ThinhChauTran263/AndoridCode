# AndroidCode Runtime 4-Tier — Agent State (Handoff Ready)

- **Branch:** `runtime-4-tier` (linked worktree: `D:/VibeCodeProject/AndroidCode/.worktrees/runtime-4-tier`, branched from `bots` @ `e164df20`)
- **HEAD at Handoff:** `1e0f513e` (+ handoff doc commit)
- **Current Phase:** Đợt 1 DONE 100% (G-FULL + emulator-5554 + Galaxy S10 RF8M718CK6F + BUG-WV dual-WebView); Đợt 0 S10 spikes DONE (`P0-04` Android 12/4KB + `P0-06` default/unlimited/restored); Đợt 2 `P2-01` (`SshCore`) DONE & NDK 16KB verified.
- **Takeover:** tiếp quản tại `be7c09da` (2026-12-17 12:19 +07); A0 commit `9a837169`; FIX-1 (S1, hồi quy rustfmt) DONE; BUG-1 (S2) mở — sửa trong Đợt 2 trước P2-10.
- **Active Task:** `P2-03` (BUG-3 S0 DONE @ fb99d380)
- **Loop Iteration:** 24
- **Last Updated:** 2026-12-17T13:24:00+07:00
- **Completed Tasks (22 DONE):** `HG0-01`, `BUG-WV`, `P0-01`, `P0-02`, `P0-03`, `P0-07`, `P1-01`, `P1-02`, `P1-03`, `P1-04`, `P1-05`, `P1-06`, `P1-07`, `P1-08`, `P1-09`, `P1-10`, `P1-11`, `P1-12`, `P1-13`, `P2-01`, `FIX-1`, `P2-02`
- **Open BUG/FIX:** `BUG-2` (S1, làm ngay), `BUG-1` (S2, trước P2-10)
- **NEEDS_DEVICE (3):** `P0-04` (S10 Android 12/4KB DONE; giữ `NEEDS_DEVICE` cho Android 17 / 16KB thật), `P0-05` (chờ Pixel có Linux Terminal AVF), `P0-06` (đã đo xong Galaxy S10 Android 12; còn thiếu Pixel AVF nếu muốn so sánh 3 backend)
- **Next Unlocked Tasks for Handoff Agent (10 tasks, theo thứ tự):**
  1. `P2-02` (`SftpFs` + `search_text`/`git_exec` phía host + `watch`)
  2. `P2-03` (Chuyển `ac-tools` theo thứ tự mục 0.3 → `remote_safe = true` + bỏ allowlist nhóm a đã chuyển)
  3. `P2-04` (`PortForwarder` + `RemotePortDetector`)
  4. `P2-05` (`hosts.toml` + 1-command capability probe + UI `Settings -> Hosts`)
  5. `P2-09` (UI `Settings -> Runtime Environments` + `Settings -> Storage` + banner Phantom Killer / StorageLow / đề xuất chuyển tầng)
  6. `P3-01` (`ContainerRuntime`: Docker/Podman + Kiri đã xác minh Apache-2.0 & CLI)
  7. `P3-03` (Tầng 0B WASM: Pyodide, PGlite, sql.js (+ php-wasm), tool `run_wasm`, timeout 60s, output cap 1MB, REPL)
  8. `P3-04` (Local-first + Sync: SHA-256 batch diff, loại trừ thư mục nặng, xung đột giữ host + `.conflict-<ts>`)
  9. `P4-01` (`pack_installer`: `journal.json` + backup/rollback + 2 Ed25519 keys `current`/`next` + `PrefixMismatch` + cảnh báo user phụ + refcount)
  10. `P4-03` (`ExternalTermuxBackend` qua `SshCore` `127.0.0.1:8022` + `RUN_COMMAND` chỉ trong `src/sideload/AndroidManifest.xml`, test Docker sshd:8022 + Termux APK thật rồi GỠ)
- **STRICTLY LOCKED (DO NOT IMPLEMENT):** `P0-04` (Android 17/16KB), `P0-05` (Pixel AVF), `P0-08` (`HG-2`), `P2-06`, `P2-07`, `P2-08`, `P2-10`, `P3-02` (`HG-4`), `P3-05`, `P4-02` (`HG-3`), `P4-04`, `P4-05`

## Cập nhật 2026-12-17T13:45+07:00
- P2-02 DONE; BUG-2 (S1, đóng B-04) DONE — `cargo test --workspace` 629 pass / 0 fail.
- Task kế tiếp: **P2-03** (remote_safe chỉ khi có test thật trên SftpFs + grep sạch std::fs/tokio::fs/WalkBuilder/Command::new).
- Còn mở có sẵn: B-01, B-02 (fmt drift, có check-fmt-regressions chặn drift mới), B-03 (clippy ac-agent type_complexity, ac-ported-economizer expect), B-05, B-06.

## Cập nhật 2026-12-17T14:50+07:00
- BUG-3 (S0, I-5: workspace SSH đọc/ghi ổ cục bộ) DONE — tool `read_file`/`write_file` + daemon FileRead/FileWrite qua `WorkspaceFs` (SftpFs); legacy I/O của `RemoteSshBackend` fail-closed.
- Task kế tiếp: **P2-03**. Open BUG/FIX: `BUG-1` (S2, trước P2-10).

## Cập nhật 2026-12-17T15:25+07:00 (P2-03 lát 1)
- P2-03 `IN_PROGRESS`: lát 1 (search.rs + git.rs) DONE. `list_dir`/`glob`/`grep`/`git_status`/`git_diff` có `remote_safe = true`, đã kiểm bằng test live SftpFs và grep sạch (D-007). 15 tool còn lại `false` (D-007 mục 5).
- **Open S0: BUG-4** — `shell_exec` (chạy nền / workdir / chọn shell) chạm máy cục bộ trên workspace SSH. Làm NGAY, trước P2-03 lát 2 (jobs.rs). Test tái hiện soạn sẵn ở `.agent/tmp/bug_4_remote_shell_exec_tests.rs` → chép vào `rust/crates/ac-agent/tests/` rồi chạy với env SSH (port 22229).
- Open khác: `BUG-1` (S2, trước P2-10); B-07 (S3, builder `accept-new` chỉ test gọi).

## Cập nhật 2026-12-17T15:38+07:00 (BUG-4)
- BUG-4 (S0) DONE: `shell_exec` trên workspace SSH không còn chạm máy cục bộ (chạy nền bị chặn, workdir kiểm trên remote, shell remote luôn `sh -c`).
- Đang chạy: swarm 5 agent con (P2-04, P3-03, P3-04, P4-01, P4-03) trên worktree `.worktrees/swarm-*` (D-008). Chưa gộp, chưa DONE.
- Task kế tiếp của supervisor: **P2-03 lát 2** (jobs.rs: job nền trên remote). Open: `BUG-1` (S2, trước P2-10); B-07 (S3).

## Cập nhật 2026-12-17T16:00+07:00
- BUG-3 (S0) DONE @ `fb99d380`; BUG-4 (S0) DONE @ `3ff47356`; P2-03 lát 1 DONE @ `54b18ade`; P2-03 lát 2 (jobs) DONE (commit này).
- `cargo test --workspace` 642 pass / 0 fail / 1 ignored có sẵn.
- Active: **P2-03** lát 3..5. Swarm (D-008): P3-03 có báo cáo (PARTIAL: php-wasm GPL cần con người quyết), P4-03 có báo cáo (DONE host + NEEDS_DEVICE RUN_COMMAND); P2-04/P3-04/P4-01 đang chạy. Chưa gộp nhánh swarm nào.
- Mở: B-07 (S3), B-08 (S3, test chập chờn do tải). `RF8M718CK6F` lúc này không kết nối ADB.

## Cập nhật 2026-12-17T16:16+07:00
- P2-03 lát 3 (repo_map) DONE (commit này). `cargo test --workspace` 645/0/1 ignored có sẵn.
- Active: **P2-03** lát 4 (checkpoint.rs: snapshot/diff/rollback/restore_file qua WorkspaceFs; caller ở ac-agent lib.rs/tools_dispatch.rs/workflow.rs và ac-daemon) → lát 5 (formatters/document/lsp).
- Swarm có báo cáo, chưa gộp: P3-03 (PARTIAL, php-wasm GPL), P4-03 (DONE host + NEEDS_DEVICE), P3-04 (DONE). Đang chạy: P2-04, P4-01.

## Cập nhật 2026-12-17T16:30+07:00
- P2-03 lát 4 (checkpoint.rs) xong G-FAST (D-011): `revert_stage`/`revert_redo` remote_safe=true. Còn lát 5 (formatters/document/lsp), sau đó G-FULL rồi đóng P2-03.
- Swarm đang chạy (D-008): `swarm-p4-01`, `swarm-p2-05`, `swarm-p3-01`, `swarm-p2-09` (tách từ `swarm/p2-04` @ 174acbdf). Đã có báo cáo, chưa gộp: P3-04, P3-03, P4-03, P2-04.

## Cập nhật 2026-12-17T16:42+07:00
- P2-03 lát 5 xong G-FAST (D-012): `open_document`/`search_document`/`read_image` remote_safe=true; `lsp` false có lý do; `formatters.rs` không có caller production. Còn lát 6 (`apply_patch`/`multi_edit`/`cd`/worktree), sau đó G-FULL.

## Cập nhật 2026-12-17T16:55+07:00
- P2-03 lát 6/6b xong G-FAST (D-013): `apply_patch`/`multi_edit`/`cd` remote_safe=true. Còn `enter_worktree`/`exit_worktree` (lát 7) và `lsp` (false có lý do, D-012), sau đó G-FULL rồi đóng P2-03.

## Cập nhật 2026-12-17T17:25+07:00
- Gộp swarm P2-04 (DONE), P3-04 (DONE), P3-03 (NEEDS_DEVICE), P4-03 (NEEDS_DEVICE) vào `runtime-4-tier` @ `977db019`; G-FULL MERGE-1 xanh (D-014).
- Đang chạy: swarm `p4-01`, `p2-05`, `p3-01`, `p2-09`. P2-03 còn lát 7 (worktree). Ổ D: gần đầy, dùng `-j 2`.

## Cập nhật 2026-12-17T17:45+07:00
- Gộp P2-05 (NEEDS_DEVICE) và P3-01 (NEEDS_DEVICE/NEEDS_HOST) vào `runtime-4-tier`; G-FULL MERGE-2 xanh (D-015).
- Đang chạy: swarm `p4-01`, `p2-09`. P2-03 còn lát 7. Test SSH: tránh chạy dồn dập (sshd phạt nguồn).

## Cập nhật 2026-12-17T18:00+07:00
- Đã gộp P2-04, P3-04, P3-03, P4-03, P2-05, P3-01, P2-09 vào `runtime-4-tier`; G-FULL xanh ở MERGE-1/2/3.
- Còn: P4-01 (agent con có vẻ dừng, worktree `swarm-p4-01` dirty 5 file chưa commit), P2-03 lát 7.

## Cập nhật 2026-12-17T18:40+07:00
- P2-03 DONE (lát 1-7, commit f4d4efb5). G-FULL FINAL: xem `.agent/evidence/FINAL/closing-note.md`. Test workspace 704 pass / 0 fail / 1 ignored; clippy 445 = baseline.
- Còn mở: BUG-1 (S2), sshd-session tồn đọng (S3), P4-01 cờ WIRING_PENDING. Thống kê: DONE 29, NEEDS_DEVICE 8, TODO 11.

## Cap nhat 2026-12-17T18:55+07:00
- BUG-1 DONE (DOD_PARTIAL, 26302aea). Con mo: sshd-session ton dong (S3), P4-01 WIRING_PENDING.

## Cap nhat 2026-12-17T18:50+07:00
- BUG-5 DONE (acff9fbb). Het muc mo S3 ve sshd-session. Con lai: P4-01 WIRING_PENDING; cac task TODO/NEEDS_DEVICE bi khoa hoac can thiet bi.

## Cap nhat 2026-12-17T19:40+07:00
- BUG-6 (S1) va BUG-7 (S2) DONE (ec0f67f6, gop dc286526, D-023). Khong con BUG mo. Con: nhanh swarm audit/bug8/p301 dang chay; P4-01 WIRING_PENDING; cac task NEEDS_DEVICE / bi khoa.

## Cap nhat 2026-12-17T19:55+07:00
- Gop swarm/p301 (P3-01) vao `runtime-4-tier` (b77b3eb4, D-024): Docker engine that 6/6, kiri bo khoi ContainerRuntime. P3-01 van NEEDS_HOST (Podman chua thu). Con chay: swarm audit, bug8.

## Cap nhat 2026-12-17T20:15+07:00
- BUG-8 (S2) DONE (9f470036, gop da95fb56, D-025): P4-01 da noi vao daemon, WIRING_PENDING da go, PackInstaller cu da xoa. Gop swarm/audit (ebd5f3bf, AUDIT-TABLES). Khong con BUG mo. Con: xu ly 14 diem dang ngo trong AUDIT-TABLES; clippy -D warnings van 101 do baseline B-03 (ac-agent); P4-01 can kiem tren thiet bi that; cac task NEEDS_DEVICE / bi khoa.


## Cap nhat 2026-12-17T20:25+07:00
- FIX-2 (S2) DONE (D-026): enter_plan_mode / exit_plan_mode / present khong con chạm dia cuc bo tren workspace remote. Con lai tu AUDIT-TABLES: use_skill / delegate_subagent (UNVERIFIED), cac diem khac chua xu ly; clippy baseline B-03.


## Cap nhat 2026-12-17T20:35+07:00
- FIX-3 (S2) DONE (D-027). Con lai tu AUDIT-TABLES diem 3: delegate_subagent (profile tuy chinh doc dia cuc bo) -> FIX-4; cac diem khac chua xu ly; clippy baseline B-03.


## Cap nhat 2026-12-17T20:45+07:00
- FIX-4 (S2) DONE (D-028). Diem 1 va 3 cua AUDIT-TABLES da dong (FIX-2, FIX-3, FIX-4). Con: cac diem dang ngo con lai, clippy baseline B-03, o D: day (don target/ truoc G-FULL).


## Cap nhat 2026-12-17T20:55+07:00
- FIX-5 (S2) DONE (D-029). Diem 11 AUDIT-TABLES da xem het. Con mo: diem 3 (S3, spill/economizer/crew), diem 4 (formatters), diem 13; clippy baseline B-03; o D: day (don target/ truoc G-FULL).


## Cap nhat 2026-12-17T21:05+07:00
- AUDIT diem 1, 2, 4, 11, 13 da xu ly (FIX-2..FIX-5, D-030). Con diem 3 (S3). Buoc tiep: don target/ neu can, chay G-FULL cuoi, bao cao cuoi.


## Cap nhat 2026-12-17T20:58+07:00
- G-FULL-FINAL da chay (xem .agent/evidence/G-FULL-FINAL/REPORT.md). Con do: clippy B-03. Con NEEDS_DEVICE cho may that. Container test da don.
