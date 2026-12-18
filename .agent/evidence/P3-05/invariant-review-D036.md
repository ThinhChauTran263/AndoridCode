# P3-05 (D-036) - ra soat bat bien I-1..I-11

| # | Ket luan | Can cu |
| --- | --- | --- |
| I-1 | Giu, co bang chung | Anh play: khong muc PRoot/LocalPack/Termux, khong buoc Runtime Packs, khong nut tai APK. check-play-compliance EXIT=0 (BUG-15 evidence, cung HEAD code). |
| I-2 | Khong cham | Khong sua manifest. |
| I-3 | Khong cham | Khong .so moi; verify-16kb 20/20 (BUG-15). |
| I-4 | Giu | Test chup anh khong doc/ghi secret; logcat evidence quet secret truoc commit. |
| I-5..I-10 | Khong cham | Chi them androidTest va tai lieu. |
| I-11 | Giu | Khong doi applicationId/flavor/targetSdk/khoa ky. |

Luat 2: khong sua test cu; 2 androidTest moi chi chup anh, khong ignore/skip.
Thay doi cai dat thiet bi: chi prefs cua app trong luc test (`ui_shell_mode`, `onboarding_dismissed`), ca hai duoc khoi phuc trong `after()`. Lan `pm clear dev.androidcode.app.sideload` dau phien (log `live/pm-clear-sideload.log`) chi xoa du lieu app test tren AVD test (C13 cho phep wipe AVD nay).
