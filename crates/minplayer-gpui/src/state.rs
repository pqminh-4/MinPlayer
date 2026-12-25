//! Shared reactive GPUI `PlayerStore` entity driving BOTH the Main Window and the Floating Mini-Player.
//!
//! Directly connects to `minplayer-core` (SQLite WAL, Lofty Scanner, FFmpeg Toolkit, LRCLIB Karaoke,
//! M3U Streams, Insights, Ed25519 Auto-Updater) and restores 100% of Tauri v1.2.1 features.

use crate::subtitle::{SubtitleCue, active_subtitle, parse_subtitles};
use crate::visualizer::{
    AudioTap, DspAnalyzer, VISUALIZER_SETTINGS_KEY, VinylArtBuffer, VisualizerConfig,
    VisualizerPalette, VisualizerPickerTab, VisualizerStyle, VjSurface,
};
use minplayer_core::db::Database;
use minplayer_core::lrc::{LrcLine, active_lrc_index, parse_lrc_lines};
use minplayer_core::media::ffmpeg::FfmpegToolkit;
use minplayer_core::media::scanner::scan_folder_with_progress;
use minplayer_core::models::{
    InsightsData, LibraryFolder, MediaItem, ParsedM3uEntry, Playlist, StoryboardInfo,
};
use minplayer_core::online::{lookup_lyrics, parse_m3u_content};
use minplayer_core::updater::{UpdateCheckResult, check_for_updates, download_and_install_update};
use minstudio_gpui::{
    AetherTheme, AppId, BackdropPreference, BackdropStatus, MoodId, ThemeMode,
    gpui_kit::{Context, RenderImage, Window},
    rgba_to_render_image,
};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, RwLock};
use tokio::runtime::Runtime;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// All 7 pages from MinPlayer Tauri v1.2.1 (Zero Hidden Features).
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
            (Self::Home, true) => "Trang chủ",
            (Self::Home, false) => "Home",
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
pub enum CompanionTab {
    Equalizer,
    Queue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
            (Self::Off, true) => "Lặp",
            (Self::Off, false) => "Repeat",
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EqPreset {
    Flat,
    BorealisHiFi,
    DeepBass,
    VocalAir,
    Cinema,
    Acoustic,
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
        }
    }

    pub const fn gains_db(self) -> [f32; 10] {
        match self {
            Self::Flat => [0.0; 10],
            Self::BorealisHiFi => [3.2, 2.4, 0.8, -0.4, 0.0, 1.2, 2.4, 3.0, 3.8, 2.8],
            Self::DeepBass => [6.5, 5.2, 3.4, 1.2, -0.5, -0.8, 0.0, 0.8, 1.2, 0.5],
            Self::VocalAir => [-2.0, -1.0, 0.5, 2.2, 3.6, 4.0, 3.2, 2.0, 1.4, 1.0],
            Self::Cinema => [4.8, 3.5, 1.5, 0.0, 1.8, 2.4, 1.6, 2.2, 3.0, 2.0],
            Self::Acoustic => [2.2, 1.6, 1.0, 0.4, 1.4, 1.8, 2.4, 2.6, 2.0, 1.4],
        }
    }
}

