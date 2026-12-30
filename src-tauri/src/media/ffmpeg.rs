use crate::media::job_object::{assign_pid_to_job, run_command_in_job};
use crate::models::{AudioTrackInfo, StoryboardInfo, SubtitleTrackInfo};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;
use tokio::process::Command as AsyncCommand;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[cfg(target_os = "windows")]
const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x00004000;

#[cfg(target_os = "windows")]
const BACKGROUND_FFMPEG_FLAGS: u32 = CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FfmpegCachedProbe {
    pub ffmpeg_bin: String,
    pub ffprobe_bin: String,
    pub available: bool,
    pub version: Option<String>,
    pub hw_encoder: Option<String>,
    pub bin_mtime: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct FfmpegToolkit {
    pub ffmpeg_bin: String,
    pub ffprobe_bin: String,
    pub available: bool,
    pub version: Option<String>,
    pub hw_encoder: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ProbeResult {
    pub duration_ms: i64,
    pub bitrate: Option<i64>,
    pub sample_rate: Option<i32>,
    pub channels: Option<i32>,
    pub video_width: Option<i32>,
    pub video_height: Option<i32>,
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

    fn file_mtime(path: &str) -> Option<i64> {
        std::fs::metadata(path)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
    }

    pub fn to_cache_entry(&self) -> FfmpegCachedProbe {
        FfmpegCachedProbe {
            ffmpeg_bin: self.ffmpeg_bin.clone(),
            ffprobe_bin: self.ffprobe_bin.clone(),
            available: self.available,
            version: self.version.clone(),
            hw_encoder: self.hw_encoder.clone(),
            bin_mtime: Self::file_mtime(&self.ffmpeg_bin),
        }
    }

    /// Reconstruct an instant toolkit from cached SQLite metadata when custom path hasn't changed
    /// (verified asynchronously on a background thread right after startup).
    pub fn from_cache_entry(entry: &FfmpegCachedProbe, custom_ffmpeg: Option<&str>) -> Option<Self> {
        if let Some(custom) = custom_ffmpeg.map(|s| s.trim()).filter(|s| !s.is_empty()) {
            if !entry.ffmpeg_bin.eq_ignore_ascii_case(custom) {
                return None;
            }
        }
        if entry.available && entry.ffmpeg_bin != "ffmpeg" {
            let p = Path::new(&entry.ffmpeg_bin);
            if !p.exists() {
                return None;
            }
            if entry.bin_mtime.is_some() && Self::file_mtime(&entry.ffmpeg_bin) != entry.bin_mtime {
                return None;
            }
        }
        Some(Self {
            ffmpeg_bin: entry.ffmpeg_bin.clone(),
            ffprobe_bin: entry.ffprobe_bin.clone(),
            available: entry.available,
            version: entry.version.clone(),
            hw_encoder: entry.hw_encoder.clone(),
        })
    }

    fn find_ffmpeg_candidate(custom_ffmpeg: Option<&str>) -> (String, Option<String>) {
        if let Some(custom) = custom_ffmpeg.map(|s| s.trim()).filter(|s| !s.is_empty()) {
            return (custom.to_string(), None);
        }
        // Try PATH first — reuse its `-version` stdout so we don't spawn `ffmpeg -version` twice
        let mut probe = Command::new("ffmpeg");
        probe.arg("-version");
        #[cfg(target_os = "windows")]
        probe.creation_flags(CREATE_NO_WINDOW);
        if let Ok(out) = run_command_in_job(&mut probe) {
            if out.status.success() {
                let version = String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .next()
                    .map(|l| l.trim().to_string());
                return ("ffmpeg".to_string(), version);
            }
        }

        // Fallback search common Windows locations (exe dir, C:\ffmpeg, WinGet)
        #[cfg(target_os = "windows")]
        {
            if let Ok(exe) = std::env::current_exe() {
                if let Some(dir) = exe.parent() {
                    let beside = dir.join("ffmpeg.exe");
                    if beside.exists() {
                        return (beside.to_string_lossy().to_string(), None);
                    }
                }
            }
            for fixed in [
                r"C:\ffmpeg\bin\ffmpeg.exe",
                r"C:\Program Files\ffmpeg\bin\ffmpeg.exe",
            ] {
                if Path::new(fixed).exists() {
                    return (fixed.to_string(), None);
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
                            return (entry.path().to_string_lossy().to_string(), None);
                        }
                    }
                }
            }
        }

        ("ffmpeg".to_string(), None)
    }

    pub fn detect(custom_ffmpeg: Option<&str>) -> Self {
        let (ffmpeg_bin, pre_probed_version) = Self::find_ffmpeg_candidate(custom_ffmpeg);
        let ffprobe_bin = Self::derive_ffprobe_bin(&ffmpeg_bin);

        if let Some(ver) = pre_probed_version {
            let hw_encoder = Self::detect_hw_encoder(&ffmpeg_bin);
            return Self {
                ffmpeg_bin,
                ffprobe_bin,
                available: true,
                version: Some(ver),
                hw_encoder,
            };
        }

        let mut cmd = Command::new(&ffmpeg_bin);
        cmd.arg("-version");
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        match run_command_in_job(&mut cmd) {
            Ok(out) if out.status.success() => {
                let text = String::from_utf8_lossy(&out.stdout);
                let version = text.lines().next().map(|l| l.trim().to_string());
                let hw_encoder = Self::detect_hw_encoder(&ffmpeg_bin);
                Self {
                    ffmpeg_bin,
                    ffprobe_bin,
                    available: true,
                    version,
                    hw_encoder,
                }
            }
            _ => Self {
                ffmpeg_bin,
                ffprobe_bin,
                available: false,
                version: None,
                hw_encoder: None,
            },
        }
    }

    /// Detect AND smoke-test a real GPU H.264 encoder so we only enable hardware transcoding
    /// when the host GPU driver actually succeeds on a 1-frame encode (auto-fallback to libx264).
    fn detect_hw_encoder(ffmpeg_bin: &str) -> Option<String> {
        let mut cmd = Command::new(ffmpeg_bin);
        cmd.args(["-hide_banner", "-encoders"]);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let out = run_command_in_job(&mut cmd).ok()?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        for candidate in ["h264_nvenc", "h264_qsv", "h264_amf"] {
            if !stdout.contains(candidate) {
                continue;
            }
            let pix_fmt = if candidate == "h264_qsv" { "nv12" } else { "yuv420p" };
            let mut test_cmd = Command::new(ffmpeg_bin);
            test_cmd.args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=black:s=256x256:d=0.1",
                "-frames:v",
                "1",
                "-pix_fmt",
                pix_fmt,
                "-c:v",
                candidate,
                "-f",
                "null",
                "-",
            ]);
            #[cfg(target_os = "windows")]
            test_cmd.creation_flags(CREATE_NO_WINDOW);

            if run_command_in_job(&mut test_cmd)
                .map(|o| o.status.success())
                .unwrap_or(false)
            {
                return Some(candidate.to_string());
            }
        }
        None
    }

    pub fn is_browser_safe_h264_pix_fmt(pix_fmt: Option<&str>) -> bool {
        matches!(
            pix_fmt.map(|s| s.trim().to_lowercase()).as_deref(),
            None | Some("") | Some("yuv420p") | Some("yuvj420p") | Some("nv12")
        )
    }

    pub fn can_stream_copy_video(video_codec: Option<&str>, video_pix_fmt: Option<&str>) -> bool {
        let is_h264 = video_codec
            .map(|c| c.eq_ignore_ascii_case("h264"))
            .unwrap_or(false);
        is_h264 && Self::is_browser_safe_h264_pix_fmt(video_pix_fmt)
    }

    /// AAC and MP3 (mono/stereo) inside non-TS/FLV containers can be stream-copied directly into
    /// fragmented MP4 with 0% re-encode CPU, 0ms encoder priming delay, and 0ms seek split.
    /// Multi-channel (>2ch) or non-MP4-native codecs (AC3, EAC3, DTS, TrueHD, Opus, Vorbis, PCM)
    /// are cleanly downmixed/encoded to stereo AAC aligned on the exact video keyframe.
    pub fn can_stream_copy_audio(
        audio_codec: Option<&str>,
        audio_channels: Option<i32>,
        container: Option<&str>,
    ) -> bool {
        let codec_ok = audio_codec
            .map(|c| matches!(c.trim().to_lowercase().as_str(), "aac" | "mp3"))
            .unwrap_or(false);
        if !codec_ok {
            return false;
        }
        if let Some(ch) = audio_channels {
            if ch <= 0 || ch > 2 {
                return false;
            }
        }
        let raw_adts_container = container
            .map(|c| {
                let low = c.to_lowercase();
                low.contains("mpegts") || low == "ts" || low == "flv" || low == "aac"
            })
            .unwrap_or(false);
        !raw_adts_container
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

        let output = run_command_in_job(&mut cmd).ok()?;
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
                        {
                            if !v.is_empty() {
                                return Some(v);
                            }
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

            let Ok(output) = run_command_in_job(&mut cmd) else {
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
                if let Ok(pts) = pts_str.trim().parse::<f64>() {
                    if pts.is_finite() && pts <= target_sec + 0.05 {
                        best = Some(best.map_or(pts, |cur| cur.max(pts)));
                    }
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

    pub fn needs_transcode(
        media_type: &str,
        ext: &str,
        video_codec: Option<&str>,
        audio_codec: Option<&str>,
        video_pix_fmt: Option<&str>,
    ) -> bool {
        let ext_low = ext.to_lowercase();
        let vc = video_codec.unwrap_or("").to_lowercase();
        let ac = audio_codec.unwrap_or("").to_lowercase();

        if media_type == "audio" {
            let native_audio_ext =
                matches!(ext_low.as_str(), "mp3" | "flac" | "wav" | "ogg" | "opus" | "m4a" | "aac" | "webm");
            let native_audio_codec = ac.is_empty()
                || matches!(
                    ac.as_str(),
                    "mp3"
                        | "flac"
                        | "pcm_s16le"
                        | "pcm_s24le"
                        | "pcm_s32le"
                        | "pcm_u8"
                        | "pcm_f32le"
                        | "vorbis"
                        | "opus"
                        | "aac"
                );
            return !(native_audio_ext && native_audio_codec);
        }

        // Video: WebView2 (Microsoft Edge Chromium) natively direct-plays MP4/M4V/WebM AND Matroska (MKV)
        // over HTTP 206 byte ranges with hardware WASAPI A/V sync when video+audio codecs are browser-native!
        // When FFprobe is unavailable (clean Windows machine without FFmpeg), `vc` is empty — allow optimistic
        // Direct Play for MP4/M4V/WebM/MKV instead of routing to HTTP 503 transcode.
        let native_container = matches!(ext_low.as_str(), "mp4" | "m4v" | "webm" | "mkv");
        let native_video = match vc.as_str() {
            "" => true,
            "h264" => Self::is_browser_safe_h264_pix_fmt(video_pix_fmt),
            "vp8" | "vp9" | "av1" => true,
            _ => false,
        };
        let native_audio = ac.is_empty()
            || matches!(ac.as_str(), "aac" | "mp3" | "opus" | "vorbis" | "flac");

        !(native_container && native_video && native_audio)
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

        run_command_in_job(&mut cmd)
            .map(|o| o.status.success() && output_jpg.exists())
            .unwrap_or(false)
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

            let out = run_command_in_job(&mut cmd).map_err(|e| e.to_string())?;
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
        self.generate_storyboard_cancellable(
            media_path,
            media_id,
            cache_dir,
            duration_ms,
            base_url,
            token,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn generate_storyboard_cancellable(
        &self,
        media_path: &Path,
        media_id: &str,
        cache_dir: &Path,
        duration_ms: i64,
        base_url: &str,
        token: &str,
        cancel: Option<&AtomicBool>,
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
                if cancel.map(|c| c.load(Ordering::Relaxed)).unwrap_or(false) {
                    let _ = std::fs::remove_dir_all(&tmp_frame_dir);
                    return Err("Storyboard generation cancelled".into());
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
                .arg(&frame_file);
                #[cfg(target_os = "windows")]
                cmd.creation_flags(BACKGROUND_FFMPEG_FLAGS);

                if run_command_in_job(&mut cmd)
                    .map(|o| o.status.success())
                    .unwrap_or(false)
                {
                    if let Ok(img) = image::open(&frame_file) {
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

    #[allow(clippy::too_many_arguments)]
    pub fn build_transcode_args(
        &self,
        media_path: &Path,
        is_audio_only: bool,
        start_sec: f64,
        audio_track_idx: Option<usize>,
        video_codec: Option<&str>,
        video_pix_fmt: Option<&str>,
        audio_codec: Option<&str>,
        audio_channels: Option<i32>,
        container: Option<&str>,
    ) -> Vec<String> {
        let can_copy_v = !is_audio_only && Self::can_stream_copy_video(video_codec, video_pix_fmt);
        let can_copy_a = !is_audio_only
            && Self::can_stream_copy_audio(audio_codec, audio_channels, container);

        let mut args = vec![
            "-hide_banner".into(),
            "-loglevel".into(),
            "error".into(),
            "-fflags".into(),
            "+genpts+discardcorrupt".into(),
        ];

        if start_sec > 0.1 {
            if can_copy_v {
                // `-noaccurate_seek -copyts -start_at_zero` guarantees both stream-copied video AND
                // any re-encoded audio (e.g. AC3/DTS/5.1 -> AAC) start at the exact same preceding
                // keyframe cluster, even on B-frame H.264 streams, while `-avoid_negative_ts make_zero`
                // shifts both tracks cleanly back to 0.000s (0ms seek jump & 0ms trun gap).
                args.push("-noaccurate_seek".into());
                args.push("-copyts".into());
                args.push("-start_at_zero".into());
            }
            args.push("-ss".into());
            args.push(format!("{:.3}", start_sec));
        }

        args.push("-i".into());
        args.push(media_path.to_string_lossy().to_string());

        if is_audio_only {
            args.extend([
                "-vn".into(),
                "-c:a".into(),
                "aac".into(),
                "-ar".into(),
                "48000".into(),
                "-b:a".into(),
                "256k".into(),
                "-f".into(),
                "adts".into(),
                "pipe:1".into(),
            ]);
            return args;
        }

        args.extend(["-map".into(), "0:V:0".into()]);
        if let Some(aidx) = audio_track_idx {
            args.extend(["-map".into(), format!("0:a:{aidx}?")]);
        } else {
            args.extend(["-map".into(), "0:a:0?".into()]);
        }
        // Strip embedded subtitle/data/chapter tracks so FFmpeg never injects bogus track_id=3 chapter streams
        args.extend(["-sn".into(), "-dn".into(), "-map_chapters".into(), "-1".into()]);

        if can_copy_v {
            args.extend(["-c:v".into(), "copy".into()]);
        } else {
            match self.hw_encoder.as_deref() {
                Some("h264_nvenc") => {
                    args.extend([
                        "-c:v".into(),
                        "h264_nvenc".into(),
                        "-preset".into(),
                        "p4".into(),
                        "-rc".into(),
                        "vbr".into(),
                        "-cq".into(),
                        "22".into(),
                        "-b:v".into(),
                        "0".into(),
                        "-pix_fmt".into(),
                        "yuv420p".into(),
                        "-fps_mode".into(),
                        "cfr".into(),
                    ]);
                }
                Some("h264_qsv") => {
                    args.extend([
                        "-c:v".into(),
                        "h264_qsv".into(),
                        "-preset".into(),
                        "veryfast".into(),
                        "-global_quality".into(),
                        "22".into(),
                        "-pix_fmt".into(),
                        "nv12".into(),
                        "-fps_mode".into(),
                        "cfr".into(),
                    ]);
                }
                Some("h264_amf") => {
                    args.extend([
                        "-c:v".into(),
                        "h264_amf".into(),
                        "-quality".into(),
                        "balanced".into(),
                        "-rc".into(),
                        "cqp".into(),
                        "-qp_i".into(),
                        "22".into(),
                        "-qp_p".into(),
                        "22".into(),
                        "-pix_fmt".into(),
                        "yuv420p".into(),
                        "-fps_mode".into(),
                        "cfr".into(),
                    ]);
                }
                _ => {
                    args.extend([
                        "-c:v".into(),
                        "libx264".into(),
                        "-preset".into(),
                        "veryfast".into(),
                        "-crf".into(),
                        "21".into(),
                        "-pix_fmt".into(),
                        "yuv420p".into(),
                        "-fps_mode".into(),
                        "cfr".into(),
                    ]);
                }
            }
        }

        if can_copy_a {
            args.extend(["-c:a".into(), "copy".into()]);
        } else {
            // Do NOT use `aresample=...:first_pts=0`: when paired with `-c:v copy` seek, it creates a
            // synthetic multi-second trun duration gap on sample 0 that causes audio to jump ahead of video.
            args.extend([
                "-c:a".into(),
                "aac".into(),
                "-ar".into(),
                "48000".into(),
                "-ac".into(),
                "2".into(),
                "-b:a".into(),
                "256k".into(),
            ]);
        }

        args.extend([
            "-video_track_timescale".into(),
            "90000".into(),
            "-avoid_negative_ts".into(),
            "make_zero".into(),
            "-max_muxing_queue_size".into(),
            "4096".into(),
            "-movflags".into(),
            "frag_keyframe+empty_moov+default_base_moof+negative_cts_offsets".into(),
            "-f".into(),
            "mp4".into(),
            "pipe:1".into(),
        ]);
        args
    }

    #[allow(clippy::too_many_arguments)]
    pub fn spawn_transcode_child(
        &self,
        media_path: &Path,
        is_audio_only: bool,
        start_sec: f64,
        audio_track_idx: Option<usize>,
        video_codec: Option<&str>,
        video_pix_fmt: Option<&str>,
        audio_codec: Option<&str>,
        audio_channels: Option<i32>,
        container: Option<&str>,
    ) -> Result<tokio::process::Child, String> {
        let args = self.build_transcode_args(
            media_path,
            is_audio_only,
            start_sec,
            audio_track_idx,
            video_codec,
            video_pix_fmt,
            audio_codec,
            audio_channels,
            container,
        );
        let mut cmd = AsyncCommand::new(&self.ffmpeg_bin);
        cmd.args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let child = cmd
            .spawn()
            .map_err(|e| format!("Failed to spawn FFmpeg: {e}"))?;
        if let Some(pid) = child.id() {
            assign_pid_to_job(pid);
        }
        Ok(child)
    }

    pub fn storyboard_file_path(cache_dir: &Path, media_id: &str) -> PathBuf {
        cache_dir.join("storyboards").join(format!("{media_id}.jpg"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_needs_transcode_rules() {
        assert!(!FfmpegToolkit::needs_transcode("audio", "flac", None, Some("flac"), None));
        assert!(!FfmpegToolkit::needs_transcode("audio", "mp3", None, Some("mp3"), None));
        assert!(FfmpegToolkit::needs_transcode("audio", "wma", None, Some("wmav2"), None));
        assert!(!FfmpegToolkit::needs_transcode("video", "mp4", Some("h264"), Some("aac"), Some("yuv420p")));
        assert!(!FfmpegToolkit::needs_transcode("video", "mp4", None, None, None));
        assert!(!FfmpegToolkit::needs_transcode("video", "webm", None, None, None));
        assert!(!FfmpegToolkit::needs_transcode("video", "mkv", None, None, None));
        assert!(FfmpegToolkit::needs_transcode("video", "avi", None, None, None));
        assert!(!FfmpegToolkit::needs_transcode("video", "mkv", Some("h264"), Some("aac"), Some("yuv420p")));
        assert!(!FfmpegToolkit::needs_transcode("video", "mkv", Some("h264"), Some("aac"), None));
        assert!(FfmpegToolkit::needs_transcode("video", "mp4", Some("h264"), Some("aac"), Some("yuv420p10le")));
        assert!(FfmpegToolkit::needs_transcode("video", "mkv", Some("h264"), Some("ac3"), Some("yuv420p")));
        assert!(FfmpegToolkit::needs_transcode("video", "mp4", Some("hevc"), Some("aac"), Some("yuv420p")));
    }

    #[test]
    fn test_can_stream_copy_audio_rules() {
        assert!(FfmpegToolkit::can_stream_copy_audio(Some("aac"), Some(1), Some("matroska,webm")));
        assert!(FfmpegToolkit::can_stream_copy_audio(Some("aac"), Some(2), Some("matroska,webm")));
        assert!(FfmpegToolkit::can_stream_copy_audio(Some("mp3"), Some(2), Some("avi")));
        // Surround (>2ch), non-MP4 codecs, and raw MPEG-TS/FLV must re-encode cleanly to stereo AAC
        assert!(!FfmpegToolkit::can_stream_copy_audio(Some("aac"), Some(6), Some("matroska,webm")));
        assert!(!FfmpegToolkit::can_stream_copy_audio(Some("ac3"), Some(2), Some("matroska,webm")));
        assert!(!FfmpegToolkit::can_stream_copy_audio(Some("dts"), Some(6), Some("matroska,webm")));
        assert!(!FfmpegToolkit::can_stream_copy_audio(Some("aac"), Some(2), Some("mpegts")));
    }

    #[test]
    fn test_build_transcode_args_fast_remux_vs_transcode_and_gpu() {
        let tk = FfmpegToolkit {
            ffmpeg_bin: "ffmpeg".into(),
            ffprobe_bin: "ffprobe".into(),
            available: true,
            version: None,
            hw_encoder: None,
        };
        // Fast A/V copy path (H.264 8-bit + AAC mono/stereo MKV)
        let copy_args = tk.build_transcode_args(
            Path::new("movie.mkv"),
            false,
            45.0,
            Some(1),
            Some("h264"),
            Some("yuv420p"),
            Some("aac"),
            Some(1),
            Some("matroska,webm"),
        );
        assert_eq!(copy_args.iter().filter(|a| a.as_str() == "copy").count(), 2);
        assert!(copy_args.contains(&"-noaccurate_seek".to_string()));
        assert!(copy_args.contains(&"-copyts".to_string()));
        assert!(copy_args.contains(&"-start_at_zero".to_string()));
        assert!(copy_args.contains(&"0:V:0".to_string()));
        assert!(copy_args.contains(&"0:a:1?".to_string()));
        assert!(copy_args.contains(&"45.000".to_string()));
        assert!(copy_args.contains(&"90000".to_string()));
        assert!(copy_args.contains(&"-map_chapters".to_string()));
        assert!(copy_args.contains(&"make_zero".to_string()));
        assert!(copy_args
            .iter()
            .any(|a| a.contains("negative_cts_offsets")));
        assert!(!copy_args.iter().any(|a| a.contains("first_pts=0")));

        // AC3/DTS audio re-encode path: stream-copies video, re-encodes audio cleanly WITHOUT first_pts=0
        let ac3_args = tk.build_transcode_args(
            Path::new("movie.mkv"),
            false,
            120.0,
            Some(0),
            Some("h264"),
            Some("yuv420p"),
            Some("ac3"),
            Some(6),
            Some("matroska,webm"),
        );
        assert_eq!(ac3_args.iter().filter(|a| a.as_str() == "copy").count(), 1);
        assert!(ac3_args.contains(&"aac".to_string()));
        assert!(!ac3_args.iter().any(|a| a.contains("aresample")));

        // 10-bit H.264 must NOT stream-copy (WebView2 cannot decode Hi10P)
        let hi10p_args = tk.build_transcode_args(
            Path::new("anime.mkv"),
            false,
            0.0,
            None,
            Some("h264"),
            Some("yuv420p10le"),
            Some("aac"),
            Some(2),
            Some("matroska,webm"),
        );
        assert!(hi10p_args.contains(&"libx264".to_string()));

        // Verified GPU encoder is actually used when transcoding HEVC
        let gpu_tk = FfmpegToolkit {
            hw_encoder: Some("h264_nvenc".into()),
            ..tk
        };
        let nvenc_args = gpu_tk.build_transcode_args(
            Path::new("movie.mkv"),
            false,
            0.0,
            None,
            Some("hevc"),
            Some("yuv420p10le"),
            Some("ac3"),
            Some(6),
            Some("matroska,webm"),
        );
        assert!(nvenc_args.contains(&"h264_nvenc".to_string()));
        assert!(!nvenc_args.contains(&"libx264".to_string()));
    }

    #[test]
    fn test_derive_ffprobe_bin_case_insensitive() {
        assert_eq!(
            FfmpegToolkit::derive_ffprobe_bin(r"C:\FFMPEG\BIN\FFMPEG.EXE"),
            r"C:\FFMPEG\BIN\ffprobe.exe"
        );
        assert_eq!(FfmpegToolkit::derive_ffprobe_bin("ffmpeg"), "ffprobe");
    }

    #[test]
    fn test_probe_keyframe_before_returns_true_keyframe_on_real_video() {
        let tk = FfmpegToolkit::detect(None);
        if !tk.available {
            return;
        }
        let sample = Path::new("../video_test.mkv");
        if sample.exists() {
            let kf_3600 = tk
                .probe_keyframe_before(sample, 3600.0)
                .expect("should find keyframe before 3600s");
            assert!(
                (kf_3600 - 3597.533).abs() < 0.05,
                "expected keyframe ~3597.533s, got {kf_3600:.3}s"
            );
            return;
        }

        // Self-contained synthetic test video (6s, GOP=24 @ 24fps => keyframes at 0s, 1s, 2s, 3s, 4s, 5s)
        let tmp = std::env::temp_dir().join(format!(
            "minplayer_kf_test_{}.mkv",
            std::process::id()
        ));
        let ok = Command::new(&tk.ffmpeg_bin)
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=duration=6:size=320x180:rate=24",
                "-c:v",
                "libx264",
                "-g",
                "24",
                "-keyint_min",
                "24",
                "-sc_threshold",
                "0",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&tmp)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if ok && tmp.exists() {
            let kf = tk
                .probe_keyframe_before(&tmp, 3.6)
                .expect("should find keyframe before 3.6s");
            assert!(
                (kf - 3.0).abs() < 0.15,
                "expected keyframe near 3.0s on 1s-GOP synthetic MKV, got {kf:.3}s"
            );
            let _ = std::fs::remove_file(&tmp);
        }
    }
}
