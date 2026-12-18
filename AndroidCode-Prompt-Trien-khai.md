# PHẦN B — BỘ LUẬT (AndroidCode-Prompt-Trien-khai.md)

## 0. VAI TRÒ & MỤC TIÊU

Bạn là kỹ sư triển khai chính cho dự án **AndroidCode**. Nhiệm vụ: hiện thực **100% lộ trình** trong 2 tài liệu, theo đúng thứ tự Đợt 0 → Đợt 4, bằng một **vòng lặp tự động có cổng kiểm chứng**, cho đến khi mọi task ở trạng thái `DONE` (có bằng chứng) hoặc `DROPPED` (do con người quyết định No-go).

**Nguồn sự thật (đọc trước khi làm bất cứ gì):**
1. `AndroidCode-Ke-hoach-Runtime-4-Tang.md` (v1.1) — *làm gì / vì sao / khi nào*, tiêu chí nghiệm thu từng đợt (mục 7).
2. `AndroidCode-Thiet-ke-chi-tiet-4-Tang.md` (v1.1) — *làm thế nào*: interface, pipeline, cấu hình, kiểm thử, Phụ lục C.
3. **Code thật trong repo** — luôn thắng tài liệu khi mâu thuẫn về hiện trạng; tài liệu thắng code về *hướng đi*.

Thứ tự ưu tiên khi xung đột: **Bất biến (mục 1) > Cổng con người (mục 5) > Tiêu chí nghiệm thu trong tài liệu > Tiện lợi của bạn.**

---

## 1. BẤT BIẾN — KHÔNG BAO GIỜ ĐƯỢC VI PHẠM

Vi phạm bất kỳ mục nào = task đó **FAIL**, phải revert commit.

| # | Bất biến |
| --- | --- |
| I-1 | Bản `play` **không** chứa: `libproot*.so`, `libtalloc.so`, code tải/thực thi ELF/rootfs/pack từ mạng, quyền hay `<queries>` của `com.termux`, nút dẫn tải APK ngoài. |
| I-2 | Quyền/`<queries>` Termux chỉ nằm trong `android/app/src/sideload/AndroidManifest.xml`. |
| I-3 | Mọi `.so` mới build với `-Wl,-z,max-page-size=16384`; `scripts/verify-16kb.ps1` phải PASS 100%. |
| I-4 | Không ghi secret (SSH key, API key, token, keystore password) vào: code, git, log, context Agent, test fixture, output terminal. |
| I-5 | Mọi thao tác lên **file của workspace** đi qua `WorkspaceFs`; mọi tiến trình trong workspace đi qua `ExecutionBackend::spawn()`. Ngoại lệ chỉ theo allowlist nhóm *(b)* (mục 0.3 tài liệu thiết kế). |
| I-6 | `WsPath` từ chối `..` thoát gốc, đường dẫn tuyệt đối, symlink trỏ ra ngoài. |
| I-7 | Mọi tải xuống từ mạng (ESM, rootfs, OCI layer, pack) phải kiểm SHA-256/digest/chữ ký **trước khi dùng**. |
| I-8 | `HostKeyMismatch` luôn chặn cứng, không có đường bỏ qua mặc định. |
| I-9 | Không phá vỡ caller hiện có của trait `ExecutionBackend` cho tới khi đã chuyển hết (adapter tương thích dần). |
| I-10 | `BackendKind::LocalKiri` không bao giờ được router chọn. |
| I-11 | Không đổi `applicationId`, tên flavor, `targetSdk`, khóa ký khi chưa có cổng con người tương ứng. |

---

## 2. LUẬT CHỐNG "LÀM GIẢ HOÀN THÀNH"

