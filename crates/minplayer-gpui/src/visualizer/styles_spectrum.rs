//! Spectrum-family Shader/VJ styles:
//! 1. PrismBars   — Crystal HDR spectrum bars with gravity laser peak caps & mirror floor
//! 2. MirrorPulse — Center-horizon symmetric capsules with beat-emitted vertical micro-sparks
//! 3. LedMatrix   — Illuminated Hi-Fi studio rack segmented LED columns with peak bricks

use super::dsp::{DspSnapshot, NUM_BINS};
use super::hdr_buffer::{HdrCanvas, WarpMode};
use super::palette::{ResolvedPalette, lerp_rgb};

#[derive(Clone, Copy)]
pub struct PulseSpark {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub life: f32,
    pub color_t: f32,
}

pub fn render_prism_bars(
    canvas: &mut HdrCanvas,
    dsp: &DspSnapshot,
    pal: &ResolvedPalette,
    trail: f32,
    is_compact: bool,
) {
    let decay = (trail * 0.34).clamp(0.0, 0.32);
    canvas.fade_and_warp(decay, WarpMode::None);

    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let pad_x = (w * 0.035).max(8.0);
    let floor_y = h * (if is_compact { 0.86 } else { 0.80 });
    let max_h = floor_y - h * 0.08;
    let bars = if is_compact { 28 } else { 48 };
    let gap = if is_compact { 2.2 } else { 3.2 };
    let bar_w = ((w - pad_x * 2.0 - gap * (bars - 1) as f32) / bars as f32).max(2.0);

    // Subtle studio dB reference gridlines
    if !is_compact {
        let grid_col = pal.sample_scaled(0.35, dsp.time, 0.045);
        for g in 1..=3 {
            let gy = floor_y - max_h * (g as f32 * 0.28);
            canvas.add_aa_segment(pad_x, gy, w - pad_x, gy, 0.75, grid_col);
        }
    }

    // Glowing mirror horizon line
    let horizon_col = pal.sample_scaled(0.5, dsp.time, 0.24 + dsp.bass * 0.35);
    canvas.add_aa_segment(pad_x * 0.6, floor_y + 1.0, w - pad_x * 0.6, floor_y + 1.0, 1.4, horizon_col);

    for i in 0..bars {
        let t = i as f32 / (bars - 1).max(1) as f32;
        let bin_f = t * (NUM_BINS - 1) as f32;
        let b0 = bin_f as usize;
        let b1 = (b0 + 1).min(NUM_BINS - 1);
        let frac = bin_f - b0 as f32;
        let amp = (dsp.bins[b0] * (1.0 - frac) + dsp.bins[b1] * frac).clamp(0.02, 1.12);
        let peak = (dsp.peaks[b0] * (1.0 - frac) + dsp.peaks[b1] * frac).clamp(amp, 1.15);

        let bh = (max_h * amp).max(3.5);
        let x = pad_x + i as f32 * (bar_w + gap);
        let y_top = (floor_y - bh).max(4.0);

        let base_c = pal.sample(t, dsp.time);
        let top_c = lerp_rgb(pal.sample((t + 0.22).min(1.0), dsp.time), [1.0, 1.0, 1.0], 0.12 + amp * 0.14);
        let gain = 0.72 + amp * 0.95 + dsp.beat_pulse * 0.22;
        let col_bot = [base_c[0] * gain * 0.42, base_c[1] * gain * 0.42, base_c[2] * gain * 0.42];
        let col_top = [top_c[0] * gain * 1.18, top_c[1] * gain * 1.18, top_c[2] * gain * 1.18];

        // Primary glossy crystal bar
        canvas.add_crystal_bar(x, y_top, bar_w, floor_y - y_top, col_bot, col_top, 0.16 * amp);

        // Mirror floor reflection (soft inverted fade)
        let refl_h = ((floor_y - y_top) * 0.28).min(h - floor_y - 3.0);
        if refl_h > 2.0 {
            let r_top = [base_c[0] * 0.28 * amp, base_c[1] * 0.28 * amp, base_c[2] * 0.28 * amp];
            canvas.add_crystal_bar(x, floor_y + 2.5, bar_w, refl_h, [0.0, 0.0, 0.0], r_top, 0.0);
        }

        // True gravity peak-hold laser cap
        let peak_y = (floor_y - max_h * peak - 3.5).max(3.0);
        let cap_col = lerp_rgb(top_c, [1.4, 1.4, 1.45], 0.52);
        canvas.add_crystal_bar(x, peak_y, bar_w, 2.5, cap_col, cap_col, 0.12);
    }
}

