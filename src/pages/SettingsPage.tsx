import { useEffect, useState } from 'react';
import {
  ArrowDownToLine,
  CheckCircle2,
  Cpu,
  FlaskConical,
  FolderPlus,
  Globe,
  Keyboard,
  Loader2,
  Palette,
  RefreshCw,
  ShieldCheck,
  Trash2,
  XCircle,
} from 'lucide-react';
import { useUIStore } from '@/store/useUIStore';
import { useLibraryStore } from '@/store/useLibraryStore';
import { usePlayerStore } from '@/store/usePlayerStore';
import { useUpdaterStore } from '@/store/useUpdaterStore';
import { AURORA_THEMES } from '@/styles/themes';
import { tauriApi } from '@/lib/tauri';
import { getTranslations } from '@/i18n/translations';
import { GITHUB_REPO_SLUG, normalizeVersion } from '@/lib/updaterUtils';
import { BrandLogo } from '@/components/common/BrandLogo';
import { VisualizerModeIcon } from '@/components/player/VisualizerPicker';
import { VISUALIZER_PALETTES, VISUALIZER_STYLES } from '@/lib/visualizer/presets';

export function SettingsPage() {
  const {
    theme,
    setTheme,
    language,
    setLanguage,
    glassBlur,
    setGlassBlur,
    auroraIntensity,
    setAuroraIntensity,
    audioReactiveAurora,
    setAudioReactiveAurora,
    windowVibrancy,
    setWindowVibrancy,
    minimizeToTray,
    setMinimizeToTray,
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
  const locale = language === 'vi' ? 'vi-VN' : 'en-US';

  // Keep local form inputs in sync when settings finish hydrating asynchronously
  useEffect(() => {
    setLocalTmdb(tmdbApiKey);
  }, [tmdbApiKey]);

  useEffect(() => {
    setLocalFfmpeg(ffmpegPath);
  }, [ffmpegPath]);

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

  const handleRemoveFolder = async (id: string) => {
    if (!window.confirm(t.common.confirmRemoveFolder)) return;
    try {
      await removeFolder(id);
      showToast(t.common.folderRemoved, 'info');
    } catch (e) {
      showToast(String(e), 'error');
    }
  };

  const handleSaveFfmpeg = async () => {
    try {
      const updated = await tauriApi.updateFfmpegPath(localFfmpeg);
      setServerInfo(updated);
      setFfmpegPath(localFfmpeg);
      showToast(
        updated.ffmpegAvailable ? t.settings.ffmpegConnected : t.settings.ffmpegNotFoundAtPath,
        updated.ffmpegAvailable ? 'success' : 'error',
      );
    } catch (e) {
      showToast(String(e), 'error');
    }
  };

  return (
    <div className="h-full space-y-6 overflow-y-auto px-6 pt-6 pb-32">
      <div className="flex items-center gap-3.5">
        <BrandLogo size={46} glow />
        <div>
          <h1 className="font-display text-2xl font-bold text-white">{t.settings.title}</h1>
          <p className="mt-0.5 text-xs text-slate-400">
            MinPlayer v{normalizeVersion(currentVersion)} • Tauri v2 + Rust Media Server + Aurora Frosted Glass
          </p>
        </div>
      </div>

      {/* 1. Aurora Frosted Glass Appearance */}
      <section className="aurora-card space-y-5 rounded-3xl p-6">
        <div className="flex items-center gap-2.5">
          <Palette size={18} className="text-[rgb(var(--aurora-1))]" />
          <h2 className="font-display text-base font-bold text-white">{t.settings.appearance}</h2>
        </div>

        {/* 6 Curated Themes */}
        <div>
          <label className="mb-2.5 block text-xs font-medium text-slate-300">
            {t.settings.themeSelect}
          </label>
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-3">
            {AURORA_THEMES.map((th) => {
              const active = theme === th.id;
              return (
                <button
                  key={th.id}
                  onClick={() => setTheme(th.id)}
                  className={`flex items-center gap-3 rounded-2xl border p-3 text-left transition ${
                    active
                      ? 'aurora-active-nav'
                      : 'border-white/10 bg-white/[0.03] hover:bg-white/[0.07]'
                  }`}
                >
                  <div
                    className="h-11 w-11 shrink-0 rounded-xl shadow-lg ring-1 ring-white/25"
                    style={{ background: th.previewGradient }}
                  />
                  <div className="min-w-0">
                    <div className="truncate text-xs font-semibold text-white">
                      {language === 'vi' ? th.nameVi : th.nameEn}
                    </div>
                    <div className="mt-0.5 line-clamp-2 text-[11px] text-slate-400">
                      {language === 'vi' ? th.descriptionVi : th.descriptionEn}
                    </div>
                  </div>
                </button>
              );
            })}
          </div>
        </div>

        {/* Sliders & Toggles */}
        <div className="grid grid-cols-1 gap-5 md:grid-cols-2">
          <div>
            <div className="mb-1.5 flex justify-between text-xs">
              <span className="text-slate-300">{t.settings.blurStrength}</span>
              <span className="font-mono-num text-cyan-200">{glassBlur}px</span>
            </div>
            <input
              type="range"
              min={14}
              max={44}
              value={glassBlur}
              onChange={(e) => setGlassBlur(parseInt(e.target.value, 10))}
              className="aurora-slider w-full"
            />
          </div>

          <div>
            <div className="mb-1.5 flex justify-between text-xs">
              <span className="text-slate-300">{t.settings.auroraGlow}</span>
              <span className="font-mono-num text-cyan-200">
                {Math.round(auroraIntensity * 100)}%
              </span>
            </div>
            <input
              type="range"
              min={0.3}
              max={1.4}
              step={0.05}
              value={auroraIntensity}
              onChange={(e) => setAuroraIntensity(parseFloat(e.target.value))}
              className="aurora-slider w-full"
            />
          </div>
        </div>

        <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
          <label className="flex cursor-pointer items-center justify-between rounded-2xl border border-white/10 bg-white/[0.03] px-4 py-3 text-xs text-slate-200">
            <span>{t.settings.audioReactive}</span>
            <input
              type="checkbox"
              checked={audioReactiveAurora}
              onChange={(e) => setAudioReactiveAurora(e.target.checked)}
              className="h-4 w-4 accent-cyan-400"
            />
          </label>
          <label className="flex cursor-pointer items-center justify-between rounded-2xl border border-white/10 bg-white/[0.03] px-4 py-3 text-xs text-slate-200">
            <span>{t.settings.windowVibrancy}</span>
            <input
              type="checkbox"
              checked={windowVibrancy}
              onChange={(e) => setWindowVibrancy(e.target.checked)}
              className="h-4 w-4 accent-cyan-400"
            />
          </label>
          <label className="flex cursor-pointer items-center justify-between rounded-2xl border border-white/10 bg-white/[0.03] px-4 py-3 text-xs text-slate-200">
            <span>{t.settings.systemTray}</span>
            <input
              type="checkbox"
              checked={minimizeToTray}
              onChange={(e) => setMinimizeToTray(e.target.checked)}
              className="h-4 w-4 accent-cyan-400"
            />
          </label>
          <div className="flex items-center justify-between rounded-2xl border border-white/10 bg-white/[0.03] px-4 py-3 text-xs text-slate-200">
            <span className="flex items-center gap-2">
              <Globe size={14} className="text-cyan-300" />
              {t.settings.language}
            </span>
            <div className="flex gap-1">
              {(['vi', 'en'] as const).map((code) => (
                <button
                  key={code}
                  onClick={() => setLanguage(code)}
                  className={`rounded-lg px-2.5 py-1 text-[11px] font-semibold uppercase ${
                    language === code
                      ? 'aurora-active-nav text-white'
                      : 'bg-white/5 text-slate-400 hover:text-white'
                  }`}
                >
                  {code}
                </button>
              ))}
            </div>
          </div>
        </div>

        {/* Aurora Visualizer Defaults */}
        <div className="space-y-3.5 border-t border-white/10 pt-5">
          <div>
            <div className="mb-2.5 flex items-center justify-between text-xs">
              <span className="font-medium text-slate-300">
                {t.settings.visualizerDefaultStyle}
              </span>
              <button
                onClick={() => setVisualizerMode(visualizerMode === 'off' ? 'aurora_silk' : 'off')}
                className="text-[11px] text-cyan-200 hover:underline"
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
                    className={`flex items-center gap-2.5 rounded-2xl border p-2.5 text-left transition ${
                      active
                        ? 'aurora-active-nav text-white'
                        : 'border-white/10 bg-white/[0.03] text-slate-300 hover:bg-white/[0.07] hover:text-white'
                    }`}
                  >
                    <VisualizerModeIcon
                      mode={style.id}
                      className={`h-5 w-7 shrink-0 ${
                        active ? 'text-[rgb(var(--aurora-1))]' : 'text-slate-400'
                      }`}
                    />
                    <div className="min-w-0">
                      <div className="truncate text-xs font-semibold">
                        {language === 'vi' ? style.nameVi : style.nameEn}
                      </div>
                      <div className="truncate text-[10px] text-slate-400">
                        {language === 'vi' ? style.tagVi : style.tagEn}
                      </div>
                    </div>
                  </button>
                );
              })}
            </div>
          </div>

          <div>
            <label className="mb-2 block text-xs font-medium text-slate-300">
              {t.settings.visualizerDefaultPalette}
            </label>
            <div className="flex flex-wrap gap-2">
              {VISUALIZER_PALETTES.map((pal) => {
                const active = visualizerSettings.colorScheme === pal.id;
                return (
                  <button
                    key={pal.id}
                    onClick={() => updateVisualizerSettings({ colorScheme: pal.id })}
                    className={`flex items-center gap-2 rounded-xl border px-3 py-1.5 text-xs transition ${
                      active
                        ? 'aurora-active-nav font-semibold text-white'
                        : 'border-white/10 bg-white/[0.03] text-slate-300 hover:bg-white/[0.08] hover:text-white'
                    }`}
                  >
                    <span
                      className="h-3.5 w-3.5 rounded-full ring-1 ring-white/30"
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
      <section className="aurora-card space-y-4 rounded-3xl p-6">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h2 className="font-display text-base font-bold text-white">
            {t.settings.libraryFolders}
          </h2>
          <div className="flex flex-wrap gap-2">
            <button
              onClick={() => void handleAddFolder('mixed')}
              className="aurora-btn-primary flex items-center gap-1.5 rounded-xl px-3.5 py-2 text-xs"
            >
              <FolderPlus size={14} />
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
              className="aurora-pill flex items-center gap-1.5 rounded-xl px-3.5 py-2 text-xs text-slate-200"
            >
              <RefreshCw size={14} />
              {t.settings.rescanAll}
            </button>
          </div>
        </div>

        {folders.length === 0 ? (
          <p className="text-xs text-slate-400">{t.settings.noFoldersLinked}</p>
        ) : (
          <div className="space-y-2">
            {folders.map((f) => (
              <div
                key={f.id}
                className="flex items-center justify-between gap-3 rounded-xl border border-white/10 bg-white/[0.03] px-4 py-2.5 text-xs"
              >
                <div className="min-w-0">
                  <div className="truncate font-medium text-white">{f.path}</div>
                  <div className="text-[11px] text-slate-400 uppercase">{f.kind}</div>
                </div>
                <button
                  onClick={() => void handleRemoveFolder(f.id)}
                  className="rounded-lg p-1.5 text-slate-400 hover:bg-rose-500/20 hover:text-rose-300"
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
      <section className="aurora-card space-y-4 rounded-3xl p-6">
        <div className="flex items-center gap-2.5">
          <Cpu size={18} className="text-[rgb(var(--aurora-2))]" />
          <h2 className="font-display text-base font-bold text-white">
            {t.settings.playbackEngine}
          </h2>
        </div>

        <div className="flex flex-wrap items-center gap-3 rounded-2xl border border-white/10 bg-white/[0.03] px-4 py-3 text-xs">
          {serverInfo?.ffmpegAvailable ? (
            <CheckCircle2 size={16} className="text-emerald-400" />
          ) : (
            <XCircle size={16} className="text-rose-400" />
          )}
          <div className="min-w-0 flex-1">
            <div className="font-medium text-white">
              {serverInfo?.ffmpegAvailable
                ? serverInfo.ffmpegVersion || 'FFmpeg Ready'
                : t.settings.ffmpegNotFound}
            </div>
            <div className="text-[11px] text-slate-400">
              {t.settings.hwAccel}: {serverInfo?.hwEncoder || t.settings.swFallback} • Local Media Engine:{' '}
              <span className="font-mono-num text-cyan-200">{serverInfo?.baseUrl || 'Preview'}</span>
            </div>
          </div>
        </div>

        <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
          <div>
            <label className="mb-1.5 block text-xs text-slate-300">
              {t.settings.ffmpegCustomPathLabel}
            </label>
            <div className="flex gap-2">
              <input
                value={localFfmpeg}
                onChange={(e) => setLocalFfmpeg(e.target.value)}
                placeholder="C:\ffmpeg\bin\ffmpeg.exe"
                className="min-w-0 flex-1 rounded-xl border border-white/12 bg-white/[0.05] px-3 py-2 text-xs text-white outline-none focus:border-cyan-400/50"
              />
              <button
                onClick={() => void handleSaveFfmpeg()}
                className="aurora-pill rounded-xl px-3.5 py-2 text-xs text-cyan-200"
              >
                {t.common.apply}
              </button>
            </div>
          </div>

          <div>
            <label className="mb-1.5 block text-xs text-slate-300">{t.settings.tmdbLabel}</label>
            <div className="flex gap-2">
              <input
                type="password"
                value={localTmdb}
                onChange={(e) => setLocalTmdb(e.target.value)}
                placeholder={t.settings.tmdbPlaceholder}
                className="min-w-0 flex-1 rounded-xl border border-white/12 bg-white/[0.05] px-3 py-2 text-xs text-white outline-none focus:border-cyan-400/50"
              />
              <button
                onClick={() => {
                  setTmdbApiKey(localTmdb.trim());
                  showToast(t.settings.tmdbSaved, 'success');
                }}
                className="aurora-pill rounded-xl px-3.5 py-2 text-xs text-cyan-200"
              >
                {t.common.save}
              </button>
            </div>
          </div>
        </div>

        <div>
          <div className="mb-1.5 flex justify-between text-xs">
            <span className="text-slate-300">{t.settings.crossfadeLabel}</span>
            <span className="font-mono-num text-cyan-200">{crossfadeSeconds}s</span>
          </div>
          <input
            type="range"
            min={0}
            max={12}
            value={crossfadeSeconds}
            onChange={(e) => setCrossfadeSeconds(parseInt(e.target.value, 10))}
            className="aurora-slider w-full max-w-md"
          />
        </div>
      </section>

      {/* 4. Application Auto-Update (GitHub Releases + Ed25519) */}
      <section className="aurora-card space-y-4 rounded-3xl p-6">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2.5">
            <ArrowDownToLine size={18} className="text-[rgb(var(--aurora-1))]" />
            <h2 className="font-display text-base font-bold text-white">
              {t.updater.sectionTitle}
            </h2>
          </div>
          <span className="inline-flex items-center gap-1.5 rounded-full border border-emerald-400/30 bg-emerald-500/10 px-2.5 py-1 text-[11px] text-emerald-200">
            <ShieldCheck size={12} />
            {t.updater.verifiedBadge}
          </span>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-4 rounded-2xl border border-white/10 bg-white/[0.03] px-4 py-3.5 text-xs">
          <div className="space-y-1">
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-slate-400">{t.updater.currentVersion}:</span>
              <span className="font-mono-num rounded-md bg-white/10 px-2 py-0.5 font-semibold text-white">
                v{normalizeVersion(currentVersion)}
              </span>
              {updaterStatus === 'available' && availableUpdate ? (
                <button
                  onClick={() => setUpdateModalOpen(true)}
                  className="aurora-active-nav font-mono-num rounded-full px-2.5 py-0.5 text-[11px] font-semibold text-cyan-200"
                >
                  {t.updater.newVersionPill} v{normalizeVersion(availableUpdate.version)} →
                </button>
              ) : updaterStatus === 'up_to_date' ? (
                <span className="text-emerald-300">• {t.updater.upToDate}</span>
              ) : null}
            </div>
            <div className="text-[11px] text-slate-400">
              {t.updater.sourceLabel}:{' '}
              <span className="font-mono-num text-cyan-200">
                github.com/{GITHUB_REPO_SLUG}
              </span>{' '}
              • {t.updater.lastChecked}:{' '}
              {lastCheckedAt ? new Date(lastCheckedAt).toLocaleString(locale) : t.updater.neverChecked}
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button
              onClick={() => void checkForUpdates({ silent: false })}
              disabled={updaterStatus === 'checking'}
              className="aurora-btn-primary flex items-center gap-1.5 whitespace-nowrap rounded-xl px-4 py-2 text-xs disabled:opacity-50"
            >
              {updaterStatus === 'checking' ? (
                <Loader2 size={14} className="animate-spin" />
              ) : (
                <RefreshCw size={14} />
              )}
              {updaterStatus === 'checking' ? t.updater.checking : t.updater.checkNow}
            </button>

            {import.meta.env.DEV && (
              <button
                onClick={triggerSimulatedUpdate}
                className="aurora-pill flex items-center gap-1.5 whitespace-nowrap rounded-xl px-3.5 py-2 text-xs text-amber-200 hover:text-white"
              >
                <FlaskConical size={13} />
                {t.updater.simulateDev}
              </button>
            )}
          </div>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3">
          <label className="flex flex-1 cursor-pointer items-center justify-between rounded-2xl border border-white/10 bg-white/[0.03] px-4 py-3 text-xs text-slate-200">
            <span>{t.updater.autoCheckLabel}</span>
            <input
              type="checkbox"
              checked={autoCheckEnabled}
              onChange={(e) => setAutoCheckEnabled(e.target.checked)}
              className="ml-3 h-4 w-4 accent-cyan-400"
            />
          </label>

          {skippedVersion && (
            <button
              onClick={clearSkippedVersion}
              className="aurora-pill whitespace-nowrap rounded-xl px-3.5 py-2.5 text-xs text-slate-300 hover:text-white"
            >
              {t.updater.clearSkipped} (v{normalizeVersion(skippedVersion)})
            </button>
          )}
        </div>
      </section>

      {/* 5. Keyboard Shortcuts Reference */}
      <section className="aurora-card rounded-3xl p-6">
        <div className="mb-4 flex items-center gap-2">
          <Keyboard size={17} className="text-[rgb(var(--aurora-3))]" />
          <h2 className="font-display text-base font-bold text-white">
            {t.settings.shortcutsTitle}
          </h2>
        </div>
        <div className="grid grid-cols-1 gap-2 text-xs sm:grid-cols-2 lg:grid-cols-3">
          {[
            ['Space', t.settings.shortcuts.playPause],
            ['Ctrl + K', t.settings.shortcuts.commandPalette],
            ['← / →', t.settings.shortcuts.seek],
            ['M', t.settings.shortcuts.mute],
            ['F', t.settings.shortcuts.fullscreen],
            ['A', t.settings.shortcuts.audioTrack],
            ['J / K', t.settings.shortcuts.audioDelay],
            ['G / H', t.settings.shortcuts.subDelay],
            ['S', t.settings.shortcuts.screenshot],
            [', / .', t.settings.shortcuts.frameStep],
            ['Alt + Shift + M', t.settings.shortcuts.miniPlayer],
            ['V', t.settings.shortcuts.visualizerStage],
            ['B', t.settings.shortcuts.visualizerCycle],
          ].map(([key, desc]) => (
            <div
              key={key}
              className="flex items-center justify-between rounded-xl border border-white/8 bg-white/[0.03] px-3 py-2"
            >
              <span className="text-slate-300">{desc}</span>
              <kbd className="font-mono-num rounded-md border border-white/15 bg-white/8 px-2 py-0.5 text-[10px] text-cyan-200">
                {key}
              </kbd>
            </div>
          ))}
        </div>
      </section>
    </div>
  );
}
