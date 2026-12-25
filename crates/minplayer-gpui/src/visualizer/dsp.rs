//! Real-Time 2048-point Radix-2 Cooley-Tukey FFT, Perceptual Log-Binning, Spectral-Flux Beat
//! Detection, True Gravity Peak-Hold Physics, Zero-Crossing Stereo Oscilloscope & Idle Breathing.

use super::audio_tap::{AudioTap, TapStatus};
use super::config::VisualizerConfig;
use std::f32::consts::{PI, TAU};

pub const FFT_SIZE: usize = 2048;
pub const NUM_BINS: usize = 64;
pub const WAVE_POINTS: usize = 256;
const FLUX_HISTORY: usize = 43;

#[derive(Debug, Clone)]
pub struct DspSnapshot {
    pub bins: [f32; NUM_BINS],
    pub peaks: [f32; NUM_BINS],
    pub wave_l: [f32; WAVE_POINTS],
    pub wave_r: [f32; WAVE_POINTS],
    pub sub_bass: f32,
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
    pub rms: f32,
    pub beat_pulse: f32,
    pub beat_onset: bool,
    pub beat_count: u64,
    #[cfg(test)]
    pub idle_mix: f32,
    pub sample_rate: u32,
    pub tap_status: TapStatus,
    pub has_live_audio: bool,
    pub time: f32,
}

impl Default for DspSnapshot {
    fn default() -> Self {
        Self {
            bins: [0.0; NUM_BINS],
            peaks: [0.0; NUM_BINS],
            wave_l: [0.0; WAVE_POINTS],
            wave_r: [0.0; WAVE_POINTS],
            sub_bass: 0.0,
            bass: 0.0,
            mid: 0.0,
            treble: 0.0,
            rms: 0.0,
            beat_pulse: 0.0,
            beat_onset: false,
            beat_count: 0,
            #[cfg(test)]
            idle_mix: 1.0,
            sample_rate: 48_000,
            tap_status: TapStatus::IdleFallback,
            has_live_audio: false,
            time: 0.0,
        }
    }
}

pub struct DspAnalyzer {
    // Precomputed FFT lookup tables (zero alloc per frame)
    hann: Vec<f32>,
    bit_rev: Vec<usize>,
    twiddle_cos: Vec<f32>,
    twiddle_sin: Vec<f32>,

    // Reusable per-frame scratch buffers
    raw_l: Vec<f32>,
    raw_r: Vec<f32>,
    fft_re: Vec<f32>,
    fft_im: Vec<f32>,
    mag: Vec<f32>,
    prev_mag: Vec<f32>,

    // Ballistic & peak-hold physics
    smooth_bins: [f32; NUM_BINS],
    peaks: [f32; NUM_BINS],
    peak_hold: [f32; NUM_BINS],
    peak_vel: [f32; NUM_BINS],

    // AGC & Beat Detection
    agc_ceiling: f32,
    flux_ring: [f32; FLUX_HISTORY],
    flux_idx: usize,
    beat_pulse: f32,
    beat_cooldown: f32,
    beat_count: u64,
    idle_mix: f32,
    time: f32,
    pub snapshot: DspSnapshot,
}

impl DspAnalyzer {
    pub fn new() -> Self {
        let log2_n = FFT_SIZE.trailing_zeros();
        let mut hann = vec![0.0f32; FFT_SIZE];
        let mut bit_rev = vec![0usize; FFT_SIZE];
        for i in 0..FFT_SIZE {
            hann[i] = 0.5 * (1.0 - (TAU * i as f32 / (FFT_SIZE - 1) as f32).cos());
            bit_rev[i] = (i as u32).reverse_bits() as usize >> (32 - log2_n);
        }
        let half = FFT_SIZE / 2;
        let mut twiddle_cos = vec![0.0f32; half];
        let mut twiddle_sin = vec![0.0f32; half];
        for k in 0..half {
            let angle = -TAU * k as f32 / FFT_SIZE as f32;
            twiddle_cos[k] = angle.cos();
            twiddle_sin[k] = angle.sin();
        }

        Self {
            hann,
            bit_rev,
            twiddle_cos,
            twiddle_sin,
            raw_l: vec![0.0; FFT_SIZE],
            raw_r: vec![0.0; FFT_SIZE],
            fft_re: vec![0.0; FFT_SIZE],
            fft_im: vec![0.0; FFT_SIZE],
            mag: vec![0.0; half],
            prev_mag: vec![0.0; half],
            smooth_bins: [0.0; NUM_BINS],
            peaks: [0.0; NUM_BINS],
            peak_hold: [0.0; NUM_BINS],
            peak_vel: [0.0; NUM_BINS],
            agc_ceiling: 0.25,
            flux_ring: [0.0; FLUX_HISTORY],
            flux_idx: 0,
            beat_pulse: 0.0,
            beat_cooldown: 0.0,
            beat_count: 0,
            idle_mix: 1.0,
            time: 0.0,
            snapshot: DspSnapshot::default(),
        }
    }

