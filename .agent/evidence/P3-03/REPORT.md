# P3-03 — Tầng 0B: Pyodide, PGlite, sql.js (+ php-wasm), tool `run_wasm`, timeout/giới hạn output

Nhánh `swarm/p3-03`, tách từ `551280d8`. Trạng thái đề xuất: **PARTIAL (PASS phần web-ui trên Node; NEEDS_DEVICE phần WebView/APK; php-wasm BLOCKED vì giấy phép)**.

## Tóm tắt
- Package mới `web-ui/packages/wasm-runtime` (`@androidcode/wasm-runtime`):
  - `src/protocol.ts`: giao thức host ↔ worker, `WorkerLike` (DOM `Worker` hoặc adapter `worker_threads`).
  - `src/engines.ts`: engine thật Pyodide (`loadPyodide` + `setStdout/setStderr({batched})` + `runPythonAsync`), sql.js (`initSqlJs` + `Database.exec`), PGlite (`PGlite.create()` + `exec`). Engine được cache theo worker nên state REPL giữ qua các lần chạy. PHP trả lỗi tường minh `RUNTIME_UNAVAILABLE` (xem mục giấy phép), không giả lập output.
  - `src/worker/core.ts` + `src/worker/runtime.worker.ts`: lõi worker dùng chung + entry Web Worker cho WebView.
  - `src/limits.ts`: `WASM_DEFAULT_TIMEOUT_MS = 60_000`, `WASM_MAX_OUTPUT_BYTES = 1 MiB`, `CappedOutput` (cắt theo byte UTF-8, không xé code point, thêm marker `[androidcode: output truncated, exceeded N bytes]`), `clampTimeoutMs` (không bao giờ vượt 60 s).
  - `src/host.ts`: `WasmRuntimeHost` — tuần tự hóa run, timeout bằng `worker.terminate()`, vượt 1 MB thì cắt + terminate (`OUTPUT_LIMIT`), worker crash → `WORKER_CRASH`, `cancel()` (Ctrl-C) → `CANCELLED`; worker bị kill được tạo lại lười ở lần chạy sau.
  - `src/runWasm.ts`: tool `run_wasm` (tên, mô tả, JSON schema, `parseRunWasmInput`, `runWasmTool` không bao giờ throw; input sai → `INVALID_INPUT`; code ≤ 256 KiB).
  - `src/repl.ts`: `WasmReplSession` cho tab Terminal (`python>`, `psql>`, `sqlite>`, `php>`), nhận chuỗi `onData` của xterm (CR, DEL/BS, Ctrl-C, bỏ escape sequence), Python block kết thúc bằng dòng trống (`... `), SQL kết thúc bằng `;` (`...> `), xuất CRLF.
  - `src/assets.ts` + `vite/wasmAssetsPlugin.ts`: manifest 8 asset pin SHA-256 + size; plugin Vite emit vào `dist/wasm-runtime/` và **fail build** nếu hash/size lệch; `fetchVerifiedAsset` kiểm hash trước khi trả bytes.
- Test thật (không mock runtime): host chạy worker thật qua `node:worker_threads` (Node 25 tự strip type nên fixture `.ts` chạy trực tiếp) với Pyodide/sql.js/PGlite thật.

