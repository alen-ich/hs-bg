param([Parameter(Mandatory)][string]$OutputPath)
$ErrorActionPreference = 'Stop'
$compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$options = @(
    '/nologo', '/codepage:65001', '/optimize+', '/platform:x64',
    "/win32icon:$PSScriptRoot\..\branding\rollbert\rollbert.ico",
    '/reference:System.Net.Http.dll,System.IO.Compression.dll,System.Web.Extensions.dll'
)
$sources = @("$PSScriptRoot\RollbertShortcut.cs", "$PSScriptRoot\Setup.cs","$PSScriptRoot\HearthstoneLogging.cs", "$PSScriptRoot\GitHubUpdate.cs")
$tests = Join-Path $PSScriptRoot '..\target\SetupTests.exe'
New-Item -ItemType Directory -Force -Path (Split-Path $tests -Parent) | Out-Null
$version = (Select-String -LiteralPath "$PSScriptRoot\..\Cargo.toml" -Pattern '^version = "(\d+\.\d+\.\d+)"').Matches[0].Groups[1].Value
$versionSource = Join-Path $PSScriptRoot '..\target\RollbertVersion.cs'
Set-Content -LiteralPath $versionSource -Encoding Ascii -Value ('[assembly: System.Reflection.AssemblyVersion("' + $version + '")]')
$sources += $versionSource
& $compiler @options /target:exe /main:SetupTests "/out:$tests" @sources "$PSScriptRoot\SetupTests.cs"
if ($LASTEXITCODE) { throw 'Launcher test compilation failed.' }
& $tests
if ($LASTEXITCODE) { throw "Launcher tests failed ($LASTEXITCODE)." }
& $compiler @options /target:winexe "/out:$OutputPath" @sources
if ($LASTEXITCODE) { throw 'Launcher compilation failed.' }
