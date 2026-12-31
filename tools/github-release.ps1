$ErrorActionPreference = 'Stop'
if ($env:GITHUB_RUN_NUMBER -notmatch '^[1-9][0-9]*$') { throw 'Missing build number.' }

# The .NET Framework compiler parses forward slashes as option delimiters.
# Use absolute native paths for sources, output files and embedded resources.
$root = Split-Path -Parent $PSScriptRoot
$app = Join-Path $root 'target\dist\current\hs-bg-overlay.exe'
$out = Join-Path $root 'target\github'
New-Item -Type Directory -Force -Path $out | Out-Null
$csc = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$source = Join-Path $PSScriptRoot 'GitHubSetup.cs'
$shortcut = Join-Path $PSScriptRoot 'RollbertShortcut.cs'
$icon = Join-Path $root 'branding\rollbert\rollbert.ico'
$testSource = Join-Path $PSScriptRoot 'GitHubSetupTests.cs'
$tests = Join-Path $out 'Tests.exe'
$manifest = Join-Path $out 'release.txt'
$setup = Join-Path $root 'target\HS-BG-Setup.exe'

& $csc /nologo /codepage:65001 /target:exe /main:GitHubSetupTests "/out:$tests" $source $shortcut $testSource
if ($LASTEXITCODE) { throw 'Installer test compilation failed.' }
& $tests
if ($LASTEXITCODE) { throw "Installer tests failed ($LASTEXITCODE)." }
$hash = (Get-FileHash -LiteralPath $app -Algorithm SHA256).Hash
"$env:GITHUB_RUN_NUMBER|$hash" | Set-Content -Encoding ascii -LiteralPath $manifest
& $csc /nologo /codepage:65001 /target:winexe /optimize+ /platform:x64 "/win32icon:$icon" "/out:$setup" "/resource:$app,hs-bg-overlay.exe" "/resource:$manifest,release.txt" $source $shortcut
if ($LASTEXITCODE) { throw 'Installer compilation failed.' }
if ((Get-Item -LiteralPath $setup).Length -gt 96MB) { throw 'Installer exceeds download limit.' }
$assembly = [Reflection.Assembly]::LoadFile($setup)
$stream = $assembly.GetManifestResourceStream('hs-bg-overlay.exe')
try {
    if ((Get-FileHash -InputStream $stream -Algorithm SHA256).Hash -ne $hash) {
        throw 'Embedded application checksum mismatch.'
    }
} finally { $stream.Dispose() }
