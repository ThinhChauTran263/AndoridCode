# G-FULL-FINAL-3 - ket qua (log tho trong thu muc nay, exit code tu *.exit)

HEAD kiem thu: f9a667de (nhanh runtime-4-tier), ngay 2026-12-17.

## PASS (exit 0)
check-fmt-regressions (0 drift moi), check-invariants, test-check-invariants, test-verify-16kb, check-anti-fake (295 file, 0 vi pham), cargo-test-workspace (781 passed, 0 failed), ndk-jni + ndk-pty (arm64-v8a, x86_64), verify-16kb-jnilibs (4/4), web-install, web-preview-typecheck, web-preview-test, web-wasm-test, web-session-test, web-build, gradle-debug (test unit Sideload+Play, assembleSideloadDebug, assemblePlayDebug), verify-16kb-apk, verify-16kb-sideload-release (14/14 ELF), gradle-sideload-release, play-compliance (6 native libs, 0 vi pham).

## FAIL nhung thuoc baseline da duoc con nguoi chap nhan (D-031, BUG-10)
- cargo-fmt-all exit 1: drift rustfmt cu (B-02). Tieu chi that: check-fmt-regressions = PASS, 0 drift moi.
- clippy --all-targets -D warnings exit 101: baseline BUG-S3. Set-diff (clippy_setdiff.py) vs be7c09da: baseline 402 loi/58 distinct, HEAD 385 loi/55 distinct, new_distinct=0, gone_distinct=3 (setdiff-D.log).

## Phat hien
- sideloadRelease chua 6 entry libproot*/libtalloc* (proot-entries-in-apks.log). play = 0 (I-1 PASS). Mau thuan giua PHAN A5 va D-031: ghi DISCREPANCIES.md + HUMAN_REQUEST.md muc 4, KHONG tu dien giai.
- Buoc no-proot-in-apks cua G-FULL-FINAL-2 bao exit 0 du sideload release co 6 entry: buoc do khong that su kiem tra.
- Quet secret: cac khop con lai trong .agent/evidence cu la fixture (tieu de PEM trong chuoi test, mau AWS trong tai lieu), 0 dong than khoa; GIU NGUYEN theo D-032. Log moi cargo-fmt-all.log da thay bang [REDACTED-FIXTURE].

## Chua chung minh duoc
- Khong chay emulator smoke trong vong nay. RF8M718CK6F khong ket noi: arm64 tren may 16KB that chua thu (EMULATOR_ACCEPTED).
