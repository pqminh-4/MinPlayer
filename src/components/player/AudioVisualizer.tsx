import { useEffect, useRef } from 'react';
import { audioEngine } from '@/lib/audioEngine';
import { useUIStore } from '@/store/useUIStore';
import type { VisualizerMode } from '@/types/media';

interface AudioVisualizerProps {
  mode: VisualizerMode;
  isPlaying: boolean;
  className?: string;
  compact?: boolean;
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
  className = 'h-24 w-full',
  compact = false,
  hidden = false,
}: AudioVisualizerProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const theme = useUIStore((s) => s.theme);
  const adaptiveColors = useUIStore((s) => s.adaptiveColors);
  const colorsRef = useRef<[string, string, string]>(['45 212 191', '56 189 248', '129 140 248']);

  // Cache CSS theme variables only when theme/adaptive colors change instead of calling getComputedStyle at 60fps
  useEffect(() => {
    colorsRef.current = [
      readCssRgb('--aurora-1', '45 212 191'),
      readCssRgb('--aurora-2', '56 189 248'),
      readCssRgb('--aurora-3', '129 140 248'),
    ];
  }, [theme, adaptiveColors]);

  useEffect(() => {
    if (mode === 'off' || hidden) return;
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    let rafId = 0;
    const barCount = compact ? 28 : 56;
    const peaks = new Float32Array(barCount);
    let phase = 0;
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

    const drawFrame = () => {
      const w = cssWidth;
      const h = cssHeight;
      if (w <= 0 || h <= 0) return;

      ctx.clearRect(0, 0, w, h);
      const [c1, c2, c3] = colorsRef.current;
      const freq = audioEngine.getFrequencyData();
      phase += isPlaying ? 0.032 : 0.008;

      if (mode === 'bars') {
        const gap = compact ? 2.5 : 4;
        const barW = Math.max(2, (w - gap * (barCount - 1)) / barCount);
        const grad = ctx.createLinearGradient(0, h, 0, 0);
        grad.addColorStop(0, `rgb(${c3} / 0.85)`);
        grad.addColorStop(0.55, `rgb(${c2} / 0.92)`);
        grad.addColorStop(1, `rgb(${c1} / 1)`);

        for (let i = 0; i < barCount; i++) {
          const bin = Math.min(
            freq.length - 1,
            Math.floor(Math.pow(i / barCount, 1.45) * (freq.length * 0.65)),
          );
          const val = isPlaying ? freq[bin] / 255 : 0.06 + Math.sin(phase + i * 0.25) * 0.03;
          const barH = Math.max(3, val * (h - 6));

          if (barH > peaks[i]) peaks[i] = barH;
          else peaks[i] = Math.max(barH, peaks[i] - 0.85);

          const x = i * (barW + gap);
          const y = h - barH;

          ctx.fillStyle = grad;
          ctx.beginPath();
          ctx.roundRect(x, y, barW, barH, [barW / 2, barW / 2, 2, 2]);
          ctx.fill();

          if (!compact) {
            ctx.fillStyle = `rgb(${c1} / 0.95)`;
            ctx.beginPath();
            ctx.roundRect(x, Math.max(1, h - peaks[i] - 3), barW, 2.2, 2);
            ctx.fill();
          }
        }
      } else if (mode === 'ribbon') {
        const layers = compact ? 2 : 3;
        const colors = [c1, c2, c3];
        for (let layer = 0; layer < layers; layer++) {
          ctx.beginPath();
          const midY = h * 0.56;
          const points = compact ? 36 : 72;
          for (let i = 0; i <= points; i++) {
            const ratio = i / points;
            const x = ratio * w;
            const bin = Math.min(freq.length - 1, Math.floor(ratio * 240));
            const amp = isPlaying ? freq[bin] / 255 : 0.08;
            const env = Math.sin(ratio * Math.PI);
            const wave =
              Math.sin(ratio * (5 + layer * 1.6) + phase * (1 + layer * 0.35)) *
              (h * 0.38 * amp + (compact ? 3 : 6)) *
              env;
            const y = midY + wave * (layer % 2 === 0 ? 1 : -0.82);
            if (i === 0) ctx.moveTo(x, y);
            else ctx.lineTo(x, y);
          }

          ctx.strokeStyle = `rgb(${colors[layer]} / ${0.88 - layer * 0.2})`;
          ctx.lineWidth = compact ? 1.8 : 2.5 - layer * 0.4;
          ctx.shadowColor = `rgb(${colors[layer]} / 0.65)`;
          ctx.shadowBlur = compact ? 8 : 16;
          ctx.stroke();

          if (layer === 0) {
            ctx.lineTo(w, h);
            ctx.lineTo(0, h);
            ctx.closePath();
            const fillGrad = ctx.createLinearGradient(0, 0, 0, h);
            fillGrad.addColorStop(0, `rgb(${c1} / 0.24)`);
            fillGrad.addColorStop(1, `rgb(${c3} / 0.01)`);
            ctx.shadowBlur = 0;
            ctx.fillStyle = fillGrad;
            ctx.fill();
          }
        }
      } else if (mode === 'orb') {
        const cx = w / 2;
        const cy = h / 2;
        const baseR = Math.min(w, h) * 0.32;
        const rays = 96;

        const radial = ctx.createRadialGradient(cx, cy, baseR * 0.4, cx, cy, baseR * 1.55);
        radial.addColorStop(0, `rgb(${c1} / 0.22)`);
        radial.addColorStop(0.55, `rgb(${c2} / 0.14)`);
        radial.addColorStop(1, 'transparent');
        ctx.fillStyle = radial;
        ctx.fillRect(0, 0, w, h);

        for (let i = 0; i < rays; i++) {
          const angle = (i / rays) * Math.PI * 2 - Math.PI / 2 + phase * 0.15;
          const bin = Math.min(freq.length - 1, Math.floor((i % (rays / 2)) * 4));
          const mag = isPlaying ? freq[bin] / 255 : 0.08 + Math.sin(phase * 2 + i * 0.3) * 0.04;
          const len = baseR * 0.08 + mag * baseR * 0.56;

          const x1 = cx + Math.cos(angle) * baseR;
          const y1 = cy + Math.sin(angle) * baseR;
          const x2 = cx + Math.cos(angle) * (baseR + len);
          const y2 = cy + Math.sin(angle) * (baseR + len);

          const mixColor = i % 3 === 0 ? c1 : i % 3 === 1 ? c2 : c3;
          ctx.strokeStyle = `rgb(${mixColor} / ${0.55 + mag * 0.45})`;
          ctx.lineWidth = 2.6;
          ctx.lineCap = 'round';
          ctx.beginPath();
          ctx.moveTo(x1, y1);
          ctx.lineTo(x2, y2);
          ctx.stroke();
        }
      }
    };

    resize();
    const ro = new ResizeObserver(() => {
      resize();
      if (!isPlaying) drawFrame();
    });
    ro.observe(canvas);

    if (!isPlaying) {
      // Draw a single calm static resting frame instead of burning 60fps CPU/GPU while paused
      drawFrame();
      return () => ro.disconnect();
    }

    const loop = () => {
      drawFrame();
      rafId = requestAnimationFrame(loop);
    };
    rafId = requestAnimationFrame(loop);
    return () => {
      cancelAnimationFrame(rafId);
      ro.disconnect();
    };
  }, [mode, isPlaying, compact, hidden, theme, adaptiveColors]);

  if (mode === 'off') return null;

  return <canvas ref={canvasRef} className={className} />;
}
