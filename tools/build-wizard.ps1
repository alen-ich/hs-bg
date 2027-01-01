param([string]$BuildNumber)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$work = Join-Path $root 'target\wizard'
$out = Join-Path $root 'target\dist\standalone'
New-Item -ItemType Directory -Force -Path $work,$out | Out-Null
$resources = @("/resource:$PSScriptRoot\Wizard.xaml,Wizard.xaml", "/resource:$root\branding\rollbert\rollbert.png,rollbert.png")
if ($BuildNumber) {
    if ($BuildNumber -notmatch '^[1-9]\d*$') { throw 'Invalid build number.' }
    $source = Join-Path $root 'target\dist\current'
    $version = (Get-Content "$source\release.txt" -Raw).Split('|')[0]
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Invalid version.' }
    $folder = Join-Path $work 'github'
    New-Item -ItemType Directory -Force -Path $folder | Out-Null
    Copy-Item -LiteralPath "$source\hs-bg-overlay.exe" -Destination $folder -Force
    $hash = (Get-FileHash -LiteralPath "$folder\hs-bg-overlay.exe").Hash
    Set-Content -LiteralPath "$folder\release.txt" -Encoding ascii -Value "$BuildNumber|$hash"
} else {
    $folder = Join-Path $root 'target\dist\current'
    $fields = (Get-Content "$folder\release.txt" -Raw).Trim().Split('|')
    if ($fields.Count -ne 5 -or $fields[0] -notmatch '^\d+\.\d+\.\d+$' -or $fields[2] -notmatch '^\d+$') {
        throw 'Invalid local release. Run tools/publish.ps1.'
    }
    $version = $fields[0]
    $resources += @("/resource:$folder\bg-names-$($fields[2]).json,cards.json", "/resource:$folder\Setup.exe,Launcher.exe")
}
$resources += @("/resource:$folder\hs-bg-overlay.exe,hs-bg-overlay.exe", "/resource:$folder\release.txt,release.txt")
$versionFile = Join-Path $work 'Version.cs'
Set-Content -LiteralPath $versionFile -Encoding Ascii -Value ('[assembly: System.Reflection.AssemblyVersion("' + $version + '")]')
$framework = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319'
$compiler = Join-Path $framework 'csc.exe'
$options = @('/nologo','/codepage:65001','/optimize+','/platform:x64',
    "/win32icon:$root\branding\rollbert\rollbert.ico", "/lib:$framework\WPF",
    '/reference:System.Net.Http.dll,System.IO.Compression.dll,System.Web.Extensions.dll',
    '/reference:PresentationCore.dll,PresentationFramework.dll,WindowsBase.dll,System.Xaml.dll')
$shared = @("$PSScriptRoot\InstalledApp.cs","$PSScriptRoot\WizardView.cs",$versionFile)
$uninstall = Join-Path $work 'rollbert-uninstall.exe'
& $compiler @options /target:winexe /main:Uninstall "/out:$uninstall" @shared "$PSScriptRoot\Uninstall.cs" "/resource:$PSScriptRoot\Wizard.xaml,Wizard.xaml" "/resource:$root\branding\rollbert\rollbert.png,rollbert.png"
if ($LASTEXITCODE) { throw 'Uninstaller compilation failed.' }
$resources += "/resource:$uninstall,rollbert-uninstall.exe"
$sources = $shared + @("$PSScriptRoot\RollbertShortcut.cs","$PSScriptRoot\Setup.cs","$PSScriptRoot\HearthstoneLogging.cs","$PSScriptRoot\GitHubUpdate.cs","$PSScriptRoot\Wizard.cs","$PSScriptRoot\WizardInstall.cs")
$exe = Join-Path $work 'rollbert-setup.exe'
$tests = Join-Path $work 'WizardTests.exe'
& $compiler @options /target:winexe /main:Wizard "/out:$exe" @resources @sources
if ($LASTEXITCODE) { throw 'Wizard compilation failed.' }
if ([Reflection.AssemblyName]::GetAssemblyName($exe).Version.ToString(3) -ne $version) {
    throw 'Installer version differs from the client version.'
}
& $compiler @options /target:exe /define:WIZARD_TESTS /main:WizardTests "/out:$tests" @sources "$PSScriptRoot\Uninstall.cs" "$PSScriptRoot\WizardTests.cs"
if ($LASTEXITCODE) { throw 'Wizard test compilation failed.' }
& $tests $exe $folder
if ($LASTEXITCODE) { throw "Wizard tests failed ($LASTEXITCODE)." }
Copy-Item -LiteralPath $exe -Destination $out -Force
Write-Output (Join-Path $out 'rollbert-setup.exe')
