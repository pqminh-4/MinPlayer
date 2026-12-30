use crate::db::Database;
use crate::media::ffmpeg::FfmpegToolkit;
use crate::media::path_utils::{is_path_in_folder, normalize_path};
use crate::media::scanner::{
    extract_dominant_colors, index_single_file_with_id, scan_folder_with_options,
    scan_folder_with_progress,
};
use crate::media::watcher::LibraryWatcher;
use crate::media::{
    cleanup_cached_media_files, clear_media_cache as clear_cache_files, compute_cache_stats,
    read_allowed_text_file, CacheStats,
};
use crate::models::{
    GlobalShortcutsConfig, InsightsData, LibraryFolder, LyricsLookupResponse, MediaItem,
    MediaServerInfo, ParsedM3uEntry, PlayHistoryEntry, Playlist, SetupSeedConfig,
};
use crate::online::{
    fetch_tmdb_poster, lookup_lyrics, parse_m3u_content, protect_secret, unprotect_secret,
};
use base64::Engine;
use chrono::Utc;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;
use uuid::Uuid;

// `.txt` is intentionally excluded from open WebView `read_text_file`; plain-text lyrics use
// `pick_and_read_lyrics_file` which enforces an explicit native OS file dialog selection.
const ALLOWED_TEXT_EXTS: &[&str] = &["srt", "vtt", "ass", "ssa", "lrc"];
const ALLOWED_LYRICS_DIALOG_EXTS: &[&str] = &["lrc", "txt"];
const ALLOWED_M3U_EXTS: &[&str] = &["m3u", "m3u8"];
const MAX_TEXT_FILE_BYTES: u64 = 10 * 1024 * 1024; // 10 MB

pub struct AppState {
    pub db: Database,
    pub ffmpeg: Arc<RwLock<FfmpegToolkit>>,
    pub app_data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub server_base_url: Arc<RwLock<String>>,
    pub server_token: String,
    pub minimize_to_tray: Arc<AtomicBool>,
    pub window_vibrancy: Arc<AtomicBool>,
    pub mica_supported: Arc<AtomicBool>,
    pub mica_dark_mode: Arc<AtomicU8>,
    pub mini_toggling: Arc<AtomicBool>,
    pub language: Arc<RwLock<String>>,
    pub global_shortcuts: Mutex<GlobalShortcutsConfig>,
    pub watcher: Arc<LibraryWatcher>,
    pub startup_files: Mutex<Vec<String>>,
}

pub fn encode_mica_dark(is_dark: Option<bool>) -> u8 {
    match is_dark {
        Some(false) => 1,
        Some(true) => 2,
        None => 0,
    }
}

pub fn decode_mica_dark(code: u8) -> Option<bool> {
    match code {
        1 => Some(false),
        2 => Some(true),
        _ => None,
    }
}

fn is_en_lang(lang: &Arc<RwLock<String>>) -> bool {
    lang.read()
        .map(|s| s.eq_ignore_ascii_case("en"))
        .unwrap_or(false)
}

struct AtomicFlagGuard<'a>(&'a AtomicBool);

impl<'a> AtomicFlagGuard<'a> {
    fn try_acquire(flag: &'a AtomicBool) -> Option<Self> {
        flag.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Self(flag))
    }
}

impl Drop for AtomicFlagGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchStreamInput {
    pub title: String,
    pub url: String,
    pub genre: Option<String>,
}

