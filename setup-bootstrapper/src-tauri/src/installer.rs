#[cfg(not(feature = "embedded-payload"))]
use base64::Engine;
#[cfg(not(feature = "embedded-payload"))]
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::{AppHandle, Emitter};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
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
pub struct SetupContext {
    pub version: String,
    pub author: String,
    pub repo_url: String,
    pub default_install_dir: String,
    pub existing_version: Option<String>,
    pub existing_install_dir: Option<String>,
    pub has_embedded_payload: bool,
    pub free_disk_bytes: Option<u64>,
    pub required_bytes: u64,
}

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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallProgressEvent {
    pub stage: String, // "prepare" | "install" | "personalize" | "done" | "error"
    pub percent: u8,
    pub message: String,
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

fn loc(lang: &str, vi: &str, en: &str) -> String {
    if lang.eq_ignore_ascii_case("en") {
        en.to_string()
    } else {
        vi.to_string()
    }
}

pub fn default_install_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\AppData\Local"))
        .join("MinPlayer")
}

pub fn has_embedded_payload() -> bool {
    cfg!(feature = "embedded-payload")
}

pub fn detect_existing_install() -> (Option<String>, Option<String>) {
    #[cfg(target_os = "windows")]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(uninst) = hkcu.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Uninstall")
        {
            for name in uninst.enum_keys().flatten() {
                if let Ok(sub) = uninst.open_subkey(&name) {
                    let display: String = sub.get_value("DisplayName").unwrap_or_default();
                    if display.to_lowercase().contains("minplayer") {
                        let ver: Option<String> = sub.get_value("DisplayVersion").ok();
                        let loc_dir: Option<String> = sub.get_value("InstallLocation").ok();
                        return (ver, loc_dir);
                    }
                }
            }
        }
    }

    let def = default_install_dir();
    if def.join("minplayer.exe").exists() {
        return (
            Some(APP_VERSION.into()),
            Some(def.to_string_lossy().to_string()),
        );
    }
    (None, None)
}

pub fn get_free_disk_bytes(path_str: &str) -> Option<u64> {
    let trimmed = path_str.trim().trim_matches('"').trim();
    if trimmed.is_empty() {
        return None;
    }

    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

        let normalized = trimmed.replace('/', "\\");
        let bytes = normalized.as_bytes();
        // If bare drive letter like "Z:" is typed, expand to "Z:\" so existence check targets root
        let mut probe = if bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            PathBuf::from(format!("{normalized}\\"))
        } else {
            PathBuf::from(&normalized)
        };

        // Walk up until we find an existing ancestor directory; if even root doesn't exist, drive is invalid
        while !probe.exists() {
            if let Some(p) = probe.parent() {
                if p == probe {
                    break;
                }
                probe = p.to_path_buf();
            } else {
                break;
            }
        }
        if !probe.exists() {
            return None;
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
            return Some(free_avail);
        }
        None
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = trimmed;
        Some(10 * 1024 * 1024 * 1024)
    }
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
    // Avoid bare drive root (e.g. "D:\" -> "D:" which NSIS treats as drive-relative)
    let bytes = clean.as_bytes();
    if bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Ok(format!("{clean}\\MinPlayer"));
    }
    Ok(clean.to_string())
}

pub fn build_nsis_raw_args(target_dir: &str) -> Result<String, String> {
    // Per official NSIS spec: /D= MUST be the final argument and MUST NOT be quoted!
    let clean = validate_and_normalize_install_dir(target_dir)?;
    Ok(format!("/S /D={clean}"))
}

pub fn write_setup_seed_to_dir(app_data_dir: &Path, opts: &InstallOptions) -> Result<PathBuf, String> {
    std::fs::create_dir_all(app_data_dir).map_err(|e| e.to_string())?;
    let seed = SetupSeedFile {
        theme: opts.theme.clone(),
        language: opts.language.clone(),
        initial_folder: opts
            .initial_folder
            .clone()
            .filter(|s| !s.trim().is_empty()),
    };
    let path = app_data_dir.join("setup-seed.json");
    let json = serde_json::to_string_pretty(&seed).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(not(feature = "embedded-payload"))]
