//! Layer 2 — 100% Native HiDPI DirectX 11 GPU Vector & Crisp Vinyl Overlay (`Audiophile OLED`).
//!
//! Draws razor-sharp geometric cores, crystal gradient bars, cubic Bézier aurora silk crests,
//! zero-crossing stereo oscilloscope lines, 96-ray Hi-Fi Vinyl disc & 3D perspective synthwave
//! grids directly onto GPUI's native `Window` at physical display DPI (`1x / 1.5x / 2x` 2K/4K),
//! layered seamlessly over the aspect-matched HDR Glow & Trails underlay.

use super::config::VisualizerStyle;
use super::dsp::{DspSnapshot, NUM_BINS, WAVE_POINTS};
use super::palette::ResolvedPalette;
use super::styles_cosmic::{NebulaStar, TERRAIN_COLS};
use super::styles_radial::ShockwaveRing;
use minstudio_gpui::{
    gpui_kit::{
        BorderStyle, Bounds, Corners, Edges, LineCap, LineJoin, PathBuilder, PathStyle, Pixels,
        RenderImage, StrokeOptions, Window, fill, linear_color_stop, linear_gradient, point, px,
        quad, size,
    },
    theme::hex_hsla,
};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

/// Normalized spark position (`0..1` in viewport space) so GPU layer projects identically at any DPI.
#[derive(Clone, Copy)]
pub struct NormSpark {
    pub nx: f32,
    pub ny: f32,
    pub life: f32,
    pub color_t: f32,
}

/// Snapshot of synchronized animation state passed from `VjSurface` into the GPU vector paint pass.
pub struct CrispFrameData {
    pub style: VisualizerStyle,
    pub palette: ResolvedPalette,
    pub dsp: DspSnapshot,
    pub vinyl_angle: f32,
    pub tunnel_phase: f32,
    pub terrain_scroll: f32,
    pub terrain_rows: Vec<[f32; TERRAIN_COLS]>,
    pub shockwaves: Vec<ShockwaveRing>,
    pub stars: Vec<NebulaStar>,
    pub sparks: Vec<NormSpark>,
    pub vinyl_disc: Option<Arc<RenderImage>>,
    pub is_compact: bool,
}

#[inline]
fn round_stroke(width: f32) -> PathBuilder {
    PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
        line_width: width.max(0.6),
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        miter_limit: 4.0,
    }))
}

#[inline]
fn sample_bin_interp(bins: &[f32; NUM_BINS], t: f32) -> f32 {
    let f = t.clamp(0.0, 1.0) * (NUM_BINS - 1) as f32;
    let b0 = f as usize;
    let b1 = (b0 + 1).min(NUM_BINS - 1);
    let frac = f - b0 as f32;
    bins[b0] * (1.0 - frac) + bins[b1] * frac
}

/// Paints the razor-sharp 100% Native HiDPI GPU foreground layer for the active visualizer style.
pub fn paint_crisp_gpu_layer(bounds: Bounds<Pixels>, data: &CrispFrameData, window: &mut Window) {
    let w: f32 = bounds.size.width.into();
    let h: f32 = bounds.size.height.into();
    if w < 16.0 || h < 16.0 || !data.style.is_active() {
        return;
    }
    let ox: f32 = bounds.origin.x.into();
    let oy: f32 = bounds.origin.y.into();

    match data.style {
        VisualizerStyle::PrismBars => paint_prism_bars(ox, oy, w, h, data, window),
        VisualizerStyle::MirrorPulse => paint_mirror_pulse(ox, oy, w, h, data, window),
        VisualizerStyle::LedMatrix => paint_led_matrix(ox, oy, w, h, data, window),
        VisualizerStyle::AuroraSilk => paint_aurora_silk(ox, oy, w, h, data, window),
        VisualizerStyle::LiquidWave => paint_liquid_wave(ox, oy, w, h, data, window),
        VisualizerStyle::PlasmaFlame => paint_plasma_flame(ox, oy, w, h, data, window),
        VisualizerStyle::SolarHalo => paint_solar_halo(ox, oy, w, h, data, window),
        VisualizerStyle::VinylBloom => paint_vinyl_bloom(ox, oy, w, h, data, window),
        VisualizerStyle::OrbitalRings => paint_orbital_rings(ox, oy, w, h, data, window),
        VisualizerStyle::NebulaParticles => paint_nebula_particles(ox, oy, w, h, data, window),
        VisualizerStyle::HyperTunnel => paint_hyper_tunnel(ox, oy, w, h, data, window),
        VisualizerStyle::CyberTerrain => paint_cyber_terrain(ox, oy, w, h, data, window),
        VisualizerStyle::Off => {}
    }
}

/// Adaptive bar count: scales seamlessly from Mini-Player -> Normal -> 2K/4K Full Stage.
#[inline]
fn adaptive_count(w: f32, compact: bool, mini: usize, normal: usize, full: usize) -> usize {
    if compact || w < 460.0 {
        mini
    } else if w >= 980.0 {
        full
    } else {
        let t = ((w - 460.0) / 520.0).clamp(0.0, 1.0);
        normal + ((full - normal) as f32 * t).round() as usize
    }
}

