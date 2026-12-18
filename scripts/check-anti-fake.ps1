param(
    [string]$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path,
    [string]$BaseRef = 'bots',
    [string]$TargetDir = ''
)

$ErrorActionPreference = 'Stop'
$violations = New-Object System.Collections.Generic.List[string]

function Add-Violation([string]$Rule, [string]$Location, [string]$Detail) {
    $violations.Add("[$Rule] ${Location} -- $Detail")
}

function Is-TestPath([string]$RelPath) {
    $norm = $RelPath.Replace('\', '/')
    return (
        $norm -match '(^|/)tests?/' -or
        $norm -match '/src/test/' -or
        $norm -match '/src/androidTest/' -or
        $norm -match '/__tests__/' -or
        $norm -match '(_tests?|\.test|\.spec|Test)\.(rs|kt|java|ts|tsx|js|mjs)$'
    )
}

function Is-CodeExt([string]$RelPath) {
    return ($RelPath -match '\.(rs|kt|java|ts|tsx|js|mjs|kts|yml|yaml|ps1|sh)$')
}

function Scan-Line([string]$RelPath, [int]$LineNo, [string]$Line, [bool]$IsTest) {
    $trimmed = $Line.Trim()

    # Law 2.4: No empty/fake implementation markers in production code
    if (-not $IsTest -and $RelPath -match '\.(rs|kt|java|ts|tsx|js|mjs)$') {
        $isCommentOnly = ($trimmed -match '^//' -or $trimmed -match '^\*' -or $trimmed -match '^/\*')
        if (-not $isCommentOnly) {
            if ($Line -match '\btodo!\s*\(') {
                Add-Violation 'LAW-2.4-TODO-MACRO' "${RelPath}:${LineNo}" 'todo!() forbidden in production code'
            }
            if ($Line -match '\bunimplemented!\s*\(') {
                Add-Violation 'LAW-2.4-UNIMPLEMENTED-MACRO' "${RelPath}:${LineNo}" 'unimplemented!() forbidden in production code'
            }
            if ($Line -match 'panic!\s*\(\s*"[^"]*(not implemented|unimplemented)') {
                Add-Violation 'LAW-2.4-PANIC-STUB' "${RelPath}:${LineNo}" 'panic!("not implemented") stub forbidden in production code'
            }
        }
        if ($Line -match '//\s*TODO\b' -or $Line -match '//\s*FIXME\b') {
            Add-Violation 'LAW-2.4-TODO-COMMENT' "${RelPath}:${LineNo}" '// TODO or // FIXME forbidden in added production code'
        }
    }

    # Law 2.3: No newly disabled checks or skipped tests
    if ($RelPath -match '\.rs$') {
        if ($Line -match '#\[\s*ignore\b') {
            Add-Violation 'LAW-2.3-RUST-IGNORE' "${RelPath}:${LineNo}" 'New #[ignore] attribute forbidden'
        }
        # BUG-17: outer `#[...]` and inner `#![...]` attributes, `allow` or `expect`, also nested in cfg_attr.
        $isRustComment = ($trimmed -match '^//' -or $trimmed -match '^\*' -or $trimmed -match '^/\*')
        if (-not $isRustComment -and
            $Line -match '#\s*!?\s*\[' -and
            $Line -match '\b(allow|expect)\s*\(\s*clippy::' -and
            $Line -notmatch 'ALLOWLIST\(runtime-4-tier\)') {
            Add-Violation 'LAW-2.3-CLIPPY-ALLOW' "${RelPath}:${LineNo}" 'New #[allow/expect(clippy::...)] or #![...] without ALLOWLIST(runtime-4-tier) justification'
        }
    }
    if ($RelPath -match '\.(kt|java)$' -and $Line -match '@Ignore\b') {
        Add-Violation 'LAW-2.3-JVM-IGNORE' "${RelPath}:${LineNo}" 'New @Ignore annotation forbidden'
    }
    if ($RelPath -match '\.(ts|tsx|js|mjs)$' -and $Line -match '\b(it|test|describe)\.skip\s*\(') {
        Add-Violation 'LAW-2.3-JS-SKIP' "${RelPath}:${LineNo}" 'New .skip() test bypass forbidden'
    }
    if ($RelPath -match '\.(yml|yaml)$' -and $Line -match 'continue-on-error\s*:\s*true') {
        Add-Violation 'LAW-2.3-CI-CONTINUE-ON-ERROR' "${RelPath}:${LineNo}" 'continue-on-error: true forbidden'
    }
    if ($Line -match '(^|\s)-A\s+warnings(\s|$)') {
        Add-Violation 'LAW-2.3-DISABLE-WARNINGS' "${RelPath}:${LineNo}" '-A warnings bypass forbidden'
    }

    # Invariant I-4: Secrets scan (applies to ALL files, including tests and logs)
    if ($Line -match '-----BEGIN (RSA |EC |DSA |OPENSSH |PGP )?PRIVATE KEY-----') {
        Add-Violation 'I-4-PRIVATE-KEY' "${RelPath}:${LineNo}" 'Private key PEM/OpenSSH header detected'
    }
    if ($Line -match '\bsk-[A-Za-z0-9]{20,}\b') {
        Add-Violation 'I-4-API-KEY' "${RelPath}:${LineNo}" 'Live OpenAI/Anthropic-style sk- key detected'
    }
    if ($Line -match '\bghp_[A-Za-z0-9]{30,}\b') {
        Add-Violation 'I-4-GITHUB-PAT' "${RelPath}:${LineNo}" 'GitHub Personal Access Token detected'
    }
    if ($Line -match '\bAKIA[0-9A-Z]{16}\b') {
        Add-Violation 'I-4-AWS-KEY' "${RelPath}:${LineNo}" 'AWS Access Key ID detected'
    }
}

$scannedCount = 0

if ($TargetDir) {
    # Directory scan mode (used for deterministic negative self-tests)
    Get-ChildItem -Path $TargetDir -Recurse -File | ForEach-Object {
        $rel = $_.FullName.Substring($TargetDir.Length).TrimStart('\', '/')
        if (-not (Is-CodeExt $rel)) { return }
        $scannedCount++
        $isTest = Is-TestPath $rel
        $lines = Get-Content -Path $_.FullName -ErrorAction SilentlyContinue
        for ($i = 0; $i -lt $lines.Count; $i++) {
            Scan-Line $rel ($i + 1) $lines[$i] $isTest
        }
    }
} else {
    # Git diff mode against BaseRef (committed + working tree changes)
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $diffOutput = git -C $RepoRoot -c core.safecrlf=false diff --unified=0 $BaseRef -- ':(exclude).agent/' ':(exclude)scripts/check-anti-fake.ps1' ':(exclude)scripts/check-play-compliance.ps1' ':(exclude)*.md' 2>$null
    $diffEc = $LASTEXITCODE
    $ErrorActionPreference = $prevEap
    if ($diffEc -ne 0) {
        Write-Error "git diff against '$BaseRef' failed (exit=$diffEc)"
        exit 1
    }

    $curFile = ''
    $curLine = 0
    $seenFiles = New-Object System.Collections.Generic.HashSet[string]
    foreach ($raw in $diffOutput) {
        if ($raw -match '^\+\+\+ b/(.+)$') {
            $curFile = $Matches[1]
            $null = $seenFiles.Add($curFile)
            continue
        }
        if ($raw -match '^@@ -\d+(?:,\d+)? \+(\d+)(?:,\d+)? @@') {
            $curLine = [int]$Matches[1]
            continue
        }
        if ($raw.StartsWith('+') -and -not $raw.StartsWith('+++')) {
            if ($curFile -and (Is-CodeExt $curFile)) {
                Scan-Line $curFile $curLine $raw.Substring(1) (Is-TestPath $curFile)
            }
            $curLine++
        }
    }

    # Also scan untracked code files (excluding .agent/ and .md)
    $prevEap2 = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $untracked = git -C $RepoRoot ls-files --others --exclude-standard 2>$null
    $ErrorActionPreference = $prevEap2
    foreach ($u in $untracked) {
        if (-not $u) { continue }
        $norm = $u.Replace('\', '/')
        if ($norm.StartsWith('.agent/') -or $norm.EndsWith('.md')) { continue }
        if ($norm -eq 'scripts/check-anti-fake.ps1' -or $norm -eq 'scripts/check-play-compliance.ps1') { continue }
        if (-not (Is-CodeExt $norm)) { continue }
        $null = $seenFiles.Add($norm)
        $full = Join-Path $RepoRoot $u
        if (Test-Path $full) {
            $lines = Get-Content -Path $full -ErrorAction SilentlyContinue
            $isTest = Is-TestPath $norm
            for ($i = 0; $i -lt $lines.Count; $i++) {
                Scan-Line $norm ($i + 1) $lines[$i] $isTest
            }
        }
    }
    $scannedCount = $seenFiles.Count
}

if ($violations.Count -gt 0) {
    Write-Output "FAIL: check-anti-fake.ps1 found $($violations.Count) violation(s):"
    foreach ($v in $violations) { Write-Output "  $v" }
    exit 1
}

Write-Output ("PASS: check-anti-fake.ps1 scanned {0} file(s) -- 0 violations." -f $scannedCount)
exit 0
