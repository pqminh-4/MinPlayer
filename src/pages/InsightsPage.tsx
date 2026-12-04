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
    <div className="h-full space-y-6 overflow-y-auto px-6 pt-6 pb-32">
      <div>
        <h1 className="font-display text-2xl font-bold text-white">{t.insights.title}</h1>
        <p className="mt-0.5 text-xs text-slate-400">{t.insights.privacyNote}</p>
      </div>

      {/* KPI Cards */}
      <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
        <div className="aurora-card rounded-2xl p-5">
          <div className="flex items-center gap-2 text-xs text-slate-400">
            <Flame size={15} className="text-amber-300" />
            {t.insights.totalPlays}
          </div>
          <div className="font-mono-num mt-2 text-3xl font-bold text-white">
            {insights?.totalPlays ?? 0}
          </div>
        </div>
        <div className="aurora-card rounded-2xl p-5">
          <div className="flex items-center gap-2 text-xs text-slate-400">
            <Clock size={15} className="text-cyan-300" />
            {t.insights.totalListenTime}
          </div>
          <div className="font-mono-num mt-2 text-3xl font-bold text-white">
            {formatLongDuration(insights?.totalDurationMs ?? 0, language)}
          </div>
        </div>
        <div className="aurora-card rounded-2xl p-5">
          <div className="flex items-center gap-2 text-xs text-slate-400">
            <Disc3 size={15} className="text-indigo-300" />
            {t.insights.librarySize}
          </div>
          <div className="font-mono-num mt-2 text-3xl font-bold text-white">
            {(insights?.totalAudioCount ?? 0) +
              (insights?.totalVideoCount ?? 0) +
              (insights?.totalStreamCount ?? 0)}
          </div>
        </div>
      </div>

      {/* Activity, Top Artists & Top Genres */}
      <div className="grid grid-cols-1 gap-5 lg:grid-cols-3">
        <div className="aurora-card rounded-2xl p-5">
          <div className="mb-4 flex items-center gap-2 text-sm font-semibold text-white">
            <BarChart3 size={16} className="text-[rgb(var(--aurora-1))]" />
            {t.insights.activity14Days}
          </div>
          {insights && insights.recentActivity.length > 0 ? (
            <div className="flex h-44 items-end gap-2 pt-4">
              {insights.recentActivity.map((d) => (
                <div key={d.day} className="flex flex-1 flex-col items-center gap-1.5">
                  <span className="font-mono-num text-[10px] text-cyan-200">{d.plays}</span>
                  <div
                    className="w-full max-w-[28px] rounded-t-lg transition-all"
                    style={{
                      height: `${Math.max(10, (d.plays / maxDayPlays) * 120)}px`,
                      background:
                        'linear-gradient(180deg, rgb(var(--aurora-1)), rgb(var(--aurora-3)))',
                    }}
                  />
                  <span className="font-mono-num text-[9px] text-slate-400">{d.day.slice(5)}</span>
                </div>
              ))}
            </div>
          ) : (
            <div className="flex h-40 items-center justify-center text-center text-xs text-slate-400">
              {t.insights.noActivityYet}
            </div>
          )}
        </div>

        <div className="aurora-card rounded-2xl p-5">
          <div className="mb-4 text-sm font-semibold text-white">{t.insights.topArtists}</div>
          {insights && insights.topArtists.length > 0 ? (
            <div className="space-y-3">
              {insights.topArtists.map((art) => (
                <div key={art.name} className="space-y-1">
                  <div className="flex items-center justify-between text-xs">
                    <span className="truncate font-medium text-slate-200">{art.name}</span>
                    <span className="font-mono-num text-cyan-200">
                      {art.plays} {t.common.plays}
                    </span>
                  </div>
                  <div className="h-2 overflow-hidden rounded-full bg-white/8">
                    <div
                      className="h-full rounded-full"
                      style={{
                        width: `${(art.plays / maxArtistPlays) * 100}%`,
                        background:
                          'linear-gradient(90deg, rgb(var(--aurora-1)), rgb(var(--aurora-2)))',
                      }}
                    />
                  </div>
                </div>
              ))}
            </div>
          ) : (
            <div className="flex h-40 items-center justify-center text-xs text-slate-400">
              {t.insights.noArtistData}
            </div>
          )}
        </div>

        <div className="aurora-card rounded-2xl p-5">
          <div className="mb-4 flex items-center gap-2 text-sm font-semibold text-white">
            <Tag size={15} className="text-[rgb(var(--aurora-3))]" />
            {t.insights.topGenres}
          </div>
          {insights && insights.topGenres.length > 0 ? (
            <div className="space-y-3">
              {insights.topGenres.map((genre) => {
                const label = genre.name || t.common.other;
                return (
                  <div key={label} className="space-y-1">
                    <div className="flex items-center justify-between text-xs">
                      <span className="truncate font-medium text-slate-200">{label}</span>
                      <span className="font-mono-num text-indigo-200">
                        {genre.count} {t.common.items}
                      </span>
                    </div>
                    <div className="h-2 overflow-hidden rounded-full bg-white/8">
                      <div
                        className="h-full rounded-full"
                        style={{
                          width: `${(genre.count / maxGenreCount) * 100}%`,
                          background:
                            'linear-gradient(90deg, rgb(var(--aurora-2)), rgb(var(--aurora-3)))',
                        }}
                      />
                    </div>
                  </div>
                );
              })}
            </div>
          ) : (
            <div className="flex h-40 items-center justify-center text-xs text-slate-400">
              {t.insights.noGenreData}
            </div>
          )}
        </div>
      </div>

      {/* Recent Playback History */}
      <div className="aurora-card rounded-2xl p-5">
        <div className="mb-4 flex items-center gap-2 text-sm font-semibold text-white">
          <History size={16} className="text-[rgb(var(--aurora-2))]" />
          {t.insights.recentHistory}
        </div>
        {history.length === 0 ? (
          <p className="text-xs text-slate-400">{t.insights.noHistoryYet}</p>
        ) : (
          <div className="space-y-1.5">
            {history.slice(0, 25).map((h) => (
              <div
                key={h.id}
                className="flex items-center justify-between gap-3 rounded-xl px-3 py-2 hover:bg-white/[0.05]"
              >
                <div className="flex min-w-0 items-center gap-3">
                  <ArtworkThumb item={h.item} className="h-9 w-9 shrink-0" iconSize={15} rounded="rounded-lg" />
                  <div className="min-w-0">
                    <div className="truncate text-xs font-medium text-white">
                      {h.item?.title || h.mediaId}
                    </div>
                    <div className="text-[11px] text-slate-400">
                      {new Date(h.playedAt).toLocaleString(locale)}
                    </div>
                  </div>
                </div>
                {h.item && (
                  <button
                    onClick={() => void playMedia(h.item!)}
                    className="aurora-pill flex h-8 w-8 items-center justify-center rounded-lg text-slate-200 hover:text-white"
                  >
                    <Play size={13} fill="currentColor" className="ml-0.5" />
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
