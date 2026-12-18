# Self-Review Invariant Checklist — P1-03

- [x] I-1..I-4: Zero Play flavor leaks, zero secrets, 0 anti-fake violations.
- [x] I-5: `ProjectDetector::detect` reads exclusively via `&dyn WorkspaceFs` (zero direct `std::fs`).
- [x] I-6: All paths validated via `WsPath`.
- [x] I-9/I-10: No legacy callers broken; `preferred_tiers` never emits `BackendKind::LocalKiri`.
- [x] DoD: All 13 `ProjectKind` fixtures + monorepo `apps/web` / `apps/api` / `services/worker` + `.androidcode/detect.json` SHA-256 invalidation verified.
