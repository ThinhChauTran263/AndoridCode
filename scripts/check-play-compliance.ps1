param(
    [string]$RepoRoot = '',
    [string]$ApkPath = '',
    [string]$SideloadReleaseApkPath = '',
    [string]$DumpDir = '',
    [switch]$SkipSourceCheck
)

$ErrorActionPreference = 'Stop'
if (-not $RepoRoot) {
    $RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
}
Add-Type -AssemblyName System.IO.Compression.FileSystem

$violations = New-Object System.Collections.Generic.List[string]
function Add-Violation([string]$Rule, [string]$Detail) {
    $violations.Add("[$Rule] $Detail")
}

if (-not $ApkPath) {
    $ApkPath = Join-Path $RepoRoot 'android\app\build\outputs\apk\play\debug\app-play-debug.apk'
}

if (-not (Test-Path $ApkPath)) {
    Write-Error "Play APK not found at '$ApkPath'. Build assemblePlayDebug or assemblePlayRelease first."
    exit 1
}

# Locate aapt2 from ANDROID_HOME / ANDROID_SDK_ROOT
$aapt2 = $null
$sdkRoot = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } elseif ($env:ANDROID_SDK_ROOT) { $env:ANDROID_SDK_ROOT } else { 'D:\Android\Sdk' }
$btDir = Join-Path $sdkRoot 'build-tools'
if (Test-Path $btDir) {
    $cand = Get-ChildItem -Path $btDir -Recurse -Filter 'aapt2*' -File -ErrorAction SilentlyContinue | Sort-Object FullName | Select-Object -Last 1
    if ($cand) { $aapt2 = $cand.FullName }
}

if ($DumpDir) {
    New-Item -ItemType Directory -Force -Path $DumpDir | Out-Null
}

