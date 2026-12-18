# BUG-15 (S3) - Onboarding ban play danh so buoc "1." roi "3."

## Phat hien
- Trong P3-05 (anh that tren emulator-5554, AVD androidcode_api35, API 35), overlay Onboarding ban `play` hien
  "1. Connect an AI Model Provider" roi "3. Prevent Android Process Kills": buoc 2 (Local Runtime Packs) bi an
  dung theo I-1 nhung so thu tu khong theo.
- Anh truoc khi sua: `before-play-onboarding-overlay.png`, `before-sideload-onboarding-overlay.png`.

## Root cause
So buoc duoc ghi cung trong chuoi tai nguyen (`onboarding_step1_title` = "1. ...", `onboarding_step3_title` = "3. ...",
`onboarding_step2_title` theo flavor = "2. ..."), trong khi `OnboardingOverlay` an buoc 2 khi
`FlavorCapabilities.SUPPORTS_LOCAL_RUNTIME_PACKS == false`.

## Sua
- `presentation/onboarding/OnboardingSteps.kt`: model thuan, danh so theo cac buoc thuc su hien thi.
- 8 chuoi tieu de buoc (en/vi, main + play + sideload) bo tien to so; them `onboarding_step_title_format` = `%1$d. %2$s` (en/vi).
- `WorkspacePanels.kt` `OnboardingOverlay`: dinh dang tieu de bang so lay tu `OnboardingSteps.visible(...)`.
- Khong doi hanh vi an/hien buoc nao; chi doi so thu tu.

## Kiem chung (exit code / log tho)
| Buoc | Ket qua | Log |
| --- | --- | --- |
| Test do truoc khi sua | compile FAIL (Unresolved reference 'OnboardingSteps'), EXIT=1 | `red-test.log` |
| OnboardingStepsTest play + sideload | 3/3 + 3/3, EXIT=0 | `green-test.log` |
| Unit test day du | sideload 108/0/0/0, play 106/0/0/0 | `gradle-test-assemble.log`, `unit-test-totals.txt` |
| assembleSideloadDebug + assemblePlayDebug | EXIT=0 | `gradle-test-assemble.log` |
| verify-16kb 2 APK | 20/20 ELF, EXIT=0 | `verify-16kb-apk.log` |
| check-invariants + test script | EXIT=0 / EXIT=0 | `check-invariants.log`, `test-check-invariants.log` |
| check-play-compliance (play APK) | 0 violations, EXIT=0 | `check-play-compliance.log` |
| check-anti-fake | 0 violations, EXIT=0 | `check-anti-fake.log` |
| Anh sau khi sua (emulator-5554) | play: 1, 2 ; sideload: 1, 2, 3 | `after-play-onboarding-overlay.png`, `after-sideload-onboarding-overlay.png` |

Test dang anh: `android/app/src/androidTest/.../ui/OnboardingShotUiTest.kt` (commit cung P3-05), log gradle tai
`.agent/evidence/P3-05/live/{play,sideload}-gradle-onboarding.log` (EXIT=0), FATAL/ANR = 0.
