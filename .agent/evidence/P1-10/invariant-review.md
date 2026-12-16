# Invariant Review — P1-10 (Preview Shim + Sourcemap Mapping + Dedup + Agent Caps)

- **I-1..I-3:** Pure TypeScript inside `@androidcode/preview-engine`; zero Play-prohibited code, manifests, or native `.so` changes.
- **I-4 (No secrets):** `redactPreviewSecrets` scrubs PEM private keys, `sk-*`, `ghp_*`, `AKIA*`, and `Bearer *` tokens from both `message` and remapped `stack` traces before reaching Agent context; verified in `p1_10_shim_sourcemap_feedback.test.ts` and `check-anti-fake.ps1` (0 violations).
- **I-5..I-11:** All preserved; strict `tsc --noEmit` & Vitest `8/8` PASS.
