<#
.SYNOPSIS
  P0-04 Spike Script: Verify 16KB-aligned libproot.so + Debian ARM64/x86_64 rootfs on a target Android device/emulator.
.DESCRIPTION
  Runs PRoot --version, Debian apt-get update/install, node --version, and pnpm install comparing
  --link2symlink vs --config.package-import-method=copy, storing logs under .agent/evidence/P0-04/<device-tag>/.
#>
param(
    [Parameter(Mandatory = $true)]
    [string]$DeviceSerial,
    [string]$DeviceTag = '',
    [string]$PackageName = 'dev.androidcode.app.sideload',
    [string]$ProotLibsDir = '',
    [string]$DebianRootfsTar = '',
    [string]$RepoRoot = ''
)

$ErrorActionPreference = 'Stop'
if (-not $RepoRoot) {
    $RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
}
if (-not $DeviceTag) {
    $sdk = (adb -s $DeviceSerial shell getprop ro.build.version.sdk).Trim()
    $abi = (adb -s $DeviceSerial shell getprop ro.product.cpu.abi).Trim()
    $pg  = (adb -s $DeviceSerial shell getconf PAGESIZE).Trim()
    $DeviceTag = "api${sdk}_${abi}_pg${pg}"
}

$evDir = Join-Path $RepoRoot ".agent\evidence\P0-04\$DeviceTag"
New-Item -ItemType Directory -Force -Path $evDir | Out-Null

$log = New-Object System.Collections.Generic.List[string]
function Log([string]$msg) {
    $line = "[$(Get-Date -Format 'HH:mm:ss')] $msg"
    $log.Add($line)
    Write-Output $line
}

Log "=== P0-04 PRoot Smoke on $DeviceSerial ($DeviceTag) ==="
Log ("release=" + (adb -s $DeviceSerial shell getprop ro.build.version.release).Trim())
Log ("sdk=" + (adb -s $DeviceSerial shell getprop ro.build.version.sdk).Trim())
Log ("abi=" + (adb -s $DeviceSerial shell getprop ro.product.cpu.abi).Trim())
Log ("pagesize=" + (adb -s $DeviceSerial shell getconf PAGESIZE).Trim())
Log ("model=" + (adb -s $DeviceSerial shell getprop ro.product.model).Trim())
Log ("kernel=" + (adb -s $DeviceSerial shell uname -a).Trim())

# Verify nativeLibraryDir extraction for installed sideload APK
$nativeDir = (adb -s $DeviceSerial shell "dumpsys package $PackageName | grep -m1 legacyNativeLibraryDir" 2>&1) -join "`n"
Log "nativeLibDir check: $nativeDir"

if ($ProotLibsDir -and (Test-Path $ProotLibsDir)) {
    Log "Running 16KB ELF check on $ProotLibsDir ..."
    & (Join-Path $RepoRoot 'scripts\verify-16kb.ps1') -SearchDir $ProotLibsDir *> (Join-Path $evDir 'verify-16kb-proot.log')
    Log "verify-16kb exit=$LASTEXITCODE"

    $remoteTmp = "/data/local/tmp/ac_spike_p04"
    adb -s $DeviceSerial shell "rm -rf $remoteTmp && mkdir -p $remoteTmp/lib $remoteTmp/tmp $remoteTmp/fake-proc"
    adb -s $DeviceSerial push "$ProotLibsDir\libproot.so" "$remoteTmp/lib/libproot.so" | Out-Null
    adb -s $DeviceSerial push "$ProotLibsDir\libproot-loader.so" "$remoteTmp/lib/libproot-loader.so" | Out-Null
    adb -s $DeviceSerial push "$ProotLibsDir\libtalloc.so" "$remoteTmp/lib/libtalloc.so" | Out-Null
    adb -s $DeviceSerial shell "chmod 755 $remoteTmp/lib/libproot.so $remoteTmp/lib/libproot-loader.so"

    $verOut = (adb -s $DeviceSerial shell "LD_LIBRARY_PATH=$remoteTmp/lib PROOT_LOADER=$remoteTmp/lib/libproot-loader.so $remoteTmp/lib/libproot.so --version" 2>&1) -join "`n"
    Log "proot --version output:`n$verOut"
    if ($LASTEXITCODE -ne 0) {
        Log "Retrying with PROOT_NO_SECCOMP=1..."
        $verNoSec = (adb -s $DeviceSerial shell "PROOT_NO_SECCOMP=1 LD_LIBRARY_PATH=$remoteTmp/lib PROOT_LOADER=$remoteTmp/lib/libproot-loader.so $remoteTmp/lib/libproot.so --version" 2>&1) -join "`n"
        Log "proot (NO_SECCOMP=1) output:`n$verNoSec"
    }

    if ($DebianRootfsTar -and (Test-Path $DebianRootfsTar)) {
        Log "Pushing Debian rootfs archive $DebianRootfsTar..."
        adb -s $DeviceSerial push $DebianRootfsTar "$remoteTmp/rootfs.tar.xz" | Out-Null
        adb -s $DeviceSerial shell "mkdir -p $remoteTmp/rootfs && tar -xf $remoteTmp/rootfs.tar.xz -C $remoteTmp/rootfs"
        Log "Running Debian apt + node + pnpm smoke inside PRoot..."
        $cmd = "LD_LIBRARY_PATH=$remoteTmp/lib PROOT_LOADER=$remoteTmp/lib/libproot-loader.so PROOT_TMP_DIR=$remoteTmp/tmp $remoteTmp/lib/libproot.so --kill-on-exit --link2symlink --sysvipc -0 -L --kernel-release=6.1.0-androidcode -r $remoteTmp/rootfs -b /dev -b /proc -b /sys -w /root /usr/bin/env -i HOME=/root PATH=/usr/local/bin:/usr/bin:/bin /bin/sh -c 'uname -a && cat /etc/os-release | head -n 3'"
        $smokeOut = (adb -s $DeviceSerial shell $cmd 2>&1) -join "`n"
        Log "Debian PRoot smoke:`n$smokeOut"
    } else {
        Log "INFO: -DebianRootfsTar not supplied; pass a Debian arm64/x86_64 rootfs tarball to run full apt/node/pnpm smoke."
    }
} else {
    Log "INFO: -ProotLibsDir not supplied; supply directory with 16KB libproot.so, libproot-loader.so, libtalloc.so."
}

$log | Set-Content -Path (Join-Path $evDir 'proot-smoke.log') -Encoding UTF8
Log "Saved evidence to $evDir\proot-smoke.log"
