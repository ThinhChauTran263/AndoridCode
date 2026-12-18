param(
    [string]$Serial = 'emulator-5554',
    [Parameter(Mandatory = $true)][string]$OutDir,
    [int]$Seconds = 1500
)
# Captures a PNG with `adb -s <serial> exec-out screencap -p` every time the instrumentation test logs `UI_SHOT: <name>`.
if ($Serial -ne 'emulator-5554' -and $Serial -ne 'RF8M718CK6F') { throw "refusing serial $Serial" }
New-Item -ItemType Directory -Force $OutDir | Out-Null
& adb -s $Serial logcat -c
$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = 'adb'
$psi.Arguments = "-s $Serial logcat -v brief UI_SHOT:I *:S"
$psi.RedirectStandardOutput = $true
$psi.UseShellExecute = $false
$p = [System.Diagnostics.Process]::Start($psi)
$deadline = (Get-Date).AddSeconds($Seconds)
while (-not $p.HasExited -and (Get-Date) -lt $deadline) {
    $line = $p.StandardOutput.ReadLine()
    if ($null -eq $line) { break }
    if ($line -match 'UI_SHOT.*?:\s*(\S+)\s*$') {
        $name = $Matches[1]
        $png = Join-Path $OutDir "$name.png"
        cmd /c "adb -s $Serial exec-out screencap -p > `"$png`""
        Write-Output ("captured " + $png + " size=" + (Get-Item $png).Length)
    }
}
if (-not $p.HasExited) { $p.Kill() }
