# Tests for scripts/verify-16kb.ps1 (BUG-6). Plain PowerShell 5.1, no Pester dependency.
# Builds synthetic ELF and APK (zip) fixtures in a temp dir, runs the script as a child process
# and asserts on exit code and output. Exit 0 = all cases behaved as expected.
param(
    [string]$Script = (Join-Path $PSScriptRoot '..\verify-16kb.ps1')
)

$ErrorActionPreference = 'Stop'
$Script = (Resolve-Path $Script).Path
$work = Join-Path ([IO.Path]::GetTempPath()) ('v16kb-test-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work | Out-Null
$script:failures = 0
$script:cases = 0

function New-Elf64([uint64[]]$Aligns) {
    $ms = New-Object IO.MemoryStream
    $bw = New-Object IO.BinaryWriter($ms)
    $bw.Write([byte[]](0x7F, 0x45, 0x4C, 0x46, 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0))
    $bw.Write([uint16]3); $bw.Write([uint16]183); $bw.Write([uint32]1)
    $bw.Write([uint64]0); $bw.Write([uint64]64); $bw.Write([uint64]0); $bw.Write([uint32]0)
    $bw.Write([uint16]64); $bw.Write([uint16]56); $bw.Write([uint16]($Aligns.Count + 1))
    $bw.Write([uint16]64); $bw.Write([uint16]0); $bw.Write([uint16]0)
    # PT_NOTE with tiny align: must be ignored by the checker (only LOAD counts)
    $bw.Write([uint32]4); $bw.Write([uint32]4)
    $bw.Write([uint64]0); $bw.Write([uint64]0); $bw.Write([uint64]0); $bw.Write([uint64]0); $bw.Write([uint64]0)
    $bw.Write([uint64]4)
    foreach ($a in $Aligns) {
        $bw.Write([uint32]1); $bw.Write([uint32]5)
        $bw.Write([uint64]0); $bw.Write([uint64]0); $bw.Write([uint64]0); $bw.Write([uint64]0); $bw.Write([uint64]0)
        $bw.Write([uint64]$a)
    }
    $bw.Flush()
    return , $ms.ToArray()
}

function New-Elf32([uint32[]]$Aligns) {
    $ms = New-Object IO.MemoryStream
    $bw = New-Object IO.BinaryWriter($ms)
    $bw.Write([byte[]](0x7F, 0x45, 0x4C, 0x46, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0))
    $bw.Write([uint16]3); $bw.Write([uint16]40); $bw.Write([uint32]1)
    $bw.Write([uint32]0); $bw.Write([uint32]52); $bw.Write([uint32]0); $bw.Write([uint32]0)
    $bw.Write([uint16]52); $bw.Write([uint16]32); $bw.Write([uint16]($Aligns.Count))
    $bw.Write([uint16]40); $bw.Write([uint16]0); $bw.Write([uint16]0)
    foreach ($a in $Aligns) {
        $bw.Write([uint32]1); $bw.Write([uint32]0); $bw.Write([uint32]0); $bw.Write([uint32]0)
        $bw.Write([uint32]0); $bw.Write([uint32]0); $bw.Write([uint32]5); $bw.Write([uint32]$a)
    }
    $bw.Flush()
    return , $ms.ToArray()
}

# Entry Mode: deflate | stored-aligned | stored-misaligned | stored-plain
function New-Zip([string]$Path, $Entries) {
    $ms = New-Object IO.MemoryStream
    $bw = New-Object IO.BinaryWriter($ms)
    $central = New-Object System.Collections.Generic.List[object]
    foreach ($e in $Entries) {
        $name = [Text.Encoding]::ASCII.GetBytes($e.Name)
        $raw = [byte[]]$e.Bytes
        $method = 0
        $data = $raw
        $pad = 0
        $lho = [uint32]$ms.Position
        if ($e.Mode -eq 'deflate') {
            $cms = New-Object IO.MemoryStream
            $ds = New-Object IO.Compression.DeflateStream($cms, [IO.Compression.CompressionMode]::Compress, $true)
            $ds.Write($raw, 0, $raw.Length)
            $ds.Close()
            $data = $cms.ToArray()
            $method = 8
        } elseif ($e.Mode -eq 'stored-aligned' -or $e.Mode -eq 'stored-misaligned') {
            $dataOff = [int64]$ms.Position + 30 + $name.Length
            $want = 0
            if ($e.Mode -eq 'stored-misaligned') { $want = 100 }
            $pad = [int]((((($want - ($dataOff % 16384)) % 16384) + 16384) % 16384))
        }
        $bw.Write([uint32]0x04034b50); $bw.Write([uint16]20); $bw.Write([uint16]0); $bw.Write([uint16]$method)
        $bw.Write([uint16]0); $bw.Write([uint16]0x21); $bw.Write([uint32]0)
        $bw.Write([uint32]$data.Length); $bw.Write([uint32]$raw.Length)
        $bw.Write([uint16]$name.Length); $bw.Write([uint16]$pad)
        $bw.Write($name)
        if ($pad -gt 0) { $bw.Write((New-Object byte[] $pad)) }
        $bw.Write($data)
        $central.Add(@{ Name = $name; Method = $method; CSize = $data.Length; USize = $raw.Length; Lho = $lho })
    }
    $cdOff = [uint32]$ms.Position
    foreach ($c in $central) {
        $bw.Write([uint32]0x02014b50); $bw.Write([uint16]20); $bw.Write([uint16]20); $bw.Write([uint16]0)
        $bw.Write([uint16]$c.Method); $bw.Write([uint16]0); $bw.Write([uint16]0x21); $bw.Write([uint32]0)
        $bw.Write([uint32]$c.CSize); $bw.Write([uint32]$c.USize)
        $bw.Write([uint16]$c.Name.Length); $bw.Write([uint16]0); $bw.Write([uint16]0)
        $bw.Write([uint16]0); $bw.Write([uint16]0); $bw.Write([uint32]0); $bw.Write([uint32]$c.Lho)
        $bw.Write($c.Name)
    }
    $cdSize = [uint32]($ms.Position - $cdOff)
    $bw.Write([uint32]0x06054b50); $bw.Write([uint16]0); $bw.Write([uint16]0)
    $bw.Write([uint16]$central.Count); $bw.Write([uint16]$central.Count)
    $bw.Write([uint32]$cdSize); $bw.Write([uint32]$cdOff); $bw.Write([uint16]0)
    $bw.Flush()
    [IO.File]::WriteAllBytes($Path, $ms.ToArray())
}

function Invoke-Verify([string[]]$ArgList) {
    $ErrorActionPreference = 'Continue'
    $o = & powershell -NoProfile -ExecutionPolicy Bypass -File $Script @ArgList 2>&1 | Out-String
    return [pscustomobject]@{ Code = $LASTEXITCODE; Out = $o }
}

function Assert-Case([string]$Name, [bool]$ExpectPass, $Result, [string]$MustContain = '') {
    $script:cases++
    $gotPass = ($Result.Code -eq 0)
    $ok = ($gotPass -eq $ExpectPass)
    if ($ok -and $MustContain -ne '' -and $Result.Out -notmatch [regex]::Escape($MustContain)) { $ok = $false }
    if ($ok) {
        Write-Output ('ok     - ' + $Name)
    } else {
        $script:failures++
        Write-Output ('NOT OK - ' + $Name + ' (exit=' + $Result.Code + ', expectPass=' + $ExpectPass + ', mustContain=' + $MustContain + ')')
        Write-Output ($Result.Out.TrimEnd())
    }
}

try {
    $good = New-Elf64 @(0x4000, 0x4000, 0x10000)
    $bad4k = New-Elf64 @(0x4000, 0x1000)
    $all4k = New-Elf64 @(0x1000, 0x1000)
    $manifest = [Text.Encoding]::ASCII.GetBytes('manifest')

    # --- directory mode (-SearchDir) ---
    $d1 = Join-Path $work 'dir-good'; New-Item -ItemType Directory -Path $d1 | Out-Null
    [IO.File]::WriteAllBytes((Join-Path $d1 'libgood.so'), $good)
    Assert-Case 'SearchDir: valid 16KB ELF passes' $true (Invoke-Verify @('-SearchDir', $d1))

    $d2 = Join-Path $work 'dir-bad'; New-Item -ItemType Directory -Path $d2 | Out-Null
    [IO.File]::WriteAllBytes((Join-Path $d2 'libgood.so'), $good)
    [IO.File]::WriteAllBytes((Join-Path $d2 'libthirdparty.so'), $all4k)
    Assert-Case 'SearchDir: one 4096-aligned .so fails and is named' $false (Invoke-Verify @('-SearchDir', $d2)) 'libthirdparty.so'

    $d3 = Join-Path $work 'dir-mixed'; New-Item -ItemType Directory -Path $d3 | Out-Null
    [IO.File]::WriteAllBytes((Join-Path $d3 'libmixed.so'), $bad4k)
    Assert-Case 'SearchDir: one bad LOAD segment among good ones fails' $false (Invoke-Verify @('-SearchDir', $d3)) 'libmixed.so'

    $d4 = Join-Path $work 'dir-garbage'; New-Item -ItemType Directory -Path $d4 | Out-Null
    [IO.File]::WriteAllBytes((Join-Path $d4 'libgarbage.so'), [Text.Encoding]::ASCII.GetBytes('this is not an elf file at all, just text padding padding'))
    Assert-Case 'SearchDir: non-ELF .so fails' $false (Invoke-Verify @('-SearchDir', $d4)) 'libgarbage.so'

    $d5 = Join-Path $work 'dir-elf32'; New-Item -ItemType Directory -Path $d5 | Out-Null
    [IO.File]::WriteAllBytes((Join-Path $d5 'libarm32.so'), (New-Elf32 @(0x4000, 0x4000)))
    Assert-Case 'SearchDir: ELF32 with 0x4000 passes' $true (Invoke-Verify @('-SearchDir', $d5))
    $d6 = Join-Path $work 'dir-elf32bad'; New-Item -ItemType Directory -Path $d6 | Out-Null
    [IO.File]::WriteAllBytes((Join-Path $d6 'libarm32.so'), (New-Elf32 @(0x1000)))
    Assert-Case 'SearchDir: ELF32 with 0x1000 fails' $false (Invoke-Verify @('-SearchDir', $d6)) 'libarm32.so'

    # --- APK mode (-ApkPath): every .so inside, including third-party ones ---
    $apkGood = Join-Path $work 'good.apk'
    New-Zip $apkGood @(
        @{ Name = 'AndroidManifest.xml'; Bytes = $manifest; Mode = 'stored-plain' },
        @{ Name = 'lib/arm64-v8a/libandroidcode.so'; Bytes = $good; Mode = 'deflate' },
        @{ Name = 'lib/arm64-v8a/libandroidx.graphics.path.so'; Bytes = $good; Mode = 'deflate' },
        @{ Name = 'lib/x86_64/libstored.so'; Bytes = $good; Mode = 'stored-aligned' }
    )
    Assert-Case 'ApkPath: valid APK (deflated + zip-aligned stored .so) passes' $true (Invoke-Verify @('-ApkPath', $apkGood))

    $apkThird = Join-Path $work 'third.apk'
    New-Zip $apkThird @(
        @{ Name = 'lib/arm64-v8a/libandroidcode.so'; Bytes = $good; Mode = 'deflate' },
        @{ Name = 'lib/arm64-v8a/libthird.so'; Bytes = $all4k; Mode = 'deflate' }
    )
    Assert-Case 'ApkPath: 4096-aligned third-party .so inside APK fails and is named' $false (Invoke-Verify @('-ApkPath', $apkThird)) 'libthird.so'

    $apkMis = Join-Path $work 'misaligned.apk'
    New-Zip $apkMis @(
        @{ Name = 'lib/arm64-v8a/libstored.so'; Bytes = $good; Mode = 'stored-misaligned' }
    )
    Assert-Case 'ApkPath: stored .so not 16KB zip-aligned fails' $false (Invoke-Verify @('-ApkPath', $apkMis)) 'libstored.so'

    $apkNone = Join-Path $work 'noso.apk'
    New-Zip $apkNone @(@{ Name = 'AndroidManifest.xml'; Bytes = $manifest; Mode = 'stored-plain' })
    Assert-Case 'ApkPath: APK without any .so fails (nothing was verified)' $false (Invoke-Verify @('-ApkPath', $apkNone))

    Assert-Case 'ApkPath: missing APK file fails' $false (Invoke-Verify @('-ApkPath', (Join-Path $work 'does-not-exist.apk')))

    $notZip = Join-Path $work 'notzip.apk'
    [IO.File]::WriteAllBytes($notZip, [Text.Encoding]::ASCII.GetBytes('definitely not a zip archive, just some text bytes here'))
    Assert-Case 'ApkPath: corrupt APK fails' $false (Invoke-Verify @('-ApkPath', $notZip))

    Assert-Case 'ApkPath: two APKs given, one bad, fails' $false (Invoke-Verify @('-ApkPath', ($apkGood + ',' + $apkThird))) 'libthird.so'
    Assert-Case 'ApkPath: two valid APKs pass' $true (Invoke-Verify @('-ApkPath', ($apkGood + ',' + $apkGood)))
}
finally {
    Remove-Item -Recurse -Force -Path $work -ErrorAction SilentlyContinue
}

Write-Output ('{0} case(s), {1} failure(s).' -f $script:cases, $script:failures)
if ($script:failures -gt 0) { exit 1 }
exit 0
