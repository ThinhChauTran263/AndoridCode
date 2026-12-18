# TEST_CHANGED (P3-05)

Ly do chung: quyet dinh D-021 C6 (Cloud Sandbox hoan v1, P3-02 DROPPED: giu trait, khong provider, UI an) va C1 (AVF hoan v1, hien thi Unavailable kem ly do). Day la sua test THEO quyet dinh, khong phai noi long assertion de pass.

1. android/app/src/testPlay/java/dev/androidcode/app/flavor/PlayRuntimeHiddenTest.kt
   - cloud_sandbox chuyen tu tap hien thi sang tap an (hiddenKinds); tap hien thi con instant, avf_linux, remote_ssh.
   - Ly do: C6/C1 - VISIBLE_RUNTIME_KINDS khong con cloud_sandbox.

2. rust/crates/ac-daemon/tests/p2_09_runtime_settings_tests.rs
   - Test sideload_reports_real_status_proot_unavailable_avf_matches_backend: AVF khong con phan anh ExecutionBackend::status() ma luon `unavailable` kem ly do (C1).
   - Them assertion: play/sideload khong chua cloud_sandbox.
   - Ly do: C1 (AVF Unavailable + ly do) va C6 (an Cloud).
