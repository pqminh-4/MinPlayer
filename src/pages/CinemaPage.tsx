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
    const q = query.trim().toLowerCase();
    return videoItems.filter((v) => {
      if (tab === 'continue' && !(v.resumePositionMs > 3000 && !v.completed)) return false;
      if (selectedSeries && (v.seriesName || '') !== selectedSeries) return false;
      if (!q) return true;
      return (
        v.title.toLowerCase().includes(q) ||
        (v.seriesName || '').toLowerCase().includes(q) ||
        (v.genre || '').toLowerCase().includes(q)
      );
    });
  }, [videoItems, tab, query, selectedSeries]);

  const seriesGroups = useMemo(() => {
    const q = query.trim().toLowerCase();
    const map = new Map<string, MediaItem[]>();
    for (const v of videoItems) {
      if (!v.seriesName) continue;
      if (
        q &&
        !v.seriesName.toLowerCase().includes(q) &&
        !v.title.toLowerCase().includes(q)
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
    <div className="flex h-full flex-col gap-5 overflow-hidden px-6 pt-6 pb-28">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="font-display text-2xl font-bold text-white">
            {selectedSeries ? (
              <span className="flex items-center gap-2">
                <button
                  onClick={() => setSelectedSeries(null)}
                  className="text-slate-400 hover:text-white"
                >
                  {t.nav.cinema} /
                </button>
                <span className="aurora-accent-text">{selectedSeries}</span>
              </span>
            ) : (
              t.nav.cinema
            )}
          </h1>
          <p className="mt-0.5 text-xs text-slate-400">
            {videoItems.length} {t.cinema.moviesCountLabel} • Ambient Glow + FFmpeg Smart MKV + Pro Subtitles
          </p>
        </div>

        <div className="flex items-center gap-2">
          <div className="aurora-pill flex items-center gap-2 rounded-xl px-3 py-1.5">
            <Search size={14} className="text-slate-400" />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t.cinema.searchPlaceholder}
              className="w-44 bg-transparent text-xs text-white placeholder-slate-400 outline-none sm:w-56"
            />
          </div>
          <button
            onClick={handleAddMovieFolder}
            className="aurora-btn-primary flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs"
          >
            <FolderPlus size={14} />
            {t.cinema.addMovieFolder}
          </button>
        </div>
      </div>

      {/* Tabs */}
      <div className="flex items-center gap-2">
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
            className={`rounded-xl px-4 py-1.5 text-xs font-medium transition ${
              tab === id
                ? 'aurora-active-nav text-white'
                : 'bg-white/[0.04] text-slate-400 hover:bg-white/[0.08] hover:text-white'
            }`}
          >
            {label}
          </button>
        ))}
      </div>

      {/* Empty State */}
      {videoItems.length === 0 ? (
        <div className="aurora-card flex flex-1 flex-col items-center justify-center rounded-3xl p-10 text-center">
          <div className="mb-4 flex h-16 w-16 items-center justify-center rounded-2xl bg-white/8 text-[rgb(var(--aurora-2))]">
            <Clapperboard size={32} />
          </div>
          <h3 className="text-lg font-semibold text-white">{t.cinema.noMovies}</h3>
          <p className="mt-1 max-w-md text-xs text-slate-400">
            {t.cinema.noMoviesDesc}
          </p>
          <button
            onClick={handleAddMovieFolder}
            className="aurora-btn-primary mt-5 flex items-center gap-2 rounded-xl px-5 py-2.5 text-xs"
          >
            <FolderPlus size={15} />
            {t.cinema.addMovieFolder}
          </button>
        </div>
      ) : tab === 'series' && !selectedSeries ? (
        <div className="grid flex-1 grid-cols-1 gap-5 overflow-y-auto pr-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
          {seriesGroups.map((sg) => (
            <div
              key={sg.name}
              onClick={() => setSelectedSeries(sg.name)}
              className="aurora-card aurora-card-interactive group cursor-pointer overflow-hidden rounded-2xl p-3"
            >
              <div className="relative aspect-video overflow-hidden rounded-xl">
                <ArtworkThumb item={sg.cover} className="h-full w-full" iconSize={36} />
                <div className="absolute top-2 left-2 flex items-center gap-1 rounded-lg bg-black/65 px-2 py-1 text-[10px] font-semibold text-cyan-200 backdrop-blur-md">
                  <Tv size={11} />
                  {sg.episodes.length} {t.cinema.episodes}
                </div>
              </div>
              <h3 className="mt-3 truncate text-sm font-bold text-white">{sg.name}</h3>
              <p className="mt-0.5 text-xs text-slate-400">
                {sg.episodes[0].seasonNumber ? `${t.cinema.season} ${sg.episodes[0].seasonNumber}` : 'Series'}
              </p>
            </div>
          ))}
        </div>
      ) : (
        <div className="grid flex-1 grid-cols-1 gap-5 overflow-y-auto pr-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
          {filteredVideos.map((movie) => {
            const res = formatResolution(movie.videoWidth, movie.videoHeight);
            const progressPct =
              movie.durationMs > 0
                ? Math.min(100, (movie.resumePositionMs / movie.durationMs) * 100)
                : 0;

            return (
              <div
                key={movie.id}
                onClick={() => void playMedia(movie, filteredVideos)}
                className="aurora-card aurora-card-interactive group flex cursor-pointer flex-col overflow-hidden rounded-2xl p-3"
              >
                <div className="relative aspect-video w-full overflow-hidden rounded-xl bg-slate-950">
                  <ArtworkThumb
                    item={movie}
                    className="h-full w-full transition duration-500 group-hover:scale-105"
                    iconSize={34}
                  />

                  {/* Top Badges */}
                  <div className="absolute top-2 left-2 flex items-center gap-1.5">
                    {res && (
                      <span className="font-mono-num rounded-md bg-black/70 px-1.5 py-0.5 text-[10px] font-bold text-white backdrop-blur-md">
                        {res}
                      </span>
                    )}
                    {movie.needsTranscode && (
                      <span className="rounded-md bg-amber-500/25 px-1.5 py-0.5 text-[10px] font-semibold text-amber-200 backdrop-blur-md">
                        MKV/FFmpeg
                      </span>
                    )}
                  </div>

                  {/* Favorite & TMDB Poster Action */}
                  <div className="absolute top-2 right-2 flex items-center gap-1">
                    {tmdbApiKey && (
                      <button
                        onClick={(e) => {
                          e.stopPropagation();
                          void handleEnrichPoster(movie);
                        }}
                        title={t.cinema.enrichPoster}
                        className="rounded-lg bg-black/60 p-1.5 text-cyan-200 opacity-0 backdrop-blur-md transition group-hover:opacity-100 hover:bg-black/80"
                      >
                        <Sparkles size={13} className={enrichingId === movie.id ? 'animate-spin' : ''} />
                      </button>
                    )}
                    <button
                      onClick={(e) => {
                        e.stopPropagation();
                        void toggleFavorite(movie.id);
                      }}
                      className={`rounded-lg bg-black/60 p-1.5 backdrop-blur-md transition hover:bg-black/80 ${
                        movie.isFavorite ? 'text-rose-400' : 'text-slate-300 opacity-0 group-hover:opacity-100'
                      }`}
                    >
                      <Heart size={13} fill={movie.isFavorite ? 'currentColor' : 'none'} />
                    </button>
                  </div>

                  {/* Center Play Button on Hover */}
                  <div className="absolute inset-0 flex items-center justify-center bg-black/35 opacity-0 transition group-hover:opacity-100">
                    <div className="aurora-btn-primary flex h-12 w-12 items-center justify-center rounded-full">
                      <Play size={20} fill="currentColor" className="ml-0.5" />
                    </div>
                  </div>

                  {/* Duration Badge */}
                  <span className="font-mono-num absolute right-2 bottom-2 rounded-md bg-black/75 px-1.5 py-0.5 text-[10px] text-slate-200">
                    {formatMs(movie.durationMs)}
                  </span>

                  {/* Watch Progress Bar */}
                  {progressPct > 1 && (
                    <div className="absolute inset-x-0 bottom-0 h-1 bg-white/15">
                      <div
                        className="h-full"
                        style={{
                          width: `${progressPct}%`,
                          background: 'linear-gradient(90deg, rgb(var(--aurora-1)), rgb(var(--aurora-2)))',
                        }}
                      />
                    </div>
                  )}
                </div>

                <div className="mt-3 flex items-start justify-between gap-2">
                  <div className="min-w-0">
                    <h3 className="truncate text-sm font-semibold text-white">{movie.title}</h3>
                    <div className="mt-0.5 flex items-center gap-2 text-[11px] text-slate-400">
                      <span className="flex items-center gap-1 truncate">
                        <Film size={11} />
                        {movie.seriesName
                          ? `${movie.seriesName} • S${movie.seasonNumber ?? 1}E${movie.episodeNumber ?? 1}`
                          : movie.container?.toUpperCase() || 'VIDEO'}
                      </span>
                      {movie.subtitleTracks.length > 0 && (
                        <span className="rounded bg-white/8 px-1.5 py-0.5 text-[9px] text-cyan-200">
                          {movie.subtitleTracks.length} SUB
                        </span>
                      )}
                    </div>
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
