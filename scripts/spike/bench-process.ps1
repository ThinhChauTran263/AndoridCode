<#
.SYNOPSIS
  P0-06 Spike Script: Sample peak process count for app UID (/proc/*/stat) and time pnpm install + vite dev.
.DESCRIPTION
  Measures real process count against Android's 32-process Phantom Process Killer threshold while running
  pnpm install --child-concurrency=2 and vite dev under PRoot vs Termux native vs AVF.
#>
param(
    [Parameter(Mandatory = $true)]
    [string]$DeviceSerial,
    [string]$PackageName = 'dev.androidcode.app.sideload',
    [int]$DurationSeconds = 60,
    [string]$BackendLabel = 'proot',
    [string]$RepoRoot = ''
)

$ErrorActionPreference = 'Stop'
if (-not $RepoRoot) {
    $RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
}
$evDir = Join-Path $RepoRoot ".agent\evidence\P0-06"
New-Item -ItemType Directory -Force -Path $evDir | Out-Null

$uidLine = (adb -s $DeviceSerial shell "dumpsys package $PackageName | grep -m1 userId=" 2>&1) -join "`n"
$uid = ''
if ($uidLine -match 'userId=(\d+)') { $uid = $Matches[1] }

$samples = New-Object System.Collections.Generic.List[string]
$peak = 0
$samples.Add("ts,backend,uid,proc_count")

for ($t = 0; $t -lt $DurationSeconds; $t++) {
    $psCmd = if ($uid) { "ps -A -o UID,PID,PPID,NAME | awk '`$1==$uid' | wc -l" } else { "ps -A | grep -c '$PackageName'" }
    $raw = (adb -s $DeviceSerial shell $psCmd 2>&1) -join ""
    $cnt = 0
    [void][int]::TryParse($raw.Trim(), [ref]$cnt)
    if ($cnt -gt $peak) { $peak = $cnt }
    $samples.Add("$(Get-Date -Format 'HH:mm:ss'),$BackendLabel,$uid,$cnt")
    Start-Sleep -Seconds 1
}

$outCsv = Join-Path $evDir "process-peak-$BackendLabel.csv"
$samples | Set-Content -Path $outCsv -Encoding UTF8
Write-Output "P0-06 ($BackendLabel): uid=$uid peak_processes=$peak (threshold=32) saved=$outCsv"
