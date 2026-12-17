# Verified Build, Test & Lint Commands (P0-02)

> Toàn bộ lệnh dưới đây đã được chạy xác minh thực tế trên worktree `D:\VibeCodeProject\AndroidCode\.worktrees\runtime-4-tier` (nhánh `runtime-4-tier`, rẽ từ `bots` @ `e164df20`). Bằng chứng log: `.agent/evidence/P0-02/`.

## Biến môi trường bắt buộc (Windows PowerShell 5.1)

```powershell
$wt = "D:\VibeCodeProject\AndroidCode\.worktrees\runtime-4-tier"
$env:JAVA_HOME = "C:\Program Files\Java\jdk-21"
$env:PATH = "$env:JAVA_HOME\bin;$env:PATH"
$env:ANDROID_HOME = "D:\Android\Sdk"
$env:ANDROID_SDK_ROOT = "D:\Android\Sdk"
$env:ANDROID_NDK_HOME = "D:\Android\Sdk\ndk\28.2.13676358"
```

## 1. Rust Host (Format / Clippy / Test)

- **Cổng hồi quy rustfmt (FIX-1 / D-006) — BẮT BUỘC trong G-FAST & G-FULL:**
  ```powershell
  powershell -NoProfile -ExecutionPolicy Bypass -File "$wt\scripts\check-fmt-regressions.ps1"   # exit 0 = không có drift mới so với e164df20
  ```
  Lưu ý: `rustfmt --check` qua stdin luôn exit 0 kể cả có diff — phải đếm dòng `Diff in`. `cargo fmt -p <crate> -- --check` vẫn đỏ ở ac-tools/ac-zcode-bridge/ac-pty do B-02 (file nhánh chưa chạm), không dùng làm tiêu chí PASS.

- **Format check (crate bị sửa — tránh nhiễu từ format drift có sẵn ở crate khác):**
  ```powershell
  cargo fmt --manifest-path "$wt\rust\Cargo.toml" -p <crate> -- --check
  # Toàn workspace (baseline đang có drift có sẵn, xem DISCREPANCIES.md §3):
  cargo fmt --manifest-path "$wt\rust\Cargo.toml" --all -- --check
  ```
- **Clippy `-D warnings` trên crate bị sửa:**
  ```powershell
  cargo clippy --manifest-path "$wt\rust\Cargo.toml" -p <crate> --lib -- -D warnings
  # Verified PASS (exit 0) tại baseline cho: ac-backend, ac-tools, ac-zcode-bridge, ac-pty
  # Lưu ý: ac-agent có sẵn 3 warning clippy::type_complexity; ac-ported-economizer test có sẵn expect_used
  ```
- **Unit & integration tests theo crate:**
  ```powershell
  cargo test --manifest-path "$wt\rust\Cargo.toml" -p <crate>
  ```
- **Toàn workspace Rust (không dừng sớm):**
  ```powershell
  cargo test --manifest-path "$wt\rust\Cargo.toml" --workspace --no-fail-fast
  # Baseline: 519 passed, 1 pre-existing FAIL (ac-agent::production_features_tests::mcp_live_discovery_schema_injection_execution_and_health_diagnostics)
  ```

## 2. Rust Android Cross-Compile (16 KB Aligned — `arm64-v8a` & `x86_64`)

```powershell
Push-Location "$wt\rust"
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS = '-C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-z,common-page-size=16384'
$env:CARGO_TARGET_X86_64_LINUX_ANDROID_RUSTFLAGS  = '-C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-z,common-page-size=16384'

cargo ndk --platform 28 -t arm64-v8a -t x86_64 `
  -o ..\android\app\src\main\jniLibs `
  build --release --package ac-android-jni

cargo ndk --platform 28 -t arm64-v8a -t x86_64 `
  build --release --package ac-pty-helper

