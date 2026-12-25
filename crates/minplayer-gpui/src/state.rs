//! Shared reactive GPUI `PlayerStore` entity driving BOTH the Main Window and the Floating Mini-Player.
//!
//! Powered by MinPlayer v4 Phase 3 In-Process Native Engines:
//! - Pure Rust WASAPI Render (`AudioEngine`) + 0ms Realtime 10-Band Biquad EQ + Direct FFT Tap
//! - In-App Cinema Pro GPUI Video Canvas (`VideoEngine`) synced to Audio Master Clock + Real Storyboard
//! - Windows 11 SMTC (`SmtcController`), Smart Playlists, TMDB Posters & `notify` v9 Folder Watcher

use crate::engine::audio_engine::{AudioEngine, AudioEngineEvent};
use crate::engine::folder_watcher::FolderWatcher;
use crate::engine::smtc::{SmtcCommand, SmtcController, SmtcMetadata};
use crate::engine::video_engine::{
    BurnInSubtitle, CinemaAspectRatio, CinemaQuality, PicturePreset, PictureSettings,
    VideoDecodeParams, VideoEngine, slice_storyboard_thumbnails,
};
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
use minplayer_core::models::{
    ChapterInfo, InsightsData, LibraryFolder, MediaItem, PlayHistoryEntry, Playlist,
    ScanProgressEvent,
};
use minplayer_core::online::{fetch_tmdb_metadata, lookup_lyrics, parse_m3u_content};
use minplayer_core::paths::AppPaths;
use minplayer_core::smart_playlist::{SmartPlaylistRule, evaluate_smart_playlist};
use minplayer_core::updater::{
    UpdateCheckResult, check_for_updates, cleanup_old_temp_installers, download_and_install_update,
};
use minstudio_gpui::{
    AetherTheme, AppId, BackdropPreference, BackdropStatus, MoodId, ThemeMode,
    gpui_kit::{Context, RenderImage, Window},
    rgba_to_render_image,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex, RwLock,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;

pub const APP_PREFS_SETTINGS_KEY: &str = "app_preferences_v4";
pub const CINEMA_MEDIA_PREFS_KEY: &str = "cinema_media_prefs_v1";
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
pub enum LibraryGroupMode {
    Tracks,
    Albums,
    Artists,
    Genres,
}

impl LibraryGroupMode {
    pub const ALL: [Self; 4] = [Self::Tracks, Self::Albums, Self::Artists, Self::Genres];

    pub const fn label(self, vi: bool) -> &'static str {
        match (self, vi) {
            (Self::Tracks, true) => "Danh sách",
            (Self::Tracks, false) => "Tracks",
            (Self::Albums, true) => "Album",
            (Self::Albums, false) => "Albums",
            (Self::Artists, true) => "Nghệ sĩ",
            (Self::Artists, false) => "Artists",
            (Self::Genres, true) => "Thể loại",
            (Self::Genres, false) => "Genres",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CinemaDetailTarget {
    Movie(String),
    Series(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum CinemaViewMode {
    #[default]
    Gallery,
    Detail(CinemaDetailTarget),
    Theater,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CinemaGalleryFilter {
    #[default]
    All,
    Movies,
    Series,
    Unwatched,
    Watched,
}

impl CinemaGalleryFilter {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Movies,
        Self::Series,
        Self::Unwatched,
        Self::Watched,
    ];

    pub const fn label(self, vi: bool) -> &'static str {
        match (self, vi) {
            (Self::All, true) => "Tất cả",
            (Self::All, false) => "All",
            (Self::Movies, true) => "Phim lẻ",
            (Self::Movies, false) => "Movies",
            (Self::Series, true) => "Phim bộ",
            (Self::Series, false) => "Series",
            (Self::Unwatched, true) => "Chưa xem",
            (Self::Unwatched, false) => "Unwatched",
            (Self::Watched, true) => "Đã xem",
            (Self::Watched, false) => "Watched",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CinemaPopover {
    #[default]
    None,
    Audio,
    Subtitles,
    Picture,
    SpeedAb,
    Drawer,
}

/// Remembered per-movie or per-series track & delay selections stored in SQLite.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CinemaMediaPref {
    pub audio_track: usize,
    pub primary_sub: Option<usize>,
    pub secondary_sub: Option<usize>,
    pub sub_offset_ms: i64,
    pub audio_delay_ms: i64,
    pub burn_in_enabled: bool,
}

/// Transient center-screen OSD feedback inside Theater Stage (Play/Pause, Volume, Seek, Chapter, etc.).
#[derive(Debug, Clone)]
pub struct CinemaOsd {
    pub icon: String,
    pub text: String,
    pub expires_at: Instant,
}

/// Netflix/Infuse-style Auto-Next Episode countdown card for Series playback.
#[derive(Debug, Clone)]
pub struct AutoNextState {
    pub next_item: MediaItem,
    pub remaining_secs: u32,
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

/// 10-Band Audiophile Graphic Equalizer (`32Hz..16kHz`) with 9 curated presets.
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
    Electronic,
    Cinema,
    Acoustic,
    RockArena,
    ClassicalHall,
    Custom,
}

impl EqPreset {
    pub const ALL: [Self; 9] = [
        Self::BorealisHiFi,
        Self::Flat,
        Self::DeepBass,
        Self::VocalAir,
        Self::Electronic,
        Self::Cinema,
        Self::Acoustic,
        Self::RockArena,
        Self::ClassicalHall,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Flat => "Flat",
            Self::BorealisHiFi => "Borealis Hi-Fi",
            Self::DeepBass => "Sub Bass",
            Self::VocalAir => "Vocal Air",
            Self::Electronic => "EDM",
            Self::Cinema => "Cinema",
            Self::Acoustic => "Acoustic",
            Self::RockArena => "Rock",
            Self::ClassicalHall => "Classical",
            Self::Custom => "Custom",
        }
    }

    pub const fn gains_db(self) -> [f32; 10] {
        match self {
            Self::Flat | Self::Custom => [0.0; 10],
            Self::BorealisHiFi => [3.2, 2.4, 0.8, -0.4, 0.0, 1.2, 2.4, 3.0, 3.8, 2.8],
            Self::DeepBass => [6.5, 5.2, 3.4, 1.2, -0.5, -0.8, 0.0, 0.8, 1.2, 0.5],
            Self::VocalAir => [-2.0, -1.0, 0.5, 2.2, 3.6, 4.0, 3.2, 2.0, 1.4, 1.0],
            Self::Electronic => [5.0, 4.5, 2.0, 0.0, -1.5, 1.0, 2.5, 4.0, 5.0, 4.5],
            Self::Cinema => [4.8, 3.5, 1.5, 0.0, 1.8, 2.4, 1.6, 2.2, 3.0, 2.0],
            Self::Acoustic => [2.2, 1.6, 1.0, 0.4, 1.4, 1.8, 2.4, 2.6, 2.0, 1.4],
            Self::RockArena => [4.0, 3.0, 1.0, -1.0, -1.5, 1.5, 3.5, 4.5, 4.0, 3.0],
            Self::ClassicalHall => [1.0, 1.5, 1.0, 0.0, 0.0, 0.5, 1.5, 2.5, 3.5, 4.0],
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SubtitleRenderMode {
    #[default]
    CinemaOutline,
    GlassPill,
}

impl SubtitleRenderMode {
    pub const fn toggle(self) -> Self {
        match self {
            Self::CinemaOutline => Self::GlassPill,
            Self::GlassPill => Self::CinemaOutline,
        }
    }

    pub const fn label(self, vi: bool) -> &'static str {
        match (self, vi) {
            (Self::CinemaOutline, true) => "Viền rạp",
            (Self::CinemaOutline, false) => "Cinema Outline",
            (Self::GlassPill, true) => "Hộp kính",
            (Self::GlassPill, false) => "Glass Pill",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubtitleStyleConfig {
    pub font_size_px: f32,
    pub bg_opacity: f32,
    pub color: SubtitleColorPreset,
    pub secondary_color: SubtitleColorPreset,
    pub position: SubtitlePosition,
    pub render_mode: SubtitleRenderMode,
}

impl Default for SubtitleStyleConfig {
    fn default() -> Self {
        Self {
            font_size_px: 19.0,
            bg_opacity: 0.72,
            color: SubtitleColorPreset::PearlWhite,
            secondary_color: SubtitleColorPreset::CinemaGold,
            position: SubtitlePosition::Bottom,
            render_mode: SubtitleRenderMode::CinemaOutline,
        }
    }
}

impl SubtitleStyleConfig {
    pub fn clamped(mut self) -> Self {
        self.font_size_px = self.font_size_px.clamp(12.0, 32.0);
        self.bg_opacity = self.bg_opacity.clamp(0.0, 0.96);
        self
    }

    pub fn cycle_font_size(&mut self) {
        self.font_size_px = match self.font_size_px as i32 {
            ..=14 => 17.0,
            15..=18 => 21.0,
            19..=22 => 25.0,
            23..=26 => 29.0,
            _ => 14.0,
        };
    }

    pub fn cycle_bg_opacity(&mut self) {
        self.bg_opacity = if self.bg_opacity < 0.2 {
            0.52
        } else if self.bg_opacity < 0.65 {
            0.72
        } else if self.bg_opacity < 0.85 {
            0.90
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
    pub stereo_balance: f32,
    pub night_mode: bool,
    pub crossfade_secs: u32,
    pub custom_ffmpeg_path: Option<String>,
    pub cinema_quality: CinemaQuality,
    pub cinema_aspect: CinemaAspectRatio,
    pub cinema_hdr_tonemap: bool,
    pub cinema_picture: PictureSettings,
    pub cinema_show_remaining_time: bool,
    pub cinema_sidebar_collapsed: bool,
    pub subtitle_style: SubtitleStyleConfig,
    pub tmdb_api_key: Option<String>,
    pub auto_watch_folders: bool,
    pub minimize_to_tray: bool,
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
            stereo_balance: 0.0,
            night_mode: false,
            crossfade_secs: 0,
            custom_ffmpeg_path: None,
            cinema_quality: CinemaQuality::FullHd1080,
            cinema_aspect: CinemaAspectRatio::Auto,
            cinema_hdr_tonemap: true,
            cinema_picture: PictureSettings::default(),
            cinema_show_remaining_time: false,
            cinema_sidebar_collapsed: false,
            subtitle_style: SubtitleStyleConfig::default(),
            tmdb_api_key: None,
            auto_watch_folders: true,
            minimize_to_tray: false,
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
                p.volume = p.volume.clamp(0.0, 2.0);
                p.playback_speed = p.playback_speed.clamp(0.5, 2.0);
                p.eq_preamp_db = p.eq_preamp_db.clamp(-12.0, 12.0);
                p.stereo_balance = p.stereo_balance.clamp(-1.0, 1.0);
                p.crossfade_secs = p.crossfade_secs.min(12);
                for g in &mut p.eq_gains_db {
                    *g = g.clamp(-12.0, 12.0);
                }
                p.cinema_picture.clamp_all();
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
    pub lrc_files: Vec<PathBuf>,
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
        } else if low == "lrc" {
            out.lrc_files.push(p.clone());
        } else if matches!(low.as_str(), "m3u" | "m3u8") {
            out.m3u_files.push(p.clone());
        }
    }
    out
}

/// Heuristic to detect whether an online M3U stream URL carries video (IPTV/HLS/MP4/TS).
pub fn is_likely_video_stream(url: &str, group: Option<&str>) -> bool {
    let low = url.to_ascii_lowercase();
    let path_part = low.split('?').next().unwrap_or(&low);
    if path_part.ends_with(".mp4")
        || path_part.ends_with(".mkv")
        || path_part.ends_with(".webm")
        || path_part.ends_with(".ts")
        || path_part.ends_with(".m3u8")
    {
        return true;
    }
    if let Some(g) = group {
        let gl = g.to_ascii_lowercase();
        if gl.contains("tv") || gl.contains("movie") || gl.contains("cinema") || gl.contains("video")
        {
            return true;
        }
    }
    false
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
    stream_video_active: bool,
    pending_seek_at: Option<Instant>,
    retired_ui_images: Vec<Arc<RenderImage>>,
    art_thumb_cache: HashMap<String, Arc<RenderImage>>,
    poster_card_cache: HashMap<String, Arc<RenderImage>>,
    backdrop_cache: HashMap<String, Arc<RenderImage>>,
    cinema_media_prefs: HashMap<String, CinemaMediaPref>,
    last_tick_at: Instant,
    last_smtc_timeline_at: Instant,
    session_listened_ms: i64,
    current_play_counted: bool,
    preloaded_next_item: Option<MediaItem>,
    subtitle_cancel: Arc<AtomicBool>,
    secondary_subtitle_cancel: Arc<AtomicBool>,
    storyboard_cancel: Arc<AtomicBool>,
    auto_next_dismissed_for: Option<String>,
    scan_progress_rx: Option<mpsc::Receiver<ScanProgressEvent>>,
    pending_scan_folders: Vec<PathBuf>,
    shuffle_history: Vec<String>,
    shuffle_counter: u64,
    pub pending_seed_folder: Option<PathBuf>,
    pub pending_quit_for_update: bool,

    // Theme & i18n
    pub theme_mode: ThemeMode,
    pub backdrop_pref: BackdropPreference,
    pub backdrop_status: BackdropStatus,
    pub backdrop_revision: u64,
    pub mood: Option<MoodId>,
    pub is_vi: bool,
    pub minimize_to_tray: bool,

    // Navigation, Library Filter & overlays
    pub active_tab: PlayerTab,
    pub library_filter: LibraryFilter,
    pub library_group_mode: LibraryGroupMode,
    pub selected_group: Option<String>,
    pub cinema_view_mode: CinemaViewMode,
    pub cinema_gallery_filter: CinemaGalleryFilter,
    pub cinema_detail_season: Option<i32>,
    pub cinema_popover: CinemaPopover,
    pub cinema_sidebar_collapsed: bool,
    pub cinema_hover_ratio: Option<f32>,
    pub cinema_show_remaining_time: bool,
    pub cinema_osd: Option<CinemaOsd>,
    pub cinema_auto_next: Option<AutoNextState>,
    pub tmdb_sync_progress: Option<(usize, usize)>,
    pub selected_playlist_id: Option<String>,
    pub renaming_playlist_id: Option<String>,
    pub editing_smart_playlist_id: Option<String>,
    pub smart_builder_open: bool,
    pub smart_draft: SmartPlaylistRule,
    pub companion_open: bool,
    pub companion_tab: CompanionTab,
    pub full_stage_mode: bool,
    pub cinema_fullscreen: bool,
    pub cinema_hud_last_active: Instant,
    pub sleep_modal_open: bool,
    pub command_palette_open: bool,
    pub cmd_selected_idx: usize,
    pub mini_player_open: bool,
    pub mini_topmost: bool,

    // Library, Playlists, Streams, Insights, TMDB & Auto-Watch
    pub media_items: Vec<MediaItem>,
    pub folders: Vec<LibraryFolder>,
    pub playlists: Vec<Playlist>,
    pub play_history: Vec<PlayHistoryEntry>,
    pub insights: Option<InsightsData>,
    pub scanning: bool,
    pub scan_progress: Option<ScanProgressEvent>,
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
    pub stereo_balance: f32,
    pub night_mode: bool,
    pub crossfade_secs: u32,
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
    pub lyric_offset_ms: i64,

    // Cinema Pro (Native GPUI Video, 60fps, HDR Tone-Map, 0ms Grading, Dual Subtitles, Burn-In, Chapters, 16-Frame Storyboard)
    pub cinema_quality: CinemaQuality,
    pub cinema_aspect: CinemaAspectRatio,
    pub cinema_hdr_tonemap: bool,
    pub cinema_picture: PictureSettings,
    pub selected_audio_track: usize,
    pub audio_delay_ms: i64,
    pub selected_subtitle_track: Option<usize>,
    pub secondary_subtitle_track: Option<usize>,
    pub subtitle_burn_in: bool,
    pub subtitle_loading: bool,
    pub external_subtitle_name: Option<String>,
    pub external_subtitle_path: Option<PathBuf>,
    pub secondary_external_subtitle_name: Option<String>,
    pub subtitle_cues: Vec<SubtitleCue>,
    pub secondary_subtitle_cues: Vec<SubtitleCue>,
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
    toast_expires_at: Option<Instant>,
}

impl Drop for PlayerStore {
    fn drop(&mut self) {
        self.subtitle_cancel.store(true, Ordering::Relaxed);
        self.secondary_subtitle_cancel.store(true, Ordering::Relaxed);
        self.storyboard_cancel.store(true, Ordering::Relaxed);
        self.flush_listening_session(false);
        self.audio_engine.stop();
        self.video_engine.stop();
        self.folder_watcher.stop();
    }
}

impl PlayerStore {
    pub fn new() -> Self {
        cleanup_old_temp_installers();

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

        let (
            db,
            media_items,
            folders,
            playlists,
            play_history,
            insights,
            viz_config,
            mut prefs,
            mut toast,
        ) = match Database::open(&paths.db_path) {
            Ok(db) => {
                let items = db.get_all_media(None).unwrap_or_default();
                let folders = db.list_folders().unwrap_or_default();
                let playlists = db.list_playlists().unwrap_or_default();
                let play_history = db.get_play_history(30).unwrap_or_default();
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
                    play_history,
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
        audio_engine
            .control
            .set_balance_night(prefs.stereo_balance, prefs.night_mode);
        audio_engine
            .control
            .set_crossfade_secs(prefs.crossfade_secs);

        let folder_watcher = if prefs.auto_watch_folders
            && let Some(ref db_ref) = db
        {
            let watch_dirs: Vec<(PathBuf, String)> = folders
                .iter()
                .filter(|f| f.watch_enabled)
                .map(|f| (PathBuf::from(&f.path), f.kind.clone()))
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

        let now = Instant::now();
        let toast_expires_at = toast.as_ref().map(|_| now + Duration::from_millis(5000));

        let cinema_media_prefs: HashMap<String, CinemaMediaPref> = db
            .as_ref()
            .and_then(|d| d.get_setting(CINEMA_MEDIA_PREFS_KEY).ok().flatten())
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        let video_engine = VideoEngine::new();
        video_engine.set_picture_settings(prefs.cinema_picture);

        Self {
            rt,
            paths,
            db,
            ffmpeg,
            custom_ffmpeg_path: prefs.custom_ffmpeg_path,
            cache_dir,
            audio_engine,
            video_engine,
            smtc: SmtcController::new(),
            folder_watcher,
            stream_loaded: false,
            silent_video_clock: false,
            stream_video_active: false,
            pending_seek_at: None,
            retired_ui_images: Vec::new(),
            art_thumb_cache: HashMap::new(),
            poster_card_cache: HashMap::new(),
            backdrop_cache: HashMap::new(),
            cinema_media_prefs,
            last_tick_at: now,
            last_smtc_timeline_at: now,
            session_listened_ms: 0,
            current_play_counted: false,
            preloaded_next_item: None,
            subtitle_cancel: Arc::new(AtomicBool::new(false)),
            secondary_subtitle_cancel: Arc::new(AtomicBool::new(false)),
            storyboard_cancel: Arc::new(AtomicBool::new(false)),
            auto_next_dismissed_for: None,
            scan_progress_rx: None,
            pending_scan_folders: Vec::new(),
            shuffle_history: Vec::new(),
            shuffle_counter: 1,
            pending_seed_folder,
            pending_quit_for_update: false,
            theme_mode,
            backdrop_pref,
            backdrop_status: BackdropStatus::AcrylicActive,
            backdrop_revision: 1,
            mood,
            is_vi: prefs.is_vi,
            minimize_to_tray: prefs.minimize_to_tray,
            active_tab: if media_items.is_empty() {
                PlayerTab::Home
            } else {
                PlayerTab::Music
            },
            library_filter: LibraryFilter::All,
            library_group_mode: LibraryGroupMode::Tracks,
            selected_group: None,
            cinema_view_mode: CinemaViewMode::Gallery,
            cinema_gallery_filter: CinemaGalleryFilter::All,
            cinema_detail_season: None,
            cinema_popover: CinemaPopover::None,
            cinema_sidebar_collapsed: prefs.cinema_sidebar_collapsed,
            cinema_hover_ratio: None,
            cinema_show_remaining_time: prefs.cinema_show_remaining_time,
            cinema_osd: None,
            cinema_auto_next: None,
            tmdb_sync_progress: None,
            selected_playlist_id,
            renaming_playlist_id: None,
            editing_smart_playlist_id: None,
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
            cinema_hud_last_active: now,
            sleep_modal_open: false,
            command_palette_open: false,
            cmd_selected_idx: 0,
            mini_player_open: false,
            mini_topmost: true,
            media_items,
            folders,
            playlists,
            play_history,
            insights,
            scanning: false,
            scan_progress: None,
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
            stereo_balance: prefs.stereo_balance,
            night_mode: prefs.night_mode,
            crossfade_secs: prefs.crossfade_secs,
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
            lyric_offset_ms: 0,
            cinema_quality: prefs.cinema_quality,
            cinema_aspect: prefs.cinema_aspect,
            cinema_hdr_tonemap: prefs.cinema_hdr_tonemap,
            cinema_picture: prefs.cinema_picture,
            selected_audio_track: 0,
            audio_delay_ms: 0,
            selected_subtitle_track: None,
            secondary_subtitle_track: None,
            subtitle_burn_in: false,
            subtitle_loading: false,
            external_subtitle_name: None,
            external_subtitle_path: None,
            secondary_external_subtitle_name: None,
            subtitle_cues: Vec::new(),
            secondary_subtitle_cues: Vec::new(),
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
            toast_expires_at,
        }
    }

    pub fn set_toast(&mut self, msg: impl Into<String>, is_err: bool) {
        self.toast = Some((msg.into(), is_err));
        self.toast_expires_at = Some(Instant::now() + Duration::from_millis(4500));
    }

    pub fn clear_toast(&mut self) {
        self.toast = None;
        self.toast_expires_at = None;
    }

    pub fn wake_cinema_hud(&mut self) {
        self.cinema_hud_last_active = Instant::now();
    }

    pub fn is_cinema_theater_active(&self) -> bool {
        self.cinema_fullscreen
            || (self.active_tab == PlayerTab::Cinema
                && self.cinema_view_mode == CinemaViewMode::Theater)
    }

    pub fn is_cinema_hud_visible(&self) -> bool {
        !self.is_playing
            || !self.video_engine.active
            || self.cinema_popover != CinemaPopover::None
            || self.cinema_hover_ratio.is_some()
            || self.cinema_hud_last_active.elapsed() < Duration::from_millis(3200)
    }

    pub fn show_cinema_osd(&mut self, icon: &str, text: impl Into<String>) {
        self.cinema_osd = Some(CinemaOsd {
            icon: icon.into(),
            text: text.into(),
            expires_at: Instant::now() + Duration::from_millis(1600),
        });
    }

    /// Lazily loads & caches a compact 48×48 library artwork thumbnail (bounded to 96 entries).
    pub fn get_or_load_thumb(&mut self, media_id: &str, art_path: &str) -> Option<Arc<RenderImage>> {
        if let Some(existing) = self.art_thumb_cache.get(media_id) {
            return Some(existing.clone());
        }
        if self.art_thumb_cache.len() >= 96 {
            for (_, old) in self.art_thumb_cache.drain() {
                self.retired_ui_images.push(old);
            }
        }
        let img = load_small_thumb_from_path(art_path)?;
        self.art_thumb_cache.insert(media_id.to_string(), img.clone());
        Some(img)
    }

    /// Lazily loads & caches a crisp 240×360 2:3 Cinema Poster card image (bounded to 64 entries).
    pub fn get_or_load_poster_card(
        &mut self,
        cache_key: &str,
        art_path: &str,
    ) -> Option<Arc<RenderImage>> {
        if let Some(existing) = self.poster_card_cache.get(cache_key) {
            return Some(existing.clone());
        }
        if self.poster_card_cache.len() >= 64 {
            for (_, old) in self.poster_card_cache.drain() {
                self.retired_ui_images.push(old);
            }
        }
        let img = load_resized_image_from_path(art_path, 240, 360)?;
        self.poster_card_cache
            .insert(cache_key.to_string(), img.clone());
        Some(img)
    }

    /// Lazily loads & caches a crisp 640×360 16:9 Cinema Backdrop / Episode thumbnail (bounded to 24 entries).
    pub fn get_or_load_backdrop(
        &mut self,
        cache_key: &str,
        img_path: &str,
    ) -> Option<Arc<RenderImage>> {
        if let Some(existing) = self.backdrop_cache.get(cache_key) {
            return Some(existing.clone());
        }
        if self.backdrop_cache.len() >= 24 {
            for (_, old) in self.backdrop_cache.drain() {
                self.retired_ui_images.push(old);
            }
        }
        let img = load_resized_image_from_path(img_path, 640, 360)?;
        self.backdrop_cache
            .insert(cache_key.to_string(), img.clone());
        Some(img)
    }

    fn invalidate_media_image_caches(&mut self, media_id: &str) {
        if let Some(old) = self.art_thumb_cache.remove(media_id) {
            self.retired_ui_images.push(old);
        }
        let keys_p: Vec<String> = self
            .poster_card_cache
            .keys()
            .filter(|k| k.contains(media_id))
            .cloned()
            .collect();
        for k in keys_p {
            if let Some(old) = self.poster_card_cache.remove(&k) {
                self.retired_ui_images.push(old);
            }
        }
        let keys_b: Vec<String> = self
            .backdrop_cache
            .keys()
            .filter(|k| k.contains(media_id))
            .cloned()
            .collect();
        for k in keys_b {
            if let Some(old) = self.backdrop_cache.remove(&k) {
                self.retired_ui_images.push(old);
            }
        }
    }

    fn cinema_pref_key_for(item: &MediaItem) -> String {
        if let Some(ref series) = item.series_name {
            format!("series:{}", series.to_lowercase())
        } else {
            format!("item:{}", item.id)
        }
    }

    fn save_current_cinema_media_pref(&mut self) {
        let Some(cur) = self.current_item.as_ref() else {
            return;
        };
        if cur.media_type != "video" {
            return;
        }
        let key = Self::cinema_pref_key_for(cur);
        self.cinema_media_prefs.insert(
            key,
            CinemaMediaPref {
                audio_track: self.selected_audio_track,
                primary_sub: self.selected_subtitle_track,
                secondary_sub: self.secondary_subtitle_track,
                sub_offset_ms: self.subtitle_offset_ms,
                audio_delay_ms: self.audio_delay_ms,
                burn_in_enabled: self.subtitle_burn_in,
            },
        );
        if let Some(db) = &self.db
            && let Ok(json) = serde_json::to_string(&self.cinema_media_prefs)
        {
            let _ = db.set_setting(CINEMA_MEDIA_PREFS_KEY, &json);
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
                stereo_balance: self.stereo_balance,
                night_mode: self.night_mode,
                crossfade_secs: self.crossfade_secs,
                custom_ffmpeg_path: self.custom_ffmpeg_path.clone(),
                cinema_quality: self.cinema_quality,
                cinema_aspect: self.cinema_aspect,
                cinema_hdr_tonemap: self.cinema_hdr_tonemap,
                cinema_picture: self.cinema_picture,
                cinema_show_remaining_time: self.cinema_show_remaining_time,
                cinema_sidebar_collapsed: self.cinema_sidebar_collapsed,
                subtitle_style: self.subtitle_style,
                tmdb_api_key: self.tmdb_api_key.clone(),
                auto_watch_folders: self.auto_watch_folders,
                minimize_to_tray: self.minimize_to_tray,
            };
            let _ = db.set_setting(APP_PREFS_SETTINGS_KEY, &prefs.to_json());
        }
    }

    /// 60 FPS main tick: syncs Audio Master Clock, Video Canvas frames, Visualizer FFT, SMTC & Folder Watcher.
    /// Returns `true` only when UI state actually changed so idle tabs consume near-zero CPU/GPU.
    pub fn tick_frame(&mut self, cx: &mut Context<Self>) -> bool {
        let now = Instant::now();
        let real_dt_ms = now
            .duration_since(self.last_tick_at)
            .as_millis()
            .clamp(1, 250) as i64;
        self.last_tick_at = now;
        let dt_secs = (real_dt_ms as f32 / 1000.0).clamp(0.004, 0.05);
        let mut dirty = false;

        // 0. Auto-dismiss expired toast banners, Cinema OSD & drain live folder scan progress
        if let Some(exp) = self.toast_expires_at
            && now >= exp
        {
            self.toast = None;
            self.toast_expires_at = None;
            dirty = true;
        }
        if let Some(ref osd) = self.cinema_osd
            && now >= osd.expires_at
        {
            self.cinema_osd = None;
            dirty = true;
        }
        if let Some(ref rx) = self.scan_progress_rx {
            while let Ok(ev) = rx.try_recv() {
                self.scan_progress = if ev.done { None } else { Some(ev) };
                dirty = true;
            }
        }

        // 1. Handle Windows 11 SMTC hardware media key commands
        for cmd in self.smtc.drain_commands() {
            dirty = true;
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
            dirty = true;
            let added: usize = watch_updates.iter().map(|u| u.added_or_updated).sum();
            let removed: usize = watch_updates.iter().map(|u| u.removed).sum();
            if let Some(db) = &self.db {
                self.media_items = db.get_all_media(None).unwrap_or_default();
                self.insights = db.get_insights().ok();
            }
            self.set_toast(
                if self.is_vi {
                    format!("Tự động đồng bộ thư viện: +{added} cập nhật, -{removed} đã xóa")
                } else {
                    format!("Auto-watch synced library: +{added} updated, -{removed} removed")
                },
                false,
            );
        }

        // 3. Flush debounced scrub seek when user finishes dragging the seek bar
        if let Some(due) = self.pending_seek_at
            && now >= due
        {
            dirty = true;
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

        // 4. Handle WASAPI AudioEngine events (EOF, Gapless/Crossfade handoff, Silent Video, A-B Loop, Error)
        for ev in self.audio_engine.drain_events() {
            dirty = true;
            match ev {
                AudioEngineEvent::TrackEnded => {
                    if self.is_playing && !self.silent_video_clock {
                        self.handle_track_finished(cx);
                    }
                }
                AudioEngineEvent::TransitionedToNext => {
                    self.complete_gapless_or_crossfade_handoff(cx);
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
                        self.set_toast(err, true);
                    }
                }
            }
        }

        // 5. Synchronize position_ms, Cinema Video Canvas, SMTC timeline & Gapless/Crossfade preloader
        if self.is_playing && self.pending_seek_at.is_none() {
            dirty = true;
            let master_ms = if self.silent_video_clock {
                let delta = ((real_dt_ms as f64) * (self.playback_speed as f64)).round() as i64;
                self.position_ms.saturating_add(delta.max(1))
            } else {
                self.audio_engine.control.current_position_ms()
            };
            self.position_ms = master_ms;
            self.session_listened_ms += real_dt_ms;

            // Update Windows 11 SMTC timeline every ~1s
            if now.duration_since(self.last_smtc_timeline_at) >= Duration::from_millis(1000) {
                self.last_smtc_timeline_at = now;
                if let Some(cur) = &self.current_item {
                    self.smtc.update_timeline(master_ms, cur.duration_ms);
                }
            }

            // Preload next audio track ~14s before track ends (enables 0ms Gapless & Crossfade)
            if !self.silent_video_clock
                && !self.audio_engine.has_preloaded_next()
                && !matches!(self.sleep_mode, SleepTimerMode::EndOfTrack)
                && self.repeat != RepeatMode::One
                && let Some(cur) = &self.current_item
                && cur.media_type == "audio"
                && cur.duration_ms > 5_000
            {
                let lead_ms = ((self.crossfade_secs as i64) * 1000 + 4_000).max(6_000);
                if cur.duration_ms - master_ms <= lead_ms {
                    self.maybe_preload_next_audio();
                }
            }

            if self.silent_video_clock
                && let (Some(a), Some(b)) = (self.ab_loop_a_ms, self.ab_loop_b_ms)
                && b > a + 400
                && master_ms >= b
            {
                self.seek_to(a, cx);
            }

            if self.video_engine.active {
                let cinema_visible = self.is_cinema_theater_active();
                let video_clock_ms = if self.silent_video_clock {
                    master_ms
                } else {
                    self.audio_engine.control.video_sync_clock_ms()
                };
                self.video_engine
                    .sync_to_clock(video_clock_ms, cinema_visible);
                if self.silent_video_clock && self.video_engine.is_eof() {
                    self.handle_track_finished(cx);
                }
            }

            if let Some(item) = &self.current_item
                && item.duration_ms > 0
                && !self.audio_engine.has_preloaded_next()
                && self.position_ms >= item.duration_ms + 300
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
                dirty = true;
            }
        }

        // 7. Advance Direct-PCM / WASAPI 2048-pt FFT DSP + HDR Shader/VJ Surfaces ONLY when visible
        let render_main = (self.active_tab == PlayerTab::Music || self.full_stage_mode)
            && self.viz_config.style.is_active();
        let render_mini = self.mini_player_open && self.viz_config.style.is_active();
        if render_main || render_mini {
            dirty = true;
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

        if dirty {
            cx.notify();
        }
        dirty
    }

    fn maybe_preload_next_audio(&mut self) {
        let list = if !self.queue.is_empty() {
            &self.queue
        } else {
            &self.media_items
        };
        if list.is_empty() {
            return;
        }
        let cur_idx = self
            .current_item
            .as_ref()
            .and_then(|cur| list.iter().position(|x| x.id == cur.id));
        let seed = self
            .shuffle_counter
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407)
            ^ (self.position_ms as u64);
        let Some(next_idx) =
            resolve_next_queue_index(list.len(), cur_idx, self.repeat, self.shuffle, false, seed)
        else {
            return;
        };
        let next = list[next_idx].clone();
        if next.media_type != "audio" {
            return;
        }
        let Some(src) = next.file_path.as_deref() else {
            return;
        };
        let (ff_ok, ff_bin) = self
            .ffmpeg
            .read()
            .map(|tk| (tk.available, tk.ffmpeg_bin.clone()))
            .unwrap_or((false, "ffmpeg".into()));
        if !ff_ok {
            return;
        }
        self.audio_engine
            .preload_next_stream(&ff_bin, src, next.duration_ms, self.playback_speed);
        self.preloaded_next_item = Some(next);
    }

    fn complete_gapless_or_crossfade_handoff(&mut self, cx: &mut Context<Self>) {
        self.audio_engine.confirm_transition_to_next();
        let Some(next) = self.preloaded_next_item.take() else {
            return;
        };
        self.flush_listening_session(true);
        if let Some(prev) = &self.current_item
            && prev.id != next.id
        {
            self.shuffle_history.push(prev.id.clone());
            if self.shuffle_history.len() > 64 {
                self.shuffle_history.remove(0);
            }
        }
        self.ab_loop_a_ms = None;
        self.ab_loop_b_ms = None;
        self.audio_engine.control.set_ab_loop(None, None);
        self.position_ms = self.audio_engine.control.current_position_ms();
        self.session_listened_ms = 0;
        self.current_play_counted = false;
        self.lyric_offset_ms = 0;

        self.retire_current_ui_images();
        let (art_img, art_vinyl) = next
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
        self.lyrics_source = "loading".into();

        self.current_item = Some(next.clone());
        self.sync_smtc_metadata();
        self.sync_smtc_playback();
        self.smtc.update_timeline(0, next.duration_ms);
        self.spawn_lyrics_lookup(&next, cx);
        cx.notify();
    }

    fn handle_track_finished(&mut self, cx: &mut Context<Self>) {
        self.flush_listening_session(true);
        if matches!(self.sleep_mode, SleepTimerMode::EndOfTrack) {
            self.sleep_mode = SleepTimerMode::Off;
            self.pause(cx);
            self.set_toast(
                if self.is_vi {
                    "Đã hết bài — hẹn giờ ngủ đã tạm dừng phát nhạc"
                } else {
                    "End of track reached — sleep timer paused playback"
                },
                false,
            );
            return;
        }
        if self.repeat == RepeatMode::One {
            self.seek_to(0, cx);
            return;
        }
        // Smart Series Auto-Next Episode handoff on episode end
        if let Some(cur) = self.current_item.clone()
            && cur.media_type == "video"
            && self.auto_next_dismissed_for.as_deref() != Some(cur.id.as_str())
            && let Some(next_ep) = self.find_next_episode(&cur)
        {
            self.cinema_auto_next = None;
            self.play_item_from(next_ep, 0, cx);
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

    pub fn tick_second(&mut self, cx: &mut Context<Self>) -> bool {
        let mut changed = false;

        // Auto-Next Episode countdown for Series playback
        if self.is_playing
            && let Some(cur) = self.current_item.clone()
            && cur.media_type == "video"
            && cur.series_name.is_some()
            && cur.duration_ms > 20_000
            && self.auto_next_dismissed_for.as_deref() != Some(cur.id.as_str())
        {
            let remaining_ms = cur.duration_ms.saturating_sub(self.position_ms);
            if remaining_ms <= 10_000 {
                if let Some(ref mut an) = self.cinema_auto_next {
                    if an.remaining_secs > 1 {
                        an.remaining_secs -= 1;
                        changed = true;
                    } else {
                        let next_ep = an.next_item.clone();
                        self.cinema_auto_next = None;
                        self.flush_listening_session(true);
                        self.play_item_from(next_ep, 0, cx);
                        return true;
                    }
                } else if let Some(next_ep) = self.find_next_episode(&cur) {
                    self.cinema_auto_next = Some(AutoNextState {
                        next_item: next_ep,
                        remaining_secs: 8,
                    });
                    changed = true;
                }
            } else if self.cinema_auto_next.is_some() {
                self.cinema_auto_next = None;
                changed = true;
            }
        }

        if let SleepTimerMode::Minutes(_) = self.sleep_mode {
            changed = true;
            if self.sleep_remaining_secs > 1 {
                self.sleep_remaining_secs -= 1;
                // Smooth 10-second linear fade-out right before sleep pause
                if self.sleep_remaining_secs <= 10 {
                    let fade = (self.sleep_remaining_secs as f32 / 10.0).clamp(0.0, 1.0);
                    self.audio_engine.control.set_sleep_fade(fade);
                } else {
                    self.audio_engine.control.set_sleep_fade(1.0);
                }
            } else {
                self.sleep_remaining_secs = 0;
                self.sleep_mode = SleepTimerMode::Off;
                self.pause(cx);
                self.audio_engine.control.set_sleep_fade(1.0);
                self.set_toast(
                    if self.is_vi {
                        "Đã hết hẹn giờ ngủ — tự động tạm dừng phát nhạc"
                    } else {
                        "Sleep timer elapsed — playback paused"
                    },
                    false,
                );
            }
        }
        if changed {
            cx.notify();
        }
        changed
    }

    pub fn active_lyric_index(&self) -> Option<usize> {
        active_lrc_index(&self.lrc_lines, self.position_ms + self.lyric_offset_ms)
    }

    pub fn current_subtitle_text(&self) -> Option<String> {
        if self.subtitle_burn_in {
            return None;
        }
        active_subtitle(&self.subtitle_cues, self.position_ms, self.subtitle_offset_ms)
    }

    pub fn current_secondary_subtitle_text(&self) -> Option<String> {
        active_subtitle(
            &self.secondary_subtitle_cues,
            self.position_ms,
            self.subtitle_offset_ms,
        )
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

            // Count at most ONCE per track playback when completed or listened >= min(30s, 30% duration)
            let count_threshold = if cur.duration_ms > 0 {
                ((cur.duration_ms as f64 * 0.30).round() as i64).clamp(3_000, 30_000)
            } else {
                10_000
            };
            let should_count_play =
                !self.current_play_counted && (completed || listened >= count_threshold);
            if should_count_play {
                self.current_play_counted = true;
            }

            if listened >= 1_500 || should_count_play {
                let _ = db.record_listen_session(&cur.id, listened, should_count_play);
                self.insights = db.get_insights().ok();
                self.play_history = db.get_play_history(30).unwrap_or_default();
            }

            let now_ms = chrono::Utc::now().timestamp_millis();
            if let Some(m) = self.media_items.iter_mut().find(|x| x.id == cur.id) {
                m.resume_position_ms = resume_pos;
                m.completed = completed;
                if should_count_play {
                    m.play_count += 1;
                }
                if listened >= 1_500 || should_count_play {
                    m.last_played_at = Some(now_ms);
                }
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
        self.preloaded_next_item = None;
        self.audio_engine.clear_next_stream();
        self.audio_engine.control.set_ab_loop(None, None);
        self.lyric_offset_ms = 0;
        self.cinema_auto_next = None;
        self.auto_next_dismissed_for = None;
        self.cinema_popover = CinemaPopover::None;
        self.cinema_hover_ratio = None;
        self.subtitle_cancel.store(true, Ordering::Relaxed);
        self.secondary_subtitle_cancel.store(true, Ordering::Relaxed);
        self.storyboard_cancel.store(true, Ordering::Relaxed);
        self.subtitle_cancel = Arc::new(AtomicBool::new(false));
        self.secondary_subtitle_cancel = Arc::new(AtomicBool::new(false));
        self.storyboard_cancel = Arc::new(AtomicBool::new(false));
        self.subtitle_loading = false;

        self.position_ms = start_ms.max(0);
        self.last_tick_at = Instant::now();
        self.cinema_hud_last_active = Instant::now();
        self.session_listened_ms = 0;
        self.current_play_counted = false;
        self.is_playing = true;
        self.external_subtitle_name = None;
        self.external_subtitle_path = None;
        self.secondary_external_subtitle_name = None;

        // Restore per-movie / per-series remembered Audio, Dual Subtitle & Delay preferences!
        let saved_pref = if item.media_type == "video" {
            self.cinema_media_prefs
                .get(&Self::cinema_pref_key_for(&item))
                .cloned()
        } else {
            None
        };
        if let Some(pref) = saved_pref {
            self.selected_audio_track = if item.audio_tracks.is_empty() {
                0
            } else {
                pref.audio_track.min(item.audio_tracks.len() - 1)
            };
            self.selected_subtitle_track = pref
                .primary_sub
                .filter(|&i| i < item.subtitle_tracks.len());
            self.secondary_subtitle_track = pref
                .secondary_sub
                .filter(|&i| i < item.subtitle_tracks.len())
                .filter(|&i| Some(i) != self.selected_subtitle_track);
            self.subtitle_offset_ms = pref.sub_offset_ms.clamp(-10_000, 10_000);
            self.audio_delay_ms = pref.audio_delay_ms.clamp(-2_000, 2_000);
            let is_bitmap = self
                .selected_subtitle_track
                .and_then(|i| item.subtitle_tracks.get(i))
                .is_some_and(|s| s.is_bitmap);
            self.subtitle_burn_in = pref.burn_in_enabled || is_bitmap;
        } else {
            self.selected_audio_track = 0;
            self.subtitle_offset_ms = 0;
            self.audio_delay_ms = 0;
            // Smart default subtitle selection: prefer Vietnamese (if UI is VI), else English, else first text track
            self.selected_subtitle_track = if item.subtitle_tracks.is_empty() {
                None
            } else {
                let pref_langs: &[&str] = if self.is_vi {
                    &["vi", "vie", "vietnamese"]
                } else {
                    &["en", "eng", "english"]
                };
                item.subtitle_tracks
                    .iter()
                    .position(|s| {
                        let lang = s.language.as_deref().unwrap_or("").to_lowercase();
                        let title = s.title.as_deref().unwrap_or("").to_lowercase();
                        pref_langs.iter().any(|k| lang.contains(k) || title.contains(k))
                    })
                    .or(Some(0))
            };
            self.secondary_subtitle_track = None;
            self.subtitle_burn_in = self
                .selected_subtitle_track
                .and_then(|i| item.subtitle_tracks.get(i))
                .is_some_and(|s| s.is_bitmap);
        }
        self.audio_engine
            .control
            .set_audio_delay_ms(self.audio_delay_ms);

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
        self.secondary_subtitle_cues.clear();
        self.lyrics_source = if item.media_type == "audio" {
            "loading".into()
        } else {
            "none".into()
        };

        let is_video_stream = item.media_type == "stream"
            && item
                .stream_url
                .as_deref()
                .is_some_and(|u| is_likely_video_stream(u, item.genre.as_deref()));
        self.stream_video_active = is_video_stream;

        if item.media_type == "video" || is_video_stream {
            self.active_tab = PlayerTab::Cinema;
            self.cinema_view_mode = CinemaViewMode::Theater;
        } else {
            self.video_engine.clear_surface();
        }
        if !self.queue.iter().any(|q| q.id == item.id) {
            self.queue.insert(0, item.clone());
        }

        let initial_sub = self.selected_subtitle_track;
        let initial_sec_sub = self.secondary_subtitle_track;
        let id = item.id.clone();
        let file_path = item.file_path.clone();
        let duration_ms = item.duration_ms;
        let is_audio = item.media_type == "audio";
        let is_video = item.media_type == "video";
        let needs_enrichment = is_video && item.video_fps.is_none();
        let rt = self.rt.clone();

        self.current_item = Some(item.clone());
        self.start_engines_at(&item, self.position_ms);
        self.sync_smtc_metadata();
        self.sync_smtc_playback();
        self.smtc.update_timeline(self.position_ms, duration_ms);

        if let Some(sub_idx) = initial_sub
            && !self.subtitle_burn_in
        {
            self.load_subtitle_track(sub_idx, false, cx);
        }
        if let Some(sec_idx) = initial_sec_sub {
            self.load_subtitle_track(sec_idx, true, cx);
        }

        // Lazily backfill FPS, HDR color_transfer, MKV/MP4 Chapters & PGS subtitle flags for older indexed videos
        if needs_enrichment {
            self.spawn_video_probe_enrichment(item.clone(), cx);
        }

        // Async 16-frame Storyboard thumbnail generation for crisp hover timeline previews (cached on disk!)
        if is_video
            && let Some(vpath) = file_path.clone()
            && duration_ms > 2_000
        {
            let ff = self.ffmpeg.clone();
            let cache = self.cache_dir.clone();
            let mid = id.clone();
            let check_id = id.clone();
            let cancel = self.storyboard_cancel.clone();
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
                            16,
                            Some(&cancel),
                        ) else {
                            return Vec::new();
                        };
                        slice_storyboard_thumbnails(&info, 16)
                    })
                    .await
                    .unwrap_or_default();

                if !thumbs.is_empty() {
                    let _ = this.update(cx, |s, cx| {
                        if s.current_item.as_ref().map(|x| x.id.as_str()) == Some(check_id.as_str())
                        {
                            for (_, old) in s.storyboard_thumbs.drain(..) {
                                s.retired_ui_images.push(old);
                            }
                            s.storyboard_thumbs = thumbs;
                            cx.notify();
                        } else {
                            for (_, unused) in thumbs {
                                s.retired_ui_images.push(unused);
                            }
                        }
                    });
                }
            })
            .detach();
        }

        if is_audio {
            self.spawn_lyrics_lookup(&item, cx);
        }

        cx.notify();
    }

    fn spawn_lyrics_lookup(&mut self, item: &MediaItem, cx: &mut Context<Self>) {
        let id = item.id.clone();
        let file_path = item.file_path.clone();
        let lyrics_path = item.lyrics_path.clone();
        let title = item.title.clone();
        let artist = item.artist.clone();
        let album = item.album.clone();
        let duration_ms = item.duration_ms;
        let rt = self.rt.clone();
        self.lyrics_source = "loading".into();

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
                        store.lrc_lines = lyrics
                            .synced_lyrics
                            .as_deref()
                            .map(parse_lrc_lines)
                            .unwrap_or_default();
                        store.plain_lyrics = lyrics.plain_lyrics;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub fn reload_lyrics(&mut self, cx: &mut Context<Self>) {
        if let Some(item) = self.current_item.clone() {
            self.lrc_lines.clear();
            self.plain_lyrics = None;
            self.spawn_lyrics_lookup(&item, cx);
            cx.notify();
        }
    }

    pub fn load_external_lrc_from_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("lyrics.lrc")
            .to_string();
        match read_allowed_text_file(path, &["lrc", "txt"], 4 * 1024 * 1024) {
            Ok(raw) => {
                let parsed = parse_lrc_lines(&raw);
                if !parsed.is_empty() {
                    let count = parsed.len();
                    self.lrc_lines = parsed;
                    self.plain_lyrics = None;
                    self.lyrics_source = "local".into();
                    self.set_toast(
                        if self.is_vi {
                            format!("Đã nạp lời đồng bộ \"{name}\" ({count} dòng)")
                        } else {
                            format!("Loaded synced lyrics \"{name}\" ({count} lines)")
                        },
                        false,
                    );
                } else {
                    self.lrc_lines.clear();
                    self.plain_lyrics = Some(raw);
                    self.lyrics_source = "local".into();
                    self.set_toast(
                        if self.is_vi {
                            format!("Đã nạp lời bài hát \"{name}\"")
                        } else {
                            format!("Loaded plain lyrics \"{name}\"")
                        },
                        false,
                    );
                }
            }
            Err(e) => self.set_toast(e, true),
        }
        cx.notify();
    }

    pub fn pick_external_lrc(&mut self, cx: &mut Context<Self>) {
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let picked = rt
                .spawn(async move {
                    rfd::AsyncFileDialog::new()
                        .add_filter("Lyrics", &["lrc", "txt"])
                        .pick_file()
                        .await
                        .map(|h| h.path().to_path_buf())
                })
                .await
                .ok()
                .flatten();
            if let Some(path) = picked {
                let _ = this.update(cx, |s, cx| s.load_external_lrc_from_path(&path, cx));
            }
        })
        .detach();
    }

    pub fn adjust_lyric_offset(&mut self, delta_ms: i64, cx: &mut Context<Self>) {
        self.lyric_offset_ms = (self.lyric_offset_ms + delta_ms).clamp(-5_000, 5_000);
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

    pub fn toggle_full_stage(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_tab == PlayerTab::Cinema {
            self.toggle_cinema_fullscreen(window, cx);
            return;
        }
        self.cinema_fullscreen = false;
        self.full_stage_mode = !self.full_stage_mode;
        if self.full_stage_mode != window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        cx.notify();
    }

    pub fn toggle_cinema_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.full_stage_mode = false;
        self.cinema_fullscreen = !self.cinema_fullscreen;
        if self.cinema_fullscreen && self.current_item.is_some() {
            self.cinema_view_mode = CinemaViewMode::Theater;
        }
        self.cinema_hud_last_active = Instant::now();
        if self.cinema_fullscreen != window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        cx.notify();
    }

    pub fn exit_fullscreen_modes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.full_stage_mode = false;
        self.cinema_fullscreen = false;
        if window.is_fullscreen() {
            window.toggle_fullscreen();
        }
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
                item.duration_ms,
                audio_stream_idx,
                self.playback_speed,
            );
        }
        self.stream_loaded = true;

        let wants_video = item.media_type == "video"
            || (item.media_type == "stream" && self.stream_video_active);
        if wants_video {
            let sw = item.video_width.unwrap_or(1920).max(16) as u32;
            let sh = item.video_height.unwrap_or(1080).max(16) as u32;
            let hdr_tonemap = self.cinema_hdr_tonemap && item.is_hdr();
            let burn_in = self.resolve_burn_in_subtitle(item);
            self.video_engine.set_picture_settings(self.cinema_picture);
            self.video_engine.start(VideoDecodeParams {
                ffmpeg_bin: ff_bin,
                source: src.to_string(),
                start_ms,
                src_w: sw,
                src_h: sh,
                src_fps: item.video_fps,
                quality: self.cinema_quality,
                speed: self.playback_speed,
                hdr_tonemap,
                burn_in,
            });
        } else {
            self.video_engine.stop();
        }
    }

    fn resolve_burn_in_subtitle(&self, item: &MediaItem) -> BurnInSubtitle {
        if !self.subtitle_burn_in {
            return BurnInSubtitle::None;
        }
        if let Some(ref ext_path) = self.external_subtitle_path
            && ext_path.is_file()
        {
            return BurnInSubtitle::ExternalAss(ext_path.clone());
        }
        let Some(sel) = self.selected_subtitle_track else {
            return BurnInSubtitle::None;
        };
        let Some(track) = item.subtitle_tracks.get(sel) else {
            return BurnInSubtitle::None;
        };
        if let Some(ref ext) = track.external_path {
            let p = PathBuf::from(ext);
            if p.is_file() {
                return BurnInSubtitle::ExternalAss(p);
            }
        }
        if track.is_bitmap {
            return BurnInSubtitle::BitmapStream(track.stream_index);
        }
        if let Some(ref media_fp) = item.file_path {
            let embedded_ordinal = item
                .subtitle_tracks
                .iter()
                .take(sel)
                .filter(|t| t.external_path.is_none())
                .count();
            return BurnInSubtitle::EmbeddedAss {
                media_path: PathBuf::from(media_fp),
                sub_index: embedded_ordinal,
            };
        }
        BurnInSubtitle::None
    }

    pub fn spawn_video_probe_enrichment(&mut self, item: MediaItem, cx: &mut Context<Self>) {
        let Some(fp) = item.file_path.clone() else {
            return;
        };
        let mid = item.id.clone();
        let existing_ext_subs: Vec<_> = item
            .subtitle_tracks
            .iter()
            .filter(|s| s.external_path.is_some())
            .cloned()
            .collect();
        let ff = self.ffmpeg.clone();
        let db = self.db.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let probed = rt
                .spawn_blocking(move || {
                    let tk = ff.read().ok()?;
                    tk.probe_media(Path::new(&fp))
                })
                .await
                .ok()
                .flatten();
            let Some(p) = probed else {
                return;
            };
            let mut merged_subs = p.subtitle_tracks;
            let base_len = merged_subs.len();
            for (k, mut ext) in existing_ext_subs.into_iter().enumerate() {
                ext.index = base_len + k;
                merged_subs.push(ext);
            }
            if let Some(ref d) = db {
                let _ = d.update_video_probe_enrichment(
                    &mid,
                    p.video_fps,
                    p.color_transfer.as_deref(),
                    &p.chapters,
                    &merged_subs,
                );
            }
            let _ = this.update(cx, |s, cx| {
                if let Some(m) = s.media_items.iter_mut().find(|x| x.id == mid) {
                    if p.video_fps.is_some() {
                        m.video_fps = p.video_fps;
                    }
                    if p.color_transfer.is_some() {
                        m.color_transfer = p.color_transfer.clone();
                    }
                    m.chapters = p.chapters.clone();
                    m.subtitle_tracks = merged_subs.clone();
                }
                if let Some(cur) = &mut s.current_item
                    && cur.id == mid
                {
                    if p.video_fps.is_some() {
                        cur.video_fps = p.video_fps;
                    }
                    if p.color_transfer.is_some() {
                        cur.color_transfer = p.color_transfer;
                    }
                    cur.chapters = p.chapters;
                    cur.subtitle_tracks = merged_subs;
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn toggle_stream_video_mode(&mut self, cx: &mut Context<Self>) {
        self.stream_video_active = !self.stream_video_active;
        if let Some(item) = self.current_item.clone()
            && item.media_type == "stream"
        {
            if self.stream_video_active {
                self.active_tab = PlayerTab::Cinema;
                self.cinema_view_mode = CinemaViewMode::Theater;
            }
            if self.is_playing {
                self.start_engines_at(&item, 0);
            }
        }
        cx.notify();
    }

    pub fn enter_cinema_theater(&mut self, cx: &mut Context<Self>) {
        self.active_tab = PlayerTab::Cinema;
        self.cinema_view_mode = CinemaViewMode::Theater;
        self.cinema_popover = CinemaPopover::None;
        self.cinema_hud_last_active = Instant::now();
        cx.notify();
    }

    pub fn open_cinema_gallery(&mut self, cx: &mut Context<Self>) {
        self.cinema_view_mode = CinemaViewMode::Gallery;
        self.cinema_popover = CinemaPopover::None;
        cx.notify();
    }

    pub fn open_cinema_detail(&mut self, target: CinemaDetailTarget, cx: &mut Context<Self>) {
        self.cinema_detail_season = None;
        self.cinema_popover = CinemaPopover::None;
        // Lazily enrich legacy pre-v4.3 video item metadata when entering detail screen
        if let CinemaDetailTarget::Movie(ref mid) = target
            && let Some(it) = self.media_items.iter().find(|m| &m.id == mid).cloned()
            && it.video_fps.is_none()
        {
            self.spawn_video_probe_enrichment(it, cx);
        }
        self.cinema_view_mode = CinemaViewMode::Detail(target);
        cx.notify();
    }

    pub fn toggle_cinema_sidebar(&mut self, cx: &mut Context<Self>) {
        self.cinema_sidebar_collapsed = !self.cinema_sidebar_collapsed;
        self.persist_preferences();
        cx.notify();
    }

    pub fn toggle_cinema_popover(&mut self, pop: CinemaPopover, cx: &mut Context<Self>) {
        self.cinema_hud_last_active = Instant::now();
        if self.cinema_popover == pop {
            self.cinema_popover = CinemaPopover::None;
        } else {
            self.cinema_popover = pop;
        }
        cx.notify();
    }

    pub fn set_cinema_hdr_tonemap(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.cinema_hdr_tonemap = enabled;
        self.persist_preferences();
        self.show_cinema_osd(
            "HDR",
            if enabled {
                if self.is_vi { "HDR→SDR: Bật" } else { "HDR→SDR: On" }
            } else if self.is_vi {
                "HDR→SDR: Tắt"
            } else {
                "HDR→SDR: Off"
            },
        );
        if self.is_playing
            && let Some(item) = self.current_item.clone()
            && (item.media_type == "video" || self.stream_video_active)
        {
            let pos = self.position_ms;
            self.start_engines_at(&item, pos);
        }
        cx.notify();
    }

    pub fn apply_picture_preset(&mut self, preset: PicturePreset, cx: &mut Context<Self>) {
        let zoom = self.cinema_picture.zoom;
        let rot = self.cinema_picture.rotation_deg;
        let mut next = PictureSettings::from_preset(preset);
        next.zoom = zoom;
        next.rotation_deg = rot;
        self.cinema_picture = next;
        self.video_engine.set_picture_settings(next);
        self.persist_preferences();
        self.show_cinema_osd("🎨", preset.label(self.is_vi));
        cx.notify();
    }

    pub fn update_picture_settings(
        &mut self,
        f: impl FnOnce(&mut PictureSettings),
        cx: &mut Context<Self>,
    ) {
        f(&mut self.cinema_picture);
        self.cinema_picture.clamp_all();
        self.video_engine.set_picture_settings(self.cinema_picture);
        self.persist_preferences();
        cx.notify();
    }

    pub fn reset_picture_settings(&mut self, cx: &mut Context<Self>) {
        self.cinema_picture = PictureSettings::default();
        self.video_engine.set_picture_settings(self.cinema_picture);
        self.persist_preferences();
        self.show_cinema_osd("↺", if self.is_vi { "Hình ảnh: Mặc định" } else { "Picture: Reset" });
        cx.notify();
    }

    pub fn toggle_media_watched(&mut self, media_id: &str, cx: &mut Context<Self>) {
        let Some(cur_completed) = self
            .media_items
            .iter()
            .find(|m| m.id == media_id)
            .map(|m| m.completed)
        else {
            return;
        };
        let next = !cur_completed;
        if let Some(db) = &self.db {
            let _ = db.set_media_completed(media_id, next);
        }
        if let Some(m) = self.media_items.iter_mut().find(|m| m.id == media_id) {
            m.completed = next;
            if next {
                m.resume_position_ms = 0;
            }
        }
        if let Some(cur) = &mut self.current_item
            && cur.id == media_id
        {
            cur.completed = next;
            if next {
                cur.resume_position_ms = 0;
            }
        }
        cx.notify();
    }

    pub fn chapter_at_ms(&self, ms: i64) -> Option<&ChapterInfo> {
        let chapters = &self.current_item.as_ref()?.chapters;
        chapters
            .iter()
            .rev()
            .find(|ch| ms >= ch.start_ms)
            .or_else(|| chapters.first())
    }

    pub fn active_chapter(&self) -> Option<&ChapterInfo> {
        self.chapter_at_ms(self.position_ms)
    }

    pub fn jump_to_chapter(&mut self, idx: usize, cx: &mut Context<Self>) {
        let ch = self
            .current_item
            .as_ref()
            .and_then(|i| i.chapters.get(idx))
            .cloned();
        if let Some(c) = ch {
            self.show_cinema_osd("§", format!("{}. {}", c.index + 1, c.title));
            self.seek_to(c.start_ms, cx);
        }
    }

    pub fn step_chapter(&mut self, next: bool, cx: &mut Context<Self>) {
        let Some(chapters) = self.current_item.as_ref().map(|i| i.chapters.clone()) else {
            return;
        };
        if chapters.is_empty() {
            return;
        }
        let pos = self.position_ms;
        let target = if next {
            chapters.iter().find(|c| c.start_ms > pos + 500)
        } else {
            chapters
                .iter()
                .rev()
                .find(|c| c.start_ms + 2_500 < pos)
                .or_else(|| chapters.first())
        };
        if let Some(ch) = target {
            self.show_cinema_osd(if next { "⏭" } else { "⏮" }, ch.title.clone());
            self.seek_to(ch.start_ms, cx);
        }
    }

    pub fn series_episodes_sorted(&self, series_name: &str) -> Vec<MediaItem> {
        let mut eps: Vec<MediaItem> = self
            .media_items
            .iter()
            .filter(|m| {
                m.media_type == "video"
                    && m.series_name
                        .as_deref()
                        .is_some_and(|s| s.eq_ignore_ascii_case(series_name))
            })
            .cloned()
            .collect();
        eps.sort_by_key(|e| (e.season_number.unwrap_or(0), e.episode_number.unwrap_or(0)));
        eps
    }

    pub fn find_next_episode(&self, item: &MediaItem) -> Option<MediaItem> {
        let sname = item.series_name.as_deref()?;
        let eps = self.series_episodes_sorted(sname);
        let idx = eps.iter().position(|e| e.id == item.id)?;
        eps.get(idx + 1).cloned()
    }

    pub fn find_prev_episode(&self, item: &MediaItem) -> Option<MediaItem> {
        let sname = item.series_name.as_deref()?;
        let eps = self.series_episodes_sorted(sname);
        let idx = eps.iter().position(|e| e.id == item.id)?;
        if idx > 0 {
            eps.get(idx - 1).cloned()
        } else {
            None
        }
    }

    pub fn play_next_episode_now(&mut self, cx: &mut Context<Self>) {
        if let Some(an) = self.cinema_auto_next.take() {
            self.flush_listening_session(true);
            self.play_item_from(an.next_item, 0, cx);
            return;
        }
        if let Some(cur) = self.current_item.clone()
            && let Some(next_ep) = self.find_next_episode(&cur)
        {
            self.play_item_from(next_ep, 0, cx);
        }
    }

    pub fn play_prev_episode_now(&mut self, cx: &mut Context<Self>) {
        if let Some(cur) = self.current_item.clone()
            && let Some(prev_ep) = self.find_prev_episode(&cur)
        {
            self.play_item_from(prev_ep, 0, cx);
        }
    }

    pub fn cancel_auto_next(&mut self, cx: &mut Context<Self>) {
        self.cinema_auto_next = None;
        if let Some(cur) = &self.current_item {
            self.auto_next_dismissed_for = Some(cur.id.clone());
        }
        cx.notify();
    }

    pub fn toggle_play_pause(&mut self, cx: &mut Context<Self>) {
        if self.is_playing {
            if self.is_cinema_theater_active() {
                self.show_cinema_osd("⏸", if self.is_vi { "Tạm dừng" } else { "Paused" });
            }
            self.pause(cx);
        } else if let Some(item) = self.current_item.clone() {
            self.is_playing = true;
            self.last_tick_at = Instant::now();
            if self.is_cinema_theater_active() {
                self.show_cinema_osd("▶", if self.is_vi { "Đang phát" } else { "Playing" });
            }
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
        self.preloaded_next_item = None;
        self.audio_engine.clear_next_stream();
        if self.is_playing
            && let Some(item) = self.current_item.clone()
        {
            self.start_engines_at(&item, clamped);
            self.smtc.update_timeline(clamped, item.duration_ms);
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
        if self.is_cinema_theater_active() {
            let secs = delta_ms / 1000;
            self.show_cinema_osd(
                if delta_ms >= 0 { "⏩" } else { "⏪" },
                format!("{secs:+}s · {}", format_ms(next)),
            );
        }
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
        self.preloaded_next_item = None;
        self.audio_engine.clear_next_stream();
        self.persist_preferences();
        cx.notify();
    }

    pub fn cycle_repeat(&mut self, cx: &mut Context<Self>) {
        self.repeat = self.repeat.next();
        self.preloaded_next_item = None;
        self.audio_engine.clear_next_stream();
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
        self.volume = vol.clamp(0.0, 2.0);
        if self.volume > 0.01 {
            self.muted = false;
        }
        self.audio_engine
            .control
            .set_volume_mute(self.volume, self.muted);
        if self.is_cinema_theater_active() {
            self.show_cinema_osd("🔊", format!("{}%", (self.volume * 100.0).round() as i32));
        }
        self.persist_preferences();
        cx.notify();
    }

    pub fn set_stereo_balance(&mut self, balance: f32, cx: &mut Context<Self>) {
        self.stereo_balance = balance.clamp(-1.0, 1.0);
        self.audio_engine
            .control
            .set_balance_night(self.stereo_balance, self.night_mode);
        self.persist_preferences();
        cx.notify();
    }

    pub fn toggle_night_mode(&mut self, cx: &mut Context<Self>) {
        self.night_mode = !self.night_mode;
        self.audio_engine
            .control
            .set_balance_night(self.stereo_balance, self.night_mode);
        self.persist_preferences();
        cx.notify();
    }

    pub fn set_crossfade_secs(&mut self, secs: u32, cx: &mut Context<Self>) {
        self.crossfade_secs = secs.min(12);
        self.audio_engine
            .control
            .set_crossfade_secs(self.crossfade_secs);
        self.persist_preferences();
        cx.notify();
    }

    pub fn toggle_minimize_to_tray(&mut self, cx: &mut Context<Self>) {
        self.minimize_to_tray = !self.minimize_to_tray;
        self.persist_preferences();
        cx.notify();
    }

    pub fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        self.muted = !self.muted;
        self.audio_engine
            .control
            .set_volume_mute(self.volume, self.muted);
        if self.is_cinema_theater_active() {
            self.show_cinema_osd(
                if self.muted { "🔇" } else { "🔊" },
                if self.muted {
                    if self.is_vi { "Tắt tiếng".into() } else { "Muted".into() }
                } else {
                    format!("{}%", (self.volume * 100.0).round() as i32)
                },
            );
        }
        self.persist_preferences();
        cx.notify();
    }

    pub fn set_speed(&mut self, speed: f32, cx: &mut Context<Self>) {
        self.playback_speed = speed.clamp(0.5, 2.0);
        self.persist_preferences();
        self.show_cinema_osd("⚡", format!("{:.2}x", self.playback_speed));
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
        self.show_cinema_osd("HD", q.label(self.is_vi));
        if self.is_playing
            && let Some(item) = self.current_item.clone()
            && (item.media_type == "video" || self.stream_video_active)
        {
            let pos = self.position_ms;
            self.start_engines_at(&item, pos);
        }
        cx.notify();
    }

    pub fn set_cinema_aspect(&mut self, aspect: CinemaAspectRatio, cx: &mut Context<Self>) {
        self.cinema_aspect = aspect;
        self.persist_preferences();
        self.show_cinema_osd("⊞", aspect.label(self.is_vi));
        cx.notify();
    }

    pub fn cycle_cinema_aspect(&mut self, cx: &mut Context<Self>) {
        let next = self.cinema_aspect.next();
        self.set_cinema_aspect(next, cx);
    }

    pub fn adjust_subtitle_offset(&mut self, delta_ms: i64, cx: &mut Context<Self>) {
        self.subtitle_offset_ms = (self.subtitle_offset_ms + delta_ms).clamp(-10_000, 10_000);
        self.save_current_cinema_media_pref();
        let label = format!("Sub {:+}ms", self.subtitle_offset_ms);
        self.show_cinema_osd("💬", label);
        self.set_toast(
            if self.is_vi {
                format!("Độ trễ phụ đề: {:+} ms", self.subtitle_offset_ms)
            } else {
                format!("Subtitle delay: {:+} ms", self.subtitle_offset_ms)
            },
            false,
        );
        cx.notify();
    }

    pub fn reset_subtitle_offset(&mut self, cx: &mut Context<Self>) {
        self.subtitle_offset_ms = 0;
        self.save_current_cinema_media_pref();
        self.show_cinema_osd("💬", "Sub 0ms");
        cx.notify();
    }

    pub fn adjust_audio_delay(&mut self, delta_ms: i64, cx: &mut Context<Self>) {
        self.audio_delay_ms = (self.audio_delay_ms + delta_ms).clamp(-2_000, 2_000);
        self.audio_engine
            .control
            .set_audio_delay_ms(self.audio_delay_ms);
        self.save_current_cinema_media_pref();
        self.show_cinema_osd("🔊", format!("A/V {:+}ms", self.audio_delay_ms));
        self.set_toast(
            if self.is_vi {
                format!("Đồng bộ tiếng/hình (Audio Delay): {:+} ms", self.audio_delay_ms)
            } else {
                format!("Audio delay: {:+} ms", self.audio_delay_ms)
            },
            false,
        );
        cx.notify();
    }

    pub fn reset_audio_delay(&mut self, cx: &mut Context<Self>) {
        self.audio_delay_ms = 0;
        self.audio_engine.control.set_audio_delay_ms(0);
        self.save_current_cinema_media_pref();
        self.show_cinema_osd("🔊", "A/V 0ms");
        cx.notify();
    }

    pub fn cycle_audio_track(&mut self, cx: &mut Context<Self>) {
        let count = self
            .current_item
            .as_ref()
            .map(|i| i.audio_tracks.len())
            .unwrap_or(0);
        if count <= 1 {
            return;
        }
        let next = (self.selected_audio_track + 1) % count;
        self.select_audio_track(next, cx);
        if let Some(lbl) = self
            .current_item
            .as_ref()
            .and_then(|i| i.audio_tracks.get(next))
            .map(|tr| {
                tr.title
                    .as_deref()
                    .or(tr.language.as_deref())
                    .unwrap_or("Audio")
                    .to_string()
            })
        {
            self.show_cinema_osd("🎧", format!("#{}: {lbl}", next + 1));
            self.set_toast(
                if self.is_vi {
                    format!("Đổi rãnh tiếng: #{}: {lbl}", next + 1)
                } else {
                    format!("Audio track #{}: {lbl}", next + 1)
                },
                false,
            );
        }
    }

    pub fn step_video_frame(&mut self, forward: bool, cx: &mut Context<Self>) {
        if forward && !self.is_playing
            && let Some(pts_ms) = self.video_engine.step_forward_buffered()
        {
            self.position_ms = pts_ms;
            self.show_cinema_osd("▸|", format_ms(pts_ms));
            cx.notify();
            return;
        }
        let step_ms = (1000.0 / self.video_engine.active_fps.max(24.0)).round() as i64;
        let delta = if forward { step_ms } else { -step_ms.max(42) };
        let next = (self.position_ms + delta).max(0);
        self.show_cinema_osd(if forward { "▸|" } else { "|◂" }, format_ms(next));
        self.seek_to(next, cx);
    }

    pub fn capture_cinema_screenshot(&mut self, cx: &mut Context<Self>) {
        let title = self
            .current_item
            .as_ref()
            .map(|i| i.title.clone())
            .unwrap_or_else(|| "Cinema".into());
        let res = self
            .video_engine
            .surface
            .lock()
            .map_err(|e| e.to_string())
            .and_then(|surf| surf.save_screenshot_png(&title));
        match res {
            Ok(path) => {
                self.show_cinema_osd("📷", if self.is_vi { "Đã chụp ảnh" } else { "Snapshot Saved" });
                self.set_toast(
                    if self.is_vi {
                        format!("Đã chụp khung hình: {}", path.display())
                    } else {
                        format!("Saved screenshot: {}", path.display())
                    },
                    false,
                );
            }
            Err(e) => self.set_toast(e, true),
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
        self.save_current_cinema_media_pref();
        if self.is_playing
            && let Some(item) = self.current_item.clone()
        {
            let pos = self.position_ms;
            self.start_engines_at(&item, pos);
        }
        cx.notify();
    }

    pub fn select_subtitle_track(&mut self, idx: Option<usize>, cx: &mut Context<Self>) {
        let was_burn_in = self.subtitle_burn_in;
        self.selected_subtitle_track = idx;
        self.external_subtitle_name = None;
        self.external_subtitle_path = None;
        self.subtitle_cues.clear();

        let is_bitmap = idx
            .and_then(|i| self.current_item.as_ref()?.subtitle_tracks.get(i))
            .is_some_and(|s| s.is_bitmap);
        if is_bitmap {
            self.subtitle_burn_in = true;
        } else if idx.is_none() {
            self.subtitle_burn_in = false;
        }
        if self.secondary_subtitle_track == idx {
            self.secondary_subtitle_track = None;
            self.secondary_subtitle_cues.clear();
        }
        self.save_current_cinema_media_pref();

        let needs_engine_restart = self.subtitle_burn_in || was_burn_in;
        if needs_engine_restart
            && self.is_playing
            && let Some(item) = self.current_item.clone()
        {
            let pos = self.position_ms;
            self.start_engines_at(&item, pos);
        }
        if let Some(track_idx) = idx
            && !self.subtitle_burn_in
        {
            self.load_subtitle_track(track_idx, false, cx);
        }
        cx.notify();
    }

    pub fn select_secondary_subtitle_track(
        &mut self,
        idx: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        if let Some(i) = idx
            && self
                .current_item
                .as_ref()
                .and_then(|it| it.subtitle_tracks.get(i))
                .is_some_and(|s| s.is_bitmap)
        {
            self.set_toast(
                if self.is_vi {
                    "Phụ đề phụ (Song ngữ) chỉ hỗ trợ rãnh chữ (SRT/ASS/VTT)."
                } else {
                    "Secondary dual subtitle only supports text tracks (SRT/ASS/VTT)."
                },
                true,
            );
            cx.notify();
            return;
        }
        self.secondary_subtitle_track = idx;
        self.secondary_external_subtitle_name = None;
        self.secondary_subtitle_cues.clear();
        self.save_current_cinema_media_pref();
        if let Some(track_idx) = idx {
            self.load_subtitle_track(track_idx, true, cx);
        }
        cx.notify();
    }

    pub fn toggle_subtitle_burn_in(&mut self, cx: &mut Context<Self>) {
        let is_bitmap = self
            .selected_subtitle_track
            .and_then(|i| self.current_item.as_ref()?.subtitle_tracks.get(i))
            .is_some_and(|s| s.is_bitmap);
        if is_bitmap && self.subtitle_burn_in {
            self.set_toast(
                if self.is_vi {
                    "Phụ đề hình ảnh Blu-ray (PGS/VobSub) bắt buộc bật Burn-in."
                } else {
                    "Bitmap subtitles (PGS/VobSub) require Burn-in mode."
                },
                false,
            );
            cx.notify();
            return;
        }
        self.subtitle_burn_in = !self.subtitle_burn_in;
        self.save_current_cinema_media_pref();
        if !self.subtitle_burn_in
            && self.subtitle_cues.is_empty()
            && let Some(idx) = self.selected_subtitle_track
        {
            self.load_subtitle_track(idx, false, cx);
        }
        if self.is_playing
            && let Some(item) = self.current_item.clone()
        {
            let pos = self.position_ms;
            self.start_engines_at(&item, pos);
        }
        self.show_cinema_osd(
            "ASS",
            if self.subtitle_burn_in {
                "Burn-in: On"
            } else {
                "Burn-in: Off"
            },
        );
        cx.notify();
    }

    fn load_subtitle_track(&mut self, track_idx: usize, is_secondary: bool, cx: &mut Context<Self>) {
        let Some(item) = self.current_item.clone() else {
            return;
        };
        let Some(sub) = item.subtitle_tracks.get(track_idx).cloned() else {
            return;
        };
        if sub.is_bitmap {
            return;
        }

        if let Some(ext_path) = sub.external_path.as_deref() {
            if let Ok(bytes) = std::fs::read(ext_path) {
                let text = decode_text_bytes(&bytes);
                let cues = parse_subtitles(&text);
                if is_secondary {
                    self.secondary_subtitle_cues = cues;
                } else {
                    self.subtitle_cues = cues;
                }
                cx.notify();
            }
            return;
        }

        let Some(media_fp) = item.file_path.clone() else {
            return;
        };
        let cancel = if is_secondary {
            self.secondary_subtitle_cancel.store(true, Ordering::Relaxed);
            self.secondary_subtitle_cancel = Arc::new(AtomicBool::new(false));
            self.secondary_subtitle_cancel.clone()
        } else {
            self.subtitle_cancel.store(true, Ordering::Relaxed);
            self.subtitle_cancel = Arc::new(AtomicBool::new(false));
            self.subtitle_loading = true;
            self.subtitle_cancel.clone()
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
                    tk.extract_embedded_subtitle(
                        Path::new(&media_fp),
                        stream_index,
                        &out_vtt,
                        Some(&cancel),
                    )
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                let still_selected = s.current_item.as_ref().map(|x| x.id.as_str())
                    == Some(media_id.as_str())
                    && if is_secondary {
                        s.secondary_subtitle_track == Some(track_idx)
                    } else {
                        s.selected_subtitle_track == Some(track_idx)
                    };
                if still_selected {
                    if !is_secondary {
                        s.subtitle_loading = false;
                    }
                    match res {
                        Ok(Ok(vtt)) => {
                            let parsed = parse_subtitles(&vtt);
                            if is_secondary {
                                s.secondary_subtitle_cues = parsed;
                            } else {
                                s.subtitle_cues = parsed;
                            }
                        }
                        Ok(Err(e)) if e != "Cancelled" => {
                            s.set_toast(
                                if vi {
                                    format!("Không trích xuất được phụ đề nhúng: {e}")
                                } else {
                                    format!("Embedded subtitle extraction failed: {e}")
                                },
                                true,
                            );
                        }
                        _ => {}
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn pick_external_subtitle(&mut self, cx: &mut Context<Self>) {
        self.pick_external_subtitle_slot(false, cx);
    }

    pub fn pick_secondary_external_subtitle(&mut self, cx: &mut Context<Self>) {
        self.pick_external_subtitle_slot(true, cx);
    }

    fn pick_external_subtitle_slot(&mut self, is_secondary: bool, cx: &mut Context<Self>) {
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
                        if is_secondary {
                            s.secondary_subtitle_track = None;
                            s.secondary_external_subtitle_name = Some(name.clone());
                            s.secondary_subtitle_cues = cues;
                        } else {
                            s.selected_subtitle_track = None;
                            s.external_subtitle_name = Some(name.clone());
                            s.external_subtitle_path = Some(path.clone());
                            s.subtitle_cues = cues;
                        }
                        s.set_toast(
                            if vi {
                                format!("Đã nạp phụ đề \"{name}\" ({count} dòng)")
                            } else {
                                format!("Loaded subtitle \"{name}\" ({count} cues)")
                            },
                            false,
                        );
                    }
                    Err(e) => {
                        s.set_toast(e, true);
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
        self.audio_engine.control.set_sleep_fade(1.0);
        self.sleep_modal_open = false;
        cx.notify();
    }

    pub fn set_sleep_timer_custom_minutes(&mut self, raw: &str, cx: &mut Context<Self>) {
        if let Ok(mins) = raw.trim().parse::<u32>()
            && (1..=600).contains(&mins)
        {
            self.set_sleep_timer(SleepTimerMode::Minutes(mins), cx);
        } else {
            self.set_toast(
                if self.is_vi {
                    "Vui lòng nhập số phút hợp lệ (1–600)."
                } else {
                    "Please enter a valid number of minutes (1–600)."
                },
                true,
            );
            cx.notify();
        }
    }

    pub fn enqueue_item(&mut self, item: MediaItem, cx: &mut Context<Self>) {
        if !self.queue.iter().any(|q| q.id == item.id) {
            let title = item.title.clone();
            self.queue.push(item);
            self.set_toast(
                if self.is_vi {
                    format!("Đã thêm \"{title}\" vào hàng chờ")
                } else {
                    format!("Added \"{title}\" to queue")
                },
                false,
            );
            cx.notify();
        }
    }

    pub fn move_queue_item(&mut self, idx: usize, up: bool, cx: &mut Context<Self>) {
        if up && idx > 0 && idx < self.queue.len() {
            self.queue.swap(idx, idx - 1);
            self.preloaded_next_item = None;
            self.audio_engine.clear_next_stream();
            cx.notify();
        } else if !up && idx + 1 < self.queue.len() {
            self.queue.swap(idx, idx + 1);
            self.preloaded_next_item = None;
            self.audio_engine.clear_next_stream();
            cx.notify();
        }
    }

    pub fn reorder_queue_item(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if from >= self.queue.len() || to >= self.queue.len() || from == to {
            return;
        }
        let item = self.queue.remove(from);
        self.queue.insert(to, item);
        self.preloaded_next_item = None;
        self.audio_engine.clear_next_stream();
        cx.notify();
    }

    pub fn remove_queue_item(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx < self.queue.len() {
            self.queue.remove(idx);
            self.preloaded_next_item = None;
            self.audio_engine.clear_next_stream();
            cx.notify();
        }
    }

    pub fn clear_queue(&mut self, cx: &mut Context<Self>) {
        self.queue.clear();
        self.preloaded_next_item = None;
        self.audio_engine.clear_next_stream();
        self.set_toast(
            if self.is_vi {
                "Đã xóa sạch hàng chờ phát"
            } else {
                "Cleared playback queue"
            },
            false,
        );
        cx.notify();
    }

    pub fn save_queue_as_playlist(&mut self, cx: &mut Context<Self>) {
        if self.queue.is_empty() {
            self.set_toast(
                if self.is_vi {
                    "Hàng chờ đang trống, chưa thể lưu thành danh sách phát."
                } else {
                    "Queue is empty — nothing to save as playlist."
                },
                true,
            );
            cx.notify();
            return;
        }
        let Some(db) = &self.db else {
            return;
        };
        let stamp = chrono::Local::now().format("%d/%m %H:%M");
        let name = if self.is_vi {
            format!("Hàng chờ · {stamp}")
        } else {
            format!("Saved Queue · {stamp}")
        };
        if let Ok(pl) = db.create_playlist(&name, None) {
            for item in &self.queue {
                let _ = db.add_item_to_playlist(&pl.id, &item.id);
            }
            self.playlists = db.list_playlists().unwrap_or_default();
            self.selected_playlist_id = Some(pl.id);
            self.set_toast(
                if self.is_vi {
                    format!("Đã lưu {} bài vào danh sách phát \"{name}\"", self.queue.len())
                } else {
                    format!("Saved {} track(s) to playlist \"{name}\"", self.queue.len())
                },
                false,
            );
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
                self.retire_current_ui_images();
                self.current_item = None;
                self.current_art_vinyl = None;
                self.position_ms = 0;
                self.sync_smtc_playback();
            }
            if let Some(old_thumb) = self.art_thumb_cache.remove(media_id) {
                self.retired_ui_images.push(old_thumb);
            }
            self.playlists = db.list_playlists().unwrap_or_default();
            self.play_history = db.get_play_history(30).unwrap_or_default();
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
        if let Some(edit_id) = self.editing_smart_playlist_id.take() {
            if let Some(db) = &self.db
                && db
                    .update_smart_playlist(&edit_id, &final_name, &rule.to_value())
                    .is_ok()
            {
                self.playlists = db.list_playlists().unwrap_or_default();
                self.selected_playlist_id = Some(edit_id);
                self.set_toast(
                    if self.is_vi {
                        format!("Đã cập nhật Smart Playlist \"{final_name}\"")
                    } else {
                        format!("Updated Smart Playlist \"{final_name}\"")
                    },
                    false,
                );
                cx.notify();
            }
        } else {
            self.create_smart_playlist_preset(&final_name, rule, cx);
        }
    }

    pub fn rename_playlist(&mut self, playlist_id: &str, new_name: &str, cx: &mut Context<Self>) {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(db) = &self.db
            && db.rename_playlist(playlist_id, trimmed).is_ok()
        {
            self.playlists = db.list_playlists().unwrap_or_default();
            self.renaming_playlist_id = None;
            self.set_toast(
                if self.is_vi {
                    format!("Đã đổi tên danh sách phát thành \"{trimmed}\"")
                } else {
                    format!("Renamed playlist to \"{trimmed}\"")
                },
                false,
            );
            cx.notify();
        }
    }

    pub fn begin_edit_smart_playlist(&mut self, pl: &Playlist, cx: &mut Context<Self>) -> (String, String, String) {
        let rule = pl
            .smart_rule
            .as_ref()
            .and_then(SmartPlaylistRule::from_value)
            .unwrap_or_default();
        let genre = rule.genre_contains.clone().unwrap_or_default();
        let artist = rule.artist_contains.clone().unwrap_or_default();
        self.smart_draft = rule;
        self.editing_smart_playlist_id = Some(pl.id.clone());
        self.smart_builder_open = true;
        cx.notify();
        (pl.name.clone(), genre, artist)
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
                self.external_subtitle_path = Some(path.to_path_buf());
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

    /// Handles Windows Drag & Drop (`ExternalPaths`) of media files, ALL folders, subtitles, `.lrc`, and M3U files.
    pub fn handle_dropped_paths(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let classified = classify_dropped_paths(paths);
        if let Some(sub) = classified.subtitle_files.first() {
            self.load_external_subtitle_from_path(sub, cx);
        }
        if let Some(lrc) = classified.lrc_files.first() {
            self.load_external_lrc_from_path(lrc, cx);
        }
        for m3u in &classified.m3u_files {
            if let Ok(raw) = read_allowed_text_file(m3u, &["m3u", "m3u8"], 10 * 1024 * 1024) {
                self.import_m3u(&raw, cx);
            }
        }
        if !classified.media_files.is_empty() {
            self.open_cli_media_paths(classified.media_files, cx);
        }
        if !classified.folders.is_empty() {
            let mut iter = classified.folders.into_iter();
            if self.scanning {
                self.pending_scan_folders.extend(iter);
            } else if let Some(first) = iter.next() {
                self.pending_scan_folders.extend(iter);
                self.scan_folder_path(first, cx);
            }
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
            self.set_toast(
                if self.is_vi {
                    "Chưa cấu hình TMDB API Key (hãy nhập trong trang Cài đặt)."
                } else {
                    "TMDB API Key not configured (enter it in Settings)."
                },
                true,
            );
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
        let series_match = item.series_name.clone();
        let title = series_match.clone().unwrap_or_else(|| item.title.clone());
        let year = item.year;
        let sibling_ids: Vec<String> = if let Some(ref sname) = series_match {
            self.media_items
                .iter()
                .filter(|m| {
                    m.series_name
                        .as_deref()
                        .is_some_and(|s| s.eq_ignore_ascii_case(sname))
                })
                .map(|m| m.id.clone())
                .collect()
        } else {
            vec![media_id.clone()]
        };
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn(async move {
                    let meta = fetch_tmdb_metadata(
                        &title,
                        year,
                        &api_key,
                        &cache,
                        &media_id,
                        Some(lang),
                    )
                    .await?;
                    let (dom, acc) = meta
                        .poster_path
                        .as_deref()
                        .map(|p| extract_dominant_colors(Path::new(p)))
                        .unwrap_or((None, None));
                    if let Some(ref d) = db {
                        for target_id in &sibling_ids {
                            let _ = d.update_cinema_tmdb_metadata(
                                target_id,
                                meta.poster_path.as_deref(),
                                meta.backdrop_path.as_deref(),
                                meta.overview.as_deref(),
                                meta.rating,
                                meta.year,
                                dom.as_deref(),
                                acc.as_deref(),
                            );
                        }
                    }
                    Ok::<_, String>((sibling_ids, meta, dom, acc))
                })
                .await;

            let _ = this.update(cx, |s, cx| {
                s.tmdb_busy = false;
                match res {
                    Ok(Ok((ids, meta, dom, acc))) => {
                        for mid in &ids {
                            if let Some(m) = s.media_items.iter_mut().find(|x| &x.id == mid) {
                                if let Some(ref p) = meta.poster_path {
                                    m.artwork_path = Some(p.clone());
                                }
                                if let Some(ref b) = meta.backdrop_path {
                                    m.backdrop_path = Some(b.clone());
                                }
                                if let Some(ref o) = meta.overview {
                                    m.overview = Some(o.clone());
                                }
                                if let Some(r) = meta.rating {
                                    m.rating = Some(r);
                                }
                                if let Some(y) = meta.year {
                                    m.year = Some(y);
                                }
                                if dom.is_some() {
                                    m.dominant_color = dom.clone();
                                }
                                if acc.is_some() {
                                    m.accent_color = acc.clone();
                                }
                            }
                            s.invalidate_media_image_caches(mid);
                        }
                        if let Some(cur) = &mut s.current_item
                            && ids.iter().any(|x| x == &cur.id)
                        {
                            if let Some(ref p) = meta.poster_path {
                                cur.artwork_path = Some(p.clone());
                            }
                            if let Some(ref b) = meta.backdrop_path {
                                cur.backdrop_path = Some(b.clone());
                            }
                            if let Some(ref o) = meta.overview {
                                cur.overview = Some(o.clone());
                            }
                            if let Some(r) = meta.rating {
                                cur.rating = Some(r);
                            }
                            if let Some(ref art_path) = meta.poster_path {
                                if let Some(old) = s.current_art.take() {
                                    s.retired_ui_images.push(old);
                                }
                                if let Some(old) = s.cinema_poster.take() {
                                    s.retired_ui_images.push(old);
                                }
                                let (img, vinyl) = load_art_pair_from_path(art_path);
                                s.current_art = img.clone();
                                s.current_art_vinyl = vinyl;
                                s.cinema_poster = img;
                                s.sync_smtc_metadata();
                            }
                        }
                        s.set_toast(
                            if vi {
                                "Đã đồng bộ Poster, Backdrop & Tóm tắt từ TMDB thành công!"
                            } else {
                                "Synced Poster, Backdrop & Overview from TMDB!"
                            },
                            false,
                        );
                    }
                    Ok(Err(e)) => s.set_toast(e, true),
                    Err(e) => s.set_toast(e.to_string(), true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn sync_all_cinema_tmdb(&mut self, cx: &mut Context<Self>) {
        let Some(api_key) = self.tmdb_api_key.clone().filter(|k| !k.trim().is_empty()) else {
            self.set_toast(
                if self.is_vi {
                    "Hãy nhập TMDB API Key trong Cài đặt trước khi đồng bộ kho phim."
                } else {
                    "Enter a TMDB API Key in Settings before syncing your movie library."
                },
                true,
            );
            cx.notify();
            return;
        };
        if self.tmdb_busy {
            return;
        }
        // Group videos by series (so each series only queries TMDB once) or standalone movie
        let mut targets: Vec<(String, Option<i32>, Vec<String>)> = Vec::new();
        let mut seen_series = HashSet::<String>::new();
        for m in self.media_items.iter().filter(|m| m.media_type == "video") {
            if m.backdrop_path.is_some() && m.overview.is_some() {
                continue;
            }
            if let Some(ref sname) = m.series_name {
                let key = sname.to_lowercase();
                if seen_series.insert(key) {
                    let ids: Vec<String> = self
                        .media_items
                        .iter()
                        .filter(|x| {
                            x.series_name
                                .as_deref()
                                .is_some_and(|s| s.eq_ignore_ascii_case(sname))
                        })
                        .map(|x| x.id.clone())
                        .collect();
                    targets.push((sname.clone(), m.year, ids));
                }
            } else {
                targets.push((m.title.clone(), m.year, vec![m.id.clone()]));
            }
        }
        if targets.is_empty() {
            self.set_toast(
                if self.is_vi {
                    "Toàn bộ kho phim đã có đủ thông tin TMDB."
                } else {
                    "All videos already have TMDB metadata."
                },
                false,
            );
            cx.notify();
            return;
        }
        let total = targets.len();
        self.tmdb_busy = true;
        self.tmdb_sync_progress = Some((0, total));
        let cache = self.cache_dir.clone();
        let db = self.db.clone();
        let rt = self.rt.clone();
        let vi = self.is_vi;
        let lang = if vi { "vi" } else { "en" };
        cx.notify();

        cx.spawn(async move |this, cx| {
            let mut updated_groups = 0usize;
            for (idx, (title, year, ids)) in targets.into_iter().enumerate() {
                let key_c = api_key.clone();
                let cache_c = cache.clone();
                let db_c = db.clone();
                let primary_id = ids[0].clone();
                let ids_bg = ids.clone();
                let ok = rt
                    .spawn(async move {
                        let meta = fetch_tmdb_metadata(
                            &title,
                            year,
                            &key_c,
                            &cache_c,
                            &primary_id,
                            Some(lang),
                        )
                        .await?;
                        let (dom, acc) = meta
                            .poster_path
                            .as_deref()
                            .map(|p| extract_dominant_colors(Path::new(p)))
                            .unwrap_or((None, None));
                        if let Some(ref d) = db_c {
                            for target_id in &ids_bg {
                                let _ = d.update_cinema_tmdb_metadata(
                                    target_id,
                                    meta.poster_path.as_deref(),
                                    meta.backdrop_path.as_deref(),
                                    meta.overview.as_deref(),
                                    meta.rating,
                                    meta.year,
                                    dom.as_deref(),
                                    acc.as_deref(),
                                );
                            }
                        }
                        Ok::<(), String>(())
                    })
                    .await
                    .is_ok_and(|r| r.is_ok());
                if ok {
                    updated_groups += 1;
                }
                let _ = this.update(cx, |s, cx| {
                    s.tmdb_sync_progress = Some((idx + 1, total));
                    for id in &ids {
                        s.invalidate_media_image_caches(id);
                    }
                    cx.notify();
                });
            }

            let _ = this.update(cx, |s, cx| {
                s.tmdb_busy = false;
                s.tmdb_sync_progress = None;
                if let Some(ref d) = s.db {
                    s.media_items = d.get_all_media(None).unwrap_or_default();
                }
                s.set_toast(
                    if vi {
                        format!("Đã đồng bộ TMDB cho {updated_groups}/{total} phim/bộ.")
                    } else {
                        format!("Synced TMDB metadata for {updated_groups}/{total} titles.")
                    },
                    false,
                );
                cx.notify();
            });
        })
        .detach();
    }

    pub fn import_m3u(&mut self, content: &str, cx: &mut Context<Self>) {
        let parsed = parse_m3u_content(content);
        let mut added = 0usize;
        if let Some(db) = &self.db {
            let mut existing_urls: HashSet<String> = self
                .media_items
                .iter()
                .filter_map(|m| m.stream_url.clone())
                .collect();
            let now_ms = chrono::Utc::now().timestamp_millis();
            for entry in parsed {
                if !existing_urls.insert(entry.url.clone()) {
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
                    video_fps: None,
                    video_codec: None,
                    video_pix_fmt: None,
                    color_transfer: None,
                    audio_codec: Some("HLS/Stream".into()),
                    container: Some("m3u8".into()),
                    audio_tracks: Vec::new(),
                    subtitle_tracks: Vec::new(),
                    chapters: Vec::new(),
                    artwork_path: entry.logo,
                    backdrop_path: None,
                    overview: None,
                    rating: None,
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
            let dirs: Vec<(PathBuf, String)> = self
                .folders
                .iter()
                .filter(|f| f.watch_enabled)
                .map(|f| (PathBuf::from(&f.path), f.kind.clone()))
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
        let (prog_tx, prog_rx) = mpsc::channel();
        self.scan_progress_rx = Some(prog_rx);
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
                    scan_folder_with_progress(&folder, "mixed", &db, &ff_guard, &cache, |ev| {
                        let _ = prog_tx.send(ev);
                    })
                })
                .await;

            let _ = this.update(cx, |s, cx| {
                s.scanning = false;
                s.scan_progress = None;
                s.scan_progress_rx = None;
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
                        s.set_toast(
                            if vi {
                                format!("Quét xong thư mục · cập nhật {n} tệp media")
                            } else {
                                format!("Folder scan complete · updated {n} media file(s)")
                            },
                            false,
                        );
                    }
                    Ok(Err(e)) => s.set_toast(e, true),
                    Err(e) => s.set_toast(e.to_string(), true),
                }
                if let Some(next_folder) = s.pending_scan_folders.pop() {
                    s.scan_folder_path(next_folder, cx);
                } else {
                    cx.notify();
                }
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
                self.retire_current_ui_images();
                self.current_item = None;
                self.current_art_vinyl = None;
                self.position_ms = 0;
                self.sync_smtc_playback();
            }
            for rid in &removed_ids {
                self.invalidate_media_image_caches(rid);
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

    /// Background startup check: silently notifies user via toast only when a newer release exists.
    pub fn trigger_silent_update_check(&mut self, cx: &mut Context<Self>) {
        if self.update_busy {
            return;
        }
        let vi = self.is_vi;
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn(async move {
                    tokio::time::sleep(Duration::from_secs(3)).await;
                    check_for_updates(APP_VERSION).await
                })
                .await;
            if let Ok(Ok(info)) = res
                && info.available
            {
                let _ = this.update(cx, |s, cx| {
                    let ver = info.latest_version.as_deref().unwrap_or("?");
                    let msg = if vi {
                        format!("Có bản cập nhật mới v{ver} — mở Cài đặt để nâng cấp (Ed25519)")
                    } else {
                        format!("Update v{ver} available — open Settings to upgrade (Ed25519)")
                    };
                    s.update_status = Some(msg.clone());
                    s.update_check = Some(info);
                    s.set_toast(msg, false);
                    cx.notify();
                });
            }
        })
        .detach();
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
                        s.flush_listening_session(false);
                        s.audio_engine.stop();
                        s.video_engine.stop();
                        s.pending_quit_for_update = true;
                        s.update_status = Some(if vi {
                            "Đã khởi chạy bộ cài cập nhật — đang thoát MinPlayer...".into()
                        } else {
                            "Update installer launched — exiting MinPlayer cleanly...".into()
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
        self.backdrop_revision = self.backdrop_revision.wrapping_add(1);
        let t = self.theme();
        minstudio_gpui::apply_gpui_theme(&t, Some(window), cx);
        self.persist_preferences();
        cx.notify();
    }
}

fn load_small_thumb_from_path(path: &str) -> Option<Arc<RenderImage>> {
    load_resized_image_from_path(path, 48, 48)
}

fn load_resized_image_from_path(path: &str, w: u32, h: u32) -> Option<Arc<RenderImage>> {
    let dyn_img = image::open(path).ok()?;
    let thumb = dyn_img
        .resize_to_fill(w, h, image::imageops::FilterType::Triangle)
        .to_rgba8();
    let (tw, th) = thumb.dimensions();
    rgba_to_render_image(tw, th, thumb.into_raw())
}

fn load_art_pair_from_path(path: &str) -> (Option<Arc<RenderImage>>, Option<VinylArtBuffer>) {
    let Ok(dyn_img) = image::open(path) else {
        return (None, None);
    };
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let render_img = rgba_to_render_image(w, h, rgba.into_raw());

    // High-resolution 512x512 square RGBA copy for crisp HiDPI rotating Vinyl Bloom disc
    let thumb = dyn_img
        .resize_to_fill(512, 512, image::imageops::FilterType::CatmullRom)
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
    fn all_7_tabs_and_9_eq_presets_present() {
        assert_eq!(PlayerTab::ALL.len(), 7);
        assert_eq!(EqPreset::ALL.len(), 9);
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
            stereo_balance: 3.0,
            night_mode: true,
            crossfade_secs: 25,
            custom_ffmpeg_path: Some(r"C:\ffmpeg\bin\ffmpeg.exe".into()),
            cinema_quality: CinemaQuality::Qhd1440,
            cinema_aspect: CinemaAspectRatio::Ratio21_9,
            cinema_hdr_tonemap: false,
            cinema_picture: PictureSettings::from_preset(PicturePreset::Vivid),
            cinema_show_remaining_time: true,
            cinema_sidebar_collapsed: true,
            subtitle_style: SubtitleStyleConfig {
                font_size_px: 80.0,
                bg_opacity: 5.0,
                color: SubtitleColorPreset::CinemaGold,
                secondary_color: SubtitleColorPreset::AuroraMint,
                position: SubtitlePosition::Top,
                render_mode: SubtitleRenderMode::GlassPill,
            },
            tmdb_api_key: Some("demo_tmdb_key".into()),
            auto_watch_folders: false,
            minimize_to_tray: true,
        };
        let parsed = AppPreferences::from_json(&prefs.to_json());
        assert!((parsed.volume - 2.0).abs() < 1e-5);
        assert!((parsed.stereo_balance - 1.0).abs() < 1e-5);
        assert!(parsed.night_mode);
        assert_eq!(parsed.crossfade_secs, 12);
        assert_eq!(parsed.cinema_aspect, CinemaAspectRatio::Ratio21_9);
        assert!(parsed.minimize_to_tray);
        assert_eq!(parsed.cinema_quality, CinemaQuality::Qhd1440);
        assert!(!parsed.cinema_hdr_tonemap);
        assert_eq!(parsed.cinema_picture.preset, PicturePreset::Vivid);
        assert!(parsed.cinema_show_remaining_time);
        assert!(parsed.cinema_sidebar_collapsed);
        assert!((parsed.subtitle_style.font_size_px - 32.0).abs() < 1e-5);
        assert!((parsed.subtitle_style.bg_opacity - 0.96).abs() < 1e-5);
        assert_eq!(parsed.subtitle_style.color, SubtitleColorPreset::CinemaGold);
        assert_eq!(
            parsed.subtitle_style.secondary_color,
            SubtitleColorPreset::AuroraMint
        );
        assert_eq!(parsed.subtitle_style.position, SubtitlePosition::Top);
        assert_eq!(
            parsed.subtitle_style.render_mode,
            SubtitleRenderMode::GlassPill
        );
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
        let lrc = tmp.join("track.lrc");
        let m3u = tmp.join("radio.m3u8");
        let txt = tmp.join("readme.txt");
        std::fs::write(&mp3, b"x").unwrap();
        std::fs::write(&srt, b"x").unwrap();
        std::fs::write(&lrc, b"x").unwrap();
        std::fs::write(&m3u, b"x").unwrap();
        std::fs::write(&txt, b"x").unwrap();

        let summary = classify_dropped_paths(&[
            sub_dir.clone(),
            mp3.clone(),
            srt.clone(),
            lrc.clone(),
            m3u.clone(),
            txt,
        ]);
        assert_eq!(summary.folders, vec![sub_dir]);
        assert_eq!(summary.media_files, vec![mp3]);
        assert_eq!(summary.subtitle_files, vec![srt]);
        assert_eq!(summary.lrc_files, vec![lrc]);
        assert_eq!(summary.m3u_files, vec![m3u]);
        assert!(is_likely_video_stream("https://tv.example/live.m3u8", None));
        assert!(!is_likely_video_stream("https://radio.example/stream.mp3", Some("Lo-Fi")));
        assert_eq!(EqPreset::Custom.label(), "Custom");

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
