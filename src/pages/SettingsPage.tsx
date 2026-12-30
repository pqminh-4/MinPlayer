import { useEffect, useState } from 'react';
import {
  ArrowDownToLine,
  CheckCircle2,
  Cpu,
  FlaskConical,
  FolderOpen,
  FolderPlus,
  Globe,
  HardDrive,
  Keyboard,
  Loader2,
  Mic2,
  Palette,
  RefreshCw,
  RotateCcw,
  Save,
  ShieldCheck,
  Trash2,
  XCircle,
} from 'lucide-react';
import { useUIStore } from '@/store/useUIStore';
import { useLibraryStore } from '@/store/useLibraryStore';
import { usePlayerStore } from '@/store/usePlayerStore';
import { useUpdaterStore } from '@/store/useUpdaterStore';
import { STUDIO_THEMES } from '@/styles/themes';
import { DEFAULT_GLOBAL_SHORTCUTS, tauriApi, type CacheStats } from '@/lib/tauri';
import { formatFileSize } from '@/lib/format';
import { getTranslations } from '@/i18n/translations';
import { GITHUB_REPO_SLUG, normalizeVersion } from '@/lib/updaterUtils';
import { BrandLogo } from '@/components/common/BrandLogo';
import { ConfirmDialog } from '@/components/common/ConfirmDialog';
import { VisualizerModeIcon } from '@/components/player/VisualizerPicker';
import { VISUALIZER_PALETTES, VISUALIZER_STYLES } from '@/lib/visualizer/presets';
import type { GlobalShortcutsConfig } from '@/types/media';

type GlobalShortcutField = keyof GlobalShortcutsConfig;

function formatKeyboardEventToTauriShortcut(e: KeyboardEvent): string | null {
  if (['Control', 'Shift', 'Alt', 'Meta'].includes(e.key)) return null;

  const mediaKeys: Record<string, string> = {
    MediaPlayPause: 'MediaPlayPause',
    MediaTrackNext: 'MediaTrackNext',
    MediaTrackPrevious: 'MediaTrackPrevious',
    MediaStop: 'MediaStop',
  };
  if (e.key in mediaKeys) return mediaKeys[e.key];

  const mods: string[] = [];
  if (e.ctrlKey) mods.push('Ctrl');
  if (e.altKey) mods.push('Alt');
  if (e.shiftKey) mods.push('Shift');
  if (e.metaKey) mods.push('Super');

  let keyPart = '';
  if (/^F([1-9]|1[0-2])$/.test(e.key)) {
    keyPart = e.key;
  } else if (e.code.startsWith('Key') && e.code.length === 4) {
    keyPart = e.code.slice(3);
  } else if (e.code.startsWith('Digit') && e.code.length === 6) {
    keyPart = e.code.slice(5);
  } else if (e.code === 'Space') {
    keyPart = 'Space';
  } else if (e.key === 'ArrowUp') {
    keyPart = 'Up';
  } else if (e.key === 'ArrowDown') {
    keyPart = 'Down';
  } else if (e.key === 'ArrowLeft') {
    keyPart = 'Left';
  } else if (e.key === 'ArrowRight') {
    keyPart = 'Right';
  } else if (e.key.length === 1 && /[a-zA-Z0-9]/.test(e.key)) {
    keyPart = e.key.toUpperCase();
  }

  if (!keyPart) return null;
  if (mods.length === 0 && !/^F([1-9]|1[0-2])$/.test(keyPart)) {
    // Require at least one modifier for regular character/arrow keys to avoid hijacking typing
    return null;
  }
  return [...mods, keyPart].join('+');
}

