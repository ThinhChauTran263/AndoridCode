# Execution Log (Append-Only)

## 2026-12-17T02:21:00+07:00 — Bootstrap
- Phát hiện repo gốc `D:/VibeCodeProject/AndroidCode` đang checkout nhánh `v21-hardening` với 4 file đang sửa dở (mtime vừa mới cập nhật vài giây trước).
- Đã thêm `.worktrees/` vào `.git/info/exclude` (không đụng working tree của `v21-hardening`) và tạo git worktree cô lập `D:/VibeCodeProject/AndroidCode/.worktrees/runtime-4-tier` nhánh `runtime-4-tier` rẽ sạch từ `bots` (`e164df20`).
- Copy 2 tài liệu nguồn sự thật v1.1 (`AndroidCode-Ke-hoach-Runtime-4-Tang.md`, `AndroidCode-Thiet-ke-chi-tiet-4-Tang.md`) vào worktree.
- Khởi tạo `.agent/` và nạp toàn bộ backlog Đợt 0 → Đợt 4 vào `.agent/tasks.yaml`.

## 2026-12-17T02:26:00+07:00 — P0-01 DONE
- Đã đọc và đối chiếu toàn bộ `ac-backend`, `ac-tools`, `ac-daemon`, `ac-zcode-bridge`, `build.gradle.kts`, `AndroidManifest.xml`, `network_security_config.xml`, `ZCodeWebViewShell.kt`, `PreviewScreen.kt`.
- Ghi 12 sai lệch thực tế (D-01..D-12) + 6 mục UNVERIFIED (U-01..U-06) vào `.agent/DISCREPANCIES.md`.
- Điểm quan trọng nhất phát hiện: (1) `router.rs:25` đã có `pub struct BackendStatus` (tránh xung đột tên với enum mới); (2) `ac-tools/src/` có **5** `WalkBuilder::new` (thêm 2 chỗ trong `checkpoint.rs:54` và `repo_map.rs:180`); (3) `ZCodeWebViewShell.kt:407` đã set MIME `.wasm`; (4) `network_security_config.xml` đã cho phép `127.0.0.1` cleartext; (5) `ac-zcode-bridge/src/server.rs` chưa kiểm `Origin` ở WS handshake.
- Bằng chứng: `.agent/evidence/P0-01/audit.log`.

## 2026-12-17T02:36:00+07:00 — P0-02 DONE
- Đã chạy và xác minh đầy đủ toàn bộ chuỗi build/test/lint thật trên nhánh `runtime-4-tier`:
  - `cargo ndk` (arm64-v8a + x86_64, 16KB) `ac-android-jni` + `ac-pty-helper`: PASS (exit 0)
  - `scripts/verify-16kb.ps1`: PASS 4/4 ELF (exit 0)
  - `web-ui` `pnpm install --frozen-lockfile` + `pnpm build`: PASS (exit 0)
  - Gradle `testSideloadDebugUnitTest` + `testPlayDebugUnitTest` + `assembleSideloadDebug` + `assemblePlayDebug`: PASS (exit 0)
  - `cargo clippy --lib -- -D warnings`: PASS (exit 0) trên `ac-backend`, `ac-tools`, `ac-zcode-bridge`, `ac-pty`.
- Ghi 6 lỗi có sẵn từ baseline `bots` (B-01..B-06) vào `.agent/DISCREPANCIES.md` mà không sửa lẫn.
- Cập nhật `.agent/COMMANDS.md` và lưu đầy đủ log tại `.agent/evidence/P0-02/`.

## 2026-12-17T02:41:00+07:00 — P0-03 DONE
- Tạo `scripts/check-play-compliance.ps1` (kiểm tra zip entries `libproot*`/`libtalloc*`, dump `AndroidManifest.xml` qua `aapt2` + raw fallback, kiểm tra source manifests & `BuildConfig.java` Play flavor `LOCAL_PACKS_ENABLED=false`).
- Tạo `scripts/check-anti-fake.ps1` (quét `todo!`/`unimplemented!`/`panic!("not implemented")`/`// TODO` trong code production, `#[ignore]`/`@Ignore`/`.skip`/`#[allow(clippy::` mới, và regex secret PEM/`sk-`/`ghp_`/`AKIA`).
- Chạy test âm phát hiện và sửa 2 bug thực tế (aapt2 stderr abort và backslash path trong ZIP tạo trên Windows); xác nhận cả 2 test âm FAIL đúng mã vi phạm và cả 2 test dương PASS trên `app-play-debug.apk` (6 native libs, `aapt2=True`, 0 violations).
- Bằng chứng: `.agent/evidence/P0-03/`.

## 2026-12-17T02:44:00+07:00 — P0-07 DONE
- Xây dựng PoC `scripts/spike/p0-07-esbuild-poc/run-poc.mjs` (`esbuild-wasm` 0.28.2).
- Phát hiện quan trọng: `esbuild.build({ write: false, sourcemap: "external" })` bắt buộc phải có `outfile: "/bundle.js"`.
- Chạy xác minh thật trên Node + Chromium 124 (`emulator-5554`): `streamingOk=true`, `arrayBufferFallbackOk=true`, `esbuildInitMs=509ms`, `esbuildBundleMs=541ms`, `reactInstanceCount=1`, `mounted=true`, `svgCount=1`, `renderedText="ReactSingletonOK:42"`.
- Xác minh thêm `ZCodeWebViewShellTest` (MIME `application/wasm` PASS), `check-anti-fake.ps1` PASS, `check-play-compliance.ps1` PASS.
- Bằng chứng: `.agent/evidence/P0-07/`.

## 2026-12-17T02:48:00+07:00 — P1-01 START
- Đọc `Thiết kế 0.2, 0.3` + `ac-backend/src/{lib,router,backends,local_pack}.rs` + các caller trong `ac-daemon`.
- File sẽ sửa: `rust/Cargo.toml`, `rust/crates/ac-backend/Cargo.toml`, `rust/crates/ac-backend/src/{lib,backends,local_pack,router,fs}.rs`, cập nhật 2 test cũ vi phạm I-10 (`kiri_router_e2e_tests.rs`, `kiri_and_daemon_bugs_tests.rs`, cờ `TEST_CHANGED`).
- Test viết trước: `rust/crates/ac-backend/tests/p1_01_execution_backend_tests.rs`.
- Rủi ro bất biến cần canh: I-9 (không gãy 18 crate), I-10 (`LocalKiri` không bao giờ được router chọn).

## 2026-12-17T02:55:00+07:00 — P1-01 DONE
- Hoàn thành mở rộng `ExecutionBackend` (8 biến thể `BackendKind`, `Capabilities` bitflags, `RuntimeBackendStatus`, `BackendErrorCode`, `SpawnRequest`, `ProcessHandle`, `InstantBackend`, `WorkspaceFs`, `LocalFs`, `WsPath`) giữ tương thích ngược 100% qua 18 crate (I-9).
- Khóa cứng `#[deprecated] BackendKind::LocalKiri` (I-10) và cập nhật 2 test cũ theo `DECISIONS.md` D-002 (`TEST_CHANGED`).
- G-FULL PASS 100%: `fmt=0`, `clippy=0`, `testBackend=0`, `testDaemon=0`, `wsCheck=0`, `antiFake=0`, `cargoNdk=0`, `verify16kb=0`, `gradle=0`, `playCompliance=0`.
- Bằng chứng: `.agent/evidence/P1-01/`.

## 2026-12-17T02:59:00+07:00 — P1-02 DONE
- Bổ sung `sync_data()` bền vững crash cho `LocalFs::write_atomic` và bộ test đầy đủ `p1_02_workspace_fs_tests.rs` (chặn `..`/absolute/drive/NUL/symlink-junction escape, `write_atomic` sạch `.ac_tmp`, `grep-searcher`+`ignore`, `git_exec`, `watch`, `UnavailableWorkspaceFs`).
- G-FULL PASS 100% (`fmt=0`, `clippy=0`, `test=0`, `antiFake=0`, `ndk=0`, `verify16kb=0`, `gradle=0`, `play=0`).
- Bằng chứng: `.agent/evidence/P1-02/`.

## 2026-12-17T03:03:00+07:00 — P1-03 DONE
- Hiện thực `ac-backend/src/detect.rs` (`ProjectDetector`, 13 `ProjectKind`, monorepo `kind_for_cwd`, đọc qua `WorkspaceFs` I-5, cache `.androidcode/detect.json` vô hiệu theo SHA-256).
- G-FULL PASS 100% (`fmt=0`, `clippy=0`, `test=0` 22/22, `antiFake=0`, `ndk=0`, `verify16kb=0`, `gradle=0`, `play=0`).
- Bằng chứng: `.agent/evidence/P1-03/`.

## 2026-12-17T03:13:00+07:00 — P1-04 DONE
- Hiện thực `ac-backend/src/runtime_config.rs` (`.androidcode/runtime.toml`, `.androidcode/compat.json`, `build_limit_env()` lọc khóa bí mật, `detect_t1_escalation_signature()` theo mục 2.4) và thuật toán `BackendRouter::route()` theo Thiết kế 0.5 (flavor Play lọc `PLAY_ALLOWED`, `required_caps`, override, `NeedsSetup`/`Suggest`, `SuggestRemote`, cấm tuyệt đối `LocalKiri` I-10).
- G-FAST + G-FULL PASS 100%: `fmt=0`, `clippy=0`, `test=0`, `ws=0`, `antiFake=0`, `ndk=0`, `verify16kb=0` (4/4), `gradle=0`, `play=0`.
- Bằng chứng: `.agent/evidence/P1-04/`.