    /// Advances the real-time FFT, beat onset detector, AGC & peak-hold physics by `dt_secs`.
    pub fn update(
        &mut self,
        tap: &AudioTap,
        is_playing: bool,
        eq_db: &[f32; 10],
        cfg: &VisualizerConfig,
        dt_secs: f32,
    ) -> &DspSnapshot {
        let dt = dt_secs.clamp(0.004, 0.05);
        self.time += dt;

        let (sample_rate, tap_status, has_live_signal) =
            tap.copy_latest(&mut self.raw_l, &mut self.raw_r);

        // Compute instantaneous RMS on latest 512 samples
        let mut sum_sq = 0.0f32;
        let tail_start = FFT_SIZE - 512;
        for i in tail_start..FFT_SIZE {
            let m = 0.5 * (self.raw_l[i] + self.raw_r[i]);
            sum_sq += m * m;
        }
        let rms = (sum_sq / 512.0).sqrt();

        let use_live = is_playing && has_live_signal;
        let target_idle = if use_live { 0.0 } else { 1.0 };
        let idle_rate = if use_live { 14.0 } else { 2.4 };
        self.idle_mix += (target_idle - self.idle_mix) * (1.0 - (-idle_rate * dt).exp());

        // Windowed stereo mono-mix -> bit-reversed FFT input
        for i in 0..FFT_SIZE {
            let mono = 0.5 * (self.raw_l[i] + self.raw_r[i]);
            let rev = self.bit_rev[i];
            self.fft_re[rev] = mono * self.hann[i];
            self.fft_im[rev] = 0.0;
        }

        self.run_fft_inplace();

        let half = FFT_SIZE / 2;
        let inv_scale = 2.4 / FFT_SIZE as f32;
        let mut bass_flux = 0.0f32;
        let nyquist = (sample_rate as f32 * 0.5).max(8_000.0);
        let hz_per_bin = nyquist / half as f32;
        let bass_end_idx = ((220.0 / hz_per_bin).ceil() as usize).clamp(4, half - 1);

        for k in 0..half {
            let m = (self.fft_re[k] * self.fft_re[k] + self.fft_im[k] * self.fft_im[k]).sqrt()
                * inv_scale;
            if k >= 1 && k <= bass_end_idx {
                let diff = (m - self.prev_mag[k]).max(0.0);
                bass_flux += diff;
            }
            self.prev_mag[k] = m;
            self.mag[k] = m;
        }

        // Map linear FFT bins -> 64 perceptual logarithmic frequency bins (24 Hz .. 17.5 kHz)
        let f_min = 24.0f32;
        let f_max = 17_500.0f32.min(nyquist * 0.96);
        let log_ratio = (f_max / f_min).ln();

        let mut raw_bins = [0.0f32; NUM_BINS];
        let mut frame_max = 0.0f32;

        for (b, slot) in raw_bins.iter_mut().enumerate().take(NUM_BINS) {
            let t0 = b as f32 / NUM_BINS as f32;
            let t1 = (b + 1) as f32 / NUM_BINS as f32;
            let freq0 = f_min * (t0 * log_ratio).exp();
            let freq1 = f_min * (t1 * log_ratio).exp();
            let k0 = ((freq0 / hz_per_bin).floor() as usize).clamp(1, half - 1);
            let k1 = ((freq1 / hz_per_bin).ceil() as usize).clamp(k0 + 1, half);

            // Peak-weighted RMS across the bin's frequency band for snappy percussion + full body
            let mut sum_e = 0.0f32;
            let mut max_e = 0.0f32;
            for &v in &self.mag[k0..k1] {
                sum_e += v * v;
                if v > max_e {
                    max_e = v;
                }
            }
            let band_rms = (sum_e / (k1 - k0) as f32).sqrt();
            let combined = max_e * 0.58 + band_rms * 0.42;

            // Perceptual treble tilt (+dB for mids/highs) & mild EQ reflection ONLY when
            // capturing external audio (DirectEngine PCM already passed through RealtimeEqBank!)
            let tilt = 0.72 + t0.powf(0.85) * 2.15;
            let eq_factor = if tap_status == TapStatus::DirectEngine {
                1.0
            } else {
                let eq_idx = ((t0 * 9.99) as usize).min(9);
                (1.0 + eq_db[eq_idx] / 36.0).clamp(0.72, 1.32)
            };

            let val = (combined * tilt * eq_factor).max(0.0);
            *slot = val;
            if val > frame_max {
                frame_max = val;
            }
        }

        // Smooth Automatic Gain Control (fast upward adaptation, gentle downward recovery)
        if use_live && rms > 0.0012 {
            let target_ceil = frame_max.max(0.035);
            if target_ceil > self.agc_ceiling {
                self.agc_ceiling += (target_ceil - self.agc_ceiling) * (1.0 - (-12.0 * dt).exp());
            } else {
                self.agc_ceiling += (target_ceil - self.agc_ceiling) * (1.0 - (-0.85 * dt).exp());
            }
        } else {
            self.agc_ceiling += (0.18 - self.agc_ceiling) * (1.0 - (-1.2 * dt).exp());
        }
        let norm_div = self.agc_ceiling.max(0.025);

        // Beat onset detection using rolling spectral flux variance
        self.flux_ring[self.flux_idx] = bass_flux;
        self.flux_idx = (self.flux_idx + 1) % FLUX_HISTORY;
        let avg_flux = self.flux_ring.iter().sum::<f32>() / FLUX_HISTORY as f32;
        self.beat_cooldown = (self.beat_cooldown - dt).max(0.0);

        let beat_onset = use_live
            && rms > 0.006
            && self.beat_cooldown <= 0.0
            && bass_flux > (avg_flux * 1.48).max(0.012);
        if beat_onset {
            self.beat_pulse = 1.0;
            self.beat_cooldown = 0.14;
            self.beat_count = self.beat_count.wrapping_add(1);
        } else {
            self.beat_pulse *= (-7.8 * dt).exp();
        }

        // Combine Live Normalized FFT with Calm Idle Breathing + Ballistic Attack/Decay & Gravity Peaks
        let smoothing = cfg.smoothing.clamp(0.25, 0.90);
        let release_alpha = 1.0 - smoothing.powf(0.55) * (1.0 - dt * 10.0).clamp(0.45, 0.96);
        let attack_alpha = (0.58 + (1.0 - smoothing) * 0.34).clamp(0.35, 0.92);

        for i in 0..NUM_BINS {
            let t = i as f32 / (NUM_BINS - 1) as f32;
            // Live compressed perceptual curve (sqrt-ish punch without clipping early)
            let live_norm = (raw_bins[i] / norm_div) * cfg.sensitivity;
            let live_amp = (live_norm / (1.0 + live_norm * 0.42)).clamp(0.0, 1.15);

            // Calm, hypnotic aurora breathing when paused/stopped
            let breath = ((self.time * 0.85 - t * 2.4).sin() * 0.5 + 0.5).max(0.0).powf(1.3);
            let ripple = (self.time * 1.45 + t * 5.2).cos() * 0.5 + 0.5;
            let env = (1.0 - (t - 0.32).abs() * 1.15).clamp(0.22, 1.0);
            let idle_amp = (0.045 + (breath * 0.14 + ripple * 0.065) * env).clamp(0.03, 0.28);

            let target = live_amp * (1.0 - self.idle_mix) + idle_amp * self.idle_mix;
            let prev = self.smooth_bins[i];
            let next = if target > prev {
                prev + (target - prev) * attack_alpha
            } else {
                prev + (target - prev) * release_alpha
            };
            self.smooth_bins[i] = next.clamp(0.0, 1.15);

            // True gravity peak-hold cap physics
            if next >= self.peaks[i] {
                self.peaks[i] = next;
                self.peak_hold[i] = 0.18; // hold crest for 180 ms
                self.peak_vel[i] = 0.0;
            } else if self.peak_hold[i] > 0.0 {
                self.peak_hold[i] -= dt;
            } else {
                self.peak_vel[i] += 2.6 * dt; // gravity acceleration
                self.peaks[i] = (self.peaks[i] - self.peak_vel[i] * dt).max(next);
            }
        }

        // Peak-blended band energies so focused vocals/snares/synths punch cleanly without dilution
        let band_energy = |a: usize, b: usize| -> f32 {
            let slice = &self.smooth_bins[a..b];
            let avg = slice.iter().sum::<f32>() / slice.len().max(1) as f32;
            let peak = slice.iter().copied().fold(0.0f32, f32::max);
            avg * 0.50 + peak * 0.50
        };
        let sub_bass = band_energy(0, 6);
        let bass = band_energy(6, 16);
        let mid = band_energy(16, 40);
        let treble = band_energy(40, NUM_BINS);

        // Zero-crossing phase-locked stereo oscilloscope (256 points)
        let mut wave_l = [0.0f32; WAVE_POINTS];
        let mut wave_r = [0.0f32; WAVE_POINTS];
        let search_start = FFT_SIZE - WAVE_POINTS * 3;
        let search_end = FFT_SIZE - WAVE_POINTS - 2;
        let mut trigger = search_start;
        if use_live {
            for i in search_start..search_end {
                let s0 = 0.5 * (self.raw_l[i] + self.raw_r[i]);
                let s1 = 0.5 * (self.raw_l[i + 1] + self.raw_r[i + 1]);
                if s0 <= 0.0 && s1 > 0.0 {
                    trigger = i;
                    break;
                }
            }
        }
        let wave_gain = (cfg.sensitivity / (rms.max(0.05) * 3.2)).clamp(0.6, 4.5);
        for i in 0..WAVE_POINTS {
            let x = i as f32 / (WAVE_POINTS - 1) as f32;
            let live_l = (self.raw_l[trigger + i] * wave_gain).clamp(-1.0, 1.0);
            let live_r = (self.raw_r[trigger + i] * wave_gain).clamp(-1.0, 1.0);
            let win = (x * PI).sin();
            let idle_l = ((x * TAU * 2.0 + self.time * 1.4).sin() * 0.18
                + (x * TAU * 3.5 - self.time * 0.9).sin() * 0.08)
                * win;
            let idle_r = ((x * TAU * 2.0 + self.time * 1.4 + 0.55).sin() * 0.16
                + (x * TAU * 4.0 + self.time * 1.1).cos() * 0.07)
                * win;
            wave_l[i] = live_l * (1.0 - self.idle_mix) + idle_l * self.idle_mix;
            wave_r[i] = live_r * (1.0 - self.idle_mix) + idle_r * self.idle_mix;
        }

        self.snapshot = DspSnapshot {
            bins: self.smooth_bins,
            peaks: self.peaks,
            wave_l,
            wave_r,
            sub_bass,
            bass,
            mid,
            treble,
            rms,
            beat_pulse: self.beat_pulse,
            beat_onset,
            beat_count: self.beat_count,
            #[cfg(test)]
            idle_mix: self.idle_mix,
            sample_rate,
            tap_status,
            has_live_audio: use_live,
            time: self.time,
        };
        &self.snapshot
    }

