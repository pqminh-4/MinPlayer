//! High-Dynamic-Range (HDR) Planar RGB Pixel-Buffer Renderer for Shader/VJ Visuals.
//!
//! Features:
//! - Zero-allocation per-frame planar f32 RGB framebuffer (`r`, `g`, `b`)
//! - Persistent motion feedback trails (`RadialZoom`, `RiseTurbulence`, `Fade`)
//! - Additive HDR light primitives (anti-aliased glowing lasers, inverse-square glow orbs,
//!   crystal gradient bars, smooth vertical aurora curtains, rotating album-art vinyl disc)
//! - Quarter-resolution separable 2-pass Gaussian-approximated Bloom
//! - Obsidian Glass radial stage vignette, beat chromatic micro-split & precomputed ACES+sRGB LUT

use super::palette::{ResolvedPalette, Rgb3, lerp_rgb};
use std::f32::consts::TAU;
use std::sync::OnceLock;

const LUT_SIZE: usize = 2048;
const LUT_MAX_HDR: f32 = 8.0;

fn aces_srgb_lut() -> &'static [u8; LUT_SIZE] {
    static LUT: OnceLock<[u8; LUT_SIZE]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut table = [0u8; LUT_SIZE];
        for (i, slot) in table.iter_mut().enumerate() {
            let x = (i as f32 / (LUT_SIZE - 1) as f32) * LUT_MAX_HDR;
            // Narkowicz ACES Filmic Tone Mapping
            let mapped = ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0);
            // Exact sRGB electro-optical transfer
            let srgb = if mapped <= 0.003_130_8 {
                mapped * 12.92
            } else {
                1.055 * mapped.powf(1.0 / 2.4) - 0.055
            };
            *slot = (srgb.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
        table
    })
}

#[inline]
fn tonemap_to_u8(hdr: f32, lut: &[u8; LUT_SIZE]) -> u8 {
    if !hdr.is_finite() || hdr <= 0.0 {
        return 0;
    }
    let idx = ((hdr * ((LUT_SIZE - 1) as f32 / LUT_MAX_HDR)) as usize).min(LUT_SIZE - 1);
    lut[idx]
}

#[derive(Debug, Clone, Copy)]
pub enum WarpMode {
    None,
    RadialZoom {
        zoom: f32,
        swirl: f32,
    },
    RiseTurbulence {
        rise_px: f32,
        sway_px: f32,
        phase: f32,
    },
}

/// Decoded square album art buffer (RGBA8) ready for real-time rotating Vinyl Bloom sampling.
#[derive(Clone)]
pub struct VinylArtBuffer {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub struct HdrCanvas {
    pub width: usize,
    pub height: usize,
    pub r: Vec<f32>,
    pub g: Vec<f32>,
    pub b: Vec<f32>,
    sr: Vec<f32>,
    sg: Vec<f32>,
    sb: Vec<f32>,

    // Quarter-resolution bloom buffers
    bw: usize,
    bh: usize,
    br: Vec<f32>,
    bg: Vec<f32>,
    bb: Vec<f32>,
    btr: Vec<f32>,
    btg: Vec<f32>,
    btb: Vec<f32>,

