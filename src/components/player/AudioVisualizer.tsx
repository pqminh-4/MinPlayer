import { useEffect, useRef } from 'react';
import { audioEngine } from '@/lib/audioEngine';
import { useUIStore } from '@/store/useUIStore';
import { resolveEffectiveMode } from '@/styles/themes';
import { VisualizerAnalyzer } from '@/lib/visualizer/audioAnalyzer';
import {
  resolveVisualizerPalette,
  type ResolvedVisualizerPalette,
} from '@/lib/visualizer/presets';
import {
  createVisualizerRenderer,
  type VisualizerVariant,
} from '@/lib/visualizer/renderers';
import type { VisualizerColorScheme, VisualizerMode } from '@/types/media';

interface AudioVisualizerProps {
  mode: VisualizerMode;
  isPlaying: boolean;
  colorScheme?: VisualizerColorScheme;
  sensitivity?: number;
  smoothing?: number;
  variant?: VisualizerVariant;
  /** Legacy shorthand for variant="compact" */
  compact?: boolean;
  /** Normalized radius ratio (0..0.48) of central circular disc for radial styles */
  innerDiscRatio?: number;
  /** Zero-rerender callback invoked each animation frame with smoothed bass & beat impulse */
  onEnergyFrame?: (bass: number, beat: number) => void;
  className?: string;
  /** Suspend animation completely when obscured by a fullscreen overlay */
  hidden?: boolean;
}

function readCssRgb(varName: string, fallback: string): string {
  const raw = getComputedStyle(document.documentElement).getPropertyValue(varName).trim();
  return raw || fallback;
}

