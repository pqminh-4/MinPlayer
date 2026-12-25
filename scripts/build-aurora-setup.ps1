<#
.SYNOPSIS
  Build the standalone All-in-One Offline MinPlayer MinSetup v4 GPUI Installer (.exe)
  embedding the compiled inner NSIS installer payload (100% Pure Rust, zero WebView2).
#>
param(
  [switch]$SkipMainBuild
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$rootCargo = [System.IO.File]::ReadAllText((Join-Path $root "Cargo.toml"))
$version = [regex]::Match($rootCargo, '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
if (-not $version) { throw "Unable to read workspace version from Cargo.toml" }

if (-not $SkipMainBuild) {
  Write-Host "=== [1/3] Building MinPlayer Pure Rust GPUI NSIS bundle (v$version) ===" -ForegroundColor Cyan
  & powershell -ExecutionPolicy Bypass -File (Join-Path $root "scripts\build-native-release.ps1")
  if ($LASTEXITCODE -ne 0) { throw "Main Pure Rust GPUI NSIS build failed." }
}

$nativeSetup = Join-Path $root "dist-release\MinPlayer_${version}_x64-setup.exe"
if (-not (Test-Path $nativeSetup)) {
  throw "Could not find compiled NSIS setup .exe at $nativeSetup"
}

Write-Host "=== [2/3] Staging embedded inner NSIS payload ($nativeSetup) ===" -ForegroundColor Cyan
$payloadDir = Join-Path $root "crates\minplayer-setup\payload"
New-Item -ItemType Directory -Force -Path $payloadDir | Out-Null
Copy-Item -Force $nativeSetup (Join-Path $payloadDir "MinPlayer-inner-setup.exe")

Write-Host "=== [3/3] Compiling Pure Rust GPUI All-in-One Offline MinPlayerSetup.exe ===" -ForegroundColor Cyan
Push-Location $root
cargo build -p minplayer-setup --release --features embedded-payload
$rc = $LASTEXITCODE
Pop-Location
if ($rc -ne 0) { throw "MinPlayerSetup GPUI release build failed." }

$builtExe = Join-Path $root "target\release\MinPlayerSetup.exe"
if (-not (Test-Path $builtExe)) { throw "Missing $builtExe after cargo build" }

& $builtExe --smoke-test
if ($LASTEXITCODE -ne 0) { throw "MinPlayerSetup.exe --smoke-test failed" }

$outDir = Join-Path $root "dist-release"
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$finalExe = Join-Path $outDir "MinPlayer-MinSetup-v$version.exe"
Copy-Item -Force $builtExe $finalExe

$mb = [Math]::Round((Get-Item $finalExe).Length / 1MB, 2)
Write-Host ""
Write-Host "SUCCESS: Built Pure Rust GPUI Offline MinPlayerSetup -> $finalExe ($mb MB)" -ForegroundColor Green
