import { useEffect, useState } from 'react';
import {
  ArrowDownToLine,
  Clock,
  FolderPlus,
  Maximize2,
  Minus,
  Monitor,
  Moon,
  PictureInPicture2,
  Pin,
  Search,
  Sun,
  Upload,
  X,
} from 'lucide-react';
import { BrandLogo } from '@/components/common/BrandLogo';
import { useUIStore } from '@/store/useUIStore';
import { usePlayerStore } from '@/store/usePlayerStore';
import { useLibraryStore } from '@/store/useLibraryStore';
import { useUpdaterStore } from '@/store/useUpdaterStore';
import { tauriApi } from '@/lib/tauri';
import { getTranslations } from '@/i18n/translations';
import { STUDIO_THEMES } from '@/styles/themes';
import { formatTime } from '@/lib/format';
import { normalizeVersion } from '@/lib/updaterUtils';

export function Titlebar() {
  const {
    language,
    theme,
    setTheme,
    alwaysOnTop,
    miniPlayerOpen,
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
        setSleepRemaining(t.sleep.oneTrackBadge);
      } else if (sleepTimer.endsAtMs) {
        const sec = Math.max(0, Math.ceil((sleepTimer.endsAtMs - Date.now()) / 1000));
        setSleepRemaining(formatTime(sec));
      }
    };
    update();
    const id = setInterval(update, 1000);
    return () => clearInterval(id);
  }, [sleepTimer, t.sleep.oneTrackBadge]);

  const cycleTheme = () => {
    const idx = STUDIO_THEMES.findIndex((x) => x.id === theme);
    const next = STUDIO_THEMES[(idx + 1) % STUDIO_THEMES.length];
    setTheme(next.id);
    showToast(language === 'vi' ? next.nameVi : next.nameEn, 'info');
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
      const opened = await tauriApi.toggleMiniPlayer();
      useUIStore.getState().setMiniPlayerOpen(opened);
      if (opened) {
        setTimeout(() => usePlayerStore.getState().broadcastMiniSync(), 350);
      }
    } catch (e) {
      showToast(String(e), 'error');
    }
  };

  const ThemeIcon = theme === 'light' ? Sun : theme === 'system' ? Monitor : Moon;

  return (
    <header
      data-tauri-drag-region
      className="studio-chrome relative z-30 flex h-11 shrink-0 items-center justify-between border-b px-3"
    >
      {/* Left: Brand & Quiet Import Actions */}
      <div className="flex items-center gap-2.5" data-tauri-drag-region>
        <div className="flex items-center gap-2" data-tauri-drag-region>
          <BrandLogo size={22} />
          <span
            className="font-display text-[13px] font-semibold tracking-tight text-[var(--text-primary)]"
            data-tauri-drag-region
          >
            MinPlayer
          </span>
        </div>

        <div className="mx-1 hidden h-3.5 w-px bg-[var(--border-subtle)] sm:block" />

        <div className="no-drag hidden items-center gap-1 sm:flex">
          <button
            onClick={handleOpenFiles}
            title={t.titlebar.openFile}
            className="studio-btn-ghost flex h-7 items-center gap-1.5 rounded-md px-2 text-xs"
          >
            <Upload size={13} strokeWidth={1.75} />
            <span className="hidden lg:inline">{t.titlebar.openFile}</span>
          </button>
          <button
            onClick={handleAddFolder}
            title={t.titlebar.addFolder}
            className="studio-btn-ghost flex h-7 items-center gap-1.5 rounded-md px-2 text-xs"
          >
            <FolderPlus size={13} strokeWidth={1.75} />
            <span className="hidden lg:inline">{t.titlebar.addFolder}</span>
          </button>
        </div>
      </div>

      {/* Center: Calm Command Search Trigger */}
      <button
        onClick={() => setCommandPaletteOpen(true)}
        className="no-drag studio-input group flex h-7 w-full max-w-sm items-center justify-between rounded-lg px-2.5 text-xs text-[var(--text-muted)] transition hover:border-[var(--border-strong)] hover:text-[var(--text-secondary)]"
      >
        <span className="flex items-center gap-2 truncate">
          <Search size={13} className="shrink-0 opacity-75" />
          <span className="truncate">{t.titlebar.searchPlaceholder}</span>
        </span>
        <kbd className="studio-kbd ml-2 rounded px-1.5 py-0.5 text-[10px]">Ctrl K</kbd>
      </button>

      {/* Right: Mode, Utilities & Native Window Controls */}
      <div className="no-drag flex items-center gap-0.5">
        {(updateStatus === 'available' ||
          updateStatus === 'downloading' ||
          updateStatus === 'installing') &&
          availableUpdate && (
            <button
              onClick={() => setUpdateModalOpen(true)}
              className="studio-active-pill mr-1 flex h-7 items-center gap-1.5 rounded-md px-2 text-[11px]"
              title={t.titlebar.openUpdateDetails}
            >
              <ArrowDownToLine size={12} />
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
            className="mr-1 flex h-7 items-center gap-1 rounded-md border border-[var(--border-subtle)] bg-[var(--warning-soft)] px-2 text-[11px] font-medium text-[var(--warning)]"
          >
            <Clock size={12} />
            <span className="font-mono-num">{sleepRemaining}</span>
          </button>
        )}

        <button
          onClick={cycleTheme}
          title={t.titlebar.switchTheme}
          className="studio-btn-ghost flex h-7 w-7 items-center justify-center rounded-md"
        >
          <ThemeIcon size={14} strokeWidth={1.75} />
        </button>

        <button
          onClick={() => setSleepTimerOpen(true)}
          title={t.titlebar.sleepTimer}
          className={`studio-btn-ghost flex h-7 w-7 items-center justify-center rounded-md ${
            sleepTimer.active ? 'text-[var(--warning)]' : ''
          }`}
        >
          <Clock size={14} strokeWidth={1.75} />
        </button>

        <button
          onClick={handleToggleMini}
          title={t.titlebar.miniPlayer}
          className={`flex h-7 w-7 items-center justify-center rounded-md transition ${
            miniPlayerOpen
              ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
              : 'studio-btn-ghost'
          }`}
        >
          <PictureInPicture2 size={14} strokeWidth={1.75} />
        </button>

        <button
          onClick={toggleAlwaysOnTop}
          title={t.titlebar.pinTop}
          className={`flex h-7 w-7 items-center justify-center rounded-md transition ${
            alwaysOnTop
              ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
              : 'studio-btn-ghost'
          }`}
        >
          <Pin size={13} strokeWidth={1.75} />
        </button>

        <div className="mx-1.5 h-3.5 w-px bg-[var(--border-subtle)]" />

        <button
          onClick={() => tauriApi.windowControls.minimize()}
          aria-label="Minimize"
          className="studio-btn-ghost flex h-7 w-8 items-center justify-center rounded-md"
        >
          <Minus size={14} strokeWidth={1.75} />
        </button>
        <button
          onClick={() => tauriApi.windowControls.toggleMaximize()}
          aria-label="Maximize"
          className="studio-btn-ghost flex h-7 w-8 items-center justify-center rounded-md"
        >
          <Maximize2 size={12} strokeWidth={1.75} />
        </button>
        <button
          onClick={() => tauriApi.windowControls.close()}
          aria-label="Close"
          className="flex h-7 w-8 items-center justify-center rounded-md text-[var(--text-secondary)] transition hover:bg-red-500/90 hover:text-white"
        >
          <X size={14} strokeWidth={1.75} />
        </button>
      </div>
    </header>
  );
}
