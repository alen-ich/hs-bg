param([Parameter(Mandatory)][string]$OutputPath)
$ErrorActionPreference = 'Stop'
$compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$options = @(
    '/nologo', '/codepage:65001', '/optimize+', '/platform:x64',
    '/reference:System.Net.Http.dll,System.IO.Compression.dll,System.Web.Extensions.dll'
)
$sources = @("$PSScriptRoot\Setup.cs", "$PSScriptRoot\GitHubUpdate.cs")
$tests = Join-Path $PSScriptRoot '..\target\SetupTests.exe'
New-Item -ItemType Directory -Force -Path (Split-Path $tests -Parent) | Out-Null
& $compiler @options /target:exe /main:SetupTests "/out:$tests" @sources "$PSScriptRoot\SetupTests.cs"
if ($LASTEXITCODE) { throw 'Launcher test compilation failed.' }
& $tests
if ($LASTEXITCODE) { throw "Launcher tests failed ($LASTEXITCODE)." }
& $compiler @options /target:winexe "/out:$OutputPath" @sources
if ($LASTEXITCODE) { throw 'Launcher compilation failed.' }
