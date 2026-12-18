# BUG-18 - Bo `#![allow(clippy::unwrap_used, clippy::expect_used)]` cap file khoi 9 file test

- **Muc do:** S2 (vi pham luat 2.3: cam `#[allow(clippy::...)]` moi)
- **Phat hien boi:** `check-anti-fake.ps1` sau ban sua BUG-17 (`.agent/evidence/BUG-17/repo-anti-fake-before-bug18.log`).
- **Root cause:** 9 file test integration dung `.unwrap()`/`.expect(` va tat lint bang `#![allow(clippy::unwrap_used, clippy::expect_used)]` o dau file thay vi tra ve `Result` va dung `?`. Ban kiem cu cua check-anti-fake khong bat dang inner attribute `#![...]` nen loi lot qua.
- **Cach sua:** ham test tra ve `Result<(), Box<dyn std::error::Error>>`, `Option` -> `.ok_or(..)?`, helper tra ve `Result`. Giu nguyen ten test, thuoc tinh `#[test]`/`#[tokio::test]`/`#[cfg]`, va dieu kien cua moi `assert*!`. Khong them `allow`/`cfg_attr`/`#[ignore]`, khong xoa test.

## Ket qua tung file (log tho trong thu muc nay)

| File | Truoc (`*-before-test.log`) | Sau (`*-after-test.log`) | clippy -D warnings (`*-clippy.log`) |
| --- | --- | --- | --- |
| ac-android-jni/tests/c14_sideload_proot_tests | ok 2/0/0 EXIT=0 | ok 2/0/0 EXIT=0 | EXIT=0 |
| ac-backend/tests/p2_07_oci_puller_tests | ok 12/0/0 EXIT=0 | ok 12/0/0 EXIT=0 | EXIT=0 |
| ac-daemon/tests/c14_p2_07_proot_wiring_tests | ok 3/0/0 EXIT=0 | ok 3/0/0 EXIT=0 | EXIT=0 |
| ac-daemon/tests/c14_p4_04_escalation_rpc_tests | ok 3/0/0 EXIT=0 | ok 3/0/0 EXIT=0 | EXIT=0 |
| ac-backend/tests/c14_p3_01_container_spawn_tests | ok 5/0/0 EXIT=0 | ok 5/0/0 EXIT=0 | EXIT=0 |
| ac-backend/tests/c14_p4_04_escalation_wiring_tests | ok 5/0/0 EXIT=0 | ok 5/0/0 EXIT=0 | EXIT=0 |
| ac-backend/tests/p2_06_proot_linux_tests | ok 14/0/0 EXIT=0 | ok 14/0/0 EXIT=0 | EXIT=0 |
| ac-backend/tests/p2_07_proot_provision_tests | ok 5/0/0 EXIT=0 | ok 5/0/0 EXIT=0 | EXIT=0 |
| ac-backend/tests/p4_04_escalation_tests | ok 9/0/0 EXIT=0 | ok 9/0/0 EXIT=0 | EXIT=0 |

(passed/failed/ignored; tong 58 truoc = 58 sau)

## Kiem toan diff (so voi HEAD 35d2926c7)
- Grep `clippy::|.unwrap()|.expect(|#[ignore` tren 9 file: 0 ket qua.
- So `#[test]`/`#[tokio::test]` va so `assert*!` moi file bang dung HEAD.
- Moi dong `assert` bi doi chi thay `.unwrap()` bang `.ok_or(..)?`/`?`; assert nhieu dong da doi chieu tung dieu kien voi HEAD.
- Helper `locked()`/`fetch_count` (p2_07_oci_puller_tests) tra ve `Result`, chi doi cach bao lock bi poison.
- Khong co dong `+` nao chua `allow(`, `cfg_attr`, `#[ignore`.
- Quet secret `.agent/evidence/BUG-16|17|18`: khong khop (rc=1).

## Gop kem: don dep test BUG-16
- `ac-backend/tests/bug_16_proot_tree_kill_tests.rs`: bo `allow` clippy; `assert_dies` tra ve `Err` thay cho `panic!`, giu nguyen dieu kien loi va buoc SIGKILL don tien trinh con; 3 noi goi la bieu thuc cuoi nen `Err` lam test FAIL.
- `.agent/evidence/BUG-16/emulator-cleanup.log` khoi phuc ban goc; lan chay lai luu thanh `emulator-cleanup-rerun.log`.

## Gioi han (khong an)
- `bug_16_proot_tree_kill_tests.rs` la `#![cfg(unix)]`: tren host Windows clippy/test khong bien dich file nay; chi kiem duoc bang grep + doc diff + lan chay lai tren emulator cua BUG-16.
- Ket qua toan workspace (`clippy --workspace --all-targets -D warnings`, `cargo test --workspace`) se lay tu G-FULL (`gfull6.sh`), chua co trong bao cao nay.

## Trang thai: FIXED, cho commit + G-FULL
