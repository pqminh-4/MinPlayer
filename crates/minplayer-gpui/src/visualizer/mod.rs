//! Aurora Visualizer v3 — Shader/VJ HDR Bloom + Real-Time WASAPI 2048-pt FFT Engine for GPUI.
//!
//! Architecture:
//! - `audio_tap`: Lock-minimal Windows WASAPI Loopback capture with device-change recovery
//! - `dsp`: 2048-pt Radix-2 Cooley-Tukey FFT, 64 perceptual log bins, gravity peak-hold, beat onset
//! - `hdr_buffer`: Planar f32 HDR canvas, feedback warp trails, 1/4-res separable Bloom, ACES LUT
//! - `styles_*`: 12 flagship Shader/VJ styles across 4 categories + Off + Auto-Cycle
//! - `VjSurface`: Per-viewport stateful renderer with guaranteed zero-VRAM-leak `window.drop_image`

pub mod audio_tap;
pub mod config;
pub mod dsp;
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

use hdr_buffer::HdrCanvas;
use minstudio_gpui::{
    AetherTheme, bgra_to_render_image,
    gpui_kit::{
        Corners, IntoElement, RenderImage, Styled, canvas, fill, px,
    },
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

/// Independent per-viewport HDR Shader/VJ surface (Main Stage and Mini-Player each own one).
pub struct VjSurface {
    canvas: HdrCanvas,
    anim: VjAnimState,
    last_style: VisualizerStyle,
    is_compact: bool,
    pub current_image: Option<Arc<RenderImage>>,
    current_painted: bool,
    retired_images: Vec<Arc<RenderImage>>,
}

impl VjSurface {
    pub fn new(width: u32, height: u32, is_compact: bool) -> Self {
        Self {
            canvas: HdrCanvas::new(width, height),
            anim: VjAnimState::default(),
            last_style: VisualizerStyle::Off,
            is_compact,
            current_image: None,
            current_painted: false,
            retired_images: Vec::new(),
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

        // Resize dynamically if quality preset changed (main surface only)
        if !self.is_compact {
            let (tw, th) = cfg.quality.dimensions();
            if self.canvas.width as u32 != tw || self.canvas.height as u32 != th {
                self.canvas.resize(tw, th);
            }
        }

        // Clear ghost trails cleanly when switching styles
        if self.last_style != cfg.style {
            self.canvas.clear();
            self.anim.sparks.clear();
            self.anim.shockwaves.clear();
            self.last_style = cfg.style;
        }

        if cfg.style == VisualizerStyle::Off {
            if let Some(old) = self.current_image.take()
                && self.current_painted
            {
                self.retired_images.push(old);
            }
            self.current_painted = false;
            return;
        }

        // Smooth vinyl disc rotation (spins steadily when playing, coasts slowly when idle)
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
                    vinyl_art,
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

        // Read-only quarter-res separable bloom (respects OpticalLite mode, never causes trail blowout)
        let bloom_enabled = !theme.is_lite && cfg.bloom_intensity > 0.02;
        self.canvas.compute_bloom(bloom_enabled);
        let bloom_gain = if bloom_enabled {
            cfg.bloom_intensity * if self.is_compact { 0.85 } else { 1.15 }
        } else {
            0.0
        };

        let ambient_tint = pal.sample(0.28, dsp.time);
        let ca_strength = if theme.is_lite {
            0.0
        } else {
            cfg.bloom_intensity.clamp(0.0, 1.2)
        };
        let bgra = self
            .canvas
            .resolve_to_bgra(ambient_tint, dsp.beat_pulse, bloom_gain, ca_strength);

        if let Some(img) = bgra_to_render_image(self.canvas.width as u32, self.canvas.height as u32, bgra) {
            let was_painted = self.current_painted;
            self.current_painted = false;
            if let Some(prev) = self.current_image.replace(img)
                && was_painted
            {
                // Only images actually painted into GPUI's DX11 sprite atlas need `window.drop_image`.
                // Never drain painted images without `drop_image` (eliminates hidden/minimized VRAM leaks).
                self.retired_images.push(prev);
            }
        }
    }

    pub fn take_paint_payload(&mut self) -> (Option<Arc<RenderImage>>, Vec<Arc<RenderImage>>) {
        let retired = std::mem::take(&mut self.retired_images);
        if self.current_image.is_some() {
            self.current_painted = true;
        }
        (self.current_image.clone(), retired)
    }
}

/// Paints the live HDR Shader/VJ `VjSurface` onto a GPUI `canvas` with guaranteed GPU atlas cleanup.
pub fn render_visualizer_canvas(
    surface: Arc<Mutex<VjSurface>>,
    corner_radius: f32,
) -> impl IntoElement {
    let obsidian_bg = minstudio_gpui::theme::hex_hsla(0x050812, 1.0);
    canvas(
        |_bounds, _window, _cx| {},
        move |bounds, _state, window, _cx| {
            let w: f32 = bounds.size.width.into();
            let h: f32 = bounds.size.height.into();
            if w < 8.0 || h < 8.0 {
                return;
            }
            let (current, retired) = match surface.lock() {
                Ok(mut guard) => guard.take_paint_payload(),
                Err(_) => (None, Vec::new()),
            };
            // Reap previous frames from GPUI DirectX 11 sprite atlas (zero VRAM leak)
            for old in retired {
                let _ = window.drop_image(old);
            }
            let radii = Corners::all(px(corner_radius));
            if let Some(img) = current {
                let _ = window.paint_image(bounds, bounds, radii, img, 0, false);
            } else {
                window.paint_quad(fill(bounds, obsidian_bg).corner_radii(px(corner_radius)));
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
    fn all_12_styles_render_non_black_hdr_frames_main_and_mini() {
        let theme = AetherTheme::resolve(
            AppId::MinPlayer,
            ThemeMode::VisionGlass,
            None,
            BackdropStatus::Disabled,
        );
        let tap = AudioTap::new_passive();
        let mut l = vec![0.0f32; 4096];
        let mut r = vec![0.0f32; 4096];
        for i in 0..4096 {
            let t = i as f32 / 48_000.0;
            l[i] = (std::f32::consts::TAU * 110.0 * t).sin() * 0.5
                + (std::f32::consts::TAU * 660.0 * t).sin() * 0.35;
            r[i] = (std::f32::consts::TAU * 110.0 * t + 0.4).sin() * 0.5
                + (std::f32::consts::TAU * 1200.0 * t).sin() * 0.3;
        }
        tap.push_samples(&l, &r, 48_000);

        let mut dsp = DspAnalyzer::new();
        let eq = [2.0; 10];
        let mut cfg = VisualizerConfig::default();
        for _ in 0..8 {
            dsp.update(&tap, true, &eq, &cfg, 0.016);
        }

        let mut main_surf = VjSurface::new(640, 320, false);
        let mut mini_surf = VjSurface::new(240, 72, true);
        // Synthetic vivid album cover gradient for VinylBloom test preview
        let mut art_rgba = vec![0u8; 64 * 64 * 4];
        for y in 0..64usize {
            for x in 0..64usize {
                let off = (y * 64 + x) * 4;
                art_rgba[off] = (30 + x * 3).min(255) as u8;
                art_rgba[off + 1] = (180usize.saturating_sub(y * 2) + x).min(255) as u8;
                art_rgba[off + 2] = (220usize.saturating_sub(x * 2) + y).min(255) as u8;
                art_rgba[off + 3] = 255;
            }
        }
        let art = VinylArtBuffer {
            width: 64,
            height: 64,
            rgba: art_rgba,
        };

        let preview_dir = std::env::var("MINPLAYER_VIZ_PREVIEW_DIR").ok();
        let mut sheet = preview_dir
            .as_ref()
            .map(|_| image::RgbaImage::new(640 * 3, 320 * 4));

        for (style_idx, style) in VisualizerStyle::ALL_ACTIVE.into_iter().enumerate() {
            cfg.style = style;
            cfg.quality = VisualizerQuality::Balanced;
            cfg.palette = match style {
                VisualizerStyle::CyberTerrain => VisualizerPalette::Synthwave,
                VisualizerStyle::PlasmaFlame => VisualizerPalette::Sunset,
                VisualizerStyle::HyperTunnel => VisualizerPalette::Neon,
                _ => VisualizerPalette::Borealis,
            };
            // Run 14 frames so feedback trails, particles, shockwaves & 3D terrain populate richly
            for frame_i in 0..14 {
                let mut l2 = vec![0.0f32; 4096];
                let mut r2 = vec![0.0f32; 4096];
                let phase = frame_i as f32 * 0.25;
                let kick = if frame_i == 6 || frame_i == 11 { 0.85 } else { 0.28 };
                for i in 0..4096 {
                    let t = i as f32 / 48_000.0 + phase;
                    l2[i] = (std::f32::consts::TAU * 68.0 * t).sin() * kick
                        + (std::f32::consts::TAU * 220.0 * t).sin() * 0.32
                        + (std::f32::consts::TAU * 880.0 * t).sin() * 0.24
                        + (std::f32::consts::TAU * 3400.0 * t).sin() * 0.16;
                    r2[i] = (std::f32::consts::TAU * 68.0 * t + 0.2).sin() * kick
                        + (std::f32::consts::TAU * 310.0 * t).sin() * 0.30
                        + (std::f32::consts::TAU * 1320.0 * t).sin() * 0.22
                        + (std::f32::consts::TAU * 4200.0 * t).sin() * 0.14;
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
                .expect("main frame image produced");
            let bytes = img.as_bytes(0).expect("bgra bytes");
            let max_luma = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| p[0].max(p[1]).max(p[2]))
                .max()
                .unwrap_or(0);
            assert!(
                max_luma > 40,
                "style {:?} produced near-black frame (max_luma={})",
                style,
                max_luma
            );

            if let Some(ref mut canvas_sheet) = sheet {
                let col_i = (style_idx % 3) as u32;
                let row_i = (style_idx / 3) as u32;
                for py in 0..320u32 {
                    for px_i in 0..640u32 {
                        let off = ((py * 640 + px_i) * 4) as usize;
                        // BGRA -> RGBA for PNG export
                        canvas_sheet.put_pixel(
                            col_i * 640 + px_i,
                            row_i * 320 + py,
                            image::Rgba([bytes[off + 2], bytes[off + 1], bytes[off], 255]),
                        );
                    }
                }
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
        }

        if let (Some(dir), Some(canvas_sheet)) = (preview_dir, sheet) {
            let _ = std::fs::create_dir_all(&dir);
            let out_path = std::path::Path::new(&dir).join("aurora_v3_12_styles_sheet.png");
            canvas_sheet.save(&out_path).expect("save contact sheet");
        }

        // Verify Off clears current image cleanly
        cfg.style = VisualizerStyle::Off;
        main_surf.update_frame(&cfg, &dsp.snapshot, &theme, None, None, None, true, 0.016);
        assert!(main_surf.current_image.is_none());
    }
}
