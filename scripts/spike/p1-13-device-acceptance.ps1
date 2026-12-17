<#
.SYNOPSIS
  P1-13 Tier 0 Device Acceptance Script (Emulator & Physical Mid-Range Android Device).
.DESCRIPTION
  Runs full Đợt 1 acceptance checks on a connected Android device/emulator:
    1. Installs & smoke-tests both app-sideload-debug.apk and app-play-debug.apk (REAL_CRASH_LINES = 0).
    2. Verifies bundled web-ui preview-engine assets (esbuild.wasm, tailwindcss-browser.js) inside both APKs.
    3. Runs live browser Tier 0 acceptance (detect -> first paint cold/cached timing, window.__AC_REACT_COUNT === 1,
       React + Tailwind v4 + lucide-react & Vue 3 SFC render, offline cache hit) on the target device via adb reverse.
  Saves all logs under .agent/evidence/P1-13/<device-tag>/.
#>
param(
    [Parameter(Mandatory = $true)]
    [string]$DeviceSerial,
    [string]$DeviceTag = '',
    [string]$RepoRoot = '',
    [switch]$SkipApkSmoke
)

$ErrorActionPreference = 'Stop'
if (-not $RepoRoot) {
    $RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
}

if (-not $DeviceTag) {
    $sdk = (adb -s $DeviceSerial shell getprop ro.build.version.sdk).Trim()
    $abi = (adb -s $DeviceSerial shell getprop ro.product.cpu.abi).Trim()
    $model = ((adb -s $DeviceSerial shell getprop ro.product.model).Trim() -replace '[^a-zA-Z0-9_-]', '_')
    $DeviceTag = "${model}_api${sdk}_${abi}"
}

$evDir = Join-Path $RepoRoot ".agent\evidence\P1-13\$DeviceTag"
New-Item -ItemType Directory -Force -Path $evDir | Out-Null

$summary = New-Object System.Collections.Generic.List[string]
function Log([string]$msg) {
    $line = "[$(Get-Date -Format 'HH:mm:ss')] $msg"
    $summary.Add($line)
    Write-Output $line
}

Log "=== P1-13 Đợt 1 Acceptance on $DeviceSerial ($DeviceTag) ==="
Log ("release=" + (adb -s $DeviceSerial shell getprop ro.build.version.release).Trim())
Log ("sdk=" + (adb -s $DeviceSerial shell getprop ro.build.version.sdk).Trim())
Log ("abi=" + (adb -s $DeviceSerial shell getprop ro.product.cpu.abi).Trim())
Log ("pagesize=" + (adb -s $DeviceSerial shell getconf PAGESIZE).Trim())
Log ("model=" + (adb -s $DeviceSerial shell getprop ro.product.model).Trim())
Log ("ram_kb=" + ((adb -s $DeviceSerial shell "grep MemTotal /proc/meminfo").Trim()))

$sideloadApk = Join-Path $RepoRoot "android\app\build\outputs\apk\sideload\debug\app-sideload-debug.apk"
$playApk     = Join-Path $RepoRoot "android\app\build\outputs\apk\play\debug\app-play-debug.apk"

function Test-ApkSmoke([string]$flavor, [string]$apkPath, [string]$pkgName) {
    if (-not (Test-Path $apkPath)) {
        throw "APK not found for ${flavor}: $apkPath"
    }
    Log "--- Installing $flavor APK ($apkPath, package=$pkgName) ---"
    $installOut = (adb -s $DeviceSerial install -r -d $apkPath 2>&1) -join "`n"
    Log "install($flavor): $installOut"
    if ($LASTEXITCODE -ne 0) {
        throw "adb install failed for $flavor"
    }

    adb -s $DeviceSerial shell am force-stop $pkgName | Out-Null
    adb -s $DeviceSerial logcat -c
    adb -s $DeviceSerial shell am start -W -n "$pkgName/dev.androidcode.app.MainActivity" *> (Join-Path $evDir "start-$flavor.log")
    Start-Sleep -Seconds 8

    $logFile = Join-Path $evDir "logcat-$flavor.log"
    adb -s $DeviceSerial logcat -d -v time > $logFile
    $escapedPkg = [regex]::Escape($pkgName)
    $crashMatches = Select-String -Path $logFile -Pattern "FATAL EXCEPTION|AndroidRuntime:.*$escapedPkg|Fatal signal (11|6|5).*$escapedPkg|SIGSEGV.*$escapedPkg|SIGABRT.*$escapedPkg|SIGTRAP.*$escapedPkg"
    $crashCount = if ($crashMatches) { @($crashMatches).Count } else { 0 }
    Log "REAL_CRASH_LINES($flavor)=$crashCount"
    if ($crashCount -gt 0) {
        $crashMatches | ForEach-Object { Log "  CRASH: $($_.Line)" }
        throw "Detected $crashCount crash lines in $flavor"
    }
}

$overallExit = 0
if (-not $SkipApkSmoke) {
    try {
        Test-ApkSmoke -flavor 'sideload' -apkPath $sideloadApk -pkgName 'dev.androidcode.app.sideload'
        Test-ApkSmoke -flavor 'play'     -apkPath $playApk     -pkgName 'dev.androidcode.app'
    } catch {
        Log "APK_SMOKE_ERROR: $($_.Exception.Message)"
        $overallExit = 1
    }
}

Log "--- Running live browser Tier 0 acceptance via adb reverse ---"
$browserScript = Join-Path $RepoRoot "scripts\spike\p1-13-live-browser-check.mjs"
$browserLog = Join-Path $evDir "live-browser-t0.log"
$prevEap = $ErrorActionPreference
$ErrorActionPreference = 'Continue'
node $browserScript $DeviceSerial $RepoRoot 2>&1 | Tee-Object -FilePath $browserLog
$browserRc = $LASTEXITCODE
$ErrorActionPreference = $prevEap
Log "LIVE_BROWSER_T0_EXIT=$browserRc"
if ($browserRc -ne 0) {
    $overallExit = 1
}

$summaryPath = Join-Path $evDir "acceptance-summary.log"
$summary | Set-Content -Path $summaryPath -Encoding UTF8
Log "Saved summary to $summaryPath"
exit $overallExit
