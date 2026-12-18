# Tests for scripts/check-invariants.ps1 (BUG-7): the narrow allowlist for Termux-owned paths must
# (a) accept exactly the known Termux-prefix constants and (b) keep catching every other hardcoded
# /data/data/com.termux path (other file, other line, other flavor). Plain PowerShell 5.1.
param(
    [string]$Script = (Join-Path $PSScriptRoot '..\check-invariants.ps1')
)

$ErrorActionPreference = 'Stop'
$Script = (Resolve-Path $Script).Path
$work = Join-Path ([IO.Path]::GetTempPath()) ('inv-test-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work | Out-Null
$script:failures = 0
$script:cases = 0
$script:n = 0

# The literal isolation keyword must not appear in this file (the checker scans scripts/tests too).
$upstream = 'Repo' + 'PhanTich'

function New-Repo($Files) {
    $script:n++
    $root = Join-Path $work ('repo' + $script:n)
    New-Item -ItemType Directory -Path $root | Out-Null
    [IO.File]::WriteAllText((Join-Path $root '.gitignore'), ($upstream + "/`r`n.env.*`r`n"))
    foreach ($k in $Files.Keys) {
        $full = Join-Path $root $k
        New-Item -ItemType Directory -Force -Path (Split-Path $full -Parent) | Out-Null
        [IO.File]::WriteAllText($full, (($Files[$k] -join "`r`n") + "`r`n"))
    }
    return $root
}

function Invoke-Check([string]$Root) {
    $ErrorActionPreference = 'Continue'
    $o = & powershell -NoProfile -ExecutionPolicy Bypass -File $Script -RepoRoot $Root 2>&1 | Out-String
    return [pscustomobject]@{ Code = $LASTEXITCODE; Out = $o }
}

function Assert-Case([string]$Name, [bool]$ExpectPass, $Result, [string]$MustContain = '') {
    $script:cases++
    $ok = (($Result.Code -eq 0) -eq $ExpectPass)
    if ($ok -and $MustContain -ne '' -and $Result.Out -notmatch [regex]::Escape($MustContain)) { $ok = $false }
    if ($ok) {
        Write-Output ('ok     - ' + $Name)
    } else {
        $script:failures++
        Write-Output ('NOT OK - ' + $Name + ' (exit=' + $Result.Code + ', expectPass=' + $ExpectPass + ', mustContain=' + $MustContain + ')')
        Write-Output ($Result.Out.TrimEnd())
    }
}

$bridgePath = 'android\app\src\sideload\java\dev\androidcode\app\termux\TermuxRunCommandBridge.kt'
$bridgeLine = '    const val DEFAULT_PREFIX = "/data/data/com.termux/files/usr"'
$modPath = 'rust\crates\ac-backend\src\termux\mod.rs'
$modLines = @(
    'pub const TERMUX_DEFAULT_PREFIX: &str = "/data/data/com.termux/files/usr";',
    'pub const TERMUX_DEFAULT_HOME: &str = "/data/data/com.termux/files/home";',
    'pub const TERMUX_DEFAULT_PROJECTS_ROOT: &str =',
    '    "/data/data/com.termux/files/home/androidcode/projects";'
)
$jsonPath = 'scripts\zcode-parity-audit-report.json'
$jsonLine = '  "upstreamPath": "' + $upstream + '/ZCode (v4.2.0 @ 82a618d4)",'

try {
    # --- allowed: exactly the known Termux-prefix constants ---
    Assert-Case 'allowlist: Kotlin bridge DEFAULT_PREFIX constant is accepted' $true (Invoke-Check (New-Repo @{ $bridgePath = @('object X {', $bridgeLine, '}') }))
    Assert-Case 'allowlist: Rust termux/mod.rs prefix/home/projects constants are accepted' $true (Invoke-Check (New-Repo @{ $modPath = $modLines }))
    Assert-Case 'allowlist: audit report upstreamPath line is accepted' $true (Invoke-Check (New-Repo @{ $jsonPath = @('{', $jsonLine, '  "x": 1', '}') }))

    # --- still caught: the rule is NOT disabled ---
    Assert-Case 'rule: same constant in a different Kotlin file is still caught' $false (Invoke-Check (New-Repo @{ 'android\app\src\main\java\dev\androidcode\app\Other.kt' = @($bridgeLine) })) 'PRINCIPLE-VI-PREFIX'
    Assert-Case 'rule: same constant in the play flavor copy of the bridge is still caught' $false (Invoke-Check (New-Repo @{ 'android\app\src\play\java\dev\androidcode\app\termux\TermuxRunCommandBridge.kt' = @($bridgeLine) })) 'PRINCIPLE-VI-PREFIX'
    Assert-Case 'rule: different com.termux path inside the allowlisted bridge file is still caught' $false (Invoke-Check (New-Repo @{ $bridgePath = @($bridgeLine, '    val extra = "/data/data/com.termux/files/usr/bin/sshd"') })) 'PRINCIPLE-VI-PREFIX'
    Assert-Case 'rule: different com.termux path inside allowlisted mod.rs is still caught' $false (Invoke-Check (New-Repo @{ $modPath = ($modLines + 'pub const SECRET_DIR: &str = "/data/data/com.termux/files/home/.ssh";') })) 'PRINCIPLE-VI-PREFIX'
    Assert-Case 'rule: Rust constant copied into another crate is still caught' $false (Invoke-Check (New-Repo @{ 'rust\crates\ac-core\src\lib.rs' = @($modLines[0]) })) 'PRINCIPLE-VI-PREFIX'
    Assert-Case 'rule: hardcoded com.termux path in app source is caught' $false (Invoke-Check (New-Repo @{ 'android\app\src\main\java\dev\androidcode\app\Foo.kt' = @('val p = "/data/data/com.termux/files/usr/bin/bash"') })) 'PRINCIPLE-VI-PREFIX'
    Assert-Case 'rule: isolation keyword in another json file is still caught (allowlist is file-bound)' $false (Invoke-Check (New-Repo @{ 'scripts\other-report.json' = @($jsonLine) })) 'PRINCIPLE-IV-ISOLATION'
    Assert-Case 'rule: isolation keyword on a different line of the report is still caught' $false (Invoke-Check (New-Repo @{ $jsonPath = @($jsonLine, ('  "path": "' + $upstream + '/ZCode/packages"')) })) 'PRINCIPLE-IV-ISOLATION'
    Assert-Case 'baseline: clean repo passes' $true (Invoke-Check (New-Repo @{ 'android\app\src\main\java\dev\androidcode\app\Clean.kt' = @('val p = 1') }))
}
finally {
    Remove-Item -Recurse -Force -Path $work -ErrorAction SilentlyContinue
}

Write-Output ('{0} case(s), {1} failure(s).' -f $script:cases, $script:failures)
if ($script:failures -gt 0) { exit 1 }
exit 0
