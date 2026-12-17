# G-FULL-FINAL-2 - ket qua (log tho trong thu muc nay, exit code tu *.exit)

HEAD kiem thu: 6c88213e (nhanh runtime-4-tier).

## Exit code tung buoc (tu *.exit)
PASS (exit 0): check-fmt-regressions, check-invariants, test-check-invariants, test-verify-16kb, check-anti-fake, cargo-test-workspace, ndk-jni, ndk-pty, verify-16kb-jnilibs, web-install, web-preview-typecheck, web-test, web-build, gradle-debug (test Sideload+Play, assembleSideloadDebug, assemblePlayDebug), gradle-sideload-release, verify-16kb-apk, verify-16kb-sideload-release, play-compliance, no-proot-in-apks.

FAIL (khong sach tuyet doi, thuoc baseline da duoc con nguoi chap nhan):
- cargo-fmt-all exit 1: drift rustfmt o file cu (B-02). Tieu chi that: check-fmt-regressions -Base be7c09da = PASS, 0 drift moi (110 file, 8 file chi co drift cu).
- clippy-workspace --all-targets -D warnings exit 101: baseline BUG-S3 (ACCEPTED_BASELINE, D-031). Do bang clippy_setdiff.py: baseline be7c09da 402 loi/58 distinct; HEAD 385 loi/55 distinct; new_distinct=0, gone_distinct=3 (ca plain 825->808 canh bao, new=0 va -D). Clippy --lib --bins --workspace -D warnings: exit 0.

## Loi moi phat hien va da sua trong lan chay nay
- Dau tien new_distinct=1: dead_code 'field relay_port is never read' trong ac-backend tests p2_04_support/mod.rs (do P2-10 them truong dung chung). Thu go truong -> lam hong ac-daemon p2_10_wiring_tests (E0609), da hoan tac. Sua dung goc: p2_04_port_forward_tests.rs doc relay_port bang assert_ne!(relay_port, 0). Khong them #[allow]. Sau sua: new_distinct=0; p2_04 6 passed; p2_10_wiring 5 passed.

## Chua chung minh duoc / can con nguoi
- Con loi clippy baseline (expect_used trong test, disallowed_methods, type_complexity x7) - ACCEPTED_BASELINE, khong sua trong pham vi nay.
- Termux khong co tren RF8M718CK6F va emulator-5554; khong con container Docker test.
- Quet secret: cac chuoi khop mau (khoa mau AWS trong tai lieu, tieu de PEM trong chuoi test) nam trong log diff rustfmt/clippy cua test fixture, khong co than khoa that. Trong G-FULL-FINAL-2 cac chuoi nay da duoc thay bang [REDACTED-FIXTURE]; log cu o .agent/evidence/BUG-*/ giu nguyen (da commit tu truoc).
