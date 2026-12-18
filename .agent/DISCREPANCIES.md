# Discrepancies (Docs v1.1 ↔ Real Codebase on `bots` @ `e164df20`)

> Audit thực hiện ở task **P0-01** trên nhánh `runtime-4-tier` (rẽ từ `bots` @ `e164df20`). Bằng chứng thô: `.agent/evidence/P0-01/audit.log`.

## 1. Sai lệch tên kiểu / chữ ký giữa tài liệu Thiết kế v1.1 và mã nguồn thật

| # | Mục tài liệu | Tài liệu ghi | Mã nguồn thật (`bots` @ `e164df20`) | Hành động xử lý |
| --- | --- | --- | --- | --- |
| D-01 | Thiết kế 0.3 (`BackendStatus`) | `pub enum BackendStatus { Unavailable, NeedsSetup, Installing, Ready, Degraded, Error }` | `rust/crates/ac-backend/src/router.rs:25` **đã có `pub struct BackendStatus`** (`{ kind, available, version_or_detail, kiri_supported, recommended_action }`) được re-export tại `ac-backend/src/lib.rs:23` và gọi ở `ac-daemon`. | **Không đập vỡ `pub struct BackendStatus` cũ** ở Đợt 1 (I-9): thêm enum mới `pub enum RuntimeBackendStatus` (hoặc alias `BackendReadiness`) cho trait mở rộng; giữ `pub struct BackendStatus` cho `probe_backends()` / `probe_all()` tới khi UI chuyển hết. |
| D-02 | Thiết kế 0.3 (`BackendKind`) | 8 biến thể (`Instant`, `LocalPack`, `#[deprecated] LocalKiri`, `ExternalTermux`, `ProotLinux`, `AvfLinux`, `RemoteSsh`, `CloudSandbox`) | `rust/crates/ac-backend/src/lib.rs:28-34` hiện chỉ có 5 biến thể (`LocalPack`, `LocalKiri`, `ExternalTermux`, `AvfLinux`, `RemoteSsh`). `router.rs:557-640` đang cho phép `resolve(LocalKiri)` và `prefer_local_kiri_for_avf` / `use_local_kiri_for_local_pack`. | Mở rộng enum lên 8 biến thể ở `P1-01`; gắn `#[deprecated]` cho `LocalKiri` và chặn tuyệt đối trong `router.rs` (I-10). |
| D-03 | Thiết kế 0.2 (`ExecutionBackend`) | Ghi 5 hàm được gọi xuyên suốt 18 crate | Đúng là **18 crate** trong `rust/Cargo.toml:4-21` và trait đúng có 5 hàm (`ac-backend/src/lib.rs:198-212`). Tuy nhiên các crate thực tế tham chiếu `ExecutionBackend`/`BackendKind`/`BackendStatus`/`BackendRouter` là **4 crate**: `ac-backend` (118), `ac-daemon` (42), `ac-agent` (16), `ac-tools` (11) — tổng 187 ref. | Thuận lợi hơn kỳ vọng khi chuyển đổi dần (I-9). |
| D-04 | Thiết kế 0.2 & 0.3 (`ac-tools` local I/O) | Ghi "34 lời gọi `std::fs`/`tokio::fs` + 3 `WalkBuilder` + 3 `Command::new`" | Audit chính xác trên `bots` (`e164df20`): **34 `std::fs`/`tokio::fs`** (`checkpoint.rs`: 19, `git.rs`: 5, `formatters.rs`: 4, `document.rs`: 2, `spill.rs`: 2, `lsp.rs`: 1, `repo_map.rs`: 1), **5 `WalkBuilder::new`** (`search.rs`: 3, `checkpoint.rs`: 1 @ L54, `repo_map.rs`: 1 @ L180), và **3 `Command::new`** (`jobs.rs`: 2, `lsp.rs`: 1). | Khi thực hiện `P1-05` & `P2-03` phải xử lý đủ cả **5 `WalkBuilder::new`** (không bỏ sót `checkpoint.rs:54` và `repo_map.rs:180`). |
| D-05 | Thiết kế 0.2 (`AndroidManifest.xml`) | Ghi `allowBackup="false"` & `largeHeap="true"` ở L85–L88 và có dòng lặp `com.android.documentsui` ở L76–L77 | Trên nhánh `bots` (`e164df20`), `android/app/src/main/AndroidManifest.xml` có 142 dòng: `allowBackup="false"` tại **L61**, `largeHeap="true"` tại **L64**, `networkSecurityConfig="@xml/network_security_config"` tại **L66**, và **không có** dòng lặp `com.android.documentsui` (chỉ có 1 dòng ở L53). (Số dòng cũ đến từ nhánh `v21-hardening`.) | Chỉ cần nhớ đúng số dòng trên nhánh `bots`/`runtime-4-tier`; không cần xóa dòng lặp vì đã sạch. |
| D-06 | Thiết kế 0.2 & 2.5 (`sideload/AndroidManifest.xml`) | Đề xuất tạo/đặt quyền Termux riêng trong `android/app/src/sideload/AndroidManifest.xml` | `android/app/src/sideload/AndroidManifest.xml` **đã tồn tại sẵn** (18 dòng, khai báo `AgentAccessibilityService`), và đã có sẵn cả 2 source set `src/play/` và `src/sideload/`. | Rất thuận tiện cho I-2; chỉ cần bổ sung quyền Termux vào file có sẵn ở Đợt 4 (`P4-03`). |
| D-07 | Thiết kế 1.4 (`WebViewAssetLoader` `.wasm` MIME) | Cảnh báo cần đảm bảo `.wasm` trả `application/wasm` | `ZCodeWebViewShell.kt:407,687-703` (`UiAssetsPathHandler`) **đã có sẵn** `.wasm -> "application/wasm"`. Tuy nhiên `FloatingPopupService.kt:1069` đang dùng thẳng `WebViewAssetLoader.AssetsPathHandler(this)` (chưa qua `UiAssetsPathHandler`). | Giữ cả MIME `application/wasm` lẫn fallback `WebAssembly.compile(ArrayBuffer)` trong `bundler.worker.ts` (P0-07, P1-08) và nâng cấp `FloatingPopupService` nếu chạy preview ở popup. |
| D-08 | Thiết kế 1.8 (`network_security_config.xml`) | Ghi cần kiểm tra cấu hình cho phép cleartext `127.0.0.1` | `android/app/src/main/res/xml/network_security_config.xml:8-11` **đã cho phép sẵn** `cleartextTrafficPermitted="true"` cho `localhost` và `127.0.0.1` (và `false` cho mọi domain khác). | Đạt sẵn yêu cầu; thêm unit/compliance test giữ bất biến ở `P1-11`. |
| D-09 | Thiết kế 1.8 (`ws_bridge` Origin check & `PreviewScreen.kt`) | Yêu cầu `ws_bridge` kiểm Bearer token + từ chối `Origin` preview; Preview WebView tắt JS interface/file access/chặn điều hướng | 1) `ac-zcode-bridge/src/server.rs:386-400` hiện kiểm `?token=<secret>` bằng `constant_time_eq`, **CHƯA kiểm header `Origin`** trong WS handshake và HTTP `/local-preview/` đang chạy trên **cùng cổng `ws_bridge`** (`server.rs:377`).<br>2) `PreviewScreen.kt:1116-1122` **đã tắt sẵn** `allowFileAccess`, `allowContentAccess`, `allowFileAccessFromFileURLs`, `allowUniversalAccessFromFileURLs`, không gắn `addJavascriptInterface`. Tuy nhiên `shouldOverrideUrlLoading` (L1160-1166) chỉ gọi `isSafeBrowserUrl` chứ chưa khóa trong origin preview khi chạy Tầng 0. | Cần hoàn thiện ở `P1-07` & `P1-11`: tách `PreviewHost` sang cổng TCP riêng, thêm kiểm `Origin` (chặn origin preview) vào `ac-zcode-bridge/src/server.rs`, và thêm chế độ khóa origin preview vào `PreviewScreen.kt`. |
| D-10 | Thiết kế 0.6 (`ProcessSupervisor` vs `resource_guard.rs`) | Đề xuất xây mới `ac-daemon/src/supervisor.rs` | `ac-daemon/src/resource_guard.rs` (169 dòng) **đã có sẵn** khung `ResourceGuard` theo dõi thermal + low memory và chỉnh `LocalPackBackend` degraded mode. | Tích hợp `ProcessSupervisor` (P1-06) nối cộng hưởng với `ResourceGuard` hiện có thay vì trùng lặp trách nhiệm. |
| D-11 | Kế hoạch 1.2 (`backends.rs` stubs) | Khẳng định `AvfLinuxBackend`, `RemoteSshBackend`, `ExternalTermuxBackend` là stub | **Xác nhận 100% đúng trên `bots`:** `backends.rs:656` gọi `Command::new("ssh")`; `AvfLinuxBackend` (`L476-486`) & `RemoteSshBackend` (`L571-581`) gọi `read_local_file_slice` / `write_local_file_atomic`; `ExternalTermuxBackend` (`L261-340`) đọc/chạy thẳng thư mục khác UID. | Đã lên lịch viết lại toàn bộ ở Đợt 2 (`P2-01`, `P2-02`, `P2-08`) và Đợt 4 (`P4-03`). |
| D-12 | `build.gradle.kts` (`applicationId` sideload) | Kế hoạch đề xuất `dev.androidcode.app.sideload` (chốt ở HG-0) | `android/app/build.gradle.kts:13,33-44` hiện dùng chung `applicationId = "dev.androidcode.app"` cho cả `sideload` và `play` (đúng quy định I-11: **chưa được đổi** khi chưa có quyết định HG-0). Đồng thời `scripts/check-invariants.ps1:84` chỉ cấm `applicationIdSuffix ".debug"`. | Giữ nguyên `applicationId` cho tới khi con người chốt ở **HG-0** (I-11). |

