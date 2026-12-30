import { useMemo, useState } from 'react';
import {
  Clapperboard,
  Film,
  FolderPlus,
  Heart,
  Play,
  Search,
  Sparkles,
  Tv,
} from 'lucide-react';
import { useLibraryStore } from '@/store/useLibraryStore';
import { usePlayerStore } from '@/store/usePlayerStore';
import { useUIStore } from '@/store/useUIStore';
import { ArtworkThumb } from '@/components/common/ArtworkThumb';
import { formatMs, formatResolution } from '@/lib/format';
import { matchesVietnameseQuery } from '@/lib/textNormalize';
import { tauriApi } from '@/lib/tauri';
import { getTranslations } from '@/i18n/translations';
import type { MediaItem } from '@/types/media';

type CinemaTab = 'all' | 'series' | 'continue';

export function CinemaPage() {
  const { items, addFolder, toggleFavorite, replaceItemLocally } = useLibraryStore();
  const { playMedia } = usePlayerStore();
  const { language, tmdbApiKey, showToast } = useUIStore();
  const t = getTranslations(language);

  const [tab, setTab] = useState<CinemaTab>('all');
  const [query, setQuery] = useState('');
  const [selectedSeries, setSelectedSeries] = useState<string | null>(null);
  const [enrichingId, setEnrichingId] = useState<string | null>(null);

  const videoItems = useMemo(() => items.filter((i) => i.mediaType === 'video'), [items]);

  const filteredVideos = useMemo(() => {
    const q = query.trim();
    return videoItems.filter((v) => {
      if (tab === 'continue' && !(v.resumePositionMs > 3000 && !v.completed)) return false;
      if (selectedSeries && (v.seriesName || '') !== selectedSeries) return false;
      if (!q) return true;
      return (
        matchesVietnameseQuery(v.title, q) ||
        matchesVietnameseQuery(v.seriesName || '', q) ||
        matchesVietnameseQuery(v.genre || '', q)
      );
    });
  }, [videoItems, tab, query, selectedSeries]);

  const seriesGroups = useMemo(() => {
    const q = query.trim();
    const map = new Map<string, MediaItem[]>();
    for (const v of videoItems) {
      if (!v.seriesName) continue;
      if (
        q &&
        !matchesVietnameseQuery(v.seriesName, q) &&
        !matchesVietnameseQuery(v.title, q)
      ) {
        continue;
      }
      const arr = map.get(v.seriesName) || [];
      arr.push(v);
      map.set(v.seriesName, arr);
    }
    return Array.from(map.entries()).map(([name, eps]) => {
      eps.sort((a, b) => {
        const sDiff = (a.seasonNumber ?? 0) - (b.seasonNumber ?? 0);
        return sDiff !== 0 ? sDiff : (a.episodeNumber ?? 0) - (b.episodeNumber ?? 0);
      });
      return { name, episodes: eps, cover: eps[0] };
    });
  }, [videoItems, query]);

  const handleAddMovieFolder = async () => {
    const folder = await tauriApi.pickFolder();
    if (!folder) return;
    try {
      await addFolder(folder, 'video');
      showToast(`${t.cinema.scanningMovieFolder}: ${folder}`, 'success');
    } catch (e) {
      showToast(String(e), 'error');
    }
  };

  const handleEnrichPoster = async (movie: MediaItem) => {
    if (!tmdbApiKey.trim()) {
      showToast(t.cinema.tmdbKeyNeeded, 'info');
      return;
    }
    setEnrichingId(movie.id);
    try {
      const updated = await tauriApi.enrichTmdbPoster(movie.id, tmdbApiKey, language);
      replaceItemLocally(updated);
      showToast(`${t.cinema.tmdbPosterUpdated} "${movie.title}"`, 'success');
    } catch (e) {
      showToast(String(e), 'error');
    } finally {
      setEnrichingId(null);
    }
  };

  return (
    <div className="flex h-full flex-col gap-5 overflow-hidden px-7 pt-6 pb-28">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="font-display text-2xl font-semibold tracking-tight text-[var(--text-primary)]">
            {selectedSeries ? (
              <span className="flex items-center gap-2">
                <button
                  onClick={() => setSelectedSeries(null)}
                  className="text-[var(--text-muted)] transition hover:text-[var(--text-primary)]"
                >
                  {t.nav.cinema} /
                </button>
                <span>{selectedSeries}</span>
              </span>
            ) : (
              t.nav.cinema
            )}
          </h1>
          <p className="mt-0.5 text-xs text-[var(--text-muted)]">
            <span className="font-mono-num">{videoItems.length}</span> {t.cinema.moviesCountLabel}
          </p>
        </div>

        <div className="flex items-center gap-2">
          <div className="studio-input flex h-8 items-center gap-2 rounded-lg px-2.5">
            <Search size={13} className="text-[var(--text-muted)]" />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t.cinema.searchPlaceholder}
              className="w-44 bg-transparent text-xs text-[var(--text-primary)] placeholder-[var(--text-muted)] outline-none sm:w-52"
            />
          </div>
          <button
            onClick={handleAddMovieFolder}
            className="studio-btn-primary flex h-8 items-center gap-1.5 rounded-lg px-3.5 text-xs"
          >
            <FolderPlus size={14} />
            {t.cinema.addMovieFolder}
          </button>
        </div>
      </div>

      {/* Segmented Tabs */}
      <div className="inline-flex w-fit items-center gap-0.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-0.5">
        {(
          [
            ['all', t.cinema.allMovies],
            ['series', `${t.cinema.series} (${seriesGroups.length})`],
            ['continue', t.cinema.continueRail],
          ] as [CinemaTab, string][]
        ).map(([id, label]) => (
          <button
            key={id}
            onClick={() => {
              setTab(id);
              setSelectedSeries(null);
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

      {/* Empty State */}
      {videoItems.length === 0 ? (
        <div className="studio-card flex flex-1 flex-col items-center justify-center rounded-2xl p-10 text-center">
          <div className="mb-3.5 flex h-12 w-12 items-center justify-center rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-subtle)] text-[var(--text-secondary)]">
            <Clapperboard size={24} strokeWidth={1.6} />
          </div>
          <h3 className="text-base font-semibold text-[var(--text-primary)]">{t.cinema.noMovies}</h3>
          <p className="mt-1 max-w-md text-xs text-[var(--text-secondary)]">{t.cinema.noMoviesDesc}</p>
          <button
            onClick={handleAddMovieFolder}
            className="studio-btn-primary mt-5 flex h-9 items-center gap-1.5 rounded-lg px-4 text-xs"
          >
            <FolderPlus size={14} />
            {t.cinema.addMovieFolder}
          </button>
        </div>
      ) : tab === 'series' && !selectedSeries ? (
        seriesGroups.length === 0 ? (
          <div className="studio-card flex flex-1 flex-col items-center justify-center rounded-2xl p-10 text-center">
            <Tv size={26} className="mb-3 text-[var(--text-muted)] opacity-60" />
            <p className="max-w-md text-xs text-[var(--text-secondary)]">
              {query.trim() ? t.cinema.noMatchingMovies : t.cinema.noSeriesYet}
            </p>
            {query.trim() && (
              <button
                onClick={() => setQuery('')}
                className="studio-btn-secondary mt-3 h-8 rounded-lg px-3.5 text-xs"
              >
                {t.common.resetFilter}
              </button>
            )}
          </div>
        ) : (
          <div className="grid flex-1 grid-cols-1 gap-4 overflow-y-auto pr-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
            {seriesGroups.map((sg) => (
              <div
                key={sg.name}
                role="button"
                tabIndex={0}
                onClick={() => setSelectedSeries(sg.name)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    setSelectedSeries(sg.name);
                  }
                }}
                className="studio-card studio-card-interactive group cursor-pointer overflow-hidden rounded-xl p-2"
              >
                <div className="relative aspect-video overflow-hidden rounded-lg">
                  <ArtworkThumb item={sg.cover} className="h-full w-full" iconSize={30} rounded="rounded-lg" />
                  <div className="absolute top-2 left-2 flex items-center gap-1 rounded-md bg-black/70 px-2 py-0.5 text-[10px] font-medium text-white backdrop-blur-sm">
                    <Tv size={11} />
                    {sg.episodes.length} {t.cinema.episodes}
                  </div>
                </div>
                <div className="px-1 pt-2.5 pb-1">
                  <h3 className="truncate text-[13px] font-semibold text-[var(--text-primary)]">
                    {sg.name}
                  </h3>
                  <p className="mt-0.5 text-xs text-[var(--text-secondary)]">
                    {sg.episodes[0].seasonNumber
                      ? `${t.cinema.season} ${sg.episodes[0].seasonNumber}`
                      : t.cinema.seriesFallback}
                  </p>
                </div>
              </div>
            ))}
          </div>
        )
      ) : filteredVideos.length === 0 ? (
        <div className="studio-card flex flex-1 flex-col items-center justify-center rounded-2xl p-10 text-center">
          <Film size={26} className="mb-3 text-[var(--text-muted)] opacity-60" />
          <p className="max-w-md text-xs text-[var(--text-secondary)]">
            {query.trim()
              ? t.cinema.noMatchingMovies
              : tab === 'continue'
                ? t.cinema.noContinueYet
                : t.cinema.noMovies}
          </p>
          {query.trim() && (
            <button
              onClick={() => setQuery('')}
              className="studio-btn-secondary mt-3 h-8 rounded-lg px-3.5 text-xs"
            >
              {t.common.resetFilter}
            </button>
          )}
        </div>
      ) : (
        <div className="grid flex-1 grid-cols-1 gap-4 overflow-y-auto pr-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
          {filteredVideos.map((movie) => {
            const res = formatResolution(movie.videoWidth, movie.videoHeight);
            const progressPct =
              movie.durationMs > 0
                ? Math.min(100, (movie.resumePositionMs / movie.durationMs) * 100)
                : 0;

            return (
              <div
                key={movie.id}
                role="button"
                tabIndex={0}
                onClick={() => void playMedia(movie, filteredVideos)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    void playMedia(movie, filteredVideos);
                  }
                }}
                className="studio-card studio-card-interactive group flex cursor-pointer flex-col overflow-hidden rounded-xl p-2"
              >
                <div className="relative aspect-video w-full overflow-hidden rounded-lg bg-zinc-950">
                  <ArtworkThumb
                    item={movie}
                    className="h-full w-full transition duration-300 group-hover:scale-[1.03]"
                    iconSize={30}
                    rounded="rounded-lg"
                  />

                  <div className="absolute top-2 left-2 flex items-center gap-1">
                    {res && (
                      <span className="font-mono-num rounded bg-black/75 px-1.5 py-0.5 text-[10px] font-semibold text-white">
                        {res}
                      </span>
                    )}
                    {movie.needsTranscode && movie.container && (
                      <span className="rounded bg-black/75 px-1.5 py-0.5 text-[10px] font-medium text-amber-300 uppercase">
                        {movie.container}
                      </span>
                    )}
                  </div>

                  <div className="absolute top-2 right-2 flex items-center gap-1">
                    {tmdbApiKey && (
                      <button
                        onClick={(e) => {
                          e.stopPropagation();
                          void handleEnrichPoster(movie);
                        }}
                        title={t.cinema.enrichPoster}
                        className="rounded-md bg-black/65 p-1.5 text-white opacity-0 transition group-hover:opacity-100 focus-visible:opacity-100 hover:bg-black/85"
                      >
                        <Sparkles size={12} className={enrichingId === movie.id ? 'animate-spin' : ''} />
                      </button>
                    )}
                    <button
                      onClick={(e) => {
                        e.stopPropagation();
                        void toggleFavorite(movie.id);
                      }}
                      className={`rounded-md bg-black/65 p-1.5 transition hover:bg-black/85 ${
                        movie.isFavorite
                          ? 'text-rose-400'
                          : 'text-white/80 opacity-0 group-hover:opacity-100 focus-visible:opacity-100'
                      }`}
                    >
                      <Heart size={12} fill={movie.isFavorite ? 'currentColor' : 'none'} />
                    </button>
                  </div>

                  <div className="absolute inset-0 flex items-center justify-center bg-black/30 opacity-0 transition group-hover:opacity-100">
                    <div className="studio-btn-primary flex h-11 w-11 items-center justify-center rounded-full">
                      <Play size={18} fill="currentColor" className="ml-0.5" />
                    </div>
                  </div>

                  <span className="font-mono-num absolute right-2 bottom-2 rounded bg-black/75 px-1.5 py-0.5 text-[10px] text-white/90">
                    {formatMs(movie.durationMs)}
                  </span>

                  {progressPct > 1 && (
                    <div className="absolute inset-x-0 bottom-0 h-[3px] bg-black/45">
                      <div
                        className="h-full bg-[var(--accent-solid)]"
                        style={{ width: `${progressPct}%` }}
                      />
                    </div>
                  )}
                </div>

                <div className="px-1 pt-2.5 pb-0.5">
                  <h3 className="truncate text-[13px] font-medium text-[var(--text-primary)]">
                    {movie.title}
                  </h3>
                  <div className="mt-0.5 flex items-center gap-2 text-[11px] text-[var(--text-secondary)]">
                    <span className="flex items-center gap-1 truncate">
                      <Film size={11} />
                      {movie.seriesName
                        ? `${movie.seriesName} · S${movie.seasonNumber ?? 1}E${movie.episodeNumber ?? 1}`
                        : movie.container?.toUpperCase() || 'VIDEO'}
                    </span>
                    {movie.subtitleTracks.length > 0 && (
                      <span className="font-mono-num rounded bg-[var(--bg-subtle)] px-1 py-0.5 text-[9px] text-[var(--text-muted)]">
                        {movie.subtitleTracks.length} SUB
                      </span>
                    )}
                  </div>
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
