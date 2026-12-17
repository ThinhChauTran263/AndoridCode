<#
  Dung (hoac dung lai) container sshd that cho cac test tich hop SSH/SFTP/PortForward cua AndroidCode.
  Cau hinh sshd = cau hinh goc cua image + DUNG 1 dong PerSourcePenaltyExemptList 172.17.0.0/16 (D-022). KHONG dung PerSourcePenalties no / MaxStartups.
  Khoa tam nam o .agent/tmp/ssh-test (da .gitignore, khong commit). Khong in noi dung khoa.
  Dung: powershell -NoProfile -ExecutionPolicy Bypass -File scripts/spike/ac-test-sshd.ps1
  Don dep: docker rm -f ac-test-sshd
#>
param(
    [string]$Name = 'ac-test-sshd',
    [int]$HostPort = 22229
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$keyDir = Join-Path $root '.agent\tmp\ssh-test'
$key = Join-Path $keyDir 'id_ed25519'
$pubFile = $key + '.pub'

if (-not (Get-Command docker -ErrorAction SilentlyContinue)) { throw 'docker not found on PATH' }

if (-not (Test-Path $key)) {
    New-Item -ItemType Directory -Force -Path $keyDir | Out-Null
    & ssh-keygen -t ed25519 -N '""' -f $key -q
    if ($LASTEXITCODE -ne 0) { throw 'ssh-keygen failed' }
}
$pub = (Get-Content $pubFile -Raw).Trim()

& docker rm -f $Name 2>$null | Out-Null
& docker run -d --name $Name -p "127.0.0.1:${HostPort}:2222" -e PUID=1000 -e PGID=1000 -e TZ=UTC -e USER_NAME=acdev -e "PUBLIC_KEY=$pub" -e SUDO_ACCESS=false lscr.io/linuxserver/openssh-server:latest | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'docker run failed' }

$ready = $false
for ($i = 0; $i -lt 60; $i++) {
    & docker exec $Name sh -c 'test -f /config/sshd/sshd_config' 2>$null
    if ($LASTEXITCODE -eq 0) {
        $out = & docker exec $Name sh -c 'ps -eo args | grep -c "[s]shd.pam: /usr/sbin/sshd.pam -D"' 2>$null
        if ($out -match '^[1-9]') { $ready = $true; break }
    }
    Start-Sleep -Seconds 1
}
if (-not $ready) { throw 'sshd did not become ready within 60s' }

# Giu ban sao cau hinh goc de doi chieu (khong sua sshd_config).
& docker exec $Name sh -c 'test -f /config/sshd/sshd_config.orig || cp /config/sshd/sshd_config /config/sshd/sshd_config.orig'

# Them dung 1 dong cho test (BUG-5/D-022): client test probe host key (TOFU) dong ket noi khong xac thuc;
# sshd >= 9.8 cong penalty theo nguon (xem srclimit_penalise trong /config/logs/openssh/current).
& docker exec $Name sh -c 'grep -q ''^PerSourcePenaltyExemptList'' /config/sshd/sshd_config || printf ''\n# test-only (BUG-5/D-022, BUG-13): exempt docker gateway test client from PerSourcePenalties\nPerSourcePenaltyExemptList 172.17.0.0/16\n'' >> /config/sshd/sshd_config'
& docker exec $Name sh -c 'pkill -HUP -f ''^sshd.pam: /usr/sbin/sshd.pam -D'''
Start-Sleep -Seconds 2
# BUG-13: PowerShell 5.1 strips inner double quotes when calling native exes; verify the line really landed (fail closed).
$chk = (& docker exec $Name sh -c 'grep -c ''^PerSourcePenaltyExemptList'' /config/sshd/sshd_config' | Out-String).Trim()
if ($chk -ne '1') { throw 'PerSourcePenaltyExemptList was not applied to sshd_config' }
# Tests on remote workspaces run git inside the container (p2_03 live tests).
& docker exec -u root $Name sh -c 'command -v git >/dev/null 2>&1 || apk add --no-cache git >/dev/null 2>&1'
& docker exec $Name sh -c 'command -v git >/dev/null 2>&1'
if ($LASTEXITCODE -ne 0) { throw 'git is not available in the test container' }

Write-Host "ac-test-sshd ready on 127.0.0.1:$HostPort (user acdev, original sshd config)"
Write-Host 'Env cho test (dat trong shell chay cargo test):'
Write-Host "  ANDROIDCODE_TEST_SSH_PORT=$HostPort"
Write-Host '  ANDROIDCODE_TEST_SSH_REQUIRED=1'
Write-Host "  ANDROIDCODE_TEST_SSH_KEY=$key"
