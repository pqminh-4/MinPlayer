use crate::models::{AudioTrackInfo, StoryboardInfo, SubtitleTrackInfo};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;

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
    pub audio_codec: Option<String>,
    pub container: Option<String>,
    pub audio_tracks: Vec<AudioTrackInfo>,
    pub subtitle_tracks: Vec<SubtitleTrackInfo>,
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
                        if matches!(
                            codec_name.as_str(),
                            "subrip" | "srt" | "ass" | "ssa" | "webvtt" | "mov_text" | "text"
                        ) {
                            res.subtitle_tracks.push(SubtitleTrackInfo {
                                index: sub_idx,
                                stream_index: s.index,
                                codec: codec_name,
                                language: lang,
                                title,
                                external_path: None,
                            });
                            sub_idx += 1;
                        }
                    }
                    _ => {}
                }
            }
        }
        Some(res)
    }

    /// Find the nearest true video keyframe PTS <= target_sec so both video and audio start at the
    /// exact same keyframe boundary (0ms seek jump & 0ms subtitle/timeline offset).
    /// NOTE: `-skip_frame nokey` only affects decoded frames (`-show_frames`), NOT demuxed packets,
    /// so we inspect `packet=pts_time,flags` and explicitly filter packets containing `K`.
    pub fn probe_keyframe_before(&self, path: &Path, target_sec: f64) -> Option<f64> {
        if !self.available || target_sec <= 0.1 {
            return Some(0.0);
        }

        // Adaptive lookback: 12s covers 99% of movies (~75ms even on 5.6 GB MKVs); expand to 40s for ultra-long GOPs.
        for lookback in [12.0_f64, 40.0_f64] {
            let window_start = (target_sec - lookback).max(0.0);
            let interval = format!("{:.3}%{:.3}", window_start, target_sec + 0.05);

            let mut cmd = Command::new(&self.ffprobe_bin);
            cmd.args([
                "-v",
                "quiet",
                "-select_streams",
                "V:0",
                "-show_entries",
                "packet=pts_time,flags",
                "-read_intervals",
                &interval,
                "-of",
                "csv=p=0",
            ])
            .arg(path);
            #[cfg(target_os = "windows")]
            cmd.creation_flags(CREATE_NO_WINDOW);

            let Ok(output) = cmd.output() else {
                return None;
            };
            if !output.status.success() {
                return None;
            }
            let stdout = String::from_utf8_lossy(&output.stdout);
            let mut best: Option<f64> = None;
            for line in stdout.lines() {
                let mut parts = line.trim().split(',');
                let Some(pts_str) = parts.next() else {
                    continue;
                };
                let Some(flags_str) = parts.next() else {
                    continue;
                };
                if !flags_str.contains('K') {
                    continue;
                }
                if let Ok(pts) = pts_str.trim().parse::<f64>()
                    && pts.is_finite() && pts <= target_sec + 0.05 {
                        best = Some(best.map_or(pts, |cur| cur.max(pts)));
                    }
            }
            if best.is_some() {
                return best;
            }
            if window_start <= 0.001 {
                return Some(0.0);
            }
        }
        None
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
                .arg(&tmp_vtt);
            #[cfg(target_os = "windows")]
            cmd.creation_flags(BACKGROUND_FFMPEG_FLAGS);

            let out = cmd.output().map_err(|e| e.to_string())?;
            if !out.status.success() {
                let _ = std::fs::remove_file(&tmp_vtt);
                return Err(format!(
                    "Subtitle extract failed: {}",
                    String::from_utf8_lossy(&out.stderr)
                ));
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
        base_url: &str,
        token: &str,
    ) -> Result<StoryboardInfo, String> {
        if !self.available {
            return Err("FFmpeg is not available".into());
        }
        let sprite_dir = cache_dir.join("storyboards");
        std::fs::create_dir_all(&sprite_dir).map_err(|e| e.to_string())?;
        let sprite_path = sprite_dir.join(format!("{media_id}.jpg"));

        let dur_sec = (duration_ms as f64 / 1000.0).max(1.0);
        let columns = 5u32;
        let rows = 5u32;
        let total_frames = (columns * rows).min((dur_sec.ceil() as u32).max(1));
        let interval_sec = (dur_sec / total_frames as f64).max(1.0);
        let frame_width = 160u32;
        let frame_height = 90u32;
        let actual_rows = total_frames.div_ceil(columns).max(1);

        if !sprite_path.exists() {
            let mut sheet = image::RgbImage::new(columns * frame_width, actual_rows * frame_height);
            let unique = uuid::Uuid::new_v4().to_string();
            let tmp_frame_dir = sprite_dir.join(format!("tmp_{media_id}_{unique}"));
            let _ = std::fs::create_dir_all(&tmp_frame_dir);
            let mut extracted_any = false;

            for idx in 0..total_frames {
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
                .arg(&frame_file);
                #[cfg(target_os = "windows")]
                cmd.creation_flags(BACKGROUND_FFMPEG_FLAGS);

                if cmd.output().map(|o| o.status.success()).unwrap_or(false)
                    && let Ok(img) = image::open(&frame_file) {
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
            sprite_url: format!("{base_url}/api/media/storyboard-img/{media_id}?token={token}"),
            interval_sec,
            columns,
            rows: actual_rows,
            frame_width,
            frame_height,
            total_frames,
        })
    }

    pub fn storyboard_file_path(cache_dir: &Path, media_id: &str) -> PathBuf {
        cache_dir.join("storyboards").join(format!("{media_id}.jpg"))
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
            .args([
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

        let poster_path = tmp.join("poster.jpg");
        assert!(tk.extract_video_poster(&mkv_path, &poster_path, probed.duration_ms));
        assert!(poster_path.is_file());

        let sb = tk
            .generate_storyboard(&mkv_path, "synth1", &tmp, probed.duration_ms, "http://local", "tok")
            .expect("generate storyboard on synthetic MKV");
        assert!(sb.total_frames >= 1);
        assert!(FfmpegToolkit::storyboard_file_path(&tmp, "synth1").is_file());

        let vtt_path = tmp.join("sub.vtt");
        let vtt = tk
            .extract_embedded_subtitle(&mkv_path, probed.subtitle_tracks[0].stream_index, &vtt_path)
            .expect("extract embedded subtitle");
        assert!(vtt.contains("Synthetic MinPlayer Subtitle"));

        let kf = tk
            .probe_keyframe_before(&mkv_path, 2.2)
            .expect("probe keyframe on synthetic MKV");
        assert!((0.0..=2.25).contains(&kf));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_probe_keyframe_before_returns_true_keyframe_on_real_video() {
        let tk = FfmpegToolkit::detect(None);
        if !tk.available {
            return;
        }
        let sample = std::env::var("MINPLAYER_TEST_VIDEO")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("../../video_test.mkv"));
        if !sample.exists() {
            return;
        }
        let kf_3600 = tk
            .probe_keyframe_before(&sample, 3600.0)
            .expect("should find keyframe before 3600s");
        assert!(
            (kf_3600 - 3597.533).abs() < 0.05,
            "expected keyframe ~3597.533s, got {kf_3600:.3}s"
        );

        let kf_6588 = tk
            .probe_keyframe_before(&sample, 6588.081)
            .expect("should find keyframe before 6588.081s");
        assert!(
            (kf_6588 - 6586.0).abs() < 0.05,
            "expected keyframe ~6586.000s, got {kf_6588:.3}s"
        );

        let kf_10800 = tk
            .probe_keyframe_before(&sample, 10800.0)
            .expect("should find keyframe before 10800s");
        assert!(
            (kf_10800 - 10798.633).abs() < 0.05,
            "expected keyframe ~10798.633s, got {kf_10800:.3}s"
        );
    }
}
