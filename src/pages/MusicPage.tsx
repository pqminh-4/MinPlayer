import { useEffect, useMemo, useRef, useState } from 'react';
import { useVirtualizer } from '@tanstack/react-virtual';
import {
  Disc3,
  FolderPlus,
  Heart,
  ListPlus,
  Music2,
  Play,
  Plus,
  Search,
  Shuffle,
  User2,
} from 'lucide-react';
import { useLibraryStore } from '@/store/useLibraryStore';
import { usePlayerStore } from '@/store/usePlayerStore';
import { useUIStore } from '@/store/useUIStore';
import { ArtworkThumb } from '@/components/common/ArtworkThumb';
import { formatMs, isLosslessTrack } from '@/lib/format';
import { tauriApi } from '@/lib/tauri';
import { getTranslations } from '@/i18n/translations';
import type { MediaItem } from '@/types/media';

type MusicTab = 'tracks' | 'albums' | 'artists' | 'genres';

export function MusicPage() {
  const { items, playlists, addFolder, toggleFavorite, addToPlaylist } = useLibraryStore();
  const { currentItem, isPlaying, playMedia, addToQueue } = usePlayerStore();
  const { language, showToast } = useUIStore();
  const t = getTranslations(language);

  const [tab, setTab] = useState<MusicTab>('tracks');
  const [query, setQuery] = useState('');
  const [selectedGroup, setSelectedGroup] = useState<string | null>(null);
  const [playlistMenuFor, setPlaylistMenuFor] = useState<string | null>(null);

  const listParentRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!playlistMenuFor) return;
    const onOutside = () => setPlaylistMenuFor(null);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setPlaylistMenuFor(null);
    };
    window.addEventListener('click', onOutside);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('click', onOutside);
      window.removeEventListener('keydown', onKey);
    };
  }, [playlistMenuFor]);

  const audioItems = useMemo(() => items.filter((i) => i.mediaType === 'audio'), [items]);

  const filteredTracks = useMemo(() => {
    const q = query.trim().toLowerCase();
    return audioItems.filter((item) => {
      if (selectedGroup) {
        if (tab === 'albums' && (item.album || t.music.unknownAlbum) !== selectedGroup) return false;
        if (tab === 'artists' && (item.artist || t.music.unknownArtist) !== selectedGroup) return false;
        if (tab === 'genres' && (item.genre || t.common.other) !== selectedGroup) return false;
      }
      if (!q) return true;
      return (
        item.title.toLowerCase().includes(q) ||
        (item.artist || '').toLowerCase().includes(q) ||
        (item.album || '').toLowerCase().includes(q) ||
        (item.genre || '').toLowerCase().includes(q)
      );
    });
  }, [audioItems, query, selectedGroup, tab, t.music.unknownAlbum, t.music.unknownArtist, t.common.other]);

  const groupedCollections = useMemo(() => {
    const map = new Map<string, { name: string; subtitle: string; tracks: MediaItem[]; sample: MediaItem }>();
    for (const item of audioItems) {
      const key =
        tab === 'albums'
          ? item.album || t.music.unknownAlbum
          : tab === 'artists'
            ? item.artist || t.music.unknownArtist
            : item.genre || t.common.other;
      const entry = map.get(key);
      if (entry) {
        entry.tracks.push(item);
      } else {
        map.set(key, {
          name: key,
          subtitle:
            tab === 'albums'
              ? item.artist || t.music.unknownArtist
              : `${item.year || ''}`,
          tracks: [item],
          sample: item,
        });
      }
    }
    const q = query.trim().toLowerCase();
    return Array.from(map.values())
      .filter((g) => !q || g.name.toLowerCase().includes(q) || g.subtitle.toLowerCase().includes(q))
      .sort((a, b) => b.tracks.length - a.tracks.length);
  }, [audioItems, tab, query, t.music.unknownAlbum, t.music.unknownArtist, t.common.other]);

  const rowVirtualizer = useVirtualizer({
    count: filteredTracks.length,
    getScrollElement: () => listParentRef.current,
    estimateSize: () => 56,
    overscan: 8,
  });

  const handleAddMusicFolder = async () => {
    const folder = await tauriApi.pickFolder();
    if (!folder) return;
    try {
      await addFolder(folder, 'music');
      showToast(`${t.music.scanningMusicFolder}: ${folder}`, 'success');
    } catch (e) {
      showToast(String(e), 'error');
    }
  };

  const handlePlayAll = (shuffleFirst = false) => {
    if (filteredTracks.length === 0) return;
    const list = [...filteredTracks];
    if (shuffleFirst) {
      for (let i = list.length - 1; i > 0; i--) {
        const j = Math.floor(Math.random() * (i + 1));
        [list[i], list[j]] = [list[j], list[i]];
      }
    }
    void playMedia(list[0], list);
  };

  const showTrackTable = tab === 'tracks' || selectedGroup !== null;

  return (
    <div className="flex h-full flex-col gap-5 overflow-hidden px-7 pt-6 pb-28">
      {/* Header & Controls */}
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="font-display text-2xl font-semibold tracking-tight text-[var(--text-primary)]">
            {selectedGroup ? (
              <span className="flex items-center gap-2">
                <button
                  onClick={() => setSelectedGroup(null)}
                  className="text-[var(--text-muted)] transition hover:text-[var(--text-primary)]"
                >
                  {t.nav.music} /
                </button>
                <span>{selectedGroup}</span>
              </span>
            ) : (
              t.nav.music
            )}
          </h1>
          <p className="mt-0.5 text-xs text-[var(--text-muted)]">
            <span className="font-mono-num">{filteredTracks.length}</span> {t.music.songsCount}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <div className="studio-input flex h-8 items-center gap-2 rounded-lg px-2.5">
            <Search size={13} className="text-[var(--text-muted)]" />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t.music.filterPlaceholder}
              className="w-44 bg-transparent text-xs text-[var(--text-primary)] placeholder-[var(--text-muted)] outline-none sm:w-52"
            />
          </div>

          <button
            onClick={() => handlePlayAll(false)}
            disabled={filteredTracks.length === 0}
            className="studio-btn-primary flex h-8 items-center gap-1.5 rounded-lg px-3.5 text-xs disabled:opacity-40"
          >
            <Play size={13} fill="currentColor" />
            {t.music.playAll}
          </button>

          <button
            onClick={() => handlePlayAll(true)}
            disabled={filteredTracks.length === 0}
            className="studio-btn-secondary flex h-8 items-center gap-1.5 rounded-lg px-3 text-xs disabled:opacity-40"
          >
            <Shuffle size={13} />
            {t.music.shufflePlay}
          </button>

          <button
            onClick={handleAddMusicFolder}
            title={t.music.addMusicFolder}
            className="studio-btn-secondary flex h-8 w-8 items-center justify-center rounded-lg"
          >
            <FolderPlus size={14} />
          </button>
        </div>
      </div>

      {/* Segmented Category Tabs */}
      <div className="inline-flex w-fit items-center gap-0.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-0.5">
        {(
          [
            ['tracks', t.music.allTracks],
            ['albums', t.music.albums],
            ['artists', t.music.artists],
            ['genres', t.music.genres],
          ] as [MusicTab, string][]
        ).map(([id, label]) => (
          <button
            key={id}
            onClick={() => {
              setTab(id);
              setSelectedGroup(null);
            }}
            className={`rounded-md px-3 py-1 text-xs font-medium transition ${
              tab === id
                ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-[var(--shadow-sm)]'
                : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
            }`}
          >
            {label}
          </button>
        ))}
      </div>

      {/* Content */}
      {audioItems.length === 0 ? (
        <div className="studio-card flex flex-1 flex-col items-center justify-center rounded-2xl p-10 text-center">
          <div className="mb-3.5 flex h-12 w-12 items-center justify-center rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-subtle)] text-[var(--text-secondary)]">
            <Music2 size={24} strokeWidth={1.6} />
          </div>
          <h3 className="text-base font-semibold text-[var(--text-primary)]">{t.music.noMusic}</h3>
          <p className="mt-1 max-w-md text-xs text-[var(--text-secondary)]">{t.music.noMusicDesc}</p>
          <button
            onClick={handleAddMusicFolder}
            className="studio-btn-primary mt-5 flex h-9 items-center gap-1.5 rounded-lg px-4 text-xs"
          >
            <FolderPlus size={14} />
            {t.music.addMusicFolder}
          </button>
        </div>
      ) : showTrackTable ? (
        <div className="studio-card flex flex-1 flex-col overflow-hidden rounded-xl">
          {/* Table Header */}
          <div className="grid grid-cols-[40px_1fr_24%_110px_68px_92px] items-center gap-3 border-b border-[var(--border-subtle)] px-3.5 py-2 text-[11px] font-medium text-[var(--text-muted)]">
            <span className="text-center">#</span>
            <span>{t.music.colTrack}</span>
            <span className="hidden md:block">{t.music.colAlbum}</span>
            <span className="hidden sm:block">{t.music.colQuality}</span>
            <span className="text-right">{t.music.colDuration}</span>
            <span className="text-right">{t.music.colActions}</span>
          </div>

          {/* Virtualized Rows */}
          <div ref={listParentRef} className="flex-1 overflow-y-auto px-1.5 py-1">
            <div
              style={{
                height: `${rowVirtualizer.getTotalSize()}px`,
                width: '100%',
                position: 'relative',
              }}
            >
              {rowVirtualizer.getVirtualItems().map((vRow) => {
                const track = filteredTracks[vRow.index];
                const isActive = currentItem?.id === track.id;
                const lossless = isLosslessTrack(track);
                const flipMenuUp = vRow.index >= Math.max(0, filteredTracks.length - 3);
                return (
                  <div
                    key={track.id}
                    style={{
                      position: 'absolute',
                      top: 0,
                      left: 0,
                      width: '100%',
                      height: `${vRow.size}px`,
                      transform: `translateY(${vRow.start}px)`,
                      zIndex: playlistMenuFor === track.id ? 25 : undefined,
                    }}
                    className="py-0.5"
                  >
                    <div
                      className={`group grid h-full grid-cols-[40px_1fr_24%_110px_68px_92px] items-center gap-3 rounded-lg px-2 transition ${
                        isActive
                          ? 'bg-[var(--accent-soft)]'
                          : 'hover:bg-[var(--bg-subtle)]'
                      }`}
                    >
                      <button
                        onClick={() => void playMedia(track, filteredTracks)}
                        className="font-mono-num flex items-center justify-center text-xs text-[var(--text-muted)] group-hover:text-[var(--text-primary)]"
                      >
                        {isActive && isPlaying ? (
                          <span className="h-2 w-2 rounded-full bg-[var(--accent)]" />
                        ) : (
                          <>
                            <span className="group-hover:hidden">{vRow.index + 1}</span>
                            <Play size={13} fill="currentColor" className="hidden group-hover:block" />
                          </>
                        )}
                      </button>

                      <div
                        onClick={() => void playMedia(track, filteredTracks)}
                        className="flex min-w-0 cursor-pointer items-center gap-3"
                      >
                        <ArtworkThumb item={track} className="h-9 w-9 shrink-0" iconSize={15} rounded="rounded-md" />
                        <div className="min-w-0">
                          <div
                            className={`truncate text-[13px] font-medium ${
                              isActive ? 'text-[var(--accent)]' : 'text-[var(--text-primary)]'
                            }`}
                          >
                            {track.title}
                          </div>
                          <div className="truncate text-xs text-[var(--text-secondary)]">
                            {track.artist || t.music.unknownArtist}
                          </div>
                        </div>
                      </div>

                      <div className="hidden truncate text-xs text-[var(--text-secondary)] md:block">
                        {track.album || t.music.unknownAlbum}
                      </div>

                      <div className="hidden items-center gap-1.5 sm:flex">
                        <span
                          className={`font-mono-num rounded px-1.5 py-0.5 text-[10px] uppercase ${
                            lossless
                              ? 'border border-[var(--accent-border)] bg-[var(--accent-soft)] font-semibold text-[var(--accent)]'
                              : 'bg-[var(--bg-subtle)] text-[var(--text-secondary)]'
                          }`}
                        >
                          {track.audioCodec || track.container || 'audio'}
                        </span>
                        {track.bitrate && (
                          <span className="font-mono-num text-[10px] text-[var(--text-muted)]">
                            {track.bitrate}k
                          </span>
                        )}
                      </div>

                      <div className="font-mono-num text-right text-xs text-[var(--text-muted)]">
                        {formatMs(track.durationMs)}
                      </div>

                      <div className="relative flex items-center justify-end gap-0.5">
                        <button
                          onClick={() => void toggleFavorite(track.id)}
                          className={`rounded-md p-1.5 transition hover:bg-[var(--bg-subtle-hover)] ${
                            track.isFavorite
                              ? 'text-rose-500'
                              : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                          }`}
                        >
                          <Heart size={13} fill={track.isFavorite ? 'currentColor' : 'none'} />
                        </button>
                        <button
                          onClick={() => {
                            addToQueue([track]);
                            showToast(`${t.music.addedToQueue}: "${track.title}"`, 'info');
                          }}
                          title={t.music.addToQueue}
                          className="studio-btn-ghost rounded-md p-1.5"
                        >
                          <ListPlus size={13} />
                        </button>
                        {playlists.length > 0 && (
                          <button
                            onClick={(e) => {
                              e.stopPropagation();
                              setPlaylistMenuFor(playlistMenuFor === track.id ? null : track.id);
                            }}
                            title={t.music.addToPlaylist}
                            className="studio-btn-ghost rounded-md p-1.5"
                          >
                            <Plus size={13} />
                          </button>
                        )}

                        {playlistMenuFor === track.id && (
                          <div
                            onClick={(e) => e.stopPropagation()}
                            className={`studio-popover absolute right-0 z-30 w-44 rounded-lg p-1 text-left ${
                              flipMenuUp ? 'bottom-8' : 'top-8'
                            }`}
                          >
                            <div className="px-2 py-1 text-[10px] font-medium text-[var(--text-muted)]">
                              {t.music.addToPlaylist}
                            </div>
                            {playlists.map((pl) => (
                              <button
                                key={pl.id}
                                onClick={() => {
                                  void addToPlaylist(pl.id, track.id);
                                  setPlaylistMenuFor(null);
                                  showToast(`${t.music.addedToPlaylist} "${pl.name}"`, 'success');
                                }}
                                className="block w-full truncate rounded-md px-2 py-1.5 text-xs text-[var(--text-primary)] hover:bg-[var(--bg-subtle-hover)]"
                              >
                                {pl.name}
                              </button>
                            ))}
                          </div>
                        )}
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      ) : (
        <div className="grid flex-1 grid-cols-2 gap-4 overflow-y-auto pr-1 sm:grid-cols-3 md:grid-cols-4 xl:grid-cols-5">
          {groupedCollections.map((col) => (
            <div
              key={col.name}
              onClick={() => setSelectedGroup(col.name)}
              className="studio-card studio-card-interactive group flex cursor-pointer flex-col rounded-xl p-2.5"
            >
              <div className="relative aspect-square w-full overflow-hidden rounded-lg">
                <ArtworkThumb
                  item={col.sample}
                  className="h-full w-full"
                  iconSize={32}
                  rounded="rounded-lg"
                />
                <button
                  onClick={(e) => {
                    e.stopPropagation();
                    void playMedia(col.tracks[0], col.tracks);
                  }}
                  className="studio-btn-primary absolute right-2 bottom-2 flex h-9 w-9 translate-y-1 items-center justify-center rounded-full opacity-0 transition group-hover:translate-y-0 group-hover:opacity-100"
                >
                  <Play size={14} fill="currentColor" className="ml-0.5" />
                </button>
              </div>
              <div className="mt-2.5 flex items-center gap-1.5">
                {tab === 'artists' ? (
                  <User2 size={12} className="shrink-0 text-[var(--text-muted)]" />
                ) : (
                  <Disc3 size={12} className="shrink-0 text-[var(--text-muted)]" />
                )}
                <h3 className="truncate text-[13px] font-medium text-[var(--text-primary)]">
                  {col.name}
                </h3>
              </div>
              <p className="mt-0.5 truncate text-xs text-[var(--text-secondary)]">
                <span className="font-mono-num">{col.tracks.length}</span> {t.music.songsCount}
                {col.subtitle ? ` · ${col.subtitle}` : ''}
              </p>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
