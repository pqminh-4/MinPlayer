//! Cosmic & 3D VJ Shader styles:
//! 10. NebulaParticles — 3D starfield warp with constellation filaments & drifting nebula clouds
//! 11. HyperTunnel     — First-person 3D morphing neon warp tunnel flashing on bass drops
//! 12. CyberTerrain    — Iconic 3D perspective synthwave grid rolling forward as audio mountain ridges

use super::dsp::{DspSnapshot, NUM_BINS};
use super::hdr_buffer::{HdrCanvas, WarpMode};
use super::palette::{ResolvedPalette, lerp_rgb};
use std::collections::VecDeque;
use std::f32::consts::TAU;

pub const TERRAIN_ROWS: usize = 24;
pub const TERRAIN_COLS: usize = 32;

#[derive(Clone, Copy)]
pub struct NebulaStar {
    pub x: f32, // -1.5..1.5
    pub y: f32, // -1.2..1.2
    pub z: f32, // 0.08..2.6
    pub hue_t: f32,
}

#[inline]
fn hash_u32(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x & 0x00FF_FFFF) as f32 / 16_777_216.0
}

pub fn init_nebula_stars() -> Vec<NebulaStar> {
    (0..144)
        .map(|i| {
            let u = i as u32;
            let a = hash_u32(u.wrapping_mul(3) + 11) * TAU;
            let r = 0.16 + hash_u32(u.wrapping_mul(7) + 29).sqrt() * 1.48;
            let z = 0.14 + hash_u32(u.wrapping_mul(13) + 53) * 2.40;
            let hue_t = hash_u32(u.wrapping_mul(19) + 97);
            NebulaStar {
                x: a.cos() * r,
                y: a.sin() * r * 0.68,
                z,
                hue_t,
            }
        })
        .collect()
}

pub fn render_nebula_particles(
    canvas: &mut HdrCanvas,
    dsp: &DspSnapshot,
    pal: &ResolvedPalette,
    stars: &mut [NebulaStar],
    trail: f32,
    dt: f32,
    is_compact: bool,
) {
    // Warp-speed radial light trails
    let decay = (0.50 + trail * 0.30).clamp(0.32, 0.78);
    canvas.fade_and_warp(
        decay,
        WarpMode::RadialZoom {
            zoom: 1.022 + dsp.sub_bass * 0.025 + dsp.beat_pulse * 0.032,
            swirl: 0.0025,
        },
    );

    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let cx = w * 0.5;
    let cy = h * 0.5;
    let focal = w.min(h) * 0.72;

    // Subtle deep-space background nebula wash (keeps foreground starfield & constellations sharp)
    for cloud in 0..3 {
        let angle = dsp.time * (0.22 + cloud as f32 * 0.09) + cloud as f32 * 2.1;
        let nx = cx + angle.cos() * w * 0.26;
        let ny = cy + angle.sin() * h * 0.22;
        let c = pal.sample_scaled(cloud as f32 * 0.45, dsp.time, 0.022 + dsp.bass * 0.032);
        canvas.add_glow_dot(nx, ny, w.min(h) * (0.34 + dsp.sub_bass * 0.10), c, 0.0);
    }

    let speed = 0.42 + dsp.sub_bass * 1.45 + dsp.beat_pulse * 1.25;
    let mut projected: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(stars.len());

    let limit = if is_compact { stars.len().min(64) } else { stars.len() };
    for (idx, st) in stars.iter_mut().take(limit).enumerate() {
        st.z -= speed * dt;
        if st.z <= 0.08 {
            st.z += 2.40;
            let seed = (idx as u32).wrapping_mul(31).wrapping_add((dsp.time * 100.0) as u32);
            let a = hash_u32(seed + 5) * TAU;
            let r = 0.16 + hash_u32(seed + 17).sqrt() * 1.45;
            st.x = a.cos() * r;
            st.y = a.sin() * r * 0.68;
        }
        let inv_z = 1.0 / st.z;
        let sx = cx + st.x * focal * inv_z;
        let sy = cy + st.y * focal * inv_z;
        if sx < -20.0 || sx > w + 20.0 || sy < -20.0 || sy > h + 20.0 {
            continue;
        }
        let depth = (1.0 - (st.z / 2.55)).clamp(0.05, 1.0);
        let b_amp = dsp.bins[idx % NUM_BINS];
        let rad = (1.6 + depth * 4.8 * (0.75 + b_amp * 0.75 + dsp.beat_pulse * 0.4 + dsp.treble * 0.25)).min(9.5);
        let col = pal.sample_scaled(st.hue_t, dsp.time, depth * (0.65 + b_amp * 1.2 + dsp.treble * 0.35));
        canvas.add_glow_dot(sx, sy, rad, col, depth * (0.45 + b_amp * 0.55));

        if depth > 0.42 {
            projected.push((sx, sy, depth, st.hue_t));
        }
    }

    // Glowing constellation filaments connecting nearby foreground stars
    if !is_compact {
        let max_dist = w.min(h) * 0.20;
        let max_d2 = max_dist * max_dist;
        let n = projected.len().min(48);
        for i in 0..n {
            let (x0, y0, d0, h0) = projected[i];
            for &(x1, y1, d1, _) in &projected[(i + 1)..n] {
                let dx = x1 - x0;
                let dy = y1 - y0;
                let d2 = dx * dx + dy * dy;
                if d2 < max_d2 {
                    let proximity = 1.0 - (d2.sqrt() / max_dist);
                    let intensity = proximity * d0 * d1 * (0.38 + dsp.mid * 0.75 + dsp.beat_pulse * 0.4);
                    let col = pal.sample_scaled(h0, dsp.time, intensity);
                    canvas.add_aa_segment(x0, y0, x1, y1, 1.05, col);
                }
            }
        }
    }
}

