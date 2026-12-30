param([string]$Catalogue)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $root
$local = Join-Path $root 'target/poc-tools'
$cargo = 'cargo'
if (Test-Path "$local/cargo/bin/cargo.exe") {
    $env:CARGO_HOME = "$local/cargo"
    $env:RUSTUP_HOME = "$local/rustup"
    $env:Path = "$local/mingw64/bin;$env:Path"
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = "$local/mingw64/bin/gcc.exe"
    $cargo = "$env:CARGO_HOME/bin/cargo.exe"
}
if (!$Catalogue) {
    $Catalogue = Get-ChildItem 'target/release/bg-names-*.json' |
        Where-Object { $_.BaseName -match '^bg-names-\d+$' } |
        Sort-Object { [int]$_.BaseName.Substring(9) } -Descending |
        Select-Object -First 1 -ExpandProperty FullName
}
if (!$Catalogue -or (Split-Path $Catalogue -Leaf) -notmatch '^bg-names-(\d+)\.json$') {
    throw 'Supply -Catalogue with a matching bg-names-<build>.json file.'
}
$build = $Matches[1]
$version = ((Get-Content Cargo.toml | Select-String '^version = "([^"]+)"').Matches[0].Groups[1].Value)
& $cargo build --locked --offline --release --target-dir target/package
if ($LASTEXITCODE) { throw 'Overlay build failed' }
$out = Join-Path $root 'target/dist/current'
New-Item -Type Directory -Force -Path $out | Out-Null
& "$env:WINDIR/Microsoft.NET/Framework64/v4.0.30319/csc.exe" /nologo /target:winexe /codepage:65001 /optimize+ /out:"$out/Setup.exe" tools\Setup.cs
if ($LASTEXITCODE) { throw 'Setup build failed' }
Copy-Item -LiteralPath target/package/release/hs-bg-overlay.exe -Destination $out -Force
Copy-Item -LiteralPath $Catalogue -Destination $out -Force
$exeHash = (Get-FileHash -LiteralPath "$out/hs-bg-overlay.exe").Hash
$dbHash = (Get-FileHash -LiteralPath "$out/bg-names-$build.json").Hash
$release = "$version|$([DateTime]::UtcNow.Ticks)|$build|$exeHash|$dbHash"
Set-Content -Path "$out/release.tmp" -Value $release -Encoding Ascii
Move-Item -LiteralPath "$out/release.tmp" -Destination "$out/release.txt" -Force
Write-Output "$out\Setup.exe"
Write-Output $release
