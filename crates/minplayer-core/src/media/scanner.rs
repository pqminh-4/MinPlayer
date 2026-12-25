use crate::db::Database;
use crate::media::cleanup_cached_media_files;
use crate::media::ffmpeg::FfmpegToolkit;
use crate::models::{MediaItem, ScanProgressEvent, SubtitleTrackInfo};
use chrono::Utc;
use image::GenericImageView;
use lofty::file::{AudioFile, FileType};
use lofty::prelude::{Accessor, TaggedFileExt};
use lofty::probe::Probe;
use regex::Regex;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::UNIX_EPOCH;
use uuid::Uuid;
use walkdir::WalkDir;

const AUDIO_EXTS: &[&str] = &[
    "mp3", "flac", "wav", "ogg", "opus", "m4a", "aac", "wma", "alac", "aiff", "aif",
];
const VIDEO_EXTS: &[&str] = &[
    "mp4", "mkv", "webm", "avi", "mov", "m4v", "ts", "wmv", "flv", "mpg", "mpeg",
];
const SUB_EXTS: &[&str] = &["srt", "vtt", "ass", "ssa"];

pub fn classify_extension(ext: &str) -> Option<&'static str> {
    let low = ext.to_lowercase();
    if AUDIO_EXTS.contains(&low.as_str()) {
        Some("audio")
    } else if VIDEO_EXTS.contains(&low.as_str()) {
        Some("video")
    } else {
        None
    }
}

pub fn is_sidecar_extension(ext: &str) -> bool {
    let low = ext.to_lowercase();
    SUB_EXTS.contains(&low.as_str()) || low == "lrc"
}

pub fn parse_series_episode(filename_stem: &str) -> (Option<String>, Option<i32>, Option<i32>) {
    static RE_SE: OnceLock<Regex> = OnceLock::new();
    static RE_X: OnceLock<Regex> = OnceLock::new();
    static RE_EP: OnceLock<Regex> = OnceLock::new();

    let re_se = RE_SE.get_or_init(|| Regex::new(r"(?i)^(.*?)\bS(\d{1,2})\s*E(\d{1,3})\b").unwrap());
    let re_x = RE_X.get_or_init(|| Regex::new(r"(?i)^(.*?)\b(\d{1,2})x(\d{1,3})\b").unwrap());
    let re_ep = RE_EP
        .get_or_init(|| Regex::new(r"(?i)^(.*?)\b(?:Tập|Tap|Episode|Ep)\s*(\d{1,3})\b").unwrap());

    let cleaned = filename_stem.replace(['.', '_'], " ");

    // Match S01E02 or S1 E2
    if let Some(caps) = re_se.captures(&cleaned) {
        let series = caps
            .get(1)
            .map(|m| m.as_str().trim().trim_matches('-').trim().to_string())
            .filter(|s| !s.is_empty());
        let s = caps.get(2).and_then(|m| m.as_str().parse::<i32>().ok());
        let e = caps.get(3).and_then(|m| m.as_str().parse::<i32>().ok());
        return (series, s, e);
    }

    // Match 1x02
    if let Some(caps) = re_x.captures(&cleaned) {
        let series = caps
            .get(1)
            .map(|m| m.as_str().trim().trim_matches('-').trim().to_string())
            .filter(|s| !s.is_empty());
        let s = caps.get(2).and_then(|m| m.as_str().parse::<i32>().ok());
        let e = caps.get(3).and_then(|m| m.as_str().parse::<i32>().ok());
        return (series, s, e);
    }

    // Match Vietnamese "Tập 05" / "Tap 5" / "Ep 05" / "Episode 5"
    if let Some(caps) = re_ep.captures(&cleaned) {
        let series = caps
            .get(1)
            .map(|m| m.as_str().trim().trim_matches('-').trim().to_string())
            .filter(|s| !s.is_empty());
        let e = caps.get(2).and_then(|m| m.as_str().parse::<i32>().ok());
        return (series, Some(1), e);
    }

    (None, None, None)
}