export function SettingsPage() {
  const {
    theme,
    setTheme,
    language,
    setLanguage,
    audioReactiveAurora,
    setAudioReactiveAurora,
    windowVibrancy,
    setWindowVibrancy,
    lowSpec,
    setLowSpec,
    minimizeToTray,
    setMinimizeToTray,
    onlineLyricsEnabled,
    setOnlineLyricsEnabled,
    tmdbApiKey,
    setTmdbApiKey,
    ffmpegPath,
    setFfmpegPath,
    showToast,
  } = useUIStore();

  const { folders, serverInfo, setServerInfo, addFolder, removeFolder, rescanAll } =
    useLibraryStore();
  const {
    crossfadeSeconds,
    setCrossfadeSeconds,
    visualizerMode,
    visualizerSettings,
    setVisualizerMode,
    updateVisualizerSettings,
  } = usePlayerStore();
  const {
    status: updaterStatus,
    currentVersion,
    availableUpdate,
    autoCheckEnabled,
    skippedVersion,
    lastCheckedAt,
    setAutoCheckEnabled,
    checkForUpdates,
    setModalOpen: setUpdateModalOpen,
    clearSkippedVersion,
    triggerSimulatedUpdate,
  } = useUpdaterStore();
  const t = getTranslations(language);

  const [localTmdb, setLocalTmdb] = useState(tmdbApiKey);
  const [localFfmpeg, setLocalFfmpeg] = useState(ffmpegPath);
  const [globalShortcuts, setGlobalShortcuts] = useState<GlobalShortcutsConfig>({
    ...DEFAULT_GLOBAL_SHORTCUTS,
  });
  const [savedShortcuts, setSavedShortcuts] = useState<GlobalShortcutsConfig>({
    ...DEFAULT_GLOBAL_SHORTCUTS,
  });
  const [recordingField, setRecordingField] = useState<GlobalShortcutField | null>(null);
  const [savingShortcuts, setSavingShortcuts] = useState(false);
  const [pendingRemoveFolderId, setPendingRemoveFolderId] = useState<string | null>(null);
  const [cacheStats, setCacheStats] = useState<CacheStats | null>(null);
  const [clearingCache, setClearingCache] = useState(false);
  const locale = language === 'vi' ? 'vi-VN' : 'en-US';

  const formatFolderKind = (kind: string) => {
    if (kind === 'music') return t.common.folderKindMusic;
    if (kind === 'video') return t.common.folderKindVideo;
    return t.common.folderKindMixed;
  };

  const shortcutsDirty =
    globalShortcuts.playPause !== savedShortcuts.playPause ||
    globalShortcuts.next !== savedShortcuts.next ||
    globalShortcuts.prev !== savedShortcuts.prev ||
    globalShortcuts.toggleMini !== savedShortcuts.toggleMini;

  useEffect(() => {
    setLocalTmdb(tmdbApiKey);
  }, [tmdbApiKey]);

  useEffect(() => {
    setLocalFfmpeg(ffmpegPath);
  }, [ffmpegPath]);

  useEffect(() => {
    let active = true;
    void tauriApi.getGlobalShortcuts().then((cfg) => {
      if (!active) return;
      setGlobalShortcuts(cfg);
      setSavedShortcuts(cfg);
    });
    void tauriApi
      .getCacheStats()
      .then((stats) => {
        if (active) setCacheStats(stats);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    if (!recordingField) return;
    const onKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === 'Escape') {
        setRecordingField(null);
        return;
      }
      if (e.key === 'Backspace' || e.key === 'Delete') {
        setGlobalShortcuts((prev) => ({ ...prev, [recordingField]: '' }));
        setRecordingField(null);
        return;
      }
      const combo = formatKeyboardEventToTauriShortcut(e);
      if (combo) {
        setGlobalShortcuts((prev) => ({ ...prev, [recordingField]: combo }));
        setRecordingField(null);
      }
    };
    window.addEventListener('keydown', onKeyDown, true);
    return () => window.removeEventListener('keydown', onKeyDown, true);
  }, [recordingField]);

  const handleSaveGlobalShortcuts = async () => {
    setSavingShortcuts(true);
    try {
      const updated = await tauriApi.updateGlobalShortcuts(globalShortcuts);
      setGlobalShortcuts(updated);
      setSavedShortcuts(updated);
      showToast(t.settings.shortcutsSavedToast, 'success');
    } catch (err) {
      showToast(String(err), 'error');
    } finally {
      setSavingShortcuts(false);
    }
  };

  const handleResetGlobalShortcuts = async () => {
    setSavingShortcuts(true);
    try {
      const updated = await tauriApi.updateGlobalShortcuts({ ...DEFAULT_GLOBAL_SHORTCUTS });
      setGlobalShortcuts(updated);
      setSavedShortcuts(updated);
      setRecordingField(null);
      showToast(t.settings.shortcutsResetToast, 'info');
    } catch (err) {
      showToast(String(err), 'error');
    } finally {
      setSavingShortcuts(false);
    }
  };

  const handleAddFolder = async (kind: 'music' | 'video' | 'mixed') => {
    const picked = await tauriApi.pickFolder();
    if (!picked) return;
    try {
      await addFolder(picked, kind);
      showToast(`${t.titlebar.scanningFolder}: ${picked}`, 'success');
    } catch (e) {
      showToast(String(e), 'error');
    }
  };

  const handleRemoveFolder = (id: string) => {
    setPendingRemoveFolderId(id);
  };

  const confirmRemoveFolder = async () => {
    if (!pendingRemoveFolderId) return;
    const id = pendingRemoveFolderId;
    setPendingRemoveFolderId(null);
    try {
      await removeFolder(id);
      showToast(t.common.folderRemoved, 'info');
    } catch (e) {
      showToast(String(e), 'error');
    }
  };

  const handleSaveFfmpeg = async (overridePath?: string) => {
    const nextPath = overridePath !== undefined ? overridePath : localFfmpeg;
    const wasAvailable = Boolean(serverInfo?.ffmpegAvailable);
    try {
      const updated = await tauriApi.updateFfmpegPath(nextPath);
      setServerInfo(updated);
      setFfmpegPath(nextPath);
      if (updated.ffmpegAvailable && !wasAvailable && folders.length > 0) {
        showToast(t.settings.ffmpegRescanPrompt, 'success');
        void rescanAll(true).catch(() => {});
      } else {
        showToast(
          updated.ffmpegAvailable ? t.settings.ffmpegConnected : t.settings.ffmpegNotFoundAtPath,
          updated.ffmpegAvailable ? 'success' : 'error',
        );
      }
    } catch (e) {
      showToast(String(e), 'error');
    }
  };

  const handleBrowseFfmpeg = async () => {
    const picked = await tauriApi.pickFfmpegExe();
    if (!picked) return;
    setLocalFfmpeg(picked);
    await handleSaveFfmpeg(picked);
  };

  const handleClearCache = async () => {
    setClearingCache(true);
    try {
      const freedBytes = await tauriApi.clearMediaCache();
      const fresh = await tauriApi.getCacheStats();
      setCacheStats(fresh);
      if (freedBytes <= 0) {
        showToast(t.settings.cacheEmpty, 'info');
      } else {
        showToast(
          `${t.settings.cacheClearedToast} (${formatFileSize(freedBytes)})`,
          'success',
        );
      }
    } catch (e) {
      showToast(String(e), 'error');
    } finally {
      setClearingCache(false);
    }
  };

  return (
    <div className="mx-auto h-full max-w-4xl space-y-6 overflow-y-auto px-7 pt-6 pb-32">
      {/* Header */}
      <div className="flex items-center gap-3.5 border-b border-[var(--border-subtle)] pb-5">
        <BrandLogo size={40} />
        <div>
          <h1 className="font-display text-2xl font-semibold tracking-tight text-[var(--text-primary)]">
            {t.settings.title}
          </h1>
          <p className="mt-0.5 text-xs text-[var(--text-muted)]">
            MinPlayer <span className="font-mono-num">v{normalizeVersion(currentVersion)}</span> · Tauri v2 & Rust Media Engine
          </p>
        </div>
      </div>

      {/* 1. Appearance & Material */}
      <section className="studio-card space-y-5 rounded-xl p-5">
        <div className="flex items-center gap-2">
          <Palette size={16} className="text-[var(--accent)]" />
          <h2 className="font-display text-sm font-semibold text-[var(--text-primary)]">
            {t.settings.appearance}
          </h2>
        </div>

        {/* Light / Dark / System Cards */}
        <div>
          <label className="mb-2 block text-xs font-medium text-[var(--text-secondary)]">
            {t.settings.themeSelect}
          </label>
          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
            {STUDIO_THEMES.map((th) => {
              const active = theme === th.id;
              return (
                <button
                  key={th.id}
                  onClick={() => setTheme(th.id)}
                  className={`flex items-center gap-3 rounded-xl border p-3 text-left transition ${
                    active
                      ? 'border-[var(--accent)] bg-[var(--accent-soft)]'
                      : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] hover:border-[var(--border-strong)]'
                  }`}
                >
                  <div
                    className="relative h-10 w-10 shrink-0 overflow-hidden rounded-lg border border-black/15"
                    style={{ background: th.swatchBg }}
                  >
                    <span
                      className="absolute right-1.5 bottom-1.5 h-2.5 w-2.5 rounded-full"
                      style={{ backgroundColor: th.swatchAccent }}
                    />
                  </div>
                  <div className="min-w-0">
                    <div className="truncate text-xs font-semibold text-[var(--text-primary)]">
                      {language === 'vi' ? th.nameVi : th.nameEn}
                    </div>
                    <div className="mt-0.5 line-clamp-2 text-[11px] text-[var(--text-muted)]">
                      {language === 'vi' ? th.descriptionVi : th.descriptionEn}
                    </div>
                  </div>
                </button>
              );
            })}
          </div>
        </div>

        {/* Grouped Preference Toggles */}
        <div className="divide-y divide-[var(--border-subtle)] overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
          <label className="flex cursor-pointer items-center justify-between px-4 py-3 text-xs text-[var(--text-primary)]">
            <span>{t.settings.windowVibrancy}</span>
            <input
              type="checkbox"
              checked={windowVibrancy}
              onChange={(e) => setWindowVibrancy(e.target.checked)}
              className="h-4 w-4 accent-[var(--accent-solid)]"
            />
          </label>
          <label className="flex cursor-pointer items-center justify-between px-4 py-3 text-xs text-[var(--text-primary)]">
            <span>
              {language === 'vi'
                ? 'Chế độ máy yếu / Giảm hiệu ứng chuyển động & Mica'
                : 'Low-Spec Mode / Reduce motion & Mica effects'}
            </span>
            <input
              type="checkbox"
              checked={lowSpec}
              onChange={(e) => setLowSpec(e.target.checked)}
              className="h-4 w-4 accent-[var(--accent-solid)]"
            />
          </label>
          <label className="flex cursor-pointer items-center justify-between px-4 py-3 text-xs text-[var(--text-primary)]">
            <span>{t.settings.audioReactive}</span>
            <input
              type="checkbox"
              checked={audioReactiveAurora}
              onChange={(e) => setAudioReactiveAurora(e.target.checked)}
              className="h-4 w-4 accent-[var(--accent-solid)]"
            />
          </label>
          <label className="flex cursor-pointer items-center justify-between px-4 py-3 text-xs text-[var(--text-primary)]">
            <span>{t.settings.systemTray}</span>
            <input
              type="checkbox"
              checked={minimizeToTray}
              onChange={(e) => setMinimizeToTray(e.target.checked)}
              className="h-4 w-4 accent-[var(--accent-solid)]"
            />
          </label>
          <div className="flex items-center justify-between px-4 py-2.5 text-xs text-[var(--text-primary)]">
            <span className="flex items-center gap-2">
              <Globe size={14} className="text-[var(--text-muted)]" />
              {t.settings.language}
            </span>
            <div className="inline-flex rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-0.5">
              {(['vi', 'en'] as const).map((code) => (
                <button
                  key={code}
                  onClick={() => setLanguage(code)}
                  className={`rounded-md px-2.5 py-1 text-[11px] font-semibold uppercase transition ${
                    language === code
                      ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-[var(--shadow-sm)]'
                      : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                  }`}
                >
                  {code}
                </button>
              ))}
            </div>
          </div>
        </div>

        {/* Visualizer Defaults */}
        <div className="space-y-3.5 border-t border-[var(--border-subtle)] pt-4">
          <div>
            <div className="mb-2 flex items-center justify-between text-xs">
              <span className="font-medium text-[var(--text-secondary)]">
                {t.settings.visualizerDefaultStyle}
              </span>
              <button
                onClick={() => setVisualizerMode(visualizerMode === 'off' ? 'aurora_silk' : 'off')}
                className="text-[11px] font-medium text-[var(--accent)] hover:underline"
              >
                {visualizerMode === 'off' ? t.player.visualizerTurnOn : t.player.visualizerTurnOff}
              </button>
            </div>
            <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
              {VISUALIZER_STYLES.map((style) => {
                const active = visualizerMode === style.id;
                return (
                  <button
                    key={style.id}
                    onClick={() => setVisualizerMode(style.id)}
                    className={`flex items-center gap-2 rounded-lg border p-2 text-left transition ${
                      active
                        ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]'
                        : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--text-primary)]'
                    }`}
                  >
                    <VisualizerModeIcon
                      mode={style.id}
                      className={`h-4 w-6 shrink-0 ${
                        active ? 'text-[var(--accent)]' : 'text-[var(--text-muted)]'
                      }`}
                    />
                    <div className="min-w-0">
                      <div className="truncate text-[11.5px] font-medium">
                        {language === 'vi' ? style.nameVi : style.nameEn}
                      </div>
                      <div className="truncate text-[10px] text-[var(--text-muted)]">
                        {language === 'vi' ? style.tagVi : style.tagEn}
                      </div>
                    </div>
                  </button>
                );
              })}
            </div>
          </div>

          <div>
            <label className="mb-2 block text-xs font-medium text-[var(--text-secondary)]">
              {t.settings.visualizerDefaultPalette}
            </label>
            <div className="flex flex-wrap gap-1.5">
              {VISUALIZER_PALETTES.map((pal) => {
                const active = visualizerSettings.colorScheme === pal.id;
                return (
                  <button
                    key={pal.id}
                    onClick={() => updateVisualizerSettings({ colorScheme: pal.id })}
                    className={`flex items-center gap-2 rounded-lg border px-2.5 py-1.5 text-xs transition ${
                      active
                        ? 'border-[var(--accent)] bg-[var(--accent-soft)] font-medium text-[var(--text-primary)]'
                        : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                    }`}
                  >
                    <span
                      className="h-3 w-3 rounded-full ring-1 ring-black/15"
                      style={{ background: pal.previewGradient }}
                    />
                    {language === 'vi' ? pal.nameVi : pal.nameEn}
                  </button>
                );
              })}
            </div>
          </div>
        </div>
      </section>

      {/* 2. Local Library Folders */}
      <section className="studio-card space-y-4 rounded-xl p-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h2 className="font-display text-sm font-semibold text-[var(--text-primary)]">
            {t.settings.libraryFolders}
          </h2>
          <div className="flex flex-wrap gap-2">
            <button
              onClick={() => void handleAddFolder('mixed')}
              className="studio-btn-primary flex h-8 items-center gap-1.5 rounded-lg px-3 text-xs"
            >
              <FolderPlus size={13} />
              {t.settings.addFolderBtn}
            </button>
            <button
              onClick={() =>
                void rescanAll()
                  .then((n) =>
                    showToast(`${t.home.rescanDone} (+${n} ${t.home.filesUpdated})`, 'success'),
                  )
                  .catch((e) => showToast(String(e), 'error'))
              }
              className="studio-btn-secondary flex h-8 items-center gap-1.5 rounded-lg px-3 text-xs"
            >
              <RefreshCw size={13} />
              {t.settings.rescanAll}
            </button>
          </div>
        </div>

        {folders.length === 0 ? (
          <p className="text-xs text-[var(--text-muted)]">{t.settings.noFoldersLinked}</p>
        ) : (
          <div className="divide-y divide-[var(--border-subtle)] overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
            {folders.map((f) => (
              <div
                key={f.id}
                className="flex items-center justify-between gap-3 px-4 py-2.5 text-xs"
              >
                <div className="min-w-0">
                  <div className="truncate font-medium text-[var(--text-primary)]">{f.path}</div>
                  <div className="text-[10px] text-[var(--text-muted)]">
                    {formatFolderKind(f.kind)}
                  </div>
                </div>
                <button
                  onClick={() => handleRemoveFolder(f.id)}
                  className="rounded-md p-1.5 text-[var(--text-muted)] hover:bg-[var(--danger-soft)] hover:text-[var(--danger)]"
                  title={t.settings.removeFolder}
                >
                  <Trash2 size={14} />
                </button>
              </div>
            ))}
          </div>
        )}
      </section>

      {/* 3. Playback Engine, FFmpeg & TMDB */}
      <section className="studio-card space-y-4 rounded-xl p-5">
        <div className="flex items-center gap-2">
          <Cpu size={16} className="text-[var(--accent)]" />
          <h2 className="font-display text-sm font-semibold text-[var(--text-primary)]">
            {t.settings.playbackEngine}
          </h2>
        </div>

        <div className="flex flex-wrap items-center gap-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-4 py-3 text-xs">
          {serverInfo?.ffmpegAvailable ? (
            <CheckCircle2 size={15} className="text-[var(--accent)]" />
          ) : (
            <XCircle size={15} className="text-[var(--danger)]" />
          )}
          <div className="min-w-0 flex-1">
            <div className="font-medium text-[var(--text-primary)]">
              {serverInfo?.ffmpegAvailable
                ? serverInfo.ffmpegVersion || 'FFmpeg Ready'
                : t.settings.ffmpegNotFound}
            </div>
            <div className="text-[11px] text-[var(--text-muted)]">
              {t.settings.hwAccel}: {serverInfo?.hwEncoder || t.settings.swFallback} ·{' '}
              {t.settings.localEngineLabel}:{' '}
              <span className="font-mono-num text-[var(--text-secondary)]">
                {serverInfo?.baseUrl || 'Preview'}
              </span>
            </div>
          </div>
        </div>

        <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
          <div>
            <label className="mb-1.5 block text-xs text-[var(--text-secondary)]">
              {t.settings.ffmpegCustomPathLabel}
            </label>
            <div className="flex gap-1.5">
              <input
                value={localFfmpeg}
                onChange={(e) => setLocalFfmpeg(e.target.value)}
                placeholder="C:\ffmpeg\bin\ffmpeg.exe"
                className="studio-input h-8 min-w-0 flex-1 rounded-lg px-2.5 text-xs"
              />
              <button
                type="button"
                onClick={() => void handleBrowseFfmpeg()}
                title={t.settings.ffmpegBrowse}
                className="studio-btn-secondary flex h-8 items-center gap-1 rounded-lg px-2.5 text-xs"
              >
                <FolderOpen size={13} />
                <span className="hidden sm:inline">{t.settings.ffmpegBrowse}</span>
              </button>
              <button
                onClick={() => void handleSaveFfmpeg()}
                className="studio-btn-secondary h-8 rounded-lg px-3 text-xs"
              >
                {t.common.apply}
              </button>
            </div>
          </div>

          <div>
            <label className="mb-1.5 block text-xs text-[var(--text-secondary)]">
              {t.settings.tmdbLabel}
            </label>
            <div className="flex gap-2">
              <input
                type="password"
                value={localTmdb}
                onChange={(e) => setLocalTmdb(e.target.value)}
                placeholder={t.settings.tmdbPlaceholder}
                className="studio-input h-8 min-w-0 flex-1 rounded-lg px-2.5 text-xs"
              />
              <button
                onClick={() => {
                  setTmdbApiKey(localTmdb.trim());
                  showToast(t.settings.tmdbSaved, 'success');
                }}
                className="studio-btn-secondary h-8 rounded-lg px-3 text-xs"
              >
                {t.common.save}
              </button>
            </div>
          </div>
        </div>

        <div>
          <div className="mb-1.5 flex justify-between text-xs">
            <span className="text-[var(--text-secondary)]">{t.settings.crossfadeLabel}</span>
            <span className="font-mono-num font-medium text-[var(--accent)]">{crossfadeSeconds}s</span>
          </div>
          <input
            type="range"
            min={0}
            max={12}
            value={crossfadeSeconds}
            onChange={(e) => setCrossfadeSeconds(parseInt(e.target.value, 10))}
            className="studio-slider w-full max-w-md"
          />
        </div>

        {/* Online LRCLIB Toggle & Media Cache */}
        <div className="divide-y divide-[var(--border-subtle)] overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
          <label className="flex cursor-pointer items-start justify-between gap-3 px-4 py-3 text-xs">
            <div className="min-w-0">
              <div className="flex items-center gap-1.5 font-medium text-[var(--text-primary)]">
                <Mic2 size={13} className="shrink-0 text-[var(--accent)]" />
                <span>{t.settings.onlineLyricsToggle}</span>
              </div>
              <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
                {t.settings.onlineLyricsHint}
              </p>
            </div>
            <input
              type="checkbox"
              checked={onlineLyricsEnabled}
              onChange={(e) => setOnlineLyricsEnabled(e.target.checked)}
              className="mt-0.5 h-4 w-4 shrink-0 accent-[var(--accent-solid)]"
            />
          </label>

          <div className="flex flex-wrap items-center justify-between gap-3 px-4 py-3 text-xs">
            <div className="min-w-0">
              <div className="flex items-center gap-1.5 font-medium text-[var(--text-primary)]">
                <HardDrive size={13} className="shrink-0 text-[var(--text-muted)]" />
                <span>{t.settings.cacheSection}</span>
              </div>
              <div className="font-mono-num mt-0.5 text-[11px] text-[var(--text-muted)]">
                {cacheStats
                  ? `${cacheStats.fileCount} ${t.settings.cacheFilesCount} · ${formatFileSize(cacheStats.totalBytes)}`
                  : '—'}
              </div>
            </div>
            <button
              type="button"
              disabled={clearingCache}
              onClick={() => void handleClearCache()}
              className="studio-btn-secondary flex h-8 items-center gap-1.5 rounded-lg px-3 text-xs disabled:opacity-45"
            >
              {clearingCache ? <Loader2 size={13} className="animate-spin" /> : <Trash2 size={13} />}
              {t.settings.cacheClearBtn}
            </button>
          </div>
        </div>
      </section>

      {/* 4. Auto-Update */}
      <section className="studio-card space-y-4 rounded-xl p-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <ArrowDownToLine size={16} className="text-[var(--accent)]" />
            <h2 className="font-display text-sm font-semibold text-[var(--text-primary)]">
              {t.updater.sectionTitle}
            </h2>
          </div>
          <span className="inline-flex items-center gap-1 rounded-md border border-[var(--accent-border)] bg-[var(--accent-soft)] px-2 py-0.5 text-[11px] font-medium text-[var(--accent)]">
            <ShieldCheck size={12} />
            {t.updater.verifiedBadge}
          </span>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-4 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-4 py-3 text-xs">
          <div className="space-y-1">
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-[var(--text-muted)]">{t.updater.currentVersion}:</span>
              <span className="font-mono-num rounded bg-[var(--bg-subtle)] px-2 py-0.5 font-semibold text-[var(--text-primary)]">
                v{normalizeVersion(currentVersion)}
              </span>
              {updaterStatus === 'available' && availableUpdate ? (
                <button
                  onClick={() => setUpdateModalOpen(true)}
                  className="studio-active-pill font-mono-num rounded-md px-2 py-0.5 text-[11px]"
                >
                  {t.updater.newVersionPill} v{normalizeVersion(availableUpdate.version)} →
                </button>
              ) : updaterStatus === 'up_to_date' ? (
                <span className="text-[var(--accent)]">· {t.updater.upToDate}</span>
              ) : null}
            </div>
            <div className="text-[11px] text-[var(--text-muted)]">
              {t.updater.sourceLabel}:{' '}
              <span className="font-mono-num text-[var(--text-secondary)]">
                github.com/{GITHUB_REPO_SLUG}
              </span>{' '}
              · {t.updater.lastChecked}:{' '}
              {lastCheckedAt ? new Date(lastCheckedAt).toLocaleString(locale) : t.updater.neverChecked}
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button
              onClick={() => void checkForUpdates({ silent: false })}
              disabled={updaterStatus === 'checking'}
              className="studio-btn-primary flex h-8 items-center gap-1.5 whitespace-nowrap rounded-lg px-3.5 text-xs disabled:opacity-50"
            >
              {updaterStatus === 'checking' ? (
                <Loader2 size={13} className="animate-spin" />
              ) : (
                <RefreshCw size={13} />
              )}
              {updaterStatus === 'checking' ? t.updater.checking : t.updater.checkNow}
            </button>

            {import.meta.env.DEV && (
              <button
                onClick={triggerSimulatedUpdate}
                className="studio-btn-secondary flex h-8 items-center gap-1.5 whitespace-nowrap rounded-lg px-3 text-xs"
              >
                <FlaskConical size={13} />
                {t.updater.simulateDev}
              </button>
            )}
          </div>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3">
          <label className="flex flex-1 cursor-pointer items-center justify-between rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-4 py-3 text-xs text-[var(--text-primary)]">
            <span>{t.updater.autoCheckLabel}</span>
            <input
              type="checkbox"
              checked={autoCheckEnabled}
              onChange={(e) => setAutoCheckEnabled(e.target.checked)}
              className="ml-3 h-4 w-4 accent-[var(--accent-solid)]"
            />
          </label>

          {skippedVersion && (
            <button
              onClick={clearSkippedVersion}
              className="studio-btn-secondary h-9 whitespace-nowrap rounded-lg px-3 text-xs"
            >
              {t.updater.clearSkipped} (v{normalizeVersion(skippedVersion)})
            </button>
          )}
        </div>
      </section>

      {/* 5. Global & In-App Keyboard Shortcuts */}
      <section className="studio-card space-y-5 rounded-xl p-5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Keyboard size={16} className="text-[var(--accent)]" />
            <h2 className="font-display text-sm font-semibold text-[var(--text-primary)]">
              {t.settings.shortcutsTitle}
            </h2>
          </div>
          <div className="flex items-center gap-2">
            <button
              onClick={() => void handleResetGlobalShortcuts()}
              disabled={savingShortcuts}
              className="studio-btn-secondary flex h-7.5 items-center gap-1.5 rounded-lg px-2.5 text-[11px]"
            >
              <RotateCcw size={12} />
              {t.settings.resetShortcuts}
            </button>
            <button
              onClick={() => void handleSaveGlobalShortcuts()}
              disabled={savingShortcuts || !shortcutsDirty}
              className="studio-btn-primary flex h-7.5 items-center gap-1.5 rounded-lg px-3 text-[11px] disabled:opacity-45"
            >
              <Save size={12} />
              {t.settings.saveShortcuts}
            </button>
          </div>
        </div>

        {/* Customizable Global Shortcuts */}
        <div className="space-y-2.5">
          <div>
            <div className="text-xs font-medium text-[var(--text-primary)]">
              {t.settings.globalShortcutsTitle}
            </div>
            <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
              {t.settings.globalShortcutsHint}
            </p>
          </div>

          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            {(
              [
                ['playPause', t.settings.globalActions.playPause],
                ['next', t.settings.globalActions.next],
                ['prev', t.settings.globalActions.prev],
                ['toggleMini', t.settings.globalActions.toggleMini],
              ] as [GlobalShortcutField, string][]
            ).map(([field, label]) => {
              const isRecording = recordingField === field;
              const value = globalShortcuts[field];
              return (
                <div
                  key={field}
                  className="flex items-center justify-between gap-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-xs"
                >
                  <span className="truncate text-[var(--text-secondary)]">{label}</span>
                  <button
                    type="button"
                    onClick={() => setRecordingField(isRecording ? null : field)}
                    className={`font-mono-num shrink-0 rounded-md border px-2.5 py-1 text-[11px] font-medium transition-[border-color,color] ${
                      isRecording
                        ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                        : value
                          ? 'border-[var(--border-strong)] bg-[var(--bg-surface)] text-[var(--text-primary)] hover:border-[var(--accent)]'
                          : 'border-[var(--border-subtle)] bg-[var(--bg-subtle)] text-[var(--text-muted)] hover:border-[var(--border-strong)]'
                    }`}
                  >
                    {isRecording
                      ? t.settings.pressShortcut
                      : value || t.settings.shortcutDisabled}
                  </button>
                </div>
              );
            })}
          </div>
        </div>

        {/* In-App Shortcuts Reference */}
        <div className="space-y-2 border-t border-[var(--border-subtle)] pt-4">
          <div className="text-xs font-medium text-[var(--text-secondary)]">
            {t.settings.inAppShortcutsTitle}
          </div>
          <div className="grid grid-cols-1 gap-2 text-xs sm:grid-cols-2 lg:grid-cols-3">
            {[
              ['Space', t.settings.shortcuts.playPause],
              ['Ctrl + K', t.settings.shortcuts.commandPalette],
              ['← / →', t.settings.shortcuts.seek],
              ['↑ / ↓', t.settings.shortcuts.volumeCinema],
              ['M', t.settings.shortcuts.mute],
              ['F', t.settings.shortcuts.fullscreen],
              ['A', t.settings.shortcuts.audioTrack],
              ['J / K', t.settings.shortcuts.audioDelay],
              ['G / H', t.settings.shortcuts.subDelay],
              ['S', t.settings.shortcuts.screenshot],
              [', / .', t.settings.shortcuts.frameStep],
              [globalShortcuts.toggleMini || 'Alt + Shift + M', t.settings.shortcuts.miniPlayer],
              ['V', t.settings.shortcuts.visualizerStage],
              ['B', t.settings.shortcuts.visualizerCycle],
            ].map(([key, desc]) => (
              <div
                key={desc}
                className="flex items-center justify-between gap-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2"
              >
                <span className="min-w-0 truncate text-[var(--text-secondary)]">{desc}</span>
                <kbd className="studio-kbd shrink-0 rounded px-1.5 py-0.5 text-[10px]">{key}</kbd>
              </div>
            ))}
          </div>
        </div>
      </section>

      <ConfirmDialog
        open={Boolean(pendingRemoveFolderId)}
        title={t.common.removeFolderTitle}
        message={t.common.confirmRemoveFolder}
        confirmLabel={t.common.confirm}
        cancelLabel={t.cinema.cancel}
        danger
        onConfirm={() => void confirmRemoveFolder()}
        onCancel={() => setPendingRemoveFolderId(null)}
      />
    </div>
  );
}