    // Precomputed radial obsidian vignette factor per pixel
    vignette: Vec<f32>,
}

impl HdrCanvas {
    pub fn new(width: u32, height: u32) -> Self {
        let mut c = Self {
            width: 0,
            height: 0,
            r: Vec::new(),
            g: Vec::new(),
            b: Vec::new(),
            sr: Vec::new(),
            sg: Vec::new(),
            sb: Vec::new(),
            bw: 0,
            bh: 0,
            br: Vec::new(),
            bg: Vec::new(),
            bb: Vec::new(),
            btr: Vec::new(),
            btg: Vec::new(),
            btb: Vec::new(),
            vignette: Vec::new(),
        };
        c.resize(width, height);
        c
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let w = (width as usize).max(32);
        let h = (height as usize).max(32);
        if self.width == w && self.height == h {
            return;
        }
        self.width = w;
        self.height = h;
        let len = w * h;
        self.r = vec![0.0; len];
        self.g = vec![0.0; len];
        self.b = vec![0.0; len];
        self.sr = vec![0.0; len];
        self.sg = vec![0.0; len];
        self.sb = vec![0.0; len];

        self.bw = (w / 4).max(16);
        self.bh = (h / 4).max(12);
        let blen = self.bw * self.bh;
        self.br = vec![0.0; blen];
        self.bg = vec![0.0; blen];
        self.bb = vec![0.0; blen];
        self.btr = vec![0.0; blen];
        self.btg = vec![0.0; blen];
        self.btb = vec![0.0; blen];

        // Precompute smooth radial obsidian glass stage vignette
        self.vignette = vec![1.0; len];
        let inv_hw = 2.0 / w as f32;
        let inv_hh = 2.0 / h as f32;
        for y in 0..h {
            let ny = y as f32 * inv_hh - 1.0;
            let row = y * w;
            for x in 0..w {
                let nx = x as f32 * inv_hw - 1.0;
                let d2 = nx * nx * 0.72 + ny * ny * 0.92;
                self.vignette[row + x] = (1.0 - d2 * 0.34).clamp(0.42, 1.0);
            }
        }
    }

    pub fn clear(&mut self) {
        self.r.fill(0.0);
        self.g.fill(0.0);
        self.b.fill(0.0);
    }

    /// Applies persistent trail decay with optional VJ spatial feedback warp.
    pub fn fade_and_warp(&mut self, decay: f32, warp: WarpMode) {
        let decay = decay.clamp(0.0, 0.95);
        if decay <= 0.005 {
            self.clear();
            return;
        }
        let w = self.width;
        let h = self.height;

        match warp {
            WarpMode::None => {
                for i in 0..w * h {
                    self.r[i] *= decay;
                    self.g[i] *= decay;
                    self.b[i] *= decay;
                }
            }
            WarpMode::RadialZoom { zoom, swirl } => {
                let cx = w as f32 * 0.5;
                let cy = h as f32 * 0.5;
                let inv_z = 1.0 / zoom.max(0.85);
                let cos_s = swirl.cos();
                let sin_s = swirl.sin();
                let max_x = (w - 2) as f32;
                let max_y = (h - 2) as f32;

                for y in 0..h {
                    let dy = (y as f32 - cy) * inv_z;
                    let row = y * w;
                    for x in 0..w {
                        let dx = (x as f32 - cx) * inv_z;
                        let sx = cx + dx * cos_s - dy * sin_s;
                        let sy = cy + dx * sin_s + dy * cos_s;
                        if sx >= 0.0 && sx <= max_x && sy >= 0.0 && sy <= max_y {
                            let (r, g, b) = self.sample_bilinear(sx, sy);
                            self.sr[row + x] = r * decay;
                            self.sg[row + x] = g * decay;
                            self.sb[row + x] = b * decay;
                        } else {
                            self.sr[row + x] = 0.0;
                            self.sg[row + x] = 0.0;
                            self.sb[row + x] = 0.0;
                        }
                    }
                }
                std::mem::swap(&mut self.r, &mut self.sr);
                std::mem::swap(&mut self.g, &mut self.sg);
                std::mem::swap(&mut self.b, &mut self.sb);
            }
            WarpMode::RiseTurbulence {
                rise_px,
                sway_px,
                phase,
            } => {
                let max_x = (w - 2) as f32;
                let max_y = (h - 2) as f32;
                for y in 0..h {
                    let row = y * w;
                    let ny = y as f32 / h as f32;
                    let row_sway = (ny * 10.5 + phase * 2.2).sin() * sway_px;
                    let sy = y as f32 + rise_px;
                    if sy < 0.0 || sy > max_y {
                        for x in 0..w {
                            self.sr[row + x] = 0.0;
                            self.sg[row + x] = 0.0;
                            self.sb[row + x] = 0.0;
                        }
                        continue;
                    }
                    for x in 0..w {
                        let nx = x as f32 / w as f32;
                        let sx = (x as f32
                            + row_sway
                            + (nx * 14.0 - phase * 1.7 + ny * 4.0).cos() * sway_px * 0.55)
                            .clamp(0.0, max_x);
                        let (r, g, b) = self.sample_bilinear(sx, sy);
                        // Slight vertical fade near top edge so flames/aurora dissolve cleanly
                        let top_fade = (ny * 3.5).clamp(0.65, 1.0);
                        let d = decay * top_fade;
                        self.sr[row + x] = r * d;
                        self.sg[row + x] = g * d;
                        self.sb[row + x] = b * d;
                    }
                }
                std::mem::swap(&mut self.r, &mut self.sr);
                std::mem::swap(&mut self.g, &mut self.sg);
                std::mem::swap(&mut self.b, &mut self.sb);
            }
        }
    }

