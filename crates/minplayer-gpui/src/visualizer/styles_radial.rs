//! Radial & Artistic Shader/VJ styles:
//! 7. SolarHalo    — Radiant frequency corona, solar flare spikes & beat-triggered shockwaves
//! 8. VinylBloom   — Spinning circular Album-Art vinyl disc + 72 needle laser spikes & bass halo
//! 9. OrbitalRings — 4 tilted 3D harmonic plasma orbits with silky swirled light trails

use super::dsp::{DspSnapshot, NUM_BINS};
use super::hdr_buffer::{HdrCanvas, VinylArtBuffer, WarpMode};
use super::palette::{ResolvedPalette, lerp_rgb};
use std::f32::consts::TAU;

#[derive(Clone, Copy)]
pub struct ShockwaveRing {
    pub radius: f32,
    pub speed: f32,
    pub life: f32,
    pub color_t: f32,
}

pub fn render_solar_halo(
    canvas: &mut HdrCanvas,
    dsp: &DspSnapshot,
    pal: &ResolvedPalette,
    shockwaves: &mut Vec<ShockwaveRing>,
    trail: f32,
    dt: f32,
    is_compact: bool,
) {
    let decay = (0.46 + trail * 0.32).clamp(0.26, 0.78);
    canvas.fade_and_warp(
        decay,
        WarpMode::RadialZoom {
            zoom: 1.022 + dsp.beat_pulse * 0.025,
            swirl: 0.005,
        },
    );

    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let cx = w * 0.5;
    let cy = h * 0.5;
    let min_dim = w.min(h);
    let base_r = min_dim * (0.21 + dsp.sub_bass * 0.045 + dsp.beat_pulse * 0.025);
    let max_ray = min_dim * 0.25;

    if dsp.beat_onset && shockwaves.len() < 8 {
        shockwaves.push(ShockwaveRing {
            radius: base_r * 0.95,
            speed: min_dim * (0.52 + dsp.bass * 0.45),
            life: 1.0,
            color_t: (dsp.time * 0.22).fract(),
        });
    }

    // Pulsing central plasma sun core (clean jewel intensity, never washes out petals)
    let core_col = pal.sample_scaled(0.25, dsp.time, 0.22 + dsp.sub_bass * 0.38 + dsp.beat_pulse * 0.28);
    canvas.add_glow_dot(cx, cy, base_r * 0.92, core_col, 0.18 + dsp.beat_pulse * 0.22);

    // Continuous radial frequency corona + radiant solar flare spikes
    let rays = if is_compact { 40 } else { 64 };
    let mut prev_x = 0.0f32;
    let mut prev_y = 0.0f32;
    let mut first_x = 0.0f32;
    let mut first_y = 0.0f32;

    for i in 0..rays {
        let t = i as f32 / rays as f32;
        // Symmetrical bilateral frequency mapping around the circle
        let sym_t = if t < 0.5 { t * 2.0 } else { (1.0 - t) * 2.0 };
        let bin_idx = ((sym_t * (NUM_BINS - 1) as f32) as usize).min(NUM_BINS - 1);
        let amp = dsp.bins[bin_idx];
        let angle = t * TAU + dsp.time * 0.28;

        let r_inner = base_r * (0.94 - amp * 0.08);
        let r_outer = base_r + max_ray * (0.12 + amp * 1.05);
        let ix = cx + angle.cos() * r_inner;
        let iy = cy + angle.sin() * r_inner;
        let ox = cx + angle.cos() * r_outer;
        let oy = cy + angle.sin() * r_outer;

        let col = pal.sample(t, dsp.time);
        let energy = 0.78 + amp * 1.25 + dsp.beat_pulse * 0.35;
        let ray_col = [col[0] * energy, col[1] * energy, col[2] * energy];
        canvas.add_aa_segment(ix, iy, ox, oy, if is_compact { 1.4 } else { 2.0 }, ray_col);

        if amp > 0.35 {
            let tip_col = lerp_rgb(ray_col, [1.3, 1.3, 1.35], 0.45);
            canvas.add_glow_dot(ox, oy, 2.5 + amp * 4.0, tip_col, amp * 0.55);
        }

        // Closed glowing halo ring connecting outer tips
        if i == 0 {
            first_x = ox;
            first_y = oy;
        } else {
            let ring_col = [col[0] * 0.65, col[1] * 0.65, col[2] * 0.65];
            canvas.add_aa_segment(prev_x, prev_y, ox, oy, 1.5, ring_col);
        }
        prev_x = ox;
        prev_y = oy;
    }
    let close_col = pal.sample_scaled(0.0, dsp.time, 0.65);
    canvas.add_aa_segment(prev_x, prev_y, first_x, first_y, 1.5, close_col);

    // Expanding beat shockwave rings
    shockwaves.retain_mut(|sw| {
        sw.radius += sw.speed * dt;
        sw.life -= dt * 1.35;
        if sw.life <= 0.0 || sw.radius > w.max(h) * 0.75 {
            return false;
        }
        let segs = 48usize;
        let col = pal.sample_scaled(sw.color_t, dsp.time, sw.life * 1.1);
        for s in 0..segs {
            let a0 = (s as f32 / segs as f32) * TAU;
            let a1 = ((s + 1) as f32 / segs as f32) * TAU;
            canvas.add_aa_segment(
                cx + a0.cos() * sw.radius,
                cy + a0.sin() * sw.radius,
                cx + a1.cos() * sw.radius,
                cy + a1.sin() * sw.radius,
                1.6 + sw.life * 1.5,
                col,
            );
        }
        true
    });
}

