# Rebuild libandroidcode.so (x86_64 only, emulator-5554) after the runtime_settings.rs fix. Command per .agent/COMMANDS.md section 2.
$ErrorActionPreference = 'Continue'
$wt = 'D:\VibeCodeProject\AndroidCode\.worktrees\swarm-ui'
$env:GRADLE_USER_HOME = 'D:/Android/GradleHome'
$env:ANDROID_HOME = 'D:/Android/Sdk'
$env:ANDROID_NDK_HOME = 'D:/Android/Sdk/ndk/28.2.13676358'
$env:CARGO_BUILD_JOBS = '2'
$env:CARGO_TARGET_DIR = 'C:/Users/User/.cache/ac-target-swarm-ui'
$env:CARGO_TARGET_X86_64_LINUX_ANDROID_RUSTFLAGS = '-C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-z,common-page-size=16384'
Set-Location "$wt\rust"
cargo ndk --platform 28 -t x86_64 -o ..\android\app\src\main\jniLibs build --release --package ac-android-jni
$code = $LASTEXITCODE
Write-Output "EXIT_CODE=$code"
Get-Item ..\android\app\src\main\jniLibs\x86_64\libandroidcode.so | Select-Object FullName, Length, LastWriteTime | Format-List
exit $code
