use crate::media::path_utils::{canonical_path_key, is_path_in_folder, normalize_path};
use crate::models::{
    AudioTrackInfo, DailyActivityStat, InsightsData, LibraryFolder, MediaItem, PlayHistoryEntry,
    Playlist, SubtitleTrackInfo, TopArtistStat, TopGenreStat,
};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

pub type RemovedMediaRecord = (String, Option<String>);
pub type RemovedFolderResult = (Option<String>, Vec<RemovedMediaRecord>);

#[derive(Debug, Clone, Copy)]
pub struct ScanFileState {
    pub mtime: i64,
    pub video_codec_missing: bool,
}

/// Fold Vietnamese (precomposed NFC + combining NFD diacritics + đ/Đ) and common Latin accents
/// into lowercase ASCII for accent- and case-insensitive search (FTS5 & substring fallback).
pub fn normalize_vietnamese_search(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        // Strip Unicode combining diacritical marks (handles NFD-decomposed Vietnamese)
        if ('\u{0300}'..='\u{036F}').contains(&ch) {
            continue;
        }
        let mapped = match ch {
            'á' | 'à' | 'ả' | 'ã' | 'ạ' | 'ă' | 'ắ' | 'ằ' | 'ẳ' | 'ẵ' | 'ặ' | 'â' | 'ấ' | 'ầ'
            | 'ẩ' | 'ẫ' | 'ậ' | 'Á' | 'À' | 'Ả' | 'Ã' | 'Ạ' | 'Ă' | 'Ắ' | 'Ằ' | 'Ẳ' | 'Ẵ' | 'Ặ'
            | 'Â' | 'Ấ' | 'Ầ' | 'Ẩ' | 'Ẫ' | 'Ậ' | 'ä' | 'å' | 'Ä' | 'Å' => 'a',
            'é' | 'è' | 'ẻ' | 'ẽ' | 'ẹ' | 'ê' | 'ế' | 'ề' | 'ể' | 'ễ' | 'ệ' | 'É' | 'È' | 'Ẻ'
            | 'Ẽ' | 'Ẹ' | 'Ê' | 'Ế' | 'Ề' | 'Ể' | 'Ễ' | 'Ệ' | 'ë' | 'Ë' => 'e',
            'í' | 'ì' | 'ỉ' | 'ĩ' | 'ị' | 'Í' | 'Ì' | 'Ỉ' | 'Ĩ' | 'Ị' | 'î' | 'ï' | 'Î' | 'Ï' => {
                'i'
            }
            'ó' | 'ò' | 'ỏ' | 'õ' | 'ọ' | 'ô' | 'ố' | 'ồ' | 'ổ' | 'ỗ' | 'ộ' | 'ơ' | 'ớ' | 'ờ'
            | 'ở' | 'ỡ' | 'ợ' | 'Ó' | 'Ò' | 'Ỏ' | 'Õ' | 'Ọ' | 'Ô' | 'Ố' | 'Ồ' | 'Ổ' | 'Ỗ' | 'Ộ'
            | 'Ơ' | 'Ớ' | 'Ờ' | 'Ở' | 'Ỡ' | 'Ợ' | 'ö' | 'ø' | 'Ö' | 'Ø' => 'o',
            'ú' | 'ù' | 'ủ' | 'ũ' | 'ụ' | 'ư' | 'ứ' | 'ừ' | 'ử' | 'ữ' | 'ự' | 'Ú' | 'Ù' | 'Ủ'
            | 'Ũ' | 'Ụ' | 'Ư' | 'Ứ' | 'Ừ' | 'Ử' | 'Ữ' | 'Ự' | 'û' | 'ü' | 'Û' | 'Ü' => 'u',
            'ý' | 'ỳ' | 'ỷ' | 'ỹ' | 'ỵ' | 'Ý' | 'Ỳ' | 'Ỷ' | 'Ỹ' | 'Ỵ' | 'ÿ' | 'Ÿ' => 'y',
            'đ' | 'Đ' => 'd',
            'ñ' | 'Ñ' => 'n',
            'ç' | 'Ç' => 'c',
            other => {
                for lc in other.to_lowercase() {
                    out.push(lc);
                }
                continue;
            }
        };
        out.push(mapped);
    }
    out
}