// ============================================================================
// 1. PRISM BARS — Audiophile OLED Crystal Spectrum + Mirror Floor + Peak Caps
// ============================================================================
fn paint_prism_bars(ox: f32, oy: f32, w: f32, h: f32, data: &CrispFrameData, window: &mut Window) {
    let dsp = &data.dsp;
    let pal = &data.palette;
    let bars = adaptive_count(w, data.is_compact, 28, 54, 84);
    let pad_x = (w * 0.032).clamp(8.0, 36.0);
    let floor_y = oy + h * if data.is_compact { 0.87 } else { 0.81 };
    let top_margin = oy + h * if data.is_compact { 0.08 } else { 0.14 };
    let max_h = (floor_y - top_margin).max(16.0);
    let gap = if data.is_compact { 2.0 } else if w >= 980.0 { 3.5 } else { 3.0 };
    let bar_w = ((w - pad_x * 2.0 - gap * (bars - 1) as f32) / bars as f32).max(2.2);

    // Razor-sharp 1px studio dB reference gridlines
    if !data.is_compact {
        let grid_col = pal.sample_hsla(0.4, dsp.time, 0.085);
        for g in 1..=3 {
            let gy = floor_y - max_h * (g as f32 * 0.28);
            window.paint_quad(fill(
                Bounds::new(point(px(ox + pad_x), px(gy)), size(px(w - pad_x * 2.0), px(1.0))),
                grid_col,
            ));
        }
    }

    // Crisp luminous horizon floor line
    let horizon_col = pal.sample_hsla_lifted(0.5, dsp.time, 0.35, 0.45 + dsp.bass * 0.35);
    window.paint_quad(fill(
        Bounds::new(
            point(px(ox + pad_x * 0.65), px(floor_y + 0.5)),
            size(px(w - pad_x * 1.3), px(1.2)),
        ),
        horizon_col,
    ));

    let radius = (bar_w * 0.38).clamp(1.5, 4.5);
    let refl_max = (oy + h - floor_y - 4.0).max(0.0);

    for i in 0..bars {
        let t = i as f32 / (bars - 1).max(1) as f32;
        let amp = sample_bin_interp(&dsp.bins, t).clamp(0.015, 1.08);
        let peak = sample_bin_interp(&dsp.peaks, t).clamp(amp, 1.12);
        let bh = (max_h * amp).max(3.0);
        let x = ox + pad_x + i as f32 * (bar_w + gap);
        let y_top = (floor_y - bh).max(oy + 4.0);

        let col_bot = pal.sample_hsla(t, dsp.time, 0.42 + amp * 0.36);
        let col_top = pal.sample_hsla_lifted((t + 0.14).min(1.0), dsp.time, 0.20 + amp * 0.22, 0.96);

        // Main glossy crystal column with vertical linear gradient
        window.paint_quad(
            fill(
                Bounds::new(point(px(x), px(y_top)), size(px(bar_w), px(floor_y - y_top))),
                linear_gradient(
                    0.0,
                    linear_color_stop(col_bot, 0.0),
                    linear_color_stop(col_top, 1.0),
                ),
            )
            .corner_radii(Corners {
                top_left: px(radius),
                top_right: px(radius),
                bottom_left: px(1.0),
                bottom_right: px(1.0),
            }),
        );

        // Inner vertical glass catchlight spine (gives true 3D crystal prism depth)
        if bar_w >= 4.5 && bh > 12.0 {
            let spine_w = (bar_w * 0.24).clamp(1.0, 2.2);
            let spine_x = x + (bar_w - spine_w) * 0.5;
            window.paint_quad(fill(
                Bounds::new(
                    point(px(spine_x), px(y_top + 2.0)),
                    size(px(spine_w), px((floor_y - y_top - 4.0).max(2.0))),
                ),
                hex_hsla(0xFFFFFF, 0.16 + amp * 0.16),
            ));
        }

        // Crisp 1.5px crown rim at the very top of each bar
        window.paint_quad(
            fill(
                Bounds::new(point(px(x), px(y_top)), size(px(bar_w), px(2.0))),
                pal.sample_hsla_lifted(t, dsp.time, 0.65, 0.92),
            )
            .corner_radii(px(radius)),
        );

        // Mirror floor reflection
        let rh = ((floor_y - y_top) * 0.28).min(refl_max);
        if rh > 2.5 {
            window.paint_quad(fill(
                Bounds::new(point(px(x), px(floor_y + 2.5)), size(px(bar_w), px(rh))),
                linear_gradient(
                    180.0,
                    linear_color_stop(pal.sample_hsla(t, dsp.time, 0.28 * amp), 0.0),
                    linear_color_stop(pal.sample_hsla(t, dsp.time, 0.0), 1.0),
                ),
            ));
        }

        // Razor-sharp floating gravity peak-hold cap
        let peak_y = (floor_y - max_h * peak - 4.0).max(oy + 3.0);
        window.paint_quad(
            fill(
                Bounds::new(point(px(x), px(peak_y)), size(px(bar_w), px(2.2))),
                pal.sample_hsla_lifted(t, dsp.time, 0.80, 0.96),
            )
            .corner_radii(px(1.1)),
        );
    }
}

// ============================================================================
// 2. MIRROR PULSE — Center-Outward Symmetric Capsules + Sharp Beat Sparks
// ============================================================================
fn paint_mirror_pulse(
    ox: f32,
    oy: f32,
    w: f32,
    h: f32,
    data: &CrispFrameData,
    window: &mut Window,
) {
    let dsp = &data.dsp;
    let pal = &data.palette;
    let bars = adaptive_count(w, data.is_compact, 32, 58, 92);
    let pad_x = (w * 0.035).clamp(8.0, 36.0);
    let mid_y = oy + h * 0.5;
    let max_half = h * if data.is_compact { 0.42 } else { 0.39 };
    let gap = if data.is_compact { 2.0 } else { 3.0 };
    let bar_w = ((w - pad_x * 2.0 - gap * (bars - 1) as f32) / bars as f32).max(2.0);

    // Razor-sharp central laser horizon
    let laser_outer = pal.sample_hsla(0.45, dsp.time, 0.50 + dsp.beat_pulse * 0.35);
    window.paint_quad(fill(
        Bounds::new(
            point(px(ox + pad_x * 0.5), px(mid_y - 1.0)),
            size(px(w - pad_x), px(2.0)),
        ),
        laser_outer,
    ));
    window.paint_quad(fill(
        Bounds::new(
            point(px(ox + pad_x * 0.5), px(mid_y - 0.4)),
            size(px(w - pad_x), px(0.8)),
        ),
        hex_hsla(0xFFFFFF, 0.72 + dsp.beat_pulse * 0.25),
    ));

    let rad = bar_w * 0.5;
    for i in 0..bars {
        let t = i as f32 / (bars - 1).max(1) as f32;
        let center_dist = (t - 0.5).abs() * 2.0;
        let amp = sample_bin_interp(&dsp.bins, center_dist).clamp(0.02, 1.08);
        let half_h = (max_half * amp).max(2.5);
        let x = ox + pad_x + i as f32 * (bar_w + gap);

        let col_center = pal.sample_hsla(center_dist * 0.6, dsp.time, 0.85);
        let col_tip = pal.sample_hsla_lifted((center_dist * 0.6 + 0.38).min(1.0), dsp.time, 0.36, 0.96);

        // Upper capsule
        window.paint_quad(
            fill(
                Bounds::new(point(px(x), px(mid_y - half_h)), size(px(bar_w), px(half_h))),
                linear_gradient(
                    0.0,
                    linear_color_stop(col_center, 0.0),
                    linear_color_stop(col_tip, 1.0),
                ),
            )
            .corner_radii(Corners {
                top_left: px(rad),
                top_right: px(rad),
                bottom_left: px(0.0),
                bottom_right: px(0.0),
            }),
        );
        // Lower symmetric mirror capsule
        window.paint_quad(
            fill(
                Bounds::new(point(px(x), px(mid_y)), size(px(bar_w), px(half_h))),
                linear_gradient(
                    180.0,
                    linear_color_stop(col_center, 0.0),
                    linear_color_stop(col_tip, 1.0),
                ),
            )
            .corner_radii(Corners {
                top_left: px(0.0),
                top_right: px(0.0),
                bottom_left: px(rad),
                bottom_right: px(rad),
            }),
        );

        // Crisp white tip pinpoints on energetic crests
        if amp > 0.30 {
            let dot = bar_w.clamp(2.2, 4.5);
            let dx = x + (bar_w - dot) * 0.5;
            let tip_c = hex_hsla(0xFFFFFF, (amp * 0.85).clamp(0.3, 0.92));
            window.paint_quad(
                fill(Bounds::new(point(px(dx), px(mid_y - half_h)), size(px(dot), px(dot))), tip_c)
                    .corner_radii(px(dot * 0.5)),
            );
            window.paint_quad(
                fill(
                    Bounds::new(point(px(dx), px(mid_y + half_h - dot)), size(px(dot), px(dot))),
                    tip_c,
                )
                .corner_radii(px(dot * 0.5)),
            );
        }
    }

    // Crisp micro-sparks emitted from peaks on bass hits
    for sp in &data.sparks {
        let sx = ox + sp.nx * w;
        let sy = oy + sp.ny * h;
        let sz = (2.0 + sp.life * 3.0).clamp(1.6, 5.2);
        let col = pal.sample_hsla_lifted(sp.color_t, dsp.time, 0.65, sp.life.clamp(0.0, 1.0));
        window.paint_quad(
            fill(
                Bounds::new(point(px(sx - sz * 0.5), px(sy - sz * 0.5)), size(px(sz), px(sz))),
                col,
            )
            .corner_radii(px(sz * 0.5)),
        );
    }
}

