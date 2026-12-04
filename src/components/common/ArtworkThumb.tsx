import { useState } from 'react';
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

export function ArtworkThumb({
  item,
  className = 'h-12 w-12',
  iconSize = 20,
  rounded = 'rounded-xl',
}: ArtworkThumbProps) {
  const serverInfo = useLibraryStore((s) => s.serverInfo);
  const [failed, setFailed] = useState(false);
  const artUrl = buildArtworkUrl(item, serverInfo);

  const c1 = item?.dominantColor || 'rgb(var(--aurora-1))';
  const c2 = item?.accentColor || 'rgb(var(--aurora-3))';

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

  return (
    <div
      className={`relative flex items-center justify-center overflow-hidden ${rounded} ${className}`}
      style={{
        background: `linear-gradient(135deg, ${c1}55 0%, rgba(15,23,42,0.85) 55%, ${c2}66 100%)`,
      }}
    >
      <div className="pointer-events-none absolute inset-0 ring-1 ring-inset ring-white/15" />
      <Icon size={iconSize} className="text-white/75 drop-shadow" />
    </div>
  );
}
