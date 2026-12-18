# Quét secret trong .agent/evidence/** (G-FULL-FINAL-4)

Công cụ: Grep (ripgrep) trên toàn bộ `.agent/evidence`. Kết quả thô lấy từ output của lệnh, không tự đánh giá.

| Mẫu | Số file khớp | Kết luận |
| --- | --- | --- |
| `gh[pousr]_[A-Za-z0-9]{30,}` (GitHub token) | 0 | Sạch |
| `\bsk-[A-Za-z0-9]{32,}` (API key kiểu sk-) | 0 | Sạch |
| `AKIA[0-9A-Z]{16}` (AWS access key) | 5 file `BUG-S3-clippy-baseline/*-clippy.json` | Dương tính giả, xem dưới |
| `BEGIN [A-Z ]*PRIVATE KEY` | 16 file log `cargo fmt` | Dương tính giả, xem dưới |
| Dòng base64 >= 60 ký tự trong log `*fmt*` | 0 | Sạch |
| Dòng base64 >= 70 ký tự toàn evidence | 5 file `*install*.log` và 1 logcat | Chuỗi integrity hash của pnpm và logcat, không phải khóa |

## Phân tích dương tính

- `head-final-clippy.json` dòng 993: đoạn mã nguồn test (`token=INTERNAL_TOKEN_XYZ987`, `aws=...`) nằm trong thông điệp clippy. Đây là fixture giả của test redaction, đầu ra đã được thay bằng `[REDACTED_AWS_KEY]`. Không có khóa thật.
- `FINAL/gfull-cargo-fmt-check.log` dòng 10167: `let s = "xin chào [REDACTED_PRIVATE_KEY]";` là diff rustfmt của test redaction. Chỉ là placeholder, không có thân khóa PEM (không có dòng base64 dài đi kèm).
- 15 file log fmt còn lại cùng một nguồn (cùng diff rustfmt của cùng test). Không có thân khóa PEM trong bất kỳ file nào.

Kết luận: 0 secret thật. Nếu muốn kiểm chặt hơn, chạy gitleaks/trufflehog ngoài phạm vi của lần này.
