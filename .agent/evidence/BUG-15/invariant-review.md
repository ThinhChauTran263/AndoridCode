# BUG-15 - ra soat bat bien I-1..I-11

| # | Ket luan | Can cu |
| --- | --- | --- |
| I-1 | Giu | Buoc Runtime Packs van chi hien khi `SUPPORTS_LOCAL_RUNTIME_PACKS`; play khong them nut/chuoi tai APK ngoai. check-play-compliance EXIT=0. |
| I-2 | Khong cham | Khong sua manifest nao. |
| I-3 | Khong cham | Khong co .so moi; verify-16kb 20/20 EXIT=0. |
| I-4 | Giu | Chi chuoi UI; check-anti-fake 0 violations. |
| I-5 | Khong cham | Khong co I/O workspace hay tien trinh. |
| I-6 | Khong cham | Khong dung WsPath. |
| I-7 | Khong cham | Khong tai xuong. |
| I-8 | Khong cham | Khong dung SSH. |
| I-9 | Khong cham | Khong doi trait ExecutionBackend. |
| I-10 | Khong cham | Khong dung router. |
| I-11 | Giu | Khong doi applicationId, flavor, targetSdk, khoa ky. |

Luat 2: khong sua test cu, khong them ignore/skip/allow; test moi `OnboardingStepsTest` (src/test, chay ca 2 flavor).
