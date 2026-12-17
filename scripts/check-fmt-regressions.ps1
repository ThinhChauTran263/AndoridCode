# check-fmt-regressions.ps1 -- FIX-1 regression guard (PowerShell 5.1 compatible).
# For every Rust file added/modified on this branch vs -Base:
#   * file new on the branch      -> must have 0 rustfmt diff hunks
#   * file existing at -Base      -> hunks(now) must be <= hunks(-Base)  (no NEW drift;
#                                    pre-existing drift is tracked as DISCREPANCIES B-02)
# rustfmt is fed via stdin so out-of-line child modules are NOT recursed into.
# NOTE: in stdin mode `rustfmt --check` exits 0 even when it prints diffs (verified with
# rustfmt 1.11.0 and 1.9.0), so the signal is the count of 'Diff in' lines; a non-zero
# exit code means a parse/IO error and is reported as a failure.
param([string]$Base = 'e164df20')

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$tmp = Join-Path $root '.agent\tmp'
if (-not (Test-Path $tmp)) { New-Item -ItemType Directory -Path $tmp | Out-Null }
$baseCopy = Join-Path $tmp 'fmt-regress-base.rs'

function Get-Edition([string]$RelFile) {
    $dir = Split-Path -Parent (Join-Path $root $RelFile)
    while ($dir -and $dir.StartsWith($root)) {
        $toml = Join-Path $dir 'Cargo.toml'
        if (Test-Path $toml) {
            $m = Select-String -Path $toml -Pattern '^\s*edition\s*=\s*"(\d{4})"' | Select-Object -First 1
            if ($m) { return $m.Matches[0].Groups[1].Value }
            if (Select-String -Path $toml -Pattern '^\s*edition\.workspace\s*=\s*true' -Quiet) { break }
        }
        $dir = Split-Path -Parent $dir
    }
    $ws = Select-String -Path (Join-Path $root 'rust\Cargo.toml') -Pattern '^\s*edition\s*=\s*"(\d{4})"' | Select-Object -First 1
    if ($ws) { return $ws.Matches[0].Groups[1].Value }
    return '2021'
}

# Returns the number of rustfmt diff hunks, or -1 on rustfmt error.
function Get-RustfmtHunks([string]$Path, [string]$Edition) {
    $out = @(cmd /c "rustfmt --edition $Edition --color never --check < `"$Path`" 2>&1")
    if ($LASTEXITCODE -ne 0) { return -1 }
    return @($out | Where-Object { "$_" -match '^Diff in ' }).Count
}

$committed = @(git diff --name-only --diff-filter=AM $Base HEAD -- 'rust/*.rs')
$working = @(git diff --name-only --diff-filter=AM HEAD -- 'rust/*.rs')
$untracked = @(git ls-files --others --exclude-standard -- 'rust/*.rs')
$files = @($committed + $working + $untracked | Where-Object { $_ } | Sort-Object -Unique)

$violations = 0
$preExisting = 0
foreach ($f in $files) {
    if (-not (Test-Path $f)) { continue }
    $ed = Get-Edition $f
    $now = Get-RustfmtHunks $f $ed
    if ($now -eq 0) { continue }
    if ($now -lt 0) {
        Write-Output "FMT-ERROR: $f (rustfmt failed to parse, edition $ed)"
        $violations++
        continue
    }
    cmd /c "git cat-file -e ${Base}:$f 2>NUL"
    if ($LASTEXITCODE -ne 0) {
        Write-Output "FMT-REGRESSION: $f new_file hunks=$now (edition $ed)"
        $violations++
        continue
    }
    cmd /c "git show ${Base}:$f > `"$baseCopy`" 2>NUL"
    # NOTE: must not be named $base -- PowerShell variables are case-insensitive and that
    # would overwrite the -Base parameter for every later file.
    $baseHunks = Get-RustfmtHunks $baseCopy $ed
    if (($baseHunks -ge 0) -and ($now -le $baseHunks)) {
        $preExisting++
        continue
    }
    Write-Output "FMT-REGRESSION: $f hunks=$now base_hunks=$baseHunks (edition $ed)"
    $violations++
}
if (Test-Path $baseCopy) { Remove-Item $baseCopy -Force }

if ($violations -gt 0) {
    Write-Output "FAIL: check-fmt-regressions.ps1 -- $violations file(s) with new rustfmt drift vs $Base ($($files.Count) checked, $preExisting with pre-existing drift only)."
    exit 1
}
Write-Output "PASS: check-fmt-regressions.ps1 -- 0 new rustfmt drift vs $Base ($($files.Count) checked, $preExisting with pre-existing drift only)."
exit 0
