param(
    [string]$SearchDir = '',
    [string]$ApkPath = '',
    [string]$NdkHome = ''
)

# BUG-6: verify 16 KB page-size readiness of EVERY native library that ships.
#   -SearchDir <dir>        every *.so under the directory (default: android\app\src\main\jniLibs)
#   -ApkPath a.apk[,b.apk]  every *.so inside each APK, third-party libraries included
# Per .so: valid little-endian ELF32/ELF64, at least one PT_LOAD, and every PT_LOAD p_align is a
# multiple of 0x4000 (16 KB). Per stored (uncompressed) .so inside an APK: the zip data offset must
# be 16 KB aligned (what `zipalign -P 16` enforces). Built-in ELF/zip parser, so no llvm-readelf or
# zipalign is needed; -NdkHome is accepted only for backward compatibility with old callers.
# Exit 0 = PASS, 1 = FAIL. An APK that contains no .so at all is a FAIL (nothing was verified).

$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$defaultJni = Join-Path $repoRoot 'android\app\src\main\jniLibs'
$minAlign = 16384
$failed = New-Object System.Collections.Generic.List[string]
$checked = 0

function Add-Fail([string]$Message) { $script:failed.Add($Message) }

function Test-Elf([byte[]]$b, [string]$label) {
    if ($b.Length -lt 52 -or $b[0] -ne 0x7F -or $b[1] -ne 0x45 -or $b[2] -ne 0x4C -or $b[3] -ne 0x46) {
        Add-Fail "${label}: not an ELF file"; return
    }
    if ($b[5] -ne 1) { Add-Fail "${label}: not little-endian ELF"; return }
    if ($b[4] -eq 2) {
        if ($b.Length -lt 64) { Add-Fail "${label}: truncated ELF64 header"; return }
        $phoff = [int64][BitConverter]::ToUInt64($b, 32)
        $phentsize = [int][BitConverter]::ToUInt16($b, 54)
        $phnum = [int][BitConverter]::ToUInt16($b, 56)
        $alignOff = 48; $alignSize = 8
    } elseif ($b[4] -eq 1) {
        $phoff = [int64][BitConverter]::ToUInt32($b, 28)
        $phentsize = [int][BitConverter]::ToUInt16($b, 42)
        $phnum = [int][BitConverter]::ToUInt16($b, 44)
        $alignOff = 28; $alignSize = 4
    } else {
        Add-Fail "${label}: unknown ELF class $($b[4])"; return
    }
    $loads = 0
    $bad = $false
    for ($i = 0; $i -lt $phnum; $i++) {
        $o = $phoff + [int64]$i * $phentsize
        if ($phentsize -lt ($alignOff + $alignSize) -or ($o + $phentsize) -gt $b.Length) {
            Add-Fail "${label}: truncated or invalid program header table"; return
        }
        if ([BitConverter]::ToUInt32($b, [int]$o) -ne 1) { continue }
        $loads++
        if ($alignSize -eq 8) {
            $a = [uint64][BitConverter]::ToUInt64($b, [int]($o + $alignOff))
        } else {
            $a = [uint64][BitConverter]::ToUInt32($b, [int]($o + $alignOff))
        }
        if ($a -lt $minAlign -or ($a % $minAlign) -ne 0) {
            Add-Fail ("${label}: LOAD segment #{0} p_align=0x{1:X} (must be a multiple of 0x4000 / 16KB)" -f $loads, $a)
            $bad = $true
        }
    }
    if ($loads -eq 0) { Add-Fail "${label}: no LOAD program headers found"; return }
    if (-not $bad) {
        $script:checked++
        Write-Output "PASS (16KB / >=0x4000, $loads LOAD): $label"
    }
}