## 2026-12-17T03:20:00+07:00 — P1-05 DONE
- Bổ sung `ToolDefinition.remote_safe: bool`, `is_remote_safe_tool`, `builtin_tool_definitions_for_caps`, `check_tool_remote_safety` trong `ac-tools`, cùng lọc ẩn tool & chặn gọi tay (`UnsupportedOnRemoteWorkspace`) ở `ToolDispatcher::available_tool_schemas`, `exec_tool_search`, `execute_tool`, `execute_tool_batch` và `subagents::tool_schemas_for_allowlist_and_caps`.
- Cấu hình `rust/crates/ac-tools/clippy.toml` (`clippy::disallowed_methods` cho `std::fs::*`, `tokio::fs::*`, `Command::new`, `WalkBuilder::new`) kèm allowlist phân tách nhóm (b) & nhóm (a) chờ P2-03 (`DECISIONS.md` D-003); test âm `neg-clippy-disallowed.log` chứng minh clippy FAIL (exit 101) nếu thêm `std::fs::read` mới.
- G-FAST PASS 100%: `fmt=0`, `clippy=0`, `testTools=0`, `testAgent=0`, `ws=0`, `antiFake=0`.
- Bằng chứng: `.agent/evidence/P1-05/`.

## 2026-12-17T03:25:00+07:00 — P1-06 DONE
- Hiện thực `ac-daemon/src/events.rs` (`EventBus` schema v1, 10 loại sự kiện, gộp trùng 2s theo `message+file+line`, giới hạn 20 sự kiện / 15 dòng stack / 4 KB terminal tail đã che secrets I-4) và `ac-daemon/src/supervisor.rs` (`ProcessSupervisor` theo dõi cây tiến trình theo `ProcTag`, ngưỡng đếm process UID 20 cảnh báo / 28 chặn, parser `/proc/<pid>/stat` + `smaps_rollup` PSS + `meminfo` 60%, phát hiện `SIGKILL` từ ngoài → `process.killed_externally`, parser `.androidcode/services.toml` qua `WorkspaceFs` + restart backoff 1s→30s tối đa 5 lần).
- Tích hợp `event_bus` và `supervisor` vào `CoreDaemon` song song với `ResourceGuard`.
- G-FAST PASS 100%: `fmt=0`, `clippy=0`, `test=0`, `ws=0`, `antiFake=0`.
- Bằng chứng: `.agent/evidence/P1-06/`.

## 2026-12-17T03:32:00+07:00 — P1-07 DONE
- Hiện thực `ac-daemon/src/preview/{mod,esm_mirror,lock,events,host}.rs`:
  - `PreviewHost` bind cổng TCP loopback riêng (`127.0.0.1:0`), phục vụ `/`, `/bundle/*`, `/__ac/asset/*`, `/npm/*`, `/__ac/lock/resolve`, `/__ac/cache/prefetch`, `DELETE /__ac/cache`, và WebSocket `/__ac/events` (kiểm token constant-time).
  - Sinh CSP HTTP header với `nonce` xoay mỗi lần tải trang + cookie `HttpOnly; SameSite=Strict` + chế độ `network_blocked` rút `connect-src`.
  - `EsmMirror` lưu `index.sqlite` + `blobs/<ab>/<sha256>`, kiểm SHA-256 trước khi trả (phát hiện hỏng → xóa & tải lại, I-7), allowlist 3 CDN (`esm.sh`, `cdn.jsdelivr.net`, `unpkg.com`), rewrite import sang `/npm/`, LRU 500 MB giữ blob đang lock, offline `ESM_NOT_CACHED <spec>`, timeout 15s & semaphore 6 request song song.
  - `LockResolver` giải semver → exact version lưu `.androidcode/preview-lock.json` qua `WorkspaceFs` (I-5).
- G-FAST PASS 100%: `fmt=0`, `clippy=0`, `test=0` (3/3 integration tests với mock CDN + corrupt blob + offline + WS), `ws=0`, `antiFake=0`.
- Bằng chứng: `.agent/evidence/P1-07/`.

## 2026-12-17T03:36:00+07:00 — P1-08 DONE
- Tạo package workspace `web-ui/packages/preview-engine` (`@androidcode/preview-engine`) theo Thiết kế 1.2–1.5:
  - `VirtualFS` (diff theo hash, bỏ `node_modules`/`.git`/`dist`, phát hiện sửa chỉ CSS), `detectPreviewProject` (SPA/Static/SSR/Tailwind), `buildImportMap` + `selectCdnWithFallback` (`esm.sh` → `cdn.jsdelivr.net` → `unpkg.com`, shared singletons `?external=react,react-dom,vue`), `EsbuildWasmTransformer` (`context()`/`rebuild()`, `compileStreaming` + `ArrayBuffer` fallback), `workers/bundler.worker.ts`, 6 plugin (`vfs-plugin`, `bare-external`, `vue-plugin`, `css-plugin`, `asset-plugin`, `env-plugin` lọc secret), `InstantWebPreviewEngine`, và Vite plugin `previewAssetsPlugin` đóng gói `esbuild.wasm` + `tailwindcss-browser.js` vào `web-ui/dist/preview-engine/`.
- G-FAST PASS 100%: `typecheck=0`, `vitest=0` (4/4), `pnpm build=0` (đã phát `esbuild.wasm` & `tailwindcss-browser.js`), `antiFake=0`.
- Bằng chứng: `.agent/evidence/P1-08/`.

## 2026-12-17T03:38:00+07:00 — P1-09 DONE
- Hiện thực `workers/sfc.worker.ts` (`@vue/compiler-sfc` `parse` → `compileScript({ id, inlineTemplate: true })` → `compileStyle({ scoped, id })`, hỗ trợ `lang="ts"` và map `vue` runtime-only), `tailwind-v3.ts` (static runtime compiler hỗ trợ `tailwind.config.*` theme colors + utility classes + cảnh báo Sass/PostCSS), và `<style type="text/tailwindcss">` cho Tailwind v4 (`@tailwindcss/browser`).
- G-FAST PASS 100%: `typecheck=0`, `vitest=0` (6/6), `antiFake=0`.
- Bằng chứng: `.agent/evidence/P1-09/`.

## 2026-12-17T03:40:00+07:00 — P1-10 DONE
- Hiện thực `src/shim/ac-preview-shim.ts` (bắt `error`, `unhandledrejection`, `console.error`, `console.warn` kèm bộ đệm hàng đợi sớm gửi WS `/__ac/events?token=...`, xử lý `reload` và `css-update` không reload) và `src/feedback.ts` (`source-map-js` map tọa độ + stacktrace `bundle.js` về đúng file `src/...` & dòng gốc, gộp trùng 2 giây, giới hạn 20 sự kiện / 15 dòng stack, che secrets I-4).
- G-FAST PASS 100%: `typecheck=0`, `vitest=0` (8/8), `antiFake=0`.
- Bằng chứng: `.agent/evidence/P1-10/`.

## 2026-12-17T03:46:00+07:00 — P1-11 DONE
- Siết bảo mật Tầng 0 end-to-end (Rust + Kotlin):
  - `ac-zcode-bridge/src/server.rs`: thêm kiểm `Origin` trước auth (từ chối 403 đối với `null`, `http://127.0.0.1:<port>`, `http://[::1]:<port>` và origin đăng ký chặn kể cả khi có token hợp lệ), đồng thời hỗ trợ cả `Authorization: Bearer <token>` và `?token=<token>`.
  - `ac-daemon/src/lib.rs`: tự động đăng ký origin của `PreviewHost` vào danh sách chặn của `ws_bridge`.
  - `PreviewSecurityPolicy.kt` + `PreviewScreen.kt`: khóa điều hướng trong origin preview (link `https://` ngoài mở hộp thoại xác nhận mở trình duyệt hệ thống; chặn cứng loopback cổng khác / `file://` / `javascript:`), giữ nguyên tắt file/content/JS-interface.
  - `PreviewSecurityPolicyTest.kt`: kiểm chứng chính sách điều hướng & `network_security_config.xml` (cleartext chỉ cho `127.0.0.1`/`localhost`).
- G-FAST PASS 100%: `clipBridge=0`, `clipDaemon=0`, `testBridge=0`, `testDaemon=0`, `gradleUnit=0` (cả `sideload` & `play`), `antiFake=0`.
- Bằng chứng: `.agent/evidence/P1-11/`.

## 2026-12-17T03:54:00+07:00 — P1-12 DONE
- Thêm 3 tool Agent/Bot `remote_safe=true` (`preview`, `get_preview_errors`, `runtime_status`) trong `ac-tools` & `ac-agent/src/tools_dispatch.rs` (hỗ trợ cả React SPA lẫn trả về `UnsupportedProject` + gợi ý backend cho Next.js/Nuxt không crash).
- Nối 4 RPC live trên kênh `androidcode-extensions` (`runtime.status`, `runtime.snapshotWorkspace`, `runtime.publishPreview`, `runtime.getPreviewErrors`) trong `ac-daemon/src/zcode_bridge_adapter.rs`.
- Thêm nút **Run Live Preview** (`InstantPreviewButton.tsx` + `instantPreviewBridge.ts`) trên cả File Viewer (`PreviewPane.tsx`) lẫn Chat Preview Cards (`AssistantPreviewCards.tsx`), kèm thẻ đề xuất backend khi phát hiện SSR (Next.js/Nuxt).
- G-FAST PASS 100%: `clipTools=0`, `clipDaemon=0`, `testAgent=0`, `testDaemon=0`, `ws=0`, `preview-engine typecheck/vitest=0`, `webui build=0`, `antiFake=0`.
- Bằng chứng: `.agent/evidence/P1-12/`.


