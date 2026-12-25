//! Waves & Fluid Shader/VJ styles:
//! 4. AuroraSilk  — Volumetric 4-layer northern lights ribbons with upward atmospheric drift
//! 5. LiquidWave  — Zero-crossing stereo oscilloscope with chromatic phosphor laser threads
//! 6. PlasmaFlame — Audio-driven turbulent rising plasma/fire curtains with white-hot tips

use super::dsp::{DspSnapshot, NUM_BINS, WAVE_POINTS};
use super::hdr_buffer::{HdrCanvas, WarpMode};
use super::palette::{ResolvedPalette, lerp_rgb};
use std::f32::consts::{PI, TAU};

pub fn render_aurora_silk(
    canvas: &mut HdrCanvas,
    dsp: &DspSnapshot,
    pal: &ResolvedPalette,
    trail: f32,
    is_compact: bool,
) {
    // Upward gentle aurora mist drift creates ethereal northern-lights trails
    let decay = (0.48 + trail * 0.34).clamp(0.30, 0.80);
    canvas.fade_and_warp(
        decay,
        WarpMode::RiseTurbulence {
            rise_px: if is_compact { 0.8 } else { 1.35 },
            sway_px: 0.75 + dsp.mid * 0.65,
            phase: dsp.time * 0.7,
        },
    );

    let w = canvas.width;
    let h = canvas.height as f32;
    let layers = if is_compact { 3 } else { 4 };

    for layer in 0..layers {
        let lt = layer as f32 / (layers - 1).max(1) as f32;
        let base_y = h * (0.34 + lt * 0.28);
        let speed = 0.65 + lt * 0.42;
        let freq_mul = 1.6 + lt * 0.85;
        let depth_scale = 0.42 + (1.0 - lt) * 0.48;

        let mut prev_x = 0.0f32;
        let mut prev_y = base_y;

        // Step 1px across width for silky continuous curtains (zero stair-stepping!)
        for x in 0..w {
            let nx = x as f32 / (w - 1).max(1) as f32;
            let bin_f = (nx * 0.88 + lt * 0.08).clamp(0.0, 1.0) * (NUM_BINS - 1) as f32;
            let b0 = bin_f as usize;
            let b1 = (b0 + 1).min(NUM_BINS - 1);
            let frac = bin_f - b0 as f32;
            let amp = dsp.bins[b0] * (1.0 - frac) + dsp.bins[b1] * frac;

            let edge_env = (nx * PI).sin().max(0.0).powf(0.45);
            let undulate = (nx * TAU * freq_mul + dsp.time * speed + layer as f32 * 1.55).sin() * 0.55
                + (nx * TAU * (freq_mul * 2.1) - dsp.time * (speed * 0.72) + layer as f32 * 0.9).cos() * 0.30;

            let lift = (amp * h * 0.34 + dsp.sub_bass * h * 0.06) * edge_env;
            let y_top = (base_y + undulate * h * 0.11 * edge_env - lift).clamp(h * 0.05, h * 0.90);
            let curtain_h = h * (0.14 + amp * 0.24) * depth_scale;
            let y_bot = (y_top + curtain_h).min(h - 1.0);

            let col_t = (nx * 0.65 + lt * 0.35).clamp(0.0, 1.0);
            let base_c = pal.sample(col_t, dsp.time);
            let intensity = (0.14 + amp * 0.28 + dsp.beat_pulse * 0.08) * depth_scale;
            let col_top = [base_c[0] * intensity, base_c[1] * intensity, base_c[2] * intensity];
            let col_bot = [
                base_c[0] * intensity * 0.04,
                base_c[1] * intensity * 0.04,
                base_c[2] * intensity * 0.04,
            ];

            canvas.add_aurora_column(x, y_top, y_bot, col_top, col_bot, 0.14 + amp * 0.22);

            // Crisp luminous silk crest along the topmost layer
            if x > 0 && x.is_multiple_of(3) {
                let fx = x as f32;
                let crest = lerp_rgb(base_c, [1.1, 1.15, 1.25], 0.32);
                let crest_scale = (0.18 + amp * 0.42) * depth_scale;
                canvas.add_aa_segment(
                    prev_x,
                    prev_y,
                    fx,
                    y_top,
                    if layer == 0 { 1.8 } else { 1.2 },
                    [crest[0] * crest_scale, crest[1] * crest_scale, crest[2] * crest_scale],
                );
                prev_x = fx;
                prev_y = y_top;
            } else if x == 0 {
                prev_x = 0.0;
                prev_y = y_top;
            }
        }
    }
}