    #[inline]
    fn sample_bilinear(&self, x: f32, y: f32) -> (f32, f32, f32) {
        let x0 = x as usize;
        let y0 = y as usize;
        let fx = x - x0 as f32;
        let fy = y - y0 as f32;
        let w = self.width;
        let i00 = y0 * w + x0;
        let i10 = i00 + 1;
        let i01 = i00 + w;
        let i11 = i01 + 1;

        let w00 = (1.0 - fx) * (1.0 - fy);
        let w10 = fx * (1.0 - fy);
        let w01 = (1.0 - fx) * fy;
        let w11 = fx * fy;

        (
            self.r[i00] * w00 + self.r[i10] * w10 + self.r[i01] * w01 + self.r[i11] * w11,
            self.g[i00] * w00 + self.g[i10] * w10 + self.g[i01] * w01 + self.g[i11] * w11,
            self.b[i00] * w00 + self.b[i10] * w10 + self.b[i01] * w01 + self.b[i11] * w11,
        )
    }

    /// Adds a luminous soft orb with incandescent core and smooth inverse-square halo falloff.
    pub fn add_glow_dot(&mut self, cx: f32, cy: f32, radius: f32, rgb: Rgb3, core_boost: f32) {
        let rad = radius.max(1.0);
        let x0 = ((cx - rad).floor() as i32).max(0);
        let x1 = ((cx + rad).ceil() as i32).min(self.width as i32 - 1);
        let y0 = ((cy - rad).floor() as i32).max(0);
        let y1 = ((cy + rad).ceil() as i32).min(self.height as i32 - 1);
        if x0 > x1 || y0 > y1 {
            return;
        }
        let inv_r2 = 1.0 / (rad * rad);
        let w = self.width;
        for y in y0..=y1 {
            let dy = y as f32 + 0.5 - cy;
            let dy2 = dy * dy;
            let row = y as usize * w;
            for x in x0..=x1 {
                let dx = x as f32 + 0.5 - cx;
                let d2 = (dx * dx + dy2) * inv_r2;
                if d2 < 1.0 {
                    let t = 1.0 - d2;
                    let halo = t * t * t;
                    let core = (1.0 - (d2 * 4.0).min(1.0)).powi(2) * core_boost;
                    let idx = row + x as usize;
                    self.r[idx] += rgb[0] * halo + core;
                    self.g[idx] += rgb[1] * halo + core;
                    self.b[idx] += rgb[2] * halo + core;
                }
            }
        }
    }

    /// Draws an anti-aliased HDR laser segment with soft Gaussian-like beam falloff.
    pub fn add_aa_segment(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        half_width: f32,
        rgb: Rgb3,
    ) {
        let hw = half_width.max(0.8);
        let pad = hw + 1.2;
        let min_x = (x0.min(x1) - pad).floor() as i32;
        let max_x = (x0.max(x1) + pad).ceil() as i32;
        let min_y = (y0.min(y1) - pad).floor() as i32;
        let max_y = (y0.max(y1) + pad).ceil() as i32;

        let bx0 = min_x.max(0);
        let bx1 = max_x.min(self.width as i32 - 1);
        let by0 = min_y.max(0);
        let by1 = max_y.min(self.height as i32 - 1);
        if bx0 > bx1 || by0 > by1 {
            return;
        }

        let vx = x1 - x0;
        let vy = y1 - y0;
        let len2 = (vx * vx + vy * vy).max(1e-5);
        let inv_len2 = 1.0 / len2;
        let inv_hw = 1.0 / hw;
        let w = self.width;

        for y in by0..=by1 {
            let py = y as f32 + 0.5 - y0;
            let row = y as usize * w;
            for x in bx0..=bx1 {
                let px = x as f32 + 0.5 - x0;
                let t = ((px * vx + py * vy) * inv_len2).clamp(0.0, 1.0);
                let dx = px - vx * t;
                let dy = py - vy * t;
                let dist = (dx * dx + dy * dy).sqrt() * inv_hw;
                if dist < 1.0 {
                    let s = 1.0 - dist;
                    let energy = s * s;
                    let idx = row + x as usize;
                    self.r[idx] += rgb[0] * energy;
                    self.g[idx] += rgb[1] * energy;
                    self.b[idx] += rgb[2] * energy;
                }
            }
        }
    }

