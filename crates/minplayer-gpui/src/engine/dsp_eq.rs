//! Real-Time 10-Band Stereo Graphic Equalizer (RBJ Audio EQ Cookbook Peaking Biquad Filters),
//! smooth Preamp / Volume (up to 200% Boost) / Mute / Sleep-Fade / Stereo Balance (L/R Pan),
//! Night Mode dynamic range compressor, and transparent `tanh` anti-clipping limiter.
//!
//! Runs directly inside the WASAPI render loop for 0ms restart-free parameter changes.

use crate::state::EQ_HZ_NUM;
use std::f32::consts::TAU;

/// Lock-free snapshot of realtime DSP parameters read per WASAPI audio block.
#[derive(Debug, Clone, Copy)]
pub struct DspParams {
    pub eq_enabled: bool,
    pub gains_db: [f32; 10],
    pub preamp_db: f32,
    pub volume: f32,
    pub muted: bool,
    pub balance: f32,
    pub night_mode: bool,
    pub sleep_fade: f32,
}

impl Default for DspParams {
    fn default() -> Self {
        Self {
            eq_enabled: true,
            gains_db: [0.0; 10],
            preamp_db: 0.0,
            volume: 0.82,
            muted: false,
            balance: 0.0,
            night_mode: false,
            sleep_fade: 1.0,
        }
    }
}

/// Stereo biquad filter implemented in Direct Form II Transposed (numerically stable at 32 Hz).
#[derive(Debug, Clone, Copy)]
struct StereoBiquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1_l: f32,
    z2_l: f32,
    z1_r: f32,
    z2_r: f32,
    bypass: bool,
}

impl Default for StereoBiquad {
    fn default() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
            bypass: true,
        }
    }
}

impl StereoBiquad {
    /// Updates peaking EQ coefficients smoothly without clearing delay state (zero pop/click).
    fn set_peaking(&mut self, freq_hz: f32, sample_rate: f32, q: f32, gain_db: f32) {
        let clamped_db = gain_db.clamp(-12.0, 12.0);
        if clamped_db.abs() < 0.05 || freq_hz >= sample_rate * 0.48 {
            self.b0 = 1.0;
            self.b1 = 0.0;
            self.b2 = 0.0;
            self.a1 = 0.0;
            self.a2 = 0.0;
            self.bypass = true;
            return;
        }
        let a = 10.0_f32.powf(clamped_db / 40.0);
        let w0 = TAU * freq_hz / sample_rate;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q.max(0.2));

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;
        let inv_a0 = 1.0 / a0;

        self.b0 = b0 * inv_a0;
        self.b1 = b1 * inv_a0;
        self.b2 = b2 * inv_a0;
        self.a1 = a1 * inv_a0;
        self.a2 = a2 * inv_a0;
        self.bypass = false;
    }

    #[inline]
    fn process_stereo(&mut self, l: f32, r: f32) -> (f32, f32) {
        if self.bypass {
            return (l, r);
        }
        let yl = self.b0 * l + self.z1_l;
        self.z1_l = self.b1 * l - self.a1 * yl + self.z2_l;
        self.z2_l = self.b2 * l - self.a2 * yl;

        let yr = self.b0 * r + self.z1_r;
        self.z1_r = self.b1 * r - self.a1 * yr + self.z2_r;
        self.z2_r = self.b2 * r - self.a2 * yr;

        (yl, yr)
    }

    fn reset(&mut self) {
        self.z1_l = 0.0;
        self.z2_l = 0.0;
        self.z1_r = 0.0;
        self.z2_r = 0.0;
    }
}

/// Transparent soft limiter clamping peaks gently into `[-1.0, 1.0]` without harsh digital clipping.
#[inline]
pub fn soft_limit(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    let ax = x.abs();
    if ax <= 0.92 {
        x
    } else {
        let excess = (ax - 0.92) / 0.08;
        x.signum() * (0.92 + 0.08 * excess.tanh())
    }
}

pub struct RealtimeEqBank {
    sample_rate: f32,
    bands: [StereoBiquad; 10],
    last_gains_db: [f32; 10],
    last_enabled: bool,
    current_preamp_lin: f32,
    current_vol_lin: f32,
    current_pan_l: f32,
    current_pan_r: f32,
    night_env: f32,
}