pub fn render_liquid_wave(
    canvas: &mut HdrCanvas,
    dsp: &DspSnapshot,
    pal: &ResolvedPalette,
    trail: f32,
    is_compact: bool,
) {
    // CRT phosphor persistence afterglow
    let decay = (0.35 + trail * 0.38).clamp(0.18, 0.72);
    canvas.fade_and_warp(decay, WarpMode::None);

    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let mid_y = h * 0.5;

    // Subtle studio oscilloscope reticle
    let reticle = pal.sample_scaled(0.5, dsp.time, 0.055);
    canvas.add_aa_segment(0.0, mid_y, w, mid_y, 0.85, reticle);
    if !is_compact {
        for q in [0.25f32, 0.75] {
            canvas.add_aa_segment(0.0, h * q, w, h * q, 0.65, [reticle[0] * 0.6, reticle[1] * 0.6, reticle[2] * 0.6]);
            canvas.add_aa_segment(w * q, 0.0, w * q, h, 0.65, [reticle[0] * 0.6, reticle[1] * 0.6, reticle[2] * 0.6]);
        }
    }

    let step = if is_compact { 2 } else { 1 };
    let amp_h = h * 0.40;

    // 3 chromatic stereo wave threads: Left (c1), Right (c3), and bright Mid Harmonic Core (c2 -> white)
    let threads = [
        (0.05f32, 1.6f32, 0.58f32, 0usize), // Left channel
        (0.92f32, 1.6f32, 0.58f32, 1usize), // Right channel
        (0.48f32, 2.2f32, 0.92f32, 2usize), // Mid core luminous beam
    ];

    for (col_t, thickness, gain, mode) in threads {
        let mut prev_x = 0.0f32;
        let mut prev_y = mid_y;
        let mut i = 0usize;
        while i < WAVE_POINTS {
            let nx = i as f32 / (WAVE_POINTS - 1) as f32;
            let sample = match mode {
                0 => dsp.wave_l[i],
                1 => dsp.wave_r[i],
                _ => 0.5 * (dsp.wave_l[i] + dsp.wave_r[i]),
            };
            // Smooth edge taper so waveform anchors cleanly at left/right bezel
            let env = (nx * PI).sin().max(0.0).powf(0.28);
            let x = nx * w;
            let y = (mid_y - sample * amp_h * env).clamp(4.0, h - 4.0);

            if i > 0 {
                let c = pal.sample((col_t + nx * 0.25).fract(), dsp.time);
                let energy = gain * (0.72 + sample.abs() * 0.95 + dsp.beat_pulse * 0.35);
                let col = if mode == 2 {
                    let hi = lerp_rgb(c, [1.2, 1.25, 1.35], 0.42);
                    [hi[0] * energy, hi[1] * energy, hi[2] * energy]
                } else {
                    [c[0] * energy, c[1] * energy, c[2] * energy]
                };
                canvas.add_aa_segment(prev_x, prev_y, x, y, thickness, col);

                // Spark flare at intense waveform crests
                if mode == 2 && sample.abs() > 0.62 && i.is_multiple_of(8) {
                    canvas.add_glow_dot(x, y, 5.5 + dsp.beat_pulse * 3.5, col, 0.65);
                }
            }
            prev_x = x;
            prev_y = y;
            i += step;
        }
    }
}

