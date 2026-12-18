# REPORT-dot0: PRoot T2A (C2) và P0-08 — emulator Android 17 (API 37)

Ngày chạy: 2026-12-17. Nhánh `swarm/c2` (từ commit `abd87250`, docs D-021). Evidence: `.agent/evidence/C2/` (REPORT.md + `raw/`).

## 1. Kết luận

| Hạng mục | Kết quả | Căn cứ |
|---|---|---|
| libproot chạy trên API 37, page 4 KB | PASS | `raw/avd-api37-run7-results.txt` (`P004_PROOT_VERSION exit=0`) |
| apt + node + pnpm install + vite dev trên API 37, 4 KB | PASS (lần chạy thứ 7) | run7: `OK (2 tests)`, `VITE_READY=1 VITE_HTTP=200` |
| libproot chạy trên API 37, page 16 KB | PASS (libproot khởi chạy; guest Android bionic chạy 20/20) | `raw/avd-api37-16k-android-guest-proot.log` |
| Workload Debian (apt + node + pnpm + vite) trong PRoot trên AVD 16 KB | CHƯA ĐẠT (NO-GO cho phần này) | `P004_DEBIAN_BASIC exit=135` (SIGBUS); chẩn đoán dưới |
| S10 (SCV41, arm64) | PASS (trích từ evidence P0-04/P0-06 có sẵn) | xem mục 5 |

Theo tiêu chí GO (cả API 37 4 KB lẫn 16 KB phải chạy hết workload, từ exit code và log thô): **NO-GO ở thời điểm này**, vì workload Debian chưa chạy được trên AVD 16 KB. Nguyên nhân gốc đã xác định (mục 4) và nằm ở rootfs x86_64 dùng cho emulator, không nằm ở PRoot. Báo cáo này không đề xuất DROPPED.

## 2. Môi trường

- Emulator 37.3.10; system image `android-37.0` `google_apis` (4 KB) và `google_apis_ps16k` (16 KB), cả hai x86_64, Pkg.Revision=7.
- Build `sdk_gphone16k_x86_64-userdebug 17 CE2A.260420.051.A3`, kernel `6.12.81-android16-6`.
- AVD `androidcode_api37` (RAM 1536M) và `androidcode_api37_16k` (RAM nâng từ 1536M lên 3072M sau khi lần 1 bị lowmemorykiller giết). Cổng 5560/5562, `-no-snapshot -no-audio -no-window`; mỗi lần chỉ một AVD của task này chạy. AVD 16 KB đã tắt bằng `adb -s emulator-5562 emu kill`.
- Build debug flavor `sideload` (không dùng sideloadRelease/play). Test APK build trong worktree: `raw/gradle-androidtest-build.log`, exit 0 (`raw/gradle-androidtest-build.exit`).
- Ổ D còn khoảng 8 GB khi kết thúc (thấp hơn 17 GB dự kiến ban đầu).

## 3. Số liệu thật

### AVD 4 KB (run7, 2026-12-17 19:55:46 đến 19:59:17, instrument 3m31s, exit 0)
- `ro.build.version.sdk=37`, `PAGESIZE=4096`, ABI x86_64.
- PRoot 5.1.107.105; `P004_DEBIAN_BASIC exit=0` (giải nén rootfs + uname khoảng 42 s); `P004_APT exit=0` (khoảng 85 s); `P004_NODE_PNPM exit=0`, Node `v22.14.0` (khoảng 17 s).
- pnpm install `--link2symlink`: 5988 ms; `package-import-method=copy`: 6646 ms.
- P0-06 dev workload: `exit=0`, 5886 ms, peak 8 tiến trình; `VITE_READY=1 VITE_HTTP=200`; stress 45 tiến trình spawn, 45 còn sống sau 8 s, 0 bị kill ngoài; peak 91 tiến trình.
- Logcat run7: 0 `Fatal signal 6`, 0 `FATAL EXCEPTION`.

### AVD 16 KB (run2)
- `ro.build.version.sdk=37`, `PAGESIZE=16384`, `ro.product.page_size=16384`.
- `P004_PROOT_VERSION exit=0`; `P004_DEBIAN_BASIC exit=135` (`proot info: vpid 1: terminated with signal 7`).
- Run1 (RAM 1536M): app bị kill sau khoảng 5 s, không có bằng chứng PRoot; đã sửa bằng cách tăng RAM.

### Kích thước và phiên bản
- Rootfs Debian bookworm-slim amd64 (tar): 77,940,224 byte, SHA-256 `587ad5ffa0b8d0e07f9f3169f33ded56bd20326a54040824290df95c218607d2`.
- Node v22.14.0 linux-x64 (tar.xz): 29,893,360 byte, SHA-256 `69b09dba5c8dcb05c4e4273a4340db1005abeafe3927efda2bc5b249e80437ec`.
- PRoot Termux x86_64: proot 5.1.107.105, libtalloc 2.5.0, libandroid-shmem 0.7; SHA-256 các `.deb` ghi ở `.agent/tmp/c2-prep/sha256-actual.txt`, SHA-256 các `.so` đã dùng ở `libs-x86_64.sha256` (libproot.so `bc4c680b...`).
- APK sideload debug dùng để cài trên emulator: `app-sideload-debug.apk` 129,835,392 byte (build ở worktree runtime-4-tier, commit `44f44dd8`).

