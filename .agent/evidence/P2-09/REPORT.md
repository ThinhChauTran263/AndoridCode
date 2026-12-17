# P2-09 - UI Runtime Environments + Storage + banner Phantom Killer

Nhanh: `swarm/p2-09` (tach tu `swarm/p2-04` @ 174acbdf). Trang thai: DoD dat tren build/test; phan kiem tren thiet bi la NEEDS_DEVICE.

## 1. Tom tat

- Daemon them 3 RPC that (proto field 43/44/45 request, 32/33 response): `RuntimeStatus`, `StorageUsage`, `StorageClear` (`rust/crates/ac-daemon/src/runtime_settings.rs`).
- `RuntimeStatus` tra `RuntimeBackendStatus` that cua tung backend (snake_case: ready / needs_setup / installing / degraded / unavailable / error) cung so process UID, nguong warn/block cua supervisor va `external_kill_count` (SIGKILL ngoai do supervisor dem that). Khong hard-code `Ready`.
- `StorageUsage` do dung luong tu thu muc that: rootfs, oci_image, packs, pnpm_store, esm_cache, projects, kem dung luong trong cua nen tang (`freeKnown=false` neu khong bao duoc, khong suy dien).
- `StorageClear` chi cho phep nhom `esm_cache` (clearable=true); nhom khac tra loi `NOT_CLEARABLE`. UI bat buoc qua `AlertDialog` xac nhan truoc khi xoa.
- UI Kotlin: `RuntimeEnvironmentsScreen` + `RuntimeSettingsController` + logic thuan `RuntimeEnvironmentsModel`; mo tu Settings qua 2 nut moi trong `AndroidCodeExtensionsPanel.tsx` -> JS bridge `openRuntimeEnvironments` / `openStorageSettings` -> overlay native (sua dieu huong toi thieu).
- Banner: PHANTOM_KILLER, STORAGE_LOW, SUGGEST_TIER_SWITCH (xem muc 5).

## 2. Bang lenh + exit (log trong `.agent/evidence/P2-09/`)

| Buoc | File | Exit |
|---|---|---|
| RED tong | red | 1 |
| RED Rust (thieu proto/handler: E0432, E0599) | red-rust | 101 |
| RED Kotlin | red-kotlin | 1 |
| GREEN Rust p2_09 (5 test) | green-rust | 0 |
| GREEN Rust ac-daemon (cac suite khac) | green-rust-daemon | 0 |
| clippy sau thay doi | clippy-after | 0 (218 warning, 0 error) |
| fmt regressions | fmt-regressions | 0 |
| GREEN Kotlin unit (Play + Sideload) | green-kotlin-unit | 0 |
| GREEN Kotlin assemble | green-kotlin-assemble | 0 |
| Kotlin cuoi (sau sua WorkspacePanels) `testPlayDebugUnitTest testSideloadDebugUnitTest assemblePlayDebug assembleSideloadDebug` | final2-kotlin | 0 |
| web-ui install --frozen-lockfile | web-install | 0 |
| web-ui test (4 file, 15 test) | web-test | 0 |
| web-ui build | web-build | 0 |
| web-ui typecheck android-shell | web-typecheck | 2 (xem muc 7) |
| check-play-compliance (APK play) | play-compliance-final2 | 0 (0 violations) |
| check-anti-fake (base 174acbdf) | anti-fake-final2 | 0 |
| grep chong stub tren diff | stub-grep.log | khong co vi pham that (1 trung khop gia: `toDouble` chua `todo`) |

Test moi: Rust 5 (`p2_09_runtime_settings_tests.rs`); Kotlin `RuntimeEnvironmentsModelTest` 6 (ca 2 flavor), `PlayRuntimeHiddenTest` 5 (testPlay), `SideloadRuntimeVisibleTest` 3 (testSideload). Tat ca 0 failure, 0 skipped. Khong them `.skip` / `#[ignore]` / `@Ignore` / `allow(clippy)`.

## 3. Bang chung an theo flavor

