# G-FULL-FINAL - cong cuoi (2026-12-17)

PASS (exit code that, log tho trong thu muc nay):
- check-fmt-regressions 0, check-invariants 0, test-check-invariants 0, test-verify-16kb 0, check-anti-fake 0
- cargo test --workspace --no-fail-fast: exit 0, 726 passed, 0 failed (115 ket qua)
- cargo ndk arm64-v8a + x86_64 (ac-android-jni, ac-pty-helper): exit 0; verify-16kb jniLibs 0 sau khi build lai
- web-ui: install 0, preview-engine typecheck 0, test 0, build 0
- gradle testSideloadDebugUnitTest testPlayDebugUnitTest assembleSideloadDebug assemblePlayDebug: exit 0 (chay lai sau khi build lai native lib)
- gradle assembleSideloadRelease: exit 0; verify-16kb tren 3 APK (sideload debug, play debug, sideload release): 0, 6 ELF 16KB
- check-play-compliance (APK play): 0; libproot*/libtalloc* = 0 trong ca 3 APK
- emulator-5554: cai sideload debug, MainActivity la ResumedActivity, REAL_CRASH_LINES=0, ANR=0
- quet secret toan bo .agent/evidence: 0 hit

FAIL / KHONG DAT (nguyen van, khong lam dep):
- cargo clippy --workspace --all-targets -D warnings: exit 101. Log chi hien 3 loi clippy::type_complexity (ac-agent lib.rs 1, tools_dispatch.rs 2) vi cargo dung o ac-agent (lib) nen cac crate/target con lai KHONG duoc bien dich de kiem. DISCREPANCIES.md B-03 ghi baseline day du la 445 loi o workspace (MERGE-2/MERGE-3). Chua do lai 445 o G-FULL-FINAL nen KHONG khang dinh 0 loi moi. Khong sua trong phien nay; ghi BLOCKERS.
- cargo fmt --all --check: exit 1 do drift baseline B-02 o file cu; tieu chi PASS la check-fmt-regressions (0 drift moi).

NEEDS_DEVICE: may that RF8M718CK6F khong ket noi (adb devices chi co emulator-5554; emulator-5580 offline, bo qua theo luat). Moi DoD can may that van o NEEDS_DEVICE.

Ghi chu: 1 lan emulator start dau tien dung sai ten package (dev.androidcode.app thay vi dev.androidcode.app.sideload); da chay lai dung, log ca hai lan duoc giu (emulator-start.log, emulator-start-fixed.log). Da xoa rust/target/debug (75G, gitignored) de co cho build.