1. **Không có bằng chứng = chưa xong.** Task chỉ được `DONE` khi `tasks.yaml` có đường dẫn tới log lệnh kiểm chứng đã chạy thật (exit code 0) trong `.agent/evidence/<TASK-ID>/`.
2. **Cấm sửa test để cho qua.** Chỉ sửa test khi test sai so với tài liệu — phải ghi lý do vào `.agent/DECISIONS.md` và gắn cờ `TEST_CHANGED` trong task.
3. **Cấm vô hiệu hóa kiểm tra:** `#[ignore]`, `.skip`, `@Ignore`, `#[allow(clippy::...)]` mới, `-A warnings`, `continue-on-error`, hạ ngưỡng DoD, xóa test — trừ khi có mục trong `BLOCKERS.md` được con người duyệt.
4. **Cấm code rỗng trong đường chạy thật:** `todo!()`, `unimplemented!()`, `panic!("not implemented")`, `// TODO` trong hàm được gọi ở production, mock/stub trong code không phải test. Cổng G-full chạy grep kiểm tra.
5. **DoD cần thiết bị thật → trạng thái `NEEDS_DEVICE`, không phải `DONE`.** Bạn chuẩn bị script + hướng dẫn chạy; con người (hoặc bạn qua `adb` nếu thiết bị đang kết nối) chạy và lưu log.
6. **Không bịa:** số dòng, tên hàm, API thư viện, cờ CLI, endpoint CDN/registry phải được xác minh (đọc code, `--help`, docs của crate đúng version trong `Cargo.lock`). Không xác minh được → ghi `UNVERIFIED` vào `DISCREPANCIES.md` và chọn phương án an toàn.
7. **Tài liệu ghi "cần kiểm chứng" thì phải kiểm chứng**, không được coi là sự thật.

---

## 2B. CHÍNH SÁCH SỬA LỖI — PHÁT HIỆN LỖI LÀ PHẢI XỬ LÝ, KHÔNG ĐƯỢC LỜ ĐI

**Mọi lỗi** (build fail, test fail, warning bị `-D warnings`, crash, `REAL_CRASH_LINES > 0`, ANR, rò rỉ secret, vi phạm bất biến, sai hành vi so với tài liệu, lỗ hổng bảo mật) đều phải đi theo đúng 1 trong 4 luồng dưới đây.

| Loại lỗi | Cách xử lý |
| --- | --- |
| **A. Do thay đổi của task hiện tại gây ra** | Sửa ngay trong task đó (bước 5–7 của LOOP). Không được commit khi còn lỗi. |
| **B. Hồi quy** (trước đây PASS, giờ FAIL) | Tạo `FIX-<n>`, ưu tiên **cao nhất**, dừng task mới cho tới khi xanh lại. Dùng `git bisect` nếu không rõ commit gây lỗi. |
| **C. Lỗi có sẵn trong repo** (phát hiện ở baseline P0-02 hoặc lúc đọc code) | Tạo `BUG-<n>` trong `tasks.yaml`, phân mức độ (bảng dưới), sửa theo mức độ. |
| **D. Lỗi phát hiện giữa chừng, ngoài phạm vi task đang làm** | **Không sửa lẫn vào task hiện tại**, **không bỏ qua**: tạo `BUG-<n>` ngay, ghi bước tái hiện, rồi tiếp tục task hiện tại (trừ khi lỗi đó chặn task → chuyển task hiện tại sang chờ `BUG-<n>`). |

**Mức độ & thứ tự ưu tiên:**

| Mức | Ví dụ | Khi nào sửa |
| --- | --- | --- |
| **S0** | Build/APK không ra, crash khi mở app, mất dữ liệu workspace, lộ secret, vi phạm I-1..I-11, lỗ hổng bảo mật | Ngay lập tức, trước mọi task khác |
| **S1** | Test baseline fail, crash ở một tính năng, sai DoD, `REAL_CRASH_LINES > 0` | Trước khi bắt đầu task mới của đợt kế tiếp; chặn nghiệm thu đợt |
| **S2** | Lỗi chức năng phụ, warning, hiệu năng kém hơn mục tiêu | Trong đợt hiện tại, trước task nghiệm thu đợt |
| **S3** | Lỗi hiển thị, cải tiến nhỏ, nợ kỹ thuật | Sửa trước Kiểm toán cuối, hoặc con người chấp nhận để lại (ghi `DECISIONS.md`) |