- `play`: `FlavorCapabilities.SUPPORTS_LOCAL_RUNTIME_PACKS = false`; `VISIBLE_RUNTIME_KINDS = {instant, avf_linux, remote_ssh, cloud_sandbox}`; `VISIBLE_STORAGE_GROUPS = {pnpm_store, esm_cache, projects}` (khong co rootfs/oci/packs). Hang PRoot / LocalPack / Termux khong duoc tao ra (loc, khong phai disable).
- `sideload`: `SUPPORTS_LOCAL_RUNTIME_PACKS = true`, tap hien thi day du; chuoi rieng trong `src/sideload/res`.
- Daemon cung loc theo `flavor` gui len (gia tri la -> coi nhu play): test `play_flavor_never_lists_proot_local_pack_or_termux`.
- Test chung minh: `PlayRuntimeHiddenTest` (testPlayDebugUnitTest) va `SideloadRuntimeVisibleTest` (testSideloadDebugUnitTest).
- `WorkspacePanels.kt` (man cu): muc `local_pack`/`external_termux` va muc Runtime Packs duoc loc theo `SUPPORTS_LOCAL_RUNTIME_PACKS`; buoc onboarding 2 da co san gate flavor.
- Trung thuc BackendStatus: test `sideload_reports_real_status_proot_unavailable_avf_matches_backend` doi chieu daemon voi `ExecutionBackend::status()`. UI parse chi chuoi `ready` moi thanh READY; gia tri la -> UNKNOWN, khong bao gio nang len READY (`RuntimeState.parse`).

## 4. File doi

