use crate::models::{
    AudioTrackInfo, ChapterInfo, DailyActivityStat, InsightsData, LibraryFolder, MediaItem,
    PlayHistoryEntry, Playlist, SubtitleTrackInfo, TopArtistStat, TopGenreStat,
};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

pub type RemovedMediaRecord = (String, Option<String>);
pub type RemovedFolderResult = (Option<String>, Vec<RemovedMediaRecord>);

struct ExistingMediaPreserved {
    id: String,
    resume_position_ms: i64,
    completed: bool,
    play_count: i64,
    is_favorite: bool,
    last_played_at: Option<i64>,
    added_at: i64,
    artwork_path: Option<String>,
    backdrop_path: Option<String>,
    overview: Option<String>,
    rating: Option<f32>,
    dominant_color: Option<String>,
    accent_color: Option<String>,
    lyrics_path: Option<String>,
}

fn escape_sql_like(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn folder_like_patterns(folder_path: &str) -> (String, String, String) {
    let trimmed = folder_path.trim_end_matches(['\\', '/']);
    let escaped = escape_sql_like(trimmed);
    (
        trimmed.to_string(),
        format!("{escaped}\\\\%"),
        format!("{escaped}/%"),
    )
}

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self, String> {
        if let Some(parent) = path.as_ref().parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let conn = Connection::open(path).map_err(|e| format!("Failed to open SQLite: {e}"))?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_schema()?;
        Ok(db)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory().map_err(|e| e.to_string())?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_schema()?;
        Ok(db)
    }

    fn init_schema(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA busy_timeout = 5000;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS library_folders (
                id TEXT PRIMARY KEY,
                path TEXT NOT NULL UNIQUE,
                kind TEXT NOT NULL CHECK(kind IN ('music', 'video', 'mixed')),
                watch_enabled INTEGER NOT NULL DEFAULT 1,
                last_scanned_at INTEGER
            );

            CREATE TABLE IF NOT EXISTS media_items (
                id TEXT PRIMARY KEY,
                file_path TEXT UNIQUE,
                stream_url TEXT,
                media_type TEXT NOT NULL CHECK(media_type IN ('audio', 'video', 'stream')),
                title TEXT NOT NULL,
                artist TEXT,
                album TEXT,
                album_artist TEXT,
                genre TEXT,
                year INTEGER,
                track_number INTEGER,
                disc_number INTEGER,
                series_name TEXT,
                season_number INTEGER,
                episode_number INTEGER,
                duration_ms INTEGER NOT NULL DEFAULT 0,
                file_size INTEGER NOT NULL DEFAULT 0,
                bitrate INTEGER,
                sample_rate INTEGER,
                channels INTEGER,
                video_width INTEGER,
                video_height INTEGER,
                video_codec TEXT,
                video_pix_fmt TEXT,
                audio_codec TEXT,
                container TEXT,
                audio_tracks_json TEXT NOT NULL DEFAULT '[]',
                subtitle_tracks_json TEXT NOT NULL DEFAULT '[]',
                artwork_path TEXT,
                dominant_color TEXT,
                accent_color TEXT,
                lyrics_path TEXT,
                resume_position_ms INTEGER NOT NULL DEFAULT 0,
                completed INTEGER NOT NULL DEFAULT 0,
                play_count INTEGER NOT NULL DEFAULT 0,
                is_favorite INTEGER NOT NULL DEFAULT 0,
                last_played_at INTEGER,
                added_at INTEGER NOT NULL,
                file_mtime INTEGER,
                needs_transcode INTEGER NOT NULL DEFAULT 0
            );

            CREATE INDEX IF NOT EXISTS idx_media_type ON media_items(media_type);
            CREATE INDEX IF NOT EXISTS idx_media_last_played ON media_items(last_played_at DESC);
            CREATE INDEX IF NOT EXISTS idx_media_added ON media_items(added_at DESC);
            CREATE INDEX IF NOT EXISTS idx_media_series ON media_items(series_name, season_number, episode_number);

            CREATE TABLE IF NOT EXISTS playlists (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                description TEXT,
                cover_path TEXT,
                is_smart INTEGER NOT NULL DEFAULT 0,
                smart_rules_json TEXT,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS playlist_items (
                playlist_id TEXT NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
                media_id TEXT NOT NULL REFERENCES media_items(id) ON DELETE CASCADE,
                position INTEGER NOT NULL,
                added_at INTEGER NOT NULL,
                PRIMARY KEY (playlist_id, media_id)
            );

            CREATE TABLE IF NOT EXISTS play_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                media_id TEXT NOT NULL REFERENCES media_items(id) ON DELETE CASCADE,
                played_at INTEGER NOT NULL,
                duration_listened_ms INTEGER NOT NULL DEFAULT 0
            );

            CREATE INDEX IF NOT EXISTS idx_history_played_at ON play_history(played_at DESC);

            CREATE TABLE IF NOT EXISTS app_settings (
                key TEXT PRIMARY KEY,
                value_json TEXT NOT NULL
            );

            CREATE VIRTUAL TABLE IF NOT EXISTS media_fts USING fts5(
                media_id UNINDEXED,
                title,
                artist,
                album,
                series_name,
                genre
            );
            "#,
        )
        .map_err(|e| format!("Schema init error: {e}"))?;
        // Safe additive migrations for existing databases created before v4.3 cinema metadata
        let _ = conn.execute("ALTER TABLE media_items ADD COLUMN video_pix_fmt TEXT", []);
        let _ = conn.execute("ALTER TABLE media_items ADD COLUMN video_fps REAL", []);
        let _ = conn.execute("ALTER TABLE media_items ADD COLUMN color_transfer TEXT", []);
        let _ = conn.execute(
            "ALTER TABLE media_items ADD COLUMN chapters_json TEXT NOT NULL DEFAULT '[]'",
            [],
        );
        let _ = conn.execute("ALTER TABLE media_items ADD COLUMN backdrop_path TEXT", []);
        let _ = conn.execute("ALTER TABLE media_items ADD COLUMN overview TEXT", []);
        let _ = conn.execute("ALTER TABLE media_items ADD COLUMN rating REAL", []);
        Ok(())
    }

    fn row_to_media_item(row: &Row<'_>) -> rusqlite::Result<MediaItem> {
        let audio_json: String = row.get("audio_tracks_json")?;
        let sub_json: String = row.get("subtitle_tracks_json")?;
        let chapters_json: String = row
            .get("chapters_json")
            .unwrap_or_else(|_| "[]".to_string());
        let audio_tracks: Vec<AudioTrackInfo> =
            serde_json::from_str(&audio_json).unwrap_or_default();
        let subtitle_tracks: Vec<SubtitleTrackInfo> =
            serde_json::from_str(&sub_json).unwrap_or_default();
        let chapters: Vec<ChapterInfo> =
            serde_json::from_str(&chapters_json).unwrap_or_default();

        Ok(MediaItem {
            id: row.get("id")?,
            file_path: row.get("file_path")?,
            stream_url: row.get("stream_url")?,
            media_type: row.get("media_type")?,
            title: row.get("title")?,
            artist: row.get("artist")?,
            album: row.get("album")?,
            album_artist: row.get("album_artist")?,
            genre: row.get("genre")?,
            year: row.get("year")?,
            track_number: row.get("track_number")?,
            disc_number: row.get("disc_number")?,
            series_name: row.get("series_name")?,
            season_number: row.get("season_number")?,
            episode_number: row.get("episode_number")?,
            duration_ms: row.get("duration_ms")?,
            file_size: row.get("file_size")?,
            bitrate: row.get("bitrate")?,
            sample_rate: row.get("sample_rate")?,
            channels: row.get("channels")?,
            video_width: row.get("video_width")?,
            video_height: row.get("video_height")?,
            video_fps: row.get::<_, Option<f64>>("video_fps").ok().flatten().map(|v| v as f32),
            video_codec: row.get("video_codec")?,
            video_pix_fmt: row.get("video_pix_fmt").unwrap_or(None),
            color_transfer: row.get("color_transfer").unwrap_or(None),
            audio_codec: row.get("audio_codec")?,
            container: row.get("container")?,
            audio_tracks,
            subtitle_tracks,
            chapters,
            artwork_path: row.get("artwork_path")?,
            backdrop_path: row.get("backdrop_path").unwrap_or(None),
            overview: row.get("overview").unwrap_or(None),
            rating: row.get::<_, Option<f64>>("rating").ok().flatten().map(|v| v as f32),
            dominant_color: row.get("dominant_color")?,
            accent_color: row.get("accent_color")?,
            lyrics_path: row.get("lyrics_path")?,
            resume_position_ms: row.get("resume_position_ms")?,
            completed: row.get::<_, i32>("completed")? != 0,
            play_count: row.get("play_count")?,
            is_favorite: row.get::<_, i32>("is_favorite")? != 0,
            last_played_at: row.get("last_played_at")?,
            added_at: row.get("added_at")?,
            file_mtime: row.get("file_mtime")?,
        })
    }

    pub fn upsert_media_item(&self, item: &MediaItem) -> Result<MediaItem, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let audio_json = serde_json::to_string(&item.audio_tracks).unwrap_or_else(|_| "[]".into());
        let sub_json = serde_json::to_string(&item.subtitle_tracks).unwrap_or_else(|_| "[]".into());
        let chapters_json = serde_json::to_string(&item.chapters).unwrap_or_else(|_| "[]".into());

        // Preserve existing id, user stats & custom metadata if matching file_path already exists
        let existing: Option<ExistingMediaPreserved> = if let Some(ref fp) = item.file_path {
            conn.query_row(
                "SELECT id, resume_position_ms, completed, play_count, is_favorite, last_played_at, added_at, artwork_path, backdrop_path, overview, rating, dominant_color, accent_color, lyrics_path FROM media_items WHERE file_path = ?1",
                params![fp],
                |r| {
                    Ok(ExistingMediaPreserved {
                        id: r.get(0)?,
                        resume_position_ms: r.get(1)?,
                        completed: r.get::<_, i32>(2)? != 0,
                        play_count: r.get(3)?,
                        is_favorite: r.get::<_, i32>(4)? != 0,
                        last_played_at: r.get(5)?,
                        added_at: r.get(6)?,
                        artwork_path: r.get(7)?,
                        backdrop_path: r.get(8).unwrap_or(None),
                        overview: r.get(9).unwrap_or(None),
                        rating: r.get::<_, Option<f64>>(10).ok().flatten().map(|v| v as f32),
                        dominant_color: r.get(11)?,
                        accent_color: r.get(12)?,
                        lyrics_path: r.get(13)?,
                    })
                },
            )
            .optional()
            .map_err(|e| e.to_string())?
        } else {
            None
        };

        let mut merged = item.clone();
        if let Some(ex) = existing {
            merged.id = ex.id;
            merged.resume_position_ms = ex.resume_position_ms;
            merged.completed = ex.completed;
            merged.play_count = ex.play_count;
            merged.is_favorite = ex.is_favorite;
            merged.last_played_at = ex.last_played_at;
            merged.added_at = ex.added_at;
            if merged.artwork_path.is_none() {
                merged.artwork_path = ex.artwork_path;
            }
            if merged.backdrop_path.is_none() {
                merged.backdrop_path = ex.backdrop_path;
            }
            if merged.overview.is_none() {
                merged.overview = ex.overview;
            }
            if merged.rating.is_none() {
                merged.rating = ex.rating;
            }
            if merged.dominant_color.is_none() {
                merged.dominant_color = ex.dominant_color;
            }
            if merged.accent_color.is_none() {
                merged.accent_color = ex.accent_color;
            }
            if merged.lyrics_path.is_none() {
                merged.lyrics_path = ex.lyrics_path;
            }
        }

        conn.execute(
            r#"
            INSERT INTO media_items (
                id, file_path, stream_url, media_type, title, artist, album, album_artist,
                genre, year, track_number, disc_number, series_name, season_number, episode_number,
                duration_ms, file_size, bitrate, sample_rate, channels, video_width, video_height,
                video_fps, video_codec, video_pix_fmt, color_transfer, audio_codec, container,
                audio_tracks_json, subtitle_tracks_json, chapters_json,
                artwork_path, backdrop_path, overview, rating, dominant_color, accent_color, lyrics_path,
                resume_position_ms, completed, play_count, is_favorite, last_played_at, added_at,
                file_mtime, needs_transcode
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
                ?9, ?10, ?11, ?12, ?13, ?14, ?15,
                ?16, ?17, ?18, ?19, ?20, ?21, ?22,
                ?23, ?24, ?25, ?26, ?27, ?28,
                ?29, ?30, ?31,
                ?32, ?33, ?34, ?35, ?36, ?37, ?38,
                ?39, ?40, ?41, ?42, ?43, ?44,
                ?45, ?46
            )
            ON CONFLICT(id) DO UPDATE SET
                file_path = excluded.file_path,
                stream_url = excluded.stream_url,
                media_type = excluded.media_type,
                title = excluded.title,
                artist = excluded.artist,
                album = excluded.album,
                album_artist = excluded.album_artist,
                genre = excluded.genre,
                year = COALESCE(excluded.year, media_items.year),
                track_number = excluded.track_number,
                disc_number = excluded.disc_number,
                series_name = excluded.series_name,
                season_number = excluded.season_number,
                episode_number = excluded.episode_number,
                duration_ms = excluded.duration_ms,
                file_size = excluded.file_size,
                bitrate = excluded.bitrate,
                sample_rate = excluded.sample_rate,
                channels = excluded.channels,
                video_width = excluded.video_width,
                video_height = excluded.video_height,
                video_fps = COALESCE(excluded.video_fps, media_items.video_fps),
                video_codec = excluded.video_codec,
                video_pix_fmt = excluded.video_pix_fmt,
                color_transfer = COALESCE(excluded.color_transfer, media_items.color_transfer),
                audio_codec = excluded.audio_codec,
                container = excluded.container,
                audio_tracks_json = excluded.audio_tracks_json,
                subtitle_tracks_json = excluded.subtitle_tracks_json,
                chapters_json = excluded.chapters_json,
                artwork_path = COALESCE(excluded.artwork_path, media_items.artwork_path),
                backdrop_path = COALESCE(excluded.backdrop_path, media_items.backdrop_path),
                overview = COALESCE(excluded.overview, media_items.overview),
                rating = COALESCE(excluded.rating, media_items.rating),
                dominant_color = COALESCE(excluded.dominant_color, media_items.dominant_color),
                accent_color = COALESCE(excluded.accent_color, media_items.accent_color),
                lyrics_path = COALESCE(excluded.lyrics_path, media_items.lyrics_path),
                file_mtime = excluded.file_mtime,
                needs_transcode = excluded.needs_transcode
            "#,
            params![
                merged.id,
                merged.file_path,
                merged.stream_url,
                merged.media_type,
                merged.title,
                merged.artist,
                merged.album,
                merged.album_artist,
                merged.genre,
                merged.year,
                merged.track_number,
                merged.disc_number,
                merged.series_name,
                merged.season_number,
                merged.episode_number,
                merged.duration_ms,
                merged.file_size,
                merged.bitrate,
                merged.sample_rate,
                merged.channels,
                merged.video_width,
                merged.video_height,
                merged.video_fps.map(|v| v as f64),
                merged.video_codec,
                merged.video_pix_fmt,
                merged.color_transfer,
                merged.audio_codec,
                merged.container,
                audio_json,
                sub_json,
                chapters_json,
                merged.artwork_path,
                merged.backdrop_path,
                merged.overview,
                merged.rating.map(|v| v as f64),
                merged.dominant_color,
                merged.accent_color,
                merged.lyrics_path,
                merged.resume_position_ms,
                if merged.completed { 1 } else { 0 },
                merged.play_count,
                if merged.is_favorite { 1 } else { 0 },
                merged.last_played_at,
                merged.added_at,
                merged.file_mtime,
                0i32,
            ],
        )
        .map_err(|e| format!("Failed to upsert media item: {e}"))?;

        // Refresh FTS5 index
        conn.execute("DELETE FROM media_fts WHERE media_id = ?1", params![merged.id])
            .ok();
        conn.execute(
            "INSERT INTO media_fts (media_id, title, artist, album, series_name, genre) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                merged.id,
                merged.title,
                merged.artist.clone().unwrap_or_default(),
                merged.album.clone().unwrap_or_default(),
                merged.series_name.clone().unwrap_or_default(),
                merged.genre.clone().unwrap_or_default(),
            ],
        )
        .map_err(|e| format!("FTS insert error: {e}"))?;

        Ok(merged)
    }

    pub fn get_media_id_by_path(&self, file_path: &str) -> Result<Option<String>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT id FROM media_items WHERE file_path = ?1",
            params![file_path],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn get_file_mtime_map(&self) -> Result<HashMap<String, i64>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT file_path, COALESCE(file_mtime, 0) FROM media_items WHERE file_path IS NOT NULL")
            .map_err(|e| e.to_string())?;
        let mut map = HashMap::new();
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
            .map_err(|e| e.to_string())?;
        for row in rows.flatten() {
            map.insert(row.0, row.1);
        }
        Ok(map)
    }

    pub fn get_all_media(&self, media_type: Option<&str>) -> Result<Vec<MediaItem>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut items = Vec::new();
        if let Some(mt) = media_type {
            let mut stmt = conn
                .prepare("SELECT * FROM media_items WHERE media_type = ?1 ORDER BY added_at DESC, title COLLATE NOCASE ASC")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![mt], Self::row_to_media_item)
                .map_err(|e| e.to_string())?;
            for r in rows.flatten() {
                items.push(r);
            }
        } else {
            let mut stmt = conn
                .prepare("SELECT * FROM media_items ORDER BY added_at DESC, title COLLATE NOCASE ASC")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], Self::row_to_media_item)
                .map_err(|e| e.to_string())?;
            for r in rows.flatten() {
                items.push(r);
            }
        }
        Ok(items)
    }

    #[cfg(test)]
    pub fn get_media_by_id(&self, id: &str) -> Result<Option<MediaItem>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT * FROM media_items WHERE id = ?1",
            params![id],
            Self::row_to_media_item,
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn delete_media_item(&self, id: &str) -> Result<Option<String>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let artwork: Option<String> = conn
            .query_row(
                "SELECT artwork_path FROM media_items WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?
            .flatten();
        conn.execute("DELETE FROM media_fts WHERE media_id = ?1", params![id])
            .ok();
        conn.execute("DELETE FROM media_items WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(artwork)
    }

    pub fn delete_media_by_path(
        &self,
        file_path: &str,
    ) -> Result<Option<(String, Option<String>)>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let found: Option<(String, Option<String>)> = conn
            .query_row(
                "SELECT id, artwork_path FROM media_items WHERE file_path = ?1",
                params![file_path],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if let Some((ref id, _)) = found {
            conn.execute("DELETE FROM media_fts WHERE media_id = ?1", params![id])
                .ok();
            conn.execute("DELETE FROM media_items WHERE id = ?1", params![id])
                .map_err(|e| e.to_string())?;
        }
        Ok(found)
    }

    pub fn prune_missing_files_in_folder(
        &self,
        folder_path: &str,
    ) -> Result<Vec<(String, Option<String>)>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let (exact, win_prefix, unix_prefix) = folder_like_patterns(folder_path);
        let mut stmt = conn
            .prepare(
                "SELECT id, file_path, artwork_path FROM media_items WHERE file_path IS NOT NULL AND (file_path = ?1 OR file_path LIKE ?2 ESCAPE '\\' OR file_path LIKE ?3 ESCAPE '\\')",
            )
            .map_err(|e| e.to_string())?;
        let candidates: Vec<(String, String, Option<String>)> = stmt
            .query_map(params![exact, win_prefix, unix_prefix], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();

        let mut removed = Vec::new();
        for (id, fp, art) in candidates {
            if !Path::new(&fp).exists() {
                conn.execute("DELETE FROM media_fts WHERE media_id = ?1", params![id])
                    .ok();
                conn.execute("DELETE FROM media_items WHERE id = ?1", params![id])
                    .ok();
                removed.push((id, art));
            }
        }
        Ok(removed)
    }

    pub fn update_media_artwork(
        &self,
        id: &str,
        artwork_path: &str,
        dominant_color: Option<&str>,
        accent_color: Option<&str>,
    ) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE media_items SET artwork_path = ?2, dominant_color = COALESCE(?3, dominant_color), accent_color = COALESCE(?4, accent_color) WHERE id = ?1",
            params![id, artwork_path, dominant_color, accent_color],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_cinema_tmdb_metadata(
        &self,
        id: &str,
        poster_path: Option<&str>,
        backdrop_path: Option<&str>,
        overview: Option<&str>,
        rating: Option<f32>,
        year: Option<i32>,
        dominant_color: Option<&str>,
        accent_color: Option<&str>,
    ) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE media_items SET artwork_path = COALESCE(?2, artwork_path), backdrop_path = COALESCE(?3, backdrop_path), overview = COALESCE(?4, overview), rating = COALESCE(?5, rating), year = COALESCE(?6, year), dominant_color = COALESCE(?7, dominant_color), accent_color = COALESCE(?8, accent_color) WHERE id = ?1",
            params![
                id,
                poster_path,
                backdrop_path,
                overview,
                rating.map(|v| v as f64),
                year,
                dominant_color,
                accent_color
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Backfills FPS, HDR transfer function, chapters, and bitmap subtitle metadata for videos
    /// indexed before v4.3 without requiring a full folder rescan.
    pub fn update_video_probe_enrichment(
        &self,
        id: &str,
        video_fps: Option<f32>,
        color_transfer: Option<&str>,
        chapters: &[ChapterInfo],
        subtitle_tracks: &[SubtitleTrackInfo],
    ) -> Result<(), String> {
        let chapters_json = serde_json::to_string(chapters).unwrap_or_else(|_| "[]".into());
        let sub_json = serde_json::to_string(subtitle_tracks).unwrap_or_else(|_| "[]".into());
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE media_items SET video_fps = COALESCE(?2, video_fps), color_transfer = COALESCE(?3, color_transfer), chapters_json = ?4, subtitle_tracks_json = ?5 WHERE id = ?1",
            params![
                id,
                video_fps.map(|v| v as f64),
                color_transfer,
                chapters_json,
                sub_json,
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_media_completed(&self, media_id: &str, completed: bool) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let resume = if completed { 0i64 } else { -1i64 };
        if resume == 0 {
            conn.execute(
                "UPDATE media_items SET completed = 1, resume_position_ms = 0 WHERE id = ?1",
                params![media_id],
            )
            .map_err(|e| e.to_string())?;
        } else {
            conn.execute(
                "UPDATE media_items SET completed = 0 WHERE id = ?1",
                params![media_id],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn search_media(&self, query: &str, limit: usize) -> Result<Vec<MediaItem>, String> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.conn.lock().map_err(|e| e.to_string())?;

        // Build safe FTS5 prefix query: sanitize special characters
        let fts_tokens: Vec<String> = trimmed
            .split_whitespace()
            .map(|tok| {
                let clean: String = tok
                    .chars()
                    .filter(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                if clean.is_empty() {
                    String::new()
                } else {
                    format!("\"{}\"*", clean)
                }
            })
            .filter(|s| !s.is_empty())
            .collect();

        let mut results = Vec::new();
        if !fts_tokens.is_empty() {
            let fts_query = fts_tokens.join(" AND ");
            if let Ok(mut stmt) = conn.prepare(
                "SELECT m.* FROM media_fts f JOIN media_items m ON m.id = f.media_id WHERE media_fts MATCH ?1 ORDER BY bm25(media_fts) LIMIT ?2",
            )
                && let Ok(rows) = stmt.query_map(params![fts_query, limit as i64], Self::row_to_media_item) {
                    for r in rows.flatten() {
                        results.push(r);
                    }
                }
        }

        // Substring fallback if FTS returned nothing (handles symbols, partial middle strings)
        if results.is_empty() {
            let pattern = format!("%{}%", escape_sql_like(trimmed));
            let mut stmt = conn
                .prepare(
                    "SELECT * FROM media_items WHERE title LIKE ?1 ESCAPE '\\' OR artist LIKE ?1 ESCAPE '\\' OR album LIKE ?1 ESCAPE '\\' OR series_name LIKE ?1 ESCAPE '\\' OR genre LIKE ?1 ESCAPE '\\' ORDER BY play_count DESC, title ASC LIMIT ?2",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![pattern, limit as i64], Self::row_to_media_item)
                .map_err(|e| e.to_string())?;
            for r in rows.flatten() {
                results.push(r);
            }
        }

        Ok(results)
    }

    pub fn add_folder(&self, path: &str, kind: &str) -> Result<LibraryFolder, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let existing: Option<LibraryFolder> = conn
            .query_row(
                "SELECT id, path, kind, watch_enabled, last_scanned_at FROM library_folders WHERE path = ?1",
                params![path],
                |r| {
                    Ok(LibraryFolder {
                        id: r.get(0)?,
                        path: r.get(1)?,
                        kind: r.get(2)?,
                        watch_enabled: r.get::<_, i32>(3)? != 0,
                        last_scanned_at: r.get(4)?,
                    })
                },
            )
            .optional()
            .map_err(|e| e.to_string())?;

        if let Some(folder) = existing {
            return Ok(folder);
        }

        let folder = LibraryFolder {
            id: Uuid::new_v4().to_string(),
            path: path.to_string(),
            kind: kind.to_string(),
            watch_enabled: true,
            last_scanned_at: None,
        };
        conn.execute(
            "INSERT INTO library_folders (id, path, kind, watch_enabled, last_scanned_at) VALUES (?1, ?2, ?3, 1, NULL)",
            params![folder.id, folder.path, folder.kind],
        )
        .map_err(|e| e.to_string())?;
        Ok(folder)
    }

    pub fn list_folders(&self) -> Result<Vec<LibraryFolder>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT id, path, kind, watch_enabled, last_scanned_at FROM library_folders ORDER BY path ASC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(LibraryFolder {
                    id: r.get(0)?,
                    path: r.get(1)?,
                    kind: r.get(2)?,
                    watch_enabled: r.get::<_, i32>(3)? != 0,
                    last_scanned_at: r.get(4)?,
                })
            })
            .map_err(|e| e.to_string())?;
        Ok(rows.flatten().collect())
    }

    pub fn remove_folder(&self, id: &str) -> Result<RemovedFolderResult, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let folder_path: Option<String> = conn
            .query_row(
                "SELECT path FROM library_folders WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        conn.execute("DELETE FROM library_folders WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;

        let mut removed_items = Vec::new();
        if let Some(ref fp) = folder_path {
            let (exact, win_prefix, unix_prefix) = folder_like_patterns(fp);
            {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, artwork_path FROM media_items WHERE file_path = ?1 OR file_path LIKE ?2 ESCAPE '\\' OR file_path LIKE ?3 ESCAPE '\\'",
                    )
                    .map_err(|e| e.to_string())?;
                removed_items = stmt
                    .query_map(params![exact, win_prefix, unix_prefix], |r| {
                        Ok((r.get(0)?, r.get(1)?))
                    })
                    .map_err(|e| e.to_string())?
                    .flatten()
                    .collect();
            }
            conn.execute(
                "DELETE FROM media_fts WHERE media_id IN (SELECT id FROM media_items WHERE file_path = ?1 OR file_path LIKE ?2 ESCAPE '\\' OR file_path LIKE ?3 ESCAPE '\\')",
                params![exact, win_prefix, unix_prefix],
            )
            .ok();
            conn.execute(
                "DELETE FROM media_items WHERE file_path = ?1 OR file_path LIKE ?2 ESCAPE '\\' OR file_path LIKE ?3 ESCAPE '\\'",
                params![exact, win_prefix, unix_prefix],
            )
            .ok();
        }
        Ok((folder_path, removed_items))
    }

    pub fn touch_folder_scanned(&self, folder_path: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "UPDATE library_folders SET last_scanned_at = ?1 WHERE path = ?2",
            params![now, folder_path],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_resume_progress(
        &self,
        media_id: &str,
        position_ms: i64,
        completed: bool,
    ) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "UPDATE media_items SET resume_position_ms = ?2, completed = ?3, last_played_at = ?4 WHERE id = ?1",
            params![media_id, position_ms, if completed { 1 } else { 0 }, now],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Records actual listening duration in `play_history`, optionally incrementing `play_count`
    /// (so pausing/resuming mid-song records accurate duration without inflating `play_count`).
    pub fn record_listen_session(
        &self,
        media_id: &str,
        duration_listened_ms: i64,
        increment_play_count: bool,
    ) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = Utc::now().timestamp_millis();
        if increment_play_count {
            conn.execute(
                "UPDATE media_items SET play_count = play_count + 1, last_played_at = ?2 WHERE id = ?1",
                params![media_id, now],
            )
            .map_err(|e| e.to_string())?;
        } else {
            conn.execute(
                "UPDATE media_items SET last_played_at = ?2 WHERE id = ?1",
                params![media_id, now],
            )
            .map_err(|e| e.to_string())?;
        }
        if duration_listened_ms > 0 {
            conn.execute(
                "INSERT INTO play_history (media_id, played_at, duration_listened_ms) VALUES (?1, ?2, ?3)",
                params![media_id, now, duration_listened_ms],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn record_play(&self, media_id: &str, duration_listened_ms: i64) -> Result<(), String> {
        self.record_listen_session(media_id, duration_listened_ms, true)
    }

    pub fn toggle_favorite(&self, media_id: &str) -> Result<bool, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let current: i32 = conn
            .query_row(
                "SELECT is_favorite FROM media_items WHERE id = ?1",
                params![media_id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        let next = if current == 0 { 1 } else { 0 };
        conn.execute(
            "UPDATE media_items SET is_favorite = ?2 WHERE id = ?1",
            params![media_id, next],
        )
        .map_err(|e| e.to_string())?;
        Ok(next != 0)
    }

    pub fn list_playlists(&self) -> Result<Vec<Playlist>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT id, name, description, cover_path, is_smart, smart_rules_json, created_at, updated_at FROM playlists ORDER BY updated_at DESC")
            .map_err(|e| e.to_string())?;
        let base_rows: Vec<Playlist> = stmt
            .query_map([], |r| {
                let smart_str: Option<String> = r.get(5)?;
                let smart_rule = smart_str.and_then(|s| serde_json::from_str(&s).ok());
                Ok(Playlist {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    description: r.get(2)?,
                    cover_path: r.get(3)?,
                    is_smart: r.get::<_, i32>(4)? != 0,
                    smart_rule,
                    item_ids: Vec::new(),
                    created_at: r.get(6)?,
                    updated_at: r.get(7)?,
                })
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();

        let mut item_stmt = conn
            .prepare("SELECT media_id FROM playlist_items WHERE playlist_id = ?1 ORDER BY position ASC")
            .map_err(|e| e.to_string())?;

        let mut playlists = Vec::with_capacity(base_rows.len());
        for mut pl in base_rows {
            let ids: Vec<String> = item_stmt
                .query_map(params![pl.id], |r| r.get(0))
                .map_err(|e| e.to_string())?
                .flatten()
                .collect();
            pl.item_ids = ids;
            playlists.push(pl);
        }
        Ok(playlists)
    }

    pub fn create_playlist(
        &self,
        name: &str,
        description: Option<&str>,
    ) -> Result<Playlist, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = Utc::now().timestamp_millis();
        let pl = Playlist {
            id: Uuid::new_v4().to_string(),
            name: name.to_string(),
            description: description.map(|s| s.to_string()),
            cover_path: None,
            is_smart: false,
            smart_rule: None,
            item_ids: Vec::new(),
            created_at: now,
            updated_at: now,
        };
        conn.execute(
            "INSERT INTO playlists (id, name, description, is_smart, created_at, updated_at) VALUES (?1, ?2, ?3, 0, ?4, ?5)",
            params![pl.id, pl.name, pl.description, pl.created_at, pl.updated_at],
        )
        .map_err(|e| e.to_string())?;
        Ok(pl)
    }

    pub fn create_smart_playlist(
        &self,
        name: &str,
        description: Option<&str>,
        smart_rule: &serde_json::Value,
    ) -> Result<Playlist, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = Utc::now().timestamp_millis();
        let rule_json = serde_json::to_string(smart_rule).map_err(|e| e.to_string())?;
        let pl = Playlist {
            id: Uuid::new_v4().to_string(),
            name: name.to_string(),
            description: description.map(|s| s.to_string()),
            cover_path: None,
            is_smart: true,
            smart_rule: Some(smart_rule.clone()),
            item_ids: Vec::new(),
            created_at: now,
            updated_at: now,
        };
        conn.execute(
            "INSERT INTO playlists (id, name, description, is_smart, smart_rules_json, created_at, updated_at) VALUES (?1, ?2, ?3, 1, ?4, ?5, ?6)",
            params![pl.id, pl.name, pl.description, rule_json, pl.created_at, pl.updated_at],
        )
        .map_err(|e| e.to_string())?;
        Ok(pl)
    }

    pub fn update_smart_playlist(
        &self,
        id: &str,
        name: &str,
        smart_rule: &serde_json::Value,
    ) -> Result<(), String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Playlist name cannot be empty".into());
        }
        let rule_json = serde_json::to_string(smart_rule).map_err(|e| e.to_string())?;
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "UPDATE playlists SET name = ?2, smart_rules_json = ?3, updated_at = ?4 WHERE id = ?1 AND is_smart = 1",
            params![id, trimmed, rule_json, now],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn rename_playlist(&self, id: &str, name: &str) -> Result<(), String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Playlist name cannot be empty".into());
        }
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "UPDATE playlists SET name = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, trimmed, now],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_playlist(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM playlists WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn add_item_to_playlist(&self, playlist_id: &str, media_id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let max_pos: i32 = conn
            .query_row(
                "SELECT COALESCE(MAX(position), -1) FROM playlist_items WHERE playlist_id = ?1",
                params![playlist_id],
                |r| r.get(0),
            )
            .unwrap_or(-1);
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "INSERT OR IGNORE INTO playlist_items (playlist_id, media_id, position, added_at) VALUES (?1, ?2, ?3, ?4)",
            params![playlist_id, media_id, max_pos + 1, now],
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE playlists SET updated_at = ?2 WHERE id = ?1",
            params![playlist_id, now],
        )
        .ok();
        Ok(())
    }

    pub fn remove_item_from_playlist(
        &self,
        playlist_id: &str,
        media_id: &str,
    ) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "DELETE FROM playlist_items WHERE playlist_id = ?1 AND media_id = ?2",
            params![playlist_id, media_id],
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE playlists SET updated_at = ?2 WHERE id = ?1",
            params![playlist_id, now],
        )
        .ok();
        Ok(())
    }

    pub fn get_play_history(&self, limit: usize) -> Result<Vec<PlayHistoryEntry>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT id, media_id, played_at, duration_listened_ms FROM play_history ORDER BY played_at DESC LIMIT ?1")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![limit as i64], |r| {
                Ok(PlayHistoryEntry {
                    id: r.get(0)?,
                    media_id: r.get(1)?,
                    played_at: r.get(2)?,
                    duration_listened_ms: r.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?;
        Ok(rows.flatten().collect())
    }

    pub fn get_insights(&self) -> Result<InsightsData, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let total_plays: i64 = conn
            .query_row("SELECT COALESCE(SUM(play_count), 0) FROM media_items", [], |r| r.get(0))
            .unwrap_or(0);
        let total_duration_ms: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(duration_listened_ms), 0) FROM play_history",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let total_audio_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM media_items WHERE media_type = 'audio'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let total_video_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM media_items WHERE media_type = 'video'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let total_stream_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM media_items WHERE media_type = 'stream'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);

        let mut top_artists = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT COALESCE(m.artist, 'Unknown') as artist_name, SUM(m.play_count) as p, \
             COALESCE((SELECT SUM(h.duration_listened_ms) FROM play_history h \
                       JOIN media_items m2 ON m2.id = h.media_id \
                       WHERE m2.media_type = 'audio' AND COALESCE(m2.artist, 'Unknown') = COALESCE(m.artist, 'Unknown')), 0) as listened_ms \
             FROM media_items m WHERE m.media_type = 'audio' AND m.play_count > 0 \
             GROUP BY COALESCE(m.artist, 'Unknown') ORDER BY p DESC, listened_ms DESC LIMIT 8",
        )
            && let Ok(rows) = stmt.query_map([], |r| {
                Ok(TopArtistStat {
                    name: r.get(0)?,
                    plays: r.get(1)?,
                    duration_ms: r.get(2)?,
                })
            }) {
                top_artists = rows.flatten().collect();
            }

        let mut top_genres = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT COALESCE(NULLIF(TRIM(genre), ''), '') as g, COUNT(*) as c FROM media_items GROUP BY g ORDER BY c DESC LIMIT 8",
        )
            && let Ok(rows) = stmt.query_map([], |r| {
                Ok(TopGenreStat {
                    name: r.get(0)?,
                    count: r.get(1)?,
                })
            }) {
                top_genres = rows.flatten().collect();
            }

        let mut recent_activity = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT strftime('%Y-%m-%d', played_at / 1000, 'unixepoch', 'localtime') as d, COUNT(*), COALESCE(SUM(duration_listened_ms), 0) / 60000 FROM play_history GROUP BY d ORDER BY d DESC LIMIT 14",
        )
            && let Ok(rows) = stmt.query_map([], |r| {
                Ok(DailyActivityStat {
                    day: r.get(0)?,
                    plays: r.get(1)?,
                    minutes: r.get(2)?,
                })
            }) {
                recent_activity = rows.flatten().collect();
                recent_activity.reverse();
            }

        Ok(InsightsData {
            total_plays,
            total_duration_ms,
            total_audio_count,
            total_video_count,
            total_stream_count,
            top_artists,
            top_genres,
            recent_activity,
        })
    }

    pub fn set_setting(&self, key: &str, value_json: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO app_settings (key, value_json) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
            params![key, value_json],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT value_json FROM app_settings WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    #[cfg(test)]
    pub fn get_all_settings(&self) -> Result<HashMap<String, String>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT key, value_json FROM app_settings")
            .map_err(|e| e.to_string())?;
        let mut map = HashMap::new();
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        for (k, v) in rows.flatten() {
            map.insert(k, v);
        }
        Ok(map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_audio(id: &str, title: &str, artist: &str) -> MediaItem {
        MediaItem {
            id: id.into(),
            file_path: Some(format!("C:/Music/{id}.flac")),
            stream_url: None,
            media_type: "audio".into(),
            title: title.into(),
            artist: Some(artist.into()),
            album: Some("Aurora Nights".into()),
            album_artist: Some(artist.into()),
            genre: Some("Ambient".into()),
            year: Some(2025),
            track_number: Some(1),
            disc_number: Some(1),
            series_name: None,
            season_number: None,
            episode_number: None,
            duration_ms: 215_000,
            file_size: 28_000_000,
            bitrate: Some(980),
            sample_rate: Some(48_000),
            channels: Some(2),
            video_width: None,
            video_height: None,
            video_fps: None,
            video_codec: None,
            video_pix_fmt: None,
            color_transfer: None,
            audio_codec: Some("flac".into()),
            container: Some("flac".into()),
            audio_tracks: vec![],
            subtitle_tracks: vec![],
            chapters: vec![],
            artwork_path: None,
            backdrop_path: None,
            overview: None,
            rating: None,
            dominant_color: Some("#2dd4bf".into()),
            accent_color: Some("#38bdf8".into()),
            lyrics_path: None,
            resume_position_ms: 0,
            completed: false,
            play_count: 0,
            is_favorite: false,
            last_played_at: None,
            added_at: Utc::now().timestamp_millis(),
            file_mtime: Some(1000),
        }
    }

    #[test]
    fn test_upsert_search_favorites_and_playlists() {
        let db = Database::open_in_memory().unwrap();
        let m1 = db
            .upsert_media_item(&sample_audio("t1", "Ánh Sáng Cực Quang", "Minh Quân"))
            .unwrap();
        let _m2 = db
            .upsert_media_item(&sample_audio("t2", "Nebula Horizon", "Luna Synth"))
            .unwrap();

        let fts_hits = db.search_media("Cực Quang", 10).unwrap();
        assert_eq!(fts_hits.len(), 1);
        assert_eq!(fts_hits[0].id, m1.id);

        let fav = db.toggle_favorite(&m1.id).unwrap();
        assert!(fav);
        db.record_play(&m1.id, 180_000).unwrap();
        db.update_resume_progress(&m1.id, 42_000, false).unwrap();

        let reloaded = db.get_media_by_id(&m1.id).unwrap().unwrap();
        assert!(reloaded.is_favorite);
        assert_eq!(reloaded.play_count, 1);
        assert_eq!(reloaded.resume_position_ms, 42_000);

        let pl = db.create_playlist("Chill Đêm", Some("Nhạc đêm")).unwrap();
        db.add_item_to_playlist(&pl.id, &m1.id).unwrap();
        let all_pl = db.list_playlists().unwrap();
        assert_eq!(all_pl.len(), 1);
        assert_eq!(all_pl[0].item_ids, vec![m1.id.clone()]);

        let insights = db.get_insights().unwrap();
        assert_eq!(insights.total_plays, 1);
        assert_eq!(insights.total_audio_count, 2);
    }

    #[test]
    fn test_remove_folder_respects_path_boundary_and_like_wildcards() {
        let db = Database::open_in_memory().unwrap();
        let f_music = db.add_folder(r"D:\Music", "music").unwrap();
        let _f_music2 = db.add_folder(r"D:\Music2", "music").unwrap();
        let f_under = db.add_folder(r"D:\My_Music", "music").unwrap();

        let mut a1 = sample_audio("a1", "Inside Music", "Artist");
        a1.file_path = Some(r"D:\Music\song1.flac".into());
        let mut a2 = sample_audio("a2", "Inside Music2", "Artist");
        a2.file_path = Some(r"D:\Music2\song2.flac".into());
        let mut a3 = sample_audio("a3", "Inside My_Music", "Artist");
        a3.file_path = Some(r"D:\My_Music\song3.flac".into());
        let mut a4 = sample_audio("a4", "Inside MyXMusic", "Artist");
        a4.file_path = Some(r"D:\MyXMusic\song4.flac".into());

        db.upsert_media_item(&a1).unwrap();
        db.upsert_media_item(&a2).unwrap();
        db.upsert_media_item(&a3).unwrap();
        db.upsert_media_item(&a4).unwrap();

        // Removing D:\Music must NOT remove D:\Music2\song2.flac
        let (path, removed) = db.remove_folder(&f_music.id).unwrap();
        assert_eq!(path.as_deref(), Some(r"D:\Music"));
        assert_eq!(removed.len(), 1);
        assert!(db.get_media_by_id("a1").unwrap().is_none());
        assert!(db.get_media_by_id("a2").unwrap().is_some());

        // Removing D:\My_Music must NOT remove D:\MyXMusic\song4.flac (underscore wildcard check)
        let (_, removed_under) = db.remove_folder(&f_under.id).unwrap();
        assert_eq!(removed_under.len(), 1);
        assert!(db.get_media_by_id("a3").unwrap().is_none());
        assert!(db.get_media_by_id("a4").unwrap().is_some());
    }

    #[test]
    fn test_upsert_preserves_custom_artwork_in_return_value() {
        let db = Database::open_in_memory().unwrap();
        let mut item = sample_audio("art1", "Artwork Song", "Artist");
        item.artwork_path = Some(r"C:\cache\tmdb.jpg".into());
        item.dominant_color = Some("#112233".into());
        db.upsert_media_item(&item).unwrap();

        let mut reindexed = sample_audio("new_uuid", "Artwork Song", "Artist");
        reindexed.file_path = item.file_path.clone();
        reindexed.artwork_path = None;
        reindexed.dominant_color = None;

        let merged = db.upsert_media_item(&reindexed).unwrap();
        assert_eq!(merged.id, "art1");
        assert_eq!(merged.artwork_path.as_deref(), Some(r"C:\cache\tmdb.jpg"));
        assert_eq!(merged.dominant_color.as_deref(), Some("#112233"));
    }

    #[test]
    fn test_settings_streams_playlist_removal_and_insights_duration() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("app_preferences_v4", r#"{"is_vi":false}"#).unwrap();
        assert_eq!(
            db.get_setting("app_preferences_v4").unwrap().as_deref(),
            Some(r#"{"is_vi":false}"#)
        );

        let track = db.upsert_media_item(&sample_audio("s1", "Track One", "Artist A")).unwrap();
        let mut stream = sample_audio("st1", "Lo-Fi Radio", "Chill");
        stream.file_path = None;
        stream.stream_url = Some("https://radio.example.com/live.m3u8".into());
        stream.media_type = "stream".into();
        db.upsert_media_item(&stream).unwrap();

        let pl = db.create_playlist("Old Name", None).unwrap();
        db.rename_playlist(&pl.id, "Renamed Mix").unwrap();
        db.add_item_to_playlist(&pl.id, &track.id).unwrap();
        assert_eq!(db.list_playlists().unwrap()[0].name, "Renamed Mix");
        db.remove_item_from_playlist(&pl.id, &track.id).unwrap();
        assert!(db.list_playlists().unwrap()[0].item_ids.is_empty());

        db.record_play(&track.id, 125_000).unwrap();
        // Pause-only session should add listened duration WITHOUT incrementing play_count!
        db.record_listen_session(&track.id, 30_000, false).unwrap();
        let reloaded_track = db.get_media_by_id(&track.id).unwrap().unwrap();
        assert_eq!(reloaded_track.play_count, 1);
        let insights = db.get_insights().unwrap();
        assert_eq!(insights.total_duration_ms, 155_000);
        assert_eq!(insights.top_artists[0].duration_ms, 155_000);
        assert_eq!(insights.total_stream_count, 1);
        assert!(!insights.top_genres.is_empty());
        assert!(!insights.recent_activity.is_empty());

        let rule = crate::smart_playlist::SmartPlaylistRule::preset_most_played();
        let smart = db
            .create_smart_playlist("Top Played", Some("Auto"), &rule.to_value())
            .unwrap();
        assert!(smart.is_smart);
        let listed = db.list_playlists().unwrap();
        let found = listed.iter().find(|p| p.id == smart.id).unwrap();
        assert!(found.is_smart);
        assert!(found.smart_rule.is_some());
    }

    #[test]
    fn test_cinema_metadata_chapters_hdr_and_completed_toggle() {
        let db = Database::open_in_memory().unwrap();
        let mut vid = sample_audio("vid-1", "Blade Runner", "Villeneuve");
        vid.media_type = "video".into();
        vid.video_width = Some(3840);
        vid.video_height = Some(2160);
        vid.video_fps = Some(23.976);
        vid.color_transfer = Some("smpte2084".into());
        vid.chapters = vec![
            ChapterInfo {
                index: 0,
                start_ms: 0,
                end_ms: 120_000,
                title: "Prologue".into(),
            },
            ChapterInfo {
                index: 1,
                start_ms: 120_000,
                end_ms: 215_000,
                title: "Climax".into(),
            },
        ];
        db.upsert_media_item(&vid).unwrap();

        db.update_cinema_tmdb_metadata(
            "vid-1",
            Some(r"C:\cache\poster.jpg"),
            Some(r"C:\cache\backdrop.jpg"),
            Some("A neon-soaked future detective story."),
            Some(8.4),
            Some(2017),
            None,
            None,
        )
        .unwrap();
        db.set_media_completed("vid-1", true).unwrap();

        let loaded = db.get_media_by_id("vid-1").unwrap().unwrap();
        assert!(loaded.is_hdr());
        assert_eq!(loaded.resolution_badge(), Some("4K"));
        assert_eq!(loaded.chapters.len(), 2);
        assert_eq!(loaded.chapters[1].title, "Climax");
        assert_eq!(
            loaded.backdrop_path.as_deref(),
            Some(r"C:\cache\backdrop.jpg")
        );
        assert_eq!(
            loaded.overview.as_deref(),
            Some("A neon-soaked future detective story.")
        );
        assert!(loaded.rating.is_some_and(|r| (r - 8.4).abs() < 0.05));
        assert!(loaded.completed);
    }
}