## Vòng 17 — 2026-12-17 10:34 (+07:00) — P1-13 (NEEDS_DEVICE — Đợt 1 G-FULL + Emulator PASS)
- **Tạo đủ 6 fixture Đợt 1 (`tests/fixtures/t0/`):** `react-tailwind-lucide`, `vue3-setup-pinia-router`, `react-router-zustand-recharts`, `preact-ts`, `static-site`, `nextjs-app`.
- **Test nghiệm thu tự động:** `web-ui/packages/preview-engine/test/p1_13_fixtures_acceptance.test.ts` — Vitest 4 files / 15 tests PASS (`1.30s`), TypeScript `tsc --noEmit` PASS.
- **Cổng G-FULL Đợt 1 PASS 100%:**
  - `web-ui`: `pnpm build` PASS (`8.45s`).
  - Rust Host: `cargo clippy -- -D warnings` + `cargo test` PASS cho `ac-backend`, `ac-tools`, `ac-zcode-bridge`, `ac-daemon`, `ac-agent` (`p1_05` + `p1_12`).
  - Rust Android NDK (`arm64-v8a` + `x86_64`, `--platform 28`, 16KB flags): build PASS; `scripts/verify-16kb.ps1` PASS 4/4 ELF.
  - Gradle dual-flavor: `testSideloadDebugUnitTest`, `testPlayDebugUnitTest`, `assembleSideloadDebug`, `assemblePlayDebug` BUILD SUCCESSFUL; cả 2 APK đều đóng sẵn `assets/ui/preview-engine/esbuild.wasm` (13.98 MB) và `tailwindcss-browser.js` (287 KB).
  - `scripts/check-play-compliance.ps1`: PASS (0 violations trên `app-play-debug.apk`).
  - `scripts/check-anti-fake.ps1`: PASS (107 files, 0 violations); secret scan evidence CLEAN.
- **Nghiệm thu live trên `emulator-5554` (`scripts/spike/p1-13-device-acceptance.ps1`):**
  - `REAL_CRASH_LINES(sideload) = 0`, `REAL_CRASH_LINES(play) = 0`.
  - Chrome 124 live Tier 0: `wasmStreamingOk = true`, `wasmArrayBufferFallbackOk = true`, `esbuildInitMs = 282 ms`, `coldBundleMs = 363 ms`, `coldFirstPaintMs = 1394 ms` (`<= 2s`), `warmOfflinePaintMs = 180 ms` (`<= 1s`), `reactInstanceCount = 1` (cold & warm), `svgCount = 1`, `tailwindApplied = true`, `cspViolations = []`, `runtimeErrors = []`, `offlineCacheHits = 11/11`, `corruptRedownloadDetected = true` (`P1_13_LIVE_VERDICT=PASS`, exit 0).
- **Trạng thái:** `NEEDS_DEVICE` (chỉ còn đo thực tế trên 1 máy thật tầm trung theo Luật 2.5). Đã cập nhật `.agent/HUMAN_REQUEST.md`, `docs/spike/README-HG1.md`, dừng sạch tại các cổng con người `HG-0`, `HG-1`, `HG-2`.
- **Bằng chứng:** `.agent/evidence/P1-13/`.


## Vòng 18 — 2026-12-17 10:59 (+07:00) — HG0-01 (DONE)
- Ghi nguyên văn Quyết định Con Người (`D-004`, `D-005`) vào `.agent/DECISIONS.md`; thêm `.agent/tmp/` và `android/app/src/sideloadDebug/jniLibs/` vào `.gitignore`; lưu thông số thật S10 (`RF8M718CK6F`: Android 12 / SDK 31, SCV41, arm64-v8a, PAGESIZE 4096, 7.64 GB usable RAM, WebView 158.0.8127.92) vào `.agent/evidence/HG-1/device-info.log`.
- Đổi `sideload` `applicationId = "dev.androidcode.app.sideload"`, giữ `play` = `"dev.androidcode.app"` và giữ nguyên `namespace = "dev.androidcode.app"`.
- Thay toàn bộ action/alias/wakelock/daemon CLI/packs/scripts hardcode `"dev.androidcode.app"` sang `BuildConfig.APPLICATION_ID` / `context.packageName` / `--app-id` / `ANDROIDCODE_APP_ID` / `TERMUX_APP_PACKAGE`.
- Mở rộng `scripts/check-play-compliance.ps1` kiểm tra `package="dev.androidcode.app"` trên Play APK và chặn `libproot*`/`libtalloc*` trong `sideloadRelease`.
- G-FULL PASS: `clippy=0`, `gradle=0` (`testSideloadDebugUnitTest`, `testPlayDebugUnitTest`, `assembleSideloadDebug`, `assemblePlayDebug`), `verify-16kb=0` (4/4), `check-play-compliance=0`, `check-anti-fake=0` (134 files).
- Bằng chứng: `.agent/evidence/HG-1/device-info.log`, `.agent/evidence/HG0-01/`.


## Vòng 19 — 2026-12-17 11:21 (+07:00) — BUG-WV (S1, DONE — đủ 6 bước mục 2B)
- **Bước 1 (Tái hiện FAIL):** Viết instrumentation test thật `Tier0WebViewAcceptanceTest.kt` chạy trên cả 2 WebView của app (Main WebView `WebViewAssetLoader` + Preview WebView `127.0.0.1:<preview-port>` với `ac-daemon` `PreviewHost` + `ws_bridge` thật) → FAIL đúng 3 lỗi HTTP 404 (`/preview-engine/tailwindcss-browser.js`, `/tailwindcss`, `/favicon.ico`) và `tailwindApplied=false` (`.agent/evidence/BUG-WV/before.log`).
- **Bước 2 (Nguyên nhân gốc):** Ghi vào `tasks.yaml` (`root_cause`): (1) `instantPreviewBridge.ts` trỏ `tailwindAssetUrl` sang `./preview-engine/tailwindcss-browser.js` không có trên `PreviewHost`; (2) `css-plugin.ts` & `engine.ts` phát nguyên văn `@import "tailwindcss"` trong `<style>` khiến Chromium preload scanner gọi `GET /tailwindcss` (404) dù `@tailwindcss/browser` tự thêm sẵn; (3) `PreviewHost` trả 404 cho `/favicon.ico`.
- **Bước 3 (Sửa tối thiểu):** Publish `tailwindcss-browser.js` làm asset `/__ac/asset/tailwindcss-browser.js` từ `instantPreviewBridge.ts`, bỏ raw `@import "tailwindcss"` trong `css-plugin.ts` & `engine.ts` (+ regression test Vitest), trả `204 No Content` cho `/favicon.ico` trong `host.rs`.
- **Bước 6 (Grep mẫu tương tự):** Kiểm tra `FloatingPopupService.kt` (`WebViewAssetLoader` + `guessAssetMimeType`): sửa encoding `null` cho `.wasm` nhị phân khớp `UiAssetsPathHandler`.
- **Bước 4 & 5 (Regression PASS + G-FULL `after.log`):**
  - `emulator-5554` `sideload`: `coldPaintMs=686ms`, `warmBuildMs=211ms`, `warmPaintMs=188ms`, `reactCount=1`, `tailwindApplied=true`, 0 lỗi HTTP/CSP/console (`OK (1 test)`).
  - `emulator-5554` `play`: `coldPaintMs=562ms`, `warmBuildMs=186ms`, `warmPaintMs=228ms`, 0 lỗi (`OK (1 test)`).
  - `RF8M718CK6F` (Samsung S10 SCV41, Android 12) `sideload`: `coldPaintMs=473ms`, `warmBuildMs=225ms`, `warmPaintMs=128ms`, 0 lỗi (`OK (1 test)`).
  - `RF8M718CK6F` `play`: `coldPaintMs=1195ms`, `warmBuildMs=216ms`, `warmPaintMs=158ms`, 0 lỗi (`OK (1 test)`).
  - Cả 4 lượt chứng minh: `esbuild.wasm` tải từ `https://appassets.androidplatform.net` (`application/wasm`, `streamingOk=true`, `arrayBufOk=true`), `importmap` & `shim` có `nonce`, cookie `ac_preview_token` xác thực `/__ac/events`, `fetch` và `WebSocket` tới `ws_bridge` đều bị từ chối.
  - G-FULL PASS (`preview-engine` 15/15, `ac-daemon` tests, NDK 16KB 4/4, Gradle dual-flavor, `check-play-compliance` 0, `check-anti-fake` 0).
- **Bằng chứng:** `.agent/evidence/BUG-WV/`.


### 2026-12-17T11:25:00+07:00 — [P1-13] Đợt 1 Acceptance DONE trên Samsung Galaxy S10 (RF8M718CK6F)
- Chạy `scripts/spike/p1-13-device-acceptance.ps1 -DeviceSerial RF8M718CK6F -DeviceTag SCV41_RF8M718CK6F` (Android 12 / API 31, arm64-v8a, 4KB, SCV41):
  - `sideload` (`dev.androidcode.app.sideload`): install PASS, `REAL_CRASH_LINES=0`.
  - `play` (`dev.androidcode.app`): install PASS, `REAL_CRASH_LINES=0`.
  - Live Tier 0: `coldFirstPaintMs=1199ms` (≤ 2000ms), `warmOfflinePaintMs=240ms` (≤ 1000ms), `reactInstanceCount=1`, `warmReactInstanceCount=1`, `tailwindApplied=true`, `corruptRedownloadDetected=true`, `cspViolations=[]`, `runtimeErrors=[]`, `P1_13_LIVE_VERDICT=PASS`.
- Kết hợp với `BUG-WV` (4/4 real dual-WebView instrumentation PASS trên cả `emulator-5554` và `RF8M718CK6F`), nâng `P1-13` -> `DONE`.
- **Bằng chứng:** `.agent/evidence/P1-13/SCV41_RF8M718CK6F/` và `.agent/evidence/BUG-WV/`.


