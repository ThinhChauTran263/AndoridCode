# P3-04 — Local-first + Sync — REPORT

Nhánh: `swarm/p3-04` (tách từ `551280d8`). Trạng thái: **DONE (chờ main merge)**.

## Tóm tắt

Module mới `ac_backend::sync` đồng bộ workspace trên thiết bị (local-first) với host qua **diff ba chiều theo SHA-256**:
hash local (đọc qua `WorkspaceFs`) so với hash host (lệnh `sha256sum`/`shasum` theo lô qua `SshCore`) so với manifest
baseline trên thiết bị (`.androidcode/sync-manifest.json`). Chỉ file thay đổi mới được chuyển, đọc/ghi hai đầu đều đi qua
`WorkspaceFs` (`LocalFs` / `SftpFs`), mọi đường dẫn là `WsPath`.

- **Loại trừ**: `node_modules`, `target`, `.venv`, `dist` (ở mọi độ sâu, so khớp đúng tên thành phần — `targets/`, `distance.txt` vẫn sync),
  tiền tố `.git/objects`, manifest và mọi bản `*.conflict-<ts>` (không bao giờ rời thiết bị).
- **Xung đột** (cả hai phía đổi so với baseline, hoặc cùng tạo mới với nội dung khác, hoặc local sửa trong khi host xóa):
  bản host được giữ nguyên, byte local được lưu thành `<path>.conflict-<unix_ms>` trên thiết bị, rồi thiết bị nhận trạng thái host.
  Không bao giờ ghi đè host khi xung đột.
- **Xóa**: xóa ở một phía và phía kia không đổi → xóa phía kia; local xóa nhưng host sửa → Pull (host thắng).
- **Hash host theo lô**: probe `command -v sha256sum` rồi `shasum` trước khi dùng (lỗi rõ ràng nếu không có cái nào);
  mỗi lô ≤ 256 file / 64 KiB tham số, lệnh `cd <root> || exit <mã>; sha256sum ./a ./b ...`, mọi thành phần escape bằng `shell_escape`.
  Parser hỗ trợ dạng text, binary (`*`), và tên file escape (`\\`, `\n`) của GNU coreutils.

## File đổi

- `rust/crates/ac-backend/src/lib.rs` — chỉ thêm `pub mod sync;`
- `rust/crates/ac-backend/src/sync/mod.rs` (124) — hằng số, `is_excluded`, `SyncAction`, `plan_sync` (logic thuần)
- `rust/crates/ac-backend/src/sync/engine.rs` (202) — `sync_local_first`, `SyncReport`, `SyncConflict`, `SyncError`, xử lý xung đột
- `rust/crates/ac-backend/src/sync/host_hash.rs` (235) — trait `HostHasher`, `SshSha256Hasher`, `parse_sha256sum_output`
- `rust/crates/ac-backend/src/sync/manifest.rs` (63) — load/save manifest (ghi `write_atomic`)
- `rust/crates/ac-backend/tests/p3_04_sync_tests.rs` (208) — 2 test tích hợp Docker sshd THẬT
- `rust/crates/ac-backend/tests/p3_04_sync_unit_tests.rs` (117) — 3 test logic thuần
- `.agent/evidence/P3-04/*` — log + exit code

Không thêm dependency (dùng `sha2`, `hex`, `serde_json`, `thiserror` đã có). Không chạm `backends.rs`, `ssh/session.rs`, `ac-agent`, `ac-tools`.

## Test tích hợp (Docker `ac-test-sshd`, `127.0.0.1:22229`, `ANDROIDCODE_TEST_SSH_REQUIRED=1`)

- `live_local_first_pushes_sha256_diff_and_skips_excluded_dirs`: đẩy lần đầu đúng 3 file; kiểm trên host `test ! -e` cho
  `node_modules`, `pkg/node_modules`, `target`, `.venv`, `dist`, `.git`, `.androidcode`; lần 2 không chuyển gì (`unchanged=3`,
  `host_hasher=sha256sum`, `host_hash_batches>=1`); lần 3: sửa local **cùng kích thước khác byte** → chỉ hash phát hiện → Push,
  sửa host → Pull, xóa local → xóa host.
- `live_conflict_keeps_host_and_saves_local_conflict_copy`: hai phía cùng sửa `a.txt` → `pushed` rỗng, host vẫn `host edit`
  (kiểm bằng `grep -qx` trên host), local nhận `host edit`, `a.txt.conflict-<ts>` chứa `local edit`; sync tiếp theo không
  đẩy bản conflict lên host và host vẫn giữ nguyên.
- Thư mục remote `ac-p3-04-<tag>-<nanos>`, dọn bằng `rm -rf` cuối mỗi test. Không dừng/cấu hình lại container.

## Lệnh + exit code (log thô trong thư mục này)

