<#
.SYNOPSIS
  Generate a new Tauri v2 Ed25519 (Minisign) signing keypair safely OUTSIDE the Git repository.
  Never commit the private key (.key) into Git!
#>
param(
  [string]$KeyPath = "$env:USERPROFILE\.tauri\minplayer.key",
  [switch]$Force
)

$dir = Split-Path -Parent $KeyPath
New-Item -ItemType Directory -Force -Path $dir | Out-Null

if ((Test-Path $KeyPath) -and -not $Force) {
  Write-Host "Signing key already exists at: $KeyPath" -ForegroundColor Yellow
  Write-Host "Pass -Force to overwrite (WARNING: overwriting breaks auto-update for existing installs!)." -ForegroundColor Red
  exit 1
}

$argsList = @("tauri", "signer", "generate", "-w", $KeyPath)
if ($Force) { $argsList += "--force" }

& pnpm @argsList
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$pubPath = "$KeyPath.pub"
if (Test-Path $pubPath) {
  Write-Host ""
  Write-Host "=== PUBLIC KEY (copy into src-tauri/tauri.conf.json -> plugins.updater.pubkey) ===" -ForegroundColor Cyan
  Get-Content $pubPath
  Write-Host ""
  Write-Host "=== NEXT STEP FOR GITHUB ACTIONS (pqminh-4/MinPlayer) ===" -ForegroundColor Green
  Write-Host "1. Open https://github.com/pqminh-4/MinPlayer/settings/secrets/actions"
  Write-Host "2. Create secret TAURI_SIGNING_PRIVATE_KEY with the contents of: $KeyPath"
  Write-Host "3. If you set a password, create secret TAURI_SIGNING_PRIVATE_KEY_PASSWORD."
}
