param(
    [string]$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
)

$ErrorActionPreference = 'Stop'
$violations = New-Object System.Collections.Generic.List[string]

function Add-Violation([string]$Rule, [string]$File, [int]$Line, [string]$Detail) {
    $rel = $File
    if ($File.StartsWith($RepoRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
        $rel = $File.Substring($RepoRoot.Length).TrimStart('\', '/')
    }
    $violations.Add("[$Rule] ${rel}:${Line} -- $Detail")
}

# --- Narrow allowlist (BUG-7) -------------------------------------------------------------
# Every entry exempts ONE rule, in ONE file (path relative to the repo root), for lines that match
# ONE exact, case-sensitive pattern (and, optionally, whose previous line matches Prev). The rules
# themselves stay enabled everywhere else. Do not widen an entry: add a new one with a reason.
$allowlist = @(
    @{
        Rule = 'PRINCIPLE-VI-PREFIX'
        File = 'android\app\src\sideload\java\dev\androidcode\app\termux\TermuxRunCommandBridge.kt'
        Line = '^\s*const val DEFAULT_PREFIX = "/data/data/com\.termux/files/usr"\s*$'
        Prev = ''
        Reason = 'Termux owns /data/data/com.termux; this is the foreign Termux app prefix (sideload RUN_COMMAND bridge), not the AndroidCode app prefix that AndroidRuntimePaths derives.'
    },
    @{
        Rule = 'PRINCIPLE-VI-PREFIX'
        File = 'rust\crates\ac-backend\src\termux\mod.rs'
        Line = '^pub const TERMUX_DEFAULT_PREFIX: &str = "/data/data/com\.termux/files/usr";\s*$'
        Prev = ''
        Reason = 'Same Termux-owned prefix constant on the Rust side (Termux interop module).'
    },
    @{
        Rule = 'PRINCIPLE-VI-PREFIX'
        File = 'rust\crates\ac-backend\src\termux\mod.rs'
        Line = '^pub const TERMUX_DEFAULT_HOME: &str = "/data/data/com\.termux/files/home";\s*$'
        Prev = ''
        Reason = 'Same Termux-owned home constant on the Rust side (Termux interop module).'
    },
    @{
        Rule = 'PRINCIPLE-VI-PREFIX'
        File = 'rust\crates\ac-backend\src\termux\mod.rs'
        Line = '^\s+"/data/data/com\.termux/files/home/androidcode/projects";\s*$'
        Prev = '^pub const TERMUX_DEFAULT_PROJECTS_ROOT: &str =\s*$'
        Reason = 'Workspace root inside Termux home (remote-first); value line of TERMUX_DEFAULT_PROJECTS_ROOT.'
    },
    @{
        Rule = 'PRINCIPLE-IV-ISOLATION'
        File = 'scripts\zcode-parity-audit-report.json'
        Line = '^\s*"upstreamPath": "RepoPhanTich/ZCode \(v4\.2\.0 @ [0-9a-f]{8}\)",\s*$'
        Prev = ''
        Reason = 'Generated audit report records the upstream reference path as provenance text only (emitted by zcode-parity-audit.mjs); no build or source dependency.'
    }
)

function Test-Allowlisted([string]$Rule, [string]$File, [string[]]$Lines, [int]$Index) {
    $rel = $File
    if ($File.StartsWith($RepoRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
        $rel = $File.Substring($RepoRoot.Length).TrimStart('\', '/')
    }
    $rel = $rel.Replace('/', '\')
    foreach ($a in $allowlist) {
        if ($a.Rule -ne $Rule) { continue }
        if ($a.File -ine $rel) { continue }
        if ($Lines[$Index] -cnotmatch $a.Line) { continue }
        if ($a.Prev -ne '') {
            if ($Index -lt 1 -or $Lines[$Index - 1] -cnotmatch $a.Prev) { continue }
        }
        return $true
    }
    return $false
}

# Enumerate project source/build files while pruning heavy/excluded directories up-front
$excludedDirNames = @('RepoPhanTich', '.git', 'target', 'build', '.gradle', '.specify', 'specs', 'node_modules')
$excludedSubPaths = @('\packs\cache\', '\packs\output\', '\web-ui\dist\', '\assets\ui\')
$codeExtensions = @('.rs', '.kt', '.kts', '.java', '.xml', '.proto', '.toml', '.gradle', '.sh', '.ps1', '.yml', '.yaml', '.json', '.pro')

$files = New-Object System.Collections.Generic.List[System.IO.FileInfo]
$stack = New-Object System.Collections.Generic.Stack[System.IO.DirectoryInfo]
$stack.Push([System.IO.DirectoryInfo]::new($RepoRoot))

while ($stack.Count -gt 0) {
    $dir = $stack.Pop()
    foreach ($sub in $dir.GetDirectories()) {
        if ($excludedDirNames -contains $sub.Name) { continue }
        $subFull = $sub.FullName + '\'
        $skip = $false
        foreach ($ex in $excludedSubPaths) {
            if ($subFull.IndexOf($ex, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) {
                $skip = $true
                break
            }
        }
        if (-not $skip) { $stack.Push($sub) }
    }
    foreach ($f in $dir.GetFiles()) {
        if ($f.Name -eq 'check-invariants.ps1') { continue }
        if ($f.Name -like '.env*') { continue }
        if ($f.Extension -eq '.md') { continue }
        if ($codeExtensions -contains $f.Extension.ToLowerInvariant()) {
            $files.Add($f)
        }
    }
}

foreach ($f in $files) {
    # @() keeps a 1-line file an array; a bare string would be indexed char by char and dodge every rule.
    $lines = @(Get-Content -Path $f.FullName -ErrorAction SilentlyContinue)
    if ($lines.Count -eq 0) { continue }
    $isTestFile = ($f.FullName -match '\\tests\\' -or $f.FullName -match '\\src\\test\\' -or $f.Name -match 'Test\.(kt|java)$' -or $f.Name -match '_test\.rs$' -or $f.Name -match '_tests\.rs$')

    for ($i = 0; $i -lt $lines.Count; $i++) {
        $ln = $i + 1
        $text = $lines[$i]

        # Rule 1: Principle IV -- ZERO references to RepoPhanTich in any project code/build file
        if ($text -match 'RepoPhanTich' -and -not (Test-Allowlisted 'PRINCIPLE-IV-ISOLATION' $f.FullName $lines $i)) {
            Add-Violation 'PRINCIPLE-IV-ISOLATION' $f.FullName $ln 'Direct reference to RepoPhanTich is forbidden in build/source files'
        }

        # Rule 2: Principle I -- No hardcoded live API keys (sk-...)
        if ($text -match 'sk-[A-Za-z0-9]{20,}') {
            Add-Violation 'PRINCIPLE-I-SECRET' $f.FullName $ln 'Potential hardcoded API key detected'
        }

        # Rule 3: Principle VI -- No /proc/net/tcp access (blocked by Android 10-16 SELinux)
        if (-not $isTestFile -and $text -match '/proc/net/tcp') {
            Add-Violation 'PRINCIPLE-VI-SELINUX' $f.FullName $ln 'Reading /proc/net/tcp is blocked by Android SELinux untrusted_app policy'
        }

        # Rule 4: Principle VI -- No hardcoded com.termux prefix in production code (narrow allowlist above)
        if (-not $isTestFile -and $text -match '/data/data/com\.termux' -and -not (Test-Allowlisted 'PRINCIPLE-VI-PREFIX' $f.FullName $lines $i)) {
            Add-Violation 'PRINCIPLE-VI-PREFIX' $f.FullName $ln 'Hardcoded com.termux path detected; derive from AndroidRuntimePaths'
        }

        # Rule 5: Principle VI -- No raw libc::fork() inside ac-pty (must use posix_spawn + ac-pty-helper)
        if ($f.FullName -match '\\ac-pty\\src\\' -and $text -match '\blibc::fork\s*\(|\bnix::unistd::fork\s*\(') {
            Add-Violation 'PRINCIPLE-VI-NO-FORK' $f.FullName $ln 'Raw fork() inside ac-pty is forbidden; use posix_spawn with libandroidcode_pty_helper.so'
        }

        # Rule 6: Principle VI -- No applicationIdSuffix ".debug" on sideload flavor
        if ($f.Name -match 'build\.gradle' -and $text -match 'applicationIdSuffix\s*=?\s*["'']\.debug["'']') {
            Add-Violation 'PRINCIPLE-VI-APPID' $f.FullName $ln 'applicationIdSuffix .debug breaks fixed Termux prefix dev.androidcode.app.sideload'
        }
    }
}

# Rule 7: Verify .gitignore protects RepoPhanTich/ and .env.*
$gitignorePath = Join-Path $RepoRoot '.gitignore'
if (-not (Test-Path $gitignorePath)) {
    Add-Violation 'PRINCIPLE-IV-GITIGNORE' $gitignorePath 1 '.gitignore is missing'
} else {
    $gi = Get-Content $gitignorePath -Raw
    if ($gi -notmatch '(?m)^RepoPhanTich/?\s*$') {
        Add-Violation 'PRINCIPLE-IV-GITIGNORE' $gitignorePath 1 'RepoPhanTich/ must be listed in .gitignore'
    }
    if ($gi -notmatch '(?m)^\.env\.\*\s*$') {
        Add-Violation 'PRINCIPLE-I-GITIGNORE' $gitignorePath 1 '.env.* must be listed in .gitignore'
    }
}

# Rule 8: If compiled .so files exist in jniLibs, verify 16KB ELF alignment
$jniLibs = Join-Path $RepoRoot 'android\app\src\main\jniLibs'
if (Test-Path $jniLibs) {
    $soFiles = Get-ChildItem -Path $jniLibs -Recurse -Filter '*.so' -File -ErrorAction SilentlyContinue
    if ($soFiles.Count -gt 0) {
        $verify16kb = Join-Path $PSScriptRoot 'verify-16kb.ps1'
        if (Test-Path $verify16kb) {
            & $verify16kb -SearchDir $jniLibs
            if ($LASTEXITCODE -ne 0) {
                Add-Violation 'PRINCIPLE-VI-16KB' $jniLibs 1 '16 KB ELF alignment verification failed'
            }
        }
    }
}

if ($violations.Count -gt 0) {
    Write-Error ("Invariant check FAILED with {0} violation(s):`n{1}" -f $violations.Count, ($violations -join "`n"))
    exit 1
}

Write-Output ("PASS: check-invariants.ps1 scanned {0} files -- 0 violations." -f $files.Count)
exit 0