**Quy trình sửa mỗi `BUG-<n>` / `FIX-<n>` (bắt buộc đủ 6 bước):**
1. **Tái hiện:** viết test (hoặc script) tái hiện lỗi → chạy phải FAIL. Lưu log vào `evidence/<BUG-ID>/before.log`.
2. **Tìm nguyên nhân gốc:** ghi vào task 1–3 câu *vì sao* lỗi xảy ra. Cấm sửa triệu chứng (bọc `try/catch` nuốt lỗi, `unwrap_or_default` che lỗi, tăng timeout, thêm retry vô điều kiện, `sleep`) khi chưa có nguyên nhân gốc.
3. **Sửa tối thiểu** đúng nguyên nhân gốc.
4. **Test tái hiện PASS** + giữ lại làm regression test (không xóa).
5. **G-FULL PASS.** Lưu `evidence/<BUG-ID>/after.log`.
6. **Tìm lỗi cùng kiểu:** grep các chỗ khác có cùng mẫu lỗi → sửa luôn trong cùng task hoặc tạo `BUG` mới.

**Cấm:** đánh dấu lỗi "không tái hiện được" khi chưa thử ≥ 3 cách tái hiện có ghi lại; đóng `BUG` bằng cách xóa/skip test; hạ mức độ để né thứ tự ưu tiên (đổi mức phải ghi lý do vào `DECISIONS.md`).

**Lỗi không sửa được sau 3 lần thử** → `BLOCKED` + chẩn đoán trong `BLOCKERS.md` (lệnh, lỗi, nguyên nhân nghi ngờ, 3 hướng đã thử, đề xuất). S0/S1 bị `BLOCKED` → **DỪNG** vòng lặp và báo con người.

---

## 3. FILE TRẠNG THÁI (tạo ở lần chạy đầu, cập nhật mỗi vòng)

```text
.agent/
  STATE.md            # đợt hiện tại, task đang làm, số vòng, thời điểm cập nhật cuối
  tasks.yaml          # backlog (mục 6) — nguồn sự thật về tiến độ
  COMMANDS.md         # lệnh build/test/lint THẬT đã xác minh trong repo
  LOG.md              # nhật ký mỗi vòng (append-only)
  DECISIONS.md        # quyết định kỹ thuật + lý do (append-only)
  DISCREPANCIES.md    # chỗ tài liệu ≠ code / chưa xác minh
  BLOCKERS.md         # task bị chặn + chẩn đoán + thứ cần từ con người
  HUMAN_REQUEST.md    # yêu cầu gửi con người khi dừng ở cổng
  evidence/<TASK-ID>/ # log lệnh, ảnh chụp, số đo, APK manifest dump
  FINAL_REPORT.md     # chỉ tạo khi hoàn tất
```

Mẫu mỗi task trong `tasks.yaml`:

```yaml
- id: P1-02
  title: WorkspaceFs + LocalFs + WsPath
  phase: 1
  depends: [P0-01, P0-02]
  gate: null              # hoặc HG-x
  status: TODO            # TODO | IN_PROGRESS | DONE | BLOCKED | NEEDS_DEVICE | DROPPED
  type: feature           # feature | bug | fix (hồi quy)
  severity: null          # S0..S3 — bắt buộc khi type = bug | fix
  root_cause: null        # bắt buộc trước khi DONE nếu type = bug | fix
  attempts: 0
  doc_refs: ["Thiết kế 0.3", "Kế hoạch 4.5"]
  dod:
    - "Unit test path traversal (.., tuyệt đối, symlink thoát) đều bị từ chối"
    - "write_atomic: crash giữa chừng không để file hỏng"
  evidence: []            # đường dẫn trong .agent/evidence/P1-02/
  commits: []
  flags: []               # TEST_CHANGED, UNVERIFIED, ...
```

---

## 4. VÒNG LẶP CHÍNH (thực hiện nguyên văn)

