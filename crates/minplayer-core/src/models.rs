use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioTrackInfo {
    pub index: usize,
    pub stream_index: usize,
    pub codec: String,
    pub language: Option<String>,
    pub title: Option<String>,
    pub channels: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleTrackInfo {
    pub index: usize,
    pub stream_index: usize,
    pub codec: String,
    pub language: Option<String>,
    pub title: Option<String>,
    pub external_path: Option<String>,
    #[serde(default)]
    pub is_bitmap: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChapterInfo {
    pub index: usize,
    pub start_ms: i64,
    pub end_ms: i64,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TmdbMetadataResult {
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
    pub overview: Option<String>,
    pub rating: Option<f32>,
    pub year: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaItem {
    pub id: String,
    pub file_path: Option<String>,
    pub stream_url: Option<String>,
    pub media_type: String, // "audio" | "video" | "stream"
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub year: Option<i32>,
    pub track_number: Option<i32>,
    pub disc_number: Option<i32>,
    pub series_name: Option<String>,
    pub season_number: Option<i32>,
    pub episode_number: Option<i32>,
    pub duration_ms: i64,
    pub file_size: i64,
    pub bitrate: Option<i64>,
    pub sample_rate: Option<i32>,
    pub channels: Option<i32>,
    pub video_width: Option<i32>,
    pub video_height: Option<i32>,
    #[serde(default)]
    pub video_fps: Option<f32>,
    pub video_codec: Option<String>,
    #[serde(default)]
    pub video_pix_fmt: Option<String>,
    #[serde(default)]
    pub color_transfer: Option<String>,
    pub audio_codec: Option<String>,
    pub container: Option<String>,
    pub audio_tracks: Vec<AudioTrackInfo>,
    pub subtitle_tracks: Vec<SubtitleTrackInfo>,
    #[serde(default)]
    pub chapters: Vec<ChapterInfo>,
    pub artwork_path: Option<String>,
    #[serde(default)]
    pub backdrop_path: Option<String>,
    #[serde(default)]
    pub overview: Option<String>,
    #[serde(default)]
    pub rating: Option<f32>,
    pub dominant_color: Option<String>,
    pub accent_color: Option<String>,
    pub lyrics_path: Option<String>,
    pub resume_position_ms: i64,
    pub completed: bool,
    pub play_count: i64,
    pub is_favorite: bool,
    pub last_played_at: Option<i64>,
    pub added_at: i64,
    pub file_mtime: Option<i64>,
}

impl MediaItem {
    /// Returns true when FFprobe identified an HDR transfer function (PQ / HDR10 or HLG).
    pub fn is_hdr(&self) -> bool {
        self.color_transfer.as_deref().is_some_and(|ct| {
            let low = ct.to_ascii_lowercase();
            low.contains("smpte2084") || low.contains("arib-std-b67") || low.contains("smpte428")
        })
    }

    /// Resolution tier tag for Cinema Pro badges (`4K`, `1440p`, `1080p`, `720p`, `SD`).
    pub fn resolution_badge(&self) -> Option<&'static str> {
        let w = self.video_width.unwrap_or(0);
        let h = self.video_height.unwrap_or(0);
        if w >= 3200 || h >= 1800 {
            Some("4K")
        } else if w >= 2200 || h >= 1300 {
            Some("1440p")
        } else if w >= 1700 || h >= 950 {
            Some("1080p")
        } else if w >= 1100 || h >= 650 {
            Some("720p")
        } else if w > 0 && h > 0 {
            Some("SD")
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryFolder {
    pub id: String,
    pub path: String,
    pub kind: String, // "music" | "video" | "mixed"
    pub watch_enabled: bool,
    pub last_scanned_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub cover_path: Option<String>,
    pub is_smart: bool,
    pub smart_rule: Option<serde_json::Value>,
    pub item_ids: Vec<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayHistoryEntry {
    pub id: i64,
    pub media_id: String,
    pub played_at: i64,
    pub duration_listened_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TopArtistStat {
    pub name: String,
    pub plays: i64,
    pub duration_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TopGenreStat {
    pub name: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyActivityStat {
    pub day: String,
    pub plays: i64,
    pub minutes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InsightsData {
    pub total_plays: i64,
    pub total_duration_ms: i64,
    pub total_audio_count: i64,
    pub total_video_count: i64,
    pub total_stream_count: i64,
    pub top_artists: Vec<TopArtistStat>,
    pub top_genres: Vec<TopGenreStat>,
    pub recent_activity: Vec<DailyActivityStat>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgressEvent {
    pub folder: String,
    pub scanned_files: usize,
    pub added_or_updated: usize,
    pub current_file: Option<String>,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoryboardInfo {
    pub sprite_path: String,
    pub interval_sec: f64,
    pub columns: u32,
    pub rows: u32,
    pub frame_width: u32,
    pub frame_height: u32,
    pub total_frames: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsLookupResponse {
    pub source: String, // "local" | "embedded" | "lrclib" | "none"
    pub synced_lyrics: Option<String>,
    pub plain_lyrics: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedM3uEntry {
    pub title: String,
    pub url: String,
    pub group: Option<String>,
    pub logo: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupSeedConfig {
    pub theme: Option<String>,
    pub language: Option<String>,
    pub initial_folder: Option<String>,
}