// ============================================================================
// 3. LED MATRIX — Studio Hi-Fi Segmented OLED Glass Bricks
// ============================================================================
fn paint_led_matrix(ox: f32, oy: f32, w: f32, h: f32, data: &CrispFrameData, window: &mut Window) {
    let dsp = &data.dsp;
    let pal = &data.palette;
    let cols = adaptive_count(w, data.is_compact, 22, 36, 56);
    let rows = if data.is_compact {
        9
    } else if h >= 420.0 {
        22
    } else {
        16
    };

    let pad_x = (w * 0.035).clamp(8.0, 34.0);
    let pad_top = h * if data.is_compact { 0.10 } else { 0.15 };
    let pad_bot = h * if data.is_compact { 0.10 } else { 0.08 };
    let gap_x = if data.is_compact { 2.5 } else { 3.5 };
    let gap_y = if data.is_compact { 2.0 } else { 3.0 };

    let cell_w = ((w - pad_x * 2.0 - gap_x * (cols - 1) as f32) / cols as f32).max(3.0);
    let avail_h = (h - pad_top - pad_bot).max(20.0);
    let cell_h = ((avail_h - gap_y * (rows - 1) as f32) / rows as f32).max(2.5);
    let bottom_y = oy + h - pad_bot;
    let rad = (cell_h * 0.25).clamp(1.2, 3.0);

    let unlit_bg = hex_hsla(0x1E293B, 0.24);
    let unlit_border = hex_hsla(0x94A3B8, 0.07);

    for c in 0..cols {
        let ct = c as f32 / (cols - 1).max(1) as f32;
        let amp = sample_bin_interp(&dsp.bins, ct).clamp(0.0, 1.05);
        let peak = sample_bin_interp(&dsp.peaks, ct).clamp(amp, 1.05);
        let lit_rows = ((amp * rows as f32).round() as usize).min(rows);
        let peak_row = ((peak * (rows - 1) as f32).round() as usize).min(rows - 1);
        let x = ox + pad_x + c as f32 * (cell_w + gap_x);

        for r in 0..rows {
            let rt = r as f32 / (rows - 1).max(1) as f32;
            let y = bottom_y - (r as f32 + 1.0) * cell_h - r as f32 * gap_y;
            let b = Bounds::new(point(px(x), px(y)), size(px(cell_w), px(cell_h)));

            if r == peak_row && peak > 0.07 {
                // Incandescent white-hot floating peak brick
                window.paint_quad(
                    fill(b, pal.sample_hsla_lifted(rt, dsp.time, 0.85, 0.98)).corner_radii(px(rad)),
                );
            } else if r < lit_rows {
                let c_lo = pal.sample_hsla(rt, dsp.time, 0.86);
                let c_hi = pal.sample_hsla_lifted(rt, dsp.time, 0.28 + rt * 0.22, 0.98);
                window.paint_quad(
                    fill(
                        b,
                        linear_gradient(
                            0.0,
                            linear_color_stop(c_lo, 0.0),
                            linear_color_stop(c_hi, 1.0),
                        ),
                    )
                    .corner_radii(px(rad)),
                );
                // Crisp 1px top specular bevel inside each lit LED cell
                if cell_h >= 5.0 {
                    window.paint_quad(fill(
                        Bounds::new(point(px(x + 1.0), px(y + 0.5)), size(px((cell_w - 2.0).max(1.0)), px(1.0))),
                        hex_hsla(0xFFFFFF, 0.32),
                    ));
                }
            } else {
                // Precision dark OLED matrix glass cell
                window.paint_quad(quad(
                    b,
                    px(rad),
                    unlit_bg,
                    Edges::all(px(0.6)),
                    unlit_border,
                    BorderStyle::Solid,
                ));
            }
        }
    }
}

// ============================================================================
// 4. AURORA SILK — Smooth GPU Bezier Northern-Lights Ribbons & Razor Silk Crests
// ============================================================================
fn paint_aurora_silk(
    ox: f32,
    oy: f32,
    w: f32,
    h: f32,
    data: &CrispFrameData,
    window: &mut Window,
) {
    let dsp = &data.dsp;
    let pal = &data.palette;
    let layers = if data.is_compact { 3 } else { 4 };
    let pts = adaptive_count(w, data.is_compact, 48, 84, 144);
    let bottom_y = oy + h;

    for layer in (0..layers).rev() {
        let lt = layer as f32 / (layers - 1).max(1) as f32;
        let base_y = oy + h * (0.36 + lt * 0.26);
        let speed = 0.65 + lt * 0.42;
        let freq_mul = 1.6 + lt * 0.85;
        let depth_scale = 0.46 + (1.0 - lt) * 0.50;

        let mut coords: Vec<(f32, f32)> = Vec::with_capacity(pts + 1);
        for s in 0..=pts {
            let nx = s as f32 / pts as f32;
            let amp = sample_bin_interp(&dsp.bins, (nx * 0.88 + lt * 0.08).clamp(0.0, 1.0));
            let edge_env = (nx * PI).sin().max(0.0).powf(0.42);
            let undulate = (nx * TAU * freq_mul + dsp.time * speed + layer as f32 * 1.55).sin() * 0.55
                + (nx * TAU * (freq_mul * 2.1) - dsp.time * (speed * 0.72) + layer as f32 * 0.9)
                    .cos()
                    * 0.30;
            let lift = (amp * h * 0.35 + dsp.sub_bass * h * 0.055) * edge_env;
            let y_top = (base_y + undulate * h * 0.105 * edge_env - lift).clamp(oy + h * 0.08, oy + h * 0.90);
            coords.push((ox + nx * w, y_top));
        }

        // Translucent silk curtain fill descending softly into OLED obsidian
        let mut fill_pb = PathBuilder::fill();
        fill_pb.move_to(point(px(ox), px(bottom_y)));
        fill_pb.line_to(point(px(coords[0].0), px(coords[0].1)));
        for pair in coords.windows(2) {
            let mx = (pair[0].0 + pair[1].0) * 0.5;
            let my = (pair[0].1 + pair[1].1) * 0.5;
            fill_pb.curve_to(point(px(mx), px(my)), point(px(pair[0].0), px(pair[0].1)));
        }
        if let Some(&(lx, ly)) = coords.last() {
            fill_pb.line_to(point(px(lx), px(ly)));
        }
        fill_pb.line_to(point(px(ox + w), px(bottom_y)));
        fill_pb.close();

        let fill_col_top = pal.sample_hsla(lt * 0.75 + 0.1, dsp.time, 0.20 * depth_scale);
        let fill_col_bot = pal.sample_hsla((lt * 0.75 + 0.25).min(1.0), dsp.time, 0.0);
        if let Ok(path) = fill_pb.build() {
            window.paint_path(
                path,
                linear_gradient(
                    180.0,
                    linear_color_stop(fill_col_top, 0.0),
                    linear_color_stop(fill_col_bot, 0.85),
                ),
            );
        }

        // Razor-sharp glowing silk ribbon crest + fine white core on foreground ribbons
        let build_crest = |stroke_w: f32| -> Option<minstudio_gpui::gpui_kit::Path> {
            let mut pb = round_stroke(stroke_w);
            pb.move_to(point(px(coords[0].0), px(coords[0].1)));
            for pair in coords.windows(2) {
                let mx = (pair[0].0 + pair[1].0) * 0.5;
                let my = (pair[0].1 + pair[1].1) * 0.5;
                pb.curve_to(point(px(mx), px(my)), point(px(pair[0].0), px(pair[0].1)));
            }
            if let Some(&(lx, ly)) = coords.last() {
                pb.line_to(point(px(lx), px(ly)));
            }
            pb.build().ok()
        };

        let crest_w = if layer == 0 { 2.4 } else { 1.5 };
        if let Some(p) = build_crest(crest_w) {
            let c_l = pal.sample_hsla_lifted(lt * 0.45, dsp.time, 0.25, 0.88 * depth_scale);
            let c_r = pal.sample_hsla_lifted((lt * 0.45 + 0.55).min(1.0), dsp.time, 0.25, 0.88 * depth_scale);
            window.paint_path(
                p,
                linear_gradient(90.0, linear_color_stop(c_l, 0.0), linear_color_stop(c_r, 1.0)),
            );
        }
        if layer <= 1 && let Some(p_core) = build_crest(0.95) {
            window.paint_path(p_core, hex_hsla(0xFFFFFF, if layer == 0 { 0.72 } else { 0.35 }));
        }
    }
}

