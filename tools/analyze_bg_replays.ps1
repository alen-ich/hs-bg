param([string]$Folder='target/replays-258741', [switch]$ReuseImport)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
$dir = (Resolve-Path -LiteralPath $Folder).Path
$catalog = (Resolve-Path 'target/release/bg-names-258741.json').Path
if (!$ReuseImport) {
    python tools/import_bg_replays.py $dir
    if ($LASTEXITCODE) { throw 'Replay import failed' }
}
$oldFolder = $env:HS_BG_REPLAYS
$oldNames = $env:HS_BG_TEST_NAMES
$oldCargo = $env:CARGO_HOME
$oldRustup = $env:RUSTUP_HOME
$oldPath = $env:Path
$oldLinker = $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER
try {
    $localTools = Join-Path (Get-Location) 'target/poc-tools'
    if (Test-Path "$localTools/cargo/bin/cargo.exe") {
        $env:CARGO_HOME = "$localTools/cargo"
        $env:RUSTUP_HOME = "$localTools/rustup"
        $env:Path = "$localTools/cargo/bin;$localTools/mingw64/bin;$oldPath"
        $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = "$localTools/mingw64/bin/gcc.exe"
    }
    $env:HS_BG_REPLAYS = $dir
    $env:HS_BG_TEST_NAMES = $catalog
    cargo test --release --offline --locked analyze_bg_replays -- --ignored --nocapture
    if ($LASTEXITCODE) { throw "Engine analysis failed" }
    python tools/report_bg_replays.py $dir --catalog $catalog
    if ($LASTEXITCODE) { throw 'Replay report failed' }
    Write-Output (Join-Path $dir 'report.html')
} finally {
    $env:CARGO_HOME = $oldCargo
    $env:RUSTUP_HOME = $oldRustup
    $env:Path = $oldPath
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = $oldLinker
    $env:HS_BG_REPLAYS = $oldFolder
    $env:HS_BG_TEST_NAMES = $oldNames
}