fn verify_ed25519_signature(payload: &[u8], signature_b64: &str, lang: &str) -> Result<(), String> {
    let pub_decoded = base64::engine::general_purpose::STANDARD
        .decode(MINISIGN_PUBKEY_B64.trim())
        .map_err(|e| format!("Decode pubkey failed: {e}"))?;
    let pub_str = String::from_utf8(pub_decoded).map_err(|e| e.to_string())?;
    let pk = minisign_verify::PublicKey::decode(&pub_str)
        .map_err(|e| format!("Invalid minisign pubkey: {e}"))?;

    let sig_decoded = base64::engine::general_purpose::STANDARD
        .decode(signature_b64.trim())
        .map_err(|e| format!("Decode signature failed: {e}"))?;
    let sig_str = String::from_utf8(sig_decoded).map_err(|e| e.to_string())?;
    let sig = minisign_verify::Signature::decode(&sig_str)
        .map_err(|e| format!("Invalid minisign signature: {e}"))?;

    pk.verify(payload, &sig, false).map_err(|e| {
        format!(
            "{}: {e}",
            loc(
                lang,
                "Xác thực chữ ký số Ed25519 thất bại",
                "Ed25519 signature verification failed"
            )
        )
    })?;
    Ok(())
}

async fn resolve_nsis_payload(app: &AppHandle, tmp_dir: &Path, lang: &str) -> Result<PathBuf, String> {
    let out_exe = tmp_dir.join("MinPlayer-inner-setup.exe");

    #[cfg(feature = "embedded-payload")]
    {
        let _ = app.emit(
            "setup-progress",
            InstallProgressEvent {
                stage: "prepare".into(),
                percent: 16,
                message: loc(
                    lang,
                    "Đang giải nén bộ cài Offline MinPlayer...",
                    "Extracting offline MinPlayer installer...",
                ),
            },
        );
        tokio::fs::write(&out_exe, EMBEDDED_NSIS_BYTES)
            .await
            .map_err(|e| {
                format!(
                    "{}: {e}",
                    loc(
                        lang,
                        "Không thể giải nén gói cài đặt",
                        "Failed to extract installer package"
                    )
                )
            })?;
        return Ok(out_exe);
    }

    #[cfg(not(feature = "embedded-payload"))]
    {
        let _ = app.emit(
            "setup-progress",
            InstallProgressEvent {
                stage: "prepare".into(),
                percent: 8,
                message: loc(
                    lang,
                    "Đang kết nối GitHub Releases (pqminh-4/MinPlayer)...",
                    "Connecting to GitHub Releases (pqminh-4/MinPlayer)...",
                ),
            },
        );

        let client = reqwest::Client::builder()
            .user_agent(concat!("MinPlayer-Aurora-Setup/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| e.to_string())?;

        let manifest: LatestManifest = client
            .get(LATEST_MANIFEST_URL)
            .send()
            .await
            .map_err(|e| {
                format!(
                    "{}: {}",
                    loc(
                        lang,
                        "Không thể tải latest.json từ GitHub",
                        "Failed to download latest.json from GitHub"
                    ),
                    e.without_url()
                )
            })?
            .error_for_status()
            .map_err(|e| {
                format!(
                    "{}: {}",
                    loc(
                        lang,
                        "Chưa có bản phát hành trên GitHub Releases",
                        "No release found on GitHub Releases"
                    ),
                    e.without_url()
                )
            })?
            .json()
            .await
            .map_err(|e| {
                format!(
                    "{}: {e}",
                    loc(
                        lang,
                        "Định dạng latest.json không hợp lệ",
                        "Invalid latest.json manifest format"
                    )
                )
            })?;

        let asset = manifest
            .platforms
            .get("windows-x86_64")
            .or_else(|| manifest.platforms.get("windows-x86_64-nsis"))
            .ok_or_else(|| {
                loc(
                    lang,
                    "Không tìm thấy gói Windows x64 trong latest.json",
                    "Windows x64 package not found in latest.json",
                )
            })?;

        let resp = client
            .get(&asset.url)
            .send()
            .await
            .map_err(|e| {
                format!(
                    "{}: {}",
                    loc(lang, "Tải bộ cài thất bại", "Failed to download installer"),
                    e.without_url()
                )
            })?
            .error_for_status()
            .map_err(|e| {
                format!(
                    "{}: {}",
                    loc(lang, "Lỗi HTTP khi tải bộ cài", "HTTP error while downloading installer"),
                    e.without_url()
                )
            })?;

        let total = resp.content_length().unwrap_or(0);
        let mut bytes_buf = Vec::with_capacity(total as usize);
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let data = chunk.map_err(|e| e.to_string())?;
            bytes_buf.extend_from_slice(&data);
            if total > 0 {
                let pct = 10 + ((bytes_buf.len() as f64 / total as f64) * 20.0) as u8;
                let msg = if lang.eq_ignore_ascii_case("en") {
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
                };
                let _ = app.emit(
                    "setup-progress",
                    InstallProgressEvent {
                        stage: "prepare".into(),
                        percent: pct.min(30),
                        message: msg,
                    },
                );
            }
        }

        let _ = app.emit(
            "setup-progress",
            InstallProgressEvent {
                stage: "prepare".into(),
                percent: 32,
                message: loc(
                    lang,
                    "Đang xác thực chữ ký số Ed25519...",
                    "Verifying Ed25519 cryptographic signature...",
                ),
            },
        );
        verify_ed25519_signature(&bytes_buf, &asset.signature, lang)?;

        tokio::fs::write(&out_exe, &bytes_buf)
            .await
            .map_err(|e| e.to_string())?;
        Ok(out_exe)
    }
}

fn find_installed_exe(target_dir: &Path) -> PathBuf {
    for candidate in ["minplayer.exe", "MinPlayer.exe"] {
        let p = target_dir.join(candidate);
        if p.exists() {
            return p;
        }
    }
    target_dir.join("minplayer.exe")
}

/// Create a Windows Desktop `.lnk` shortcut directly via Win32 COM (`IShellLinkW` + `IPersistFile`).
/// Eliminates PowerShell spawning and prevents any shell/Unicode quote command injection.
#[cfg(target_os = "windows")]
pub fn create_windows_shortcut(
    lnk_path: &Path,
    target_exe: &Path,
    working_dir: &Path,
    description: &str,
) -> Result<(), String> {
    use windows::core::{Interface, HSTRING};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = hr.is_ok();

        let result = (|| -> Result<(), String> {
            let shell_link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("CoCreateInstance(ShellLink) failed: {e}"))?;

            let target_h = HSTRING::from(target_exe.as_os_str());
            let dir_h = HSTRING::from(working_dir.as_os_str());
            let desc_h = HSTRING::from(description);
            let lnk_h = HSTRING::from(lnk_path.as_os_str());

            shell_link
                .SetPath(&target_h)
                .map_err(|e| format!("IShellLinkW::SetPath failed: {e}"))?;
            shell_link
                .SetWorkingDirectory(&dir_h)
                .map_err(|e| format!("IShellLinkW::SetWorkingDirectory failed: {e}"))?;
            shell_link
                .SetDescription(&desc_h)
                .map_err(|e| format!("IShellLinkW::SetDescription failed: {e}"))?;

            let persist: IPersistFile = shell_link
                .cast()
                .map_err(|e| format!("QueryInterface(IPersistFile) failed: {e}"))?;
            persist
                .Save(&lnk_h, true)
                .map_err(|e| format!("IPersistFile::Save failed: {e}"))?;
            Ok(())
        })();

        if should_uninit {
            CoUninitialize();
        }
        result
    }
}

