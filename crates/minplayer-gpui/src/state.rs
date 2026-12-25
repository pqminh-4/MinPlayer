//! Shared reactive GPUI `PlayerStore` entity driving BOTH the Main Window and the Floating Mini-Player.
//!
//! Powered by MinPlayer v4 Phase 3 In-Process Native Engines:
//! - Pure Rust WASAPI Render (`AudioEngine`) + 0ms Realtime 10-Band Biquad EQ + Direct FFT Tap
//! - In-App Cinema Pro GPUI Video Canvas (`VideoEngine`) synced to Audio Master Clock + Real Storyboard
//! - Windows 11 SMTC (`SmtcController`), Smart Playlists, TMDB Posters & `notify` v9 Folder Watcher

use crate::engine::audio_engine::{AudioEngine, AudioEngineEvent};
use crate::engine::folder_watcher::FolderWatcher;
use crate::engine::smtc::{SmtcCommand, SmtcController, SmtcMetadata};
use crate::engine::video_engine::{CinemaQuality, VideoEngine, slice_storyboard_thumbnails};
use crate::subtitle::{SubtitleCue, active_subtitle, parse_subtitles};
use crate::visualizer::{
    AudioTap, DspAnalyzer, VISUALIZER_SETTINGS_KEY, VinylArtBuffer, VisualizerConfig,
    VisualizerPalette, VisualizerPickerTab, VisualizerStyle, VjSurface,
};
use minplayer_core::db::Database;
use minplayer_core::lrc::{LrcLine, active_lrc_index, parse_lrc_lines};
use minplayer_core::media::ffmpeg::FfmpegToolkit;
use minplayer_core::media::scanner::{
    classify_extension, extract_dominant_colors, index_single_file_with_id,
    scan_folder_with_progress,
};
use minplayer_core::media::{
    cleanup_cached_media_files, decode_text_bytes, read_allowed_text_file,
};
use minplayer_core::models::{InsightsData, LibraryFolder, MediaItem, Playlist};
use minplayer_core::online::{fetch_tmdb_poster, lookup_lyrics, parse_m3u_content};
use minplayer_core::paths::AppPaths;
use minplayer_core::smart_playlist::{SmartPlaylistRule, evaluate_smart_playlist};
use minplayer_core::updater::{UpdateCheckResult, check_for_updates, download_and_install_update};
use minstudio_gpui::{
    AetherTheme, AppId, BackdropPreference, BackdropStatus, MoodId, ThemeMode,
    gpui_kit::{Context, RenderImage, Window},
    rgba_to_render_image,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;
use tokio::runtime::Runtime;

pub const APP_PREFS_SETTINGS_KEY: &str = "app_preferences_v4";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// All 7 workspace tabs of MinPlayer v4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerTab {
    Home,
    Cinema,
    Music,
    Playlists,
    Streams,
    Insights,
    Settings,
}

impl PlayerTab {
    pub const ALL: [Self; 7] = [
        Self::Home,
        Self::Cinema,
        Self::Music,
        Self::Playlists,
        Self::Streams,
        Self::Insights,
        Self::Settings,
    ];

