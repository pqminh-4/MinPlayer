import { useEffect } from 'react';
import { BarChart3, Clock, Disc3, Flame, History, Play, Tag } from 'lucide-react';
import { useLibraryStore } from '@/store/useLibraryStore';
import { usePlayerStore } from '@/store/usePlayerStore';
import { useUIStore } from '@/store/useUIStore';
import { ArtworkThumb } from '@/components/common/ArtworkThumb';
import { formatLongDuration } from '@/lib/format';
import { getTranslations } from '@/i18n/translations';

export function InsightsPage() {
  const { insights, history, refreshInsights } = useLibraryStore();
  const { playMedia } = usePlayerStore();
  const { language } = useUIStore();
  const t = getTranslations(language);
  const locale = language === 'vi' ? 'vi-VN' : 'en-US';

  useEffect(() => {
    void refreshInsights();
  }, [refreshInsights]);

  const maxArtistPlays = Math.max(1, ...(insights?.topArtists.map((a) => a.plays) ?? [1]));
  const maxGenreCount = Math.max(1, ...(insights?.topGenres.map((g) => g.count) ?? [1]));
  const maxDayPlays = Math.max(1, ...(insights?.recentActivity.map((d) => d.plays) ?? [1]));

  return (
    <div className="h-full space-y-6 overflow-y-auto px-7 pt-6 pb-32">
      <div>
        <h1 className="font-display text-2xl font-semibold tracking-tight text-[var(--text-primary)]">
          {t.insights.title}
        </h1>
        <p className="mt-0.5 text-xs text-[var(--text-secondary)]">{t.insights.privacyNote}</p>
      </div>

      {/* KPI Cards */}
      <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
        <div className="studio-card rounded-xl p-4">
          <div className="flex items-center gap-2 text-xs text-[var(--text-secondary)]">
            <Flame size={14} className="text-[var(--text-muted)]" />
            {t.insights.totalPlays}
          </div>
          <div className="font-mono-num mt-2 text-2xl font-semibold text-[var(--text-primary)]">
            {insights?.totalPlays ?? 0}
          </div>
        </div>
        <div className="studio-card rounded-xl p-4">
          <div className="flex items-center gap-2 text-xs text-[var(--text-secondary)]">
            <Clock size={14} className="text-[var(--text-muted)]" />
            {t.insights.totalListenTime}
          </div>
          <div className="font-mono-num mt-2 text-2xl font-semibold text-[var(--text-primary)]">
            {formatLongDuration(insights?.totalDurationMs ?? 0, language)}
          </div>
        </div>
        <div className="studio-card rounded-xl p-4">
          <div className="flex items-center gap-2 text-xs text-[var(--text-secondary)]">
            <Disc3 size={14} className="text-[var(--text-muted)]" />
            {t.insights.librarySize}
          </div>
          <div className="font-mono-num mt-2 text-2xl font-semibold text-[var(--text-primary)]">
            {(insights?.totalAudioCount ?? 0) +
              (insights?.totalVideoCount ?? 0) +
              (insights?.totalStreamCount ?? 0)}
          </div>
        </div>
      </div>

      {/* Activity, Top Artists & Top Genres */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-3">
        <div className="studio-card rounded-xl p-5">
          <div className="mb-4 flex items-center gap-2 text-[13px] font-semibold text-[var(--text-primary)]">
            <BarChart3 size={15} className="text-[var(--accent)]" />
            {t.insights.activity14Days}
          </div>
          {insights && insights.recentActivity.length > 0 ? (
            <div className="flex h-40 items-end gap-1.5 pt-4">
              {insights.recentActivity.map((d) => (
                <div key={d.day} className="flex flex-1 flex-col items-center gap-1.5">
                  <span className="font-mono-num text-[10px] text-[var(--text-secondary)]">
                    {d.plays}
                  </span>
                  <div
                    className="w-full max-w-[22px] rounded-t-md bg-[var(--accent-solid)] transition-all"
                    style={{ height: `${Math.max(8, (d.plays / maxDayPlays) * 112)}px` }}
                  />
                  <span className="font-mono-num text-[9px] text-[var(--text-muted)]">
                    {d.day.slice(5)}
                  </span>
                </div>
              ))}
            </div>
          ) : (
            <div className="flex h-36 items-center justify-center text-center text-xs text-[var(--text-muted)]">
              {t.insights.noActivityYet}
            </div>
          )}
        </div>

        <div className="studio-card rounded-xl p-5">
          <div className="mb-4 text-[13px] font-semibold text-[var(--text-primary)]">
            {t.insights.topArtists}
          </div>
          {insights && insights.topArtists.length > 0 ? (
            <div className="space-y-3">
              {insights.topArtists.map((art) => {
                const artistLabel = art.name || t.music.unknownArtist;
                return (
                  <div key={artistLabel} className="space-y-1">
                    <div className="flex items-center justify-between text-xs">
                      <span className="truncate font-medium text-[var(--text-primary)]">{artistLabel}</span>
                      <span className="font-mono-num text-[var(--text-muted)]">
                        {art.plays} {t.common.plays}
                      </span>
                    </div>
                    <div className="h-1.5 overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                      <div
                        className="h-full rounded-full bg-[var(--accent-solid)]"
                        style={{ width: `${(art.plays / maxArtistPlays) * 100}%` }}
                      />
                    </div>
                  </div>
                );
              })}
            </div>
          ) : (
            <div className="flex h-36 items-center justify-center text-xs text-[var(--text-muted)]">
              {t.insights.noArtistData}
            </div>
          )}
        </div>

        <div className="studio-card rounded-xl p-5">
          <div className="mb-4 flex items-center gap-2 text-[13px] font-semibold text-[var(--text-primary)]">
            <Tag size={14} className="text-[var(--text-muted)]" />
            {t.insights.topGenres}
          </div>
          {insights && insights.topGenres.length > 0 ? (
            <div className="space-y-3">
              {insights.topGenres.map((genre) => {
                const label = genre.name || t.common.other;
                return (
                  <div key={label} className="space-y-1">
                    <div className="flex items-center justify-between text-xs">
                      <span className="truncate font-medium text-[var(--text-primary)]">{label}</span>
                      <span className="font-mono-num text-[var(--text-muted)]">
                        {genre.count} {t.common.items}
                      </span>
                    </div>
                    <div className="h-1.5 overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                      <div
                        className="h-full rounded-full bg-[var(--text-secondary)]"
                        style={{ width: `${(genre.count / maxGenreCount) * 100}%` }}
                      />
                    </div>
                  </div>
                );
              })}
            </div>
          ) : (
            <div className="flex h-36 items-center justify-center text-xs text-[var(--text-muted)]">
              {t.insights.noGenreData}
            </div>
          )}
        </div>
      </div>

      {/* Recent Playback History */}
      <div className="studio-card rounded-xl p-5">
        <div className="mb-3 flex items-center gap-2 text-[13px] font-semibold text-[var(--text-primary)]">
          <History size={15} className="text-[var(--text-muted)]" />
          {t.insights.recentHistory}
        </div>
        {history.length === 0 ? (
          <p className="text-xs text-[var(--text-muted)]">{t.insights.noHistoryYet}</p>
        ) : (
          <div className="space-y-0.5">
            {history.slice(0, 25).map((h) => (
              <div
                key={h.id}
                className="flex items-center justify-between gap-3 rounded-lg px-2.5 py-2 hover:bg-[var(--bg-subtle)]"
              >
                <div className="flex min-w-0 items-center gap-3">
                  <ArtworkThumb item={h.item} className="h-9 w-9 shrink-0" iconSize={15} rounded="rounded-md" />
                  <div className="min-w-0">
                    <div className="truncate text-xs font-medium text-[var(--text-primary)]">
                      {h.item?.title || h.mediaId}
                    </div>
                    <div className="text-[11px] text-[var(--text-muted)]">
                      {new Date(h.playedAt).toLocaleString(locale)}
                    </div>
                  </div>
                </div>
                {h.item && (
                  <button
                    onClick={() => void playMedia(h.item!)}
                    className="studio-btn-secondary flex h-7 w-7 items-center justify-center rounded-md"
                  >
                    <Play size={12} fill="currentColor" className="ml-0.5" />
                  </button>
                )}
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
