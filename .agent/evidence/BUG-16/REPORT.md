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


## Sua (production)
- `rust/crates/ac-backend/src/proot.rs` `exec_command`: tren Unix `cmd.process_group(0)` (proot la leader nhom rieng); khi timeout hoac cancel goi `kill_process_group(child.id())` = `libc::killpg(pgid, SIGKILL)` TRUOC khi child bi drop/reap (pgid chua the bi dung lai). `kill_on_drop(true)` giu nguyen. API xac minh: tokio 1.54.1 `Command::process_group` (src/process/mod.rs:790), libc 0.2.191 (Cargo.lock).
- Diff: `fix.diff`.

## Kiem chung (exit code / log tho)
| Buoc | Ket qua | Log |
| --- | --- | --- |
| Test do, proot gia (emulator-5554, kernel Linux that) | 2 FAILED "orphaned process tree", EXIT=101 | `red-test-android.log` |
| Test do, proot + rootfs Debian THAT, uid app (run-as), code chua sua (git stash rieng proot.rs) | FAILED, guest child 13416 song, EXIT=101 | `red-test-android-real-proot.log` |
| Test xanh, proot gia | 3/3 (ca real_proot SKIP vi thieu env, khong tinh) | `green-test-android.log` |
| Test xanh, proot THAT qua exec_command production | 1/1, guest child 13385 chet, leftover_sleep=0 | `green-test-android-real-proot.log` |
| Ban sua khoi phuc sau stash giong het | cmp rc=0 | (lenh trong LOG) |
| fmt-regressions, cargo fmt -p ac-backend --check | EXIT=0 / 0 diff | `fmt-regressions.log`, `fmt-ac-backend.log` |
| clippy -D warnings lib + test BUG-16 | EXIT=0 / EXIT=0 | `clippy-lib.log`, `clippy-bug16-test.log` |
| cargo test ac-backend / ac-daemon (host Windows) | 142/0, 82/0 | `test-ac-backend.log`, `test-ac-daemon.log`, `host-test-totals.txt` |
| cargo ndk release arm64-v8a + x86_64 16KB | EXIT=0 | `cargo-ndk-release.log` |
| assembleSideloadDebug + assemblePlayDebug | EXIT=0 | `gradle-assemble.log` |
| verify-16kb jniLibs / 2 APK | 4/4, 20/20 | `verify-16kb-jnilibs.log`, `verify-16kb-apk.log` |
| check-invariants / play-compliance / anti-fake | 0 / 0 / 0 | `check-invariants.log`, `check-play-compliance.log`, `check-anti-fake.log` |
| Don emulator | spike_proot, bug16, ac_stage, bug16_tests da xoa; 0 tien trinh sot | `emulator-cleanup.log` |

## Gioi han con lai (khong an)
- Test BUG-16 la `#![cfg(unix)]`: tren host Windows khong bien dich; chi chay tren emulator (x86_64 API 35). Chua chay tren arm64 / may that.
- Duong drop future `exec_command` tu ben ngoai (abort task) chi con `kill_on_drop` (SIGKILL rieng proot) -> co the con mo coi. Duong `spawn()`/`ProcessHandle::kill_tree` di qua cancel nen da duoc bao. Chua co test cho ca drop; ghi rui ro, chua sua.

## Trang thai: DONE (EMULATOR_ACCEPTED)
