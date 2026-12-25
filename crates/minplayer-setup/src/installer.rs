//! Pure Rust Windows installation, Ed25519 verification, file association, and clean uninstallation engine
//! for **MinPlayer MinSetup v4** (zero WebView2 / zero Tauri).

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
pub const MINISIGN_PUBKEY_B64: &str = include_str!("../../../assets/updater-pubkey.b64");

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

pub fn validate_https_url(url: &str) -> Result<(), String> {
    if !url.trim().to_ascii_lowercase().starts_with("https://") {
        return Err("Refusing non-HTTPS installer download URL".into());
    }
    Ok(())
}

pub fn decode_signature_payload(signature_field: &str) -> Result<minisign_verify::Signature, String> {
    let trimmed = signature_field.trim();
    if trimmed.starts_with("untrusted comment:") {
        return minisign_verify::Signature::decode(trimmed)
            .map_err(|e| format!("Invalid minisign signature: {e:?}"));
    }
    use base64::Engine as _;
    let sig_decoded = base64::engine::general_purpose::STANDARD
        .decode(trimmed)
        .map_err(|e| format!("Decode signature failed: {e}"))?;
    let sig_str = String::from_utf8(sig_decoded).map_err(|e| e.to_string())?;
    minisign_verify::Signature::decode(&sig_str)
        .map_err(|e| format!("Invalid minisign signature: {e:?}"))
}

