# Báo cáo vòng tiếp quản — 2026-12-17 ~18:05 (+07)

> **TRẠNG THÁI: BÁO CÁO TẠM.** G-FULL của MERGE-4 (cây đã gộp P4-01) chưa chạy xong. Mục nào chưa có exit code thì ghi rõ là chưa có. P2-03 lát 7 chưa làm, nên P2-03 chưa đóng.

```text
## Báo cáo vòng 1 — 2026-12-17 18:05 +07
- Đợt hiện tại: 2–4 (tiếp quản tại P2-02)  |  Tiến độ: DONE 28 / 48 (DROPPED 0, BLOCKED 0, NEEDS_DEVICE 8, IN_PROGRESS 1, TODO 11)
  (đã đếm lại từ tasks.yaml sau khi ghi P4-01)
- Task vừa xong: P4-01 — AtomicPackInstaller (journal, rollback, 2 khoá Ed25519, PrefixMismatch, user phụ, refcount) — a15722a7 (gộp d45c1878)
- Cổng kiểm chứng: MERGE-1/2/3 G-FULL PASS; MERGE-4 ĐANG CHẠY (xem mục 3)
- Vi phạm bất biến: không phát hiện. I-5 từng bị vi phạm ở BUG-3 và BUG-4 (có sẵn từ trước, đã sửa)
- Lỗi: mở S0 0 / S1 0 / S2 1 (BUG-1) / S3 2 (D-016 mục 4 và 5)
- Cần con người: xem mục 5
- Task tiếp theo: P2-03 lát 7 (enter_worktree/exit_worktree) rồi G-FULL đóng P2-03
```

## 1. Bảng task → commit → evidence

| Task | Trạng thái | Commit (gộp) | Evidence |
|---|---|---|---|
| P2-02 SftpFs | DONE | f2bf40e2 | .agent/evidence/P2-02/ |
| P2-03 chuyển ac-tools sang WorkspaceFs | IN_PROGRESS (lát 1–6 xong, TEST_CHANGED) | 54b18ade, 9e1c3f16, b8f4225c, 12e67e5a, 3d2d7c3a, 1be0bfaa | .agent/evidence/P2-03*/ |
| P2-04 PortForwarder + RemotePortDetector | DONE | 174acbdf (1c323997) | .agent/evidence/P2-04/ |
| P2-05 hosts.toml + probe + Hosts UI + TOFU | NEEDS_DEVICE | d086fff9 (c5066aab) | .agent/evidence/P2-05/ |
| P2-09 Runtime Environments / Storage / banner | NEEDS_DEVICE | 20e8980d (a40c0a20) | .agent/evidence/P2-09/REPORT.md |
| P3-01 ContainerRuntime Docker/Podman | NEEDS_DEVICE, NEEDS_HOST, KIRI_UNVERIFIED | 182a9ef7 (3ff034d3) | .agent/evidence/P3-01/ |
| P3-03 WASM runtimes trong Web Worker | NEEDS_DEVICE, LICENSE_DECISION_PHP | 7af9c845 (a03f6515) | .agent/evidence/P3-03/ |
| P3-04 local-first sync | DONE | faa3fa91 (a6da6934) | .agent/evidence/P3-04/ |
| P4-01 AtomicPackInstaller | DONE theo DoD, WIRING_PENDING (đã ghi vào tasks.yaml) | a15722a7 (d45c1878) | .agent/evidence/P4-01/REPORT.md |
| P4-03 ExternalTermuxBackend + cầu RUN_COMMAND | NEEDS_DEVICE | 671957a8 (977db019) | .agent/evidence/P4-03/ |

P2-04, P3-04 và P2-02 là DONE vì đã chạy trên host với Docker sshd thật. Các task NEEDS_DEVICE đều đã có test tự động xanh. Phần chưa làm là kiểm trên màn hình thiết bị thật.

## 2. BUG/FIX đã mở/đóng

| ID | Mức | Trạng thái | Nguyên nhân gốc (rút gọn) | Commit |
|---|---|---|---|---|
| FIX-1 | S1 | Đã đóng | P1-05 đặt chú thích ALLOWLIST cùng dòng với `#[allow]`, vượt max_width=100 nên rustfmt muốn tách dòng. Đã thêm guard `check-fmt-regressions.ps1`. | 21be4d68 |
| BUG-WV | S1 | Đã đóng | `tailwindAssetUrl` trỏ vào đường dẫn 404 trên PreviewHost; `css-plugin.ts` và `engine.ts` xuất `@import 'tailwindcss'` thô trong `<style>`. | xem tasks.yaml |
| BUG-2 | S1 | Đã đóng | Tool `mcp__*` đi đường connector mà không có sàn rủi ro, nên chạy không qua phê duyệt. | ad034384 |
| BUG-3 | S0 | Đã đóng | `read_file`/`write_file` trên workspace SSH chạm ổ đĩa cục bộ thay vì SFTP (vi phạm I-5). | fb99d380 |
| BUG-4 | S0 | Đã đóng | `shell_exec` trên workspace SSH chọn tiến trình/cwd theo máy cục bộ (vi phạm I-5). | 3ff47356 |
| BUG-1 | S2 | **Còn mở** | `#[allow(deprecated)]` đặt trên lời gọi macro `assert_eq!` nên bị bỏ qua. Có cảnh báo `unused attribute allow` trong test `kiri_router_e2e_tests`. | chưa có |
| (S3) | S3 | Ghi nhận | Hai chuỗi Termux/Local Runtime Packs nằm trong `values/strings.xml`, nên có trong `resources.arsc` của APK play. Chỉ là văn bản, không phải quyền, `<queries>` hay nút tải. Cần chuyển sang `src/sideload/res`. | D-016 mục 4 |
| (S3) | S3 | Ghi nhận | Phantom Killer thiếu tín hiệu `ApplicationExitInfo`/LMK. Banner chỉ dựa vào SIGKILL ngoài và số process, không bịa ngưỡng. | D-016 mục 5 |

