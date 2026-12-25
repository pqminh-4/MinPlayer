//! Pure Rust Windows installation, Ed25519 verification, file association, and clean uninstallation engine
//! for **MinPlayer MinSetup v4** (zero WebView2 / zero Tauri).

#[cfg(not(feature = "embedded-payload"))]
use base64::Engine;
#[cfg(not(feature = "embedded-payload"))]
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::Sender;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
#[cfg(not(feature = "embedded-payload"))]
pub const LATEST_MANIFEST_URL: &str =
    "https://github.com/pqminh-4/MinPlayer/releases/latest/download/latest.json";
pub const MINISIGN_PUBKEY_B64: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDkyMjkzRTE3RUI0QjYyNEEKUldSS1lrdnJGejRwa3MxbnY3eFBMcDhSdHB0RGlYZGpVN2pmS1YzOExTSkNHQ0JKNmJLT1h4WUUK";

pub const MEDIA_EXTENSIONS: &[&str] = &[
    ".mp3", ".flac", ".wav", ".ogg", ".opus", ".m4a", ".aac", ".mp4", ".mkv", ".webm", ".avi",
    ".mov",
];

#[cfg(feature = "embedded-payload")]
const EMBEDDED_NSIS_BYTES: &[u8] = include_bytes!("../payload/MinPlayer-inner-setup.exe");

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallOptions {
    pub install_dir: String,
    pub create_desktop_shortcut: bool,
    pub start_with_windows: bool,
    pub register_open_with: bool,
    pub launch_after_install: bool,
    pub theme: String,
    pub language: String,
    pub initial_folder: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ProgressUpdate {
    pub percent: f32,
    pub message: String,
    pub done: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupSeedFile {
    pub theme: String,
    pub language: String,
    pub initial_folder: Option<String>,
}

#[cfg(not(feature = "embedded-payload"))]
#[derive(Deserialize)]
struct LatestManifest {
    platforms: std::collections::HashMap<String, PlatformAsset>,
}

#[cfg(not(feature = "embedded-payload"))]
#[derive(Deserialize)]
struct PlatformAsset {
    url: String,
    signature: String,
}

pub fn default_install_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\AppData\Local"))
        .join("MinPlayer")
}

pub const fn has_embedded_payload() -> bool {
    cfg!(feature = "embedded-payload")
}

pub fn detect_existing_install() -> (Option<String>, Option<String>) {
    #[cfg(target_os = "windows")]
    {
        use winreg::RegKey;
        use winreg::enums::HKEY_CURRENT_USER;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(uninst) = hkcu.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Uninstall")
        {
            for name in uninst.enum_keys().flatten() {
                if let Ok(sub) = uninst.open_subkey(&name) {
                    let display: String = sub.get_value("DisplayName").unwrap_or_default();
                    if display.to_lowercase().contains("minplayer") {
                        let ver: Option<String> = sub.get_value("DisplayVersion").ok();
                        let loc: Option<String> = sub.get_value("InstallLocation").ok();
                        return (ver, loc);
                    }
                }
            }
        }
    }

    let def = default_install_dir();
    if def.join("MinPlayer.exe").exists() || def.join("minplayer.exe").exists() {
        return (
            Some(APP_VERSION.into()),
            Some(def.to_string_lossy().to_string()),
        );
    }
    (None, None)
}

pub fn get_free_disk_bytes(path_str: &str) -> u64 {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

        let mut probe = PathBuf::from(path_str);
        while !probe.exists() {
            if let Some(p) = probe.parent() {
                probe = p.to_path_buf();
            } else {
                break;
            }
        }
        let wide: Vec<u16> = OsStr::new(&probe)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut free_avail: u64 = 0;
        let mut total_bytes: u64 = 0;
        let mut total_free: u64 = 0;
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut free_avail as *mut u64,
                &mut total_bytes as *mut u64,
                &mut total_free as *mut u64,
            )
        };
        if ok != 0 {
            return free_avail;
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = path_str;
    0
}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn validate_and_normalize_install_dir(raw: &str) -> Result<String, String> {
    let stripped = raw.trim().trim_matches('"').trim();
    if stripped.is_empty() {
        return Err("Thư mục cài đặt không được để trống.".into());
    }
    if stripped.chars().any(|c| matches!(c, '\r' | '\n' | '\0' | '"')) {
        return Err("Đường dẫn thư mục cài đặt chứa ký tự không hợp lệ.".into());
    }
    let normalized = stripped.replace('/', "\\");
    let clean = normalized.trim_end_matches('\\');
    if clean.is_empty() {
        return Err("Thư mục cài đặt không hợp lệ.".into());
    }
    let bytes = clean.as_bytes();
    if bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Ok(format!("{clean}\\MinPlayer"));
    }
    Ok(clean.to_string())
}