pub fn render_plasma_flame(
    canvas: &mut HdrCanvas,
    dsp: &DspSnapshot,
    pal: &ResolvedPalette,
    trail: f32,
    is_compact: bool,
) {
    // High-energy rising turbulent plasma advection
    let decay = (0.64 + trail * 0.22).clamp(0.48, 0.85);
    canvas.fade_and_warp(
        decay,
        WarpMode::RiseTurbulence {
            rise_px: (if is_compact { 1.8 } else { 3.2 }) + dsp.sub_bass * 2.6 + dsp.beat_pulse * 1.8,
            sway_px: 1.8 + dsp.bass * 2.0,
            phase: dsp.time * 1.95,
        },
    );

    let w = canvas.width;
    let h = canvas.height as f32;
    let emitter_y = h - 3.0;

    // Continuous audio-reactive fire/plasma emitter along the entire bottom stage floor
    let stride = if is_compact { 2 } else { 1 };
    let mut x = 0usize;
    while x < w {
        let nx = x as f32 / (w - 1).max(1) as f32;
        // Mirror spectrum symmetrically so blazing bass fire rises strongest near center & flanks
        let spec_t = (nx - 0.5).abs() * 2.0;
        let bin_f = spec_t * (NUM_BINS - 1) as f32;
        let b0 = bin_f as usize;
        let b1 = (b0 + 1).min(NUM_BINS - 1);
        let frac = bin_f - b0 as f32;
        let amp = (dsp.bins[b0] * (1.0 - frac) + dsp.bins[b1] * frac).clamp(0.03, 1.15);

        // Multi-octave procedural flame flicker
        let turb = ((nx * 22.0 + dsp.time * 5.2).sin() * 0.5 + 0.5) * 0.55
            + ((nx * 47.0 - dsp.time * 8.4).cos() * 0.5 + 0.5) * 0.45;
        let flame_h = (h * (0.08 + amp * 0.46) * (0.55 + turb * 0.65)).min(h * 0.78);
        let y_top = (emitter_y - flame_h).max(4.0);

        let base_c = pal.sample((spec_t * 0.72 + turb * 0.22).clamp(0.0, 1.0), dsp.time);
        let hot_core = lerp_rgb(base_c, [1.25, 1.15, 0.95], (0.22 + amp * 0.30).min(0.55));
        let intensity = 0.22 + amp * 0.42 + dsp.beat_pulse * 0.16;

        // Rising flame tongue (hottest near bottom core, glowing palette tip upward)
        canvas.add_aurora_column(
            x,
            y_top,
            emitter_y,
            [base_c[0] * intensity * 0.75, base_c[1] * intensity * 0.75, base_c[2] * intensity * 0.75],
            [hot_core[0] * intensity * 1.15, hot_core[1] * intensity * 1.15, hot_core[2] * intensity * 1.15],
            0.12 * amp,
        );
        x += stride;
    }

    // Floating rising ember sparks on bass hits
    let embers = if is_compact { 8 } else { 18 };
    for i in 0..embers {
        let seed = (i as f32 * 0.618_034 + 0.17).fract();
        let cycle = (seed + dsp.time * (0.28 + dsp.bass * 0.25)).fract();
        let ex = ((seed * 1.7 + (dsp.time * 1.9 + i as f32).sin() * 0.06).rem_euclid(1.0)) * w as f32;
        let ey = h * (0.94 - cycle * 0.86);
        let fade = (1.0 - cycle).max(0.0).powf(1.3) * (0.55 + dsp.rms * 2.5).min(1.5);
        let col = pal.sample_scaled(seed, dsp.time, fade * 1.3);
        canvas.add_glow_dot(ex, ey, 2.2 + (1.0 - cycle) * 3.0, col, fade * 0.6);
    }
}
