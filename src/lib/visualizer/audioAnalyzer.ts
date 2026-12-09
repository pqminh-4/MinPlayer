export interface AnalyzerFrame {
  /** Smoothed, perceptually weighted logarithmic frequency bands in [0, 1] */
  bands: Float32Array;
  /** Gravity peak-hold values per band in [0, 1] */
  peaks: Float32Array;
  /** Zero-crossing locked time-domain waveform samples in [-1, 1] */
  waveform: Float32Array;
  /** Sub-bass / bass energy (32-160 Hz) in [0, 1] */
  bass: number;
  /** Mid-range vocal/instrument energy (160-2400 Hz) in [0, 1] */
  mid: number;
  /** High-frequency sparkle energy (2.4k-16k Hz) in [0, 1] */
  treble: number;
  /** Overall perceived loudness energy in [0, 1] */
  overall: number;
  /** Sharp beat/kick onset transient pulse in [0, 1] */
  beatImpulse: number;
  /** True when paused and all decayed physics values have settled to rest */
  isSettled: boolean;
}

export interface AnalyzerStepParams {
  freqData: Uint8Array;
  timeData: Uint8Array;
  sampleRate: number;
  dt: number;
  isPlaying: boolean;
  sensitivity: number;
  smoothing: number;
}

interface BandBinRange {
  startBin: number;
  endBin: number;
  centerBin: number;
  tiltGain: number;
}

const MIN_FREQ_HZ = 32;
const MAX_FREQ_HZ = 16500;
const PEAK_HOLD_SEC = 0.16;
const PEAK_GRAVITY = 2.8;
const SETTLE_EPSILON = 0.004;

export class VisualizerAnalyzer {
  public readonly bandCount: number;
  public readonly waveCount: number;

  private readonly bands: Float32Array;
  private readonly peaks: Float32Array;
  private readonly peakHold: Float32Array;
  private readonly peakVel: Float32Array;
  private readonly waveform: Float32Array;
  private readonly targetBands: Float32Array;

  private cachedSampleRate = 0;
  private cachedBinCount = 0;
  private binRanges: BandBinRange[] = [];

  private bass = 0;
  private mid = 0;
  private treble = 0;
  private overall = 0;
  private bassEma = 0.15;
  private beatImpulse = 0;

  constructor(bandCount = 64, waveCount = 128) {
    this.bandCount = Math.max(8, bandCount);
    this.waveCount = Math.max(32, waveCount);

    this.bands = new Float32Array(this.bandCount);
    this.peaks = new Float32Array(this.bandCount);
    this.peakHold = new Float32Array(this.bandCount);
    this.peakVel = new Float32Array(this.bandCount);
    this.targetBands = new Float32Array(this.bandCount);
    this.waveform = new Float32Array(this.waveCount);
  }

  private ensureBinTable(sampleRate: number, binCount: number) {
    if (sampleRate === this.cachedSampleRate && binCount === this.cachedBinCount) return;
    this.cachedSampleRate = sampleRate;
    this.cachedBinCount = binCount;

    const nyquist = Math.max(8000, sampleRate / 2);
    const maxHz = Math.min(MAX_FREQ_HZ, nyquist * 0.92);
    const minHz = Math.min(MIN_FREQ_HZ, maxHz * 0.2);
    const logRatio = maxHz / minHz;

    this.binRanges = new Array<BandBinRange>(this.bandCount);
    for (let i = 0; i < this.bandCount; i++) {
      const t0 = i / this.bandCount;
      const t1 = (i + 1) / this.bandCount;
      const f0 = minHz * Math.pow(logRatio, t0);
      const f1 = minHz * Math.pow(logRatio, t1);
      const startBin = (f0 / nyquist) * binCount;
      const endBin = (f1 / nyquist) * binCount;
      const centerBin = (startBin + endBin) * 0.5;
      // Pink-noise tilt compensation so mids & highs dance gracefully alongside bass
      const normIdx = this.bandCount > 1 ? i / (this.bandCount - 1) : 0;
      const tiltGain = 0.78 + 0.64 * Math.pow(normIdx, 0.78);
      this.binRanges[i] = { startBin, endBin, centerBin, tiltGain };
    }
  }

