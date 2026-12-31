$ErrorActionPreference = 'Stop'
if ($env:HS_BG_BUILD -notmatch '^[1-9][0-9]*$') { throw 'Missing build number.' }

# The .NET Framework compiler parses forward slashes as option delimiters.
# Use absolute native paths for sources, output files and embedded resources.
$root = Split-Path -Parent $PSScriptRoot
$app = Join-Path $root 'target\release\hs-bg-overlay.exe'
$out = Join-Path $root 'target\github'
New-Item -Type Directory -Force -Path $out | Out-Null
$csc = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$source = Join-Path $PSScriptRoot 'GitHubSetup.cs'
$testSource = Join-Path $PSScriptRoot 'GitHubSetupTests.cs'
$tests = Join-Path $out 'Tests.exe'
$manifest = Join-Path $out 'release.txt'
$setup = Join-Path $out 'HS-BG-Setup.exe'

& $csc /nologo /codepage:65001 /target:exe /main:GitHubSetupTests "/out:$tests" $source $testSource
if ($LASTEXITCODE) { throw 'Installer test compilation failed.' }
& $tests
if ($LASTEXITCODE) { throw "Installer tests failed ($LASTEXITCODE)." }
$hash = (Get-FileHash -LiteralPath $app -Algorithm SHA256).Hash
"$env:HS_BG_BUILD|$hash" | Set-Content -Encoding ascii -LiteralPath $manifest
& $csc /nologo /codepage:65001 /target:winexe /optimize+ /platform:x64 "/out:$setup" "/resource:$app,hs-bg-overlay.exe" "/resource:$manifest,release.txt" $source
if ($LASTEXITCODE) { throw 'Installer compilation failed.' }
if ((Get-Item -LiteralPath $setup).Length -gt 96MB) { throw 'Installer exceeds download limit.' }
$assembly = [Reflection.Assembly]::LoadFile($setup)
$stream = $assembly.GetManifestResourceStream('hs-bg-overlay.exe')
try {
    if ((Get-FileHash -InputStream $stream -Algorithm SHA256).Hash -ne $hash) {
        throw 'Embedded application checksum mismatch.'
    }
} finally { $stream.Dispose() }