## 2. Các mục `UNVERIFIED` cần kiểm chứng ở Đợt 0 (Spike)

| ID | Nội dung chưa xác minh | Task kiểm chứng |
| --- | --- | --- |
| U-01 | `libproot.so` (16KB) chạy ổn định trên máy **Android 17 thật** và máy **16KB page size thật** | `P0-04` (HG-1) |
| U-02 | App bên thứ ba không có `MANAGE_VIRTUAL_MACHINE` có kết nối `russh` tới `sshd:2222` trong VM AVF qua port forwarding của Terminal hệ thống được không; `docker run --rm hello-world` trong VM có chạy không | `P0-05` (HG-1) |
| U-03 | Số process đỉnh thực tế khi chạy `pnpm install --child-concurrency=2` + `vite dev` trong PRoot, và benchmark `--link2symlink` vs `package-import-method=copy` vs Termux vs AVF | `P0-06` (HG-1) |
| U-04 | **VERIFIED (P0-07)** — `esbuild-wasm` 0.28.2 khởi tạo thành công trên Chromium 124 (`emulator-5554`) bằng cả `compileStreaming` (`application/wasm`, `ZCodeWebViewShellTest.kt:191` PASS) lẫn `ArrayBuffer` fallback (`esbuildInitMs=509ms`, `esbuildBundleMs=541ms`); `esm.sh ?external=react,react-dom` đảm bảo `window.__AC_REACT_COUNT === 1` + render `lucide-react` OK. **Lưu ý kỹ thuật mới phát hiện:** khi dùng `write: false` + `sourcemap: "external"` bắt buộc truyền `outfile: "/bundle.js"` (nếu không `esbuild-wasm` báo lỗi *Cannot use an external source map without an output path*). | `P0-07` (DONE) |
| U-05 | Subcommand CLI, cách mount/publish port và giấy phép thực tế của `https://github.com/libracoder/kiri` trước khi viết `ContainerRuntime::Kiri` | `P3-01` |
| U-06 | Tương thích Tailscale SSH với `russh`, và tương thích gói `rolldown`/`@tailwindcss/oxide`/`lightningcss` trên `android-arm64` | `P0-04`/`P2-01` |