pub fn render_vinyl_bloom(
    canvas: &mut HdrCanvas,
    dsp: &DspSnapshot,
    pal: &ResolvedPalette,
    art: Option<&VinylArtBuffer>,
    vinyl_angle: f32,
    trail: f32,
    is_compact: bool,
) {
    let decay = (0.48 + trail * 0.34).clamp(0.25, 0.82);
    canvas.fade_and_warp(
        decay,
        WarpMode::RadialZoom {
            zoom: 1.012 + dsp.beat_pulse * 0.015,
            swirl: 0.0,
        },
    );

    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let cx = w * 0.5;
    let cy = h * 0.5;
    let min_dim = w.min(h);
    let disc_r = min_dim * (if is_compact { 0.30 } else { 0.275 }) * (1.0 + dsp.beat_pulse * 0.045);
    let max_spike = min_dim * (if is_compact { 0.20 } else { 0.23 });

    // Ambient bass halo behind the vinyl record
    let halo_c = pal.sample_scaled(0.3, dsp.time, 0.16 + dsp.sub_bass * 0.30 + dsp.beat_pulse * 0.22);
    canvas.add_glow_dot(cx, cy, disc_r * 1.48, halo_c, 0.0);

    // 72 needle-sharp symmetric laser spikes radiating around the vinyl circumference
    let spikes = if is_compact { 44 } else { 72 };
    for i in 0..spikes {
        let t = i as f32 / spikes as f32;
        let sym_t = if t < 0.5 { t * 2.0 } else { (1.0 - t) * 2.0 };
        let b_idx = ((sym_t * (NUM_BINS - 1) as f32) as usize).min(NUM_BINS - 1);
        let amp = dsp.bins[b_idx];
        let peak = dsp.peaks[b_idx];
        let angle = t * TAU - std::f32::consts::FRAC_PI_2;

        let r0 = disc_r + 2.5;
        let r1 = r0 + max_spike * (0.06 + amp * 0.98);
        let x0 = cx + angle.cos() * r0;
        let y0 = cy + angle.sin() * r0;
        let x1 = cx + angle.cos() * r1;
        let y1 = cy + angle.sin() * r1;

        let col = pal.sample(sym_t, dsp.time);
        let gain = 0.85 + amp * 1.15 + dsp.beat_pulse * 0.3;
        canvas.add_aa_segment(
            x0,
            y0,
            x1,
            y1,
            if is_compact { 1.3 } else { 1.85 },
            [col[0] * gain, col[1] * gain, col[2] * gain],
        );

        // Floating radial peak star dot
        if !is_compact && peak > 0.16 {
            let rp = r0 + max_spike * (0.08 + peak * 0.98) + 3.5;
            let px = cx + angle.cos() * rp;
            let py = cy + angle.sin() * rp;
            let pc = lerp_rgb(col, [1.3, 1.3, 1.35], 0.65);
            canvas.add_glow_dot(px, py, 2.2, pc, 0.55);
        }
    }

    // Counter-rotating luminous energy arcs framing the vinyl
    if !is_compact {
        let arc_r = disc_r + max_spike * 0.72 + dsp.bass * 12.0;
        for arc in 0..2 {
            let start = -vinyl_angle * 1.35 + arc as f32 * std::f32::consts::PI;
            let segs = 22usize;
            let span = 1.25f32;
            let col = pal.sample_scaled(0.2 + arc as f32 * 0.55, dsp.time, 0.55 + dsp.mid * 0.65);
            for s in 0..segs {
                let a0 = start + (s as f32 / segs as f32) * span;
                let a1 = start + ((s + 1) as f32 / segs as f32) * span;
                canvas.add_aa_segment(
                    cx + a0.cos() * arc_r,
                    cy + a0.sin() * arc_r,
                    cx + a1.cos() * arc_r,
                    cy + a1.sin() * arc_r,
                    1.6,
                    col,
                );
            }
        }
    }

    // Crisp rotating Album Art / Borealis Vinyl disc drawn on top of inner spikes
    canvas.blit_vinyl_disc(cx, cy, disc_r, vinyl_angle, art, pal, dsp.time, dsp.beat_pulse);
}