## Quyết định I-1 / I-7 (đã kiểm chứng trong tài liệu)
- Kế hoạch 4.1 ghi Tầng 0 "hợp lệ Play"; esbuild-wasm "đóng sẵn trong `assets/` của APK (không tải từ mạng)". Thiết kế 1.9 không nói tải theo nhu cầu. Đợt 3 DoD: "Chạy script Python ... & truy vấn Postgres WASM offline trên bản `play`" ⇒ phương án: **bundle cục bộ, pin SHA-256**, không có code tải runtime từ mạng.
- `loadPyodide` được gọi với `indexURL` cục bộ; không cấu hình `packageBaseUrl`/CDN nên `micropip`/`loadPackage` từ mạng không có nguồn. **UNVERIFIED**: wheel ngoài stdlib (vd. `numpy` trong DoD Đợt 3) chưa được bundle — cần quyết định bundle thêm wheel (pin hash trong `pyodide-lock.json`) ở task sau.
- **UNVERIFIED (NEEDS_DEVICE)**: PGlite trong trình duyệt tự định vị `pglite.wasm/pglite.data` qua `import.meta.url`; chưa chạy thử trên WebView thật nên chưa chứng minh asset được nạp từ `assets/ui/wasm-runtime/pglite/`. Có thể cần truyền `pgliteWasmModule`/`fsBundle` từ `fetchVerifiedAsset`.
- Kích thước APK tăng ước tính ~30 MB (pyodide 13.5 MB, pglite 16 MB, sql.js 0.7 MB) khi nối plugin — cần chủ dự án duyệt.

## Giấy phép (xác minh bằng `pnpm view` + `package.json` đã cài)
| Package | Version | License | Ghi chú |
| --- | --- | --- | --- |
| pyodide | 314.0.8 | MPL-2.0 | Tương thích phân phối kèm Apache-2.0 (file-level copyleft) |
| @electric-sql/pglite | 0.6.3 | Apache-2.0 | OK |
| sql.js | 1.17.0 | MIT | OK |
| @types/sql.js (dev) | 1.16.1 | MIT | chỉ typecheck |
| ws (transitive của pyodide, chỉ Node) | 8.20.0 | MIT | OK |
| @php-wasm/web, @php-wasm/node | 3.1.71 | **GPL-2.0-or-later** | **BLOCKED**: repo là Apache-2.0; nhúng vào APK buộc phân phối tổng thể theo GPLv3. Không cài, không bundle. Runtime `php` trả `RUNTIME_UNAVAILABLE` + hướng dẫn dùng Tầng 2/3. Cần quyết định giấy phép (DECISIONS) trước khi bật. |

## Lệnh + exit (log thô trong thư mục này)
| Bước | Lệnh | Exit | Log |
| --- | --- | --- | --- |
| Red | `pnpm --filter @androidcode/wasm-runtime test` (trước khi có code) | 1 | `red.log`, `red.exit` |
| Install | `pnpm install --frozen-lockfile` | 0 | `pnpm-install.log` |
| Typecheck | `pnpm --filter @androidcode/wasm-runtime typecheck` | 0 | `typecheck.log` |
| Green | `pnpm --filter @androidcode/wasm-runtime exec vitest run --config vitest.config.ts --reporter=verbose` (20/20) | 0 | `green.log`, `green.exit` |
| Regression | `pnpm --filter @androidcode/preview-engine test` | 0 | `preview-engine-regression.log` |
| Build | `pnpm build` (android-shell) | 0 | `web-ui-build.log` |
| Chống stub | grep `todo!/unimplemented!/.skip/.only/#[ignore]/allow(clippy/TODO/FIXME/vi.mock` trên diff | 0 match | `stub-grep.log` |

Kết quả test chính: Python `print(sum(range(10)))` → `45`, value `42`; exception → `ValueError: boom`; vòng `while True: pass` bị cắt sau 1 500 ms (timeout rút ngắn qua tham số per-run, mặc định vẫn 60 000) → `TIMEOUT`, `terminated=1`, worker mới chạy tiếp `alive`; 3×1 MiB print → output đúng 1 048 576 byte + marker, `OUTPUT_LIMIT`; sql.js bảng psql-like + state giữ qua run + lỗi cú pháp; PGlite `sum = 42`; REPL python/sqlite/psql; hash asset khớp file cài, byte bị sửa → từ chối.

Không sửa Rust ⇒ không chạy cargo/clippy/fmt (không cần).

