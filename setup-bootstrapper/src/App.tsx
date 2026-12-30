import { useEffect, useRef, useState } from 'react';
import { AnimatePresence, motion } from 'framer-motion';
import {
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  Check,
  CheckCircle2,
  ExternalLink,
  FolderOpen,
  HardDrive,
  Loader2,
  Minus,
  Palette,
  Play,
  ShieldCheck,
  Sparkles,
  X,
} from 'lucide-react';
import { SETUP_I18N, SETUP_THEMES, type SetupLang, type ThemeChoice } from './i18n';
import {
  setupApi,
  type InstallOptions,
  type InstallProgressEvent,
  type SetupContext,
} from './bridge';

type WizardStep = 'welcome' | 'customize' | 'installing' | 'finish';

function formatGb(bytes: number | null): string {
  if (bytes === null || bytes <= 0) return '—';
  const gb = bytes / (1024 * 1024 * 1024);
  return `${gb.toFixed(1)} GB`;
}

function resolveSetupMode(themeId: ThemeChoice['id']): 'dark' | 'light' {
  if (themeId === 'light' || themeId === 'dark') return themeId;
  return window.matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark';
}

function applySetupTheme(themeId: ThemeChoice['id']) {
  const root = document.documentElement;
  const resolved = resolveSetupMode(themeId);
  root.setAttribute('data-mode', resolved);
  root.classList.toggle('dark', resolved === 'dark');
  void setupApi.setThemeMode(resolved === 'dark').then((acrylicOk) => {
    root.setAttribute('data-acrylic', acrylicOk ? 'true' : 'false');
  });
}

