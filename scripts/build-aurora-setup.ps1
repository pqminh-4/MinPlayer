<#
.SYNOPSIS
  Build the standalone All-in-One Offline MinPlayer Aurora Setup Bootstrapper (.exe)
  embedding the compiled inner NSIS installer payload.
#>
param(
  [switch]$SkipMainBuild
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$pkg = Get-Content -Raw (Join-Path $root "package.json") | ConvertFrom-Json
$version = $pkg.version

if (-not $SkipMainBuild) {
  Write-Host "=== [1/4] Building MinPlayer main NSIS bundle (v$version) ===" -ForegroundColor Cyan
  Push-Location $root
  & pnpm tauri build --bundles nsis
  Pop-Location
  if ($LASTEXITCODE -ne 0) { throw "Main Tauri NSIS build failed." }
}

$nsisDir = Join-Path $root "src-tauri\target\release\bundle\nsis"
$innerSetup = Get-ChildItem -Path $nsisDir -Filter "*_${version}_*-setup.exe" -ErrorAction SilentlyContinue |
  Sort-Object LastWriteTime -Descending |
  Select-Object -First 1
if (-not $innerSetup) {
  $innerSetup = Get-ChildItem -Path $nsisDir -Filter "*-setup.exe" -ErrorAction SilentlyContinue |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First 1
}
if (-not $innerSetup) {
  throw "Could not find compiled NSIS setup .exe in $nsisDir"
}

Write-Host "=== [2/4] Embedding inner NSIS payload ($($innerSetup.Name)) ===" -ForegroundColor Cyan
$payloadDir = Join-Path $root "setup-bootstrapper\src-tauri\payload"
New-Item -ItemType Directory -Force -Path $payloadDir | Out-Null
Copy-Item -Force $innerSetup.FullName (Join-Path $payloadDir "MinPlayer-inner-setup.exe")

Write-Host "=== [3/4] Building Aurora Setup Frontend ===" -ForegroundColor Cyan
& pnpm --dir (Join-Path $root "setup-bootstrapper") build
if ($LASTEXITCODE -ne 0) { throw "Setup frontend build failed." }

$distIndex = Join-Path $root "setup-bootstrapper\dist\index.html"
if (-not (Test-Path $distIndex)) {
  throw "Expected built frontend at $distIndex before compiling Rust binary."
}

Write-Host "=== [4/4] Compiling All-in-One Offline Aurora Setup Executable (custom-protocol + embedded-payload) ===" -ForegroundColor Cyan
& cargo build --release --features "custom-protocol,embedded-payload" --manifest-path (Join-Path $root "setup-bootstrapper\src-tauri\Cargo.toml")
if ($LASTEXITCODE -ne 0) { throw "Aurora Setup Rust release build failed." }

$builtExe = Join-Path $root "setup-bootstrapper\src-tauri\target\release\minplayer-aurora-setup.exe"

# Guard: verify the compiled Vite JS bundle name is embedded inside the release binary (proves custom-protocol embedded ../dist)
$jsAsset = Get-ChildItem -Path (Join-Path $root "setup-bootstrapper\dist\assets") -Filter "index-*.js" | Select-Object -First 1
if (-not $jsAsset) { throw "Could not find built Vite JS asset in setup-bootstrapper/dist/assets" }
$exeBytes = [System.IO.File]::ReadAllBytes($builtExe)
$exeAscii = [System.Text.Encoding]::ASCII.GetString($exeBytes)
if (-not $exeAscii.Contains($jsAsset.Name)) {
  throw "CRITICAL GUARD FAILED: Release binary does not contain embedded frontend asset $($jsAsset.Name)!"
}
Write-Host "Verified embedded Aurora Setup frontend asset ($($jsAsset.Name)) inside executable." -ForegroundColor Green

$outDir = Join-Path $root "dist-release"
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$finalExe = Join-Path $outDir "MinPlayer-Aurora-Setup-v$version.exe"
Copy-Item -Force $builtExe $finalExe

$mb = [Math]::Round((Get-Item $finalExe).Length / 1MB, 2)
Write-Host ""
Write-Host "SUCCESS: Built All-in-One Offline Aurora Setup -> $finalExe ($mb MB)" -ForegroundColor Green