fn build_search_norm(
    title: &str,
    artist: Option<&str>,
    album: Option<&str>,
    series_name: Option<&str>,
    genre: Option<&str>,
) -> String {
    let combined = format!(
        "{} {} {} {} {}",
        title,
        artist.unwrap_or(""),
        album.unwrap_or(""),
        series_name.unwrap_or(""),
        genre.unwrap_or(""),
    );
    normalize_vietnamese_search(&combined)
}

struct ExistingMediaPreserved {
    id: String,
    resume_position_ms: i64,
    completed: bool,
    play_count: i64,
    is_favorite: bool,
    last_played_at: Option<i64>,
    added_at: i64,
    artwork_path: Option<String>,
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
                genre,
                search_norm,
                tokenize='unicode61 remove_diacritics 2'
            );
            "#,
        )
        .map_err(|e| format!("Schema init error: {e}"))?;
        // Safe additive migration for existing databases created before video_pix_fmt was tracked
        let _ = conn.execute("ALTER TABLE media_items ADD COLUMN video_pix_fmt TEXT", []);
        // Safe idempotent migration: upgrade already-indexed browser-native MKV videos (H.264 8-bit/VP8/VP9/AV1
        // + AAC/MP3/Opus/Vorbis/FLAC) to Direct Play over HTTP 206 byte ranges without requiring a manual rescan.
        let _ = conn.execute(
            r#"
            UPDATE media_items
            SET needs_transcode = 0
            WHERE media_type = 'video'
              AND needs_transcode = 1
              AND LOWER(COALESCE(file_path, '')) LIKE '%.mkv'
              AND (
                  (LOWER(COALESCE(video_codec, '')) = 'h264'
                   AND (video_pix_fmt IS NULL OR LOWER(video_pix_fmt) IN ('', 'yuv420p', 'yuvj420p', 'nv12')))
                  OR LOWER(COALESCE(video_codec, '')) IN ('vp8', 'vp9', 'av1')
              )
              AND (audio_codec IS NULL OR LOWER(audio_codec) IN ('', 'aac', 'mp3', 'opus', 'vorbis', 'flac'))
            "#,
            [],
        );

        // One-time schema rev 2 migration:
        // (1) Deduplicate & normalize Windows paths in `library_folders` & `media_items`
        // (2) Upgrade `media_fts` to include normalized Vietnamese `search_norm` column & `remove_diacritics 2`
        let current_rev: i64 = conn
            .query_row(
                "SELECT value_json FROM app_settings WHERE key = 'db_schema_rev'",
                [],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .ok()
            .flatten()
            .and_then(|s| s.trim_matches('"').parse::<i64>().ok())
            .unwrap_or(1);

        if current_rev < 2 {
            // 1. Normalize folder paths & remove case-only duplicates
            let folders: Vec<(String, String)> = conn
                .prepare("SELECT id, path FROM library_folders ORDER BY last_scanned_at DESC")
                .ok()
                .and_then(|mut st| {
                    st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                        .ok()
                        .map(|rows| rows.flatten().collect())
                })
                .unwrap_or_default();
            let mut seen_folders: HashSet<String> = HashSet::new();
            for (fid, fpath) in folders {
                let norm = normalize_path(&fpath);
                let key = canonical_path_key(&norm);
                if !seen_folders.insert(key) {
                    let _ = conn.execute("DELETE FROM library_folders WHERE id = ?1", params![fid]);
                } else if norm != fpath {
                    let _ = conn.execute(
                        "UPDATE library_folders SET path = ?2 WHERE id = ?1",
                        params![fid, norm],
                    );
                }
            }

            // 2. Normalize media_items.file_path & merge Windows case-only duplicates safely
            let media_paths: Vec<(String, String, i64, i32, i64)> = conn
                .prepare("SELECT id, file_path, play_count, is_favorite, resume_position_ms FROM media_items WHERE file_path IS NOT NULL ORDER BY play_count DESC, added_at ASC")
                .ok()
                .and_then(|mut st| {
                    st.query_map([], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, i64>(2)?,
                            r.get::<_, i32>(3)?,
                            r.get::<_, i64>(4)?,
                        ))
                    })
                    .ok()
                    .map(|rows| rows.flatten().collect())
                })
                .unwrap_or_default();
            let mut seen_media: HashMap<String, String> = HashMap::new();
            for (mid, mpath, plays, fav, resume) in media_paths {
                let norm = normalize_path(&mpath);
                let key = canonical_path_key(&norm);
                if let Some(keep_id) = seen_media.get(&key) {
                    let _ = conn.execute(
                        "UPDATE media_items SET play_count = play_count + ?2, is_favorite = MAX(is_favorite, ?3), resume_position_ms = MAX(resume_position_ms, ?4) WHERE id = ?1",
                        params![keep_id, plays, fav, resume],
                    );
                    let _ = conn.execute(
                        "UPDATE OR IGNORE playlist_items SET media_id = ?1 WHERE media_id = ?2",
                        params![keep_id, mid],
                    );
                    let _ = conn.execute("DELETE FROM media_items WHERE id = ?1", params![mid]);
                } else {
                    seen_media.insert(key, mid.clone());
                    if norm != mpath {
                        let _ = conn.execute(
                            "UPDATE media_items SET file_path = ?2 WHERE id = ?1",
                            params![mid, norm],
                        );
                    }
                }
            }

            // 3. Rebuild media_fts with Vietnamese search_norm column & remove_diacritics 2
            let _ = conn.execute_batch(
                r#"
                DROP TABLE IF EXISTS media_fts;
                CREATE VIRTUAL TABLE media_fts USING fts5(
                    media_id UNINDEXED,
                    title,
                    artist,
                    album,
                    series_name,
                    genre,
                    search_norm,
                    tokenize='unicode61 remove_diacritics 2'
                );
                "#,
            );

            type FtsIndexRow = (
                String,
                String,
                Option<String>,
                Option<String>,
                Option<String>,
                Option<String>,
            );
            let rows_to_index: Vec<FtsIndexRow> = conn
                .prepare("SELECT id, title, artist, album, series_name, genre FROM media_items")
                .ok()
                .and_then(|mut st| {
                    st.query_map([], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, Option<String>>(2)?,
                            r.get::<_, Option<String>>(3)?,
                            r.get::<_, Option<String>>(4)?,
                            r.get::<_, Option<String>>(5)?,
                        ))
                    })
                    .ok()
                    .map(|rows| rows.flatten().collect())
                })
                .unwrap_or_default();

            for (id, title, artist, album, series_name, genre) in rows_to_index {
                let norm_text = build_search_norm(
                    &title,
                    artist.as_deref(),
                    album.as_deref(),
                    series_name.as_deref(),
                    genre.as_deref(),
                );
                let _ = conn.execute(
                    "INSERT INTO media_fts (media_id, title, artist, album, series_name, genre, search_norm) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        id,
                        title,
                        artist.unwrap_or_default(),
                        album.unwrap_or_default(),
                        series_name.unwrap_or_default(),
                        genre.unwrap_or_default(),
                        norm_text,
                    ],
                );
            }

            let _ = conn.execute(
                "INSERT INTO app_settings (key, value_json) VALUES ('db_schema_rev', '2') ON CONFLICT(key) DO UPDATE SET value_json = '2'",
                [],
            );
        }
        Ok(())
    }

    fn row_to_media_item(row: &Row<'_>) -> rusqlite::Result<MediaItem> {
        let audio_json: String = row.get("audio_tracks_json")?;
        let sub_json: String = row.get("subtitle_tracks_json")?;
        let audio_tracks: Vec<AudioTrackInfo> =
            serde_json::from_str(&audio_json).unwrap_or_default();
        let subtitle_tracks: Vec<SubtitleTrackInfo> =
            serde_json::from_str(&sub_json).unwrap_or_default();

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
            video_codec: row.get("video_codec")?,
            video_pix_fmt: row.get("video_pix_fmt").unwrap_or(None),
            audio_codec: row.get("audio_codec")?,
            container: row.get("container")?,
            audio_tracks,
            subtitle_tracks,
            artwork_path: row.get("artwork_path")?,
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
            needs_transcode: row.get::<_, i32>("needs_transcode")? != 0,
        })
    }

    pub fn upsert_media_item(&self, item: &MediaItem) -> Result<MediaItem, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let audio_json = serde_json::to_string(&item.audio_tracks).unwrap_or_else(|_| "[]".into());
        let sub_json = serde_json::to_string(&item.subtitle_tracks).unwrap_or_else(|_| "[]".into());

        let mut merged = item.clone();
        if let Some(ref fp) = merged.file_path {
            merged.file_path = Some(normalize_path(fp));
        }

        // Preserve existing id, user stats & custom metadata if matching file_path already exists
        let existing: Option<ExistingMediaPreserved> = if let Some(ref fp) = merged.file_path {
            #[cfg(target_os = "windows")]
            let sql = "SELECT id, resume_position_ms, completed, play_count, is_favorite, last_played_at, added_at, artwork_path, dominant_color, accent_color, lyrics_path FROM media_items WHERE LOWER(file_path) = LOWER(?1)";
            #[cfg(not(target_os = "windows"))]
            let sql = "SELECT id, resume_position_ms, completed, play_count, is_favorite, last_played_at, added_at, artwork_path, dominant_color, accent_color, lyrics_path FROM media_items WHERE file_path = ?1";
            conn.query_row(sql, params![fp], |r| {
                Ok(ExistingMediaPreserved {
                    id: r.get(0)?,
                    resume_position_ms: r.get(1)?,
                    completed: r.get::<_, i32>(2)? != 0,
                    play_count: r.get(3)?,
                    is_favorite: r.get::<_, i32>(4)? != 0,
                    last_played_at: r.get(5)?,
                    added_at: r.get(6)?,
                    artwork_path: r.get(7)?,
                    dominant_color: r.get(8)?,
                    accent_color: r.get(9)?,
                    lyrics_path: r.get(10)?,
                })
            })
            .optional()
            .map_err(|e| e.to_string())?
        } else {
            None
        };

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
            if merged.dominant_color.is_none() {
                merged.dominant_color = ex.dominant_color;
            }
            if merged.accent_color.is_none() {
                merged.accent_color = ex.accent_color;
            }
            // Only keep previous lyrics_path if the sidecar file still exists on disk
            if merged.lyrics_path.is_none() {
                if let Some(old_lrc) = ex.lyrics_path {
                    if Path::new(&old_lrc).is_file() {
                        merged.lyrics_path = Some(old_lrc);
                    }
                }
            }
        }

        conn.execute(
            r#"
            INSERT INTO media_items (
                id, file_path, stream_url, media_type, title, artist, album, album_artist,
                genre, year, track_number, disc_number, series_name, season_number, episode_number,
                duration_ms, file_size, bitrate, sample_rate, channels, video_width, video_height,
                video_codec, video_pix_fmt, audio_codec, container, audio_tracks_json, subtitle_tracks_json,
                artwork_path, dominant_color, accent_color, lyrics_path,
                resume_position_ms, completed, play_count, is_favorite, last_played_at, added_at,
                file_mtime, needs_transcode
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
                ?9, ?10, ?11, ?12, ?13, ?14, ?15,
                ?16, ?17, ?18, ?19, ?20, ?21, ?22,
                ?23, ?24, ?25, ?26, ?27, ?28,
                ?29, ?30, ?31, ?32,
                ?33, ?34, ?35, ?36, ?37, ?38,
                ?39, ?40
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
                year = excluded.year,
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
                video_codec = excluded.video_codec,
                video_pix_fmt = excluded.video_pix_fmt,
                audio_codec = excluded.audio_codec,
                container = excluded.container,
                audio_tracks_json = excluded.audio_tracks_json,
                subtitle_tracks_json = excluded.subtitle_tracks_json,
                artwork_path = COALESCE(excluded.artwork_path, media_items.artwork_path),
                dominant_color = COALESCE(excluded.dominant_color, media_items.dominant_color),
                accent_color = COALESCE(excluded.accent_color, media_items.accent_color),
                lyrics_path = excluded.lyrics_path,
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
                merged.video_codec,
                merged.video_pix_fmt,
                merged.audio_codec,
                merged.container,
                audio_json,
                sub_json,
                merged.artwork_path,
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
                if merged.needs_transcode { 1 } else { 0 },
            ],
        )
        .map_err(|e| format!("Failed to upsert media item: {e}"))?;

        // Refresh FTS5 index (with Vietnamese accent-folded `search_norm` column)
        let search_norm = build_search_norm(
            &merged.title,
            merged.artist.as_deref(),
            merged.album.as_deref(),
            merged.series_name.as_deref(),
            merged.genre.as_deref(),
        );
        conn.execute("DELETE FROM media_fts WHERE media_id = ?1", params![merged.id])
            .ok();
        conn.execute(
            "INSERT INTO media_fts (media_id, title, artist, album, series_name, genre, search_norm) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                merged.id,
                merged.title,
                merged.artist.clone().unwrap_or_default(),
                merged.album.clone().unwrap_or_default(),
                merged.series_name.clone().unwrap_or_default(),
                merged.genre.clone().unwrap_or_default(),
                search_norm,
            ],
        )
        .map_err(|e| format!("FTS insert error: {e}"))?;

        Ok(merged)
    }

    /// Insert a batch of online streams atomically in a single SQLite transaction.
    pub fn batch_insert_streams(&self, items: &[MediaItem]) -> Result<usize, String> {
        if items.is_empty() {
            return Ok(0);
        }
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let mut added = 0usize;
        for item in items {
            let search_norm = build_search_norm(
                &item.title,
                item.artist.as_deref(),
                item.album.as_deref(),
                item.series_name.as_deref(),
                item.genre.as_deref(),
            );
            tx.execute(
                r#"
                INSERT INTO media_items (
                    id, file_path, stream_url, media_type, title, artist, album, album_artist,
                    genre, year, track_number, disc_number, series_name, season_number, episode_number,
                    duration_ms, file_size, bitrate, sample_rate, channels, video_width, video_height,
                    video_codec, video_pix_fmt, audio_codec, container, audio_tracks_json, subtitle_tracks_json,
                    artwork_path, dominant_color, accent_color, lyrics_path,
                    resume_position_ms, completed, play_count, is_favorite, last_played_at, added_at,
                    file_mtime, needs_transcode
                ) VALUES (
                    ?1, NULL, ?2, 'stream', ?3, ?4, ?5, NULL,
                    ?6, NULL, NULL, NULL, NULL, NULL, NULL,
                    0, 0, NULL, NULL, NULL, NULL, NULL,
                    NULL, NULL, NULL, ?7, '[]', '[]',
                    NULL, ?8, ?9, NULL,
                    0, 0, 0, 0, NULL, ?10,
                    NULL, 0
                )
                "#,
                params![
                    item.id,
                    item.stream_url,
                    item.title,
                    item.artist,
                    item.album,
                    item.genre,
                    item.container,
                    item.dominant_color,
                    item.accent_color,
                    item.added_at,
                ],
            )
            .map_err(|e| format!("Batch stream insert error: {e}"))?;
            tx.execute(
                "INSERT INTO media_fts (media_id, title, artist, album, series_name, genre, search_norm) VALUES (?1, ?2, ?3, ?4, '', ?5, ?6)",
                params![
                    item.id,
                    item.title,
                    item.artist.clone().unwrap_or_default(),
                    item.album.clone().unwrap_or_default(),
                    item.genre.clone().unwrap_or_default(),
                    search_norm,
                ],
            )
            .map_err(|e| format!("Batch stream FTS error: {e}"))?;
            added += 1;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(added)
    }

    pub fn get_media_id_by_path(&self, file_path: &str) -> Result<Option<String>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let norm = normalize_path(file_path);
        #[cfg(target_os = "windows")]
        let sql = "SELECT id FROM media_items WHERE LOWER(file_path) = LOWER(?1)";
        #[cfg(not(target_os = "windows"))]
        let sql = "SELECT id FROM media_items WHERE file_path = ?1";
        conn.query_row(sql, params![norm], |r| r.get(0))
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
            map.insert(canonical_path_key(&row.0), row.1);
        }
        Ok(map)
    }

    pub fn get_scan_state_map(&self) -> Result<HashMap<String, ScanFileState>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT file_path, COALESCE(file_mtime, 0), video_codec FROM media_items WHERE file_path IS NOT NULL")
            .map_err(|e| e.to_string())?;
        let mut map = HashMap::new();
        let rows = stmt
            .query_map([], |r| {
                let fp: String = r.get(0)?;
                let mtime: i64 = r.get(1)?;
                let vc: Option<String> = r.get(2)?;
                let missing = vc.as_deref().map(|s| s.trim().is_empty()).unwrap_or(true);
                Ok((fp, ScanFileState { mtime, video_codec_missing: missing }))
            })
            .map_err(|e| e.to_string())?;
        for (fp, st) in rows.flatten() {
            map.insert(canonical_path_key(&fp), st);
        }
        Ok(map)
    }

    pub fn list_referenced_artwork_keys(&self) -> Result<HashSet<String>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT artwork_path FROM media_items WHERE artwork_path IS NOT NULL")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        let mut set = HashSet::new();
        for p in rows.flatten() {
            set.insert(canonical_path_key(&p));
        }
        Ok(set)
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
        let norm = normalize_path(file_path);
        #[cfg(target_os = "windows")]
        let sql = "SELECT id, artwork_path FROM media_items WHERE LOWER(file_path) = LOWER(?1)";
        #[cfg(not(target_os = "windows"))]
        let sql = "SELECT id, artwork_path FROM media_items WHERE file_path = ?1";
        let found: Option<(String, Option<String>)> = conn
            .query_row(sql, params![norm], |r| Ok((r.get(0)?, r.get(1)?)))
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
        let norm_folder = normalize_path(folder_path);
        let mut stmt = conn
            .prepare("SELECT id, file_path, artwork_path FROM media_items WHERE file_path IS NOT NULL")
            .map_err(|e| e.to_string())?;
        let candidates: Vec<(String, String, Option<String>)> = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .filter(|(_, fp, _)| is_path_in_folder(fp, &norm_folder))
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

    pub fn search_media(&self, query: &str, limit: usize) -> Result<Vec<MediaItem>, String> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let normalized_q = normalize_vietnamese_search(trimmed);

        // Build safe FTS5 prefix query on Vietnamese-folded tokens
        let fts_tokens: Vec<String> = normalized_q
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
            ) {
                if let Ok(rows) = stmt.query_map(params![fts_query, limit as i64], Self::row_to_media_item) {
                    for r in rows.flatten() {
                        results.push(r);
                    }
                }
            }
        }

        // Accent- & case-insensitive substring fallback over `media_fts.search_norm`
        // (handles mid-word substrings and punctuation where prefix FTS returns nothing)
        if results.is_empty() && !normalized_q.is_empty() {
            let pattern = format!("%{}%", escape_sql_like(&normalized_q));
            let mut stmt = conn
                .prepare(
                    "SELECT m.* FROM media_fts f JOIN media_items m ON m.id = f.media_id WHERE f.search_norm LIKE ?1 ESCAPE '\\' ORDER BY m.play_count DESC, m.title COLLATE NOCASE ASC LIMIT ?2",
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
        let norm_path = normalize_path(path);
        #[cfg(target_os = "windows")]
        let sql = "SELECT id, path, kind, watch_enabled, last_scanned_at FROM library_folders WHERE LOWER(path) = LOWER(?1)";
        #[cfg(not(target_os = "windows"))]
        let sql = "SELECT id, path, kind, watch_enabled, last_scanned_at FROM library_folders WHERE path = ?1";
        let existing: Option<LibraryFolder> = conn
            .query_row(sql, params![norm_path], |r| {
                Ok(LibraryFolder {
                    id: r.get(0)?,
                    path: r.get(1)?,
                    kind: r.get(2)?,
                    watch_enabled: r.get::<_, i32>(3)? != 0,
                    last_scanned_at: r.get(4)?,
                })
            })
            .optional()
            .map_err(|e| e.to_string())?;

        if let Some(folder) = existing {
            return Ok(folder);
        }

        let folder = LibraryFolder {
            id: Uuid::new_v4().to_string(),
            path: norm_path,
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
            let norm_folder = normalize_path(fp);
            let matching_ids: Vec<(String, Option<String>)> = {
                let mut stmt = conn
                    .prepare("SELECT id, file_path, artwork_path FROM media_items WHERE file_path IS NOT NULL")
                    .map_err(|e| e.to_string())?;
                let items: Vec<(String, Option<String>)> = stmt
                    .query_map([], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, Option<String>>(2)?,
                        ))
                    })
                    .map_err(|e| e.to_string())?
                    .flatten()
                    .filter(|(_, mpath, _)| is_path_in_folder(mpath, &norm_folder))
                    .map(|(mid, _, art)| (mid, art))
                    .collect();
                items
            };
            for (mid, art) in matching_ids {
                conn.execute("DELETE FROM media_fts WHERE media_id = ?1", params![mid])
                    .ok();
                conn.execute("DELETE FROM media_items WHERE id = ?1", params![mid])
                    .ok();
                removed_items.push((mid, art));
            }
        }
        Ok((folder_path, removed_items))
    }

    pub fn touch_folder_scanned(&self, folder_path: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = Utc::now().timestamp_millis();
        let norm = normalize_path(folder_path);
        #[cfg(target_os = "windows")]
        let sql = "UPDATE library_folders SET last_scanned_at = ?1 WHERE LOWER(path) = LOWER(?2)";
        #[cfg(not(target_os = "windows"))]
        let sql = "UPDATE library_folders SET last_scanned_at = ?1 WHERE path = ?2";
        conn.execute(sql, params![now, norm])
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

    pub fn record_play(&self, media_id: &str, duration_listened_ms: i64) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "UPDATE media_items SET play_count = play_count + 1, last_played_at = ?2 WHERE id = ?1",
            params![media_id, now],
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO play_history (media_id, played_at, duration_listened_ms) VALUES (?1, ?2, ?3)",
            params![media_id, now, duration_listened_ms],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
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

    pub fn create_playlist_from_items(
        &self,
        name: &str,
        description: Option<&str>,
        media_ids: &[String],
    ) -> Result<Playlist, String> {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let now = Utc::now().timestamp_millis();
        let id = Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO playlists (id, name, description, is_smart, created_at, updated_at) VALUES (?1, ?2, ?3, 0, ?4, ?5)",
            params![id, name, description, now, now],
        )
        .map_err(|e| e.to_string())?;

        let mut inserted_ids = Vec::with_capacity(media_ids.len());
        let mut seen = std::collections::HashSet::new();
        for (pos, mid) in media_ids.iter().enumerate() {
            if !seen.insert(mid.clone()) {
                continue;
            }
            if tx
                .execute(
                    "INSERT OR IGNORE INTO playlist_items (playlist_id, media_id, position, added_at) VALUES (?1, ?2, ?3, ?4)",
                    params![id, mid, pos as i32, now],
                )
                .is_ok()
            {
                inserted_ids.push(mid.clone());
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(Playlist {
            id,
            name: name.to_string(),
            description: description.map(|s| s.to_string()),
            cover_path: None,
            is_smart: false,
            smart_rule: None,
            item_ids: inserted_ids,
            created_at: now,
            updated_at: now,
        })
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
        description: Option<&str>,
        smart_rule: &serde_json::Value,
    ) -> Result<Playlist, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = Utc::now().timestamp_millis();
        let rule_json = serde_json::to_string(smart_rule).map_err(|e| e.to_string())?;
        let affected = conn
            .execute(
                "UPDATE playlists SET name = ?2, description = ?3, smart_rules_json = ?4, updated_at = ?5 WHERE id = ?1 AND is_smart = 1",
                params![id, name, description, rule_json, now],
            )
            .map_err(|e| e.to_string())?;
        if affected == 0 {
            return Err("Smart playlist not found".into());
        }
        let created_at: i64 = conn
            .query_row(
                "SELECT created_at FROM playlists WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .unwrap_or(now);
        Ok(Playlist {
            id: id.to_string(),
            name: name.to_string(),
            description: description.map(|s| s.to_string()),
            cover_path: None,
            is_smart: true,
            smart_rule: Some(smart_rule.clone()),
            item_ids: Vec::new(),
            created_at,
            updated_at: now,
        })
    }

    pub fn delete_playlist(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM playlists WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn add_item_to_playlist(&self, playlist_id: &str, media_id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let is_smart: Option<i32> = conn
            .query_row(
                "SELECT is_smart FROM playlists WHERE id = ?1",
                params![playlist_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        match is_smart {
            None => return Err("Playlist not found".into()),
            Some(v) if v != 0 => {
                return Err("Cannot manually add items to a Smart Playlist".into())
            }
            _ => {}
        }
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
            "SELECT COALESCE(NULLIF(TRIM(artist), ''), '') as a, SUM(play_count) as p, SUM(play_count * duration_ms) FROM media_items WHERE media_type = 'audio' AND play_count > 0 GROUP BY a ORDER BY p DESC LIMIT 8",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok(TopArtistStat {
                    name: r.get(0)?,
                    plays: r.get(1)?,
                    duration_ms: r.get(2)?,
                })
            }) {
                top_artists = rows.flatten().collect();
            }
        }

        let mut top_genres = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT COALESCE(NULLIF(TRIM(genre), ''), '') as g, COUNT(*) as c FROM media_items GROUP BY g ORDER BY c DESC LIMIT 8",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok(TopGenreStat {
                    name: r.get(0)?,
                    count: r.get(1)?,
                })
            }) {
                top_genres = rows.flatten().collect();
            }
        }

        let mut recent_activity = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT strftime('%Y-%m-%d', played_at / 1000, 'unixepoch', 'localtime') as d, COUNT(*), COALESCE(SUM(duration_listened_ms), 0) / 60000 FROM play_history GROUP BY d ORDER BY d DESC LIMIT 14",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok(DailyActivityStat {
                    day: r.get(0)?,
                    plays: r.get(1)?,
                    minutes: r.get(2)?,
                })
            }) {
                recent_activity = rows.flatten().collect();
                recent_activity.reverse();
            }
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
            video_codec: None,
            video_pix_fmt: None,
            audio_codec: Some("flac".into()),
            container: Some("flac".into()),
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
            file_mtime: Some(1000),
            needs_transcode: false,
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
    fn test_smart_playlist_and_batch_queue_playlist_roundtrip() {
        let db = Database::open_in_memory().unwrap();
        let m1 = db.upsert_media_item(&sample_audio("q1", "Track One", "Artist A")).unwrap();
        let m2 = db.upsert_media_item(&sample_audio("q2", "Track Two", "Artist B")).unwrap();

        let saved_queue = db
            .create_playlist_from_items("Saved Queue", None, &[m2.id.clone(), m1.id.clone(), m2.id.clone()])
            .unwrap();
        assert_eq!(saved_queue.item_ids, vec![m2.id.clone(), m1.id.clone()]);

        let rule = serde_json::json!({
            "mediaType": "audio",
            "favoritesOnly": true,
            "sortBy": "mostPlayed",
            "limit": 25
        });
        let smart = db
            .create_smart_playlist("Hi-Res Favs", Some("Dynamic"), &rule)
            .unwrap();
        assert!(smart.is_smart);
        assert_eq!(smart.smart_rule.as_ref(), Some(&rule));

        let updated_rule = serde_json::json!({
            "mediaType": "video",
            "unfinishedOnly": true,
            "sortBy": "recentlyPlayed",
            "limit": 15
        });
        let updated = db
            .update_smart_playlist(&smart.id, "Unfinished Cinema", None, &updated_rule)
            .unwrap();
        assert_eq!(updated.name, "Unfinished Cinema");
        assert_eq!(updated.smart_rule.as_ref(), Some(&updated_rule));

        let listed = db.list_playlists().unwrap();
        assert_eq!(listed.len(), 2);
        let found_smart = listed.iter().find(|p| p.id == smart.id).unwrap();
        assert!(found_smart.is_smart);
        assert_eq!(found_smart.smart_rule.as_ref(), Some(&updated_rule));

        // Adding manual tracks to a Smart Playlist must be rejected
        assert!(db.add_item_to_playlist(&smart.id, &m1.id).is_err());
    }

    #[test]
    fn test_vietnamese_accent_and_case_insensitive_search() {
        let db = Database::open_in_memory().unwrap();
        let m1 = db
            .upsert_media_item(&sample_audio("vn1", "Đường Đến Ngày Vinh Quang", "Bức Tường"))
            .unwrap();
        let m2 = db
            .upsert_media_item(&sample_audio("vn2", "Ánh Sáng Cực Quang", "Sơn Tùng"))
            .unwrap();

        assert_eq!(db.search_media("duong", 10).unwrap()[0].id, m1.id);
        assert_eq!(db.search_media("buc tuong", 10).unwrap()[0].id, m1.id);
        assert_eq!(db.search_media("cuc quang", 10).unwrap()[0].id, m2.id);
        assert_eq!(db.search_media("anh sang", 10).unwrap()[0].id, m2.id);
        assert_eq!(db.search_media("SON TUNG", 10).unwrap()[0].id, m2.id);
        // Substring fallback (mid-word)
        assert_eq!(db.search_media("uong", 10).unwrap().len(), 1);
    }

    #[test]
    fn test_windows_case_insensitive_path_dedup() {
        let db = Database::open_in_memory().unwrap();
        let f1 = db.add_folder(r"D:\Music\", "music").unwrap();
        let f2 = db.add_folder(r"d:/music", "music").unwrap();
        assert_eq!(f1.id, f2.id);

        let mut a1 = sample_audio("ci1", "Case Track", "Artist");
        a1.file_path = Some(r"D:\Music\Track.flac".into());
        let saved1 = db.upsert_media_item(&a1).unwrap();

        let mut a2 = sample_audio("ci2", "Case Track Updated", "Artist");
        a2.file_path = Some(r"d:/music/track.flac".into());
        let saved2 = db.upsert_media_item(&a2).unwrap();
        assert_eq!(saved1.id, saved2.id);
        assert_eq!(db.get_all_media(None).unwrap().len(), 1);
    }
}
