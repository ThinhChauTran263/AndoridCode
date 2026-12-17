# BUG-8 (S2) - noi P4-01 AtomicPackInstaller vao daemon, thay PackInstaller cu (REPORT)

Nhanh `swarm/bug8` (tach tu HEAD cua `runtime-4-tier`, commit docs D-021). Worktree: `.worktrees/swarm-bug8`.
Khong sua: tasks.yaml, STATE.md, HANDOFF.md, DECISIONS.md, LOG.md, worktree runtime-4-tier, repo goc.

## root_cause
RPC `PackInstall` trong `ac-daemon/src/handlers.rs` (khoang 363 dong, `resolve_pack_public_key` .. truoc `handle_provider_catalog`) van goi `ac_backend::PackInstaller` cu (installer phang, khong journal). Installer moi P4-01 (`ac-backend/src/pack_installer/`, `AtomicPackInstaller`: journal, rollback, backup, 2 khoa, PrefixMismatch, refcount) chi co test rieng, khong co caller nao trong daemon (WIRING_PENDING). Duong chay that cung thieu: kiem dung luong truoc khi tai, giai `depends` theo thu tu + phat hien vong, Range/resume voi tep `.part`, kiem SHA-256 truoc khi dung.

## viec da lam
1. Test do truoc: `crates/ac-daemon/tests/bug_8_pack_wiring_tests.rs` (9 test end-to-end, daemon RPC that + server HTTP cuc bo dung trong test, ho tro Range). Chay tren code cu -> `before.log` (9/9 FAILED, exit 101; panic o assert ma loi/stage `installed`, khong phai loi harness).
2. Module moi `crates/ac-daemon/src/pack_flow.rs` (868 dong): parse catalog, verify chu ky descriptor + meta (Ed25519, khoa chinh/khoa ke tiep), `resolve_plan` (depends theo thu tu, `DEPENDENCY_CYCLE`, `MISSING_DEPENDENCY`, `PACK_NOT_FOUND`), `ensure_space` (`INSUFFICIENT_STORAGE`, chay truoc moi lan tai), tai HTTP voi Range/resume + kiem tep `.part` (`DOWNLOAD_RESTART`, `DOWNLOAD_SIZE_MISMATCH`, `DOWNLOAD_INTERRUPTED`), SHA-256 tep da tai truoc khi dua cho installer (I-7), roi `AtomicPackInstaller` cai tung pack theo thu tu. Anh xa loi `PackInstallError` -> ma loi RPC.
3. `handlers.rs`: cat handler cu (-~370 dong), handler `PackInstall` moi goi `pack_flow`; `lib.rs`: `pub mod pack_flow` + `pack_install_lock` (tokio Mutex) tuan tu hoa cac RPC cai dat (khong dung chung journal/`.part`).
4. Chuyen caller cu truoc khi xoa (I-9): `wiring_upgrade_tests.rs` va `kiri_and_daemon_bugs_tests.rs` doi sang descriptor da ky that qua helper moi `tests/pack_wire_common/mod.rs`. Assert goc giu nguyen (cai thanh cong, `Ed25519`, `mismatch`).
5. Xoa installer cu: `PackInstaller`, `PackManifest`, `PackInstallOutcome` khoi `ac-backend` (`pack_installer.rs` chi con re-export module moi; bo re-export trong `lib.rs`). Hai test cua `PackInstaller` trong `ac-backend/tests/pack_installer_tests.rs` bi bo vi code duoc test da bi xoa (khong phai sua cho qua); test env scrubber khong lien quan giu nguyen. Co the doi chieu: `p4_01_pack_installer_tests.rs` + `bug_8_pack_wiring_tests.rs` thay the phan tac dung.
6. Grep chung minh het caller cu: `grep-old-callers.log` (chi con 2 dong comment), va ban code-only (loai comment) exit=1 = khong con tham chieu.

## test end-to-end chung minh (cho agent chinh go WIRING_PENDING)
Tat ca trong `crates/ac-daemon/tests/bug_8_pack_wiring_tests.rs`, di qua daemon RPC that:
- `rpc_downloads_over_http_verifies_and_installs` - tai HTTP, verify, cai.
- `rpc_resumes_interrupted_download_with_range` - ngat giua chung roi tai tiep bang Range.
- `rpc_rejects_corrupted_partial_file_and_recovers_on_retry`, `rpc_discards_oversized_partial_file_and_downloads_fresh` - kiem tep tam.
- `rpc_rejects_insufficient_space_before_any_download` - thieu dung luong thi tu choi co ma, khong tai do.
- `rpc_blocks_archive_with_wrong_sha256` - sai SHA-256 bi chan.
- `rpc_installs_dependencies_in_order_once_each` - depends dung thu tu, moi pack mot lan.
- `rpc_detects_dependency_cycle_and_missing_dependency_without_downloading` - vong / thieu depends, khong tai.
- `rpc_rejects_unsigned_depends_tampering` - sua depends ma khong ky lai bi chan.

