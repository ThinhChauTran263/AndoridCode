param(
    [string]$AvdName = "androidcode_api35",
    [switch]$RebuildApk,
    [switch]$RestartEmulator
)

$ErrorActionPreference = "Stop"

$env:ANDROID_HOME = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { "D:\Android\Sdk" }
$env:ANDROID_AVD_HOME = if ($env:ANDROID_AVD_HOME) { $env:ANDROID_AVD_HOME } else { "D:\Android\Avd" }
$adb = Join-Path $env:ANDROID_HOME "platform-tools\adb.exe"
$emulator = Join-Path $env:ANDROID_HOME "emulator\emulator.exe"
$repoRoot = Split-Path -Parent $PSScriptRoot
$apk = Join-Path $repoRoot "android\app\build\outputs\apk\sideload\release\app-sideload-release-signed.apk"

if ($RebuildApk -or -not (Test-Path $apk)) {
    Write-Host "Building signed sideload release APK..." -ForegroundColor Cyan
    Push-Location (Join-Path $repoRoot "android")
    try {
        $env:ANDROID_NDK_HOME = if ($env:ANDROID_NDK_HOME) { $env:ANDROID_NDK_HOME } else { "$env:ANDROID_HOME\ndk\28.2.13676358" }
        $env:GRADLE_USER_HOME = if ($env:GRADLE_USER_HOME) { $env:GRADLE_USER_HOME } else { "D:\Android\GradleHome" }
        & .\gradlew.bat :app:syncWebUiAssets :app:assembleSideloadRelease --console=plain
        if ($LASTEXITCODE -ne 0) { throw "Gradle build failed" }
        $bt = Get-ChildItem "$env:ANDROID_HOME\build-tools" | Sort-Object Name -Descending | Select-Object -First 1 -ExpandProperty FullName
        $dir = Split-Path -Parent $apk
        $unsigned = Join-Path $dir "app-sideload-release-unsigned.apk"
        $aligned  = Join-Path $dir "app-sideload-release-aligned.apk"
        & "$bt\zipalign.exe" -P 16 -f 4 $unsigned $aligned
        if ($LASTEXITCODE -ne 0) { throw "zipalign failed" }
        & "$bt\apksigner.bat" sign --ks "$HOME\.android\debug.keystore" --ks-pass pass:android --key-pass pass:android --out $apk $aligned
        if ($LASTEXITCODE -ne 0) { throw "apksigner failed" }
    } finally {
        Pop-Location
    }
}

$avdDir = Join-Path $env:ANDROID_AVD_HOME "$AvdName.avd"
$avdConfig = Join-Path $avdDir "config.ini"
if (Test-Path $avdConfig) {
    $rawCfg = Get-Content $avdConfig -Raw
    $desiredSettings = [ordered]@{
        'hw.keyboard'                          = 'yes'
        'hw.keyboard.lid'                      = 'no'
        'hw.keyboard.charmap'                  = 'qwerty2'
        'hw.gpu.enabled'                       = 'yes'
        'hw.gpu.mode'                          = 'host'
        'fastboot.forceColdBoot'               = 'yes'
        'fastboot.forceFastBoot'               = 'no'
        'fastboot.forceChosenSnapshotBoot'     = 'no'
        'firstboot.bootFromDownloadableSnapshot' = 'no'
        'firstboot.bootFromLocalSnapshot'      = 'no'
        'firstboot.saveToLocalSnapshot'        = 'no'
    }
    $changed = $false
    foreach ($key in $desiredSettings.Keys) {
        $val = $desiredSettings[$key]
        $escaped = [regex]::Escape($key)
        if ($rawCfg -match "(?m)^$escaped\s*=") {
            if ($rawCfg -notmatch "(?m)^$escaped\s*=\s*$([regex]::Escape($val))\s*$") {
                $rawCfg = $rawCfg -replace "(?m)^$escaped\s*=.*$", "$key = $val"
                $changed = $true
            }
        } else {
            $rawCfg = $rawCfg.TrimEnd() + "`r`n$key = $val`r`n"
            $changed = $true
        }
    }
    if ($changed) {
        Set-Content -Path $avdConfig -Value $rawCfg -NoNewline
        Write-Host "Updated AVD config (cold-boot, host GPU, PC keyboard) in $avdConfig" -ForegroundColor Cyan
    }
    $qbChoice = Join-Path $avdDir "quickbootChoice.ini"
    Set-Content -Path $qbChoice -Value "saveOnExit = false`r`n" -NoNewline
}

