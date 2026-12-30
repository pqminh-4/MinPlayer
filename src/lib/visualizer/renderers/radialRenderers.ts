import { samplePaletteColor } from '../presets';
import type { VisualizerRenderContext, VisualizerRenderer } from './types';

function sampleBand(bands: Float32Array, t: number): number {
  const n = bands.length;
  if (n === 0) return 0;
  const idx = Math.max(0, Math.min(n - 1, t * (n - 1)));
  const lo = Math.floor(idx);
  const hi = Math.min(n - 1, lo + 1);
  return bands[lo] * (1 - (idx - lo)) + bands[hi] * (idx - lo);
}

interface Shockwave {
  active: boolean;
  radius: number;
  alpha: number;
  speed: number;
  colorT: number;
}

/**
 * 6. SOLAR HALO (`solar_halo`)
 * Precision radial spectrum rays + smooth outer spline halo + bass shockwaves
 * strictly orbiting OUTSIDE `innerDiscRatio` so circular artwork is never obscured.
 * In compact dock mode, renders a radiant sunrise horizon fan.
 */
export function createSolarHaloRenderer(): VisualizerRenderer {
  const shockwaves: Shockwave[] = Array.from({ length: 5 }, () => ({
    active: false,
    radius: 0,
    alpha: 0,
    speed: 90,
    colorT: 0.2,
  }));
  let shockCursor = 0;
  let shockCooldown = 0;

  return {
    reset() {
      for (const s of shockwaves) s.active = false;
      shockCooldown = 0;
    },
    render(rc: VisualizerRenderContext) {
      const { ctx, width: w, height: h, dt, time, frame, palette, variant, isPlaying, innerDiscRatio, reducedMotion, isLightMode } = rc;
      const hueShift = time * 14;

      // Compact Dock variant: radiant half-halo rising from bottom center
      if (variant === 'compact') {
        const cx = w * 0.5;
        const cy = h + 16;
        const baseR = Math.min(w * 0.16, 48);
        const maxLen = Math.max(16, h * 0.85);
        const rays = 48;

        const glow = ctx.createRadialGradient(cx, h, 4, cx, h, w * 0.36);
        glow.addColorStop(0, samplePaletteColor(palette, 0.15, 0.22 + frame.bass * 0.2, hueShift));
        glow.addColorStop(1, 'transparent');
        ctx.fillStyle = glow;
        ctx.fillRect(0, 0, w, h);

        ctx.save();
        ctx.globalCompositeOperation = isLightMode ? 'source-over' : 'lighter';
        ctx.lineCap = 'round';
        for (let i = 0; i < rays; i++) {
          const ratio = i / (rays - 1);
          const sym = Math.abs(ratio * 2 - 1);
          const val = sampleBand(frame.bands, sym * 0.85);
          const angle = Math.PI + 0.16 + ratio * (Math.PI - 0.32);
          const len = 4 + val * maxLen;
          const x1 = cx + Math.cos(angle) * baseR;
          const y1 = cy + Math.sin(angle) * baseR;
          const x2 = cx + Math.cos(angle) * (baseR + len);
          const y2 = cy + Math.sin(angle) * (baseR + len);

          ctx.strokeStyle = samplePaletteColor(palette, sym, 0.35 + val * 0.6, hueShift);
          ctx.lineWidth = 2.2;
          ctx.beginPath();
          ctx.moveTo(x1, y1);
          ctx.lineTo(x2, y2);
          ctx.stroke();
        }
        ctx.restore();
        return;
      }

      // Stage / Split full radial presentation
      const cx = w * 0.5;
      const cy = h * 0.5;
      const minDim = Math.min(w, h);
      const discR = innerDiscRatio ? minDim * innerDiscRatio : minDim * 0.24;
      const breath = (frame.bass * 6 + frame.beatImpulse * 5) * (reducedMotion ? 0.3 : 1);
      const baseR = discR + Math.max(8, minDim * 0.028) + breath * 0.35;
      const maxRayLen = Math.max(22, minDim * 0.48 - baseR);

      // 1. Ambient concentric aurora corona behind disc
      const corona = ctx.createRadialGradient(
        cx,
        cy,
        Math.max(4, discR * 0.72),
        cx,
        cy,
        Math.min(minDim * 0.5, baseR + maxRayLen * 1.15),
      );
      corona.addColorStop(0, samplePaletteColor(palette, 0.1, 0.28 + frame.bass * 0.24, hueShift));
      corona.addColorStop(0.55, samplePaletteColor(palette, 0.55, 0.12 + frame.mid * 0.14, hueShift));
      corona.addColorStop(1, 'transparent');
      ctx.fillStyle = corona;
      ctx.fillRect(0, 0, w, h);

      ctx.save();
      ctx.globalCompositeOperation = isLightMode ? 'source-over' : 'lighter';

      // 2. Beat-triggered expanding shockwave rings
      shockCooldown = Math.max(0, shockCooldown - dt);
      if (isPlaying && !reducedMotion && frame.beatImpulse > 0.34 && shockCooldown <= 0) {
        const sw = shockwaves[shockCursor];
        shockCursor = (shockCursor + 1) % shockwaves.length;
        sw.active = true;
        sw.radius = baseR;
        sw.alpha = 0.42 + frame.beatImpulse * 0.32;
        sw.speed = 65 + frame.beatImpulse * 95;
        sw.colorT = Math.random() * 0.7;
        shockCooldown = 0.24;
      }

      for (const sw of shockwaves) {
        if (!sw.active) continue;
        sw.radius += sw.speed * dt;
        sw.alpha *= Math.exp(-dt * 2.8);
        if (sw.alpha < 0.015 || sw.radius > minDim * 0.52) {
          sw.active = false;
          continue;
        }
        ctx.strokeStyle = samplePaletteColor(palette, sw.colorT, sw.alpha, hueShift);
        ctx.lineWidth = 1.6;
        ctx.beginPath();
        ctx.arc(cx, cy, sw.radius, 0, Math.PI * 2);
        ctx.stroke();
      }

      // 3. Delicate luminous inner halo ring framing the disc
      ctx.strokeStyle = samplePaletteColor(palette, 0.2, 0.35 + frame.bass * 0.35, hueShift);
      ctx.lineWidth = 1.4;
      ctx.beginPath();
      ctx.arc(cx, cy, baseR - 2.5, 0, Math.PI * 2);
      ctx.stroke();

      // 4. Symmetric radial frequency rays + outer silky halo spline
      const rays = variant === 'stage' ? 120 : 96;
      const rotation = reducedMotion ? 0 : time * 0.12;
      const tipX = new Float32Array(rays);
      const tipY = new Float32Array(rays);

      ctx.lineCap = 'round';
      for (let i = 0; i < rays; i++) {
        const angle = (i / rays) * Math.PI * 2 - Math.PI * 0.5 + rotation;
        // Symmetrical left-right mirroring around the circle (0..1..0)
        const halfIdx = i < rays / 2 ? i / (rays / 2) : (rays - i) / (rays / 2);
        const val = sampleBand(frame.bands, halfIdx * 0.9);
        const len = 4 + val * maxRayLen;

        const cosA = Math.cos(angle);
        const sinA = Math.sin(angle);
        const x1 = cx + cosA * baseR;
        const y1 = cy + sinA * baseR;
        const x2 = cx + cosA * (baseR + len);
        const y2 = cy + sinA * (baseR + len);
        tipX[i] = x2;
        tipY[i] = y2;

        // Soft bloom stroke for energetic rays
        if (val > 0.25) {
          ctx.strokeStyle = samplePaletteColor(palette, halfIdx, (val - 0.2) * 0.26, hueShift);
          ctx.lineWidth = variant === 'stage' ? 5.6 : 4.6;
          ctx.beginPath();
          ctx.moveTo(x1, y1);
          ctx.lineTo(x2, y2);
          ctx.stroke();
        }

        // Crisp luminous ray
        ctx.strokeStyle = samplePaletteColor(palette, halfIdx, 0.42 + val * 0.58, hueShift);
        ctx.lineWidth = variant === 'stage' ? 2.5 : 2.1;
        ctx.beginPath();
        ctx.moveTo(x1, y1);
        ctx.lineTo(x2, y2);
        ctx.stroke();
      }

      // 5. Outer closed smooth spline connecting ray tips
      ctx.beginPath();
      const lastX = (tipX[rays - 1] + tipX[0]) * 0.5;
      const lastY = (tipY[rays - 1] + tipY[0]) * 0.5;
      ctx.moveTo(lastX, lastY);
      for (let i = 0; i < rays; i++) {
        const next = (i + 1) % rays;
        const midX = (tipX[i] + tipX[next]) * 0.5;
        const midY = (tipY[i] + tipY[next]) * 0.5;
        ctx.quadraticCurveTo(tipX[i], tipY[i], midX, midY);
      }
      ctx.closePath();
      ctx.strokeStyle = samplePaletteColor(palette, 0.15, 0.26 + frame.overall * 0.32, hueShift);
      ctx.lineWidth = 1.4;
      ctx.stroke();

      ctx.restore();
    },
  };
}