// ============================================================================
// 5. LIQUID WAVE — 4K HiDPI Zero-Crossing Stereo Studio Oscilloscope
// ============================================================================
fn paint_liquid_wave(
    ox: f32,
    oy: f32,
    w: f32,
    h: f32,
    data: &CrispFrameData,
    window: &mut Window,
) {
    let dsp = &data.dsp;
    let pal = &data.palette;
    let mid_y = oy + h * 0.5;
    let amp_h = h * if data.is_compact { 0.40 } else { 0.38 };

    // Studio precision 1px oscilloscope graticule
    let grid = pal.sample_hsla(0.5, dsp.time, 0.10);
    window.paint_quad(fill(
        Bounds::new(point(px(ox), px(mid_y)), size(px(w), px(1.0))),
        pal.sample_hsla(0.5, dsp.time, 0.20),
    ));
    if !data.is_compact {
        for q in [0.25f32, 0.75] {
            window.paint_quad(fill(
                Bounds::new(point(px(ox), px(oy + h * q)), size(px(w), px(1.0))),
                grid,
            ));
            window.paint_quad(fill(
                Bounds::new(point(px(ox + w * q), px(oy)), size(px(1.0), px(h))),
                grid,
            ));
        }
    }

    let step = if data.is_compact { 3 } else if w >= 980.0 { 1 } else { 2 };

    // Left (c1), Right (c3), and incandescent Mid Core (c2 -> pure white filament)
    let channels: [(f32, f32, f32, usize); 3] = [
        (0.08, 1.45, 0.78, 0),
        (0.92, 1.45, 0.78, 1),
        (0.48, 2.25, 0.96, 2),
    ];

    for (col_t, stroke_w, alpha, ch) in channels {
        let mut pb = round_stroke(stroke_w);
        let mut pb_core = if ch == 2 { Some(round_stroke(0.95)) } else { None };
        let mut started = false;
        let mut i = 0usize;
        let mut crests: Vec<(f32, f32)> = Vec::new();

        while i < WAVE_POINTS {
            let nx = i as f32 / (WAVE_POINTS - 1) as f32;
            let sample = match ch {
                0 => dsp.wave_l[i],
                1 => dsp.wave_r[i],
                _ => 0.5 * (dsp.wave_l[i] + dsp.wave_r[i]),
            };
            let env = (nx * PI).sin().max(0.0).powf(0.26);
            let px_x = ox + nx * w;
            let px_y = (mid_y - sample * amp_h * env).clamp(oy + 6.0, oy + h - 6.0);
            let pt = point(px(px_x), px(px_y));
            if !started {
                pb.move_to(pt);
                if let Some(ref mut c) = pb_core {
                    c.move_to(pt);
                }
                started = true;
            } else {
                pb.line_to(pt);
                if let Some(ref mut c) = pb_core {
                    c.line_to(pt);
                }
            }
            if ch == 2 && sample.abs() > 0.64 && i.is_multiple_of(12) {
                crests.push((px_x, px_y));
            }
            i += step;
        }

        if let Ok(path) = pb.build() {
            let c_a = pal.sample_hsla(col_t, dsp.time, alpha);
            let c_b = pal.sample_hsla((col_t + 0.28).fract(), dsp.time, alpha);
            window.paint_path(
                path,
                linear_gradient(90.0, linear_color_stop(c_a, 0.0), linear_color_stop(c_b, 1.0)),
            );
        }
        if let Some(core_pb) = pb_core && let Ok(core_path) = core_pb.build() {
            window.paint_path(core_path, hex_hsla(0xFFFFFF, 0.85));
        }
        for (cx_p, cy_p) in crests {
            let sz = 4.0 + dsp.beat_pulse * 2.5;
            window.paint_quad(
                fill(
                    Bounds::new(point(px(cx_p - sz * 0.5), px(cy_p - sz * 0.5)), size(px(sz), px(sz))),
                    hex_hsla(0xFFFFFF, 0.92),
                )
                .corner_radii(px(sz * 0.5)),
            );
        }
    }
}

// ============================================================================
// 6. PLASMA FLAME — Fluid HDR Fire Underlay + Razor Vector Flame Tongues & Embers
// ============================================================================
fn paint_plasma_flame(
    ox: f32,
    oy: f32,
    w: f32,
    h: f32,
    data: &CrispFrameData,
    window: &mut Window,
) {
    let dsp = &data.dsp;
    let pal = &data.palette;
    let pts = adaptive_count(w, data.is_compact, 40, 76, 128);
    let floor_y = oy + h;

    // Two layered crisp plasma flame silhouettes (outer vivid palette + inner incandescent white-hot core)
    for (layer, scale_h, lift, alpha) in [(0usize, 0.52f32, 0.15f32, 0.42f32), (1, 0.28, 0.72, 0.65)] {
        let mut fill_pb = PathBuilder::fill();
        let mut crest_pb = round_stroke(if layer == 0 { 1.8 } else { 1.2 });
        fill_pb.move_to(point(px(ox), px(floor_y)));

        for s in 0..=pts {
            let nx = s as f32 / pts as f32;
            let spec_t = (nx - 0.5).abs() * 2.0;
            let amp = sample_bin_interp(&dsp.bins, spec_t);
            let turb = ((nx * 20.0 + dsp.time * (4.8 + layer as f32 * 2.0)).sin() * 0.5 + 0.5) * 0.52
                + ((nx * 43.0 - dsp.time * 7.6 + layer as f32).cos() * 0.5 + 0.5) * 0.48;
            let fh = (h * (0.06 + amp * scale_h) * (0.58 + turb * 0.62)).min(h * 0.80);
            let pt = point(px(ox + nx * w), px((floor_y - fh).max(oy + 8.0)));
            fill_pb.line_to(pt);
            if s == 0 {
                crest_pb.move_to(pt);
            } else {
                crest_pb.line_to(pt);
            }
        }
        fill_pb.line_to(point(px(ox + w), px(floor_y)));
        fill_pb.close();

        let c_top = pal.sample_hsla_lifted(0.25 + layer as f32 * 0.2, dsp.time, lift, alpha);
        let c_bot = pal.sample_hsla_lifted(0.05, dsp.time, (lift + 0.25).min(0.92), alpha * 1.15);
        if let Ok(path) = fill_pb.build() {
            window.paint_path(
                path,
                linear_gradient(
                    180.0,
                    linear_color_stop(c_top, 0.0),
                    linear_color_stop(c_bot, 1.0),
                ),
            );
        }
        if let Ok(crest) = crest_pb.build() {
            window.paint_path(
                crest,
                pal.sample_hsla_lifted(0.3 + layer as f32 * 0.3, dsp.time, lift + 0.25, 0.86),
            );
        }
    }

    // Razor-sharp rising glowing embers
    let embers = adaptive_count(w, data.is_compact, 10, 22, 36);
    for i in 0..embers {
        let seed = (i as f32 * 0.618_034 + 0.17).fract();
        let cycle = (seed + dsp.time * (0.30 + dsp.bass * 0.26)).fract();
        let ex = ox + ((seed * 1.7 + (dsp.time * 1.9 + i as f32).sin() * 0.055).rem_euclid(1.0)) * w;
        let ey = oy + h * (0.95 - cycle * 0.86);
        let fade = (1.0 - cycle).max(0.0).powf(1.3);
        let sz = (1.8 + fade * 3.4).clamp(1.4, 5.2);
        let col = pal.sample_hsla_lifted(seed, dsp.time, 0.55, (fade * 0.95).clamp(0.0, 1.0));
        window.paint_quad(
            fill(
                Bounds::new(point(px(ex - sz * 0.5), px(ey - sz * 0.5)), size(px(sz), px(sz))),
                col,
            )
            .corner_radii(px(sz * 0.5)),
        );
    }
}

