# BUG-2 — rà soát bất biến I-1..I-11

Phạm vi thay đổi: `rust/crates/ac-tools/src/connectors.rs` (sàn rủi ro `Write` cho tool `mcp__*` + 1 unit test), `rust/crates/ac-agent/src/tools_dispatch.rs` (chuyển `/permission full` vào evaluator connector).

| # | Kết quả | Ghi chú |
| --- | --- | --- |
| I-1 | PASS | Không đụng Android/manifest; `check-play-compliance` exit 0. |
| I-2 | PASS | Không đổi manifest. |
| I-3 | PASS | Không thêm `.so`; `verify-16kb` 4/4. |
| I-4 | PASS | Không có secret; quét evidence = 0 file. |
| I-5 | PASS | Không thêm truy cập fs/tiến trình; chỉ đổi phân loại rủi ro + chế độ chính sách. |
| I-6 | N/A | Không đụng `WsPath`. |
| I-7 | N/A | Không thêm tải xuống. |
| I-8 | N/A | Không đụng host key. |
| I-9 | PASS | Không đổi trait `ExecutionBackend`; chữ ký `classify_connector_tool_risk`/`evaluate_connector_policy` giữ nguyên. |
| I-10 | N/A | Không đụng router. |
| I-11 | PASS | Không đổi applicationId/flavor/targetSdk/khóa ký. |

An toàn: chỉ NÂNG mức rủi ro (Read → Write) cho `mcp__*`; tên có từ khóa External/Money vẫn được xếp trước nhánh mới (kiểm bằng `mcp__slack__send_message` → External). Ở chế độ `full`, External/Money và taint guard vẫn bắt hỏi trong evaluator (test `taint_rule_forces_approval_for_external_and_money_even_in_full_access` vẫn PASS). Chế độ `plan` → Deny. `permission_read_only` không bị `full` ghi đè. Không sửa test cũ, không thêm `#[ignore]`/`allow`.
