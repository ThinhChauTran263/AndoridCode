<#
.SYNOPSIS
  P0-05 Spike Script: Verify AVF Linux Terminal VM SSH reachability & Docker-in-VM on Pixel Android 15/16/17.
.DESCRIPTION
  Checks whether a non-privileged app (no MANAGE_VIRTUAL_MACHINE) can reach 127.0.0.1:2222 inside the
  AVF Debian VM after the user enables Linux development environment and installs openssh-server.
#>
param(
    [Parameter(Mandatory = $true)]
    [string]$DeviceSerial,
    [int]$SshPort = 2222,
    [string]$VmUser = 'droid',
    [string]$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
)

$ErrorActionPreference = 'Stop'
$evDir = Join-Path $RepoRoot ".agent\evidence\P0-05"
New-Item -ItemType Directory -Force -Path $evDir | Out-Null

$log = New-Object System.Collections.Generic.List[string]
function Log([string]$msg) {
    $line = "[$(Get-Date -Format 'HH:mm:ss')] $msg"
    $log.Add($line)
    Write-Output $line
}

Log "=== P0-05 AVF Linux Terminal PoC on $DeviceSerial ==="
Log ("model=" + (adb -s $DeviceSerial shell getprop ro.product.model).Trim())
Log ("release=" + (adb -s $DeviceSerial shell getprop ro.build.version.release).Trim())
Log ("sdk=" + (adb -s $DeviceSerial shell getprop ro.build.version.sdk).Trim())

# Check if AVF Linux Terminal package is installed on device
$termPkgs = (adb -s $DeviceSerial shell "pm list packages | grep -iE 'virtualization|terminal|ferrochrome'" 2>&1) -join "`n"
Log "AVF/Terminal packages:`n$termPkgs"

# Forward local PC port -> device 127.0.0.1:$SshPort to verify TCP reachability from non-privileged host side
adb -s $DeviceSerial forward "tcp:$SshPort" "tcp:$SshPort" | Out-Null
try {
    $tcp = New-Object System.Net.Sockets.TcpClient
    $async = $tcp.BeginConnect("127.0.0.1", $SshPort, $null, $null)
    $connected = $async.AsyncWaitHandle.WaitOne(2000, $false)
    if ($connected -and $tcp.Connected) {
        $stream = $tcp.GetStream()
        $stream.ReadTimeout = 2000
        $buf = New-Object byte[] 128
        $n = $stream.Read($buf, 0, $buf.Length)
        $banner = [System.Text.Encoding]::ASCII.GetString($buf, 0, $n).Trim()
        Log "PASS: TCP 127.0.0.1:$SshPort reachable; SSH banner = '$banner'"
    } else {
        Log "UNREACHABLE: TCP 127.0.0.1:$SshPort did not respond within 2s (verify VM sshd + Terminal port forwarding)."
    }
    $tcp.Close()
} catch {
    Log "ERROR connecting to 127.0.0.1:${SshPort}: $($_.Exception.Message)"
} finally {
    adb -s $DeviceSerial forward --remove "tcp:$SshPort" 2>$null | Out-Null
}

Log "NOTE: Inside AVF VM, also run: uname -r && docker run --rm hello-world && record output for HG-2 Go/No-go."
$log | Set-Content -Path (Join-Path $evDir 'avf-poc.log') -Encoding UTF8
Log "Saved evidence to $evDir\avf-poc.log"
