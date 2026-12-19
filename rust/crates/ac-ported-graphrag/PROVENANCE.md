# Provenance — `ac-ported-graphrag`

- **Upstream Source**: `9router` (MIT License — `Copyright (c) 2024-2026 decolua and contributors`) as integrated in Relucis/GraphRAG.
- **License**: MIT License (compatible with Apache-2.0 workspace; notice recorded in `THIRD-PARTY-NOTICES`).
- **Porting Policy**: Pure-Rust port for AndroidCode's `:core` Rust daemon (zero Node.js / Electron / Chromium runtime dependencies; 16 KB ELF aligned Android NDK compatible using `ring`, `aes-gcm`, `rsa`, `md5`, `reqwest`).
- **Differential-Gated Modules (`rust-anything gate` PASS — 1,613/1,613 exact cases, 0 mismatches, 97% line coverage)**:
  - `src/gated/quota_parsers.rs` ← `9router/src/app/(dashboard)/dashboard/usage/components/ProviderLimits/quotaParsers.js` & `utils.js` + `src/app/api/oauth/[provider]/[action]/route.js` (`parseProviderQuotasJson`, `orderQuotaRowsJson`, `calculatePercentage`, `getStatusColor`, `formatResetCountdownMs`, `isValidAwsRegion`, `isLoopbackRedirectUri`).
- **Ported Runtime Modules**:
  - `src/catalog.rs` + `data/catalog.json` ← 32 OAuth & subscription providers from `open-sse/providers/registry/*.js`.
  - `src/crypto_auth.rs` ← PKCE S256, RFC 9449 DPoP ES256 (`dpop.js`), X25519+AES-256-GCM (`xiaomi-mimo.js`), RSA-2048 OAEP/PKCS1v15 (`zedAuth.js`), JWT claims decoding (`providerHelpers.js`).
  - `src/oauth_flow.rs` ← 32-provider OAuth/Device-Code/Callback/Import flows (`src/lib/oauth/providers/*.js`).
  - `src/token_refresh.rs` ← Deduplicated per-provider token refresh & GitHub Copilot short-lived token exchange (`open-sse/services/tokenRefresh/*.js`).
  - `src/quota_fetch.rs` ← Live quota & usage fetchers (`open-sse/services/usage/*.js`, `minimaxCodeUsage.js`).
