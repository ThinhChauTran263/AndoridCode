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