/// Gracefully close any running `minplayer.exe` instance (including instances hidden in the
/// System Tray) before running silent NSIS `/S` upgrade so `minplayer.exe` is never file-locked.
#[cfg(target_os = "windows")]
fn terminate_running_minplayer() {
    use windows_sys::Win32::Foundation::{CloseHandle, BOOL, HWND, INVALID_HANDLE_VALUE, LPARAM};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
    };

    unsafe extern "system" fn close_matching_windows(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let target_pid = lparam as u32;
        let mut win_pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut win_pid);
        if win_pid == target_pid {
            let _ = PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        1
    }

    let self_pid = std::process::id();
    let mut target_pids: Vec<u32> = Vec::new();

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe_name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                if entry.th32ProcessID != self_pid
                    && exe_name.eq_ignore_ascii_case("minplayer.exe")
                {
                    target_pids.push(entry.th32ProcessID);
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);

        for pid in target_pids {
            // 1. Try polite WM_CLOSE first
            let _ = EnumWindows(Some(close_matching_windows), pid as LPARAM);
            let handle = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, pid);
            if !handle.is_null() {
                // Wait briefly for clean exit; if hidden in tray (WM_CLOSE intercepted), terminate cleanly
                let wait_res = WaitForSingleObject(handle, 1200);
                if wait_res != 0 {
                    let _ = TerminateProcess(handle, 0);
                    let _ = WaitForSingleObject(handle, 3000);
                }
                CloseHandle(handle);
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn notify_shell_assoc_changed() {
    use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            SHCNF_IDLIST,
            std::ptr::null(),
            std::ptr::null(),
        );
    }
}

