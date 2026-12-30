import { samplePaletteColor } from '../presets';
import type { VisualizerRenderContext, VisualizerRenderer } from './types';

function sampleSmoothBand(bands: Float32Array, t: number): number {
  const n = bands.length;
  if (n === 0) return 0;
  const idx = Math.max(0, Math.min(n - 1, t * (n - 1)));
  const lo = Math.floor(idx);
  const hi = Math.min(n - 1, lo + 1);
  const frac = idx - lo;
  // Local 3-point weighted average for liquid smoothness
  const prev = bands[Math.max(0, lo - 1)];
  const cur = bands[lo] * (1 - frac) + bands[hi] * frac;
  const next = bands[Math.min(n - 1, hi + 1)];
  return prev * 0.22 + cur * 0.56 + next * 0.22;
}

function traceSmoothSpline(
  ctx: CanvasRenderingContext2D,
  xs: Float32Array,
  ys: Float32Array,
  count: number,
) {
  if (count < 2) return;
  ctx.beginPath();
  ctx.moveTo(xs[0], ys[0]);
  for (let i = 1; i < count - 1; i++) {
    const midX = (xs[i] + xs[i + 1]) * 0.5;
    const midY = (ys[i] + ys[i + 1]) * 0.5;
    ctx.quadraticCurveTo(xs[i], ys[i], midX, midY);
  }
  ctx.lineTo(xs[count - 1], ys[count - 1]);
}

/**
 * 4. AURORA SILK (`aurora_silk`)
 * Signature multi-layered smooth Bézier northern lights curtains with additive
 * translucent fills, glowing double-pass silk threads, and shimmering crest glints.
 */