pub fn render_orbital_rings(
    canvas: &mut HdrCanvas,
    dsp: &DspSnapshot,
    pal: &ResolvedPalette,
    trail: f32,
    is_compact: bool,
) {
    // Swirled radial trails create glowing plasma rings orbiting in 3D space
    let decay = (0.52 + trail * 0.28).clamp(0.30, 0.78);
    canvas.fade_and_warp(
        decay,
        WarpMode::RadialZoom {
            zoom: 1.010 + dsp.beat_pulse * 0.015,
            swirl: 0.014 + dsp.mid * 0.012,
        },
    );

    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let cx = w * 0.5;
    let cy = h * 0.5;
    let max_r = w.min(h) * 0.43;

    // Singularity core
    let core_c = pal.sample_scaled(0.5, dsp.time, 0.35 + dsp.sub_bass * 0.55);
    canvas.add_glow_dot(cx, cy, max_r * (0.14 + dsp.beat_pulse * 0.08), core_c, 0.42);

    let ring_count = if is_compact { 3 } else { 4 };
    let segs = if is_compact { 48 } else { 84 };

    for ring in 0..ring_count {
        let rt = ring as f32 / (ring_count - 1).max(1) as f32;
        let base_r = max_r * (0.40 + rt * 0.54);
        let tilt_angle = dsp.time * (0.42 - rt * 0.16) + ring as f32 * 0.88;
        let squash = 0.42 + (dsp.time * 0.55 + ring as f32 * 1.3).sin().abs() * 0.48;
        let cos_t = tilt_angle.cos();
        let sin_t = tilt_angle.sin();
        let spin = dsp.time * (0.85 + rt * 0.5) * if ring % 2 == 0 { 1.0 } else { -1.0 };

        let mut prev_x = 0.0f32;
        let mut prev_y = 0.0f32;
        let mut first_x = 0.0f32;
        let mut first_y = 0.0f32;

        for s in 0..segs {
            let u = s as f32 / segs as f32;
            let theta = u * TAU + spin;
            let b_idx = (((u * 2.0).fract() * (NUM_BINS - 1) as f32) as usize).min(NUM_BINS - 1);
            let amp = dsp.bins[b_idx];

            // Organic polar harmonic deformation
            let harm = (theta * (3.0 + ring as f32) - dsp.time * 2.2).sin() * (0.06 + amp * 0.24)
                + (theta * 5.0 + dsp.time * 3.1).cos() * (0.03 + amp * 0.11);
            let rr = base_r * (1.0 + harm + dsp.beat_pulse * 0.08);

            // Local ellipse -> rotated 3D projection
            let lx = theta.cos() * rr;
            let ly = theta.sin() * rr * squash;
            let px = cx + lx * cos_t - ly * sin_t;
            let py = cy + lx * sin_t + ly * cos_t;

            if s == 0 {
                first_x = px;
                first_y = py;
            } else {
                let col = pal.sample((rt * 0.55 + u * 0.45).fract(), dsp.time);
                let energy = 0.55 + amp * 1.15 + dsp.beat_pulse * 0.35;
                canvas.add_aa_segment(
                    prev_x,
                    prev_y,
                    px,
                    py,
                    1.65 + amp * 1.2,
                    [col[0] * energy, col[1] * energy, col[2] * energy],
                );
            }

            // Bright plasma energy nodes orbiting on each ring
            if s % (segs / 3) == 0 {
                let node_c = lerp_rgb(pal.sample(rt, dsp.time), [1.3, 1.3, 1.4], 0.5);
                canvas.add_glow_dot(px, py, 4.0 + amp * 5.5, node_c, 0.75);
            }

            prev_x = px;
            prev_y = py;
        }
        let close_c = pal.sample_scaled(rt, dsp.time, 0.8);
        canvas.add_aa_segment(prev_x, prev_y, first_x, first_y, 1.65, close_c);
    }
}