    fn run_fft_inplace(&mut self) {
        let mut size = 2usize;
        while size <= FFT_SIZE {
            let half = size / 2;
            let step = FFT_SIZE / size;
            for start in (0..FFT_SIZE).step_by(size) {
                for j in 0..half {
                    let tw_idx = j * step;
                    let wr = self.twiddle_cos[tw_idx];
                    let wi = self.twiddle_sin[tw_idx];

                    let u_idx = start + j;
                    let v_idx = u_idx + half;
                    let vr = self.fft_re[v_idx];
                    let vi = self.fft_im[v_idx];

                    let tr = wr * vr - wi * vi;
                    let ti = wr * vi + wi * vr;

                    let ur = self.fft_re[u_idx];
                    let ui = self.fft_im[u_idx];

                    self.fft_re[u_idx] = ur + tr;
                    self.fft_im[u_idx] = ui + ti;
                    self.fft_re[v_idx] = ur - tr;
                    self.fft_im[v_idx] = ui - ti;
                }
            }
            size <<= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_sine(tap: &AudioTap, freq_hz: f32, amp: f32, sr: u32, samples: usize) {
        let mut l = Vec::with_capacity(samples);
        let mut r = Vec::with_capacity(samples);
        for i in 0..samples {
            let v = (TAU * freq_hz * i as f32 / sr as f32).sin() * amp;
            l.push(v);
            r.push(v);
        }
        tap.push_samples(&l, &r, sr);
    }

    #[test]
    fn fft_distinguishes_sub_bass_from_mid_tone() {
        let cfg = VisualizerConfig::default();
        let eq = [0.0; 10];

        let tap_low = AudioTap::new_passive();
        push_sine(&tap_low, 75.0, 0.6, 48_000, 4096);
        let mut dsp_low = DspAnalyzer::new();
        for _ in 0..12 {
            dsp_low.update(&tap_low, true, &eq, &cfg, 0.016);
        }
        assert!(
            dsp_low.snapshot.sub_bass + dsp_low.snapshot.bass > dsp_low.snapshot.treble * 2.5,
            "75 Hz tone should dominate bass over treble"
        );

        let tap_mid = AudioTap::new_passive();
        push_sine(&tap_mid, 1200.0, 0.6, 48_000, 4096);
        let mut dsp_mid = DspAnalyzer::new();
        for _ in 0..12 {
            dsp_mid.update(&tap_mid, true, &eq, &cfg, 0.016);
        }
        assert!(
            dsp_mid.snapshot.mid > dsp_mid.snapshot.sub_bass * 2.0,
            "1200 Hz tone should dominate mid over sub_bass"
        );
        assert!(dsp_mid.snapshot.bins.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn beat_onset_and_gravity_peak_hold_behave_physically() {
        let cfg = VisualizerConfig::default();
        let eq = [0.0; 10];
        let tap = AudioTap::new_passive();
        let mut dsp = DspAnalyzer::new();

        // Start with quiet floor
        let quiet = vec![0.001f32; 4096];
        tap.push_samples(&quiet, &quiet, 48_000);
        for _ in 0..15 {
            dsp.update(&tap, true, &eq, &cfg, 0.016);
        }

        // Inject sudden loud kick drum impulse at 65 Hz
        push_sine(&tap, 65.0, 0.9, 48_000, 4096);
        let mut saw_beat = false;
        for _ in 0..4 {
            if dsp.update(&tap, true, &eq, &cfg, 0.016).beat_onset {
                saw_beat = true;
            }
        }
        assert!(saw_beat, "sudden 65 Hz kick should trigger beat_onset");
        let crest_peak = dsp.snapshot.peaks[4];

        // Drop back to silence and verify peak holds briefly then falls under gravity
        tap.push_samples(&quiet, &quiet, 48_000);
        for _ in 0..35 {
            dsp.update(&tap, true, &eq, &cfg, 0.016);
        }
        assert!(
            dsp.snapshot.peaks[4] < crest_peak,
            "peak cap should fall under gravity after hold window"
        );
    }

    #[test]
    fn paused_state_transitions_smoothly_to_idle_breathing() {
        let cfg = VisualizerConfig::default();
        let eq = [0.0; 10];
        let tap = AudioTap::new_passive();
        let mut dsp = DspAnalyzer::new();
        for _ in 0..30 {
            dsp.update(&tap, false, &eq, &cfg, 0.02);
        }
        assert!(dsp.snapshot.idle_mix > 0.9);
        assert!(dsp.snapshot.bins.iter().all(|&b| (0.0..=0.35).contains(&b)));
    }

    #[test]
    fn direct_engine_tap_does_not_double_apply_eq_gains() {
        let cfg = VisualizerConfig::default();
        let flat = [0.0; 10];
        let boost = [12.0; 10];
        let tap_a = AudioTap::new_passive();
        let tap_b = AudioTap::new_passive();
        let n = 4096;
        let sine: Vec<f32> = (0..n)
            .map(|i| (TAU * 440.0 * i as f32 / 48_000.0).sin() * 0.5)
            .collect();
        tap_a.push_internal_pcm(&sine, &sine, 48_000);
        tap_b.push_internal_pcm(&sine, &sine, 48_000);

        let mut dsp_a = DspAnalyzer::new();
        let mut dsp_b = DspAnalyzer::new();
        for _ in 0..5 {
            dsp_a.update(&tap_a, true, &flat, &cfg, 0.016);
            dsp_b.update(&tap_b, true, &boost, &cfg, 0.016);
        }
        assert_eq!(dsp_a.snapshot.tap_status, TapStatus::DirectEngine);
        for i in 0..NUM_BINS {
            assert!(
                (dsp_a.snapshot.bins[i] - dsp_b.snapshot.bins[i]).abs() < 1e-4,
                "bin {i} diverged under DirectEngine: {} vs {}",
                dsp_a.snapshot.bins[i],
                dsp_b.snapshot.bins[i]
            );
        }
    }
}
