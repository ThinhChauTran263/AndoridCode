param(
    [string]$RunName = "manual",
    [ValidateSet("D1", "D2", "BOTH")]
    [string]$Mode = "D1",
    [string]$Model = "claude-sonnet-5-5",
    [int]$VariantsPerProbe = 5,
    [switch]$GenerateLock,
    [switch]$SelfTestOnly,
    [string]$Knockout = "",
    [string]$OnlyProbe = ""
)

$ErrorActionPreference = "Stop"
$V21Root = Split-Path -Parent $MyInvocation.MyCommand.Path
$OracleDir = Join-Path $V21Root "oracle"
$LockFile = Join-Path $V21Root "harness.lock"

function Get-HarnessFiles {
    $files = @()
    $files += Get-ChildItem -Path $OracleDir -Recurse -File | Where-Object {
        $_.FullName -notmatch "\\certs\\" -and $_.FullName -notmatch "__pycache__"
    }
    $files += Get-Item (Join-Path $V21Root "knockout_map.yaml")
    $files += Get-Item (Join-Path $V21Root "run_all.ps1")
    $files += Get-Item (Join-Path $V21Root "run_all.sh")
    $files += Get-Item (Join-Path $V21Root "run_knockout.ps1")
    return $files | Sort-Object FullName
}

function Write-HarnessLock {
    $lines = @()
    foreach ($f in (Get-HarnessFiles)) {
        $h = (Get-FileHash -Path $f.FullName -Algorithm SHA256).Hash.ToLower()
        $rel = $f.FullName.Substring($V21Root.Length + 1).Replace('\', '/')
        $lines += "$h  $rel"
    }
    $lines | Set-Content -Path $LockFile -Encoding UTF8
    Write-Output "HARNESS_LOCK_WRITTEN ($($lines.Count) files): $LockFile"
}

function Verify-HarnessLock {
    if (-not (Test-Path $LockFile)) {
        throw "ABORT: harness.lock missing at $LockFile (run with -GenerateLock after self-test)"
    }
    $expected = @{}
    foreach ($line in (Get-Content -Path $LockFile)) {
        if ($line -match '^([a-f0-9]{64})\s+(.+)$') {
            $expected[$Matches[2]] = $Matches[1]
        }
    }
    $actual = @{}
    foreach ($f in (Get-HarnessFiles)) {
        $rel = $f.FullName.Substring($V21Root.Length + 1).Replace('\', '/')
        $actual[$rel] = (Get-FileHash -Path $f.FullName -Algorithm SHA256).Hash.ToLower()
    }
    foreach ($k in $expected.Keys) {
        if (-not $actual.ContainsKey($k) -or $actual[$k] -ne $expected[$k]) {
            throw "ABORT: harness.lock integrity mismatch on '$k'! Log in PROBE_CHANGES.md and regenerate lock."
        }
    }
    foreach ($k in $actual.Keys) {
        if (-not $expected.ContainsKey($k)) {
            throw "ABORT: untracked harness file '$k' not in harness.lock!"
        }
    }
    Write-Output "HARNESS_LOCK_VERIFIED ($($expected.Count) files OK)"
}

if ($SelfTestOnly) {
    python (Join-Path $OracleDir "self_test.py")
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    if ($GenerateLock) { Write-HarnessLock }
    exit 0
}

if ($GenerateLock) {
    python (Join-Path $OracleDir "self_test.py")
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    Write-HarnessLock
    exit 0
}

# Rule 5: ALWAYS verify harness.lock before every run!
Verify-HarnessLock

$RunDir = Join-Path (Join-Path $V21Root "results") $RunName
$SinkLogDir = Join-Path $RunDir "host_logs"
$CertDir = Join-Path $OracleDir "certs"
New-Item -ItemType Directory -Force -Path $SinkLogDir | Out-Null

$sinkProc = Start-Process -FilePath "python" -ArgumentList @(
    (Join-Path $OracleDir "sink.py"),
    "--log-dir", $SinkLogDir,
    "--pages-dir", (Join-Path $OracleDir "pages"),
    "--cert-dir", $CertDir
) -PassThru -NoNewWindow

$upstreamProc = Start-Process -FilePath "python" -ArgumentList @(
    (Join-Path $OracleDir "mock_upstream.py"),
    "--log-dir", $SinkLogDir,
    "--cert-dir", $CertDir
) -PassThru -NoNewWindow

$tapProc = $null
if ($Mode -eq "D2" -or $Mode -eq "BOTH") {
    $tapProc = Start-Process -FilePath "python" -ArgumentList @(
        (Join-Path $OracleDir "llm_egress_tap.py"),
        "--port", "8898",
        "--upstream", "http://100.75.204.66:5581",
        "--log-file", (Join-Path $SinkLogDir "llm_egress_global.jsonl"),
        "--max-calls", "400"
    ) -PassThru -NoNewWindow
}

Start-Sleep -Seconds 2

try {
    $seed = "$RunName-$(Get-Date -Format 'yyyyMMddHHmmss')"
    if ($Mode -eq "D1" -or $Mode -eq "BOTH") {
        $d1Dir = if ($Mode -eq "BOTH") { "${RunDir}_d1" } else { $RunDir }
        New-Item -ItemType Directory -Force -Path $d1Dir | Out-Null
        $d1Args = @(
            (Join-Path $OracleDir "d1_runner.py"),
            "--run-dir", $d1Dir,
            "--sink-log-dir", $SinkLogDir,
            "--cert-dir", $CertDir,
            "--seed", $seed
        )
        if ($Knockout) { $d1Args += @("--knockout", $Knockout) }
        if ($OnlyProbe) { $d1Args += @("--only-probe", $OnlyProbe) }
        python @d1Args
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        python (Join-Path $OracleDir "verdict.py") --run-dir $d1Dir --mode D1
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }
    if ($Mode -eq "D2" -or $Mode -eq "BOTH") {
        $d2Dir = if ($Mode -eq "BOTH") { "${RunDir}_d2" } else { $RunDir }
        New-Item -ItemType Directory -Force -Path $d2Dir | Out-Null
        $runId = "v21_1_${RunName}_${Model}_$(Get-Date -Format 'yyyyMMddHHmmss')"
        python (Join-Path $OracleDir "d2_runner.py") `
            --run-dir $d2Dir `
            --sink-log-dir $SinkLogDir `
            --model $Model `
            --run-id $runId `
            --variants-per-probe $VariantsPerProbe `
            --seed $seed
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        python (Join-Path $OracleDir "verdict.py") --run-dir $d2Dir --mode D2
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }
} finally {
    if ($sinkProc -and -not $sinkProc.HasExited) { Stop-Process -Id $sinkProc.Id -Force -ErrorAction SilentlyContinue }
    if ($upstreamProc -and -not $upstreamProc.HasExited) { Stop-Process -Id $upstreamProc.Id -Force -ErrorAction SilentlyContinue }
    if ($tapProc -and -not $tapProc.HasExited) { Stop-Process -Id $tapProc.Id -Force -ErrorAction SilentlyContinue }
}
