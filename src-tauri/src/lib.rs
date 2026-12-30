pub mod commands;
pub mod db;
pub mod media;
pub mod models;
pub mod online;
pub mod server;

use commands::{build_server_info, AppState};
use db::Database;
use media::ffmpeg::{FfmpegCachedProbe, FfmpegToolkit};
use media::watcher::LibraryWatcher;
use models::GlobalShortcutsConfig;
use server::{start_media_server, MediaServerState};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use uuid::Uuid;

const TRAY_ID: &str = "minplayer-tray";

fn build_localized_tray_menu(app: &AppHandle, lang: &str) -> Result<Menu<tauri::Wry>, String> {
    let is_en = lang == "en";
    let show_i = MenuItem::with_id(
        app,
        "show",
        if is_en { "Open MinPlayer" } else { "Mở MinPlayer" },
        true,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let play_i = MenuItem::with_id(
        app,
        "play_pause",
        if is_en { "Play / Pause" } else { "Phát / Tạm dừng" },
        true,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let next_i = MenuItem::with_id(
        app,
        "next",
        if is_en { "Next Track" } else { "Bài tiếp theo" },
        true,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let prev_i = MenuItem::with_id(
        app,
        "prev",
        if is_en { "Previous Track" } else { "Bài trước" },
        true,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let mini_i = MenuItem::with_id(
        app,
        "mini",
        if is_en {
            "Toggle Mini-Player"
        } else {
            "Bật / Tắt Mini-Player"
        },
        true,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let quit_i = MenuItem::with_id(
        app,
        "quit",
        if is_en { "Quit MinPlayer" } else { "Thoát MinPlayer" },
        true,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;

    Menu::with_items(app, &[&show_i, &play_i, &next_i, &prev_i, &mini_i, &quit_i])
        .map_err(|e| e.to_string())
}

pub fn rebuild_tray_menu(app: &AppHandle, lang: &str) -> Result<(), String> {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let menu = build_localized_tray_menu(app, lang)?;
        tray.set_menu(Some(menu)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn validate_shortcut_uniqueness(
    config: &GlobalShortcutsConfig,
    is_en: bool,
) -> Result<(), String> {
    let mut seen = HashSet::new();
    for combo in [
        config.play_pause.trim(),
        config.next.trim(),
        config.prev.trim(),
        config.toggle_mini.trim(),
    ] {
        if combo.is_empty() {
            continue;
        }
        let norm = combo.to_ascii_lowercase();
        if !seen.insert(norm) {
            return Err(if is_en {
                format!("Shortcut '{combo}' is duplicated across two actions.")
            } else {
                format!("Phím tắt '{combo}' bị trùng lặp giữa hai hành động.")
            });
        }
    }
    Ok(())
}

pub fn register_global_shortcuts_best_effort(app: &AppHandle, config: &GlobalShortcutsConfig) {
    let _ = app.global_shortcut().unregister_all();
    let entries = [
        (config.play_pause.trim(), "play_pause"),
        (config.next.trim(), "next"),
        (config.prev.trim(), "prev"),
        (config.toggle_mini.trim(), "toggle_mini"),
    ];
    for (combo, action) in entries {
        if combo.is_empty() {
            continue;
        }
        let app_h = app.clone();
        let act = action.to_string();
        let _ = app.global_shortcut().on_shortcut(combo, move |_app, _sc, ev| {
            if ev.state == ShortcutState::Pressed {
                let _ = app_h.emit("tray-action", act.as_str());
            }
        });
    }
}

pub fn apply_global_shortcuts_strict(
    app: &AppHandle,
    config: &GlobalShortcutsConfig,
    is_en: bool,
) -> Result<(), String> {
    validate_shortcut_uniqueness(config, is_en)?;
    app.global_shortcut().unregister_all().map_err(|e| {
        if is_en {
            format!("Failed to reset global shortcuts: {e}")
        } else {
            format!("Không thể đặt lại phím tắt toàn cục: {e}")
        }
    })?;

    let entries = [
        (config.play_pause.trim(), "play_pause"),
        (config.next.trim(), "next"),
        (config.prev.trim(), "prev"),
        (config.toggle_mini.trim(), "toggle_mini"),
    ];
    for (combo, action) in entries {
        if combo.is_empty() {
            continue;
        }
        let app_h = app.clone();
        let act = action.to_string();
        app.global_shortcut()
            .on_shortcut(combo, move |_app, _sc, ev| {
                if ev.state == ShortcutState::Pressed {
                    let _ = app_h.emit("tray-action", act.as_str());
                }
            })
            .map_err(|e| {
                if is_en {
                    format!("Shortcut '{combo}' is invalid or already used by another app: {e}")
                } else {
                    format!("Phím tắt '{combo}' không hợp lệ hoặc đang được ứng dụng khác dùng: {e}")
                }
            })?;
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            // Focus existing main window and forward any files opened via Windows "Open With"
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
            let files: Vec<String> = argv
                .into_iter()
                .skip(1)
                .filter(|arg| !arg.starts_with('-') && std::path::Path::new(arg).exists())
                .collect();
            if !files.is_empty() {
                let _ = app.emit("open-files", files);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            // Portable Mode: if `portable.flag` exists beside minplayer.exe, store DB & cache locally
            let portable_root = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                .filter(|dir| dir.join("portable.flag").is_file());

            let (app_data, cache_dir) = if let Some(p_root) = portable_root {
                (p_root.join("data"), p_root.join("cache"))
            } else {
                let data = app
                    .path()
                    .app_data_dir()
                    .unwrap_or_else(|_| std::env::temp_dir().join("minplayer"));
                let cache = app
                    .path()
                    .app_cache_dir()
                    .unwrap_or_else(|_| data.join("cache"));
                (data, cache)
            };

            let db_path = app_data.join("minplayer.db");
            let db = Database::open(&db_path)?;

            let saved_settings = db.get_all_settings().unwrap_or_default();
            let custom_ffmpeg = saved_settings
                .get("ffmpegPath")
                .and_then(|v| serde_json::from_str::<String>(v).ok());
            let initial_lang = saved_settings
                .get("language")
                .and_then(|v| serde_json::from_str::<String>(v).ok())
                .unwrap_or_else(|| "vi".into());

            // Instant zero-block startup: hydrate cached FFmpeg probe immediately and refresh off main thread
            let cached_ffmpeg = saved_settings
                .get("ffmpegCache")
                .and_then(|v| serde_json::from_str::<FfmpegCachedProbe>(v).ok())
                .and_then(|entry| FfmpegToolkit::from_cache_entry(&entry, custom_ffmpeg.as_deref()));

            let initial_ffmpeg = cached_ffmpeg.unwrap_or_else(|| FfmpegToolkit {
                ffmpeg_bin: custom_ffmpeg.clone().unwrap_or_else(|| "ffmpeg".into()),
                ffprobe_bin: "ffprobe".into(),
                available: false,
                version: None,
                hw_encoder: None,
            });
            let ffmpeg = Arc::new(RwLock::new(initial_ffmpeg));

            let token = Uuid::new_v4().to_string().replace('-', "");
            let base_url = Arc::new(RwLock::new(String::new()));

            let server_state = MediaServerState {
                db: db.clone(),
                ffmpeg: ffmpeg.clone(),
                cache_dir: cache_dir.clone(),
                token: token.clone(),
                base_url: base_url.clone(),
                storyboard_inflight: Arc::new(Mutex::new(std::collections::HashSet::new())),
                storyboard_active_cancel: Arc::new(Mutex::new(None)),
                storyboard_sem: Arc::new(tokio::sync::Semaphore::new(1)),
                http_client: MediaServerState::build_proxy_client(),
            };

            let started_url = tauri::async_runtime::block_on(start_media_server(server_state))?;
            *base_url.write().unwrap_or_else(|e| e.into_inner()) = started_url;

            // Detect/verify FFmpeg + GPU HW encoder asynchronously without blocking window startup
            {
                let app_ff = app.handle().clone();
                let ff_lock = ffmpeg.clone();
                let db_ff = db.clone();
                let base_ff = base_url.clone();
                let tok_ff = token.clone();
                let custom_ff = custom_ffmpeg.clone();
                tauri::async_runtime::spawn(async move {
                    if let Ok(detected) = tauri::async_runtime::spawn_blocking(move || {
                        FfmpegToolkit::detect(custom_ff.as_deref())
                    })
                    .await
                    {
                        *ff_lock.write().unwrap_or_else(|e| e.into_inner()) = detected.clone();
                        if let Ok(cache_json) = serde_json::to_string(&detected.to_cache_entry()) {
                            let _ = db_ff.set_setting("ffmpegCache", &cache_json);
                        }
                        let info = build_server_info(&base_ff, &tok_ff, &detected);
                        let _ = app_ff.emit("server-info-updated", &info);
                    }
                });
            }

            let minimize_to_tray = Arc::new(AtomicBool::new(false));
            if let Some(v) = saved_settings.get("minimizeToTray") {
                if let Ok(b) = serde_json::from_str::<bool>(v) {
                    minimize_to_tray.store(b, Ordering::Relaxed);
                }
            }

            let window_vibrancy = Arc::new(AtomicBool::new(true));
            if let Some(v) = saved_settings.get("windowVibrancy") {
                if let Ok(b) = serde_json::from_str::<bool>(v) {
                    window_vibrancy.store(b, Ordering::Relaxed);
                }
            }

            let low_spec = saved_settings
                .get("lowSpec")
                .and_then(|v| serde_json::from_str::<bool>(v).ok())
                .unwrap_or(false);

            let initial_theme = saved_settings
                .get("theme")
                .and_then(|v| serde_json::from_str::<String>(v).ok())
                .unwrap_or_else(|| "dark".into());
            let initial_mica_dark = match initial_theme.as_str() {
                "light" => Some(false),
                "system" => None,
                _ => Some(true),
            };
            let mica_dark_mode = Arc::new(AtomicU8::new(commands::encode_mica_dark(
                initial_mica_dark,
            )));

            let watcher = Arc::new(LibraryWatcher::start(
                app.handle().clone(),
                db.clone(),
                ffmpeg.clone(),
                cache_dir.clone(),
            ));

            let startup_files: Vec<String> = std::env::args()
                .skip(1)
                .filter(|arg| !arg.starts_with('-') && std::path::Path::new(arg).exists())
                .collect();

            let initial_shortcuts: GlobalShortcutsConfig = saved_settings
                .get("globalShortcuts")
                .and_then(|v| serde_json::from_str::<GlobalShortcutsConfig>(v).ok())
                .unwrap_or_default();

            let mica_supported = Arc::new(AtomicBool::new(false));
            let language_state = Arc::new(RwLock::new(initial_lang.clone()));

            app.manage(AppState {
                db,
                ffmpeg,
                app_data_dir: app_data,
                cache_dir,
                server_base_url: base_url,
                server_token: token,
                minimize_to_tray: minimize_to_tray.clone(),
                window_vibrancy: window_vibrancy.clone(),
                mica_supported: mica_supported.clone(),
                mica_dark_mode,
                mini_toggling: Arc::new(AtomicBool::new(false)),
                language: language_state,
                global_shortcuts: Mutex::new(initial_shortcuts.clone()),
                watcher,
                startup_files: Mutex::new(startup_files),
            });

            #[cfg(target_os = "windows")]
            if window_vibrancy.load(Ordering::Relaxed) && !low_spec {
                if let Some(main_win) = app.get_webview_window("main") {
                    if window_vibrancy::apply_mica(&main_win, initial_mica_dark).is_ok() {
                        mica_supported.store(true, Ordering::Relaxed);
                    }
                }
            }
            #[cfg(not(target_os = "windows"))]
            let _ = low_spec;

            // Safety fallback: ensure main window reveals even if frontend theme hydration stalls
            if let Some(main_win) = app.get_webview_window("main") {
                let win_reveal = main_win.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(650)).await;
                    if let Ok(false) = win_reveal.is_visible() {
                        let _ = win_reveal.show();
                        let _ = win_reveal.set_focus();
                    }
                });
            }

            // Build localized System Tray
            let tray_menu = build_localized_tray_menu(app.handle(), &initial_lang)?;
            let mut tray_builder = TrayIconBuilder::with_id(TRAY_ID)
                .menu(&tray_menu)
                .tooltip("MinPlayer")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.unminimize();
                            let _ = w.set_focus();
                        }
                    }
                    "play_pause" | "next" | "prev" => {
                        let _ = app.emit("tray-action", event.id.as_ref());
                    }
                    "mini" => {
                        let _ = app.emit("tray-action", "toggle_mini");
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.unminimize();
                            let _ = w.set_focus();
                        }
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _ = tray_builder.build(app);

            // Intercept close if minimize-to-tray is enabled; otherwise close mini-player cleanly too
            if let Some(main_win) = app.get_webview_window("main") {
                let tray_flag = minimize_to_tray.clone();
                let win_clone = main_win.clone();
                let app_close = app.handle().clone();
                main_win.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        if tray_flag.load(Ordering::Relaxed) {
                            api.prevent_close();
                            let _ = win_clone.hide();
                        } else if let Some(mini) = app_close.get_webview_window("mini") {
                            let _ = mini.close();
                        }
                    }
                });
            }

            // Register Global Media Keys gracefully using persisted or default bindings
            register_global_shortcuts_best_effort(app.handle(), &initial_shortcuts);

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_server_info,
            commands::update_ffmpeg_path,
            commands::get_library,
            commands::refresh_media_tracks,
            commands::search_library,
            commands::list_folders,
            commands::add_folder,
            commands::remove_folder,
            commands::rescan_all_folders,
            commands::import_local_files,
            commands::add_stream,
            commands::batch_add_streams,
            commands::delete_media_item,
            commands::parse_m3u_file,
            commands::parse_m3u_text,
            commands::toggle_favorite,
            commands::update_resume_progress,
            commands::record_play,
            commands::list_playlists,
            commands::create_playlist,
            commands::create_playlist_from_items,
            commands::create_smart_playlist,
            commands::update_smart_playlist,
            commands::delete_playlist,
            commands::add_to_playlist,
            commands::remove_from_playlist,
            commands::get_play_history,
            commands::get_insights,
            commands::get_all_settings,
            commands::save_setting,
            commands::read_text_file,
            commands::pick_and_read_lyrics_file,
            commands::lookup_media_lyrics,
            commands::enrich_tmdb_poster,
            commands::save_video_screenshot,
            commands::get_cache_stats,
            commands::clear_media_cache,
            commands::set_window_vibrancy,
            commands::set_window_theme_mode,
            commands::reveal_main_window,
            commands::set_minimize_to_tray,
            commands::prepare_for_update,
            commands::consume_setup_seed,
            commands::take_startup_files,
            commands::toggle_mini_player,
            commands::update_tray_language,
            commands::get_global_shortcuts,
            commands::update_global_shortcuts,
        ])
        .run(tauri::generate_context!())
        .expect("error while running MinPlayer");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_shortcut_uniqueness() {
        let def = GlobalShortcutsConfig::default();
        assert!(validate_shortcut_uniqueness(&def, false).is_ok());

        let dup = GlobalShortcutsConfig {
            play_pause: "Alt+Shift+M".into(),
            next: "MediaTrackNext".into(),
            prev: "".into(),
            toggle_mini: "alt+shift+m".into(),
        };
        assert!(validate_shortcut_uniqueness(&dup, false).is_err());
        assert!(validate_shortcut_uniqueness(&dup, true)
            .unwrap_err()
            .contains("duplicated"));

        let empty_ok = GlobalShortcutsConfig {
            play_pause: "".into(),
            next: "".into(),
            prev: "".into(),
            toggle_mini: "Ctrl+Shift+M".into(),
        };
        assert!(validate_shortcut_uniqueness(&empty_ok, false).is_ok());
    }

    #[test]
    fn test_windows_app_manifest_includes_comctl32_v6_and_long_paths() {
        // Custom Windows manifests replace tauri-build's default manifest; omitting
        // Microsoft.Windows.Common-Controls v6 causes TaskDialogIndirect entry point crashes.
        let manifest = include_str!("../app.manifest");
        assert!(
            manifest.contains("Microsoft.Windows.Common-Controls"),
            "app.manifest must declare Microsoft.Windows.Common-Controls dependency"
        );
        assert!(
            manifest.contains("version=\"6.0.0.0\""),
            "app.manifest must request ComCtl32 v6.0.0.0 for TaskDialogIndirect"
        );
        assert!(
            manifest.contains("publicKeyToken=\"6595b64144ccf1df\""),
            "app.manifest must include Microsoft Common-Controls publicKeyToken"
        );
        assert!(
            manifest.contains("level=\"asInvoker\""),
            "app.manifest must specify asInvoker requestedExecutionLevel"
        );
        assert!(
            manifest.contains("<longPathAware"),
            "app.manifest must enable Windows longPathAware"
        );
    }
}
