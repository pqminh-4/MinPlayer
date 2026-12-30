import { useUIStore } from '@/store/useUIStore';

/**
 * macOS Sequoia / Arc calm 2-tone ambient wash backdrop.
 * Renders the Mica-aware canvas layer inside `.studio-window-frame` (`isolation: isolate`),
 * and softly blends the current album artwork dominant color along the top edge when enabled.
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
      className="studio-backdrop-canvas pointer-events-none absolute inset-0 -z-10 overflow-hidden rounded-xl"
    >
      {showAlbumWash && adaptiveColors && (
        <div
          className="absolute inset-x-0 top-0 h-[48vh] transition-opacity duration-500"
          style={{
            background: `linear-gradient(142deg, rgb(${adaptiveColors[0]} / 0.16) 0%, rgb(${adaptiveColors[1]} / 0.085) 52%, transparent 100%)`,
          }}
        />
      )}
    </div>
  );
}
