# BUG-16 - ra soat bat bien I-1..I-11

| # | Ket luan | Can cu |
| --- | --- | --- |
| I-1 | Giu | Chi sua duong chay PRoot (sideload); ensure_runnable van chan play truoc khi spawn. check-play-compliance EXIT=0, play APK 0 libproot*. |
| I-2 | Khong cham | Khong sua manifest. |
| I-3 | Giu | libandroidcode.so build lai voi -z max-page-size=16384; verify-16kb 4/4 jniLibs + 20/20 APK. |
| I-4 | Khong cham | Khong log/doc secret; quet secret evidence 0. |
| I-5 | Giu | Tien trinh workspace van di qua ExecutionBackend (ProotLinuxBackend::exec_command); chi them process group + killpg. |
| I-6 | Khong cham | Khong doi WsPath. |
| I-7 | Giu | Rootfs/Node dung cho test that kiem SHA-256 (P2-10-live/restage-sha256.log). |
| I-8 | Khong cham | Khong SSH. |
| I-9 | Giu | Khong doi chu ky trait; ac-backend 142/0, ac-daemon 82/0. |
| I-10 | Khong cham | Khong doi router. |
| I-11 | Khong cham | Khong doi applicationId/flavor/targetSdk/khoa ky. |

Luat 2: khong sua test cu; `unsafe` moi duy nhat la `libc::killpg` co chu thich SAFETY; khong them allow/ignore. Test real_proot tu SKIP khi thieu env va duoc ghi la KHONG phai bang chung trong lan chay do.