#[cfg(not(feature = "embedded-payload"))]
fn verify_ed25519_signature(payload: &[u8], signature_field: &str) -> Result<(), String> {
    let pk = decode_embedded_public_key()?;
    let sig = decode_signature_payload(signature_field)?;

    pk.verify(payload, &sig, false)
        .map_err(|e| format!("Ed25519 signature verification failed: {e}"))?;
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

async fn resolve_nsis_payload(
    tx: &Sender<ProgressUpdate>,
    tmp_dir: &Path,
    english: bool,
) -> Result<PathBuf, String> {
    let out_exe = tmp_dir.join("MinPlayer-inner-setup.exe");

    #[cfg(feature = "embedded-payload")]
    {
        emit(
            tx,
            0.18,
            if english {
                "Extracting embedded MinPlayer v4 Offline SFX payload..."
            } else {
                "Đang giải nén bộ cài Offline MinPlayer v4 (SFX)..."
            },
        );
        tokio::fs::write(&out_exe, EMBEDDED_NSIS_BYTES)
            .await
            .map_err(|e| {
                if english {
                    format!("Failed to extract installer payload: {e}")
                } else {
                    format!("Không thể giải nén gói cài đặt: {e}")
                }
            })?;
        return Ok(out_exe);
    }

    #[cfg(not(feature = "embedded-payload"))]
    {
        emit(
            tx,
            0.08,
            if english {
                "Connecting to GitHub Releases (pqminh-4/MinPlayer)..."
            } else {
                "Đang kết nối GitHub Releases (pqminh-4/MinPlayer)..."
            },
        );
        let client = reqwest::Client::builder()
            .user_agent(format!("MinPlayer-MinSetup/{APP_VERSION}"))
            .build()
            .map_err(|e| e.to_string())?;

        let manifest: LatestManifest = client
            .get(LATEST_MANIFEST_URL)
            .send()
            .await
            .map_err(|e| {
                if english {
                    format!("Unable to fetch latest.json from GitHub: {e}")
                } else {
                    format!("Không thể tải latest.json từ GitHub: {e}")
                }
            })?
            .error_for_status()
            .map_err(|e| {
                if english {
                    format!("GitHub Releases manifest unavailable: {e}")
                } else {
                    format!("Chưa có bản phát hành trên GitHub Releases: {e}")
                }
            })?
            .json()
            .await
            .map_err(|e| {
                if english {
                    format!("Invalid latest.json format: {e}")
                } else {
                    format!("Định dạng latest.json không hợp lệ: {e}")
                }
            })?;

        let asset = manifest
            .platforms
            .get("windows-x86_64")
            .or_else(|| manifest.platforms.get("windows-x86_64-nsis"))
            .ok_or_else(|| {
                if english {
                    "No Windows x64 package found in latest.json".to_string()
                } else {
                    "Không tìm thấy gói Windows x64 trong latest.json".to_string()
                }
            })?;

        validate_https_url(&asset.url)?;

        let resp = client
            .get(&asset.url)
            .send()
            .await
            .map_err(|e| {
                if english {
                    format!("Installer download failed: {e}")
                } else {
                    format!("Tải bộ cài thất bại: {e}")
                }
            })?
            .error_for_status()
            .map_err(|e| {
                if english {
                    format!("Installer HTTP error: {e}")
                } else {
                    format!("Lỗi HTTP khi tải bộ cài: {e}")
                }
            })?;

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
                    if english {
                        format!(
                            "Downloading MinPlayer ({:.1} / {:.1} MB)...",
                            bytes_buf.len() as f64 / 1_048_576.0,
                            total as f64 / 1_048_576.0
                        )
                    } else {
                        format!(
                            "Đang tải MinPlayer ({:.1} / {:.1} MB)...",
                            bytes_buf.len() as f64 / 1_048_576.0,
                            total as f64 / 1_048_576.0
                        )
                    },
                );
            }
        }

        emit(
            tx,
            0.36,
            if english {
                "Verifying Ed25519 digital signature..."
            } else {
                "Đang xác thực chữ ký số Ed25519..."
            },
        );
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

    // 1. Desktop & Start Menu Shortcuts (.lnk)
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
        } else {
            if lnk.exists() {
                let _ = std::fs::remove_file(&lnk);
            }
            if let Some(roaming) = dirs::config_dir() {
                let sm_dir = roaming
                    .join("Microsoft")
                    .join("Windows")
                    .join("Start Menu")
                    .join("Programs")
                    .join("MinPlayer");
                let _ = std::fs::remove_dir_all(sm_dir);
            }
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
    } else {
        // User opted out of Windows Open With in MinSetup: clear any keys written by inner NSIS
        let _ = hkcu.delete_subkey_all(r"Software\Classes\Applications\MinPlayer.exe");
        let _ = hkcu.delete_subkey_all(r"Software\Classes\MinPlayer.MediaFile");
        for ext in MEDIA_EXTENSIONS {
            let sub_path = format!(r"Software\Classes\{ext}\OpenWithProgids");
            if let Ok(ow) = hkcu.open_subkey_with_flags(&sub_path, winreg::enums::KEY_SET_VALUE) {
                let _ = ow.delete_value("MinPlayer.MediaFile");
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

    // 4. First-Run Personalization Seed (canonical %APPDATA%\MinPlayer)
    if let Some(roaming) = dirs::config_dir() {
        let app_data_dir = roaming.join("MinPlayer");
        let _ = write_setup_seed_to_dir(&app_data_dir, opts);
    }

    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn apply_windows_personalization(_opts: &InstallOptions) -> Result<(), String> {
    Ok(())
}

pub fn remove_installed_binaries_safely(target_dir: &Path) {
    for fname in ["MinPlayer.exe", "minplayer.exe", "Uninstall.exe"] {
        let p = target_dir.join(fname);
        if p.is_file() {
            let _ = std::fs::remove_file(p);
        }
    }
    if let Ok(entries) = std::fs::read_dir(target_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.ends_with(".dll") || name.contains(".old.") {
                let _ = std::fs::remove_file(p);
            }
        }
    }
    // Remove install directory only if now empty (never deletes user DB/cache if co-located)
    let _ = std::fs::remove_dir(target_dir);
}

pub fn remove_user_data_dirs(roaming_base: Option<&Path>, local_base: Option<&Path>, install_dir: &Path) {
    if let Some(roaming) = roaming_base {
        let _ = std::fs::remove_dir_all(roaming.join("MinPlayer"));
        let _ = std::fs::remove_dir_all(roaming.join("com.minplayer.aurora"));
    }
    if let Some(local) = local_base {
        let _ = std::fs::remove_dir_all(local.join("MinPlayer").join("cache"));
        for fname in ["minplayer.db", "minplayer.db-wal", "minplayer.db-shm"] {
            let _ = std::fs::remove_file(local.join("MinPlayer").join(fname));
        }
    }
    for fname in ["minplayer.db", "minplayer.db-wal", "minplayer.db-shm"] {
        let _ = std::fs::remove_file(install_dir.join(fname));
    }
    let _ = std::fs::remove_dir_all(install_dir.join("cache"));
    let _ = std::fs::remove_dir(install_dir);
}

pub async fn execute_full_install(
    tx: Sender<ProgressUpdate>,
    mut opts: InstallOptions,
    english: bool,
) -> Result<(), String> {
    let normalized_dir = validate_and_normalize_install_dir(&opts.install_dir)?;
    opts.install_dir = normalized_dir;

    let tmp_dir = std::env::temp_dir().join(format!("MinPlayerSetup_{}", std::process::id()));
    std::fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
    let _tmp_guard = TempDirGuard(tmp_dir.clone());

    let payload_exe = resolve_nsis_payload(&tx, &tmp_dir, english).await?;

    emit(
        &tx,
        0.50,
        if english {
            format!("Installing MinPlayer v{APP_VERSION} to {}...", opts.install_dir)
        } else {
            format!("Đang cài đặt MinPlayer v{APP_VERSION} vào {}...", opts.install_dir)
        },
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
    .map_err(|e| {
        if english {
            format!("Failed to run NSIS installer: {e}")
        } else {
            format!("Không thể chạy trình cài đặt NSIS: {e}")
        }
    })?;

    if !status.success() {
        return Err(if english {
            format!("NSIS installer exited with code: {:?}", status.code())
        } else {
            format!("Bộ cài NSIS kết thúc với mã lỗi: {:?}", status.code())
        });
    }

    emit(
        &tx,
        0.84,
        if english {
            "Creating shortcuts, registering Windows Open With (12 formats) & saving preferences..."
        } else {
            "Đang tạo Shortcut, đăng ký Windows Open With (12 định dạng) & lưu cấu hình..."
        },
    );

    let opts_clone = opts.clone();
    tokio::task::spawn_blocking(move || apply_windows_personalization(&opts_clone))
        .await
        .map_err(|e| e.to_string())??;

    let _ = tx.send(ProgressUpdate {
        percent: 1.0,
        message: if english {
            format!("MinPlayer v{APP_VERSION} installation complete!")
        } else {
            format!("Cài đặt MinPlayer v{APP_VERSION} hoàn tất!")
        },
        done: true,
        error: None,
    });
    Ok(())
}

pub async fn execute_clean_uninstall(
    tx: Sender<ProgressUpdate>,
    install_dir: String,
    remove_user_data: bool,
    english: bool,
) -> Result<(), String> {
    emit(
        &tx,
        0.20,
        if english {
            "Stopping running MinPlayer processes..."
        } else {
            "Đang dừng tiến trình MinPlayer nếu đang chạy..."
        },
    );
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
            remove_installed_binaries_safely(&target);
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
            if let Some(roaming) = dirs::config_dir() {
                let sm_dir = roaming
                    .join("Microsoft")
                    .join("Windows")
                    .join("Start Menu")
                    .join("Programs")
                    .join("MinPlayer");
                let _ = std::fs::remove_dir_all(sm_dir);
            }
            let _ = hkcu.delete_subkey_all(
                r"Software\Microsoft\Windows\CurrentVersion\Uninstall\MinPlayer",
            );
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

        if remove_user_data {
            remove_user_data_dirs(
                dirs::config_dir().as_deref(),
                dirs::data_local_dir().as_deref(),
                &target,
            );
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())??;

    let _ = tx.send(ProgressUpdate {
        percent: 1.0,
        message: if english {
            "MinPlayer cleanly uninstalled and Windows Open With registry keys removed!".into()
        } else {
            "Đã gỡ cài đặt sạch MinPlayer và dọn sạch Registry / Open With!".into()
        },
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
        assert!(validate_https_url("https://github.com/pqminh-4/MinPlayer/releases").is_ok());
        assert!(validate_https_url("http://insecure.example.com/setup.exe").is_err());
    }

    #[test]
    fn test_safe_binary_removal_preserves_user_db_until_explicit_wipe() {
        let tmp = std::env::temp_dir().join(format!(
            "minplayer_uninst_test_{}",
            std::process::id()
        ));
        let install_dir = tmp.join("local").join("MinPlayer");
        let roaming = tmp.join("roaming");
        let roaming_data = roaming.join("MinPlayer");
        std::fs::create_dir_all(install_dir.join("cache")).unwrap();
        std::fs::create_dir_all(&roaming_data).unwrap();

        std::fs::write(install_dir.join("MinPlayer.exe"), b"bin").unwrap();
        std::fs::write(install_dir.join("vcruntime140.dll"), b"dll").unwrap();
        std::fs::write(install_dir.join("minplayer.db"), b"db").unwrap();
        std::fs::write(roaming_data.join("minplayer.db"), b"roaming_db").unwrap();

        // Removing binaries without remove_user_data must NOT delete minplayer.db
        remove_installed_binaries_safely(&install_dir);
        assert!(!install_dir.join("MinPlayer.exe").exists());
        assert!(!install_dir.join("vcruntime140.dll").exists());
        assert!(install_dir.join("minplayer.db").is_file());
        assert!(roaming_data.join("minplayer.db").is_file());

        // Explicit remove_user_data wipes roaming, cache, and legacy co-located DB
        remove_user_data_dirs(Some(&roaming), Some(&tmp.join("local")), &install_dir);
        assert!(!roaming_data.exists());
        assert!(!install_dir.join("minplayer.db").exists());
        assert!(!install_dir.join("cache").exists());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