## 3. Lỗi có sẵn từ baseline (`bots` @ `e164df20`, xác nhận ở `P0-02`, KHÔNG sửa lẫn)

| # | Lệnh | Kết quả baseline | Chi tiết lỗi có sẵn | Bằng chứng |
| --- | --- | --- | --- | --- |
| B-01 | `scripts/check-invariants.ps1` | exit `1` | `scripts/zcode-parity-audit-report.json:3` chứa chuỗi `RepoPhanTich` (vi phạm Principle IV đã tồn tại sẵn trên `bots`). | `.agent/evidence/P0-02/check-invariants.log` |
| B-02 | `cargo fmt --all -- --check` | exit `1` | Nhiều file cũ trên `bots` (vd. `ac-agent/src/builtin_plugins.rs`) chưa chạy `rustfmt`. | `.agent/evidence/P0-02/cargo-fmt.log`  **Cập nhật 2026-12-17 (FIX-1):** sau FIX-1 còn 180 file drift, 0 file do nhánh chạm (`.agent/evidence/FIX-1/fmt-all-after.log`); 88 file thuộc `ac-ported-{kirocrew,opencode,zcode}` (edition 2024) không xuất hiện trong `HANDOFF-BASELINE/fmt-all.log` vì lần chạy đó dừng dở. Cổng thay thế: `scripts/check-fmt-regressions.ps1` (D-006). |
| B-03 | `cargo clippy --workspace --all-targets -- -D warnings` | exit `101` | 1) `ac-ported-economizer` tests dùng `.expect()` (vi phạm workspace lint `expect_used`). 2) `ac-agent/src/lib.rs` có 3 warning `clippy::type_complexity`. Các crate cốt lõi của lộ trình (`ac-backend`, `ac-tools`, `ac-zcode-bridge`, `ac-pty`) đều **PASS exit 0** với `--lib -- -D warnings`. | `.agent/evidence/P0-02/cargo-clippy.log`, `cargo-clippy-lib.log`, `clippy-*.log` |
| B-04 | `cargo test --workspace --no-fail-fast` | exit `101` (519 passed, **1 failed**) | Duy nhất `ac-agent/tests/production_features_tests.rs:537` (`mcp_live_discovery_schema_injection_execution_and_health_diagnostics`) fail sẵn trên `bots`. 17/18 crate còn lại pass 100%. | `.agent/evidence/P0-02/cargo-test-all.log` |
| B-05 | `pnpm --filter @androidcode/android-shell typecheck` | exit `2` | Lỗi TS có sẵn ở các file cũ trong `packages/rpc/src/*.ts` (`verbatimModuleSyntax` / `noUncheckedIndexedAccess`) và `packages/ui/src/*` (`ElectronWebviewTag`, `AppConnectorsSection.tsx`). `pnpm build` (Vite) vẫn **PASS exit 0**. | `.agent/evidence/P0-02/webui-typecheck.log`, `webui-build.log` |
| B-06 | `pnpm --filter @zcode/session-control test` | exit `1` | Package `@zcode/session-control` chưa có file test nào khớp glob `test/**/*.test.ts`. | `.agent/evidence/P0-02/webui-test.log` |
| D-13 | `ac-storage` SQLite `workspaces.backend_kind` | Kế hoạch/Thiết kế mở rộng `BackendKind` gồm `instant`, `proot_linux`, `cloud_sandbox` | Bảng `workspaces` hiện có `CHECK (backend_kind IN ('local_pack','external_termux','avf_linux','remote_ssh'))`. | Tầng 0 (`instant`) hoạt động qua `.androidcode/runtime.toml` + `ProjectDetector` không cần đổi schema SQLite ở Đợt 1; bổ sung migration mở rộng `CHECK` khi triển khai `proot_linux` / `cloud_sandbox` ở Đợt 2–3. |

