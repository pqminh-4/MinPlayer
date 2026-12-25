import { useUIStore } from '@/store/useUIStore';

/**
 * macOS Sequoia / Arc calm 2-tone ambient wash backdrop.
 * Zero neon blobs — renders a whisper-smooth diagonal Emerald + Deep Teal wash,
 * and subtly blends the current album artwork dominant color (~10%) along the top
 * edge when playing music (automatically disabled in Cinema or Low-Spec mode).
 */
export function AuroraBackdrop() {
  const albumTintEnabled = useUIStore((s) => s.audioReactiveAurora);
  const lowSpec = useUIStore((s) => s.lowSpec);
  const cinemaOpen = useUIStore((s) => s.cinemaOpen);
  const adaptiveColors = useUIStore((s) => s.adaptiveColors);

  const showAlbumWash = albumTintEnabled && !lowSpec && !cinemaOpen && Boolean(adaptiveColors);

  return (
    <div
      aria-hidden="true"
      className="pointer-events-none fixed inset-0 -z-10 overflow-hidden"
      style={{
        background: lowSpec ? 'var(--bg-canvas)' : 'var(--bg-canvas-wash)',
      }}
    >
      {showAlbumWash && adaptiveColors && (
        <div
          className="absolute inset-x-0 top-0 h-[42vh] transition-opacity duration-500"
          style={{
            background: `linear-gradient(180deg, rgba(${adaptiveColors[0]} / 0.11) 0%, rgba(${adaptiveColors[1]} / 0.04) 55%, transparent 100%)`,
          }}
        />
      )}
    </div>
  );
}