fn build_stream_media_item(title: &str, trimmed_url: &str, genre: Option<String>) -> MediaItem {
    MediaItem {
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
        video_pix_fmt: None,
        audio_codec: None,
        container: Some(if trimmed_url.to_lowercase().contains(".m3u8") {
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
    }
}

pub fn build_server_info(
    base_url: &Arc<RwLock<String>>,
    token: &str,
    ff: &FfmpegToolkit,
) -> MediaServerInfo {
    MediaServerInfo {
        base_url: base_url.read().unwrap_or_else(|e| e.into_inner()).clone(),
        token: token.to_string(),
        ffmpeg_available: ff.available,
        ffmpeg_version: ff.version.clone(),
        hw_encoder: ff.hw_encoder.clone(),
    }
}

#[tauri::command]
pub fn get_server_info(state: State<'_, AppState>) -> MediaServerInfo {
    let ff = state.ffmpeg.read().unwrap_or_else(|e| e.into_inner()).clone();
    build_server_info(&state.server_base_url, &state.server_token, &ff)
}

#[tauri::command]
pub async fn update_ffmpeg_path(
    app: AppHandle,
    state: State<'_, AppState>,
    custom_path: String,
) -> Result<MediaServerInfo, String> {
    let custom_owned = custom_path.clone();
    let detected = tauri::async_runtime::spawn_blocking(move || {
        FfmpegToolkit::detect(Some(&custom_owned))
    })
    .await
    .map_err(|e| e.to_string())?;

    *state.ffmpeg.write().unwrap_or_else(|e| e.into_inner()) = detected.clone();
    let _ = state.db.set_setting(
        "ffmpegPath",
        &serde_json::to_string(&custom_path).unwrap_or_else(|_| "\"\"".into()),
    );
    if let Ok(cache_json) = serde_json::to_string(&detected.to_cache_entry()) {
        let _ = state.db.set_setting("ffmpegCache", &cache_json);
    }

    let info = build_server_info(&state.server_base_url, &state.server_token, &detected);
    let _ = app.emit("server-info-updated", &info);
    Ok(info)
}

#[tauri::command]
pub async fn get_library(
    state: State<'_, AppState>,
    media_type: Option<String>,
) -> Result<Vec<MediaItem>, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || db.get_all_media(media_type.as_deref()))
        .await
        .map_err(|e| e.to_string())?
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
    let ffmpeg = state.ffmpeg.read().unwrap_or_else(|e| e.into_inner()).clone();
    let cache_dir = state.cache_dir.clone();
    let existing_id = existing.id.clone();

    let updated = tauri::async_runtime::spawn_blocking(move || {
        let path = PathBuf::from(&fp);
        if let Some(fresh) =
            index_single_file_with_id(&path, &ffmpeg, &cache_dir, Some(&existing_id))
        {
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
pub async fn search_library(
    state: State<'_, AppState>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<MediaItem>, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || db.search_media(&query, limit.unwrap_or(30)))
        .await
        .map_err(|e| e.to_string())?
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
    let norm = normalize_path(&path);
    let folder_path = PathBuf::from(&norm);
    if !folder_path.is_dir() {
        return Err(if is_en_lang(&state.language) {
            "Folder does not exist or is invalid".into()
        } else {
            "Thư mục không tồn tại hoặc không hợp lệ".into()
        });
    }
    let folder = state.db.add_folder(&norm, &kind)?;
    state.watcher.watch_path(folder_path.clone(), kind.clone());
    let db = state.db.clone();
    let ffmpeg = state.ffmpeg.read().unwrap_or_else(|e| e.into_inner()).clone();
    let cache_dir = state.cache_dir.clone();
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
pub async fn remove_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let db = state.db.clone();
    let watcher = state.watcher.clone();
    let cache_dir = state.cache_dir.clone();

    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let (removed_path, removed_items) = db.remove_folder(&id)?;
        if let Some(fp) = removed_path {
            watcher.unwatch_path(Path::new(&fp));
        }
        for (mid, art) in removed_items {
            cleanup_cached_media_files(&cache_dir, &mid, art.as_deref());
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())??;

    let _ = app.emit("library-updated", ());
    Ok(())
}

#[tauri::command]
pub async fn rescan_all_folders(
    app: AppHandle,
    state: State<'_, AppState>,
    force: Option<bool>,
) -> Result<usize, String> {
    let folders = state.db.list_folders()?;
    let db = state.db.clone();
    let ffmpeg = state.ffmpeg.read().unwrap_or_else(|e| e.into_inner()).clone();
    let cache_dir = state.cache_dir.clone();
    let app_clone = app.clone();
    let force_rescan = force.unwrap_or(true);

    let count = tauri::async_runtime::spawn_blocking(move || {
        let mut total = 0usize;
        for f in folders {
            let p = PathBuf::from(&f.path);
            if p.exists() {
                if let Ok(n) = scan_folder_with_options(
                    &p,
                    &f.kind,
                    &db,
                    &ffmpeg,
                    &cache_dir,
                    force_rescan,
                    |ev| {
                        let _ = app_clone.emit("scan-progress", ev);
                    },
                ) {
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
    let ffmpeg = state.ffmpeg.read().unwrap_or_else(|e| e.into_inner()).clone();
    let cache_dir = state.cache_dir.clone();
    let watcher = state.watcher.clone();

    let imported = tauri::async_runtime::spawn_blocking(move || {
        let mut out = Vec::new();
        for raw_p in paths {
            let p_str = normalize_path(&raw_p);
            let path = PathBuf::from(&p_str);
            if path.is_dir() {
                if db.add_folder(&p_str, "mixed").is_ok() {
                    watcher.watch_path(path.clone(), "mixed".into());
                }
                let _ = scan_folder_with_progress(&path, "mixed", &db, &ffmpeg, &cache_dir, |_| {});
                // Collect scanned items strictly inside this folder (respecting separator boundary)
                if let Ok(all) = db.get_all_media(None) {
                    for it in all {
                        if let Some(ref fp) = it.file_path {
                            if is_path_in_folder(fp, &p_str)
                                && !out.iter().any(|x: &MediaItem| x.id == it.id)
                            {
                                out.push(it);
                            }
                        }
                    }
                }
            } else if path.is_file() {
                let existing_id = db.get_media_id_by_path(&p_str).ok().flatten();
                if let Some(item) =
                    index_single_file_with_id(&path, &ffmpeg, &cache_dir, existing_id.as_deref())
                {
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
        return Err(if is_en_lang(&state.language) {
            "URL must start with http:// or https://".into()
        } else {
            "URL phải bắt đầu bằng http:// hoặc https://".into()
        });
    }
    let item = build_stream_media_item(&title, trimmed_url, genre);
    let saved = state.db.upsert_media_item(&item)?;
    let _ = app.emit("library-updated", ());
    Ok(saved)
}

#[tauri::command]
pub async fn batch_add_streams(
    app: AppHandle,
    state: State<'_, AppState>,
    entries: Vec<BatchStreamInput>,
) -> Result<usize, String> {
    let db = state.db.clone();
    let added = tauri::async_runtime::spawn_blocking(move || -> Result<usize, String> {
        let mut existing_urls: std::collections::HashSet<String> = db
            .get_all_media(Some("stream"))
            .unwrap_or_default()
            .into_iter()
            .filter_map(|m| m.stream_url)
            .collect();

        let mut to_insert = Vec::new();
        for entry in entries {
            let trimmed_url = entry.url.trim();
            if !(trimmed_url.starts_with("http://") || trimmed_url.starts_with("https://")) {
                continue;
            }
            if !existing_urls.insert(trimmed_url.to_string()) {
                continue;
            }
            to_insert.push(build_stream_media_item(&entry.title, trimmed_url, entry.genre));
        }
        db.batch_insert_streams(&to_insert)
    })
    .await
    .map_err(|e| e.to_string())??;

    if added > 0 {
        let _ = app.emit("library-updated", ());
    }
    Ok(added)
}

#[tauri::command]
pub fn delete_media_item(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let art = state.db.delete_media_item(&id)?;
    cleanup_cached_media_files(&state.cache_dir, &id, art.as_deref());
    let _ = app.emit("library-updated", ());
    Ok(())
}

#[tauri::command]
pub async fn parse_m3u_file(path: String) -> Result<Vec<ParsedM3uEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let content =
            read_allowed_text_file(Path::new(&path), ALLOWED_M3U_EXTS, MAX_TEXT_FILE_BYTES)?;
        Ok(parse_m3u_content(&content))
    })
    .await
    .map_err(|e| e.to_string())?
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
pub fn create_playlist_from_items(
    state: State<'_, AppState>,
    name: String,
    description: Option<String>,
    media_ids: Vec<String>,
) -> Result<Playlist, String> {
    state
        .db
        .create_playlist_from_items(&name, description.as_deref(), &media_ids)
}

#[tauri::command]
pub fn create_smart_playlist(
    state: State<'_, AppState>,
    name: String,
    description: Option<String>,
    smart_rule: serde_json::Value,
) -> Result<Playlist, String> {
    state
        .db
        .create_smart_playlist(&name, description.as_deref(), &smart_rule)
}

#[tauri::command]
pub fn update_smart_playlist(
    state: State<'_, AppState>,
    id: String,
    name: String,
    description: Option<String>,
    smart_rule: serde_json::Value,
) -> Result<Playlist, String> {
    state
        .db
        .update_smart_playlist(&id, &name, description.as_deref(), &smart_rule)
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
pub async fn get_insights(state: State<'_, AppState>) -> Result<InsightsData, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || db.get_insights())
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn get_all_settings(state: State<'_, AppState>) -> Result<HashMap<String, String>, String> {
    let mut map = state.db.get_all_settings()?;
    // Transparently decrypt DPAPI-protected TMDB key (and auto-migrate legacy plaintext key)
    if let Some(raw_json) = map.get("tmdbApiKey").cloned() {
        if let Ok(stored) = serde_json::from_str::<String>(&raw_json) {
            if !stored.is_empty() {
                if stored.starts_with("dpapi:") {
                    let plain = unprotect_secret(&stored);
                    if let Ok(plain_json) = serde_json::to_string(&plain) {
                        map.insert("tmdbApiKey".into(), plain_json);
                    }
                } else {
                    // Legacy plaintext key found -> encrypt at rest in SQLite immediately
                    let protected = protect_secret(&stored);
                    if let Ok(prot_json) = serde_json::to_string(&protected) {
                        let _ = state.db.set_setting("tmdbApiKey", &prot_json);
                    }
                }
            }
        }
    }
    Ok(map)
}

#[tauri::command]
pub fn save_setting(
    state: State<'_, AppState>,
    key: String,
    value_json: String,
) -> Result<(), String> {
    if key == "language" {
        if let Ok(lang) = serde_json::from_str::<String>(&value_json) {
            *state.language.write().unwrap_or_else(|e| e.into_inner()) = lang;
        }
    }
    if key == "tmdbApiKey" {
        if let Ok(plain) = serde_json::from_str::<String>(&value_json) {
            let protected = protect_secret(&plain);
            let enc_json = serde_json::to_string(&protected).unwrap_or(value_json);
            return state.db.set_setting(&key, &enc_json);
        }
    }
    state.db.set_setting(&key, &value_json)
}

#[tauri::command]
pub async fn read_text_file(path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        read_allowed_text_file(Path::new(&path), ALLOWED_TEXT_EXTS, MAX_TEXT_FILE_BYTES)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Opens a native OS file picker for lyrics (`.lrc` / `.txt`) and reads the user-selected file
/// directly in Rust, avoiding arbitrary `.txt` filesystem access from WebView.
#[tauri::command]
pub async fn pick_and_read_lyrics_file(app: AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = app
            .dialog()
            .file()
            .add_filter("Lyrics", ALLOWED_LYRICS_DIALOG_EXTS)
            .blocking_pick_file();
        let Some(fp) = picked else {
            return Ok(None);
        };
        let path = fp
            .into_path()
            .map_err(|e| format!("Invalid selected lyrics path: {e}"))?;
        let text = read_allowed_text_file(&path, ALLOWED_LYRICS_DIALOG_EXTS, MAX_TEXT_FILE_BYTES)?;
        Ok(Some(text))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn lookup_media_lyrics(
    state: State<'_, AppState>,
    media_id: String,
    allow_online: Option<bool>,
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
        allow_online.unwrap_or(true),
    )
    .await)
}

#[tauri::command]
pub async fn enrich_tmdb_poster(
    app: AppHandle,
    state: State<'_, AppState>,
    media_id: String,
    api_key: String,
    language: Option<String>,
) -> Result<MediaItem, String> {
    let item = state
        .db
        .get_media_by_id(&media_id)?
        .ok_or_else(|| "Media not found".to_string())?;
    let query_title = item.series_name.as_deref().unwrap_or(&item.title);
    let plain_key = unprotect_secret(&api_key);
    let art_path = fetch_tmdb_poster(
        query_title,
        item.year,
        &plain_key,
        &state.cache_dir,
        &media_id,
        language.as_deref(),
    )
    .await?;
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
pub async fn save_video_screenshot(data_url: String, title: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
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
            .map(|c| {
                if c.is_alphanumeric() || c == ' ' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .take(40)
            .collect();
        let trimmed_title = safe_title.trim();
        let prefix = if trimmed_title.is_empty() {
            "MinPlayer"
        } else {
            trimmed_title
        };
        let ts = Utc::now().format("%Y%m%d_%H%M%S_%3f");
        let out_file = base_dir.join(format!("{prefix}_{ts}.png"));
        std::fs::write(&out_file, bytes).map_err(|e| e.to_string())?;
        Ok(out_file.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_cache_stats(state: State<'_, AppState>) -> Result<CacheStats, String> {
    let cache_dir = state.cache_dir.clone();
    tauri::async_runtime::spawn_blocking(move || compute_cache_stats(&cache_dir))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn clear_media_cache(state: State<'_, AppState>) -> Result<u64, String> {
    let db = state.db.clone();
    let cache_dir = state.cache_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let refs = db.list_referenced_artwork_keys().unwrap_or_default();
        clear_cache_files(&cache_dir, &refs)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_window_vibrancy(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
    is_dark: Option<bool>,
) -> Result<bool, String> {
    state.window_vibrancy.store(enabled, Ordering::Relaxed);
    if is_dark.is_some() {
        state
            .mica_dark_mode
            .store(encode_mica_dark(is_dark), Ordering::Relaxed);
    }
    let dark_opt = decode_mica_dark(state.mica_dark_mode.load(Ordering::Relaxed));
    let mut applied = false;
    #[cfg(target_os = "windows")]
    {
        for label in ["main", "mini"] {
            if let Some(win) = app.get_webview_window(label) {
                if enabled {
                    if window_vibrancy::apply_mica(&win, dark_opt).is_ok() && label == "main" {
                        applied = true;
                    }
                } else {
                    let _ = window_vibrancy::clear_mica(&win);
                    let _ = window_vibrancy::clear_acrylic(&win);
                }
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (app, enabled, dark_opt);
    state.mica_supported.store(applied, Ordering::Relaxed);
    Ok(applied)
}

#[tauri::command]
pub fn set_window_theme_mode(
    app: AppHandle,
    state: State<'_, AppState>,
    is_dark: Option<bool>,
) -> Result<bool, String> {
    state
        .mica_dark_mode
        .store(encode_mica_dark(is_dark), Ordering::Relaxed);
    let mut applied = false;
    #[cfg(target_os = "windows")]
    if state.window_vibrancy.load(Ordering::Relaxed) {
        for label in ["main", "mini"] {
            if let Some(win) = app.get_webview_window(label) {
                if window_vibrancy::apply_mica(&win, is_dark).is_ok() && label == "main" {
                    applied = true;
                }
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (app, is_dark);
    state.mica_supported.store(applied, Ordering::Relaxed);
    Ok(applied)
}

#[tauri::command]
pub fn reveal_main_window(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.set_focus();
    }
}

#[tauri::command]
pub fn set_minimize_to_tray(state: State<'_, AppState>, enabled: bool) {
    state.minimize_to_tray.store(enabled, Ordering::Relaxed);
}

#[tauri::command]
pub fn prepare_for_update(app: AppHandle, state: State<'_, AppState>) {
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

/// IMPORTANT: Must be `async` so WebviewWindowBuilder::build() runs off the Windows main UI thread
/// (calling `.build()` synchronously from a Tauri command deadlocks WebView2 on Windows!).
#[tauri::command]
pub async fn toggle_mini_player(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    let Some(_guard) = AtomicFlagGuard::try_acquire(&state.mini_toggling) else {
        return Ok(app.get_webview_window("mini").is_some());
    };

    if let Some(mini) = app.get_webview_window("mini") {
        if mini.close().is_err() {
            let _ = mini.destroy();
        }
        let _ = app.emit("mini-visibility", false);
        return Ok(false);
    }

    let vibrancy_enabled = state.window_vibrancy.load(Ordering::Relaxed);
    let dark_opt = decode_mica_dark(state.mica_dark_mode.load(Ordering::Relaxed));

    let win = WebviewWindowBuilder::new(&app, "mini", WebviewUrl::App("mini.html".into()))
        .title("MinPlayer Mini")
        .inner_size(396.0, 156.0)
        .min_inner_size(340.0, 136.0)
        .resizable(true)
        .decorations(false)
        .transparent(true)
        .shadow(true)
        .always_on_top(true)
        .skip_taskbar(false)
        .visible(false)
        .build()
        .map_err(|e| format!("Failed to open mini player: {e}"))?;

    #[cfg(target_os = "windows")]
    if vibrancy_enabled {
        let win_for_mica = win.clone();
        let _ = app.run_on_main_thread(move || {
            let _ = window_vibrancy::apply_mica(&win_for_mica, dark_opt);
        });
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (vibrancy_enabled, dark_opt);

    let app_for_close = app.clone();
    win.on_window_event(move |ev| {
        if matches!(
            ev,
            tauri::WindowEvent::CloseRequested { .. } | tauri::WindowEvent::Destroyed
        ) {
            let _ = app_for_close.emit("mini-visibility", false);
        }
    });

    // Fallback show in case the webview takes longer to receive `mini-sync` and invoke `show()`
    let win_for_show = win.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(450)).await;
        if let Ok(false) = win_for_show.is_visible() {
            let _ = win_for_show.show();
            let _ = win_for_show.set_focus();
        }
    });

    let _ = app.emit("mini-visibility", true);
    Ok(true)
}

#[tauri::command]
pub fn update_tray_language(
    app: AppHandle,
    state: State<'_, AppState>,
    language: String,
) -> Result<(), String> {
    *state.language.write().unwrap_or_else(|e| e.into_inner()) = language.clone();
    crate::rebuild_tray_menu(&app, &language)
}

#[tauri::command]
pub fn get_global_shortcuts(state: State<'_, AppState>) -> GlobalShortcutsConfig {
    state
        .global_shortcuts
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

#[tauri::command]
pub fn update_global_shortcuts(
    app: AppHandle,
    state: State<'_, AppState>,
    config: GlobalShortcutsConfig,
) -> Result<GlobalShortcutsConfig, String> {
    let cleaned = GlobalShortcutsConfig {
        play_pause: config.play_pause.trim().to_string(),
        next: config.next.trim().to_string(),
        prev: config.prev.trim().to_string(),
        toggle_mini: config.toggle_mini.trim().to_string(),
    };
    let previous = state
        .global_shortcuts
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();

    let is_en = is_en_lang(&state.language);
    if let Err(err) = crate::apply_global_shortcuts_strict(&app, &cleaned, is_en) {
        crate::register_global_shortcuts_best_effort(&app, &previous);
        return Err(err);
    }

    if let Ok(mut guard) = state.global_shortcuts.lock() {
        *guard = cleaned.clone();
    }
    if let Ok(json) = serde_json::to_string(&cleaned) {
        let _ = state.db.set_setting("globalShortcuts", &json);
    }
    Ok(cleaned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::{decode_text_bytes, read_allowed_text_file};

    #[test]
    fn test_read_allowed_text_file_blocks_disallowed_extensions_including_txt() {
        let tmp = std::env::temp_dir().join(format!("minplayer_sec_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let secret = tmp.join("secret.key");
        let plain_txt = tmp.join("notes.txt");
        let sub = tmp.join("movie.srt");
        std::fs::write(&secret, "PRIVATE_KEY").unwrap();
        std::fs::write(&plain_txt, "Sensitive notes").unwrap();
        std::fs::write(&sub, "1\n00:00:01,000 --> 00:00:02,000\nXin chào\n").unwrap();

        assert!(read_allowed_text_file(&secret, ALLOWED_TEXT_EXTS, MAX_TEXT_FILE_BYTES).is_err());
        assert!(read_allowed_text_file(&plain_txt, ALLOWED_TEXT_EXTS, MAX_TEXT_FILE_BYTES).is_err());
        assert!(read_allowed_text_file(&plain_txt, ALLOWED_LYRICS_DIALOG_EXTS, MAX_TEXT_FILE_BYTES).is_ok());
        let ok = read_allowed_text_file(&sub, ALLOWED_TEXT_EXTS, MAX_TEXT_FILE_BYTES).unwrap();
        assert!(ok.contains("Xin chào"));

        // UTF-16 LE BOM decoding test
        let mut utf16 = vec![0xFFu8, 0xFEu8];
        for unit in "Phụ đề tiếng Việt".encode_utf16() {
            utf16.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(decode_text_bytes(&utf16), "Phụ đề tiếng Việt");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_atomic_flag_guard_prevents_reentrancy_and_releases_on_drop() {
        let flag = AtomicBool::new(false);
        {
            let first = AtomicFlagGuard::try_acquire(&flag);
            assert!(first.is_some());
            assert!(flag.load(Ordering::Acquire));
            // Re-entrant acquisition must be rejected while active
            assert!(AtomicFlagGuard::try_acquire(&flag).is_none());
        }
        // Dropping guard automatically releases the lock
        assert!(!flag.load(Ordering::Acquire));
        assert!(AtomicFlagGuard::try_acquire(&flag).is_some());
    }
}