pub fn build_nsis_raw_args(target_dir: &str) -> Result<String, String> {
    // Per official NSIS spec: /D= MUST be the final argument and MUST NOT be quoted.
    let clean = validate_and_normalize_install_dir(target_dir)?;
    Ok(format!("/S /D={clean}"))
}

pub fn write_setup_seed_to_dir(
    app_data_dir: &Path,
    opts: &InstallOptions,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(app_data_dir).map_err(|e| e.to_string())?;
    let seed = SetupSeedFile {
        theme: opts.theme.clone(),
        language: opts.language.clone(),
        initial_folder: opts.initial_folder.clone().filter(|s| !s.trim().is_empty()),
    };
    let path = app_data_dir.join("setup-seed.json");
    let json = serde_json::to_string_pretty(&seed).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn decode_embedded_public_key() -> Result<minisign_verify::PublicKey, String> {
    use base64::Engine as _;
    let pub_decoded = base64::engine::general_purpose::STANDARD
        .decode(MINISIGN_PUBKEY_B64.trim())
        .map_err(|e| format!("Decode pubkey failed: {e}"))?;
    let pub_str = String::from_utf8(pub_decoded).map_err(|e| e.to_string())?;
    minisign_verify::PublicKey::decode(&pub_str)
        .map_err(|e| format!("Invalid minisign pubkey: {e}"))
}

#[cfg(not(feature = "embedded-payload"))]
fn verify_ed25519_signature(payload: &[u8], signature_b64: &str) -> Result<(), String> {
    let pk = decode_embedded_public_key()?;
    let sig_decoded = base64::engine::general_purpose::STANDARD
        .decode(signature_b64.trim())
        .map_err(|e| format!("Decode signature failed: {e}"))?;
    let sig_str = String::from_utf8(sig_decoded).map_err(|e| e.to_string())?;
    let sig = minisign_verify::Signature::decode(&sig_str)
        .map_err(|e| format!("Invalid minisign signature: {e}"))?;

    pk.verify(payload, &sig, false)
        .map_err(|e| format!("Xác thực chữ ký số Ed25519 thất bại: {e}"))?;
    Ok(())
}

fn emit(tx: &Sender<ProgressUpdate>, percent: f32, msg: impl Into<String>) {
    let _ = tx.send(ProgressUpdate {
        percent,
        message: msg.into(),
        done: false,
        error: None,
    });
}

async fn resolve_nsis_payload(tx: &Sender<ProgressUpdate>, tmp_dir: &Path) -> Result<PathBuf, String> {
    let out_exe = tmp_dir.join("MinPlayer-inner-setup.exe");

    #[cfg(feature = "embedded-payload")]
    {
        emit(tx, 0.18, "Đang giải nén bộ cài Offline MinPlayer v4 (SFX)...");
        tokio::fs::write(&out_exe, EMBEDDED_NSIS_BYTES)
            .await
            .map_err(|e| format!("Không thể giải nén gói cài đặt: {e}"))?;
        return Ok(out_exe);
    }

    #[cfg(not(feature = "embedded-payload"))]
    {
        emit(tx, 0.08, "Đang kết nối GitHub Releases (pqminh-4/MinPlayer)...");
        let client = reqwest::Client::builder()
            .user_agent("MinPlayer-MinSetup/4.0")
            .build()
            .map_err(|e| e.to_string())?;

        let manifest: LatestManifest = client
            .get(LATEST_MANIFEST_URL)
            .send()
            .await
            .map_err(|e| format!("Không thể tải latest.json từ GitHub: {e}"))?
            .error_for_status()
            .map_err(|e| format!("Chưa có bản phát hành trên GitHub Releases: {e}"))?
            .json()
            .await
            .map_err(|e| format!("Định dạng latest.json không hợp lệ: {e}"))?;

        let asset = manifest
            .platforms
            .get("windows-x86_64")
            .or_else(|| manifest.platforms.get("windows-x86_64-nsis"))
            .ok_or_else(|| "Không tìm thấy gói Windows x64 trong latest.json".to_string())?;

        let resp = client
            .get(&asset.url)
            .send()
            .await
            .map_err(|e| format!("Tải bộ cài thất bại: {e}"))?
            .error_for_status()
            .map_err(|e| format!("Lỗi HTTP khi tải bộ cài: {e}"))?;

        let total = resp.content_length().unwrap_or(0);
        let mut bytes_buf = Vec::with_capacity(total as usize);
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let data = chunk.map_err(|e| e.to_string())?;
            bytes_buf.extend_from_slice(&data);
            if total > 0 {
                let ratio = (bytes_buf.len() as f32 / total as f32).clamp(0.0, 1.0);
                emit(
                    tx,
                    0.10 + ratio * 0.25,
                    format!(
                        "Đang tải MinPlayer ({:.1} / {:.1} MB)...",
                        bytes_buf.len() as f64 / 1_048_576.0,
                        total as f64 / 1_048_576.0
                    ),
                );
            }
        }

        emit(tx, 0.36, "Đang xác thực chữ ký số Ed25519...");
        verify_ed25519_signature(&bytes_buf, &asset.signature)?;

        tokio::fs::write(&out_exe, &bytes_buf)
            .await
            .map_err(|e| e.to_string())?;
        Ok(out_exe)
    }
}

