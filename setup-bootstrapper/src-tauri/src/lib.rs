pub mod installer;

#[cfg(all(feature = "embedded-payload", dev))]
compile_error!(
    "embedded-payload must be built with the `custom-protocol` feature enabled so ../dist is embedded instead of loading localhost:1430"
);

use installer::{
    default_install_dir, detect_existing_install, execute_full_install, get_free_disk_bytes,
    has_embedded_payload, launch_installed_app, InstallOptions, SetupContext, APP_VERSION,
};
use tauri::{AppHandle, Manager};

#[cfg(target_os = "windows")]
fn apply_setup_acrylic(win: &tauri::WebviewWindow, is_dark: bool) -> bool {
    // Neutral Graphite Dark (#111414) vs Warm Porcelain Light (#F6F7F5)
    let tint = if is_dark {
        (17, 20, 20, 210)
    } else {
        (246, 247, 245, 220)
    };
    window_vibrancy::apply_acrylic(win, Some(tint)).is_ok()
}

#[tauri::command]
async fn get_setup_context() -> Result<SetupContext, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let def_dir = default_install_dir();
        let (existing_version, existing_install_dir) = detect_existing_install();
        let target_str = existing_install_dir
            .clone()
            .unwrap_or_else(|| def_dir.to_string_lossy().to_string());
        let free_disk_bytes = get_free_disk_bytes(&target_str);

        SetupContext {
            version: APP_VERSION.to_string(),
            author: "Phan Quốc Minh".to_string(),
            repo_url: "https://github.com/pqminh-4/MinPlayer".to_string(),
            default_install_dir: target_str,
            existing_version,
            existing_install_dir,
            has_embedded_payload: has_embedded_payload(),
            free_disk_bytes,
            required_bytes: 95 * 1024 * 1024, // ~95 MB
        }
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn check_disk_space(path: String) -> Result<Option<u64>, String> {
    tauri::async_runtime::spawn_blocking(move || get_free_disk_bytes(&path))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn start_install(app: AppHandle, opts: InstallOptions) -> Result<(), String> {
    execute_full_install(app, opts).await
}

#[tauri::command]
fn set_setup_theme_mode(app: AppHandle, is_dark: bool) -> bool {
    #[cfg(target_os = "windows")]
    if let Some(win) = app.get_webview_window("setup") {
        return apply_setup_acrylic(&win, is_dark);
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (app, is_dark);
    false
}

#[tauri::command]
fn launch_minplayer(app: AppHandle, install_dir: String) -> Result<(), String> {
    launch_installed_app(&install_dir)?;
    app.exit(0);
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            #[cfg(target_os = "windows")]
            if let Some(win) = app.get_webview_window("setup") {
                let _ = apply_setup_acrylic(&win, true);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_setup_context,
            check_disk_space,
            start_install,
            set_setup_theme_mode,
            launch_minplayer,
        ])
        .run(tauri::generate_context!())
        .expect("error while running MinPlayer Setup");
}