## Cập nhật 2026-12-17T13:24+07:00 (P2-02)
- **B-03 (mở rộng phạm vi):** `cargo clippy --workspace -- -D warnings` (cả `--lib`) exit 101 chỉ do 3 lỗi `type_complexity` ở `ac-agent/src/lib.rs:1041`, `tools_dispatch.rs:647/806` (blame `e5b16e54`, tổ tiên của `e164df20` → có sẵn). Với `--all-targets`, lint workspace `expect_used = "warn"` (+ `-D warnings`) bắt lỗi ở hầu hết test của nhánh (`ssh_core_tests`, `pack_installer_tests`, `kiri_router_e2e_tests`, `p1_11_*`, `p2_02_*`...), đúng quy ước test có sẵn từ trước. Cổng clippy G-FULL theo `COMMANDS.md` là `-p <crate> --lib -- -D warnings` → ac-backend exit 0. Chưa sửa hàng loạt test (sẽ phải có quyết định của con người: cho phép `expect` trong test qua `clippy.toml allow-expect-in-tests` hay chuyển sang `Result`). Bằng chứng: `.agent/evidence/P2-02/gfull-cargo-clippy-workspace*.log`.
- **B-04 → BUG-2 (S1):** test MCP bỏ qua phê duyệt, FAIL từ baseline P0-02; xử lý theo 2B trước P2-03.

