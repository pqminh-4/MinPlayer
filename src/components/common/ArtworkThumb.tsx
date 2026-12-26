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

export function ArtworkThumb({
  item,
  className = 'h-12 w-12',
  iconSize = 18,
  rounded = 'rounded-lg',
}: ArtworkThumbProps) {
  const serverInfo = useLibraryStore((s) => s.serverInfo);
  const artUrl = buildArtworkUrl(item, serverInfo);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    setFailed(false);
  }, [artUrl]);

  if (artUrl && !failed) {
    return (
      <div
        className={`relative overflow-hidden bg-[var(--bg-subtle)] ${rounded} ${className}`}
      >
        <img
          src={artUrl}
          alt={item?.title || 'Artwork'}
          loading="lazy"
          onError={() => setFailed(true)}
          className="h-full w-full object-cover"
        />
        <div
          className="pointer-events-none absolute inset-0 rounded-[inherit]"
          style={{ boxShadow: 'inset 0 0 0 1px var(--border-subtle)' }}
        />
      </div>
    );
  }

  const Icon =
    item?.mediaType === 'video' ? Film : item?.mediaType === 'stream' ? Radio : Music2;

  return (
    <div
      className={`relative flex items-center justify-center overflow-hidden border border-[var(--border-subtle)] bg-[var(--bg-subtle)] text-[var(--text-muted)] ${rounded} ${className}`}
    >
      <Icon size={iconSize} strokeWidth={1.6} />
    </div>
  );
}