/**
 * 7. ORBITAL PLASMA RINGS (`orbital_rings`)
 * Concentric audio-deformed closed harmonic spline loops glowing via additive
 * blending (Siri / living plasma aesthetic) orbiting smoothly outside the center disc.
 */
export function createOrbitalRingsRenderer(): VisualizerRenderer {
  const segs = 96;
  const xs = new Float32Array(segs);
  const ys = new Float32Array(segs);

  return {
    render(rc: VisualizerRenderContext) {
      const { ctx, width: w, height: h, time, frame, palette, variant, innerDiscRatio, reducedMotion, isLightMode } = rc;
      const hueShift = time * 18;
      const motionMul = reducedMotion ? 0.3 : 1;

      // Compact dock fallback: horizontal intertwined harmonic energy ribbons
      if (variant === 'compact') {
        const midY = h * 0.52;
        ctx.save();
        ctx.globalCompositeOperation = isLightMode ? 'source-over' : 'lighter';
        for (let r = 0; r < 3; r++) {
          ctx.beginPath();
          const pts = 52;
          for (let i = 0; i <= pts; i++) {
            const t = i / pts;
            const env = Math.sin(t * Math.PI);
            const band = sampleBand(frame.bands, Math.abs(t * 2 - 1) * 0.75);
            const y =
              midY +
              Math.sin(t * Math.PI * (2 + r) + time * (1.6 - r * 0.5) * motionMul) *
                (3 + band * h * 0.36) *
                env;
            if (i === 0) ctx.moveTo(t * w, y);
            else ctx.lineTo(t * w, y);
          }
          ctx.strokeStyle = samplePaletteColor(palette, r / 2, 0.55 + frame.overall * 0.35, hueShift);
          ctx.lineWidth = 1.9 - r * 0.25;
          ctx.stroke();
        }
        ctx.restore();
        return;
      }

      const cx = w * 0.5;
      const cy = h * 0.5;
      const minDim = Math.min(w, h);
      const discR = innerDiscRatio ? minDim * innerDiscRatio : minDim * 0.23;
      const baseR = discR + Math.max(14, minDim * 0.048);
      const maxDeform = Math.max(16, minDim * 0.45 - baseR);

      // Ambient plasma glow
      const glow = ctx.createRadialGradient(cx, cy, discR * 0.65, cx, cy, minDim * 0.49);
      glow.addColorStop(0, samplePaletteColor(palette, 0.25, 0.24 + frame.bass * 0.26, hueShift));
      glow.addColorStop(0.5, samplePaletteColor(palette, 0.72, 0.12 + frame.mid * 0.14, hueShift));
      glow.addColorStop(1, 'transparent');
      ctx.fillStyle = glow;
      ctx.fillRect(0, 0, w, h);

      ctx.save();
      ctx.globalCompositeOperation = isLightMode ? 'source-over' : 'lighter';

      const rings = [
        { lobesA: 3, lobesB: 5, speed: 0.9, radiusOffset: 4, energy: frame.bass, colorT: 0.05, width: 2.6, alpha: 0.85 },
        { lobesA: 4, lobesB: 2, speed: -1.15, radiusOffset: 10, energy: frame.mid, colorT: 0.48, width: 2.2, alpha: 0.78 },
        { lobesA: 5, lobesB: 3, speed: 1.45, radiusOffset: 16, energy: frame.treble, colorT: 0.92, width: 1.8, alpha: 0.72 },
        { lobesA: 2, lobesB: 6, speed: -0.7, radiusOffset: 2, energy: frame.overall, colorT: 0.22, width: 1.4, alpha: 0.9 },
      ];

      for (let rIdx = 0; rIdx < rings.length; rIdx++) {
        const ring = rings[rIdx];
        const phase = time * ring.speed * motionMul + rIdx * 1.3;
        const rBase = baseR + ring.radiusOffset + frame.beatImpulse * (6 + rIdx * 2);

        for (let i = 0; i < segs; i++) {
          const theta = (i / segs) * Math.PI * 2;
          const sym = Math.abs((i / segs) * 2 - 1);
          const localBand = sampleBand(frame.bands, sym * 0.85);
          const wave =
            Math.sin(theta * ring.lobesA + phase) * 0.58 +
            Math.cos(theta * ring.lobesB - phase * 1.3) * 0.42;
          const radialOffset =
            wave * (4 + (ring.energy * 0.6 + localBand * 0.4) * maxDeform * 0.85) +
            localBand * maxDeform * 0.25;
          const r = Math.max(discR + 5, rBase + radialOffset);
          xs[i] = cx + Math.cos(theta) * r;
          ys[i] = cy + Math.sin(theta) * r;
        }

        const traceClosed = () => {
          ctx.beginPath();
          const startX = (xs[segs - 1] + xs[0]) * 0.5;
          const startY = (ys[segs - 1] + ys[0]) * 0.5;
          ctx.moveTo(startX, startY);
          for (let i = 0; i < segs; i++) {
            const next = (i + 1) % segs;
            ctx.quadraticCurveTo(xs[i], ys[i], (xs[i] + xs[next]) * 0.5, (ys[i] + ys[next]) * 0.5);
          }
          ctx.closePath();
        };

        // Soft glowing fill inside first two plasma rings
        if (rIdx < 2) {
          traceClosed();
          ctx.fillStyle = samplePaletteColor(palette, ring.colorT, 0.055 + ring.energy * 0.075, hueShift);
          ctx.fill();
        }

        // Soft wide bloom
        traceClosed();
        ctx.strokeStyle = samplePaletteColor(palette, ring.colorT, ring.alpha * 0.24, hueShift);
        ctx.lineWidth = ring.width * 4.2;
        ctx.stroke();

        // Crisp glowing filament
        traceClosed();
        ctx.strokeStyle =
          rIdx === 3
            ? isLightMode
              ? `rgba(20, 25, 23, ${(0.45 + frame.overall * 0.42).toFixed(3)})`
              : `rgba(255, 255, 255, ${(0.5 + frame.overall * 0.42).toFixed(3)})`
            : samplePaletteColor(palette, ring.colorT, ring.alpha, hueShift);
        ctx.lineWidth = ring.width;
        ctx.stroke();

        // Orbiting bright plasma node on rings 0..2
        if (rIdx < 3) {
          const nodeIdx = Math.floor(((time * (12 + rIdx * 5) * (rIdx % 2 === 0 ? 1 : -1)) % segs + segs) % segs);
          ctx.fillStyle = isLightMode ? 'rgba(20, 25, 23, 0.78)' : 'rgba(255, 255, 255, 0.85)';
          ctx.beginPath();
          ctx.arc(xs[nodeIdx], ys[nodeIdx], 2.2 + frame.beatImpulse * 1.8, 0, Math.PI * 2);
          ctx.fill();
        }
      }

      ctx.restore();
    },
  };
}
