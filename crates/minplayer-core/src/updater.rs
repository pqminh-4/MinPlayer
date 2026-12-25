//! Cryptographically verified Ed25519 (Minisign) Native Auto-Updater for MinPlayer v4.
//!
//! Reads the canonical GitHub Releases `latest.json` manifest (shared seamlessly with
//! legacy Tauri v1.x, Iced v2.x, and Pure Rust GPUI v4 installs), downloads the Windows x64
//! NSIS installer, verifies its Ed25519 Minisign signature in Rust before execution, and
//! launches a silent self-restarting per-user upgrade (`/S /R`).

use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::{Deserialize, Serialize};

/// Canonical Ed25519 Minisign public key matching GitHub secret `TAURI_SIGNING_PRIVATE_KEY`
/// (loaded from the single workspace source of truth `assets/updater-pubkey.b64`).
pub const MINPLAYER_UPDATER_PUBKEY_B64: &str =
    include_str!("../../../assets/updater-pubkey.b64");
pub const MINPLAYER_UPDATER_ENDPOINT: &str =
    "https://github.com/pqminh-4/MinPlayer/releases/latest/download/latest.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub available: bool,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub release_notes: Option<String>,
    pub pub_date: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct PlatformEntry {
    signature: String,
    url: String,
}

#[derive(Debug, Clone, Deserialize)]
struct ReleaseManifest {
    version: String,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    pub_date: Option<String>,
    #[serde(default)]
    platforms: HashMap<String, PlatformEntry>,
}

pub fn decode_embedded_public_key() -> Result<PublicKey, String> {
    let raw = BASE64
        .decode(MINPLAYER_UPDATER_PUBKEY_B64.trim())
        .map_err(|e| format!("Invalid base64 public key: {e}"))?;
    let box_str =
        String::from_utf8(raw).map_err(|e| format!("Public key box is not UTF-8: {e}"))?;
    PublicKey::decode(&box_str).map_err(|e| format!("Minisign public key decode error: {e:?}"))
}

pub fn decode_signature_payload(sig_field: &str) -> Result<Signature, String> {
    let trimmed = sig_field.trim();
    if trimmed.starts_with("untrusted comment:") {
        return Signature::decode(trimmed)
            .map_err(|e| format!("Minisign signature decode error: {e:?}"));
    }
    let decoded = BASE64
        .decode(trimmed)
        .map_err(|e| format!("Signature is not valid base64: {e}"))?;
    let sig_text = String::from_utf8(decoded)
        .map_err(|e| format!("Decoded signature is not valid UTF-8: {e}"))?;
    Signature::decode(&sig_text).map_err(|e| format!("Minisign signature decode error: {e:?}"))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    let c = current.trim().trim_start_matches('v');
    let l = latest.trim().trim_start_matches('v');
    match (Version::parse(c), Version::parse(l)) {
        (Ok(cv), Ok(lv)) => lv > cv,
        _ => l != c && !l.is_empty(),
    }
}

pub fn validate_https_url(url: &str) -> Result<(), String> {
    if !url.trim().to_ascii_lowercase().starts_with("https://") {
        return Err("Refusing non-HTTPS update URL".to_string());
    }
    Ok(())
}

async fn fetch_manifest(current_version: &str) -> Result<ReleaseManifest, String> {
    validate_https_url(MINPLAYER_UPDATER_ENDPOINT)?;
    let client = reqwest::Client::builder()
        .user_agent(format!("MinPlayer-Native/{current_version}"))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("Updater HTTP client error: {e}"))?;

    let resp = client
        .get(MINPLAYER_UPDATER_ENDPOINT)
        .send()
        .await
        .map_err(|e| format!("Unable to reach GitHub Releases: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Update server returned HTTP {}", resp.status()));
    }

    let body = resp
        .text()
        .await
        .map_err(|e| format!("Failed reading update manifest: {e}"))?;
    serde_json::from_str::<ReleaseManifest>(&body)
        .map_err(|e| format!("Invalid update manifest JSON: {e}"))
}

