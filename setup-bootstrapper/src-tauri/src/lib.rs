pub mod installer;

#[cfg(all(feature = "embedded-payload", dev))]
compile_error!(
    "embedded-payload must be built with the `custom-protocol` feature enabled so ../dist is embedded instead of loading localhost:1430"
);

use installer::{
    default_install_dir, detect_existing_install, execute_full_install, get_free_disk_bytes,
    has_embedded_payload, launch_installed_app, InstallOptions, InstallProgressEvent, SetupContext,
    APP_VERSION,
};
use tauri::{AppHandle, Emitter, Manager};

#[tauri::command]
fn get_setup_context() -> SetupContext {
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
}

#[tauri::command]
fn check_disk_space(path: String) -> u64 {
    get_free_disk_bytes(&path)
}

#[tauri::command]
async fn start_install(app: AppHandle, opts: InstallOptions) -> Result<(), String> {
    execute_full_install(app, opts).await
}

#[tauri::command]
async fn run_simulated_install(app: AppHandle) -> Result<(), String> {
    let stages = [
        ("prepare", 18, "Đang giải nén & kiểm tra chữ ký Ed25519 gói cài đặt..."),
        ("install", 52, "Đang cài đặt MinPlayer (NSIS Per-User, không hỏi UAC)..."),
        ("personalize", 84, "Đang tạo Shortcut, đăng ký Windows Open With & lưu chủ đề Aurora..."),
        ("done", 100, "Cài đặt MinPlayer hoàn tất!"),
    ];
    for (stage, pct, msg) in stages {
        let _ = app.emit(
            "setup-progress",
            InstallProgressEvent {
                stage: stage.into(),
                percent: pct,
                message: msg.into(),
            },
        );
        tokio::time::sleep(std::time::Duration::from_millis(650)).await;
    }
    Ok(())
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
                let _ = window_vibrancy::apply_acrylic(&win, Some((6, 10, 20, 200)));
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_setup_context,
            check_disk_space,
            start_install,
            run_simulated_install,
            launch_minplayer,
        ])
        .run(tauri::generate_context!())
        .expect("error while running MinPlayer Aurora Setup");
}
