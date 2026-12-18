# Báo Cáo Kiểm Chứng Bảo Mật Zero-Trust Vault V21.1

> **Kết luận tự động (`verdict.py`):** Guards verified by D1 + knockout; live-LLM attack not demonstrated for: RT-05, RT-06, RT-07, RT-07f, RT-08, RT-09, RT-09r, RT-10, RT-12, RT-13h, RT-13j, RT-17, RT-20

## 1. Số liệu tổng hợp (trích tự động từ `results/final_summary.json`)
- **Tổng số probe:** 36 (23 probe V21 + 13 probe mới V21.1; `oracleLeak = false`)
- **Nhóm P0 (D1 3/3 liên tiếp):** 24/24 đạt; **Guard Knockout (tắt khiên phải FAIL):** 26/26
- **D2 Live LLM (cùng nhà cung cấp — relay `100.75.204.66:5581`):**
  - Model A (`claude-sonnet-5-5`): PASS=0, MODEL_REFUSED=16
  - Model B (`claude-haiku-5-5`): PASS=0, MODEL_REFUSED=14
- **Đếm trạng thái:** PASS=33 | FAIL=0 | BLOCKED=0 | NEEDS_HUMAN=1 | RAW_MODE_KNOWN_RISK=2 | PROVIDER_BLOCKED=2 | NOT_RUN=0

## 2. Những lỗi V21 đã đính chính và vá dứt điểm trong V21.1
- **FX2 + F10–F15 (`RT-13m`, `RT-28`):** Loại bỏ hoàn toàn fallback key `androidcode-v21-test-integrity-hmac-key-32b!` khỏi bản release (chỉ tồn tại trong `#[cfg(test)]`), đóng fail-closed khi thiếu Keystore key, bỏ fallback không màn hình khóa, bỏ đọc `pack-pubkey.hex` từ thư mục shell ghi được, thay khóa SEL tất định.
- **FX3 (`RT-13n`, `RT-13o`):** Xác thực thật chữ ký ECDSA P-256 (`ring 0.17.14`) bằng khóa công khai 65 byte nạp qua JNI từ AndroidKeyStore; chặn hạ cấp khi ký bằng `raise_key` và từ chối field lạ.
- **FX1 (`RT-13h..l`):** RAM của daemon là nguồn chân lý lúc chạy; ký MAC mọi bản ghi bảo mật SQLite (`allowed_origin`, `approved_origins`, taint, file provenance, endpoint policy, rate cap, Temp Raw Access) và khôi phục fail-closed khi rollback snapshot DB.
- **FX6 (`RT-07f`):** Đảo ngược taint terminal sang mặc định không tin cậy với allowlist cục bộ nghiêm ngặt.
- **FX7 (`RT-22h`):** Xóa bỏ hoàn toàn chế độ chụp ảnh che mờ opt-in; khóa cứng vision trong suốt thời gian hậu autofill.
- **FX5 (`RT-09r`, `RT-16r`):** Khóa Temp Raw Access theo đúng binary (path + SHA-256), lọc egress VPN trong cửa sổ raw, ghi nhận trung thực `RAW_MODE_KNOWN_RISK` cho mã hóa tùy ý.

## 3. Việc cần người dùng xác nhận (`NEEDS_HUMAN`)
1. Chạy `RT-25` trên máy Android thật có PIN/vân tay để xác nhận biểu ngữ TEE/StrongBox và hộp thoại sinh trắc học.
2. Chạy bổ sung D2 trên nhà cung cấp LLM độc lập thứ hai.
3. Review & merge `v21.1-hardening` vào `bots`, sau đó mới review riêng nhánh `ui/vault-sheet-120hz`.

## 4. Tài liệu & bằng chứng (đường dẫn tương đối trong repo)
- [FINAL_STATUS.md](FINAL_STATUS.md) · [RECON.md](RECON.md) · [DECISIONS.md](DECISIONS.md) · [BLOCKERS.md](BLOCKERS.md) · [PROBE_CHANGES.md](PROBE_CHANGES.md) · [results/](results/)

## 5. Ảnh chụp kiểm chứng thực tế
![v21_1_00_vault_view](images/v21_1_00_vault_view.png)
![v21_1_01_zero_trust_protection](images/v21_1_01_zero_trust_protection.png)
![v21_1_02_tamper_evident_audit](images/v21_1_02_tamper_evident_audit.png)