// ============================================================================
// 7. SOLAR HALO — True 1:1 Circular Corona, 108 Needle Rays & Beat Shockwaves
// ============================================================================
fn paint_solar_halo(ox: f32, oy: f32, w: f32, h: f32, data: &CrispFrameData, window: &mut Window) {
    let dsp = &data.dsp;
    let pal = &data.palette;
    let cx = ox + w * 0.5;
    let cy = oy + h * 0.5;
    let min_dim = w.min(h);
    let base_r = min_dim * (0.21 + dsp.sub_bass * 0.045 + dsp.beat_pulse * 0.025);
    let max_ray = min_dim * 0.25;
    let rays = adaptive_count(w, data.is_compact, 44, 72, 108);

    // Expanding razor-sharp beat shockwave rings
    for sw in &data.shockwaves {
        let r = sw.radius * min_dim;
        if r > w.max(h) * 0.80 || sw.life <= 0.02 {
            continue;
        }
        let mut pb = round_stroke(1.2 + sw.life * 1.6);
        let segs = 72usize;
        for s in 0..=segs {
            let a = (s as f32 / segs as f32) * TAU;
            let pt = point(px(cx + a.cos() * r), px(cy + a.sin() * r));
            if s == 0 {
                pb.move_to(pt);
            } else {
                pb.line_to(pt);
            }
        }
        if let Ok(path) = pb.build() {
            window.paint_path(
                path,
                pal.sample_hsla_lifted(sw.color_t, dsp.time, 0.45, (sw.life * 0.85).clamp(0.0, 1.0)),
            );
        }
    }

    // Crisp inner obsidian core rim
    window.paint_quad(quad(
        Bounds::new(point(px(cx - base_r), px(cy - base_r)), size(px(base_r * 2.0), px(base_r * 2.0))),
        px(base_r),
        hex_hsla(0x040712, 0.48),
        Edges::all(px(1.6)),
        pal.sample_hsla_lifted(0.25, dsp.time, 0.5, 0.90),
        BorderStyle::Solid,
    ));

    // Batch rays into 3 color bands + continuous closed glowing outer crown polygon
    let mut band_pbs = [round_stroke(1.75), round_stroke(1.75), round_stroke(1.75)];
    let mut crown_pb = round_stroke(1.65);
    let mut first_pt = point(px(cx), px(cy));

    for i in 0..rays {
        let t = i as f32 / rays as f32;
        let sym_t = if t < 0.5 { t * 2.0 } else { (1.0 - t) * 2.0 };
        let amp = sample_bin_interp(&dsp.bins, sym_t);
        let angle = t * TAU + dsp.time * 0.28;
        let r_in = base_r * (0.96 - amp * 0.05);
        let r_out = base_r + max_ray * (0.10 + amp * 1.02);
        let ix = cx + angle.cos() * r_in;
        let iy = cy + angle.sin() * r_in;
        let ox_p = cx + angle.cos() * r_out;
        let oy_p = cy + angle.sin() * r_out;

        let band = ((sym_t * 2.99) as usize).min(2);
        band_pbs[band].move_to(point(px(ix), px(iy)));
        band_pbs[band].line_to(point(px(ox_p), px(oy_p)));

        let out_pt = point(px(ox_p), px(oy_p));
        if i == 0 {
            first_pt = out_pt;
            crown_pb.move_to(out_pt);
        } else {
            crown_pb.line_to(out_pt);
        }

        if amp > 0.36 {
            let dot = (2.2 + amp * 2.6).clamp(2.0, 5.2);
            window.paint_quad(
                fill(
                    Bounds::new(point(px(ox_p - dot * 0.5), px(oy_p - dot * 0.5)), size(px(dot), px(dot))),
                    hex_hsla(0xFFFFFF, (0.55 + amp * 0.45).min(0.96)),
                )
                .corner_radii(px(dot * 0.5)),
            );
        }
    }
    crown_pb.line_to(first_pt);

    for (idx, pb) in band_pbs.into_iter().enumerate() {
        if let Ok(path) = pb.build() {
            let col = pal.sample_hsla_lifted(idx as f32 * 0.45 + 0.05, dsp.time, 0.22, 0.95);
            window.paint_path(path, col);
        }
    }
    if let Ok(crown) = crown_pb.build() {
        window.paint_path(
            crown,
            linear_gradient(
                135.0,
                linear_color_stop(pal.sample_hsla_lifted(0.0, dsp.time, 0.45, 0.92), 0.0),
                linear_color_stop(pal.sample_hsla_lifted(1.0, dsp.time, 0.45, 0.92), 1.0),
            ),
        );
    }
}

