<#
.SYNOPSIS
  Generate an Ed25519 (Minisign) signing keypair for MinPlayer Pure Rust Auto-Updater safely OUTSIDE Git.
  Never commit the private key (.key) into Git!
#>
param(
  [string]$KeyPath = "$env:USERPROFILE\.minplayer\minplayer.key",
  [switch]$Force
)

$ErrorActionPreference = "Stop"
$dir = Split-Path -Parent $KeyPath
New-Item -ItemType Directory -Force -Path $dir | Out-Null

if ((Test-Path $KeyPath) -and -not $Force) {
  Write-Host "Signing key already exists at: $KeyPath" -ForegroundColor Yellow
  Write-Host "Pass -Force to overwrite (WARNING: overwriting breaks auto-update for existing installs!)." -ForegroundColor Red
  exit 1
}

$argsList = @("-y", "@tauri-apps/cli@2", "signer", "generate", "-w", $KeyPath)
if ($Force) { $argsList += "--force" }

& npx @argsList
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$pubPath = "$KeyPath.pub"
if (Test-Path $pubPath) {
  Write-Host ""
  Write-Host "=== PUBLIC KEY (sync into MINPLAYER_UPDATER_PUBKEY_B64 & MINISIGN_PUBKEY_B64) ===" -ForegroundColor Cyan
  Write-Host "1. crates/minplayer-core/src/updater.rs  -> MINPLAYER_UPDATER_PUBKEY_B64" -ForegroundColor DarkCyan
  Write-Host "2. crates/minplayer-setup/src/installer.rs -> MINISIGN_PUBKEY_B64" -ForegroundColor DarkCyan
  Get-Content $pubPath
  Write-Host ""
  Write-Host "=== NEXT STEP FOR GITHUB ACTIONS (pqminh-4/MinPlayer) ===" -ForegroundColor Green
  Write-Host "1. Open https://github.com/pqminh-4/MinPlayer/settings/secrets/actions"
  Write-Host "2. Create secret TAURI_SIGNING_PRIVATE_KEY with the contents of: $KeyPath"
  Write-Host "3. If you set a password, create secret TAURI_SIGNING_PRIVATE_KEY_PASSWORD."
}