Tong 30 file (+1834/-3), khong tinh evidence. Rust: `ac-daemon/src/{runtime_settings.rs (moi), handlers.rs, lib.rs, supervisor.rs}`, `tests/p2_09_runtime_settings_tests.rs`, `proto/androidcode.proto`. Kotlin: domain (`RuntimeEnvironmentsModel`, `RuntimeSettingsGateway`), data (`CoreGatewayImpl`), presentation (`RuntimeEnvironmentsScreen`, `RuntimeSettingsController`, `AdeViewModel`, `AdeUiState`, `AdaptiveAdeScaffold`, `MainActivity`, `AndroidCodeJsBridge`, `ZCodeWebViewShell`, `WorkspacePanels`), `FlavorCapabilities` (play + sideload), strings (main vi/en, sideload vi/en), 3 file test. Web: `androidBridge.ts`, `androidPlatform.ts`, `AndroidCodeExtensionsPanel.tsx`. Khong dung file cam (tools_dispatch.rs, ac-agent/src/lib.rs, ac-tools/, backends.rs, .agent/*.md, tasks.yaml, manifest sideload, gradle).

## 5. Banner va tin hieu

- PHANTOM_KILLER: `externalKillCount > 0` (supervisor dem SIGKILL khong do no gui: `record_exit`) HOAC `uidProcessCount >= processWarnThreshold` (nguong lay tu daemon, thiet ke de xuat 20/28; khong bia nguong moi).
- STORAGE_LOW: dung luong trong DA BIET va < 500 MiB (nguong toi thieu cai goi base theo thiet ke). Neu nen tang khong bao -> khong hien banner.
- SUGGEST_TIER_SWITCH: backend uu tien khong READY va co backend khac (dang hien thi, khong phai `instant`) dang READY that.
- Thieu tin hieu: chua co tin hieu LMK/exit-reason rieng (`ApplicationExitInfo`) - chi dua tren SIGKILL ngoai cua supervisor va dem process. Banner chi hien khi co tin hieu, khong gia lap.

## 6. Tu ra soat I-1..I-11

- I-1 (play khong nhac Termux / khong nut tai APK): UI P2-09 an hoan toan theo flavor. CON TON TAI: 2 chuoi cu trong `values/strings.xml` (`onboarding_step2_title` "Install Local Runtime Packs", `runtime_termux_desc` "External Termux...") van co trong `resources.arsc` cua APK play (dem 2 khop) du khong duoc render o play. Day la tai san co san o base, nam ngoai pham vi (doi can chuyen chuoi sang `src/sideload/res` + them ban play, de xuat cho supervisor/P4-03). `check-play-compliance` van PASS.
- Chong lam gia muc 2: trang thai that tu daemon, khong `Ready` gia; PRoot hien Unavailable/NeedsSetup theo `BackendStatus`.
- I-11: khong doi applicationId/flavor/targetSdk/khoa ky.
- Khong mock/stub o duong chay that; khong `unwrap`/`expect` trong `runtime_settings.rs` (non-test).

## 7. Gioi han / canh bao trung thuc

- Typecheck web (`pnpm --filter android-shell typecheck`) exit 2 voi 116 loi TS, tat ca nam trong `packages/ui` va `packages/rpc` (file khong sua). 0 loi trong 3 file web da sua. Khong chay lai tren baseline de doi chieu dich thuc, nen ghi la "ton tai san, ngoai pham vi". `pnpm build` va test van exit 0.
- Clippy: 0 error, 218 warning tong. Co warning `expect_used` moi trong `tests/p2_09_runtime_settings_tests.rs` (cung kieu voi cac test hien co do `-W clippy::expect-used`); chua doi chieu so luong tuyet doi voi baseline 174acbdf.
- Nut don chi xoa nhom `esm_cache` bang handler daemon `StorageClear`, khong dung `DELETE /__ac/cache` truc tiep; can supervisor xac nhan thu muc ESM cua daemon trung voi cache ma `DELETE /__ac/cache` quan ly.

## 8. Hanh dong de xuat cho supervisor

1. Gop dieu huong Settings: P2-05 (Hosts) va P2-09 cung them nut vao `AndroidCodeExtensionsPanel.tsx` / `AndroidCodeJsBridge.kt` / `MainActivity.kt` - co the xung dot chu khong ngu nghia, giai quyet khi merge.
2. Chuyen 2 chuoi cu nhac Termux/LocalPack sang source set sideload (xem muc 6).
3. Cap nhat `.agent/tasks.yaml` P2-09 (khong duoc phep sua o day).

## 9. NEEDS_DEVICE

Khong cai APK nao len thiet bi, khong dung adb (khong co log cai/go). Chua kiem tren `emulator-5554`: hien thi thuc te man Runtime Environments / Storage, dialog xac nhan, banner, bo cuc 2 flavor. Can chup man hinh tren emulator-5554 de dong NEEDS_DEVICE.

## 9. Bổ sung C7 - kiểm UI trên emulator-5554 (androidTest)

Nhánh swarm/ui. Máy: emulator-5554 (androidcode_api35 AVD, Android 15). Không dùng emulator-5580.

- Test: android/app/src/androidTestSideload/.../RuntimeSettingsSideloadUiTest.kt và android/app/src/androidTestPlay/.../RuntimeSettingsPlayUiTest.kt (dùng chung helper trong android/app/src/androidTest/.../ui/).
- ĐỎ trước: ui-sideload-red.log, EXIT_CODE=1, assertion "AVF must be Unavailable, got: AVF Linux|Needs setup|..." (daemon cũ mirror status của backend).
- Sửa: rust/crates/ac-daemon/src/runtime_settings.rs: AVF luôn unavailable với lý do "AVF Linux: hoãn v1 — Tầng 3 SSH thay thế" (C1); bỏ CloudSandbox khỏi PLAY_KINDS và SIDELOAD_KINDS (C6). Test Rust p2_09 cập nhật theo C1 (kỳ vọng cũ mirror status bị D-021 thay thế, không phải nới lỏng): rust-red.log (EXIT_CODE=101 ), rust-green.log (test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.08s EXIT_CODE=0 ).
- Build lại libandroidcode.so x86_64 (jni-rebuild-x86_64.log, EXIT_CODE=0, script build-jni-x86_64.ps1). jniLibs không commit.
- XANH sideload: raw/ui-sideload-green.log EXIT_CODE=0, raw/ui-sideload-green-result.xml tests=1 failures=0. Ảnh screens/p2-09-sideload-runtime-environments.png: PRoot Unavailable, AVF Unavailable + lý do hoãn v1, không có dòng Cloud, Local pack Needs setup.
- XANH play: raw/ui-play.log EXIT_CODE=0, raw/ui-play-result.xml tests=1 failures=0. Ảnh screens/p2-09-play-runtime-environments.png: chỉ Instant, AVF, Remote SSH; PRoot/LocalPack/Termux/Cloud vắng.
- Ảnh chụp bằng adb -s emulator-5554 exec-out screencap -p qua ui-shot-watcher.ps1.
- Cờ còn lại: Storage/banner Phantom Killer chưa có test UI trên thiết bị trong lượt này (ngoài phạm vi yêu cầu C7 cho Runtime settings).
- Đề xuất decision: ghi nhận C1/C6 đã thực thi ở tầng daemon (không chỉ UI); test mirror-status AVF cũ bị thay thế.
