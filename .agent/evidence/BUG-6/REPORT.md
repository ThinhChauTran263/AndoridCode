# BUG-6 (S1) - verify-16kb.ps1 chi quet 4 file jniLibs

Nhanh: swarm/bug67 (worktree .worktrees/swarm-bug67). Ngay: 2026-12-17.

## Viec da lam
- Doc script cu: chi quet `-SearchDir` (mac dinh `android/app/src/main/jniLibs`), khong biet APK, khong kiem zip-align, bo qua im lang khi thu muc khong ton tai.
- Viet test TRUOC: `scripts/tests/test-verify-16kb.ps1` (14 case, tao ELF64/ELF32 mau va APK mau trong thu muc temp). Chay tren script cu: 14 case, 6 failure (exit 1). Log: `before-tests.log`.
- Sua `scripts/verify-16kb.ps1`: them `-ApkPath a.apk[,b.apk]`. Parser ELF + zip tu viet trong script (khong can llvm-readelf/zipalign). Moi `.so` trong APK (ke ca thu vien ben thu ba) phai la ELF hop le, co >=1 PT_LOAD, moi PT_LOAD `p_align` la boi so cua 0x4000. Moi `.so` stored (khong nen) phai co data offset trong zip chia het 16384. APK khong co `.so`, APK thieu, APK hong, `-SearchDir` ro rang nhung rong/khong ton tai deu FAIL. `-NdkHome` giu lai chi de tuong thich nguoc.
- Sau sua: test 14 case, 0 failure (exit 0). Log: `after-tests.log`.

## Lenh va exit code
| Lenh | Exit | Log |
|---|---|---|
| `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/tests/test-verify-16kb.ps1` (script cu) | 1 (6/14 do) | before-tests.log |
| cung lenh, script moi | 0 (14/14) | after-tests.log |
| `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/verify-16kb.ps1 -ApkPath .agent/tmp/apk/app-sideload-debug.apk,.agent/tmp/apk/app-play-debug.apk` | 0 | after.log |

before.log: script cu chay tren worktree nay chi in INFO bo qua vi `jniLibs` khong ton tai (exit 0) tuc la khong kiem gi, dung la loi cua BUG-6.

## Ket qua tren APK that
APK debug sideload va play (copy tu build cua runtime-4-tier vao `.agent/tmp/apk`, khong commit). Moi APK co 6 `.so` (3 thu vien x 2 ABI arm64-v8a, x86_64): `libandroidcode.so`, `libandroidcode_pty_helper.so`, `libandroidx.graphics.path.so` (ben thu ba). Ca 12 binary: LOAD p_align = 0x4000 (3-4 LOAD moi file), PASS. Xac nhan doc lap: `zipalign -c -P 16 -v 4` tren ca hai APK deu `Verification succesful` (`zipalign-16-sideload.log`, `zipalign-16-play.log`), va quet thu cong bang readelf (`manual-scan-raw.log`) cung ra 0x4000.

## Nguyen nhan goc
Khong co `.so` nao duoi 16 KB trong 2 APK hien tai nen khong can sua build flag hay nang phien ban thu vien. Loi chi nam o script (quet thieu), da sua. Ghi nhan: `libandroidx.graphics.path.so` den tu androidx.graphics; neu nang phien ban thi script moi se tu bat neu no thoi 16 KB.

## Con lai / co
- Chua chay tren APK release (chi debug). APK release can chay lai bang cung lenh.
- zip64 khong ho tro (APK thuong khong dung); gap thi FAIL ro rang, khong bo qua.
- Chua chay tren thiet bi 16 KB that (ngoai pham vi nhiem vu).

## Dong lenh de agent chinh them vao G-FULL (khong sua gfull-final.sh)
Gia su `$wt` la duong dan worktree:
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File "$wt\scripts\verify-16kb.ps1" -ApkPath "$wt\android\app\build\outputs\apk\sideload\debug\app-sideload-debug.apk,$wt\android\app\build\outputs\apk\play\debug\app-play-debug.apk"
powershell -NoProfile -ExecutionPolicy Bypass -File "$wt\scripts\tests\test-verify-16kb.ps1"
```
PASS/FAIL theo exit code (0 = PASS).

## De xuat noi dung decision (cho agent chinh ghi vao DECISIONS.md)
"BUG-6 dong: verify-16kb.ps1 quet moi .so trong APK sideload/play (p_align LOAD >= 0x4000, zip-align 16 KB cho .so stored), parser noi bo, co 14 test; 12/12 ELF cua 2 APK debug dat; khong can sua build flag. G-FULL phai goi voi -ApkPath ca hai APK."