export function createAuroraSilkRenderer(): VisualizerRenderer {
  const maxNodes = 48;
  const xs = new Float32Array(maxNodes);
  const ys = new Float32Array(maxNodes);

  return {
    render(rc: VisualizerRenderContext) {
      const { ctx, width: w, height: h, time, frame, palette, variant, reducedMotion, isLightMode } = rc;
      const isCompact = variant === 'compact';
      const layers = isCompact ? 2 : 4;
      const nodeCount = isCompact ? 24 : variant === 'stage' ? 44 : 34;
      const motionScale = reducedMotion ? 0.35 : 1;
      const phase = time * 1.15 * motionScale;
      const hueShift = time * 10;

      ctx.save();
      ctx.globalCompositeOperation = isLightMode ? 'source-over' : 'lighter';

      for (let layer = layers - 1; layer >= 0; layer--) {
        const layerNorm = layers > 1 ? layer / (layers - 1) : 0;
        const baseY = h * (isCompact ? 0.62 : 0.58 + (layer - 1.5) * 0.045);
        const freqRangeStart = layer * 0.14;
        const freqRangeSpan = 0.55;
        const waveCycles = 2.4 + layer * 0.75;
        const speedMul = (layer % 2 === 0 ? 1 : -0.82) * (0.85 + layer * 0.25);

        for (let i = 0; i < nodeCount; i++) {
          const ratio = i / (nodeCount - 1);
          xs[i] = ratio * w;

          // Symmetrical frequency mirror along ribbon so both left & right flow organically
          const symRatio = Math.abs(ratio * 2 - 1); // 0 at center, 1 at edges
          const bandPos = Math.min(0.98, freqRangeStart + symRatio * freqRangeSpan);
          const amp = sampleSmoothBand(frame.bands, bandPos);

          // Graceful bell envelope fading neatly into left/right edges
          const env = Math.pow(Math.sin(ratio * Math.PI), 0.78);
          const harmonic =
            Math.sin(ratio * Math.PI * waveCycles + phase * speedMul + layer * 1.45) * 0.62 +
            Math.cos(ratio * Math.PI * (waveCycles * 1.6) - phase * (speedMul * 0.7) + layer) * 0.38;

          const activeLift = amp * h * (isCompact ? 0.38 : 0.36 - layer * 0.035);
          const idleDrift = (isCompact ? 2.5 : 5) * (0.4 + frame.overall * 0.6);
          const yOffset = (harmonic * (activeLift + idleDrift) - activeLift * 0.28) * env;

          ys[i] = Math.max(4, Math.min(h - 3, baseY + yOffset));
        }

        // Translucent northern-lights curtain fill beneath spline
        traceSmoothSpline(ctx, xs, ys, nodeCount);
        ctx.lineTo(w, h);
        ctx.lineTo(0, h);
        ctx.closePath();

        const fillGrad = ctx.createLinearGradient(0, h * 0.12, 0, h);
        const fillAlphaTop = (isCompact ? 0.14 : 0.2) * (1 - layerNorm * 0.38) * (0.55 + frame.overall * 0.65);
        fillGrad.addColorStop(0, samplePaletteColor(palette, layerNorm, fillAlphaTop, hueShift));
        fillGrad.addColorStop(0.55, samplePaletteColor(palette, (layerNorm + 0.35) % 1, fillAlphaTop * 0.36, hueShift));
        fillGrad.addColorStop(1, 'transparent');
        ctx.fillStyle = fillGrad;
        ctx.fill();

        // Horizontal gradient for silk edge strokes
        const strokeGrad = ctx.createLinearGradient(0, 0, w, 0);
        const coreAlpha = (isCompact ? 0.68 : 0.88) - layerNorm * 0.22;
        strokeGrad.addColorStop(0, samplePaletteColor(palette, 0, 0.08, hueShift));
        strokeGrad.addColorStop(0.22, samplePaletteColor(palette, layerNorm * 0.5, coreAlpha, hueShift));
        strokeGrad.addColorStop(0.5, samplePaletteColor(palette, (layerNorm + 0.45) % 1, Math.min(1, coreAlpha + 0.12), hueShift));
        strokeGrad.addColorStop(0.78, samplePaletteColor(palette, 1 - layerNorm * 0.3, coreAlpha, hueShift));
        strokeGrad.addColorStop(1, samplePaletteColor(palette, 1, 0.08, hueShift));

        // Soft outer silk bloom stroke (cheap & silky replacement for shadowBlur)
        traceSmoothSpline(ctx, xs, ys, nodeCount);
        ctx.strokeStyle = samplePaletteColor(palette, layerNorm, coreAlpha * 0.22, hueShift);
        ctx.lineWidth = isCompact ? 5 : 9 - layer * 1.4;
        ctx.lineCap = 'round';
        ctx.lineJoin = 'round';
        ctx.stroke();

        // Crisp luminous silk core stroke
        traceSmoothSpline(ctx, xs, ys, nodeCount);
        ctx.strokeStyle = strokeGrad;
        ctx.lineWidth = isCompact ? 1.5 : 2.3 - layer * 0.32;
        ctx.stroke();

        // Delicate stardust glints along front ribbon peaks (non-compact)
        if (!isCompact && layer === 0 && frame.treble > 0.14) {
          for (let i = 3; i < nodeCount - 3; i += 4) {
            if (ys[i] < ys[i - 1] && ys[i] < ys[i + 1]) {
              const sparkle = Math.min(1, frame.treble * 1.35);
              ctx.fillStyle = isLightMode
                ? `rgba(17, 24, 21, ${(0.3 * sparkle).toFixed(3)})`
                : `rgba(255, 255, 255, ${(0.35 * sparkle).toFixed(3)})`;
              ctx.beginPath();
              ctx.arc(xs[i], ys[i], 1.6 + sparkle * 1.4, 0, Math.PI * 2);
              ctx.fill();
            }
          }
        }
      }

      ctx.restore();
    },
  };
}

/**
 * 5. LIQUID OSCILLOSCOPE (`liquid_wave`)
 * True zero-crossing stabilized time-domain waveform rendered with 3 chromatic
 * prism-separated Bézier threads, reactive line thickness, and soft plasma fill.
 */
