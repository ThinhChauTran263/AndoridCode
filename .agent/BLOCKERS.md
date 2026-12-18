# Blockers

> Hiện chưa có task nào bị BLOCKED.


## B-03 (G-FULL-FINAL 2026-12-17) - clippy -D warnings workspace van exit 101
- **Hien tuong:** `cargo clippy --workspace --all-targets -- -D warnings` exit 101. Log G-FULL-FINAL chi hien 3 loi `clippy::type_complexity` (ac-agent lib.rs 1, tools_dispatch.rs 2) vi cargo dung o `ac-agent` (lib) truoc khi kiem cac crate/target khac.
- **Baseline:** DISCREPANCIES.md B-03 ghi 445 loi o workspace (MERGE-2, MERGE-3). Chua do lai 445 o G-FULL-FINAL nen chua khang dinh 0 loi moi.
- **Trang thai:** baseline B-03 DA duoc con nguoi duyet (D-021 C11, ghi D-031, BUG-10 ACCEPTED_BASELINE). Chi chan neu co loi clippy/fmt MOI so voi baseline.
- **Can nguoi quyet:** khong con (da duyet baseline). Xem BUG-10.
- **Evidence:** .agent/evidence/G-FULL-FINAL/clippy-workspace.log, clippy-workspace.exit, REPORT.md

## B-C14-1 (C14, P3-01) - ContainerHost chua co caller production va chua co bang chung tren Docker that
- **Hien tuong:** RemoteSshBackend da chay lenh TRONG container khi co RemoteContainer (test thuan xanh), nhung (1) khong co code production nao tao RemoteContainer: HostConfig.container chi nhan auto|none|docker|podman, chua co image ghim digest nen khong the bat container ma van giu I-7; (2) Docker Desktop khong tra loi (`docker info` exit 124 ba lan, khong co vmmem, WSL khong co distro) nen test live live_exec_runs_inside_the_container_not_on_the_ssh_host chi tu bo qua.
- **Da lam:** RemoteContainer, with_container, start_container, container_exec_argv, shutdown; tu choi khi container chua start; red/green + clippy + hoi quy exit 0. Evidence .agent/evidence/C14/p3-01-*.log.
- **Can lam tiep:** them truong image ghim digest vao HostConfig (hoac quyet dinh khac), noi remote_hosts::connect goi with_container + start_container khi container != none, roi chay test live voi gateway scripts/p3-01-docker-gateway.ps1 khi Docker engine chay duoc.
- **Can nguoi quyet:** (a) dinh dang cau hinh image (them truong container_image vao hosts.toml?), (b) khoi dong lai Docker Desktop (toi khong tu y khoi dong lai vi ngoai pham vi).
- **Trang thai:** P3-01 IN_PROGRESS.