$existing = (& $adb devices | Where-Object { $_ -match "^emulator-\d+\s+device$" } | Select-Object -First 1)
if ($existing -and $RestartEmulator) {
    $oldSerial = ($existing -split "\s+")[0]
    Write-Host "Restarting emulator $oldSerial so updated AVD hardware keyboard config takes effect..." -ForegroundColor Yellow
    & $adb -s $oldSerial emu kill 2>$null
    for ($i = 0; $i -lt 30; $i++) {
        Start-Sleep -Seconds 1
        $stillUp = (& $adb devices | Where-Object { $_ -match "^$([regex]::Escape($oldSerial))\s+" })
        if (-not $stillUp) { break }
    }
    $existing = $null
}

if (-not $existing) {
    # Clean any stale lock/snapshot directories left by an earlier abnormal exit so WHPX/gfxstream never hangs
    foreach ($stale in @("hardware-qemu.ini.lock", "multiinstance.lock", "snapshots\default_boot")) {
        $stalePath = Join-Path $avdDir $stale
        if (Test-Path $stalePath) {
            Remove-Item $stalePath -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
    Write-Host "Starting Android Emulator ($AvdName)..." -ForegroundColor Cyan
    Start-Process -FilePath $emulator -ArgumentList "-avd", $AvdName, "-no-snapshot", "-gpu", "auto" -WindowStyle Normal
    Write-Host "Waiting for emulator to come online..."
    for ($i = 0; $i -lt 90; $i++) {
        $online = (& $adb devices | Where-Object { $_ -match "^emulator-\d+\s+device$" } | Select-Object -First 1)
        if ($online) {
            $existing = $online
            break
        }
        Start-Sleep -Seconds 2
    }
} else {
    $qemuIni = Join-Path $avdDir "hardware-qemu.ini"
    if (Test-Path $qemuIni) {
        $rawQemu = Get-Content $qemuIni -Raw
        if ($rawQemu -match '(?m)^hw\.keyboard\s*=\s*(false|no)\s*$' -or $rawQemu -match '(?m)^hw\.keyboard\.lid\s*=\s*(true|yes)\s*$') {
            Write-Host "[WARNING] Running emulator booted with hw.keyboard disabled in $qemuIni. Re-run with -RestartEmulator to enable physical PC keyboard typing." -ForegroundColor Yellow
        }
    }
}

if (-not $existing) {
    throw "Emulator did not come online in time."
}

$serial = ($existing -split "\s+")[0]
Write-Host "Waiting for Android boot completion on $serial..." -ForegroundColor Cyan
for ($i = 0; $i -lt 90; $i++) {
    $boot = (& $adb -s $serial shell getprop sys.boot_completed 2>$null | Out-String).Trim()
    if ($boot -eq "1") { break }
    Start-Sleep -Seconds 2
}
Start-Sleep -Seconds 2

# Ensure BOTH physical PC keyboard AND full Gboard on-screen QWERTY work simultaneously on API 35:
# 1. show_ime_with_hard_keyboard=1 prevents Android from suppressing Gboard when hw.keyboard=yes.
# 2. stylus_handwriting_enabled=0 prevents Android 15 emulator virtio_input_multi_touch stylus
#    detection from collapsing Gboard into a tiny floating 4-icon toolbar pill without QWERTY keys.
$prevShowIme = (& $adb -s $serial shell "settings get secure show_ime_with_hard_keyboard" 2>$null | Out-String).Trim()
$prevStylus = (& $adb -s $serial shell "settings get secure stylus_handwriting_enabled" 2>$null | Out-String).Trim()
& $adb -s $serial shell "settings put secure show_ime_with_hard_keyboard 1; settings put secure stylus_handwriting_enabled 0"
if ($prevShowIme -ne "1" -or $prevStylus -ne "0") {
    & $adb -s $serial shell "am force-stop com.google.android.inputmethod.latin" 2>$null
}
Write-Host "Configured Android IME for simultaneous PC keyboard + full Gboard QWERTY on $serial." -ForegroundColor Cyan

$pkgName = if ($apk -match '[\\/]play[\\/]|app-play-') { 'dev.androidcode.app' } else { 'dev.androidcode.app.sideload' }
Write-Host "Installing AndroidCode ($apk, pkg=$pkgName) on $serial..." -ForegroundColor Green
& $adb -s $serial install -r $apk
if ($LASTEXITCODE -ne 0) {
    & $adb -s $serial uninstall $pkgName 2>$null
    & $adb -s $serial install $apk
    if ($LASTEXITCODE -ne 0) { throw "APK install failed" }
}

& $adb -s $serial shell "wm size reset; wm density reset; input keyevent 82; wm dismiss-keyguard; am force-stop $pkgName; am start -n $pkgName/dev.androidcode.app.MainActivity"
Write-Host "AndroidCode is now running on $serial!" -ForegroundColor Green