    pub const fn label(self, vi: bool) -> &'static str {
        match (self, vi) {
            (Self::Home, true) => "Thư viện & Trang chủ",
            (Self::Home, false) => "Home & Library",
            (Self::Cinema, true) => "Cinema Pro (Phim)",
            (Self::Cinema, false) => "Cinema Pro",
            (Self::Music, true) => "Âm nhạc & Sân khấu",
            (Self::Music, false) => "Music & Stage",
            (Self::Playlists, true) => "Danh sách phát",
            (Self::Playlists, false) => "Playlists",
            (Self::Streams, true) => "Phát trực tuyến M3U",
            (Self::Streams, false) => "Online Streams",
            (Self::Insights, true) => "Thống kê nghe",
            (Self::Insights, false) => "Insights",
            (Self::Settings, true) => "Cài đặt & Cập nhật",
            (Self::Settings, false) => "Settings & Updates",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryFilter {
    All,
    Audio,
    Video,
    Favorites,
}

impl LibraryFilter {
    pub const ALL: [Self; 4] = [Self::All, Self::Audio, Self::Video, Self::Favorites];

    pub const fn label(self, vi: bool) -> &'static str {
        match (self, vi) {
            (Self::All, true) => "Tất cả",
            (Self::All, false) => "All",
            (Self::Audio, true) => "Âm nhạc",
            (Self::Audio, false) => "Music",
            (Self::Video, true) => "Video",
            (Self::Video, false) => "Videos",
            (Self::Favorites, true) => "Yêu thích ★",
            (Self::Favorites, false) => "Favorites ★",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanionTab {
    Equalizer,
    Queue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RepeatMode {
    Off,
    All,
    One,
}

impl RepeatMode {
    pub const fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }

    pub const fn label(self, vi: bool) -> &'static str {
        match (self, vi) {
            (Self::Off, true) => "Lặp: Tắt",
            (Self::Off, false) => "Repeat: Off",
            (Self::All, true) => "Lặp: Tất cả",
            (Self::All, false) => "Repeat: All",
            (Self::One, true) => "Lặp: 1",
            (Self::One, false) => "Repeat: 1",
        }
    }
}

/// 10-Band Audiophile Graphic Equalizer (`32Hz..16kHz`) with 6 curated presets.
pub const EQ_FREQUENCIES: [&str; 10] = [
    "32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
];
pub const EQ_HZ_NUM: [u32; 10] = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EqPreset {
    Flat,
    BorealisHiFi,
    DeepBass,
    VocalAir,
    Cinema,
    Acoustic,
    Custom,
}

impl EqPreset {
    pub const ALL: [Self; 6] = [
        Self::BorealisHiFi,
        Self::Flat,
        Self::DeepBass,
        Self::VocalAir,
        Self::Cinema,
        Self::Acoustic,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Flat => "Flat",
            Self::BorealisHiFi => "Borealis Hi-Fi",
            Self::DeepBass => "Sub Bass",
            Self::VocalAir => "Vocal Air",
            Self::Cinema => "Cinema",
            Self::Acoustic => "Acoustic",
            Self::Custom => "Custom",
        }
    }

    pub const fn gains_db(self) -> [f32; 10] {
        match self {
            Self::Flat | Self::Custom => [0.0; 10],
            Self::BorealisHiFi => [3.2, 2.4, 0.8, -0.4, 0.0, 1.2, 2.4, 3.0, 3.8, 2.8],
            Self::DeepBass => [6.5, 5.2, 3.4, 1.2, -0.5, -0.8, 0.0, 0.8, 1.2, 0.5],
            Self::VocalAir => [-2.0, -1.0, 0.5, 2.2, 3.6, 4.0, 3.2, 2.0, 1.4, 1.0],
            Self::Cinema => [4.8, 3.5, 1.5, 0.0, 1.8, 2.4, 1.6, 2.2, 3.0, 2.0],
            Self::Acoustic => [2.2, 1.6, 1.0, 0.4, 1.4, 1.8, 2.4, 2.6, 2.0, 1.4],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SubtitleColorPreset {
    #[default]
    PearlWhite,
    CinemaGold,
    AuroraMint,
}

impl SubtitleColorPreset {
    pub const fn next(self) -> Self {
        match self {
            Self::PearlWhite => Self::CinemaGold,
            Self::CinemaGold => Self::AuroraMint,
            Self::AuroraMint => Self::PearlWhite,
        }
    }

    pub const fn hex(self) -> u32 {
        match self {
            Self::PearlWhite => 0xF8FAFC,
            Self::CinemaGold => 0xFDE047,
            Self::AuroraMint => 0x6EE7B7,
        }
    }

    pub const fn label(self, vi: bool) -> &'static str {
        match (self, vi) {
            (Self::PearlWhite, true) => "Trắng",
            (Self::PearlWhite, false) => "White",
            (Self::CinemaGold, true) => "Vàng phim",
            (Self::CinemaGold, false) => "Gold",
            (Self::AuroraMint, true) => "Ngọc lục",
            (Self::AuroraMint, false) => "Mint",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SubtitlePosition {
    #[default]
    Bottom,
    LowerMid,
    Top,
}

impl SubtitlePosition {
    pub const fn next(self) -> Self {
        match self {
            Self::Bottom => Self::LowerMid,
            Self::LowerMid => Self::Top,
            Self::Top => Self::Bottom,
        }
    }

    pub const fn label(self, vi: bool) -> &'static str {
        match (self, vi) {
            (Self::Bottom, true) => "Dưới",
            (Self::Bottom, false) => "Bottom",
            (Self::LowerMid, true) => "Giữa thấp",
            (Self::LowerMid, false) => "Lower Mid",
            (Self::Top, true) => "Trên",
            (Self::Top, false) => "Top",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubtitleStyleConfig {
    pub font_size_px: f32,
    pub bg_opacity: f32,
    pub color: SubtitleColorPreset,
    pub position: SubtitlePosition,
}

impl Default for SubtitleStyleConfig {
    fn default() -> Self {
        Self {
            font_size_px: 16.0,
            bg_opacity: 0.78,
            color: SubtitleColorPreset::PearlWhite,
            position: SubtitlePosition::Bottom,
        }
    }
}

impl SubtitleStyleConfig {
    pub fn clamped(mut self) -> Self {
        self.font_size_px = self.font_size_px.clamp(12.0, 28.0);
        self.bg_opacity = self.bg_opacity.clamp(0.0, 0.96);
        self
    }

    pub fn cycle_font_size(&mut self) {
        self.font_size_px = match self.font_size_px as i32 {
            ..=13 => 16.0,
            14..=17 => 20.0,
            18..=21 => 24.0,
            _ => 13.0,
        };
    }

    pub fn cycle_bg_opacity(&mut self) {
        self.bg_opacity = if self.bg_opacity < 0.2 {
            0.52
        } else if self.bg_opacity < 0.65 {
            0.78
        } else if self.bg_opacity < 0.88 {
            0.92
        } else {
            0.0
        };
    }
}

/// Persisted application preferences saved cleanly into SQLite `app_settings`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppPreferences {
    pub theme_mode: String,
    pub backdrop_pref: String,
    pub mood: Option<String>,
    pub is_vi: bool,
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub playback_speed: f32,
    pub eq_enabled: bool,
    pub eq_preset: EqPreset,
    pub eq_gains_db: [f32; 10],
    pub eq_preamp_db: f32,
    pub custom_ffmpeg_path: Option<String>,
    pub cinema_quality: CinemaQuality,
    pub subtitle_style: SubtitleStyleConfig,
    pub tmdb_api_key: Option<String>,
    pub auto_watch_folders: bool,
}

impl Default for AppPreferences {
    fn default() -> Self {
        Self {
            theme_mode: "vision-glass".into(),
            backdrop_pref: "acrylic".into(),
            mood: None,
            is_vi: true,
            volume: 0.82,
            muted: false,
            shuffle: false,
            repeat: RepeatMode::Off,
            playback_speed: 1.0,
            eq_enabled: true,
            eq_preset: EqPreset::BorealisHiFi,
            eq_gains_db: EqPreset::BorealisHiFi.gains_db(),
            eq_preamp_db: 1.8,
            custom_ffmpeg_path: None,
            cinema_quality: CinemaQuality::Hd720,
            subtitle_style: SubtitleStyleConfig::default(),
            tmdb_api_key: None,
            auto_watch_folders: true,
        }
    }
}

impl AppPreferences {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".into())
    }

    pub fn from_json(raw: &str) -> Self {
        serde_json::from_str::<Self>(raw)
            .map(|mut p| {
                p.volume = p.volume.clamp(0.0, 1.0);
                p.playback_speed = p.playback_speed.clamp(0.5, 2.0);
                p.eq_preamp_db = p.eq_preamp_db.clamp(-12.0, 12.0);
                for g in &mut p.eq_gains_db {
                    *g = g.clamp(-12.0, 12.0);
                }
                p.subtitle_style = p.subtitle_style.clamped();
                p
            })
            .unwrap_or_default()
    }
}

pub fn theme_mode_to_key(m: ThemeMode) -> &'static str {
    match m {
        ThemeMode::VisionGlass => "vision-glass",
        ThemeMode::VisionGlassLight => "vision-light",
        ThemeMode::ObsidianAurora => "obsidian",
        ThemeMode::LuminousPearl => "luminous-pearl",
        ThemeMode::OpticalLite => "optical-lite",
    }
}

pub fn parse_theme_mode(raw: &str) -> ThemeMode {
    match raw.trim().to_ascii_lowercase().as_str() {
        "vision-light" | "vision-glass-light" | "crystal" | "crystal-glass" => {
            ThemeMode::VisionGlassLight
        }
        "obsidian" | "obsidian-aurora" | "obsidian-dark" | "dark" => ThemeMode::ObsidianAurora,
        "luminous-pearl" | "aether-light" | "light" | "pearl" => ThemeMode::LuminousPearl,
        "optical-lite" | "lite" => ThemeMode::OpticalLite,
        _ => ThemeMode::VisionGlass,
    }
}

pub fn backdrop_pref_to_key(p: BackdropPreference) -> &'static str {
    match p {
        BackdropPreference::Win11Acrylic => "acrylic",
        BackdropPreference::Win11Mica => "mica",
        BackdropPreference::ClearGlass => "clear",
    }
}

pub fn parse_backdrop_pref(raw: &str) -> BackdropPreference {
    match raw.trim().to_ascii_lowercase().as_str() {
        "mica" | "win11-mica" => BackdropPreference::Win11Mica,
        "clear" | "clear-glass" => BackdropPreference::ClearGlass,
        _ => BackdropPreference::Win11Acrylic,
    }
}

pub fn backdrop_label(pref: BackdropPreference, vi: bool) -> &'static str {
    if vi {
        pref.label_vi()
    } else {
        match pref {
            BackdropPreference::Win11Acrylic => "Win11 Acrylic (Frosted)",
            BackdropPreference::Win11Mica => "Win11 Mica (Soft Depth)",
            BackdropPreference::ClearGlass => "Clear Glass (0-Blur)",
        }
    }
}

pub fn parse_mood(raw: &str) -> Option<MoodId> {
    MoodId::ALL
        .into_iter()
        .find(|m| m.name().eq_ignore_ascii_case(raw.trim()))
}

/// Pure queue-navigation rule respecting RepeatMode (Off/All/One) and Shuffle.
pub fn resolve_next_queue_index(
    list_len: usize,
    current_idx: Option<usize>,
    repeat: RepeatMode,
    shuffle: bool,
    manual_skip: bool,
    seed: u64,
) -> Option<usize> {
    if list_len == 0 {
        return None;
    }
    if !manual_skip && repeat == RepeatMode::One {
        return Some(current_idx.unwrap_or(0).min(list_len - 1));
    }
    if shuffle && list_len > 1 {
        let cur = current_idx.unwrap_or(0);
        let candidate = (seed as usize) % (list_len - 1);
        let picked = if candidate >= cur {
            candidate + 1
        } else {
            candidate
        };
        return Some(picked);
    }
    match current_idx {
        Some(idx) if idx + 1 < list_len => Some(idx + 1),
        Some(_) => {
            if repeat == RepeatMode::All || manual_skip {
                Some(0)
            } else {
                None
            }
        }
        None => Some(0),
    }
}

/// Categorized paths dropped onto the MinPlayer desktop window via Windows Drag & Drop.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct DroppedPathsSummary {
    pub folders: Vec<PathBuf>,
    pub media_files: Vec<PathBuf>,
    pub subtitle_files: Vec<PathBuf>,
    pub m3u_files: Vec<PathBuf>,
}

pub fn classify_dropped_paths(paths: &[PathBuf]) -> DroppedPathsSummary {
    let mut out = DroppedPathsSummary::default();
    for p in paths {
        if p.is_dir() {
            out.folders.push(p.clone());
            continue;
        }
        if !p.is_file() {
            continue;
        }
        let Some(ext) = p.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        let low = ext.to_ascii_lowercase();
        if classify_extension(&low).is_some() {
            out.media_files.push(p.clone());
        } else if matches!(low.as_str(), "srt" | "vtt" | "ass" | "ssa") {
            out.subtitle_files.push(p.clone());
        } else if matches!(low.as_str(), "m3u" | "m3u8") {
            out.m3u_files.push(p.clone());
        }
    }
    out
}

/// Filters CLI file paths passed via Windows Open With to supported media files on disk.
pub fn filter_cli_media_paths<I: IntoIterator<Item = String>>(args: I) -> Vec<PathBuf> {
    args.into_iter()
        .filter(|a| !a.starts_with('-'))
        .map(PathBuf::from)
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .and_then(classify_extension)
                    .is_some()
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SleepTimerMode {
    Off,
    Minutes(u32),
    EndOfTrack,
}

impl SleepTimerMode {
    pub fn label(self, vi: bool) -> String {
        match (self, vi) {
            (Self::Off, true) => "Tắt".into(),
            (Self::Off, false) => "Off".into(),
            (Self::Minutes(m), true) => format!("{m} phút"),
            (Self::Minutes(m), false) => format!("{m} min"),
            (Self::EndOfTrack, true) => "Hết bài này".into(),
            (Self::EndOfTrack, false) => "End of track".into(),
        }
    }
}

pub fn format_ms(ms: i64) -> String {
    let total_secs = (ms.max(0) / 1000) as u64;
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Core shared state entity for MinPlayer GPUI (Main + Mini-Player stay 100% live-synced).
pub struct PlayerStore {
    pub rt: Arc<Runtime>,
    pub paths: AppPaths,
    pub db: Option<Database>,
    pub ffmpeg: Arc<RwLock<FfmpegToolkit>>,
    pub custom_ffmpeg_path: Option<String>,
    pub cache_dir: PathBuf,

    // Phase 3 Native In-Process Engines
    pub audio_engine: AudioEngine,
    pub video_engine: VideoEngine,
    pub smtc: SmtcController,
    pub folder_watcher: FolderWatcher,
    stream_loaded: bool,
    silent_video_clock: bool,
    pending_seek_at: Option<Instant>,
    retired_ui_images: Vec<Arc<RenderImage>>,
    last_tick_at: Instant,
    session_listened_ms: i64,
    shuffle_history: Vec<String>,
    shuffle_counter: u64,
    pub pending_seed_folder: Option<PathBuf>,

    // Theme & i18n
    pub theme_mode: ThemeMode,
    pub backdrop_pref: BackdropPreference,
    pub backdrop_status: BackdropStatus,
    pub mood: Option<MoodId>,
    pub is_vi: bool,

    // Navigation, Library Filter & overlays
    pub active_tab: PlayerTab,
    pub library_filter: LibraryFilter,
    pub selected_playlist_id: Option<String>,
    pub smart_builder_open: bool,
    pub smart_draft: SmartPlaylistRule,
    pub companion_open: bool,
    pub companion_tab: CompanionTab,
    pub full_stage_mode: bool,
    pub cinema_fullscreen: bool,
    pub sleep_modal_open: bool,
    pub command_palette_open: bool,
    pub mini_player_open: bool,
    pub mini_topmost: bool,

    // Library, Playlists, Streams, Insights, TMDB & Auto-Watch
    pub media_items: Vec<MediaItem>,
    pub folders: Vec<LibraryFolder>,
    pub playlists: Vec<Playlist>,
    pub insights: Option<InsightsData>,
    pub scanning: bool,
    pub tmdb_api_key: Option<String>,
    pub tmdb_busy: bool,
    pub auto_watch_folders: bool,

    // Active Playback + Queue + A-B Loop
    pub queue: Vec<MediaItem>,
    pub current_item: Option<MediaItem>,
    pub current_art: Option<Arc<RenderImage>>,
    pub current_art_vinyl: Option<VinylArtBuffer>,
    pub is_playing: bool,
    pub position_ms: i64,
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub playback_speed: f32,
    pub ab_loop_a_ms: Option<i64>,
    pub ab_loop_b_ms: Option<i64>,

    // Aurora Visualizer v3 (Direct Internal PCM + WASAPI Fallback + 12 Styles × 8 Palettes)
    pub audio_tap: AudioTap,
    pub dsp: DspAnalyzer,
    pub viz_config: VisualizerConfig,
    pub main_viz_surface: Arc<Mutex<VjSurface>>,
    pub mini_viz_surface: Arc<Mutex<VjSurface>>,
    pub viz_picker_open: bool,
    pub viz_picker_tab: VisualizerPickerTab,
    auto_cycle_elapsed_secs: f32,

    // 10-Band Realtime Biquad Equalizer
    pub eq_enabled: bool,
    pub eq_preset: EqPreset,
    pub eq_gains_db: [f32; 10],
    pub eq_preamp_db: f32,

    // Lyrics (LRCLIB / embedded / local .lrc)
    pub lrc_lines: Vec<LrcLine>,
    pub plain_lyrics: Option<String>,
    pub lyrics_source: String,

    // Cinema Pro (Native GPUI Video, Multi-Audio, Subtitles + Glass Customization, Real Storyboard)
    pub cinema_quality: CinemaQuality,
    pub selected_audio_track: usize,
    pub selected_subtitle_track: Option<usize>,
    pub external_subtitle_name: Option<String>,
    pub subtitle_cues: Vec<SubtitleCue>,
    pub subtitle_offset_ms: i64,
    pub subtitle_style: SubtitleStyleConfig,
    pub cinema_poster: Option<Arc<RenderImage>>,
    pub storyboard_thumbs: Vec<(i64, Arc<RenderImage>)>,

    // Sleep Timer
    pub sleep_mode: SleepTimerMode,
    pub sleep_remaining_secs: u32,

    // Auto-Updater (Ed25519) & Toast
    pub update_check: Option<UpdateCheckResult>,
    pub update_busy: bool,
    pub update_status: Option<String>,
    pub toast: Option<(String, bool)>,
}

impl Drop for PlayerStore {
    fn drop(&mut self) {
        self.flush_listening_session(false);
        self.audio_engine.stop();
        self.video_engine.stop();
        self.folder_watcher.stop();
    }
}

impl PlayerStore {
    pub fn new() -> Self {
        let rt = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("tokio runtime"),
        );

        let paths = AppPaths::resolve();
        let migrated_from = paths.prepare_and_migrate().ok().flatten();
        let seed = paths.consume_setup_seed();
        let cache_dir = paths.cache_dir.clone();

        let (db, media_items, folders, playlists, insights, viz_config, mut prefs, mut toast) =
            match Database::open(&paths.db_path) {
                Ok(db) => {
                    let items = db.get_all_media(None).unwrap_or_default();
                    let folders = db.list_folders().unwrap_or_default();
                    let playlists = db.list_playlists().unwrap_or_default();
                    let insights = db.get_insights().ok();
                    let saved_viz = db
                        .get_setting(VISUALIZER_SETTINGS_KEY)
                        .ok()
                        .flatten()
                        .map(|raw| VisualizerConfig::from_json(&raw))
                        .unwrap_or_default();
                    let saved_prefs = db
                        .get_setting(APP_PREFS_SETTINGS_KEY)
                        .ok()
                        .flatten()
                        .map(|raw| AppPreferences::from_json(&raw))
                        .unwrap_or_default();
                    (
                        Some(db),
                        items,
                        folders,
                        playlists,
                        insights,
                        saved_viz,
                        saved_prefs,
                        None,
                    )
                }
                Err(e) => (
                    None,
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                    None,
                    VisualizerConfig::default(),
                    AppPreferences::default(),
                    Some((format!("SQLite: {e}"), true)),
                ),
            };

        let mut pending_seed_folder = None;
        if let Some(seed_cfg) = seed {
            if let Some(theme) = seed_cfg.theme {
                prefs.theme_mode = theme;
            }
            if let Some(lang) = seed_cfg.language {
                prefs.is_vi = !lang.eq_ignore_ascii_case("en");
            }
            if let Some(folder) = seed_cfg.initial_folder
                && !folder.trim().is_empty()
            {
                pending_seed_folder = Some(PathBuf::from(folder));
            }
            if let Some(ref d) = db {
                let _ = d.set_setting(APP_PREFS_SETTINGS_KEY, &prefs.to_json());
            }
        }

        if migrated_from.is_some() && toast.is_none() {
            toast = Some((
                if prefs.is_vi {
                    "Đã tự động di chuyển thư viện SQLite sang thư mục dữ liệu chuẩn MinPlayer.".into()
                } else {
                    "Migrated existing SQLite library to canonical MinPlayer user data folder.".into()
                },
                false,
            ));
        }

        let ffmpeg = Arc::new(RwLock::new(FfmpegToolkit::detect(
            prefs.custom_ffmpeg_path.as_deref(),
        )));

        let audio_tap = AudioTap::start_live();
        let audio_engine = AudioEngine::new(audio_tap.clone());
        audio_engine
            .control
            .set_eq(prefs.eq_enabled, &prefs.eq_gains_db, prefs.eq_preamp_db);
        audio_engine
            .control
            .set_volume_mute(prefs.volume, prefs.muted);

        let folder_watcher = if prefs.auto_watch_folders
            && let Some(ref db_ref) = db
        {
            let watch_dirs: Vec<PathBuf> = folders
                .iter()
                .filter(|f| f.watch_enabled)
                .map(|f| PathBuf::from(&f.path))
                .collect();
            FolderWatcher::start(watch_dirs, db_ref.clone(), ffmpeg.clone(), cache_dir.clone())
        } else {
            FolderWatcher::new_inactive()
        };

        let queue: Vec<MediaItem> = media_items
            .iter()
            .filter(|m| m.media_type != "stream")
            .take(50)
            .cloned()
            .collect();
        let current_item = queue.first().cloned();
        let (current_art, current_art_vinyl) = current_item
            .as_ref()
            .and_then(|it| it.artwork_path.as_deref())
            .map(load_art_pair_from_path)
            .unwrap_or((None, None));
        let cinema_poster = current_art.clone();
        let selected_playlist_id = playlists.first().map(|p| p.id.clone());
        let (mw, mh) = viz_config.quality.dimensions();

        let theme_mode = parse_theme_mode(&prefs.theme_mode);
        let backdrop_pref = parse_backdrop_pref(&prefs.backdrop_pref);
        let mood = prefs.mood.as_deref().and_then(parse_mood);

        Self {
            rt,
            paths,
            db,
            ffmpeg,
            custom_ffmpeg_path: prefs.custom_ffmpeg_path,
            cache_dir,
            audio_engine,
            video_engine: VideoEngine::new(),
            smtc: SmtcController::new(),
            folder_watcher,
            stream_loaded: false,
            silent_video_clock: false,
            pending_seek_at: None,
            retired_ui_images: Vec::new(),
            last_tick_at: Instant::now(),
            session_listened_ms: 0,
            shuffle_history: Vec::new(),
            shuffle_counter: 1,
            pending_seed_folder,
            theme_mode,
            backdrop_pref,
            backdrop_status: BackdropStatus::AcrylicActive,
            mood,
            is_vi: prefs.is_vi,
            active_tab: if media_items.is_empty() {
                PlayerTab::Home
            } else {
                PlayerTab::Music
            },
            library_filter: LibraryFilter::All,
            selected_playlist_id,
            smart_builder_open: false,
            smart_draft: SmartPlaylistRule {
                media_type: Some("audio".into()),
                limit: Some(50),
                ..SmartPlaylistRule::default()
            },
            companion_open: true,
            companion_tab: CompanionTab::Equalizer,
            full_stage_mode: false,
            cinema_fullscreen: false,
            sleep_modal_open: false,
            command_palette_open: false,
            mini_player_open: false,
            mini_topmost: true,
            media_items,
            folders,
            playlists,
            insights,
            scanning: false,
            tmdb_api_key: prefs.tmdb_api_key,
            tmdb_busy: false,
            auto_watch_folders: prefs.auto_watch_folders,
            queue,
            current_item,
            current_art,
            current_art_vinyl,
            is_playing: false,
            position_ms: 0,
            volume: prefs.volume,
            muted: prefs.muted,
            shuffle: prefs.shuffle,
            repeat: prefs.repeat,
            playback_speed: prefs.playback_speed,
            ab_loop_a_ms: None,
            ab_loop_b_ms: None,
            audio_tap,
            dsp: DspAnalyzer::new(),
            viz_config,
            main_viz_surface: Arc::new(Mutex::new(VjSurface::new(mw, mh, false))),
            mini_viz_surface: Arc::new(Mutex::new(VjSurface::new(320, 96, true))),
            viz_picker_open: false,
            viz_picker_tab: VisualizerPickerTab::Styles,
            auto_cycle_elapsed_secs: 0.0,
            eq_enabled: prefs.eq_enabled,
            eq_preset: prefs.eq_preset,
            eq_gains_db: prefs.eq_gains_db,
            eq_preamp_db: prefs.eq_preamp_db,
            lrc_lines: Vec::new(),
            plain_lyrics: None,
            lyrics_source: "none".into(),
            cinema_quality: prefs.cinema_quality,
            selected_audio_track: 0,
            selected_subtitle_track: None,
            external_subtitle_name: None,
            subtitle_cues: Vec::new(),
            subtitle_offset_ms: 0,
            subtitle_style: prefs.subtitle_style,
            cinema_poster,
            storyboard_thumbs: Vec::new(),
            sleep_mode: SleepTimerMode::Off,
            sleep_remaining_secs: 0,
            update_check: None,
            update_busy: false,
            update_status: None,
            toast,
        }
    }

    pub fn theme(&self) -> AetherTheme {
        AetherTheme::resolve(
            AppId::MinPlayer,
            self.theme_mode,
            self.mood,
            self.backdrop_status,
        )
    }

    pub fn attach_smtc(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.smtc.attach_window(window) {
            self.sync_smtc_metadata();
            self.sync_smtc_playback();
            cx.notify();
        }
    }

    fn sync_smtc_metadata(&self) {
        if let Some(item) = &self.current_item {
            self.smtc.update_metadata(&SmtcMetadata {
                title: item.title.clone(),
                artist: item.artist.clone().unwrap_or_else(|| "MinPlayer".into()),
                album: item.album.clone().unwrap_or_default(),
                is_video: item.media_type == "video",
                artwork_path: item.artwork_path.clone(),
            });
        }
    }

    fn sync_smtc_playback(&self) {
        self.smtc
            .set_playback_state(self.is_playing, self.current_item.is_some());
    }

    pub fn persist_preferences(&self) {
        if let Some(db) = &self.db {
            let prefs = AppPreferences {
                theme_mode: theme_mode_to_key(self.theme_mode).into(),
                backdrop_pref: backdrop_pref_to_key(self.backdrop_pref).into(),
                mood: self.mood.map(|m| m.name().into()),
                is_vi: self.is_vi,
                volume: self.volume,
                muted: self.muted,
                shuffle: self.shuffle,
                repeat: self.repeat,
                playback_speed: self.playback_speed,
                eq_enabled: self.eq_enabled,
                eq_preset: self.eq_preset,
                eq_gains_db: self.eq_gains_db,
                eq_preamp_db: self.eq_preamp_db,
                custom_ffmpeg_path: self.custom_ffmpeg_path.clone(),
                cinema_quality: self.cinema_quality,
                subtitle_style: self.subtitle_style,
                tmdb_api_key: self.tmdb_api_key.clone(),
                auto_watch_folders: self.auto_watch_folders,
            };
            let _ = db.set_setting(APP_PREFS_SETTINGS_KEY, &prefs.to_json());
        }
    }

    /// 60 FPS main tick: syncs Audio Master Clock, Video Canvas frames, Visualizer FFT, SMTC & Folder Watcher.
    pub fn tick_frame(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let real_dt_ms = now
            .duration_since(self.last_tick_at)
            .as_millis()
            .clamp(1, 250) as i64;
        self.last_tick_at = now;
        let dt_secs = (real_dt_ms as f32 / 1000.0).clamp(0.004, 0.05);

        // 1. Handle Windows 11 SMTC hardware media key commands
        for cmd in self.smtc.drain_commands() {
            match cmd {
                SmtcCommand::Play => {
                    if !self.is_playing {
                        self.toggle_play_pause(cx);
                    }
                }
                SmtcCommand::Pause => {
                    if self.is_playing {
                        self.pause(cx);
                    }
                }
                SmtcCommand::Stop => {
                    self.pause(cx);
                    self.seek_to(0, cx);
                }
                SmtcCommand::Next => self.next_track(cx),
                SmtcCommand::Previous => self.prev_track(cx),
            }
        }

        // 2. Handle debounced Folder Watcher library updates
        let watch_updates = self.folder_watcher.drain_updates();
        if !watch_updates.is_empty() {
            let added: usize = watch_updates.iter().map(|u| u.added_or_updated).sum();
            let removed: usize = watch_updates.iter().map(|u| u.removed).sum();
            if let Some(db) = &self.db {
                self.media_items = db.get_all_media(None).unwrap_or_default();
                self.insights = db.get_insights().ok();
            }
            self.toast = Some((
                if self.is_vi {
                    format!("Tự động đồng bộ thư viện: +{added} cập nhật, -{removed} đã xóa")
                } else {
                    format!("Auto-watch synced library: +{added} updated, -{removed} removed")
                },
                false,
            ));
        }

        // 3. Flush debounced scrub seek when user finishes dragging the seek bar
        if let Some(due) = self.pending_seek_at
            && now >= due
        {
            self.pending_seek_at = None;
            let target = self.position_ms;
            if self.is_playing
                && let Some(item) = self.current_item.clone()
            {
                self.start_engines_at(&item, target);
            } else {
                self.stream_loaded = false;
                self.audio_engine.stop();
                self.video_engine.stop();
            }
        }

        // 4. Handle WASAPI AudioEngine events (EOF, Silent Video fallback, A-B Loop, Error)
        for ev in self.audio_engine.drain_events() {
            match ev {
                AudioEngineEvent::TrackEnded => {
                    if self.is_playing && !self.silent_video_clock {
                        self.handle_track_finished(cx);
                    }
                }
                AudioEngineEvent::NoAudioStream => {
                    if self.video_engine.active {
                        self.silent_video_clock = true;
                    } else if self.is_playing {
                        self.handle_track_finished(cx);
                    }
                }
                AudioEngineEvent::AbLoopTriggered(loop_a_ms) => {
                    if self.is_playing && self.pending_seek_at.is_none() {
                        self.seek_to(loop_a_ms, cx);
                    }
                }
                AudioEngineEvent::Error(err) => {
                    if self.video_engine.active {
                        self.silent_video_clock = true;
                    } else {
                        self.is_playing = false;
                        self.stream_loaded = false;
                        self.video_engine.stop();
                        self.sync_smtc_playback();
                        self.toast = Some((err, true));
                    }
                }
            }
        }

        // 5. Synchronize position_ms & Cinema Video Canvas to WASAPI Master Clock (or Silent Video Clock)
        if self.is_playing && self.pending_seek_at.is_none() {
            let master_ms = if self.silent_video_clock {
                let delta = ((real_dt_ms as f64) * (self.playback_speed as f64)).round() as i64;
                self.position_ms.saturating_add(delta.max(1))
            } else {
                self.audio_engine.control.current_position_ms()
            };
            self.position_ms = master_ms;
            self.session_listened_ms += real_dt_ms;

            if self.silent_video_clock
                && let (Some(a), Some(b)) = (self.ab_loop_a_ms, self.ab_loop_b_ms)
                && b > a + 400
                && master_ms >= b
            {
                self.seek_to(a, cx);
            }

            if self.video_engine.active {
                let cinema_visible =
                    self.active_tab == PlayerTab::Cinema || self.cinema_fullscreen;
                self.video_engine.sync_to_clock(master_ms, cinema_visible);
                if self.silent_video_clock && self.video_engine.is_eof() {
                    self.handle_track_finished(cx);
                }
            }

            if let Some(item) = &self.current_item
                && item.duration_ms > 0
                && self.position_ms >= item.duration_ms + 250
            {
                self.handle_track_finished(cx);
            }
        }

        // 6. Auto-cycle visualizer style smoothly every 45 seconds while playing
        if self.is_playing && self.viz_config.auto_cycle && self.viz_config.style.is_active() {
            self.auto_cycle_elapsed_secs += dt_secs;
            if self.auto_cycle_elapsed_secs >= 45.0 {
                self.auto_cycle_elapsed_secs = 0.0;
                self.viz_config.style = self.viz_config.style.next();
            }
        }

        // 7. Advance Direct-PCM / WASAPI 2048-pt FFT DSP + HDR Shader/VJ Surfaces
        let render_main = self.active_tab == PlayerTab::Music || self.full_stage_mode;
        let render_mini = self.mini_player_open;
        if render_main || render_mini {
            let active_eq = if self.eq_enabled {
                self.eq_gains_db
            } else {
                [0.0; 10]
            };
            self.dsp.update(
                &self.audio_tap,
                self.is_playing,
                &active_eq,
                &self.viz_config,
                dt_secs,
            );
            let theme = self.theme();
            let dom = self
                .current_item
                .as_ref()
                .and_then(|i| i.dominant_color.as_deref());
            let acc = self
                .current_item
                .as_ref()
                .and_then(|i| i.accent_color.as_deref());

            if render_main && let Ok(mut surf) = self.main_viz_surface.lock() {
                surf.update_frame(
                    &self.viz_config,
                    &self.dsp.snapshot,
                    &theme,
                    dom,
                    acc,
                    self.current_art_vinyl.as_ref(),
                    self.is_playing,
                    dt_secs,
                );
            }
            if render_mini && let Ok(mut surf) = self.mini_viz_surface.lock() {
                surf.update_frame(
                    &self.viz_config,
                    &self.dsp.snapshot,
                    &theme,
                    dom,
                    acc,
                    self.current_art_vinyl.as_ref(),
                    self.is_playing,
                    dt_secs,
                );
            }
        }

        cx.notify();
    }

    fn handle_track_finished(&mut self, cx: &mut Context<Self>) {
        self.flush_listening_session(true);
        if matches!(self.sleep_mode, SleepTimerMode::EndOfTrack) {
            self.sleep_mode = SleepTimerMode::Off;
            self.pause(cx);
            self.toast = Some((
                if self.is_vi {
                    "Đã hết bài — hẹn giờ ngủ đã tạm dừng phát nhạc".into()
                } else {
                    "End of track reached — sleep timer paused playback".into()
                },
                false,
            ));
            return;
        }
        if self.repeat == RepeatMode::One {
            self.seek_to(0, cx);
            return;
        }
        self.advance_track(false, cx);
    }

    pub fn set_viz_style(&mut self, style: VisualizerStyle, cx: &mut Context<Self>) {
        self.viz_config.style = style;
        self.auto_cycle_elapsed_secs = 0.0;
        self.persist_viz_config();
        cx.notify();
    }

    pub fn cycle_viz_style(&mut self, forward: bool, cx: &mut Context<Self>) {
        self.viz_config.style = if forward {
            self.viz_config.style.next()
        } else {
            self.viz_config.style.prev()
        };
        self.auto_cycle_elapsed_secs = 0.0;
        self.persist_viz_config();
        cx.notify();
    }

    pub fn set_viz_palette(&mut self, palette: VisualizerPalette, cx: &mut Context<Self>) {
        self.viz_config.palette = palette;
        self.persist_viz_config();
        cx.notify();
    }

    pub fn update_viz_config(
        &mut self,
        f: impl FnOnce(&mut VisualizerConfig),
        cx: &mut Context<Self>,
    ) {
        f(&mut self.viz_config);
        self.viz_config = self.viz_config.clone().clamped();
        self.persist_viz_config();
        cx.notify();
    }

    pub fn reset_viz_config(&mut self, cx: &mut Context<Self>) {
        self.viz_config = VisualizerConfig::default();
        self.auto_cycle_elapsed_secs = 0.0;
        self.persist_viz_config();
        cx.notify();
    }

    pub fn toggle_viz_picker(&mut self, tab: VisualizerPickerTab, cx: &mut Context<Self>) {
        if self.viz_picker_open && self.viz_picker_tab == tab {
            self.viz_picker_open = false;
        } else {
            self.viz_picker_open = true;
            self.viz_picker_tab = tab;
        }
        cx.notify();
    }

    fn persist_viz_config(&self) {
        if let Some(db) = &self.db {
            let _ = db.set_setting(VISUALIZER_SETTINGS_KEY, &self.viz_config.to_json());
        }
    }

    pub fn tick_second(&mut self, cx: &mut Context<Self>) {
        if let SleepTimerMode::Minutes(_) = self.sleep_mode {
            if self.sleep_remaining_secs > 1 {
                self.sleep_remaining_secs -= 1;
            } else {
                self.sleep_remaining_secs = 0;
                self.sleep_mode = SleepTimerMode::Off;
                self.pause(cx);
                self.toast = Some((
                    if self.is_vi {
                        "Đã hết hẹn giờ ngủ — tự động tạm dừng phát nhạc".into()
                    } else {
                        "Sleep timer elapsed — playback paused".into()
                    },
                    false,
                ));
            }
            cx.notify();
        }
    }

    pub fn active_lyric_index(&self) -> Option<usize> {
        active_lrc_index(&self.lrc_lines, self.position_ms)
    }

    pub fn current_subtitle_text(&self) -> Option<&str> {
        active_subtitle(&self.subtitle_cues, self.position_ms, self.subtitle_offset_ms)
    }

    pub fn filtered_media_items(&self, search_query: &str) -> Vec<MediaItem> {
        let q = search_query.trim().to_lowercase();
        self.media_items
            .iter()
            .filter(|m| m.media_type != "stream")
            .filter(|m| match self.library_filter {
                LibraryFilter::All => true,
                LibraryFilter::Audio => m.media_type == "audio",
                LibraryFilter::Video => m.media_type == "video",
                LibraryFilter::Favorites => m.is_favorite,
            })
            .filter(|m| {
                q.is_empty()
                    || m.title.to_lowercase().contains(&q)
                    || m.artist.as_deref().is_some_and(|a| a.to_lowercase().contains(&q))
                    || m.album.as_deref().is_some_and(|a| a.to_lowercase().contains(&q))
            })
            .cloned()
            .collect()
    }

    pub fn stream_items(&self) -> Vec<MediaItem> {
        self.media_items
            .iter()
            .filter(|m| m.media_type == "stream")
            .cloned()
            .collect()
    }

    /// Evaluates either a dynamic Smart Playlist rule or a static manual playlist's items.
    pub fn playlist_tracks(&self, pl: &Playlist) -> Vec<MediaItem> {
        if pl.is_smart
            && let Some(val) = &pl.smart_rule
            && let Some(rule) = SmartPlaylistRule::from_value(val)
        {
            return evaluate_smart_playlist(&rule, &self.media_items);
        }
        pl.item_ids
            .iter()
            .filter_map(|id| self.media_items.iter().find(|m| &m.id == id).cloned())
            .collect()
    }

    pub fn search_library_fts(&self, query: &str, limit: usize) -> Vec<MediaItem> {
        if query.trim().is_empty() {
            return Vec::new();
        }
        if let Some(db) = &self.db
            && let Ok(hits) = db.search_media(query, limit)
        {
            return hits;
        }
        self.filtered_media_items(query)
            .into_iter()
            .take(limit)
            .collect()
    }

    fn flush_listening_session(&mut self, completed: bool) {
        let listened = self.session_listened_ms;
        self.session_listened_ms = 0;
        if let (Some(db), Some(cur)) = (&self.db, &self.current_item) {
            let resume_pos = if completed { 0 } else { self.position_ms };
            let _ = db.update_resume_progress(&cur.id, resume_pos, completed);
            if listened >= 1_500 {
                let _ = db.record_play(&cur.id, listened);
                self.insights = db.get_insights().ok();
            }
            if let Some(m) = self.media_items.iter_mut().find(|x| x.id == cur.id) {
                m.resume_position_ms = resume_pos;
                m.completed = completed;
            }
        }
    }

    pub fn play_item(&mut self, item: MediaItem, cx: &mut Context<Self>) {
        let start_ms = if item.media_type == "video"
            && !item.completed
            && item.resume_position_ms > 5_000
            && (item.duration_ms == 0 || item.resume_position_ms + 5_000 < item.duration_ms)
        {
            item.resume_position_ms
        } else {
            0
        };
        self.play_item_from(item, start_ms, cx);
    }

    pub fn play_item_from(&mut self, item: MediaItem, start_ms: i64, cx: &mut Context<Self>) {
        self.flush_listening_session(false);
        if let Some(prev) = &self.current_item
            && prev.id != item.id
        {
            self.shuffle_history.push(prev.id.clone());
            if self.shuffle_history.len() > 64 {
                self.shuffle_history.remove(0);
            }
        }

        self.ab_loop_a_ms = None;
        self.ab_loop_b_ms = None;
        self.pending_seek_at = None;
        self.audio_engine.control.set_ab_loop(None, None);
        self.position_ms = start_ms.max(0);
        self.last_tick_at = Instant::now();
        self.session_listened_ms = 0;
        self.is_playing = true;
        self.selected_audio_track = 0;
        self.external_subtitle_name = None;
        self.selected_subtitle_track = if item.subtitle_tracks.is_empty() {
            None
        } else {
            Some(0)
        };

        self.retire_current_ui_images();
        let (art_img, art_vinyl) = item
            .artwork_path
            .as_deref()
            .map(load_art_pair_from_path)
            .unwrap_or((None, None));
        self.current_art = art_img;
        self.current_art_vinyl = art_vinyl;
        self.cinema_poster = self.current_art.clone();

        if self.viz_config.auto_cycle && self.viz_config.style.is_active() {
            self.viz_config.style = self.viz_config.style.next();
            self.auto_cycle_elapsed_secs = 0.0;
        }
        self.lrc_lines.clear();
        self.plain_lyrics = None;
        self.subtitle_cues.clear();
        self.lyrics_source = if item.media_type == "audio" {
            "loading".into()
        } else {
            "none".into()
        };

        if item.media_type == "video" {
            self.active_tab = PlayerTab::Cinema;
        } else {
            self.video_engine.clear_surface();
        }
        if !self.queue.iter().any(|q| q.id == item.id) {
            self.queue.insert(0, item.clone());
        }

        let initial_sub = self.selected_subtitle_track;
        let id = item.id.clone();
        let file_path = item.file_path.clone();
        let lyrics_path = item.lyrics_path.clone();
        let title = item.title.clone();
        let artist = item.artist.clone();
        let album = item.album.clone();
        let duration_ms = item.duration_ms;
        let is_audio = item.media_type == "audio";
        let is_video = item.media_type == "video";
        let rt = self.rt.clone();

        self.current_item = Some(item.clone());
        self.start_engines_at(&item, self.position_ms);
        self.sync_smtc_metadata();
        self.sync_smtc_playback();

        if let Some(sub_idx) = initial_sub {
            self.load_subtitle_track(sub_idx, cx);
        }

        // Async real Storyboard thumbnail generation for local video files
        if is_video
            && let Some(vpath) = file_path.clone()
            && duration_ms > 2_000
        {
            let ff = self.ffmpeg.clone();
            let cache = self.cache_dir.clone();
            let mid = id.clone();
            let check_id = id.clone();
            let rt_sb = rt.clone();
            cx.spawn(async move |this, cx| {
                let thumbs = rt_sb
                    .spawn_blocking(move || -> Vec<(i64, Arc<RenderImage>)> {
                        let Ok(tk) = ff.read() else {
                            return Vec::new();
                        };
                        let Ok(info) = tk.generate_storyboard(
                            Path::new(&vpath),
                            &mid,
                            &cache,
                            duration_ms,
                            "",
                            "",
                        ) else {
                            return Vec::new();
                        };
                        let sprite = FfmpegToolkit::storyboard_file_path(&cache, &mid);
                        slice_storyboard_thumbnails(&sprite, &info, 6)
                    })
                    .await
                    .unwrap_or_default();

                if !thumbs.is_empty() {
                    let _ = this.update(cx, |s, cx| {
                        if s.current_item.as_ref().map(|x| x.id.as_str()) == Some(check_id.as_str())
                        {
                            s.storyboard_thumbs = thumbs;
                            cx.notify();
                        }
                    });
                }
            })
            .detach();
        }

        // Async LRCLIB / embedded / local .lrc lyrics lookup for audio items
        if is_audio {
            cx.spawn(async move |this, cx| {
                let res = rt
                    .spawn(async move {
                        lookup_lyrics(
                            file_path.as_deref(),
                            lyrics_path.as_deref(),
                            &title,
                            artist.as_deref(),
                            album.as_deref(),
                            duration_ms,
                        )
                        .await
                    })
                    .await;
                if let Ok(lyrics) = res {
                    let _ = this.update(cx, |store, cx| {
                        if store.current_item.as_ref().map(|x| x.id.as_str()) == Some(id.as_str()) {
                            store.lyrics_source = lyrics.source;
                            if let Some(synced) = lyrics.synced_lyrics {
                                store.lrc_lines = parse_lrc_lines(&synced);
                            }
                            store.plain_lyrics = lyrics.plain_lyrics;
                            cx.notify();
                        }
                    });
                }
            })
            .detach();
        }

        cx.notify();
    }

    fn retire_current_ui_images(&mut self) {
        if let Some(old) = self.current_art.take() {
            self.retired_ui_images.push(old);
        }
        if let Some(old) = self.cinema_poster.take() {
            self.retired_ui_images.push(old);
        }
        for (_, thumb) in self.storyboard_thumbs.drain(..) {
            self.retired_ui_images.push(thumb);
        }
    }

    pub fn drain_retired_ui_images(&mut self) -> Vec<Arc<RenderImage>> {
        std::mem::take(&mut self.retired_ui_images)
    }

    pub fn toggle_full_stage(&mut self, cx: &mut Context<Self>) {
        if self.active_tab == PlayerTab::Cinema {
            self.toggle_cinema_fullscreen(cx);
            return;
        }
        self.cinema_fullscreen = false;
        self.full_stage_mode = !self.full_stage_mode;
        cx.notify();
    }

    pub fn toggle_cinema_fullscreen(&mut self, cx: &mut Context<Self>) {
        self.full_stage_mode = false;
        self.cinema_fullscreen = !self.cinema_fullscreen;
        cx.notify();
    }

    pub fn cycle_subtitles(&mut self, cx: &mut Context<Self>) {
        let count = self
            .current_item
            .as_ref()
            .map(|i| i.subtitle_tracks.len())
            .unwrap_or(0);
        if count == 0 {
            if self.external_subtitle_name.is_some() {
                self.select_subtitle_track(None, cx);
            }
            return;
        }
        let next = match self.selected_subtitle_track {
            None => Some(0),
            Some(i) if i + 1 < count => Some(i + 1),
            Some(_) => None,
        };
        self.select_subtitle_track(next, cx);
    }

    fn start_engines_at(&mut self, item: &MediaItem, start_ms: i64) {
        let Some(src) = item.file_path.as_deref().or(item.stream_url.as_deref()) else {
            self.is_playing = false;
            self.stream_loaded = false;
            self.silent_video_clock = false;
            self.toast = Some((
                if self.is_vi {
                    "Mục media không có đường dẫn tệp hoặc URL hợp lệ.".into()
                } else {
                    "Media item has no valid file path or stream URL.".into()
                },
                true,
            ));
            return;
        };

        let (ff_ok, ff_bin) = self
            .ffmpeg
            .read()
            .map(|tk| (tk.available, tk.ffmpeg_bin.clone()))
            .unwrap_or((false, "ffmpeg".into()));

        if !ff_ok {
            self.is_playing = false;
            self.stream_loaded = false;
            self.silent_video_clock = false;
            self.toast = Some((
                if self.is_vi {
                    "Chưa phát hiện FFmpeg. Vui lòng cài FFmpeg hoặc chọn ffmpeg.exe trong Cài đặt.".into()
                } else {
                    "FFmpeg not found. Install FFmpeg or pick ffmpeg.exe in Settings.".into()
                },
                true,
            ));
            return;
        }

        let is_silent_video = item.media_type == "video" && item.audio_tracks.is_empty();
        if is_silent_video {
            self.silent_video_clock = true;
            self.audio_engine.stop();
        } else {
            self.silent_video_clock = false;
            let audio_stream_idx = item
                .audio_tracks
                .get(self.selected_audio_track)
                .map(|t| t.stream_index);

            self.audio_engine.start_stream(
                &ff_bin,
                src,
                start_ms,
                audio_stream_idx,
                self.playback_speed,
            );
        }
        self.stream_loaded = true;

        if item.media_type == "video" {
            let sw = item.video_width.unwrap_or(1280).max(16) as u32;
            let sh = item.video_height.unwrap_or(720).max(16) as u32;
            self.video_engine
                .start(&ff_bin, src, start_ms, sw, sh, self.cinema_quality);
        } else {
            self.video_engine.stop();
        }
    }

    pub fn toggle_play_pause(&mut self, cx: &mut Context<Self>) {
        if self.is_playing {
            self.pause(cx);
        } else if let Some(item) = self.current_item.clone() {
            self.is_playing = true;
            self.last_tick_at = Instant::now();
            if self.stream_loaded {
                // Zero-latency instant unpause of live WASAPI engine!
                self.audio_engine.set_paused(false);
            } else {
                let pos = self.position_ms;
                self.start_engines_at(&item, pos);
            }
            self.sync_smtc_playback();
            cx.notify();
        } else if let Some(first) = self
            .queue
            .first()
            .or_else(|| self.media_items.first())
            .cloned()
        {
            self.play_item(first, cx);
        }
    }

    pub fn pause(&mut self, cx: &mut Context<Self>) {
        self.is_playing = false;
        self.audio_engine.set_paused(true);
        self.flush_listening_session(false);
        self.sync_smtc_playback();
        cx.notify();
    }

    pub fn seek_to(&mut self, ms: i64, cx: &mut Context<Self>) {
        self.pending_seek_at = None;
        let clamped = self
            .current_item
            .as_ref()
            .map(|i| {
                if i.duration_ms > 0 {
                    ms.clamp(0, i.duration_ms)
                } else {
                    ms.max(0)
                }
            })
            .unwrap_or(0);
        self.position_ms = clamped;
        self.last_tick_at = Instant::now();
        if self.is_playing
            && let Some(item) = self.current_item.clone()
        {
            self.start_engines_at(&item, clamped);
        } else {
            self.stream_loaded = false;
            self.audio_engine.stop();
            self.video_engine.stop();
        }
        cx.notify();
    }

    /// Smooth drag-scrubbing seek: updates `position_ms` immediately at 60 FPS and restarts
    /// audio/video decoders once the drag settles (~85ms debounce), avoiding FFmpeg churn.
    pub fn seek_scrub(&mut self, ms: i64, cx: &mut Context<Self>) {
        let clamped = self
            .current_item
            .as_ref()
            .map(|i| {
                if i.duration_ms > 0 {
                    ms.clamp(0, i.duration_ms)
                } else {
                    ms.max(0)
                }
            })
            .unwrap_or(0);
        self.position_ms = clamped;
        self.pending_seek_at = Some(Instant::now() + std::time::Duration::from_millis(85));
        cx.notify();
    }

    pub fn seek_by_delta(&mut self, delta_ms: i64, cx: &mut Context<Self>) {
        let next = (self.position_ms + delta_ms).max(0);
        self.seek_to(next, cx);
    }

    fn current_supports_ab_loop(&self) -> bool {
        self.current_item
            .as_ref()
            .is_some_and(|i| i.media_type != "stream" && i.duration_ms > 1_000)
    }

    // A-B Loop controls (guarded against live streams)
    pub fn set_ab_loop_a(&mut self, cx: &mut Context<Self>) {
        if !self.current_supports_ab_loop() {
            self.toast = Some((
                if self.is_vi {
                    "A-B Loop chỉ hỗ trợ tệp nhạc/phim cục bộ có thời lượng xác định.".into()
                } else {
                    "A-B Loop is only available for finite local audio/video files.".into()
                },
                true,
            ));
            cx.notify();
            return;
        }
        let a = self.position_ms;
        self.ab_loop_a_ms = Some(a);
        if let Some(b) = self.ab_loop_b_ms
            && b <= a + 400
        {
            self.ab_loop_b_ms = None;
        }
        self.audio_engine
            .control
            .set_ab_loop(self.ab_loop_a_ms, self.ab_loop_b_ms);
        cx.notify();
    }

    pub fn set_ab_loop_b(&mut self, cx: &mut Context<Self>) {
        if !self.current_supports_ab_loop() {
            self.toast = Some((
                if self.is_vi {
                    "A-B Loop chỉ hỗ trợ tệp nhạc/phim cục bộ có thời lượng xác định.".into()
                } else {
                    "A-B Loop is only available for finite local audio/video files.".into()
                },
                true,
            ));
            cx.notify();
            return;
        }
        let b = self.position_ms;
        match self.ab_loop_a_ms {
            Some(a) if b > a + 400 => {
                self.ab_loop_b_ms = Some(b);
            }
            Some(a) if a > b + 400 => {
                self.ab_loop_a_ms = Some(b);
                self.ab_loop_b_ms = Some(a);
            }
            _ => {
                let a = (b - 5_000).max(0);
                self.ab_loop_a_ms = Some(a);
                self.ab_loop_b_ms = Some(b.max(a + 1_000));
            }
        }
        self.audio_engine
            .control
            .set_ab_loop(self.ab_loop_a_ms, self.ab_loop_b_ms);
        cx.notify();
    }

    pub fn clear_ab_loop(&mut self, cx: &mut Context<Self>) {
        self.ab_loop_a_ms = None;
        self.ab_loop_b_ms = None;
        self.audio_engine.control.set_ab_loop(None, None);
        cx.notify();
    }

    pub fn next_track(&mut self, cx: &mut Context<Self>) {
        self.advance_track(true, cx);
    }

    fn advance_track(&mut self, manual_skip: bool, cx: &mut Context<Self>) {
        let list = if !self.queue.is_empty() {
            &self.queue
        } else {
            &self.media_items
        };
        if list.is_empty() {
            self.pause(cx);
            return;
        }
        let cur_idx = self
            .current_item
            .as_ref()
            .and_then(|cur| list.iter().position(|x| x.id == cur.id));
        self.shuffle_counter = self
            .shuffle_counter
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407)
            ^ (self.position_ms as u64);

        match resolve_next_queue_index(
            list.len(),
            cur_idx,
            self.repeat,
            self.shuffle,
            manual_skip,
            self.shuffle_counter,
        ) {
            Some(next_idx) => {
                let next = list[next_idx].clone();
                self.play_item_from(next, 0, cx);
            }
            None => {
                self.is_playing = false;
                self.stream_loaded = false;
                self.audio_engine.stop();
                self.video_engine.stop();
                self.position_ms = 0;
                self.sync_smtc_playback();
                cx.notify();
            }
        }
    }

    pub fn prev_track(&mut self, cx: &mut Context<Self>) {
        if self.position_ms > 4_000 {
            self.seek_to(0, cx);
            return;
        }
        if self.shuffle
            && let Some(prev_id) = self.shuffle_history.pop()
            && let Some(prev) = self
                .queue
                .iter()
                .chain(self.media_items.iter())
                .find(|x| x.id == prev_id)
                .cloned()
        {
            self.play_item_from(prev, 0, cx);
            return;
        }
        let list = if !self.queue.is_empty() {
            &self.queue
        } else {
            &self.media_items
        };
        if list.is_empty() {
            return;
        }
        let prev_idx = self
            .current_item
            .as_ref()
            .and_then(|cur| list.iter().position(|x| x.id == cur.id))
            .map(|idx| (idx + list.len() - 1) % list.len())
            .unwrap_or(0);
        let prev = list[prev_idx].clone();
        self.play_item_from(prev, 0, cx);
    }

    pub fn toggle_shuffle(&mut self, cx: &mut Context<Self>) {
        self.shuffle = !self.shuffle;
        self.persist_preferences();
        cx.notify();
    }

    pub fn cycle_repeat(&mut self, cx: &mut Context<Self>) {
        self.repeat = self.repeat.next();
        self.persist_preferences();
        cx.notify();
    }

    // 0ms ZERO-RESTART REALTIME EQ / PREAMP / VOLUME / MUTE UPDATES!
    pub fn toggle_eq(&mut self, cx: &mut Context<Self>) {
        self.eq_enabled = !self.eq_enabled;
        self.audio_engine
            .control
            .set_eq(self.eq_enabled, &self.eq_gains_db, self.eq_preamp_db);
        self.persist_preferences();
        cx.notify();
    }

    pub fn set_eq_preset(&mut self, preset: EqPreset, cx: &mut Context<Self>) {
        self.eq_preset = preset;
        self.eq_gains_db = preset.gains_db();
        self.audio_engine
            .control
            .set_eq(self.eq_enabled, &self.eq_gains_db, self.eq_preamp_db);
        self.persist_preferences();
        cx.notify();
    }

    pub fn set_eq_band(&mut self, band: usize, db: f32, cx: &mut Context<Self>) {
        if band < 10 {
            self.eq_gains_db[band] = db.clamp(-12.0, 12.0);
            self.eq_preset = EqPreset::Custom;
            self.audio_engine
                .control
                .set_eq(self.eq_enabled, &self.eq_gains_db, self.eq_preamp_db);
            self.persist_preferences();
            cx.notify();
        }
    }

    pub fn adjust_preamp(&mut self, delta_db: f32, cx: &mut Context<Self>) {
        self.eq_preamp_db = (self.eq_preamp_db + delta_db).clamp(-12.0, 12.0);
        self.audio_engine
            .control
            .set_eq(self.eq_enabled, &self.eq_gains_db, self.eq_preamp_db);
        self.persist_preferences();
        cx.notify();
    }

    pub fn set_volume(&mut self, vol: f32, cx: &mut Context<Self>) {
        self.volume = vol.clamp(0.0, 1.0);
        if self.volume > 0.01 {
            self.muted = false;
        }
        self.audio_engine
            .control
            .set_volume_mute(self.volume, self.muted);
        self.persist_preferences();
        cx.notify();
    }

    pub fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        self.muted = !self.muted;
        self.audio_engine
            .control
            .set_volume_mute(self.volume, self.muted);
        self.persist_preferences();
        cx.notify();
    }

    pub fn set_speed(&mut self, speed: f32, cx: &mut Context<Self>) {
        self.playback_speed = speed.clamp(0.5, 2.0);
        self.persist_preferences();
        if self.is_playing
            && let Some(item) = self.current_item.clone()
        {
            let pos = self.position_ms;
            self.start_engines_at(&item, pos);
        }
        cx.notify();
    }

    pub fn set_cinema_quality(&mut self, q: CinemaQuality, cx: &mut Context<Self>) {
        self.cinema_quality = q;
        self.persist_preferences();
        if self.is_playing
            && let Some(item) = self.current_item.clone()
            && item.media_type == "video"
        {
            let pos = self.position_ms;
            self.start_engines_at(&item, pos);
        }
        cx.notify();
    }

    pub fn update_subtitle_style(
        &mut self,
        f: impl FnOnce(&mut SubtitleStyleConfig),
        cx: &mut Context<Self>,
    ) {
        f(&mut self.subtitle_style);
        self.subtitle_style = self.subtitle_style.clamped();
        self.persist_preferences();
        cx.notify();
    }

    pub fn select_audio_track(&mut self, idx: usize, cx: &mut Context<Self>) {
        self.selected_audio_track = idx;
        if self.is_playing
            && let Some(item) = self.current_item.clone()
        {
            let pos = self.position_ms;
            self.start_engines_at(&item, pos);
        }
        cx.notify();
    }

    pub fn select_subtitle_track(&mut self, idx: Option<usize>, cx: &mut Context<Self>) {
        self.selected_subtitle_track = idx;
        self.external_subtitle_name = None;
        self.subtitle_cues.clear();
        if let Some(track_idx) = idx {
            self.load_subtitle_track(track_idx, cx);
        }
        cx.notify();
    }

    fn load_subtitle_track(&mut self, track_idx: usize, cx: &mut Context<Self>) {
        let Some(item) = self.current_item.clone() else {
            return;
        };
        let Some(sub) = item.subtitle_tracks.get(track_idx).cloned() else {
            return;
        };

        if let Some(ext_path) = sub.external_path.as_deref() {
            if let Ok(bytes) = std::fs::read(ext_path) {
                let text = decode_text_bytes(&bytes);
                self.subtitle_cues = parse_subtitles(&text);
                cx.notify();
            }
            return;
        }

        let Some(media_fp) = item.file_path.clone() else {
            return;
        };
        let media_id = item.id.clone();
        let stream_index = sub.stream_index;
        let out_vtt = self
            .cache_dir
            .join("subtitles")
            .join(format!("{media_id}_{stream_index}.vtt"));
        let ffmpeg = self.ffmpeg.clone();
        let rt = self.rt.clone();
        let vi = self.is_vi;

        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn_blocking(move || -> Result<String, String> {
                    let tk = ffmpeg.read().map_err(|e| e.to_string())?.clone();
                    tk.extract_embedded_subtitle(Path::new(&media_fp), stream_index, &out_vtt)
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                if s.current_item.as_ref().map(|x| x.id.as_str()) == Some(media_id.as_str())
                    && s.selected_subtitle_track == Some(track_idx)
                {
                    match res {
                        Ok(Ok(vtt)) => {
                            s.subtitle_cues = parse_subtitles(&vtt);
                        }
                        Ok(Err(e)) => {
                            s.toast = Some((
                                if vi {
                                    format!("Không trích xuất được phụ đề nhúng: {e}")
                                } else {
                                    format!("Embedded subtitle extraction failed: {e}")
                                },
                                true,
                            ));
                        }
                        Err(_) => {}
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn pick_external_subtitle(&mut self, cx: &mut Context<Self>) {
        let rt = self.rt.clone();
        let vi = self.is_vi;
        cx.spawn(async move |this, cx| {
            let picked = rt
                .spawn(async move {
                    rfd::AsyncFileDialog::new()
                        .add_filter("Subtitles", &["srt", "vtt", "ass", "ssa"])
                        .pick_file()
                        .await
                        .map(|h| h.path().to_path_buf())
                })
                .await
                .ok()
                .flatten();

            let Some(path) = picked else {
                return;
            };
            let content =
                read_allowed_text_file(&path, &["srt", "vtt", "ass", "ssa"], 8 * 1024 * 1024);
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Subtitle")
                .to_string();

            let _ = this.update(cx, |s, cx| {
                match content {
                    Ok(raw) => {
                        let cues = parse_subtitles(&raw);
                        let count = cues.len();
                        s.selected_subtitle_track = None;
                        s.external_subtitle_name = Some(name.clone());
                        s.subtitle_cues = cues;
                        s.toast = Some((
                            if vi {
                                format!("Đã nạp phụ đề \"{name}\" ({count} dòng)")
                            } else {
                                format!("Loaded subtitle \"{name}\" ({count} cues)")
                            },
                            false,
                        ));
                    }
                    Err(e) => {
                        s.toast = Some((e, true));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn set_sleep_timer(&mut self, mode: SleepTimerMode, cx: &mut Context<Self>) {
        self.sleep_mode = mode;
        self.sleep_remaining_secs = match mode {
            SleepTimerMode::Minutes(m) => m * 60,
            _ => 0,
        };
        self.sleep_modal_open = false;
        cx.notify();
    }

    pub fn enqueue_item(&mut self, item: MediaItem, cx: &mut Context<Self>) {
        if !self.queue.iter().any(|q| q.id == item.id) {
            let title = item.title.clone();
            self.queue.push(item);
            self.toast = Some((
                if self.is_vi {
                    format!("Đã thêm \"{title}\" vào hàng chờ")
                } else {
                    format!("Added \"{title}\" to queue")
                },
                false,
            ));
            cx.notify();
        }
    }

    pub fn move_queue_item(&mut self, idx: usize, up: bool, cx: &mut Context<Self>) {
        if up && idx > 0 && idx < self.queue.len() {
            self.queue.swap(idx, idx - 1);
            cx.notify();
        } else if !up && idx + 1 < self.queue.len() {
            self.queue.swap(idx, idx + 1);
            cx.notify();
        }
    }

    pub fn remove_queue_item(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx < self.queue.len() {
            self.queue.remove(idx);
            cx.notify();
        }
    }

    pub fn toggle_favorite_by_id(&mut self, media_id: &str, cx: &mut Context<Self>) {
        if let Some(db) = &self.db
            && let Ok(fav) = db.toggle_favorite(media_id)
        {
            if let Some(cur) = &mut self.current_item
                && cur.id == media_id
            {
                cur.is_favorite = fav;
            }
            if let Some(m) = self.media_items.iter_mut().find(|x| x.id == media_id) {
                m.is_favorite = fav;
            }
            if let Some(q) = self.queue.iter_mut().find(|x| x.id == media_id) {
                q.is_favorite = fav;
            }
            cx.notify();
        }
    }

    pub fn toggle_favorite_current(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.current_item.as_ref().map(|c| c.id.clone()) {
            self.toggle_favorite_by_id(&id, cx);
        }
    }

    pub fn delete_media_item(&mut self, media_id: &str, cx: &mut Context<Self>) {
        if let Some(db) = self.db.clone()
            && let Ok(art) = db.delete_media_item(media_id)
        {
            cleanup_cached_media_files(&self.cache_dir, media_id, art.as_deref());
            self.media_items.retain(|m| m.id != media_id);
            self.queue.retain(|q| q.id != media_id);
            if self.current_item.as_ref().is_some_and(|c| c.id == media_id) {
                self.pause(cx);
                self.stream_loaded = false;
                self.audio_engine.stop();
                self.video_engine.clear_surface();
                self.current_item = None;
                self.current_art = None;
                self.current_art_vinyl = None;
                self.cinema_poster = None;
                self.position_ms = 0;
                self.sync_smtc_playback();
            }
            self.playlists = db.list_playlists().unwrap_or_default();
            self.insights = db.get_insights().ok();
            cx.notify();
        }
    }

    pub fn create_playlist(&mut self, name: String, cx: &mut Context<Self>) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(db) = &self.db
            && let Ok(pl) = db.create_playlist(trimmed, None)
        {
            self.selected_playlist_id = Some(pl.id.clone());
            self.playlists.insert(0, pl);
            self.toast = Some((
                if self.is_vi {
                    format!("Đã tạo danh sách phát \"{trimmed}\"")
                } else {
                    format!("Created playlist \"{trimmed}\"")
                },
                false,
            ));
            cx.notify();
        }
    }

    pub fn create_smart_playlist_preset(
        &mut self,
        name: &str,
        rule: SmartPlaylistRule,
        cx: &mut Context<Self>,
    ) {
        if let Some(db) = &self.db
            && let Ok(pl) = db.create_smart_playlist(name, None, &rule.to_value())
        {
            self.selected_playlist_id = Some(pl.id.clone());
            self.playlists.insert(0, pl);
            self.toast = Some((
                if self.is_vi {
                    format!("Đã tạo Danh sách Thông minh \"{name}\"")
                } else {
                    format!("Created Smart Playlist \"{name}\"")
                },
                false,
            ));
            cx.notify();
        }
    }

    pub fn preview_smart_draft_count(&self, genre: &str, artist: &str) -> usize {
        let mut rule = self.smart_draft.clone();
        let g = genre.trim();
        let a = artist.trim();
        rule.genre_contains = if g.is_empty() { None } else { Some(g.to_string()) };
        rule.artist_contains = if a.is_empty() { None } else { Some(a.to_string()) };
        evaluate_smart_playlist(&rule, &self.media_items).len()
    }

    pub fn create_custom_smart_playlist(
        &mut self,
        name: String,
        genre: String,
        artist: String,
        cx: &mut Context<Self>,
    ) {
        let trimmed = name.trim();
        let final_name = if trimmed.is_empty() {
            if self.is_vi {
                "Smart Playlist tùy chỉnh".to_string()
            } else {
                "Custom Smart Playlist".to_string()
            }
        } else {
            trimmed.to_string()
        };
        let mut rule = self.smart_draft.clone();
        let g = genre.trim();
        let a = artist.trim();
        rule.genre_contains = if g.is_empty() { None } else { Some(g.to_string()) };
        rule.artist_contains = if a.is_empty() { None } else { Some(a.to_string()) };
        self.smart_builder_open = false;
        self.create_smart_playlist_preset(&final_name, rule, cx);
    }

    pub fn load_external_subtitle_from_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Subtitle")
            .to_string();
        match read_allowed_text_file(path, &["srt", "vtt", "ass", "ssa"], 8 * 1024 * 1024) {
            Ok(raw) => {
                let cues = parse_subtitles(&raw);
                let count = cues.len();
                self.selected_subtitle_track = None;
                self.external_subtitle_name = Some(name.clone());
                self.subtitle_cues = cues;
                self.toast = Some((
                    if self.is_vi {
                        format!("Đã nạp phụ đề \"{name}\" ({count} dòng)")
                    } else {
                        format!("Loaded subtitle \"{name}\" ({count} cues)")
                    },
                    false,
                ));
            }
            Err(e) => self.toast = Some((e, true)),
        }
        cx.notify();
    }

    /// Handles Windows Drag & Drop (`ExternalPaths`) of media files, folders, subtitles, and M3U files.
    pub fn handle_dropped_paths(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let classified = classify_dropped_paths(paths);
        if let Some(sub) = classified.subtitle_files.first() {
            self.load_external_subtitle_from_path(sub, cx);
        }
        for m3u in &classified.m3u_files {
            if let Ok(raw) = read_allowed_text_file(m3u, &["m3u", "m3u8"], 10 * 1024 * 1024) {
                self.import_m3u(&raw, cx);
            }
        }
        if !classified.media_files.is_empty() {
            self.open_cli_media_paths(classified.media_files, cx);
        } else if let Some(folder) = classified.folders.into_iter().next() {
            self.scan_folder_path(folder, cx);
        }
    }

    pub fn add_current_to_playlist(&mut self, playlist_id: &str, cx: &mut Context<Self>) {
        if let (Some(db), Some(cur)) = (&self.db, &self.current_item)
            && db.add_item_to_playlist(playlist_id, &cur.id).is_ok()
        {
            self.playlists = db.list_playlists().unwrap_or_default();
            self.toast = Some((
                if self.is_vi {
                    format!("Đã thêm \"{}\" vào danh sách phát", cur.title)
                } else {
                    format!("Added \"{}\" to playlist", cur.title)
                },
                false,
            ));
            cx.notify();
        }
    }

    pub fn remove_item_from_playlist(
        &mut self,
        playlist_id: &str,
        media_id: &str,
        cx: &mut Context<Self>,
    ) {
        if let Some(db) = &self.db
            && db.remove_item_from_playlist(playlist_id, media_id).is_ok()
        {
            self.playlists = db.list_playlists().unwrap_or_default();
            cx.notify();
        }
    }

    pub fn play_playlist(&mut self, playlist_id: &str, cx: &mut Context<Self>) {
        let Some(pl) = self.playlists.iter().find(|p| p.id == playlist_id).cloned() else {
            return;
        };
        let tracks = self.playlist_tracks(&pl);
        if tracks.is_empty() {
            self.toast = Some((
                if self.is_vi {
                    "Danh sách phát hiện đang trống.".into()
                } else {
                    "Playlist is currently empty.".into()
                },
                true,
            ));
            cx.notify();
            return;
        }
        let first = tracks[0].clone();
        self.queue = tracks;
        self.play_item_from(first, 0, cx);
    }

    pub fn delete_playlist(&mut self, playlist_id: &str, cx: &mut Context<Self>) {
        if let Some(db) = &self.db
            && db.delete_playlist(playlist_id).is_ok()
        {
            self.playlists.retain(|p| p.id != playlist_id);
            if self.selected_playlist_id.as_deref() == Some(playlist_id) {
                self.selected_playlist_id = self.playlists.first().map(|p| p.id.clone());
            }
            cx.notify();
        }
    }

    // TMDB Poster Fetcher
    pub fn set_tmdb_api_key(&mut self, raw: String, cx: &mut Context<Self>) {
        let trimmed = raw.trim().to_string();
        self.tmdb_api_key = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        };
        self.persist_preferences();
        self.toast = Some((
            if self.tmdb_api_key.is_some() {
                if self.is_vi {
                    "Đã lưu TMDB API Key vào SQLite.".into()
                } else {
                    "Saved TMDB API Key to SQLite.".into()
                }
            } else if self.is_vi {
                "Đã xóa TMDB API Key.".into()
            } else {
                "Cleared TMDB API Key.".into()
            },
            false,
        ));
        cx.notify();
    }

    pub fn fetch_tmdb_poster_for_item(&mut self, media_id: String, cx: &mut Context<Self>) {
        let Some(api_key) = self.tmdb_api_key.clone().filter(|k| !k.trim().is_empty()) else {
            self.toast = Some((
                if self.is_vi {
                    "Chưa cấu hình TMDB API Key (hãy nhập trong trang Cài đặt).".into()
                } else {
                    "TMDB API Key not configured (enter it in Settings).".into()
                },
                true,
            ));
            cx.notify();
            return;
        };
        let Some(item) = self.media_items.iter().find(|m| m.id == media_id).cloned() else {
            return;
        };
        if self.tmdb_busy {
            return;
        }
        self.tmdb_busy = true;
        let cache = self.cache_dir.clone();
        let db = self.db.clone();
        let rt = self.rt.clone();
        let vi = self.is_vi;
        let lang = if vi { "vi" } else { "en" };
        let title = item.series_name.clone().unwrap_or_else(|| item.title.clone());
        let year = item.year;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn(async move {
                    let art_path =
                        fetch_tmdb_poster(&title, year, &api_key, &cache, &media_id, Some(lang))
                            .await?;
                    let (dom, acc) = extract_dominant_colors(Path::new(&art_path));
                    if let Some(ref d) = db {
                        let _ =
                            d.update_media_artwork(&media_id, &art_path, dom.as_deref(), acc.as_deref());
                    }
                    Ok::<(String, String, Option<String>, Option<String>), String>((
                        media_id, art_path, dom, acc,
                    ))
                })
                .await;

            let _ = this.update(cx, |s, cx| {
                s.tmdb_busy = false;
                match res {
                    Ok(Ok((mid, art_path, dom, acc))) => {
                        if let Some(m) = s.media_items.iter_mut().find(|x| x.id == mid) {
                            m.artwork_path = Some(art_path.clone());
                            m.dominant_color = dom.clone();
                            m.accent_color = acc.clone();
                        }
                        if let Some(cur) = &mut s.current_item
                            && cur.id == mid
                        {
                            cur.artwork_path = Some(art_path.clone());
                            cur.dominant_color = dom;
                            cur.accent_color = acc;
                            let (img, vinyl) = load_art_pair_from_path(&art_path);
                            s.current_art = img.clone();
                            s.current_art_vinyl = vinyl;
                            s.cinema_poster = img;
                            s.sync_smtc_metadata();
                        }
                        s.toast = Some((
                            if vi {
                                "Đã tải Poster TMDB & trích xuất màu chủ đạo thành công!".into()
                            } else {
                                "Fetched TMDB poster & updated adaptive colors!".into()
                            },
                            false,
                        ));
                    }
                    Ok(Err(e)) => s.toast = Some((e, true)),
                    Err(e) => s.toast = Some((e.to_string(), true)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn import_m3u(&mut self, content: &str, cx: &mut Context<Self>) {
        let parsed = parse_m3u_content(content);
        let mut added = 0usize;
        if let Some(db) = &self.db {
            let existing_urls: HashSet<String> = self
                .media_items
                .iter()
                .filter_map(|m| m.stream_url.clone())
                .collect();
            let now_ms = chrono::Utc::now().timestamp_millis();
            for entry in parsed {
                if existing_urls.contains(&entry.url) {
                    continue;
                }
                let item = MediaItem {
                    id: uuid::Uuid::new_v4().to_string(),
                    file_path: None,
                    stream_url: Some(entry.url),
                    media_type: "stream".into(),
                    title: entry.title,
                    artist: entry.group.clone(),
                    album: Some("M3U Online Stream".into()),
                    album_artist: None,
                    genre: entry.group,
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
                    audio_codec: Some("HLS/Stream".into()),
                    container: Some("m3u8".into()),
                    audio_tracks: Vec::new(),
                    subtitle_tracks: Vec::new(),
                    artwork_path: None,
                    dominant_color: None,
                    accent_color: None,
                    lyrics_path: None,
                    resume_position_ms: 0,
                    completed: false,
                    play_count: 0,
                    is_favorite: false,
                    last_played_at: None,
                    added_at: now_ms,
                    file_mtime: None,
                    needs_transcode: false,
                };
                if db.upsert_media_item(&item).is_ok() {
                    added += 1;
                }
            }
            self.media_items = db.get_all_media(None).unwrap_or_default();
            self.insights = db.get_insights().ok();
        }
        self.toast = Some((
            if self.is_vi {
                format!("Đã nhập và lưu {added} kênh trực tuyến M3U mới vào thư viện")
            } else {
                format!("Imported & saved {added} new M3U stream(s) to library")
            },
            false,
        ));
        cx.notify();
    }

    pub fn pick_and_import_m3u_file(&mut self, cx: &mut Context<Self>) {
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let picked = rt
                .spawn(async move {
                    rfd::AsyncFileDialog::new()
                        .add_filter("M3U Playlist", &["m3u", "m3u8"])
                        .pick_file()
                        .await
                        .map(|h| h.path().to_path_buf())
                })
                .await
                .ok()
                .flatten();

            let Some(path) = picked else {
                return;
            };
            let res = read_allowed_text_file(&path, &["m3u", "m3u8"], 10 * 1024 * 1024);
            let _ = this.update(cx, |s, cx| match res {
                Ok(content) => s.import_m3u(&content, cx),
                Err(e) => {
                    s.toast = Some((e, true));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn open_cli_media_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        let Some(db) = self.db.clone() else {
            return;
        };
        let ffmpeg = self.ffmpeg.clone();
        let cache = self.cache_dir.clone();
        let rt = self.rt.clone();

        cx.spawn(async move |this, cx| {
            let indexed = rt
                .spawn_blocking(move || -> Vec<MediaItem> {
                    let Ok(ff_guard) = ffmpeg.read() else {
                        return Vec::new();
                    };
                    let mut out = Vec::new();
                    for path in paths {
                        let path_str = path.to_string_lossy().to_string();
                        let existing_id = db.get_media_id_by_path(&path_str).ok().flatten();
                        if let Some(item) = index_single_file_with_id(
                            &path,
                            &ff_guard,
                            &cache,
                            existing_id.as_deref(),
                        ) && let Ok(saved) = db.upsert_media_item(&item)
                        {
                            out.push(saved);
                        }
                    }
                    out
                })
                .await
                .unwrap_or_default();

            if indexed.is_empty() {
                return;
            }
            let _ = this.update(cx, |s, cx| {
                if let Some(db) = &s.db {
                    s.media_items = db.get_all_media(None).unwrap_or_default();
                    s.insights = db.get_insights().ok();
                }
                let first = indexed[0].clone();
                for item in indexed.into_iter().rev() {
                    if !s.queue.iter().any(|q| q.id == item.id) {
                        s.queue.insert(0, item);
                    }
                }
                s.play_item(first, cx);
            });
        })
        .detach();
    }

    pub fn restart_folder_watcher(&mut self) {
        self.folder_watcher.stop();
        if self.auto_watch_folders
            && let Some(db) = self.db.clone()
        {
            let dirs: Vec<PathBuf> = self
                .folders
                .iter()
                .filter(|f| f.watch_enabled)
                .map(|f| PathBuf::from(&f.path))
                .collect();
            self.folder_watcher =
                FolderWatcher::start(dirs, db, self.ffmpeg.clone(), self.cache_dir.clone());
        } else {
            self.folder_watcher = FolderWatcher::new_inactive();
        }
    }

    pub fn toggle_auto_watch(&mut self, cx: &mut Context<Self>) {
        self.auto_watch_folders = !self.auto_watch_folders;
        self.restart_folder_watcher();
        self.persist_preferences();
        cx.notify();
    }

    pub fn scan_folder_path(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        let Some(db) = self.db.clone() else {
            return;
        };
        if self.scanning {
            return;
        }
        self.scanning = true;
        let ffmpeg = self.ffmpeg.clone();
        let cache = self.cache_dir.clone();
        let rt = self.rt.clone();
        let vi = self.is_vi;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn_blocking(move || -> Result<usize, String> {
                    let path_str = folder.to_string_lossy().into_owned();
                    let _ = db.add_folder(&path_str, "mixed")?;
                    let ff_guard = ffmpeg.read().map_err(|e| e.to_string())?;
                    let mut total = 0usize;
                    let _ = scan_folder_with_progress(
                        &folder,
                        "mixed",
                        &db,
                        &ff_guard,
                        &cache,
                        |ev| {
                            total = ev.added_or_updated;
                        },
                    );
                    Ok(total)
                })
                .await;

            let _ = this.update(cx, |s, cx| {
                s.scanning = false;
                if let Some(db) = &s.db {
                    s.media_items = db.get_all_media(None).unwrap_or_default();
                    s.folders = db.list_folders().unwrap_or_default();
                    s.insights = db.get_insights().ok();
                    if s.queue.is_empty() {
                        s.queue = s
                            .media_items
                            .iter()
                            .filter(|m| m.media_type != "stream")
                            .take(50)
                            .cloned()
                            .collect();
                    }
                }
                s.restart_folder_watcher();
                match res {
                    Ok(Ok(n)) => {
                        s.toast = Some((
                            if vi {
                                format!("Quét xong thư mục · cập nhật {n} tệp media")
                            } else {
                                format!("Folder scan complete · updated {n} media file(s)")
                            },
                            false,
                        ));
                    }
                    Ok(Err(e)) => s.toast = Some((e, true)),
                    Err(e) => s.toast = Some((e.to_string(), true)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn pick_and_scan_folder(&mut self, cx: &mut Context<Self>) {
        if self.scanning {
            return;
        }
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let picked = rt
                .spawn(async move {
                    rfd::AsyncFileDialog::new()
                        .pick_folder()
                        .await
                        .map(|h| h.path().to_path_buf())
                })
                .await
                .ok()
                .flatten();

            if let Some(folder) = picked {
                let _ = this.update(cx, |s, cx| s.scan_folder_path(folder, cx));
            }
        })
        .detach();
    }

    pub fn rescan_all_folders(&mut self, cx: &mut Context<Self>) {
        let Some(db) = self.db.clone() else {
            return;
        };
        if self.scanning || self.folders.is_empty() {
            return;
        }
        self.scanning = true;
        let folders = self.folders.clone();
        let ffmpeg = self.ffmpeg.clone();
        let cache = self.cache_dir.clone();
        let rt = self.rt.clone();
        let vi = self.is_vi;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn_blocking(move || -> Result<usize, String> {
                    let ff_guard = ffmpeg.read().map_err(|e| e.to_string())?;
                    let mut total = 0usize;
                    for f in folders {
                        let p = PathBuf::from(&f.path);
                        if p.is_dir() {
                            let mut folder_added = 0usize;
                            let _ = scan_folder_with_progress(
                                &p,
                                &f.kind,
                                &db,
                                &ff_guard,
                                &cache,
                                |ev| {
                                    folder_added = ev.added_or_updated;
                                },
                            );
                            total += folder_added;
                        }
                    }
                    Ok(total)
                })
                .await;

            let _ = this.update(cx, |s, cx| {
                s.scanning = false;
                if let Some(db) = &s.db {
                    s.media_items = db.get_all_media(None).unwrap_or_default();
                    s.folders = db.list_folders().unwrap_or_default();
                    s.insights = db.get_insights().ok();
                }
                match res {
                    Ok(Ok(n)) => {
                        s.toast = Some((
                            if vi {
                                format!("Đã quét lại toàn bộ thư viện · cập nhật {n} tệp")
                            } else {
                                format!("Rescanned all folders · updated {n} file(s)")
                            },
                            false,
                        ));
                    }
                    Ok(Err(e)) => s.toast = Some((e, true)),
                    Err(e) => s.toast = Some((e.to_string(), true)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn remove_folder(&mut self, folder_id: &str, cx: &mut Context<Self>) {
        if let Some(db) = self.db.clone()
            && let Ok((_path, removed_items)) = db.remove_folder(folder_id)
        {
            let removed_ids: HashSet<String> = removed_items
                .iter()
                .map(|(id, _)| id.clone())
                .collect();
            for (mid, art) in &removed_items {
                cleanup_cached_media_files(&self.cache_dir, mid, art.as_deref());
            }
            self.queue.retain(|q| !removed_ids.contains(&q.id));
            if self
                .current_item
                .as_ref()
                .is_some_and(|c| removed_ids.contains(&c.id))
            {
                self.pause(cx);
                self.stream_loaded = false;
                self.audio_engine.stop();
                self.video_engine.clear_surface();
                self.current_item = None;
                self.current_art = None;
                self.current_art_vinyl = None;
                self.cinema_poster = None;
                self.position_ms = 0;
                self.sync_smtc_playback();
            }
            self.folders = db.list_folders().unwrap_or_default();
            self.media_items = db.get_all_media(None).unwrap_or_default();
            self.playlists = db.list_playlists().unwrap_or_default();
            self.insights = db.get_insights().ok();
            self.restart_folder_watcher();
            cx.notify();
        }
    }

    pub fn pick_custom_ffmpeg(&mut self, cx: &mut Context<Self>) {
        let rt = self.rt.clone();
        let vi = self.is_vi;
        cx.spawn(async move |this, cx| {
            let picked = rt
                .spawn(async move {
                    rfd::AsyncFileDialog::new()
                        .add_filter("FFmpeg Executable", &["exe"])
                        .pick_file()
                        .await
                        .map(|h| h.path().to_string_lossy().to_string())
                })
                .await
                .ok()
                .flatten();

            let Some(path) = picked else {
                return;
            };
            let detected = FfmpegToolkit::detect(Some(&path));
            let _ = this.update(cx, |s, cx| {
                let ok = detected.available;
                if let Ok(mut guard) = s.ffmpeg.write() {
                    *guard = detected;
                }
                s.custom_ffmpeg_path = Some(path.clone());
                s.persist_preferences();
                s.toast = Some((
                    if ok {
                        if vi {
                            format!("Đã kết nối FFmpeg tùy chỉnh: {path}")
                        } else {
                            format!("Connected custom FFmpeg: {path}")
                        }
                    } else if vi {
                        "Tệp đã chọn không phải FFmpeg hợp lệ.".into()
                    } else {
                        "Selected binary is not a valid FFmpeg executable.".into()
                    },
                    !ok,
                ));
                cx.notify();
            });
        })
        .detach();
    }

    pub fn reset_custom_ffmpeg(&mut self, cx: &mut Context<Self>) {
        self.custom_ffmpeg_path = None;
        let detected = FfmpegToolkit::detect(None);
        if let Ok(mut guard) = self.ffmpeg.write() {
            *guard = detected;
        }
        self.persist_preferences();
        cx.notify();
    }

    pub fn trigger_update_check(&mut self, cx: &mut Context<Self>) {
        if self.update_busy {
            return;
        }
        let vi = self.is_vi;
        self.update_busy = true;
        self.update_status = Some(if vi {
            "Đang kiểm tra phát hành mới (Ed25519)...".into()
        } else {
            "Checking GitHub Releases (Ed25519)...".into()
        });
        let rt = self.rt.clone();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn(async move { check_for_updates(APP_VERSION).await })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.update_busy = false;
                match res {
                    Ok(Ok(info)) => {
                        let msg = if info.available {
                            if vi {
                                format!(
                                    "Có bản mới v{} (hiện tại v{})",
                                    info.latest_version.as_deref().unwrap_or("?"),
                                    info.current_version
                                )
                            } else {
                                format!(
                                    "Update available: v{} (current v{})",
                                    info.latest_version.as_deref().unwrap_or("?"),
                                    info.current_version
                                )
                            }
                        } else if vi {
                            format!("MinPlayer v{} đang là phiên bản mới nhất!", info.current_version)
                        } else {
                            format!("MinPlayer v{} is up to date!", info.current_version)
                        };
                        s.update_status = Some(msg.clone());
                        s.update_check = Some(info);
                        s.toast = Some((msg, false));
                    }
                    Ok(Err(e)) => {
                        s.update_status = Some(e.clone());
                        s.toast = Some((e, true));
                    }
                    Err(e) => s.update_status = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn trigger_update_install(&mut self, cx: &mut Context<Self>) {
        if self.update_busy {
            return;
        }
        let vi = self.is_vi;
        self.update_busy = true;
        self.update_status = Some(if vi {
            "Đang tải bộ cài & xác thực chữ ký Ed25519...".into()
        } else {
            "Downloading installer & verifying Ed25519 signature...".into()
        });
        let rt = self.rt.clone();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn(async move { download_and_install_update(APP_VERSION).await })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.update_busy = false;
                match res {
                    Ok(Ok(true)) => {
                        s.audio_engine.stop();
                        s.video_engine.stop();
                        s.update_status = Some(if vi {
                            "Đã khởi chạy bộ cài cập nhật!".into()
                        } else {
                            "Update installer launched!".into()
                        });
                    }
                    Ok(Ok(false)) => {
                        s.update_status = Some(if vi {
                            "Không có bản cài mới.".into()
                        } else {
                            "No newer release available.".into()
                        });
                    }
                    Ok(Err(e)) => {
                        s.update_status = Some(e.clone());
                        s.toast = Some((e, true));
                    }
                    Err(e) => s.update_status = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn sync_window_backdrop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.backdrop_status =
            minstudio_gpui::apply_window_backdrop(self.theme_mode, self.backdrop_pref, window);
        let t = self.theme();
        minstudio_gpui::apply_gpui_theme(&t, Some(window), cx);
        self.persist_preferences();
        cx.notify();
    }
}

fn load_art_pair_from_path(path: &str) -> (Option<Arc<RenderImage>>, Option<VinylArtBuffer>) {
    let Ok(dyn_img) = image::open(path) else {
        return (None, None);
    };
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let render_img = rgba_to_render_image(w, h, rgba.into_raw());

    let thumb = dyn_img
        .resize_to_fill(128, 128, image::imageops::FilterType::Triangle)
        .to_rgba8();
    let (tw, th) = thumb.dimensions();
    let vinyl = Some(VinylArtBuffer {
        width: tw,
        height: th,
        rgba: thumb.into_raw(),
    });
    (render_img, vinyl)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_7_tabs_and_6_eq_presets_present() {
        assert_eq!(PlayerTab::ALL.len(), 7);
        assert_eq!(EqPreset::ALL.len(), 6);
        assert_eq!(EQ_FREQUENCIES.len(), 10);
    }

    #[test]
    fn format_ms_handles_hours_and_minutes() {
        assert_eq!(format_ms(134_000), "02:14");
        assert_eq!(format_ms(3_725_000), "01:02:05");
    }

    #[test]
    fn queue_navigation_respects_repeat_off_all_one_and_shuffle() {
        assert_eq!(
            resolve_next_queue_index(3, Some(2), RepeatMode::Off, false, false, 42),
            None
        );
        assert_eq!(
            resolve_next_queue_index(3, Some(2), RepeatMode::All, false, false, 42),
            Some(0)
        );
        assert_eq!(
            resolve_next_queue_index(3, Some(1), RepeatMode::One, false, false, 42),
            Some(1)
        );
        for seed in 0..20 {
            let picked = resolve_next_queue_index(5, Some(2), RepeatMode::Off, true, false, seed)
                .expect("shuffle picks a track");
            assert_ne!(picked, 2);
            assert!(picked < 5);
        }
    }

    #[test]
    fn app_preferences_phase3_roundtrip_and_clamping() {
        let prefs = AppPreferences {
            theme_mode: "obsidian".into(),
            backdrop_pref: "mica".into(),
            mood: Some("Velvet".into()),
            is_vi: false,
            volume: 2.5,
            muted: true,
            shuffle: true,
            repeat: RepeatMode::All,
            playback_speed: 9.0,
            eq_enabled: false,
            eq_preset: EqPreset::DeepBass,
            eq_gains_db: [20.0; 10],
            eq_preamp_db: -30.0,
            custom_ffmpeg_path: Some(r"C:\ffmpeg\bin\ffmpeg.exe".into()),
            cinema_quality: CinemaQuality::FullHd1080,
            subtitle_style: SubtitleStyleConfig {
                font_size_px: 80.0,
                bg_opacity: 5.0,
                color: SubtitleColorPreset::CinemaGold,
                position: SubtitlePosition::Top,
            },
            tmdb_api_key: Some("demo_tmdb_key".into()),
            auto_watch_folders: false,
        };
        let parsed = AppPreferences::from_json(&prefs.to_json());
        assert_eq!(parsed.cinema_quality, CinemaQuality::FullHd1080);
        assert!((parsed.subtitle_style.font_size_px - 28.0).abs() < 1e-5);
        assert!((parsed.subtitle_style.bg_opacity - 0.96).abs() < 1e-5);
        assert_eq!(parsed.subtitle_style.color, SubtitleColorPreset::CinemaGold);
        assert_eq!(parsed.subtitle_style.position, SubtitlePosition::Top);
        assert_eq!(parsed.tmdb_api_key.as_deref(), Some("demo_tmdb_key"));
        assert!(!parsed.auto_watch_folders);
    }

    #[test]
    fn filter_cli_media_paths_accepts_media_and_rejects_flags_and_non_media() {
        let tmp = std::env::temp_dir().join(format!(
            "minplayer_cli_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let flac = tmp.join("song.flac");
        let txt = tmp.join("notes.txt");
        std::fs::write(&flac, b"fake").unwrap();
        std::fs::write(&txt, b"hello").unwrap();

        let filtered = filter_cli_media_paths(vec![
            "--smoke-test".into(),
            flac.to_string_lossy().to_string(),
            txt.to_string_lossy().to_string(),
            tmp.join("missing.mp3").to_string_lossy().to_string(),
        ]);
        assert_eq!(filtered, vec![flac]);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn classify_dropped_paths_separates_folders_media_subtitles_and_m3u() {
        let tmp = std::env::temp_dir().join(format!(
            "minplayer_drop_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let sub_dir = tmp.join("Album");
        std::fs::create_dir_all(&sub_dir).unwrap();
        let mp3 = tmp.join("track.mp3");
        let srt = tmp.join("movie.srt");
        let m3u = tmp.join("radio.m3u8");
        let txt = tmp.join("readme.txt");
        std::fs::write(&mp3, b"x").unwrap();
        std::fs::write(&srt, b"x").unwrap();
        std::fs::write(&m3u, b"x").unwrap();
        std::fs::write(&txt, b"x").unwrap();

        let summary = classify_dropped_paths(&[
            sub_dir.clone(),
            mp3.clone(),
            srt.clone(),
            m3u.clone(),
            txt,
        ]);
        assert_eq!(summary.folders, vec![sub_dir]);
        assert_eq!(summary.media_files, vec![mp3]);
        assert_eq!(summary.subtitle_files, vec![srt]);
        assert_eq!(summary.m3u_files, vec![m3u]);
        assert_eq!(EqPreset::Custom.label(), "Custom");

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