## 4. Chẩn đoán lỗi trên AVD 16 KB

1. Alignment PT_LOAD của libproot, loader, libtalloc, libandroid-shmem x86_64: `0x4000` (16 KB), nên libproot chạy được (`P004_PROOT_VERSION exit=0`).
2. Rootfs Debian amd64: 694/694 file ELF64 có `min PT_LOAD align = 0x1000` (4 KB). Node linux-x64 cũng `0x1000`. Ngược lại rootfs arm64 đã cache của runtime-4-tier: 693/693 file `0x10000` (64 KB).
3. Chạy trực tiếp `ld-linux-x86-64.so.2` của rootfs, không qua PRoot, trên AVD 16 KB: `uname` exit 139 (segfault; dmesg ghi segfault trong `ld-linux-x86-64.so.2`), `dash` báo `ELF load command address/offset not page-aligned` (exit 127). Lỗi tái hiện khi không có PRoot, nên là giới hạn kernel 16 KB với binary glibc x86_64 căn 4 KB.
4. Guest Android bionic (căn 16 KB) chạy qua `libproot.so` trên AVD 16 KB: `guest-ok`, `uname -m` = x86_64, stress fork/exec 20/20 thành công. Vậy cơ chế ptrace/seccomp của PRoot hoạt động trên kernel 16 KB.

Hướng xử lý (cần quyết định của agent chính, chưa làm): (a) dựng rootfs x86_64 link với `-z max-page-size=16384` cho riêng emulator; (b) chạy workload trên thiết bị arm64 16 KB thật (rootfs arm64 đã căn 64 KB); (c) chấp nhận emulator 16 KB chỉ chứng minh libproot, còn workload Debian chứng minh trên arm64.

## 5. S10 (đã PASS, trích evidence có sẵn)
- `.agent/evidence/P0-04/SCV41_api31_arm64_4kb/` (kết quả `P0_04_RESULT`).
- `.agent/evidence/P0-06/s10-default/p006-logcat.log`, `p006-highlights.log`, `p006-instrument.log`: `devWorkloadExit=0`, peak 11 tiến trình, 6840 ms, `stressKilledExternally=0`, model SCV41, sdkInt 31.
- Lưu ý: bản test lúc chạy S10 chỉ `sleep 5` rồi kill vite, không kiểm tra vite sẵn sàng. Bản test sửa ở commit này kiểm `ready in` và HTTP 200; S10 chưa được chạy lại với kiểm tra chặt hơn.

## 6. Rủi ro C5: kernel OEM khác emulator

- Emulator dùng kernel Google generic 6.12; ptrace, seccomp-bpf, SELinux và Phantom Process Killer có thể khác trên kernel OEM (Samsung/Xiaomi/...). Kết quả trên emulator và S10 không đại diện mọi OEM.
- AVD đã phải tắt systemui/launcher/GMS khỏi chạy nền để tránh SurfaceFlinger abort (run 1-6 trên AVD 4 KB không đạt, xem `raw/*diagnose*`, `raw/*settle*`); thiết bị thật không cần, nhưng cho thấy workload nặng tranh RAM.
- avc trong logcat cho thấy app chạy domain `untrusted_app_27` và exec từ `app_data_file` ở trạng thái `granted`. Cần xác minh trên bản app thật (targetSdk hiện hành) rằng đường exec hợp lệ (nativeLibraryDir) chứ không dựa vào ngoại lệ domain targetSdk thấp.
- 16 KB: kernel thật có thể đòi mọi ELF trong rootfs căn đúng; rootfs x86_64 4 KB không dùng được, rootfs arm64 64 KB thì ổn theo phân tích tĩnh nhưng chưa chạy thật trên máy 16 KB.

## 7. Đề xuất cho agent chính
- Chưa ghi 'T2A = GO (emulator + S10)'. Có thể ghi: 'T2A: 4 KB GO (emulator API 37 + S10); 16 KB: libproot OK, workload Debian chưa xác nhận (rootfs x86_64 căn 4 KB), cần hướng (a)/(b)/(c) ở mục 4'.
- Không đề xuất DROPPED.

## 8. Cờ còn lại
- Provenance rootfs: file `debian-bookworm-amd64-rootfs.tar.xz` (SHA-256 `d5558cd4...`) không có URL nguồn ghi trong script; chưa đối chiếu với nguồn công bố chính thức. SHA-256 `.deb` của proot và libandroid-shmem khớp chỉ mục Termux `Packages`; libtalloc chưa đối chiếu được.
- SHA-256 Node được ghim trong test từ `SHASUMS256.txt` của nodejs.org; tôi chưa tải lại để đối chiếu trong phiên này.
- Run7 có 23 dòng `lowmemorykiller ... Kill` (tiến trình bị giết chưa phân loại); app không crash, test OK.
- Chưa chạy `scripts/spike/proot-smoke.ps1` end to end; thay bằng test instrumentation `S10ProotPhantomSpikeTest`.
