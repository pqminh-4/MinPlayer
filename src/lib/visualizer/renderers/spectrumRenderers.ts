import { samplePaletteColor } from '../presets';
import type { VisualizerRenderContext, VisualizerRenderer } from './types';

function sampleBand(bands: Float32Array, normPos: number): number {
  const n = bands.length;
  if (n === 0) return 0;
  const idx = Math.max(0, Math.min(n - 1, normPos * (n - 1)));
  const lo = Math.floor(idx);
  const hi = Math.min(n - 1, lo + 1);
  const frac = idx - lo;
  return bands[lo] * (1 - frac) + bands[hi] * frac;
}

/**
 * 1. PRISM SPECTRUM (`prism_bars`)
 * Logarithmic frosted-glass spectrum bars with horizontal palette sweep,
 * specular top gleam, gravity peak-hold caps, and luminous mirror floor reflection.
 */
export function createPrismBarsRenderer(): VisualizerRenderer {
  return {
    render(rc: VisualizerRenderContext) {
      const { ctx, width: w, height: h, frame, palette, variant, time, isLightMode } = rc;
      const isCompact = variant === 'compact';
      const barCount = isCompact ? 34 : variant === 'stage' ? 64 : 48;
      const gap = isCompact ? 2.5 : variant === 'stage' ? 4.5 : 3.5;
      const sidePad = isCompact ? 6 : 8;
      const usableW = Math.max(10, w - sidePad * 2);
      const barW = Math.max(2, (usableW - gap * (barCount - 1)) / barCount);
      const totalW = barCount * barW + (barCount - 1) * gap;
      const startX = (w - totalW) * 0.5;

      const horizonY = isCompact ? h - 2 : h * 0.75;
      const maxBarH = Math.max(8, horizonY - (isCompact ? 4 : 12));
      const mirrorMaxH = isCompact ? 0 : Math.max(4, h - horizonY - 4);
      const hueShift = time * 14;

      // Subtle horizon glow line (non-compact)
      if (!isCompact) {
        const lineGrad = ctx.createLinearGradient(startX, 0, startX + totalW, 0);
        lineGrad.addColorStop(0, 'rgba(255,255,255,0)');
        lineGrad.addColorStop(0.2, samplePaletteColor(palette, 0.15, 0.28 + frame.bass * 0.25, hueShift));
        lineGrad.addColorStop(0.5, samplePaletteColor(palette, 0.5, 0.42 + frame.bass * 0.35, hueShift));
        lineGrad.addColorStop(0.8, samplePaletteColor(palette, 0.85, 0.28 + frame.bass * 0.25, hueShift));
        lineGrad.addColorStop(1, 'rgba(255,255,255,0)');
        ctx.fillStyle = lineGrad;
        ctx.fillRect(startX, horizonY, totalW, 1);
      }

      // Pass 1: Soft additive bloom behind energetic bars
      ctx.save();
      ctx.globalCompositeOperation = isLightMode ? 'source-over' : 'lighter';
      for (let i = 0; i < barCount; i++) {
        const ratio = barCount > 1 ? i / (barCount - 1) : 0;
        const val = sampleBand(frame.bands, ratio);
        if (val < 0.18) continue;
        const barH = val * maxBarH;
        const x = startX + i * (barW + gap);
        const y = horizonY - barH;
        const bloomAlpha = (val - 0.15) * (isCompact ? 0.14 : 0.22);
        ctx.fillStyle = samplePaletteColor(palette, ratio, bloomAlpha, hueShift);
        ctx.beginPath();
        ctx.roundRect(x - 1.5, y - 2, barW + 3, barH + 2, barW);
        ctx.fill();
      }
      ctx.restore();

      // Pass 2: Main crisp glass bars + specular top highlight + peak caps + mirror reflection
      for (let i = 0; i < barCount; i++) {
        const ratio = barCount > 1 ? i / (barCount - 1) : 0;
        const val = sampleBand(frame.bands, ratio);
        const peakVal = sampleBand(frame.peaks, ratio);
        const restH = isCompact ? 2 : 3;
        const barH = Math.max(restH, val * maxBarH);
        const x = startX + i * (barW + gap);
        const y = horizonY - barH;
        const radius = Math.min(barW * 0.5, 5);

        // Bar body gradient (luminous top -> translucent base)
        const barGrad = ctx.createLinearGradient(0, y, 0, horizonY);
        barGrad.addColorStop(0, samplePaletteColor(palette, ratio, 0.96, hueShift));
        barGrad.addColorStop(0.65, samplePaletteColor(palette, ratio, 0.72, hueShift));
        barGrad.addColorStop(1, samplePaletteColor(palette, ratio, 0.3, hueShift));

        ctx.fillStyle = barGrad;
        ctx.beginPath();
        ctx.roundRect(x, y, barW, barH, [radius, radius, 1.5, 1.5]);
        ctx.fill();

        // Frosted glass specular glint on top of active bars
        if (!isCompact && barH > 10) {
          ctx.fillStyle = isLightMode
            ? `rgba(17, 24, 21, ${(0.12 + val * 0.22).toFixed(3)})`
            : `rgba(255, 255, 255, ${(0.22 + val * 0.45).toFixed(3)})`;
          ctx.beginPath();
          ctx.roundRect(x + 0.5, y + 0.5, Math.max(1, barW - 1), Math.min(3, barH * 0.16), radius);
          ctx.fill();
        }

        // Gravity peak-hold floating cap
        if (!isCompact && peakVal > 0.04) {
          const peakY = Math.max(2, horizonY - peakVal * maxBarH - 4.5);
          ctx.fillStyle = palette.isMono
            ? isLightMode
              ? `rgba(17, 24, 21, ${(0.65 + peakVal * 0.35).toFixed(3)})`
              : `rgba(255, 255, 255, ${(0.55 + peakVal * 0.42).toFixed(3)})`
            : samplePaletteColor(palette, ratio, 0.65 + peakVal * 0.35, hueShift);
          ctx.beginPath();
          ctx.roundRect(x, peakY, barW, 2.4, 2);
          ctx.fill();
        }

        // Soft mirror reflection beneath horizon
        if (!isCompact && mirrorMaxH > 6 && val > 0.02) {
          const reflH = Math.min(mirrorMaxH, barH * 0.42);
          const reflGrad = ctx.createLinearGradient(0, horizonY + 1, 0, horizonY + 1 + reflH);
          reflGrad.addColorStop(0, samplePaletteColor(palette, ratio, 0.28 * (0.4 + val * 0.6), hueShift));
          reflGrad.addColorStop(1, samplePaletteColor(palette, ratio, 0, hueShift));
          ctx.fillStyle = reflGrad;
          ctx.beginPath();
          ctx.roundRect(x, horizonY + 1.5, barW, reflH, [1, 1, radius, radius]);
          ctx.fill();
        }
      }
    },
  };
}

