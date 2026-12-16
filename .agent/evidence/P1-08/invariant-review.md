# Invariant Review — P1-08 (@androidcode/preview-engine + esbuild-wasm + 6 plugins + importmap)

- **I-1 (Play flavor isolation):** `esbuild.wasm` and `tailwindcss-browser.js` are bundled statically into APK assets via `previewAssetsPlugin` (`web-ui/dist/preview-engine/`) — zero network executable downloads, zero native ELF binaries, 100% Play-compliant.
- **I-2 (Termux manifest isolation):** No manifest touched.
- **I-3 (16 KB ELF alignment):** TypeScript/WASM assets only; no native `.so` modified.
- **I-4 (No secrets):** `env-plugin.ts` (`buildSafePreviewEnv`) explicitly strips secret-like `VITE_*` keys (`SECRET|TOKEN|PASSWORD|PRIVATE|CREDENTIAL|API_KEY|AUTH_KEY`), verified in `p1_08_preview_engine.test.ts`; `check-anti-fake.ps1` PASS (0 violations).
- **I-5 (WorkspaceFs):** `VirtualFS` operates solely on snapshots fed from `WorkspaceFs` (never direct disk I/O in engine).
- **I-6 (WsPath):** `normalizeVfsPath` normalizes relative/parent segments cleanly inside VirtualFS.
- **I-7 (Download integrity):** All importmap URLs point to same-origin `/npm/...` on `PreviewHost` (`EsmMirror` SHA-256 verified cache); multi-CDN fallback (`esm.sh` -> `cdn.jsdelivr.net` -> `unpkg.com`) routes strictly through allowlisted hosts.
- **I-8..I-11:** All preserved.
