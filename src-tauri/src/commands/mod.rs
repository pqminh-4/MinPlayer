use crate::db::Database;
use crate::media::ffmpeg::FfmpegToolkit;
use crate::media::scanner::{extract_dominant_colors, index_single_file, scan_folder_with_progress};
use crate::media::watcher::LibraryWatcher;
use crate::models::{
    InsightsData, LibraryFolder, LyricsLookupResponse, MediaItem, MediaServerInfo, ParsedM3uEntry,
    PlayHistoryEntry, Playlist, SetupSeedConfig,
};
use crate::online::{fetch_tmdb_poster, lookup_lyrics, parse_m3u_content};
use base64::Engine;
use chrono::Utc;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use uuid::Uuid;

pub struct AppState {
    pub db: Database,
    pub ffmpeg: Arc<RwLock<FfmpegToolkit>>,
    pub app_data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub server_base_url: Arc<RwLock<String>>,
    pub server_token: String,
    pub minimize_to_tray: Arc<AtomicBool>,
    pub watcher: Arc<LibraryWatcher>,
    pub startup_files: Mutex<Vec<String>>,
}

#[tauri::command]
pub fn get_server_info(state: State<'_, AppState>) -> MediaServerInfo {
    let ff = state.ffmpeg.read().unwrap().clone();
    MediaServerInfo {
        base_url: state.server_base_url.read().unwrap().clone(),
        token: state.server_token.clone(),
        ffmpeg_available: ff.available,
        ffmpeg_version: ff.version,
        hw_encoder: ff.hw_encoder,
    }
}

#[tauri::command]
pub fn update_ffmpeg_path(
    state: State<'_, AppState>,
    custom_path: String,
) -> Result<MediaServerInfo, String> {
    let detected = FfmpegToolkit::detect(Some(&custom_path));
    *state.ffmpeg.write().unwrap() = detected.clone();
    let _ = state.db.set_setting(
        "ffmpegPath",
        &serde_json::to_string(&custom_path).unwrap_or_else(|_| "\"\"".into()),
    );
    Ok(MediaServerInfo {
        base_url: state.server_base_url.read().unwrap().clone(),
        token: state.server_token.clone(),
        ffmpeg_available: detected.available,
        ffmpeg_version: detected.version,
        hw_encoder: detected.hw_encoder,
    })
}

#[tauri::command]
pub fn get_library(
    state: State<'_, AppState>,
    media_type: Option<String>,
) -> Result<Vec<MediaItem>, String> {
    state.db.get_all_media(media_type.as_deref())
}

#[tauri::command]
pub fn get_media_item(state: State<'_, AppState>, id: String) -> Result<Option<MediaItem>, String> {
    state.db.get_media_by_id(&id)
}

#[tauri::command]
pub async fn refresh_media_tracks(
    app: AppHandle,
    state: State<'_, AppState>,
    media_id: String,
) -> Result<MediaItem, String> {
    let existing = state
        .db
        .get_media_by_id(&media_id)?
        .ok_or_else(|| "Media not found".to_string())?;
    let Some(fp) = existing.file_path.clone() else {
        return Ok(existing);
    };
    let db = state.db.clone();
    let ffmpeg = state.ffmpeg.read().unwrap().clone();
    let cache_dir = state.cache_dir.clone();

    let updated = tauri::async_runtime::spawn_blocking(move || {
        let path = PathBuf::from(&fp);
        if let Some(fresh) = index_single_file(&path, &ffmpeg, &cache_dir) {
            db.upsert_media_item(&fresh)
        } else {
            Ok(existing)
        }
    })
    .await
    .map_err(|e| e.to_string())??;

    let _ = app.emit("library-updated", ());
    Ok(updated)
}

#[tauri::command]
pub fn search_library(
    state: State<'_, AppState>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<MediaItem>, String> {
    state.db.search_media(&query, limit.unwrap_or(30))
}

#[tauri::command]
pub fn list_folders(state: State<'_, AppState>) -> Result<Vec<LibraryFolder>, String> {
    state.db.list_folders()
}