// ============================================================================
// 8. VINYL BLOOM — Hi-Fi 512px Crisp Spinning Disc + 96 Needle Laser Spikes
// ============================================================================
fn paint_vinyl_bloom(
    ox: f32,
    oy: f32,
    w: f32,
    h: f32,
    data: &CrispFrameData,
    window: &mut Window,
) {
    let dsp = &data.dsp;
    let pal = &data.palette;
    let cx = ox + w * 0.5;
    let cy = oy + h * 0.5;
    let min_dim = w.min(h);
    let disc_r = min_dim
        * (if data.is_compact { 0.30 } else { 0.275 })
        * (1.0 + dsp.beat_pulse * 0.035);
    let max_spike = min_dim * if data.is_compact { 0.19 } else { 0.22 };
    let spikes = adaptive_count(w, data.is_compact, 48, 76, 108);

    // 96-108 razor-sharp bilateral frequency spikes radiating cleanly around exact 1:1 circle
    let mut band_pbs = [round_stroke(1.8), round_stroke(1.8), round_stroke(1.8)];
    for i in 0..spikes {
        let t = i as f32 / spikes as f32;
        let sym_t = if t < 0.5 { t * 2.0 } else { (1.0 - t) * 2.0 };
        let amp = sample_bin_interp(&dsp.bins, sym_t);
        let peak = sample_bin_interp(&dsp.peaks, sym_t);
        let angle = t * TAU - FRAC_PI_2;

        let r0 = disc_r + 2.5;
        let r1 = r0 + max_spike * (0.05 + amp * 0.96);
        let band = ((sym_t * 2.99) as usize).min(2);
        band_pbs[band].move_to(point(px(cx + angle.cos() * r0), px(cy + angle.sin() * r0)));
        band_pbs[band].line_to(point(px(cx + angle.cos() * r1), px(cy + angle.sin() * r1)));

        if !data.is_compact && peak > 0.14 {
            let rp = r0 + max_spike * (0.07 + peak * 0.96) + 4.0;
            let px_x = cx + angle.cos() * rp;
            let px_y = cy + angle.sin() * rp;
            let dot = 2.4;
            window.paint_quad(
                fill(
                    Bounds::new(point(px(px_x - dot * 0.5), px(px_y - dot * 0.5)), size(px(dot), px(dot))),
                    pal.sample_hsla_lifted(sym_t, dsp.time, 0.72, 0.92),
                )
                .corner_radii(px(dot * 0.5)),
            );
        }
    }
    for (idx, pb) in band_pbs.into_iter().enumerate() {
        if let Ok(path) = pb.build() {
            let col = pal.sample_hsla_lifted(idx as f32 * 0.45 + 0.05, dsp.time, 0.20, 0.96);
            window.paint_path(path, col);
        }
    }

    // Counter-rotating ultra-crisp outer kinetic arcs
    if !data.is_compact {
        let arc_r = disc_r + max_spike * 0.74 + dsp.bass * 12.0;
        for arc in 0..2 {
            let start = -data.vinyl_angle * 1.35 + arc as f32 * PI;
            let segs = 32usize;
            let span = 1.25f32;
            let mut pb = round_stroke(1.6);
            for s in 0..=segs {
                let a = start + (s as f32 / segs as f32) * span;
                let pt = point(px(cx + a.cos() * arc_r), px(cy + a.sin() * arc_r));
                if s == 0 {
                    pb.move_to(pt);
                } else {
                    pb.line_to(pt);
                }
            }
            if let Ok(path) = pb.build() {
                window.paint_path(
                    path,
                    pal.sample_hsla_lifted(0.2 + arc as f32 * 0.55, dsp.time, 0.35, 0.80),
                );
            }
        }
    }

    // Exact 1:1 High-DPI Spinning Vinyl Disc Image (512px source -> zero oval distortion!)
    let disc_bounds = Bounds::new(
        point(px(cx - disc_r), px(cy - disc_r)),
        size(px(disc_r * 2.0), px(disc_r * 2.0)),
    );
    if let Some(ref disc_img) = data.vinyl_disc {
        let _ = window.paint_image(
            disc_bounds,
            disc_bounds,
            Corners::all(px(disc_r)),
            disc_img.clone(),
            0,
            false,
        );
    }

    // Razor-sharp metallic outer rim + inner label ring + spindle catchlight
    window.paint_quad(quad(
        disc_bounds,
        px(disc_r),
        hex_hsla(0x000000, 0.0),
        Edges::all(px(1.5)),
        pal.sample_hsla_lifted(0.35, dsp.time, 0.52, 0.88 + dsp.beat_pulse * 0.12),
        BorderStyle::Solid,
    ));
    let label_r = disc_r * 0.72;
    window.paint_quad(quad(
        Bounds::new(
            point(px(cx - label_r), px(cy - label_r)),
            size(px(label_r * 2.0), px(label_r * 2.0)),
        ),
        px(label_r),
        hex_hsla(0x000000, 0.0),
        Edges::all(px(1.0)),
        hex_hsla(0xFFFFFF, 0.24),
        BorderStyle::Solid,
    ));
    let spindle_r = (disc_r * 0.095).max(3.0);
    window.paint_quad(quad(
        Bounds::new(
            point(px(cx - spindle_r), px(cy - spindle_r)),
            size(px(spindle_r * 2.0), px(spindle_r * 2.0)),
        ),
        px(spindle_r),
        hex_hsla(0x050812, 0.92),
        Edges::all(px(1.2)),
        pal.sample_hsla_lifted(0.2, dsp.time, 0.5, 0.85),
        BorderStyle::Solid,
    ));
}

// ============================================================================
// 9. ORBITAL RINGS — 4 Tilted 3D Harmonic Plasma Orbits (Razor HiDPI Vectors)
// ============================================================================
fn paint_orbital_rings(
    ox: f32,
    oy: f32,
    w: f32,
    h: f32,
    data: &CrispFrameData,
    window: &mut Window,
) {
    let dsp = &data.dsp;
    let pal = &data.palette;
    let cx = ox + w * 0.5;
    let cy = oy + h * 0.5;
    let max_r = w.min(h) * 0.43;

    // Sharp glowing singularity pearl at center
    let core_r = (max_r * (0.055 + dsp.beat_pulse * 0.025)).clamp(3.0, 14.0);
    window.paint_quad(
        fill(
            Bounds::new(point(px(cx - core_r), px(cy - core_r)), size(px(core_r * 2.0), px(core_r * 2.0))),
            hex_hsla(0xFFFFFF, 0.92),
        )
        .corner_radii(px(core_r)),
    );

    let ring_count = if data.is_compact { 3 } else { 4 };
    let segs = adaptive_count(w, data.is_compact, 54, 96, 144);

    for ring in 0..ring_count {
        let rt = ring as f32 / (ring_count - 1).max(1) as f32;
        let base_r = max_r * (0.38 + rt * 0.56);
        let tilt_angle = dsp.time * (0.42 - rt * 0.16) + ring as f32 * 0.88;
        let squash = 0.42 + (dsp.time * 0.55 + ring as f32 * 1.3).sin().abs() * 0.48;
        let cos_t = tilt_angle.cos();
        let sin_t = tilt_angle.sin();
        let spin = dsp.time * (0.85 + rt * 0.5) * if ring % 2 == 0 { 1.0 } else { -1.0 };

        let mut pb = round_stroke(if data.is_compact { 1.4 } else { 1.9 });
        let mut core_pb = round_stroke(0.85);
        let mut nodes: Vec<(f32, f32, f32)> = Vec::with_capacity(4);

        for s in 0..=segs {
            let u = (s % segs) as f32 / segs as f32;
            let theta = u * TAU + spin;
            let amp = sample_bin_interp(&dsp.bins, (u * 2.0).fract());
            let harm = (theta * (3.0 + ring as f32) - dsp.time * 2.2).sin() * (0.06 + amp * 0.24)
                + (theta * 5.0 + dsp.time * 3.1).cos() * (0.03 + amp * 0.11);
            let rr = base_r * (1.0 + harm + dsp.beat_pulse * 0.07);

            let lx = theta.cos() * rr;
            let ly = theta.sin() * rr * squash;
            let pt = point(
                px(cx + lx * cos_t - ly * sin_t),
                px(cy + lx * sin_t + ly * cos_t),
            );
            if s == 0 {
                pb.move_to(pt);
                core_pb.move_to(pt);
            } else {
                pb.line_to(pt);
                core_pb.line_to(pt);
            }
            if s < segs && s.is_multiple_of((segs / 3).max(1)) {
                nodes.push((cx + lx * cos_t - ly * sin_t, cy + lx * sin_t + ly * cos_t, amp));
            }
        }

        if let Ok(path) = pb.build() {
            window.paint_path(
                path,
                linear_gradient(
                    135.0,
                    linear_color_stop(pal.sample_hsla(rt * 0.6, dsp.time, 0.94), 0.0),
                    linear_color_stop(pal.sample_hsla((rt * 0.6 + 0.4).min(1.0), dsp.time, 0.94), 1.0),
                ),
            );
        }
        if let Ok(core) = core_pb.build() {
            window.paint_path(core, hex_hsla(0xFFFFFF, 0.52));
        }

        for (nx, ny, amp) in nodes {
            let sz = (4.0 + amp * 4.5).clamp(3.5, 9.5);
            window.paint_quad(
                fill(
                    Bounds::new(point(px(nx - sz * 0.5), px(ny - sz * 0.5)), size(px(sz), px(sz))),
                    pal.sample_hsla_lifted(rt, dsp.time, 0.72, 0.96),
                )
                .corner_radii(px(sz * 0.5)),
            );
        }
    }
}