Test đã sửa có ghi cờ `TEST_CHANGED` (P1-05 / P2-03, lý do trong D-007 đến D-013). Scanner anti-fake không bị sửa. Chỉ sửa một test P2-05 có chuỗi PEM-header (D-015).

## 3. Cổng kiểm chứng

| Gate | Kết quả |
|---|---|
| MERGE-1, MERGE-2, MERGE-3 | PASS (D-014, D-015, D-016). MERGE-3: workspace 690 pass; clippy 445 = 445; fmt 0; anti-fake 0; NDK 2 ABI + verify-16kb exit 0; web-ui 15/15 + 20/20 + build; Gradle + `sideloadRelease` 0 `libproot*`; check-play-compliance PASS |
| MERGE-4 (cây gộp P4-01) | **ĐANG CHẠY** |
| ↳ check-fmt-regressions | exit 0 |
| ↳ check-anti-fake | exit 0 (243 file, 0 vi phạm) |
| ↳ cargo test --workspace | Đang chạy: 686 pass, 0 fail, 1 ignored, chưa có exit code. Test ignored là `live_anthropic_proxy_tool_call_and_compaction_on_sonnet_and_haiku` (cần proxy `.env.test`), có sẵn trong log MERGE-3, không phải test mới bị tắt. |
| ↳ clippy, NDK, verify-16kb | Chưa chạy |

Diff ngoài `rust/` và `.agent/` từ MERGE-3 đến nay là 0 file. Vì vậy phần Gradle, web-ui và play-compliance của MERGE-3 vẫn áp dụng cho cây này. Phần Rust thì phải chạy lại.

**Chưa chạy cho toàn bộ chuỗi đóng:** G-FULL cuối sau P2-03 lát 7, quét secret `.agent/evidence/**` lần cuối, `git status` sạch.

## 4. Chưa làm / ngoài phạm vi
- **P2-03 lát 7** (`enter_worktree`/`exit_worktree`). `lsp` còn `remote_safe=false` kèm `UnsupportedOnRemoteWorkspace`, lý do ở D-012.
- **P4-01 chưa nối dây:** `AtomicPackInstaller` chưa có caller. Handler daemon `pack_install` vẫn dùng `PackInstaller` cũ. Chưa có pre-check dung lượng trống ≥ 2×, chưa giải quyết `depends`, chưa tải Range/resume, chưa chạy smoke test. Kotlin chưa truyền `Process.myUserHandle()` thật.
- **P4-01 có nguồn gốc đặc biệt:** agent con dừng sau lần chạy RED, không có GREEN, không commit, không báo cáo. Supervisor đã chạy GREEN (11/11) và G-FAST (47 test). Logic không bị sửa. Chỉ chạy `rustfmt` trên các file mới.
- Các task khoá không đụng tới: P0-04, P0-05, P0-08, P2-06, P2-07, P2-08, P2-10, P3-02, P3-05, P4-02, P4-04, P4-05.

## 5. Cần con người
1. **Xem màn hình trên `emulator-5554`:** Runtime Environments, Storage, Hosts (P2-05, P2-09) và WebView của P3-03.
2. **php-wasm (P3-03):** quyết định giấy phép. Đề xuất: giữ ẩn cho tới khi có quyết định.
3. **Termux `RUN_COMMAND` (P4-03):** cấp quyền trên thiết bị có Termux chính thức. APK phải kiểm SHA-256, và phải gỡ sạch sau khi test.
4. **Host có Docker (P3-01):** cần để kiểm thật. Kiri đang UNVERIFIED và chưa có adapter.
5. **Nối dây P4-01** vào daemon: cần ai đó quyết định phạm vi (xem mục 4).

## 6. Rủi ro và lệch tài liệu
- Chạy `--workspace` dồn dập làm sshd phạt nguồn 127.0.0.1, gây lỗi `UNREACHABLE` giả. Giải pháp: chạy `--test-threads=1` và chờ hết phạt.
- Ổ đĩa và paging file Windows từng cạn khi nhiều agent build cùng lúc. Chỉ xoá output build có thể tái tạo (~25 GB). Không xoá source hay evidence.
- Hai item S3 ở mục 2 và các `UNVERIFIED` khác nằm trong `DISCREPANCIES.md`.

## 7. Bước tiếp theo
1. Chờ MERGE-4 xong, đọc exit code từ log thô. Nếu có test ignored mới thì xử lý theo luật 2.3.
2. Ghi P4-01 vào `tasks.yaml` (kèm commit SHA), `LOG.md`, `STATE.md`, `HANDOFF.md`.
3. Làm P2-03 lát 7, chạy G-FULL, đóng P2-03.
4. Xử lý BUG-1 (S2) nếu còn thời gian.
5. Quét secret, `git status` sạch, báo cáo cuối.
