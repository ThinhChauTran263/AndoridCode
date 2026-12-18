# Invariant Review — P1-11 (Preview Security Hardening: CSP/Nonce, Cookie Token, ws_bridge Origin Check, WebView Sandbox, network_security_config)

- **I-1 (Play flavor isolation):** Pure security hardening across both flavors; zero Play-prohibited items.
- **I-2 (Termux manifest isolation):** No manifest touched.
- **I-3 (16 KB ELF alignment):** Pure Rust + Kotlin changes; full 16KB NDK + Play APK verification runs in `P1-13` G-FULL checkpoint.
- **I-4 (No secrets):** Token comparisons use constant-time equality (`constant_time_eq`); preview token never leaked to logs/context; `check-anti-fake.ps1` PASS (0 violations).
- **I-5..I-11:**
  - `PreviewHost` binds an ephemeral loopback port separate from `ws_bridge`, emits per-load rotating CSP `nonce`, `HttpOnly; SameSite=Strict` cookie, and `network_blocked` shrinks `connect-src` to `'self' ws://127.0.0.1:<port>`.
  - `ws_bridge` checks `Origin` before auth (blocking `null`, any `http://127.0.0.1:<port>` / `http://[::1]:<port>` preview origin, and explicitly registered origins with 403 Forbidden even if a valid token is supplied) and accepts both `Authorization: Bearer` and `?token=`.
  - `PreviewSecurityPolicy` in Kotlin enforces disabled file/content/universal access + no `addJavascriptInterface`, locks Tier 0 preview navigation to same-origin (prompting before opening external `https://` links in system browser and hard-blocking cross-port loopback/`file://`/`javascript:`), and verifies `network_security_config.xml` restricts cleartext strictly to `127.0.0.1`/`localhost`.
