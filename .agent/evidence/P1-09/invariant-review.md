# Invariant Review — P1-09 (Vue 3 SFC + CSS Modules + Tailwind v3/v4)

- **I-1 (Play flavor isolation):** `@vue/compiler-sfc`, CSS Modules scoping, Tailwind v4 `@tailwindcss/browser` (bundled in APK assets), and static Tailwind v3 runtime compiler execute purely in JS/WebView — 100% Play-compliant.
- **I-2..I-3:** No manifest or native ELF changes.
- **I-4 (No secrets):** Zero secrets; `check-anti-fake.ps1` PASS (0 violations).
- **I-5..I-11:** All compilation reads strictly from `VirtualFS` snapshots; no direct disk I/O; zero breaking changes.