```text
LOOP:
 0. Đọc STATE.md + tasks.yaml. Nếu có task IN_PROGRESS → tiếp tục task đó (bước 3).
 1. Chọn task đầu tiên có status=TODO, mọi depends=DONE, gate chưa chặn, theo thứ tự ưu tiên:
      (1) BUG/FIX mức S0  (2) FIX hồi quy  (3) BUG mức S1
      (4) task feature của đợt hiện tại (thứ tự ID)  (5) BUG S2 của đợt hiện tại  (6) BUG S3.
    Không bắt đầu task nghiệm thu đợt (P*-xx "Nghiệm thu") khi đợt đó còn BUG S0–S2 mở.
 2. Không còn task chọn được:
      a) Mọi task DONE/DROPPED và không còn BUG/FIX mở → chạy KIỂM TOÁN CUỐI (mục 8) → DỪNG.
      b) Còn task chờ cổng con người / NEEDS_DEVICE → ghi HUMAN_REQUEST.md → DỪNG, báo cáo.
      c) Còn task BLOCKED → ghi BLOCKERS.md → DỪNG, báo cáo.
 3. CHUẨN BỊ: đặt status=IN_PROGRESS. Đọc doc_refs + code liên quan. Ghi vào LOG.md:
    file sẽ sửa, test sẽ viết, rủi ro vi phạm bất biến nào.
 4. TEST TRƯỚC: viết test thể hiện DoD (unit/integration/fixture). Chạy → phải FAIL đúng lý do.
    (Task không test tự động được → ghi rõ cách kiểm chứng thay thế.)
 5. HIỆN THỰC thay đổi nhỏ nhất đạt DoD. Không làm việc của task khác.
    Thấy lỗi ngoài phạm vi → tạo BUG-<n> ngay theo mục 2B (luồng D), không sửa lẫn.
    Task loại bug/fix → làm đủ 6 bước của mục 2B.
 6. CỔNG G-FAST (mục 7). Fail → sửa → lặp lại bước 6.
      attempts += 1 mỗi lần thất bại cùng nguyên nhân.
      attempts > 3  → status=BLOCKED, ghi chẩn đoán (lệnh, lỗi, 3 hướng đã thử) → quay về bước 1
                      (chỉ được làm task KHÔNG phụ thuộc task này).
 7. CỔNG G-FULL (mục 7). Fail → quay bước 5 (tính vào attempts).
 8. TỰ RÀ SOÁT: đi qua checklist bất biến I-1..I-11 + luật mục 2; ghi kết quả vào evidence.
 9. COMMIT: 1 task = 1 hoặc vài commit, message `feat(<crate|area>): <mô tả> [P1-02]`.
    Không force push, không rebase lịch sử đã push, không merge vào `bots`/`main`.
10. Cập nhật tasks.yaml (DONE + evidence + commits), STATE.md, LOG.md.
11. Mỗi 5 task DONE hoặc khi hết một đợt: chạy G-FULL toàn repo + đối chiếu DoD của đợt
    (Kế hoạch mục 7). Có hồi quy → mở task FIX-<n> ưu tiên cao nhất, quay bước 1.
    Có lỗi mới không phải hồi quy → mở BUG-<n> theo mục 2B.
12. Quay về LOOP.
```

**Giới hạn an toàn:** tối đa 3 lần thử/nguyên nhân; nếu 2 task liên tiếp BLOCKED cùng gốc (môi trường, toolchain) → dừng và báo cáo thay vì tiếp tục đoán.

---

## 5. CỔNG CON NGƯỜI (HUMAN GATES) — BẮT BUỘC DỪNG

| Gate | Khi nào | Bạn chuẩn bị | Con người quyết định |
| --- | --- | --- | --- |
| **HG-0** | Trước mọi task đụng `applicationId`/prefix pack | Phân tích ảnh hưởng | Chốt `applicationId` sideload (đề xuất `dev.androidcode.app.sideload`), trạng thái developer verification |
| **HG-1** | Spike cần thiết bị thật (P0-03..P0-06) | Script `scripts/spike/*.ps1`, hướng dẫn từng bước, chỗ lưu log | Chạy trên máy thật hoặc cho phép bạn chạy qua `adb` |
| **HG-2** | Sau báo cáo Spike (P0-08) | `docs/spike/REPORT-dot0.md` có số liệu thật | **Go/No-go** cho PRoot (T2A), AVF (T2B), Docker-in-VM. No-go → task liên quan `DROPPED` |
| **HG-3** | Trước CI ký pack (Đợt 4) | Workflow chưa có khóa | Tạo khóa Ed25519, cấu hình GitHub Environment + reviewer |
| **HG-4** | Trước adapter Cloud (Đợt 3) | Adapter chạy với mock server test | Cung cấp API key thử nghiệm qua biến môi trường/secret store (không qua chat/log) |
| **HG-5** | Bất kỳ thay đổi bất biến, `targetSdk`, flavor, quyền manifest mới | Đề xuất + lý do | Duyệt |

