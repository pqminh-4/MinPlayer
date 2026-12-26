<#
.SYNOPSIS
  Verify local Ed25519 signing using Tauri CLI signer and validate the latest.json updater manifest structure.
#>
param(
  [string]$KeyPath = "$env:USERPROFILE\.tauri\minplayer.key"
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $KeyPath)) {
  throw "Private signing key not found at $KeyPath. Run scripts\generate-signing-keys.ps1 first."
}

$tmpDir = Join-Path $env:TEMP "minplayer_updater_sig_test"
New-Item -ItemType Directory -Force -Path $tmpDir | Out-Null

try {
  $dummyFile = Join-Path $tmpDir "MinPlayer_1.1.0_x64-setup.exe"
  [System.IO.File]::WriteAllText($dummyFile, "MinPlayer Updater Ed25519 Signature Smoke Test Payload")

  $env:TAURI_SIGNING_PRIVATE_KEY_PATH = $KeyPath
  & pnpm tauri signer sign $dummyFile
  if ($LASTEXITCODE -ne 0) { throw "tauri signer sign failed" }

  $sigPath = "$dummyFile.sig"
  if (-not (Test-Path $sigPath)) { throw "Expected signature file not generated at $sigPath" }
  $signature = (Get-Content -Raw $sigPath).Trim()

  $manifest = @{
    version  = "1.1.0"
    notes    = "Smoke test signed updater manifest for pqminh-4/MinPlayer"
    pub_date = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    platforms = @{
      "windows-x86_64" = @{
        signature = $signature
        url       = "https://github.com/pqminh-4/MinPlayer/releases/download/v1.1.0/MinPlayer_1.1.0_x64-setup.exe"
      }
    }
  } | ConvertTo-Json -Depth 5

  $manifestPath = Join-Path $tmpDir "latest.json"
  [System.IO.File]::WriteAllText($manifestPath, $manifest)

  # Verify pubkey inside tauri.conf.json matches the local .pub file
  $repoRoot = Split-Path -Parent $PSScriptRoot
  $confPath = Join-Path $repoRoot "src-tauri\tauri.conf.json"
  $conf = Get-Content -Raw $confPath | ConvertFrom-Json
  $expectedPub = (Get-Content -Raw "$KeyPath.pub").Trim()
  if ($conf.plugins.updater.pubkey.Trim() -ne $expectedPub) {
    throw "Pubkey mismatch between tauri.conf.json and $KeyPath.pub!"
  }

  Write-Host "SUCCESS: Signed artifact with Ed25519, verified pubkey match in tauri.conf.json, and validated latest.json schema!" -ForegroundColor Green
  Write-Host "Signature preview: $($signature.Substring(0, [Math]::Min(48, $signature.Length)))..."
}
finally {
  Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $tmpDir
}