/// Removes leftover `MinPlayer_Update_*.exe` installers from `%TEMP%` after prior upgrades.
pub fn cleanup_old_temp_installers() {
    let temp = std::env::temp_dir();
    if let Ok(entries) = std::fs::read_dir(&temp) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file()
                && let Some(name) = entry.file_name().to_str()
                && name.starts_with("MinPlayer_Update_")
                && name.ends_with(".exe")
            {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
}

/// Evaluates a parsed `latest.json` manifest string against an explicit `current_version`.
#[cfg(test)]
pub fn evaluate_manifest_json(
    current_version: &str,
    manifest_json: &str,
) -> Result<UpdateCheckResult, String> {
    let manifest: ReleaseManifest = serde_json::from_str(manifest_json)
        .map_err(|e| format!("Invalid update manifest JSON: {e}"))?;
    let current = current_version.trim().trim_start_matches('v').to_string();
    let latest = manifest.version.trim().trim_start_matches('v').to_string();
    let available = is_newer_version(&current, &latest);

    Ok(UpdateCheckResult {
        available,
        current_version: current,
        latest_version: Some(latest),
        release_notes: manifest.notes,
        pub_date: manifest.pub_date,
    })
}

/// Checks GitHub Releases (`latest.json`) for a newer Windows x64 release compared to `current_version`.
pub async fn check_for_updates(current_version: &str) -> Result<UpdateCheckResult, String> {
    let current = current_version.trim().trim_start_matches('v').to_string();
    let manifest = fetch_manifest(&current).await?;
    let latest = manifest.version.trim().trim_start_matches('v').to_string();
    let available = is_newer_version(&current, &latest);

    Ok(UpdateCheckResult {
        available,
        current_version: current,
        latest_version: Some(latest),
        release_notes: manifest.notes,
        pub_date: manifest.pub_date,
    })
}

/// Downloads the signed Windows NSIS installer, verifies its Ed25519 Minisign signature,
/// and launches a silent per-user upgrade (`/S /R`) that restarts MinPlayer automatically.
pub async fn download_and_install_update(current_version: &str) -> Result<bool, String> {
    let current = current_version.trim().trim_start_matches('v');
    let manifest = fetch_manifest(current).await?;
    let latest = manifest.version.trim().trim_start_matches('v');
    if !is_newer_version(current, latest) {
        return Ok(false);
    }

    let platform = manifest
        .platforms
        .get("windows-x86_64")
        .or_else(|| manifest.platforms.get("windows-x86_64-nsis"))
        .ok_or_else(|| "Bản phát hành không có gói cài đặt Windows x64.".to_string())?;

    validate_https_url(&platform.url)?;
    let pubkey = decode_embedded_public_key()?;
    let signature = decode_signature_payload(&platform.signature)?;

    let client = reqwest::Client::builder()
        .user_agent(format!("MinPlayer-Native/{current}"))
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let mut resp = client
        .get(&platform.url)
        .send()
        .await
        .map_err(|e| format!("Tải bộ cài thất bại: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Installer download HTTP {}", resp.status()));
    }

    let safe_ver = latest.replace(|c: char| !c.is_alphanumeric() && c != '.', "_");
    let installer_path: PathBuf = std::env::temp_dir().join(format!(
        "MinPlayer_Update_{}_{}.exe",
        safe_ver,
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    ));

    let mut file = std::fs::File::create(&installer_path)
        .map_err(|e| format!("Không thể tạo tệp cài đặt tạm: {e}"))?;

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| {
            let _ = std::fs::remove_file(&installer_path);
            format!("Tải xuống bị gián đoạn: {e}")
        })?
    {
        if let Err(e) = file.write_all(&chunk) {
            drop(file);
            let _ = std::fs::remove_file(&installer_path);
            return Err(format!("Lỗi ghi tệp cài đặt: {e}"));
        }
    }
    let _ = file.flush();
    drop(file);

    // Cryptographically verify Ed25519 Minisign signature from disk BEFORE executing anything!
    let verify_path = installer_path.clone();
    let verify_res = tokio::task::spawn_blocking(move || {
        let bytes = std::fs::read(&verify_path).map_err(|e| format!("Read temp installer failed: {e}"))?;
        pubkey
            .verify(&bytes, &signature, false)
            .map_err(|e| format!("{e:?}"))
    })
    .await
    .map_err(|e| format!("Signature verify task failed: {e}"))?;

    if let Err(err) = verify_res {
        let _ = std::fs::remove_file(&installer_path);
        return Err(format!(
            "Xác thực chữ ký số Ed25519 thất bại ({err}). Đã hủy cài đặt để bảo vệ hệ thống."
        ));
    }

    launch_verified_installer(&installer_path)?;
    Ok(true)
}

#[cfg(target_os = "windows")]
fn launch_verified_installer(installer_path: &std::path::Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;

    std::process::Command::new(installer_path)
        .args(["/S", "/R"])
        .creation_flags(DETACHED_PROCESS)
        .spawn()
        .map_err(|e| format!("Không thể khởi chạy trình cài đặt cập nhật: {e}"))?;
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn launch_verified_installer(_installer_path: &std::path::Path) -> Result<(), String> {
    Err("Native installer launch is only supported on Windows".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_ed25519_public_key_decodes_cleanly() {
        let pk = decode_embedded_public_key().expect("MinPlayer embedded pubkey must decode");
        let _ = pk;
    }

    #[test]
    fn semver_and_https_validation_work() {
        assert!(is_newer_version("1.2.1", "2.0.0"));
        assert!(is_newer_version("2.0.0", "v2.0.1"));
        assert!(is_newer_version("4.0.0", "4.0.1"));
        assert!(!is_newer_version("4.0.0", "4.0.0"));
        assert!(!is_newer_version("4.0.0", "2.0.0"));
        assert!(validate_https_url(MINPLAYER_UPDATER_ENDPOINT).is_ok());
        assert!(validate_https_url("http://insecure.example.com/setup.exe").is_err());
    }

    #[test]
    fn evaluate_manifest_respects_explicit_app_version() {
        let manifest = r#"{
            "version": "4.0.0",
            "notes": "MinPlayer v4.0.0",
            "pub_date": "2026-12-25T00:00:00Z",
            "platforms": {}
        }"#;
        let same = evaluate_manifest_json("4.0.0", manifest).unwrap();
        assert!(!same.available);
        assert_eq!(same.current_version, "4.0.0");
        assert_eq!(same.latest_version.as_deref(), Some("4.0.0"));

        let older = evaluate_manifest_json("3.9.0", manifest).unwrap();
        assert!(older.available);
        assert_eq!(older.current_version, "3.9.0");
    }
}
