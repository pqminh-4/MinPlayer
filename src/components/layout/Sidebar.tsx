import { useMemo } from 'react';
import {
  BarChart3,
  Film,
  Home,
  ListMusic,
  Loader2,
  Music2,
  PanelLeftClose,
  PanelLeftOpen,
  Radio,
  Settings,
  Sparkles,
} from 'lucide-react';
import type { NavSection } from '@/types/media';
import { useUIStore } from '@/store/useUIStore';
import { useLibraryStore } from '@/store/useLibraryStore';
import { evaluateSmartPlaylist } from '@/lib/smartPlaylist';
import { getTranslations } from '@/i18n/translations';

export function Sidebar() {
  const { activeNav, setActiveNav, openPlaylistInPage, sidebarCollapsed, toggleSidebar, language } =
    useUIStore();
  const { items, playlists, scanProgress } = useLibraryStore();
  const t = getTranslations(language);

  const { audioCount, videoCount, streamCount } = useMemo(() => {
    let audio = 0;
    let video = 0;
    let stream = 0;
    for (const item of items) {
      if (item.mediaType === 'audio') audio += 1;
      else if (item.mediaType === 'video') video += 1;
      else if (item.mediaType === 'stream') stream += 1;
    }
    return { audioCount: audio, videoCount: video, streamCount: stream };
  }, [items]);

  const sidebarPlaylists = useMemo(
    () =>
      playlists.slice(0, 10).map((pl) => ({
        pl,
        count: pl.isSmart
          ? evaluateSmartPlaylist(pl.smartRule, items).length
          : pl.itemIds.length,
      })),
    [playlists, items],
  );

  const libraryNav: {
    id: NavSection;
    label: string;
    icon: typeof Home;
    tone: string;
    badge?: number;
  }[] = [
    { id: 'home', label: t.nav.home, icon: Home, tone: 'var(--tone-emerald)' },
    { id: 'music', label: t.nav.music, icon: Music2, tone: 'var(--tone-teal)', badge: audioCount },
    { id: 'cinema', label: t.nav.cinema, icon: Film, tone: 'var(--tone-sapphire)', badge: videoCount },
    { id: 'streams', label: t.nav.streams, icon: Radio, tone: 'var(--tone-amber)', badge: streamCount },
  ];

  const collectionNav: {
    id: NavSection;
    label: string;
    icon: typeof Home;
    tone: string;
    badge?: number;
  }[] = [
    { id: 'playlists', label: t.nav.playlists, icon: ListMusic, tone: 'var(--tone-indigo)', badge: playlists.length },
    { id: 'insights', label: t.nav.insights, icon: BarChart3, tone: 'var(--tone-rose)' },
  ];

  const renderItem = ({
    id,
    label,
    icon: Icon,
    tone,
    badge,
  }: {
    id: NavSection;
    label: string;
    icon: typeof Home;
    tone: string;
    badge?: number;
  }) => {
    const active = activeNav === id;
    return (
      <button
        key={id}
        onClick={() => setActiveNav(id)}
        title={sidebarCollapsed ? label : undefined}
        className={`group relative flex h-8.5 items-center gap-2.5 rounded-lg px-2.5 text-[13px] transition-[border-color,color,opacity] ${
          active
            ? 'studio-active-nav'
            : 'border border-transparent text-[var(--text-secondary)] hover:bg-[var(--bg-subtle)] hover:text-[var(--text-primary)]'
        }`}
      >
        {active && (
          <span
            aria-hidden="true"
            className="absolute left-0 top-1.5 bottom-1.5 w-[2.5px] rounded-full"
            style={{ backgroundColor: tone }}
          />
        )}
        <Icon
          size={16}
          strokeWidth={active ? 2 : 1.75}
          style={{ color: tone }}
          className={active ? 'shrink-0' : 'shrink-0 opacity-75 transition-opacity group-hover:opacity-100'}
        />
        {!sidebarCollapsed && (
          <>
            <span className="truncate">{label}</span>
            {badge !== undefined && badge > 0 && (
              <span className="font-mono-num ml-auto text-[11px] text-[var(--text-muted)]">
                {badge}
              </span>
            )}
          </>
        )}
      </button>
    );
  };

  return (
    <aside
      className={`studio-chrome relative z-20 flex shrink-0 flex-col border-r transition-[width] duration-200 ${
        sidebarCollapsed ? 'w-[58px]' : 'w-[216px]'
      }`}
    >
      <div className="flex items-center justify-between px-3 pt-3 pb-1.5">
        {!sidebarCollapsed && (
          <span className="px-1 text-[11px] font-medium text-[var(--text-muted)]">
            {t.common.explore}
          </span>
        )}
        <button
          onClick={toggleSidebar}
          aria-label="Toggle sidebar"
          className="studio-btn-ghost ml-auto flex h-6 w-6 items-center justify-center rounded-md"
        >
          {sidebarCollapsed ? <PanelLeftOpen size={14} /> : <PanelLeftClose size={14} />}
        </button>
      </div>

      <nav className="flex flex-col gap-0.5 px-2">
        {libraryNav.map(renderItem)}
      </nav>

      <div className="mx-3 my-3 h-px bg-[var(--border-subtle)]" />

      <nav className="flex flex-col gap-0.5 px-2">
        {collectionNav.map(renderItem)}
      </nav>

      {/* Quick User Playlists */}
      {!sidebarCollapsed && playlists.length > 0 && (
        <div className="mt-4 flex-1 overflow-y-auto px-2">
          <div className="mb-1.5 px-2.5 text-[11px] font-medium text-[var(--text-muted)]">
            {t.playlists.userSection}
          </div>
          <div className="flex flex-col gap-0.5">
            {sidebarPlaylists.map(({ pl, count }) => (
              <button
                key={pl.id}
                onClick={() => openPlaylistInPage(pl.id)}
                className="flex h-7 items-center justify-between rounded-md px-2.5 text-left text-xs text-[var(--text-secondary)] transition-[color] hover:bg-[var(--bg-subtle)] hover:text-[var(--text-primary)]"
              >
                <span className="flex min-w-0 items-center gap-1.5 truncate">
                  {pl.isSmart && (
                    <Sparkles size={11} className="shrink-0 text-[var(--tone-teal)]" />
                  )}
                  <span className="truncate">{pl.name}</span>
                </span>
                <span className="font-mono-num ml-2 text-[10px] text-[var(--text-muted)]">
                  {count}
                </span>
              </button>
            ))}
          </div>
        </div>
      )}

      {/* Live Library Scan Progress */}
      {scanProgress && !scanProgress.done && (
        <div className="mx-2 mb-2 mt-auto rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5 text-xs">
          <div className="flex items-center gap-2 font-medium text-[var(--text-primary)]">
            <Loader2 size={13} className="shrink-0 animate-spin text-[var(--accent)]" />
            {!sidebarCollapsed && (
              <span className="truncate">
                {t.common.scanningFiles} {scanProgress.scannedFiles} {t.common.filesLabel} (+{scanProgress.addedOrUpdated})
              </span>
            )}
          </div>
          {!sidebarCollapsed && scanProgress.currentFile && (
            <p className="mt-1 truncate text-[10px] text-[var(--text-muted)]">
              {scanProgress.currentFile}
            </p>
          )}
        </div>
      )}

      {/* Bottom Settings Entry */}
      <div className="mt-auto border-t border-[var(--border-subtle)] px-2 pt-2 pb-[92px]">
        {renderItem({ id: 'settings', label: t.nav.settings, icon: Settings, tone: 'var(--text-secondary)' })}
      </div>
    </aside>
  );
}
