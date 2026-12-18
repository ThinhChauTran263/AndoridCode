# Invariant Review — P1-04 (Router Policy + runtime.toml + compat.json)

- **I-1 (Play flavor isolation):** `BackendRouter::route()` filters out every candidate whose `Capabilities` lacks `PLAY_ALLOWED` when `flavor == DistributionFlavor::Play`, including explicit overrides (`NotAllowedInFlavor`). Verified by unit tests + `check-play-compliance.ps1` (exit 0).
- **I-2 (Termux manifest isolation):** No manifest touched; `check-play-compliance.ps1` PASS.
- **I-3 (16 KB ELF alignment):** Rebuilt `libandroidcode.so` and `libandroidcode_pty_helper.so` (`arm64-v8a` + `x86_64`) with `-Wl,-z,max-page-size=16384 -Wl,-z,common-page-size=16384`; `verify-16kb.ps1` PASS 4/4.
- **I-4 (No secrets):** `RuntimeConfig::build_limit_env()` explicitly scrubs secret-like env keys (`*SECRET*`, `*TOKEN*`, `*KEY*`, `*PASSWORD*`, `*CREDENTIAL*`, `*AUTH*`) from `.androidcode/runtime.toml` `[runtime.env]`; `check-anti-fake.ps1` PASS 0 violations.
- **I-5 (WorkspaceFs):** `RuntimeConfig::load()` and `CompatStore::load()/save()` read/write `.androidcode/runtime.toml` and `.androidcode/compat.json` strictly through `WorkspaceFs`.
- **I-6 (WsPath jail):** All config paths go through `WsPath::new(...)`.
- **I-7 (Download integrity):** No network download added.
- **I-8 (HostKeyMismatch):** Unchanged.
- **I-9 (Backward compatibility):** All 5 legacy `ExecutionBackend` methods and legacy `BackendRouter` APIs untouched; `cargo check --workspace` PASS across all 18 crates.
- **I-10 (LocalKiri forbidden):** `BackendRouter::route()` explicitly rejects `BackendKind::LocalKiri` even on explicit `backend = "local-kiri"` override and skips it in candidate loops. Verified by unit tests.
- **I-11 (No ID/flavor/SDK/key change):** Unchanged.
