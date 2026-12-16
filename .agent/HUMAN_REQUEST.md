# Human Requests — Pending Gates (HG-0, HG-1)

> Theo mục 5 của quy trình Automation Loop: agent đã chuẩn bị đầy đủ script/hướng dẫn cho **HG-1** (`P0-04`, `P0-05`, `P0-06` -> trạng thái `NEEDS_DEVICE`), ghi sẵn yêu cầu **HG-0** cho Đợt 4, và **tiếp tục thực thi các task độc lập của Đợt 1 (`P1-01` → `P1-13`) không chờ HG-2**.

## 1. Cổng HG-1 — Spike trên Thiết bị Thật (`P0-04`, `P0-05`, `P0-06`)
- **Cần gì:** Kết nối thiết bị thật qua `adb` (hoặc chạy 3 script trong `docs/spike/README-HG1.md` và gửi lại log):
  1. Máy Android 17 thật / máy 16KB page size (`P0-04`: `scripts/spike/proot-smoke.ps1`).
  2. Máy Pixel Android 16/17 có Linux Terminal AVF (`P0-05`: `scripts/spike/avf-poc.ps1` + kiểm thử `docker run --rm hello-world`).
  3. Máy thật 4 GB RAM Android 12–14 (`P0-06`: `scripts/spike/bench-process.ps1`).
- **Vì sao:** Hiện tại chỉ có duy nhất `emulator-5554` (Android 15 x86_64, 4KB page size, không có AVF Terminal) đang kết nối. Theo Luật 2.5, không được đánh dấu `DONE` khi thiếu kiểm chứng máy thật.
- **Tác động:** Sau khi có log HG-1, agent lập `docs/spike/REPORT-dot0.md` (`P0-08`) để bạn chốt **HG-2 (Go/No-go T2A/T2B/Docker)** trước khi mở Đợt 2.

## 2. Cổng HG-0 — Chốt `applicationId` bản `sideload` & Developer Verification (trước Đợt 4 `P4-01`/`P4-02`)
- **Cần gì:**
  1. Xác nhận đổi `applicationId` của flavor `sideload` từ `dev.androidcode.app` sang `dev.androidcode.app.sideload` (hoặc giữ nguyên) để cố định `$PREFIX` cho pack Tầng 1.
  2. Xác nhận tiến độ đăng ký **Android Developer Verification** + khóa ký Release `sideload`.
- **Đề xuất của agent:** Chốt `dev.androidcode.app.sideload` (để 2 bản `play` và `sideload` cài song song không xung đột chữ ký Play App Signing), theo đúng Kế hoạch mục 2.2 & 3.3. Hiện tại agent **giữ nguyên `applicationId`** theo bất biến **I-11**.
