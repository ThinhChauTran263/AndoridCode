# P4-01 — pack_installer: journal + rollback + backup + 2 khoa + PrefixMismatch + refcount (REPORT)

Nhanh `swarm/p4-01` (tach tu `551280d8`). Trang thai: **DONE theo DoD**; cac muc ngoai DoD ghi o muc 4.

## 0. Ghi chu trung thuc ve nguon goc
Agent con ban dau viet code va test, chay RED (`red.log`, exit 101) roi dung lai: khong co GREEN, khong commit, khong bao cao. Supervisor da (1) chay GREEN lan dau tren code chua doi (`green-attempt1.log`, 11/11), (2) tu kiem code (grep stub/unwrap, doc khoa/journal), (3) chay `rustfmt` len dung cac file moi cua task nay (khong sua logic), (4) chay G-FAST va viet bao cao nay. Khong co thay doi logic nao ngoai `rustfmt`.

## 1. Tom tat
Module moi `ac_backend::pack_installer::{AtomicPackInstaller, PackKeys, ...}` (5 file: `extract`, `installer`, `keys`, `store`, `types`), `pack_installer.rs` cu chi them 13 dong `mod`/`pub use`; `PackInstaller` cu khong doi (I-9).
- **Journal + backup + rollback:** `journal.json` ghi (temp + fsync + rename) tai moi pha; crash truoc `Committed` -> lan khoi dong sau `recover()` dua prefix ve DUNG trang thai truoc do (hoac rong neu cai moi). `InstallHooks::after_phase` chen loi sau tung pha de test; san xuat dung `NoHooks`.
- **2 khoa:** `PackKeys::new(current, Some(next))`, `verify_strict`, tra `KeySlot::{Current,Next}`; chu ky sai bi tu choi TRUOC khi giai nen.
- **PrefixMismatch:** pack da ky dung nhung `prefix` khong khop `applicationId` van bi tu choi.
- **User phu / work profile:** `android_user_id != 0` -> `SecondaryUser { user_id }`, tu choi.
- **Giai nen an toan:** chan path traversal (rollback), SHA-256 kiem truoc khi dung.
- **Refcount file chung:** file trung giua cac pack duoc dem tham chieu; noi dung xung dot bi tu choi.

## 2. Lenh + exit
| Buoc | File | Exit |
|---|---|---|
| RED `cargo test -p ac-backend --test p4_01_pack_installer_tests` | `red.log` | 101 |
| GREEN lan 1 (11 test, code chua doi) | `green-attempt1.log` | 0 |
| G-FAST `cargo test -p ac-backend -- --test-threads=1` (47 test) | `gfast-test.log` | 0 |
| clippy `ac-backend --all-targets`: 0 loi o file P4-01 va `pack_installer.rs` | `clippy-ac-backend.log` | 101 (loi co san o 6 file test khac) |
| fmt-regressions | `fmt-regressions.log` | 0 |
| anti-fake | `anti-fake.log` | 0 |

11 test: cai thanh cong khong de lai journal/staging; crash sau MOI pha ve dung trang thai cu hoac da commit; crash khi cai moi ve prefix rong va tu phuc hoi; chu ky sai; archive bi sua (SHA-256); khoa `next`; `PrefixMismatch`; user phu; path traversal; refcount; xung dot noi dung file chung.

## 3. Tu ra soat I-1..I-11
I-1/I-2/I-3/I-11: khong chạm android, manifest, `.so`, flavor. I-4: khoa trong test sinh ngau nhien, khong luu. I-6: path traversal bi chan va rollback. I-7: SHA-256 + chu ky truoc khi dung. I-9: `PackInstaller` cu giu nguyen. Luat 2.3/2.4: khong `#[ignore]`, khong `allow(clippy)`, khong `todo!`; chi co 1 `panic!` trong helper test `tests/p4_01_common/mod.rs` (anti-fake PASS).

## 4. Chua lam / ngoai DoD (khong gia DONE)
1. **Chua noi day:** `AtomicPackInstaller` chua co caller. Handler daemon `pack_install` van dung `PackInstaller` cu. Can noi vao `ac-daemon/handlers.rs` va `backends.rs` (khong thuoc quyen file cua task nay).
2. **Chua co kiem dung luong trong >= 2x `uncompressed_size`** (Thiet ke 2.2). **Chua giai quyet `depends`** (chi kiem token `abi`). **Chua tai `Range`/resume**, **chua chay smoke test** (`node --version`) sau khi doi `usr/`.
3. **Chua co `Process.myUserHandle()` phia Kotlin:** Rust nhan `android_user_id` do caller truyen; ben goi phai lay gia tri that.
4. Khong chay tren thiet bi that: viec "cai 3 pack tren may sach, kill giua chung" la nghiem thu Dot 4 (`P4-05`, dang khoa).

## 5. De xuat cho supervisor
`tasks.yaml` P4-01 -> DONE (DoD) voi `flags: [WIRING_PENDING]`; `HANDOFF.md`: viec noi day + 4 muc o phan 4.