pub fn render_hyper_tunnel(
    canvas: &mut HdrCanvas,
    dsp: &DspSnapshot,
    pal: &ResolvedPalette,
    tunnel_phase: &mut f32,
    trail: f32,
    dt: f32,
    is_compact: bool,
) {
    // High-energy warp feedback trails
    let decay = (0.48 + trail * 0.30).clamp(0.32, 0.76);
    canvas.fade_and_warp(
        decay,
        WarpMode::RadialZoom {
            zoom: 1.036 + dsp.sub_bass * 0.035 + dsp.beat_pulse * 0.045,
            swirl: (dsp.time * 0.35).sin() * 0.010,
        },
    );

    *tunnel_phase += dt * (1.15 + dsp.bass * 2.2 + dsp.beat_pulse * 1.8);

    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let cx = w * 0.5 + (dsp.time * 0.75).sin() * w * 0.05;
    let cy = h * 0.5 + (dsp.time * 0.58).cos() * h * 0.05;
    let focal = w.min(h) * 0.82;

    // Distant vanishing-point singularity glow
    let vanish_col = pal.sample_scaled(0.8, dsp.time, 0.18 + dsp.beat_pulse * 0.35);
    canvas.add_glow_dot(cx, cy, w.min(h) * (0.11 + dsp.sub_bass * 0.06), vanish_col, 0.32);

    let ring_count = if is_compact { 10 } else { 16 };
    // Smoothly morph polygon geometry sides (6 <-> 8 <-> smooth star)
    let sides = if is_compact { 18 } else { 24 };
    let morph = (dsp.time * 0.25).sin() * 0.5 + 0.5;
    let lobes = 6.0 + (morph * 2.0).floor() * 2.0; // 6 or 8 geometric ribs

    for r_i in 0..ring_count {
        let raw_z = ((r_i as f32 / ring_count as f32) - tunnel_phase.fract()).rem_euclid(1.0);
        let z = 0.12 + raw_z * 2.6;
        let depth = (1.0 - raw_z).clamp(0.05, 1.0); // 1 near camera, 0 far away
        let inv_z = 1.0 / z;

        let twist = dsp.time * 0.55 + raw_z * 2.4 + dsp.beat_pulse * 0.18;
        let b_idx = ((raw_z * (NUM_BINS - 1) as f32) as usize).min(NUM_BINS - 1);
        let ring_amp = dsp.bins[b_idx];

        let col_base = pal.sample((raw_z * 0.85 + dsp.time * 0.08).fract(), dsp.time);
        let flash = if depth > 0.72 { dsp.beat_pulse * 0.85 } else { 0.0 };
        let col = lerp_rgb(col_base, [1.35, 1.35, 1.4], (flash * 0.65).min(0.8));
        let energy = depth.powf(1.35) * (0.75 + ring_amp * 1.1 + flash + dsp.treble * 0.25);
        let seg_col = [col[0] * energy, col[1] * energy, col[2] * energy];
        let stroke = 1.0 + depth * 2.2;

        let mut prev_x = 0.0f32;
        let mut prev_y = 0.0f32;
        let mut first_x = 0.0f32;
        let mut first_y = 0.0f32;

        for s in 0..sides {
            let u = s as f32 / sides as f32;
            let theta = u * TAU + twist;
            let rib = (theta * lobes).cos() * (0.10 + ring_amp * 0.14);
            let radius_3d = (0.76 + rib + ring_amp * 0.28) * focal * inv_z;

            let sx = cx + theta.cos() * radius_3d;
            let sy = cy + theta.sin() * radius_3d * 0.78;
            if s == 0 {
                first_x = sx;
                first_y = sy;
            } else {
                canvas.add_aa_segment(prev_x, prev_y, sx, sy, stroke, seg_col);
            }
            prev_x = sx;
            prev_y = sy;
        }
        canvas.add_aa_segment(prev_x, prev_y, first_x, first_y, stroke, seg_col);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_cyber_terrain(
    canvas: &mut HdrCanvas,
    dsp: &DspSnapshot,
    pal: &ResolvedPalette,
    history: &mut VecDeque<[f32; TERRAIN_COLS]>,
    scroll_accum: &mut f32,
    trail: f32,
    dt: f32,
    is_compact: bool,
) {
    let decay = (trail * 0.50).clamp(0.0, 0.46);
    canvas.fade_and_warp(decay, WarpMode::None);

    // Push audio-sculpted mountain slices smoothly from horizon toward viewer
    let scroll_speed = 18.0 + dsp.bass * 12.0 + dsp.beat_pulse * 10.0;
    let first_fill = history.iter().all(|r| r.iter().all(|&v| v <= 1e-4));
    *scroll_accum += dt * scroll_speed;
    let mut rows_to_push = 0usize;
    while *scroll_accum >= 1.0 {
        *scroll_accum -= 1.0;
        rows_to_push += 1;
    }
    if first_fill {
        rows_to_push = TERRAIN_ROWS;
    }
    for step_i in 0..rows_to_push {
        let phase_shift = dsp.time - (rows_to_push - 1 - step_i) as f32 * 0.06;
        let mut row = [0.0f32; TERRAIN_COLS];
        for (c, cell) in row.iter_mut().enumerate().take(TERRAIN_COLS) {
            let u = c as f32 / (TERRAIN_COLS - 1) as f32;
            let center_dist = (u - 0.5).abs() * 2.0; // 0 in valley, 1 at outer ridges
            // Iconic synthwave central neon highway flanked by towering audio-reactive mountains
            let valley_mask = if center_dist < 0.22 {
                0.0
            } else {
                ((center_dist - 0.22) / 0.78).powf(0.70)
            };
            // Smooth multi-bin neighborhood average so narrow melodic peaks sculpt continuous ridges
            let center_bin = ((center_dist * 0.72 * (NUM_BINS - 1) as f32) as usize).min(NUM_BINS - 1);
            let b_lo = center_bin.saturating_sub(3);
            let b_hi = (center_bin + 3).min(NUM_BINS - 1);
            let mut local_energy = 0.0f32;
            for &bin_val in &dsp.bins[b_lo..=b_hi] {
                local_energy = local_energy.max(bin_val);
            }
            let ridge_wave = ((u * 17.0 + phase_shift * 1.4).sin() * 0.5 + 0.5) * 0.45
                + ((u * 29.0 - phase_shift * 2.1).cos() * 0.5 + 0.5) * 0.35
                + 0.30;
            let energy = (local_energy * 0.85 + dsp.bass * 0.55 + dsp.mid * 0.35).max(0.18);
            let h_val = energy * valley_mask * ridge_wave * 1.55;
            *cell = h_val.clamp(0.0, 2.2);
        }
        history.push_front(row);
        while history.len() > TERRAIN_ROWS {
            history.pop_back();
        }
    }
    while history.len() < TERRAIN_ROWS {
        history.push_back([0.0; TERRAIN_COLS]);
    }

    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let cx = w * 0.5;
    let horizon_y = h * (if is_compact { 0.34 } else { 0.37 });

    // Glowing Synthwave Sun with subtle retro scanline glow bands
    let sun_r = h * (if is_compact { 0.24 } else { 0.23 }) * (1.0 + dsp.beat_pulse * 0.07);
    let sun_cy = horizon_y - sun_r * 0.16;
    let sun_col = pal.sample_scaled(0.16, dsp.time, 0.58 + dsp.sub_bass * 0.52);
    canvas.add_glow_dot(cx, sun_cy, sun_r * 1.38, sun_col, 0.42);
    // Crisp bright sun rim slices above horizon
    for band in 0..5 {
        let bt = band as f32 / 5.0;
        let by = horizon_y - 3.0 - bt * sun_r * 0.85;
        let dy = (by - sun_cy).abs();
        if dy < sun_r {
            let half_chord = (sun_r * sun_r - dy * dy).sqrt() * 0.88;
            let bc = pal.sample_scaled(0.05 + bt * 0.35, dsp.time, 0.55 + (1.0 - bt) * 0.45);
            canvas.add_aa_segment(cx - half_chord, by, cx + half_chord, by, 1.5, bc);
        }
    }

    // Horizon laser bar
    let hor_col = pal.sample_scaled(0.55, dsp.time, 0.72 + dsp.beat_pulse * 0.65);
    canvas.add_aa_segment(0.0, horizon_y, w, horizon_y, 2.0, hor_col);

    // 3D Perspective Projection of rolling terrain grid (far to near)
    let rows_to_draw = if is_compact { 14 } else { TERRAIN_ROWS };
    let cols_step = if is_compact { 2 } else { 1 };
    let frac_scroll = *scroll_accum;

    let mut prev_row_pts: Vec<(f32, f32, f32)> = Vec::new();
    let cam_y = 0.72f32;
    let fov_x = w * 0.92;
    let fov_y = h * 1.05;

    for r_rev in (0..rows_to_draw).rev() {
        // r_rev = rows_to_draw-1 is farthest (near horizon), r_rev = 0 is closest (bottom)
        let row_data = &history[r_rev.min(history.len() - 1)];
        let z_norm = (r_rev as f32 + (1.0 - frac_scroll)) / rows_to_draw as f32;
        let z = 0.38 + z_norm * 4.4;
        let inv_z = 1.0 / z;
        let depth_fade = (1.0 - z_norm).clamp(0.06, 1.0).powf(0.85);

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

        // Draw latitudinal (horizontal) neon ridge lines
        for i in 1..curr_pts.len() {
            let (x0, y0, e0) = curr_pts[i - 1];
            let (x1, y1, e1) = curr_pts[i];
            if (x0 < -40.0 && x1 < -40.0) || (x0 > w + 40.0 && x1 > w + 40.0) {
                continue;
            }
            if y0 > h + 30.0 && y1 > h + 30.0 {
                continue;
            }
            let peak_e = e0.max(e1);
            let col_t = (peak_e * 1.35 + z_norm * 0.35).clamp(0.0, 1.0);
            let base_c = pal.sample(col_t, dsp.time);
            let hi = lerp_rgb(base_c, [1.3, 1.35, 1.4], (peak_e * 0.55).min(0.65));
            let energy = depth_fade * (0.48 + peak_e * 1.65 + dsp.beat_pulse * 0.28);
            canvas.add_aa_segment(
                x0,
                y0,
                x1,
                y1,
                1.0 + depth_fade * 0.95 + peak_e * 0.7,
                [hi[0] * energy, hi[1] * energy, hi[2] * energy],
            );
        }

        // Draw longitudinal (perspective depth) lines connecting to previous farther row
        if !prev_row_pts.is_empty() && prev_row_pts.len() == curr_pts.len() {
            for i in 0..curr_pts.len() {
                let (x0, y0, e0) = prev_row_pts[i];
                let (x1, y1, e1) = curr_pts[i];
                if (x0 < -40.0 && x1 < -40.0) || (x0 > w + 40.0 && x1 > w + 40.0) {
                    continue;
                }
                if y0 > h + 30.0 && y1 > h + 30.0 {
                    continue;
                }
                let e = (e0 + e1) * 0.5;
                let base_c = pal.sample((0.75 - z_norm * 0.45 + e * 0.3).clamp(0.0, 1.0), dsp.time);
                let energy = depth_fade * (0.34 + e * 1.15);
                canvas.add_aa_segment(
                    x0,
                    y0,
                    x1,
                    y1,
                    0.9 + depth_fade * 0.65,
                    [base_c[0] * energy, base_c[1] * energy, base_c[2] * energy],
                );
            }
        }

        prev_row_pts = curr_pts;
    }
}