### 2026-12-17T11:39:00+07:00 — [P0-04 & P0-06] Chạy đo PRoot & Phantom Process Killer trong sandbox app trên Galaxy S10 (RF8M718CK6F)
- Chạy `S10ProotPhantomSpikeTest` (chỉ nằm trong `src/androidTestSideload`, 0 binary trong `play`/`sideloadRelease`, `check-play-compliance.ps1` PASS) bên trong tiến trình Zygote thật của `dev.androidcode.app.sideload` (`u0_a374`):
  - **P0-04 (CHỈ đại diện Android 12 / API 31 / arm64-v8a / 4KB — KHÔNG kết luận Go cho Android 17 / 16KB; giữ `P0-04 = NEEDS_DEVICE`):**
    - `libproot.so 5.1.107.105` (16KB ELF) chạy với `usedNoSeccomp=false` (`process_vm=yes, seccomp_filter=yes`), Debian 12 bookworm arm64 giải nén qua `--link2symlink` (SELinux chặn hard link trên `app_data_file`), `apt-get` exit=0, Node `v22.14.0` + `pnpm@9.15.4` exit=0 (`corepack enable` hỏng với `pnpm-12.29.0.tgz` nên pin `pnpm@9.15.4`).
    - `pnpm install --child-concurrency=2` React 19 + Vite 6: `--link2symlink` = `4531ms` (exit 0); `--config.package-import-method=copy` = `3527ms` (exit 0); `vite dev` ready `364ms`.
  - **P0-06 (S10 Android 12 / One UI SP1A):**
    - Chế độ mặc định (`max_phantom_processes=32`): `pnpm install --child-concurrency=2 + vite dev` đạt `peak=11` process (`6840ms`, `killed_externally=0`); stress 45 con (`peak=92` process): `aliveAfter25s=45`, `killed_externally=0` (app đang ở foreground `adj=0`).
    - Chế độ tắt giới hạn (`max_phantom_processes=2147483647`, `is_sync_disabled_for_tests=true`): `pnpm + vite` đạt `peak=9` process (`7242ms`, `killed_externally=0`); stress 45 con (`peak=92` process): `aliveAfter25s=45`, `killed_externally=0`, ghi nhận 90 dòng `PhantomProcessRecord` trong `ActivityManager` logcat.
    - Đã **khôi phục mặc định** (`device-config-restored.log` khớp 100% `device-config-before.log`: `is_sync_disabled_for_tests=false`, `max_phantom_processes=null`, `dumpsys max_phantom_processes=32`) và xóa `files/spike_proot` khỏi S10.
- **Bằng chứng:** `.agent/evidence/P0-04/SCV41_api31_arm64_4kb/`, `.agent/evidence/P0-06/`.


### 2026-12-17T11:48:00+07:00 — [P2-01] Triển khai SshCore thuần Rust (`russh` + `russh-sftp` + AES-256-GCM + TOFU `known_hosts`)
- Bổ sung `russh 0.66.2` (backend `ring`, không `aws-lc-rs`), `russh-sftp 4.0.0`, `aes-gcm 0.10.3` vào workspace.
- Tạo `ac-backend/src/ssh/{keys.rs,known_hosts.rs,session.rs,mod.rs}`: sinh khóa Ed25519, mã hóa AES-256-GCM với master key từ Keystore (`EncryptedSshKeyStore`), TOFU `KnownHostsStore` chặn cứng `HostKeyMismatch` (I-8), `SshCore` ghép kênh `exec`/`SFTP`/`PTY` (`tmux new-session -A -s`)/`direct-tcpip`/`ProxyJump`, keepalive 15s + reconnect backoff `1->2->5->10->30s`.
- Xóa hoàn toàn `Command::new("ssh")` & `run_ssh_command()` khỏi `backends.rs`; nối `RemoteSshBackend` & `AvfLinuxBackend` sang `SshCore`.
- Kiểm chứng: `cargo clippy --lib -D warnings` PASS, 30/30 test `ac-backend` PASS trên Docker `openssh-server` thật, `cargo ndk` arm64-v8a + x86_64 16KB PASS (4/4 ELF), `check-anti-fake` 0 vi phạm.
- **Bằng chứng:** `.agent/evidence/P2-01/`.


### 2026-12-17T12:48:00+07:00 — [TAKEOVER A0/A1 + FIX-1] Tiếp quản tại be7c09da, sửa hồi quy rustfmt trước mọi task
- A0: sao lưu `.agent/tasks.backup-handoff.yaml` (SHA-256 khớp bản gốc), lưu bộ luật `AndroidCode-Prompt-Trien-khai.md` (commit `9a837169`).
- A1: HEAD = `be7c09da` khớp HANDOFF; Docker `lscr.io/linuxserver/openssh-server:latest` có; `RF8M718CK6F` + `emulator-5554` = device.
- Baseline đỏ ở `cargo fmt`. Đối chiếu số hunk `Diff in` với `e164df20`: 13 file nhánh làm lệch THÊM (hồi quy) + drift có sẵn B-02 → mở **FIX-1 (S1)**. Nguyên nhân gốc: chú thích ALLOWLIST (P1-05) vượt max_width 100 + code mới chưa format; lọt qua vì fmt theo crate đã đỏ sẵn do B-02.
- Sửa: rút gọn mã ALLOWLIST (bảng tra D-006), tách 2 helper cấp hàm trong `ac-tools/src/git.rs`, format nguyên 20 file nhánh chạm (stdin, không đệ quy module). Thêm `scripts/check-fmt-regressions.ps1` (FAIL trên be7c09da: 13 file; PASS sau sửa).
- Phát hiện: `rustfmt --check` qua stdin luôn exit 0 kể cả có diff (rustfmt 1.11.0 & 1.9.0) — một kết luận trung gian sai ("20 file sạch ở gốc") đã được rút lại và ghi D-006.
- G-FULL: xem `.agent/evidence/FIX-1/after.log` — mọi bước PASS, chỉ còn B-02/B-03/B-04 có sẵn. emulator-5554 REAL_CRASH_LINES=0. Secret scan 0.
- Mở **BUG-1 (S2)**: `#[allow(deprecated)]` vô hiệu trên `assert_eq!` ở `ac-backend/tests/kiri_router_e2e_tests.rs:102` (từ P1-01).


### 2026-12-17T13:24:00+07:00 — [P2-02] SftpFs + search_text/git_exec phía host + watch
- Tạo `ac-backend/src/ssh/sftp_fs.rs` (`SftpFs` implement đủ `WorkspaceFs` qua `russh-sftp`: read, write_atomic, list (bỏ qua node_modules/.git/target/.venv/dist), stat, remove, rename, watch dạng polling) và `ssh/sftp_remote_cmd.rs` (lệnh `rg`→`grep` fallback và `git` chạy trên host, mọi đối số qua `shell_escape`).
- `RemoteSshBackend`/`AvfLinuxBackend` override `workspace_fs()` để trả `SftpFs`; chữ ký trait không đổi (I-9).
- I-6: path được server `realpath` rồi kiểm tra so với gốc canonical; chặn `..`, path tuyệt đối, symlink trỏ ra ngoài.
- Test đỏ trước (`E0432`) → test live trên Docker `openssh-server` thật, 2 cấu hình (busybox grep không có git; ripgrep + git), mỗi lần 2/2 PASS.
- G-FULL: clippy `-p ac-backend --lib -D warnings` exit 0; NDK 16KB + verify-16kb PASS; Play compliance PASS; sideloadRelease 0 `libproot`; anti-fake 0; secret scan 0. `cargo test --workspace`: 627 pass, 1 fail (B-04 có sẵn → mở **BUG-2 S1**).
- Clippy `--workspace` vẫn exit 101 do B-03 có sẵn; phạm vi B-03 đã cập nhật trong DISCREPANCIES.
- **Bằng chứng:** `.agent/evidence/P2-02/`.

### 2026-12-17T13:45:00+07:00 — [BUG-2] S1 DONE — tool MCP không còn bỏ qua phê duyệt (đóng B-04)
- Root cause (xác nhận bằng before.log + red-unit.log): (1) tool `mcp__*` không có từ khóa rủi ro bị xếp `Read` nên tự duyệt; (2) `/permission full` lưu ở `full_access_mode` chứ không ở `active_mode`, evaluator connector không thấy chế độ full.
- Sửa: sàn rủi ro `Write` cho `mcp__*` (`ac-tools/src/connectors.rs` + unit test); chuyển `full` vào `evaluate_connector_policy` khi `full_access_mode && !permission_read_only` (`ac-agent/src/tools_dispatch.rs`).
- Red→green: red_unit_exit=101 → green 0; `mcp_live_discovery...` before FAIL → after 0; `/permission full` test 0.
- G-FULL: `cargo test --workspace` 629 pass / 0 fail / 1 ignored (có sẵn trên HEAD); clippy `-p ac-tools --lib` 0; `-p ac-agent --lib` 101 trùng tập lỗi HEAD (B-03); fmt drift trùng HEAD (B-02), `check-fmt-regressions` 0; NDK 16KB + verify-16kb 4/4; web-ui 15/15 + build 0; Gradle 0; sideloadRelease 0 `libproot`; Play compliance 0; anti-fake 0; secret scan 0.
- Evidence: `.agent/evidence/BUG-2/`. Kế tiếp: P2-03.

### 2026-12-17T14:50:00+07:00 — [BUG-3] S0 DONE — workspace SSH không còn đọc/ghi ổ đĩa cục bộ (I-5)
- Phát hiện khi chuẩn bị P2-03 (luồng D): trên workspace `RemoteSshBackend` (không `LOCAL_FS`), legacy `read_file`/`write_file` của backend, tool agent `read_file`/`write_file` và daemon `FileRead`/`FileWrite` đều đọc/ghi thư mục placeholder CỤC BỘ thay vì file remote → vi phạm I-5 → S0.
- Root cause xác nhận bằng 2 test tích hợp Docker openssh-server thật: `red-backend.log` (panicked `bug_3_remote_rw_tests.rs:104`, đọc được LOCAL-DISK-CONTENT), `red-agent.log` (panicked `bug_3_remote_read_write_tool_tests.rs:153`).
- Sửa: legacy path-I/O của `RemoteSshBackend` fail-closed `UnsupportedOnRemoteWorkspace`; tool + daemon đi qua `WorkspaceFs` (SftpFs) khi thiếu `LOCAL_FS`, path qua `WsPath::parse` (I-6), fail-fast trước phê duyệt nếu path bị từ chối; `FileSlice::from_bytes` dùng chung cho local/remote; kiểm tra quan sát-trước-ghi băm file remote. Không đổi trait (I-9), không sửa test cũ.
- G-FULL: `cargo test --workspace` exit 0 (90 suite ok, 0 fail); clippy workspace exit 101 nhưng tập lỗi trùng P2-02 (445=445, diff rỗng; B-03); fmt-regressions 0; NDK 16KB + verify-16kb 0; web-ui 15/15 + build 0; Gradle 0 (lần 1 lỗi gọi `cmd.exe //c gradlew.bat`, không phải lỗi build); sideloadRelease 0 `libproot`; Play compliance 0; anti-fake 0; secret: 0 token, 0 thân khóa (3 file chỉ chứa header PEM mẫu của fixture `pem_scan.rs:105`).
- Evidence: `.agent/evidence/BUG-3/`. Kế tiếp: P2-03.

