# Blockers

> Hiện chưa có task nào bị BLOCKED.


## B-03 (G-FULL-FINAL 2026-12-17) - clippy -D warnings workspace van exit 101
- **Hien tuong:** `cargo clippy --workspace --all-targets -- -D warnings` exit 101. Log G-FULL-FINAL chi hien 3 loi `clippy::type_complexity` (ac-agent lib.rs 1, tools_dispatch.rs 2) vi cargo dung o `ac-agent` (lib) truoc khi kiem cac crate/target khac.
- **Baseline:** DISCREPANCIES.md B-03 ghi 445 loi o workspace (MERGE-2, MERGE-3). Chua do lai 445 o G-FULL-FINAL nen chua khang dinh 0 loi moi.
- **Trang thai:** baseline B-03 DA duoc con nguoi duyet (D-021 C11, ghi D-031, BUG-10 ACCEPTED_BASELINE). Chi chan neu co loi clippy/fmt MOI so voi baseline.
- **Can nguoi quyet:** khong con (da duyet baseline). Xem BUG-10.
- **Evidence:** .agent/evidence/G-FULL-FINAL/clippy-workspace.log, clippy-workspace.exit, REPORT.md
