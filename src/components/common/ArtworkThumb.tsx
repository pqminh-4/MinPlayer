import { useEffect, useState } from 'react';
import { Film, Music2, Radio } from 'lucide-react';
import type { MediaItem } from '@/types/media';
import { buildArtworkUrl } from '@/lib/format';
import { useLibraryStore } from '@/store/useLibraryStore';

interface ArtworkThumbProps {
  item?: MediaItem | null;
  className?: string;
  iconSize?: number;
  rounded?: string;
}

function toGradientStop(hex: string | null | undefined, cssVarFallback: string, alpha: number): string {
  if (hex && /^#[0-9a-fA-F]{6}$/.test(hex.trim())) {
    const clean = hex.trim().slice(1);
    const r = parseInt(clean.slice(0, 2), 16);
    const g = parseInt(clean.slice(2, 4), 16);
    const b = parseInt(clean.slice(4, 6), 16);
    return `rgba(${r}, ${g}, ${b}, ${alpha})`;
  }
  return `rgb(var(${cssVarFallback}) / ${alpha})`;
}

export function ArtworkThumb({
  item,
  className = 'h-12 w-12',
  iconSize = 20,
  rounded = 'rounded-xl',
}: ArtworkThumbProps) {
  const serverInfo = useLibraryStore((s) => s.serverInfo);
  const artUrl = buildArtworkUrl(item, serverInfo);
  const [failed, setFailed] = useState(false);

  // Reset error flag whenever the artwork URL changes (e.g. switching tracks or enriching TMDB poster)
  useEffect(() => {
    setFailed(false);
  }, [artUrl]);

  if (artUrl && !failed) {
    return (
      <div className={`relative overflow-hidden bg-slate-900/70 ${rounded} ${className}`}>
        <img
          src={artUrl}
          alt={item?.title || 'Artwork'}
          loading="lazy"
          onError={() => setFailed(true)}
          className="h-full w-full object-cover"
        />
        <div className="pointer-events-none absolute inset-0 ring-1 ring-inset ring-white/15" />
      </div>
    );
  }

  const Icon =
    item?.mediaType === 'video' ? Film : item?.mediaType === 'stream' ? Radio : Music2;

  const stop1 = toGradientStop(item?.dominantColor, '--aurora-1', 0.34);
  const stop2 = toGradientStop(item?.accentColor, '--aurora-3', 0.4);

  return (
    <div
      className={`relative flex items-center justify-center overflow-hidden ${rounded} ${className}`}
      style={{
        background: `linear-gradient(135deg, ${stop1} 0%, rgba(15,23,42,0.85) 55%, ${stop2} 100%)`,
      }}
    >
      <div className="pointer-events-none absolute inset-0 ring-1 ring-inset ring-white/15" />
      <Icon size={iconSize} className="text-white/75 drop-shadow" />
    </div>
  );
}
