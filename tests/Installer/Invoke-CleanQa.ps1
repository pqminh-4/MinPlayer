#Requires -Version 5.1
param([switch]$CheckFilesOnly)

$ErrorActionPreference = 'Stop'
$manifest = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'manifest.json') -Raw | ConvertFrom-Json

# So khớp SHA-256 với đúng bộ cài, media và script đi kèm trước khi chạy.
$files = @(
    'Check-TrialInstaller.ps1',
    'MinPlayer-1.0.0-beta.2-win-x64.exe',
    'MinPlayer-1.0.0-beta.3-win-x64.exe',
    'Offline.mp3',
    'Offline.mp4'
)
foreach ($file in $files) {
    $entries = @($manifest | Where-Object Name -CEQ $file)
    $sha256 = (Get-FileHash -LiteralPath (Join-Path $PSScriptRoot $file) -Algorithm SHA256).Hash
    if ($entries.Count -ne 1 -or $entries[0].SHA256 -ne $sha256) {
        throw "SHA-256 không khớp: $file"
    }
    Write-Host "SHA-256 khớp cho $file"
}
if ($CheckFilesOnly) { return }

$runId = "{0:yyyyMMdd-HHmmss}-{1}" -f (Get-Date), ([guid]::NewGuid().ToString('N').Substring(0, 8))
$results = Join-Path (Join-Path $env:LOCALAPPDATA 'MinPlayer-QA') $runId
$null = New-Item -Path $results -ItemType Directory -Force
Write-Host "Nhật ký kiểm thử sẽ nằm tại $results"
& (Join-Path $PSScriptRoot 'Check-TrialInstaller.ps1') -InputDirectory $PSScriptRoot -ResultDirectory $results