fn find_installed_exe(target_dir: &Path) -> PathBuf {
    for candidate in ["MinPlayer.exe", "minplayer.exe"] {
        let p = target_dir.join(candidate);
        if p.exists() {
            return p;
        }
    }
    target_dir.join("MinPlayer.exe")
}

#[cfg(target_os = "windows")]
fn apply_windows_personalization(opts: &InstallOptions) -> Result<(), String> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let install_path = PathBuf::from(&opts.install_dir);
    let exe_path = find_installed_exe(&install_path);
    let exe_str = exe_path.to_string_lossy().to_string();

    // 1. Desktop Shortcut (.lnk)
    if let Some(desktop) = dirs::desktop_dir() {
        let lnk = desktop.join("MinPlayer.lnk");
        if opts.create_desktop_shortcut {
            let ps_script = format!(
                "$ws = New-Object -ComObject WScript.Shell; $s = $ws.CreateShortcut('{}'); $s.TargetPath = '{}'; $s.WorkingDirectory = '{}'; $s.Description = 'MinPlayer v4 — Aether Studio Pro Media Suite (MinStudio)'; $s.Save()",
                lnk.to_string_lossy().replace('\'', "''"),
                exe_str.replace('\'', "''"),
                install_path.to_string_lossy().replace('\'', "''")
            );
            let mut cmd = Command::new("powershell");
            cmd.args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_script])
                .creation_flags(CREATE_NO_WINDOW);
            let _ = cmd.output();
        } else if lnk.exists() {
            let _ = std::fs::remove_file(&lnk);
        }
    }

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);

    // 2. Start with Windows (HKCU Run — zero UAC)
    if let Ok((run_key, _)) = hkcu.create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run") {
        if opts.start_with_windows {
            let _ = run_key.set_value("MinPlayer", &format!("\"{exe_str}\""));
        } else {
            let _ = run_key.delete_value("MinPlayer");
        }
    }

    // 3. Windows Open With per-user media associations (12 formats — zero UAC)
    if opts.register_open_with {
        if let Ok((app_key, _)) =
            hkcu.create_subkey(r"Software\Classes\Applications\MinPlayer.exe")
        {
            let _ = app_key.set_value("FriendlyAppName", &"MinPlayer v4 — Aether Studio Pro");
            if let Ok((icon_key, _)) = app_key.create_subkey("DefaultIcon") {
                let _ = icon_key.set_value("", &format!("\"{exe_str}\",0"));
            }
            if let Ok((cmd_key, _)) = app_key.create_subkey(r"shell\open\command") {
                let _ = cmd_key.set_value("", &format!("\"{exe_str}\" \"%1\""));
            }
            if let Ok((types_key, _)) = app_key.create_subkey("SupportedTypes") {
                for ext in MEDIA_EXTENSIONS {
                    let _ = types_key.set_value(ext, &"");
                }
            }
        }

        if let Ok((prog_key, _)) = hkcu.create_subkey(r"Software\Classes\MinPlayer.MediaFile") {
            let _ = prog_key.set_value("", &"MinPlayer Media File");
            if let Ok((icon_key, _)) = prog_key.create_subkey("DefaultIcon") {
                let _ = icon_key.set_value("", &format!("\"{exe_str}\",0"));
            }
            if let Ok((cmd_key, _)) = prog_key.create_subkey(r"shell\open\command") {
                let _ = cmd_key.set_value("", &format!("\"{exe_str}\" \"%1\""));
            }
        }
        for ext in MEDIA_EXTENSIONS {
            let sub_path = format!(r"Software\Classes\{ext}\OpenWithProgids");
            if let Ok((ow_key, _)) = hkcu.create_subkey(&sub_path) {
                let _ = ow_key.set_value("MinPlayer.MediaFile", &"");
            }
        }

        use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
        unsafe {
            SHChangeNotify(
                SHCNE_ASSOCCHANGED as i32,
                SHCNF_IDLIST,
                std::ptr::null(),
                std::ptr::null(),
            );
        }
    }

    // 4. First-Run Personalization Seed
    if let Some(roaming) = dirs::config_dir() {
        let app_data_dir = roaming.join("com.minplayer.aurora");
        let _ = write_setup_seed_to_dir(&app_data_dir, opts);
    }

    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn apply_windows_personalization(_opts: &InstallOptions) -> Result<(), String> {
    Ok(())
}