New-Item -ItemType Directory -Force -Path ..\android\app\src\main\jniLibs\arm64-v8a, ..\android\app\src\main\jniLibs\x86_64 | Out-Null
Copy-Item target\aarch64-linux-android\release\ac-pty-helper ..\android\app\src\main\jniLibs\arm64-v8a\libandroidcode_pty_helper.so -Force
Copy-Item target\x86_64-linux-android\release\ac-pty-helper ..\android\app\src\main\jniLibs\x86_64\libandroidcode_pty_helper.so -Force
Pop-Location
# Baseline: exit 0 cả 2 target
```

## 3. Web UI (`pnpm` + Vite + Vitest)

```powershell
Push-Location "$wt\web-ui"
pnpm install --frozen-lockfile                                  # exit 0
pnpm build                                                      # exit 0 (sync vào web-ui/dist -> android assets/ui)
# Package mới thêm (vd. @androidcode/preview-engine):
pnpm --filter @androidcode/preview-engine typecheck
pnpm --filter @androidcode/preview-engine test
Pop-Location
# Ghi chú baseline: `pnpm typecheck` toàn android-shell có sẵn lỗi TS ở @zcode/rpc & @zcode/ui (DISCREPANCIES.md §3)
```

## 4. Android Gradle (Unit Test + Dual-Flavor APK)

```powershell
Push-Location "$wt\android"
.\gradlew.bat --no-daemon testSideloadDebugUnitTest testPlayDebugUnitTest assembleSideloadDebug assemblePlayDebug
Pop-Location
# Baseline: exit 0
# Output APKs:
#   android\app\build\outputs\apk\sideload\debug\app-sideload-debug.apk
#   android\app\build\outputs\apk\play\debug\app-play-debug.apk
```

## 5. Cổng 16 KB, Play Compliance & Anti-Fake / Secret Scan

```powershell
# 16 KB ELF LOAD alignment (PASS 4/4 ELF tại baseline):
powershell -NoProfile -ExecutionPolicy Bypass -File "$wt\scripts\verify-16kb.ps1" -SearchDir "$wt\android\app\src\main\jniLibs"

# BUG-6: quet MOI .so trong APK sideload + play (p_align LOAD >= 0x4000, zip-align 16 KB). Bat buoc trong G-FULL sau khi build APK:
powershell -NoProfile -ExecutionPolicy Bypass -File "$wt\scripts\verify-16kb.ps1" -ApkPath "$wt\android\app\build\outputs\apk\sideload\debug\app-sideload-debug.apk,$wt\android\app\build\outputs\apk\play\debug\app-play-debug.apk"

# BUG-7: invariants (allowlist hep cho prefix Termux) + test cua 2 script tren (moi cai exit 0):
powershell -NoProfile -ExecutionPolicy Bypass -File "$wt\scripts\check-invariants.ps1"
powershell -NoProfile -ExecutionPolicy Bypass -File "$wt\scripts\tests\test-check-invariants.ps1"
powershell -NoProfile -ExecutionPolicy Bypass -File "$wt\scripts\tests\test-verify-16kb.ps1"

# Play compliance + anti-fake/secret scan (tạo ở P0-03):
powershell -NoProfile -ExecutionPolicy Bypass -File "$wt\scripts\check-play-compliance.ps1" -ApkPath "$wt\android\app\build\outputs\apk\play\debug\app-play-debug.apk"
powershell -NoProfile -ExecutionPolicy Bypass -File "$wt\scripts\check-anti-fake.ps1" -RepoRoot $wt -BaseRef "bots"
```

## 6. Emulator Smoke (`emulator-5554`)

```powershell
adb -s emulator-5554 install -r "$wt\android\app\build\outputs\apk\sideload\debug\app-sideload-debug.apk"
adb -s emulator-5554 logcat -c
adb -s emulator-5554 shell am start -n dev.androidcode.app/.MainActivity
# Kiểm tra REAL_CRASH_LINES = 0 trong logcat (FATAL EXCEPTION / AndroidRuntime / SIGSEGV / SIGABRT / SIGTRAP của dev.androidcode.app)
```
