//! Aurora Visualizer v3.5 — Dual-Layer Hybrid Audiophile OLED Engine for GPUI DirectX 11.
//!
//! Architecture:
//! - `audio_tap`: Lock-minimal Windows WASAPI Loopback capture with device-change recovery
//! - `dsp`: 2048-pt Radix-2 Cooley-Tukey FFT, 64 perceptual log bins, gravity peak-hold, beat onset
//! - **Layer 1 (`hdr_buffer` + `styles_*`)**: Aspect-ratio-matched HDR Atmospheric Glow,
//!   Feedback Trails, Fluid Plasma Fire & Controlled Separable Bloom (never distorts 2:1!)
//! - **Layer 2 (`gpu_crisp`)**: 100% Native HiDPI DirectX 11 GPU Vector Overlay (`PathBuilder` +
//!   `paint_quad` + `linear_gradient`) + 512px 1:1 HiDPI Spinning Vinyl Disc (`Adaptive Detail`)
//! - `VjSurface`: Per-viewport stateful renderer with guaranteed zero-VRAM-leak `window.drop_image`

pub mod audio_tap;
pub mod config;
pub mod dsp;
pub mod gpu_crisp;
pub mod hdr_buffer;
pub mod palette;
pub mod styles_cosmic;
pub mod styles_radial;
pub mod styles_spectrum;
pub mod styles_waves;

pub use audio_tap::{AudioTap, TapStatus};
pub use config::{
    VISUALIZER_SETTINGS_KEY, VisualizerCategory, VisualizerConfig, VisualizerPalette,
    VisualizerPickerTab, VisualizerQuality, VisualizerStyle,
};
pub use dsp::{DspAnalyzer, DspSnapshot};
pub use hdr_buffer::VinylArtBuffer;
pub use palette::resolve_palette;

use gpu_crisp::{CrispFrameData, NormSpark, paint_crisp_gpu_layer};
use hdr_buffer::{HdrCanvas, render_crisp_vinyl_disc_bgra};
use minstudio_gpui::{
    AetherTheme, bgra_to_render_image,
    gpui_kit::{Corners, IntoElement, RenderImage, Styled, canvas, fill, px},
};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use styles_cosmic::{NebulaStar, TERRAIN_COLS, TERRAIN_ROWS, init_nebula_stars};
use styles_radial::ShockwaveRing;
use styles_spectrum::PulseSpark;

struct VjAnimState {
    sparks: Vec<PulseSpark>,
    shockwaves: Vec<ShockwaveRing>,
    stars: Vec<NebulaStar>,
    terrain_history: VecDeque<[f32; TERRAIN_COLS]>,
    terrain_scroll: f32,
    tunnel_phase: f32,
    vinyl_angle: f32,
}

impl Default for VjAnimState {
    fn default() -> Self {
        let mut terrain_history = VecDeque::with_capacity(TERRAIN_ROWS);
        for _ in 0..TERRAIN_ROWS {
            terrain_history.push_back([0.0; TERRAIN_COLS]);
        }
        Self {
            sparks: Vec::with_capacity(128),
            shockwaves: Vec::with_capacity(8),
            stars: init_nebula_stars(),
            terrain_history,
            terrain_scroll: 0.0,
            tunnel_phase: 0.0,
            vinyl_angle: 0.0,
        }
    }
}

/// Independent per-viewport Dual-Layer Hybrid surface (Main Stage & Mini-Player each own one).
pub struct VjSurface {
    canvas: HdrCanvas,
    anim: VjAnimState,
    last_style: VisualizerStyle,
    is_compact: bool,
    /// Last observed logical viewport dimensions + HiDPI scale factor `(width, height, scale_factor)`.
    viewport_hint: (f32, f32, f32),
    /// Layer 1: Aspect-matched HDR Atmospheric Glow / Bloom / Trails underlay.
    pub current_image: Option<Arc<RenderImage>>,
    /// Dedicated 1:1 HiDPI crisp rotating vinyl disc texture for `VisualizerStyle::VinylBloom`.
    vinyl_disc_image: Option<Arc<RenderImage>>,
    /// Layer 2: Synchronized frame data for Native HiDPI GPU Vector painting.
    crisp_data: Option<Arc<CrispFrameData>>,
    retired_images: Vec<Arc<RenderImage>>,
}

struct PaintPayload {
    underlay: Option<Arc<RenderImage>>,
    crisp: Option<Arc<CrispFrameData>>,
    retired: Vec<Arc<RenderImage>>,
}

