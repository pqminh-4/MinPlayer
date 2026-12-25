use crate::models::{AudioTrackInfo, ChapterInfo, StoryboardInfo, SubtitleTrackInfo};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[cfg(target_os = "windows")]
const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x00004000;

#[cfg(target_os = "windows")]
const BACKGROUND_FFMPEG_FLAGS: u32 = CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS;

#[derive(Debug, Clone)]
pub struct FfmpegToolkit {
    pub ffmpeg_bin: String,
    pub ffprobe_bin: String,
    pub available: bool,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ProbeResult {
    pub duration_ms: i64,
    pub bitrate: Option<i64>,
    pub sample_rate: Option<i32>,
    pub channels: Option<i32>,
    pub video_width: Option<i32>,
    pub video_height: Option<i32>,
    pub video_fps: Option<f32>,
    pub video_codec: Option<String>,
    pub video_pix_fmt: Option<String>,
    pub color_transfer: Option<String>,
    pub audio_codec: Option<String>,
    pub container: Option<String>,
    pub audio_tracks: Vec<AudioTrackInfo>,
    pub subtitle_tracks: Vec<SubtitleTrackInfo>,
    pub chapters: Vec<ChapterInfo>,
    pub title_tag: Option<String>,
    pub artist_tag: Option<String>,
    pub album_tag: Option<String>,
    pub genre_tag: Option<String>,
    pub year_tag: Option<i32>,
}

#[derive(Deserialize)]
struct FfprobeJson {
    streams: Option<Vec<FfprobeStream>>,
    format: Option<FfprobeFormat>,
    chapters: Option<Vec<FfprobeChapter>>,
}

#[derive(Deserialize)]
struct FfprobeChapter {
    start_time: Option<String>,
    end_time: Option<String>,
    tags: Option<std::collections::HashMap<String, String>>,
}

#[derive(Deserialize)]
struct FfprobeDisposition {
    comment: Option<i32>,
}

#[derive(Deserialize)]
struct FfprobeStream {
    index: usize,
    codec_type: Option<String>,
    codec_name: Option<String>,
    pix_fmt: Option<String>,
    color_transfer: Option<String>,
    width: Option<i32>,
    height: Option<i32>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    sample_rate: Option<String>,
    channels: Option<i32>,
    disposition: Option<FfprobeDisposition>,
    tags: Option<std::collections::HashMap<String, String>>,
}

#[derive(Deserialize)]
struct FfprobeFormat {
    duration: Option<String>,
    bit_rate: Option<String>,
    format_name: Option<String>,
    tags: Option<std::collections::HashMap<String, String>>,
}

fn parse_ffprobe_rate(raw: &str) -> Option<f32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "0/0" {
        return None;
    }
    let val = if let Some((num, den)) = trimmed.split_once('/') {
        let n: f32 = num.trim().parse().ok()?;
        let d: f32 = den.trim().parse().ok()?;
        if d <= 0.0 {
            return None;
        }
        n / d
    } else {
        trimmed.parse::<f32>().ok()?
    };
    if val.is_finite() && (1.0..=240.0).contains(&val) {
        Some(val)
    } else {
        None
    }
}

impl FfmpegToolkit {
    fn derive_ffprobe_bin(ffmpeg_bin: &str) -> String {
        let p = Path::new(ffmpeg_bin);
        if let Some(fname) = p.file_name().and_then(|n| n.to_str()) {
            let low = fname.to_lowercase();
            if low == "ffmpeg.exe" {
                return p.with_file_name("ffprobe.exe").to_string_lossy().to_string();
            }
            if low == "ffmpeg" {
                return p.with_file_name("ffprobe").to_string_lossy().to_string();
            }
        }
        "ffprobe".to_string()
    }

