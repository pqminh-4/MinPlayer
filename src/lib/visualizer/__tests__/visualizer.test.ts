import { describe, expect, it } from 'vitest';
import { VisualizerAnalyzer } from '../audioAnalyzer';
import {
  clampVisualizerSettings,
  DEFAULT_VISUALIZER_SETTINGS,
  isRadialVisualizerMode,
  normalizeVisualizerMode,
  resolveVisualizerPalette,
  samplePaletteColor,
  VISUALIZER_STYLES,
} from '../presets';

describe('visualizer presets & migrations', () => {
  it('migrates legacy v1 visualizer modes cleanly and falls back safely', () => {
    expect(normalizeVisualizerMode('ribbon')).toBe('aurora_silk');
    expect(normalizeVisualizerMode('bars')).toBe('prism_bars');
    expect(normalizeVisualizerMode('orb')).toBe('solar_halo');
    expect(normalizeVisualizerMode('off')).toBe('off');
    expect(normalizeVisualizerMode('liquid_wave')).toBe('liquid_wave');
    expect(normalizeVisualizerMode('unknown_mode')).toBe('aurora_silk');
    expect(normalizeVisualizerMode(null)).toBe('aurora_silk');
  });

  it('registers all 8 distinct styles and classifies radial modes accurately', () => {
    expect(VISUALIZER_STYLES).toHaveLength(8);
    expect(isRadialVisualizerMode('solar_halo')).toBe(true);
    expect(isRadialVisualizerMode('orbital_rings')).toBe(true);
    expect(isRadialVisualizerMode('prism_bars')).toBe(false);
    expect(isRadialVisualizerMode('aurora_silk')).toBe(false);
    expect(isRadialVisualizerMode('off')).toBe(false);
  });

  it('clamps visualizer settings bounds and rejects invalid schemes', () => {
    const clamped = clampVisualizerSettings({
      colorScheme: 'invalid' as unknown as 'theme',
      sensitivity: 5.5,
      smoothing: -1,
      stageLayout: 'stage',
    });
    expect(clamped.colorScheme).toBe(DEFAULT_VISUALIZER_SETTINGS.colorScheme);
    expect(clamped.sensitivity).toBe(2.0);
    expect(clamped.smoothing).toBe(0.2);
    expect(clamped.stageLayout).toBe('stage');
  });

  it('resolves all 6 color palettes and samples interpolated/rainbow colors cleanly', () => {
    const themeColors: [string, string, string] = ['45 212 191', '56 189 248', '129 140 248'];
    const adaptive: [string, string, string] = ['255 100 50', '100 200 255', '120 80 220'];

    const themePal = resolveVisualizerPalette('theme', themeColors, adaptive);
    expect(themePal.rgb1).toEqual([45, 212, 191]);
    expect(samplePaletteColor(themePal, 0, 0.8)).toBe('rgb(45 212 191 / 0.800)');

    const adaptivePal = resolveVisualizerPalette('adaptive', themeColors, adaptive);
    expect(adaptivePal.rgb1).toEqual([255, 100, 50]);

    const rainbowPal = resolveVisualizerPalette('rainbow', themeColors, null);
    expect(rainbowPal.isRainbow).toBe(true);
    expect(samplePaletteColor(rainbowPal, 0.5, 1)).toMatch(/^hsla\(/);

    const neonPal = resolveVisualizerPalette('neon', themeColors, null);
    expect(neonPal.rgb1).toEqual([0, 245, 212]);

    const sunsetPal = resolveVisualizerPalette('sunset', themeColors, null);
    expect(sunsetPal.rgb1).toEqual([251, 191, 36]);

    const monoPal = resolveVisualizerPalette('mono', themeColors, null);
    expect(monoPal.isMono).toBe(true);
    expect(monoPal.rgb1).toEqual([248, 250, 252]);
  });
});

describe('VisualizerAnalyzer DSP', () => {
  function makeSineTimeData(length: number, phaseOffset = 0, amplitude = 100): Uint8Array {
    const buf = new Uint8Array(length);
    for (let i = 0; i < length; i++) {
      const val = 128 + Math.sin((i / 64) * Math.PI * 2 + phaseOffset) * amplitude;
      buf[i] = Math.max(0, Math.min(255, Math.round(val)));
    }
    return buf;
  }

  it('maps logarithmic frequency bands safely across 44.1kHz, 48kHz, and 96kHz sample rates', () => {
    const analyzer = new VisualizerAnalyzer(48, 64);
    const freq = new Uint8Array(1024).fill(160);
    const time = makeSineTimeData(2048);

    for (const sampleRate of [44100, 48000, 96000]) {
      const frame = analyzer.step({
        freqData: freq,
        timeData: time,
        sampleRate,
        dt: 1 / 60,
        isPlaying: true,
        sensitivity: 1.0,
        smoothing: 0.65,
      });

      expect(frame.bands).toHaveLength(48);
      for (let i = 0; i < frame.bands.length; i++) {
        expect(Number.isFinite(frame.bands[i])).toBe(true);
        expect(frame.bands[i]).toBeGreaterThanOrEqual(0);
        expect(frame.bands[i]).toBeLessThanOrEqual(1);
      }
      expect(frame.overall).toBeGreaterThan(0);
    }
  });

  it('holds peak caps briefly then drops them under gravity', () => {
    const analyzer = new VisualizerAnalyzer(32, 64);
    const loud = new Uint8Array(1024).fill(230);
    const silent = new Uint8Array(1024).fill(0);
    const flatTime = new Uint8Array(2048).fill(128);

    // Pump energy for several frames
    for (let i = 0; i < 12; i++) {
      analyzer.step({
        freqData: loud,
        timeData: flatTime,
        sampleRate: 48000,
        dt: 1 / 60,
        isPlaying: true,
        sensitivity: 1.0,
        smoothing: 0.4,
      });
    }
    const peakAtMax = analyzer.step({
      freqData: loud,
      timeData: flatTime,
      sampleRate: 48000,
      dt: 1 / 60,
      isPlaying: true,
      sensitivity: 1.0,
      smoothing: 0.4,
    }).peaks[8];
    expect(peakAtMax).toBeGreaterThan(0.7);

    // Drop input to silence — peak should hold above falling band during hold window (~160ms)
    const duringHold = analyzer.step({
      freqData: silent,
      timeData: flatTime,
      sampleRate: 48000,
      dt: 0.04,
      isPlaying: true,
      sensitivity: 1.0,
      smoothing: 0.4,
    });
    expect(duringHold.peaks[8]).toBeCloseTo(peakAtMax, 3);
    expect(duringHold.peaks[8]).toBeGreaterThan(duringHold.bands[8]);

    // After hold expires (~0.5s total), gravity pulls peak downward
    let afterGravity = duringHold;
    for (let i = 0; i < 15; i++) {
      afterGravity = analyzer.step({
        freqData: silent,
        timeData: flatTime,
        sampleRate: 48000,
        dt: 0.04,
        isPlaying: true,
        sensitivity: 1.0,
        smoothing: 0.4,
      });
    }
    expect(afterGravity.peaks[8]).toBeLessThan(peakAtMax * 0.6);
  });

  it('triggers beatImpulse on sudden bass onset and locks rising zero-crossing waveform', () => {
    const analyzer = new VisualizerAnalyzer(32, 64);
    const quiet = new Uint8Array(1024).fill(15);
    const kick = new Uint8Array(1024).fill(15);
    for (let i = 1; i <= 16; i++) kick[i] = 245;
    const wave = makeSineTimeData(2048, 2.1, 110);

    // Establish quiet baseline
    for (let i = 0; i < 20; i++) {
      analyzer.step({
        freqData: quiet,
        timeData: wave,
        sampleRate: 48000,
        dt: 1 / 60,
        isPlaying: true,
        sensitivity: 1.0,
        smoothing: 0.5,
      });
    }

    // Inject sudden bass kick
    let kickedFrame = analyzer.step({
      freqData: kick,
      timeData: wave,
      sampleRate: 48000,
      dt: 1 / 60,
      isPlaying: true,
      sensitivity: 1.0,
      smoothing: 0.5,
    });
    for (let i = 0; i < 4; i++) {
      kickedFrame = analyzer.step({
        freqData: kick,
        timeData: wave,
        sampleRate: 48000,
        dt: 1 / 60,
        isPlaying: true,
        sensitivity: 1.0,
        smoothing: 0.5,
      });
    }

    expect(kickedFrame.beatImpulse).toBeGreaterThan(0.2);
    // Waveform starts near zero-crossing and moves positive
    expect(Math.abs(kickedFrame.waveform[0])).toBeLessThan(0.25);
    expect(kickedFrame.waveform[2]).toBeGreaterThan(0);
  });

  it('decays smoothly when paused and reports isSettled once rested', () => {
    const analyzer = new VisualizerAnalyzer(32, 64);
    const loud = new Uint8Array(1024).fill(220);
    const wave = makeSineTimeData(2048);

    for (let i = 0; i < 10; i++) {
      analyzer.step({
        freqData: loud,
        timeData: wave,
        sampleRate: 48000,
        dt: 1 / 60,
        isPlaying: true,
        sensitivity: 1.2,
        smoothing: 0.7,
      });
    }

    // Pause and advance ~1.2s in 30ms increments
    let frame = analyzer.step({
      freqData: loud,
      timeData: wave,
      sampleRate: 48000,
      dt: 0.03,
      isPlaying: false,
      sensitivity: 1.2,
      smoothing: 0.7,
    });
    expect(frame.isSettled).toBe(false);

    for (let i = 0; i < 40; i++) {
      frame = analyzer.step({
        freqData: loud,
        timeData: wave,
        sampleRate: 48000,
        dt: 0.03,
        isPlaying: false,
        sensitivity: 1.2,
        smoothing: 0.7,
      });
    }
    expect(frame.isSettled).toBe(true);
    expect(frame.overall).toBe(0);
    expect(frame.beatImpulse).toBe(0);
  });
});
