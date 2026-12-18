# P2-10 Nghiem thu Dot 2 - ma tran tieu chi vs bang chung (khong DONE)

Trang thai de xuat: NEEDS_DEVICE (PARTIAL). Nguon tieu chi: Ke hoach muc 7, Dot 2. Nhanh Go: T2A (PRoot) + SSH (Tang 3). AVF DROPPED (D-031 C1).

| # | Tieu chi Dot 2 | Ket qua | Bang chung / ly do |
|---|---|---|---|
| 1 | pnpm create vite (React + Vue), pnpm install, vite dev, PortDetector bat 5173, HMR trong Browser app, tren emulator + may that A12 4GB + A16/17 | PARTIAL | API 37 4KB: apt+node+pnpm+vite PASS, VITE_READY=1 VITE_HTTP=200 (docs/spike/REPORT-dot0.md muc 1, raw/avd-api37-run7-results.txt). S10 PASS nhung ban test cu chi sleep 5 roi kill vite (REPORT-dot0 muc 5). Chua co: Vue rieng, HMR that trong Browser app tren PRoot, S10 chay lai (khong cam), AVD 16KB workload Debian SIGBUS exit=135 (NO-GO phan nay, da duoc con nguoi chap nhan EMULATOR_ACCEPTED o D-031 C2/C5). |
| 2 | FastAPI + lenh bien dich Go/Rust trong PRoot Debian | PASS (emulator-5554 x86_64 API35 4KB, sideloadDebug) | Chay trong tien trinh app that (S11ProotWorkloadSpikeTest): uvicorn tra {ok:true,fw:fastapi} (fastapi 0.168.2, uvicorn 0.58.0); go 1.19.8 build+chay GO_HELLO_OK; rustc 1.63.0/cargo 1.65.0 build+chay RUST_HELLO_OK. Log: .agent/evidence/P2-10-live/{fastapi,go,rust}-proot-app-process.log, instrument-*.log. REAL_CRASH_LINES=0. Chua thu tren arm64 16KB that. |
| 3 | Ket noi 1 host SSH tu ca play va sideload: sua file qua SftpFs, grep/git phia server, vite tu xa, preview HMR | PASS o muc host/daemon, UNVERIFIED o muc UI-tren-may | Docker sshd that: live_sftp_fs_* (P2-02), live_sftp_fs_search_text_git_exec_and_watch_on_host, live_forward_websocket_hmr_and_detect_remote_ports (P2-04), p2_10_wiring_tests 5/5 voi ANDROIDCODE_TEST_SSH_REQUIRED=1 (MERGE-P2-10/test-p2_10-live-sshd.log, 4.46s exit 0). UI Hosts sideload PASS tren emulator-5554 (P2-05). Play UI chi xac nhan hien muc Remote SSH (P2-09). Chua xac minh: ket noi host that tu ban play tren thiet bi, preview HMR trong Browser cua app. |
| 4 | verify-16kb.ps1 pass toan bo .so, REAL_CRASH_LINES = 0 | PASS tung phan, chua tong hop | verify-16kb 8/8 ELF jniLibs + 12/12 APK (MERGE-P2-06, P2-06); REAL_CRASH_LINES=0 cho play va sideload tren emulator-5554 (log cu). Can chay lai G-FULL cuoi de co bang chung moi nhat. |

## Con thieu (can con nguoi / thiet bi hoac task bo sung)
- (DA XONG 2026-12-18) FastAPI + Go/Rust trong PRoot tren emulator-5554: xem hang 2. Con can arm64 16KB that.
- Chay lai Vite voi kiem tra chat tren S10 (RF8M718CK6F) va may Android 16/17 neu co.
- HMR that trong Browser cua app (preview), ban play ket noi host SSH tren thiet bi.
- Rui ro EMULATOR_ACCEPTED: kernel OEM khac emulator; arm64 16KB that chua thu.

## 2026-12-18 (D-036) - HMR that trong Browser cua app (tieu chi 1, mot phan)
- Thiet bi: emulator-5554 (AVD androidcode_api35, x86_64, 4KB), sideloadDebug. Rootfs Debian amd64 dung lai tu .agent/tmp/proot-prep-x64 (SHA-256 4eabaef0... khop file .sha256, kiem ca tren host va tren may: P2-10-live/restage-sha256.log), Node v22.14.0 x64 (SHA-256 69b09dba... khop SHASUMS256 da ghim). Lib proot x86_64 lay tu nativeLibraryDir cua APK sideload da cai.
- Dung lai moi truong: S10 p004 OK (1 test): proot, Debian basic, apt, node v22.14.0, pnpm exit 0 (P2-10-live/instrument-p004-run3.log, logcat-p004-run3.log).
- Test: androidTestSideload/.../spike/S12ProotViteHmrSpikeTest.kt (khong ship). vite 6.0.11 (cung ban ghim o S10) chay `vite --host 127.0.0.1 --port 5173 --strictPort` trong PRoot tu tien trinh app; ket noi TCP 127.0.0.1:5173 thanh cong; mo URL bang `AndroidCodeBridge.openNativePreview` (dung duong cua UI) -> Browser trong app; sua msg.js -> DOM HMR_V1 -> HMR_V2, `window.__acKeep` giu nguyen (khong reload), accept callback chay 1 lan, log vite `hmr update /main.js`.
- Ket qua: OK (1 test), FATAL/ANR=0. Evidence: P2-10-live/instrument-hmr.log, hmr-markers.txt, vite-hmr-in-app.log, logcat-hmr.log, p2-10-hmr-before.png, p2-10-hmr-after.png, hmr-after-cleanup.txt (listen_rows=0, leftover_procs=0).
- Chua dat trong tieu chi 1: fixture la JS thuan + import.meta.hot (chua React + Vue, vi plugin can ghim them phien ban chua kiem); PortDetector cua daemon chua duoc kiem (chi kiem bang TCP connect; /proc/net/tcp khong doc duoc tu app: procNetTcpReadable=false); chua chay tren S10 / A12 4GB / A16-17 / arm64 16KB.
- Phat hien BUG-16 (S2): dung tien trinh PRoot khong tin cay (xem .agent/evidence/BUG-16/REPORT.md).
- Trang thai P2-10: giu NEEDS_DEVICE (PARTIAL_ACCEPTANCE).