## Cập nhật 2026-12-17T13:45+07:00 (BUG-2)
- **B-04 ĐÃ ĐÓNG** bởi BUG-2 (S1): `mcp_live_discovery_schema_injection_execution_and_health_diagnostics` PASS; `cargo test --workspace --no-fail-fast` 629/0 fail. Evidence `.agent/evidence/BUG-2/`.

## Cập nhật 2026-12-17T14:50+07:00 (BUG-3)
- **Quét secret thô báo khớp giả:** mẫu `BEGIN ... PRIVATE KEY` khớp với header PEM của fixture test `rust/crates/ac-ported-kirocrew/src/pem_scan.rs:105` khi `cargo fmt --check` in lại file đó vào log (`BUG-2/cargo-fmt-check*.log`, `BUG-3/gfull-cargo-fmt-check.log`). Không có thân khóa (0 dòng base64 ≥40 ký tự). `BUG-2/gfull-secret-scan.txt` = 0 vì lần đó quét bằng mẫu khác. Từ BUG-3 dùng quét 2 bước (token + thân khóa PEM), xem `.agent/evidence/BUG-3/gfull-secret-scan-refined.log`.

## Cập nhật 2026-12-17T15:25+07:00 (P2-03 lát 1)
- **B-07 (S3, I-8 tiềm ẩn):** `ac-backend/src/backends.rs:721` `RemoteSshBackend::build_ssh_args` còn `-o StrictHostKeyChecking=accept-new` (đường `ssh` CLI cũ). Grep: chỉ `ac-backend/tests/phase3_backends_tests.rs:82` gọi, production không gọi (P2-01 đã bỏ `Command::new("ssh")`). Không có đường bỏ qua `HostKeyMismatch` thật. Đề xuất xóa builder + test cũ trong một FIX riêng (sẽ là TEST_CHANGED).

## Cập nhật 2026-12-17T16:00+07:00 (P2-03 lát 2)
- **B-08 (S3, test chập chờn do tải):** `ac-daemon/tests/zcode_bridge_daemon_tests.rs::ws_bridge_terminal_spawn_write_data_and_close` FAIL một lần trong G-FULL `P2-03-S2` (chờ WS frame quá 10 giây, suite mất 11,03 giây). Lúc đó `cargo test --workspace` chạy song song trong khi 3 agent swarm cũng đang build. Lát 2 không đụng `ac-daemon`/`ac-pty`. Chạy riêng 5/5 PASS, suite song song 25/25 PASS (`P2-03-S2/rerun-ws-bridge-flake.log`). Chạy lại nguyên lệnh G-FULL `cargo test --workspace --no-fail-fast`: exit 0, 642 pass / 0 fail / 1 ignored có sẵn (`P2-03-S2/gfull-cargo-test-workspace-rerun.log`). Baseline BUG-4: suite PASS 25/25 trong 4,78 giây. Không nới timeout (2B mục 3). Đề xuất về sau: không chạy G-FULL cùng lúc với build của swarm.

## 2026-12-17 (gộp swarm)
- **Test sshd dùng chung cấm TCP forwarding** (`AllowTcpForwarding no`, không được cấu hình lại). Test P2-04 chạy sshd tạm có bật forwarding ngay trong container bằng `docker exec`. Nên có container test riêng cho forwarding ở các đợt sau.
- `@zcode/session-control` không có thư mục `test/` nên `pnpm -r test` thoát mã 1 ("No test files found"); gói này không đổi từ lúc bàn giao. G-FULL chỉ chạy gói có test (`preview-engine`, `wasm-runtime`).
- Quét secret `grep -l 'BEGIN .*PRIVATE KEY'` khớp 9 log `cargo fmt --check` vì chuỗi `[REDACTED_PRIVATE_KEY]` trong một test có sẵn. Dùng kiểm thân khóa/token (`gfull-secret-scan-body.log`) làm kết luận.
- Ổ D: gần đầy: `runtime-4-tier/rust/target` ~80 GB. Cần con người dọn hoặc cho thêm dung lượng nếu muốn build song song nhiều agent.
- `pnpm-lock.yaml` thêm 63 dòng cho `wasm-runtime` (pyodide, PGlite, sql.js, ws, các gói types).