// ============================================================================
// 10. NEBULA PARTICLES — 3D Crisp Starfield, Diamond Flares & Constellation Web
// ============================================================================
fn paint_nebula_particles(
    ox: f32,
    oy: f32,
    w: f32,
    h: f32,
    data: &CrispFrameData,
    window: &mut Window,
) {
    let dsp = &data.dsp;
    let pal = &data.palette;
    let cx = ox + w * 0.5;
    let cy = oy + h * 0.5;
    let focal = w.min(h) * 0.74;

    let mut projected: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(data.stars.len());
    let limit = if data.is_compact {
        data.stars.len().min(72)
    } else {
        data.stars.len()
    };

    for (idx, st) in data.stars.iter().take(limit).enumerate() {
        let inv_z = 1.0 / st.z.max(0.08);
        let sx = cx + st.x * focal * inv_z;
        let sy = cy + st.y * focal * inv_z;
        if sx < ox - 12.0 || sx > ox + w + 12.0 || sy < oy - 12.0 || sy > oy + h + 12.0 {
            continue;
        }
        let depth = (1.0 - (st.z / 2.55)).clamp(0.06, 1.0);
        let b_amp = dsp.bins[idx % NUM_BINS];
        let sz = (1.5 + depth * 4.2 * (0.75 + b_amp * 0.65 + dsp.beat_pulse * 0.3)).clamp(1.4, 7.5);
        let col = pal.sample_hsla_lifted(st.hue_t, dsp.time, 0.45 + depth * 0.45, (0.35 + depth * 0.65).min(0.98));

        // Razor-sharp star core
        window.paint_quad(
            fill(
                Bounds::new(point(px(sx - sz * 0.5), px(sy - sz * 0.5)), size(px(sz), px(sz))),
                col,
            )
            .corner_radii(px(sz * 0.5)),
        );

        // Crisp 4-point optical diffraction cross on bright foreground stars
        if !data.is_compact && depth > 0.74 && b_amp > 0.25 {
            let arm = sz * (1.8 + dsp.treble * 1.4);
            let flare_c = hex_hsla(0xFFFFFF, (depth * 0.55).min(0.70));
            window.paint_quad(fill(
                Bounds::new(point(px(sx - arm), px(sy - 0.45)), size(px(arm * 2.0), px(0.9))),
                flare_c,
            ));
            window.paint_quad(fill(
                Bounds::new(point(px(sx - 0.45), px(sy - arm)), size(px(0.9), px(arm * 2.0))),
                flare_c,
            ));
        }

        if depth > 0.36 {
            projected.push((sx, sy, depth, st.hue_t));
        }
    }

    // Ultra-crisp 1px constellation lines connecting foreground stars
    if !data.is_compact {
        let max_dist = w.min(h) * 0.22;
        let max_d2 = max_dist * max_dist;
        let n = projected.len().min(60);
        let mut web_pb = round_stroke(0.95);
        let mut any = false;
        for i in 0..n {
            let (x0, y0, _, _) = projected[i];
            for &(x1, y1, _, _) in &projected[(i + 1)..n] {
                let dx = x1 - x0;
                let dy = y1 - y0;
                if dx * dx + dy * dy < max_d2 {
                    web_pb.move_to(point(px(x0), px(y0)));
                    web_pb.line_to(point(px(x1), px(y1)));
                    any = true;
                }
            }
        }
        if any && let Ok(web) = web_pb.build() {
            window.paint_path(
                web,
                linear_gradient(
                    135.0,
                    linear_color_stop(pal.sample_hsla(0.15, dsp.time, 0.30 + dsp.mid * 0.35), 0.0),
                    linear_color_stop(pal.sample_hsla(0.85, dsp.time, 0.30 + dsp.mid * 0.35), 1.0),
                ),
            );
        }
    }
}

// ============================================================================
// 11. HYPER TUNNEL — Crisp 3D Laser Polygon Warp Rings
// ============================================================================
fn paint_hyper_tunnel(
    ox: f32,
    oy: f32,
    w: f32,
    h: f32,
    data: &CrispFrameData,
    window: &mut Window,
) {
    let dsp = &data.dsp;
    let pal = &data.palette;
    let cx = ox + w * 0.5 + (dsp.time * 0.75).sin() * w * 0.05;
    let cy = oy + h * 0.5 + (dsp.time * 0.58).cos() * h * 0.05;
    let focal = w.min(h) * 0.84;

    let ring_count = adaptive_count(w, data.is_compact, 10, 16, 22);
    let sides = if data.is_compact { 24 } else { 36 };
    let morph = (dsp.time * 0.25).sin() * 0.5 + 0.5;
    let lobes = 6.0 + (morph * 2.0).floor() * 2.0;

    // Draw farthest -> nearest for clean depth ordering
    for r_i in (0..ring_count).rev() {
        let raw_z = ((r_i as f32 / ring_count as f32) - data.tunnel_phase.fract()).rem_euclid(1.0);
        let z = 0.12 + raw_z * 2.6;
        let depth = (1.0 - raw_z).clamp(0.05, 1.0);
        let inv_z = 1.0 / z;

        let twist = dsp.time * 0.55 + raw_z * 2.4 + dsp.beat_pulse * 0.18;
        let ring_amp = sample_bin_interp(&dsp.bins, raw_z);
        let stroke = (0.75 + depth * 1.85).clamp(0.75, 2.6);
        let mut pb = round_stroke(stroke);

        for s in 0..=sides {
            let u = (s % sides) as f32 / sides as f32;
            let theta = u * TAU + twist;
            let rib = (theta * lobes).cos() * (0.10 + ring_amp * 0.14);
            let rad_3d = (0.76 + rib + ring_amp * 0.28) * focal * inv_z;
            let pt = point(
                px(cx + theta.cos() * rad_3d),
                px(cy + theta.sin() * rad_3d * 0.78),
            );
            if s == 0 {
                pb.move_to(pt);
            } else {
                pb.line_to(pt);
            }
        }

        if let Ok(path) = pb.build() {
            let flash = if depth > 0.72 { dsp.beat_pulse * 0.55 } else { 0.0 };
            let alpha = (depth.powf(1.25) * (0.68 + ring_amp * 0.35 + flash)).clamp(0.08, 0.98);
            let col = pal.sample_hsla_lifted(
                (raw_z * 0.85 + dsp.time * 0.08).fract(),
                dsp.time,
                (0.18 + flash * 0.65).min(0.85),
                alpha,
            );
            window.paint_path(path, col);
        }
    }
}

