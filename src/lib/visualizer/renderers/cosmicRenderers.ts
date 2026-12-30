import { samplePaletteColor } from '../presets';
import type { VisualizerRenderContext, VisualizerRenderer } from './types';

interface StarParticle {
  x: number; // normalized [-1.2, 1.2]
  y: number; // normalized [-1.2, 1.2]
  z: number; // depth [0.05, 1.0]
  prevSx: number;
  prevSy: number;
  hasPrev: boolean;
  colorT: number;
  size: number;
  twinkleOffset: number;
  bandSlot: number;
}

function respawnParticle(p: StarParticle, randomDepth: boolean) {
  const angle = Math.random() * Math.PI * 2;
  const dist = 0.08 + Math.random() * 0.95;
  p.x = Math.cos(angle) * dist;
  p.y = Math.sin(angle) * dist;
  p.z = randomDepth ? 0.08 + Math.random() * 0.92 : 0.85 + Math.random() * 0.15;
  p.hasPrev = false;
  p.colorT = Math.random();
  p.size = 0.8 + Math.random() * 1.9;
  p.twinkleOffset = Math.random() * Math.PI * 2;
  p.bandSlot = Math.random();
}

/**
 * 8. NEBULA PARTICLES (`nebula_particles`)
 * Zero-GC pooled 3D-depth cosmic starfield with drifting nebula clouds,
 * bass-accelerated warp streaks, constellation filaments, and treble star glints.
 */