#[tauri::command]
pub async fn add_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    kind: String,
) -> Result<LibraryFolder, String> {
    let folder = state.db.add_folder(&path, &kind)?;
    state.watcher.watch_path(PathBuf::from(&path));
    let db = state.db.clone();
    let ffmpeg = state.ffmpeg.read().unwrap().clone();
    let cache_dir = state.cache_dir.clone();
    let folder_path = PathBuf::from(&path);
    let kind_owned = kind.clone();
    let app_clone = app.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let _ = scan_folder_with_progress(&folder_path, &kind_owned, &db, &ffmpeg, &cache_dir, |ev| {
            let _ = app_clone.emit("scan-progress", ev);
        });
        let _ = app_clone.emit("library-updated", ());
    });

    Ok(folder)
}

#[tauri::command]
pub fn remove_folder(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.remove_folder(&id)
}

#[tauri::command]
pub async fn rescan_all_folders(app: AppHandle, state: State<'_, AppState>) -> Result<usize, String> {
    let folders = state.db.list_folders()?;
    let db = state.db.clone();
    let ffmpeg = state.ffmpeg.read().unwrap().clone();
    let cache_dir = state.cache_dir.clone();
    let app_clone = app.clone();

    let count = tauri::async_runtime::spawn_blocking(move || {
        let mut total = 0usize;
        for f in folders {
            let p = PathBuf::from(&f.path);
            if p.exists() {
                if let Ok(n) = scan_folder_with_progress(&p, &f.kind, &db, &ffmpeg, &cache_dir, |ev| {
                    let _ = app_clone.emit("scan-progress", ev);
                }) {
                    total += n;
                }
            }
        }
        let _ = app_clone.emit("library-updated", ());
        total
    })
    .await
    .map_err(|e| e.to_string())?;

    Ok(count)
}

#[tauri::command]
pub async fn import_local_files(
    app: AppHandle,
    state: State<'_, AppState>,
    paths: Vec<String>,
) -> Result<Vec<MediaItem>, String> {
    let db = state.db.clone();
    let ffmpeg = state.ffmpeg.read().unwrap().clone();
    let cache_dir = state.cache_dir.clone();

    let imported = tauri::async_runtime::spawn_blocking(move || {
        let mut out = Vec::new();
        for p_str in paths {
            let path = PathBuf::from(&p_str);
            if path.is_dir() {
                let _ = db.add_folder(&p_str, "mixed");
                let _ = scan_folder_with_progress(&path, "mixed", &db, &ffmpeg, &cache_dir, |_| {});
            } else if path.is_file() {
                if let Some(item) = index_single_file(&path, &ffmpeg, &cache_dir) {
                    if let Ok(saved) = db.upsert_media_item(&item) {
                        out.push(saved);
                    }
                }
            }
        }
        out
    })
    .await
    .map_err(|e| e.to_string())?;

    let _ = app.emit("library-updated", ());
    Ok(imported)
}

#[tauri::command]
pub fn add_stream(
    app: AppHandle,
    state: State<'_, AppState>,
    title: String,
    url: String,
    genre: Option<String>,
) -> Result<MediaItem, String> {
    let trimmed_url = url.trim();
    if !(trimmed_url.starts_with("http://") || trimmed_url.starts_with("https://")) {
        return Err("URL phải bắt đầu bằng http:// hoặc https://".into());
    }
    let item = MediaItem {
        id: Uuid::new_v4().to_string(),
        file_path: None,
        stream_url: Some(trimmed_url.to_string()),
        media_type: "stream".into(),
        title: if title.trim().is_empty() {
            "Live Stream".into()
        } else {
            title.trim().to_string()
        },
        artist: Some("Online Stream".into()),
        album: genre.clone(),
        album_artist: None,
        genre: genre.or_else(|| Some("Live Stream".into())),
        year: None,
        track_number: None,
        disc_number: None,
        series_name: None,
        season_number: None,
        episode_number: None,
        duration_ms: 0,
        file_size: 0,
        bitrate: None,
        sample_rate: None,
        channels: None,
        video_width: None,
        video_height: None,
        video_codec: None,
        audio_codec: None,
        container: Some(if trimmed_url.contains(".m3u8") {
            "hls".into()
        } else {
            "stream".into()
        }),
        audio_tracks: vec![],
        subtitle_tracks: vec![],
        artwork_path: None,
        dominant_color: Some("#2dd4bf".into()),
        accent_color: Some("#38bdf8".into()),
        lyrics_path: None,
        resume_position_ms: 0,
        completed: false,
        play_count: 0,
        is_favorite: false,
        last_played_at: None,
        added_at: Utc::now().timestamp_millis(),
        file_mtime: None,
        needs_transcode: false,
    };
    let saved = state.db.upsert_media_item(&item)?;
    let _ = app.emit("library-updated", ());
    Ok(saved)
}

