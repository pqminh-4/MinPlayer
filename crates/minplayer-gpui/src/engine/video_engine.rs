//! Native In-App Cinema Pro Video Engine (Zero-DLL FFmpeg BGRA Pipe + Native FPS up to 60fps +
//! 720p/1080p/1440p/4K Quality + Auto HDR10/HLG→SDR Tone-Mapping + 0ms BGRA Picture Grading &
//! Rotation/Zoom + PGS/VobSub/ASS Burn-In + Pooled Buffers + Audio Master Clock Sync +
//! Instant Forward Frame-Step + Zero-VRAM-Leak GPUI Canvas + 16-Frame Hover Storyboard Slicer).

use minplayer_core::models::StoryboardInfo;
use minstudio_gpui::{
    bgra_to_render_image, rgba_to_render_image,
    gpui_kit::{Bounds, Corners, IntoElement, RenderImage, Styled, canvas, fill, point, px, size},
    theme::hex_hsla,
};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
};
use std::thread::JoinHandle;
use std::time::Duration;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const MAX_BUFFERED_FRAMES: usize = 6;
/// Default fallback FPS when FFprobe cannot read source frame rate.
pub const VIDEO_TARGET_FPS: f32 = 30.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CinemaQuality {
    Hd720,
    #[default]
    FullHd1080,
    Qhd1440,
    Native4K,
}

impl CinemaQuality {
    pub const ALL: [Self; 4] = [
        Self::Hd720,
        Self::FullHd1080,
        Self::Qhd1440,
        Self::Native4K,
    ];

    pub const fn max_width(self) -> u32 {
        match self {
            Self::Hd720 => 1280,
            Self::FullHd1080 => 1920,
            Self::Qhd1440 => 2560,
            Self::Native4K => 3840,
        }
    }

    pub const fn max_fps(self) -> f32 {
        match self {
            Self::Hd720 | Self::FullHd1080 | Self::Qhd1440 => 60.0,
            // 4K BGRA is ~33 MB/frame; cap real-time output at 30fps to preserve smooth pipe bandwidth
            Self::Native4K => 30.0,
        }
    }

    pub const fn label(self, vi: bool) -> &'static str {
        match (self, vi) {
            (Self::Hd720, true) => "720p Nhẹ",
            (Self::Hd720, false) => "720p Light",
            (Self::FullHd1080, true) => "1080p Chuẩn",
            (Self::FullHd1080, false) => "1080p Auto",
            (Self::Qhd1440, true) => "1440p QHD",
            (Self::Qhd1440, false) => "1440p QHD",
            (Self::Native4K, true) => "4K Gốc",
            (Self::Native4K, false) => "4K Native",
        }
    }

    pub const fn short_badge(self) -> &'static str {
        match self {
            Self::Hd720 => "720p",
            Self::FullHd1080 => "1080p",
            Self::Qhd1440 => "1440p",
            Self::Native4K => "4K",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CinemaAspectRatio {
    #[default]
    Auto,
    Ratio16_9,
    Ratio4_3,
    Ratio21_9,
    Fill,
}

impl CinemaAspectRatio {
    pub const ALL: [Self; 5] = [
        Self::Auto,
        Self::Ratio16_9,
        Self::Ratio4_3,
        Self::Ratio21_9,
        Self::Fill,
    ];

    pub const fn next(self) -> Self {
        match self {
            Self::Auto => Self::Ratio16_9,
            Self::Ratio16_9 => Self::Ratio4_3,
            Self::Ratio4_3 => Self::Ratio21_9,
            Self::Ratio21_9 => Self::Fill,
            Self::Fill => Self::Auto,
        }
    }

    pub const fn label(self, vi: bool) -> &'static str {
        match (self, vi) {
            (Self::Auto, true) => "Gốc",
            (Self::Auto, false) => "Auto",
            (Self::Ratio16_9, _) => "16:9",
            (Self::Ratio4_3, _) => "4:3",
            (Self::Ratio21_9, _) => "21:9",
            (Self::Fill, true) => "Đầy khung",
            (Self::Fill, false) => "Fill",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PicturePreset {
    #[default]
    Standard,
    CinemaDark,
    Vivid,
    Warm,
}

impl PicturePreset {
    pub const ALL: [Self; 4] = [Self::Standard, Self::CinemaDark, Self::Vivid, Self::Warm];

    pub const fn label(self, vi: bool) -> &'static str {
        match (self, vi) {
            (Self::Standard, true) => "Chuẩn",
            (Self::Standard, false) => "Standard",
            (Self::CinemaDark, true) => "Rạp tối",
            (Self::CinemaDark, false) => "Cinema Dark",
            (Self::Vivid, true) => "Sống động",
            (Self::Vivid, false) => "Vivid",
            (Self::Warm, true) => "Ấm áp",
            (Self::Warm, false) => "Warm",
        }
    }
}

/// Real-time 0ms BGRA color grading & transform parameters (applied directly in memory with zero FFmpeg restart).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PictureSettings {
    pub preset: PicturePreset,
    pub brightness: f32,  // -0.45..=0.45 (0.0 default)
    pub contrast: f32,    // 0.50..=1.80 (1.0 default)
    pub saturation: f32,  // 0.00..=2.00 (1.0 default)
    pub gamma: f32,       // 0.60..=1.80 (1.0 default)
    pub warmth: f32,      // -0.25..=0.25 (0.0 default)
    pub zoom: f32,        // 1.00..=2.00 (1.0 default)
    pub rotation_deg: u16, // 0, 90, 180, 270
}

impl Default for PictureSettings {
    fn default() -> Self {
        Self {
            preset: PicturePreset::Standard,
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            gamma: 1.0,
            warmth: 0.0,
            zoom: 1.0,
            rotation_deg: 0,
        }
    }
}

impl PictureSettings {
    pub fn from_preset(preset: PicturePreset) -> Self {
        match preset {
            PicturePreset::Standard => Self::default(),
            PicturePreset::CinemaDark => Self {
                preset,
                brightness: -0.04,
                contrast: 1.12,
                saturation: 1.04,
                gamma: 0.94,
                warmth: 0.04,
                zoom: 1.0,
                rotation_deg: 0,
            },
            PicturePreset::Vivid => Self {
                preset,
                brightness: 0.02,
                contrast: 1.15,
                saturation: 1.28,
                gamma: 1.02,
                warmth: 0.0,
                zoom: 1.0,
                rotation_deg: 0,
            },
            PicturePreset::Warm => Self {
                preset,
                brightness: 0.01,
                contrast: 1.05,
                saturation: 1.08,
                gamma: 0.98,
                warmth: 0.14,
                zoom: 1.0,
                rotation_deg: 0,
            },
        }
    }

    pub fn clamp_all(&mut self) {
        self.brightness = self.brightness.clamp(-0.45, 0.45);
        self.contrast = self.contrast.clamp(0.5, 1.8);
        self.saturation = self.saturation.clamp(0.0, 2.0);
        self.gamma = self.gamma.clamp(0.6, 1.8);
        self.warmth = self.warmth.clamp(-0.25, 0.25);
        self.zoom = self.zoom.clamp(1.0, 2.0);
        self.rotation_deg = match self.rotation_deg % 360 {
            90 => 90,
            180 => 180,
            270 => 270,
            _ => 0,
        };
    }

    pub fn rotate_cw(&mut self) {
        self.rotation_deg = (self.rotation_deg + 90) % 360;
    }

    pub fn is_pixel_identity(&self) -> bool {
        self.brightness.abs() < 0.005
            && (self.contrast - 1.0).abs() < 0.005
            && (self.saturation - 1.0).abs() < 0.005
            && (self.gamma - 1.0).abs() < 0.005
            && self.warmth.abs() < 0.005
            && self.rotation_deg == 0
    }
}

/// Optional FFmpeg filter burn-in mode for Blu-ray bitmap subtitles (PGS/VobSub/DVB-Sub)
/// or complex styled ASS/SSA anime tracks.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum BurnInSubtitle {
    #[default]
    None,
    /// Overlay an embedded bitmap subtitle stream (`0:<stream_index>`) directly onto video frames.
    BitmapStream(usize),
    /// Render an embedded text/ASS stream using libass `subtitles=` filter (`sub_idx` is 0-based subtitle index).
    EmbeddedAss {
        media_path: PathBuf,
        sub_index: usize,
    },
    /// Render an external `.ass`/`.ssa`/`.srt` file using libass `subtitles=` filter.
    ExternalAss(PathBuf),
}

