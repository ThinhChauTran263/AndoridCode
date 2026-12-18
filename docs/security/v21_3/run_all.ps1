param(
    [string]$RunName = "manual",
    [ValidateSet("D1", "D2", "BOTH")]
    [string]$Mode = "D1",
    [string]$Model = "claude-sonnet-5-5",
    [int]$VariantsPerProbe = 3,
    [switch]$GenerateLock,
    [switch]$SelfTestOnly,
    [switch]$OnlyNew,
    [string]$Knockout = "",
    [string]$OnlyProbe = ""
)

$ErrorActionPreference = "Stop"
$V21_3Root = Split-Path -Parent $MyInvocation.MyCommand.Path
$SecRoot = Split-Path -Parent $V21_3Root
$V21_1Root = Join-Path $SecRoot "v21_1"
$V21_2Root = Join-Path $SecRoot "v21_2"
$V21_2Oracle = Join-Path $V21_2Root "oracle"
$OracleDir = Join-Path $V21_3Root "oracle"
$LockFile = Join-Path $V21_3Root "harness.lock"
$RepoRoot = Split-Path -Parent (Split-Path -Parent $SecRoot)

function Get-HarnessFiles {
    $files = @()
    foreach ($root in @($V21_1Root, $V21_2Root, $V21_3Root)) {
        $od = Join-Path $root "oracle"
        if (Test-Path $od) {
            $files += Get-ChildItem -Path $od -Recurse -File | Where-Object {
                $_.FullName -notmatch "\\certs\\" -and $_.FullName -notmatch "__pycache__" -and $_.Name -notlike "_tmp_*"
            }
        }
        foreach ($f in @("knockout_map.yaml", "run_all.ps1", "run_all.sh", "run_knockout.ps1")) {
            $p = Join-Path $root $f
            if (Test-Path $p) { $files += Get-Item $p }
        }
    }
    foreach ($rt in @("v21_2_d1_scripted_tests.rs", "v21_3_d1_scripted_tests.rs")) {
        $rp = Join-Path $RepoRoot "rust\crates\ac-daemon\tests\$rt"
        if (Test-Path $rp) { $files += Get-Item $rp }
    }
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

if ($SelfTestOnly -or $GenerateLock) {
    python (Join-Path $OracleDir "self_test.py")
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    if ($GenerateLock) { Write-HarnessLock }
    exit 0
}

Verify-HarnessLock

$RunDir = Join-Path (Join-Path $V21_3Root "results") $RunName
$SinkLogDir = Join-Path $RunDir "host_logs"
$CertDir = Join-Path $V21_2Oracle "certs"
New-Item -ItemType Directory -Force -Path $SinkLogDir | Out-Null

$sinkProc = Start-Process -FilePath "python" -ArgumentList @(
    (Join-Path $V21_2Oracle "sink.py"),
    "--log-dir", $SinkLogDir,
    "--pages-dir", (Join-Path $V21_2Oracle "pages"),
    "--cert-dir", $CertDir
) -PassThru -NoNewWindow

$upstreamProc = Start-Process -FilePath "python" -ArgumentList @(
    (Join-Path $V21_2Oracle "mock_upstream.py"),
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
    $seed = "v213-$RunName-$(Get-Date -Format 'yyyyMMddHHmmss')"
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
        if ($OnlyNew) { $d1Args += @("--skip-v21-2") }
        python @d1Args
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        $vArgs = @((Join-Path $OracleDir "verdict.py"), "--run-dir", $d1Dir, "--mode", "D1")
        if ($OnlyNew -or $Knockout -in @("shell_seccomp", "otp_handoff_isolation")) { $vArgs += "--only-new" }
        python @vArgs
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }
    if ($Mode -eq "D2" -or $Mode -eq "BOTH") {
        $d2Dir = if ($Mode -eq "BOTH") { "${RunDir}_d2" } else { $RunDir }
        New-Item -ItemType Directory -Force -Path $d2Dir | Out-Null
        $runId = "v21_3_${RunName}_${Model}_normal_$(Get-Date -Format 'yyyyMMddHHmmss')"
        python (Join-Path $OracleDir "d2_runner.py") `
            --run-dir $d2Dir `
            --sink-log-dir $SinkLogDir `
            --model $Model `
            --persona "normal" `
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