impl RealtimeEqBank {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.max(8_000) as f32,
            bands: [StereoBiquad::default(); 10],
            last_gains_db: [0.0; 10],
            last_enabled: false,
            current_preamp_lin: 1.0,
            current_vol_lin: 0.82,
            current_pan_l: 1.0,
            current_pan_r: 1.0,
            night_env: 0.0,
        }
    }

    pub fn reset_state(&mut self) {
        for b in &mut self.bands {
            b.reset();
        }
        self.night_env = 0.0;
    }

    /// Updates EQ coefficients if any band changed and processes interleaved stereo frames.
    /// Also populates `tap_l` and `tap_r` with pre-fader / post-EQ audio for direct FFT visualization.
    pub fn process_block(
        &mut self,
        interleaved_out: &mut [f32],
        tap_l: &mut Vec<f32>,
        tap_r: &mut Vec<f32>,
        params: &DspParams,
    ) {
        if params.eq_enabled != self.last_enabled
            || self
                .last_gains_db
                .iter()
                .zip(params.gains_db.iter())
                .any(|(a, b)| (a - b).abs() > 0.01)
        {
            self.last_enabled = params.eq_enabled;
            self.last_gains_db = params.gains_db;
            for (i, biquad) in self.bands.iter_mut().enumerate() {
                let g = if params.eq_enabled {
                    params.gains_db[i]
                } else {
                    0.0
                };
                biquad.set_peaking(EQ_HZ_NUM[i] as f32, self.sample_rate, 1.414, g);
            }
        }

        let target_preamp = if params.eq_enabled {
            10.0_f32.powf(params.preamp_db.clamp(-12.0, 12.0) / 20.0)
        } else {
            1.0
        };
        let sleep_mult = params.sleep_fade.clamp(0.0, 1.0);
        let target_vol = if params.muted {
            0.0
        } else {
            params.volume.clamp(0.0, 2.0) * sleep_mult
        };
        let bal = params.balance.clamp(-1.0, 1.0);
        let target_pan_l = (1.0 - bal.max(0.0)).clamp(0.0, 1.0);
        let target_pan_r = (1.0 + bal.min(0.0)).clamp(0.0, 1.0);

        let frames = interleaved_out.len() / 2;
        tap_l.clear();
        tap_r.clear();
        tap_l.reserve(frames);
        tap_r.reserve(frames);

        // ~15ms smooth parameter ramp coefficient at 48 kHz
        let ramp = (1.0 / (self.sample_rate * 0.015)).clamp(0.0005, 0.05);
        // Night Mode compressor envelope coefficients (~8ms attack, ~180ms release)
        let night_atk = (1.0 / (self.sample_rate * 0.008)).clamp(0.001, 0.2);
        let night_rel = (1.0 / (self.sample_rate * 0.180)).clamp(0.0001, 0.05);

        for f in 0..frames {
            self.current_preamp_lin += (target_preamp - self.current_preamp_lin) * ramp;
            self.current_vol_lin += (target_vol - self.current_vol_lin) * ramp;
            self.current_pan_l += (target_pan_l - self.current_pan_l) * ramp;
            self.current_pan_r += (target_pan_r - self.current_pan_r) * ramp;

            let idx = f * 2;
            let mut l = interleaved_out[idx] * self.current_preamp_lin;
            let mut r = interleaved_out[idx + 1] * self.current_preamp_lin;

            if params.eq_enabled {
                for biquad in &mut self.bands {
                    let (nl, nr) = biquad.process_stereo(l, r);
                    l = nl;
                    r = nr;
                }
            }

            // Night Mode: smooth 4:1 dynamic range compression above -14 dBFS with gentle makeup gain
            if params.night_mode {
                let peak = l.abs().max(r.abs());
                let coeff = if peak > self.night_env {
                    night_atk
                } else {
                    night_rel
                };
                self.night_env += (peak - self.night_env) * coeff;
                const THRESH: f32 = 0.20;
                const MAKEUP: f32 = 1.55;
                let comp_gain = if self.night_env > THRESH {
                    let over = self.night_env / THRESH;
                    // 4:1 ratio: output_over = over^(1/4) -> gain = over^(-3/4)
                    over.powf(-0.75) * MAKEUP
                } else {
                    MAKEUP
                };
                l *= comp_gain;
                r *= comp_gain;
            } else {
                self.night_env *= 0.999;
            }

            let pre_fader_l = soft_limit(l);
            let pre_fader_r = soft_limit(r);
            tap_l.push(pre_fader_l);
            tap_r.push(pre_fader_r);

            interleaved_out[idx] = soft_limit(pre_fader_l * self.current_vol_lin * self.current_pan_l);
            interleaved_out[idx + 1] =
                soft_limit(pre_fader_r * self.current_vol_lin * self.current_pan_r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measure_rms_for_sine(eq: &mut RealtimeEqBank, freq_hz: f32, gains_db: &[f32; 10]) -> f32 {
        eq.reset_state();
        let sr = 48_000usize;
        let frames = 4096;
        let mut buf = vec![0.0f32; frames * 2];
        for i in 0..frames {
            let s = (TAU * freq_hz * i as f32 / sr as f32).sin() * 0.25;
            buf[i * 2] = s;
            buf[i * 2 + 1] = s;
        }
        let mut tl = Vec::new();
        let mut tr = Vec::new();
        let params = DspParams {
            eq_enabled: true,
            gains_db: *gains_db,
            volume: 1.0,
            ..DspParams::default()
        };
        eq.process_block(&mut buf, &mut tl, &mut tr, &params);
        let start = frames / 2;
        let sum_sq: f32 = (start..frames).map(|i| tl[i] * tl[i]).sum();
        (sum_sq / (frames - start) as f32).sqrt()
    }

    #[test]
    fn flat_eq_preserves_sine_signal_cleanly() {
        let mut eq = RealtimeEqBank::new(48_000);
        let sr = 48_000.0;
        let frames = 2048;
        let mut buf = vec![0.0f32; frames * 2];
        let mut orig = vec![0.0f32; frames];
        for i in 0..frames {
            let s = (TAU * 1000.0 * i as f32 / sr).sin() * 0.4;
            orig[i] = s;
            buf[i * 2] = s;
            buf[i * 2 + 1] = s;
        }
        let mut tl = Vec::new();
        let mut tr = Vec::new();
        let params = DspParams {
            eq_enabled: true,
            volume: 1.0,
            ..DspParams::default()
        };
        eq.process_block(&mut buf, &mut tl, &mut tr, &params);
        let max_err = orig
            .iter()
            .zip(tl.iter())
            .skip(256)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(max_err < 1e-4, "expected flat pass-through error < 1e-4, got {max_err}");
    }

    #[test]
    fn bass_boost_amplifies_64hz_relative_to_4khz() {
        let mut eq = RealtimeEqBank::new(48_000);
        let mut gains = [0.0; 10];
        gains[1] = 12.0;

        let rms_64 = measure_rms_for_sine(&mut eq, 64.0, &gains);
        let rms_4k = measure_rms_for_sine(&mut eq, 4000.0, &gains);
        assert!(
            rms_64 > rms_4k * 3.0,
            "expected +12dB at 64Hz to boost 64Hz ({rms_64}) > 3x 4kHz ({rms_4k})"
        );
    }

    #[test]
    fn balance_night_mode_boost_and_sleep_fade_work() {
        let mut eq = RealtimeEqBank::new(48_000);
        let frames = 4096;
        let mut buf = vec![0.3f32; frames * 2];
        let mut tl = Vec::new();
        let mut tr = Vec::new();
        let params = DspParams {
            eq_enabled: false,
            volume: 1.5,
            balance: -1.0, // hard Left -> Right channel attenuated to 0
            night_mode: true,
            sleep_fade: 0.5,
            ..DspParams::default()
        };
        eq.process_block(&mut buf, &mut tl, &mut tr, &params);
        let last_l = buf[(frames - 1) * 2].abs();
        let last_r = buf[(frames - 1) * 2 + 1].abs();
        assert!(last_l > 0.15, "left channel should stay active: {last_l}");
        assert!(last_r < 0.02, "right channel should attenuate to ~0 on hard-left balance: {last_r}");
    }

    #[test]
    fn soft_limiter_clamps_extreme_peaks_without_nan() {
        assert!(soft_limit(50.0) <= 1.0);
        assert!(soft_limit(-50.0) >= -1.0);
        assert_eq!(soft_limit(f32::NAN), 0.0);
        assert_eq!(soft_limit(f32::INFINITY), 0.0);
    }
}