## 2026-12-17 (gộp P2-05, P3-01)
- **UNVERIFIED (P3-01):** CLI và giấy phép của kiri trên host Linux chưa xác minh được từ máy này; không có adapter. `podman version --format` chưa thử trên Podman thật.
- Báo cáo P2-05 ghi "chưa chạy clippy baseline 174acbdf lại để so"; đã bù bằng so tập lỗi workspace (445 = 445, 0 lỗi mới) ở G-FULL `MERGE-2`.
- `@zcode/session-control` vẫn không có test (xem mục trước).
- (SUY LUẬN, chưa quan sát trực tiếp; xem D-022) sshd test dùng chung có `PerSourcePenalties`: chạy test SSH nhiều lần liên tiếp từ 127.0.0.1 được cho là làm sshd từ chối tạm. Dùng `--test-threads=1`, chờ vài phút nếu thấy `Not allowed at this time`.

## 2026-12-17 (gộp P2-09)
- Hai chuỗi Termux/Local Runtime Packs trong `values/strings.xml` còn lại trong APK play (S3, xem D-016 mục 4).
- Phantom Killer thiếu tín hiệu `ApplicationExitInfo` (xem D-016 mục 5).
- Báo cáo P2-09 ghi "chưa đối chiếu số lượng clippy tuyệt đối với baseline"; đã bù ở `MERGE-3` (445 = 445).

## 2026-12-17 (đóng P2-03)
- sshd test: ngoài PerSourcePenalties, số tiến trình `sshd-session` trong `ac-test-sshd` tăng 28 -> 31 sau một lần chạy test workspace (phiên acdev@notty sống hàng giờ). Có thể test SSH chưa đóng phiên. Chưa điều tra (S3).
- `cargo fmt --check` toàn workspace vẫn đỏ vì lệch có sẵn (B-01/B-02); chỉ `check-fmt-regressions.ps1` (0 lệch mới) được dùng làm cổng.
- `cargo clippy --workspace -D warnings` vẫn exit 101 với 445 lỗi có sẵn, bằng baseline (0 lỗi mới); B-03.

## 2026-12-17 (BUG-5)
- Muc "sshd-session ton dong" o tren: DA GIAI QUYET (BUG-5, acff9fbb).
- Con 1 ket noi ESTABLISHED trong container sau workspace run, chua giai thich (nc=0, sshd-session=0). S3, theo doi neu test SSH chap chon lai.

## 2026-12-17T19:09:50+07:00 (BUG-5 phan 2, D-022)
- Cac muc `PerSourcePenalties` o tren: nay CO bang chung truc tiep (srclimit_penalise trong /config/logs/openssh/current), khong con la suy luan. MaxStartups khong co bang chung va da bo.
- Luu y: log sshd that o /config/logs/openssh/current, khong phai docker logs.

## 2026-12-17 (G-FULL-FINAL-3) - sideloadRelease CHUA libproot*/libtalloc* (mau thuan A5 va DECISIONS dong 98)
- Su that (dem entry trong zip, .agent/evidence/G-FULL-FINAL-3/proot-entries-in-apks.log): play/debug = 0; sideload/debug = 6; sideload/release (unsigned) = 6 (libproot.so, libproot-loader.so, libtalloc.so x arm64-v8a, x86_64). Nguon: android/app/src/sideload/jniLibs/ (commit 6f140a15, P2-06), nen vao CA sideloadDebug lan sideloadRelease.
- Mau thuan: PHAN A5 (prompt tiep quan) yeu cau kiem tra sideloadRelease KHONG co libproot*; DECISIONS.md dong 98 (D cu cho ban build tam tren S10) cam libproot vao sideloadRelease. Nguoc lai, Ke hoach dong 90 va D-031 (T2A = GO co dieu kien) cho phep ban sideload mang libproot.so; I-1 chi cam o ban play (play = 0 entry, PASS).
- Phat hien phu: buoc no-proot-in-apks cua G-FULL-FINAL-2 bao exit 0 du sideload release co 6 entry - tuc la buoc do khong that su kiem tra; check-play-compliance.ps1 muc 4 da duoc P2-06 noi long (chi cam o play). KHONG tu dien giai lai quyet dinh: dua con nguoi chon (xem HUMAN_REQUEST muc 4).

