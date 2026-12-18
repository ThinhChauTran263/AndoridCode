# P2-03 lát 4 — tự rà bất biến

| # | Kết quả | Căn cứ |
|---|---|---|
| I-1 | Không đổi | Không chạm `android/`, manifest, `.so`. |
| I-2 | Không đổi | Không chạm `src/sideload/AndroidManifest.xml`. |
| I-3 | Không đổi ở lát này | Không có `.so` mới. NDK 16KB chạy ở G-FULL. |
| I-4 | PASS | Khóa test chỉ đọc qua env `ANDROIDCODE_TEST_SSH_KEY`, không in ra. Quét secret ở G-FULL. |
| I-5 | PASS | Đọc/ghi cây workspace remote đi qua `WorkspaceFs` (`slice4-fs-fn-audit.log`). `std::fs` còn lại chỉ đọc blob kho nội bộ (nhóm b, có ALLOWLIST). |
| I-6 | PASS | `restore_file_fs` dùng `WsPath`. Test `live_remote_restore_file_rejects_escape` cho kết quả `InvalidInput`, host không có file ngoài gốc. |
| I-7 | N/A | Không tải gì từ mạng. |
| I-8 | PASS | Test dùng `HostKeyPolicy` sẵn có, không thêm đường bỏ qua `HostKeyMismatch`. |
| I-9 | PASS | API cục bộ của `CheckpointStore` giữ nguyên. Hàm `*_fs` là bổ sung. Trait `ExecutionBackend` không đổi. |
| I-10 | PASS | Không chạm router/`LocalKiri`. |
| I-11 | PASS | Không đổi applicationId/flavor/targetSdk/khóa ký. |

Luật 2.3: không thêm `#[ignore]`. `#[allow(clippy::disallowed_methods)]` mới đều kèm `ALLOWLIST(runtime-4-tier)`, anti-fake PASS. Luật 2.4: diff không có `todo!`/`unimplemented!` (`slice4-grep-audit.log`).