    /// Draws a glossy rounded vertical HDR bar with 2-stop vertical gradient and luminous center spine.
    #[allow(clippy::too_many_arguments)]
    pub fn add_crystal_bar(
        &mut self,
        x_left: f32,
        y_top: f32,
        width: f32,
        height: f32,
        col_bottom: Rgb3,
        col_top: Rgb3,
        spine_boost: f32,
    ) {
        if width <= 0.5 || height <= 0.5 {
            return;
        }
        let x_right = x_left + width;
        let y_bot = y_top + height;
        let bx0 = (x_left.floor() as i32).max(0);
        let bx1 = (x_right.ceil() as i32).min(self.width as i32 - 1);
        let by0 = (y_top.floor() as i32).max(0);
        let by1 = (y_bot.ceil() as i32).min(self.height as i32 - 1);
        if bx0 > bx1 || by0 > by1 {
            return;
        }

        let cx = x_left + width * 0.5;
        let half_w = (width * 0.5).max(0.5);
        let cap_r = half_w.min(height * 0.45);
        let inv_h = 1.0 / height.max(1.0);
        let w = self.width;

        for y in by0..=by1 {
            let fy = y as f32 + 0.5;
            let v_t = ((y_bot - fy) * inv_h).clamp(0.0, 1.0);
            let grad = lerp_rgb(col_bottom, col_top, v_t);
            let crown = if fy - y_top < 3.5 {
                (1.0 - (fy - y_top).max(0.0) / 3.5) * 0.35
            } else {
                0.0
            };

            let row = y as usize * w;
            for x in bx0..=bx1 {
                let fx = x as f32 + 0.5;
                let dx = (fx - cx).abs();
                // Rounded top & bottom corners via capsule-box SDF
                let edge_cov = if fy < y_top + cap_r {
                    let dy = (y_top + cap_r) - fy;
                    let qx = (dx - (half_w - cap_r)).max(0.0);
                    let d = (qx * qx + dy * dy).sqrt() - cap_r;
                    (0.75 - d).clamp(0.0, 1.0)
                } else if fy > y_bot - cap_r {
                    let dy = fy - (y_bot - cap_r);
                    let qx = (dx - (half_w - cap_r)).max(0.0);
                    let d = (qx * qx + dy * dy).sqrt() - cap_r;
                    (0.75 - d).clamp(0.0, 1.0)
                } else {
                    (half_w + 0.5 - dx).clamp(0.0, 1.0)
                };

                if edge_cov > 0.01 {
                    // Subtle glassy inner center highlight
                    let center_glow = (1.0 - (dx / half_w).min(1.0)).powi(2) * spine_boost;
                    let idx = row + x as usize;
                    self.r[idx] += (grad[0] + center_glow + crown) * edge_cov;
                    self.g[idx] += (grad[1] + center_glow + crown) * edge_cov;
                    self.b[idx] += (grad[2] + center_glow + crown) * edge_cov;
                }
            }
        }
    }

