import { useEffect, useRef } from 'react';
import { audioEngine } from '@/lib/audioEngine';
import { useUIStore } from '@/store/useUIStore';
import { usePlayerStore } from '@/store/usePlayerStore';

export function AuroraBackdrop() {
  const glowRef = useRef<HTMLDivElement>(null);
  const ambilightColors = useUIStore((s) => s.ambilightColors);
  const audioReactive = useUIStore((s) => s.audioReactiveAurora);
  const intensity = useUIStore((s) => s.auroraIntensity);
  const cinemaOpen = useUIStore((s) => s.cinemaOpen);
  const isPlaying = usePlayerStore((s) => s.isPlaying);

  // Zero-rerender 60fps Audio-Reactive Aurora Breathing (suspended when Cinema Stage covers the backdrop)
  useEffect(() => {
    if (!audioReactive || !isPlaying || cinemaOpen) {
      if (glowRef.current) {
        glowRef.current.style.transform = 'scale(1)';
        glowRef.current.style.opacity = String(0.85 * intensity);
      }
      return;
    }

    let rafId = 0;
    let smoothed = 0;
    const loop = () => {
      const energy = audioEngine.getBassEnergy();
      smoothed = smoothed * 0.86 + energy * 0.14;
      if (glowRef.current) {
        const scale = 1 + smoothed * 0.14;
        const opacity = Math.min(1.25, (0.78 + smoothed * 0.48) * intensity);
        glowRef.current.style.transform = `scale(${scale.toFixed(4)})`;
        glowRef.current.style.opacity = opacity.toFixed(3);
      }
      rafId = requestAnimationFrame(loop);
    };
    rafId = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(rafId);
  }, [audioReactive, isPlaying, intensity, cinemaOpen]);

  const c1 = ambilightColors ? ambilightColors[0] : 'var(--aurora-1)';
  const c2 = ambilightColors ? ambilightColors[1] : 'var(--aurora-2)';
  const c3 = ambilightColors ? ambilightColors[2] : 'var(--aurora-3)';

  return (
    <div className="pointer-events-none fixed inset-0 -z-10 overflow-hidden bg-[#05070e]">
      <div
        ref={glowRef}
        className="absolute inset-0 transition-opacity duration-700 will-change-transform"
        style={{ opacity: 0.85 * intensity }}
      >
        {/* Ribbon A: Top-Left Borealis Curtain */}
        <div
          className="animate-aurora-a absolute -top-[22%] -left-[12%] h-[68vh] w-[72vw] rounded-full blur-[120px] transition-colors duration-1000"
          style={{
            background: `radial-gradient(ellipse at center, rgb(${c1} / 0.42) 0%, rgb(${c2} / 0.18) 46%, transparent 72%)`,
          }}
        />
        {/* Ribbon B: Right Orbital Stream */}
        <div
          className="animate-aurora-b absolute top-[12%] -right-[16%] h-[74vh] w-[66vw] rounded-full blur-[130px] transition-colors duration-1000"
          style={{
            background: `radial-gradient(ellipse at center, rgb(${c2} / 0.36) 0%, rgb(${c3} / 0.22) 48%, transparent 74%)`,
          }}
        />
        {/* Ribbon C: Bottom Ambient Horizon */}
        <div
          className="animate-aurora-c absolute -bottom-[26%] left-[18%] h-[62vh] w-[70vw] rounded-full blur-[125px] transition-colors duration-1000"
          style={{
            background: `radial-gradient(ellipse at center, rgb(${c3} / 0.34) 0%, rgb(${c1} / 0.16) 50%, transparent 75%)`,
          }}
        />
      </div>

      {/* Subtle glass specular horizon line */}
      <div
        className="absolute inset-x-0 top-0 h-px opacity-50"
        style={{
          background:
            'linear-gradient(90deg, transparent 5%, rgba(255,255,255,0.28) 50%, transparent 95%)',
        }}
      />

      {/* Micro film grain to keep dark gradients silky smooth */}
      <div className="aurora-grain absolute inset-0" />
    </div>
  );
}
