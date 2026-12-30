import { useMemo } from 'react';
import {
  Clock,
  Film,
  FolderPlus,
  Music2,
  Play,
  Radio,
  RefreshCw,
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

  const formatMediaTypeLabel = (mt: 'audio' | 'video' | 'stream') =>
    mt === 'audio'
      ? t.common.mediaTypeAudio
      : mt === 'video'
        ? t.common.mediaTypeVideo
        : t.common.mediaTypeStream;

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
    <div className="h-full space-y-8 overflow-y-auto px-7 pt-7 pb-32">
      {/* Calm Editorial Header + Action Strip */}
      <section className="flex flex-col justify-between gap-5 border-b border-[var(--border-subtle)] pb-6 lg:flex-row lg:items-end">
        <div className="max-w-xl">
          <h1 className="font-display text-2xl font-semibold tracking-tight text-[var(--text-primary)] sm:text-[28px]">
            {t.home.welcome}
          </h1>
          <p className="mt-1.5 text-[13px] leading-relaxed text-[var(--text-secondary)]">
            {t.home.subtitle}
          </p>

          <div className="mt-4 flex flex-wrap items-center gap-2">
            <button
              onClick={handleAddFolder}
              className="studio-btn-primary flex h-8 items-center gap-1.5 rounded-lg px-3.5 text-xs"
            >
              <FolderPlus size={14} />
              {t.home.addMediaFolder}
            </button>
            <button
              onClick={handleOpenFile}
              className="studio-btn-secondary flex h-8 items-center gap-1.5 rounded-lg px-3 text-xs"
            >
              <Upload size={14} />
              {t.home.openLocalFile}
            </button>
            <button
              onClick={() => setActiveNav('streams')}
              className="studio-btn-secondary flex h-8 items-center gap-1.5 rounded-lg px-3 text-xs"
            >
              <Radio size={14} />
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
                className="studio-btn-ghost flex h-8 items-center gap-1.5 rounded-lg px-2.5 text-xs"
              >
                <RefreshCw size={13} />
                {t.home.scanFolders}
              </button>
            )}
          </div>
        </div>

        {/* Clean Hairline Metric Strip with macOS Semantic Icon Tones */}
        <div className="grid shrink-0 grid-cols-2 gap-2.5 sm:grid-cols-4">
          {[
            { label: t.home.tracks, value: stats.audio, icon: Music2, tone: 'var(--tone-teal)' },
            { label: t.home.movies, value: stats.video, icon: Film, tone: 'var(--tone-sapphire)' },
            { label: t.home.streams, value: stats.stream, icon: Radio, tone: 'var(--tone-amber)' },
            { label: t.home.totalTime, value: formatLongDuration(stats.totalMs, language), icon: Clock, tone: 'var(--tone-emerald)' },
          ].map((m) => (
            <div
              key={m.label}
              className="studio-card min-w-[116px] rounded-xl px-3 py-2.5"
            >
              <div className="flex items-center gap-1.5 text-[11px] whitespace-nowrap text-[var(--text-muted)]">
                <m.icon size={12} className="shrink-0" style={{ color: m.tone }} />
                <span>{m.label}</span>
              </div>
              <div className="font-mono-num mt-1 text-base font-semibold text-[var(--text-primary)]">
                {m.value}
              </div>
            </div>
          ))}
        </div>
      </section>

      {/* Empty Library Onboarding */}
      {items.length === 0 && (
        <section className="studio-card rounded-2xl p-10 text-center">
          <div
            className="mx-auto mb-3.5 flex h-12 w-12 items-center justify-center rounded-xl border"
            style={{
              backgroundColor: 'var(--accent-soft)',
              borderColor: 'var(--accent-border)',
              color: 'var(--accent)',
            }}
          >
            <Music2 size={22} strokeWidth={1.75} />
          </div>
          <h2 className="font-display text-lg font-semibold text-[var(--text-primary)]">
            {t.home.emptyLibraryTitle}
          </h2>
          <p className="mx-auto mt-1.5 max-w-md text-xs leading-relaxed text-[var(--text-secondary)]">
            {t.home.emptyLibraryDesc}
          </p>
          <div className="mt-5 flex flex-wrap justify-center gap-2.5">
            <button
              onClick={handleAddFolder}
              className="studio-btn-primary h-9 rounded-lg px-4 text-xs"
            >
              {t.home.addMediaFolder}
            </button>
            <button
              onClick={() => setActiveNav('streams')}
              className="studio-btn-secondary h-9 rounded-lg px-4 text-xs"
            >
              {t.home.tryFreeStreams}
            </button>
          </div>
        </section>
      )}

      {/* Continue Watching */}
      {continueWatching.length > 0 && (
        <section className="space-y-3.5">
          <div className="flex items-center justify-between">
            <h2 className="font-display text-base font-semibold text-[var(--text-primary)]">
              {t.home.continueWatching}
            </h2>
            <button
              onClick={() => setActiveNav('cinema')}
              className="text-xs font-medium text-[var(--accent)] hover:underline"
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
                  role="button"
                  tabIndex={0}
                  onClick={() => void playMedia(v, continueWatching)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' || e.key === ' ') {
                      e.preventDefault();
                      void playMedia(v, continueWatching);
                    }
                  }}
                  className="studio-card studio-card-interactive group cursor-pointer overflow-hidden rounded-xl p-2"
                >
                  <div className="relative aspect-video overflow-hidden rounded-lg">
                    <ArtworkThumb item={v} className="h-full w-full" iconSize={26} rounded="rounded-lg" />
                    <div className="absolute inset-0 flex items-center justify-center bg-black/35 opacity-0 transition group-hover:opacity-100">
                      <div className="studio-btn-primary flex h-10 w-10 items-center justify-center rounded-full">
                        <Play size={16} fill="currentColor" className="ml-0.5" />
                      </div>
                    </div>
                    <div className="absolute inset-x-0 bottom-0 h-[3px] bg-black/45">
                      <div className="h-full bg-[var(--accent-solid)]" style={{ width: `${pct}%` }} />
                    </div>
                  </div>
                  <div className="px-1 pt-2 pb-0.5">
                    <h3 className="truncate text-[13px] font-medium text-[var(--text-primary)]">
                      {v.title}
                    </h3>
                    <p className="font-mono-num mt-0.5 text-[11px] text-[var(--text-muted)]">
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
        <section className="space-y-3.5">
          <h2 className="font-display text-base font-semibold text-[var(--text-primary)]">
            {t.home.recentlyPlayed}
          </h2>
          <div className="grid grid-cols-2 gap-4 sm:grid-cols-3 md:grid-cols-4 xl:grid-cols-5">
            {recentlyPlayed.map((item) => (
              <div
                key={item.id}
                role="button"
                tabIndex={0}
                onClick={() => void playMedia(item, recentlyPlayed)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    void playMedia(item, recentlyPlayed);
                  }
                }}
                className="studio-card studio-card-interactive group cursor-pointer rounded-xl p-2.5"
              >
                <div className="relative aspect-square overflow-hidden rounded-lg">
                  <ArtworkThumb item={item} className="h-full w-full" iconSize={28} rounded="rounded-lg" />
                  <div className="studio-btn-primary absolute right-2 bottom-2 flex h-8 w-8 translate-y-1 items-center justify-center rounded-full opacity-0 transition group-hover:translate-y-0 group-hover:opacity-100">
                    <Play size={14} fill="currentColor" className="ml-0.5" />
                  </div>
                </div>
                <div className="mt-2.5 truncate text-[13px] font-medium text-[var(--text-primary)]">
                  {item.title}
                </div>
                <div className="truncate text-xs text-[var(--text-secondary)]">
                  {item.artist || item.seriesName || formatMediaTypeLabel(item.mediaType)}
                </div>
              </div>
            ))}
          </div>
        </section>
      )}

      {/* Recently Added */}
      {recentlyAdded.length > 0 && (
        <section className="space-y-3.5">
          <h2 className="font-display text-base font-semibold text-[var(--text-primary)]">
            {t.home.recentlyAdded}
          </h2>
          <div className="grid grid-cols-1 gap-2 md:grid-cols-2 xl:grid-cols-3">
            {recentlyAdded.map((item) => (
              <button
                key={item.id}
                onClick={() => void playMedia(item, recentlyAdded)}
                className="studio-card studio-card-interactive flex items-center gap-3 rounded-xl p-2 text-left"
              >
                <ArtworkThumb item={item} className="h-11 w-11 shrink-0" iconSize={16} rounded="rounded-lg" />
                <div className="min-w-0 flex-1">
                  <div className="truncate text-[13px] font-medium text-[var(--text-primary)]">
                    {item.title}
                  </div>
                  <div className="truncate text-xs text-[var(--text-secondary)]">
                    {item.artist || item.album || item.container?.toUpperCase() || 'Media'}
                  </div>
                </div>
                <span className="font-mono-num pr-1.5 text-xs text-[var(--text-muted)]">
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
