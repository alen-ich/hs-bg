param([ValidateRange(1,100)][int]$Count=100, [switch]$Holdout, [string]$ArchiveBase = $env:BG_REPLAY_ARCHIVE)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
$dir = 'target/replays-258741'
if (!$ArchiveBase -or $ArchiveBase -notmatch '^https://') {
    throw 'Pass the HTTPS matches endpoint with -ArchiveBase or set BG_REPLAY_ARCHIVE. For local files use analyze_bg_replays.ps1 -Folder.'
}
$base = $ArchiveBase.TrimEnd('/')
New-Item -ItemType Directory -Path $dir -Force | Out-Null
if (!(Test-Path -LiteralPath "$dir/candidates.json")) {
    $page = Invoke-RestMethod -Uri "${base}?complete=true&build=258741&limit=200" -TimeoutSec 30
    $page.data | ConvertTo-Json -Compress | Set-Content -LiteralPath "$dir/candidates.json" -Encoding utf8
}
$options = @()
if ($Holdout) {
    $dir += '-holdout'
    $options += '--holdout'
}
python tools/fetch_bg_replays.py --count $Count @options
if ($LASTEXITCODE) { throw 'Unable to select games' }
$rows = Get-Content -Raw "$dir/sample.json" | ConvertFrom-Json
$i = 0
foreach ($row in $rows) {
    $i++
    $id = ([guid]$row.review_id).ToString()
    $out = "$dir/$id.zip"
    if ((Test-Path -LiteralPath $out) -and (Get-FileHash -LiteralPath $out).Hash -eq $row.replay_sha256) {
        continue
    }
    Start-Sleep -Milliseconds 1100
    Invoke-WebRequest -Uri "$base/$id/replay" -TimeoutSec 45 -OutFile "$out.part"
    if ((Get-FileHash -LiteralPath "$out.part").Hash -ne $row.replay_sha256) {
        throw "Invalid replay checksum $id"
    }
    Move-Item -LiteralPath "$out.part" -Destination $out -Force
    Write-Output "$i/$Count verified"
}