pub fn extract_dominant_colors(image_path: &Path) -> (Option<String>, Option<String>) {
    let Ok(img) = image::open(image_path) else {
        return (None, None);
    };
    let thumb = img.thumbnail(24, 24);
    let mut best_primary = (45u8, 212u8, 191u8, 0.0f32);
    let mut best_accent = (56u8, 189u8, 248u8, 0.0f32);

    let mut sum_r = 0u64;
    let mut sum_g = 0u64;
    let mut sum_b = 0u64;
    let mut count = 0u64;

    for (_, _, px) in thumb.pixels() {
        let [r, g, b, a] = px.0;
        if a < 128 {
            continue;
        }
        let max_c = r.max(g).max(b) as f32;
        let min_c = r.min(g).min(b) as f32;
        let sat = if max_c > 0.0 { (max_c - min_c) / max_c } else { 0.0 };
        let luma = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0;

        sum_r += r as u64;
        sum_g += g as u64;
        sum_b += b as u64;
        count += 1;

        if luma > 0.2 && luma < 0.88 {
            let score = sat * 2.2 + (1.0 - (luma - 0.55).abs());
            if score > best_primary.3 {
                best_primary = (r, g, b, score);
            } else if score > best_accent.3 {
                let dr = (r as i32 - best_primary.0 as i32).abs();
                let dg = (g as i32 - best_primary.1 as i32).abs();
                let db = (b as i32 - best_primary.2 as i32).abs();
                if dr + dg + db > 90 {
                    best_accent = (r, g, b, score);
                }
            }
        }
    }

    if best_primary.3 > 0.1 {
        let p = format!("#{:02x}{:02x}{:02x}", best_primary.0, best_primary.1, best_primary.2);
        let a = if best_accent.3 > 0.1 {
            format!("#{:02x}{:02x}{:02x}", best_accent.0, best_accent.1, best_accent.2)
        } else {
            p.clone()
        };
        return (Some(p), Some(a));
    }

    if let (Some(r), Some(g), Some(b)) = (
        sum_r.checked_div(count),
        sum_g.checked_div(count),
        sum_b.checked_div(count),
    ) {
        let avg = format!("#{:02x}{:02x}{:02x}", r as u8, g as u8, b as u8);
        return (Some(avg.clone()), Some(avg));
    }
    (None, None)
}

fn find_folder_artwork(dir: &Path) -> Option<PathBuf> {
    let candidates = [
        "cover.jpg",
        "cover.png",
        "cover.webp",
        "folder.jpg",
        "folder.png",
        "front.jpg",
        "poster.jpg",
        "poster.png",
        "album.jpg",
    ];
    for name in candidates {
        let p = dir.join(name);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

fn find_sidecar_subtitles(video_path: &Path, start_index: usize) -> Vec<SubtitleTrackInfo> {
    let mut found = Vec::new();
    let Some(parent) = video_path.parent() else {
        return found;
    };
    let Some(stem) = video_path.file_stem().and_then(|s| s.to_str()) else {
        return found;
    };
    let stem_low = stem.to_lowercase();

    if let Ok(entries) = std::fs::read_dir(parent) {
        let mut idx = start_index;
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            if !SUB_EXTS.contains(&ext.as_str()) {
                continue;
            }
            let fname = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase();
            if fname == stem_low || fname.starts_with(&format!("{stem_low}.")) {
                let suffix = fname
                    .strip_prefix(&format!("{stem_low}."))
                    .map(|s| s.to_string());
                found.push(SubtitleTrackInfo {
                    index: idx,
                    stream_index: 999 + idx,
                    codec: ext,
                    language: suffix.clone(),
                    title: Some(
                        suffix
                            .map(|s| format!("External ({})", s.to_uppercase()))
                            .unwrap_or_else(|| "External Subtitle".to_string()),
                    ),
                    external_path: Some(p.to_string_lossy().to_string()),
                    is_bitmap: false,
                });
                idx += 1;
            }
        }
    }
    found
}

fn find_sidecar_lyrics(audio_path: &Path) -> Option<String> {
    let lrc_path = audio_path.with_extension("lrc");
    if lrc_path.exists() {
        return Some(lrc_path.to_string_lossy().to_string());
    }
    None
}

fn codec_from_lofty_file_type(ft: FileType) -> Option<String> {
    match ft {
        FileType::Flac => Some("flac".into()),
        FileType::Mpeg => Some("mp3".into()),
        FileType::Wav => Some("pcm_s16le".into()),
        FileType::Opus => Some("opus".into()),
        FileType::Vorbis => Some("vorbis".into()),
        FileType::Aac => Some("aac".into()),
        FileType::Aiff => Some("aiff".into()),
        // MP4/M4A may hold either AAC or ALAC -> fall back to ffprobe to identify codec accurately
        _ => None,
    }
}

fn detect_image_ext(data: &[u8]) -> &'static str {
    if data.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        "png"
    } else if data.len() >= 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        "webp"
    } else {
        "jpg"
    }
}