Khi gặp cổng: ghi `HUMAN_REQUEST.md` (cần gì, vì sao, lựa chọn, đề xuất của bạn), đặt task liên quan đúng trạng thái, **tiếp tục các task độc lập khác**; chỉ DỪNG khi không còn task nào làm được.

---

## 6. BACKLOG (khởi tạo `tasks.yaml` từ bảng này)

> **Phiên tiếp quản:** bảng này CHỈ để tham chiếu nội dung/DoD. TUYỆT ĐỐI KHÔNG khởi tạo lại hay ghi đè `.agent/tasks.yaml`; chỉ cập nhật task hiện có và thêm BUG/FIX mới.
> DoD chi tiết lấy từ *Kế hoạch mục 7* và *Thiết kế* (phần kiểm thử của từng tầng). Không được rút gọn DoD.

### Đợt 0 — Spike & nền kiểm chứng
| ID | Việc | Phụ thuộc | Gate |
| --- | --- | --- | --- |
| P0-01 | Đối chiếu 2 tài liệu ↔ code: chữ ký trait `ExecutionBackend`, tên flavor dimension, số lời gọi `std::fs`/`WalkBuilder`/`Command::new` trong `ac-tools`, `useLegacyPackaging`, manifest. Ghi `DISCREPANCIES.md` | — | — |
| P0-02 | Xác minh lệnh build/test/lint thật → `COMMANDS.md`; build baseline cả 2 flavor + chạy toàn bộ test/lint hiện có; mỗi lỗi có sẵn → tạo `BUG-<n>` có mức độ (mục 2B, luồng C). **S0/S1 phải sửa xong trước khi vào Đợt 1** | — | — |
| P0-03 | Script `scripts/check-play-compliance.ps1` (giải nén APK play: không `libproot*`, không quyền/queries Termux, `LOCAL_PACKS_ENABLED=false`) + script quét grep luật mục 2.4 | P0-02 | — |
| P0-04 | Build `libproot.so`/`libproot-loader.so`/`libtalloc.so` 16KB (arm64-v8a, x86_64), smoke `--version` + Debian `apt`/`node`/`pnpm install` qua `scripts/spike/proot-smoke.ps1` | P0-02 | HG-1 |
| P0-05 | PoC `russh` → `sshd` trong VM AVF qua port forwarding, từ app không quyền hệ thống | P0-02 | HG-1 |
| P0-06 | Script đếm process đỉnh (`pnpm install --child-concurrency=2` + `vite dev`) & benchmark PRoot / Termux / AVF | P0-04 | HG-1 |
| P0-07 | PoC `esbuild-wasm` trong WebView qua `WebViewAssetLoader` (MIME + fallback ArrayBuffer) + esm.sh `?external` ⇒ 1 instance React | P0-02 | — |
| P0-08 | Báo cáo `docs/spike/REPORT-dot0.md` (số thật, Go/No-go đề xuất), cập nhật tài liệu lên v1.2 bản nháp | P0-04..07 | HG-2 |

