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
  Sparkles,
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
        color: 'text-rose-400',
        items: items.filter((i) => i.isFavorite),
      },
      {
        id: 'smart:most_played',
        name: t.playlists.mostPlayed,
        icon: Flame,
        color: 'text-amber-300',
        items: [...items]
          .filter((i) => i.playCount > 0)
          .sort((a, b) => b.playCount - a.playCount)
          .slice(0, 50),
      },
      {
        id: 'smart:recent',
        name: t.playlists.recentlyAdded,
        icon: Clock,
        color: 'text-cyan-300',
        items: [...items].sort((a, b) => b.addedAt - a.addedAt).slice(0, 50),
      },
      {
        id: 'smart:lossless',
        name: t.playlists.losslessAudio,
        icon: Disc3,
        color: 'text-teal-300',
        items: items.filter((i) => i.mediaType === 'audio' && isLosslessTrack(i)),
      },
      {
        id: 'smart:unwatched',
        name: t.playlists.unwatchedMovies,
        icon: Film,
        color: 'text-indigo-300',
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
    <div className="grid h-full grid-cols-1 gap-6 overflow-hidden px-6 pt-6 pb-28 lg:grid-cols-[290px_1fr]">
      {/* Left: Smart & User Playlist Sidebar */}
      <div className="aurora-card flex flex-col gap-4 overflow-y-auto rounded-2xl p-4">
        <form onSubmit={(e) => void handleCreate(e)} className="flex gap-1.5">
          <input
            value={newName}
            onChange={(e) => setNewName(e.target.value)}
            placeholder={t.playlists.namePlaceholder}
            className="min-w-0 flex-1 rounded-xl border border-white/12 bg-white/[0.05] px-3 py-2 text-xs text-white placeholder-slate-400 outline-none focus:border-cyan-400/50"
          />
          <button
            type="submit"
            className="aurora-btn-primary flex items-center justify-center rounded-xl px-3 py-2 text-xs"
          >
            <Plus size={15} />
          </button>
        </form>

        <div>
          <div className="mb-2 flex items-center gap-1.5 px-2 text-[11px] font-semibold tracking-wider text-slate-400 uppercase">
            <Sparkles size={12} className="text-[rgb(var(--aurora-1))]" />
            {t.playlists.smartSection}
          </div>
          <div className="space-y-1">
            {smartCollections.map((sc) => (
              <button
                key={sc.id}
                onClick={() => setSelectedId(sc.id)}
                className={`flex w-full items-center justify-between rounded-xl px-3 py-2 text-xs font-medium transition ${
                  selectedId === sc.id
                    ? 'aurora-active-nav text-white'
                    : 'text-slate-300 hover:bg-white/[0.06] hover:text-white'
                }`}
              >
                <span className="flex items-center gap-2 truncate">
                  <sc.icon size={14} className={sc.color} />
                  <span className="truncate">{sc.name}</span>
                </span>
                <span className="font-mono-num text-[11px] text-slate-400">{sc.items.length}</span>
              </button>
            ))}
          </div>
        </div>

        <div>
          <div className="mb-2 flex items-center gap-1.5 px-2 text-[11px] font-semibold tracking-wider text-slate-400 uppercase">
            <ListMusic size={12} />
            {t.playlists.userSection}
          </div>
          <div className="space-y-1">
            {playlists.map((pl) => (
              <div
                key={pl.id}
                className={`group flex items-center justify-between rounded-xl px-3 py-2 text-xs font-medium transition ${
                  selectedId === pl.id
                    ? 'aurora-active-nav text-white'
                    : 'text-slate-300 hover:bg-white/[0.06] hover:text-white'
                }`}
              >
                <button
                  onClick={() => setSelectedId(pl.id)}
                  className="min-w-0 flex-1 truncate text-left"
                >
                  {pl.name}
                </button>
                <span className="font-mono-num mr-1.5 text-[11px] text-slate-400">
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
                  className="rounded p-1 text-slate-500 opacity-0 group-hover:opacity-100 hover:text-rose-300"
                >
                  <Trash2 size={12} />
                </button>
              </div>
            ))}
            {playlists.length === 0 && (
              <p className="px-2 text-[11px] text-slate-500">{t.playlists.noUserPlaylists}</p>
            )}
          </div>
        </div>
      </div>

      {/* Right: Selected Playlist Contents */}
      <div className="aurora-card flex flex-col overflow-hidden rounded-2xl p-5">
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-white/10 pb-4">
          <div>
            <h2 className="font-display text-2xl font-bold text-white">{activeSelection.title}</h2>
            <p className="text-xs text-slate-400">
              {activeSelection.tracks.length} {t.common.items}
            </p>
          </div>
          <button
            disabled={activeSelection.tracks.length === 0}
            onClick={() =>
              void playMedia(activeSelection.tracks[0], activeSelection.tracks)
            }
            className="aurora-btn-primary flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs disabled:opacity-40"
          >
            <Play size={14} fill="currentColor" />
            {t.playlists.playList}
          </button>
        </div>

        <div className="mt-3 flex-1 overflow-y-auto">
          {activeSelection.tracks.length === 0 ? (
            <div className="flex h-full flex-col items-center justify-center text-xs text-slate-400">
              {t.playlists.empty}
            </div>
          ) : (
            <div className="space-y-1">
              {activeSelection.tracks.map((item, idx) => (
                <div
                  key={item.id}
                  className="group flex items-center gap-3 rounded-xl px-3 py-2 transition hover:bg-white/[0.06]"
                >
                  <span className="font-mono-num w-6 text-center text-xs text-slate-500">
                    {idx + 1}
                  </span>
                  <button
                    onClick={() => void playMedia(item, activeSelection.tracks)}
                    className="flex min-w-0 flex-1 items-center gap-3 text-left"
                  >
                    <ArtworkThumb item={item} className="h-10 w-10 shrink-0" iconSize={16} rounded="rounded-lg" />
                    <div className="min-w-0">
                      <div className="truncate text-sm font-medium text-white">{item.title}</div>
                      <div className="truncate text-xs text-slate-400">
                        {item.artist || item.seriesName || item.mediaType}
                      </div>
                    </div>
                  </button>
                  <span className="font-mono-num text-xs text-slate-400">
                    {formatMs(item.durationMs)}
                  </span>
                  {!activeSelection.isSmart && activeSelection.playlistId && (
                    <button
                      onClick={() =>
                        void removeFromPlaylist(activeSelection.playlistId!, item.id)
                      }
                      className="rounded-lg p-1.5 text-slate-500 opacity-0 group-hover:opacity-100 hover:bg-white/10 hover:text-rose-300"
                    >
                      <Trash2 size={14} />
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
