# BUG-7 (S2) - check-invariants.ps1 FAIL tai TermuxRunCommandBridge.kt:28

Nhanh: swarm/bug67 (worktree .worktrees/swarm-bug67). Ngay: 2026-12-17.

## Nguyen nhan
Luat PRINCIPLE-VI-PREFIX cam moi chuoi `/data/data/com.termux`. Hang `DEFAULT_PREFIX` trong bridge Termux la prefix cua ung dung Termux (khong phai prefix cua app AndroidCode), nen luat bat nham. `before.log` co 5 violation, khong chi 1: ngoai Kotlin:28 con `rust/crates/ac-backend/src/termux/mod.rs` dong 40, 41, 44 (cung la hang so prefix/home/projects cua Termux) va 1 violation PRINCIPLE-IV-ISOLATION o `scripts/zcode-parity-audit-report.json:3` (`upstreamPath` la van ban nguon goc do tool sinh ra).

## Viec da lam
- Viet test TRUOC: `scripts/tests/test-check-invariants.ps1` (12 case, tao repo gia trong temp, goi `check-invariants.ps1 -RepoRoot`). Tren script cu: 8/12 do (exit 1). Log: `before-tests.log`.
- Sua `scripts/check-invariants.ps1`: them mang `$allowlist` HEP ngay trong script, moi muc gom Rule + File (duong dan tuong doi) + Line (regex khop dung dong, phan biet hoa thuong) + Prev (tuy chon, regex dong truoc) + Reason (ghi chu ly do). 5 muc: 1 dong Kotlin, 3 hang Rust (prefix, home, dong gia tri cua PROJECTS_ROOT co kiem dong truoc), 1 dong `upstreamPath` cua report json. Luat KHONG bi tat: cung chuoi o file khac, o ban play cua bridge, hoac duong dan com.termux khac trong chinh file duoc cho phep deu van bi bat. Luat `/data/data/<app>` that van bat (xem test).
- Sua kem: `Get-Content` boc `@()` de file 1 dong khong bi duyet tung ky tu.
- Sau sua: test 12/12 xanh. `check-invariants.ps1` tren repo that: `PASS ... scanned 580 files -- 0 violations` (exit 0).

## Lenh va exit code
| Lenh | Exit | Log |
|---|---|---|
| `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/tests/test-check-invariants.ps1` (script cu) | 1 (8/12 do) | before-tests.log |
| cung lenh, script moi | 0 (12/12) | after-tests.log |
| `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/check-invariants.ps1` (script cu) | 1 | before.log |
| cung lenh, script moi | 0 | after.log |
| `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/check-play-compliance.ps1 -RepoRoot <wt> -ApkPath .agent/tmp/apk/app-play-debug.apk` | 0 (6 native libs, 0 violations) | play-compliance.log |
| `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/check-anti-fake.ps1 -RepoRoot <wt> -BaseRef bots` | 0 (247 file, 0 violations) | anti-fake.log |

Lan chay check-play-compliance dau tien FAIL (I-1-BUILDCONFIG-MISSING) vi worktree moi chua co `BuildConfig.java` sinh ra. Day la thieu artifact moi truong, khong phai vi pham. Da chay `gradlew --max-workers=2 :app:generatePlayDebugBuildConfig` (exit 0, `gen-buildconfig.log`) roi chay lai, exit 0. Luu y: log play-compliance.log chi giu lan chay cuoi.

## Con lai / co
- Allowlist gan voi so dong/mau hien tai: neu doi ten hang so hoac dinh dang dong thi phai cap nhat muc tuong ung (se FAIL ro rang, khong im lang).
- Chua kiem chung `-BaseRef bots` co dong nhat voi gia tri G-FULL dang dung; lay theo `.agent/COMMANDS.md` muc 5.

## Dong lenh de agent chinh them vao G-FULL (khong sua gfull-final.sh)
Gia su `$wt` la duong dan worktree:
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File "$wt\scripts\check-invariants.ps1"
powershell -NoProfile -ExecutionPolicy Bypass -File "$wt\scripts\tests\test-check-invariants.ps1"
```
PASS/FAIL theo exit code (0 = PASS).

## De xuat noi dung decision (cho agent chinh ghi vao DECISIONS.md)
"BUG-7 dong: check-invariants.ps1 co allowlist hep (rule+file+mau dong+ly do) cho cac hang so prefix cua Termux (TermuxRunCommandBridge.kt, termux/mod.rs) va dong upstreamPath cua zcode-parity-audit-report.json; luat PRINCIPLE-VI-PREFIX va PRINCIPLE-IV-ISOLATION van bat o moi cho khac; 12 test chung minh. G-FULL them check-invariants.ps1 va 2 script test."