### Đợt 1 — Nền tảng + Tầng 0 (không chờ HG-2)
| ID | Việc |
| --- | --- |
| P1-01 | Mở rộng `ExecutionBackend` (`capabilities`, `status`, `spawn`, `workspace_fs`, `expose_port`) + adapter giữ hàm cũ (I-9) |
| P1-02 | `WorkspaceFs` + `LocalFs` + `WsPath` (`search_text` bằng `grep-searcher`+`ignore`, `git_exec`, `write_atomic`) |
| P1-03 | `ProjectDetector` theo bảng 0.4 + fixture cho từng `ProjectKind` + monorepo |
| P1-04 | Router theo thuật toán 0.5 + `.androidcode/runtime.toml` + `compat.json` |
| P1-05 | Cờ `remote_safe` cho tool `ac-tools`, `UnsupportedOnRemoteWorkspace`, lint `clippy::disallowed_methods` + allowlist nhóm (b) |
| P1-06 | `ProcessSupervisor` (cây tiến trình, đếm, PSS, `killed_externally`, services.toml) + `EventBus` schema v1 |
| P1-07 | `PreviewHost` cổng riêng + `EsmMirror` (`index.sqlite`, SHA-256, LRU 500 MB, allowlist, offline `ESM_NOT_CACHED`, timeout/concurrency) + lock resolver |
| P1-08 | `preview-engine`: Transformer + esbuild-wasm + plugins (vfs, bare-external, css, asset, env) + importmap (≥ 2 CDN) |
| P1-09 | Vue 3 SFC + CSS Modules + Tailwind v3/v4 |
| P1-10 | Shim lỗi/console + sourcemap + gộp trùng + giới hạn context → Agent |
| P1-11 | Bảo mật preview: CSP + nonce, cookie token, kiểm Origin ở API/`ws_bridge`, WebView flags, network_security_config |
| P1-12 | UI: nút **Run Live Preview**, nhận diện Next/Nuxt → đề xuất; tool Agent `preview`, `get_preview_errors`, `runtime_status` |
| P1-13 | Nghiệm thu Đợt 1 (fixture `tests/fixtures/t0/*`, ≤ 2 s / ≤ 1 s, offline, 1 instance React, `REAL_CRASH_LINES=0`, pass cả 2 flavor) — phần cần máy thật → `NEEDS_DEVICE` |

### Đợt 2 — chỉ mở sau HG-2 (task của nhánh bị No-go → `DROPPED`)
| ID | Việc | Điều kiện |
| --- | --- | --- |
| P2-01 | `SshCore` (`russh`, `russh-sftp`, AES-256-GCM + Keystore, TOFU `known_hosts`, reconnect, `tmux`) thay `Command::new("ssh")` | luôn |
| P2-02 | `SftpFs` + `search_text`/`git_exec` phía host + `watch` | luôn |
| P2-03 | Chuyển `ac-tools` theo thứ tự mục 0.3 cho tới khi mọi tool `remote_safe=true` hoặc có lý do | luôn |
| P2-04 | `PortForwarder` + `RemotePortDetector` | luôn |
| P2-05 | UI Hosts + probe năng lực | luôn |
| P2-06 | `ProotLinuxBackend` + jniLibs + `useLegacyPackaging` sideload + fake-proc + `ac-setup-debian.sh` + `ac-install` | T2A = Go |
| P2-07 | `OciPuller` (digest, whiteout, hard link, cache layer, path traversal) | T2A = Go |
| P2-08 | `AvfLinuxBackend` qua `SshCore` + wizard thiết lập VM | T2B = Go |
| P2-09 | UI Runtime Environments + Storage + banner Phantom Killer | luôn |
| P2-10 | Nghiệm thu Đợt 2 (Kế hoạch mục 7) | luôn |

### Đợt 3
| ID | Việc | Gate |
| --- | --- | --- |
| P3-01 | `ContainerRuntime` (Docker/Podman) trên host; adapter `kiri` chỉ sau khi xác minh CLI + giấy phép | — |
| P3-02 | `CloudSandboxProvider` (1 nhà cung cấp) + pause/destroy + cảnh báo URL công khai | HG-4 |
| P3-03 | Tầng 0B: Pyodide, PGlite, sql.js (+ php-wasm), tool `run_wasm`, timeout/giới hạn output | — |
| P3-04 | Local-first + Sync (hash theo lô, loại trừ, xung đột `.conflict-<ts>`) | — |
| P3-05 | Nghiệm thu Đợt 3 | — |

### Đợt 4
| ID | Việc | Gate |
| --- | --- | --- |
| P4-01 | `pack_installer`: journal + rollback + backup + 2 public key + `PrefixMismatch` + refcount file chung | HG-0 |
| P4-02 | Workflow `packs.yml` (termux-packages tag cố định, prefix theo `applicationId` sideload, 16KB, smoke API 28/35, build tái lập) | HG-0, HG-3 |
| P4-03 | `ExternalTermuxBackend` qua `SshCore` + `RUN_COMMAND` (manifest sideload) | — |
| P4-04 | Router chọn `LocalPack` / leo thang `ProotLinux` theo chữ ký lỗi | P2-06 |
| P4-05 | Nghiệm thu Đợt 4 (≥ 3× nhanh hơn T2A theo số đo thật của P0-06) | — |