    /// Adds a smooth vertical luminous aurora curtain strip at column `x`.
    pub fn add_aurora_column(
        &mut self,
        x: usize,
        y_top: f32,
        y_bot: f32,
        col_top: Rgb3,
        col_bot: Rgb3,
        ridge_intensity: f32,
    ) {
        if x >= self.width || y_bot <= y_top + 0.5 {
            return;
        }
        let y0 = (y_top.floor() as i32).max(0) as usize;
        let y1 = (y_bot.ceil() as i32).min(self.height as i32 - 1) as usize;
        let span = (y_bot - y_top).max(1.0);
        let inv_span = 1.0 / span;
        let w = self.width;

        for y in y0..=y1 {
            let t = ((y as f32 - y_top) * inv_span).clamp(0.0, 1.0);
            // Smooth top edge ridge + velvety fading lower curtain
            let falloff = (1.0 - t).powf(1.55);
            let ridge = (-((y as f32 - y_top).abs() * 0.42).powi(2)).exp() * ridge_intensity;
            let c = lerp_rgb(col_top, col_bot, t);
            let idx = y * w + x;
            self.r[idx] += c[0] * falloff + ridge * (col_top[0] * 0.7 + 0.35);
            self.g[idx] += c[1] * falloff + ridge * (col_top[1] * 0.7 + 0.35);
            self.b[idx] += c[2] * falloff + ridge * (col_top[2] * 0.7 + 0.35);
        }
    }

    /// Computes quarter-resolution separable box-Gaussian bloom WITHOUT mutating `self.r/g/b`.
    /// This guarantees persistent feedback trails never suffer positive bloom amplification blowout.
    pub fn compute_bloom(&mut self, enabled: bool) {
        if !enabled {
            self.br.fill(0.0);
            self.bg.fill(0.0);
            self.bb.fill(0.0);
            return;
        }
        let w = self.width;
        let h = self.height;
        let bw = self.bw;
        let bh = self.bh;

        // 1. Downsample 4x with clean bright-pass extraction
        for by in 0..bh {
            let sy = (by * h / bh).min(h - 1);
            let sy1 = (sy + 1).min(h - 1);
            let brow = by * bw;
            let row0 = sy * w;
            let row1 = sy1 * w;
            for bx in 0..bw {
                let sx = (bx * w / bw).min(w - 1);
                let sx1 = (sx + 1).min(w - 1);
                let sanitize = |v: f32| if v.is_finite() { v.clamp(0.0, 12.0) } else { 0.0 };
                let r = sanitize(
                    0.25 * (self.r[row0 + sx]
                        + self.r[row0 + sx1]
                        + self.r[row1 + sx]
                        + self.r[row1 + sx1]),
                );
                let g = sanitize(
                    0.25 * (self.g[row0 + sx]
                        + self.g[row0 + sx1]
                        + self.g[row1 + sx]
                        + self.g[row1 + sx1]),
                );
                let b = sanitize(
                    0.25 * (self.b[row0 + sx]
                        + self.b[row0 + sx1]
                        + self.b[row1 + sx]
                        + self.b[row1 + sx1]),
                );
                let lum = r * 0.299 + g * 0.587 + b * 0.114;
                // Controlled Audiophile OLED bloom threshold: only high-energy crests emit soft halo
                let knee = ((lum - 0.24).max(0.0) / (lum + 0.42)).clamp(0.0, 1.0);
                self.br[brow + bx] = r * knee;
                self.bg[brow + bx] = g * knee;
                self.bb[brow + bx] = b * knee;
            }
        }

        // 2. Two separable sliding-window blur iterations (silky wide radial glow)
        let radius_x = (bw / 24).clamp(3, 8);
        let radius_y = (bh / 18).clamp(2, 6);
        for _ in 0..2 {
            box_blur_h(&self.br, &mut self.btr, bw, bh, radius_x);
            box_blur_h(&self.bg, &mut self.btg, bw, bh, radius_x);
            box_blur_h(&self.bb, &mut self.btb, bw, bh, radius_x);

            box_blur_v(&self.btr, &mut self.br, bw, bh, radius_y);
            box_blur_v(&self.btg, &mut self.bg, bw, bh, radius_y);
            box_blur_v(&self.btb, &mut self.bb, bw, bh, radius_y);
        }
    }

