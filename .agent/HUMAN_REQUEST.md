# Human Requests — Pending Gates (HG-0, HG-1, HG-2)

> **Trạng thái dừng hợp lệ:** Toàn bộ các task Đợt 0 không cần máy thật (`P0-01`, `P0-02`, `P0-03`, `P0-07`) và toàn bộ phần triển khai Đợt 1 (`P1-01` → `P1-12`) đã `DONE` với bằng chứng đầy đủ; `P1-13` đã PASS 100% G-FULL + kiểm chứng thực tế trên `emulator-5554` (cả 2 flavor `sideload`/`play`, `REAL_CRASH_LINES = 0`, cold paint `1394 ms`, warm offline paint `180 ms`, `window.__AC_REACT_COUNT === 1`, 11/11 offline cache hit, 0 lỗi CSP) và được đặt trạng thái **`NEEDS_DEVICE`** chờ đo trên 1 máy thật tầm trung theo Luật 2.5.
>
> Theo Mục 5 (Cổng con người), agent **dừng tại đây** và không tự mở Đợt 2 (`P2-01`..`P2-10`), `P3-03` (phụ thuộc `P1-13` DONE), hay Đợt 4 (`HG-0`).

---

## 1. Cổng HG-1 — Chạy Script trên Thiết bị Thật (`P0-04`, `P0-05`, `P0-06`, `P1-13`)
- **Cần gì:** Kết nối thiết bị thật qua `adb` (hoặc chạy 4 script trong [docs/spike/README-HG1.md](file:///D:/VibeCodeProject/AndroidCode/.worktrees/runtime-4-tier/docs/spike/README-HG1.md) và gửi lại log):
  1. **Máy thật tầm trung bất kỳ (`P1-13`):**
     ```powershell
     powershell -NoProfile -ExecutionPolicy Bypass -File scripts\spike\p1-13-device-acceptance.ps1 -DeviceSerial <SERIAL>
     ```
     → Xác nhận `<= 2s` / `<= 1s` + `REAL_CRASH_LINES = 0` để chốt `P1-13` từ `NEEDS_DEVICE` → `DONE` (mở luôn `P3-03` Tầng 0B WASM).
  2. **Máy Android 17 thật / máy 16KB page size thật (`P0-04`):** `scripts/spike/proot-smoke.ps1`.
  3. **Máy Pixel Android 16/17 có Linux Terminal AVF (`P0-05`):** `scripts/spike/avf-poc.ps1` + kiểm thử `docker run --rm hello-world`.
  4. **Máy thật 4 GB RAM Android 12–14 (`P0-06`):** `scripts/spike/bench-process.ps1`.
- **Vì sao:** Hiện tại chỉ có `emulator-5554` (Android 15 x86_64, 4KB page size, không có AVF Terminal) đang online.

## 2. Cổng HG-2 — Chốt Go / No-go Đợt 2 (`P0-08` → `P2-01`..`P2-10`)
- **Cần gì:** Sau khi có log HG-1 và agent tổng hợp `docs/spike/REPORT-dot0.md` (`P0-08`), bạn xác nhận quyết định **Go / No-go** cho 3 nhánh:
  1. **T2A (`ProotLinuxBackend` + `OciPuller`)** — Go hay No-go?
  2. **T2B (`AvfLinuxBackend` qua `SshCore`)** — Go hay No-go?
  3. **Docker trong VM AVF** — Go hay No-go?
- **Lưu ý:** Nếu bạn muốn mở riêng phần **Tầng 3 `SshCore` (`russh` + `russh-sftp`) + `SftpFs` + migrate `ac-tools`** (`P2-01`..`P2-05`) sớm trong khi chờ máy Pixel/Android 17 cho `T2A`/`T2B`, hãy chỉ thị rõ để agent ghi vào `.agent/DECISIONS.md` và tiến hành.

## 3. Cổng HG-0 — Chốt `applicationId` bản `sideload` & Developer Verification (trước Đợt 4 `P4-01`/`P4-02`)
- **Cần gì:**
  1. Xác nhận đổi `applicationId` của flavor `sideload` từ `dev.androidcode.app` sang `dev.androidcode.app.sideload` (hoặc giữ nguyên `dev.androidcode.app`) để cố định `$PREFIX` cho pack Tầng 1.
  2. Xác nhận trạng thái đăng ký **Android Developer Verification** (áp dụng 30/9/2026 tại 4 nước gồm Thái Lan, 1/2027 toàn cầu) + quy trình khóa ký Release `sideload`.
- **Đề xuất của agent:** Chốt `dev.androidcode.app.sideload` (để 2 bản `play` và `sideload` cài song song không xung đột chữ ký Play App Signing). Hiện tại agent **giữ nguyên `applicationId`** theo bất biến **I-11**.