#[tauri::command]
pub fn delete_media_item(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.delete_media_item(&id)?;
    let _ = app.emit("library-updated", ());
    Ok(())
}

#[tauri::command]
pub fn parse_m3u_file(path: String) -> Result<Vec<ParsedM3uEntry>, String> {
    let content = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    Ok(parse_m3u_content(&content))
}

#[tauri::command]
pub fn parse_m3u_text(content: String) -> Vec<ParsedM3uEntry> {
    parse_m3u_content(&content)
}

#[tauri::command]
pub fn toggle_favorite(state: State<'_, AppState>, media_id: String) -> Result<bool, String> {
    state.db.toggle_favorite(&media_id)
}

#[tauri::command]
pub fn update_resume_progress(
    state: State<'_, AppState>,
    media_id: String,
    position_ms: i64,
    completed: bool,
) -> Result<(), String> {
    state
        .db
        .update_resume_progress(&media_id, position_ms, completed)
}

#[tauri::command]
pub fn record_play(
    state: State<'_, AppState>,
    media_id: String,
    duration_listened_ms: i64,
) -> Result<(), String> {
    state.db.record_play(&media_id, duration_listened_ms)
}

#[tauri::command]
pub fn list_playlists(state: State<'_, AppState>) -> Result<Vec<Playlist>, String> {
    state.db.list_playlists()
}

#[tauri::command]
pub fn create_playlist(
    state: State<'_, AppState>,
    name: String,
    description: Option<String>,
) -> Result<Playlist, String> {
    state.db.create_playlist(&name, description.as_deref())
}

#[tauri::command]
pub fn delete_playlist(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.delete_playlist(&id)
}

#[tauri::command]
pub fn add_to_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    media_id: String,
) -> Result<(), String> {
    state.db.add_item_to_playlist(&playlist_id, &media_id)
}

#[tauri::command]
pub fn remove_from_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    media_id: String,
) -> Result<(), String> {
    state.db.remove_item_from_playlist(&playlist_id, &media_id)
}