    fn find_ffmpeg_candidate(custom_ffmpeg: Option<&str>) -> String {
        if let Some(custom) = custom_ffmpeg.map(|s| s.trim()).filter(|s| !s.is_empty()) {
            return custom.to_string();
        }
        // Try PATH first
        let mut probe = Command::new("ffmpeg");
        probe.arg("-version");
        #[cfg(target_os = "windows")]
        probe.creation_flags(CREATE_NO_WINDOW);
        if probe.output().map(|o| o.status.success()).unwrap_or(false) {
            return "ffmpeg".to_string();
        }

        // Fallback search common Windows locations (WinGet, C:\ffmpeg, exe dir)
        #[cfg(target_os = "windows")]
        {
            if let Ok(exe) = std::env::current_exe()
                && let Some(dir) = exe.parent() {
                    let beside = dir.join("ffmpeg.exe");
                    if beside.exists() {
                        return beside.to_string_lossy().to_string();
                    }
                }
            for fixed in [
                r"C:\ffmpeg\bin\ffmpeg.exe",
                r"C:\Program Files\ffmpeg\bin\ffmpeg.exe",
            ] {
                if Path::new(fixed).exists() {
                    return fixed.to_string();
                }
            }
            if let Some(local_app) = dirs::data_local_dir() {
                let winget = local_app.join("Microsoft").join("WinGet").join("Packages");
                if winget.exists() {
                    for entry in walkdir::WalkDir::new(&winget).max_depth(4).into_iter().flatten() {
                        if entry.file_type().is_file()
                            && entry
                                .file_name()
                                .to_str()
                                .map(|n| n.eq_ignore_ascii_case("ffmpeg.exe"))
                                .unwrap_or(false)
                        {
                            return entry.path().to_string_lossy().to_string();
                        }
                    }
                }
            }
        }

        "ffmpeg".to_string()
    }

    pub fn detect(custom_ffmpeg: Option<&str>) -> Self {
        let ffmpeg_bin = Self::find_ffmpeg_candidate(custom_ffmpeg);
        let ffprobe_bin = Self::derive_ffprobe_bin(&ffmpeg_bin);

        let mut cmd = Command::new(&ffmpeg_bin);
        cmd.arg("-version");
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        match cmd.output() {
            Ok(out) if out.status.success() => {
                let text = String::from_utf8_lossy(&out.stdout);
                let version = text.lines().next().map(|l| l.trim().to_string());
                Self {
                    ffmpeg_bin,
                    ffprobe_bin,
                    available: true,
                    version,
                }
            }
            _ => Self {
                ffmpeg_bin,
                ffprobe_bin,
                available: false,
                version: None,
            },
        }
    }

