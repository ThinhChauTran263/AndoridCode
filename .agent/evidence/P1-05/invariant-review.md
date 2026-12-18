# Invariant Review — P1-05 (ac-tools remote_safe + UnsupportedOnRemoteWorkspace + clippy::disallowed_methods)

- **I-1 (Play flavor isolation):** No Play-prohibited binary/permission/code added.
- **I-2 (Termux manifest isolation):** No manifest touched.
- **I-3 (16 KB ELF alignment):** Pure Rust crates (`ac-tools`, `ac-agent`); no new native `.so`; G-FULL will rebuild & verify 16KB at Đợt 1 checkpoint (and after Android/JNI changes).
- **I-4 (No secrets):** Zero secrets added; `check-anti-fake.ps1` PASS (0 violations across 39 files).
- **I-5 (WorkspaceFs / spawn() guard):**
  - Every `ToolDefinition` in `ac-tools` (`builtin_tool_definitions` + `connector_tool_definitions_for_enabled`) declares `remote_safe: bool`.
  - When active `ExecutionBackend::capabilities()` lacks `Capabilities::LOCAL_FS`, `ToolDispatcher::available_tool_schemas()` & `exec_tool_search()` hide all `remote_safe == false` tools, and direct/batch invocations return `BackendErrorCode::UnsupportedOnRemoteWorkspace` naming the tool.
  - `rust/crates/ac-tools/clippy.toml` enables `clippy::disallowed_methods` for `std::fs::*`, `tokio::fs::*`, `std::process::Command::new`, `tokio::process::Command::new`, and `ignore::WalkBuilder::new`. Negative test (`neg-clippy-disallowed.log`) proves an unannotated `std::fs::read` fails with `clippy::disallowed_methods` (exit 101). Group (b) internal storage and tracked Group (a) sites pending `P2-03` carry explicit `ALLOWLIST(runtime-4-tier)` annotations documented in `DECISIONS.md` `D-003`.
- **I-6..I-11:** All preserved; `cargo check --workspace` PASS across all 18 crates.