export function AudioVisualizer({
  mode,
  isPlaying,
  colorScheme = 'theme',
  sensitivity = 1.0,
  smoothing = 0.68,
  variant,
  compact = false,
  innerDiscRatio,
  onEnergyFrame,
  className = 'h-24 w-full',
  hidden = false,
}: AudioVisualizerProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const theme = useUIStore((s) => s.theme);
  const adaptiveColors = useUIStore((s) => s.adaptiveColors);

  const effectiveVariant: VisualizerVariant = variant ?? (compact ? 'compact' : 'split');

  // Keep dynamic parameters in refs so live slider/color/play tweaks never reset the canvas or particle pool
  const paletteRef = useRef<ResolvedVisualizerPalette>(
    resolveVisualizerPalette('theme', ['45 212 191', '56 189 248', '129 140 248'], null),
  );
  const paramsRef = useRef({
    isPlaying,
    sensitivity,
    smoothing,
    innerDiscRatio,
    onEnergyFrame,
  });
  paramsRef.current = {
    isPlaying,
    sensitivity,
    smoothing,
    innerDiscRatio,
    onEnergyFrame,
  };

  // Wake-up trigger ref so changing isPlaying/palette/params restarts a settled loop cleanly
  const wakeRef = useRef<(() => void) | null>(null);

  // Cache CSS theme & palette variables only when theme/adaptive/colorScheme change
  useEffect(() => {
    const syncPalette = () => {
      const isLightMode = resolveEffectiveMode(theme) === 'light';
      const themeTriplets: [string, string, string] = [
        readCssRgb('--aurora-1', isLightMode ? '20 108 71' : '34 160 107'),
        readCssRgb('--aurora-2', '26 127 142'),
        readCssRgb('--aurora-3', isLightMode ? '43 108 176' : '91 147 214'),
      ];
      paletteRef.current = resolveVisualizerPalette(
        colorScheme,
        themeTriplets,
        adaptiveColors,
        isLightMode,
      );
      wakeRef.current?.();
    };
    syncPalette();
    if (theme !== 'system' || typeof window === 'undefined' || !window.matchMedia) return;
    const media = window.matchMedia('(prefers-color-scheme: light)');
    media.addEventListener('change', syncPalette);
    return () => media.removeEventListener('change', syncPalette);
  }, [theme, adaptiveColors, colorScheme]);

  // Wake up loop immediately when playback state or tuning changes
  useEffect(() => {
    wakeRef.current?.();
  }, [isPlaying, sensitivity, smoothing, innerDiscRatio]);

  useEffect(() => {
    if (mode === 'off' || hidden) {
      paramsRef.current.onEnergyFrame?.(0, 0);
      return;
    }

    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    const bandCount = effectiveVariant === 'compact' ? 32 : 64;
    const waveCount = effectiveVariant === 'compact' ? 64 : 128;
    const analyzer = new VisualizerAnalyzer(bandCount, waveCount);
    const renderer = createVisualizerRenderer(mode);
    const reducedMotion =
      typeof window !== 'undefined' &&
      typeof window.matchMedia === 'function' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches;

    let rafId = 0;
    let running = false;
    let lastTs = performance.now();
    let elapsedTime = 0;
    let cssWidth = 0;
    let cssHeight = 0;

    const resize = () => {
      const rect = canvas.getBoundingClientRect();
      cssWidth = rect.width;
      cssHeight = rect.height;
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      canvas.width = Math.max(1, Math.floor(cssWidth * dpr));
      canvas.height = Math.max(1, Math.floor(cssHeight * dpr));
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    };

    const drawStep = (now: number) => {
      const dt = Math.max(0.001, Math.min(0.05, (now - lastTs) / 1000));
      lastTs = now;

      const p = paramsRef.current;
      elapsedTime += p.isPlaying ? dt : dt * 0.25;

      const w = cssWidth;
      const h = cssHeight;
      // Stop the rAF loop cleanly when hidden (e.g. minimized to tray) or 0x0 — ResizeObserver / visibilitychange wakes it
      if (w <= 0 || h <= 0 || (typeof document !== 'undefined' && document.hidden)) {
        return true;
      }

      const freqData = audioEngine.getFrequencyData();
      const timeData = audioEngine.getTimeDomainData();
      const sampleRate = audioEngine.getSampleRate();

      const frame = analyzer.step({
        freqData,
        timeData,
        sampleRate,
        dt,
        isPlaying: p.isPlaying,
        sensitivity: p.sensitivity,
        smoothing: p.smoothing,
      });

      ctx.clearRect(0, 0, w, h);
      renderer.render({
        ctx,
        width: w,
        height: h,
        dt,
        time: elapsedTime,
        frame,
        palette: paletteRef.current,
        variant: effectiveVariant,
        isPlaying: p.isPlaying,
        innerDiscRatio: p.innerDiscRatio,
        reducedMotion,
        isLightMode: paletteRef.current.isLightMode,
      });

      p.onEnergyFrame?.(frame.bass, frame.beatImpulse);
      return frame.isSettled;
    };

    const loop = (now: number) => {
      const settled = drawStep(now);
      if (settled) {
        running = false;
        rafId = 0;
        return;
      }
      rafId = requestAnimationFrame(loop);
    };

    const startLoop = () => {
      if (running) return;
      running = true;
      lastTs = performance.now();
      rafId = requestAnimationFrame(loop);
    };

    wakeRef.current = () => {
      if (paramsRef.current.isPlaying) {
        startLoop();
      } else if (!running) {
        // Render one fresh frame with updated palette/dimensions, or decay to rest
        startLoop();
      }
    };

    resize();
    const ro = new ResizeObserver(() => {
      resize();
      if (cssWidth > 0 && cssHeight > 0 && !running) {
        startLoop();
      }
    });
    ro.observe(canvas);

    const onVisibility = () => {
      if (!document.hidden && cssWidth > 0 && cssHeight > 0) {
        startLoop();
      }
    };
    document.addEventListener('visibilitychange', onVisibility);

    // Kick off initial render (will settle & stop automatically if paused or 0x0)
    startLoop();

    return () => {
      wakeRef.current = null;
      running = false;
      if (rafId) cancelAnimationFrame(rafId);
      ro.disconnect();
      document.removeEventListener('visibilitychange', onVisibility);
      renderer.reset?.();
      paramsRef.current.onEnergyFrame?.(0, 0);
    };
  }, [mode, effectiveVariant, hidden]);

  if (mode === 'off') return null;

  return <canvas ref={canvasRef} className={className} />;
}
