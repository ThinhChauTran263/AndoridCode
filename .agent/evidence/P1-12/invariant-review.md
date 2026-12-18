# Invariant Review — P1-12 (UI Run Live Preview + Next/Nuxt Suggestion + Agent Tools preview/get_preview_errors/runtime_status)

- **I-1 (Play flavor isolation):** UI launcher, Next/Nuxt suggestion card, RPC bridge (`runtime.*`), and Agent tools (`preview`, `get_preview_errors`, `runtime_status`) contain zero Play-prohibited binaries/permissions/network code downloads.
- **I-2..I-3:** No manifest or native ELF changes.
- **I-4 (No secrets):** `get_preview_errors` redacts secrets via `ac_sandbox::redact_secrets`; verified in `p1_12_runtime_tools_tests.rs` and `check-anti-fake.ps1` (0 violations).
- **I-5 (WorkspaceFs):** `exec_preview`, `exec_runtime_status`, and `runtime.snapshotWorkspace` read workspace files strictly through `WorkspaceFs` (`ProjectDetector::detect`, `RuntimeConfig::load`, `WorkspaceFs::list/read`). All 3 new tools declare `remote_safe: true`.
- **I-6..I-11:** All preserved; `cargo check --workspace` (18 crates), Rust tests, Vitest, and Vite `pnpm build` PASS.