  public step(params: AnalyzerStepParams): AnalyzerFrame {
    const dt = Math.max(0.001, Math.min(0.05, params.dt));
    const sensitivity = Math.max(0.5, Math.min(2.0, params.sensitivity));
    const smoothing = Math.max(0.2, Math.min(0.92, params.smoothing));
    const binCount = params.freqData.length;

    if (binCount > 0) {
      this.ensureBinTable(params.sampleRate || 48000, binCount);
    }

    // 1. Compute target logarithmic spectrum bands
    if (params.isPlaying && binCount > 0) {
      const freq = params.freqData;
      const maxBinIdx = binCount - 1;

      for (let i = 0; i < this.bandCount; i++) {
        const range = this.binRanges[i];
        let rawVal = 0;

        if (range.endBin - range.startBin < 1.0) {
          // Interpolate fractional sub-bass bins to prevent staircase steps
          const clamped = Math.max(0, Math.min(maxBinIdx, range.centerBin));
          const lo = Math.floor(clamped);
          const hi = Math.min(maxBinIdx, lo + 1);
          const frac = clamped - lo;
          rawVal = ((freq[lo] ?? 0) * (1 - frac) + (freq[hi] ?? 0) * frac) / 255;
        } else {
          const lo = Math.max(0, Math.min(maxBinIdx, Math.floor(range.startBin)));
          const hi = Math.max(lo, Math.min(maxBinIdx, Math.ceil(range.endBin)));
          let sum = 0;
          let peak = 0;
          const count = hi - lo + 1;
          for (let b = lo; b <= hi; b++) {
            const v = (freq[b] ?? 0) / 255;
            sum += v;
            if (v > peak) peak = v;
          }
          const avg = sum / count;
          // Blend average & local peak so crisp treble transients stay articulate
          rawVal = avg * 0.65 + peak * 0.35;
        }

        // Mild noise floor gate + perceptual tilt + soft-knee tanh compression
        const gated = rawVal < 0.018 ? 0 : (rawVal - 0.018) / 0.982;
        const gained = gated * range.tiltGain * sensitivity;
        this.targetBands[i] = Math.tanh(gained * 1.18);
      }
    } else {
      this.targetBands.fill(0);
    }

    // 2. Frame-rate independent asymmetric attack / release + gravity peak-hold
    const attackRate = 28 - smoothing * 13; // ~15..25 /s
    const releaseRate = params.isPlaying
      ? 14.5 * (1 - smoothing * 0.8) // ~3.8..12.2 /s
      : 7.5; // Smooth graceful collapse (~450ms) when paused

    const attackAlpha = 1 - Math.exp(-dt * attackRate);
    const releaseAlpha = 1 - Math.exp(-dt * releaseRate);

    let maxBand = 0;
    let maxPeak = 0;
    let bassSum = 0;
    let bassCount = 0;
    let midSum = 0;
    let midCount = 0;
    let trebleSum = 0;
    let trebleCount = 0;

    const bassEnd = Math.max(2, Math.floor(this.bandCount * 0.16));
    const midEnd = Math.max(bassEnd + 1, Math.floor(this.bandCount * 0.56));

    for (let i = 0; i < this.bandCount; i++) {
      const target = this.targetBands[i];
      const cur = this.bands[i];
      const alpha = target > cur ? attackAlpha : releaseAlpha;
      const next = cur + (target - cur) * alpha;
      this.bands[i] = next < SETTLE_EPSILON && !params.isPlaying ? 0 : next;

      // Gravity peak-hold
      if (this.bands[i] >= this.peaks[i]) {
        this.peaks[i] = this.bands[i];
        this.peakHold[i] = PEAK_HOLD_SEC;
        this.peakVel[i] = 0;
      } else if (this.peakHold[i] > 0 && params.isPlaying) {
        this.peakHold[i] -= dt;
      } else {
        this.peakVel[i] += PEAK_GRAVITY * dt;
        const dropped = this.peaks[i] - this.peakVel[i] * dt;
        this.peaks[i] = dropped <= this.bands[i] ? this.bands[i] : dropped;
        if (this.peaks[i] < SETTLE_EPSILON && !params.isPlaying) {
          this.peaks[i] = 0;
        }
      }

      const bVal = this.bands[i];
      if (bVal > maxBand) maxBand = bVal;
      if (this.peaks[i] > maxPeak) maxPeak = this.peaks[i];

      if (i < bassEnd) {
        bassSum += bVal;
        bassCount++;
      } else if (i < midEnd) {
        midSum += bVal;
        midCount++;
      } else {
        trebleSum += bVal;
        trebleCount++;
      }
    }

    // 3. Band energies & Beat Onset Detection
    this.bass = bassCount > 0 ? bassSum / bassCount : 0;
    this.mid = midCount > 0 ? midSum / midCount : 0;
    this.treble = trebleCount > 0 ? trebleSum / trebleCount : 0;
    this.overall = this.bass * 0.42 + this.mid * 0.36 + this.treble * 0.22;

    const emaAlpha = 1 - Math.exp(-dt * 3.2);
    this.bassEma += (this.bass - this.bassEma) * emaAlpha;

    if (params.isPlaying && this.bass > this.bassEma * 1.2 + 0.05 && this.bass > 0.16) {
      const punch = Math.min(1, (this.bass - this.bassEma) * 3.5);
      if (punch > this.beatImpulse) {
        this.beatImpulse = punch;
      }
    }
    this.beatImpulse *= Math.exp(-dt * 7.4);
    if (this.beatImpulse < SETTLE_EPSILON && !params.isPlaying) {
      this.beatImpulse = 0;
    }

    // 4. Zero-crossing locked time-domain waveform
    let maxWave = 0;
    const waveAlpha = 1 - Math.exp(-dt * (params.isPlaying ? 26 - smoothing * 10 : 8));

    if (params.isPlaying && params.timeData.length >= 64) {
      const td = params.timeData;
      const searchLimit = Math.floor(td.length * 0.45);
      let triggerIdx = 0;
      for (let k = 1; k < searchLimit; k++) {
        if (td[k - 1] < 128 && td[k] >= 128) {
          triggerIdx = k;
          break;
        }
      }
      const span = Math.min(td.length - triggerIdx, 512);
      const stepSize = span / this.waveCount;

      for (let i = 0; i < this.waveCount; i++) {
        const samplePos = triggerIdx + i * stepSize;
        const lo = Math.min(td.length - 1, Math.floor(samplePos));
        const hi = Math.min(td.length - 1, lo + 1);
        const frac = samplePos - lo;
        const rawByte = td[lo] * (1 - frac) + td[hi] * frac;
        const norm = ((rawByte - 128) / 128) * sensitivity * 1.25;
        // Soft Hann taper near left/right edges so wave anchors cleanly
        const ratio = i / (this.waveCount - 1);
        const edgeTaper = Math.sin(ratio * Math.PI);
        const envelope = 0.22 + 0.78 * Math.pow(edgeTaper, 0.55);
        const targetSample = Math.tanh(norm) * envelope;
        const smoothed = this.waveform[i] + (targetSample - this.waveform[i]) * waveAlpha;
        this.waveform[i] = smoothed;
        const absVal = Math.abs(smoothed);
        if (absVal > maxWave) maxWave = absVal;
      }
    } else {
      for (let i = 0; i < this.waveCount; i++) {
        const next = this.waveform[i] * (1 - waveAlpha);
        this.waveform[i] = Math.abs(next) < SETTLE_EPSILON ? 0 : next;
        const absVal = Math.abs(this.waveform[i]);
        if (absVal > maxWave) maxWave = absVal;
      }
    }

    const isSettled =
      !params.isPlaying &&
      maxBand < SETTLE_EPSILON &&
      maxPeak < SETTLE_EPSILON &&
      this.beatImpulse < SETTLE_EPSILON &&
      maxWave < SETTLE_EPSILON;

    return {
      bands: this.bands,
      peaks: this.peaks,
      waveform: this.waveform,
      bass: this.bass,
      mid: this.mid,
      treble: this.treble,
      overall: this.overall,
      beatImpulse: this.beatImpulse,
      isSettled,
    };
  }

  public reset() {
    this.bands.fill(0);
    this.peaks.fill(0);
    this.peakHold.fill(0);
    this.peakVel.fill(0);
    this.targetBands.fill(0);
    this.waveform.fill(0);
    this.bass = 0;
    this.mid = 0;
    this.treble = 0;
    this.overall = 0;
    this.bassEma = 0.15;
    this.beatImpulse = 0;
  }
}
