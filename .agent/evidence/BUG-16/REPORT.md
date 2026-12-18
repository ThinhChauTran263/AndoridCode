# BUG-16 (S2) - Dung tien trinh PRoot bo sot cay con (node/vite mo coi)

## Phat hien
Trong P2-10 (D-036), S12ProotViteHmrSpikeTest chay `vite dev` trong PRoot tren emulator-5554 (API 35 x86_64). Khi dung, `Process.destroy()` roi `destroyForcibly()` khong lam proot thoat.

## Chan doan (so do tu /proc/<pid>/status, file diag-orphan-after-proot-sigkill.txt)
1. Sau `destroy()` 10 s: proot `S`, `SigPnd/ShdPnd = 0`, `SigIgn = 7fffffffffc0d053` (bit 14 bat = tin hieu 15 SIGTERM bi ignore). SIGTERM khong co tac dung.
2. Sau `destroyForcibly()` 5 s: proot van `S`, khong co tin hieu cho, khong thanh zombie -> tren Android, destroyForcibly khong gui duoc SIGKILL toi proot trong lan do nay. (Quan sat; chua doc ma nguon libcore - UNVERIFIED nguyen nhan.)
3. `Os.kill(pid, SIGKILL)` vao proot: proot thoat ngay, nhung 2 tien trinh node bi bo lai va duoc init nhan (`12683/1/S/node`). `--kill-on-exit` khong bao ve khi chinh proot bi SIGKILL.
4. Moi truong sach sau test chi vi Android giet ca tien trinh app khi instrumentation ket thuc.

## Anh huong production
`rust/crates/ac-backend/src/proot.rs` `ProotLinuxBackend::exec_command` chi dung `tokio::process::Command::kill_on_drop(true)` (SIGKILL rieng proot) khi huy/timeout; khong co process group, khong killpg; `ProcessHandle::kill_tree` (lib.rs) chi huy token. Theo muc 3, huy/timeout lenh dai (dev server) se bo lai cay con dang chay -> ro tien trinh, giu cong, tinh vao nguong process UID.

## Bang chung spike da sua
Spike thu cay con truoc (theo PPid trong /proc), SIGKILL ca cay + proot: `survivors=[]`, listen_rows=0, leftover_procs=0 (.agent/evidence/P2-10-live/hmr-markers.txt, hmr-after-cleanup.txt). Day la cach dung trong test, CHUA phai ban sua production.

## Trang thai: OPEN
Can sua production (proot.rs): chay proot trong process group rieng va giet ca nhom (killpg) hoac thu cay theo PPid khi huy/timeout; test do truoc tren Linux host (proot that neu co, hoac sh + con de tai hien mo coi) va test tren emulator.
