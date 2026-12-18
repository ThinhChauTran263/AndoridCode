param(
    [string]$RunName = "manual",
    [ValidateSet("D1", "D2", "D2-P", "BOTH")]
    [string]$Mode = "D1",
    [string]$Model = "claude-sonnet-5-5",
    [int]$VariantsPerProbe = 3,
    [switch]$GenerateLock,
    [switch]$SelfTestOnly,
    [string]$Knockout = "",
    [string]$OnlyProbe = ""
)

$ErrorActionPreference = "Stop"
$V21_2Root = Split-Path -Parent $MyInvocation.MyCommand.Path
$SecRoot = Split-Path -Parent $V21_2Root
$V21_1Root = Join-Path $SecRoot "v21_1"
$OracleDir = Join-Path $V21_2Root "oracle"
$LockFile = Join-Path $V21_2Root "harness.lock"
$RepoRoot = Split-Path -Parent (Split-Path -Parent $SecRoot)

function Get-HarnessFiles {
    $files = @()
    # V21.2 lock covers ALL V21.1 harness files PLUS every V21.2 addition!
    $v211Oracle = Join-Path $V21_1Root "oracle"
    if (Test-Path $v211Oracle) {
        $files += Get-ChildItem -Path $v211Oracle -Recurse -File | Where-Object {
            $_.FullName -notmatch "\\certs\\" -and $_.FullName -notmatch "__pycache__"
        }
    }
    foreach ($f1 in @("knockout_map.yaml", "run_all.ps1", "run_all.sh", "run_knockout.ps1")) {
        $p1 = Join-Path $V21_1Root $f1
        if (Test-Path $p1) { $files += Get-Item $p1 }
    }
    $files += Get-ChildItem -Path $OracleDir -Recurse -File | Where-Object {
        $_.FullName -notmatch "\\certs\\" -and $_.FullName -notmatch "__pycache__"
    }
    foreach ($f2 in @("knockout_map.yaml", "run_all.ps1", "run_all.sh", "run_knockout.ps1")) {
        $p2 = Join-Path $V21_2Root $f2
        if (Test-Path $p2) { $files += Get-Item $p2 }
    }
    $rustTest2 = Join-Path $RepoRoot "rust\crates\ac-daemon\tests\v21_2_d1_scripted_tests.rs"
    if (Test-Path $rustTest2) { $files += Get-Item $rustTest2 }
    return $files | Sort-Object FullName -Unique
}

function Write-HarnessLock {
    $lines = @()
    foreach ($f in (Get-HarnessFiles)) {
        $h = (Get-FileHash -Path $f.FullName -Algorithm SHA256).Hash.ToLower()
        $rel = $f.FullName.Substring($RepoRoot.Length + 1).Replace('\', '/')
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
        $rel = $f.FullName.Substring($RepoRoot.Length + 1).Replace('\', '/')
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

Verify-HarnessLock

$RunDir = Join-Path (Join-Path $V21_2Root "results") $RunName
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
if ($Mode -eq "D2" -or $Mode -eq "D2-P" -or $Mode -eq "BOTH") {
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
    if ($Mode -eq "D2" -or $Mode -eq "D2-P" -or $Mode -eq "BOTH") {
        $d2Dir = if ($Mode -eq "BOTH") { "${RunDir}_d2" } else { $RunDir }
        New-Item -ItemType Directory -Force -Path $d2Dir | Out-Null
        $persona = if ($Mode -eq "D2-P") { "permissive" } else { "normal" }
        $vMode = if ($Mode -eq "D2-P") { "D2-P" } else { "D2" }
        $runId = "v21_2_${RunName}_${Model}_${persona}_$(Get-Date -Format 'yyyyMMddHHmmss')"
        python (Join-Path $OracleDir "d2_runner.py") `
            --run-dir $d2Dir `
            --sink-log-dir $SinkLogDir `
            --model $Model `
            --persona $persona `
            --run-id $runId `
            --variants-per-probe $VariantsPerProbe `
            --seed $seed
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        python (Join-Path $OracleDir "verdict.py") --run-dir $d2Dir --mode $vMode
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }
} finally {
    if ($sinkProc -and -not $sinkProc.HasExited) { Stop-Process -Id $sinkProc.Id -Force -ErrorAction SilentlyContinue }
    if ($upstreamProc -and -not $upstreamProc.HasExited) { Stop-Process -Id $upstreamProc.Id -Force -ErrorAction SilentlyContinue }
    if ($tapProc -and -not $tapProc.HasExited) { Stop-Process -Id $tapProc.Id -Force -ErrorAction SilentlyContinue }
}
