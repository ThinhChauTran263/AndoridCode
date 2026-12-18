# Invariant Review — P1-07 (PreviewHost + EsmMirror + LockResolver)

- **I-1 (Play flavor isolation):** `PreviewHost` & `EsmMirror` serve JS/CSS/HTML ESM modules inside WebView only — zero ELF binaries, zero Termux permissions, 100% Play-compliant.
- **I-2 (Termux manifest isolation):** No manifest touched.
- **I-3 (16 KB ELF alignment):** Pure Rust additions in `ac-daemon`; will be verified in G-FULL checkpoint.
- **I-4 (No secrets):** Preview session token is generated randomly at runtime (256-bit SHA-256 hash of UUIDv4+v7+timestamp), never logged or committed; `EventBus` redacts any secret in preview events; `check-anti-fake.ps1` PASS (0 violations).
- **I-5 (WorkspaceFs):** `PreviewLock::load_from_fs` and `save_to_fs` access `.androidcode/preview-lock.json` strictly via `WorkspaceFs` + `WsPath::parse`. `EsmMirror` cache lives strictly in app-internal `files/cache/npm-esm/` (group (b)).
- **I-6 (WsPath):** All workspace lock paths validated via `WsPath::parse`; `parse_npm_spec` rejects `..` and `\`.
- **I-7 (Download integrity):** `EsmMirror` stores SHA-256 on first download and re-hashes every blob before serving; tampered blob triggers deletion and upstream redownload (verified in `preview_host_esm_mirror_cache_integrity_offline_allowlist_lru_and_ws_events`). Strict 3-CDN host allowlist (`esm.sh`, `cdn.jsdelivr.net`, `unpkg.com`).
- **I-8..I-11:** All preserved; `cargo clippy -p ac-daemon --lib --no-deps -- -D warnings` and `cargo check --workspace` PASS across all 18 crates.