    /// Resolves HDR buffer + read-only Bloom -> Audiophile OLED backdrop + beat chromatic split + ACES BGRA8.
    pub fn resolve_to_bgra(
        &self,
        ambient_tint: Rgb3,
        beat_pulse: f32,
        bloom_gain: f32,
        underlay_scale: f32,
        chromatic_strength: f32,
    ) -> Vec<u8> {
        let w = self.width;
        let h = self.height;
        let bw = self.bw;
        let bh = self.bh;
        let lut = aces_srgb_lut();
        let mut bgra = vec![0u8; w * h * 4];

        // Deep Audiophile OLED Obsidian stage base (rich true-black contrast)
        let base_r = 0.0014 + ambient_tint[0] * (0.008 + beat_pulse * 0.012);
        let base_g = 0.0022 + ambient_tint[1] * (0.008 + beat_pulse * 0.012);
        let base_b = 0.0058 + ambient_tint[2] * (0.011 + beat_pulse * 0.016);

        let ca_shift = if beat_pulse > 0.35 && chromatic_strength > 0.05 {
            ((beat_pulse - 0.35) * 2.8 * chromatic_strength).round() as usize
        } else {
            0
        };

        let use_bloom = bloom_gain > 0.01;
        let scale_x = (bw - 1) as f32 / (w - 1).max(1) as f32;
        let scale_y = (bh - 1) as f32 / (h - 1).max(1) as f32;

        for y in 0..h {
            let row = y * w;
            let fy_full = y as f32 * scale_y;
            let y0 = (fy_full as usize).min(bh - 2);
            let fy = fy_full - y0 as f32;
            let r0 = y0 * bw;
            let r1 = r0 + bw;

            for x in 0..w {
                let idx = row + x;
                let vig = self.vignette[idx];

                let (mut hr, mut hg, mut hb) = if ca_shift > 0 {
                    let xr = (x + ca_shift).min(w - 1);
                    let xb = x.saturating_sub(ca_shift);
                    (self.r[row + xr], self.g[idx], self.b[row + xb])
                } else {
                    (self.r[idx], self.g[idx], self.b[idx])
                };

                if use_bloom {
                    let fx_full = x as f32 * scale_x;
                    let x0 = (fx_full as usize).min(bw - 2);
                    let fx = fx_full - x0 as f32;

                    let w00 = (1.0 - fx) * (1.0 - fy) * bloom_gain;
                    let w10 = fx * (1.0 - fy) * bloom_gain;
                    let w01 = (1.0 - fx) * fy * bloom_gain;
                    let w11 = fx * fy * bloom_gain;

                    let i00 = r0 + x0;
                    let i10 = i00 + 1;
                    let i01 = r1 + x0;
                    let i11 = i01 + 1;

                    hr += self.br[i00] * w00 + self.br[i10] * w10 + self.br[i01] * w01 + self.br[i11] * w11;
                    hg += self.bg[i00] * w00 + self.bg[i10] * w10 + self.bg[i01] * w01 + self.bg[i11] * w11;
                    hb += self.bb[i00] * w00 + self.bb[i10] * w10 + self.bb[i01] * w01 + self.bb[i11] * w11;
                }

                let r_lin = (base_r + hr * underlay_scale) * vig;
                let g_lin = (base_g + hg * underlay_scale) * vig;
                let b_lin = (base_b + hb * underlay_scale) * vig;

                let out = idx * 4;
                bgra[out] = tonemap_to_u8(b_lin, lut);     // B
                bgra[out + 1] = tonemap_to_u8(g_lin, lut); // G
                bgra[out + 2] = tonemap_to_u8(r_lin, lut); // R
                bgra[out + 3] = 255;                       // A
            }
        }
        bgra
    }
}

/// Renders a crisp 1:1 square high-DPI rotating Vinyl/Album-Art disc with bilinear artwork sampling,
/// fine metallic micro-grooves, anisotropic specular sheen & transparent background (BGRA8).
pub fn render_crisp_vinyl_disc_bgra(
    size_px: u32,
    angle: f32,
    art: Option<&VinylArtBuffer>,
    pal: &ResolvedPalette,
    time: f32,
    beat_pulse: f32,
) -> Vec<u8> {
    let dim = size_px.clamp(96, 512) as usize;
    let mut bgra = vec![0u8; dim * dim * 4];
    let cx = dim as f32 * 0.5;
    let cy = dim as f32 * 0.5;
    let r_outer = dim as f32 * 0.5 - 1.5;
    let label_r = r_outer * 0.72;
    let spindle_r = r_outer * 0.095;
    let cos_a = angle.cos();
    let sin_a = angle.sin();

    // Precompute sRGB palette accents for crisp iridescent rim & holographic fallback
    let to_srgb = |lin: f32| -> f32 { lin.clamp(0.0, 1.0).powf(1.0 / 2.15) };
    let sample_srgb = |t: f32| -> [f32; 3] {
        let c = pal.sample(t, time);
        [to_srgb(c[0]), to_srgb(c[1]), to_srgb(c[2])]
    };

    for y in 0..dim {
        let dy = y as f32 + 0.5 - cy;
        let row = y * dim;
        for x in 0..dim {
            let dx = x as f32 + 0.5 - cx;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist > r_outer + 1.2 {
                continue;
            }
            let alpha = (r_outer + 0.8 - dist).clamp(0.0, 1.0);
            let norm_r = dist / r_outer;
            let theta = dy.atan2(dx);
            // Smooth dual-lobe studio turntable specular sheen
            let sheen = ((theta * 2.0 - 0.85).cos() * 0.5 + 0.5).powf(6.0);

            let (mut r, mut g, mut b) = if dist < spindle_r {
                // Dark anodized spindle + delicate luminous inner bezel
                let bevel = ((dist / spindle_r - 0.76).max(0.0) / 0.24).powi(2);
                let c_rim = sample_srgb(0.2);
                (
                    0.04 + c_rim[0] * bevel * 0.55,
                    0.05 + c_rim[1] * bevel * 0.55,
                    0.08 + c_rim[2] * bevel * 0.65,
                )
            } else if dist < label_r {
                // Smoothly blended circular edge between label art and outer vinyl grooves
                let rx = dx * cos_a + dy * sin_a;
                let ry = -dx * sin_a + dy * cos_a;
                let (ar, ag, ab) = if let Some(buf) = art {
                    let u = (rx / (label_r * 2.0) + 0.5).clamp(0.0, 1.0);
                    let v = (ry / (label_r * 2.0) + 0.5).clamp(0.0, 1.0);
                    sample_art_bilinear(buf, u, v)
                } else {
                    let swirl_t = ((rx.atan2(ry) / TAU + 0.5) + norm_r * 0.35).fract();
                    let c = sample_srgb(swirl_t);
                    let rings = ((dist * 0.45).sin() * 0.5 + 0.5) * 0.14 + 0.42;
                    let vignette = (1.0 - (dist / label_r).powi(2) * 0.35).max(0.45);
                    (c[0] * rings * vignette, c[1] * rings * vignette, c[2] * rings * vignette)
                };
                // Subtle glass-laminated cover sheen + fine inner ring near label edge
                let label_bevel = ((dist - (label_r - 2.2)).max(0.0) / 2.2).clamp(0.0, 1.0) * 0.16;
                let gloss = sheen * 0.12 + label_bevel;
                (ar + gloss, ag + gloss, ab + gloss)
            } else {
                // Precision audiophile black vinyl with fine concentric micro-grooves
                let groove_fine = ((dist * 1.95).sin() * 0.5 + 0.5) * 0.045;
                let groove_track = if ((dist - label_r) % (r_outer * 0.065)) < 1.1 {
                    0.035
                } else {
                    0.0
                };
                let c_rim = sample_srgb((theta / TAU + 0.5).fract());
                let rim_glow = ((norm_r - 0.945).max(0.0) / 0.055).powi(2)
                    * (0.62 + beat_pulse * 0.38);
                let sheen_col = sheen * (0.20 + groove_fine * 1.8);
                (
                    0.042 + groove_fine + groove_track + sheen_col * (0.65 + c_rim[0] * 0.55) + c_rim[0] * rim_glow,
                    0.048 + groove_fine + groove_track + sheen_col * (0.65 + c_rim[1] * 0.55) + c_rim[1] * rim_glow,
                    0.066 + groove_fine + groove_track + sheen_col * (0.70 + c_rim[2] * 0.55) + c_rim[2] * rim_glow,
                )
            };

            // Premultiply cleanly for crisp anti-aliased edge in GPUI DirectX 11 sprite atlas
            r = (r.clamp(0.0, 1.0) * alpha * 255.0 + 0.5).clamp(0.0, 255.0);
            g = (g.clamp(0.0, 1.0) * alpha * 255.0 + 0.5).clamp(0.0, 255.0);
            b = (b.clamp(0.0, 1.0) * alpha * 255.0 + 0.5).clamp(0.0, 255.0);
            let a = (alpha * 255.0 + 0.5).clamp(0.0, 255.0);

            let out = (row + x) * 4;
            bgra[out] = b as u8;
            bgra[out + 1] = g as u8;
            bgra[out + 2] = r as u8;
            bgra[out + 3] = a as u8;
        }
    }
    bgra
}

#[inline]
fn sample_art_bilinear(buf: &VinylArtBuffer, u: f32, v: f32) -> (f32, f32, f32) {
    let max_x = buf.width.saturating_sub(1) as f32;
    let max_y = buf.height.saturating_sub(1) as f32;
    let fx = (u * max_x).clamp(0.0, max_x);
    let fy = (v * max_y).clamp(0.0, max_y);
    let x0 = fx.floor() as usize;
    let y0 = fy.floor() as usize;
    let x1 = (x0 + 1).min(buf.width.saturating_sub(1) as usize);
    let y1 = (y0 + 1).min(buf.height.saturating_sub(1) as usize);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;

    let read = |x: usize, y: usize| -> (f32, f32, f32) {
        let off = (y * buf.width as usize + x) * 4;
        if off + 2 < buf.rgba.len() {
            (
                buf.rgba[off] as f32 / 255.0,
                buf.rgba[off + 1] as f32 / 255.0,
                buf.rgba[off + 2] as f32 / 255.0,
            )
        } else {
            (0.08, 0.14, 0.22)
        }
    };
    let c00 = read(x0, y0);
    let c10 = read(x1, y0);
    let c01 = read(x0, y1);
    let c11 = read(x1, y1);

    let w00 = (1.0 - tx) * (1.0 - ty);
    let w10 = tx * (1.0 - ty);
    let w01 = (1.0 - tx) * ty;
    let w11 = tx * ty;

    (
        c00.0 * w00 + c10.0 * w10 + c01.0 * w01 + c11.0 * w11,
        c00.1 * w00 + c10.1 * w10 + c01.1 * w01 + c11.1 * w11,
        c00.2 * w00 + c10.2 * w10 + c01.2 * w01 + c11.2 * w11,
    )
}

fn box_blur_h(src: &[f32], dst: &mut [f32], w: usize, h: usize, radius: usize) {
    let inv = 1.0 / (2 * radius + 1) as f32;
    for y in 0..h {
        let row = y * w;
        let mut acc = src[row] * (radius as f32 + 1.0);
        for k in 1..=radius {
            acc += src[row + k.min(w - 1)];
        }
        for x in 0..w {
            dst[row + x] = acc * inv;
            let add_x = (x + radius + 1).min(w - 1);
            let sub_x = x.saturating_sub(radius);
            acc += src[row + add_x] - src[row + sub_x];
        }
    }
}

fn box_blur_v(src: &[f32], dst: &mut [f32], w: usize, h: usize, radius: usize) {
    let inv = 1.0 / (2 * radius + 1) as f32;
    for x in 0..w {
        let mut acc = src[x] * (radius as f32 + 1.0);
        for k in 1..=radius {
            acc += src[k.min(h - 1) * w + x];
        }
        for y in 0..h {
            dst[y * w + x] = acc * inv;
            let add_y = (y + radius + 1).min(h - 1);
            let sub_y = y.saturating_sub(radius);
            acc += src[add_y * w + x] - src[sub_y * w + x];
        }
    }
}
