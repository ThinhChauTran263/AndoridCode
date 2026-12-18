# AndroidCode Runtime 4-Tier - Agent State (Handoff Ready)

- **Branch:** `runtime-4-tier` (worktree `D:/VibeCodeProject/AndroidCode/.worktrees/runtime-4-tier`)

- CAP NHAT 2026-12-18T11:12+07:00: G-FULL-FINAL-6 tren HEAD fa40859eb PASS (chi cargo-fmt-all=1 va clippy-all-targets=101 la baseline BUG-10; fmt-regressions 0, clippy new_distinct=0, 385->200). Xem .agent/evidence/G-FULL-FINAL-6/REPORT.md. Task khong doi: con P3-01 IN_PROGRESS (B-C14-1, can Docker engine), BUG-9 OPEN (can nguoi chap nhan).

- CAP NHAT 2026-12-18T10:57:15+07:00: BUG-17 (S1) va BUG-18 (S2) DONE (commit 7cae8a783, 07f2c407a). Dem lai tasks.yaml: tong 65 - ACCEPTED_BASELINE 1, DONE 55, DROPPED 3, IN_PROGRESS 1, NEEDS_DEVICE 4, OPEN 1. Tiep: G-FULL (gfull6.sh).

- CAP NHAT 2026-12-17T23:29:38+07:00: P3-01, P3-03, P4-03 DONE (xem D-032 va .agent/evidence/P4-03/live/LIVE-REPORT.md). P4-03 co Termux THAT tren emulator-5554 (da go sach). Con NEEDS_DEVICE: P0-06, P2-10, P3-05, P4-02, P4-05. RF8M718CK6F khong ket noi.
- **Last Updated:** 2026-12-17T21:46:24+07:00
- **Quyet dinh moi nhat:** D-031 (PHAN C: DROPPED P0-05/P2-08/P3-02; T2A = GO co dieu kien EMULATOR_ACCEPTED; bo php-wasm/kiri; baseline clippy+fmt duoc duyet).
- **Tong so task:** 63 - ACCEPTED_BASELINE 1, DONE 53, IN_PROGRESS 1 (P3-01, B-C14-1), DROPPED 3, NEEDS_DEVICE 4, OPEN 1 (BUG-9), TODO 0 (dem lai 2026-12-18 sau BUG-16)
- **DROPPED:** P0-05, P2-08, P3-02
- **TODO (da mo khoa):** khong con
- **NEEDS_DEVICE:** P0-06, P2-10, P4-02, P4-05 (P3-05 DONE theo D-036, co DEPENDENCY_OPEN_P3-01)
- **IN_PROGRESS / BLOCKED:** P3-01 (WIRING_PENDING, NEEDS_DOCKER_ENGINE; BLOCKERS B-C14-1) / (khong)
- **Co WIRING_PENDING con lai (C14):** P2-05 (androidTest chua chay tren emulator), P3-01. P4-04 con UI_PENDING; P2-07 chua co UI nut Provision.
- **BUG/FIX chua DONE:** BUG-9 (S3, OPEN), BUG-10 (S3, ACCEPTED_BASELINE)
- **Co EMULATOR_ACCEPTED:** P0-04, P0-08 (rui ro: arm64 tren may 16KB that chua thu).