    pub fn probe_media(&self, path: &Path) -> Option<ProbeResult> {
        if !self.available {
            return None;
        }
        let mut cmd = Command::new(&self.ffprobe_bin);
        cmd.args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
            "-show_chapters",
        ])
        .arg(path);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let output = cmd.output().ok()?;
        if !output.status.success() {
            return None;
        }
        let parsed: FfprobeJson = serde_json::from_slice(&output.stdout).ok()?;
        let mut res = ProbeResult::default();

        if let Some(fmt) = parsed.format {
            if let Some(dur) = fmt.duration.and_then(|d| d.parse::<f64>().ok()) {
                res.duration_ms = (dur * 1000.0) as i64;
            }
            if let Some(br) = fmt.bit_rate.and_then(|b| b.parse::<i64>().ok()) {
                res.bitrate = Some(br / 1000);
            }
            res.container = fmt.format_name;
            if let Some(tags) = fmt.tags {
                let get_tag = |keys: &[&str]| -> Option<String> {
                    for k in keys {
                        if let Some(v) = tags
                            .iter()
                            .find(|(tk, _)| tk.eq_ignore_ascii_case(k))
                            .map(|(_, tv)| tv.trim().to_string())
                            && !v.is_empty() {
                                return Some(v);
                            }
                    }
                    None
                };
                res.title_tag = get_tag(&["title"]);
                res.artist_tag = get_tag(&["artist", "album_artist"]);
                res.album_tag = get_tag(&["album"]);
                res.genre_tag = get_tag(&["genre"]);
                res.year_tag = get_tag(&["date", "year"])
                    .and_then(|y| y.get(0..4).and_then(|s| s.parse::<i32>().ok()));
            }
        }

        if let Some(streams) = parsed.streams {
            let mut audio_idx = 0usize;
            let mut sub_idx = 0usize;
            for s in streams {
                let codec_type = s.codec_type.as_deref().unwrap_or("");
                let codec_name = s.codec_name.clone().unwrap_or_else(|| "unknown".into());
                let lang = s.tags.as_ref().and_then(|t| {
                    t.iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case("language"))
                        .map(|(_, v)| v.trim().to_string())
                        .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("und"))
                });
                let raw_title = s.tags.as_ref().and_then(|t| {
                    t.iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case("title"))
                        .map(|(_, v)| v.trim().to_string())
                        .filter(|v| !v.is_empty())
                });
                let handler_name = s.tags.as_ref().and_then(|t| {
                    t.iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case("handler_name"))
                        .map(|(_, v)| v.trim().to_string())
                        .filter(|v| {
                            !v.is_empty()
                                && !v.eq_ignore_ascii_case("soundhandler")
                                && !v.eq_ignore_ascii_case("videohandler")
                                && !v.to_lowercase().contains("isomedia")
                                && !v.to_lowercase().contains("core media")
                        })
                });
                let is_comment = s
                    .disposition
                    .as_ref()
                    .and_then(|d| d.comment)
                    .unwrap_or(0)
                    != 0;
                let title = raw_title.or(handler_name).or_else(|| {
                    if is_comment {
                        Some("Commentary".to_string())
                    } else {
                        None
                    }
                });

                match codec_type {
                    "video" => {
                        if res.video_codec.is_none()
                            && !matches!(codec_name.as_str(), "mjpeg" | "png" | "bmp")
                        {
                            res.video_codec = Some(codec_name);
                            res.video_pix_fmt = s.pix_fmt;
                            res.color_transfer = s.color_transfer;
                            res.video_width = s.width;
                            res.video_height = s.height;
                            res.video_fps = s
                                .avg_frame_rate
                                .as_deref()
                                .and_then(parse_ffprobe_rate)
                                .or_else(|| s.r_frame_rate.as_deref().and_then(parse_ffprobe_rate));
                        }
                    }
                    "audio" => {
                        if res.audio_codec.is_none() {
                            res.audio_codec = Some(codec_name.clone());
                            res.sample_rate =
                                s.sample_rate.as_deref().and_then(|sr| sr.parse::<i32>().ok());
                            res.channels = s.channels;
                        }
                        res.audio_tracks.push(AudioTrackInfo {
                            index: audio_idx,
                            stream_index: s.index,
                            codec: codec_name,
                            language: lang,
                            title,
                            channels: s.channels,
                        });
                        audio_idx += 1;
                    }
                    "subtitle" => {
                        let is_text = matches!(
                            codec_name.as_str(),
                            "subrip" | "srt" | "ass" | "ssa" | "webvtt" | "mov_text" | "text"
                        );
                        let is_bitmap = matches!(
                            codec_name.as_str(),
                            "hdmv_pgs_subtitle" | "pgssub" | "dvd_subtitle" | "dvb_subtitle" | "xsub"
                        );
                        if is_text || is_bitmap {
                            res.subtitle_tracks.push(SubtitleTrackInfo {
                                index: sub_idx,
                                stream_index: s.index,
                                codec: codec_name,
                                language: lang,
                                title,
                                external_path: None,
                                is_bitmap,
                            });
                            sub_idx += 1;
                        }
                    }
                    _ => {}
                }
            }
        }

        if let Some(chapters) = parsed.chapters {
            for (idx, ch) in chapters.into_iter().enumerate() {
                let start_ms = ch
                    .start_time
                    .as_deref()
                    .and_then(|v| v.parse::<f64>().ok())
                    .map(|s| (s * 1000.0).round() as i64)
                    .unwrap_or(0)
                    .max(0);
                let end_ms = ch
                    .end_time
                    .as_deref()
                    .and_then(|v| v.parse::<f64>().ok())
                    .map(|s| (s * 1000.0).round() as i64)
                    .unwrap_or(start_ms)
                    .max(start_ms);
                let ch_title = ch
                    .tags
                    .as_ref()
                    .and_then(|t| {
                        t.iter()
                            .find(|(k, _)| k.eq_ignore_ascii_case("title"))
                            .map(|(_, v)| v.trim().to_string())
                            .filter(|v| !v.is_empty())
                    })
                    .unwrap_or_else(|| format!("Chapter {}", idx + 1));
                res.chapters.push(ChapterInfo {
                    index: idx,
                    start_ms,
                    end_ms,
                    title: ch_title,
                });
            }
        }
        Some(res)
    }

    pub fn extract_video_poster(&self, video_path: &Path, output_jpg: &Path, duration_ms: i64) -> bool {
        if !self.available {
            return false;
        }
        if let Some(parent) = output_jpg.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let seek_sec = if duration_ms > 20_000 {
            ((duration_ms as f64 / 1000.0) * 0.16).min(180.0)
        } else if duration_ms > 3_000 {
            (duration_ms as f64 / 1000.0) * 0.3
        } else {
            0.5
        };

        let mut cmd = Command::new(&self.ffmpeg_bin);
        cmd.args([
            "-y",
            "-ss",
            &format!("{:.2}", seek_sec),
            "-i",
        ])
        .arg(video_path)
        .args([
            "-frames:v",
            "1",
            "-vf",
            "scale=640:-2",
            "-q:v",
            "3",
        ])
        .arg(output_jpg);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        cmd.output().map(|o| o.status.success() && output_jpg.exists()).unwrap_or(false)
    }

    pub fn extract_embedded_subtitle(
        &self,
        media_path: &Path,
        stream_index: usize,
        output_vtt: &Path,
        cancel: Option<&AtomicBool>,
    ) -> Result<String, String> {
        if !self.available {
            return Err("FFmpeg is not available".into());
        }
        if let Some(parent) = output_vtt.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if !output_vtt.exists() {
            // Write to unique temp file first, then atomically rename to prevent concurrent write corruption
            let unique = uuid::Uuid::new_v4().to_string();
            let tmp_vtt = output_vtt.with_extension(format!("vtt.tmp.{unique}"));

            let mut cmd = Command::new(&self.ffmpeg_bin);
            cmd.args(["-y", "-vn", "-an", "-dn", "-i"])
                .arg(media_path)
                .args([
                    "-map",
                    &format!("0:{}", stream_index),
                    "-f",
                    "webvtt",
                ])
                .arg(&tmp_vtt)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped());
            #[cfg(target_os = "windows")]
            cmd.creation_flags(BACKGROUND_FFMPEG_FLAGS);

            let mut child = cmd.spawn().map_err(|e| e.to_string())?;
            let status = loop {
                if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = std::fs::remove_file(&tmp_vtt);
                    return Err("Cancelled".into());
                }
                match child.try_wait().map_err(|e| e.to_string())? {
                    Some(st) => break st,
                    None => std::thread::sleep(Duration::from_millis(35)),
                }
            };
            if !status.success() {
                let mut err_buf = String::new();
                if let Some(mut se) = child.stderr.take() {
                    use std::io::Read;
                    let _ = se.read_to_string(&mut err_buf);
                }
                let _ = std::fs::remove_file(&tmp_vtt);
                return Err(format!("Subtitle extract failed: {err_buf}"));
            }
            if std::fs::rename(&tmp_vtt, output_vtt).is_err() {
                // Another concurrent request may have placed output_vtt first; clean up our temp file
                let _ = std::fs::remove_file(&tmp_vtt);
            }
        }
        std::fs::read_to_string(output_vtt).map_err(|e| e.to_string())
    }

    pub fn generate_storyboard(
        &self,
        media_path: &Path,
        media_id: &str,
        cache_dir: &Path,
        duration_ms: i64,
        max_frames: u32,
        cancel: Option<&AtomicBool>,
    ) -> Result<StoryboardInfo, String> {
        if !self.available {
            return Err("FFmpeg is not available".into());
        }
        let sprite_dir = cache_dir.join("storyboards");
        std::fs::create_dir_all(&sprite_dir).map_err(|e| e.to_string())?;

        let dur_sec = (duration_ms as f64 / 1000.0).max(1.0);
        let requested = max_frames.clamp(1, 24);
        let total_frames = requested.min((dur_sec.ceil() as u32).max(1));
        let columns = if total_frames <= 6 {
            total_frames.max(1)
        } else {
            4
        };
        let actual_rows = total_frames.div_ceil(columns).max(1);
        let interval_sec = (dur_sec / total_frames as f64).max(1.0);
        let frame_width = 200u32;
        let frame_height = 112u32;
        let sprite_path = Self::storyboard_file_path_for(cache_dir, media_id, total_frames);

        if !sprite_path.exists() {
            let mut sheet = image::RgbImage::new(columns * frame_width, actual_rows * frame_height);
            let unique = uuid::Uuid::new_v4().to_string();
            let tmp_frame_dir = sprite_dir.join(format!("tmp_{media_id}_{unique}"));
            let _ = std::fs::create_dir_all(&tmp_frame_dir);
            let mut extracted_any = false;

            for idx in 0..total_frames {
                if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                    let _ = std::fs::remove_dir_all(&tmp_frame_dir);
                    return Err("Cancelled".into());
                }
                let ts = (idx as f64 * interval_sec + interval_sec * 0.25).min((dur_sec - 0.5).max(0.0));
                let frame_file = tmp_frame_dir.join(format!("f_{idx}.jpg"));
                let mut cmd = Command::new(&self.ffmpeg_bin);
                cmd.args([
                    "-y",
                    "-threads",
                    "1",
                    "-ss",
                    &format!("{:.2}", ts),
                    "-i",
                ])
                .arg(media_path)
                .args([
                    "-frames:v",
                    "1",
                    "-vf",
                    &format!(
                        "scale={frame_width}:{frame_height}:force_original_aspect_ratio=decrease,pad={frame_width}:{frame_height}:(ow-iw)/2:(oh-ih)/2:black"
                    ),
                    "-q:v",
                    "6",
                ])
                .arg(&frame_file)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
                #[cfg(target_os = "windows")]
                cmd.creation_flags(BACKGROUND_FFMPEG_FLAGS);

                let ok = match cmd.spawn() {
                    Ok(mut child) => loop {
                        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                            let _ = child.kill();
                            let _ = child.wait();
                            let _ = std::fs::remove_dir_all(&tmp_frame_dir);
                            return Err("Cancelled".into());
                        }
                        match child.try_wait() {
                            Ok(Some(st)) => break st.success(),
                            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                            Err(_) => break false,
                        }
                    },
                    Err(_) => false,
                };

                if ok && let Ok(img) = image::open(&frame_file) {
                    let rgb = img.to_rgb8();
                    let col = idx % columns;
                    let row = idx / columns;
                    let ox = col * frame_width;
                    let oy = row * frame_height;
                    let copy_w = rgb.width().min(frame_width);
                    let copy_h = rgb.height().min(frame_height);
                    for y in 0..copy_h {
                        for x in 0..copy_w {
                            sheet.put_pixel(ox + x, oy + y, *rgb.get_pixel(x, y));
                        }
                    }
                    extracted_any = true;
                }
            }

            let _ = std::fs::remove_dir_all(&tmp_frame_dir);
            if !extracted_any {
                return Err("Storyboard frame extraction produced no frames".into());
            }
            // Atomic save via temp file + rename so concurrent readers never observe partial JPEGs
            let tmp_sprite = sprite_dir.join(format!("{media_id}.{unique}.tmp.jpg"));
            sheet
                .save_with_format(&tmp_sprite, image::ImageFormat::Jpeg)
                .map_err(|e| format!("Failed to save storyboard sprite: {e}"))?;
            if let Err(e) = std::fs::rename(&tmp_sprite, &sprite_path) {
                let _ = std::fs::remove_file(&tmp_sprite);
                if !sprite_path.exists() {
                    return Err(format!("Failed to finalize storyboard sprite: {e}"));
                }
            }
        }

        Ok(StoryboardInfo {
            sprite_path: sprite_path.to_string_lossy().to_string(),
            interval_sec,
            columns,
            rows: actual_rows,
            frame_width,
            frame_height,
            total_frames,
        })
    }

    pub fn storyboard_file_path_for(cache_dir: &Path, media_id: &str, frames: u32) -> PathBuf {
        cache_dir
            .join("storyboards")
            .join(format!("{media_id}_{frames}f.jpg"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_derive_ffprobe_bin_case_insensitive() {
        assert_eq!(
            FfmpegToolkit::derive_ffprobe_bin(r"C:\FFMPEG\BIN\FFMPEG.EXE"),
            r"C:\FFMPEG\BIN\ffprobe.exe"
        );
        assert_eq!(FfmpegToolkit::derive_ffprobe_bin("ffmpeg"), "ffprobe");
    }

    #[test]
    fn test_ffmpeg_probe_poster_subtitle_and_keyframe_on_synthetic_video() {
        let tk = FfmpegToolkit::detect(None);
        if !tk.available {
            return;
        }
        let tmp = std::env::temp_dir().join(format!(
            "minplayer_ffmpeg_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&tmp).unwrap();

        let srt_path = tmp.join("sub.srt");
        std::fs::write(
            &srt_path,
            "1\n00:00:00,200 --> 00:00:01,800\nSynthetic MinPlayer Subtitle\n",
        )
        .unwrap();

        let meta_path = tmp.join("chapters.ffmeta");
        std::fs::write(
            &meta_path,
            ";FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=1500\ntitle=Intro\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=1500\nEND=3000\ntitle=Main Scene\n",
        )
        .unwrap();

        let mkv_path = tmp.join("sample.mkv");
        let mut gen_cmd = Command::new(&tk.ffmpeg_bin);
        gen_cmd
            .args([
                "-y",
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=0x10b981:s=320x180:d=3:r=24",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=3",
                "-i",
            ])
            .arg(&srt_path)
            .arg("-i")
            .arg(&meta_path)
            .args([
                "-map",
                "0:v:0",
                "-map",
                "1:a:0",
                "-map",
                "2:s:0",
                "-map_metadata",
                "3",
                "-c:v",
                "libx264",
                "-g",
                "24",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-c:s",
                "srt",
                "-metadata:s:s:0",
                "language=vie",
                "-metadata:s:s:0",
                "title=Vietnamese",
            ])
            .arg(&mkv_path);
        #[cfg(target_os = "windows")]
        gen_cmd.creation_flags(CREATE_NO_WINDOW);

        let status = gen_cmd.status().expect("spawn synthetic ffmpeg generator");
        assert!(status.success(), "synthetic MKV creation must succeed");

        let probed = tk.probe_media(&mkv_path).expect("ffprobe synthetic MKV");
        assert!(probed.duration_ms >= 2500);
        assert_eq!(probed.video_width, Some(320));
        assert_eq!(probed.video_height, Some(180));
        assert!(
            probed
                .video_fps
                .is_some_and(|fps| (fps - 24.0).abs() < 0.5),
            "expected ~24 fps, got {:?}",
            probed.video_fps
        );
        assert_eq!(probed.audio_tracks.len(), 1);
        assert_eq!(probed.subtitle_tracks.len(), 1);
        assert_eq!(probed.subtitle_tracks[0].language.as_deref(), Some("vie"));
        assert!(!probed.subtitle_tracks[0].is_bitmap);
        assert_eq!(probed.chapters.len(), 2);
        assert_eq!(probed.chapters[0].title, "Intro");
        assert_eq!(probed.chapters[1].title, "Main Scene");

        let poster_path = tmp.join("poster.jpg");
        assert!(tk.extract_video_poster(&mkv_path, &poster_path, probed.duration_ms));
        assert!(poster_path.is_file());

        let sb = tk
            .generate_storyboard(&mkv_path, "synth1", &tmp, probed.duration_ms, 6, None)
            .expect("generate storyboard on synthetic MKV");
        assert!(sb.total_frames >= 1);
        assert!(Path::new(&sb.sprite_path).is_file());

        let vtt_path = tmp.join("sub.vtt");
        let vtt = tk
            .extract_embedded_subtitle(
                &mkv_path,
                probed.subtitle_tracks[0].stream_index,
                &vtt_path,
                None,
            )
            .expect("extract embedded subtitle");
        assert!(vtt.contains("Synthetic MinPlayer Subtitle"));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
