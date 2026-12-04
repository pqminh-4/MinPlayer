import {
  BarChart3,
  ChevronLeft,
  ChevronRight,
  Film,
  Home,
  ListMusic,
  Loader2,
  Music2,
  Radio,
  Settings,
} from 'lucide-react';
import type { NavSection } from '@/types/media';
import { useUIStore } from '@/store/useUIStore';
import { useLibraryStore } from '@/store/useLibraryStore';
import { getTranslations } from '@/i18n/translations';

export function Sidebar() {
  const { activeNav, setActiveNav, openPlaylistInPage, sidebarCollapsed, toggleSidebar, language } =
    useUIStore();
  const { items, playlists, scanProgress } = useLibraryStore();
  const t = getTranslations(language);

  const audioCount = items.filter((i) => i.mediaType === 'audio').length;
  const videoCount = items.filter((i) => i.mediaType === 'video').length;
  const streamCount = items.filter((i) => i.mediaType === 'stream').length;

  const navItems: {
    id: NavSection;
    label: string;
    icon: typeof Home;
    badge?: number;
  }[] = [
    { id: 'home', label: t.nav.home, icon: Home },
    { id: 'music', label: t.nav.music, icon: Music2, badge: audioCount },
    { id: 'cinema', label: t.nav.cinema, icon: Film, badge: videoCount },
    { id: 'streams', label: t.nav.streams, icon: Radio, badge: streamCount },
    { id: 'playlists', label: t.nav.playlists, icon: ListMusic, badge: playlists.length },
    { id: 'insights', label: t.nav.insights, icon: BarChart3 },
    { id: 'settings', label: t.nav.settings, icon: Settings },
  ];

  return (
    <aside
      className={`aurora-shell relative z-20 flex shrink-0 flex-col border-r transition-all duration-300 ${
        sidebarCollapsed ? 'w-[72px]' : 'w-60'
      }`}
    >
      <div className="flex items-center justify-between px-3 pt-3 pb-2">
        {!sidebarCollapsed && (
          <span className="px-2 text-[11px] font-semibold tracking-widest text-slate-400 uppercase">
            {t.common.explore}
          </span>
        )}
        <button
          onClick={toggleSidebar}
          className="ml-auto flex h-7 w-7 items-center justify-center rounded-lg text-slate-400 transition hover:bg-white/10 hover:text-white"
        >
          {sidebarCollapsed ? <ChevronRight size={15} /> : <ChevronLeft size={15} />}
        </button>
      </div>

      <nav className="flex flex-col gap-1 px-2.5">
        {navItems.map(({ id, label, icon: Icon, badge }) => {
          const active = activeNav === id;
          return (
            <button
              key={id}
              onClick={() => setActiveNav(id)}
              title={sidebarCollapsed ? label : undefined}
              className={`group flex items-center gap-3 rounded-xl px-3 py-2.5 text-sm font-medium transition-all ${
                active
                  ? 'aurora-active-nav text-white'
                  : 'border border-transparent text-slate-300/85 hover:bg-white/[0.06] hover:text-white'
              }`}
            >
              <Icon
                size={18}
                className={
                  active
                    ? 'shrink-0 text-[rgb(var(--aurora-1))]'
                    : 'shrink-0 text-slate-400 group-hover:text-slate-100'
                }
              />
              {!sidebarCollapsed && (
                <>
                  <span className="truncate">{label}</span>
                  {badge !== undefined && badge > 0 && (
                    <span className="font-mono-num ml-auto rounded-full bg-white/8 px-2 py-0.5 text-[10px] text-slate-300">
                      {badge}
                    </span>
                  )}
                </>
              )}
            </button>
          );
        })}
      </nav>

      {/* Quick User Playlists */}
      {!sidebarCollapsed && playlists.length > 0 && (
        <div className="mt-5 flex-1 overflow-y-auto px-3">
          <div className="mb-2 px-2 text-[11px] font-semibold tracking-widest text-slate-400 uppercase">
            {t.playlists.userSection}
          </div>
          <div className="flex flex-col gap-0.5">
            {playlists.slice(0, 8).map((pl) => (
              <button
                key={pl.id}
                onClick={() => openPlaylistInPage(pl.id)}
                className="flex items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-xs text-slate-300 transition hover:bg-white/[0.06] hover:text-white"
              >
                <span className="truncate">{pl.name}</span>
                <span className="font-mono-num ml-2 text-[10px] text-slate-500">
                  {pl.itemIds.length}
                </span>
              </button>
            ))}
          </div>
        </div>
      )}

      {/* Live Library Scan Progress Pill */}
      {scanProgress && !scanProgress.done && (
        <div className="mx-2.5 mb-24 mt-auto rounded-xl border border-cyan-400/25 bg-cyan-500/10 p-2.5 text-xs text-cyan-100 backdrop-blur-md">
          <div className="flex items-center gap-2 font-medium">
            <Loader2 size={14} className="shrink-0 animate-spin text-cyan-300" />
            {!sidebarCollapsed && (
              <span className="truncate">
                {t.common.scanningFiles} {scanProgress.scannedFiles} {t.common.filesLabel} (+{scanProgress.addedOrUpdated})
              </span>
            )}
          </div>
          {!sidebarCollapsed && scanProgress.currentFile && (
            <p className="mt-1 truncate text-[10px] text-cyan-200/75">
              {scanProgress.currentFile}
            </p>
          )}
        </div>
      )}
    </aside>
  );
}
