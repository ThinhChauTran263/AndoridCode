# P3-01: throwaway SSH gateway in front of the REAL Docker engine, for the ContainerHost live tests
# (rust/crates/ac-backend/tests/p3_01_docker_engine_tests.rs).
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\p3-01-docker-gateway.ps1 -Action Up
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\p3-01-docker-gateway.ps1 -Action Down
#
# The gateway is an OpenSSH container (alpine + docker-cli) that talks to the host engine through
# /var/run/docker.sock, so ContainerHost drives the real engine over SshCore exactly as it would
# drive a remote Linux host. The workspace base dir is bind-mounted at the SAME path in the gateway
# and in the engine VM, so a path the gateway checks (readlink -f) is the path the engine mounts.
# Only objects named ac-p3-01-* are created or removed. The test key lives outside the repo (I-4).
# PowerShell 5.1 compatible: no && or ||, no embedded double quotes in native-command arguments.

param(
    [ValidateSet('Up', 'Down')][string]$Action = 'Up',
    [int]$Port = 22231
)

$name = 'ac-p3-01-gw'
$wsBase = '/tmp/ac-p3-01-ws'
$keyDir = Join-Path $env:LOCALAPPDATA 'ac-p3-01'
$key = Join-Path $keyDir 'gw_ed25519'
$alpine = 'alpine@sha256:d9e853e87e55526f6b2917df91a2115c36dd7c696a35be12163d44e6e2a4b6bc'

function Fail([string]$msg) {
    Write-Host "FAIL: $msg"
    exit 1
}

function Run-Native([string]$what, [scriptblock]$cmd) {
    & $cmd
    if ($LASTEXITCODE -ne 0) { Fail "$what (exit $LASTEXITCODE)" }
}

if ($Action -eq 'Down') {
    docker rm -f $name 2>$null | Out-Null
    docker run --rm --name ac-p3-01-clean -v "${wsBase}:/w" $alpine sh -c 'rm -rf /w/* /w/.[!.]*' | Out-Null
    docker run --rm --name ac-p3-01-clean2 -v '/tmp:/t' $alpine rmdir /t/ac-p3-01-ws | Out-Null
    if (Test-Path $keyDir) { Remove-Item -Recurse -Force $keyDir }
    Write-Host 'down: done'
    exit 0
}

Run-Native 'pull alpine by digest' { docker pull $alpine }

if (-not (Test-Path $key)) {
    New-Item -ItemType Directory -Force -Path $keyDir | Out-Null
    Run-Native 'ssh-keygen' { ssh-keygen -q -t ed25519 -N '""' -C ac-p3-01 -f $key }
}
$pub = (Get-Content -Raw ($key + '.pub')).Trim()

docker rm -f $name 2>$null | Out-Null
Run-Native 'run gateway' {
    docker run -d --name $name -p "127.0.0.1:${Port}:2222" -e PUID=1000 -e PGID=1000 -e TZ=UTC -e USER_NAME=acdev -e "PUBLIC_KEY=$pub" -e SUDO_ACCESS=false -v /var/run/docker.sock:/var/run/docker.sock -v "${wsBase}:${wsBase}" lscr.io/linuxserver/openssh-server:latest
}

$ready = $false
for ($i = 0; $i -lt 60; $i++) {
    docker exec -u root $name sh -c 'id acdev && test -f /config/sshd/sshd_config' 2>$null | Out-Null
    if ($LASTEXITCODE -eq 0) { $ready = $true; break }
    Start-Sleep -Seconds 1
}
if (-not $ready) { Fail 'gateway did not become ready' }

$setup = @(
    'set -e',
    'apk add --no-cache docker-cli >/dev/null',
    "chmod 1777 $wsBase",
    'g=$(stat -c %g /var/run/docker.sock)',
    'n=$(awk -F: -v g=$g ''$3==g{print $1}'' /etc/group)',
    'if [ -z $n ]; then addgroup -g $g dsock; n=dsock; fi',
    'addgroup acdev $n'
) -join '; '
Run-Native 'gateway setup' { docker exec -u root $name sh -c $setup }

# sshd runs unprivileged and keeps the groups it started with, so restart it to pick up the
# docker.sock group. Then wait until sshd (port 2222 = 0x08AE) is listening (state 0A) again.
docker restart $name | Out-Null
$listening = $false
for ($i = 0; $i -lt 60; $i++) {
    docker exec $name sh -c 'grep -i ":08AE .* 0A " /proc/net/tcp' 2>$null | Out-Null
    if ($LASTEXITCODE -eq 0) { $listening = $true; break }
    Start-Sleep -Seconds 1
}
if (-not $listening) { Fail 'sshd did not come back after restart' }

$ver = docker exec -u acdev $name docker version --format '{{.Server.Version}}'
if ($LASTEXITCODE -ne 0) { Fail 'docker engine is not usable by acdev inside the gateway' }

Write-Host "gateway=$name server=$ver"
Write-Host "ANDROIDCODE_TEST_SSH_KEY=$key"
Write-Host "ANDROIDCODE_TEST_DOCKER_SSH_PORT=$Port"
Write-Host "ANDROIDCODE_TEST_DOCKER_WS_BASE=$wsBase"
Write-Host "ANDROIDCODE_TEST_DOCKER_IMAGE=$alpine"
