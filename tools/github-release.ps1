$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
if ($env:HS_BG_BUILD -notmatch '^[1-9][0-9]*$') { throw 'Missing build number.' }
$app = 'target/release/hs-bg-overlay.exe'
$out = 'target/github'
New-Item -Type Directory -Force -Path $out | Out-Null
$csc = "$env:WINDIR/Microsoft.NET/Framework64/v4.0.30319/csc.exe"
& $csc /nologo /codepage:65001 /target:exe /main:GitHubSetupTests "/out:$out/Tests.exe" tools/GitHubSetup.cs tools/GitHubSetupTests.cs
if ($LASTEXITCODE) { throw 'Installer test compilation failed.' }
& "$out/Tests.exe"
if ($LASTEXITCODE) { throw "Installer tests failed ($LASTEXITCODE)." }
$hash = (Get-FileHash -LiteralPath $app -Algorithm SHA256).Hash
"$env:HS_BG_BUILD|$hash" | Set-Content -Encoding ascii "$out/release.txt"
$setup = "$out/HS-BG-Setup.exe"
& $csc /nologo /codepage:65001 /target:winexe /optimize+ /platform:x64 "/out:$setup" "/resource:$app,hs-bg-overlay.exe" "/resource:$out/release.txt,release.txt" tools/GitHubSetup.cs
if ($LASTEXITCODE) { throw 'Installer compilation failed.' }
if ((Get-Item $setup).Length -gt 96MB) { throw 'Installer exceeds download limit.' }
$assembly = [Reflection.Assembly]::LoadFile((Resolve-Path $setup).Path)
$stream = $assembly.GetManifestResourceStream('hs-bg-overlay.exe')
try {
    if ((Get-FileHash -InputStream $stream -Algorithm SHA256).Hash -ne $hash) {
        throw 'Embedded application checksum mismatch.'
    }
} finally { $stream.Dispose() }
