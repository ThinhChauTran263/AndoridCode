# Hướng dẫn Chạy Spike Thiết bị Thật — Cổng Con Người HG-1 (P0-04, P0-05, P0-06)

> Các script trong `scripts/spike/` đã sẵn sàng. Chỉ cần nối thiết bị thật qua `adb` (hoặc gửi lại log) để hoàn tất Đợt 0 và chuyển sang cổng **HG-2 (Go/No-go)** trước Đợt 2.

## Thiết bị cần thiết
1. **Máy Android 17 thật** và/hoặc **máy 16KB page size thật** → chạy **P0-04** (`proot-smoke.ps1`).
2. **Pixel Android 16/17 có Linux Terminal (AVF)** → chạy **P0-05** (`avf-poc.ps1`).
3. **Máy thật 4 GB RAM Android 12–14** (còn bật Phantom Process Killer) → chạy **P0-06** (`bench-process.ps1`).

## Lệnh chạy nhanh

### 1. P0-04 — PRoot 16KB + Debian Smoke
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\spike\proot-smoke.ps1 `
  -DeviceSerial <SERIAL> `
  -ProotLibsDir <DIR_CHUA_libproot.so_libproot-loader.so_libtalloc.so> `
  -DebianRootfsTar <PATH_TO_debian-arm64-rootfs.tar.xz>
```
Log tự lưu tại: `.agent/evidence/P0-04/<device-tag>/proot-smoke.log`.

### 2. P0-05 — AVF Linux Terminal VM SSH & Docker
Trong app **Terminal** hệ thống trên Pixel, chạy 1 lần:
```bash
sudo apt-get update && sudo apt-get install -y openssh-server tmux && \
mkdir -p ~/.ssh && chmod 700 ~/.ssh && \
printf 'Port 2222\nPasswordAuthentication no\nListenAddress 0.0.0.0\n' | sudo tee /etc/ssh/sshd_config.d/androidcode.conf && \
sudo systemctl enable --now ssh && sudo systemctl restart ssh
# Đồng thời kiểm thử Docker-in-VM:
uname -r && docker run --rm hello-world
```
Cho phép chuyển tiếp cổng `2222` khi Terminal hỏi, sau đó chạy trên PC:
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\spike\avf-poc.ps1 -DeviceSerial <PIXEL_SERIAL>
```
Log tự lưu tại: `.agent/evidence/P0-05/avf-poc.log`.

### 3. P0-06 — Đếm Process Đỉnh & Benchmark `pnpm install`
Khi chạy `pnpm install --child-concurrency=2` + `vite dev` trên cùng 1 dự án React/Vue ở từng môi trường (`proot`, `termux`, `avf`), chạy song song:
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\spike\bench-process.ps1 `
  -DeviceSerial <SERIAL> -BackendLabel proot -DurationSeconds 60
```
Log tự lưu tại: `.agent/evidence/P0-06/process-peak-<backend>.csv`.

### 4. P1-13 — Nghiệm thu Đợt 1 Tầng 0 trên Máy Thật Tầm Trung (`<= 2s` / `<= 1s`, offline, 2 flavor)
Cài & smoke test cả `app-sideload-debug.apk` lẫn `app-play-debug.apk` (`REAL_CRASH_LINES = 0`), sau đó đo live Tier 0 (`esbuild.wasm`, Tailwind v4, React singleton `window.__AC_REACT_COUNT === 1`, offline cache hit, corrupt SHA-256 redownload) trên Chrome máy thật:
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\spike\p1-13-device-acceptance.ps1 `
  -DeviceSerial <MID_RANGE_SERIAL>
```
Log tự lưu tại: `.agent/evidence/P1-13/<device-tag>/acceptance-summary.log` và `live-browser-t0.log`.
