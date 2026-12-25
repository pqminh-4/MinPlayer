//! Native In-App Cinema Pro Video Engine (FFmpeg BGRA Pipe + Speed-Adaptive FPS + Pooled Buffers +
//! Audio Master Clock Sync + Zero-VRAM-Leak GPUI Canvas + Aspect Ratio + Screenshot + Storyboard Slicer).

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
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::thread::JoinHandle;
use std::time::Duration;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const MAX_BUFFERED_FRAMES: usize = 4;
/// Base target frame rate for FFmpeg video filter (`fps=30`).
/// When `speed > 1.0`, output FPS scales down (`30 / speed`) so pipe bandwidth stays <= 30 real FPS.
pub const VIDEO_TARGET_FPS: f32 = 30.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CinemaQuality {
    #[default]
    Hd720,
    FullHd1080,
}

impl CinemaQuality {
    pub const ALL: [Self; 2] = [Self::Hd720, Self::FullHd1080];

    pub const fn max_width(self) -> u32 {
        match self {
            Self::Hd720 => 1280,
            Self::FullHd1080 => 1920,
        }
    }

    pub const fn label(self, vi: bool) -> &'static str {
        match (self, vi) {
            (Self::Hd720, true) => "720p Mượt",
            (Self::Hd720, false) => "720p Smooth",
            (Self::FullHd1080, true) => "1080p Siêu nét",
            (Self::FullHd1080, false) => "1080p Crisp",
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

/// Computes adaptive FFmpeg CFR filter rate so playback speed > 1.0x never chokes pipe bandwidth.
pub fn effective_decoder_fps(speed: f32) -> f32 {
    let sp = speed.clamp(0.5, 2.0);
    if sp > 1.02 {
        (VIDEO_TARGET_FPS / sp).clamp(12.0, VIDEO_TARGET_FPS)
    } else {
        VIDEO_TARGET_FPS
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

/// Stateful GPUI video texture surface with guaranteed zero DirectX 11 VRAM leaks (`window.drop_image`).
pub struct VideoSurface {
    pub current_image: Option<Arc<RenderImage>>,
    pub aspect_ratio: f32,
    current_painted: bool,
    retired_images: Vec<Arc<RenderImage>>,
    last_snapshot: Option<(u32, u32, Vec<u8>)>,
}

impl VideoSurface {
    pub fn new() -> Self {
        Self {
            current_image: None,
            aspect_ratio: 16.0 / 9.0,
            current_painted: false,
            retired_images: Vec::new(),
            last_snapshot: None,
        }
    }

    pub fn clear(&mut self) {
        if let Some(old) = self.current_image.take()
            && self.current_painted
        {
            self.retired_images.push(old);
        }
        self.current_painted = false;
        self.last_snapshot = None;
    }

    pub fn push_frame(&mut self, width: u32, height: u32, bgra: Vec<u8>) {
        if width > 0 && height > 0 {
            self.aspect_ratio = width as f32 / height as f32;
        }
        self.last_snapshot = Some((width, height, bgra.clone()));
        if let Some(img) = bgra_to_render_image(width, height, bgra) {
            let was_painted = self.current_painted;
            self.current_painted = false;
            if let Some(prev) = self.current_image.replace(img)
                && was_painted
            {
                // Only images actually painted into GPUI's DX11 sprite atlas need `window.drop_image`.
                self.retired_images.push(prev);
            }
        }
    }

    pub fn take_paint_payload(&mut self) -> (Option<Arc<RenderImage>>, f32, Vec<Arc<RenderImage>>) {
        let retired = std::mem::take(&mut self.retired_images);
        if self.current_image.is_some() {
            self.current_painted = true;
        }
        (self.current_image.clone(), self.aspect_ratio, retired)
    }

    /// Saves the currently displayed Cinema frame as a PNG into `Pictures\MinPlayer`.
    pub fn save_screenshot_png(&self, title: &str) -> Result<PathBuf, String> {
        let Some((w, h, ref bgra)) = self.last_snapshot else {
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
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start(
        &mut self,
        ffmpeg_bin: &str,
        source: &str,
        start_ms: i64,
        src_w: u32,
        src_h: u32,
        quality: CinemaQuality,
        speed: f32,
    ) {
        self.stop();
        self.generation = self.generation.wrapping_add(1);
        let stream_gen = self.generation;
        let (out_w, out_h) = compute_scaled_video_dims(src_w, src_h, quality.max_width());
        let out_fps = effective_decoder_fps(speed);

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
        let ff_bin = ffmpeg_bin.to_string();
        let src = source.to_string();

        let handle = std::thread::Builder::new()
            .name("minplayer-video-decode".into())
            .spawn(move || {
                run_ffmpeg_video_decoder(
                    &ff_bin,
                    &src,
                    start_ms.max(0),
                    out_w,
                    out_h,
                    out_fps,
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
fn run_ffmpeg_video_decoder(
    ffmpeg_bin: &str,
    source: &str,
    start_ms: i64,
    out_w: u32,
    out_h: u32,
    fps: f32,
    generation: u64,
    queue: Arc<Mutex<VideoFrameQueue>>,
    free_buffers: Arc<Mutex<Vec<Vec<u8>>>>,
    child_slot: Arc<Mutex<Option<Child>>>,
    stop: Arc<AtomicBool>,
) {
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
    args.extend([
        "-i".into(),
        source.to_string(),
        "-map".into(),
        "0:V:0".into(),
        "-an".into(),
        "-sn".into(),
        "-vf".into(),
        format!("setpts=PTS-STARTPTS,fps={fps:.2},scale={out_w}:{out_h}:flags=bilinear"),
        "-pix_fmt".into(),
        "bgra".into(),
        "-f".into(),
        "rawvideo".into(),
        "pipe:1".into(),
    ]);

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
            std::thread::sleep(Duration::from_millis(6));
        }
        if stop.load(Ordering::Relaxed) {
            break;
        }

        // Recycle pre-allocated BGRA frame buffers to avoid 8 MB/frame allocator churn
        let mut buf = free_buffers
            .lock()
            .ok()
            .and_then(|mut pool| {
                pool.pop().filter(|v| v.len() == frame_bytes)
            })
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

/// Paints the live GPUI Cinema Pro video canvas respecting aspect ratio and freeing retired GPU images.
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
            let (current, src_aspect, retired) = match surface.lock() {
                Ok(mut guard) => guard.take_paint_payload(),
                Err(_) => (None, 16.0 / 9.0, Vec::new()),
            };
            for old in retired {
                let _ = window.drop_image(old);
            }

            let radii = Corners::all(px(corner_radius));
            window.paint_quad(fill(bounds, cinema_black).corner_radii(radii));

            if let Some(img) = current {
                let ox: f32 = bounds.origin.x.into();
                let oy: f32 = bounds.origin.y.into();
                let dest = if aspect_mode == CinemaAspectRatio::Fill {
                    bounds
                } else {
                    let target_aspect = match aspect_mode {
                        CinemaAspectRatio::Auto => src_aspect.max(0.1),
                        CinemaAspectRatio::Ratio16_9 => 16.0 / 9.0,
                        CinemaAspectRatio::Ratio4_3 => 4.0 / 3.0,
                        CinemaAspectRatio::Ratio21_9 => 21.0 / 9.0,
                        CinemaAspectRatio::Fill => bw / bh.max(1.0),
                    };
                    let container_aspect = bw / bh;
                    let (draw_w, draw_h) = if container_aspect > target_aspect {
                        (bh * target_aspect, bh)
                    } else {
                        (bw, bw / target_aspect.max(0.1))
                    };
                    Bounds::new(
                        point(px(ox + (bw - draw_w) * 0.5), px(oy + (bh - draw_h) * 0.5)),
                        size(px(draw_w), px(draw_h)),
                    )
                };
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
        assert_eq!(compute_scaled_video_dims(1920, 800, 1280), (1280, 532));
        assert_eq!(compute_scaled_video_dims(640, 360, 1280), (640, 360));
        assert!((effective_decoder_fps(1.0) - 30.0).abs() < 0.01);
        assert!((effective_decoder_fps(2.0) - 15.0).abs() < 0.01);
        assert!((effective_decoder_fps(0.5) - 30.0).abs() < 0.01);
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
            "color=c=0x10b981:s=320x180:d=1.5:r=10",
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
                VIDEO_TARGET_FPS,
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
        let (cur1, _aspect, ret1) = surf.take_paint_payload();
        assert!(cur1.is_some());
        assert!(ret1.is_empty());
        // Pushing 5 frames while unpainted only retires the single painted frame!
        for _ in 0..5 {
            surf.push_frame(16, 16, vec![128; 16 * 16 * 4]);
        }
        let (cur2, _, ret2) = surf.take_paint_payload();
        assert!(cur2.is_some());
        assert_eq!(ret2.len(), 1);

        let sb = tk
            .generate_storyboard(&mkv, "green1", &tmp, 1500, 6, None)
            .unwrap();
        let thumbs = slice_storyboard_thumbnails(&sb, 6);
        assert!(!thumbs.is_empty());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
