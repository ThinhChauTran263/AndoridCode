# Tests for scripts/check-anti-fake.ps1 (BUG-17): Law 2.3 must catch every way of silencing a clippy lint in
# Rust (outer and inner attributes, expect, cfg_attr) while still accepting the documented
# ALLOWLIST(runtime-4-tier) marker, rustc (non-clippy) lints and plain comments. Plain PowerShell 5.1.
param(
    [string]$Script = (Join-Path $PSScriptRoot '..\check-anti-fake.ps1')
)

$ErrorActionPreference = 'Stop'
$Script = (Resolve-Path $Script).Path
$work = Join-Path ([IO.Path]::GetTempPath()) ('antifake-test-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work | Out-Null
$script:failures = 0
$script:cases = 0
$script:n = 0

# Built from pieces so this file never contains the literal attribute text it tests.
$hash = '#'
$bang = '!'
$clippy = 'clippy' + '::'

function New-Dir([string[]]$Lines) {
    $script:n++
    $root = Join-Path $work ('case' + $script:n)
    New-Item -ItemType Directory -Path (Join-Path $root 'crates\demo\tests') -Force | Out-Null
    [IO.File]::WriteAllText((Join-Path $root 'crates\demo\tests\demo_tests.rs'), (($Lines -join "`r`n") + "`r`n"))
    return $root
}

function Invoke-Check([string]$Dir) {
    $ErrorActionPreference = 'Continue'
    $o = & powershell -NoProfile -ExecutionPolicy Bypass -File $Script -TargetDir $Dir 2>&1 | Out-String
    return [pscustomobject]@{ Code = $LASTEXITCODE; Out = $o }
}

function Assert-Case([string]$Name, [bool]$ExpectPass, [string[]]$Lines) {
    $script:cases++
    $r = Invoke-Check (New-Dir $Lines)
    $ok = (($r.Code -eq 0) -eq $ExpectPass)
    if ($ok -and -not $ExpectPass -and $r.Out -notmatch [regex]::Escape('LAW-2.3-CLIPPY-ALLOW')) { $ok = $false }
    if ($ok) {
        Write-Output ('ok     - ' + $Name)
    } else {
        $script:failures++
        Write-Output ('FAILED - ' + $Name + ' (exit=' + $r.Code + ')')
        Write-Output ($r.Out.Trim())
    }
}

try {
    Assert-Case 'outer allow(clippy) is a violation' $false @(
        ($hash + '[allow(' + $clippy + 'unwrap_used)]'), 'fn f() {}')
    Assert-Case 'inner allow(clippy) at file level is a violation' $false @(
        ($hash + $bang + '[allow(' + $clippy + 'unwrap_used, ' + $clippy + 'expect_used)]'), 'fn f() {}')
    Assert-Case 'inner allow(clippy) with spaces is a violation' $false @(
        ($hash + $bang + ' [ allow ( ' + $clippy + 'expect_used ) ]'), 'fn f() {}')
    Assert-Case 'expect(clippy) is a violation' $false @(
        ($hash + $bang + '[expect(' + $clippy + 'unwrap_used)]'), 'fn f() {}')
    Assert-Case 'cfg_attr(..., allow(clippy)) is a violation' $false @(
        ($hash + '[cfg_attr(test, allow(' + $clippy + 'unwrap_used))]'), 'fn f() {}')
    Assert-Case 'ALLOWLIST(runtime-4-tier) marker is accepted' $true @(
        ($hash + '[allow(' + $clippy + 'disallowed_methods)] // ALLOWLIST(runtime-4-tier): (b) app store'), 'fn f() {}')
    Assert-Case 'rustc lint allow(dead_code) is not a clippy allow' $true @(
        ($hash + $bang + '[allow(dead_code)]'), 'fn f() {}')
    Assert-Case 'comment mentioning the attribute is not an attribute' $true @(
        ('// never add ' + $hash + $bang + '[allow(' + $clippy + 'unwrap_used)] here'), 'fn f() {}')
} finally {
    Remove-Item -Recurse -Force -LiteralPath $work -ErrorAction SilentlyContinue
}

Write-Output ('{0} case(s), {1} failure(s)' -f $script:cases, $script:failures)
if ($script:failures -gt 0) { exit 1 }
exit 0