#[tauri::command]
pub fn get_play_history(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<PlayHistoryEntry>, String> {
    state.db.get_play_history(limit.unwrap_or(80))
}

#[tauri::command]
pub fn get_insights(state: State<'_, AppState>) -> Result<InsightsData, String> {
    state.db.get_insights()
}

#[tauri::command]
pub fn get_all_settings(state: State<'_, AppState>) -> Result<HashMap<String, String>, String> {
    state.db.get_all_settings()
}

#[tauri::command]
pub fn save_setting(
    state: State<'_, AppState>,
    key: String,
    value_json: String,
) -> Result<(), String> {
    state.db.set_setting(&key, &value_json)
}

#[tauri::command]
pub fn read_text_file(path: String) -> Result<String, String> {
    std::fs::read_to_string(&path).map_err(|e| format!("Không thể đọc tệp: {e}"))
}

#[tauri::command]
pub async fn lookup_media_lyrics(
    state: State<'_, AppState>,
    media_id: String,
) -> Result<LyricsLookupResponse, String> {
    let item = state
        .db
        .get_media_by_id(&media_id)?
        .ok_or_else(|| "Media not found".to_string())?;
    Ok(lookup_lyrics(
        item.file_path.as_deref(),
        item.lyrics_path.as_deref(),
        &item.title,
        item.artist.as_deref(),
        item.album.as_deref(),
        item.duration_ms,
    )
    .await)
}

#[tauri::command]
pub async fn enrich_tmdb_poster(
    app: AppHandle,
    state: State<'_, AppState>,
    media_id: String,
    api_key: String,
) -> Result<MediaItem, String> {
    let item = state
        .db
        .get_media_by_id(&media_id)?
        .ok_or_else(|| "Media not found".to_string())?;
    let query_title = item.series_name.as_deref().unwrap_or(&item.title);
    let art_path =
        fetch_tmdb_poster(query_title, item.year, &api_key, &state.cache_dir, &media_id).await?;
    let (dom, acc) = extract_dominant_colors(Path::new(&art_path));
    state
        .db
        .update_media_artwork(&media_id, &art_path, dom.as_deref(), acc.as_deref())?;
    let updated = state
        .db
        .get_media_by_id(&media_id)?
        .ok_or_else(|| "Updated media missing".to_string())?;
    let _ = app.emit("library-updated", ());
    Ok(updated)
}

#[tauri::command]
pub fn save_video_screenshot(data_url: String, title: String) -> Result<String, String> {
    let b64 = data_url
        .split_once(',')
        .map(|(_, b)| b)
        .unwrap_or(&data_url);
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| format!("Decode PNG failed: {e}"))?;

    let base_dir = dirs::picture_dir()
        .or_else(dirs::desktop_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("MinPlayer Screenshots");
    std::fs::create_dir_all(&base_dir).map_err(|e| e.to_string())?;

    let safe_title: String = title
        .chars()
        .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' })
        .take(40)
        .collect();
    let ts = Utc::now().format("%Y%m%d_%H%M%S");
    let out_file = base_dir.join(format!("{}_{}.png", safe_title.trim(), ts));
    std::fs::write(&out_file, bytes).map_err(|e| e.to_string())?;
    Ok(out_file.to_string_lossy().to_string())
}

#[tauri::command]
pub fn set_window_vibrancy(app: AppHandle, enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        if let Some(win) = app.get_webview_window("main") {
            if enabled {
                let _ = window_vibrancy::apply_acrylic(&win, Some((8, 12, 22, 185)));
            } else {
                let _ = window_vibrancy::clear_acrylic(&win);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (app, enabled);
    Ok(())
}

#[tauri::command]
pub fn set_minimize_to_tray(state: State<'_, AppState>, enabled: bool) {
    state.minimize_to_tray.store(enabled, Ordering::Relaxed);
}

#[tauri::command]
pub fn prepare_for_update(app: AppHandle, state: State<'_, AppState>) {
    // Allow Windows NSIS installer to exit cleanly without tray interception or locked Mini-Player
    state.minimize_to_tray.store(false, Ordering::Relaxed);
    if let Some(mini) = app.get_webview_window("mini") {
        let _ = mini.close();
    }
}

#[tauri::command]
pub fn consume_setup_seed(state: State<'_, AppState>) -> Option<SetupSeedConfig> {
    let seed_path = state.app_data_dir.join("setup-seed.json");
    if !seed_path.exists() {
        return None;
    }
    let content = std::fs::read_to_string(&seed_path).ok()?;
    let _ = std::fs::remove_file(&seed_path);
    serde_json::from_str::<SetupSeedConfig>(&content).ok()
}

#[tauri::command]
pub fn take_startup_files(state: State<'_, AppState>) -> Vec<String> {
    if let Ok(mut guard) = state.startup_files.lock() {
        std::mem::take(&mut *guard)
    } else {
        Vec::new()
    }
}

#[tauri::command]
pub fn toggle_mini_player(app: AppHandle) -> Result<bool, String> {
    if let Some(mini) = app.get_webview_window("mini") {
        let _ = mini.close();
        return Ok(false);
    }

    let win = WebviewWindowBuilder::new(&app, "mini", WebviewUrl::App("mini.html".into()))
        .title("MinPlayer Mini")
        .inner_size(390.0, 152.0)
        .min_inner_size(340.0, 136.0)
        .resizable(true)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(false)
        .build()
        .map_err(|e| format!("Failed to open mini player: {e}"))?;

    #[cfg(target_os = "windows")]
    {
        let _ = window_vibrancy::apply_acrylic(&win, Some((8, 12, 24, 210)));
    }
    let _ = win.set_focus();
    Ok(true)
}