pub fn render_mirror_pulse(
    canvas: &mut HdrCanvas,
    dsp: &DspSnapshot,
    pal: &ResolvedPalette,
    sparks: &mut Vec<PulseSpark>,
    trail: f32,
    dt: f32,
    is_compact: bool,
) {
    let decay = (trail * 0.45).clamp(0.0, 0.42);
    canvas.fade_and_warp(decay, WarpMode::None);

    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let mid_y = h * 0.5;
    let pad_x = (w * 0.04).max(8.0);
    let bars: usize = if is_compact { 30 } else { 52 };
    let gap = if is_compact { 2.0 } else { 3.0 };
    let bar_w = ((w - pad_x * 2.0 - gap * (bars - 1) as f32) / bars as f32).max(2.0);
    let max_half = h * 0.43;

    // Glowing central horizon laser beam
    let spine = pal.sample_scaled(0.45, dsp.time, 0.42 + dsp.sub_bass * 0.85 + dsp.beat_pulse * 0.6);
    canvas.add_aa_segment(pad_x * 0.5, mid_y, w - pad_x * 0.5, mid_y, 2.2 + dsp.beat_pulse * 1.5, spine);

    // Symmetrical mirrored spectrum (low frequencies centered, highs radiating outward)
    for i in 0..bars {
        let t = i as f32 / (bars - 1).max(1) as f32;
        let center_dist = (t - 0.5).abs() * 2.0; // 0 at center (bass), 1 at edges (treble)
        let bin_idx = ((center_dist * (NUM_BINS - 1) as f32) as usize).min(NUM_BINS - 1);
        let amp = dsp.bins[bin_idx].clamp(0.02, 1.1);
        let half_h = (max_half * amp).max(3.0);
        let x = pad_x + i as f32 * (bar_w + gap);

        let c_mid = pal.sample(center_dist * 0.65, dsp.time);
        let c_tip = lerp_rgb(pal.sample((center_dist * 0.65 + 0.35).min(1.0), dsp.time), [1.0, 1.0, 1.0], 0.28);
        let power = 0.75 + amp * 1.05 + dsp.beat_pulse * 0.3;
        let col_inner = [c_mid[0] * power * 0.72, c_mid[1] * power * 0.72, c_mid[2] * power * 0.72];
        let col_outer = [c_tip[0] * power * 1.15, c_tip[1] * power * 1.15, c_tip[2] * power * 1.15];

        // Upper capsule
        canvas.add_crystal_bar(x, mid_y - half_h, bar_w, half_h, col_inner, col_outer, 0.25 * amp);
        // Lower mirrored capsule
        canvas.add_crystal_bar(x, mid_y, bar_w, half_h, col_outer, col_inner, 0.25 * amp);

        // Emit micro-sparks on strong peaks/beats
        if !is_compact && (dsp.beat_onset || amp > 0.72) && sparks.len() < 120 && i.is_multiple_of(3) {
            let dir = if (i + dsp.beat_count as usize).is_multiple_of(2) { -1.0 } else { 1.0 };
            let jitter = ((i as f32 * 17.3 + dsp.time * 23.0).sin()) * 22.0;
            sparks.push(PulseSpark {
                x: x + bar_w * 0.5,
                y: mid_y + dir * half_h,
                vx: jitter,
                vy: dir * (70.0 + amp * 130.0),
                life: 1.0,
                color_t: t,
            });
        }
    }

    // Update & paint micro-sparks
    sparks.retain_mut(|sp| {
        sp.x += sp.vx * dt;
        sp.y += sp.vy * dt;
        sp.vy *= (1.0 - 1.6 * dt).max(0.5);
        sp.life -= dt * 1.65;
        if sp.life <= 0.0 || sp.y < -8.0 || sp.y > h + 8.0 {
            return false;
        }
        let col = pal.sample_scaled(sp.color_t, dsp.time, sp.life * 1.65);
        canvas.add_glow_dot(sp.x, sp.y, 2.2 + sp.life * 2.6, col, sp.life * 0.75);
        true
    });
}

pub fn render_led_matrix(
    canvas: &mut HdrCanvas,
    dsp: &DspSnapshot,
    pal: &ResolvedPalette,
    trail: f32,
    is_compact: bool,
) {
    let decay = (trail * 0.24).clamp(0.0, 0.22);
    canvas.fade_and_warp(decay, WarpMode::None);

    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let pad_x = (w * 0.04).max(8.0);
    let pad_y = (h * 0.09).max(6.0);
    let cols = if is_compact { 22 } else { 32 };
    let rows = if is_compact { 9 } else { 16 };
    let gap_x = if is_compact { 2.5 } else { 3.5 };
    let gap_y = if is_compact { 2.0 } else { 2.8 };

    let cell_w = ((w - pad_x * 2.0 - gap_x * (cols - 1) as f32) / cols as f32).max(3.0);
    let cell_h = ((h - pad_y * 2.0 - gap_y * (rows - 1) as f32) / rows as f32).max(2.5);
    let bottom_y = h - pad_y;

    for c in 0..cols {
        let ct = c as f32 / (cols - 1).max(1) as f32;
        let b_idx = ((ct * (NUM_BINS - 1) as f32) as usize).min(NUM_BINS - 1);
        let amp = dsp.bins[b_idx].clamp(0.0, 1.05);
        let peak = dsp.peaks[b_idx].clamp(amp, 1.05);
        let lit_rows = ((amp * rows as f32).round() as usize).min(rows);
        let peak_row = ((peak * (rows - 1) as f32).round() as usize).min(rows - 1);
        let x = pad_x + c as f32 * (cell_w + gap_x);

        for r in 0..rows {
            let rt = r as f32 / (rows - 1).max(1) as f32;
            let y = bottom_y - (r as f32 + 1.0) * cell_h - r as f32 * gap_y;

            if r == peak_row && peak > 0.08 {
                // Incandescent floating peak brick
                let pc = lerp_rgb(pal.sample(rt, dsp.time), [1.35, 1.35, 1.35], 0.72);
                canvas.add_crystal_bar(x, y, cell_w, cell_h, pc, pc, 0.35);
            } else if r < lit_rows {
                // Lit Hi-Fi LED brick (brighter & hotter near top of stack)
                let col = pal.sample(rt, dsp.time);
                let boost = 0.85 + rt * 0.85 + dsp.beat_pulse * 0.22;
                let led_c = [col[0] * boost, col[1] * boost, col[2] * boost];
                let led_hi = lerp_rgb(led_c, [1.2, 1.2, 1.2], 0.18 + rt * 0.2);
                canvas.add_crystal_bar(x, y, cell_w, cell_h, led_c, led_hi, 0.22);
            } else {
                // Sleek dark obsidian unlit LED glass cell grid
                let dim = [0.0042, 0.0062, 0.0115];
                canvas.add_crystal_bar(x, y, cell_w, cell_h, dim, dim, 0.0);
            }
        }
    }
}
