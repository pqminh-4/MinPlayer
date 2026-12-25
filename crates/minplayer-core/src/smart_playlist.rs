//! Dynamic Smart Playlist rule schema & evaluator for MinPlayer v4.
//!
//! Persisted as JSON inside `playlists.smart_rules_json` (`is_smart = 1`) and evaluated
//! reactively against the live media library without duplicating playlist rows.

use crate::models::MediaItem;
use chrono::Utc;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum SmartSortBy {
    #[default]
    MostPlayed,
    RecentlyAdded,
    RecentlyPlayed,
    TitleAsc,
    Longest,
}

impl SmartSortBy {
    pub const ALL: [Self; 5] = [
        Self::MostPlayed,
        Self::RecentlyAdded,
        Self::RecentlyPlayed,
        Self::TitleAsc,
        Self::Longest,
    ];

    pub const fn next(self) -> Self {
        match self {
            Self::MostPlayed => Self::RecentlyAdded,
            Self::RecentlyAdded => Self::RecentlyPlayed,
            Self::RecentlyPlayed => Self::TitleAsc,
            Self::TitleAsc => Self::Longest,
            Self::Longest => Self::MostPlayed,
        }
    }

    pub const fn label(self, vi: bool) -> &'static str {
        match (self, vi) {
            (Self::MostPlayed, true) => "Nghe nhiều nhất",
            (Self::MostPlayed, false) => "Most Played",
            (Self::RecentlyAdded, true) => "Mới thêm gần đây",
            (Self::RecentlyAdded, false) => "Recently Added",
            (Self::RecentlyPlayed, true) => "Vừa phát gần đây",
            (Self::RecentlyPlayed, false) => "Recently Played",
            (Self::TitleAsc, true) => "Tên A → Z",
            (Self::TitleAsc, false) => "Title A → Z",
            (Self::Longest, true) => "Thời lượng dài nhất",
            (Self::Longest, false) => "Longest Duration",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SmartPlaylistRule {
    /// Optional filter: `"audio"`, `"video"`, or `"stream"`.
    pub media_type: Option<String>,
    /// Keep only starred/favorite items.
    pub favorites_only: bool,
    /// Require `play_count >= min_play_count`.
    pub min_play_count: Option<i64>,
    /// Keep only incomplete/in-progress items (great for "Unfinished Movies").
    pub unfinished_only: bool,
    /// Case-insensitive substring match on `genre`.
    pub genre_contains: Option<String>,
    /// Case-insensitive substring match on `artist`.
    pub artist_contains: Option<String>,
    /// Require item to be added within the last N days.
    pub added_within_days: Option<i64>,
    /// Sort order of matched items.
    pub sort_by: SmartSortBy,
    /// Optional cap on returned items.
    pub limit: Option<usize>,
}

impl SmartPlaylistRule {
    pub fn preset_most_played() -> Self {
        Self {
            media_type: Some("audio".into()),
            min_play_count: Some(1),
            sort_by: SmartSortBy::MostPlayed,
            limit: Some(50),
            ..Self::default()
        }
    }

    pub fn preset_favorites_hires() -> Self {
        Self {
            media_type: Some("audio".into()),
            favorites_only: true,
            sort_by: SmartSortBy::RecentlyAdded,
            limit: Some(100),
            ..Self::default()
        }
    }

    pub fn preset_recent_30_days() -> Self {
        Self {
            added_within_days: Some(30),
            sort_by: SmartSortBy::RecentlyAdded,
            limit: Some(60),
            ..Self::default()
        }
    }

    pub fn preset_unfinished_cinema() -> Self {
        Self {
            media_type: Some("video".into()),
            unfinished_only: true,
            sort_by: SmartSortBy::RecentlyPlayed,
            limit: Some(30),
            ..Self::default()
        }
    }

    pub fn from_value(v: &serde_json::Value) -> Option<Self> {
        serde_json::from_value(v.clone()).ok()
    }

    pub fn to_value(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }

    /// Human-readable bilingual summary of active filter & sort criteria.
    pub fn summary(&self, vi: bool) -> String {
        let mut parts = Vec::<String>::new();
        match self.media_type.as_deref() {
            Some("audio") => parts.push(if vi { "Âm nhạc".into() } else { "Audio".into() }),
            Some("video") => parts.push(if vi { "Phim Cinema".into() } else { "Video".into() }),
            Some("stream") => parts.push("Stream".into()),
            _ => parts.push(if vi { "Tất cả".into() } else { "All Media".into() }),
        }
        if self.favorites_only {
            parts.push(if vi { "Yêu thích ★".into() } else { "Favorites ★".into() });
        }
        if let Some(min_p) = self.min_play_count
            && min_p > 0
        {
            parts.push(if vi {
                format!("≥ {min_p} lượt")
            } else {
                format!("≥ {min_p} plays")
            });
        }
        if self.unfinished_only {
            parts.push(if vi { "Đang xem dở".into() } else { "Unfinished".into() });
        }
        if let Some(days) = self.added_within_days
            && days > 0
        {
            parts.push(if vi {
                format!("{days} ngày gần đây")
            } else {
                format!("Last {days}d")
            });
        }
        if let Some(g) = self.genre_contains.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            parts.push(if vi {
                format!("Thể loại: {g}")
            } else {
                format!("Genre: {g}")
            });
        }
        if let Some(a) = self.artist_contains.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            parts.push(if vi {
                format!("Nghệ sĩ: {a}")
            } else {
                format!("Artist: {a}")
            });
        }
        parts.push(format!(
            "{}: {}",
            if vi { "Xếp" } else { "Sort" },
            self.sort_by.label(vi)
        ));
        parts.join(" · ")
    }
}

