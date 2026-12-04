import { useEffect, useState } from 'react';
import {
  ArrowDownToLine,
  Clock,
  FolderPlus,
  Maximize2,
  Minus,
  Palette,
  PictureInPicture2,
  Pin,
  Search,
  Sparkles,
  Upload,
  X,
} from 'lucide-react';
import { useUIStore } from '@/store/useUIStore';
import { usePlayerStore } from '@/store/usePlayerStore';
import { useLibraryStore } from '@/store/useLibraryStore';
import { useUpdaterStore } from '@/store/useUpdaterStore';
import { tauriApi } from '@/lib/tauri';
import { getTranslations } from '@/i18n/translations';
import { AURORA_THEMES } from '@/styles/themes';
import { formatTime } from '@/lib/format';
import { normalizeVersion } from '@/lib/updaterUtils';

export function Titlebar() {
  const {
    language,
    theme,
    setTheme,
    alwaysOnTop,
    toggleAlwaysOnTop,
    setCommandPaletteOpen,
    setSleepTimerOpen,
    showToast,
  } = useUIStore();
  const sleepTimer = usePlayerStore((s) => s.sleepTimer);
  const playMedia = usePlayerStore((s) => s.playMedia);
  const { addFolder, importFiles } = useLibraryStore();
  const {
    status: updateStatus,
    availableUpdate,
    progress: updateProgress,
    setModalOpen: setUpdateModalOpen,
  } = useUpdaterStore();
  const t = getTranslations(language);

  const [sleepRemaining, setSleepRemaining] = useState<string | null>(null);

  useEffect(() => {
    if (!sleepTimer.active) {
      setSleepRemaining(null);
      return;
    }
    const update = () => {
      if (sleepTimer.mode === 'end_of_track') {
        setSleepRemaining('1 Track');
      } else if (sleepTimer.endsAtMs) {
        const sec = Math.max(0, Math.ceil((sleepTimer.endsAtMs - Date.now()) / 1000));
        setSleepRemaining(formatTime(sec));
      }
    };
    update();
    const id = setInterval(update, 1000);
    return () => clearInterval(id);
  }, [sleepTimer]);

  const cycleTheme = () => {
    const idx = AURORA_THEMES.findIndex((x) => x.id === theme);
    const next = AURORA_THEMES[(idx + 1) % AURORA_THEMES.length];
    setTheme(next.id);
    showToast(
      `Aurora Theme: ${language === 'vi' ? next.nameVi : next.nameEn}`,
      'info',
    );
  };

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

  const handleOpenFiles = async () => {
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

  const handleToggleMini = async () => {
    try {
      await tauriApi.toggleMiniPlayer();
      setTimeout(() => usePlayerStore.getState().broadcastMiniSync(), 500);
    } catch (e) {
      showToast(String(e), 'error');
    }
  };

  return (
    <header
      data-tauri-drag-region
      className="aurora-shell relative z-30 flex h-12 shrink-0 items-center justify-between border-b px-3.5"
    >
      {/* Left: Brand & Quick Media Import */}
      <div className="flex items-center gap-3" data-tauri-drag-region>
        <div className="flex items-center gap-2.5" data-tauri-drag-region>
          <div
            className="flex h-7 w-7 items-center justify-center rounded-lg shadow-lg"
            style={{
              background:
                'linear-gradient(135deg, rgb(var(--aurora-1)) 0%, rgb(var(--aurora-2)) 55%, rgb(var(--aurora-3)) 100%)',
              boxShadow: '0 0 18px rgba(var(--aurora-1) / 0.5)',
            }}
          >
            <Sparkles size={15} className="text-slate-950" strokeWidth={2.4} />
          </div>
          <div className="leading-tight" data-tauri-drag-region>
            <span className="font-display text-sm font-bold tracking-wide text-white">
              Min<span className="aurora-accent-text">Player</span>
            </span>
          </div>
        </div>

        <div className="no-drag ml-1 hidden items-center gap-1.5 sm:flex">
          <button
            onClick={handleOpenFiles}
            title={t.titlebar.openFile}
            className="aurora-pill flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-xs text-slate-200 hover:text-white"
          >
            <Upload size={13} />
            <span className="hidden lg:inline">{t.titlebar.openFile}</span>
          </button>
          <button
            onClick={handleAddFolder}
            title={t.titlebar.addFolder}
            className="aurora-pill flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-xs text-slate-200 hover:text-white"
          >
            <FolderPlus size={13} />
            <span className="hidden lg:inline">{t.titlebar.addFolder}</span>
          </button>
        </div>
      </div>

      {/* Center: Command Palette Search Trigger */}
      <button
        onClick={() => setCommandPaletteOpen(true)}
        className="no-drag aurora-pill group flex h-8 w-full max-w-md items-center justify-between rounded-xl px-3 text-xs text-slate-300/90 hover:text-white"
      >
        <span className="flex items-center gap-2 truncate">
          <Search size={13} className="text-slate-400 group-hover:text-white" />
          <span className="truncate">{t.titlebar.searchPlaceholder}</span>
        </span>
        <kbd className="font-mono-num ml-2 rounded-md border border-white/15 bg-white/5 px-1.5 py-0.5 text-[10px] text-slate-300">
          Ctrl K
        </kbd>
      </button>

      {/* Right: Quick Aurora Tools & Window Controls */}
      <div className="no-drag flex items-center gap-1">
        {(updateStatus === 'available' ||
          updateStatus === 'downloading' ||
          updateStatus === 'installing') &&
          availableUpdate && (
            <button
              onClick={() => setUpdateModalOpen(true)}
              className="aurora-active-nav mr-1 flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-[11px] font-semibold text-white transition hover:brightness-110"
              title={t.titlebar.openUpdateDetails}
            >
              <ArrowDownToLine size={12} className="text-[rgb(var(--aurora-1))]" />
              <span className="font-mono-num">
                {updateStatus === 'downloading'
                  ? `${updateProgress.percent}%`
                  : `v${normalizeVersion(availableUpdate.version)}`}
              </span>
            </button>
          )}

        {sleepRemaining && (
          <button
            onClick={() => setSleepTimerOpen(true)}
            className="mr-1 flex items-center gap-1.5 rounded-lg border border-amber-400/35 bg-amber-500/15 px-2 py-1 text-[11px] font-medium text-amber-200"
          >
            <Clock size={12} />
            <span className="font-mono-num">{sleepRemaining}</span>
          </button>
        )}

        <button
          onClick={cycleTheme}
          title={t.titlebar.switchTheme}
          className="flex h-8 w-8 items-center justify-center rounded-lg text-slate-300 transition hover:bg-white/10 hover:text-white"
        >
          <Palette size={15} />
        </button>

        <button
          onClick={() => setSleepTimerOpen(true)}
          title={t.titlebar.sleepTimer}
          className={`flex h-8 w-8 items-center justify-center rounded-lg transition hover:bg-white/10 ${
            sleepTimer.active ? 'text-amber-300' : 'text-slate-300 hover:text-white'
          }`}
        >
          <Clock size={15} />
        </button>

        <button
          onClick={handleToggleMini}
          title={t.titlebar.miniPlayer}
          className="flex h-8 w-8 items-center justify-center rounded-lg text-slate-300 transition hover:bg-white/10 hover:text-white"
        >
          <PictureInPicture2 size={15} />
        </button>

        <button
          onClick={toggleAlwaysOnTop}
          title={t.titlebar.pinTop}
          className={`flex h-8 w-8 items-center justify-center rounded-lg transition hover:bg-white/10 ${
            alwaysOnTop ? 'bg-white/10 text-cyan-300' : 'text-slate-300 hover:text-white'
          }`}
        >
          <Pin size={14} />
        </button>

        <div className="mx-1.5 h-4 w-px bg-white/12" />

        <button
          onClick={() => tauriApi.windowControls.minimize()}
          aria-label="Minimize"
          className="flex h-8 w-8 items-center justify-center rounded-lg text-slate-300 transition hover:bg-white/10 hover:text-white"
        >
          <Minus size={15} />
        </button>
        <button
          onClick={() => tauriApi.windowControls.toggleMaximize()}
          aria-label="Maximize"
          className="flex h-8 w-8 items-center justify-center rounded-lg text-slate-300 transition hover:bg-white/10 hover:text-white"
        >
          <Maximize2 size={13} />
        </button>
        <button
          onClick={() => tauriApi.windowControls.close()}
          aria-label="Close"
          className="flex h-8 w-8 items-center justify-center rounded-lg text-slate-300 transition hover:bg-rose-500/80 hover:text-white"
        >
          <X size={15} />
        </button>
      </div>
    </header>
  );
}