| Bước | Lệnh | Exit | Log |
|---|---|---|---|
| Red | `cargo test -p ac-backend --test p3_04_sync_tests` (trước khi có module) | 101 (`E0432 unresolved import ac_backend::sync`) | `red.log`, `red.exit` |
| Green | `cargo test -p ac-backend --test p3_04_sync_tests --test p3_04_sync_unit_tests` | 0 (2 + 3 passed) | `green.log`, `green.exit` |
| G-FAST test | `cargo test -p ac-backend` (env SSH thật) | 0 | `gfast-test.log`, `gfast-test.exit` |
| G-FAST clippy | `cargo clippy -p ac-backend --all-targets -- -D warnings` | 101 | `gfast-clippy.log`, `gfast-clippy.exit` |
| Baseline clippy | cùng lệnh trên cây `git archive 551280d8` | 101 | `baseline-clippy-551280d8.log/.exit` |
| So sánh set lỗi | chuẩn hóa `lỗi @ file:dòng:cột`, `comm -13` | baseline 148 = P3-04 148, **mới 0** | `clippy-set-*.txt` |
| fmt | `powershell ... scripts/check-fmt-regressions.ps1` | 0 (PASS, 0 drift mới) | `gfast-fmt.log/.exit` |
| Chống stub | grep diff `todo!|unimplemented!|#[ignore]|allow(clippy|TODO|FIXME|.unwrap()` | 1 (không khớp) | `stub-grep.log/.exit` |

Clippy đỏ là lỗi có từ trước (`expect_used` trong `p2_02_sftp_fs_tests.rs`, `ssh_core_tests.rs`, `kiri_router_e2e_tests.rs`,
`pack_installer_tests.rs`, ...). Code và test P3-04 có **0** cảnh báo clippy (test dùng `Result` + `?`, không `expect`).

## Tự rà bất biến

- I-1/I-2/I-3/I-11: không chạm Android manifest, `.so`, flavor, applicationId — N/A, đạt.
- I-4: không ghi secret; test chỉ dùng đường dẫn key qua env, key nhập vào `EncryptedSshKeyStore` trong tempdir; log không chứa key.
- I-5: mọi đọc/ghi/xóa/liệt kê file workspace hai đầu qua `WorkspaceFs`. **Lưu ý**: lệnh hash host chạy qua `SshCore::exec`
  (theo chỉ dẫn task), không qua `ExecutionBackend::spawn()`. Lệnh chỉ đọc, cố định, escape đủ. Đề xuất ghi vào allowlist nhóm (b) — xem bên dưới.
- I-6: mọi path là `WsPath`; manifest được parse lại qua `WsPath::parse` khi load; bỏ qua symlink khi liệt kê.
- I-7: không tải gì từ mạng — N/A.
- I-8: test dùng `HostKeyPolicy::Strict` với key đã pin; module không có đường bỏ qua host key.
- I-9: không đổi trait `ExecutionBackend` hay caller nào.
- I-10: không chạm router.

## Đề xuất cập nhật (main thực hiện)

- `.agent/tasks.yaml` P3-04: `status: DONE`, `attempts: 1`, `evidence: [.agent/evidence/P3-04/]`, `commits: [<SHA commit này>]`.
- `DECISIONS.md`: (1) chính sách xung đột host-first + `.conflict-<unix_ms>` chỉ trên thiết bị; (2) manifest baseline
  `.androidcode/sync-manifest.json` v1 chỉ ở thiết bị; (3) thêm "hash host theo lô qua `SshCore::exec`" vào allowlist (b) của I-5.
- `LOG.md` / `STATE.md` / `HANDOFF.md`: P3-04 xong; P3-05 (nghiệm thu Đợt 3) còn chờ P3-01..P3-03.

## Việc nối dây còn cần (ngoài phạm vi swarm này)

1. Đọc `SyncMode` từ `runtime_config.rs` và gọi `sync_local_first(&LocalFs, &SftpFs, &SshSha256Hasher)` trước khi spawn lệnh
   trên host (và sau khi lệnh xong để Pull) trong lớp backend/router — cần sửa `backends.rs` (không thuộc quyền swarm này).
2. UI: hiển thị `SyncReport.conflicts` (đường dẫn + bản `.conflict-<ts>`) để người dùng merge tay.
3. Agent tool (`ac-agent`/`ac-tools`) gọi sync thủ công nếu cần.

## Giới hạn đã biết

- Hash local đọc toàn bộ file mỗi lượt (chưa có cache theo mtime/size) — chậm với repo lớn; có thể thêm sau.
- Một lượt sync không phải giao dịch: lỗi giữa chừng để lại manifest cũ, lượt sau tính lại diff (an toàn vì baseline chưa cập nhật,
  nhưng có thể sinh xung đột giả cho file đã chuyển xong — host vẫn thắng, bản local vẫn được giữ).
- Không đồng bộ thư mục rỗng, symlink, quyền file.