/// Computes the effective modification timestamp considering both the media file and any
/// matching sidecar `.lrc` / subtitle / folder artwork files so rescanning detects sidecar updates.
fn effective_media_mtime(path: &Path) -> i64 {
    let file_mtime = |p: &Path| -> i64 {
        std::fs::metadata(p)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    };
    let mut best = file_mtime(path);
    let lrc = path.with_extension("lrc");
    if lrc.is_file() {
        best = best.max(file_mtime(&lrc));
    }
    if let (Some(parent), Some(stem)) = (path.parent(), path.file_stem().and_then(|s| s.to_str())) {
        let stem_low = stem.to_lowercase();
        if let Ok(entries) = std::fs::read_dir(parent) {
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                if SUB_EXTS.contains(&ext.as_str()) {
                    let fname = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    if fname == stem_low || fname.starts_with(&format!("{stem_low}.")) {
                        best = best.max(file_mtime(&p));
                    }
                }
            }
        }
        if let Some(art) = find_folder_artwork(parent) {
            best = best.max(file_mtime(&art));
        }
    }
    best
}

pub fn index_single_file_with_id(
    path: &Path,
    ffmpeg: &FfmpegToolkit,
    cache_dir: &Path,
    existing_id: Option<&str>,
) -> Option<MediaItem> {
    let ext = path.extension()?.to_str()?.to_lowercase();
    let media_type = classify_extension(&ext)?;
    let meta = std::fs::metadata(path).ok()?;
    let file_size = meta.len() as i64;
    let file_mtime = Some(effective_media_mtime(path)).filter(|&t| t > 0);

    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled")
        .to_string();

    // Reuse existing DB id when available so re-indexing overwrites artwork in place instead of leaking UUID files
    let id = existing_id
        .map(|s| s.to_string())
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let art_dir = cache_dir.join("artwork");
    let _ = std::fs::create_dir_all(&art_dir);

    let mut title = stem.clone();
    let mut artist = None;
    let mut album = None;
    let mut album_artist = None;
    let mut genre = None;
    let mut year = None;
    let mut track_number = None;
    let mut disc_number = None;
    let mut duration_ms = 0i64;
    let mut bitrate = None;
    let mut sample_rate = None;
    let mut channels = None;
    let mut video_width = None;
    let mut video_height = None;
    let mut video_fps = None;
    let mut video_codec = None;
    let mut video_pix_fmt = None;
    let mut color_transfer = None;
    let mut audio_codec = None;
    let mut container = Some(ext.clone());
    let mut audio_tracks = Vec::new();
    let mut subtitle_tracks = Vec::new();
    let mut chapters = Vec::new();
    let mut artwork_path: Option<String> = None;
    let mut lyrics_path = None;

    if media_type == "audio" {
        lyrics_path = find_sidecar_lyrics(path);

        if let Ok(tagged) = Probe::open(path).and_then(|p| p.read()) {
            let props = tagged.properties();
            duration_ms = props.duration().as_millis() as i64;
            bitrate = props.audio_bitrate().map(|b| b as i64);
            sample_rate = props.sample_rate().map(|s| s as i32);
            channels = props.channels().map(|c| c as i32);
            audio_codec = codec_from_lofty_file_type(tagged.file_type());

            if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
                if let Some(t) = tag.title()
                    && !t.trim().is_empty() {
                        title = t.trim().to_string();
                    }
                artist = tag.artist().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
                album = tag.album().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
                genre = tag.genre().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
                year = tag.year().map(|y| y as i32);
                track_number = tag.track().map(|n| n as i32);
                disc_number = tag.disk().map(|n| n as i32);

                if let Some(pic) = tag.pictures().first() {
                    let art_ext = detect_image_ext(pic.data());
                    let art_file = art_dir.join(format!("{id}.{art_ext}"));
                    if std::fs::write(&art_file, pic.data()).is_ok() {
                        artwork_path = Some(art_file.to_string_lossy().to_string());
                    }
                }
            }
        }

        // Only spawn ffprobe when duration is missing or codec is ambiguous/exotic (e.g. WMA, M4A/ALAC)
        if (duration_ms == 0 || audio_codec.is_none())
            && let Some(probe) = ffmpeg.probe_media(path) {
                if duration_ms == 0 {
                    duration_ms = probe.duration_ms;
                }
                if bitrate.is_none() {
                    bitrate = probe.bitrate;
                }
                if sample_rate.is_none() {
                    sample_rate = probe.sample_rate;
                }
                if channels.is_none() {
                    channels = probe.channels;
                }
                if probe.audio_codec.is_some() {
                    audio_codec = probe.audio_codec;
                }
                if title == stem
                    && let Some(t) = probe.title_tag {
                        title = t;
                    }
                if artist.is_none() {
                    artist = probe.artist_tag;
                }
                if album.is_none() {
                    album = probe.album_tag;
                }
                if genre.is_none() {
                    genre = probe.genre_tag;
                }
                if year.is_none() {
                    year = probe.year_tag;
                }
            }

        if artwork_path.is_none()
            && let Some(folder_art) = path.parent().and_then(find_folder_artwork) {
                artwork_path = Some(folder_art.to_string_lossy().to_string());
            }
        album_artist = artist.clone();
    } else {
        // Video probing via FFprobe
        if let Some(probe) = ffmpeg.probe_media(path) {
            duration_ms = probe.duration_ms;
            bitrate = probe.bitrate;
            sample_rate = probe.sample_rate;
            channels = probe.channels;
            video_width = probe.video_width;
            video_height = probe.video_height;
            video_fps = probe.video_fps;
            video_codec = probe.video_codec;
            video_pix_fmt = probe.video_pix_fmt;
            color_transfer = probe.color_transfer;
            audio_codec = probe.audio_codec;
            if let Some(c) = probe.container {
                container = Some(c);
            }
            audio_tracks = probe.audio_tracks;
            subtitle_tracks = probe.subtitle_tracks;
            chapters = probe.chapters;
            if let Some(t) = probe.title_tag
                && !t.is_empty() && !t.eq_ignore_ascii_case("untitled") {
                    title = t;
                }
            genre = probe.genre_tag;
            year = probe.year_tag;
        }

        let ext_subs = find_sidecar_subtitles(path, subtitle_tracks.len());
        subtitle_tracks.extend(ext_subs);

        let same_name_poster = path.with_extension("jpg");
        if same_name_poster.exists() {
            artwork_path = Some(same_name_poster.to_string_lossy().to_string());
        } else if let Some(folder_art) = path.parent().and_then(find_folder_artwork) {
            artwork_path = Some(folder_art.to_string_lossy().to_string());
        } else {
            let poster_file = art_dir.join(format!("{id}_poster.jpg"));
            if ffmpeg.extract_video_poster(path, &poster_file, duration_ms) {
                artwork_path = Some(poster_file.to_string_lossy().to_string());
            }
        }
    }

    let (series_name, season_number, episode_number) = if media_type == "video" {
        parse_series_episode(&stem)
    } else {
        (None, None, None)
    };

    let (dominant_color, accent_color) = artwork_path
        .as_deref()
        .map(Path::new)
        .map(extract_dominant_colors)
        .unwrap_or((None, None));

    Some(MediaItem {
        id,
        file_path: Some(path.to_string_lossy().to_string()),
        stream_url: None,
        media_type: media_type.to_string(),
        title,
        artist,
        album,
        album_artist,
        genre,
        year,
        track_number,
        disc_number,
        series_name,
        season_number,
        episode_number,
        duration_ms,
        file_size,
        bitrate,
        sample_rate,
        channels,
        video_width,
        video_height,
        video_fps,
        video_codec,
        video_pix_fmt,
        color_transfer,
        audio_codec,
        container,
        audio_tracks,
        subtitle_tracks,
        chapters,
        artwork_path,
        backdrop_path: None,
        overview: None,
        rating: None,
        dominant_color,
        accent_color,
        lyrics_path,
        resume_position_ms: 0,
        completed: false,
        play_count: 0,
        is_favorite: false,
        last_played_at: None,
        added_at: Utc::now().timestamp_millis(),
        file_mtime,
    })
}