export function createNebulaParticlesRenderer(): VisualizerRenderer {
  const MAX_PARTICLES = 136;
  const pool: StarParticle[] = Array.from({ length: MAX_PARTICLES }, () => {
    const p: StarParticle = {
      x: 0,
      y: 0,
      z: 1,
      prevSx: 0,
      prevSy: 0,
      hasPrev: false,
      colorT: 0,
      size: 1,
      twinkleOffset: 0,
      bandSlot: 0,
    };
    respawnParticle(p, true);
    return p;
  });

  const screenX = new Float32Array(MAX_PARTICLES);
  const screenY = new Float32Array(MAX_PARTICLES);
  const brightness = new Float32Array(MAX_PARTICLES);

  return {
    reset() {
      for (const p of pool) respawnParticle(p, true);
    },
    render(rc: VisualizerRenderContext) {
      const { ctx, width: w, height: h, dt, time, frame, palette, variant, isPlaying, reducedMotion, isLightMode } = rc;
      const isCompact = variant === 'compact';
      const activeCount = isCompact ? 46 : variant === 'stage' ? MAX_PARTICLES : 86;
      const cx = w * 0.5;
      const cy = h * 0.5;
      const focal = Math.min(w, h) * (isCompact ? 0.9 : 0.72);
      const hueShift = time * 12;

      // 1. Soft audio-reactive nebula clouds
      const clouds = isCompact ? 2 : 3;
      for (let c = 0; c < clouds; c++) {
        const energy = c === 0 ? frame.bass : c === 1 ? frame.mid : frame.treble;
        const driftAngle = time * (0.22 + c * 0.09) * (c % 2 === 0 ? 1 : -1) + c * 2.1;
        const ox = cx + Math.cos(driftAngle) * w * (0.18 + c * 0.05);
        const oy = cy + Math.sin(driftAngle * 0.8) * h * 0.16;
        const rad = Math.max(24, Math.min(w, h) * (0.34 + energy * 0.24 + frame.beatImpulse * 0.08));
        const cloudGrad = ctx.createRadialGradient(ox, oy, 2, ox, oy, rad);
        cloudGrad.addColorStop(
          0,
          samplePaletteColor(palette, c / Math.max(1, clouds - 1), (isCompact ? 0.14 : 0.2) * (0.35 + energy * 0.85), hueShift),
        );
        cloudGrad.addColorStop(1, 'transparent');
        ctx.fillStyle = cloudGrad;
        ctx.fillRect(0, 0, w, h);
      }

      // 2. Advance & draw particles
      const baseWarp = isPlaying ? 0.09 + frame.bass * 0.42 + frame.beatImpulse * 0.72 : 0.015;
      const warpSpeed = baseWarp * (reducedMotion ? 0.25 : 1);
      const swirl = (reducedMotion ? 0 : 0.08 + frame.mid * 0.12) * dt;
      const cosS = Math.cos(swirl);
      const sinS = Math.sin(swirl);

      ctx.save();
      ctx.globalCompositeOperation = isLightMode ? 'source-over' : 'lighter';
      ctx.lineCap = 'round';

      let visibleBrightCount = 0;
      const brightIndices = new Int16Array(activeCount);

      for (let i = 0; i < activeCount; i++) {
        const p = pool[i];
        // Subtle cosmic swirl
        const nx = p.x * cosS - p.y * sinS;
        const ny = p.x * sinS + p.y * cosS;
        p.x = nx;
        p.y = ny;
        p.z -= warpSpeed * dt;

        if (p.z <= 0.05) {
          respawnParticle(p, false);
        }

        const invZ = 1 / p.z;
        const sx = cx + p.x * focal * invZ;
        const sy = cy + p.y * focal * invZ;

        if (sx < -24 || sx > w + 24 || sy < -24 || sy > h + 24) {
          respawnParticle(p, false);
          continue;
        }

        const depthFactor = Math.max(0, Math.min(1, 1 - p.z));
        const bandIdx = Math.min(frame.bands.length - 1, Math.floor(p.bandSlot * frame.bands.length));
        const bandVal = frame.bands[bandIdx] ?? 0;
        const twinkle = 0.72 + 0.28 * Math.sin(time * 4.2 + p.twinkleOffset);
        const alpha = Math.min(1, depthFactor * (0.48 + bandVal * 0.52) * twinkle);
        const r = Math.max(0.7, p.size * (0.45 + depthFactor * 1.45) * (0.85 + bandVal * 0.55));

        screenX[i] = sx;
        screenY[i] = sy;
        brightness[i] = alpha;

        // Draw warp streak during strong bass acceleration
        if (p.hasPrev && !reducedMotion && (frame.bass > 0.22 || frame.beatImpulse > 0.2)) {
          const dx = sx - p.prevSx;
          const dy = sy - p.prevSy;
          if (dx * dx + dy * dy < 3600) {
            ctx.strokeStyle = samplePaletteColor(palette, p.colorT, alpha * 0.48, hueShift);
            ctx.lineWidth = Math.max(0.8, r * 0.85);
            ctx.beginPath();
            ctx.moveTo(p.prevSx, p.prevSy);
            ctx.lineTo(sx, sy);
            ctx.stroke();
          }
        }

        // Soft glow halo around bright close stars
        if (!isCompact && depthFactor > 0.45) {
          ctx.fillStyle = samplePaletteColor(palette, p.colorT, alpha * 0.24, hueShift);
          ctx.beginPath();
          ctx.arc(sx, sy, r * 2.6, 0, Math.PI * 2);
          ctx.fill();
        }

        // Crisp star core
        ctx.fillStyle =
          depthFactor > 0.72 && frame.treble > 0.28
            ? isLightMode
              ? `rgba(20, 25, 23, ${alpha.toFixed(3)})`
              : `rgba(255, 255, 255, ${alpha.toFixed(3)})`
            : samplePaletteColor(palette, p.colorT, alpha, hueShift);
        ctx.beginPath();
        ctx.arc(sx, sy, r, 0, Math.PI * 2);
        ctx.fill();

        // Treble 4-point star glint on closest bright stars
        if (!isCompact && depthFactor > 0.78 && frame.treble > 0.3 && i % 4 === 0) {
          const flare = r * (2.4 + frame.treble * 2.6);
          ctx.strokeStyle = isLightMode
            ? `rgba(20, 25, 23, ${(alpha * 0.42).toFixed(3)})`
            : `rgba(255, 255, 255, ${(alpha * 0.45).toFixed(3)})`;
          ctx.lineWidth = 0.8;
          ctx.beginPath();
          ctx.moveTo(sx - flare, sy);
          ctx.lineTo(sx + flare, sy);
          ctx.moveTo(sx, sy - flare);
          ctx.lineTo(sx, sy + flare);
          ctx.stroke();
        }

        if (!isCompact && depthFactor > 0.48 && visibleBrightCount < 38) {
          brightIndices[visibleBrightCount++] = i;
        }

        p.prevSx = sx;
        p.prevSy = sy;
        p.hasPrev = true;
      }

      // 3. Delicate constellation lines connecting nearby bright foreground stars
      if (!isCompact && visibleBrightCount > 1) {
        const maxLinkDist = variant === 'stage' ? 115 : 85;
        const maxDistSq = maxLinkDist * maxLinkDist;
        ctx.lineWidth = 0.8;
        for (let a = 0; a < visibleBrightCount; a++) {
          const ia = brightIndices[a];
          for (let b = a + 1; b < visibleBrightCount; b++) {
            const ib = brightIndices[b];
            const dx = screenX[ia] - screenX[ib];
            const dy = screenY[ia] - screenY[ib];
            const dSq = dx * dx + dy * dy;
            if (dSq < maxDistSq) {
              const distRatio = 1 - Math.sqrt(dSq) / maxLinkDist;
              const lineAlpha = distRatio * Math.min(brightness[ia], brightness[ib]) * (0.22 + frame.mid * 0.25);
              ctx.strokeStyle = samplePaletteColor(palette, pool[ia].colorT, lineAlpha, hueShift);
              ctx.beginPath();
              ctx.moveTo(screenX[ia], screenY[ia]);
              ctx.lineTo(screenX[ib], screenY[ib]);
              ctx.stroke();
            }
          }
        }
      }

      ctx.restore();
    },
  };
}