## 2026-12-18 (xu ly UNVERIFIED)
Moi muc UNVERIFIED duoi day da duoc xac minh hoac chuyen thanh quyet dinh co chu (D-034). Agent ghi nhan; con nguoi co the doi.

| ID | Ket qua | Can cu | Chu |
| --- | --- | --- | --- |
| U-01 | Xac minh MOT PHAN: libproot chay tren AVD API 37 (4 KB va 16 KB) va Galaxy S10 (arm64, API 31). May that Android 17 / arm64 16 KB: chua co. Chap nhan EMULATOR_ACCEPTED | D-031 C2/C5, docs/spike/REPORT-dot0.md | Con nguoi (can may that neu muon xoa rui ro) |
| U-02 | Khong xac minh, bo khoi v1: P0-05 va P2-08 DROPPED, AVF bao Unavailable | D-031 C1/C6 | Con nguoi (v2) |
| U-03 | Xac minh MOT PHAN: S10 dinh 11 tien trinh, 6840 ms; moc T2A 5988 ms tren API 37. Chua do Termux/AVF va chua do rieng --link2symlink vs package-import-method=copy | .agent/evidence/P0-06/s10-default/p006-highlights.log, REPORT-dot0 | P0-06 NEEDS_DEVICE; P4-05 sau khi chay packs.yml |
| U-04 | VERIFIED (P0-07), khong doi | muc U-04 o tren | - |
| U-05 | Khong xac minh, bo khoi v1: khong co adapter kiri, ContainerRuntime::Kiri fail-closed | D-031 C8, P3-01 | Con nguoi (v2) |
| U-06 | Khong xac minh: Tailscale SSH voi russh va goi rolldown/@tailwindcss/oxide/lightningcss tren android-arm64 chua thu. Khong chan v1 (SSH dung khoa Ed25519 + sshd thong thuong, test Docker that) | khong co log | Con nguoi (khi co may arm64 va host Tailscale) |
| P3-01 Podman | Khong xac minh: host khong co Podman; chi Docker thu that (6/6, 7 test) | .agent/evidence/P3-01/REPORT.md | Con nguoi (host co Podman) |

BUG-11 (S2, moi truong): xem .agent/evidence/BUG-11/diagnostics.log.

## 2026-12-18 (BUG-11 DONE, BUG-13 DONE, C15)
- C13: emulator-5554 cold-boot -wipe-data xong, het khoa PIN. Smoke play va sideload: REAL_CRASH_LINES=0, man hinh chinh + banner chua cau hinh model (anh onboarding-play.png, onboarding-sideload.png). Applicationid sideload = dev.androidcode.app.sideload.
- C15: sshd-session = 0 truoc va sau cargo test --workspace (781 pass/0 fail/1 ignored, HEAD 997a19493). BUG-12 khong mo. Ghi chu cu "sshd-session ton dong" da dong o BUG-5; ket noi ESTABLISHED con lai: 0 trong lan do nay.
- BUG-13: loi quoting PowerShell 5.1 trong ac-test-sshd.ps1 (exempt list khong bao gio duoc ghi) + thieu git trong container. Da sua (997a19493).

## 2026-12-18 (P2-10 tieu chi 2 co bang chung)
- S10 p004 PASS tren emulator-5554 (x86_64, API35, 4KB): proot+apt+node22+pnpm exit 0. Can them ban sao libtalloc.so.2 (DT_NEEDED cua libproot.so la libtalloc.so.2).
- S11ProotWorkloadSpikeTest (androidTestSideload, khong ship): FastAPI/uvicorn, Go 1.19.8, Rust 1.63/Cargo 1.65 (apt Debian bookworm) chay PASS trong tien trinh app; REAL_CRASH_LINES=0.
- Phat hien: adb shell run-as chay domain SELinux runas_app, khong co mang (apt Temporary failure resolving) du co nhom inet; phai chay qua instrumentation.
- P2-10 van NEEDS_DEVICE: con may that arm64 16KB, S10 RF8M718CK6F, HMR trong Browser app.

