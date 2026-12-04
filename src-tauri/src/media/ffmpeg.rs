use crate::models::{AudioTrackInfo, StoryboardInfo, SubtitleTrackInfo};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tokio::process::Command as AsyncCommand;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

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
struct FfprobeStream {
    index: usize,
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<i32>,
    height: Option<i32>,
    sample_rate: Option<String>,
    channels: Option<i32>,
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
    pub fn detect(custom_ffmpeg: Option<&str>) -> Self {
        let ffmpeg_bin = custom_ffmpeg
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "ffmpeg".to_string());

        let ffprobe_bin = if ffmpeg_bin.ends_with("ffmpeg.exe") {
            ffmpeg_bin.replace("ffmpeg.exe", "ffprobe.exe")
        } else if ffmpeg_bin.ends_with("ffmpeg") {
            let mut s = ffmpeg_bin.clone();
            s.truncate(s.len() - 6);
            s.push_str("ffprobe");
            s
        } else {
            "ffprobe".to_string()
        };

        let mut cmd = Command::new(&ffmpeg_bin);
        cmd.arg("-version");
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        match cmd.output() {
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

    fn detect_hw_encoder(ffmpeg_bin: &str) -> Option<String> {
        let mut cmd = Command::new(ffmpeg_bin);
        cmd.args(["-hide_banner", "-encoders"]);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let out = cmd.output().ok()?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        for candidate in ["h264_nvenc", "h264_qsv", "h264_amf"] {
            if stdout.contains(candidate) {
                return Some(candidate.to_string());
            }
        }
        None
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
                        .map(|(_, v)| v.clone())
                });
                let title = s.tags.as_ref().and_then(|t| {
                    t.iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case("title"))
                        .map(|(_, v)| v.clone())
                });

                match codec_type {
                    "video" => {
                        // Skip attached cover art pictures (mjpeg/png with no dimensions or small)
                        if res.video_codec.is_none()
                            && !matches!(codec_name.as_str(), "mjpeg" | "png" | "bmp")
                        {
                            res.video_codec = Some(codec_name);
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
                        // Text-based subtitles extractable cleanly to WebVTT/ASS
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

    pub fn needs_transcode(
        media_type: &str,
        ext: &str,
        video_codec: Option<&str>,
        audio_codec: Option<&str>,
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
                    "mp3" | "flac" | "pcm_s16le" | "pcm_s24le" | "pcm_f32le" | "vorbis" | "opus" | "aac"
                );
            return !(native_audio_ext && native_audio_codec);
        }

        // Video
        let native_container = matches!(ext_low.as_str(), "mp4" | "m4v" | "webm");
        let native_video = matches!(vc.as_str(), "h264" | "vp8" | "vp9" | "av1");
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
            let mut cmd = Command::new(&self.ffmpeg_bin);
            cmd.args(["-y", "-i"])
                .arg(media_path)
                .args([
                    "-map",
                    &format!("0:{}", stream_index),
                    "-f",
                    "webvtt",
                ])
                .arg(output_vtt);
            #[cfg(target_os = "windows")]
            cmd.creation_flags(CREATE_NO_WINDOW);

            let out = cmd.output().map_err(|e| e.to_string())?;
            if !out.status.success() {
                return Err(format!(
                    "Subtitle extract failed: {}",
                    String::from_utf8_lossy(&out.stderr)
                ));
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
        let columns = 10u32;
        let max_frames = 100u32;
        let interval_sec = (dur_sec / max_frames as f64).max(1.0).ceil();
        let total_frames = ((dur_sec / interval_sec).ceil() as u32).clamp(1, max_frames);
        let rows = ((total_frames + columns - 1) / columns).max(1);
        let frame_width = 160u32;
        let frame_height = 90u32;

        if !sprite_path.exists() {
            let vf = format!(
                "fps=1/{interval_sec},scale={frame_width}:{frame_height}:force_original_aspect_ratio=decrease,pad={frame_width}:{frame_height}:(ow-iw)/2:(oh-ih)/2:black,tile={columns}x{rows}"
            );
            let mut cmd = Command::new(&self.ffmpeg_bin);
            cmd.args(["-y", "-i"])
                .arg(media_path)
                .args([
                    "-vf",
                    &vf,
                    "-frames:v",
                    "1",
                    "-q:v",
                    "5",
                ])
                .arg(&sprite_path);
            #[cfg(target_os = "windows")]
            cmd.creation_flags(CREATE_NO_WINDOW);

            let out = cmd.output().map_err(|e| e.to_string())?;
            if !out.status.success() || !sprite_path.exists() {
                return Err(format!(
                    "Storyboard generation failed: {}",
                    String::from_utf8_lossy(&out.stderr)
                ));
            }
        }

        Ok(StoryboardInfo {
            sprite_url: format!("{base_url}/api/media/storyboard-img/{media_id}?token={token}"),
            interval_sec,
            columns,
            rows,
            frame_width,
            frame_height,
            total_frames,
        })
    }

    pub fn build_transcode_args(
        &self,
        media_path: &Path,
        is_audio_only: bool,
        start_sec: f64,
        audio_track_idx: Option<usize>,
        video_codec: Option<&str>,
    ) -> Vec<String> {
        let mut args = vec!["-hide_banner".into(), "-loglevel".into(), "error".into()];
        if start_sec > 0.1 {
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
                "-b:a".into(),
                "256k".into(),
                "-f".into(),
                "adts".into(),
                "pipe:1".into(),
            ]);
            return args;
        }

        // Map first video stream and selected audio track
        args.extend(["-map".into(), "0:v:0".into()]);
        if let Some(aidx) = audio_track_idx {
            args.extend(["-map".into(), format!("0:a:{aidx}?")]);
        } else {
            args.extend(["-map".into(), "0:a:0?".into()]);
        }

        // Fast remux if already H.264, otherwise transcode cleanly to H.264
        let can_copy_v = video_codec
            .map(|c| c.eq_ignore_ascii_case("h264"))
            .unwrap_or(false);
        if can_copy_v {
            args.extend(["-c:v".into(), "copy".into()]);
        } else {
            args.extend([
                "-c:v".into(),
                "libx264".into(),
                "-preset".into(),
                "veryfast".into(),
                "-crf".into(),
                "21".into(),
                "-pix_fmt".into(),
                "yuv420p".into(),
            ]);
        }

        args.extend([
            "-c:a".into(),
            "aac".into(),
            "-ac".into(),
            "2".into(),
            "-b:a".into(),
            "256k".into(),
            "-movflags".into(),
            "frag_keyframe+empty_moov+default_base_moof".into(),
            "-f".into(),
            "mp4".into(),
            "pipe:1".into(),
        ]);
        args
    }

    pub fn spawn_transcode_child(
        &self,
        media_path: &Path,
        is_audio_only: bool,
        start_sec: f64,
        audio_track_idx: Option<usize>,
        video_codec: Option<&str>,
    ) -> Result<tokio::process::Child, String> {
        let args = self.build_transcode_args(
            media_path,
            is_audio_only,
            start_sec,
            audio_track_idx,
            video_codec,
        );
        let mut cmd = AsyncCommand::new(&self.ffmpeg_bin);
        cmd.args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        cmd.spawn()
            .map_err(|e| format!("Failed to spawn FFmpeg: {e}"))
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
        assert!(!FfmpegToolkit::needs_transcode("audio", "flac", None, Some("flac")));
        assert!(!FfmpegToolkit::needs_transcode("audio", "mp3", None, Some("mp3")));
        assert!(FfmpegToolkit::needs_transcode("audio", "wma", None, Some("wmav2")));
        assert!(!FfmpegToolkit::needs_transcode("video", "mp4", Some("h264"), Some("aac")));
        assert!(FfmpegToolkit::needs_transcode("video", "mkv", Some("h264"), Some("ac3")));
        assert!(FfmpegToolkit::needs_transcode("video", "mp4", Some("hevc"), Some("aac")));
    }

    #[test]
    fn test_build_transcode_args_fast_remux_vs_transcode() {
        let tk = FfmpegToolkit {
            ffmpeg_bin: "ffmpeg".into(),
            ffprobe_bin: "ffprobe".into(),
            available: true,
            version: None,
            hw_encoder: None,
        };
        let copy_args = tk.build_transcode_args(Path::new("movie.mkv"), false, 45.0, Some(1), Some("h264"));
        assert!(copy_args.contains(&"copy".to_string()));
        assert!(copy_args.contains(&"0:a:1?".to_string()));
        assert!(copy_args.contains(&"45.000".to_string()));

        let hevc_args = tk.build_transcode_args(Path::new("movie.mkv"), false, 0.0, None, Some("hevc"));
        assert!(hevc_args.contains(&"libx264".to_string()));
        assert!(!hevc_args.contains(&"-ss".to_string()));
    }
}