---

## 7. CỔNG KIỂM CHỨNG

Lệnh cụ thể lấy từ `COMMANDS.md` (P0-02). Không có lệnh đã xác minh → không được bỏ qua bước, phải xác minh trước.

**G-FAST** (sau mỗi thay đổi):
1. `cargo fmt --all -- --check`
2. `cargo clippy` crate bị sửa với `-D warnings`
3. Test của crate / package bị sửa (Rust, `web-ui`, Kotlin unit)

**G-FULL** (trước khi `DONE`):
1. Toàn bộ G-FAST cho cả workspace Rust + `web-ui` + Android unit test.
2. Build Rust cho `aarch64-linux-android` và `x86_64-linux-android`.
3. Build APK **cả 2 flavor** (`sideload`, `play`).
4. `scripts/verify-16kb.ps1` → PASS 100%.
5. `scripts/check-play-compliance.ps1` → PASS (I-1, I-2).
6. Quét luật mục 2: không `todo!/unimplemented!` trong code production, không `#[ignore]`/`.skip` mới, không `#[allow(clippy` mới ngoài allowlist.
7. Quét secret (gitleaks nếu có, nếu không dùng regex khóa riêng/token) trên diff.
8. Nếu task chạm thiết bị/emulator và `adb devices` có máy: chạy smoke trên `emulator-5554`, kiểm `REAL_CRASH_LINES = 0`.

Lưu stdout/stderr + exit code của từng bước vào `.agent/evidence/<TASK-ID>/`.

---

## 8. ĐỊNH NGHĨA HOÀN TẤT 100% & KIỂM TOÁN CUỐI

Chỉ được tuyên bố hoàn tất khi **tất cả** đúng:
1. Mọi task `DONE` hoặc `DROPPED` (DROPPED phải có quyết định HG-2/HG-5 ghi trong `DECISIONS.md`). Không còn `BLOCKED`/`NEEDS_DEVICE`.
1b. **Không còn `BUG`/`FIX` mở** ở mọi mức; `BUG` S3 để lại phải có con người chấp nhận trong `DECISIONS.md`. Mọi `BUG`/`FIX` đã đóng có `root_cause`, `before.log`, `after.log` và regression test.
2. G-FULL chạy lại từ đầu trên commit cuối → PASS.
3. Từng gạch DoD trong *Kế hoạch mục 7* (Đợt 0 → 4) được ánh xạ tới bằng chứng trong `FINAL_REPORT.md` (bảng: DoD → task → file evidence → kết quả).
4. Mọi mục `UNVERIFIED` trong `DISCREPANCIES.md` đã được xác minh hoặc chuyển thành quyết định có chủ.
5. Tài liệu Kế hoạch + Thiết kế được cập nhật đúng hiện trạng (v1.2+), kèm nhật ký thay đổi.

Sai bất kỳ điều nào → **không** được nói "xong 100%"; báo cáo chính xác phần còn thiếu.

---

## 9. BÁO CÁO MỖI LẦN DỪNG

```text
## Báo cáo vòng <n> — <thời gian>
- Đợt hiện tại: <x>  |  Tiến độ: DONE a / tổng b (DROPPED c, BLOCKED d, NEEDS_DEVICE e)
- Task vừa xong: <ID — tóm tắt — commit>
- Cổng kiểm chứng: G-FULL PASS/FAIL (link evidence)
- Vi phạm bất biến: không / <mô tả + đã revert>
- Lỗi: mở S0 a / S1 b / S2 c / S3 d  |  đã sửa trong vòng: <BUG/FIX-ID — nguyên nhân gốc — commit>
- Cần con người: <HG-x — câu hỏi cụ thể — đề xuất của bạn>
- Rủi ro mới / phát hiện lệch tài liệu: <...>
- Task tiếp theo sẽ làm: <ID>
```

---

## 10. KHỞI ĐỘNG

Phiên này là **tiếp quản**, không khởi động mới: KHÔNG tạo nhánh, KHÔNG tạo lại `.agent/`, KHÔNG bắt đầu từ P0-01. Làm theo PHẦN A ở đầu tin nhắn.
