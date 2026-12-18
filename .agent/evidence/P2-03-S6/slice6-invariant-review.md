# P2-03 lát 6 + 6b — tự rà bất biến

| # | Kết quả | Căn cứ |
|---|---|---|
| I-1, I-2, I-3 | Không đổi | Không chạm `android/`, manifest, `.so`. |
| I-4 | PASS | Khóa test chỉ đọc qua env, không in ra. Quét secret ở `secret-scan.log`. |
| I-5 | PASS | `apply_patch`/`multi_edit`/`cd` remote dùng `WorkspaceFs` (`slice6-grep-audit.log`, 0 lời gọi fs/tiến trình cục bộ). Test live xác nhận placeholder cục bộ không bị đọc/ghi. |
| I-6 | PASS | Mọi đường dẫn qua `resolve_ws_path_from_cwd` → `WsPath::parse`. Cổng phê duyệt chặn `../` trước thân tool (D-013 mục 4). |
| I-7 | N/A | Không tải gì từ mạng. |
| I-8 | PASS | Test dùng `HostKeyPolicy::Strict`. |
| I-9 | PASS | Đường cục bộ giữ nguyên, hàm remote là bổ sung. Trait backend không đổi. |
| I-10, I-11 | PASS | Không chạm router/flavor/applicationId. |

Luật 2.3: không thêm `#[ignore]` hay `allow(clippy)`. Luật 2.4: diff không có `todo!`/`unimplemented!`. Luật 2.2: TEST_CHANGED P1-05 có lý do trong D-013. `lsp` và worktree vẫn `remote_safe=false`, không gán `true` cho đẹp.
