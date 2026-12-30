import { useEffect, useMemo, useRef, useState } from 'react';
import { useVirtualizer } from '@tanstack/react-virtual';
import { AnimatePresence, motion } from 'framer-motion';
import {
  Clock,
  Disc3,
  Film,
  Flame,
  Heart,
  ListMusic,
  Play,
  Plus,
  SlidersHorizontal,
  Sparkles,
  Trash2,
  X,
} from 'lucide-react';
import { useLibraryStore } from '@/store/useLibraryStore';
import { usePlayerStore } from '@/store/usePlayerStore';
import { useUIStore } from '@/store/useUIStore';
import { ArtworkThumb } from '@/components/common/ArtworkThumb';
import { ConfirmDialog } from '@/components/common/ConfirmDialog';
import { formatMs, isLosslessTrack } from '@/lib/format';
import {
  DEFAULT_SMART_RULE,
  evaluateSmartPlaylist,
  formatSmartRuleSummary,
  formatSmartSortLabel,
  normalizeSmartRule,
  SMART_PLAYLIST_PRESETS,
} from '@/lib/smartPlaylist';
import { getTranslations } from '@/i18n/translations';
import type { MediaItem, MediaType, Playlist, SmartPlaylistRule, SmartSortBy } from '@/types/media';

const SORT_OPTIONS: SmartSortBy[] = [
  'mostPlayed',
  'recentlyAdded',
  'recentlyPlayed',
  'titleAsc',
  'longest',
];