export function createLiquidWaveRenderer(): VisualizerRenderer {
  const maxPts = 128;
  const xs = new Float32Array(maxPts);
  const ys = new Float32Array(maxPts);

  return {
    render(rc: VisualizerRenderContext) {
      const { ctx, width: w, height: h, time, frame, palette, variant, isPlaying, isLightMode } = rc;
      const isCompact = variant === 'compact';
      const wave = frame.waveform;
      const count = Math.min(maxPts, isCompact ? 64 : wave.length);
      const midY = h * 0.5;
      const ampScale = h * (isCompact ? 0.42 : 0.43);
      const hueShift = time * 14;

      // Subtle frosted studio graticule / baseline
      if (!isCompact) {
        ctx.strokeStyle = isLightMode ? 'rgba(17, 24, 21, 0.14)' : 'rgba(255, 255, 255, 0.08)';
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(0, midY);
        ctx.lineTo(w, midY);
        ctx.stroke();

        if (variant === 'stage') {
          ctx.fillStyle = isLightMode ? 'rgba(17, 24, 21, 0.2)' : 'rgba(255, 255, 255, 0.12)';
          const ticks = 16;
          for (let i = 1; i < ticks; i++) {
            const tx = (i / ticks) * w;
            ctx.fillRect(tx, midY - 3, 1, 6);
          }
        }
      }

      // Compute primary screen coordinates
      for (let i = 0; i < count; i++) {
        const ratio = i / (count - 1);
        xs[i] = ratio * w;
        const srcIdx = Math.min(wave.length - 1, Math.floor(ratio * (wave.length - 1)));
        let sample = wave[srcIdx];
        // Whisper-calm living filament when resting or near silence
        if (!isPlaying || frame.overall < 0.015) {
          const env = Math.sin(ratio * Math.PI);
          sample += Math.sin(ratio * Math.PI * 3 + time * 1.4) * 0.035 * env;
        }
        ys[i] = midY - sample * ampScale;
      }

      ctx.save();
      ctx.globalCompositeOperation = isLightMode ? 'source-over' : 'lighter';

      // Chromatic separation layers (back -> front)
      const threads = isCompact
        ? [
            { shiftY: 2.5, scale: 0.78, colorT: 0.85, width: 1.4, alpha: 0.42 },
            { shiftY: 0, scale: 1.0, colorT: 0.1, width: 1.9, alpha: 0.92 },
          ]
        : [
            { shiftY: 4.5, scale: 0.76, colorT: 1.0, width: 1.8, alpha: 0.45 },
            { shiftY: -3.2, scale: 0.9, colorT: 0.5, width: 2.1, alpha: 0.65 },
            { shiftY: 0, scale: 1.0, colorT: 0.05, width: 2.4 + frame.beatImpulse * 1.1, alpha: 0.96 },
          ];

      const tempY = new Float32Array(count);

      for (let tIdx = 0; tIdx < threads.length; tIdx++) {
        const th = threads[tIdx];
        for (let i = 0; i < count; i++) {
          const ratio = i / (count - 1);
          const env = Math.sin(ratio * Math.PI);
          const dy = ys[i] - midY;
          tempY[i] = midY + dy * th.scale + th.shiftY * env * (0.35 + frame.overall * 0.85);
        }

        // Subtle plasma ribbon fill under hero wave
        if (tIdx === threads.length - 1) {
          traceSmoothSpline(ctx, xs, tempY, count);
          ctx.lineTo(w, midY);
          ctx.lineTo(0, midY);
          ctx.closePath();
          const fillGrad = ctx.createLinearGradient(0, midY - ampScale, 0, midY + ampScale);
          fillGrad.addColorStop(0, samplePaletteColor(palette, 0.1, 0.18, hueShift));
          fillGrad.addColorStop(0.5, 'transparent');
          fillGrad.addColorStop(1, samplePaletteColor(palette, 0.9, 0.18, hueShift));
          ctx.fillStyle = fillGrad;
          ctx.fill();
        }

        // Soft wide glow pass
        traceSmoothSpline(ctx, xs, tempY, count);
        ctx.strokeStyle = samplePaletteColor(palette, th.colorT, th.alpha * 0.24, hueShift);
        ctx.lineWidth = th.width * 3.2;
        ctx.lineCap = 'round';
        ctx.lineJoin = 'round';
        ctx.stroke();

        // Crisp neon core stroke
        const lineGrad = ctx.createLinearGradient(0, 0, w, 0);
        lineGrad.addColorStop(0, samplePaletteColor(palette, 0, 0.08, hueShift));
        lineGrad.addColorStop(0.18, samplePaletteColor(palette, th.colorT, th.alpha, hueShift));
        lineGrad.addColorStop(
          0.5,
          tIdx === threads.length - 1
            ? isLightMode
              ? samplePaletteColor(palette, 0.48, 0.96, hueShift)
              : 'rgba(255,255,255,0.92)'
            : samplePaletteColor(palette, (th.colorT + 0.35) % 1, th.alpha, hueShift),
        );
        lineGrad.addColorStop(0.82, samplePaletteColor(palette, 1 - th.colorT * 0.4, th.alpha, hueShift));
        lineGrad.addColorStop(1, samplePaletteColor(palette, 1, 0.08, hueShift));

        traceSmoothSpline(ctx, xs, tempY, count);
        ctx.strokeStyle = lineGrad;
        ctx.lineWidth = th.width;
        ctx.stroke();
      }

      ctx.restore();
    },
  };
}
