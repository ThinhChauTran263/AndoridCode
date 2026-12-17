# C2 / P0-08 evidence report

Kết luận: NO-GO tạm thời cho T2A trên emulator 16 KB (workload Debian), 4 KB và S10 PASS. Chi tiết, số liệu, rủi ro C5: `docs/spike/REPORT-dot0.md`.

## Việc đã làm
1. Tạo worktree `swarm-c2` nhánh `swarm/c2` từ `abd87250`.
2. Dùng hai AVD do agent chính tạo (`androidcode_api37`, `androidcode_api37_16k`), cổng 5560/5562, một AVD một lúc, không đụng 5554/5580.
3. Chuẩn bị gói x86_64: proot/libtalloc/libandroid-shmem (Termux), rootfs Debian bookworm-slim amd64, Node v22.14.0 linux-x64. SHA-256 trong `.agent/tmp/c2-prep/` (không commit) và liệt kê trong `docs/spike/REPORT-dot0.md`.
4. Sửa `S10ProotPhantomSpikeTest.kt` (androidTestSideload): chọn rootfs/Node theo ABI x86_64 hoặc arm64, thêm page size vào scope, thay `sleep 5` bằng chờ `ready in` và kiểm HTTP 200. Không nới điều kiện nào.
5. Chạy instrumentation `am instrument -w -e class dev.androidcode.app.spike.S10ProotPhantomSpikeTest` trên từng AVD.

## Kết quả theo exit code / log
- AVD 4 KB, sdk 37, PAGESIZE 4096: run7 `instrument exit=0`, `OK (2 tests)` (raw/avd-api37-instrument-run7.log, raw/avd-api37-run7-results.txt). Runs 1-6 không đạt (không có dòng OK; xem raw/avd-api37-instrument-run*.log và raw/*diagnose*).
- AVD 16 KB, sdk 37, PAGESIZE 16384: run1 `Process crashed` (lowmemorykiller, RAM 1536M); run2 (RAM 3072M) `P004_DEBIAN_BASIC exit=135` signal 7. Chẩn đoán: raw/avd-api37-16k-diagnose-3..6.log, raw/avd-api37-16k-android-guest-proot.log.
- Lưu ý: file `avd-api37-16k-instrument*.exit` ghi `instrument exit=0` dù test không đạt; PASS/FAIL tính từ kết quả test trong log, không từ exit code adb.

## Log thô
- `raw/`: log nhỏ và log logcat đã lọc (`*.filtered.log`).
- Logcat đầy đủ (195 MB) nằm ở `.agent/tmp/c2-fulllogs/` (bị gitignore); SHA-256 trong `FULL-LOGS-SHA256.txt`.
- Quét bí mật trên log commit: không có kết quả (các từ khóa như `token=WCT{...}` chỉ ở log đầy đủ, là token của WindowContainerTransaction, không phải secret).

## Cờ còn lại
Xem mục 8 của `docs/spike/REPORT-dot0.md`.

## Đề xuất decision
Ghi T2A: 4 KB GO (emulator API 37 + S10); 16 KB chưa xác nhận do rootfs x86_64 căn 4 KB. Không đề xuất DROPPED.