function Test-Apk([string]$apk) {
    if (-not (Test-Path -LiteralPath $apk -PathType Leaf)) { Add-Fail "${apk}: APK not found"; return }
    try {
        $b = [IO.File]::ReadAllBytes($apk)
        $eocd = -1
        $lowest = [Math]::Max(0, $b.Length - 22 - 65535)
        for ($i = $b.Length - 22; $i -ge $lowest; $i--) {
            if ($b[$i] -eq 0x50 -and $b[$i + 1] -eq 0x4B -and $b[$i + 2] -eq 5 -and $b[$i + 3] -eq 6) { $eocd = $i; break }
        }
        if ($eocd -lt 0) { Add-Fail "${apk}: not a valid zip/APK (no end-of-central-directory record)"; return }
        $n = [int][BitConverter]::ToUInt16($b, $eocd + 10)
        $cdOff = [int64][BitConverter]::ToUInt32($b, $eocd + 16)
        if ($n -eq 0xFFFF -or $cdOff -eq 0xFFFFFFFF) { Add-Fail "${apk}: zip64 archives are not supported by this check"; return }
        $p = $cdOff
        $soCount = 0
        for ($e = 0; $e -lt $n; $e++) {
            if ([BitConverter]::ToUInt32($b, [int]$p) -ne 0x02014b50) { Add-Fail "${apk}: corrupt central directory"; return }
            $method = [int][BitConverter]::ToUInt16($b, [int]$p + 10)
            $csize = [int64][BitConverter]::ToUInt32($b, [int]$p + 20)
            $usize = [int64][BitConverter]::ToUInt32($b, [int]$p + 24)
            $nlen = [int][BitConverter]::ToUInt16($b, [int]$p + 28)
            $elen = [int][BitConverter]::ToUInt16($b, [int]$p + 30)
            $clen = [int][BitConverter]::ToUInt16($b, [int]$p + 32)
            $lho = [int64][BitConverter]::ToUInt32($b, [int]$p + 42)
            $name = [Text.Encoding]::ASCII.GetString($b, [int]$p + 46, $nlen)
            $p += 46 + $nlen + $elen + $clen
            if ($name -notlike '*.so') { continue }
            $soCount++
            $label = "$apk!/$name"
            if ([BitConverter]::ToUInt32($b, [int]$lho) -ne 0x04034b50) { Add-Fail "${label}: corrupt local file header"; continue }
            $dataOff = $lho + 30 + [BitConverter]::ToUInt16($b, [int]$lho + 26) + [BitConverter]::ToUInt16($b, [int]$lho + 28)
            if (($dataOff + $csize) -gt $b.Length) { Add-Fail "${label}: entry data runs past end of file"; continue }
            if ($method -eq 0) {
                if (($dataOff % $minAlign) -ne 0) {
                    Add-Fail ("${label}: stored .so data offset {0} is not 16KB aligned in the APK (zipalign -P 16)" -f $dataOff)
                }
                $elf = New-Object byte[] ([int]$usize)
                [Array]::Copy($b, [long]$dataOff, $elf, [long]0, [long]$usize)
            } elseif ($method -eq 8) {
                $ms = [IO.MemoryStream]::new($b, [int]$dataOff, [int]$csize)
                $ds = New-Object IO.Compression.DeflateStream($ms, [IO.Compression.CompressionMode]::Decompress)
                $out = New-Object IO.MemoryStream
                $ds.CopyTo($out)
                $elf = $out.ToArray()
            } else {
                Add-Fail "${label}: unsupported zip compression method $method"; continue
            }
            Test-Elf $elf $label
        }
        if ($soCount -eq 0) { Add-Fail "${apk}: APK contains no .so files (nothing verified)" }
    } catch {
        Add-Fail "${apk}: could not be parsed: $($_.Exception.Message)"
    }
}

$apks = @($ApkPath -split ',' | ForEach-Object { $_.Trim() } | Where-Object { $_ -ne '' })
if ($PSBoundParameters.ContainsKey('ApkPath') -and $apks.Count -eq 0) { Add-Fail '-ApkPath was given but is empty' }
$explicitDir = $PSBoundParameters.ContainsKey('SearchDir')
$scanDir = $explicitDir -or (-not $PSBoundParameters.ContainsKey('ApkPath'))

if ($scanDir) {
    if (-not $explicitDir) { $SearchDir = $defaultJni }
    if (-not (Test-Path -LiteralPath $SearchDir -PathType Container)) {
        if ($explicitDir) { Add-Fail "${SearchDir}: directory not found" }
        else { Write-Output "INFO: SearchDir '$SearchDir' does not exist yet -- skipping 16KB check." }
    } else {
        $soFiles = @(Get-ChildItem -LiteralPath $SearchDir -Recurse -Filter '*.so' -File)
        if ($soFiles.Count -eq 0) {
            if ($explicitDir) { Add-Fail "${SearchDir}: no .so files found (nothing verified)" }
            else { Write-Output "INFO: No .so files found under '$SearchDir'." }
        }
        foreach ($so in $soFiles) {
            try { Test-Elf ([IO.File]::ReadAllBytes($so.FullName)) $so.FullName }
            catch { Add-Fail "$($so.FullName): could not be parsed: $($_.Exception.Message)" }
        }
    }
}

foreach ($apk in $apks) { Test-Apk $apk }

if ($failed.Count -gt 0) {
    Write-Output ('FAIL: 16KB check found {0} problem(s):' -f $failed.Count)
    foreach ($m in $failed) { Write-Output ('  ' + $m) }
    exit 1
}
Write-Output ('PASS: All {0} ELF binaries are 16KB aligned.' -f $checked)
exit 0