# 1. Inspect APK ZIP entries (native libs & assets)
$zip = [System.IO.Compression.ZipFile]::OpenRead($ApkPath)
$hasManifest = $false
$nativeLibs = New-Object System.Collections.Generic.List[string]
$manifestRawBytes = $null
try {
    foreach ($entry in $zip.Entries) {
        $name = $entry.FullName.Replace('\', '/')
        if ($name -eq 'AndroidManifest.xml') {
            $hasManifest = $true
            $ms = New-Object System.IO.MemoryStream
            $s = $entry.Open()
            try { $s.CopyTo($ms) } finally { $s.Dispose() }
            $manifestRawBytes = $ms.ToArray()
            $ms.Dispose()
        }
        if ($name -match '^lib/.*\.so$') {
            $nativeLibs.Add($name)
            if ($name -match '(^|/)libproot[^/]*\.so$' -or $name -match '(^|/)libtalloc[^/]*\.so$') {
                Add-Violation 'I-1-PLAY-FORBIDDEN-SO' "Forbidden native binary inside Play APK: $name"
            }
        }
        if ($name -match '^assets/.*(proot|rootfs|debian.*\.tar|alpine.*\.tar)') {
            Add-Violation 'I-1-PLAY-FORBIDDEN-ASSET' "Forbidden rootfs/proot asset inside Play APK: $name"
        }
    }
} finally {
    $zip.Dispose()
}

if (-not $hasManifest) {
    Add-Violation 'APK-MANIFEST-MISSING' "AndroidManifest.xml missing from APK '$ApkPath'"
}

if ($DumpDir) {
    $nativeLibs | Set-Content -Path (Join-Path $DumpDir 'play-native-libs.txt') -Encoding UTF8
}

# 2. Inspect compiled AndroidManifest.xml inside APK
$manifestDump = ''
$aapt2Ok = $false
if ($aapt2 -and $hasManifest) {
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $aaptOut = & $aapt2 dump xmltree $ApkPath --file AndroidManifest.xml 2>&1
    $aaptEc = $LASTEXITCODE
    $ErrorActionPreference = $prevEap
    if ($aaptEc -eq 0) {
        $aapt2Ok = $true
        $manifestDump = ($aaptOut -join "`n")
        if ($DumpDir) {
            $manifestDump | Set-Content -Path (Join-Path $DumpDir 'play-manifest-xmltree.txt') -Encoding UTF8
        }
    }
}

if ($aapt2Ok) {
    if ($manifestDump -match 'com\.termux') {
        Add-Violation 'I-1-I-2-PLAY-TERMUX-MANIFEST' "Play APK compiled AndroidManifest.xml references 'com.termux'"
    }
    if ($manifestDump -match 'RUN_COMMAND') {
        Add-Violation 'I-1-I-2-PLAY-RUN-COMMAND' "Play APK compiled AndroidManifest.xml declares RUN_COMMAND"
    }
    if ($manifestDump -notmatch 'A:\s+package="dev\.androidcode\.app"') {
        Add-Violation 'I-11-PLAY-APPID' "Play APK compiled AndroidManifest.xml package must remain 'dev.androidcode.app'"
    }
} elseif ($manifestRawBytes) {
    # Fallback scan for synthetic/non-AXML manifests (UTF-8 + UTF-16LE)
    $utf8Text = [System.Text.Encoding]::UTF8.GetString($manifestRawBytes)
    $utf16Text = [System.Text.Encoding]::Unicode.GetString($manifestRawBytes)
    if ($utf8Text -match 'com\.termux|RUN_COMMAND' -or $utf16Text -match 'com\.termux|RUN_COMMAND') {
        Add-Violation 'I-1-I-2-PLAY-TERMUX-RAW' "Play APK manifest bytes reference 'com.termux' or 'RUN_COMMAND'"
    }
}

# 3. Source-level invariants (I-1, I-2)
if (-not $SkipSourceCheck) {
    # 3a. Main & Play manifests must NOT contain com.termux or RUN_COMMAND
    $nonSideloadManifests = @(
        (Join-Path $RepoRoot 'android\app\src\main\AndroidManifest.xml'),
        (Join-Path $RepoRoot 'android\app\src\play\AndroidManifest.xml')
    )
    foreach ($mf in $nonSideloadManifests) {
        if (Test-Path $mf) {
            $raw = Get-Content -Path $mf -Raw
            if ($raw -match 'com\.termux|RUN_COMMAND') {
                Add-Violation 'I-2-TERMUX-OUTSIDE-SIDELOAD' "Termux permission/query found outside src/sideload/AndroidManifest.xml: $mf"
            }
        }
    }

    # 3b. build.gradle.kts play flavor must keep LOCAL_PACKS_ENABLED = false & DISTRIBUTION_FLAVOR = "play"
    $gradlePath = Join-Path $RepoRoot 'android\app\build.gradle.kts'
    if (Test-Path $gradlePath) {
        $gradle = Get-Content -Path $gradlePath -Raw
        if ($gradle -match 'create\("play"\)\s*\{([^}]*)\}') {
            $playBlock = $Matches[1]
            if ($playBlock -notmatch 'LOCAL_PACKS_ENABLED"\s*,\s*"false"') {
                Add-Violation 'I-1-PLAY-LOCAL-PACKS' 'play flavor in build.gradle.kts must set LOCAL_PACKS_ENABLED = false'
            }
            if ($playBlock -notmatch 'DISTRIBUTION_FLAVOR"\s*,\s*"\\"play\\""') {
                Add-Violation 'I-1-PLAY-FLAVOR-NAME' 'play flavor in build.gradle.kts must set DISTRIBUTION_FLAVOR = "play"'
            }
        } else {
            Add-Violation 'I-1-PLAY-BLOCK-MISSING' 'Could not locate create("play") block in build.gradle.kts'
        }
    }

    # 3c. Generated BuildConfig.java for play flavor must confirm LOCAL_PACKS_ENABLED = false
    $buildType = if ($ApkPath -match '[\\/]release[\\/]') { 'release' } else { 'debug' }
    $bcPath = Join-Path $RepoRoot "android\app\build\generated\source\buildConfig\play\$buildType\dev\androidcode\app\BuildConfig.java"
    if (Test-Path $bcPath) {
        $bc = Get-Content -Path $bcPath -Raw
        if ($bc -notmatch 'LOCAL_PACKS_ENABLED\s*=\s*false\s*;') {
            Add-Violation 'I-1-BUILDCONFIG-LOCAL-PACKS' "Generated play BuildConfig does not have LOCAL_PACKS_ENABLED = false ($bcPath)"
        }
        if ($bc -notmatch 'DISTRIBUTION_FLAVOR\s*=\s*"play"\s*;') {
            Add-Violation 'I-1-BUILDCONFIG-FLAVOR' "Generated play BuildConfig does not have DISTRIBUTION_FLAVOR = play ($bcPath)"
        }
    } else {
        Add-Violation 'I-1-BUILDCONFIG-MISSING' "Generated play BuildConfig.java not found at $bcPath"
    }

    # 3d. Play flavor sources must not reference sideload APK download URLs or libproot
    $playSrcDir = Join-Path $RepoRoot 'android\app\src\play'
    if (Test-Path $playSrcDir) {
        Get-ChildItem -Path $playSrcDir -Recurse -File | ForEach-Object {
            $content = Get-Content -Path $_.FullName -Raw -ErrorAction SilentlyContinue
            if ($content -match 'libproot|app-sideload.*\.apk|download.*sideload.*\.apk') {
                Add-Violation 'I-1-PLAY-SOURCE-LEAK' "Play source file references proot or sideload APK download: $($_.FullName)"
            }
        }
    }

    # 3e. Until P2-06 is unlocked, sideloadRelease source/APK must NEVER contain libproot* / libtalloc*
    $sideloadReleaseJni = Join-Path $RepoRoot 'android\app\src\sideloadRelease\jniLibs'
    if (Test-Path $sideloadReleaseJni) {
        Get-ChildItem -Path $sideloadReleaseJni -Recurse -File -Filter '*.so' | ForEach-Object {
            if ($_.Name -match '^(libproot|libtalloc)') {
                Add-Violation 'SIDELOAD-RELEASE-FORBIDDEN-SO' "Forbidden proot/talloc binary in sideloadRelease jniLibs: $($_.FullName)"
            }
        }
    }
    $sideloadMainJni = Join-Path $RepoRoot 'android\app\src\sideload\jniLibs'
    if (Test-Path $sideloadMainJni) {
        Get-ChildItem -Path $sideloadMainJni -Recurse -File -Filter '*.so' | ForEach-Object {
            if ($_.Name -match '^(libproot|libtalloc)') {
                Add-Violation 'SIDELOAD-MAIN-FORBIDDEN-SO' "Forbidden proot/talloc binary in src/sideload/jniLibs (must be sideloadDebug-only until P2-06): $($_.FullName)"
            }
        }
    }
}

# 4. If a sideloadRelease APK is passed or built on disk, verify it contains zero libproot*/libtalloc*
$releaseCandidates = @()
if ($SideloadReleaseApkPath) {
    $releaseCandidates += $SideloadReleaseApkPath
} else {
    $defaultRelDir = Join-Path $RepoRoot 'android\app\build\outputs\apk\sideload\release'
    if (Test-Path $defaultRelDir) {
        $releaseCandidates += (Get-ChildItem -Path $defaultRelDir -Filter '*.apk' -File).FullName
    }
}
foreach ($relApk in $releaseCandidates) {
    if ($relApk -and (Test-Path $relApk)) {
        $rz = [System.IO.Compression.ZipFile]::OpenRead($relApk)
        try {
            foreach ($entry in $rz.Entries) {
                $name = $entry.FullName.Replace('\', '/')
                if ($name -match '^lib/.*(libproot[^/]*|libtalloc[^/]*)\.so$') {
                    Add-Violation 'SIDELOAD-RELEASE-APK-FORBIDDEN-SO' "Forbidden proot/talloc binary inside sideloadRelease APK ($relApk): $name"
                }
            }
        } finally {
            $rz.Dispose()
        }
    }
}

if ($violations.Count -gt 0) {
    Write-Output "FAIL: check-play-compliance.ps1 found $($violations.Count) violation(s):"
    foreach ($v in $violations) { Write-Output "  $v" }
    exit 1
}

Write-Output ("PASS: check-play-compliance.ps1 verified '{0}' ({1} native libs, aapt2={2}, 0 violations)." -f $ApkPath, $nativeLibs.Count, $aapt2Ok)
exit 0
