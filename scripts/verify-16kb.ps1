param(
    [string]$SearchDir = (Join-Path (Resolve-Path (Join-Path $PSScriptRoot '..')).Path 'android\app\src\main\jniLibs'),
    [string]$NdkHome = $env:ANDROID_NDK_HOME
)

$ErrorActionPreference = 'Stop'

if (-not $NdkHome -or -not (Test-Path $NdkHome)) {
    $sdkRoot = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { 'D:\Android\Sdk' }
    $ndkBase = Join-Path $sdkRoot 'ndk'
    if (Test-Path $ndkBase) {
        $latest = Get-ChildItem -Path $ndkBase -Directory | Sort-Object Name | Select-Object -Last 1
        if ($latest) { $NdkHome = $latest.FullName }
    }
}

$readelf = $null
if ($NdkHome -and (Test-Path $NdkHome)) {
    $cand = Get-ChildItem -Path (Join-Path $NdkHome 'toolchains\llvm\prebuilt') -Recurse -Filter 'llvm-readelf*' -File -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($cand) { $readelf = $cand.FullName }
}

if (-not (Test-Path $SearchDir)) {
    Write-Output "INFO: SearchDir '$SearchDir' does not exist yet -- skipping 16KB check."
    exit 0
}

$soFiles = Get-ChildItem -Path $SearchDir -Recurse -Filter '*.so' -File
if ($soFiles.Count -eq 0) {
    Write-Output "INFO: No .so files found under '$SearchDir'."
    exit 0
}

if (-not $readelf) {
    Write-Error "llvm-readelf not found. Set ANDROID_NDK_HOME to NDK r28+."
    exit 1
}

$failed = New-Object System.Collections.Generic.List[string]

foreach ($so in $soFiles) {
    $out = & $readelf -lW $so.FullName 2>&1
    if ($LASTEXITCODE -ne 0) {
        $failed.Add("$($so.FullName): llvm-readelf error")
        continue
    }
    $loadLines = $out | Where-Object { $_ -match '^\s*LOAD\s+' }
    if ($loadLines.Count -eq 0) {
        $failed.Add("$($so.FullName): no LOAD program headers found")
        continue
    }
    $badAlign = $false
    foreach ($line in $loadLines) {
        $tokens = ($line.Trim() -split '\s+')
        $alignHex = $tokens[-1]
        try {
            $alignVal = [Convert]::ToInt64($alignHex, 16)
            if ($alignVal -lt 16384 -or ($alignVal % 16384) -ne 0) {
                $failed.Add("$($so.FullName): LOAD segment alignment $alignHex (< 0x4000 / 16KB)")
                $badAlign = $true
            }
        } catch {
            $failed.Add("$($so.FullName): unparseable alignment '$alignHex'")
            $badAlign = $true
        }
    }
    if (-not $badAlign) {
        Write-Output "PASS (16KB / >=0x4000): $($so.FullName)"
    }
}

if ($failed.Count -gt 0) {
    Write-Error ("16KB ELF alignment check FAILED:`n" + ($failed -join "`n"))
    exit 1
}

Write-Output ("PASS: All {0} ELF binaries are 16KB aligned." -f $soFiles.Count)
exit 0