export function PlaylistsPage() {
  const {
    items,
    playlists,
    createPlaylist,
    createSmartPlaylist,
    updateSmartPlaylist,
    deletePlaylist,
    removeFromPlaylist,
  } = useLibraryStore();
  const { playMedia } = usePlayerStore();
  const { language, showToast, selectedPlaylistId, setSelectedPlaylistId } = useUIStore();
  const t = getTranslations(language);

  const [newName, setNewName] = useState('');
  const [builderOpen, setBuilderOpen] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [smartName, setSmartName] = useState('');
  const [draftRule, setDraftRule] = useState<SmartPlaylistRule>({ ...DEFAULT_SMART_RULE });
  const [pendingDeletePlaylist, setPendingDeletePlaylist] = useState<Playlist | null>(null);
  const trackScrollRef = useRef<HTMLDivElement>(null);

  const selectedId = selectedPlaylistId;
  const setSelectedId = setSelectedPlaylistId;

  const formatMediaType = (mt: MediaType) =>
    mt === 'audio'
      ? t.common.mediaTypeAudio
      : mt === 'video'
        ? t.common.mediaTypeVideo
        : t.common.mediaTypeStream;

  useEffect(() => {
    if (!builderOpen) return;
    const onEsc = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        setBuilderOpen(false);
      }
    };
    window.addEventListener('keydown', onEsc);
    return () => window.removeEventListener('keydown', onEsc);
  }, [builderOpen]);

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

  const customSmartPlaylists = useMemo(
    () =>
      playlists
        .filter((p) => p.isSmart)
        .map((pl) => ({
          playlist: pl,
          tracks: evaluateSmartPlaylist(pl.smartRule, items),
        })),
    [playlists, items],
  );

  const staticPlaylists = useMemo(() => playlists.filter((p) => !p.isSmart), [playlists]);

  const previewMatches = useMemo(
    () => (builderOpen ? evaluateSmartPlaylist(draftRule, items) : []),
    [builderOpen, draftRule, items],
  );

  const activeSelection = useMemo((): {
    title: string;
    isSmart: boolean;
    customSmart?: Playlist;
    playlistId?: string;
    tracks: MediaItem[];
  } => {
    const builtIn = smartCollections.find((s) => s.id === selectedId);
    if (builtIn) {
      return { title: builtIn.name, isSmart: true, tracks: builtIn.items };
    }
    const customSmart = customSmartPlaylists.find((c) => c.playlist.id === selectedId);
    if (customSmart) {
      return {
        title: customSmart.playlist.name,
        isSmart: true,
        customSmart: customSmart.playlist,
        playlistId: customSmart.playlist.id,
        tracks: customSmart.tracks,
      };
    }
    const userPl = staticPlaylists.find((p) => p.id === selectedId);
    if (userPl) {
      const tracks = userPl.itemIds
        .map((id) => itemMap.get(id))
        .filter((x): x is MediaItem => Boolean(x));
      return { title: userPl.name, isSmart: false, playlistId: userPl.id, tracks };
    }
    return { title: smartCollections[0].name, isSmart: true, tracks: smartCollections[0].items };
  }, [selectedId, smartCollections, customSmartPlaylists, staticPlaylists, itemMap]);

  const trackVirtualizer = useVirtualizer({
    count: activeSelection.tracks.length,
    getScrollElement: () => trackScrollRef.current,
    estimateSize: () => 56,
    overscan: 8,
  });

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

  const openNewSmartBuilder = () => {
    setEditingId(null);
    setSmartName('');
    setDraftRule({ ...DEFAULT_SMART_RULE });
    setBuilderOpen(true);
  };

  const openEditSmartBuilder = (pl: Playlist) => {
    setEditingId(pl.id);
    setSmartName(pl.name);
    setDraftRule(normalizeSmartRule(pl.smartRule));
    setBuilderOpen(true);
  };

  const handleSaveSmartPlaylist = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = smartName.trim();
    if (!trimmed) return;
    const normalized = normalizeSmartRule(draftRule);
    try {
      if (editingId) {
        const updated = await updateSmartPlaylist(editingId, trimmed, normalized);
        setSelectedId(updated.id);
        showToast(`${t.playlists.smartUpdatedToast} "${updated.name}"`, 'success');
      } else {
        const created = await createSmartPlaylist(trimmed, normalized);
        setSelectedId(created.id);
        showToast(`${t.playlists.smartSavedToast} "${created.name}"`, 'success');
      }
      setBuilderOpen(false);
    } catch (err) {
      showToast(String(err), 'error');
    }
  };

  const handleDeletePlaylist = (pl: Playlist) => {
    setPendingDeletePlaylist(pl);
  };

  const confirmDeletePlaylist = () => {
    if (!pendingDeletePlaylist) return;
    const target = pendingDeletePlaylist;
    setPendingDeletePlaylist(null);
    void deletePlaylist(target.id)
      .then(() => {
        if (selectedId === target.id) setSelectedId('smart:favorites');
        showToast(t.common.playlistDeleted, 'info');
      })
      .catch((e) => showToast(String(e), 'error'));
  };

  return (
    <div className="grid h-full grid-cols-1 gap-5 overflow-hidden px-7 pt-6 pb-28 md:grid-cols-[252px_1fr] lg:grid-cols-[282px_1fr]">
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
            title={t.playlists.createNew}
            className="studio-btn-primary flex h-8 w-8 shrink-0 items-center justify-center rounded-lg"
          >
            <Plus size={14} />
          </button>
        </form>

        <div>
          <div className="mb-1.5 flex items-center justify-between px-2">
            <span className="text-[11px] font-medium text-[var(--text-muted)]">
              {t.playlists.smartSection}
            </span>
            <button
              onClick={openNewSmartBuilder}
              className="flex items-center gap-1 rounded-md border border-[var(--accent-border)] bg-[var(--accent-soft)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--accent)] transition-opacity hover:opacity-90"
            >
              <Sparkles size={11} />
              {t.playlists.newSmartPlaylist}
            </button>
          </div>
          <div className="space-y-0.5">
            {smartCollections.map((sc) => {
              const active = selectedId === sc.id;
              return (
                <button
                  key={sc.id}
                  onClick={() => setSelectedId(sc.id)}
                  className={`flex h-8 w-full items-center justify-between rounded-lg px-2.5 text-xs transition-[border-color,color] ${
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

            {customSmartPlaylists.map(({ playlist: pl, tracks }) => {
              const active = selectedId === pl.id;
              return (
                <div
                  key={pl.id}
                  className={`group flex h-8 items-center justify-between rounded-lg px-2.5 text-xs transition-[border-color,color] ${
                    active
                      ? 'studio-active-nav'
                      : 'text-[var(--text-secondary)] hover:bg-[var(--bg-subtle)] hover:text-[var(--text-primary)]'
                  }`}
                >
                  <button
                    onClick={() => setSelectedId(pl.id)}
                    className="flex min-w-0 flex-1 items-center gap-2 text-left"
                  >
                    <Sparkles
                      size={13}
                      className={active ? 'shrink-0 text-[var(--accent)]' : 'shrink-0 text-[var(--tone-teal)]'}
                    />
                    <span className="truncate">{pl.name}</span>
                  </button>
                  <span className="font-mono-num mr-1 text-[11px] text-[var(--text-muted)]">
                    {tracks.length}
                  </span>
                  <button
                    onClick={() => openEditSmartBuilder(pl)}
                    title={t.playlists.editSmartRules}
                    className="rounded p-1 text-[var(--text-muted)] opacity-0 group-hover:opacity-100 focus-visible:opacity-100 hover:text-[var(--accent)]"
                  >
                    <SlidersHorizontal size={11} />
                  </button>
                  <button
                    onClick={() => handleDeletePlaylist(pl)}
                    aria-label={t.common.delete}
                    className="rounded p-1 text-[var(--text-muted)] opacity-0 group-hover:opacity-100 focus-visible:opacity-100 hover:text-[var(--danger)]"
                  >
                    <Trash2 size={12} />
                  </button>
                </div>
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
            {staticPlaylists.map((pl) => (
              <div
                key={pl.id}
                className={`group flex h-8 items-center justify-between rounded-lg px-2.5 text-xs transition-[border-color,color] ${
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
                  onClick={() => handleDeletePlaylist(pl)}
                  aria-label={t.common.delete}
                  className="rounded p-1 text-[var(--text-muted)] opacity-0 group-hover:opacity-100 focus-visible:opacity-100 hover:text-[var(--danger)]"
                >
                  <Trash2 size={12} />
                </button>
              </div>
            ))}
            {staticPlaylists.length === 0 && (
              <p className="px-2 text-[11px] text-[var(--text-muted)]">
                {t.playlists.noUserPlaylists}
              </p>
            )}
          </div>
        </div>
      </div>

      {/* Right: Selected Playlist Contents */}
      <div className="studio-card flex flex-col overflow-hidden rounded-xl p-5">
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--border-subtle)] pb-4">
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <h2 className="font-display truncate text-xl font-semibold text-[var(--text-primary)]">
                {activeSelection.title}
              </h2>
              {activeSelection.customSmart && (
                <span className="inline-flex items-center gap-1 rounded-md border border-[var(--accent-border)] bg-[var(--accent-soft)] px-2 py-0.5 text-[10px] font-semibold text-[var(--accent)]">
                  <Sparkles size={10} />
                  Smart
                </span>
              )}
            </div>
            <p className="mt-0.5 text-xs text-[var(--text-muted)]">
              <span className="font-mono-num">{activeSelection.tracks.length}</span> {t.common.items}
              {activeSelection.customSmart?.smartRule && (
                <span className="ml-2 text-[var(--text-secondary)]">
                  · {formatSmartRuleSummary(activeSelection.customSmart.smartRule, language)}
                </span>
              )}
            </p>
          </div>
          <div className="flex items-center gap-2">
            {activeSelection.customSmart && (
              <button
                onClick={() => openEditSmartBuilder(activeSelection.customSmart!)}
                className="studio-btn-secondary flex h-8 items-center gap-1.5 rounded-lg px-3 text-xs"
              >
                <SlidersHorizontal size={13} />
                {t.playlists.editSmartRules}
              </button>
            )}
            <button
              disabled={activeSelection.tracks.length === 0}
              onClick={() => void playMedia(activeSelection.tracks[0], activeSelection.tracks)}
              className="studio-btn-primary flex h-8 items-center gap-1.5 rounded-lg px-3.5 text-xs disabled:opacity-40"
            >
              <Play size={13} fill="currentColor" />
              {t.playlists.playList}
            </button>
          </div>
        </div>

        <div ref={trackScrollRef} className="mt-3 flex-1 overflow-y-auto">
          {activeSelection.tracks.length === 0 ? (
            <div className="flex h-full flex-col items-center justify-center text-xs text-[var(--text-muted)]">
              {t.playlists.empty}
            </div>
          ) : (
            <div
              className="relative w-full"
              style={{ height: `${trackVirtualizer.getTotalSize()}px` }}
            >
              {trackVirtualizer.getVirtualItems().map((vRow) => {
                const idx = vRow.index;
                const item = activeSelection.tracks[idx];
                if (!item) return null;
                return (
                  <div
                    key={`${item.id}-${idx}`}
                    style={{
                      position: 'absolute',
                      top: 0,
                      left: 0,
                      width: '100%',
                      height: `${vRow.size}px`,
                      transform: `translateY(${vRow.start}px)`,
                    }}
                    className="group flex items-center gap-3 rounded-lg px-2.5 py-1.5 hover:bg-[var(--bg-subtle)]"
                  >
                    <span className="font-mono-num w-6 text-center text-xs text-[var(--text-muted)]">
                      {idx + 1}
                    </span>
                    <button
                      onClick={() => void playMedia(item, activeSelection.tracks)}
                      className="flex min-w-0 flex-1 items-center gap-3 text-left"
                    >
                      <ArtworkThumb
                        item={item}
                        className="h-9 w-9 shrink-0"
                        iconSize={15}
                        rounded="rounded-md"
                      />
                      <div className="min-w-0">
                        <div className="truncate text-[13px] font-medium text-[var(--text-primary)]">
                          {item.title}
                        </div>
                        <div className="truncate text-xs text-[var(--text-secondary)]">
                          {item.artist || item.seriesName || formatMediaType(item.mediaType)}
                        </div>
                      </div>
                    </button>
                    <span className="font-mono-num text-xs text-[var(--text-muted)]">
                      {formatMs(item.durationMs)}
                    </span>
                    {!activeSelection.isSmart && activeSelection.playlistId && (
                      <button
                        onClick={() => void removeFromPlaylist(activeSelection.playlistId!, item.id)}
                        aria-label={t.common.delete}
                        className="rounded-md p-1.5 text-[var(--text-muted)] opacity-0 group-hover:opacity-100 focus-visible:opacity-100 hover:bg-[var(--bg-subtle-hover)] hover:text-[var(--danger)]"
                      >
                        <Trash2 size={13} />
                      </button>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </div>

      {/* Dynamic Smart Playlist Rule Builder Modal */}
      <AnimatePresence>
        {builderOpen && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            onClick={() => setBuilderOpen(false)}
            className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 px-4 backdrop-blur-[2px]"
          >
            <motion.form
              initial={{ opacity: 0, scale: 0.97, y: 8 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.97, y: 8 }}
              transition={{ duration: 0.16 }}
              onClick={(e) => e.stopPropagation()}
              onSubmit={(e) => void handleSaveSmartPlaylist(e)}
              className="studio-floating w-full max-w-xl overflow-hidden rounded-2xl p-5"
            >
              <div className="flex items-center justify-between border-b border-[var(--border-subtle)] pb-3.5">
                <div className="flex items-center gap-2.5">
                  <div className="flex h-8 w-8 items-center justify-center rounded-lg border border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--accent)]">
                    <Sparkles size={15} />
                  </div>
                  <h3 className="font-display text-sm font-semibold text-[var(--text-primary)]">
                    {editingId ? t.playlists.smartBuilderEditTitle : t.playlists.smartBuilderTitle}
                  </h3>
                </div>
                <button
                  type="button"
                  onClick={() => setBuilderOpen(false)}
                  className="studio-btn-ghost flex h-7 w-7 items-center justify-center rounded-md"
                >
                  <X size={15} />
                </button>
              </div>

              <div className="mt-4 space-y-4">
                {/* Quick Presets */}
                <div>
                  <div className="mb-1.5 text-[11px] font-medium text-[var(--text-muted)]">
                    {t.playlists.smartPresetsLabel}
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {SMART_PLAYLIST_PRESETS.map((preset) => (
                      <button
                        key={preset.id}
                        type="button"
                        onClick={() => {
                          setDraftRule({ ...DEFAULT_SMART_RULE, ...preset.rule });
                          if (!smartName.trim()) {
                            setSmartName(language === 'vi' ? preset.nameVi : preset.nameEn);
                          }
                        }}
                        className="studio-btn-secondary rounded-lg px-2.5 py-1 text-[11px]"
                      >
                        {language === 'vi' ? preset.nameVi : preset.nameEn}
                      </button>
                    ))}
                  </div>
                </div>

                {/* Name */}
                <div>
                  <input
                    value={smartName}
                    onChange={(e) => setSmartName(e.target.value)}
                    required
                    placeholder={t.playlists.smartNamePlaceholder}
                    className="studio-input h-9 w-full rounded-lg px-3 text-xs"
                  />
                </div>

                {/* Media Type Segmented Picker */}
                <div>
                  <label className="mb-1.5 block text-[11px] font-medium text-[var(--text-secondary)]">
                    {t.playlists.smartMediaType}
                  </label>
                  <div className="grid grid-cols-4 gap-1.5">
                    {(
                      [
                        [null, t.playlists.smartAllMedia],
                        ['audio', t.playlists.smartAudioOnly],
                        ['video', t.playlists.smartVideoOnly],
                        ['stream', t.playlists.smartStreamOnly],
                      ] as [MediaType | null, string][]
                    ).map(([mt, label]) => {
                      const active = (draftRule.mediaType ?? null) === mt;
                      return (
                        <button
                          key={mt ?? 'all'}
                          type="button"
                          onClick={() => setDraftRule((r) => ({ ...r, mediaType: mt }))}
                          className={`rounded-lg border py-1.5 text-xs font-medium transition-[border-color,color] ${
                            active
                              ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                              : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                          }`}
                        >
                          {label}
                        </button>
                      );
                    })}
                  </div>
                </div>

                {/* Boolean Filter Toggles */}
                <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
                  {(
                    [
                      ['favoritesOnly', t.playlists.smartFavoritesOnly],
                      ['losslessOnly', t.playlists.smartLosslessOnly],
                      ['unfinishedOnly', t.playlists.smartUnfinishedOnly],
                    ] as const
                  ).map(([field, label]) => (
                    <label
                      key={field}
                      className="flex cursor-pointer items-center justify-between rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-xs text-[var(--text-primary)]"
                    >
                      <span className="truncate pr-2">{label}</span>
                      <input
                        type="checkbox"
                        checked={Boolean(draftRule[field])}
                        onChange={(e) =>
                          setDraftRule((r) => ({ ...r, [field]: e.target.checked }))
                        }
                        className="h-3.5 w-3.5 shrink-0 accent-[var(--accent-solid)]"
                      />
                    </label>
                  ))}
                </div>

                {/* Genre & Artist Filters */}
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <div>
                    <label className="mb-1 block text-[11px] text-[var(--text-secondary)]">
                      {t.playlists.smartGenreLabel}
                    </label>
                    <input
                      value={draftRule.genreContains ?? ''}
                      onChange={(e) =>
                        setDraftRule((r) => ({ ...r, genreContains: e.target.value }))
                      }
                      placeholder={t.playlists.smartGenrePlaceholder}
                      className="studio-input h-8 w-full rounded-lg px-2.5 text-xs"
                    />
                  </div>
                  <div>
                    <label className="mb-1 block text-[11px] text-[var(--text-secondary)]">
                      {t.playlists.smartArtistLabel}
                    </label>
                    <input
                      value={draftRule.artistContains ?? ''}
                      onChange={(e) =>
                        setDraftRule((r) => ({ ...r, artistContains: e.target.value }))
                      }
                      placeholder={t.playlists.smartArtistPlaceholder}
                      className="studio-input h-8 w-full rounded-lg px-2.5 text-xs"
                    />
                  </div>
                </div>

                {/* Numeric Criteria + Sort */}
                <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
                  <div>
                    <label className="mb-1 block text-[11px] text-[var(--text-secondary)]">
                      {t.playlists.smartMinPlaysLabel}
                    </label>
                    <input
                      type="number"
                      min={0}
                      value={draftRule.minPlayCount ?? ''}
                      onChange={(e) =>
                        setDraftRule((r) => ({
                          ...r,
                          minPlayCount: e.target.value ? parseInt(e.target.value, 10) : null,
                        }))
                      }
                      placeholder="0"
                      className="studio-input font-mono-num h-8 w-full rounded-lg px-2.5 text-xs"
                    />
                  </div>
                  <div>
                    <label className="mb-1 block text-[11px] text-[var(--text-secondary)]">
                      {t.playlists.smartDaysLabel}
                    </label>
                    <input
                      type="number"
                      min={0}
                      value={draftRule.addedWithinDays ?? ''}
                      onChange={(e) =>
                        setDraftRule((r) => ({
                          ...r,
                          addedWithinDays: e.target.value ? parseInt(e.target.value, 10) : null,
                        }))
                      }
                      placeholder="30"
                      className="studio-input font-mono-num h-8 w-full rounded-lg px-2.5 text-xs"
                    />
                  </div>
                  <div>
                    <label className="mb-1 block text-[11px] text-[var(--text-secondary)]">
                      {t.playlists.smartLimitLabel}
                    </label>
                    <input
                      type="number"
                      min={1}
                      max={500}
                      value={draftRule.limit ?? ''}
                      onChange={(e) =>
                        setDraftRule((r) => ({
                          ...r,
                          limit: e.target.value ? parseInt(e.target.value, 10) : null,
                        }))
                      }
                      placeholder="50"
                      className="studio-input font-mono-num h-8 w-full rounded-lg px-2.5 text-xs"
                    />
                  </div>
                  <div>
                    <label className="mb-1 block text-[11px] text-[var(--text-secondary)]">
                      {t.playlists.smartSortLabel}
                    </label>
                    <select
                      value={draftRule.sortBy}
                      onChange={(e) =>
                        setDraftRule((r) => ({ ...r, sortBy: e.target.value as SmartSortBy }))
                      }
                      className="studio-input h-8 w-full rounded-lg px-2 text-xs"
                    >
                      {SORT_OPTIONS.map((opt) => (
                        <option key={opt} value={opt}>
                          {formatSmartSortLabel(opt, language)}
                        </option>
                      ))}
                    </select>
                  </div>
                </div>

                {/* Live Rule Match Preview */}
                <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--accent-border)] bg-[var(--accent-soft)] px-3.5 py-2.5 text-xs">
                  <span className="truncate text-[var(--text-secondary)]">
                    {formatSmartRuleSummary(draftRule, language)}
                  </span>
                  <span className="font-mono-num shrink-0 font-semibold text-[var(--accent)]">
                    {t.playlists.smartLiveMatches}: {previewMatches.length} {t.common.items}
                  </span>
                </div>
              </div>

              <div className="mt-5 flex justify-end gap-2 border-t border-[var(--border-subtle)] pt-3.5">
                <button
                  type="button"
                  onClick={() => setBuilderOpen(false)}
                  className="studio-btn-secondary h-8 rounded-lg px-3.5 text-xs"
                >
                  {t.cinema.cancel}
                </button>
                <button
                  type="submit"
                  disabled={!smartName.trim()}
                  className="studio-btn-primary h-8 rounded-lg px-4 text-xs disabled:opacity-45"
                >
                  {t.common.save}
                </button>
              </div>
            </motion.form>
          </motion.div>
        )}
      </AnimatePresence>
      <ConfirmDialog
        open={Boolean(pendingDeletePlaylist)}
        title={t.common.deletePlaylistTitle}
        message={
          pendingDeletePlaylist
            ? `${t.common.confirmDeletePlaylist} (${pendingDeletePlaylist.name})`
            : t.common.confirmDeletePlaylist
        }
        confirmLabel={t.common.delete}
        cancelLabel={t.cinema.cancel}
        danger
        onConfirm={confirmDeletePlaylist}
        onCancel={() => setPendingDeletePlaylist(null)}
      />
    </div>
  );
}