## 2026-12-18 (BUG-14 DONE, G-FULL chay lai)
- BUG-14 (b528ee4ef): type alias ConnectorTokenResolver thay 3 kieu phuc tap trong ac-agent; clippy workspace -D warnings exit 0 (B-03 dong).
- G-FULL sau sua: fmt-regressions 0, cargo ndk arm64+x86_64 exit 0, verify-16kb 20/20, web-ui preview-engine test 15/15 + build 0, gradle test + assemble 2 flavor 0, invariants/play-compliance/anti-fake 0, cargo test --workspace 781/0/1.
- Con lai: kiem tra sideloadRelease khong co libproot*, quet secret toan evidence, FINAL_REPORT.

## 2026-12-18 (redact + release check)
- Redact: chuoi mau AWS trong tai lieu (AKIA...EXAMPLE) trong 5 file JSON clippy BUG-S3 (clippy sao chep tu fixture test production_features_tests.rs/security_tests.rs) doi thanh AKIA-AWS-DOC-EXAMPLE-REDACTED; JSON van hop le; quet secret evidence = 0. Khong sua fixture ma nguon.
- Release: playRelease 0 libproot*/libtalloc*; sideloadRelease mang libproot/libtalloc/libandroid-shmem theo quyet dinh da chap nhan (DECISIONS D-031, muc sideloadRelease mang libproot CHON a); check-play-compliance (play release + -SideloadReleaseApkPath) exit 0; verify-16kb 20/20.
- Luu y: lan chay check-play-compliance dau (exit 1) do truyen sai tham so (APK sideload vao -ApkPath), da chay lai dung.

## 2026-12-18 (P3-05 / D-036)
- Su co quy trinh: luc 09:55 agent goi nham lenh ghi file tao file rong `D:/VibeCodeProject/AndroidCode/.agent-placeholder-never-used` trong REPO GOC (vi pham luat khong sua repo goc). Da kiem 0 byte, xoa bang duong dan tuyet doi, `git -C D:/VibeCodeProject/AndroidCode status --short` khong con file nay. Khong co thay doi nao khac o repo goc.
- Ghi nhan v2 (chua phai loi da xac minh): `RuntimeSettingsController.refresh()` cho `getStorageUsage()` (quet thu muc that) roi moi hien trang thai backend; `handle_runtime_status` goi `backend.status().await` tuan tu khong timeout rieng; RPC timeout 15 s/lenh. Lan mo dau sau `pm clear` thay "Reading status..." o giay 8; cac lan sau nap ~4 s. Can nhac tach 2 lenh / hien status truoc.
- DoD P3-05 "du tieu chi nghiem thu Dot 3" va D-036 "dong DONE" lech nhau vi P3-01 chua xong: theo thu tu uu tien (cong con nguoi > tieu chi nghiem thu) dong theo D-036 kem co DEPENDENCY_OPEN_P3-01.
- Anh huong phu (2026-12-18): `pm clear dev.androidcode.app.sideload` dau phien P3-05 (de chup man hinh lan dau) da xoa files/spike_proot (rootfs + node + libs) cua lan chay P2-10 truoc. Da dung lai tu nguon .agent/tmp/proot-prep-x64 voi SHA-256 khop; C13 cho phep xoa du lieu tren AVD test nay.
- /proc/net/tcp khong doc duoc tu tien trinh app tren API 35 (procNetTcpReadable=false): PortDetector dua vao /proc/net/tcp tu app can kiem lai tren may that (chua xac minh trong P2-10).
- BUG-16: cargo (ban hien tai) dat file test cross-compile o target/<triple>/debug/build/<crate>/<hash>/out/ thay vi deps/; cargo-ndk 4.1.2 khong chuyen stdout --message-format=json. Rui ro con: drop future exec_command tu ben ngoai chi kill_on_drop (DROP_PATH_UNTESTED).