interface MirrorSpark {
  active: boolean;
  x: number;
  y: number;
  vx: number;
  vy: number;
  life: number;
  maxLife: number;
  size: number;
  tColor: number;
}

/**
 * 2. MIRROR PULSE (`mirror_pulse`)
 * Center-outward frequency distribution (deep bass centered, crisp highs at edges),
 * mirrored vertically around a luminous aurora core line with beat-triggered sparks.
 */
export function createMirrorPulseRenderer(): VisualizerRenderer {
  const sparks: MirrorSpark[] = Array.from({ length: 28 }, () => ({
    active: false,
    x: 0,
    y: 0,
    vx: 0,
    vy: 0,
    life: 0,
    maxLife: 0.6,
    size: 2,
    tColor: 0.5,
  }));
  let sparkCursor = 0;

  return {
    reset() {
      for (const s of sparks) s.active = false;
    },
    render(rc: VisualizerRenderContext) {
      const { ctx, width: w, height: h, dt, time, frame, palette, variant, isPlaying, reducedMotion, isLightMode } = rc;
      const isCompact = variant === 'compact';
      const halfCount = isCompact ? 18 : variant === 'stage' ? 36 : 26;
      const totalBars = halfCount * 2;
      const gap = isCompact ? 2.5 : variant === 'stage' ? 4 : 3.2;
      const sidePad = isCompact ? 8 : 14;
      const usableW = Math.max(12, w - sidePad * 2);
      const barW = Math.max(2, (usableW - gap * (totalBars - 1)) / totalBars);
      const midX = w * 0.5;
      const midY = h * 0.5;
      const maxHalfH = Math.max(6, h * (isCompact ? 0.44 : 0.42));
      const hueShift = time * 16;

      // Ambient radial center pulse
      const glowR = Math.min(w * 0.42, h * (0.65 + frame.bass * 0.35 + frame.beatImpulse * 0.2));
      const aura = ctx.createRadialGradient(midX, midY, 2, midX, midY, Math.max(10, glowR));
      aura.addColorStop(0, samplePaletteColor(palette, 0.25, (isCompact ? 0.12 : 0.22) * (0.4 + frame.bass * 0.8), hueShift));
      aura.addColorStop(0.55, samplePaletteColor(palette, 0.65, 0.06 * (0.3 + frame.mid), hueShift));
      aura.addColorStop(1, 'transparent');
      ctx.fillStyle = aura;
      ctx.fillRect(0, 0, w, h);

      // Center luminous axis
      const axisGrad = ctx.createLinearGradient(sidePad, 0, w - sidePad, 0);
      axisGrad.addColorStop(0, 'rgba(255,255,255,0)');
      axisGrad.addColorStop(0.25, samplePaletteColor(palette, 0.85, 0.22, hueShift));
      axisGrad.addColorStop(0.5, samplePaletteColor(palette, 0.15, 0.55 + frame.beatImpulse * 0.35, hueShift));
      axisGrad.addColorStop(0.75, samplePaletteColor(palette, 0.85, 0.22, hueShift));
      axisGrad.addColorStop(1, 'rgba(255,255,255,0)');
      ctx.fillStyle = axisGrad;
      ctx.fillRect(sidePad, midY - 0.75, w - sidePad * 2, 1.5);

      // Spawn subtle micro-sparks on punchy beats (non-compact)
      if (!isCompact && !reducedMotion && isPlaying && frame.beatImpulse > 0.36) {
        const spawnCount = frame.beatImpulse > 0.65 ? 3 : 1;
        for (let k = 0; k < spawnCount; k++) {
          const sp = sparks[sparkCursor];
          sparkCursor = (sparkCursor + 1) % sparks.length;
          const spread = (Math.random() - 0.5) * Math.min(w * 0.55, 360);
          const dir = Math.random() > 0.5 ? 1 : -1;
          sp.active = true;
          sp.x = midX + spread;
          sp.y = midY + dir * (6 + Math.random() * maxHalfH * 0.45);
          sp.vx = (Math.random() - 0.5) * 26;
          sp.vy = dir * (28 + Math.random() * 58);
          sp.life = 0;
          sp.maxLife = 0.45 + Math.random() * 0.45;
          sp.size = 1.4 + Math.random() * 1.8;
          sp.tColor = Math.min(1, Math.abs(spread) / Math.max(1, w * 0.35));
        }
      }

      // Draw symmetric pairs from center outward
      ctx.save();
      ctx.globalCompositeOperation = isLightMode ? 'source-over' : 'lighter';
      for (let i = 0; i < halfCount; i++) {
        const normDist = halfCount > 1 ? i / (halfCount - 1) : 0;
        // Center = bass (0), outer = treble (0.92), slightly contoured by envelope
        const val = sampleBand(frame.bands, normDist * 0.92);
        const contour = 1 - normDist * 0.22;
        const halfH = Math.max(isCompact ? 1.5 : 2.5, val * maxHalfH * contour);
        const offset = (i + 0.5) * (barW + gap);
        const radius = barW * 0.5;

        const drawCapsule = (cx: number) => {
          const x = cx - barW * 0.5;
          const y = midY - halfH;
          const fullH = halfH * 2;

          // Soft bloom pass
          if (val > 0.14) {
            ctx.fillStyle = samplePaletteColor(palette, normDist, (val - 0.1) * (isCompact ? 0.15 : 0.22), hueShift);
            ctx.beginPath();
            ctx.roundRect(x - 1.5, y - 2, barW + 3, fullH + 4, radius + 1.5);
            ctx.fill();
          }

          // Crisp symmetric capsule gradient (bright center -> vivid tips)
          const capGrad = ctx.createLinearGradient(0, y, 0, y + fullH);
          capGrad.addColorStop(0, samplePaletteColor(palette, normDist, 0.95, hueShift));
          capGrad.addColorStop(
            0.5,
            palette.isMono
              ? isLightMode
                ? 'rgba(17,24,21,0.9)'
                : 'rgba(255,255,255,0.92)'
              : samplePaletteColor(palette, normDist * 0.5, 0.88, hueShift),
          );
          capGrad.addColorStop(1, samplePaletteColor(palette, normDist, 0.95, hueShift));

          ctx.fillStyle = capGrad;
          ctx.beginPath();
          ctx.roundRect(x, y, barW, fullH, radius);
          ctx.fill();
        };

        drawCapsule(midX + offset);
        drawCapsule(midX - offset);
      }

      // Update & draw sparks
      if (!isCompact) {
        for (const sp of sparks) {
          if (!sp.active) continue;
          sp.life += dt;
          if (sp.life >= sp.maxLife) {
            sp.active = false;
            continue;
          }
          sp.x += sp.vx * dt;
          sp.y += sp.vy * dt;
          sp.vy *= Math.exp(-dt * 2.2);
          const alpha = (1 - sp.life / sp.maxLife) * 0.8;
          ctx.fillStyle = samplePaletteColor(palette, sp.tColor, alpha, hueShift);
          ctx.beginPath();
          ctx.arc(sp.x, sp.y, sp.size * (1 - (sp.life / sp.maxLife) * 0.4), 0, Math.PI * 2);
          ctx.fill();
        }
      }
      ctx.restore();
    },
  };
}

