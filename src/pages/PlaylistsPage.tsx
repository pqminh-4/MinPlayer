import { useMemo, useState } from 'react';
import {
  Clock,
  Disc3,
  Film,
  Flame,
  Heart,
  ListMusic,
  Play,
  Plus,
  Trash2,
} from 'lucide-react';
import { useLibraryStore } from '@/store/useLibraryStore';
import { usePlayerStore } from '@/store/usePlayerStore';
import { useUIStore } from '@/store/useUIStore';
import { ArtworkThumb } from '@/components/common/ArtworkThumb';
import { formatMs, isLosslessTrack } from '@/lib/format';
import { getTranslations } from '@/i18n/translations';
import type { MediaItem } from '@/types/media';

export function PlaylistsPage() {
  const { items, playlists, createPlaylist, deletePlaylist, removeFromPlaylist } = useLibraryStore();
  const { playMedia } = usePlayerStore();
  const { language, showToast, selectedPlaylistId, setSelectedPlaylistId } = useUIStore();
  const t = getTranslations(language);

  const [newName, setNewName] = useState('');
  const selectedId = selectedPlaylistId;
  const setSelectedId = setSelectedPlaylistId;

  const itemMap = useMemo(() => new Map(items.map((i) => [i.id, i])), [items]);

  const smartCollections = useMemo(
    () => [
      {
        id: 'smart:favorites',
        name: t.playlists.favorites,
        icon: Heart,
        items: items.filter((i) => i.isFavorite),
      },
      {
        id: 'smart:most_played',
        name: t.playlists.mostPlayed,
        icon: Flame,
        items: [...items]
          .filter((i) => i.playCount > 0)
          .sort((a, b) => b.playCount - a.playCount)
          .slice(0, 50),
      },
      {
        id: 'smart:recent',
        name: t.playlists.recentlyAdded,
        icon: Clock,
        items: [...items].sort((a, b) => b.addedAt - a.addedAt).slice(0, 50),
      },
      {
        id: 'smart:lossless',
        name: t.playlists.losslessAudio,
        icon: Disc3,
        items: items.filter((i) => i.mediaType === 'audio' && isLosslessTrack(i)),
      },
      {
        id: 'smart:unwatched',
        name: t.playlists.unwatchedMovies,
        icon: Film,
        items: items.filter((i) => i.mediaType === 'video' && !i.completed),
      },
    ],
    [items, t.playlists],
  );

  const activeSelection = useMemo((): {
    title: string;
    isSmart: boolean;
    playlistId?: string;
    tracks: MediaItem[];
  } => {
    const smart = smartCollections.find((s) => s.id === selectedId);
    if (smart) {
      return { title: smart.name, isSmart: true, tracks: smart.items };
    }
    const userPl = playlists.find((p) => p.id === selectedId);
    if (userPl) {
      const tracks = userPl.itemIds
        .map((id) => itemMap.get(id))
        .filter((x): x is MediaItem => Boolean(x));
      return { title: userPl.name, isSmart: false, playlistId: userPl.id, tracks };
    }
    return { title: smartCollections[0].name, isSmart: true, tracks: smartCollections[0].items };
  }, [selectedId, smartCollections, playlists, itemMap]);

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newName.trim()) return;
    try {
      const pl = await createPlaylist(newName.trim());
      setNewName('');
      setSelectedId(pl.id);
      showToast(`${t.playlists.createdToast} "${pl.name}"`, 'success');
    } catch (err) {
      showToast(String(err), 'error');
    }
  };

  return (
    <div className="grid h-full grid-cols-1 gap-5 overflow-hidden px-7 pt-6 pb-28 lg:grid-cols-[270px_1fr]">
      {/* Left: Smart & Custom Playlist List */}
      <div className="studio-card flex flex-col gap-4 overflow-y-auto rounded-xl p-3.5">
        <form onSubmit={(e) => void handleCreate(e)} className="flex gap-1.5">
          <input
            value={newName}
            onChange={(e) => setNewName(e.target.value)}
            placeholder={t.playlists.namePlaceholder}
            className="studio-input h-8 min-w-0 flex-1 rounded-lg px-2.5 text-xs"
          />
          <button
            type="submit"
            className="studio-btn-primary flex h-8 w-8 shrink-0 items-center justify-center rounded-lg"
          >
            <Plus size={14} />
          </button>
        </form>

        <div>
          <div className="mb-1.5 px-2 text-[11px] font-medium text-[var(--text-muted)]">
            {t.playlists.smartSection}
          </div>
          <div className="space-y-0.5">
            {smartCollections.map((sc) => {
              const active = selectedId === sc.id;
              return (
                <button
                  key={sc.id}
                  onClick={() => setSelectedId(sc.id)}
                  className={`flex h-8 w-full items-center justify-between rounded-lg px-2.5 text-xs transition ${
                    active
                      ? 'studio-active-nav'
                      : 'text-[var(--text-secondary)] hover:bg-[var(--bg-subtle)] hover:text-[var(--text-primary)]'
                  }`}
                >
                  <span className="flex items-center gap-2 truncate">
                    <sc.icon size={14} className={active ? 'text-[var(--accent)]' : 'opacity-75'} />
                    <span className="truncate">{sc.name}</span>
                  </span>
                  <span className="font-mono-num text-[11px] text-[var(--text-muted)]">
                    {sc.items.length}
                  </span>
                </button>
              );
            })}
          </div>
        </div>

        <div className="border-t border-[var(--border-subtle)] pt-3">
          <div className="mb-1.5 flex items-center gap-1.5 px-2 text-[11px] font-medium text-[var(--text-muted)]">
            <ListMusic size={12} />
            {t.playlists.userSection}
          </div>
          <div className="space-y-0.5">
            {playlists.map((pl) => (
              <div
                key={pl.id}
                className={`group flex h-8 items-center justify-between rounded-lg px-2.5 text-xs transition ${
                  selectedId === pl.id
                    ? 'studio-active-nav'
                    : 'text-[var(--text-secondary)] hover:bg-[var(--bg-subtle)] hover:text-[var(--text-primary)]'
                }`}
              >
                <button
                  onClick={() => setSelectedId(pl.id)}
                  className="min-w-0 flex-1 truncate text-left"
                >
                  {pl.name}
                </button>
                <span className="font-mono-num mr-1 text-[11px] text-[var(--text-muted)]">
                  {pl.itemIds.length}
                </span>
                <button
                  onClick={() => {
                    if (!window.confirm(t.common.confirmDeletePlaylist)) return;
                    void deletePlaylist(pl.id)
                      .then(() => {
                        if (selectedId === pl.id) setSelectedId('smart:favorites');
                        showToast(t.common.playlistDeleted, 'info');
                      })
                      .catch((e) => showToast(String(e), 'error'));
                  }}
                  className="rounded p-1 text-[var(--text-muted)] opacity-0 group-hover:opacity-100 hover:text-[var(--danger)]"
                >
                  <Trash2 size={12} />
                </button>
              </div>
            ))}
            {playlists.length === 0 && (
              <p className="px-2 text-[11px] text-[var(--text-muted)]">{t.playlists.noUserPlaylists}</p>
            )}
          </div>
        </div>
      </div>

      {/* Right: Selected Playlist Contents */}
      <div className="studio-card flex flex-col overflow-hidden rounded-xl p-5">
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--border-subtle)] pb-4">
          <div>
            <h2 className="font-display text-xl font-semibold text-[var(--text-primary)]">
              {activeSelection.title}
            </h2>
            <p className="text-xs text-[var(--text-muted)]">
              <span className="font-mono-num">{activeSelection.tracks.length}</span> {t.common.items}
            </p>
          </div>
          <button
            disabled={activeSelection.tracks.length === 0}
            onClick={() => void playMedia(activeSelection.tracks[0], activeSelection.tracks)}
            className="studio-btn-primary flex h-8 items-center gap-1.5 rounded-lg px-3.5 text-xs disabled:opacity-40"
          >
            <Play size={13} fill="currentColor" />
            {t.playlists.playList}
          </button>
        </div>

        <div className="mt-3 flex-1 overflow-y-auto">
          {activeSelection.tracks.length === 0 ? (
            <div className="flex h-full flex-col items-center justify-center text-xs text-[var(--text-muted)]">
              {t.playlists.empty}
            </div>
          ) : (
            <div className="space-y-0.5">
              {activeSelection.tracks.map((item, idx) => (
                <div
                  key={item.id}
                  className="group flex items-center gap-3 rounded-lg px-2.5 py-2 transition hover:bg-[var(--bg-subtle)]"
                >
                  <span className="font-mono-num w-6 text-center text-xs text-[var(--text-muted)]">
                    {idx + 1}
                  </span>
                  <button
                    onClick={() => void playMedia(item, activeSelection.tracks)}
                    className="flex min-w-0 flex-1 items-center gap-3 text-left"
                  >
                    <ArtworkThumb item={item} className="h-9 w-9 shrink-0" iconSize={15} rounded="rounded-md" />
                    <div className="min-w-0">
                      <div className="truncate text-[13px] font-medium text-[var(--text-primary)]">
                        {item.title}
                      </div>
                      <div className="truncate text-xs text-[var(--text-secondary)]">
                        {item.artist || item.seriesName || item.mediaType}
                      </div>
                    </div>
                  </button>
                  <span className="font-mono-num text-xs text-[var(--text-muted)]">
                    {formatMs(item.durationMs)}
                  </span>
                  {!activeSelection.isSmart && activeSelection.playlistId && (
                    <button
                      onClick={() => void removeFromPlaylist(activeSelection.playlistId!, item.id)}
                      className="rounded-md p-1.5 text-[var(--text-muted)] opacity-0 group-hover:opacity-100 hover:bg-[var(--bg-subtle-hover)] hover:text-[var(--danger)]"
                    >
                      <Trash2 size={13} />
                    </button>
                  )}
                </div>
              ))}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