**Viec dieu phoi can lam:**
1. Gop tung nhanh swarm/* vao runtime-4-tier (moi nhanh 1 merge commit); sau moi lan gop chay check-invariants, check-play-compliance, check-anti-fake va test crate lien quan.
2. Cap nhat tasks.yaml (DONE chi khi co bang chung cua swarm da gop), go co LICENSE_DECISION_PHP / KIRI_UNVERIFIED / NEEDS_HOST / PODMAN_UNVERIFIED khi P3-01, P3-03 xong (D-031).
3. Chay G-FULL cuoi cung tren runtime-4-tier.
4. Viet FINAL_REPORT.md (ghi ca rui ro arm64 tren may 16KB that chua thu, EMULATOR_ACCEPTED) va kiem toan muc 8 cua AndroidCode-Prompt-Trien-khai.md.
5. Go worktree swarm da gop bang git worktree remove (KHONG dung --force).

> Cac muc `Cap nhat ...` ben duoi la lich su theo thoi gian; neu mau thuan voi phan dau nay thi phan dau nay dung (cac cau STRICTLY LOCKED cu da het hieu luc sau D-031).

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

## Cap nhat 2026-12-17T22:12+07:00
- Da gop het swarm/ui, p4-03b, p3-05, proot-chain (HEAD dc8c83dc + commit nay). P2-07 DONE, P4-04 DONE (EMULATOR_ACCEPTED, P4-04 WIRING_PENDING). P3-05 NEEDS_DEVICE (EMULATOR_BLOCKED: emulator-5554 khoa PIN). Con TODO: P2-10, P4-02, P4-05. Buoc tiep: P2-10 (BUG-1 S2 truoc), P4-02, P4-05, roi G-FULL cuoi + FINAL_REPORT.md.

## Cap nhat 2026-12-17T22:20+07:00
- P4-02 NEEDS_DEVICE (NEEDS_CI_RUN): packs.yml ghim SHA + smoke API 28/35 xong, check-workflow/check-repro PASS cuc bo; can chay workflow_dispatch tren GitHub. Con TODO: P2-10, P4-05.

## Cap nhat 2026-12-17T22:19
- P2-05 va P2-09 DONE theo C7 (EMULATOR_UI_VERIFIED; P2-05 WIRING_PENDING, P2-09 UI_PARTIAL). swarm/ui da gop. swarm/p2-10 dang co thay doi chua commit trong worktree swarm-p2-10 + container ac-p2-10-sshd: KHONG xoa khi chua xac minh tien trinh swarm da dung.

## Cap nhat 2026-12-17T22:27
- P2-10 NEEDS_DEVICE (PARTIAL_ACCEPTANCE): gop swarm/p2-10 (e329bee4), p2_10 wiring 5/5 tren Docker sshd that. Thieu FastAPI/Go/Rust trong PRoot, HMR that trong Browser app, S10. Chi tiet: .agent/evidence/P2-10/ACCEPTANCE.md. Con TODO: P4-05 (phu thuoc P4-02 NEEDS_CI_RUN).

## Cap nhat 2026-12-17T22:29
- P4-05 NEEDS_DEVICE (PARTIAL_ACCEPTANCE, NO_T1_BENCHMARK): chua co pack that nen khong co so do T1 de so voi T2A 5988 ms; P4-02 cho workflow_dispatch tren GitHub; P4-03 cho thiet bi. Chi tiet: .agent/evidence/P4-05/ACCEPTANCE.md. Khong con task TODO da mo khoa; viec con lai deu can con nguoi/thiet bi/CI.

## Cap nhat 2026-12-17T22:53
- G-FULL-FINAL-2 (HEAD 6c88213e): moi buoc exit 0 tru cargo-fmt-all (exit 1, drift B-02) va clippy --all-targets -D warnings (exit 101, baseline BUG-S3 ACCEPTED_BASELINE). Set-diff vs be7c09da: new_distinct=0 (plain va -D), fmt-regressions 0 drift moi. Da sua 1 dead_code (relay_port) o goc, khong them #[allow]. Chi tiet: .agent/evidence/G-FULL-FINAL-2/REPORT.md.

## 2026-12-18 (BUG-11 DONE, BUG-13 DONE, C15)
- C13: emulator-5554 cold-boot -wipe-data xong, het khoa PIN. Smoke play va sideload: REAL_CRASH_LINES=0, man hinh chinh + banner chua cau hinh model (anh onboarding-play.png, onboarding-sideload.png). Applicationid sideload = dev.androidcode.app.sideload.
- C15: sshd-session = 0 truoc va sau cargo test --workspace (781 pass/0 fail/1 ignored, HEAD 997a19493). BUG-12 khong mo. Ghi chu cu "sshd-session ton dong" da dong o BUG-5; ket noi ESTABLISHED con lai: 0 trong lan do nay.
- BUG-13: loi quoting PowerShell 5.1 trong ac-test-sshd.ps1 (exempt list khong bao gio duoc ghi) + thieu git trong container. Da sua (997a19493).

## 2026-12-18 (P2-10 tieu chi 2 co bang chung)
- S10 p004 PASS tren emulator-5554 (x86_64, API35, 4KB): proot+apt+node22+pnpm exit 0. Can them ban sao libtalloc.so.2 (DT_NEEDED cua libproot.so la libtalloc.so.2).
- S11ProotWorkloadSpikeTest (androidTestSideload, khong ship): FastAPI/uvicorn, Go 1.19.8, Rust 1.63/Cargo 1.65 (apt Debian bookworm) chay PASS trong tien trinh app; REAL_CRASH_LINES=0.
- Phat hien: adb shell run-as chay domain SELinux runas_app, khong co mang (apt Temporary failure resolving) du co nhom inet; phai chay qua instrumentation.
- P2-10 van NEEDS_DEVICE: con may that arm64 16KB, S10 RF8M718CK6F, HMR trong Browser app.

## 2026-12-18 (BUG-14 DONE, G-FULL chay lai)
- BUG-14 (b528ee4ef): type alias ConnectorTokenResolver thay 3 kieu phuc tap trong ac-agent; clippy workspace -D warnings exit 0 (B-03 dong).
- G-FULL sau sua: fmt-regressions 0, cargo ndk arm64+x86_64 exit 0, verify-16kb 20/20, web-ui preview-engine test 15/15 + build 0, gradle test + assemble 2 flavor 0, invariants/play-compliance/anti-fake 0, cargo test --workspace 781/0/1.
- Con lai: kiem tra sideloadRelease khong co libproot*, quet secret toan evidence, FINAL_REPORT.

## 2026-12-18 (redact + release check)
- Redact: chuoi mau AWS trong tai lieu (AKIA...EXAMPLE) trong 5 file JSON clippy BUG-S3 (clippy sao chep tu fixture test production_features_tests.rs/security_tests.rs) doi thanh AKIA-AWS-DOC-EXAMPLE-REDACTED; JSON van hop le; quet secret evidence = 0. Khong sua fixture ma nguon.
- Release: playRelease 0 libproot*/libtalloc*; sideloadRelease mang libproot/libtalloc/libandroid-shmem theo quyet dinh da chap nhan (DECISIONS D-031, muc sideloadRelease mang libproot CHON a); check-play-compliance (play release + -SideloadReleaseApkPath) exit 0; verify-16kb 20/20.
- Luu y: lan chay check-play-compliance dau (exit 1) do truyen sai tham so (APK sideload vao -ApkPath), da chay lai dung.