### 2026-12-17T15:25:00+07:00 — [P2-03] lát 1/5 (search.rs + git.rs) — 5 tool remote-safe đã kiểm chứng
- `list_dir`/`glob`/`grep` → `WorkspaceFs::list`/`search_text`; `git_status`/`git_diff` → `WorkspaceFs::git_exec` khi workspace không có `LOCAL_FS`. Nhánh local giữ nguyên. Hàm thuần dùng chung: `git_status_args`, `parse_git_status_porcelain_v2`, `git_diff_args`, `glob_match_paths`.
- Red→green: `red-search-git.log` (FAIL) → `green-search-git.log` exit 0 (Docker openssh-server :22229, REQUIRED=1). Grep thân hàm remote: 0 `std::fs`/`tokio::fs`/`WalkBuilder`/`Command::new`/`glob_files(`.
- Lỗi loại A đã sửa trong lát: `list_dir ../etc` treo chờ phê duyệt → mở rộng fast-fail WsPath (BUG-3) cho `list_dir`/`grep`/`glob`/`git_diff`; test bọc timeout 30s và panic khi quá hạn. TEST_CHANGED P1-05 (D-007).
- G-FULL: `cargo test --workspace` 633 pass / 0 fail / 1 ignored (có sẵn); clippy workspace 101 nhưng tập lỗi trùng BUG-3 (445=445, diff rỗng; B-03); fmt-regressions 0; NDK 16KB + verify-16kb 0; web-ui; Gradle; compliance; anti-fake — xem `gfull-summary-raw.txt`.
- Phát hiện mới: **BUG-4 (S0, I-5)** — `shell_exec` chạy nền/workdir/chọn shell theo máy cục bộ trên workspace SSH. Làm NGAY sau commit này (2B: S0 trước feature). Ghi chú S3: `RemoteSshBackend::build_ssh_args` còn `StrictHostKeyChecking=accept-new` nhưng chỉ test gọi (không có đường production) → DISCREPANCIES.

### 2026-12-17T15:38:00+07:00 — [BUG-4] (S0, I-5) shell_exec trên workspace SSH — DONE
- Red→green trên Docker openssh-server :22229 (REQUIRED=1): `before.log` 0/3 exit 101 → `after.log` 3/3 exit 0.
- Sửa trong `ac-agent/src/tools_dispatch.rs`, chỉ nhánh workspace không `LOCAL_FS`: `run_in_background` fail-closed `UnsupportedOnRemoteWorkspace`; `workdir` qua `WsPath` + `WorkspaceFs::stat` trên cây remote, áp bằng `cd` trong shell remote; shell chọn theo nơi chạy (`shell_invocation`), remote luôn `sh -c`, áp dụng cả cho hook/verify; fast-fail `..` cho `workdir` trước bước phê duyệt. Không đổi trait (I-9), không sửa test cũ.
- G-FULL: `cargo test --workspace` 636/0/1 ignored (có sẵn); clippy 101 + fmt-check 1 là có sẵn (tập clippy 445=445, diff rỗng; fmt-regressions 0); NDK 16KB + verify-16kb 0; web-ui; Gradle + sideloadRelease không `libproot*`; compliance; anti-fake; stub-grep; secret scan sạch.
- Song song: swarm 5 agent con (P2-04, P3-03, P3-04, P4-01, P4-03) trong worktree riêng (D-008). Kế tiếp của supervisor: P2-03 lát 2 (jobs.rs).

### 2026-12-17T16:00:00+07:00 — [P2-03] lát 2/5 (jobs.rs) — job nền chạy trên host remote
- Module mới `ac-agent/src/remote_jobs.rs`: trên workspace không `LOCAL_FS`, `shell_exec run_in_background` chạy trên host remote dưới `setsid` qua `ExecutionBackend::exec_command`. `job_output`/`job_list` đọc file qua `WorkspaceFs`; `job_kill`/`cancel`/CancelTurn/Shutdown diệt cả process group. `job_id` kiểm dạng + phải có trong bảng của phiên (I-6). Thay chặn tạm của BUG-4 bằng đường remote thật.
- `job_output`/`job_list`/`job_kill` → `remote_safe = true`. Red→green: `red-remote-jobs.log` exit 101 → `green-remote-jobs.log` 2/2 live (Docker openssh-server :22229, REQUIRED=1). Grep `remote_jobs.rs` sạch (`slice2-grep-audit.log`). TEST_CHANGED P1-05 (D-009).
- G-FULL `P2-03-S2`: khớp baseline BUG-4 ở mọi bước, trừ `cargo-test-workspace=101` do test chập chờn `ac-daemon` (B-08). Chạy lại nguyên lệnh: exit 0, 642/0/1 ignored. Clippy 101 có sẵn (tập lỗi 445=445, diff rỗng); fmt-check 1 có sẵn (fmt-regressions 0); NDK 16KB + verify-16kb 0; web-ui; Gradle + sideloadRelease không `libproot*`; compliance; anti-fake; stub-grep; secret scan sạch.
- Kế tiếp: P2-03 lát 3 theo §0.3; gộp nhánh swarm khi có báo cáo.

### 2026-12-17T16:16:00+07:00 — [P2-03] lát 3/5 (repo_map.rs) — repo map đọc qua WorkspaceFs
- `repo_map.rs` tách lõi thuần `build_repo_map_from_sources` + bộ lọc chung `is_repo_map_candidate`; `build_repo_map(root)` cục bộ giữ hành vi cũ. Workspace không `LOCAL_FS`: tool `repo_map` + repo map cố định đầu phiên + `/clear` + `@repo` liệt kê/đọc qua `WorkspaceFs` (`ToolDispatcher::workspace_repo_map`), không walk placeholder cục bộ.
- `repo_map` → `remote_safe = true`. Red→green: `red-repo-map.log` exit 101 → `green-repo-map.log` 3/3 live (Docker openssh-server :22229, REQUIRED=1). Grep sạch (`slice3-grep-audit.log`). TEST_CHANGED P1-05 ×2 (D-010).
- Lỗi loại A đã sửa trong lát: `cargo fmt -p` định dạng lại ~25 file ngoài phạm vi → hoàn tác bằng `git checkout`, chỉ rustfmt file của lát; fmt-regressions PASS.
- G-FULL `P2-03-S3`: `cargo test --workspace` 645/0/1 ignored có sẵn; clippy 101 có sẵn (445=445, diff rỗng); fmt-check 1 có sẵn (fmt-regressions 0); NDK 16KB + verify-16kb 0; web-ui; Gradle + sideloadRelease không `libproot*`; compliance; anti-fake; stub-grep; secret scan sạch.
- Swarm: P3-04 có báo cáo (DONE, `swarm/p3-04` @ `faa3fa91`, merge-tree sạch). Chưa gộp. Kế tiếp: P2-03 lát 4 (checkpoint.rs).

### 2026-12-17T16:30:00+07:00 — [P2-03] lát 4/5 (checkpoint.rs) — checkpoint qua WorkspaceFs
- `CheckpointStore::{create_snapshot_fs,diff_against_fs,rollback_fs,restore_file_fs}`: cây workspace đi qua `WorkspaceFs`, blob/manifest giữ ở kho nội bộ (nhóm b). Caller rewind, `/undo`, `/redo`, finalize lượt, workflow, subagents chuyển sang hàm dispatcher chọn đường theo `LOCAL_FS`.
- `revert_stage`/`revert_redo` → `remote_safe = true`. Red→green: `red-checkpoint.log` exit 101 → lần 1 đỏ (`attempt1-checkpoint-failed.log`, assert sai, xem dưới) → `test-ac-agent-remote.log` exit 0 (checkpoint 3/3 live + gate P1-05 1/1 + repo_map 3/3). Grep `slice4-fs-fn-audit.log` sạch (chỉ blob nội bộ). TEST_CHANGED P1-05 (D-011).
- Lỗi loại A đã sửa trong lát: (1) assert của test mới coi `.androidcode/` do `ToolDispatcher::new` tạo là bị rò → sửa assert, quét đệ quy tên file remote. (2) Phần sửa trong `ac-agent/src/lib.rs` tạo drift rustfmt mới (40 hunk so với 33) → định dạng lại đúng các dòng đã sửa, fmt-regressions PASS.
- G-FAST `P2-03-S4`: `cargo test -p ac-agent -p ac-tools` exit 0 (107/0/1 ignored có sẵn: `live_anthropic_proxy_…`). Clippy ac-tools+ac-agent 101 có sẵn (21=21, 0 mới). fmt-regressions 0. anti-fake 0.
- Swarm đang chạy: P4-01, P2-05, P3-01, P2-09 (worktree `swarm-*`). Kế tiếp: G-FULL lát 4 → lát 5 (formatters/document/lsp).