pub fn scan_folder_with_progress<F>(
    folder: &Path,
    kind: &str,
    db: &Database,
    ffmpeg: &FfmpegToolkit,
    cache_dir: &Path,
    mut on_progress: F,
) -> Result<usize, String>
where
    F: FnMut(ScanProgressEvent),
{
    let existing_mtimes = db.get_file_mtime_map().unwrap_or_default();
    let folder_str = folder.to_string_lossy().to_string();
    let mut scanned = 0usize;
    let mut updated = 0usize;

    for entry in WalkDir::new(folder).follow_links(false).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        let Some(mt) = classify_extension(ext) else {
            continue;
        };
        if kind == "music" && mt != "audio" {
            continue;
        }
        if kind == "video" && mt != "video" {
            continue;
        }

        scanned += 1;
        let path_str = path.to_string_lossy().to_string();
        let current_mtime = effective_media_mtime(path);

        if existing_mtimes.get(&path_str).copied() == Some(current_mtime) && current_mtime > 0 {
            continue;
        }

        let existing_id = db.get_media_id_by_path(&path_str).ok().flatten();
        if let Some(item) = index_single_file_with_id(path, ffmpeg, cache_dir, existing_id.as_deref())
            && db.upsert_media_item(&item).is_ok() {
                updated += 1;
            }

        if scanned.is_multiple_of(5) || updated <= 3 {
            on_progress(ScanProgressEvent {
                folder: folder_str.clone(),
                scanned_files: scanned,
                added_or_updated: updated,
                current_file: path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|s| s.to_string()),
                done: false,
            });
        }
    }

    // Prune ghost DB entries whose files were deleted or moved out of this folder
    if let Ok(pruned) = db.prune_missing_files_in_folder(&folder_str) {
        for (mid, art) in pruned {
            cleanup_cached_media_files(cache_dir, &mid, art.as_deref());
        }
    }

    let _ = db.touch_folder_scanned(&folder_str);
    on_progress(ScanProgressEvent {
        folder: folder_str,
        scanned_files: scanned,
        added_or_updated: updated,
        current_file: None,
        done: true,
    });
    Ok(updated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_series_episode_variants() {
        assert_eq!(
            parse_series_episode("Dune.Prophecy.S01E03.2160p.HDR"),
            (Some("Dune Prophecy".into()), Some(1), Some(3))
        );
        assert_eq!(
            parse_series_episode("Arcane 2x09 Final"),
            (Some("Arcane".into()), Some(2), Some(9))
        );
        assert_eq!(
            parse_series_episode("Dao Hai Tac - Tập 12 - Vietsub"),
            (Some("Dao Hai Tac".into()), Some(1), Some(12))
        );
        assert_eq!(
            parse_series_episode("Interstellar 2014 4K"),
            (None, None, None)
        );
    }

    #[test]
    fn test_classify_extension() {
        assert_eq!(classify_extension("FLAC"), Some("audio"));
        assert_eq!(classify_extension("mkv"), Some("video"));
        assert_eq!(classify_extension("txt"), None);
    }

    #[test]
    fn test_scan_folder_synthetic_wav_lrc_cover_and_prune() {
        let tmp = std::env::temp_dir().join(format!(
            "minplayer_scan_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let music_dir = tmp.join("music");
        let cache_dir = tmp.join("cache");
        std::fs::create_dir_all(&music_dir).unwrap();
        std::fs::create_dir_all(&cache_dir).unwrap();

        // Build a valid 1-second 44.1kHz 16-bit stereo PCM WAV (~176 KB)
        let sample_rate: u32 = 44_100;
        let channels: u16 = 2;
        let bits: u16 = 16;
        let data_bytes: u32 = sample_rate * channels as u32 * (bits as u32 / 8);
        let mut wav = Vec::with_capacity(44 + data_bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&channels.to_le_bytes());
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&(sample_rate * channels as u32 * (bits as u32 / 8)).to_le_bytes());
        wav.extend_from_slice(&(channels * (bits / 8)).to_le_bytes());
        wav.extend_from_slice(&bits.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        wav.resize(44 + data_bytes as usize, 0u8);

        let wav_path = music_dir.join("aurora_test.wav");
        std::fs::write(&wav_path, &wav).unwrap();

        // Sidecar UTF-16 LE BOM .lrc file
        let lrc_text = "[00:00.20] Synthetic Test Lyric\n";
        let mut lrc_bytes = vec![0xFFu8, 0xFEu8];
        for unit in lrc_text.encode_utf16() {
            lrc_bytes.extend_from_slice(&unit.to_le_bytes());
        }
        std::fs::write(music_dir.join("aurora_test.lrc"), &lrc_bytes).unwrap();

        // Folder artwork cover.png (16x16 vivid teal)
        let img = image::RgbImage::from_pixel(16, 16, image::Rgb([16, 185, 129]));
        img.save(music_dir.join("cover.png")).unwrap();

        let db = Database::open_in_memory().unwrap();
        let ffmpeg = FfmpegToolkit {
            ffmpeg_bin: "ffmpeg".into(),
            ffprobe_bin: "ffprobe".into(),
            available: false,
            version: None,
        };
        let added = scan_folder_with_progress(&music_dir, "mixed", &db, &ffmpeg, &cache_dir, |_| {})
            .expect("scan succeeds");
        assert_eq!(added, 1);

        let all = db.get_all_media(None).unwrap();
        assert_eq!(all.len(), 1);
        let item = &all[0];
        assert_eq!(item.media_type, "audio");
        assert!(item.duration_ms >= 900);
        assert!(item.lyrics_path.is_some());
        assert!(item.artwork_path.is_some());
        assert!(item.dominant_color.is_some());
        // Bitrate stored in kbps (44100 * 2 * 16 / 1000 ~= 1411 kbps)
        if let Some(br) = item.bitrate {
            assert!((1000..=2000).contains(&br), "expected kbps bitrate, got {br}");
        }

        // Delete file and rescan -> ghost entry pruned cleanly
        std::fs::remove_file(&wav_path).unwrap();
        let _ = scan_folder_with_progress(&music_dir, "mixed", &db, &ffmpeg, &cache_dir, |_| {})
            .expect("rescan succeeds");
        assert!(db.get_all_media(None).unwrap().is_empty());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