## Cap nhat 2026-12-18 (C14 dang lam)
- P2-05: them cap phat ssh:master (Kotlin), unit test xanh; con WIRING_PENDING den khi androidTest chay tren emulator-5554.
- P2-07: OciPuller da co caller production (ProotLinuxBackend::provision <- CoreDaemon::provision_proot <- RPC proot.provision). Status giu NeedsSetup den khi ac-setup-debian chay that trong guest. Chua co UI nut Provision, chua pull that tu Docker Hub.
- Con lai C14: P3-01 (ContainerHost vao RemoteSshBackend::spawn), P4-04 (leo thang T1->T2A vao router), P4-01 (android_user_id that + canh bao user phu tren UI). Sau do P3-05, P2-10, G-FULL cuoi.

## Cap nhat 2026-12-18 (C14 tiep)
- P4-04: caller + RPC escalation.* xong, WIRING_PENDING go, them co UI_PENDING (chua co man hinh xac nhan).
- Con lai C14: P3-01 (ContainerHost vao RemoteSshBackend::spawn), P4-01 (android_user_id that + canh bao user phu tren UI). Sau do P3-05, P2-10, G-FULL cuoi.

## Cap nhat 2026-12-18 (C14 tiep 2)
- P3-01 IN_PROGRESS (WIRING_PENDING, NEEDS_DOCKER_ENGINE): backend chay trong container da co, thieu caller production (HostConfig image ghim digest) va test live tren Docker that. BLOCKERS B-C14-1.
- Con lai C14: P4-01 (android_user_id that + canh bao user phu tren UI). Sau do P3-05, P2-10, G-FULL cuoi.

## Cap nhat 2026-12-18 (C14 tiep 3)
- P4-01: android_user_id that + banner user phu xong o muc code/test don vi; con USER_ID_UNVERIFIED_ON_DEVICE.
- C14 da xu ly het 5 muc: P2-05 (WIRING_PENDING, cho androidTest tren emulator), P2-07 (xong, chua UI), P3-01 (IN_PROGRESS, BLOCKERS B-C14-1), P4-04 (xong, UI_PENDING), P4-01 (xong, chua kiem user phu that).
- Tiep theo: P3-05, P2-10, G-FULL cuoi, FINAL_REPORT.

## Cap nhat 2026-12-18 (D-036)
- BUG-15 (S3) DONE @ f326aab99. P3-05 DONE (EMULATOR_ACCEPTED, DEPENDENCY_OPEN_P3-01).
- Tiep theo: P2-10, G-FULL cuoi, FINAL_REPORT.

## Cap nhat 2026-12-18 (D-036: P2-10 HMR)
- P2-10: vite dev + HMR that trong Browser cua app tren emulator-5554 PASS (S12ProotViteHmrSpikeTest). Van NEEDS_DEVICE (React/Vue, PortDetector, S10/arm64 16KB).
- BUG-16 (S2) OPEN: ProotLinuxBackend huy/timeout bo lai node/vite mo coi. Tiep theo: sua BUG-16, roi G-FULL cuoi + FINAL_REPORT.

## Cap nhat 2026-12-18 (BUG-16 DONE)
- BUG-16 (S2) DONE: ProotLinuxBackend timeout/cancel giet ca process group. Co DROP_PATH_UNTESTED. Tiep theo: G-FULL cuoi + FINAL_REPORT (D-036).