### 2026-12-17T16:42:00+07:00 — [P2-03] lát 5 (document/formatters/lsp)
- `document.rs` có lõi thuần theo bytes; dispatcher `read_tool_file_bytes` đọc qua `WorkspaceFs` khi không `LOCAL_FS`. `open_document`/`search_document`/`read_image` → `remote_safe = true` (D-012). `lsp` giữ false (spawn() không có stdio tương tác); `formatters.rs` không có caller production.
- Red→green: `red-document.log` 101 → lần 1 lỗi biên dịch (`attempt1-compile-error.log`, thiếu `.await` ở fast path `read_image`) → lần 2 treo 60s (`attempt2-approval-timeout.log`; `read_image` + `../` chờ phê duyệt, hành vi có sẵn, test đổi sang `open/search_document`) → `green-document.log` exit 0 (document 2/2, checkpoint 3/3, gate 1/1).
- Lỗi loại A đã sửa trong lát: clippy `needless_borrow` ở `document.rs` (`attempt1-clippy-needless-borrow.log`) → sửa, clippy 21=21, 0 lỗi mới.
- G-FAST `P2-03-S5`: `cargo test -p ac-agent -p ac-tools` exit 0 (109/0/1 ignored có sẵn), chạy lại sau khi sửa clippy cũng 109/0/1. fmt-regressions 0. anti-fake 0. TEST_CHANGED P1-05 (D-012).
- Kế tiếp: P2-03 lát 6 (`apply_patch`/`multi_edit`/`cd`/worktree), sau đó G-FULL rồi đóng P2-03.

### 2026-12-17T16:55:00+07:00 — [P2-03] lát 6 + 6b (apply_patch / multi_edit / cd)
- `apply_patch` (search/replace + unified add/update/delete/move), `multi_edit` và `cd` chạy qua `WorkspaceFs` trên workspace remote; 3 tool → `remote_safe = true` (D-013). Quan sát fs/replay giữ nguyên.
- Red→green: `red-edit.log` 101, `red-cd.log` 101 → xanh `green-edit.log`/`green-cd.log` exit 0 (edit 2/2, cd 2/2, gate 1/1, kèm shell 3/3 và jobs 2/2). Lần thử lỗi: `attempt1-approval-timeout.log` (test `../` trong patch chờ phê duyệt, hành vi có sẵn, bỏ bước đó), `attempt1-cd-shell-cwd.log` (lỗi loại A thật: shell remote bỏ qua cwd của `cd`, đã sửa), `attempt2-cd-test-dot.log` (test sai: `cd .` không về gốc, đổi sang `cd ../..`).
- G-FAST `P2-03-S6`: `cargo test -p ac-agent -p ac-tools` exit 0 (113/0/1 ignored có sẵn). Clippy 101 có sẵn (21=21, 0 mới). fmt-regressions 0. anti-fake 0. TEST_CHANGED P1-05 (D-013).
- Còn lại của P2-03: `enter_worktree`/`exit_worktree` (lát 7), rồi G-FULL. `lsp` giữ false có lý do (D-012).

### 2026-12-17T17:25:00+07:00 — [MERGE-1] gộp swarm P2-04, P3-04, P3-03, P4-03 + G-FULL
- Gộp `--no-ff` 4 nhánh (xung đột `ac-backend/src/lib.rs`, giữ `sync` + `termux`), D-014. `cargo check --workspace --all-targets` exit 0; `cargo test -p ac-backend` 53/0.
- G-FULL `MERGE-1`: workspace 671/0/1 ignored; clippy 445=445; fmt-regressions 0; anti-fake 0; NDK + 16KB PASS; web-ui 15/15 + 20/20, build 0; Gradle + sideloadRelease 0 `libproot*`; play-compliance PASS; stub grep + secret scan sạch.
- Sự cố môi trường: hết paging file (3 agent build song song) rồi hết đĩa D:. Dọn `target/` của worktree swarm đã xong và `incremental` của worktree chính, chạy lại với `-j 2`.
- tasks.yaml: P2-04 DONE, P3-04 DONE, P3-03 NEEDS_DEVICE (+`LICENSE_DECISION_PHP`), P4-03 NEEDS_DEVICE.
- Còn chạy: swarm `p4-01`, `p2-05`, `p3-01`, `p2-09`. Còn lại của P2-03: `enter_worktree`/`exit_worktree` (lát 7) + `lsp` có lý do.

### 2026-12-17T17:45:00+07:00 — [MERGE-2] gộp swarm P2-05 + P3-01 + G-FULL
- Gộp `swarm/p2-05` và `swarm/p3-01` (D-015). `cargo check --workspace --all-targets` 0; `ac-backend`+`ac-daemon` 118/0.
- Lỗi gặp và cách xử lý: (1) hosts_rpc lỗi do sshd phạt nguồn → chờ rồi chạy lại xanh; (2) anti-fake `I-4-PRIVATE-KEY` ở test P2-05 → `concat!` tách tiêu đề PEM; (3) script NDK ghi đè log MERGE-1 → khôi phục từ git.
- G-FULL `MERGE-2` xanh: clippy 445=445, fmt 0, anti-fake 0, NDK + 16KB PASS, web-ui 15/15 + 20/20 + build, Gradle + sideloadRelease 0 `libproot*`, play-compliance PASS, stub grep + secret scan sạch.
- tasks.yaml: P2-05 NEEDS_DEVICE (UI chưa mở trên máy), P3-01 NEEDS_DEVICE/`NEEDS_HOST` (cần host có Docker; kiri UNVERIFIED).
- Còn chạy: swarm `p4-01`, `p2-09`. P2-03 còn lát 7 (worktree) và `lsp` (false có lý do).

### 2026-12-17T18:00:00+07:00 — [MERGE-3] gộp swarm P2-09 + G-FULL
- Gộp `swarm/p2-09` (D-016). Workspace 690 pass; 1 lỗi do sshd phạt nguồn → chờ rồi chạy lại xanh 2/2. Clippy 445=445, fmt 0, anti-fake 0, NDK + 16KB PASS, web-ui 15/15 + 20/20 + build, Gradle + sideloadRelease 0 `libproot*`, play-compliance PASS, stub grep + secret scan sạch.
- Test Kotlin theo flavor chạy thật: Play ẩn 5/5, Sideload hiện 3/3, model 6/6.
- tasks.yaml: P2-09 NEEDS_DEVICE (chưa kiểm màn hình trên máy).
- Còn lại: swarm `p4-01` (không có file đổi 95+ phút, không commit, không báo cáo), P2-03 lát 7 + đóng bằng G-FULL.

### 2026-12-17T18:20:00+07:00 — [P2-03] lát 7 enter_worktree/exit_worktree
- Đỏ: `red.log` exit 101 (tool bị ẩn, `UnsupportedOnRemoteWorkspace`). Xanh: `green-attempt1.log` 2/2 trên Docker sshd. Hồi quy: ac-tools 33/33, ac-agent 82 pass + 1 ignored có sẵn. fmt-regressions 0, anti-fake 0, clippy 78 lỗi / 21 loại, 0 lỗi mới so với baseline. MERGE-4 (cây gộp P4-01): mọi exit 0 trừ clippy 101 = 445 lỗi có sẵn, bằng baseline.

### 2026-12-17T18:40:00+07:00 — [P2-03] ĐÓNG, G-FULL FINAL
- HEAD f4d4efb5. Mọi bước exit 0 trừ clippy 101 (445 = baseline) và cargo fmt --check 1 (lệch có sẵn). Test workspace lần 1: 703 pass / 1 fail (sshd Disconnected); sau D-018: 704 pass / 0 fail / 1 ignored. Chi tiết: .agent/evidence/FINAL/closing-note.md.

### 2026-12-17T18:55:00+07:00 - [BUG-1] DONE (DOD_PARTIAL), commit 26302aea
- 2 warning hat; clippy ac-backend --all-targets van 101 do loi expect_used co san (B-03). Xem D-019.

### 2026-12-17T18:50:00+07:00 - [BUG-5] DONE, commit acff9fbb
- Harness P2-04 de lai nc mo coi; da sua o stop_sshd. Test workspace 704 pass / 0 fail / 1 ignored; nc=0, sshd-session=0 sau khi chay.

### 2026-12-17T19:40:00+07:00 - [BUG-6, BUG-7] DONE, commit ec0f67f6, gop dc286526
- BUG-6 (S1): verify-16kb.ps1 them -ApkPath, quet moi .so trong APK sideload + play (12/12 ELF dat, test 14/14). BUG-7 (S2): allowlist hep cho check-invariants (test 12/12, repo that 0 violation). MERGE-4: cac script exit 0; clippy workspace 101 = baseline co san. Xem D-023.

### 2026-12-17T19:55:00+07:00 - [P3-01] gop swarm/p301 (b77b3eb4), NEEDS_HOST
- 6/6 test Docker engine that exit 0 (doc lap 2 lan + tren cay gop); kiri bo khoi ContainerRuntime. Sau gop check-invariants FAIL 2 vi pham (gateway doc /proc/net/tcp; dong BUG-7 trong tasks.yaml) da sua, chay lai 0 violation / play-compliance 0 / anti-fake 0. Xem D-024; evidence: MERGE-5.

### 2026-12-17T20:15:00+07:00 - [BUG-8] DONE, commit 9f470036, gop da95fb56; gop swarm/audit ebd5f3bf
- Noi AtomicPackInstaller vao daemon PackInstall RPC, xoa PackInstaller cu, P4-01 WIRING_PENDING da go. 9/9 test bug_8 xanh (doc lap + tren cay gop), docker-live 0, anti-fake/invariants/play-compliance/fmt 0. clippy -D warnings 101 = baseline B-03 ac-agent (khong hoi quy). Xem D-025; evidence: BUG-8, MERGE-6.


### 2026-12-17T20:25:00+07:00 - [FIX-2] DONE
- Plan mode va present tren workspace remote da di qua WorkspaceFs. Test live Docker before 101, after 0; 11 target remote + wave_b + production_features khong hoi quy; fmt/anti-fake/invariants 0. clippy 101 = baseline B-03. Xem D-026; evidence: FIX-2.