export default function App() {
  const [lang, setLang] = useState<SetupLang>(() =>
    navigator.language.toLowerCase().startsWith('en') ? 'en' : 'vi',
  );
  const [step, setStep] = useState<WizardStep>('welcome');
  const [ctx, setCtx] = useState<SetupContext | null>(null);
  const [freeBytes, setFreeBytes] = useState<number | null>(null);
  const [checkingSpace, setCheckingSpace] = useState(false);

  const [installDir, setInstallDir] = useState('');
  const [desktopShortcut, setDesktopShortcut] = useState(true);
  const [startWithWindows, setStartWithWindows] = useState(false);
  const [registerOpenWith, setRegisterOpenWith] = useState(true);
  const [launchAfter, setLaunchAfter] = useState(true);
  const [selectedTheme, setSelectedTheme] = useState<ThemeChoice['id']>('dark');
  const [initialFolder, setInitialFolder] = useState<string | null>(null);

  const [progress, setProgress] = useState<InstallProgressEvent>({
    stage: 'prepare',
    percent: 0,
    message: '',
  });
  const [installError, setInstallError] = useState<string | null>(null);
  const [launchError, setLaunchError] = useState<string | null>(null);
  const autoLaunchTimerRef = useRef<number | null>(null);

  const t = SETUP_I18N[lang];
  const invalidDrive = Boolean(ctx && installDir.trim().length > 0 && !checkingSpace && freeBytes === null);
  const insufficientSpace = Boolean(ctx && freeBytes !== null && freeBytes < ctx.requiredBytes);
  const canStartInstall = Boolean(
    ctx && installDir.trim().length > 0 && !checkingSpace && !invalidDrive && !insufficientSpace,
  );
  const selectedThemeMeta = SETUP_THEMES.find((x) => x.id === selectedTheme) ?? SETUP_THEMES[0];

  useEffect(() => {
    let cancelled = false;
    void setupApi.getContext().then((info) => {
      if (cancelled) return;
      setCtx(info);
      setInstallDir(info.defaultInstallDir);
      setFreeBytes(info.freeDiskBytes);
    });
    const unlisten = setupApi.onProgress((ev) => setProgress(ev));
    return () => {
      cancelled = true;
      if (autoLaunchTimerRef.current !== null) {
        window.clearTimeout(autoLaunchTimerRef.current);
      }
      void unlisten.then((fn) => fn());
    };
  }, []);

  useEffect(() => {
    if (!ctx) return;
    const trimmed = installDir.trim();
    if (!trimmed) {
      setFreeBytes(null);
      setCheckingSpace(false);
      return;
    }
    let cancelled = false;
    setCheckingSpace(true);
    const timer = window.setTimeout(() => {
      void setupApi.checkDiskSpace(trimmed).then((free) => {
        if (!cancelled) {
          setFreeBytes(free);
          setCheckingSpace(false);
        }
      });
    }, 280);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [ctx, installDir]);

  useEffect(() => {
    applySetupTheme(selectedTheme);
    if (selectedTheme !== 'system' || !window.matchMedia) return;
    const media = window.matchMedia('(prefers-color-scheme: light)');
    const onChange = () => applySetupTheme('system');
    media.addEventListener('change', onChange);
    return () => media.removeEventListener('change', onChange);
  }, [selectedTheme]);

  const handleBrowseInstallDir = async () => {
    const picked = await setupApi.pickFolder();
    if (!picked) return;
    const trimmed = picked.replace(/[\\/]+$/, '');
    const finalDir = trimmed.toLowerCase().endsWith('minplayer')
      ? trimmed
      : `${trimmed}\\MinPlayer`;
    setInstallDir(finalDir);
    const free = await setupApi.checkDiskSpace(finalDir);
    setFreeBytes(free);
  };

  const handleBrowseMediaDir = async () => {
    const picked = await setupApi.pickFolder();
    if (picked) setInitialFolder(picked);
  };

  const handleLaunchNow = async () => {
    if (autoLaunchTimerRef.current !== null) {
      window.clearTimeout(autoLaunchTimerRef.current);
      autoLaunchTimerRef.current = null;
    }
    setLaunchError(null);
    try {
      await setupApi.launchMinPlayer(installDir);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setLaunchError(`${t.launchFailed}: ${msg}`);
    }
  };

  const runInstall = async () => {
    const trimmedDir = installDir.trim();
    if (!trimmedDir) {
      setInstallError(t.emptyInstallDir);
      return;
    }
    if (invalidDrive) {
      setInstallError(t.invalidDrive);
      return;
    }
    if (insufficientSpace) {
      setInstallError(t.insufficientDisk);
      return;
    }
    setInstallError(null);
    setLaunchError(null);
    setStep('installing');
    setProgress({ stage: 'prepare', percent: 8, message: t.stagePrepare });

    const opts: InstallOptions = {
      installDir: trimmedDir,
      createDesktopShortcut: desktopShortcut,
      startWithWindows,
      registerOpenWith,
      launchAfterInstall: launchAfter,
      theme: selectedTheme,
      language: lang,
      initialFolder,
    };

    try {
      await setupApi.startInstall(opts, (ev) => setProgress(ev));
      setProgress({ stage: 'done', percent: 100, message: t.stageDone });
      setStep('finish');
      if (launchAfter) {
        autoLaunchTimerRef.current = window.setTimeout(() => {
          autoLaunchTimerRef.current = null;
          void setupApi.launchMinPlayer(trimmedDir).catch((err) => {
            const msg = err instanceof Error ? err.message : String(err);
            setLaunchError(`${t.launchFailed}: ${msg}`);
          });
        }, 700);
      }
    } catch (err) {
      setInstallError(err instanceof Error ? err.message : String(err));
    }
  };

  const stepIndex =
    step === 'welcome' ? 0 : step === 'customize' ? 1 : step === 'installing' ? 2 : 3;
  const stageOrder = ['prepare', 'install', 'personalize', 'done'] as const;
  const currentStageIdx = Math.max(
    0,
    stageOrder.indexOf(progress.stage as (typeof stageOrder)[number]),
  );

  return (
    <div className="setup-frame relative flex h-screen w-screen flex-col overflow-hidden rounded-xl">
      {/* Custom Frameless Setup Titlebar */}
      <header
        data-tauri-drag-region
        className="flex h-10 shrink-0 items-center justify-between border-b border-[var(--border-subtle)] bg-[var(--bg-chrome)] px-3.5"
      >
        <div className="flex items-center gap-2" data-tauri-drag-region>
          <img
            src="/app-icon.png"
            alt="MinPlayer"
            width={20}
            height={20}
            draggable={false}
            className="h-5 w-5 shrink-0 rounded-[22%] object-contain"
          />
          <span className="font-display text-xs font-semibold text-[var(--text-primary)]">
            MinPlayer Setup
          </span>
          <span className="font-mono-num rounded border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-1.5 py-0.5 text-[10px] text-[var(--text-muted)]">
            v{ctx?.version || '4.4.0'}
          </span>
        </div>

        {/* 4-Step Progress Dots */}
        <div className="flex items-center gap-1.5" data-tauri-drag-region>
          {[0, 1, 2, 3].map((i) => (
            <div
              key={i}
              className="h-1.5 rounded-full transition-[width] duration-200"
              style={{
                width: i === stepIndex ? '20px' : '8px',
                backgroundColor:
                  i === stepIndex
                    ? 'var(--accent-solid)'
                    : i < stepIndex
                      ? 'var(--accent)'
                      : 'var(--border-strong)',
                opacity: i < stepIndex ? 0.65 : 1,
              }}
            />
          ))}
        </div>

        {/* Language Toggle + Window Buttons */}
        <div className="no-drag flex items-center gap-1">
          <div className="mr-1.5 flex overflow-hidden rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-0.5 text-[10px] font-semibold">
            {(['vi', 'en'] as const).map((code) => (
              <button
                key={code}
                onClick={() => setLang(code)}
                className={`rounded-md px-2 py-0.5 uppercase transition-[color,border-color] ${
                  lang === code
                    ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs'
                    : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                }`}
              >
                {code}
              </button>
            ))}
          </div>
          <button
            onClick={() => setupApi.minimize()}
            className="flex h-7 w-7 items-center justify-center rounded-lg text-[var(--text-secondary)] hover:bg-[var(--bg-subtle-hover)] hover:text-[var(--text-primary)]"
            aria-label="Minimize"
          >
            <Minus size={14} />
          </button>
          <button
            onClick={() => setupApi.close()}
            disabled={step === 'installing' && !installError}
            className="flex h-7 w-7 items-center justify-center rounded-lg text-[var(--text-secondary)] hover:bg-red-500/90 hover:text-white disabled:opacity-35"
            aria-label="Close"
          >
            <X size={14} />
          </button>
        </div>
      </header>

      {/* Main Step Viewport */}
      <main className="relative flex-1 overflow-hidden p-6">
        <AnimatePresence mode="wait">
          {/* STEP 1: WELCOME */}
          {step === 'welcome' && (
            <motion.div
              key="welcome"
              initial={{ opacity: 0, y: 12 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -10 }}
              transition={{ duration: 0.2 }}
              className="flex h-full flex-col justify-between"
            >
              <div className="flex flex-1 flex-col items-center justify-center text-center">
                <img
                  src="/app-icon.png"
                  alt="MinPlayer"
                  width={72}
                  height={72}
                  draggable={false}
                  className="mb-4 h-[72px] w-[72px] rounded-2xl object-contain"
                />

                <h1 className="font-display text-3xl font-bold tracking-tight text-[var(--text-primary)]">
                  MinPlayer
                </h1>
                <p className="mt-1 text-xs text-[var(--text-muted)]">{t.authorLine}</p>

                <p className="mt-3 max-w-md text-xs leading-relaxed text-[var(--text-secondary)]">
                  {t.welcomeDesc}
                </p>

                {ctx?.existingVersion && (
                  <div
                    className="mt-3 rounded-lg border px-3 py-1.5 text-[11px] font-medium"
                    style={{
                      borderColor: 'var(--warning-border)',
                      backgroundColor: 'var(--warning-soft)',
                      color: 'var(--warning)',
                    }}
                  >
                    {t.existingDetected} (v{ctx.existingVersion})
                  </div>
                )}

                <div className="mt-5 flex flex-wrap items-center justify-center gap-2 text-[11px]">
                  <span className="setup-pill inline-flex items-center gap-1.5 rounded-lg px-3 py-1 text-[var(--accent)]">
                    <ShieldCheck size={12} />
                    {ctx?.hasEmbeddedPayload ? t.offlineBadge : t.onlineBadge}
                  </span>
                  <span className="setup-pill inline-flex items-center gap-1.5 rounded-lg px-3 py-1 text-[var(--text-secondary)]">
                    <Check size={12} />
                    {t.noUacBadge}
                  </span>
                </div>
              </div>

              <div className="flex items-center justify-between border-t border-[var(--border-subtle)] pt-4">
                <button
                  onClick={() =>
                    void setupApi.openExternal(ctx?.repoUrl || 'https://github.com/pqminh-4/MinPlayer')
                  }
                  className="flex items-center gap-1.5 text-xs text-[var(--text-muted)] transition-colors hover:text-[var(--accent)]"
                >
                  <ExternalLink size={12} />
                  pqminh-4/MinPlayer
                </button>
                <div className="flex items-center gap-2.5">
                  <button
                    onClick={() => void runInstall()}
                    disabled={!canStartInstall}
                    className="setup-pill rounded-xl px-4 py-2.5 text-xs font-semibold text-[var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-45"
                  >
                    {t.quickInstall}
                  </button>
                  <button
                    onClick={() => setStep('customize')}
                    disabled={!ctx}
                    className="setup-btn-primary flex items-center gap-1.5 rounded-xl px-5 py-2.5 text-xs disabled:cursor-not-allowed disabled:opacity-45"
                  >
                    {t.customizeBtn}
                    <ArrowRight size={14} />
                  </button>
                </div>
              </div>
            </motion.div>
          )}

          {/* STEP 2: CUSTOMIZE & PERSONALIZE */}
          {step === 'customize' && (
            <motion.div
              key="customize"
              initial={{ opacity: 0, x: 18 }}
              animate={{ opacity: 1, x: 0 }}
              exit={{ opacity: 0, x: -18 }}
              transition={{ duration: 0.2 }}
              className="flex h-full flex-col justify-between"
            >
              <div>
                <h2 className="font-display text-xl font-bold text-[var(--text-primary)]">
                  {t.stepCustomizeTitle}
                </h2>
                <p className="mt-0.5 text-xs text-[var(--text-secondary)]">{t.stepCustomizeSub}</p>

                <div className="mt-4 grid grid-cols-12 gap-4">
                  {/* Left: Install Path + Windows Integration Toggles */}
                  <div className="col-span-7 space-y-3">
                    <div className="setup-glass rounded-2xl p-3.5">
                      <div className="mb-1.5 flex items-center justify-between text-[11px]">
                        <span className="font-semibold text-[var(--text-primary)]">
                          {t.installDirLabel}
                        </span>
                        <span className="font-mono-num flex items-center gap-1 text-[var(--text-muted)]">
                          <HardDrive size={11} className="text-[var(--accent-secondary)]" />
                          {t.freeSpace}: {formatGb(freeBytes)} • {t.required}
                        </span>
                      </div>
                      <div className="flex gap-2">
                        <input
                          value={installDir}
                          onChange={(e) => setInstallDir(e.target.value)}
                          className="setup-input font-mono-num min-w-0 flex-1 rounded-xl px-3 py-1.5 text-[11px]"
                        />
                        <button
                          onClick={() => void handleBrowseInstallDir()}
                          className="setup-pill rounded-xl px-3 py-1.5 text-[11px] font-medium text-[var(--text-primary)]"
                        >
                          {t.browse}
                        </button>
                      </div>
                      {(invalidDrive || insufficientSpace) && (
                        <p className="mt-1.5 flex items-center gap-1 text-[11px] text-[var(--danger)]">
                          <AlertTriangle size={12} className="shrink-0" />
                          {invalidDrive ? t.invalidDrive : t.insufficientDisk}
                        </p>
                      )}
                    </div>

                    <div className="setup-glass space-y-2 rounded-2xl p-3.5">
                      {[
                        [desktopShortcut, setDesktopShortcut, t.optDesktop],
                        [startWithWindows, setStartWithWindows, t.optStartup],
                        [registerOpenWith, setRegisterOpenWith, t.optOpenWith],
                        [launchAfter, setLaunchAfter, t.optLaunch],
                      ].map(([checked, setter, label], idx) => (
                        <label
                          key={idx}
                          className="setup-row flex cursor-pointer items-center justify-between rounded-xl px-3 py-2 text-xs"
                        >
                          <span className="pr-2">{label as string}</span>
                          <input
                            type="checkbox"
                            checked={checked as boolean}
                            onChange={(e) => (setter as (v: boolean) => void)(e.target.checked)}
                            className="h-4 w-4 shrink-0 accent-[var(--accent-solid)]"
                          />
                        </label>
                      ))}
                    </div>
                  </div>

                  {/* Right: Live Appearance Mode Picker + Initial Media Folder */}
                  <div className="col-span-5 flex flex-col gap-3">
                    <div className="setup-glass flex-1 rounded-2xl p-3.5">
                      <div className="mb-2.5 flex items-center gap-1.5 text-[11px] font-semibold text-[var(--text-primary)]">
                        <Palette size={13} className="text-[var(--accent)]" />
                        {t.themePickerLabel}
                      </div>
                      <div className="space-y-2">
                        {SETUP_THEMES.map((th) => {
                          const active = selectedTheme === th.id;
                          return (
                            <button
                              key={th.id}
                              onClick={() => setSelectedTheme(th.id)}
                              className={`flex w-full items-center gap-2.5 rounded-lg border p-2 text-left transition-[border-color,color] ${
                                active
                                  ? 'setup-active font-semibold'
                                  : 'border-[var(--border-subtle)] bg-[var(--bg-subtle)] text-[var(--text-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--text-primary)]'
                              }`}
                            >
                              <span
                                className="h-5 w-5 shrink-0 rounded-md border border-[var(--border-strong)]"
                                style={{ background: th.swatch }}
                              />
                              <span className="truncate text-[11px]">
                                {lang === 'vi' ? th.nameVi : th.nameEn}
                              </span>
                            </button>
                          );
                        })}
                      </div>
                    </div>

                    <div className="setup-glass rounded-2xl p-3.5">
                      <div className="mb-1.5 flex items-center gap-1.5 text-[11px] font-semibold text-[var(--text-primary)]">
                        <FolderOpen size={13} className="text-[var(--accent-secondary)]" />
                        {t.mediaFolderLabel}
                      </div>
                      <button
                        onClick={() => void handleBrowseMediaDir()}
                        className="setup-pill flex w-full items-center justify-between gap-2 rounded-xl px-3 py-2 text-left text-[11px] text-[var(--text-secondary)]"
                      >
                        <span className="truncate">
                          {initialFolder || t.mediaFolderPlaceholder}
                        </span>
                        <span className="shrink-0 font-semibold text-[var(--accent)]">
                          {t.browse}
                        </span>
                      </button>
                    </div>
                  </div>
                </div>
              </div>

              <div className="flex items-center justify-between border-t border-[var(--border-subtle)] pt-4">
                <button
                  onClick={() => setStep('welcome')}
                  className="setup-pill flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs text-[var(--text-primary)]"
                >
                  <ArrowLeft size={14} />
                  {t.back}
                </button>
                <button
                  onClick={() => void runInstall()}
                  disabled={!canStartInstall}
                  className="setup-btn-primary flex items-center gap-2 rounded-xl px-6 py-2.5 text-xs disabled:cursor-not-allowed disabled:opacity-45"
                >
                  <Sparkles size={14} />
                  {t.installNow}
                </button>
              </div>
            </motion.div>
          )}

          {/* STEP 3: INSTALLING PROGRESS */}
          {step === 'installing' && (
            <motion.div
              key="installing"
              initial={{ opacity: 0, scale: 0.97 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0 }}
              className="flex h-full flex-col items-center justify-center"
            >
              {installError ? (
                <div
                  className="setup-glass w-full max-w-lg rounded-3xl p-6 text-center"
                  style={{ borderColor: 'var(--danger-border)' }}
                >
                  <AlertTriangle size={34} className="mx-auto text-[var(--danger)]" />
                  <h3 className="font-display mt-3 text-lg font-bold text-[var(--text-primary)]">
                    {t.installErrorTitle}
                  </h3>
                  <p className="mt-2 break-words text-xs text-[var(--danger)]">{installError}</p>
                  <div className="mt-5 flex justify-center gap-2.5">
                    <button
                      onClick={() => setStep('customize')}
                      className="setup-pill rounded-xl px-4 py-2 text-xs text-[var(--text-primary)]"
                    >
                      {t.back}
                    </button>
                    <button
                      onClick={() => void runInstall()}
                      className="setup-btn-primary rounded-xl px-5 py-2 text-xs"
                    >
                      {t.retry}
                    </button>
                  </div>
                </div>
              ) : (
                <div className="w-full max-w-xl space-y-5">
                  <div className="text-center">
                    <div
                      className="mx-auto mb-3 flex h-14 w-14 items-center justify-center rounded-2xl border text-[var(--accent)]"
                      style={{
                        backgroundColor: 'var(--accent-soft)',
                        borderColor: 'var(--accent-border)',
                      }}
                    >
                      <Loader2 size={28} className="animate-spin" />
                    </div>
                    <h2 className="font-display text-2xl font-bold text-[var(--text-primary)]">
                      {t.installingTitle}
                    </h2>
                    <p className="mt-1 text-xs text-[var(--text-secondary)]">
                      {progress.message || t.installingSub}
                    </p>
                  </div>

                  {/* Sequoia Precision Progress Bar */}
                  <div className="space-y-1.5">
                    <div className="flex justify-between text-xs">
                      <span className="truncate pr-3 text-[var(--text-muted)]">{installDir}</span>
                      <span className="font-mono-num font-bold text-[var(--accent)]">
                        {progress.percent}%
                      </span>
                    </div>
                    <div className="h-2.5 w-full overflow-hidden rounded-full bg-[var(--border-subtle)]">
                      <div
                        className="h-full rounded-full transition-[width] duration-300"
                        style={{
                          width: `${Math.max(5, progress.percent)}%`,
                          backgroundColor: 'var(--accent-solid)',
                        }}
                      />
                    </div>
                  </div>

                  {/* 4 Stage Checklist */}
                  <div className="setup-glass grid grid-cols-2 gap-2.5 rounded-2xl p-4 text-xs">
                    {[t.stagePrepare, t.stageInstall, t.stagePersonalize, t.stageDone].map(
                      (label, idx) => {
                        const done = idx < currentStageIdx || progress.stage === 'done';
                        const active = idx === currentStageIdx && progress.stage !== 'done';
                        return (
                          <div
                            key={idx}
                            className={`flex items-center gap-2 rounded-xl border px-3 py-2 ${
                              done
                                ? 'border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--accent)]'
                                : active
                                  ? 'setup-active font-medium'
                                  : 'border-[var(--border-subtle)] bg-[var(--bg-subtle)] text-[var(--text-muted)]'
                            }`}
                          >
                            {done ? (
                              <CheckCircle2
                                size={14}
                                className="shrink-0 text-[var(--accent)]"
                              />
                            ) : active ? (
                              <Loader2
                                size={14}
                                className="shrink-0 animate-spin text-[var(--accent-secondary)]"
                              />
                            ) : (
                              <span className="h-3.5 w-3.5 shrink-0 rounded-full border border-[var(--border-strong)]" />
                            )}
                            <span className="truncate">{label}</span>
                          </div>
                        );
                      },
                    )}
                  </div>
                </div>
              )}
            </motion.div>
          )}

          {/* STEP 4: FINISH */}
          {step === 'finish' && (
            <motion.div
              key="finish"
              initial={{ opacity: 0, scale: 0.96 }}
              animate={{ opacity: 1, scale: 1 }}
              className="flex h-full flex-col justify-between"
            >
              <div className="flex flex-1 flex-col items-center justify-center text-center">
                <div
                  className="mb-4 flex h-14 w-14 items-center justify-center rounded-full shadow-md"
                  style={{
                    backgroundColor: 'var(--accent-solid)',
                    color: 'var(--accent-fg)',
                  }}
                >
                  <Check size={28} strokeWidth={2.5} />
                </div>

                <h2 className="font-display text-3xl font-extrabold text-[var(--text-primary)]">
                  {t.finishTitle}
                </h2>
                <p className="mt-1.5 max-w-md text-xs text-[var(--text-secondary)]">
                  {launchAfter && !launchError ? t.autoLaunching : t.finishSub}
                </p>
                {launchError && (
                  <p
                    className="mt-2 max-w-md rounded-xl border px-3 py-1.5 text-xs"
                    style={{
                      borderColor: 'var(--danger-border)',
                      backgroundColor: 'var(--danger-soft)',
                      color: 'var(--danger)',
                    }}
                  >
                    {launchError}
                  </p>
                )}

                <div className="setup-glass mt-5 grid w-full max-w-lg grid-cols-2 gap-2.5 rounded-2xl p-4 text-left text-xs">
                  <div>
                    <div className="text-[10px] text-[var(--text-muted)] uppercase">
                      {t.installDirLabel}
                    </div>
                    <div className="font-mono-num mt-0.5 truncate text-[var(--text-primary)]">
                      {installDir}
                    </div>
                  </div>
                  <div>
                    <div className="text-[10px] text-[var(--text-muted)] uppercase">
                      {t.themeSummaryLabel}
                    </div>
                    <div className="mt-0.5 font-semibold text-[var(--accent)]">
                      {lang === 'vi' ? selectedThemeMeta.nameVi : selectedThemeMeta.nameEn}
                    </div>
                  </div>
                  <div className="col-span-2 flex flex-wrap gap-1.5 pt-1 text-[10px]">
                    {desktopShortcut && (
                      <span className="rounded-full border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-2.5 py-0.5 text-[var(--text-secondary)]">
                        ✓ {t.finishDesktopBadge}
                      </span>
                    )}
                    {startWithWindows && (
                      <span className="rounded-full border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-2.5 py-0.5 text-[var(--text-secondary)]">
                        ✓ {t.finishStartupBadge}
                      </span>
                    )}
                    {registerOpenWith && (
                      <span className="rounded-full border border-[var(--accent-border)] bg-[var(--accent-soft)] px-2.5 py-0.5 font-medium text-[var(--accent)]">
                        ✓ {t.finishOpenWithBadge}
                      </span>
                    )}
                  </div>
                </div>
              </div>

              <div className="flex items-center justify-between border-t border-[var(--border-subtle)] pt-4">
                <button
                  onClick={() =>
                    void setupApi.openExternal(ctx?.repoUrl || 'https://github.com/pqminh-4/MinPlayer')
                  }
                  className="flex items-center gap-1.5 text-xs text-[var(--text-muted)] transition-colors hover:text-[var(--accent)]"
                >
                  <ExternalLink size={12} />
                  {t.githubLink}
                </button>
                <div className="flex items-center gap-2.5">
                  <button
                    onClick={() => {
                      if (autoLaunchTimerRef.current !== null) {
                        window.clearTimeout(autoLaunchTimerRef.current);
                        autoLaunchTimerRef.current = null;
                      }
                      setupApi.close();
                    }}
                    className="setup-pill rounded-xl px-4 py-2.5 text-xs text-[var(--text-primary)]"
                  >
                    {t.close}
                  </button>
                  <button
                    onClick={() => void handleLaunchNow()}
                    className="setup-btn-primary flex items-center gap-2 rounded-xl px-5 py-2.5 text-xs"
                  >
                    <Play size={14} fill="currentColor" />
                    {t.launchNow}
                  </button>
                </div>
              </div>
            </motion.div>
          )}
        </AnimatePresence>
      </main>
    </div>
  );
}
