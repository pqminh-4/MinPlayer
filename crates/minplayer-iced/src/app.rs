//! Multi-window Pure Rust Native Iced 0.14 UI for MinPlayer
//! (MinDesign v3.2 — Option 4: Tactile Aurora Glass · Borealis Emerald + 6 Shared Moods).
//! Directly consumes `minplayer-core` (SQLite WAL, Lofty Scanner, FFmpeg Toolkit, LRCLIB Karaoke, M3U).

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use iced::widget::{
    button, column, container, image as iced_image, progress_bar, row, scrollable, slider, stack,
    text, text_input, Space,
};
use iced::{window, Alignment, Element, Length, Padding, Point, Size, Subscription, Task, Theme};
use minplayer_core::db::Database;
use minplayer_core::lrc::{active_lrc_index, parse_lrc_lines, LrcLine};
use minplayer_core::media::ffmpeg::FfmpegToolkit;
use minplayer_core::media::scanner::scan_folder_with_progress;
use minplayer_core::models::{
    InsightsData, LibraryFolder, LyricsLookupResponse, MediaItem, ParsedM3uEntry, Playlist,
};
use minplayer_core::online::{lookup_lyrics, parse_m3u_content};
use minplayer_core::updater::{
    check_for_updates, download_and_install_update, UpdateCheckResult,
};
use minstudio_ui::chrome::{crafted_by_badge, minstudio_logo, spatial_header, TitlebarProps};
use minstudio_ui::dock::{
    bottom_action_dock, left_floating_dock, spatial_shell, DockItem, FloatingDockState,
    SpatialShellProps,
};
use minstudio_ui::fonts::{
    DISPLAY_BOLD, DISPLAY_SEMIBOLD, MONO_BOLD, MONO_MEDIUM, UI_MEDIUM, UI_REGULAR, UI_SEMIBOLD,
};
use minstudio_ui::shaders::aurora_backdrop;
use minstudio_ui::theme::{
    badge_pill_style, ghost_btn_style, glass_input_style, glass_progress_style,
    glass_scrollable_style, glass_slider_style, inset_box_style, tactile_slab_style,
    tactile_white_cta_style, window_shell_style, StudioTheme,
};
use minstudio_ui::widgets::{metric_tile, section_heading};
use minstudio_ui::{
    apply_window_backdrop_for_window, AppId, BackdropBlurMode, BackdropStatus, GlassSettings,
    LayoutPreset, MoodId, ThemeMode,
};

const APP_ICON_PNG: &[u8] = include_bytes!("../../../src-tauri/icons/128x128.png");

pub fn load_window_icon() -> Option<window::Icon> {
    let img = image::load_from_memory(APP_ICON_PNG).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    window::icon::from_rgba(img.into_raw(), w, h).ok()
}

