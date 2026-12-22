param(
    [switch]$SkipInstaller,
    [switch]$SkipTests
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

# Read canonical version from crates/minplayer-iced/Cargo.toml
$icedCargo = [System.IO.File]::ReadAllText((Join-Path $root "crates\minplayer-iced\Cargo.toml"))
$verMatch = [regex]::Match($icedCargo, '(?m)^version\s*=\s*"([^"]+)"')
if (-not $verMatch.Success) {
    throw "Unable to read version from crates/minplayer-iced/Cargo.toml"
}
$appVersion = $verMatch.Groups[1].Value
Write-Host "==> Building MinPlayer Pure Rust Native Iced v$appVersion" -ForegroundColor Magenta

if (-not $SkipTests) {
    Write-Host "==> [1/3] Running Rust workspace unit tests..." -ForegroundColor Cyan
    cargo test --workspace
    if ($LASTEXITCODE -ne 0) { throw "Rust workspace tests failed" }
}

Write-Host "==> [2/3] Building Pure Rust Native Iced (crates/minplayer-iced --release)..." -ForegroundColor Cyan
cargo build -p minplayer-iced --release
if ($LASTEXITCODE -ne 0) { throw "Rust minplayer-iced release build failed" }

$appExe = Join-Path $root "target\release\MinPlayer.exe"
if (-not (Test-Path $appExe)) { throw "Missing $appExe after cargo build" }

Write-Host "    Running headless --smoke-test on MinPlayer.exe..." -ForegroundColor DarkCyan
& $appExe --smoke-test
if ($LASTEXITCODE -ne 0) { throw "MinPlayer.exe --smoke-test failed" }

$publishDir = Join-Path $root "dist-release\publish"
if (Test-Path $publishDir) { Remove-Item -Recurse -Force $publishDir }
New-Item -ItemType Directory -Force -Path $publishDir | Out-Null

Copy-Item $appExe (Join-Path $publishDir "MinPlayer.exe") -Force
Write-Host "    Staged MinPlayer.exe ($(([math]::Round((Get-Item $appExe).Length / 1MB, 2))) MB)"

# Bundle app-local MSVC x64 CRT DLLs for zero-dependency execution on clean Windows installs
$vswhere = "C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe"
if (Test-Path $vswhere) {
    $vsPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if ($vsPath) {
        $crtDir = Get-ChildItem -Path (Join-Path $vsPath "VC\Redist\MSVC") -Recurse -Directory -Filter "Microsoft.VC14*.CRT" -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match '\\x64\\' } |
            Sort-Object FullName -Descending |
            Select-Object -First 1 -ExpandProperty FullName
        if ($crtDir) {
            foreach ($dllName in @("vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll", "msvcp140_1.dll")) {
                $src = Join-Path $crtDir $dllName
                if (Test-Path $src) {
                    Copy-Item $src (Join-Path $publishDir $dllName) -Force
                }
            }
            Write-Host "    Bundled app-local MSVC x64 CRT DLLs from $crtDir"
        }
    }
}

if (-not $SkipInstaller) {
    Write-Host "==> [3/3] Packaging Windows 11 Native NSIS Setup Installer (v$appVersion)..." -ForegroundColor Cyan
    $makensis = @(
        (Get-Command makensis -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source),
        "$env:LOCALAPPDATA\tauri\NSIS\makensis.exe",
        "C:\Program Files (x86)\NSIS\makensis.exe",
        "C:\Program Files\NSIS\makensis.exe"
    ) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1

    if (-not $makensis) {
        throw "makensis.exe not found; install NSIS or pass -SkipInstaller"
    }

    & $makensis /V2 "/DAPP_VERSION=$appVersion" (Join-Path $root "installer\MinPlayerNative.nsi")
    if ($LASTEXITCODE -ne 0) { throw "NSIS packaging failed" }

    $setup = Join-Path $root "dist-release\MinPlayer_${appVersion}_x64-setup.exe"
    if (-not (Test-Path $setup)) { throw "Expected installer not found: $setup" }
    $sizeMb = [math]::Round((Get-Item $setup).Length / 1MB, 2)
    Write-Host ""
    Write-Host "SUCCESS! Pure Rust Native Iced Release Installer created:" -ForegroundColor Green
    Write-Host "  $setup ($sizeMb MB)" -ForegroundColor Green
}