#[cfg(target_os = "windows")]
fn unregister_open_with_entries(hkcu: &winreg::RegKey) {
    let _ = hkcu.delete_subkey_all(r"Software\Classes\Applications\minplayer.exe");
    let _ = hkcu.delete_subkey_all(r"Software\Classes\MinPlayer.MediaFile");
    for ext in MEDIA_EXTENSIONS {
        let sub_path = format!(r"Software\Classes\{ext}\OpenWithProgids");
        if let Ok(ow_key) =
            hkcu.open_subkey_with_flags(&sub_path, winreg::enums::KEY_SET_VALUE)
        {
            let _ = ow_key.delete_value("MinPlayer.MediaFile");
        }
    }
    notify_shell_assoc_changed();
}

#[cfg(target_os = "windows")]
fn apply_windows_personalization(opts: &InstallOptions) -> Result<(), String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let install_path = PathBuf::from(&opts.install_dir);
    let exe_path = find_installed_exe(&install_path);
    let exe_str = exe_path.to_string_lossy().to_string();

    // 1. Desktop Shortcut (.lnk) via safe native Win32 COM (zero PowerShell)
    if let Some(desktop) = dirs::desktop_dir() {
        let lnk = desktop.join("MinPlayer.lnk");
        if opts.create_desktop_shortcut {
            let _ = create_windows_shortcut(
                &lnk,
                &exe_path,
                &install_path,
                "MinPlayer — Sequoia Craft Music & Cinema Suite (Phan Quốc Minh)",
            );
        } else if lnk.exists() {
            let _ = std::fs::remove_file(&lnk);
        }
    }

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);

    // 2. Start with Windows (HKCU Run — zero UAC)
    if let Ok((run_key, _)) =
        hkcu.create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
    {
        if opts.start_with_windows {
            let _ = run_key.set_value("MinPlayer", &format!("\"{exe_str}\""));
        } else {
            let _ = run_key.delete_value("MinPlayer");
        }
    }

    // 3. Windows Open With per-user media file associations (HKCU\Software\Classes — zero UAC)
    if opts.register_open_with {
        if let Ok((app_key, _)) =
            hkcu.create_subkey(r"Software\Classes\Applications\minplayer.exe")
        {
            let _ = app_key.set_value("FriendlyAppName", &"MinPlayer — Music & Cinema Suite");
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

        // Register ProgId & OpenWithProgids so Windows Explorer "Open With" shows MinPlayer immediately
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

        notify_shell_assoc_changed();
    } else {
        unregister_open_with_entries(&hkcu);
    }

    // 4. Write First-Run Personalization Seed (read once by MinPlayer on startup)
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

pub async fn execute_full_install(app: AppHandle, mut opts: InstallOptions) -> Result<(), String> {
    let lang = opts.language.clone();
    let normalized_dir = validate_and_normalize_install_dir(&opts.install_dir)?;
    opts.install_dir = normalized_dir;

    if get_free_disk_bytes(&opts.install_dir).is_none() {
        return Err(loc(
            &lang,
            "Ổ đĩa cài đặt không tồn tại hoặc không thể truy cập.",
            "The selected installation drive does not exist or is inaccessible.",
        ));
    }

    let tmp_dir = std::env::temp_dir().join(format!("MinPlayerSetup_{}", std::process::id()));
    std::fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
    let _tmp_guard = TempDirGuard(tmp_dir.clone());

    let payload_exe = resolve_nsis_payload(&app, &tmp_dir, &lang).await?;

    let _ = app.emit(
        "setup-progress",
        InstallProgressEvent {
            stage: "install".into(),
            percent: 42,
            message: loc(
                &lang,
                "Đang đóng tiến trình MinPlayer đang chạy (nếu có)...",
                "Closing running MinPlayer instances (if any)...",
            ),
        },
    );

    #[cfg(target_os = "windows")]
    tokio::task::spawn_blocking(terminate_running_minplayer)
        .await
        .map_err(|e| e.to_string())?;

    let install_msg = if lang.eq_ignore_ascii_case("en") {
        format!("Installing MinPlayer to {}...", opts.install_dir)
    } else {
        format!("Đang cài đặt MinPlayer vào {}...", opts.install_dir)
    };
    let _ = app.emit(
        "setup-progress",
        InstallProgressEvent {
            stage: "install".into(),
            percent: 50,
            message: install_msg,
        },
    );

    // Run inner NSIS installer silently (/S /D=<target_dir> unquoted)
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
        format!(
            "{}: {e}",
            loc(
                &lang,
                "Không thể chạy trình cài đặt NSIS",
                "Failed to launch NSIS installer"
            )
        )
    })?;

    if !status.success() {
        return Err(format!(
            "{}: {:?}",
            loc(
                &lang,
                "Bộ cài NSIS kết thúc với mã lỗi",
                "NSIS installer exited with error code"
            ),
            status.code()
        ));
    }

    let _ = app.emit(
        "setup-progress",
        InstallProgressEvent {
            stage: "personalize".into(),
            percent: 82,
            message: loc(
                &lang,
                "Đang áp dụng tuỳ chọn cá nhân hoá, Shortcut & Windows Open With...",
                "Applying personalization, Desktop shortcut & Windows Open With...",
            ),
        },
    );

    let opts_clone = opts.clone();
    tokio::task::spawn_blocking(move || apply_windows_personalization(&opts_clone))
        .await
        .map_err(|e| e.to_string())??;

    let _ = app.emit(
        "setup-progress",
        InstallProgressEvent {
            stage: "done".into(),
            percent: 100,
            message: loc(
                &lang,
                "Cài đặt MinPlayer hoàn tất!",
                "MinPlayer installation complete!",
            ),
        },
    );
    Ok(())
}

