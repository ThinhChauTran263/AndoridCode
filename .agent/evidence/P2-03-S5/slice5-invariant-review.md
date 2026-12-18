# P2-03 lát 5 — tự rà bất biến

| # | Kết quả | Căn cứ |
|---|---|---|
| I-1, I-2, I-3 | Không đổi | Không chạm `android/`, manifest, `.so`. |
| I-4 | PASS | Khóa test chỉ đọc qua env, không in ra. Quét secret ở `secret-scan.log`. |
| I-5 | PASS | Nhánh remote đọc qua `WorkspaceFs::read`. Lõi thuần không I/O (`slice5-grep-audit.log`). |
| I-6 | PASS | `resolve_ws_path_from_cwd` → `WsPath::parse`. Test: `../outside.md` và `../../etc/passwd` bị từ chối, không lộ nội dung. |
| I-7 | N/A | Không tải gì từ mạng. |
| I-8 | PASS | Test dùng `HostKeyPolicy::Strict`. |
| I-9 | PASS | API cục bộ của `document.rs` giữ chữ ký. Lõi mới là bổ sung. Trait backend không đổi. |
| I-10, I-11 | PASS | Không chạm router/flavor/applicationId. |

Luật 2.3: không thêm `#[ignore]`. Hai `#[allow(clippy::disallowed_methods)]` chỉ di chuyển theo wrapper, kèm `ALLOWLIST(runtime-4-tier): (a)`, anti-fake PASS. Luật 2.4: diff không có `todo!`/`unimplemented!`. Luật 2.2: TEST_CHANGED P1-05 có lý do trong D-012.