/// Builds a real FFmpeg 10-band equalizer + tempo audio filter graph for playback.
pub fn build_ffmpeg_audio_filter(
    eq_enabled: bool,
    eq_db: &[f32; 10],
    preamp_db: f32,
    speed: f32,
) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if eq_enabled {
        if preamp_db.abs() > 0.05 {
            parts.push(format!("volume={:.1}dB", preamp_db.clamp(-12.0, 12.0)));
        }
        for (i, &gain) in eq_db.iter().enumerate() {
            if gain.abs() > 0.1 {
                parts.push(format!(
                    "equalizer=f={}:width_type=o:width=1.0:g={:.1}",
                    EQ_HZ_NUM[i],
                    gain.clamp(-12.0, 12.0)
                ));
            }
        }
    }
    if (speed - 1.0).abs() > 0.02 {
        parts.push(format!("atempo={:.2}", speed.clamp(0.5, 2.0)));
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(","))
    }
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
    pub db: Option<Database>,
    pub ffmpeg: Arc<RwLock<FfmpegToolkit>>,
    pub cache_dir: PathBuf,
    ffplay_child: Option<Child>,

    // Theme & i18n
    pub theme_mode: ThemeMode,
    pub backdrop_pref: BackdropPreference,
    pub backdrop_status: BackdropStatus,
    pub mood: Option<MoodId>,
    pub is_vi: bool,

    // Navigation & overlays (Zero Hidden Features)
    pub active_tab: PlayerTab,
    pub companion_open: bool,
    pub companion_tab: CompanionTab,
    pub full_stage_mode: bool,
    pub sleep_modal_open: bool,
    pub command_palette_open: bool,
    pub mini_player_open: bool,
    pub mini_topmost: bool,

    // Library, Playlists, Streams, Insights
    pub media_items: Vec<MediaItem>,
    pub folders: Vec<LibraryFolder>,
    pub playlists: Vec<Playlist>,
    pub insights: Option<InsightsData>,
    pub m3u_entries: Vec<ParsedM3uEntry>,
    pub scanning: bool,

    // Active Playback + Queue
    pub queue: Vec<MediaItem>,
    pub current_item: Option<MediaItem>,
    pub current_art: Option<Arc<RenderImage>>,
    pub current_art_vinyl: Option<VinylArtBuffer>,
    pub is_playing: bool,
    pub position_ms: i64,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub playback_speed: f32,

    // Aurora Visualizer v3 (Real-Time WASAPI FFT 2048 + Shader/VJ HDR Bloom + 12 Styles × 8 Palettes)
    pub audio_tap: AudioTap,
    pub dsp: DspAnalyzer,
    pub viz_config: VisualizerConfig,
    pub main_viz_surface: Arc<Mutex<VjSurface>>,
    pub mini_viz_surface: Arc<Mutex<VjSurface>>,
    pub viz_picker_open: bool,
    pub viz_picker_tab: VisualizerPickerTab,
    auto_cycle_elapsed_secs: f32,

    // 10-Band Equalizer
    pub eq_enabled: bool,
    pub eq_preset: EqPreset,
    pub eq_gains_db: [f32; 10],
    pub eq_preamp_db: f32,

    // Lyrics (LRCLIB / local .lrc)
    pub lrc_lines: Vec<LrcLine>,
    pub plain_lyrics: Option<String>,
    pub lyrics_source: String,

    // Cinema Pro (Multi-Audio Dubbing, Subtitles, Storyboard)
    pub selected_audio_track: usize,
    pub selected_subtitle_track: Option<usize>,
    pub subtitle_cues: Vec<SubtitleCue>,
    pub subtitle_offset_ms: i64,
    pub storyboard: Option<StoryboardInfo>,
    pub cinema_poster: Option<Arc<RenderImage>>,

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
        self.stop_audio_process();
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
        let data_dir = dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("MinPlayer");
        let cache_dir = data_dir.join("cache");
        let _ = std::fs::create_dir_all(&cache_dir);

        let ffmpeg = Arc::new(RwLock::new(FfmpegToolkit::detect(None)));
        let (db, media_items, folders, playlists, insights, viz_config, toast) =
            match Database::open(data_dir.join("minplayer.db")) {
                Ok(db) => {
                    let items = db.get_all_media(None).unwrap_or_default();
                    let folders = db.list_folders().unwrap_or_default();
                    let playlists = db.list_playlists().unwrap_or_default();
                    let insights = db.get_insights().ok();
                    let saved_viz = db
                        .get_all_settings()
                        .ok()
                        .and_then(|m| m.get(VISUALIZER_SETTINGS_KEY).cloned())
                        .map(|raw| VisualizerConfig::from_json(&raw))
                        .unwrap_or_default();
                    (Some(db), items, folders, playlists, insights, saved_viz, None)
                }
                Err(e) => (
                    None,
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                    None,
                    VisualizerConfig::default(),
                    Some((format!("SQLite: {e}"), true)),
                ),
            };

        let queue: Vec<MediaItem> = media_items.iter().take(24).cloned().collect();
        let current_item = media_items.first().cloned();
        let (current_art, current_art_vinyl) = current_item
            .as_ref()
            .and_then(|it| it.artwork_path.as_deref())
            .map(load_art_pair_from_path)
            .unwrap_or((None, None));
        let (mw, mh) = viz_config.quality.dimensions();

        Self {
            rt,
            db,
            ffmpeg,
            cache_dir,
            ffplay_child: None,
            theme_mode: ThemeMode::VisionGlass,
            backdrop_pref: BackdropPreference::Win11Acrylic,
            backdrop_status: BackdropStatus::AcrylicActive,
            mood: None,
            is_vi: true,
            active_tab: PlayerTab::Music,
            companion_open: true,
            companion_tab: CompanionTab::Equalizer,
            full_stage_mode: false,
            sleep_modal_open: false,
            command_palette_open: false,
            mini_player_open: false,
            mini_topmost: true,
            media_items,
            folders,
            playlists,
            insights,
            m3u_entries: Vec::new(),
            scanning: false,
            queue,
            current_item,
            current_art,
            current_art_vinyl,
            is_playing: false,
            position_ms: 0,
            volume: 0.82,
            shuffle: false,
            repeat: RepeatMode::Off,
            playback_speed: 1.0,
            audio_tap: AudioTap::start_live(),
            dsp: DspAnalyzer::new(),
            viz_config,
            main_viz_surface: Arc::new(Mutex::new(VjSurface::new(mw, mh, false))),
            mini_viz_surface: Arc::new(Mutex::new(VjSurface::new(320, 96, true))),
            viz_picker_open: false,
            viz_picker_tab: VisualizerPickerTab::Styles,
            auto_cycle_elapsed_secs: 0.0,
            eq_enabled: true,
            eq_preset: EqPreset::BorealisHiFi,
            eq_gains_db: EqPreset::BorealisHiFi.gains_db(),
            eq_preamp_db: 1.8,
            lrc_lines: Vec::new(),
            plain_lyrics: None,
            lyrics_source: "none".into(),
            selected_audio_track: 0,
            selected_subtitle_track: Some(0),
            subtitle_cues: Vec::new(),
            subtitle_offset_ms: 0,
            storyboard: None,
            cinema_poster: None,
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

    pub fn tick_frame(&mut self, dt_ms: i64, cx: &mut Context<Self>) {
        let dt_secs = (dt_ms as f32 / 1000.0).clamp(0.004, 0.05);

        // Auto-cycle visualizer style smoothly every 45 seconds while playing
        if self.is_playing && self.viz_config.auto_cycle && self.viz_config.style.is_active() {
            self.auto_cycle_elapsed_secs += dt_secs;
            if self.auto_cycle_elapsed_secs >= 45.0 {
                self.auto_cycle_elapsed_secs = 0.0;
                self.viz_config.style = self.viz_config.style.next();
            }
        }

        // Advance Real-Time WASAPI 2048-pt FFT DSP + Beat Detector + Gravity Peaks
        let render_main = self.active_tab == PlayerTab::Music || self.full_stage_mode;
        let render_mini = self.mini_player_open;
        if render_main || render_mini {
            self.dsp.update(
                &self.audio_tap,
                self.is_playing,
                &self.eq_gains_db,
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

        if self.is_playing {
            let scaled = (dt_ms as f32 * self.playback_speed).round() as i64;
            self.position_ms += scaled.max(1);
            if let Some(item) = self.current_item.clone()
                && item.duration_ms > 0
                && self.position_ms >= item.duration_ms
            {
                if matches!(self.sleep_mode, SleepTimerMode::EndOfTrack) {
                    self.sleep_mode = SleepTimerMode::Off;
                    self.pause(cx);
                } else if self.repeat == RepeatMode::One {
                    self.seek_to(0, cx);
                } else {
                    self.next_track(cx);
                }
            }
        }
        cx.notify();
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

    pub fn play_item(&mut self, item: MediaItem, cx: &mut Context<Self>) {
        self.position_ms = 0;
        self.is_playing = true;
        self.selected_audio_track = 0;
        self.selected_subtitle_track = if item.subtitle_tracks.is_empty() {
            None
        } else {
            Some(0)
        };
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
        self.storyboard = None;
        self.lyrics_source = "loading".into();

        if item.media_type == "video" {
            self.active_tab = PlayerTab::Cinema;
        }
        if !self.queue.iter().any(|q| q.id == item.id) {
            self.queue.insert(0, item.clone());
        }
        if let Some(db) = &self.db {
            let _ = db.record_play(&item.id, 0);
            self.insights = db.get_insights().ok();
        }

        // Load sidecar subtitle if present
        if let Some(sub) = item
            .subtitle_tracks
            .first()
            .and_then(|s| s.external_path.as_deref())
            && let Ok(text) = std::fs::read_to_string(sub)
        {
            self.subtitle_cues = parse_subtitles(&text);
        }

        self.spawn_playback_process(&item, 0);

        // Async LRCLIB / local lyrics lookup
        let id = item.id.clone();
        let file_path = item.file_path.clone();
        let lyrics_path = item.lyrics_path.clone();
        let title = item.title.clone();
        let artist = item.artist.clone();
        let album = item.album.clone();
        let duration_ms = item.duration_ms;
        let rt = self.rt.clone();

        self.current_item = Some(item);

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

        cx.notify();
    }

    pub fn toggle_play_pause(&mut self, cx: &mut Context<Self>) {
        if self.is_playing {
            self.pause(cx);
        } else if let Some(item) = self.current_item.clone() {
            self.is_playing = true;
            let pos = self.position_ms;
            self.spawn_playback_process(&item, pos);
            cx.notify();
        } else if let Some(first) = self.media_items.first().cloned() {
            self.play_item(first, cx);
        }
    }

    pub fn pause(&mut self, cx: &mut Context<Self>) {
        self.is_playing = false;
        self.stop_audio_process();
        if let (Some(db), Some(item)) = (&self.db, &self.current_item) {
            let _ = db.update_resume_progress(&item.id, self.position_ms, false);
        }
        cx.notify();
    }

    pub fn seek_to(&mut self, ms: i64, cx: &mut Context<Self>) {
        let clamped = self
            .current_item
            .as_ref()
            .map(|i| ms.clamp(0, i.duration_ms.max(1)))
            .unwrap_or(0);
        self.position_ms = clamped;
        if self.is_playing
            && let Some(item) = self.current_item.clone()
        {
            self.spawn_playback_process(&item, clamped);
        }
        cx.notify();
    }

    pub fn next_track(&mut self, cx: &mut Context<Self>) {
        let list = if !self.queue.is_empty() {
            &self.queue
        } else {
            &self.media_items
        };
        if list.is_empty() {
            return;
        }
        let next_idx = self
            .current_item
            .as_ref()
            .and_then(|cur| list.iter().position(|x| x.id == cur.id))
            .map(|idx| (idx + 1) % list.len())
            .unwrap_or(0);
        let next = list[next_idx].clone();
        self.play_item(next, cx);
    }

    pub fn prev_track(&mut self, cx: &mut Context<Self>) {
        if self.position_ms > 4000 {
            self.seek_to(0, cx);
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
        self.play_item(prev, cx);
    }

    pub fn set_eq_preset(&mut self, preset: EqPreset, cx: &mut Context<Self>) {
        self.eq_preset = preset;
        self.eq_gains_db = preset.gains_db();
        self.restart_playback_if_playing();
        cx.notify();
    }

    pub fn adjust_eq_band(&mut self, band: usize, delta_db: f32, cx: &mut Context<Self>) {
        if band < 10 {
            self.eq_gains_db[band] = (self.eq_gains_db[band] + delta_db).clamp(-12.0, 12.0);
            self.restart_playback_if_playing();
            cx.notify();
        }
    }

    pub fn set_volume(&mut self, vol: f32, cx: &mut Context<Self>) {
        self.volume = vol.clamp(0.0, 1.0);
        self.restart_playback_if_playing();
        cx.notify();
    }

    pub fn set_speed(&mut self, speed: f32, cx: &mut Context<Self>) {
        self.playback_speed = speed.clamp(0.5, 2.0);
        self.restart_playback_if_playing();
        cx.notify();
    }

    pub fn select_audio_track(&mut self, idx: usize, cx: &mut Context<Self>) {
        self.selected_audio_track = idx;
        self.restart_playback_if_playing();
        cx.notify();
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

    pub fn toggle_favorite_current(&mut self, cx: &mut Context<Self>) {
        if let (Some(db), Some(cur)) = (&self.db, &mut self.current_item)
            && let Ok(fav) = db.toggle_favorite(&cur.id)
        {
            cur.is_favorite = fav;
            if let Some(m) = self.media_items.iter_mut().find(|x| x.id == cur.id) {
                m.is_favorite = fav;
            }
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
            self.playlists.push(pl);
            self.toast = Some((format!("Đã tạo danh sách phát \"{trimmed}\""), false));
            cx.notify();
        }
    }

    pub fn add_current_to_playlist(&mut self, playlist_id: &str, cx: &mut Context<Self>) {
        if let (Some(db), Some(cur)) = (&self.db, &self.current_item)
            && db.add_item_to_playlist(playlist_id, &cur.id).is_ok()
        {
            self.playlists = db.list_playlists().unwrap_or_default();
            self.toast = Some((format!("Đã thêm \"{}\" vào danh sách phát", cur.title), false));
            cx.notify();
        }
    }

    pub fn delete_playlist(&mut self, playlist_id: &str, cx: &mut Context<Self>) {
        if let Some(db) = &self.db
            && db.delete_playlist(playlist_id).is_ok()
        {
            self.playlists.retain(|p| p.id != playlist_id);
            cx.notify();
        }
    }

    pub fn import_m3u(&mut self, content: &str, cx: &mut Context<Self>) {
        let parsed = parse_m3u_content(content);
        let count = parsed.len();
        self.m3u_entries = parsed;
        self.toast = Some((format!("Đã phân tích {count} kênh phát trực tuyến M3U"), false));
        cx.notify();
    }

    pub fn play_stream_entry(&mut self, entry: &ParsedM3uEntry, cx: &mut Context<Self>) {
        let item = MediaItem {
            id: format!("stream-{}", uuid::Uuid::new_v4()),
            file_path: None,
            stream_url: Some(entry.url.clone()),
            media_type: "stream".into(),
            title: entry.title.clone(),
            artist: entry.group.clone(),
            album: Some("M3U Online Stream".into()),
            album_artist: None,
            genre: entry.group.clone(),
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
            play_count: 1,
            is_favorite: false,
            last_played_at: None,
            added_at: chrono::Utc::now().timestamp(),
            file_mtime: None,
            needs_transcode: false,
        };
        self.play_item(item, cx);
    }

    pub fn pick_and_scan_folder(&mut self, cx: &mut Context<Self>) {
        let Some(db) = self.db.clone() else {
            return;
        };
        self.scanning = true;
        let ffmpeg = self.ffmpeg.clone();
        let cache = self.cache_dir.clone();
        let rt = self.rt.clone();
        cx.notify();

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

            let Some(folder) = picked else {
                let _ = this.update(cx, |s, cx| {
                    s.scanning = false;
                    cx.notify();
                });
                return;
            };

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
                        s.queue = s.media_items.iter().take(24).cloned().collect();
                    }
                }
                match res {
                    Ok(Ok(n)) => {
                        s.toast = Some((format!("Quét xong thư mục · cập nhật {n} tệp media"), false));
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
        if let Some(db) = &self.db
            && db.remove_folder(folder_id).is_ok()
        {
            self.folders = db.list_folders().unwrap_or_default();
            self.media_items = db.get_all_media(None).unwrap_or_default();
            cx.notify();
        }
    }

    pub fn trigger_update_check(&mut self, cx: &mut Context<Self>) {
        if self.update_busy {
            return;
        }
        self.update_busy = true;
        self.update_status = Some("Đang kiểm tra phát hành mới (Ed25519)...".into());
        let rt = self.rt.clone();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = rt.spawn(async move { check_for_updates().await }).await;
            let _ = this.update(cx, |s, cx| {
                s.update_busy = false;
                match res {
                    Ok(Ok(info)) => {
                        let msg = if info.available {
                            format!(
                                "Có bản mới v{} (hiện tại v{})",
                                info.latest_version.as_deref().unwrap_or("?"),
                                info.current_version
                            )
                        } else {
                            format!("MinPlayer v{} đang là phiên bản mới nhất!", info.current_version)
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
        self.update_busy = true;
        self.update_status = Some("Đang tải bộ cài & xác thực chữ ký Ed25519...".into());
        let rt = self.rt.clone();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn(async move { download_and_install_update().await })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.update_busy = false;
                match res {
                    Ok(Ok(true)) => {
                        s.stop_audio_process();
                        s.update_status = Some("Đã khởi chạy bộ cài cập nhật!".into());
                    }
                    Ok(Ok(false)) => s.update_status = Some("Không có bản cài mới.".into()),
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
        cx.notify();
    }

    fn restart_playback_if_playing(&mut self) {
        if self.is_playing
            && let Some(item) = self.current_item.clone()
        {
            let pos = self.position_ms;
            self.spawn_playback_process(&item, pos);
        }
    }

    fn spawn_playback_process(&mut self, item: &MediaItem, start_ms: i64) {
        self.stop_audio_process();
        let target = item
            .file_path
            .as_deref()
            .or(item.stream_url.as_deref());
        let Some(src) = target else {
            return;
        };

        let ffplay_bin = self
            .ffmpeg
            .read()
            .ok()
            .map(|tk| {
                let p = PathBuf::from(&tk.ffmpeg_bin);
                if p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case("ffmpeg.exe"))
                {
                    let cand = p.with_file_name("ffplay.exe");
                    if cand.exists() {
                        return cand.to_string_lossy().into_owned();
                    }
                }
                "ffplay".to_string()
            })
            .unwrap_or_else(|| "ffplay".to_string());

        let mut cmd = Command::new(ffplay_bin);
        cmd.args(["-nodisp", "-autoexit", "-loglevel", "quiet"]);
        if start_ms > 0 {
            cmd.args(["-ss", &format!("{:.2}", start_ms as f64 / 1000.0)]);
        }
        let vol = ((self.volume * 100.0).round() as i32).clamp(0, 100);
        cmd.args(["-volume", &vol.to_string()]);
        if let Some(track) = item.audio_tracks.get(self.selected_audio_track) {
            cmd.args(["-ast", &track.stream_index.to_string()]);
        }
        if let Some(af) = build_ffmpeg_audio_filter(
            self.eq_enabled,
            &self.eq_gains_db,
            self.eq_preamp_db,
            self.playback_speed,
        ) {
            cmd.args(["-af", &af]);
        }
        cmd.arg(src)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        if let Ok(child) = cmd.spawn() {
            self.ffplay_child = Some(child);
        }
    }

    pub fn stop_audio_process(&mut self) {
        if let Some(mut child) = self.ffplay_child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn load_art_pair_from_path(path: &str) -> (Option<Arc<RenderImage>>, Option<VinylArtBuffer>) {
    let Ok(dyn_img) = image::open(path) else {
        return (None, None);
    };
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let render_img = rgba_to_render_image(w, h, rgba.into_raw());

    // Compact 128x128 square RGBA copy for real-time rotating Vinyl Bloom disc sampling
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
    fn ffmpeg_filter_graph_includes_eq_and_tempo() {
        let af = build_ffmpeg_audio_filter(true, &EqPreset::BorealisHiFi.gains_db(), 1.5, 1.25)
            .expect("filter graph");
        assert!(af.contains("volume=1.5dB"));
        assert!(af.contains("equalizer=f=32"));
        assert!(af.contains("atempo=1.25"));
    }

    #[test]
    fn format_ms_handles_hours_and_minutes() {
        assert_eq!(format_ms(134_000), "02:14");
        assert_eq!(format_ms(3_725_000), "01:02:05");
    }
}