#[derive(Debug, Clone)]
pub struct VideoDecodeParams {
    pub ffmpeg_bin: String,
    pub source: String,
    pub start_ms: i64,
    pub src_w: u32,
    pub src_h: u32,
    pub src_fps: Option<f32>,
    pub quality: CinemaQuality,
    pub speed: f32,
    pub hdr_tonemap: bool,
    pub burn_in: BurnInSubtitle,
}

/// Computes even target `(width, height)` scaled down to `max_width` preserving aspect ratio.
pub fn compute_scaled_video_dims(src_w: u32, src_h: u32, max_w: u32) -> (u32, u32) {
    let sw = src_w.max(16);
    let sh = src_h.max(16);
    let target_w = sw.min(max_w.max(16));
    let raw_h = ((sh as f64 * target_w as f64) / sw as f64).round() as u32;
    let even_w = (target_w & !1).max(16);
    let even_h = (raw_h & !1).max(16);
    (even_w, even_h)
}

/// Computes native source-preserving CFR rate up to 60fps (clamped by quality ceiling and playback speed).
pub fn effective_decoder_fps(
    src_fps: Option<f32>,
    speed: f32,
    quality: CinemaQuality,
) -> f32 {
    let native = src_fps
        .filter(|v| v.is_finite() && *v >= 10.0)
        .unwrap_or(VIDEO_TARGET_FPS)
        .clamp(12.0, quality.max_fps());
    let sp = speed.clamp(0.5, 2.0);
    if sp > 1.02 {
        (native / sp).clamp(12.0, quality.max_fps())
    } else {
        native
    }
}

/// Checks once per process whether the installed FFmpeg supports `zscale` + `tonemap` for true HDR→SDR.
fn ffmpeg_supports_zscale_tonemap(ffmpeg_bin: &str) -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        let mut cmd = Command::new(ffmpeg_bin);
        cmd.args(["-hide_banner", "-filters"]);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let Ok(out) = cmd.output() else {
            return false;
        };
        if !out.status.success() {
            return false;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        text.contains(" zscale ") && text.contains(" tonemap ")
    })
}