## lenh, exit code, log tho (PASS/FAIL theo exit code)
Moi lenh chay voi `CARGO_TARGET_DIR=C:/cargo-target-bug8 CARGO_BUILD_JOBS=2`, `cargo ... -j 2`, o `rust/`.
| Buoc | Lenh | Exit | Log |
|---|---|---|---|
| build nong | `cargo test -j 2 -p ac-daemon --no-run` (kem test moi) | 0 | `warm-build.log` |
| RED truoc khi sua | `cargo test -j 2 -p ac-daemon --test bug_8_pack_wiring_tests -- --test-threads=2` | 101 (9 FAILED) | `before.log` |
| GREEN day du | `cargo test -j 2 -p ac-daemon -p ac-backend -- --test-threads=2` | 0 | `after.log` |
| GREEN sau rustfmt cuoi | `cargo test -j 2 -p ac-daemon --test bug_8_pack_wiring_tests --test wiring_upgrade_tests --test kiri_and_daemon_bugs_tests -- --test-threads=2` | 0 (9 + 4 + 3 pass) | `final-after-fmt.log` |
| clippy | `cargo clippy -j 2 -p ac-daemon -p ac-backend --all-targets --message-format short` | 0 | `clippy-full.log` |
| fmt | `rustfmt --check --edition 2021 --config skip_children=true <tung file>` (10 file) | 0 het | `fmt-final2.log` |
| grep caller cu | `grep -rnE 'PackInstaller\|PackManifest\|PackInstallOutcome\|install_from_archive'` | xem tren | `grep-old-callers.log` |

Ghi chu: `after.log` chay truoc lan `rustfmt` cuoi cua `pack_flow.rs` va `handlers.rs` (chi doi khoang trang); `final-after-fmt.log` chay lai sau do cho 3 file test lien quan. `fmt-before-fix.log`, `fmt-after.log`, `fmt-final.log` la log trung gian: `rustfmt --check` theo duong dan file di theo `mod` nen bao ca file khac cua crate (connectors_manager, plugin_marketplace, ... khong thuoc pham vi); da thay bang kiem tra tung file voi `skip_children=true` (`fmt-final2.log`, exit 0 het).

## clippy
Chay KHONG co `-D warnings` (muc tieu cua workspace da co baseline loi; lenh goc tren crate khac bi chan boi baseline C11). Ket qua doi chieu: 0 canh bao trong file moi/sua phan code san xuat: `pack_flow.rs`, `bug_8_pack_wiring_tests.rs`, `pack_wire_common/mod.rs`, `handlers.rs`, `ac-daemon/src/lib.rs`, `ac-backend/src/pack_installer.rs`, `ac-backend/src/lib.rs`. Canh bao con lai nam trong file test cu (`wiring_upgrade_tests.rs`, `kiri_and_daemon_bugs_tests.rs`, `pack_installer_tests.rs`), toan bo la lint `expect()` co san tu truoc (khong them dong `expect` moi cho code duoc doi; doi chieu so luong voi HEAD chua thuc hien, xem co con lai).

## co con lai / chua xong
- Chua chay `cargo clippy -- -D warnings` dung nghia; chi chay clippy thuong va loc theo file. Can agent chinh/nguoi ke tiep doi chieu baseline 445 neu muon xac nhan bang so.
- Chua doi chieu so canh bao `expect()` cua 3 file test cu voi HEAD (chi dua tren viec khong them lenh moi).
- Chua chay toan workspace (`cargo test --workspace`), chi `ac-daemon` + `ac-backend`; cac crate khac khong dung `PackInstaller` (grep `crates`: khong con tham chieu).
- Duong dan RPC chua kiem tren thiet bi Android that / pack that; chi test voi server HTTP cuc bo, tep tar.zst nho.
- Cac bien moi truong khoa: `ANDROIDCODE_PACK_PUBKEY_HEX`, `ANDROIDCODE_PACK_PUBKEY_NEXT_HEX` (khoa chi doc tu env/tep, khong co secret trong code/log - I-4).
- tasks.yaml: WIRING_PENDING cua P4-01 chua bo (agent chinh lam).

## de xuat decision
- Cho phep agent chinh danh dau P4-01 wiring xong dua tren 9 test `bug_8_pack_wiring_tests` (green) + grep het caller cu.
- Ghi vao DECISIONS: `PackInstaller` cu da xoa; hai test cu cua no duoc thay boi test P4-01 va BUG-8 (khong phai bo qua).
- Neu muon, mo task rieng cho clippy baseline `expect()` trong test cu.