## Tự rà I-1..I-11
- I-1: không có `.so`, rootfs hay code tải/thực thi từ mạng; asset WASM là file cục bộ pin hash. PASS (phần code); `check-play-compliance.ps1` chưa chạy vì chưa nối vào APK.
- I-4: không có secret trong code/log. PASS.
- I-7: mọi asset kiểm SHA-256 + size trước khi emit (build) / trước khi dùng (`fetchVerifiedAsset`). PASS.
- I-2, I-3, I-5, I-6, I-8..I-11: không chạm (không đổi manifest Android, backend, daemon, quyền, Gradle). N/A.

## Việc nối dây còn cần (không làm vì ngoài phạm vi file swarm)
1. **android-shell**: thêm `wasmRuntimeAssetsPlugin()` vào `apps/android-shell/vite.config.ts` và dep `@androidcode/wasm-runtime: workspace:*`; tạo host bằng `new Worker(new URL("@androidcode/wasm-runtime/worker", import.meta.url), { type: "module" })` với `assetBaseUrl` = `<ui-base>/wasm-runtime`. Sau đó chạy `check-play-compliance.ps1` + đo kích thước APK.
2. **Terminal UI** (`packages/ui/src/terminal/TerminalSession.tsx`): thêm loại phiên "WASM REPL": `term.onData(d => repl.input(d))`, `write = s => term.write(s)`, gọi `repl.start()`; `dispose` gọi `host.dispose()`.
3. **Rust `ac-tools` / dispatch (supervisor giữ `tools_dispatch.rs`)**: thêm `ToolDefinition { name: "run_wasm", input_schema: <như RUN_WASM_INPUT_SCHEMA>, concurrency_safe: false, remote_safe: false }` **chỉ khi** có kênh relay; dispatch cần gửi yêu cầu qua RPC daemon → WebView (sự kiện kiểu `wasm.run {runtime, code, timeout_ms}`), UI gọi `runWasmTool(host, input)` và trả JSON `RunWasmToolOutput` về làm tool result; daemon đặt timeout cứng > 60 s (vd. 65 s) phòng WebView không phản hồi. Không đăng ký ToolDefinition lúc này để Agent không thấy tool chưa thực thi được.
4. NEEDS_DEVICE: chạy REPL/`run_wasm` trên emulator-5554 và RF8M718CK6F cả 2 flavor, offline, xác nhận MIME `application/wasm` của `WebViewAssetLoader` (hoặc fallback ArrayBuffer).

## Đề xuất cập nhật sổ sách (supervisor ghi)
- `tasks.yaml` P3-03: `status: IN_PROGRESS` (hoặc PARTIAL), `attempts: 1`, `evidence: [.agent/evidence/P3-03/green.log, typecheck.log, web-ui-build.log, REPORT.md]`, `flags: [NEEDS_DEVICE, LICENSE_DECISION_PHP]`, `commits: [<sha>]`.
- `DECISIONS.md`: ghi quyết định bundle cục bộ + pin SHA-256 cho Tầng 0B; mở quyết định giấy phép php-wasm (GPL) và bundle wheel numpy.
- `LOG.md`/`STATE.md`/`HANDOFF.md`: thêm package `@androidcode/wasm-runtime` và 4 việc nối dây ở trên.
- `COMMANDS.md` mục 3: thêm `pnpm --filter @androidcode/wasm-runtime typecheck|test`.

## File đổi
- `web-ui/pnpm-lock.yaml` (chỉ thêm: pyodide, @electric-sql/pglite, sql.js, @types/sql.js, ws, @types/emscripten)
- `web-ui/packages/wasm-runtime/{package.json,tsconfig.json,vitest.config.ts}`
- `web-ui/packages/wasm-runtime/src/{assets,engines,host,index,limits,protocol,repl,runWasm}.ts`, `src/worker/{core,runtime.worker}.ts`
- `web-ui/packages/wasm-runtime/vite/wasmAssetsPlugin.ts`
- `web-ui/packages/wasm-runtime/test/{p3_03_runtimes,p3_03_tool_repl_assets}.test.ts`, `test/helpers/nodeWorker.ts`, `test/fixtures/node-runtime-worker.ts`
- `.agent/evidence/P3-03/*`