### 2026-12-17T20:35:00+07:00 - [FIX-3] DONE
- use_skill tren workspace remote doc skill qua WorkspaceFs. Test live Docker before 101, after 0; hoi quy xanh; fmt/anti-fake/invariants/play-compliance 0. delegate_subagent con lai (FIX-4). Xem D-027; evidence: FIX-3.


### 2026-12-17T20:45:00+07:00 - [FIX-4] DONE
- delegate_subagent tren workspace remote doc profile qua WorkspaceFs. Test live Docker before 101, after 0; hoi quy xanh; daemon xanh khi chay lai -j 2; fmt/anti-fake/invariants/play-compliance 0. Xem D-028; evidence: FIX-4.


### 2026-12-17T20:55:00+07:00 - [FIX-5] DONE
- ralph verify chay dung thu muc remote sau cd. Test live Docker before 101, after 0; hoi quy xanh; fmt/anti-fake/invariants/play-compliance 0. Mo S3: spill/economizer/crew dung workspace_root/.androidcode. Xem D-029; evidence: FIX-5.


### 2026-12-17T21:05:00+07:00 - [AUDIT] diem 4 va 13 dong, khong doi code
- Doc code: guard fs_observation local chi dat sau cong remote; formatters khong co caller production. Xem D-030.


### 2026-12-17T20:58:00+07:00 - [G-FULL-FINAL] hoan tat
- Xanh: workspace test 726/0, ndk 2 ABI + 16KB, web-ui, gradle debug + sideload release, play-compliance, anti-fake, invariants, emulator smoke (0 crash). Do: clippy -D warnings ac-agent (3 type_complexity, B-03). NEEDS_DEVICE: RF8M718CK6F khong ket noi. Evidence: G-FULL-FINAL/REPORT.md.

### 2026-12-17T21:46:24+07:00 - [DOCS] ghi quyet dinh PHAN C (D-031)
- DROPPED P0-05/P2-08/P3-02; P0-04, P0-08 DONE + EMULATOR_ACCEPTED (evidence C2 da gop ed47d8f1); mo BUG-9 (S3 OPEN) va BUG-10 (S3 ACCEPTED_BASELINE); viet lai HUMAN_REQUEST.md, dau STATE.md, HANDOFF.md. Khong doi ma nguon.

### 2026-12-17T21:58:00+07:00 - [P2-06] DONE + EMULATOR_ACCEPTED (gop swarm/proot-chain)
- Gop 6f140a15 thanh ccbf297b theo D-031 (C2/C5). Sau gop: check-invariants 0, check-anti-fake 0, verify-16kb sideload jniLibs 8/8 PASS, p2_06 14/14, ac-backend test 0, clippy ac-backend --lib -D warnings 0. fmt exit 1 = baseline 1623 diff (khong nam trong file P2-06). Play khong co libproot*. Evidence: P2-06, MERGE-P2-06.


### 2026-12-17T22:05:00+07:00 - [MERGE] swarm/clippy gop xong (d6c3fd4c)
- Xung dot p2_09_runtime_settings_tests.rs giai quyet: giu logic C1 (AVF unavailable) cua P3-05, ap dung unwrap_or_else cua clippy. Sau gop: invariants 0, anti-fake 0, fmt-regressions 0, p2_09 5/5, p2_06 14/14.
- OBSERVATION (chua ket luan flaky chac chan): ws_bridge_terminal_spawn_write_data_and_close timeout 1 lan khi chay song song cargo test -p ac-backend -p ac-daemon; chay lai zcode_bridge_daemon_tests 3 lan 25/25 PASS, chay rieng 2 lan PASS. Test khong nam trong file bi gop doi. Can theo doi neu tai dien.
- clippy --all-targets (-D warnings) exit 101: 7 file loi, TAT CA untouched boi cac lan gop va co trong baseline be7c09da (ssh_core_tests, kiri_router_e2e_tests, pack_installer_tests, phase3_backends_tests, p1_03_project_detector_tests, ac-agent lib 3 type_complexity). Evidence: MERGE-CLIPPY.


### 2026-12-17T22:06:00+07:00 - [MERGE] swarm/ui gop xong (970fa559)
- Xung dot runtime_settings.rs va p2_09 tests giai quyet: giu logic C1/C6 cua HEAD, bo hang AVF_DEFERRED_REASON trung (giu ban tieng Viet ma test UI androidTest yeu cau), rustfmt 2 file. Sau gop: invariants 0, play-compliance PASS, anti-fake 0, fmt-regressions 0, p2_09 7/7, ac-daemon test exit 0, clippy ac-daemon --lib -D warnings exit 0, secret scan sach. Evidence: MERGE-UI.


### 2026-12-17T22:08:00+07:00 - [MERGE] swarm/p4-03b gop xong (de85e7c1)
- Gop khong xung dot. Sau gop: invariants 0 (663 file), play-compliance PASS, anti-fake 0 (279 file), com.termux chi nam trong src/sideload/AndroidManifest.xml, emulator-5554 khong con package termux (chi con dev.androidcode.app.sideload), secret scan sach. P4-03 van PARTIAL: RUN_COMMAND live bi chan boi secure keyguard, can thiet bi that. Evidence: MERGE-P4-03B, P4-03.


### 2026-12-17T22:10:00+07:00 - [MERGE] swarm/p3-05 + swarm/proot-chain gop xong (9f4f535e)
- Gop khong xung dot. Sau gop: invariants 0 (669 file), play-compliance PASS, anti-fake 0 (285 file), fmt-regressions 0, p2_07 12/12, p4_04 9/9, ac-backend test exit 0, clippy ac-backend --lib -D warnings exit 0, secret scan sach. Dep moi: flate2, reqwest (ac-backend). Evidence: MERGE-PROOT-CHAIN.

### 2026-12-17T22:12:00+07:00 - [P2-07][P4-04][P3-05] cap nhat trang thai
- P2-07 DONE + EMULATOR_ACCEPTED; P4-04 DONE + EMULATOR_ACCEPTED + WIRING_PENDING; P3-05 NEEDS_DEVICE + EMULATOR_BLOCKED (PIN). Evidence: P2-07, P4-04, P3-05, MERGE-PROOT-CHAIN.

### 2026-12-17T22:20:00+07:00 - [P4-02] packs.yml (NEEDS_CI_RUN)
- Doi ten workflow, ghim SHA termux-packages, them smoke-test API 28/35, sua prefix .sideload, them check-workflow.py/check-repro.sh/smoke-pack.sh. Lan repro dau cho ket qua gia (zstd thieu, hash rong) da bi loai; chay lai co chan hash rong -> PASS. Evidence: P4-02.

### 2026-12-17T22:19:41 - [P2-05][P2-09] NEEDS_DEVICE -> DONE (C7)
- Kiem lai log tho UTF-16: EXIT_CODE=0, BUILD SUCCESSFUL, XML failures=0 (P2-05 run3, P2-09 sideload+play). Secret scan sach. Cac co: EMULATOR_UI_VERIFIED, WIRING_PENDING (P2-05), UI_PARTIAL (P2-09).


### 2026-12-17T22:25:58+0700 - [P2-10] live test voi Docker sshd that
- Gop swarm/p2-10 (e329bee4). Chay p2_10_wiring_tests voi ANDROIDCODE_TEST_SSH_REQUIRED=1 tren container ac-test-sshd:22229 that: 5 passed, 0 failed, 4.46s, exit 0 (lan chay khong harness truoc do 0.14s chi la skip, khong tinh la bang chung). Da go container. Evidence: MERGE-P2-10/test-p2_10-live-sshd.log.

### 2026-12-17T22:27:21 - [P2-10] nghiem thu Dot 2: PARTIAL, NEEDS_DEVICE
- Lap ma tran tieu chi vs bang chung. Khong co bang chung FastAPI/Go/Rust trong PRoot; S10 khong cam. Khong danh dau DONE.

### 2026-12-17T22:29:21 - [P4-05] nghiem thu Dot 4: PARTIAL, NEEDS_DEVICE
- Lap ma tran tieu chi vs bang chung. Khong co pack that nen khong co so do T1 (>=3x so voi T2A). Tu choi pack gia va rollback theo pha PASS o muc host; canh bao user phu phia Kotlin chua co. Khong danh dau DONE.

### 2026-12-17T22:53:46 - [G-FULL-FINAL-2] cong cuoi
- G-FULL-FINAL-2 (HEAD 6c88213e): moi buoc exit 0 tru cargo-fmt-all (exit 1, drift B-02) va clippy --all-targets -D warnings (exit 101, baseline BUG-S3 ACCEPTED_BASELINE). Set-diff vs be7c09da: new_distinct=0 (plain va -D), fmt-regressions 0 drift moi. Da sua 1 dead_code (relay_port) o goc, khong them #[allow]. Chi tiet: .agent/evidence/G-FULL-FINAL-2/REPORT.md.

### 2026-12-17T23:29:38+07:00 - [P3-01/P3-03/P4-03] dong 3 task
- P3-01 DONE (Docker 6/6), P3-03 DONE (wasm-runtime 20/20, WasmReplUiTest 1/1 tren emulator-5554), P4-03 DONE: Termux that v0.119.0-beta.3 x86_64 (SHA-256 khop) tren emulator-5554, am instrument OK (3 tests), banner SSH-2.0-OpenSSH_10.6, 8022 LISTEN. Loi moi truong (libcrypto.so.4, host key, grant mat sau gradle uninstall) da ghi trong LIVE-REPORT.md, khong mo FIX. Da go Termux va app khoi emulator. check-play-compliance exit 0, check-anti-fake exit 0.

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