use crate::spectrum::{sonic_cover_canvas, spectrum_canvas};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    Main,
    MiniPlayer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerTab {
    Stage,
    Library,
    Playlists,
    Insights,
    Streams,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanionPanel {
    UpNext,
    Equalizer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EqPreset {
    Flat,
    BorealisHiFi,
    DeepBass,
    VocalAir,
}

impl EqPreset {
    pub const ALL: [Self; 4] = [Self::Flat, Self::BorealisHiFi, Self::DeepBass, Self::VocalAir];

    pub const fn gains(self) -> [f32; 5] {
        match self {
            Self::Flat => [1.0, 1.0, 1.0, 1.0, 1.0],
            Self::BorealisHiFi => [1.14, 1.04, 0.96, 1.08, 1.16],
            Self::DeepBass => [1.26, 1.18, 0.94, 0.92, 0.96],
            Self::VocalAir => [0.90, 1.02, 1.22, 1.16, 1.08],
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Flat => "Flat",
            Self::BorealisHiFi => "Borealis Hi-Fi",
            Self::DeepBass => "Sub Bass",
            Self::VocalAir => "Vocal Air",
        }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    WindowOpened(WindowKind, window::Id),
    WindowCloseRequested(window::Id),
    WindowClosed(window::Id),
    DragWindow(window::Id),
    MinimizeWindow(window::Id),
    ToggleMaximize(window::Id),
    CloseWindow(window::Id),
    ToggleMiniPlayer,

    // MinDesign v3.2 Option 4 (Tactile Aurora Glass) + 6 Shared Moods + Live Glass Settings
    BackdropApplied(BackdropStatus),
    #[allow(dead_code)]
    CycleThemeMode,
    SetThemeMode(ThemeMode),
    ToggleGlassPanel,
    ApplyGlassSettings(GlassSettings),
    SetBackdropFrost(f32),
    SetMenuExpandedFrost(f32),
    SetBackdropBlurMode(BackdropBlurMode),
    DockHover(bool),
    ToggleDockPin,
    DockAnimTick(Instant),
    CursorMoved(window::Id, [f32; 2]),
    WindowResized(window::Id, f32, f32),
    SelectMood(Option<MoodId>),
    ToggleLanguage,
    SelectTab(PlayerTab),
    SelectCompanionPanel(CompanionPanel),
    SelectEqPreset(EqPreset),
    SetEqBand(usize, f32),

    // Library & Folder Scanning
    AddFolder,
    FolderPicked(Option<PathBuf>),
    FolderScanned(Result<(usize, usize), String>),
    SearchChanged(String),
    FilterMediaType(Option<String>),
    ToggleFavorite(String),

    // Playback & Karaoke LRCLIB
    PlayItem(String),
    TogglePlayPause,
    NextTrack,
    PrevTrack,
    SeekTo(f32),
    VolumeChanged(f32),
    Tick,
    LyricsLoaded(String, LyricsLookupResponse),

    // Playlists & M3U Streams
    PlaylistNameChanged(String),
    CreatePlaylist,
    DeletePlaylist(String),
    M3uInputChanged(String),
    ParseM3u,
    // Auto-Updater (Ed25519 Minisign)
    CheckForUpdates,
    UpdateCheckDone(Result<UpdateCheckResult, String>),
    SilentUpdateCheckDone(Result<UpdateCheckResult, String>),
    InstallUpdate,
    UpdateInstallDone(Result<bool, String>),

    DismissToast,
}

pub struct MinPlayerApp {
    db: Option<Database>,
    ffmpeg: Arc<RwLock<FfmpegToolkit>>,
    cache_dir: PathBuf,
    ffplay_child: Option<Child>,

    windows: HashMap<window::Id, WindowKind>,
    main_id: Option<window::Id>,
    mini_id: Option<window::Id>,

    theme_mode: ThemeMode,
    layout_preset: LayoutPreset,
    backdrop_status: BackdropStatus,
    glass: GlassSettings,
    dock: FloatingDockState,
    glass_panel_open: bool,
    cursor_norm: [f32; 2],
    main_size: Size,
    last_dock_tick: Option<Instant>,
    mood: Option<MoodId>,
    is_vi: bool,
    active_tab: PlayerTab,
    companion_panel: CompanionPanel,
    eq_preset: EqPreset,
    eq_gains: [f32; 5],

    media_items: Vec<MediaItem>,
    folders: Vec<LibraryFolder>,
    playlists: Vec<Playlist>,
    insights: Option<InsightsData>,
    search_query: String,
    media_type_filter: Option<String>,
    scanning: bool,

    current_item: Option<MediaItem>,
    current_art: Option<iced_image::Handle>,
    is_playing: bool,
    position_ms: i64,
    volume: f32,
    ambilight_phase: f32,

    lrc_lines: Vec<LrcLine>,
    plain_lyrics: Option<String>,
    lyrics_source: String,

    playlist_draft: String,
    m3u_draft: String,
    m3u_entries: Vec<ParsedM3uEntry>,

    // Ed25519 Minisign Auto-Updater
    update_check: Option<UpdateCheckResult>,
    update_busy: bool,
    update_status: Option<String>,

    toast: Option<(String, bool)>,
}

impl Drop for MinPlayerApp {
    fn drop(&mut self) {
        self.stop_audio_process();
    }
}

impl MinPlayerApp {
    pub fn boot() -> (Self, Task<Message>) {
        let data_dir = dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("MinPlayer");
        let cache_dir = data_dir.join("cache");
        let _ = std::fs::create_dir_all(&cache_dir);

        let ffmpeg = Arc::new(RwLock::new(FfmpegToolkit::detect(None)));
        let (db, items, folders, playlists, insights, boot_err) =
            match Database::open(data_dir.join("minplayer.db")) {
                Ok(db) => {
                    let items = db.get_all_media(None).unwrap_or_default();
                    let folders = db.list_folders().unwrap_or_default();
                    let playlists = db.list_playlists().unwrap_or_default();
                    let insights = db.get_insights().ok();
                    (Some(db), items, folders, playlists, insights, None)
                }
                Err(err) => (
                    None,
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                    None,
                    Some((format!("SQLite error: {err}"), true)),
                ),
            };

        let first_item = items.first().cloned();
        let first_art = first_item
            .as_ref()
            .and_then(|it| it.artwork_path.as_deref())
            .filter(|p| PathBuf::from(p).is_file())
            .map(iced_image::Handle::from_path);

        let mut main_settings = window::Settings {
            size: Size::new(1260.0, 800.0),
            min_size: Some(Size::new(940.0, 620.0)),
            position: window::Position::Centered,
            decorations: false,
            resizable: true,
            transparent: true,
            icon: load_window_icon(),
            ..Default::default()
        };
        #[cfg(target_os = "windows")]
        {
            main_settings.platform_specific.undecorated_shadow = true;
            main_settings.platform_specific.corner_preference =
                window::settings::platform::CornerPreference::Round;
        }
        let (main_id, open_main) = window::open(main_settings);
        let mut windows = HashMap::new();
        windows.insert(main_id, WindowKind::Main);

        let layout_preset = LayoutPreset::default_for_app(AppId::MinPlayer);
        let app = Self {
            db,
            ffmpeg,
            cache_dir,
            ffplay_child: None,
            windows,
            main_id: Some(main_id),
            mini_id: None,
            theme_mode: ThemeMode::VisionGlass,
            layout_preset,
            backdrop_status: BackdropStatus::AcrylicActive,
            glass: GlassSettings::balanced(),
            dock: layout_preset.initial_dock_state(),
            glass_panel_open: false,
            cursor_norm: [-1.0, -1.0],
            main_size: Size::new(1260.0, 800.0),
            last_dock_tick: None,
            mood: None, // Borealis Emerald signature default
            is_vi: true,
            active_tab: PlayerTab::Stage,
            companion_panel: CompanionPanel::UpNext,
            eq_preset: EqPreset::BorealisHiFi,
            eq_gains: EqPreset::BorealisHiFi.gains(),
            media_items: items,
            folders,
            playlists,
            insights,
            search_query: String::new(),
            media_type_filter: None,
            scanning: false,
            current_item: first_item,
            current_art: first_art,
            is_playing: false,
            position_ms: 0,
            volume: 0.85,
            ambilight_phase: 0.0,
            lrc_lines: Vec::new(),
            plain_lyrics: None,
            lyrics_source: "none".into(),
            playlist_draft: String::new(),
            m3u_draft: String::new(),
            m3u_entries: Vec::new(),
            update_check: None,
            update_busy: false,
            update_status: None,
            toast: boot_err,
        };

        (
            app,
            Task::batch([
                open_main.map(|id| Message::WindowOpened(WindowKind::Main, id)),
                Task::perform(check_for_updates(), Message::SilentUpdateCheckDone),
            ]),
        )
    }

    pub fn studio_theme(&self) -> StudioTheme {
        StudioTheme::with_glass(
            AppId::MinPlayer,
            self.theme_mode,
            self.mood,
            self.backdrop_status,
            self.glass,
        )
    }

    pub fn title(&self, id: window::Id) -> String {
        match self.windows.get(&id) {
            Some(WindowKind::MiniPlayer) => "MinPlayer Mini-Deck".into(),
            _ => format!("MinPlayer v{} · MinStudio", env!("CARGO_PKG_VERSION")),
        }
    }

    pub fn theme(&self, id: window::Id) -> Theme {
        let t = self.studio_theme();
        match self.windows.get(&id).copied() {
            Some(WindowKind::MiniPlayer) => Theme::custom(
                "MinPlayer MiniDeck",
                iced::theme::Palette {
                    background: t.canvas,
                    text: t.text_primary,
                    primary: t.accent_from,
                    success: t.ok,
                    warning: t.warn,
                    danger: t.danger,
                },
            ),
            _ => t.iced_theme(),
        }
    }

    pub fn style(&self, theme: &Theme) -> iced::theme::Style {
        let p = theme.palette();
        iced::theme::Style {
            background_color: p.background,
            text_color: p.text,
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let close_req = window::close_requests().map(Message::WindowCloseRequested);
        let close_done = window::close_events().map(Message::WindowClosed);
        let win_events = if self.theme_mode == ThemeMode::OpticalLite {
            iced::event::listen_with(listen_player_events_lite)
        } else {
            iced::event::listen_with(listen_player_events_full)
        };
        let mut subs = vec![close_req, close_done, win_events];
        if self.is_playing {
            subs.push(iced::time::every(Duration::from_millis(50)).map(|_| Message::Tick));
        }
        if self.dock.is_animating() {
            subs.push(window::frames().map(Message::DockAnimTick));
        }
        Subscription::batch(subs)
    }

    fn sync_main_backdrop(&self) -> Task<Message> {
        if let Some(id) = self.main_id {
            apply_window_backdrop_for_window(
                id,
                self.theme_mode,
                self.glass.blur_mode,
                Message::BackdropApplied,
            )
        } else {
            Task::none()
        }
    }

    pub fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::WindowOpened(kind, id) => {
                self.windows.insert(id, kind);
                match kind {
                    WindowKind::Main => {
                        self.main_id = Some(id);
                        self.sync_main_backdrop()
                    }
                    WindowKind::MiniPlayer => {
                        self.mini_id = Some(id);
                        Task::none()
                    }
                }
            }
            Message::WindowCloseRequested(id) => {
                if self.windows.get(&id) == Some(&WindowKind::Main) {
                    self.stop_audio_process();
                    let tasks: Vec<Task<Message>> =
                        self.windows.keys().copied().map(window::close).collect();
                    return Task::batch(tasks);
                }
                window::close(id)
            }
            Message::WindowClosed(id) => {
                let kind = self.windows.remove(&id);
                if kind == Some(WindowKind::MiniPlayer) {
                    self.mini_id = None;
                }
                if kind == Some(WindowKind::Main) {
                    self.main_id = None;
                }
                if self.windows.is_empty() {
                    iced::exit()
                } else {
                    Task::none()
                }
            }
            Message::DragWindow(id) => window::drag(id),
            Message::MinimizeWindow(id) => window::minimize(id, true),
            Message::ToggleMaximize(id) => window::toggle_maximize(id),
            Message::CloseWindow(id) => self.update(Message::WindowCloseRequested(id)),

            Message::ToggleMiniPlayer => {
                if let Some(mid) = self.mini_id {
                    return window::close(mid);
                }
                let mut mini_settings = window::Settings {
                    size: Size::new(392.0, 134.0),
                    min_size: Some(Size::new(340.0, 120.0)),
                    position: window::Position::Specific(Point::new(80.0, 80.0)),
                    decorations: false,
                    resizable: false,
                    level: window::Level::AlwaysOnTop,
                    transparent: false,
                    icon: load_window_icon(),
                    ..Default::default()
                };
                #[cfg(target_os = "windows")]
                {
                    mini_settings.platform_specific.corner_preference =
                        window::settings::platform::CornerPreference::Round;
                }
                let (id, open_task) = window::open(mini_settings);
                self.windows.insert(id, WindowKind::MiniPlayer);
                self.mini_id = Some(id);
                open_task.map(|id| Message::WindowOpened(WindowKind::MiniPlayer, id))
            }

            Message::BackdropApplied(status) => {
                self.backdrop_status = status;
                Task::none()
            }
            Message::CycleThemeMode => {
                self.theme_mode = next_theme_mode(self.theme_mode);
                self.sync_main_backdrop()
            }
            Message::SetThemeMode(mode) => {
                self.theme_mode = mode;
                self.sync_main_backdrop()
            }
            Message::ToggleGlassPanel => {
                // Appearance, Shared Moods & Glass Effects live exclusively inside Settings tab
                self.glass_panel_open = false;
                self.active_tab = PlayerTab::Settings;
                Task::none()
            }
            Message::ApplyGlassSettings(glass) => {
                self.glass = glass;
                self.sync_main_backdrop()
            }
            Message::SetBackdropFrost(v) => {
                self.glass.backdrop_frost = v.clamp(0.0, 1.0);
                Task::none()
            }
            Message::SetMenuExpandedFrost(v) => {
                self.glass.menu_expanded_frost = v.clamp(0.65, 0.98);
                Task::none()
            }
            Message::SetBackdropBlurMode(blur) => {
                self.glass.blur_mode = blur;
                self.sync_main_backdrop()
            }
            Message::DockHover(hovered) => {
                self.dock.set_hovered(hovered);
                self.last_dock_tick = None;
                Task::none()
            }
            Message::ToggleDockPin => {
                self.dock.toggle_pin();
                self.last_dock_tick = None;
                Task::none()
            }
            Message::DockAnimTick(now) => {
                let dt = self
                    .last_dock_tick
                    .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
                    .unwrap_or(0.016);
                self.last_dock_tick = Some(now);
                self.dock.tick(dt);
                if !self.dock.is_animating() {
                    self.last_dock_tick = None;
                }
                Task::none()
            }
            Message::CursorMoved(win_id, pos) => {
                if self.main_id == Some(win_id) {
                    let w = self.main_size.width.max(1.0);
                    let h = self.main_size.height.max(1.0);
                    self.cursor_norm = [(pos[0] / w).clamp(0.0, 1.0), (pos[1] / h).clamp(0.0, 1.0)];
                }
                Task::none()
            }
            Message::WindowResized(win_id, w, h) => {
                if self.main_id == Some(win_id) {
                    self.main_size = Size::new(w.max(1.0), h.max(1.0));
                }
                Task::none()
            }
            Message::SelectMood(mood) => {
                self.mood = mood;
                Task::none()
            }
            Message::ToggleLanguage => {
                self.is_vi = !self.is_vi;
                Task::none()
            }
            Message::SelectTab(tab) => {
                self.active_tab = tab;
                if tab == PlayerTab::Insights {
                    if let Some(db) = &self.db {
                        self.insights = db.get_insights().ok();
                    }
                }
                Task::none()
            }
            Message::SelectCompanionPanel(panel) => {
                self.companion_panel = panel;
                Task::none()
            }
            Message::SelectEqPreset(preset) => {
                self.eq_preset = preset;
                self.eq_gains = preset.gains();
                Task::none()
            }
            Message::SetEqBand(band, val) => {
                if band < self.eq_gains.len() {
                    self.eq_gains[band] = val.clamp(0.65, 1.35);
                }
                Task::none()
            }

            Message::AddFolder => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .pick_folder()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                Message::FolderPicked,
            ),
            Message::FolderPicked(Some(folder)) => {
                let Some(db) = self.db.clone() else {
                    return Task::none();
                };
                self.scanning = true;
                let ff = self.ffmpeg.clone();
                let cache = self.cache_dir.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let path_str = folder.to_string_lossy().into_owned();
                            let _ = db.add_folder(&path_str, "mixed")?;
                            let ff_guard = ff.read().map_err(|e| e.to_string())?;
                            let mut scanned = 0usize;
                            let mut added = 0usize;
                            scan_folder_with_progress(&folder, "mixed", &db, &ff_guard, &cache, |ev| {
                                scanned = ev.scanned_files;
                                added = ev.added_or_updated;
                            })?;
                            let _ = db.touch_folder_scanned(&path_str);
                            Ok((scanned, added))
                        })
                        .await
                        .map_err(|e| e.to_string())?
                    },
                    Message::FolderScanned,
                )
            }
            Message::FolderPicked(None) => Task::none(),
            Message::FolderScanned(Ok((scanned, added))) => {
                self.scanning = false;
                self.reload_library();
                self.toast = Some((
                    if self.is_vi {
                        format!("Đã quét {scanned} tệp · thêm/cập nhật {added} bài nhạc & phim.")
                    } else {
                        format!("Scanned {scanned} files · indexed {added} media items.")
                    },
                    false,
                ));
                Task::none()
            }
            Message::FolderScanned(Err(err)) => {
                self.scanning = false;
                self.toast = Some((err, true));
                Task::none()
            }

            Message::SearchChanged(q) => {
                self.search_query = q;
                self.reload_library();
                Task::none()
            }
            Message::FilterMediaType(mt) => {
                self.media_type_filter = mt;
                self.reload_library();
                Task::none()
            }
            Message::ToggleFavorite(id) => {
                if let Some(db) = &self.db {
                    let _ = db.toggle_favorite(&id);
                }
                self.reload_library();
                Task::none()
            }

            Message::PlayItem(id) => {
                if let Some(item) = self.media_items.iter().find(|it| it.id == id).cloned() {
                    return self.start_playing_item(item);
                }
                Task::none()
            }
            Message::TogglePlayPause => {
                if self.is_playing {
                    self.is_playing = false;
                    self.stop_audio_process();
                } else if let Some(item) = self.current_item.clone() {
                    self.is_playing = true;
                    self.spawn_audio_if_available(&item, self.position_ms);
                }
                Task::none()
            }
            Message::NextTrack => {
                if let Some(cur) = &self.current_item {
                    if let Some(idx) = self.media_items.iter().position(|it| it.id == cur.id) {
                        if let Some(next) = self.media_items.get((idx + 1) % self.media_items.len()).cloned() {
                            return self.start_playing_item(next);
                        }
                    }
                }
                Task::none()
            }
            Message::PrevTrack => {
                if let Some(cur) = &self.current_item {
                    if let Some(idx) = self.media_items.iter().position(|it| it.id == cur.id) {
                        let prev_idx = if idx == 0 {
                            self.media_items.len().saturating_sub(1)
                        } else {
                            idx - 1
                        };
                        if let Some(prev) = self.media_items.get(prev_idx).cloned() {
                            return self.start_playing_item(prev);
                        }
                    }
                }
                Task::none()
            }
            Message::SeekTo(frac) => {
                if let Some(item) = self.current_item.clone() {
                    let dur = item.duration_ms.max(1);
                    self.position_ms = ((frac.clamp(0.0, 1.0) as f64) * dur as f64) as i64;
                    if self.is_playing {
                        self.spawn_audio_if_available(&item, self.position_ms);
                    }
                }
                Task::none()
            }
            Message::VolumeChanged(v) => {
                self.volume = v.clamp(0.0, 1.0);
                Task::none()
            }
            Message::Tick => {
                self.ambilight_phase = (self.ambilight_phase + 0.05) % 628.0;
                if let Some(item) = &self.current_item {
                    let dur = item.duration_ms.max(180_000);
                    self.position_ms = (self.position_ms + 50).min(dur);
                    if self.position_ms >= dur {
                        self.is_playing = false;
                        self.stop_audio_process();
                    }
                }
                Task::none()
            }
            Message::LyricsLoaded(item_id, resp) => {
                if self.current_item.as_ref().map(|i| i.id.as_str()) == Some(item_id.as_str()) {
                    self.lyrics_source = resp.source;
                    self.lrc_lines = resp
                        .synced_lyrics
                        .as_deref()
                        .map(parse_lrc_lines)
                        .unwrap_or_default();
                    self.plain_lyrics = resp.plain_lyrics;
                }
                Task::none()
            }

            Message::PlaylistNameChanged(v) => {
                self.playlist_draft = v;
                Task::none()
            }
            Message::CreatePlaylist => {
                let name = self.playlist_draft.trim().to_string();
                if !name.is_empty() {
                    if let Some(db) = &self.db {
                        let _ = db.create_playlist(&name, None);
                        self.playlists = db.list_playlists().unwrap_or_default();
                    }
                    self.playlist_draft.clear();
                }
                Task::none()
            }
            Message::DeletePlaylist(id) => {
                if let Some(db) = &self.db {
                    let _ = db.delete_playlist(&id);
                    self.playlists = db.list_playlists().unwrap_or_default();
                }
                Task::none()
            }
            Message::M3uInputChanged(v) => {
                self.m3u_draft = v;
                Task::none()
            }
            Message::ParseM3u => {
                self.m3u_entries = parse_m3u_content(&self.m3u_draft);
                self.toast = Some((
                    format!("Parsed {} IPTV / M3U channel(s).", self.m3u_entries.len()),
                    false,
                ));
                Task::none()
            }
            Message::CheckForUpdates => {
                if self.update_busy {
                    return Task::none();
                }
                self.update_busy = true;
                self.update_status = Some(if self.is_vi {
                    "Đang kiểm tra bản cập nhật mới trên GitHub Releases...".into()
                } else {
                    "Checking GitHub Releases for updates...".into()
                });
                Task::perform(check_for_updates(), Message::UpdateCheckDone)
            }
            Message::UpdateCheckDone(Ok(res)) => {
                self.update_busy = false;
                let msg = if res.available {
                    let ver = res.latest_version.as_deref().unwrap_or("?");
                    if self.is_vi {
                        format!("Đã có phiên bản mới v{ver} (hiện tại v{})", res.current_version)
                    } else {
                        format!("Update v{ver} available (current v{})", res.current_version)
                    }
                } else if self.is_vi {
                    format!("MinPlayer v{} đang là phiên bản mới nhất!", res.current_version)
                } else {
                    format!("MinPlayer v{} is up to date!", res.current_version)
                };
                self.update_status = Some(msg.clone());
                self.update_check = Some(res);
                self.toast = Some((msg, false));
                Task::none()
            }
            Message::UpdateCheckDone(Err(err)) => {
                self.update_busy = false;
                self.update_status = Some(err.clone());
                self.toast = Some((err, true));
                Task::none()
            }
            Message::SilentUpdateCheckDone(Ok(res)) => {
                if res.available {
                    let ver = res.latest_version.as_deref().unwrap_or("?");
                    let msg = if self.is_vi {
                        format!("Có bản cập nhật mới v{ver} — mở Cài đặt để nâng cấp (Ed25519)")
                    } else {
                        format!("Update v{ver} available — open Settings to install (Ed25519)")
                    };
                    self.update_status = Some(msg.clone());
                    self.update_check = Some(res);
                    self.toast = Some((msg, false));
                }
                Task::none()
            }
            Message::SilentUpdateCheckDone(Err(_)) => Task::none(),
            Message::InstallUpdate => {
                if self.update_busy {
                    return Task::none();
                }
                self.update_busy = true;
                self.update_status = Some(if self.is_vi {
                    "Đang tải bộ cài & xác thực chữ ký số Ed25519...".into()
                } else {
                    "Downloading installer & verifying Ed25519 signature...".into()
                });
                Task::perform(download_and_install_update(), Message::UpdateInstallDone)
            }
            Message::UpdateInstallDone(Ok(launched)) => {
                self.update_busy = false;
                if launched {
                    self.stop_audio_process();
                    return iced::exit();
                }
                Task::none()
            }
            Message::UpdateInstallDone(Err(err)) => {
                self.update_busy = false;
                self.update_status = Some(err.clone());
                self.toast = Some((err, true));
                Task::none()
            }
            Message::DismissToast => {
                self.toast = None;
                Task::none()
            }
        }
    }

    fn start_playing_item(&mut self, item: MediaItem) -> Task<Message> {
        self.position_ms = 0;
        self.is_playing = true;
        self.current_art = item
            .artwork_path
            .as_deref()
            .filter(|p| PathBuf::from(p).is_file())
            .map(iced_image::Handle::from_path);
        self.lrc_lines.clear();
        self.plain_lyrics = None;
        self.lyrics_source = "loading".into();

        if let Some(db) = &self.db {
            let _ = db.record_play(&item.id, 0);
        }
        self.spawn_audio_if_available(&item, 0);

        let id = item.id.clone();
        let file_path = item.file_path.clone();
        let lyrics_path = item.lyrics_path.clone();
        let title = item.title.clone();
        let artist = item.artist.clone();
        let album = item.album.clone();
        let duration_ms = item.duration_ms;

        self.current_item = Some(item);

        Task::perform(
            async move {
                let res = lookup_lyrics(
                    file_path.as_deref(),
                    lyrics_path.as_deref(),
                    &title,
                    artist.as_deref(),
                    album.as_deref(),
                    duration_ms,
                )
                .await;
                (id, res)
            },
            |(id, res)| Message::LyricsLoaded(id, res),
        )
    }

    fn spawn_audio_if_available(&mut self, item: &MediaItem, start_ms: i64) {
        self.stop_audio_process();
        let Some(path) = item.file_path.as_deref() else {
            return;
        };
        let ss = format!("{:.2}", start_ms as f64 / 1000.0);
        let vol = ((self.volume * 100.0).round() as i32).clamp(0, 100).to_string();
        if let Ok(child) = Command::new("ffplay")
            .args(["-nodisp", "-autoexit", "-loglevel", "quiet", "-ss", &ss, "-volume", &vol, path])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            self.ffplay_child = Some(child);
        }
    }

    fn stop_audio_process(&mut self) {
        if let Some(mut child) = self.ffplay_child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    fn reload_library(&mut self) {
        let Some(db) = &self.db else {
            return;
        };
        let q = self.search_query.trim();
        self.media_items = if !q.is_empty() {
            db.search_media(q, 120).unwrap_or_default()
        } else {
            db.get_all_media(self.media_type_filter.as_deref())
                .unwrap_or_default()
        };
        self.folders = db.list_folders().unwrap_or_default();
        self.playlists = db.list_playlists().unwrap_or_default();
        self.insights = db.get_insights().ok();
    }

    pub fn view(&self, id: window::Id) -> Element<'_, Message> {
        let t = self.studio_theme();
        match self.windows.get(&id).copied() {
            Some(WindowKind::MiniPlayer) => self.view_mini_player(id, t),
            _ => self.view_main(id, t),
        }
    }

    fn view_mini_player(&self, id: window::Id, t: StudioTheme) -> Element<'_, Message> {
        let title = self
            .current_item
            .as_ref()
            .map(|i| i.title.as_str())
            .unwrap_or("MinPlayer Ready");
        let artist = self
            .current_item
            .as_ref()
            .and_then(|i| i.artist.as_deref())
            .unwrap_or("Borealis Emerald · Hi-Res");
        let dur = self
            .current_item
            .as_ref()
            .map(|i| i.duration_ms.max(1))
            .unwrap_or(180_000);
        let pct = (self.position_ms as f32 / dur as f32).clamp(0.0, 1.0);

        let body = column![
            iced::widget::mouse_area(
                row![
                    minstudio_logo(18.0),
                    column![
                        text(title).font(DISPLAY_SEMIBOLD).size(13.5).color(t.text_primary),
                        text(artist).font(UI_REGULAR).size(11.0).color(t.text_muted),
                    ]
                    .spacing(1)
                    .width(Length::Fill),
                    button(text("✕").size(11.0))
                        .padding(Padding::from([3, 7]))
                        .style(ghost_btn_style(t, false, 999.0))
                        .on_press(Message::CloseWindow(id)),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .on_press(Message::DragWindow(id)),
            progress_bar(0.0..=1.0, pct)
                .girth(5)
                .style(glass_progress_style(t)),
            row![
                text(format_duration(self.position_ms))
                    .font(MONO_MEDIUM)
                    .size(10.5)
                    .color(t.text_muted),
                Space::new().width(Length::Fill),
                button(text("⏮").size(12.0))
                    .padding(Padding::from([5, 10]))
                    .style(ghost_btn_style(t, false, 999.0))
                    .on_press(Message::PrevTrack),
                button(text(if self.is_playing { "⏸" } else { "▶" }).size(13.0))
                    .padding(Padding::from([6, 18]))
                    .style(tactile_white_cta_style(t))
                    .on_press(Message::TogglePlayPause),
                button(text("⏭").size(12.0))
                    .padding(Padding::from([5, 10]))
                    .style(ghost_btn_style(t, false, 999.0))
                    .on_press(Message::NextTrack),
                Space::new().width(Length::Fill),
                text(format_duration(dur))
                    .font(MONO_MEDIUM)
                    .size(10.5)
                    .color(t.text_muted),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(10)
        .padding(14);

        stack![
            aurora_backdrop(t),
            container(body)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(window_shell_style(t)),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_main(&self, id: window::Id, t: StudioTheme) -> Element<'_, Message> {
        let header = spatial_header(TitlebarProps {
            theme: t,
            subtitle: if self.is_vi {
                "Sân khấu Pha lê Xúc giác · Ambilight WGSL & LRCLIB · Borealis Emerald"
            } else {
                "Tactile Aurora Stage · WGSL Ambilight & LRCLIB · Borealis Emerald"
            },
            version: concat!("v", env!("CARGO_PKG_VERSION")),
            is_vi: self.is_vi,
            on_toggle_mode: None,
            on_toggle_lang: Message::ToggleLanguage,
            on_open_palette: None,
            on_minimize: Some(Message::MinimizeWindow(id)),
            on_maximize: Some(Message::ToggleMaximize(id)),
            on_close: Some(Message::CloseWindow(id)),
            on_drag: Some(Message::DragWindow(id)),
        });

        let dock_items = vec![
            DockItem {
                label: if self.is_vi { "Sân khấu" } else { "Tactile Stage" },
                sublabel: Some("WGSL & LRCLIB"),
                monogram: "ST",
                accent: t.accent_from,
                active: self.active_tab == PlayerTab::Stage,
                on_press: Message::SelectTab(PlayerTab::Stage),
            },
            DockItem {
                label: if self.is_vi { "Thư viện" } else { "Hi-Res Library" },
                sublabel: Some("FLAC · MP4 · WAV"),
                monogram: "LB",
                accent: t.accent_to,
                active: self.active_tab == PlayerTab::Library,
                on_press: Message::SelectTab(PlayerTab::Library),
            },
            DockItem {
                label: if self.is_vi { "Danh sách phát" } else { "Playlists" },
                sublabel: Some(if self.is_vi { "Bộ sưu tập" } else { "Collections" }),
                monogram: "PL",
                accent: t.accent_lobe3,
                active: self.active_tab == PlayerTab::Playlists,
                on_press: Message::SelectTab(PlayerTab::Playlists),
            },
            DockItem {
                label: if self.is_vi { "Thống kê" } else { "Insights" },
                sublabel: Some("Listening Stats"),
                monogram: "IN",
                accent: t.ok,
                active: self.active_tab == PlayerTab::Insights,
                on_press: Message::SelectTab(PlayerTab::Insights),
            },
            DockItem {
                label: "IPTV / M3U",
                sublabel: Some("Live Streams"),
                monogram: "TV",
                accent: t.accent_text,
                active: self.active_tab == PlayerTab::Streams,
                on_press: Message::SelectTab(PlayerTab::Streams),
            },
            DockItem {
                label: if self.is_vi { "Cài đặt" } else { "Settings" },
                sublabel: Some(if self.is_vi { "Giao diện & Kính" } else { "Theme & Glass" }),
                monogram: "CF",
                accent: t.accent_from,
                active: self.active_tab == PlayerTab::Settings,
                on_press: Message::SelectTab(PlayerTab::Settings),
            },
        ];

        let left_dock = left_floating_dock(
            t,
            self.dock,
            dock_items,
            self.is_vi,
            Message::DockHover(true),
            Message::DockHover(false),
            Message::ToggleDockPin,
        );

        let page: Element<'_, Message> = match self.active_tab {
            PlayerTab::Stage => self.view_stage(t),
            PlayerTab::Library => self.view_library(t),
            PlayerTab::Playlists => self.view_playlists(t),
            PlayerTab::Insights => self.view_insights(t),
            PlayerTab::Streams => self.view_streams(t),
            PlayerTab::Settings => self.view_settings(t),
        };

        // Option 4 Bottom Floating Action Dock: Clean Navigation Pills (Theme, Moods & Glass live inside Settings)
        let nav_tabs = [
            (PlayerTab::Stage, if self.is_vi { "Sân khấu" } else { "Stage" }),
            (PlayerTab::Library, if self.is_vi { "Thư viện" } else { "Library" }),
            (PlayerTab::Playlists, "Playlists"),
            (PlayerTab::Insights, if self.is_vi { "Thống kê" } else { "Insights" }),
            (PlayerTab::Streams, "IPTV"),
            (PlayerTab::Settings, if self.is_vi { "Cài đặt" } else { "Settings" }),
        ];

        let mut bottom_row = row![crafted_by_badge(t, self.is_vi)]
            .spacing(6)
            .align_y(Alignment::Center);

        for (tab, label) in nav_tabs {
            bottom_row = bottom_row.push(
                button(text(label).font(UI_SEMIBOLD).size(10.5))
                    .padding(Padding::from([5, 10]))
                    .style(ghost_btn_style(t, self.active_tab == tab, 999.0))
                    .on_press(Message::SelectTab(tab)),
            );
        }

        // Compact Play/Pause pill when away from the Tactile Stage
        if self.active_tab != PlayerTab::Stage {
            bottom_row = bottom_row.push(
                button(text(if self.is_playing { "⏸" } else { "▶" }).size(11.5))
                    .padding(Padding::from([5, 13]))
                    .style(tactile_white_cta_style(t))
                    .on_press(Message::TogglePlayPause),
            );
        }

        if let Some(ref uc) = self.update_check {
            if uc.available {
                let ver_tag = format!("↑ v{}", uc.latest_version.as_deref().unwrap_or("?"));
                bottom_row = bottom_row.push(
                    button(text(ver_tag).font(MONO_BOLD).size(10.0))
                        .padding(Padding::from([5, 10]))
                        .style(ghost_btn_style(t, true, 999.0))
                        .on_press(Message::SelectTab(PlayerTab::Settings)),
                );
            }
        }

        let main_content = scrollable(
            container(page)
                .padding(Padding::from([8, 6]))
                .width(Length::Fill),
        )
        .height(Length::Fill)
        .style(glass_scrollable_style(t))
        .into();

        let shell = spatial_shell(SpatialShellProps {
            theme: t,
            time_sec: self.ambilight_phase,
            cursor_norm: self.cursor_norm,
            dock_state: self.dock,
            header,
            left_dock,
            main_content,
            bottom_dock: Some(bottom_action_dock(t, bottom_row)),
            modal_overlay: None,
        });

        let mut layers: Vec<Element<'_, Message>> = vec![shell];

        if let Some((msg, is_err)) = &self.toast {
            let (bg, bc, fg) = if *is_err {
                (t.danger_bg, t.danger, t.danger_text)
            } else {
                (t.ok_bg, t.ok, t.ok_text)
            };
            layers.push(
                container(
                    container(
                        row![
                            text(msg).font(UI_MEDIUM).size(12.0).color(fg),
                            button(text("✕").size(11.0).color(fg))
                                .padding(Padding::from([2, 6]))
                                .style(ghost_btn_style(t, false, 8.0))
                                .on_press(Message::DismissToast),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .padding(Padding::from([8, 14]))
                    .style(badge_pill_style(bg, bc, fg)),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::End)
                .align_y(Alignment::End)
                .padding(Padding::from([72, 24]))
                .into(),
            );
        }

        stack(layers)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_stage(&self, t: StudioTheme) -> Element<'_, Message> {
        // Clean Stage Header Bar (Float Mini-Deck CTA only — Theme, Moods & Glass live inside Settings)
        let mini_cta_label = if self.mini_id.is_some() {
            if self.is_vi {
                "Mini-Deck Đang bật"
            } else {
                "Mini-Deck Active"
            }
        } else if self.is_vi {
            "Nổi Mini-Deck"
        } else {
            "Float Mini-Deck"
        };

        let top_bar = row![
            container(
                text(if self.is_vi {
                    "SÂN KHẤU PHA LÊ · AMBILIGHT WGSL"
                } else {
                    "TACTILE AURORA STAGE · AMBILIGHT WGSL"
                })
                .font(MONO_BOLD)
                .size(10.0)
                .color(t.accent_text),
            )
            .padding(Padding::from([5, 11]))
            .style(badge_pill_style(t.accent_soft, t.accent_border, t.accent_text)),
            Space::new().width(Length::Fill),
            button(text(mini_cta_label).font(UI_SEMIBOLD).size(11.5))
                .padding(Padding::from([7, 16]))
                .style(tactile_white_cta_style(t))
                .on_press(Message::ToggleMiniPlayer),
        ]
        .spacing(12)
        .align_y(Alignment::Center);

        // Left Centerpiece: 3D Sculptural Now-Playing Crystal Slab (elevated)
        let art_frame: Element<'_, Message> = if let Some(handle) = &self.current_art {
            container(
                iced_image(handle.clone())
                    .width(Length::Fixed(208.0))
                    .height(Length::Fixed(208.0)),
            )
            .padding(6)
            .style(tactile_slab_style(t, true))
            .into()
        } else {
            container(
                stack![
                    sonic_cover_canvas(t, self.ambilight_phase, self.is_playing, 208.0),
                    container(
                        column![
                            minstudio_logo(40.0),
                            Space::new().height(Length::Fill),
                            text("BOREALIS")
                                .font(DISPLAY_BOLD)
                                .size(13.0)
                                .color(t.text_primary),
                            text("24-BIT / 192 KHZ FLAC")
                                .font(MONO_MEDIUM)
                                .size(9.5)
                                .color(t.accent_text),
                        ]
                        .spacing(3)
                        .padding(14),
                    )
                    .width(Length::Fixed(208.0))
                    .height(Length::Fixed(208.0)),
                ]
                .width(Length::Fixed(208.0))
                .height(Length::Fixed(208.0)),
            )
            .padding(4)
            .style(tactile_slab_style(t, true))
            .into()
        };

        let title_str = self
            .current_item
            .as_ref()
            .map(|i| i.title.as_str())
            .unwrap_or("Midnight Borealis");
        let artist_str = self
            .current_item
            .as_ref()
            .and_then(|i| i.artist.as_deref())
            .unwrap_or(if self.is_vi {
                "MinPlayer Hi-Res Studio"
            } else {
                "Northern Echoes · Ready"
            });
        let codec_badge = self
            .current_item
            .as_ref()
            .map(|i| {
                let codec = i.audio_codec.as_deref().unwrap_or("FLAC").to_uppercase();
                let album = i.album.as_deref().unwrap_or("Hi-Res Audio");
                format!("{codec} · {album}")
            })
            .unwrap_or_else(|| "24-BIT / 192 KHZ FLAC · AMBILIGHT WGSL".into());

        let now_playing_slab = container(
            column![
                art_frame,
                column![
                    text(title_str)
                        .font(DISPLAY_BOLD)
                        .size(23.0)
                        .color(t.text_primary),
                    text(artist_str)
                        .font(UI_MEDIUM)
                        .size(13.0)
                        .color(t.text_secondary),
                    container(
                        text(codec_badge)
                            .font(MONO_MEDIUM)
                            .size(10.5)
                            .color(t.accent_text),
                    )
                    .padding(Padding::from([3, 10]))
                    .style(badge_pill_style(t.accent_soft, t.accent_border, t.accent_text)),
                ]
                .spacing(5)
                .align_x(Alignment::Center),
                spectrum_canvas(t, self.ambilight_phase, self.is_playing, 86.0, self.eq_gains),
            ]
            .spacing(16)
            .align_x(Alignment::Center)
            .width(Length::Fill),
        )
        .width(Length::FillPortion(6))
        .padding(Padding::from([24, 24]))
        .style(tactile_slab_style(t, true));

        // Right Companion Slab 1: Frosted Synced Karaoke · LRCLIB
        let mut lyrics_col = column![row![
            text("FROSTED SYNCED KARAOKE · LRCLIB")
                .font(MONO_BOLD)
                .size(10.5)
                .color(t.accent_text),
            Space::new().width(Length::Fill),
            container(
                text(self.lyrics_source.to_uppercase())
                    .font(MONO_MEDIUM)
                    .size(9.5)
                    .color(t.ok_text),
            )
            .padding(Padding::from([2, 8]))
            .style(badge_pill_style(t.ok_bg, t.ok, t.ok_text)),
        ]
        .align_y(Alignment::Center)]
        .spacing(8);

        if !self.lrc_lines.is_empty() {
            let active_idx = active_lrc_index(&self.lrc_lines, self.position_ms).unwrap_or(0);
            let start = active_idx.saturating_sub(2);
            for (offset, line) in self.lrc_lines.iter().skip(start).take(5).enumerate() {
                let is_now = start + offset == active_idx;
                let dist = (start + offset).abs_diff(active_idx);
                if is_now {
                    lyrics_col = lyrics_col.push(
                        container(
                            text(&line.text)
                                .font(DISPLAY_BOLD)
                                .size(17.0)
                                .color(t.text_primary),
                        )
                        .width(Length::Fill)
                        .padding(Padding::from([6, 12]))
                        .style(badge_pill_style(
                            t.accent_soft,
                            t.accent_border,
                            t.text_primary,
                        )),
                    );
                } else {
                    lyrics_col = lyrics_col.push(
                        text(&line.text)
                            .font(if dist == 1 { UI_MEDIUM } else { UI_REGULAR })
                            .size(if dist == 1 { 13.5 } else { 12.0 })
                            .color(if dist == 1 { t.text_secondary } else { t.text_muted }),
                    );
                }
            }
        } else if let Some(plain) = &self.plain_lyrics {
            lyrics_col = lyrics_col.push(
                text(plain)
                    .font(UI_REGULAR)
                    .size(12.5)
                    .color(t.text_secondary),
            );
        } else {
            let preview_lines = if self.is_vi {
                [
                    ("Lướt qua khung trời hoàng hôn kính mờ", false),
                    ("Âm vang pha lê bừng sáng trong không gian", false),
                    ("Sóng cực quang Borealis chạm lên từng thanh âm", true),
                    ("Chọn bài hát trong Thư viện để đồng bộ LRCLIB tự động", false),
                ]
            } else {
                [
                    ("Drifting through the frosted twilight sky", false),
                    ("Crystal echoes dancing in the quiet glow", false),
                    ("Aurora waves ignite the midnight glass", true),
                    ("Play any Library track for automatic .LRC / LRCLIB sync", false),
                ]
            };
            for (line, active) in preview_lines {
                lyrics_col = lyrics_col.push(if active {
                    container(
                        text(line)
                            .font(DISPLAY_BOLD)
                            .size(16.0)
                            .color(t.text_primary),
                    )
                    .width(Length::Fill)
                    .padding(Padding::from([6, 12]))
                    .style(badge_pill_style(t.accent_soft, t.accent_border, t.text_primary))
                    .into()
                } else {
                    Element::from(
                        text(line)
                            .font(UI_REGULAR)
                            .size(12.5)
                            .color(t.text_muted),
                    )
                });
            }
        }

        let lyrics_slab = container(lyrics_col)
            .width(Length::Fill)
            .padding(Padding::from([18, 20]))
            .style(tactile_slab_style(t, false));

        // Right Companion Slab 2: Hardware-Inspired Tactile Transport Deck + Glowing Solid-White Play Pill
        let dur = self
            .current_item
            .as_ref()
            .map(|i| i.duration_ms.max(1))
            .unwrap_or(180_000);
        let pct = (self.position_ms as f32 / dur as f32).clamp(0.0, 1.0);

        let transport_slab = container(
            column![
                row![
                    text(format_duration(self.position_ms))
                        .font(MONO_MEDIUM)
                        .size(11.0)
                        .color(t.text_secondary),
                    slider(0.0..=1.0, pct, Message::SeekTo)
                        .step(0.005_f32)
                        .width(Length::Fill)
                        .style(glass_slider_style(t)),
                    text(format_duration(dur))
                        .font(MONO_MEDIUM)
                        .size(11.0)
                        .color(t.text_muted),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                row![
                    button(text("⏮").size(14.0))
                        .padding(Padding::from([9, 13]))
                        .style(ghost_btn_style(t, false, 999.0))
                        .on_press(Message::PrevTrack),
                    button(
                        text(if self.is_playing { "⏸" } else { "▶" })
                            .font(UI_SEMIBOLD)
                            .size(15.0),
                    )
                    .padding(Padding::from([10, 26]))
                    .style(tactile_white_cta_style(t))
                    .on_press(Message::TogglePlayPause),
                    button(text("⏭").size(14.0))
                        .padding(Padding::from([9, 13]))
                        .style(ghost_btn_style(t, false, 999.0))
                        .on_press(Message::NextTrack),
                    Space::new().width(Length::Fill),
                    text("Vol")
                        .font(MONO_MEDIUM)
                        .size(11.0)
                        .color(t.text_muted),
                    slider(0.0..=1.0, self.volume, Message::VolumeChanged)
                        .step(0.02_f32)
                        .width(Length::Fixed(116.0))
                        .style(glass_slider_style(t)),
                    text(format!("{}%", (self.volume * 100.0).round() as u32))
                        .font(MONO_BOLD)
                        .size(11.0)
                        .color(t.text_primary),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            ]
            .spacing(12),
        )
        .width(Length::Fill)
        .padding(Padding::from([16, 20]))
        .style(tactile_slab_style(t, true));

        // Right Companion Slab 3: Up Next Queue / 5-Band Tactile Equalizer
        let companion_header = row![
            button(
                text(if self.is_vi { "Tiếp theo" } else { "Up Next" })
                    .font(UI_SEMIBOLD)
                    .size(11.0),
            )
            .padding(Padding::from([4, 11]))
            .style(ghost_btn_style(t, self.companion_panel == CompanionPanel::UpNext, 999.0))
            .on_press(Message::SelectCompanionPanel(CompanionPanel::UpNext)),
            button(
                text(if self.is_vi { "Equalizer 5 Băng" } else { "5-Band EQ" })
                    .font(UI_SEMIBOLD)
                    .size(11.0),
            )
            .padding(Padding::from([4, 11]))
            .style(ghost_btn_style(
                t,
                self.companion_panel == CompanionPanel::Equalizer,
                999.0,
            ))
            .on_press(Message::SelectCompanionPanel(CompanionPanel::Equalizer)),
            Space::new().width(Length::Fill),
            text(format!("{} tracks", self.media_items.len()))
                .font(MONO_MEDIUM)
                .size(10.5)
                .color(t.text_muted),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let companion_body: Element<'_, Message> = match self.companion_panel {
            CompanionPanel::UpNext => {
                let mut q_col = column![].spacing(6);
                if self.media_items.is_empty() {
                    q_col = q_col.push(
                        row![
                            text(if self.is_vi {
                                "Chưa có tệp nhạc/phim — quét thư mục ngay để kích hoạt hàng đợi."
                            } else {
                                "Queue is empty — scan a music or cinema folder to start listening."
                            })
                            .font(UI_REGULAR)
                            .size(12.0)
                            .color(t.text_muted)
                            .width(Length::Fill),
                            button(
                                text(if self.is_vi { "+ Quét thư mục" } else { "+ Scan Folder" })
                                    .font(UI_SEMIBOLD)
                                    .size(11.0),
                            )
                            .padding(Padding::from([6, 13]))
                            .style(tactile_white_cta_style(t))
                            .on_press(Message::AddFolder),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    );
                } else {
                    for item in self.media_items.iter().take(3) {
                        let is_cur = self
                            .current_item
                            .as_ref()
                            .map(|c| c.id.as_str())
                            == Some(item.id.as_str());
                        q_col = q_col.push(
                            button(
                                row![
                                    text(if is_cur { "●" } else { "♪" })
                                        .font(MONO_BOLD)
                                        .size(11.0)
                                        .color(if is_cur { t.accent_text } else { t.text_muted }),
                                    text(&item.title)
                                        .font(UI_SEMIBOLD)
                                        .size(12.0)
                                        .color(if is_cur { t.accent_text } else { t.text_primary })
                                        .width(Length::Fill),
                                    text(format_duration(item.duration_ms))
                                        .font(MONO_MEDIUM)
                                        .size(10.5)
                                        .color(t.text_muted),
                                ]
                                .spacing(8)
                                .align_y(Alignment::Center),
                            )
                            .width(Length::Fill)
                            .padding(Padding::from([6, 10]))
                            .style(ghost_btn_style(t, is_cur, 12.0))
                            .on_press(Message::PlayItem(item.id.clone())),
                        );
                    }
                }
                q_col.into()
            }
            CompanionPanel::Equalizer => {
                let mut preset_row = row![].spacing(6);
                for preset in EqPreset::ALL {
                    preset_row = preset_row.push(
                        button(text(preset.label()).font(UI_MEDIUM).size(10.5))
                            .padding(Padding::from([4, 9]))
                            .style(ghost_btn_style(t, self.eq_preset == preset, 999.0))
                            .on_press(Message::SelectEqPreset(preset)),
                    );
                }
                let bands = ["60Hz", "230Hz", "910Hz", "3.6kHz", "14kHz"];
                let mut sliders = row![].spacing(10);
                for (idx, hz) in bands.iter().enumerate() {
                    let g = self.eq_gains[idx];
                    sliders = sliders.push(
                        column![
                            text(*hz).font(MONO_MEDIUM).size(9.5).color(t.text_muted),
                            slider(0.65_f32..=1.35_f32, g, move |v| Message::SetEqBand(idx, v))
                                .step(0.02_f32)
                                .style(glass_slider_style(t)),
                            text(format!("{:+.0}%", (g - 1.0) * 100.0))
                                .font(MONO_BOLD)
                                .size(9.5)
                                .color(t.accent_text),
                        ]
                        .spacing(3)
                        .align_x(Alignment::Center)
                        .width(Length::Fill),
                    );
                }
                column![preset_row, sliders].spacing(8).into()
            }
        };

        let companion_slab = container(column![companion_header, companion_body].spacing(10))
            .width(Length::Fill)
            .padding(Padding::from([14, 18]))
            .style(tactile_slab_style(t, false));

        let right_stack = column![lyrics_slab, transport_slab, companion_slab]
            .spacing(14)
            .width(Length::FillPortion(6));

        let hero_stage = row![now_playing_slab, right_stack]
            .spacing(18)
            .align_y(Alignment::Start);

        column![top_bar, hero_stage].spacing(16).into()
    }

    fn view_library(&self, t: StudioTheme) -> Element<'_, Message> {
        let toolbar = container(
            row![
                text_input(
                    if self.is_vi { "Tìm bài hát, nghệ sĩ, album, phim..." } else { "Search tracks, artists, albums, cinema..." },
                    &self.search_query,
                )
                .on_input(Message::SearchChanged)
                .padding(Padding::from([9, 12]))
                .style(glass_input_style(t)),
                button(text("All").size(12.0))
                    .padding(Padding::from([9, 12]))
                    .style(ghost_btn_style(t, self.media_type_filter.is_none(), 999.0))
                    .on_press(Message::FilterMediaType(None)),
                button(text("Audio").size(12.0))
                    .padding(Padding::from([9, 12]))
                    .style(ghost_btn_style(t, self.media_type_filter.as_deref() == Some("audio"), 999.0))
                    .on_press(Message::FilterMediaType(Some("audio".into()))),
                button(text("Video").size(12.0))
                    .padding(Padding::from([9, 12]))
                    .style(ghost_btn_style(t, self.media_type_filter.as_deref() == Some("video"), 999.0))
                    .on_press(Message::FilterMediaType(Some("video".into()))),
                button(
                    text(if self.scanning {
                        "Scanning..."
                    } else if self.is_vi {
                        "+ Quét thư mục"
                    } else {
                        "+ Scan Folder"
                    })
                    .font(UI_SEMIBOLD)
                    .size(12.0),
                )
                .padding(Padding::from([9, 18]))
                .style(tactile_white_cta_style(t))
                .on_press(Message::AddFolder),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(16)
        .style(tactile_slab_style(t, true));

        let mut list = column![].spacing(8);
        if self.media_items.is_empty() {
            list = list.push(
                text(if self.is_vi {
                    "Chưa có tệp nhạc/phim nào. Nhấn “+ Quét thư mục” để nạp kho FLAC/MP3/MKV/MP4."
                } else {
                    "Your library is empty. Click “+ Scan Folder” to index FLAC/MP3/MKV/MP4 media."
                })
                .font(UI_REGULAR)
                .size(12.5)
                .color(t.text_muted),
            );
        } else {
            for item in self.media_items.iter().take(60) {
                let is_cur = self.current_item.as_ref().map(|c| c.id.as_str()) == Some(item.id.as_str());
                list = list.push(
                    container(
                        row![
                            button(
                                column![
                                    text(&item.title)
                                        .font(UI_SEMIBOLD)
                                        .size(13.0)
                                        .color(if is_cur { t.accent_text } else { t.text_primary }),
                                    text(format!(
                                        "{} · {} · {}",
                                        item.artist.as_deref().unwrap_or("Unknown"),
                                        item.media_type.to_uppercase(),
                                        format_duration(item.duration_ms)
                                    ))
                                    .font(MONO_MEDIUM)
                                    .size(10.5)
                                    .color(t.text_muted),
                                ]
                                .spacing(2),
                            )
                            .width(Length::Fill)
                            .padding(0)
                            .style(ghost_btn_style(t, false, 8.0))
                            .on_press(Message::PlayItem(item.id.clone())),
                            button(text(if item.is_favorite { "★" } else { "☆" }).size(13.0))
                                .padding(Padding::from([5, 10]))
                                .style(ghost_btn_style(t, item.is_favorite, 999.0))
                                .on_press(Message::ToggleFavorite(item.id.clone())),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding(12)
                    .style(inset_box_style(t)),
                );
            }
        }

        column![
            toolbar,
            container(list).width(Length::Fill).padding(18).style(tactile_slab_style(t, false)),
        ]
        .spacing(16)
        .into()
    }

    fn view_playlists(&self, t: StudioTheme) -> Element<'_, Message> {
        let create_bar = row![
            text_input(
                if self.is_vi { "Tên danh sách phát mới..." } else { "New playlist name..." },
                &self.playlist_draft,
            )
            .on_input(Message::PlaylistNameChanged)
            .on_submit(Message::CreatePlaylist)
            .padding(Padding::from([9, 12]))
            .style(glass_input_style(t)),
            button(text(if self.is_vi { "+ Tạo Playlist" } else { "+ Create" }).font(UI_SEMIBOLD).size(12.0))
                .padding(Padding::from([9, 18]))
                .style(tactile_white_cta_style(t))
                .on_press(Message::CreatePlaylist),
        ]
        .spacing(10);

        let mut list = column![create_bar].spacing(10);
        for pl in &self.playlists {
            list = list.push(
                container(
                    row![
                        column![
                            text(&pl.name).font(UI_SEMIBOLD).size(13.5).color(t.text_primary),
                            text(format!("{} items", pl.item_ids.len()))
                                .font(MONO_MEDIUM)
                                .size(11.0)
                                .color(t.text_muted),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        button(text("✕").size(11.0))
                            .padding(Padding::from([5, 9]))
                            .style(ghost_btn_style(t, false, 999.0))
                            .on_press(Message::DeletePlaylist(pl.id.clone())),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding(12)
                .style(inset_box_style(t)),
            );
        }

        container(list)
            .width(Length::Fill)
            .padding(20)
            .style(tactile_slab_style(t, false))
            .into()
    }

    fn view_insights(&self, t: StudioTheme) -> Element<'_, Message> {
        let Some(ins) = &self.insights else {
            return container(text("No insights yet.").color(t.text_muted))
                .padding(20)
                .style(tactile_slab_style(t, false))
                .into();
        };

        let metrics = row![
            metric_tile(t, ins.total_plays.to_string(), if self.is_vi { "Lượt phát" } else { "Total Plays" }),
            metric_tile(t, ins.total_audio_count.to_string(), "Hi-Res Audio"),
            metric_tile(t, ins.total_video_count.to_string(), "Cinema Video"),
            metric_tile(
                t,
                format!("{}m", ins.total_duration_ms / 60_000),
                if self.is_vi { "Thời lượng nghe" } else { "Minutes" },
            ),
        ]
        .spacing(12);

        let mut artists_col = column![section_heading(t, "TOP ARTISTS")].spacing(6);
        for a in &ins.top_artists {
            artists_col = artists_col.push(
                row![
                    text(&a.name).font(UI_MEDIUM).size(12.5).color(t.text_primary),
                    Space::new().width(Length::Fill),
                    text(format!("{} plays", a.plays))
                        .font(MONO_MEDIUM)
                        .size(11.5)
                        .color(t.accent_text),
                ],
            );
        }

        column![
            metrics,
            container(artists_col)
                .width(Length::Fill)
                .padding(20)
                .style(tactile_slab_style(t, false)),
        ]
        .spacing(16)
        .into()
    }

    fn view_streams(&self, t: StudioTheme) -> Element<'_, Message> {
        let mut col = column![
            section_heading(t, "IPTV / M3U PLAYLIST PARSER"),
            row![
                text_input("#EXTM3U...", &self.m3u_draft)
                    .on_input(Message::M3uInputChanged)
                    .padding(Padding::from([9, 12]))
                    .style(glass_input_style(t)),
                button(text("Parse M3U").font(UI_SEMIBOLD).size(12.0))
                    .padding(Padding::from([9, 18]))
                    .style(tactile_white_cta_style(t))
                    .on_press(Message::ParseM3u),
            ]
            .spacing(10),
        ]
        .spacing(12);

        for ch in self.m3u_entries.iter().take(25) {
            col = col.push(
                container(
                    row![
                        text(&ch.title).font(UI_SEMIBOLD).size(12.5).color(t.text_primary),
                        Space::new().width(Length::Fill),
                        text(&ch.url).font(MONO_MEDIUM).size(10.5).color(t.text_muted),
                    ],
                )
                .padding(10)
                .style(inset_box_style(t)),
            );
        }

        container(col)
            .width(Length::Fill)
            .padding(20)
            .style(tactile_slab_style(t, false))
            .into()
    }

    /// Dedicated Settings tab housing all 5 ThemeModes, 6 Shared Aurora Moods, and full Glass Effects.
    fn view_settings(&self, t: StudioTheme) -> Element<'_, Message> {
        let mut mode_row = row![].spacing(8).align_y(Alignment::Center);
        for mode in ThemeMode::ALL {
            mode_row = mode_row.push(
                button(
                    text(if self.is_vi {
                        mode.label_vi()
                    } else {
                        mode.label_en()
                    })
                    .font(UI_SEMIBOLD)
                    .size(11.5),
                )
                .padding(Padding::from([7, 12]))
                .style(ghost_btn_style(t, self.theme_mode == mode, 999.0))
                .on_press(Message::SetThemeMode(mode)),
            );
        }

        let mut mood_row = row![button(text("Borealis (Default)").font(UI_SEMIBOLD).size(11.5))
            .padding(Padding::from([6, 12]))
            .style(ghost_btn_style(t, self.mood.is_none(), 999.0))
            .on_press(Message::SelectMood(None))]
        .spacing(6)
        .align_y(Alignment::Center);
        for mood in MoodId::ALL {
            mood_row = mood_row.push(
                button(text(mood.name()).font(UI_MEDIUM).size(11.5))
                    .padding(Padding::from([6, 11]))
                    .style(ghost_btn_style(t, self.mood == Some(mood), 999.0))
                    .on_press(Message::SelectMood(Some(mood))),
            );
        }

        let appearance_slab = container(
            column![
                row![
                    section_heading(
                        t,
                        if self.is_vi {
                            "GIAO DIỆN & CỰC QUANG (5 CHẾ ĐỘ · 6 MOODS)"
                        } else {
                            "APPEARANCE & AURORA MOODS (5 MODES · 6 MOODS)"
                        },
                    ),
                    Space::new().width(Length::Fill),
                    container(
                        text(if self.is_vi {
                            self.layout_preset.label_vi()
                        } else {
                            self.layout_preset.label_en()
                        })
                        .font(MONO_MEDIUM)
                        .size(10.0)
                        .color(t.accent_text),
                    )
                    .padding(Padding::from([3, 9]))
                    .style(badge_pill_style(t.accent_soft, t.accent_border, t.accent_text)),
                ]
                .align_y(Alignment::Center),
                mode_row,
                text(if self.is_vi {
                    "Sắc thái cực quang (Shared Aurora Moods)"
                } else {
                    "Signature & Shared Aurora Moods"
                })
                .font(UI_MEDIUM)
                .size(11.5)
                .color(t.text_secondary),
                mood_row,
            ]
            .spacing(12),
        )
        .width(Length::Fill)
        .padding(20)
        .style(tactile_slab_style(t, false));

        let is_clear = matches!(self.glass.blur_mode, BackdropBlurMode::ClearGlass);
        let presets = [
            (
                GlassSettings::clear(),
                if self.is_vi { "Siêu trong" } else { "Ultra Clear" },
            ),
            (
                GlassSettings::balanced(),
                if self.is_vi { "Cân bằng" } else { "Balanced" },
            ),
            (
                GlassSettings::frosted(),
                if self.is_vi { "Mờ sâu" } else { "Deep Frosted" },
            ),
        ];
        let mut preset_row = row![].spacing(8).align_y(Alignment::Center);
        for (preset, label) in presets {
            let active = self.glass.blur_mode == preset.blur_mode
                && (self.glass.backdrop_frost - preset.backdrop_frost).abs() < 0.03;
            preset_row = preset_row.push(
                button(text(label).font(UI_SEMIBOLD).size(11.5))
                    .padding(Padding::from([7, 14]))
                    .style(ghost_btn_style(t, active, 999.0))
                    .on_press(Message::ApplyGlassSettings(preset)),
            );
        }

        let glass_slab = container(
            column![
                row![
                    section_heading(
                        t,
                        if self.is_vi {
                            "HIỆU ỨNG KÍNH XUYÊN THẤU VISIONOS"
                        } else {
                            "VISIONOS SEE-THROUGH GLASS EFFECTS"
                        },
                    ),
                    Space::new().width(Length::Fill),
                    container(
                        text(self.backdrop_status.label())
                            .font(MONO_MEDIUM)
                            .size(10.0)
                            .color(t.ok_text),
                    )
                    .padding(Padding::from([3, 9]))
                    .style(badge_pill_style(t.ok_bg, t.ok, t.ok_text)),
                ]
                .align_y(Alignment::Center),
                row![
                    preset_row,
                    Space::new().width(Length::Fill),
                    button(text("Win11 Acrylic").font(UI_SEMIBOLD).size(11.0))
                        .padding(Padding::from([7, 12]))
                        .style(ghost_btn_style(t, !is_clear, 999.0))
                        .on_press(Message::SetBackdropBlurMode(BackdropBlurMode::Win11Acrylic)),
                    button(text("ClearGlass (0-Blur)").font(UI_SEMIBOLD).size(11.0))
                        .padding(Padding::from([7, 12]))
                        .style(ghost_btn_style(t, is_clear, 999.0))
                        .on_press(Message::SetBackdropBlurMode(BackdropBlurMode::ClearGlass)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                row![
                    text(if self.is_vi {
                        "Độ mờ nền xuyên thấu"
                    } else {
                        "Backdrop Frost"
                    })
                    .font(UI_MEDIUM)
                    .size(12.0)
                    .color(t.text_secondary),
                    Space::new().width(Length::Fill),
                    text(format!("{}%", (self.glass.backdrop_frost * 100.0).round() as u32))
                        .font(MONO_BOLD)
                        .size(11.5)
                        .color(t.accent_text),
                ],
                slider(
                    0.0_f32..=1.0_f32,
                    self.glass.backdrop_frost,
                    Message::SetBackdropFrost,
                )
                .step(0.01_f32)
                .style(glass_slider_style(t)),
                row![
                    text(if self.is_vi {
                        "Độ mờ menu mở rộng"
                    } else {
                        "Expanded Menu Frost"
                    })
                    .font(UI_MEDIUM)
                    .size(12.0)
                    .color(t.text_secondary),
                    Space::new().width(Length::Fill),
                    text(format!(
                        "{}%",
                        (self.glass.menu_expanded_frost * 100.0).round() as u32
                    ))
                    .font(MONO_BOLD)
                    .size(11.5)
                    .color(t.ok_text),
                ],
                slider(
                    0.65_f32..=0.98_f32,
                    self.glass.menu_expanded_frost,
                    Message::SetMenuExpandedFrost,
                )
                .step(0.01_f32)
                .style(glass_slider_style(t)),
            ]
            .spacing(12),
        )
        .width(Length::Fill)
        .padding(20)
        .style(tactile_slab_style(t, true));

        let mut update_col = column![
            row![
                section_heading(
                    t,
                    if self.is_vi {
                        "TỰ ĐỘNG CẬP NHẬT (XÁC THỰC CHỮ KÝ ED25519)"
                    } else {
                        "AUTO-UPDATE (ED25519 MINISIGN VERIFIED)"
                    },
                ),
                Space::new().width(Length::Fill),
                container(
                    text(concat!("v", env!("CARGO_PKG_VERSION")))
                        .font(MONO_BOLD)
                        .size(10.5)
                        .color(t.accent_text),
                )
                .padding(Padding::from([3, 10]))
                .style(badge_pill_style(t.accent_soft, t.accent_border, t.accent_text)),
            ]
            .align_y(Alignment::Center),
            row![
                text(
                    self.update_status.as_deref().unwrap_or(if self.is_vi {
                        "MinPlayer tự kiểm tra bản phát hành mới từ GitHub Releases và xác thực chữ ký Ed25519 trước khi cài đặt."
                    } else {
                        "MinPlayer checks GitHub Releases automatically and verifies Ed25519 Minisign signatures before installing."
                    })
                )
                .font(UI_REGULAR)
                .size(12.0)
                .color(t.text_secondary)
                .width(Length::Fill),
                button(
                    text(if self.update_busy {
                        if self.is_vi { "Đang xử lý..." } else { "Working..." }
                    } else if self.is_vi {
                        "Kiểm tra cập nhật"
                    } else {
                        "Check for Updates"
                    })
                    .font(UI_SEMIBOLD)
                    .size(11.5),
                )
                .padding(Padding::from([7, 14]))
                .style(ghost_btn_style(t, true, 999.0))
                .on_press(Message::CheckForUpdates),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        ]
        .spacing(12);

        if let Some(ref uc) = self.update_check {
            if uc.available {
                let ver = uc.latest_version.as_deref().unwrap_or("?");
                update_col = update_col.push(
                    container(
                        row![
                            text(if self.is_vi {
                                format!("Sẵn sàng nâng cấp lên MinPlayer v{ver} (đã ký Ed25519)")
                            } else {
                                format!("Ready to upgrade to MinPlayer v{ver} (Ed25519 signed)")
                            })
                            .font(UI_SEMIBOLD)
                            .size(12.0)
                            .color(t.ok_text)
                            .width(Length::Fill),
                            button(
                                text(if self.is_vi {
                                    "Tải & Cài đặt ngay"
                                } else {
                                    "Download & Install"
                                })
                                .font(UI_SEMIBOLD)
                                .size(11.5),
                            )
                            .padding(Padding::from([7, 16]))
                            .style(tactile_white_cta_style(t))
                            .on_press(Message::InstallUpdate),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .padding(12)
                    .style(inset_box_style(t)),
                );
            }
        }

        let updater_slab = container(update_col)
            .width(Length::Fill)
            .padding(20)
            .style(tactile_slab_style(t, false));

        column![appearance_slab, glass_slab, updater_slab]
            .spacing(16)
            .into()
    }

    #[allow(dead_code)]
    fn view_glass_settings_popover(&self, t: StudioTheme) -> Element<'_, Message> {
        let is_clear = matches!(self.glass.blur_mode, BackdropBlurMode::ClearGlass);
        let presets = [
            (
                GlassSettings::clear(),
                if self.is_vi { "Siêu trong" } else { "Ultra Clear" },
            ),
            (
                GlassSettings::balanced(),
                if self.is_vi { "Cân bằng" } else { "Balanced" },
            ),
            (
                GlassSettings::frosted(),
                if self.is_vi { "Mờ sâu" } else { "Deep Frosted" },
            ),
        ];
        let mut preset_row = row![].spacing(6).align_y(Alignment::Center);
        for (preset, label) in presets {
            let active = self.glass.blur_mode == preset.blur_mode
                && (self.glass.backdrop_frost - preset.backdrop_frost).abs() < 0.03;
            preset_row = preset_row.push(
                button(text(label).font(UI_SEMIBOLD).size(11.0))
                    .width(Length::Fill)
                    .padding(Padding::from([6, 8]))
                    .style(ghost_btn_style(t, active, 10.0))
                    .on_press(Message::ApplyGlassSettings(preset)),
            );
        }

        let card = container(
            column![
                row![
                    text(if self.is_vi {
                        "Chỉnh kính VisionOS"
                    } else {
                        "VisionOS Glass Settings"
                    })
                    .font(UI_SEMIBOLD)
                    .size(13.0)
                    .color(t.text_primary),
                    Space::new().width(Length::Fill),
                    container(
                        text(if self.is_vi {
                            self.layout_preset.label_vi()
                        } else {
                            self.layout_preset.label_en()
                        })
                        .font(MONO_MEDIUM)
                        .size(9.5)
                        .color(t.accent_text),
                    )
                    .padding(Padding::from([2, 7]))
                    .style(badge_pill_style(t.accent_soft, t.accent_border, t.accent_text)),
                    container(
                        text(self.backdrop_status.label())
                            .font(MONO_MEDIUM)
                            .size(9.5)
                            .color(t.ok_text),
                    )
                    .padding(Padding::from([2, 7]))
                    .style(badge_pill_style(t.ok_bg, t.ok, t.ok_text)),
                    button(text("✕").size(10.5))
                        .padding(Padding::from([3, 7]))
                        .style(ghost_btn_style(t, false, 999.0))
                        .on_press(Message::ToggleGlassPanel),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                preset_row,
                row![
                    text(if self.is_vi {
                        "Độ mờ nền xuyên thấu"
                    } else {
                        "Backdrop Frost"
                    })
                    .font(UI_MEDIUM)
                    .size(11.5)
                    .color(t.text_secondary),
                    Space::new().width(Length::Fill),
                    text(format!("{}%", (self.glass.backdrop_frost * 100.0).round() as u32))
                        .font(MONO_BOLD)
                        .size(11.0)
                        .color(t.accent_text),
                ],
                slider(
                    0.0_f32..=1.0_f32,
                    self.glass.backdrop_frost,
                    Message::SetBackdropFrost,
                )
                .step(0.01_f32)
                .style(glass_slider_style(t)),
                row![
                    text(if self.is_vi {
                        "Độ mờ menu mở rộng"
                    } else {
                        "Expanded Menu Frost"
                    })
                    .font(UI_MEDIUM)
                    .size(11.5)
                    .color(t.text_secondary),
                    Space::new().width(Length::Fill),
                    text(format!(
                        "{}%",
                        (self.glass.menu_expanded_frost * 100.0).round() as u32
                    ))
                    .font(MONO_BOLD)
                    .size(11.0)
                    .color(t.ok_text),
                ],
                slider(
                    0.65_f32..=0.98_f32,
                    self.glass.menu_expanded_frost,
                    Message::SetMenuExpandedFrost,
                )
                .step(0.01_f32)
                .style(glass_slider_style(t)),
                row![
                    button(text("Win11 Acrylic").font(UI_SEMIBOLD).size(11.0))
                        .width(Length::Fill)
                        .padding(Padding::from([6, 8]))
                        .style(ghost_btn_style(t, !is_clear, 999.0))
                        .on_press(Message::SetBackdropBlurMode(BackdropBlurMode::Win11Acrylic)),
                    button(text("ClearGlass (0-Blur)").font(UI_SEMIBOLD).size(11.0))
                        .width(Length::Fill)
                        .padding(Padding::from([6, 8]))
                        .style(ghost_btn_style(t, is_clear, 999.0))
                        .on_press(Message::SetBackdropBlurMode(BackdropBlurMode::ClearGlass)),
                ]
                .spacing(8),
            ]
            .spacing(9),
        )
        .width(Length::Fixed(356.0))
        .padding(16)
        .style(tactile_slab_style(t, true));

        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::End)
            .padding(Padding {
                top: 0.0,
                right: 16.0,
                bottom: 72.0,
                left: 16.0,
            })
            .into()
    }
}

fn listen_player_events_full(
    ev: iced::Event,
    _status: iced::event::Status,
    win_id: window::Id,
) -> Option<Message> {
    match ev {
        iced::Event::Window(window::Event::Resized(sz)) => {
            Some(Message::WindowResized(win_id, sz.width, sz.height))
        }
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
            Some(Message::CursorMoved(win_id, [position.x, position.y]))
        }
        _ => None,
    }
}

fn listen_player_events_lite(
    ev: iced::Event,
    _status: iced::event::Status,
    win_id: window::Id,
) -> Option<Message> {
    match ev {
        iced::Event::Window(window::Event::Resized(sz)) => {
            Some(Message::WindowResized(win_id, sz.width, sz.height))
        }
        _ => None,
    }
}

pub fn next_theme_mode(mode: ThemeMode) -> ThemeMode {
    mode.next()
}

pub fn format_duration(ms: i64) -> String {
    let total_secs = (ms.max(0)) / 1000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins:02}:{secs:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_borealis_emerald_and_all_six_shared_moods() {
        assert_eq!(
            LayoutPreset::default_for_app(AppId::MinPlayer),
            LayoutPreset::TactileAurora
        );
        for mode in ThemeMode::ALL {
            let sig = StudioTheme::new(AppId::MinPlayer, mode, None);
            assert_eq!(sig.palette.app, AppId::MinPlayer);
            for mood in MoodId::ALL {
                let themed = StudioTheme::new(AppId::MinPlayer, mode, Some(mood));
                assert_eq!(themed.palette.mood, Some(mood));
            }
        }
        assert_eq!(EqPreset::Flat.gains(), [1.0, 1.0, 1.0, 1.0, 1.0]);
        assert_eq!(format_duration(125_000), "02:05");
    }
}
