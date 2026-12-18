# Blockers

> Hiện chưa có task nào bị BLOCKED.


## B-03 (G-FULL-FINAL 2026-12-17) - clippy -D warnings workspace van exit 101
- **Hien tuong:** `cargo clippy --workspace --all-targets -- -D warnings` exit 101. Log G-FULL-FINAL chi hien 3 loi `clippy::type_complexity` (ac-agent lib.rs 1, tools_dispatch.rs 2) vi cargo dung o `ac-agent` (lib) truoc khi kiem cac crate/target khac.
- **Baseline:** DISCREPANCIES.md B-03 ghi 445 loi o workspace (MERGE-2, MERGE-3). Chua do lai 445 o G-FULL-FINAL nen chua khang dinh 0 loi moi.
- **Trang thai:** baseline B-03 DA duoc con nguoi duyet (D-021 C11, ghi D-031, BUG-10 ACCEPTED_BASELINE). Chi chan neu co loi clippy/fmt MOI so voi baseline.
- **Can nguoi quyet:** khong con (da duyet baseline). Xem BUG-10.
- **Evidence:** .agent/evidence/G-FULL-FINAL/clippy-workspace.log, clippy-workspace.exit, REPORT.md

## B-C14-1 (C14, P3-01) - [RESOLVED 2026-12-18, D-037] ContainerHost da noi vao hosts.connect va PASS tren Docker Engine 29.10.1
- **Giai quyet (D-037):** Them truong `container_image` ghim digest `@sha256:<64hex>` (I-7) vao `HostConfig` / `hosts.toml` va `HostsTab.tsx`; noi `remote_hosts::connect` -> `with_container` + `start_container` + `shutdown` khi disconnect; khoi dong Docker Desktop va chay live test `c14_p3_01_container_spawn_tests` (5/5), `p3_01_docker_engine_tests` (6/6), `p3_01_daemon_container_wiring_tests` (2/2) PASS exit 0, don sach container `ac-*`.
- **Evidence:** `.agent/evidence/P3-01/c14-live-backend.log`, `.agent/evidence/P3-01/c14-live-daemon.log`, `.agent/evidence/P3-01/c14-docker-ps-before.log`, `.agent/evidence/P3-01/c14-docker-ps-after.log`.
- **Trang thai:** RESOLVED — `P3-01` DONE.
