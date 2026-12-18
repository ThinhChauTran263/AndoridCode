param(
    [string]$Serial = 'emulator-5554',
    [Parameter(Mandatory = $true)][string]$OutDir,
    [string]$Container = 'ac-ui-sshd',
    [int]$Seconds = 1500
)
# Host-side helper for the P2-05 Hosts UI test. Reads logcat of emulator-5554 only and reacts to:
#   UI_SHOT: <name>               -> adb -s <serial> exec-out screencap -p > <OutDir>/<name>.png
#   UI_HOSTS: authkey <pubkey>    -> appends the app's PUBLIC key to the ac-ui-sshd authorized_keys
#   UI_HOSTS: rotate              -> regenerates the ac-ui-sshd host keys (simulates a changed host key)
# Only the container named ac-ui-sshd is ever touched.
if ($Serial -ne 'emulator-5554' -and $Serial -ne 'RF8M718CK6F') { throw "refusing serial $Serial" }
if ($Container -ne 'ac-ui-sshd') { throw "refusing container $Container" }
New-Item -ItemType Directory -Force $OutDir | Out-Null
& adb -s $Serial logcat -c
$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = 'adb'
$psi.Arguments = "-s $Serial logcat -v brief UI_SHOT:I UI_HOSTS:I *:S"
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
    elseif ($line -match 'UI_HOSTS.*?:\s*authkey\s+(ssh-[a-z0-9-]+ [A-Za-z0-9+/=]+)(\s[A-Za-z0-9@._-]+)?\s*$') {
        $key = $Matches[1]
        & docker exec $Container sh -c "echo '$key' >> /config/.ssh/authorized_keys"
        Write-Output ("authkey appended exit=" + $LASTEXITCODE + " type=ssh-ed25519")
    }
    elseif ($line -match 'UI_HOSTS.*?:\s*rotate\s*$') {
        & docker exec $Container sh -c 'rm -f /config/ssh_host_keys/ssh_host_* && for t in ed25519 rsa ecdsa; do ssh-keygen -q -t $t -N '''' -f /config/ssh_host_keys/ssh_host_${t}_key; done && chown acui:users /config/ssh_host_keys/* && chmod 600 /config/ssh_host_keys/ssh_host_*_key'
        $rm = $LASTEXITCODE
        & docker restart $Container | Out-Null
        Write-Output ("rotate rm_exit=" + $rm + " restart_exit=" + $LASTEXITCODE)
    }
}
if (-not $p.HasExited) { $p.Kill() }
