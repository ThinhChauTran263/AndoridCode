# Self-Review Invariant Checklist — P1-01

- [x] I-1: Play APK compliance PASS (`check-play-compliance.log`, 0 violations).
- [x] I-2: No Termux permission/queries added outside `src/sideload/AndroidManifest.xml`.
- [x] I-3: `verify-16kb.ps1` PASS 4/4 ELF after `cargo ndk` rebuild.
- [x] I-4: Zero secrets in diff (`check-anti-fake.log`, 0 violations).
- [x] I-5: Added `WorkspaceFs` trait & `LocalFs` / `UnavailableWorkspaceFs`; remote backends fail closed via `UnavailableWorkspaceFs`.
- [x] I-6: `WsPath` enforces relative normalization, rejects `..` escape, absolute/drive paths, NUL bytes, and symlink escape.
- [x] I-7: N/A (no network downloads in P1-01).
- [x] I-8: N/A (SSH in P2-01).
- [x] I-9: All 5 legacy `ExecutionBackend` methods preserved; `cargo check --workspace --tests` PASS across all 18 crates.
- [x] I-10: `BackendKind::LocalKiri` marked `#[deprecated]`, `status()` returns `Unavailable`, `BackendRouter::resolve` always rejects it and never redirects `LocalPack`/`AvfLinux` to it.
- [x] I-11: `applicationId`, flavor names, `targetSdk`, signing keys untouched.
- [x] Law 2.2: 2 stale `LocalKiri` tests updated per `DECISIONS.md` (D-002), flagged `TEST_CHANGED`.
- [x] Law 2.3/2.4: `check-anti-fake.ps1` scanned 19 files — 0 violations.