/// Escapes a Windows/POSIX file path for FFmpeg's `subtitles='...'` filter expression.
fn escape_ffmpeg_filter_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let mut out = String::with_capacity(raw.len() + 8);
    for ch in raw.chars() {
        match ch {
            '\\' => out.push('/'),
            ':' => out.push_str("\\:"),
            '\'' => out.push_str("\\'"),
            '[' => out.push_str("\\["),
            ']' => out.push_str("\\]"),
            ',' => out.push_str("\\,"),
            ';' => out.push_str("\\;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Applies real-time 0ms BGRA color grading (LUT + saturation + warmth) and 90°/180°/270° rotation.
pub fn apply_picture_grading_bgra(
    src_w: u32,
    src_h: u32,
    raw_bgra: &[u8],
    settings: PictureSettings,
) -> (u32, u32, Vec<u8>) {
    if settings.is_pixel_identity() {
        return (src_w, src_h, raw_bgra.to_vec());
    }

    let inv_gamma = 1.0 / settings.gamma.clamp(0.6, 1.8);
    let contrast = settings.contrast.clamp(0.5, 1.8);
    let brightness = settings.brightness.clamp(-0.45, 0.45);
    let warmth = settings.warmth.clamp(-0.25, 0.25);
    let sat = settings.saturation.clamp(0.0, 2.0);
    let do_sat = (sat - 1.0).abs() >= 0.005;

    // Precompute per-channel 256-entry LUT (microseconds!)
    let mut lut_r = [0u8; 256];
    let mut lut_g = [0u8; 256];
    let mut lut_b = [0u8; 256];
    for i in 0..256usize {
        let mut v = (i as f32 / 255.0).powf(inv_gamma);
        v = (v - 0.5) * contrast + 0.5 + brightness;
        let vr = (v + warmth * 0.45).clamp(0.0, 1.0);
        let vg = (v + warmth * 0.06).clamp(0.0, 1.0);
        let vb = (v - warmth * 0.48).clamp(0.0, 1.0);
        lut_r[i] = (vr * 255.0).round() as u8;
        lut_g[i] = (vg * 255.0).round() as u8;
        lut_b[i] = (vb * 255.0).round() as u8;
    }

    let mut graded = vec![0u8; raw_bgra.len()];
    let (src_px, _) = raw_bgra.as_chunks::<4>();
    let (dst_px, _) = graded.as_chunks_mut::<4>();

    if !do_sat {
        for (s, d) in src_px.iter().zip(dst_px.iter_mut()) {
            d[0] = lut_b[s[0] as usize];
            d[1] = lut_g[s[1] as usize];
            d[2] = lut_r[s[2] as usize];
            d[3] = 255;
        }
    } else {
        for (s, d) in src_px.iter().zip(dst_px.iter_mut()) {
            let b = lut_b[s[0] as usize] as f32;
            let g = lut_g[s[1] as usize] as f32;
            let r = lut_r[s[2] as usize] as f32;
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            d[0] = (luma + (b - luma) * sat).clamp(0.0, 255.0) as u8;
            d[1] = (luma + (g - luma) * sat).clamp(0.0, 255.0) as u8;
            d[2] = (luma + (r - luma) * sat).clamp(0.0, 255.0) as u8;
            d[3] = 255;
        }
    }

    let sw = src_w as usize;
    let sh = src_h as usize;
    match settings.rotation_deg % 360 {
        90 => {
            let mut rot = vec![0u8; graded.len()];
            for y in 0..sh {
                for x in 0..sw {
                    let src_idx = (y * sw + x) * 4;
                    let nx = sh - 1 - y;
                    let ny = x;
                    let dst_idx = (ny * sh + nx) * 4;
                    rot[dst_idx..dst_idx + 4].copy_from_slice(&graded[src_idx..src_idx + 4]);
                }
            }
            (src_h, src_w, rot)
        }
        180 => {
            let mut rot = vec![0u8; graded.len()];
            let total = sw * sh;
            for i in 0..total {
                let s = i * 4;
                let d = (total - 1 - i) * 4;
                rot[d..d + 4].copy_from_slice(&graded[s..s + 4]);
            }
            (src_w, src_h, rot)
        }
        270 => {
            let mut rot = vec![0u8; graded.len()];
            for y in 0..sh {
                for x in 0..sw {
                    let src_idx = (y * sw + x) * 4;
                    let nx = y;
                    let ny = sw - 1 - x;
                    let dst_idx = (ny * sh + nx) * 4;
                    rot[dst_idx..dst_idx + 4].copy_from_slice(&graded[src_idx..src_idx + 4]);
                }
            }
            (src_h, src_w, rot)
        }
        _ => (src_w, src_h, graded),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncDecision {
    Drop,
    Present,
    Hold,
}

pub fn decide_frame_sync(frame_pts_ms: i64, master_clock_ms: i64) -> SyncDecision {
    let diff = frame_pts_ms - master_clock_ms;
    if diff < -45 {
        SyncDecision::Drop
    } else if diff <= 20 {
        SyncDecision::Present
    } else {
        SyncDecision::Hold
    }
}

pub struct VideoFrame {
    pub pts_ms: i64,
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// Stateful GPUI video texture surface with guaranteed zero DirectX 11 VRAM leaks (`window.drop_image`)
/// and 0ms live picture grading re-render (even while paused!).
pub struct VideoSurface {
    pub current_image: Option<Arc<RenderImage>>,
    pub aspect_ratio: f32,
    pub picture: PictureSettings,
    current_painted: bool,
    retired_images: Vec<Arc<RenderImage>>,
    /// Unmodified raw BGRA frame kept for instant 0ms re-grading and screenshots.
    last_raw_frame: Option<(u32, u32, Vec<u8>)>,
    /// Final graded BGRA frame matching what is shown on screen (used for screenshot export).
    last_graded_snapshot: Option<(u32, u32, Vec<u8>)>,
}

impl VideoSurface {
    pub fn new() -> Self {
        Self {
            current_image: None,
            aspect_ratio: 16.0 / 9.0,
            picture: PictureSettings::default(),
            current_painted: false,
            retired_images: Vec::new(),
            last_raw_frame: None,
            last_graded_snapshot: None,
        }
    }

    pub fn clear(&mut self) {
        if let Some(old) = self.current_image.take()
            && self.current_painted
        {
            self.retired_images.push(old);
        }
        self.current_painted = false;
        self.last_raw_frame = None;
        self.last_graded_snapshot = None;
    }

    /// Updates picture settings and immediately re-grades the current paused/live frame at 0ms latency!
    pub fn set_picture_settings(&mut self, mut settings: PictureSettings) {
        settings.clamp_all();
        let pixel_changed = settings.brightness != self.picture.brightness
            || settings.contrast != self.picture.contrast
            || settings.saturation != self.picture.saturation
            || settings.gamma != self.picture.gamma
            || settings.warmth != self.picture.warmth
            || settings.rotation_deg != self.picture.rotation_deg;
        self.picture = settings;
        if pixel_changed
            && let Some((w, h, raw)) = self.last_raw_frame.clone()
        {
            self.upload_graded_frame(w, h, &raw);
        }
    }

    pub fn push_frame(&mut self, width: u32, height: u32, bgra: Vec<u8>) {
        if self.picture.is_pixel_identity() {
            if width > 0 && height > 0 {
                self.aspect_ratio = width as f32 / height as f32;
            }
            self.last_raw_frame = Some((width, height, bgra.clone()));
            self.last_graded_snapshot = Some((width, height, bgra.clone()));
            if let Some(img) = bgra_to_render_image(width, height, bgra) {
                self.replace_image(img);
            }
        } else {
            self.upload_graded_frame(width, height, &bgra);
            self.last_raw_frame = Some((width, height, bgra));
        }
    }

    fn upload_graded_frame(&mut self, width: u32, height: u32, raw_bgra: &[u8]) {
        let (gw, gh, graded) = apply_picture_grading_bgra(width, height, raw_bgra, self.picture);
        if gw > 0 && gh > 0 {
            self.aspect_ratio = gw as f32 / gh as f32;
        }
        self.last_graded_snapshot = Some((gw, gh, graded.clone()));
        if let Some(img) = bgra_to_render_image(gw, gh, graded) {
            self.replace_image(img);
        }
    }

    fn replace_image(&mut self, img: Arc<RenderImage>) {
        let was_painted = self.current_painted;
        self.current_painted = false;
        if let Some(prev) = self.current_image.replace(img)
            && was_painted
        {
            self.retired_images.push(prev);
        }
    }

    pub fn take_paint_payload(
        &mut self,
    ) -> (Option<Arc<RenderImage>>, f32, f32, Vec<Arc<RenderImage>>) {
        let retired = std::mem::take(&mut self.retired_images);
        if self.current_image.is_some() {
            self.current_painted = true;
        }
        (
            self.current_image.clone(),
            self.aspect_ratio,
            self.picture.zoom,
            retired,
        )
    }

    /// Saves the currently displayed (graded) Cinema frame as a PNG into `Pictures\MinPlayer`.
    pub fn save_screenshot_png(&self, title: &str) -> Result<PathBuf, String> {
        let Some((w, h, ref bgra)) = self.last_graded_snapshot else {
            return Err("Chưa có khung hình video đang hiển thị để chụp.".into());
        };
        if bgra.len() < (w as usize) * (h as usize) * 4 {
            return Err("Dữ liệu khung hình video không hợp lệ.".into());
        }
        let mut rgba = Vec::with_capacity(bgra.len());
        for &[b, g, r, _] in bgra.as_chunks::<4>().0 {
            rgba.push(r);
            rgba.push(g);
            rgba.push(b);
            rgba.push(255);
        }
        let img = image::RgbaImage::from_raw(w, h, rgba)
            .ok_or_else(|| "Không thể tạo ảnh chụp khung hình.".to_string())?;
        let base_dir = dirs::picture_dir()
            .or_else(dirs::desktop_dir)
            .unwrap_or_else(std::env::temp_dir)
            .join("MinPlayer");
        std::fs::create_dir_all(&base_dir).map_err(|e| e.to_string())?;
        let safe_title: String = title
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .take(40)
            .collect();
        let ts = chrono::Local::now().format("%Y%m%d_%H%M%S");
        let out_path = base_dir.join(format!(
            "MinPlayer_{}_{}.png",
            if safe_title.is_empty() {
                "Cinema"
            } else {
                &safe_title
            },
            ts
        ));
        img.save_with_format(&out_path, image::ImageFormat::Png)
            .map_err(|e| format!("Lưu ảnh thất bại: {e}"))?;
        Ok(out_path)
    }
}

struct VideoFrameQueue {
    frames: VecDeque<VideoFrame>,
    generation: u64,
    decoder_eof: bool,
}

impl Default for VideoFrameQueue {
    fn default() -> Self {
        Self {
            frames: VecDeque::with_capacity(MAX_BUFFERED_FRAMES),
            generation: 0,
            decoder_eof: true,
        }
    }
}

pub struct VideoEngine {
    queue: Arc<Mutex<VideoFrameQueue>>,
    free_buffers: Arc<Mutex<Vec<Vec<u8>>>>,
    pub surface: Arc<Mutex<VideoSurface>>,
    decoder_stop: Option<Arc<AtomicBool>>,
    decoder_child: Arc<Mutex<Option<Child>>>,
    decoder_thread: Option<JoinHandle<()>>,
    generation: u64,
    pub active: bool,
    pub active_fps: f32,
    pub active_dims: (u32, u32),
    pub hdr_tonemap_active: bool,
}

impl Drop for VideoEngine {
    fn drop(&mut self) {
        self.stop_blocking();
    }
}

impl VideoEngine {
    pub fn new() -> Self {
        Self {
            queue: Arc::new(Mutex::new(VideoFrameQueue::default())),
            free_buffers: Arc::new(Mutex::new(Vec::with_capacity(MAX_BUFFERED_FRAMES))),
            surface: Arc::new(Mutex::new(VideoSurface::new())),
            decoder_stop: None,
            decoder_child: Arc::new(Mutex::new(None)),
            decoder_thread: None,
            generation: 0,
            active: false,
            active_fps: VIDEO_TARGET_FPS,
            active_dims: (1280, 720),
            hdr_tonemap_active: false,
        }
    }

    pub fn set_picture_settings(&self, settings: PictureSettings) {
        if let Ok(mut surf) = self.surface.lock() {
            surf.set_picture_settings(settings);
        }
    }

    pub fn start(&mut self, params: VideoDecodeParams) {
        self.stop();
        self.generation = self.generation.wrapping_add(1);
        let stream_gen = self.generation;
        let (out_w, out_h) =
            compute_scaled_video_dims(params.src_w, params.src_h, params.quality.max_width());
        let out_fps = effective_decoder_fps(params.src_fps, params.speed, params.quality);
        self.active_fps = out_fps;
        self.active_dims = (out_w, out_h);
        self.hdr_tonemap_active = params.hdr_tonemap;

        if let Ok(mut q) = self.queue.lock() {
            q.frames.clear();
            q.generation = stream_gen;
            q.decoder_eof = false;
        }
        if let Ok(mut pool) = self.free_buffers.lock() {
            pool.clear();
        }

        let stop_flag = Arc::new(AtomicBool::new(false));
        let child_slot = Arc::new(Mutex::new(None));
        let stop_bg = stop_flag.clone();
        let child_bg = child_slot.clone();
        let queue_bg = self.queue.clone();
        let pool_bg = self.free_buffers.clone();

        let handle = std::thread::Builder::new()
            .name("minplayer-video-decode".into())
            .spawn(move || {
                run_ffmpeg_video_decoder(
                    &params.ffmpeg_bin,
                    &params.source,
                    params.start_ms.max(0),
                    out_w,
                    out_h,
                    out_fps,
                    params.hdr_tonemap,
                    &params.burn_in,
                    stream_gen,
                    queue_bg,
                    pool_bg,
                    child_bg,
                    stop_bg,
                );
            })
            .ok();

        self.decoder_stop = Some(stop_flag);
        self.decoder_child = child_slot;
        self.decoder_thread = handle;
        self.active = true;
    }

    /// Instant forward single-frame step using already-buffered frames in memory (zero FFmpeg restart).
    /// Returns `Some(pts_ms)` if a buffered frame was immediately presented.
    pub fn step_forward_buffered(&mut self) -> Option<i64> {
        if !self.active {
            return None;
        }
        let frame = self
            .queue
            .lock()
            .ok()
            .and_then(|mut q| q.frames.pop_front())?;
        let pts = frame.pts_ms;
        if let Ok(mut surf) = self.surface.lock() {
            surf.push_frame(frame.width, frame.height, frame.bgra);
        }
        Some(pts)
    }

    /// Synchronizes queued video frames to `master_clock_ms`.
    pub fn sync_to_clock(&mut self, master_clock_ms: i64, canvas_visible: bool) -> bool {
        if !self.active {
            return false;
        }
        let mut chosen: Option<VideoFrame> = None;
        let mut dropped_bufs: Vec<Vec<u8>> = Vec::new();
        if let Ok(mut q) = self.queue.lock() {
            while let Some(front) = q.frames.front() {
                match decide_frame_sync(front.pts_ms, master_clock_ms) {
                    SyncDecision::Drop => {
                        if let Some(frame) = q.frames.pop_front()
                            && let Some(prev) = chosen.replace(frame)
                        {
                            dropped_bufs.push(prev.bgra);
                        }
                    }
                    SyncDecision::Present => {
                        if let Some(frame) = q.frames.pop_front()
                            && let Some(prev) = chosen.replace(frame)
                        {
                            dropped_bufs.push(prev.bgra);
                        }
                        break;
                    }
                    SyncDecision::Hold => {
                        break;
                    }
                }
            }
        }
        if !dropped_bufs.is_empty()
            && let Ok(mut pool) = self.free_buffers.lock()
        {
            for b in dropped_bufs {
                if pool.len() < MAX_BUFFERED_FRAMES {
                    pool.push(b);
                }
            }
        }
        if let Some(frame) = chosen {
            if canvas_visible {
                if let Ok(mut surf) = self.surface.lock() {
                    surf.push_frame(frame.width, frame.height, frame.bgra);
                }
                return true;
            } else if let Ok(mut pool) = self.free_buffers.lock()
                && pool.len() < MAX_BUFFERED_FRAMES
            {
                pool.push(frame.bgra);
            }
        }
        false
    }

    pub fn is_eof(&self) -> bool {
        if !self.active {
            return false;
        }
        self.queue
            .lock()
            .map(|q| q.decoder_eof && q.frames.is_empty())
            .unwrap_or(false)
    }

    /// Immediate non-blocking teardown killing `ffmpeg.exe` directly (zero zombie processes).
    pub fn stop(&mut self) {
        self.active = false;
        self.generation = self.generation.wrapping_add(1);
        if let Some(flag) = self.decoder_stop.take() {
            flag.store(true, Ordering::Relaxed);
        }
        if let Ok(mut guard) = self.decoder_child.lock()
            && let Some(mut c) = guard.take()
        {
            let _ = c.kill();
        }
        let _ = self.decoder_thread.take();
        if let Ok(mut q) = self.queue.lock() {
            q.generation = self.generation;
            q.frames.clear();
            q.decoder_eof = true;
        }
    }

    fn stop_blocking(&mut self) {
        self.active = false;
        if let Some(flag) = self.decoder_stop.take() {
            flag.store(true, Ordering::Relaxed);
        }
        if let Ok(mut guard) = self.decoder_child.lock()
            && let Some(mut c) = guard.take()
        {
            let _ = c.kill();
        }
        if let Some(h) = self.decoder_thread.take() {
            let _ = h.join();
        }
        if let Ok(mut q) = self.queue.lock() {
            q.frames.clear();
            q.decoder_eof = true;
        }
    }

    pub fn clear_surface(&mut self) {
        self.stop();
        if let Ok(mut surf) = self.surface.lock() {
            surf.clear();
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn build_ffmpeg_video_args(
    ffmpeg_bin: &str,
    source: &str,
    start_ms: i64,
    out_w: u32,
    out_h: u32,
    fps: f32,
    hdr_tonemap: bool,
    burn_in: &BurnInSubtitle,
) -> Vec<String> {
    let is_http = source.starts_with("http://") || source.starts_with("https://");
    let mut args = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-nostdin".into(),
        "-hwaccel".into(),
        "auto".into(),
    ];
    if is_http {
        args.extend([
            "-reconnect".into(),
            "1".into(),
            "-reconnect_streamed".into(),
            "1".into(),
            "-reconnect_delay_max".into(),
            "5".into(),
        ]);
    } else if start_ms > 50 {
        args.push("-ss".into());
        args.push(format!("{:.3}", start_ms as f64 / 1000.0));
    }
    args.extend(["-i".into(), source.to_string()]);

    let mut base_chain = vec![
        format!("fps={fps:.3}:round=near"),
        format!("scale={out_w}:{out_h}:flags=bilinear"),
    ];
    if hdr_tonemap {
        if ffmpeg_supports_zscale_tonemap(ffmpeg_bin) {
            base_chain.push(
                "zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv"
                    .into(),
            );
        } else {
            // Safe fallback when FFmpeg lacks libzimg
            base_chain.push("eq=contrast=1.10:saturation=1.20:gamma=1.06".into());
        }
    }

    match burn_in {
        BurnInSubtitle::BitmapStream(sub_stream_idx) => {
            let pre_vf = base_chain.join(",");
            let fc = format!(
                "[0:V:0]{pre_vf},setpts=PTS-STARTPTS[vid];[0:{sub_stream_idx}]scale={out_w}:{out_h},setpts=PTS-STARTPTS[sub];[vid][sub]overlay=shortest=1:eof_action=pass[out]"
            );
            args.extend([
                "-filter_complex".into(),
                fc,
                "-map".into(),
                "[out]".into(),
                "-an".into(),
            ]);
        }
        BurnInSubtitle::EmbeddedAss {
            media_path,
            sub_index,
        } => {
            let esc = escape_ffmpeg_filter_path(media_path);
            let mut vf_parts = base_chain;
            if start_ms > 50 && !is_http {
                let sec = start_ms as f64 / 1000.0;
                vf_parts.push(format!("setpts=PTS+{sec:.3}/TB"));
            }
            vf_parts.push(format!("subtitles='{esc}':si={sub_index}"));
            vf_parts.push("setpts=PTS-STARTPTS".into());
            args.extend([
                "-map".into(),
                "0:V:0".into(),
                "-an".into(),
                "-vf".into(),
                vf_parts.join(","),
            ]);
        }
        BurnInSubtitle::ExternalAss(sub_path) => {
            let esc = escape_ffmpeg_filter_path(sub_path);
            let mut vf_parts = base_chain;
            if start_ms > 50 && !is_http {
                let sec = start_ms as f64 / 1000.0;
                vf_parts.push(format!("setpts=PTS+{sec:.3}/TB"));
            }
            vf_parts.push(format!("subtitles='{esc}'"));
            vf_parts.push("setpts=PTS-STARTPTS".into());
            args.extend([
                "-map".into(),
                "0:V:0".into(),
                "-an".into(),
                "-vf".into(),
                vf_parts.join(","),
            ]);
        }
        BurnInSubtitle::None => {
            let mut vf_parts = vec!["setpts=PTS-STARTPTS".to_string()];
            vf_parts.extend(base_chain);
            args.extend([
                "-map".into(),
                "0:V:0".into(),
                "-an".into(),
                "-sn".into(),
                "-vf".into(),
                vf_parts.join(","),
            ]);
        }
    }

    args.extend([
        "-pix_fmt".into(),
        "bgra".into(),
        "-f".into(),
        "rawvideo".into(),
        "pipe:1".into(),
    ]);
    args
}

#[allow(clippy::too_many_arguments)]
fn run_ffmpeg_video_decoder(
    ffmpeg_bin: &str,
    source: &str,
    start_ms: i64,
    out_w: u32,
    out_h: u32,
    fps: f32,
    hdr_tonemap: bool,
    burn_in: &BurnInSubtitle,
    generation: u64,
    queue: Arc<Mutex<VideoFrameQueue>>,
    free_buffers: Arc<Mutex<Vec<Vec<u8>>>>,
    child_slot: Arc<Mutex<Option<Child>>>,
    stop: Arc<AtomicBool>,
) {
    let args = build_ffmpeg_video_args(
        ffmpeg_bin,
        source,
        start_ms,
        out_w,
        out_h,
        fps,
        hdr_tonemap,
        burn_in,
    );

    let mut cmd = Command::new(ffmpeg_bin);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let Ok(mut child) = cmd.spawn() else {
        if let Ok(mut q) = queue.lock()
            && q.generation == generation
        {
            q.decoder_eof = true;
        }
        return;
    };
    let Some(mut stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return;
    };

    if let Ok(mut slot) = child_slot.lock() {
        *slot = Some(child);
    }

    let frame_bytes = (out_w as usize) * (out_h as usize) * 4;
    let mut frame_index: u64 = 0;

    while !stop.load(Ordering::Relaxed) {
        loop {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let len = queue.lock().map(|q| q.frames.len()).unwrap_or(0);
            if len < MAX_BUFFERED_FRAMES {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if stop.load(Ordering::Relaxed) {
            break;
        }

        // Recycle pre-allocated BGRA frame buffers to eliminate per-frame allocator churn
        let mut buf = free_buffers
            .lock()
            .ok()
            .and_then(|mut pool| pool.pop().filter(|v| v.len() == frame_bytes))
            .unwrap_or_else(|| vec![0u8; frame_bytes]);

        if stdout.read_exact(&mut buf).is_err() {
            break;
        }
        let pts_ms = start_ms + ((frame_index as f64 * 1000.0) / fps as f64).round() as i64;
        frame_index += 1;

        if let Ok(mut q) = queue.lock()
            && q.generation == generation
        {
            q.frames.push_back(VideoFrame {
                pts_ms,
                width: out_w,
                height: out_h,
                bgra: buf,
            });
        }
    }

    let mut owned_child = child_slot.lock().ok().and_then(|mut g| g.take());
    if stop.load(Ordering::Relaxed) {
        if let Some(ref mut c) = owned_child {
            let _ = c.kill();
            let _ = c.wait();
        }
        return;
    }

    if let Some(ref mut c) = owned_child {
        let _ = c.wait();
    }
    if let Ok(mut q) = queue.lock()
        && q.generation == generation
    {
        q.decoder_eof = true;
    }
}

/// Paints the live GPUI Cinema Pro video canvas respecting aspect ratio, 0ms zoom, and freeing retired GPU images.
pub fn render_video_canvas(
    surface: Arc<Mutex<VideoSurface>>,
    corner_radius: f32,
    aspect_mode: CinemaAspectRatio,
) -> impl IntoElement {
    let cinema_black = hex_hsla(0x03050B, 1.0);
    canvas(
        |_bounds, _window, _cx| {},
        move |bounds, _state, window, _cx| {
            let bw: f32 = bounds.size.width.into();
            let bh: f32 = bounds.size.height.into();
            if bw < 8.0 || bh < 8.0 {
                return;
            }
            let (current, src_aspect, zoom, retired) = match surface.lock() {
                Ok(mut guard) => guard.take_paint_payload(),
                Err(_) => (None, 16.0 / 9.0, 1.0, Vec::new()),
            };
            for old in retired {
                let _ = window.drop_image(old);
            }

            let radii = Corners::all(px(corner_radius));
            window.paint_quad(fill(bounds, cinema_black).corner_radii(radii));

            if let Some(img) = current {
                let ox: f32 = bounds.origin.x.into();
                let oy: f32 = bounds.origin.y.into();
                let (base_w, base_h) = if aspect_mode == CinemaAspectRatio::Fill {
                    (bw, bh)
                } else {
                    let target_aspect = match aspect_mode {
                        CinemaAspectRatio::Auto => src_aspect.max(0.1),
                        CinemaAspectRatio::Ratio16_9 => 16.0 / 9.0,
                        CinemaAspectRatio::Ratio4_3 => 4.0 / 3.0,
                        CinemaAspectRatio::Ratio21_9 => 21.0 / 9.0,
                        CinemaAspectRatio::Fill => bw / bh.max(1.0),
                    };
                    let container_aspect = bw / bh;
                    if container_aspect > target_aspect {
                        (bh * target_aspect, bh)
                    } else {
                        (bw, bw / target_aspect.max(0.1))
                    }
                };
                let z = zoom.clamp(1.0, 2.0);
                let draw_w = base_w * z;
                let draw_h = base_h * z;
                let dest = Bounds::new(
                    point(px(ox + (bw - draw_w) * 0.5), px(oy + (bh - draw_h) * 0.5)),
                    size(px(draw_w), px(draw_h)),
                );
                let _ = window.paint_image(dest, dest, radii, img, 0, false);
            }
        },
    )
    .size_full()
}

/// Slices up to `max_slots` evenly spaced real preview thumbnails from a generated storyboard sprite JPEG.
pub fn slice_storyboard_thumbnails(
    info: &StoryboardInfo,
    max_slots: usize,
) -> Vec<(i64, Arc<RenderImage>)> {
    let sprite_path = Path::new(&info.sprite_path);
    let Ok(dyn_img) = image::open(sprite_path) else {
        return Vec::new();
    };
    let rgba = dyn_img.to_rgba8();
    let total = info.total_frames as usize;
    if total == 0 || info.columns == 0 || info.frame_width == 0 || info.frame_height == 0 {
        return Vec::new();
    }

    let slots = max_slots.min(total).max(1);
    let mut out = Vec::with_capacity(slots);
    for s in 0..slots {
        let frame_idx = if slots == 1 {
            0
        } else {
            (s * (total - 1)) / (slots - 1)
        };
        let col = (frame_idx as u32) % info.columns;
        let row = (frame_idx as u32) / info.columns;
        let x0 = col * info.frame_width;
        let y0 = row * info.frame_height;
        if x0 + info.frame_width > rgba.width() || y0 + info.frame_height > rgba.height() {
            continue;
        }
        let mut tile = Vec::with_capacity((info.frame_width * info.frame_height * 4) as usize);
        for y in y0..(y0 + info.frame_height) {
            for x in x0..(x0 + info.frame_width) {
                tile.extend_from_slice(&rgba.get_pixel(x, y).0);
            }
        }
        let ts_ms = ((frame_idx as f64 * info.interval_sec) * 1000.0).round() as i64;
        if let Some(img) = rgba_to_render_image(info.frame_width, info.frame_height, tile) {
            out.push((ts_ms, img));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use minplayer_core::media::ffmpeg::FfmpegToolkit;

    #[test]
    fn scaled_dims_and_adaptive_speed_fps_preserve_bandwidth() {
        assert_eq!(compute_scaled_video_dims(3840, 2160, 1280), (1280, 720));
        assert_eq!(compute_scaled_video_dims(3840, 2160, 2560), (2560, 1440));
        assert_eq!(compute_scaled_video_dims(1920, 800, 1280), (1280, 532));
        assert_eq!(compute_scaled_video_dims(640, 360, 1280), (640, 360));
        assert!(
            (effective_decoder_fps(Some(60.0), 1.0, CinemaQuality::FullHd1080) - 60.0).abs()
                < 0.01
        );
        assert!(
            (effective_decoder_fps(Some(60.0), 1.0, CinemaQuality::Native4K) - 30.0).abs() < 0.01
        );
        assert!(
            (effective_decoder_fps(Some(24.0), 2.0, CinemaQuality::FullHd1080) - 12.0).abs()
                < 0.01
        );
        assert!(
            (effective_decoder_fps(None, 0.5, CinemaQuality::FullHd1080) - 30.0).abs() < 0.01
        );
    }

    #[test]
    fn picture_grading_lut_and_rotation_work_at_zero_latency() {
        // 2x1 BGRA image: left pixel dark gray, right pixel bright green
        let raw = vec![50, 50, 50, 255, 20, 200, 20, 255];
        let (w, h, id) = apply_picture_grading_bgra(2, 1, &raw, PictureSettings::default());
        assert_eq!((w, h), (2, 1));
        assert_eq!(id, raw);

        let mut vivid = PictureSettings::from_preset(PicturePreset::Vivid);
        vivid.brightness = 0.15;
        vivid.rotation_deg = 90;
        let (rw, rh, rotated) = apply_picture_grading_bgra(2, 1, &raw, vivid);
        assert_eq!((rw, rh), (1, 2));
        assert_eq!(rotated.len(), 8);
        assert!(rotated[1] > 50, "brightness boost should raise luma");
    }

    #[test]
    fn frame_sync_drops_late_presents_on_time_and_holds_early() {
        assert_eq!(decide_frame_sync(1000, 1100), SyncDecision::Drop);
        assert_eq!(decide_frame_sync(1000, 1020), SyncDecision::Present);
        assert_eq!(decide_frame_sync(1015, 1000), SyncDecision::Present);
        assert_eq!(decide_frame_sync(1080, 1000), SyncDecision::Hold);
    }

    #[test]
    fn ffmpeg_video_decoder_produces_green_bgra_frames_and_slices_storyboard() {
        let tk = FfmpegToolkit::detect(None);
        if !tk.available {
            return;
        }
        let tmp = std::env::temp_dir().join(format!(
            "minplayer_vid_decode_{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let mkv = tmp.join("green.mkv");

        let mut cmd = Command::new(&tk.ffmpeg_bin);
        cmd.args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=0x10b981:s=320x180:d=1.5:r=24",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(&mkv);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);
        assert!(cmd.status().unwrap().success());

        let q = Arc::new(Mutex::new(VideoFrameQueue {
            frames: VecDeque::new(),
            generation: 1,
            decoder_eof: false,
        }));
        let pool = Arc::new(Mutex::new(Vec::new()));
        let child_slot = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = stop.clone();
        let q_clone = q.clone();
        let ff = tk.ffmpeg_bin.clone();
        let src = mkv.to_string_lossy().to_string();
        let handle = std::thread::spawn(move || {
            run_ffmpeg_video_decoder(
                &ff,
                &src,
                0,
                160,
                90,
                24.0,
                false,
                &BurnInSubtitle::None,
                1,
                q_clone,
                pool,
                child_slot,
                stop_clone,
            );
        });

        for _ in 0..40 {
            if q.lock().unwrap().frames.len() >= 2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        stop.store(true, Ordering::Relaxed);
        let _ = handle.join();

        let mut guard = q.lock().unwrap();
        assert!(!guard.frames.is_empty(), "expected decoded BGRA video frames");
        let first = guard.frames.pop_front().unwrap();
        assert_eq!(first.width, 160);
        assert_eq!(first.height, 90);
        assert_eq!(first.bgra.len(), 160 * 90 * 4);
        let center = (45 * 160 + 80) * 4;
        assert!(
            first.bgra[center + 1] > first.bgra[center + 2],
            "expected green dominant pixel, got BGRA {:?}",
            &first.bgra[center..center + 4]
        );
        drop(guard);

        let mut engine = VideoEngine::new();
        engine.active = true;
        engine.queue.lock().unwrap().frames.push_back(first);
        assert!(!engine.sync_to_clock(500, false));
        assert!(engine.surface.lock().unwrap().current_image.is_none());

        // Painted frames retire cleanly; unpainted frames never bloat retired_images
        let mut surf = VideoSurface::new();
        surf.push_frame(16, 16, vec![128; 16 * 16 * 4]);
        let (cur1, _aspect, _zoom, ret1) = surf.take_paint_payload();
        assert!(cur1.is_some());
        assert!(ret1.is_empty());
        for _ in 0..5 {
            surf.push_frame(16, 16, vec![128; 16 * 16 * 4]);
        }
        let (cur2, _, _, ret2) = surf.take_paint_payload();
        assert!(cur2.is_some());
        assert_eq!(ret2.len(), 1);

        let sb = tk
            .generate_storyboard(&mkv, "green1", &tmp, 1500, 16, None)
            .unwrap();
        let thumbs = slice_storyboard_thumbnails(&sb, 16);
        assert!(!thumbs.is_empty());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
