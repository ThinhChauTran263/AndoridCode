# P2-03 — ghi chú đóng task (G-FULL FINAL, HEAD f4d4efb5)

## Kết quả thô (từ exit code và log trong thư mục này)
- fmt-regressions=0, check-anti-fake=0, check-play-compliance=0, stub-grep=0, ndk-jni=0, ndk-pty=0, verify-16kb=0, pnpm-install=0, webui-test=0, webui-build=0, gradle=0, gradle-sideload-release=0, sideload-release-entries=0, sideload-release-proot-count=0, secret-scan: token_grep_exit=1 và pem_body_grep_exit=1 (0 khớp, xem gfull-secret-scan.log).
- cargo-clippy-workspace-keepgoing=101: 445 lỗi / 59 loại, bằng baseline BUG-3 (new_distinct=0) -> xem clippy-set-diff.txt. Không phải lỗi mới.
- cargo-fmt-check=1: lệch rustfmt có sẵn (1618 dòng Diff); tiêu chí chặn là check-fmt-regressions = 0 lệch mới (B-01/B-02).
- cargo-test-workspace lần 1 = 101: 703 pass, 1 fail (p2_05 hosts_rpc_full_flow_against_real_sshd, UNREACHABLE: SSH handshake Disconnected).
- Chạy lại sau khi tắt PerSourcePenalties trên container sshd TEST: rerun2 exit 0, 704 pass, 0 fail, 1 ignored (test live-proxy có sẵn).

## Nguyên nhân gốc của lỗi test SSH (S2, môi trường test, không phải mã sản phẩm)
- Triệu chứng: p2_05 pass lần đầu rồi fail 4/5 lần liên tiếp (Disconnected / failed to retrieve SSH host key); rerun workspace 14 test live fail. Probe ssh thường vẫn vào được, nên sshd không sập.
- Cấu hình OpenSSH 10 của container có persourcepenalties bật (noauth:1, crash:90, max:600...) và maxstartups 10:30:100. Test host-key probe ngắt kết nối trước khi xác thực nên cộng điểm phạt cho 127.0.0.1.
- Sau khi thêm PerSourcePenalties no + MaxStartups 100:30:200 (chỉ container test): 6/6 lần p2_05 pass, rồi cả workspace 704/0.
- Mức chắc chắn: log sshd (LogLevel INFO) KHÔNG ghi dòng phạt nào và lần chạy ngay trước khi đổi cấu hình cũng pass (penalty đã hết hạn), nên đây là nguyên nhân được suy ra từ hành vi lặp lại + hiệu quả của cách sửa, chưa quan sát trực tiếp trong log.
- Phát hiện kèm theo: số tiến trình sshd-session trong container tăng 28 -> 31 sau một lần chạy workspace (phiên acdev@notty sống hàng giờ). Có thể có test chưa đóng phiên SSH. Chưa điều tra; ghi DISCREPANCIES (S3).

## Rà bất biến I-1..I-11 cho lát 7
- I-5: các hàm remote mới chỉ đi qua WorkspaceFs; grep-no-local-io.txt không có khớp std::fs/tokio::fs/WalkBuilder/Command::new.
- I-6: tên worktree đi qua WsPath::parse; đường dẫn exit được ánh xạ về WsPath.
- I-1, I-2, I-3, I-7, I-8, I-10, I-11: không chạm; play-compliance, verify-16kb, sideload-release-proot-count=0 đều exit 0.
- I-4: quét secret 0 khớp. I-9: không đổi trait ExecutionBackend.

## Ghi chú quét secret (dương tính giả)
- Quét thô mẫu header `BEGIN ... PRIVATE KEY` khớp 10 file log `cargo fmt --check` (BUG-2 x2, BUG-3, BUG-4, FINAL, MERGE-1, P2-03 x2, P2-03-S2, P2-03-S3). Dòng khớp là chuỗi literal trong mã test do rustfmt in lại (`let s = "xin chào ..."`), không kèm thân khóa base64.
- Kiểm tra thân khóa sau header: 0 dòng base64 dài. Các mẫu sk-, ghp_, AKIA: 0 file. Cổng chính thức (grep có kiểm thân khóa) exit 1 = 0 khớp. Kết luận: không có secret trong evidence (I-4).
