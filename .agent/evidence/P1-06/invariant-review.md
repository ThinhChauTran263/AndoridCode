# Invariant Review — P1-06 (ProcessSupervisor + EventBus Schema v1)

- **I-1 (Play flavor isolation):** Pure Rust observability/supervision in `ac-daemon`; zero prohibited Play binaries/permissions/network code downloads.
- **I-2 (Termux manifest isolation):** No manifest touched.
- **I-3 (16 KB ELF alignment):** Pure Rust additions to `ac-daemon`; will be rebuilt & verified in G-FULL checkpoint.
- **I-4 (No secrets):** `EventBus` redacts secrets via `ac_sandbox::redact_secrets` on `message`, `stack` (15-line cap), `hint`, and `terminal_tail` (4 KB tail cap). Verified by `event_bus_schema_v1_dedups_within_2s_and_caps_agent_context_with_secret_redaction` and `check-anti-fake.ps1` (0 violations).
- **I-5 (WorkspaceFs):** `ServicesConfig::load_from_fs` reads `.androidcode/services.toml` strictly via `WorkspaceFs` + `WsPath::parse` (never raw workspace `std::fs`). Linux `/proc` reads inspect OS process metadata only.
- **I-6..I-11:** All preserved; `cargo clippy -p ac-daemon --lib --no-deps -- -D warnings` and `cargo check --workspace` PASS across all 18 crates.