/**
 * 3. HI-FI LED MATRIX (`led_matrix`)
 * Segmented luminous hardware-style LED bar meter with ghost unlit grid,
 * hot-peak tip highlights, illuminated peak bricks, and soft floor glow.
 */
export function createLedMatrixRenderer(): VisualizerRenderer {
  return {
    render(rc: VisualizerRenderContext) {
      const { ctx, width: w, height: h, frame, palette, variant, time, isLightMode } = rc;
      const isCompact = variant === 'compact';
      const cols = isCompact ? 26 : variant === 'stage' ? 44 : 32;
      const rows = isCompact ? 7 : variant === 'stage' ? 16 : 12;

      const padX = isCompact ? 8 : 12;
      const padTop = isCompact ? 3 : 8;
      const padBottom = isCompact ? 2 : h * 0.14;
      const usableW = Math.max(12, w - padX * 2);
      const usableH = Math.max(12, h - padTop - padBottom);

      const gapX = isCompact ? 2.5 : variant === 'stage' ? 4 : 3.5;
      const gapY = isCompact ? 1.8 : 2.6;
      const cellW = Math.max(2.5, (usableW - gapX * (cols - 1)) / cols);
      const cellH = Math.max(2, (usableH - gapY * (rows - 1)) / rows);
      const totalW = cols * cellW + (cols - 1) * gapX;
      const startX = (w - totalW) * 0.5;
      const baseBottomY = padTop + rows * cellH + (rows - 1) * gapY;
      const hueShift = time * 12;

      for (let c = 0; c < cols; c++) {
        const colRatio = cols > 1 ? c / (cols - 1) : 0;
        const val = sampleBand(frame.bands, colRatio);
        const peakVal = sampleBand(frame.peaks, colRatio);
        const litRows = Math.round(val * rows);
        const peakRow = peakVal > 0.05 ? Math.min(rows - 1, Math.floor(peakVal * rows)) : -1;
        const x = startX + c * (cellW + gapX);

        for (let r = 0; r < rows; r++) {
          const y = baseBottomY - (r + 1) * cellH - r * gapY;
          const rowRatio = rows > 1 ? r / (rows - 1) : 0;
          const isLit = r < litRows;
          const isPeak = !isCompact && r === peakRow && peakRow >= litRows;

          if (!isLit && !isPeak) {
            if (!isCompact) {
              ctx.fillStyle =
                r === 0
                  ? samplePaletteColor(palette, palette.isRainbow ? colRatio : 1, 0.22, hueShift)
                  : isLightMode
                    ? 'rgba(17, 24, 21, 0.065)'
                    : 'rgba(255, 255, 255, 0.036)';
              ctx.beginPath();
              ctx.roundRect(x, y, cellW, cellH, 1.8);
              ctx.fill();
            }
            continue;
          }

          // Color climbs along palette vertically (or blends column hue for Rainbow)
          const colorPos = palette.isRainbow ? colRatio : 1 - rowRatio;
          const isHotTop = r >= rows - 2;

          if (isPeak) {
            ctx.fillStyle = palette.isMono
              ? isLightMode
                ? 'rgba(17, 24, 21, 0.92)'
                : 'rgba(255, 255, 255, 0.96)'
              : samplePaletteColor(palette, colorPos, 0.98, hueShift);
            ctx.beginPath();
            ctx.roundRect(x, y, cellW, cellH, 2);
            ctx.fill();
            // Subtle highlight filament across peak brick
            ctx.fillStyle = isLightMode ? 'rgba(255, 255, 255, 0.42)' : 'rgba(255, 255, 255, 0.55)';
            ctx.fillRect(x + 1, y + 0.5, Math.max(1, cellW - 2), Math.max(1, cellH * 0.35));
          } else {
            const alpha = 0.62 + rowRatio * 0.36;
            ctx.fillStyle = samplePaletteColor(palette, colorPos, alpha, hueShift);
            ctx.beginPath();
            ctx.roundRect(x, y, cellW, cellH, 1.8);
            ctx.fill();

            if (!isCompact && isHotTop) {
              ctx.fillStyle = isLightMode ? 'rgba(17, 24, 21, 0.14)' : 'rgba(255, 255, 255, 0.34)';
              ctx.beginPath();
              ctx.roundRect(x, y, cellW, cellH, 1.8);
              ctx.fill();
            }
          }
        }

        // Soft ambient glass reflection below bottom LED row
        if (!isCompact && val > 0.05) {
          const reflH = Math.min(padBottom - 2, cellH * 2.4 * val + 4);
          const reflGrad = ctx.createLinearGradient(0, baseBottomY + 2, 0, baseBottomY + 2 + reflH);
          reflGrad.addColorStop(0, samplePaletteColor(palette, palette.isRainbow ? colRatio : 1, 0.24 * val, hueShift));
          reflGrad.addColorStop(1, 'transparent');
          ctx.fillStyle = reflGrad;
          ctx.fillRect(x, baseBottomY + 2, cellW, reflH);
        }
      }
    },
  };
}
