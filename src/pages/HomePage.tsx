import { useMemo } from 'react';
import {
  Clock,
  Film,
  FolderPlus,
  Music2,
  Play,
  Radio,
  RefreshCw,
  Sparkles,
  Upload,
} from 'lucide-react';
import { useLibraryStore } from '@/store/useLibraryStore';
import { usePlayerStore } from '@/store/usePlayerStore';
import { useUIStore } from '@/store/useUIStore';
import { ArtworkThumb } from '@/components/common/ArtworkThumb';
import { formatLongDuration, formatMs } from '@/lib/format';
import { tauriApi } from '@/lib/tauri';
import { getTranslations } from '@/i18n/translations';

export function HomePage() {
  const { items, addFolder, importFiles, rescanAll } = useLibraryStore();
  const { playMedia } = usePlayerStore();
  const { language, setActiveNav, showToast } = useUIStore();
  const t = getTranslations(language);

  const stats = useMemo(() => {
    let audio = 0;
    let video = 0;
    let stream = 0;
    let totalMs = 0;
    for (const i of items) {
      if (i.mediaType === 'audio') audio++;
      else if (i.mediaType === 'video') video++;
      else stream++;
      totalMs += i.durationMs || 0;
    }
    return { audio, video, stream, totalMs };
  }, [items]);

  const continueWatching = useMemo(
    () =>
      items
        .filter((i) => i.mediaType === 'video' && i.resumePositionMs > 3000 && !i.completed)
        .sort((a, b) => (b.lastPlayedAt ?? 0) - (a.lastPlayedAt ?? 0))
        .slice(0, 8),
    [items],
  );

  const recentlyPlayed = useMemo(
    () =>
      items
        .filter((i) => (i.lastPlayedAt ?? 0) > 0)
        .sort((a, b) => (b.lastPlayedAt ?? 0) - (a.lastPlayedAt ?? 0))
        .slice(0, 10),
    [items],
  );

  const recentlyAdded = useMemo(
    () => [...items].sort((a, b) => b.addedAt - a.addedAt).slice(0, 12),
    [items],
  );

  const handleAddFolder = async () => {
    const picked = await tauriApi.pickFolder();
    if (!picked) return;
    try {
      await addFolder(picked, 'mixed');
      showToast(`${t.titlebar.scanningFolder}: ${picked}`, 'success');
    } catch (e) {
      showToast(String(e), 'error');
    }
  };

  const handleOpenFile = async () => {
    const paths = await tauriApi.pickMediaFiles();
    if (paths.length === 0) return;
    try {
      const imported = await importFiles(paths);
      if (imported.length > 0) {
        await playMedia(imported[0], imported);
      }
    } catch (e) {
      showToast(String(e), 'error');
    }
  };

  return (
    <div className="h-full space-y-7 overflow-y-auto px-6 pt-6 pb-32">
      {/* Hero Aurora Spotlight Banner */}
      <section className="aurora-card relative overflow-hidden rounded-3xl p-6 sm:p-8">
        <div
          className="pointer-events-none absolute -top-24 -right-24 h-72 w-72 rounded-full blur-[90px]"
          style={{
            background:
              'radial-gradient(circle, rgba(var(--aurora-1) / 0.38) 0%, rgba(var(--aurora-3) / 0.22) 55%, transparent 75%)',
          }}
        />
        <div className="relative z-10 flex flex-col justify-between gap-6 lg:flex-row lg:items-center">
          <div className="max-w-2xl">
            <div className="mb-3 inline-flex items-center gap-1.5 rounded-full border border-white/15 bg-white/8 px-3 py-1 text-[11px] font-medium text-cyan-200">
              <Sparkles size={12} />
              MinPlayer • Aurora Frosted Glass
            </div>
            <h1 className="font-display text-3xl font-extrabold tracking-tight text-white sm:text-4xl">
              {t.home.welcome}
            </h1>
            <p className="mt-2 text-sm text-slate-300/90">{t.home.subtitle}</p>

            <div className="mt-5 flex flex-wrap items-center gap-2.5">
              <button
                onClick={handleAddFolder}
                className="aurora-btn-primary flex items-center gap-2 rounded-xl px-4 py-2.5 text-xs"
              >
                <FolderPlus size={15} />
                {t.home.addMediaFolder}
              </button>
              <button
                onClick={handleOpenFile}
                className="aurora-pill flex items-center gap-2 rounded-xl px-4 py-2.5 text-xs font-medium text-white"
              >
                <Upload size={15} />
                {t.home.openLocalFile}
              </button>
              <button
                onClick={() => setActiveNav('streams')}
                className="aurora-pill flex items-center gap-2 rounded-xl px-4 py-2.5 text-xs font-medium text-slate-200"
              >
                <Radio size={15} />
                {t.home.addStream}
              </button>
              {items.length > 0 && (
                <button
                  onClick={() => {
                    void rescanAll()
                      .then((n) =>
                        showToast(`${t.home.rescanDone} (+${n} ${t.home.filesUpdated})`, 'success'),
                      )
                      .catch((e) => showToast(String(e), 'error'));
                  }}
                  className="aurora-pill flex items-center gap-1.5 rounded-xl px-3.5 py-2.5 text-xs text-slate-300"
                >
                  <RefreshCw size={14} />
                  {t.home.scanFolders}
                </button>
              )}
            </div>
          </div>

          {/* Glass Metric Tiles */}
          <div className="grid grid-cols-2 gap-3 sm:grid-cols-4 lg:grid-cols-2">
            {[
              { label: t.home.tracks, value: stats.audio, icon: Music2, color: 'text-teal-300' },
              { label: t.home.movies, value: stats.video, icon: Film, color: 'text-sky-300' },
              { label: t.home.streams, value: stats.stream, icon: Radio, color: 'text-indigo-300' },
              {
                label: t.home.totalTime,
                value: formatLongDuration(stats.totalMs, language),
                icon: Clock,
                color: 'text-amber-300',
              },
            ].map((m) => (
              <div
                key={m.label}
                className="rounded-2xl border border-white/10 bg-white/[0.04] px-4 py-3 backdrop-blur-md"
              >
                <m.icon size={15} className={m.color} />
                <div className="font-mono-num mt-1.5 text-lg font-bold text-white">{m.value}</div>
                <div className="text-[11px] text-slate-400">{m.label}</div>
              </div>
            ))}
          </div>
        </div>
      </section>

      {/* Empty Library Onboarding */}
      {items.length === 0 && (
        <section className="aurora-card rounded-3xl p-8 text-center">
          <h2 className="font-display text-xl font-bold text-white">{t.home.emptyLibraryTitle}</h2>
          <p className="mx-auto mt-2 max-w-xl text-xs leading-relaxed text-slate-300">
            {t.home.emptyLibraryDesc}
          </p>
          <div className="mt-5 flex flex-wrap justify-center gap-3">
            <button
              onClick={handleAddFolder}
              className="aurora-btn-primary rounded-xl px-5 py-2.5 text-xs"
            >
              {t.home.addMediaFolder}
            </button>
            <button
              onClick={() => setActiveNav('streams')}
              className="aurora-pill rounded-xl px-5 py-2.5 text-xs font-medium text-cyan-200"
            >
              {t.home.tryFreeStreams}
            </button>
          </div>
        </section>
      )}

      {/* Continue Watching Rail */}
      {continueWatching.length > 0 && (
        <section className="space-y-3">
          <div className="flex items-center justify-between">
            <h2 className="font-display text-lg font-bold text-white">
              {t.home.continueWatching}
            </h2>
            <button
              onClick={() => setActiveNav('cinema')}
              className="text-xs text-cyan-300 hover:underline"
            >
              {t.common.viewAll}
            </button>
          </div>
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4">
            {continueWatching.map((v) => {
              const pct =
                v.durationMs > 0 ? Math.min(100, (v.resumePositionMs / v.durationMs) * 100) : 0;
              return (
                <div
                  key={v.id}
                  onClick={() => void playMedia(v, continueWatching)}
                  className="aurora-card aurora-card-interactive group cursor-pointer overflow-hidden rounded-2xl p-2.5"
                >
                  <div className="relative aspect-video overflow-hidden rounded-xl">
                    <ArtworkThumb item={v} className="h-full w-full" iconSize={28} />
                    <div className="absolute inset-0 flex items-center justify-center bg-black/35 opacity-0 transition group-hover:opacity-100">
                      <div className="aurora-btn-primary flex h-11 w-11 items-center justify-center rounded-full">
                        <Play size={18} fill="currentColor" className="ml-0.5" />
                      </div>
                    </div>
                    <div className="absolute inset-x-0 bottom-0 h-1 bg-white/15">
                      <div
                        className="h-full"
                        style={{
                          width: `${pct}%`,
                          background: 'linear-gradient(90deg, rgb(var(--aurora-1)), rgb(var(--aurora-2)))',
                        }}
                      />
                    </div>
                  </div>
                  <div className="mt-2.5">
                    <h3 className="truncate text-sm font-semibold text-white">{v.title}</h3>
                    <p className="font-mono-num mt-0.5 text-[11px] text-cyan-200/80">
                      {t.cinema.resumeFrom} {formatMs(v.resumePositionMs)} / {formatMs(v.durationMs)}
                    </p>
                  </div>
                </div>
              );
            })}
          </div>
        </section>
      )}

      {/* Recently Played */}
      {recentlyPlayed.length > 0 && (
        <section className="space-y-3">
          <h2 className="font-display text-lg font-bold text-white">{t.home.recentlyPlayed}</h2>
          <div className="grid grid-cols-2 gap-4 sm:grid-cols-3 md:grid-cols-4 xl:grid-cols-5">
            {recentlyPlayed.map((item) => (
              <div
                key={item.id}
                onClick={() => void playMedia(item, recentlyPlayed)}
                className="aurora-card aurora-card-interactive group cursor-pointer rounded-2xl p-3"
              >
                <div className="relative aspect-square overflow-hidden rounded-xl">
                  <ArtworkThumb item={item} className="h-full w-full" iconSize={30} />
                  <div className="aurora-btn-primary absolute right-2 bottom-2 flex h-9 w-9 translate-y-2 items-center justify-center rounded-full opacity-0 transition group-hover:translate-y-0 group-hover:opacity-100">
                    <Play size={15} fill="currentColor" className="ml-0.5" />
                  </div>
                </div>
                <div className="mt-2.5 truncate text-sm font-semibold text-white">{item.title}</div>
                <div className="truncate text-xs text-slate-400">
                  {item.artist || item.seriesName || item.mediaType}
                </div>
              </div>
            ))}
          </div>
        </section>
      )}

      {/* Recently Added */}
      {recentlyAdded.length > 0 && (
        <section className="space-y-3">
          <h2 className="font-display text-lg font-bold text-white">{t.home.recentlyAdded}</h2>
          <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2 xl:grid-cols-3">
            {recentlyAdded.map((item) => (
              <button
                key={item.id}
                onClick={() => void playMedia(item, recentlyAdded)}
                className="aurora-card aurora-card-interactive flex items-center gap-3 rounded-2xl p-2.5 text-left"
              >
                <ArtworkThumb item={item} className="h-12 w-12 shrink-0" iconSize={18} rounded="rounded-xl" />
                <div className="min-w-0 flex-1">
                  <div className="truncate text-sm font-semibold text-white">{item.title}</div>
                  <div className="truncate text-xs text-slate-400">
                    {item.artist || item.album || item.container?.toUpperCase() || 'Media'}
                  </div>
                </div>
                <span className="font-mono-num pr-2 text-xs text-slate-400">
                  {item.durationMs > 0 ? formatMs(item.durationMs) : 'LIVE'}
                </span>
              </button>
            ))}
          </div>
        </section>
      )}
    </div>
  );
}