impl VjSurface {
    pub fn new(width: u32, height: u32, is_compact: bool) -> Self {
        Self {
            canvas: HdrCanvas::new(width, height),
            anim: VjAnimState::default(),
            last_style: VisualizerStyle::Off,
            is_compact,
            viewport_hint: (width as f32, height as f32, 1.0),
            current_image: None,
            vinyl_disc_image: None,
            crisp_data: None,
            retired_images: Vec::new(),
        }
    }

    pub fn set_viewport_hint(&mut self, width: f32, height: f32, scale_factor: f32) {
        if width >= 32.0 && height >= 32.0 {
            self.viewport_hint = (width, height, scale_factor.clamp(1.0, 3.0));
        }
    }

    fn retire_image(&mut self, img: Arc<RenderImage>) {
        self.retired_images.push(img);
        if self.retired_images.len() > 12 {
            self.retired_images.drain(0..(self.retired_images.len() - 6));
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_frame(
        &mut self,
        cfg: &VisualizerConfig,
        dsp: &DspSnapshot,
        theme: &AetherTheme,
        dominant_hex: Option<&str>,
        accent_hex: Option<&str>,
        vinyl_art: Option<&VinylArtBuffer>,
        is_playing: bool,
        dt_secs: f32,
    ) {
        let dt = dt_secs.clamp(0.004, 0.05);

        // Resize Layer 1 underlay to match the ACTUAL viewport aspect ratio (Normal or Full Stage!)
        if !self.is_compact {
            let (vw, vh, _) = self.viewport_hint;
            let (tw, th) = cfg.quality.aspect_matched_dimensions(vw, vh);
            if self.canvas.width as u32 != tw || self.canvas.height as u32 != th {
                self.canvas.resize(tw, th);
            }
        } else {
            let (vw, vh, _) = self.viewport_hint;
            let aspect = (vw / vh.max(16.0)).clamp(1.5, 6.0);
            let tw = 320u32;
            let th = (((tw as f32 / aspect) / 8.0).round() as u32 * 8).clamp(64, 160);
            if self.canvas.width as u32 != tw || self.canvas.height as u32 != th {
                self.canvas.resize(tw, th);
            }
        }

        // Clear ghost trails & vinyl texture cleanly when switching styles
        if self.last_style != cfg.style {
            self.canvas.clear();
            self.anim.sparks.clear();
            self.anim.shockwaves.clear();
            if let Some(old_v) = self.vinyl_disc_image.take() {
                self.retire_image(old_v);
            }
            self.last_style = cfg.style;
        }

        if cfg.style == VisualizerStyle::Off {
            if let Some(old) = self.current_image.take() {
                self.retire_image(old);
            }
            if let Some(old_v) = self.vinyl_disc_image.take() {
                self.retire_image(old_v);
            }
            self.crisp_data = None;
            return;
        }

        // Smooth vinyl disc rotation
        let spin_rate = if is_playing {
            0.85 + dsp.bass * 0.45
        } else {
            0.12
        };
        self.anim.vinyl_angle =
            (self.anim.vinyl_angle + spin_rate * dt).rem_euclid(std::f32::consts::TAU);

        let pal = resolve_palette(cfg.palette, theme, dominant_hex, accent_hex);
        let trail = if theme.is_lite {
            cfg.trail_persistence * 0.35
        } else {
            cfg.trail_persistence
        };

        // ---- LAYER 1: HDR Atmospheric Glow, Trails & Fluid Volumetric Underlay ----
        match cfg.style {
            VisualizerStyle::PrismBars => {
                styles_spectrum::render_prism_bars(&mut self.canvas, dsp, &pal, trail, self.is_compact);
            }
            VisualizerStyle::MirrorPulse => {
                styles_spectrum::render_mirror_pulse(
                    &mut self.canvas,
                    dsp,
                    &pal,
                    &mut self.anim.sparks,
                    trail,
                    dt,
                    self.is_compact,
                );
            }
            VisualizerStyle::LedMatrix => {
                styles_spectrum::render_led_matrix(&mut self.canvas, dsp, &pal, trail, self.is_compact);
            }
            VisualizerStyle::AuroraSilk => {
                styles_waves::render_aurora_silk(&mut self.canvas, dsp, &pal, trail, self.is_compact);
            }
            VisualizerStyle::LiquidWave => {
                styles_waves::render_liquid_wave(&mut self.canvas, dsp, &pal, trail, self.is_compact);
            }
            VisualizerStyle::PlasmaFlame => {
                styles_waves::render_plasma_flame(&mut self.canvas, dsp, &pal, trail, self.is_compact);
            }
            VisualizerStyle::SolarHalo => {
                styles_radial::render_solar_halo(
                    &mut self.canvas,
                    dsp,
                    &pal,
                    &mut self.anim.shockwaves,
                    trail,
                    dt,
                    self.is_compact,
                );
            }
            VisualizerStyle::VinylBloom => {
                styles_radial::render_vinyl_bloom(
                    &mut self.canvas,
                    dsp,
                    &pal,
                    self.anim.vinyl_angle,
                    trail,
                    self.is_compact,
                );
            }
            VisualizerStyle::OrbitalRings => {
                styles_radial::render_orbital_rings(&mut self.canvas, dsp, &pal, trail, self.is_compact);
            }
            VisualizerStyle::NebulaParticles => {
                styles_cosmic::render_nebula_particles(
                    &mut self.canvas,
                    dsp,
                    &pal,
                    &mut self.anim.stars,
                    trail,
                    dt,
                    self.is_compact,
                );
            }
            VisualizerStyle::HyperTunnel => {
                styles_cosmic::render_hyper_tunnel(
                    &mut self.canvas,
                    dsp,
                    &pal,
                    &mut self.anim.tunnel_phase,
                    trail,
                    dt,
                    self.is_compact,
                );
            }
            VisualizerStyle::CyberTerrain => {
                styles_cosmic::render_cyber_terrain(
                    &mut self.canvas,
                    dsp,
                    &pal,
                    &mut self.anim.terrain_history,
                    &mut self.anim.terrain_scroll,
                    trail,
                    dt,
                    self.is_compact,
                );
            }
            VisualizerStyle::Off => return,
        }

        // Audiophile OLED balance: dial underlay gently back so Layer 2 HiDPI Vectors gleam razor-sharp
        let underlay_scale = match cfg.style {
            VisualizerStyle::PlasmaFlame => 0.88,
            VisualizerStyle::AuroraSilk => 0.72,
            VisualizerStyle::NebulaParticles => 0.74,
            VisualizerStyle::HyperTunnel | VisualizerStyle::OrbitalRings => 0.62,
            VisualizerStyle::CyberTerrain => 0.56,
            VisualizerStyle::PrismBars
            | VisualizerStyle::MirrorPulse
            | VisualizerStyle::LedMatrix
            | VisualizerStyle::LiquidWave
            | VisualizerStyle::SolarHalo
            | VisualizerStyle::VinylBloom => 0.58,
            VisualizerStyle::Off => 0.0,
        };

        // Read-only quarter-res separable bloom (Audiophile OLED controlled halo)
        let bloom_enabled = !theme.is_lite && cfg.bloom_intensity > 0.02;
        self.canvas.compute_bloom(bloom_enabled);
        let bloom_gain = if bloom_enabled {
            cfg.bloom_intensity * if self.is_compact { 0.72 } else { 0.92 }
        } else {
            0.0
        };

        let ambient_tint = pal.sample(0.28, dsp.time);
        let ca_strength = if theme.is_lite {
            0.0
        } else {
            (cfg.bloom_intensity * 0.75).clamp(0.0, 0.95)
        };
        let bgra = self.canvas.resolve_to_bgra(
            ambient_tint,
            dsp.beat_pulse,
            bloom_gain,
            underlay_scale,
            ca_strength,
        );

        if let Some(img) =
            bgra_to_render_image(self.canvas.width as u32, self.canvas.height as u32, bgra)
            && let Some(prev) = self.current_image.replace(img)
        {
            self.retire_image(prev);
        }

        // Dedicated 1:1 HiDPI Rotating Vinyl Disc (up to 512x512 native pixels — zero oval/blur!)
        if cfg.style == VisualizerStyle::VinylBloom {
            let (vw, vh, sf) = self.viewport_hint;
            let disc_diam_logical = vw.min(vh) * if self.is_compact { 0.60 } else { 0.56 };
            let target_px = (disc_diam_logical * sf).round().clamp(144.0, 512.0) as u32;
            let disc_bgra = render_crisp_vinyl_disc_bgra(
                target_px,
                self.anim.vinyl_angle,
                vinyl_art,
                &pal,
                dsp.time,
                dsp.beat_pulse,
            );
            if let Some(disc_img) = bgra_to_render_image(target_px, target_px, disc_bgra)
                && let Some(prev_disc) = self.vinyl_disc_image.replace(disc_img)
            {
                self.retire_image(prev_disc);
            }
        }

        // ---- LAYER 2 SNAPSHOT: Native HiDPI GPU Vector Data ----
        let inv_cw = 1.0 / (self.canvas.width.max(1) as f32);
        let inv_ch = 1.0 / (self.canvas.height.max(1) as f32);
        let sparks = if cfg.style == VisualizerStyle::MirrorPulse {
            self.anim
                .sparks
                .iter()
                .map(|sp| NormSpark {
                    nx: (sp.x * inv_cw).clamp(0.0, 1.0),
                    ny: (sp.y * inv_ch).clamp(0.0, 1.0),
                    life: sp.life,
                    color_t: sp.color_t,
                })
                .collect()
        } else {
            Vec::new()
        };

        let terrain_rows = if cfg.style == VisualizerStyle::CyberTerrain {
            self.anim.terrain_history.iter().copied().collect()
        } else {
            Vec::new()
        };

        let shockwaves = if cfg.style == VisualizerStyle::SolarHalo {
            self.anim.shockwaves.clone()
        } else {
            Vec::new()
        };

        let stars = if cfg.style == VisualizerStyle::NebulaParticles {
            self.anim.stars.clone()
        } else {
            Vec::new()
        };

        self.crisp_data = Some(Arc::new(CrispFrameData {
            style: cfg.style,
            palette: pal,
            dsp: dsp.clone(),
            vinyl_angle: self.anim.vinyl_angle,
            tunnel_phase: self.anim.tunnel_phase,
            terrain_scroll: self.anim.terrain_scroll,
            terrain_rows,
            shockwaves,
            stars,
            sparks,
            vinyl_disc: self.vinyl_disc_image.clone(),
            is_compact: self.is_compact,
        }));
    }

    fn take_paint_payload(&mut self, vw: f32, vh: f32, scale_factor: f32) -> PaintPayload {
        self.set_viewport_hint(vw, vh, scale_factor);
        let retired = std::mem::take(&mut self.retired_images);
        PaintPayload {
            underlay: self.current_image.clone(),
            crisp: self.crisp_data.clone(),
            retired,
        }
    }
}

/// Paints the Dual-Layer Hybrid Audiophile OLED Visualizer onto a GPUI `canvas`:
/// 1. Cleans up retired GPU atlas textures (`window.drop_image` -> 0 VRAM leaks)
/// 2. Layer 1: Aspect-ratio-matched HDR Atmospheric Glow / Bloom / Trails underlay
/// 3. Layer 2: 100% Native HiDPI DirectX 11 GPU Vector & Crisp 512px Vinyl Overlay
pub fn render_visualizer_canvas(
    surface: Arc<Mutex<VjSurface>>,
    corner_radius: f32,
) -> impl IntoElement {
    let obsidian_bg = minstudio_gpui::theme::hex_hsla(0x03050C, 1.0);
    canvas(
        |_bounds, _window, _cx| {},
        move |bounds, _state, window, _cx| {
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();
            if w < 8.0 || h < 8.0 {
                return;
            }
            let sf = window.scale_factor();
            let payload = match surface.lock() {
                Ok(mut guard) => guard.take_paint_payload(w, h, sf),
                Err(_) => PaintPayload {
                    underlay: None,
                    crisp: None,
                    retired: Vec::new(),
                },
            };
            // Reap previous frames from GPUI DirectX 11 sprite atlas (zero VRAM leak)
            for old in payload.retired {
                let _ = window.drop_image(old);
            }
            let radii = Corners::all(px(corner_radius));
            if let Some(img) = payload.underlay {
                let _ = window.paint_image(bounds, bounds, radii, img, 0, false);
            } else {
                window.paint_quad(fill(bounds, obsidian_bg).corner_radii(px(corner_radius)));
            }
            // Paint razor-sharp 100% Native HiDPI GPU Vector layer directly on top
            if let Some(ref data) = payload.crisp {
                paint_crisp_gpu_layer(bounds, data, window);
            }
        },
    )
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::*;
    use minstudio_gpui::{AppId, BackdropStatus, ThemeMode};

    #[test]
    fn aspect_matched_dimensions_preserve_viewport_ratio_on_full_stage() {
        let (w16, h16) = VisualizerQuality::Balanced.aspect_matched_dimensions(1920.0, 1080.0);
        let ratio = w16 as f32 / h16 as f32;
        assert!((ratio - (16.0 / 9.0)).abs() < 0.08, "expected ~1.77, got {ratio}");

        let (w_wide, h_wide) = VisualizerQuality::Ultra.aspect_matched_dimensions(1200.0, 360.0);
        let wide_ratio = w_wide as f32 / h_wide as f32;
        assert!(wide_ratio > 2.8, "wide music strip should keep wide aspect, got {wide_ratio}");
        assert_eq!(w_wide % 8, 0);
        assert_eq!(h_wide % 8, 0);
    }

    #[test]
    fn crisp_512px_vinyl_disc_renders_clean_alpha_and_art() {
        let theme = AetherTheme::resolve(
            AppId::MinPlayer,
            ThemeMode::VisionGlass,
            None,
            BackdropStatus::Disabled,
        );
        let pal = resolve_palette(VisualizerPalette::Borealis, &theme, None, None);
        let art = VinylArtBuffer {
            width: 128,
            height: 128,
            rgba: vec![210u8; 128 * 128 * 4],
        };
        let bgra = render_crisp_vinyl_disc_bgra(384, 0.7, Some(&art), &pal, 1.2, 0.5);
        assert_eq!(bgra.len(), 384 * 384 * 4);
        // Corner pixel outside disc must be fully transparent (alpha = 0)
        assert_eq!(bgra[3], 0);
        // Mid-label pixel inside disc must be fully opaque and bright
        let mid_off = (192 * 384 + 240) * 4;
        assert_eq!(bgra[mid_off + 3], 255);
        assert!(bgra[mid_off] > 120);
    }

    #[test]
    fn all_12_styles_render_dual_layer_hdr_and_crisp_data() {
        let theme = AetherTheme::resolve(
            AppId::MinPlayer,
            ThemeMode::VisionGlass,
            None,
            BackdropStatus::Disabled,
        );
        let tap = AudioTap::new_passive();
        let mut dsp = DspAnalyzer::new();
        let eq = [2.0; 10];
        let mut cfg = VisualizerConfig::default();

        let mut main_surf = VjSurface::new(640, 360, false);
        main_surf.set_viewport_hint(1440.0, 810.0, 1.5);
        let mut mini_surf = VjSurface::new(320, 96, true);
        mini_surf.set_viewport_hint(420.0, 74.0, 1.5);

        let art = VinylArtBuffer {
            width: 64,
            height: 64,
            rgba: vec![200u8; 64 * 64 * 4],
        };

        for style in VisualizerStyle::ALL_ACTIVE {
            cfg.style = style;
            cfg.quality = VisualizerQuality::Balanced;
            for frame_i in 0..6 {
                let mut l2 = vec![0.0f32; 4096];
                let mut r2 = vec![0.0f32; 4096];
                let phase = frame_i as f32 * 0.25;
                let kick = if frame_i == 3 { 0.88 } else { 0.30 };
                for i in 0..4096 {
                    let t = i as f32 / 48_000.0 + phase;
                    l2[i] = (std::f32::consts::TAU * 68.0 * t).sin() * kick
                        + (std::f32::consts::TAU * 440.0 * t).sin() * 0.28;
                    r2[i] = (std::f32::consts::TAU * 68.0 * t + 0.2).sin() * kick
                        + (std::f32::consts::TAU * 880.0 * t).sin() * 0.25;
                }
                tap.push_samples(&l2, &r2, 48_000);
                dsp.update(&tap, true, &eq, &cfg, 0.016);
                main_surf.update_frame(
                    &cfg,
                    &dsp.snapshot,
                    &theme,
                    Some("#2dd4bf"),
                    Some("#38bdf8"),
                    Some(&art),
                    true,
                    0.016,
                );
            }
            let img = main_surf
                .current_image
                .as_ref()
                .expect("underlay image produced");
            let bytes = img.as_bytes(0).expect("bgra bytes");
            let max_luma = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| p[0].max(p[1]).max(p[2]))
                .max()
                .unwrap_or(0);
            assert!(
                max_luma > 30,
                "style {:?} underlay produced near-black frame (max_luma={})",
                style,
                max_luma
            );
            let crisp = main_surf.crisp_data.as_ref().expect("crisp GPU data produced");
            assert_eq!(crisp.style, style);
            if style == VisualizerStyle::VinylBloom {
                assert!(crisp.vinyl_disc.is_some(), "VinylBloom must attach 1:1 HiDPI vinyl disc");
            }

            mini_surf.update_frame(
                &cfg,
                &dsp.snapshot,
                &theme,
                Some("#2dd4bf"),
                Some("#38bdf8"),
                Some(&art),
                true,
                0.016,
            );
            assert!(mini_surf.current_image.is_some());
            assert!(mini_surf.crisp_data.is_some());
        }

        // Verify Off clears all textures and crisp layer cleanly
        cfg.style = VisualizerStyle::Off;
        main_surf.update_frame(&cfg, &dsp.snapshot, &theme, None, None, None, true, 0.016);
        assert!(main_surf.current_image.is_none());
        assert!(main_surf.crisp_data.is_none());
    }
}