// ============================================================================
// 12. CYBER TERRAIN — 4K HiDPI 3D Perspective Synthwave Grid & Retro Sun
// ============================================================================
fn paint_cyber_terrain(
    ox: f32,
    oy: f32,
    w: f32,
    h: f32,
    data: &CrispFrameData,
    window: &mut Window,
) {
    let dsp = &data.dsp;
    let pal = &data.palette;
    let cx = ox + w * 0.5;
    let horizon_y = oy + h * if data.is_compact { 0.34 } else { 0.37 };

    // Razor-sharp Synthwave Retro Sun (circular gradient + crisp horizontal horizon scanline cutouts)
    let sun_r = h * (if data.is_compact { 0.22 } else { 0.21 }) * (1.0 + dsp.beat_pulse * 0.045);
    let sun_cy = horizon_y - sun_r * 0.16;
    let sun_bounds = Bounds::new(
        point(px(cx - sun_r), px(sun_cy - sun_r)),
        size(px(sun_r * 2.0), px(sun_r * 2.0)),
    );
    window.paint_quad(
        fill(
            sun_bounds,
            linear_gradient(
                180.0,
                linear_color_stop(pal.sample_hsla_lifted(0.08, dsp.time, 0.45, 0.96), 0.0),
                linear_color_stop(pal.sample_hsla(0.55, dsp.time, 0.88), 0.78),
            ),
        )
        .corner_radii(px(sun_r)),
    );
    // Crisp dark OLED horizon scanline slices across lower half of the sun
    let obsidian_cut = hex_hsla(0x040712, 0.96);
    for slice in 0..5 {
        let st = slice as f32 / 5.0;
        let sy = sun_cy + sun_r * (0.04 + st * 0.68);
        if sy < horizon_y {
            let cut_h = (1.2 + st * 3.6).clamp(1.2, 5.0);
            window.paint_quad(fill(
                Bounds::new(point(px(cx - sun_r - 2.0), px(sy)), size(px(sun_r * 2.0 + 4.0), px(cut_h))),
                obsidian_cut,
            ));
        }
    }
    // Mask lower portion of sun cleanly below horizon line
    window.paint_quad(fill(
        Bounds::new(
            point(px(cx - sun_r - 2.0), px(horizon_y)),
            size(px(sun_r * 2.0 + 4.0), px(sun_r * 1.2)),
        ),
        hex_hsla(0x040712, 0.82),
    ));

    // Crisp neon horizon laser bar
    window.paint_quad(fill(
        Bounds::new(point(px(ox), px(horizon_y - 0.8)), size(px(w), px(1.6))),
        pal.sample_hsla_lifted(0.55, dsp.time, 0.55, 0.90 + dsp.beat_pulse * 0.10),
    ));

    if data.terrain_rows.is_empty() {
        return;
    }

    // 3D Perspective Grid projection at native HiDPI coordinates
    let rows_to_draw = if data.is_compact {
        data.terrain_rows.len().min(14)
    } else {
        data.terrain_rows.len()
    };
    let cols_step = if data.is_compact { 2 } else { 1 };
    let cam_y = 0.72f32;
    let fov_x = w * 0.92;
    let fov_y = h * 1.05;

    let mut prev_row_pts: Vec<(f32, f32, f32)> = Vec::new();
    let mut lon_pb = round_stroke(if data.is_compact { 0.85 } else { 1.05 });
    let mut lon_any = false;

    for r_rev in (0..rows_to_draw).rev() {
        let row_data = &data.terrain_rows[r_rev];
        let z_norm = (r_rev as f32 + (1.0 - data.terrain_scroll)) / rows_to_draw as f32;
        let z = 0.38 + z_norm * 4.4;
        let inv_z = 1.0 / z;
        let depth_fade = (1.0 - z_norm).clamp(0.08, 1.0).powf(0.82);

        let mut curr_pts: Vec<(f32, f32, f32)> = Vec::with_capacity(TERRAIN_COLS);
        let mut c = 0usize;
        while c < TERRAIN_COLS {
            let u = c as f32 / (TERRAIN_COLS - 1) as f32;
            let world_x = (u - 0.5) * 4.8;
            let elev = row_data[c] * 0.96;
            let sx = cx + world_x * fov_x * inv_z;
            let sy = horizon_y + (cam_y - elev) * fov_y * inv_z;
            curr_pts.push((sx, sy, elev));
            c += cols_step;
        }

        // Accumulate perspective longitudinal depth lines
        if prev_row_pts.len() == curr_pts.len() {
            for i in 0..curr_pts.len() {
                let (x0, y0, _) = prev_row_pts[i];
                let (x1, y1, _) = curr_pts[i];
                if (x0 < ox - 40.0 && x1 < ox - 40.0) || (x0 > ox + w + 40.0 && x1 > ox + w + 40.0) {
                    continue;
                }
                if y0 > oy + h + 30.0 && y1 > oy + h + 30.0 {
                    continue;
                }
                lon_pb.move_to(point(px(x0), px(y0)));
                lon_pb.line_to(point(px(x1), px(y1)));
                lon_any = true;
            }
        }

        // Paint crisp latitudinal neon mountain ridge row (per-row thickness & color gradient)
        let mut lat_pb = round_stroke((0.85 + depth_fade * 1.15).clamp(0.8, 2.2));
        let mut max_elev = 0.0f32;
        for (idx, &(sx, sy, elev)) in curr_pts.iter().enumerate() {
            if elev > max_elev {
                max_elev = elev;
            }
            let pt = point(px(sx), px(sy));
            if idx == 0 {
                lat_pb.move_to(pt);
            } else {
                lat_pb.line_to(pt);
            }
        }
        if let Ok(lat_path) = lat_pb.build() {
            let lift = (max_elev * 0.28).clamp(0.05, 0.45);
            let alpha = (depth_fade * (0.55 + max_elev * 0.45)).clamp(0.10, 0.96);
            window.paint_path(
                lat_path,
                linear_gradient(
                    90.0,
                    linear_color_stop(pal.sample_hsla_lifted(0.92, dsp.time, lift, alpha), 0.0),
                    linear_color_stop(pal.sample_hsla_lifted(0.12, dsp.time, lift, alpha), 1.0),
                ),
            );
        }

        prev_row_pts = curr_pts;
    }

    if lon_any && let Ok(lon_path) = lon_pb.build() {
        window.paint_path(
            lon_path,
            linear_gradient(
                180.0,
                linear_color_stop(pal.sample_hsla(0.70, dsp.time, 0.16), 0.0),
                linear_color_stop(pal.sample_hsla(0.30, dsp.time, 0.56), 1.0),
            ),
        );
    }
}
