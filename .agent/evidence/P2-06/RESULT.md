# P2-06 ProotLinuxBackend (Tier 2A, sideload only) - RESULT

Flag: EMULATOR_ACCEPTED (human decision T2A = GO CO DIEU KIEN).

## Done
- rust/crates/ac-backend/src/proot.rs: ProotLinuxBackend, ProotLayout::launch (Design C.1 argv/env), fake /proc x5,
  ac-setup-debian.sh (C.2), ac-install (SHA-256 verified tarballs), PROOT_NO_SECCOMP fallback, Play fails closed.
- router.rs: BackendKind::ProotLinux resolves only after set_proot_linux(Some(..)); lib.rs: pub mod proot.
- android/app/src/sideload/jniLibs/{arm64-v8a,x86_64}: libproot, libproot-loader, libtalloc, libandroid-shmem (sha256 in jnilibs.sha256).
- scripts/check-play-compliance.ps1: removed the P2-06 lock on src/sideload/jniLibs; Play APK ban on libproot*/libtalloc* kept.

## Gates (exit codes)
- RED before impl: red-before-impl.log; GREEN: p2_06_proot_linux_tests 14/14 (exit 0)
- cargo fmt --check 0; clippy -p ac-backend --lib -D warnings 0; clippy p2_06 test target 0; cargo test -p ac-backend 0
  (note: clippy --all-targets fails on pre-existing expect_used in ssh_core_tests, baseline issue, not this task)
- verify-16kb sideload jniLibs 0 (8/8 ELF); verify-16kb APKs 0 (12/12); gradle assembleSideloadDebug+assemblePlayDebug 0
- check-play-compliance (play debug APK) 0; check-invariants 0; check-anti-fake 0; script self-tests 0/0
- Play APK contains no libproot*/libtalloc*/libandroid-shmem (grep exit 1); sideload APK contains all 8.

## Risks (EMULATOR_ACCEPTED)
- arm64 on a real 16KB device NOT tried; x86_64 libs validated on AVD only. Rootfs arm64 (64KB-aligned) untested on 16KB hardware.
- On-device PRoot launch of Debian rootfs not executed in this task; covered by unit tests of argv/env only.