/// Evaluates a [`SmartPlaylistRule`] against `items` at `now_ms` (Unix epoch milliseconds).
pub fn evaluate_smart_playlist_at(
    rule: &SmartPlaylistRule,
    items: &[MediaItem],
    now_ms: i64,
) -> Vec<MediaItem> {
    let genre_q = rule
        .genre_contains
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);
    let artist_q = rule
        .artist_contains
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);
    let cutoff_ms = rule
        .added_within_days
        .filter(|&d| d > 0)
        .map(|d| now_ms - d * 86_400_000);

    let mut matched: Vec<MediaItem> = items
        .iter()
        .filter(|m| {
            if let Some(ref mt) = rule.media_type
                && !m.media_type.eq_ignore_ascii_case(mt)
            {
                return false;
            }
            if rule.favorites_only && !m.is_favorite {
                return false;
            }
            if let Some(min_p) = rule.min_play_count
                && m.play_count < min_p
            {
                return false;
            }
            if rule.unfinished_only && m.completed {
                return false;
            }
            if let Some(ref gq) = genre_q {
                let ok = m
                    .genre
                    .as_deref()
                    .is_some_and(|g| g.to_lowercase().contains(gq));
                if !ok {
                    return false;
                }
            }
            if let Some(ref aq) = artist_q {
                let ok = m
                    .artist
                    .as_deref()
                    .is_some_and(|a| a.to_lowercase().contains(aq));
                if !ok {
                    return false;
                }
            }
            if let Some(cutoff) = cutoff_ms
                && m.added_at < cutoff
            {
                return false;
            }
            true
        })
        .cloned()
        .collect();

    match rule.sort_by {
        SmartSortBy::MostPlayed => {
            matched.sort_by(|a, b| {
                b.play_count
                    .cmp(&a.play_count)
                    .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            });
        }
        SmartSortBy::RecentlyAdded => {
            matched.sort_by_key(|a| std::cmp::Reverse(a.added_at));
        }
        SmartSortBy::RecentlyPlayed => {
            matched.sort_by(|a, b| {
                b.last_played_at
                    .unwrap_or(0)
                    .cmp(&a.last_played_at.unwrap_or(0))
                    .then_with(|| b.resume_position_ms.cmp(&a.resume_position_ms))
            });
        }
        SmartSortBy::TitleAsc => {
            matched.sort_by_key(|a| a.title.to_lowercase());
        }
        SmartSortBy::Longest => {
            matched.sort_by_key(|a| std::cmp::Reverse(a.duration_ms));
        }
    }

    if let Some(limit) = rule.limit
        && matched.len() > limit
    {
        matched.truncate(limit);
    }
    matched
}

pub fn evaluate_smart_playlist(rule: &SmartPlaylistRule, items: &[MediaItem]) -> Vec<MediaItem> {
    evaluate_smart_playlist_at(rule, items, Utc::now().timestamp_millis())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_item(
        id: &str,
        media_type: &str,
        title: &str,
        genre: &str,
        plays: i64,
        fav: bool,
        added_at: i64,
    ) -> MediaItem {
        MediaItem {
            id: id.into(),
            file_path: Some(format!("C:/Media/{id}.flac")),
            stream_url: None,
            media_type: media_type.into(),
            title: title.into(),
            artist: Some("Aurora Artist".into()),
            album: None,
            album_artist: None,
            genre: Some(genre.into()),
            year: Some(2026),
            track_number: None,
            disc_number: None,
            series_name: None,
            season_number: None,
            episode_number: None,
            duration_ms: 200_000,
            file_size: 10_000,
            bitrate: Some(900),
            sample_rate: Some(48_000),
            channels: Some(2),
            video_width: None,
            video_height: None,
            video_codec: None,
            video_pix_fmt: None,
            audio_codec: Some("flac".into()),
            container: Some("flac".into()),
            audio_tracks: vec![],
            subtitle_tracks: vec![],
            artwork_path: None,
            dominant_color: None,
            accent_color: None,
            lyrics_path: None,
            resume_position_ms: 0,
            completed: false,
            play_count: plays,
            is_favorite: fav,
            last_played_at: None,
            added_at,
            file_mtime: None,
            needs_transcode: false,
        }
    }

    #[test]
    fn evaluates_filters_sorting_days_and_limit() {
        let now = 1_700_000_000_000i64;
        let items = vec![
            mk_item("a1", "audio", "Alpha", "Ambient", 10, true, now - 2 * 86_400_000),
            mk_item("a2", "audio", "Beta", "Synthwave", 25, false, now - 5 * 86_400_000),
            mk_item("a3", "audio", "Gamma", "Ambient", 5, true, now - 45 * 86_400_000),
            mk_item("v1", "video", "Movie", "Sci-Fi", 12, true, now - 86_400_000),
        ];

        let top_audio = evaluate_smart_playlist_at(&SmartPlaylistRule::preset_most_played(), &items, now);
        assert_eq!(top_audio.len(), 3);
        assert_eq!(top_audio[0].id, "a2");
        assert_eq!(top_audio[1].id, "a1");

        let recent_fav_ambient = SmartPlaylistRule {
            media_type: Some("audio".into()),
            favorites_only: true,
            genre_contains: Some("amb".into()),
            added_within_days: Some(30),
            sort_by: SmartSortBy::TitleAsc,
            limit: Some(5),
            ..SmartPlaylistRule::default()
        };
        let hits = evaluate_smart_playlist_at(&recent_fav_ambient, &items, now);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "a1");
        let summary_vi = recent_fav_ambient.summary(true);
        assert!(summary_vi.contains("Âm nhạc"));
        assert!(summary_vi.contains("Yêu thích"));
        assert!(summary_vi.contains("amb"));
    }
}
