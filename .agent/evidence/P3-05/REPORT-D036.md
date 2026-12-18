# P3-05 - dong theo D-036 (EMULATOR_ACCEPTED)

Thiet bi: emulator-5554 (AVD androidcode_api35, API 35, x86_64, da cold-boot theo C13, khong khoa PIN). RF8M718CK6F khong dung.

## Yeu cau D-036 va bang chung
| Yeu cau | Ket qua | Bang chung |
| --- | --- | --- |
| Onboarding sideload, anh that | Pill + overlay; 3 buoc 1,2,3 (sau BUG-15) | `live/sideload-onboarding-pill.png`, `live/sideload-onboarding-overlay.png`, `live/sideload-gradle-onboarding.log` (EXIT=0) |
| Onboarding play, anh that | Pill + overlay; 2 buoc 1,2; khong co buoc Runtime Packs, khong nut tai APK ngoai (I-1) | `live/play-onboarding-*.png`, `live/play-gradle-onboarding.log` (EXIT=0) |
| Settings -> Runtime Environments sideload | Instant Ready; Local runtime pack Needs setup; External Termux, PRoot Linux, AVF Linux (hoan v1), Remote SSH Unavailable kem ly do cua daemon | `live/sideload-runtime-environments*.png`, `live/sideload-gradle-shot.log` (EXIT=0) |
| Settings -> Runtime Environments play | Chi Instant (Ready), AVF Linux (Unavailable, hoan v1), Remote SSH (Unavailable); PRoot/LocalPack/Termux an hoan toan | `live/play-runtime-environments*.png`, `live/play-gradle-shot.log` (EXIT=0) |
| Smoke REAL_CRASH_LINES=0 | sideload 0, play 0; app con chay sau 20 s; am start Status ok | `smoke/{sideload,play}-real-crash-lines.txt`, `smoke/*-logcat.log`, `smoke/*-launch.png` |
| FATAL/ANR trong cac lan chup | 0 o moi lan | `live/*-logcat-*.log` |

## Test dung de chup (androidTest, khong ship)
- `ui/RuntimeEnvironmentsShotUiTest.kt`: mo panel Extensions qua su kien `androidcode:open-extensions`, chon tab Native Tools, bam Runtime Environments (overlay native that).
- `ui/OnboardingShotUiTest.kt`: shell Compose goc (NativeShellPrefsRule), xoa tam `onboarding_dismissed` va khoi phuc sau test, bam nut Setup Guide.
- Ca hai rule khoi phuc gia tri prefs cu sau test (khong doi cai dat may).

## Phat hien trong luc lam
- BUG-15 (S3): play danh so 1 -> 3. Da sua o `f326aab99`, evidence `.agent/evidence/BUG-15/`.
- Ghi nhan (khong phai loi da xac minh): lan mo dau tien ngay sau `pm clear`, man Runtime Environments con "Reading status..." o giay 8 (`live/shot` cu, khong luu). Cac lan sau nap xong trong ~4 s ca 2 flavor (`*-runtime-environments.png` chup 4-5 s sau khi mo). `RuntimeSettingsController.refresh()` cho `getStorageUsage()` (quet thu muc) roi moi hien trang thai backend; moi RPC timeout 15 s. Ghi vao DISCREPANCIES de can nhac v2.
- `live/play-extensions-drawer.png` la khung den (chup truoc khi WebView ve xong); dieu huong van duoc chung minh boi test PASS va anh man dich.

## Gioi han con lai (khong an)
- DoD goc "dat du moi tieu chi nghiem thu Dot 3": P3-01 van IN_PROGRESS (B-C14-1: can con nguoi chot dinh dang image container; Docker engine khong tra loi, `docker info` rc=124 luc 2026-12-18 09:55 +07). P3-05 dong theo chi dao D-036 (cong con nguoi) voi co `DEPENDENCY_OPEN_P3-01`; Dot 3 chua the coi la nghiem thu tron cho toi khi P3-01 xong.
- Chi emulator x86_64 API 35; chua chup tren S10 / may that.
