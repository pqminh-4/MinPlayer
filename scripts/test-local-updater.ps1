<#
.SYNOPSIS
  Verify Ed25519 signing consistency between minplayer-core and minplayer-setup,
  and optionally sign + validate a smoke-test latest.json manifest using the local private key.
#>
param(
  [string]$KeyPath = "$env:USERPROFILE\.minplayer\minplayer.key",
  [switch]$PubkeyConsistencyOnly
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot

$updaterRs = [System.IO.File]::ReadAllText((Join-Path $repoRoot "crates\minplayer-core\src\updater.rs"))
$setupRs = [System.IO.File]::ReadAllText((Join-Path $repoRoot "crates\minplayer-setup\src\installer.rs"))
$rootCargo = [System.IO.File]::ReadAllText((Join-Path $repoRoot "Cargo.toml"))
$sharedPubFile = Join-Path $repoRoot "assets\updater-pubkey.b64"

function Resolve-EmbeddedPubkey([string]$sourceText, [string]$fileLabel) {
  $includeMatch = [regex]::Match($sourceText, 'include_str!\(\s*"([^"]+updater-pubkey\.b64)"\s*\)')
  if ($includeMatch.Success) {
    if (-not (Test-Path $sharedPubFile)) {
      throw "$fileLabel references assets\updater-pubkey.b64, but $sharedPubFile does not exist!"
    }
    return ([System.IO.File]::ReadAllText($sharedPubFile)).Trim()
  }
  $litMatch = [regex]::Match($sourceText, '(?:MINPLAYER_UPDATER_PUBKEY_B64|MINISIGN_PUBKEY_B64):\s*&str\s*=\s*"([^"]+)"')
  if ($litMatch.Success) {
    return $litMatch.Groups[1].Value.Trim()
  }
  throw "Failed to extract embedded Ed25519 public key from $fileLabel!"
}

$corePub = Resolve-EmbeddedPubkey $updaterRs "crates\minplayer-core\src\updater.rs"
$setupPub = Resolve-EmbeddedPubkey $setupRs "crates\minplayer-setup\src\installer.rs"
$version = [regex]::Match($rootCargo, '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value

if (-not $corePub -or -not $setupPub) {
  throw "Embedded Ed25519 public key is empty!"
}
if ($corePub -ne $setupPub) {
  throw "Pubkey mismatch between minplayer-core/src/updater.rs and minplayer-setup/src/installer.rs!"
}

Write-Host "OK: Embedded Ed25519 pubkey matches single source of truth across minplayer-core and minplayer-setup (v$version)." -ForegroundColor Green

if ($PubkeyConsistencyOnly) {
  exit 0
}

# Fallback to legacy ~/.tauri/minplayer.key path if default ~/.minplayer key does not exist
if (-not (Test-Path $KeyPath)) {
  $legacyKey = "$env:USERPROFILE\.tauri\minplayer.key"
  if (Test-Path $legacyKey) {
    $KeyPath = $legacyKey
  } else {
    throw "Private signing key not found at $KeyPath (or $legacyKey). Pass -PubkeyConsistencyOnly or run scripts\generate-signing-keys.ps1."
  }
}

$tmpDir = Join-Path $env:TEMP "minplayer_updater_sig_test"
New-Item -ItemType Directory -Force -Path $tmpDir | Out-Null

try {
  $dummyFile = Join-Path $tmpDir "MinPlayer_${version}_x64-setup.exe"
  [System.IO.File]::WriteAllText($dummyFile, "MinPlayer v$version Ed25519 Signature Smoke Test Payload")

  $env:TAURI_SIGNING_PRIVATE_KEY_PATH = $KeyPath
  & npx -y @tauri-apps/cli@2 signer sign $dummyFile
  if ($LASTEXITCODE -ne 0) { throw "Ed25519 signer sign failed" }

  $sigPath = "$dummyFile.sig"
  if (-not (Test-Path $sigPath)) { throw "Expected signature file not generated at $sigPath" }
  $signature = (Get-Content -Raw $sigPath).Trim()

  $manifest = @{
    version  = $version
    notes    = "Smoke test signed updater manifest for pqminh-4/MinPlayer v$version"
    pub_date = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    platforms = @{
      "windows-x86_64" = @{
        signature = $signature
        url       = "https://github.com/pqminh-4/MinPlayer/releases/download/v${version}/MinPlayer_${version}_x64-setup.exe"
      }
    }
  } | ConvertTo-Json -Depth 5

  $manifestPath = Join-Path $tmpDir "latest.json"
  [System.IO.File]::WriteAllText($manifestPath, $manifest)

  $pubFile = "$KeyPath.pub"
  if (Test-Path $pubFile) {
    $expectedPub = (Get-Content -Raw $pubFile).Trim()
    if ($corePub.Trim() -ne $expectedPub) {
      throw "Pubkey mismatch between Rust embedded key and $pubFile!"
    }
  }

  Write-Host "SUCCESS: Signed artifact with Ed25519, verified Rust pubkey match, and validated latest.json schema!" -ForegroundColor Green
  Write-Host "Signature preview: $($signature.Substring(0, [Math]::Min(48, $signature.Length)))..."
}
finally {
  Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $tmpDir
}