pub async fn execute_full_install(
    tx: Sender<ProgressUpdate>,
    mut opts: InstallOptions,
) -> Result<(), String> {
    let normalized_dir = validate_and_normalize_install_dir(&opts.install_dir)?;
    opts.install_dir = normalized_dir;

    let tmp_dir = std::env::temp_dir().join(format!("MinPlayerSetup_{}", std::process::id()));
    std::fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
    let _tmp_guard = TempDirGuard(tmp_dir.clone());

    let payload_exe = resolve_nsis_payload(&tx, &tmp_dir).await?;

    emit(
        &tx,
        0.50,
        format!("Đang cài đặt MinPlayer v4 vào {}...", opts.install_dir),
    );

    let raw_args = build_nsis_raw_args(&opts.install_dir)?;
    let exe_clone = payload_exe.clone();
    let status = tokio::task::spawn_blocking(move || {
        let mut cmd = Command::new(&exe_clone);
        #[cfg(target_os = "windows")]
        {
            cmd.raw_arg(&raw_args);
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        #[cfg(not(target_os = "windows"))]
        let _ = raw_args;
        cmd.status()
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("Không thể chạy trình cài đặt NSIS: {e}"))?;

    if !status.success() {
        return Err(format!("Bộ cài NSIS kết thúc với mã lỗi: {:?}", status.code()));
    }

    emit(
        &tx,
        0.84,
        "Đang tạo Shortcut, đăng ký Windows Open With (12 định dạng) & lưu cấu hình...",
    );

    let opts_clone = opts.clone();
    tokio::task::spawn_blocking(move || apply_windows_personalization(&opts_clone))
        .await
        .map_err(|e| e.to_string())??;

    let _ = tx.send(ProgressUpdate {
        percent: 1.0,
        message: "Cài đặt MinPlayer v4 hoàn tất!".into(),
        done: true,
        error: None,
    });
    Ok(())
}

pub async fn execute_clean_uninstall(
    tx: Sender<ProgressUpdate>,
    install_dir: String,
    remove_user_data: bool,
) -> Result<(), String> {
    emit(&tx, 0.20, "Đang dừng tiến trình MinPlayer nếu đang chạy...");
    let dir_clone = install_dir.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            let mut kill = Command::new("taskkill");
            kill.args(["/IM", "MinPlayer.exe", "/T", "/F"])
                .creation_flags(CREATE_NO_WINDOW);
            let _ = kill.output();
        }
        let target = PathBuf::from(&dir_clone);
        let uninst = target.join("Uninstall.exe");
        if uninst.exists() {
            let mut cmd = Command::new(&uninst);
            cmd.arg("/S");
            #[cfg(target_os = "windows")]
            cmd.creation_flags(CREATE_NO_WINDOW);
            let _ = cmd.status();
        } else if target.exists() {
            let _ = std::fs::remove_dir_all(&target);
        }

        #[cfg(target_os = "windows")]
        {
            use winreg::RegKey;
            use winreg::enums::HKEY_CURRENT_USER;
            let hkcu = RegKey::predef(HKEY_CURRENT_USER);
            if let Ok(run_key) = hkcu.open_subkey_with_flags(
                r"Software\Microsoft\Windows\CurrentVersion\Run",
                winreg::enums::KEY_SET_VALUE,
            ) {
                let _ = run_key.delete_value("MinPlayer");
            }
            let _ = hkcu.delete_subkey_all(r"Software\Classes\Applications\MinPlayer.exe");
            let _ = hkcu.delete_subkey_all(r"Software\Classes\MinPlayer.MediaFile");
            for ext in MEDIA_EXTENSIONS {
                let sub_path = format!(r"Software\Classes\{ext}\OpenWithProgids");
                if let Ok(ow) = hkcu.open_subkey_with_flags(&sub_path, winreg::enums::KEY_SET_VALUE)
                {
                    let _ = ow.delete_value("MinPlayer.MediaFile");
                }
            }
            if let Some(desktop) = dirs::desktop_dir() {
                let _ = std::fs::remove_file(desktop.join("MinPlayer.lnk"));
            }
        }

        if remove_user_data && let Some(roaming) = dirs::config_dir() {
            let _ = std::fs::remove_dir_all(roaming.join("com.minplayer.aurora"));
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())??;

    let _ = tx.send(ProgressUpdate {
        percent: 1.0,
        message: "Đã gỡ cài đặt sạch MinPlayer và dọn sạch Registry / Open With!".into(),
        done: true,
        error: None,
    });
    Ok(())
}

pub fn launch_installed_app(install_dir: &str) -> Result<(), String> {
    let normalized = validate_and_normalize_install_dir(install_dir)?;
    let exe = find_installed_exe(Path::new(&normalized));
    if !exe.exists() {
        return Err(format!("Không tìm thấy tệp thực thi tại {}", exe.display()));
    }
    Command::new(&exe)
        .spawn()
        .map_err(|e| format!("Không thể khởi chạy MinPlayer: {e}"))?;
    Ok(())
}

pub fn format_gb(bytes: u64) -> String {
    if bytes == 0 {
        return "—".into();
    }
    format!("{:.1} GB", bytes as f64 / 1_073_741_824.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_nsis_raw_args_unquoted_path_with_spaces() {
        assert_eq!(
            build_nsis_raw_args(r#" "C:\Users\Phan Minh\AppData\Local\MinPlayer\" "#).unwrap(),
            r"/S /D=C:\Users\Phan Minh\AppData\Local\MinPlayer"
        );
    }

    #[test]
    fn test_validate_install_dir_handles_drive_root_and_rejects_invalid() {
        assert_eq!(
            validate_and_normalize_install_dir(r"D:\").unwrap(),
            r"D:\MinPlayer"
        );
        assert_eq!(
            validate_and_normalize_install_dir("E:").unwrap(),
            r"E:\MinPlayer"
        );
        assert_eq!(
            build_nsis_raw_args(r"D:\").unwrap(),
            r"/S /D=D:\MinPlayer"
        );
        assert!(validate_and_normalize_install_dir("   ").is_err());
        assert!(validate_and_normalize_install_dir("C:\\Apps\nEvil").is_err());
        assert!(validate_and_normalize_install_dir("C:\\Apps\0Evil").is_err());
    }

    #[test]
    fn test_write_setup_seed_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("minplayer_seed_test_{}", std::process::id()));
        let opts = InstallOptions {
            install_dir: r"C:\Apps\MinPlayer".into(),
            create_desktop_shortcut: true,
            start_with_windows: false,
            register_open_with: true,
            launch_after_install: true,
            theme: "vision-glass".into(),
            language: "vi".into(),
            initial_folder: Some(r"D:\Music".into()),
        };
        let path = write_setup_seed_to_dir(&tmp, &opts).unwrap();
        let raw = std::fs::read_to_string(&path).unwrap();
        let parsed: SetupSeedFile = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed.theme, "vision-glass");
        assert_eq!(parsed.language, "vi");
        assert_eq!(parsed.initial_folder.as_deref(), Some(r"D:\Music"));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_media_extensions_pubkey_and_disk_space() {
        assert_eq!(MEDIA_EXTENSIONS.len(), 12);
        assert!(MEDIA_EXTENSIONS.contains(&".flac"));
        assert!(MEDIA_EXTENSIONS.contains(&".mkv"));
        assert!(decode_embedded_public_key().is_ok());
        assert!(get_free_disk_bytes(r"C:\") > 0);
    }
}