pub fn launch_installed_app(install_dir: &str) -> Result<(), String> {
    let normalized = validate_and_normalize_install_dir(install_dir)?;
    let exe = find_installed_exe(Path::new(&normalized));
    if !exe.exists() {
        return Err(format!("Executable not found at {}", exe.display()));
    }
    Command::new(&exe)
        .spawn()
        .map_err(|e| format!("Failed to launch MinPlayer: {e}"))?;
    Ok(())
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
            theme: "dark".into(),
            language: "vi".into(),
            initial_folder: Some(r"D:\Music".into()),
        };
        let path = write_setup_seed_to_dir(&tmp, &opts).unwrap();
        let raw = std::fs::read_to_string(&path).unwrap();
        let parsed: SetupSeedFile = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed.theme, "dark");
        assert_eq!(parsed.language, "vi");
        assert_eq!(parsed.initial_folder.as_deref(), Some(r"D:\Music"));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_media_extensions_and_disk_space() {
        assert!(MEDIA_EXTENSIONS.contains(&".flac"));
        assert!(MEDIA_EXTENSIONS.contains(&".mkv"));
        assert!(get_free_disk_bytes(r"C:\").unwrap_or(0) > 0);
        // Non-existent drive letter must return None rather than 0
        assert!(get_free_disk_bytes(r"Q:\DoesNotExist\MinPlayer").is_none() || Path::new(r"Q:\").exists());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn test_com_shortcut_safe_with_unicode_curved_quote() {
        let tmp = std::env::temp_dir().join(format!(
            "minplayer_lnk_O\u{2019}TiếngViệt_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&tmp);
        let target = tmp.join("minplayer.exe");
        let _ = std::fs::write(&target, b"dummy");
        let lnk = tmp.join("MinPlayer.lnk");

        create_windows_shortcut(&lnk, &target, &tmp, "MinPlayer COM Shortcut Test").unwrap();
        assert!(lnk.exists());
        assert!(std::fs::metadata(&lnk).unwrap().len() > 64);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