## 2026-12-18 (C14: P2-05 + P2-07 noi day)
- P2-05 (Kotlin): SshMasterSecret (ref ssh:master) + KeystoreSecretStore.ensureSshMasterAndPush() trong pushAllSecretsToNative(). Loi that: sanitizeRef doi ssh:master thanh ssh_master nen cold-boot day sai ten vao daemon, va khong co code production nao sinh master secret. SshMasterSecretTest 6/6 (red exit 1 -> green exit 0), compile androidTest exit 0. Giu WIRING_PENDING vi androidTest chua chay tren emulator.
- P2-07 (Rust): ProotLinuxBackend::provision (caller production cua OciPuller), BackendRouter::enable_proot_linux/proot_linux, BackendError::code, CoreDaemon::provision_proot[_for_flavor] (khoa tuan tu), RPC proot.provision, JNI set_device_bridge bat PRoot theo is_sideload_build. Test: ac-backend 5/5, ac-daemon 3/3, ac-android-jni 2/2; red truoc code (exit 101). cargo test -p ac-backend -p ac-daemon exit 0; clippy -D warnings (lib + test moi) exit 0; check-anti-fake 0, check-invariants 0.
- Luu y: clippy --all-targets cua ac-android-jni co 12 loi expect() o unit test cu trong lib.rs; baseline HEAD cung 12 (kiem bang git stash) nen khong phai hoi quy do C14.
- Evidence: .agent/evidence/C14/.

## 2026-12-18 (C14: P4-04 noi day)
- P4-04: EscalationInbox (escalation.rs), BackendRouter::set_distribution_flavor/distribution_flavor/escalations/routed_backend_in, WorkspaceRoutedBackend::observe_for_escalation, CoreDaemon::resolve_workspace_backend dung routed_backend_in(root), RPC escalation.list/confirm/dismiss (runtime_settings.rs), JNI set_device_bridge dat flavor. Flavor mac dinh Play (fail closed).
- Test that (khong mock): script that bai that (cmd tren Windows, sh tren Unix) di qua LocalPack. ac-backend 5/5, ac-daemon 3/3, ac-android-jni 2/2. Red truoc code: exit 101.
- Loi tu sua trong luc lam: PathBuf thieu import (lib.rs), clippy cmp_owned (PathBuf::from so sanh -> Path::new). Da chay lai clippy -D warnings exit 0.
- Hoi quy ac-backend+ac-daemon+ac-android-jni exit 0 (47 bo ok, 0 fail); check-anti-fake 0, check-invariants 0; quet secret evidence 0.
- Con thieu: UI xac nhan tren Android (UI_PENDING).

## 2026-12-18 (C14: P3-01 mot phan)
- P3-01: RemoteContainer (container/remote.rs), RemoteSshBackend::with_container/start_container/container_exec_argv/shutdown, exec_command chay trong container, tu choi khi chua start. Test thuan 4 + 1 live (tu bo qua). Red exit 101 -> green exit 0; clippy -D warnings lib + test exit 0; hoi quy ac-backend+ac-daemon+ac-android-jni exit 0 (48 bo ok, 0 fail).
- TEST_CHANGED: khong. phase3_backends_tests.rs va router.rs chi them truong `container: None` vao literal RemoteSshBackend de bien dich, khong doi assertion.
- Docker engine khong tra loi (docker info exit 124 x4, khong vmmem, WSL khong co distro). Khong khoi dong lai Docker Desktop (ngoai pham vi). Test live KHONG tinh la PASS. P3-01 IN_PROGRESS, xem BLOCKERS B-C14-1.
- Sua sai sot so sach (2026-12-18): lenh sed doi P3-01 sang IN_PROGRESS that bai (unterminated s) nen commit 1fde843a3 con ghi status DONE trong tasks.yaml trong khi BLOCKERS/LOG/STATE noi IN_PROGRESS. Da sua bang Edit, kiem YAML parse ra IN_PROGRESS va flags dung; STATE.md dong Tong so task/IN_PROGRESS da dong bo.

## 2026-12-18 (C14: P4-01 android_user_id that)
- P4-01: AndroidUserId (uid/100000) dat ANDROIDCODE_ANDROID_USER_ID bang Os.setenv trong CoreForegroundService.bootCoreRuntime truoc startCore; RuntimePacksOverlay hien banner canh bao user phu (values + values-vi). Truoc do bien nay khong duoc dat o dau trong code Android nen luon rơi ve 0.
- Test: AndroidUserIdTest 5/5 (red Unresolved reference -> green exit 0); testSideloadDebugUnitTest + testPlayDebugUnitTest exit 0; assembleSideloadDebug + assemblePlayDebug exit 0; check-invariants 0, check-anti-fake 0.
- Chua kiem: user phu that tren emulator/may (chua tao user phu, chua chup banner). Flag USER_ID_UNVERIFIED_ON_DEVICE.

## 2026-12-18 (D-036: BUG-15 DONE, P3-05 DONE)
- P3-05: anh that tren emulator-5554 (API 35) cho Onboarding (pill + overlay) va Settings -> Runtime Environments, ca play va sideload; androidTest moi ui/OnboardingShotUiTest.kt, ui/RuntimeEnvironmentsShotUiTest.kt (EXIT=0 ca 2 flavor). Play: chi Instant/AVF/Remote SSH, khong buoc Runtime Packs (I-1). Smoke REAL_CRASH_LINES=0 ca 2 flavor (.agent/evidence/P3-05/smoke/). Xem .agent/evidence/P3-05/REPORT-D036.md.
- BUG-15 (S3, f326aab99): play Onboarding danh so 1 -> 3 vi so ghi cung trong strings.xml. OnboardingSteps danh so theo buoc hien thi; red (compile fail) -> green 3/3 x 2 flavor; unit test 108/0 sideload, 106/0 play; verify-16kb 20/20; invariants, play compliance, anti-fake exit 0.
- Gioi han: DoD goc P3-05 con phu thuoc P3-01 IN_PROGRESS (B-C14-1; docker info rc=124 luc 09:55) -> co DEPENDENCY_OPEN_P3-01.
- Su co: agent lo tao file rong D:/VibeCodeProject/AndroidCode/.agent-placeholder-never-used (repo goc) luc 09:55; da xoa ngay, git status repo goc khong con dau vet. Xem DISCREPANCIES.

## 2026-12-18 (D-036: P2-10 vite dev + HMR trong Browser app)
- Dung lai rootfs Debian amd64 + Node 22 trong sandbox app (bi xoa boi `pm clear` dau phien P3-05): SHA-256 khop tren host va may (I-7); S10 p004 OK (1 test).
- S12ProotViteHmrSpikeTest (androidTestSideload, khong ship): vite 6.0.11 trong PRoot, TCP 127.0.0.1:5173 ok, mo qua AndroidCodeBridge.openNativePreview, sua msg.js -> HMR_V1 -> HMR_V2 khong reload (marker window giu nguyen), vite log `hmr update /main.js`. OK (1 test), FATAL/ANR=0, sau test listen_rows=0 leftover_procs=0.
- Phat hien BUG-16 (S2, OPEN): proot ignore SIGTERM, destroyForcibly khong co tac dung, SIGKILL proot bo lai node mo coi (PPid=1). Production proot.rs chi kill_on_drop. Xem .agent/evidence/BUG-16/REPORT.md.
- Cong: check-invariants 0 (710 file), test-check-invariants 0, check-anti-fake 0, quet secret evidence 0.

## 2026-12-18 (BUG-16 DONE)
- proot.rs exec_command: process_group(0) + killpg(SIGKILL) khi timeout/cancel. Test bug_16_proot_tree_kill_tests.rs (cfg unix) cross-compile x86_64-android, chay tren emulator-5554: do (proot gia 2 FAIL; proot+Debian that uid app FAIL, child song) -> xanh (3/3; that 1/1, child chet). Ban sua khoi phuc sau git stash rieng proot.rs giong het (cmp 0).
- Cong: fmt-regressions 0, fmt 0 diff, clippy lib + test 0, ac-backend 142/0, ac-daemon 82/0, cargo ndk release 2 ABI 0, assemble 2 flavor 0, verify-16kb 4/4 + 20/20, invariants 0, play-compliance 0, anti-fake 0.
- Don emulator: xoa files/spike_proot, files/bug16 (app sideload), /data/local/tmp/ac_stage, /data/local/tmp/bug16_tests; 0 tien trinh sot (emulator-cleanup.log).
- Con lai: duong drop future tu ben ngoai chi kill_on_drop (DROP_PATH_UNTESTED).

## 2026-12-18 (BUG-17 + BUG-18 DONE)
- BUG-17 (S1): check-anti-fake.ps1 bat them inner attribute #![allow(clippy::...)]; test-check-anti-fake 8/8 (do -> xanh). Commit 7cae8a783.
- BUG-18 (S2): 9 file test bo allow clippy cap file, chuyen sang Result + ?; 58 test truoc = 58 sau, clippy 9/9 EXIT=0, dieu kien assert giu nguyen. Commit 07f2c407a.
- Cong: check-anti-fake 0 (315 file), fmt-regressions 0, rustfmt 10/10 file da sua sach, quet secret evidence BUG-16/17/18 0.
- Tiep: G-FULL (gfull6.sh).

## 2026-12-18T11:12+07:00 (G-FULL-FINAL-6)
- HEAD fa40859eb, 28 buoc, 11:00:16 -> 11:07:26. Tat ca exit 0 tru cargo-fmt-all (1) va clippy-all-targets-json (101), deu la baseline BUG-10; fmt-regressions 0, clippy-setdiff new_distinct=0 (385 -> 200).
- cargo test 127 suite ok, 0 failed, 1 ignored (live test co tu be7c09da). Gradle debug + release BUILD SUCCESSFUL; 16KB 20/20; play proot/talloc 0 entry; play-compliance 0; anti-fake 0 (315 file); secret scan 0 (rerun 0 file khop).
- Evidence: .agent/evidence/G-FULL-FINAL-6/REPORT.md.
