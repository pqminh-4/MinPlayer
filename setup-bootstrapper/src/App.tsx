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

function formatGb(bytes: number): string {
  if (!bytes) return '—';
  const gb = bytes / (1024 * 1024 * 1024);
  return `${gb.toFixed(1)} GB`;
}

function applySetupTheme(choice: ThemeChoice) {
  const root = document.documentElement;
  root.style.setProperty('--aurora-1', choice.c1);
  root.style.setProperty('--aurora-2', choice.c2);
  root.style.setProperty('--aurora-3', choice.c3);
}

export default function App() {
  const [lang, setLang] = useState<SetupLang>(() =>
    navigator.language.toLowerCase().startsWith('en') ? 'en' : 'vi',
  );
  const [step, setStep] = useState<WizardStep>('welcome');
  const [ctx, setCtx] = useState<SetupContext | null>(null);
  const [freeBytes, setFreeBytes] = useState(0);

  const [installDir, setInstallDir] = useState('');
  const [desktopShortcut, setDesktopShortcut] = useState(true);
  const [startWithWindows, setStartWithWindows] = useState(false);
  const [registerOpenWith, setRegisterOpenWith] = useState(true);
  const [launchAfter, setLaunchAfter] = useState(true);
  const [selectedTheme, setSelectedTheme] = useState<ThemeChoice['id']>('borealis');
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
  const insufficientSpace = Boolean(ctx && freeBytes > 0 && freeBytes < ctx.requiredBytes);
  const canStartInstall = Boolean(ctx && installDir.trim().length > 0 && !insufficientSpace);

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
      setFreeBytes(0);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      void setupApi.checkDiskSpace(trimmed).then((free) => {
        if (!cancelled) setFreeBytes(free);
      });
    }, 280);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [ctx, installDir]);

  useEffect(() => {
    const choice = SETUP_THEMES.find((x) => x.id === selectedTheme) ?? SETUP_THEMES[0];
    applySetupTheme(choice);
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

  const stepIndex = step === 'welcome' ? 0 : step === 'customize' ? 1 : step === 'installing' ? 2 : 3;
  const stageOrder = ['prepare', 'install', 'personalize', 'done'] as const;
  const currentStageIdx = Math.max(
    0,
    stageOrder.indexOf(progress.stage as (typeof stageOrder)[number]),
  );

  return (
    <div className="setup-frame relative flex h-screen w-screen flex-col overflow-hidden rounded-2xl">
      {/* Living Borealis Obsidian Backdrop */}
      <div className="pointer-events-none absolute inset-0 -z-10 overflow-hidden">
        <div
          className="animate-setup-aurora absolute -top-24 -left-16 h-80 w-96 rounded-full blur-[95px] transition-colors duration-700"
          style={{
            background:
              'radial-gradient(circle, rgba(var(--aurora-1) / 0.36), rgba(var(--aurora-2) / 0.14), transparent 72%)',
          }}
        />
        <div
          className="animate-setup-aurora absolute -right-16 -bottom-24 h-80 w-96 rounded-full blur-[100px] transition-colors duration-700"
          style={{
            background:
              'radial-gradient(circle, rgba(var(--aurora-3) / 0.34), rgba(var(--aurora-2) / 0.16), transparent 74%)',
          }}
        />
      </div>

      {/* Custom Frameless Aurora Setup Titlebar */}
      <header
        data-tauri-drag-region
        className="flex h-11 shrink-0 items-center justify-between border-b border-white/10 bg-slate-950/45 px-4 backdrop-blur-xl"
      >
        <div className="flex items-center gap-2" data-tauri-drag-region>
          <img
            src="/app-icon.png"
            alt="MinPlayer"
            width={24}
            height={24}
            draggable={false}
            className="h-6 w-6 shrink-0 object-contain drop-shadow-[0_0_10px_rgba(var(--aurora-1)/0.45)]"
          />
          <span className="font-display text-xs font-bold tracking-wide text-white">
            Min<span className="setup-accent-text">Player</span> Setup
          </span>
          <span className="font-mono-num rounded bg-white/8 px-1.5 py-0.5 text-[10px] text-slate-300">
            v{ctx?.version || '1.1.2'}
          </span>
        </div>

        {/* 4-Step Progress Dots */}
        <div className="flex items-center gap-1.5" data-tauri-drag-region>
          {[0, 1, 2, 3].map((i) => (
            <div
              key={i}
              className={`h-1.5 rounded-full transition-all duration-300 ${
                i === stepIndex
                  ? 'w-6 bg-[rgb(var(--aurora-1))]'
                  : i < stepIndex
                    ? 'w-2 bg-[rgb(var(--aurora-2))]/70'
                    : 'w-2 bg-white/15'
              }`}
            />
          ))}
        </div>

        {/* Language Toggle + Window Buttons */}
        <div className="no-drag flex items-center gap-1">
          <div className="mr-1.5 flex overflow-hidden rounded-lg border border-white/12 bg-white/[0.04] p-0.5 text-[10px] font-semibold">
            {(['vi', 'en'] as const).map((code) => (
              <button
                key={code}
                onClick={() => setLang(code)}
                className={`rounded-md px-2 py-0.5 uppercase transition ${
                  lang === code ? 'setup-active text-white' : 'text-slate-400 hover:text-white'
                }`}
              >
                {code}
              </button>
            ))}
          </div>
          <button
            onClick={() => setupApi.minimize()}
            className="flex h-7 w-7 items-center justify-center rounded-lg text-slate-300 hover:bg-white/10 hover:text-white"
            aria-label="Minimize"
          >
            <Minus size={14} />
          </button>
          <button
            onClick={() => setupApi.close()}
            disabled={step === 'installing' && !installError}
            className="flex h-7 w-7 items-center justify-center rounded-lg text-slate-300 hover:bg-rose-500/80 hover:text-white disabled:opacity-35"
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
                <div className="relative mb-4 flex h-24 w-24 items-center justify-center">
                  <div
                    aria-hidden="true"
                    className="pointer-events-none absolute -inset-3 rounded-full opacity-65 blur-2xl transition-colors duration-700"
                    style={{
                      background:
                        'radial-gradient(circle, rgba(var(--aurora-1) / 0.55), rgba(var(--aurora-3) / 0.4), transparent 72%)',
                    }}
                  />
                  <img
                    src="/app-icon.png"
                    alt="MinPlayer"
                    width={88}
                    height={88}
                    draggable={false}
                    className="relative z-10 h-[88px] w-[88px] object-contain drop-shadow-[0_14px_32px_rgba(0,0,0,0.65)]"
                  />
                </div>

                <span className="mb-2 inline-flex items-center gap-1.5 rounded-full border border-white/15 bg-white/[0.06] px-3 py-1 text-[11px] font-medium text-cyan-200">
                  <Sparkles size={12} />
                  {t.setupBadge}
                </span>

                <h1 className="font-display text-4xl font-extrabold tracking-tight text-white">
                  Min<span className="setup-accent-text">Player</span>
                </h1>
                <p className="mt-1 text-xs font-medium text-slate-300">{t.authorLine}</p>

                <p className="mt-3 max-w-lg text-xs leading-relaxed text-slate-300/85">
                  {t.welcomeDesc}
                </p>

                {ctx?.existingVersion && (
                  <div className="mt-3 rounded-xl border border-amber-400/35 bg-amber-500/12 px-3.5 py-1.5 text-[11px] text-amber-200">
                    {t.existingDetected} (v{ctx.existingVersion})
                  </div>
                )}

                {/* Trust & Mode Badges */}
                <div className="mt-5 flex flex-wrap items-center justify-center gap-2 text-[11px]">
                  <span className="setup-pill inline-flex items-center gap-1.5 rounded-full px-3 py-1 text-emerald-200">
                    <ShieldCheck size={12} />
                    {ctx?.hasEmbeddedPayload ? t.offlineBadge : t.onlineBadge}
                  </span>
                  <span className="setup-pill inline-flex items-center gap-1.5 rounded-full px-3 py-1 text-cyan-200">
                    <Check size={12} />
                    {t.noUacBadge}
                  </span>
                </div>
              </div>

              <div className="flex items-center justify-between border-t border-white/10 pt-4">
                <button
                  onClick={() =>
                    void setupApi.openExternal(ctx?.repoUrl || 'https://github.com/pqminh-4/MinPlayer')
                  }
                  className="flex items-center gap-1.5 text-xs text-slate-400 hover:text-cyan-200"
                >
                  <ExternalLink size={12} />
                  pqminh-4/MinPlayer
                </button>
                <div className="flex items-center gap-2.5">
                  <button
                    onClick={() => void runInstall()}
                    disabled={!canStartInstall}
                    className="setup-pill rounded-xl px-4 py-2.5 text-xs font-semibold text-slate-100 disabled:cursor-not-allowed disabled:opacity-45"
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
                <h2 className="font-display text-xl font-bold text-white">
                  {t.stepCustomizeTitle}
                </h2>
                <p className="mt-0.5 text-xs text-slate-400">{t.stepCustomizeSub}</p>

                <div className="mt-4 grid grid-cols-12 gap-4">
                  {/* Left: Install Path + Windows Integration Toggles */}
                  <div className="col-span-7 space-y-3">
                    <div className="setup-glass rounded-2xl p-3.5">
                      <div className="mb-1.5 flex items-center justify-between text-[11px]">
                        <span className="font-semibold text-slate-200">{t.installDirLabel}</span>
                        <span className="font-mono-num flex items-center gap-1 text-slate-400">
                          <HardDrive size={11} className="text-cyan-300" />
                          {t.freeSpace}: {formatGb(freeBytes)} • {t.required}
                        </span>
                      </div>
                      <div className="flex gap-2">
                        <input
                          value={installDir}
                          onChange={(e) => setInstallDir(e.target.value)}
                          className="font-mono-num min-w-0 flex-1 rounded-xl border border-white/12 bg-slate-950/60 px-3 py-1.5 text-[11px] text-white outline-none focus:border-cyan-400/50"
                        />
                        <button
                          onClick={() => void handleBrowseInstallDir()}
                          className="setup-pill rounded-xl px-3 py-1.5 text-[11px] font-medium text-slate-200"
                        >
                          {t.browse}
                        </button>
                      </div>
                      {insufficientSpace && (
                        <p className="mt-1.5 flex items-center gap-1 text-[11px] text-rose-300">
                          <AlertTriangle size={12} className="shrink-0" />
                          {t.insufficientDisk}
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
                          className="flex cursor-pointer items-center justify-between rounded-xl border border-white/8 bg-white/[0.03] px-3 py-2 text-xs text-slate-200 transition hover:bg-white/[0.06]"
                        >
                          <span className="pr-2">{label as string}</span>
                          <input
                            type="checkbox"
                            checked={checked as boolean}
                            onChange={(e) => (setter as (v: boolean) => void)(e.target.checked)}
                            className="h-4 w-4 shrink-0 accent-cyan-400"
                          />
                        </label>
                      ))}
                    </div>
                  </div>

                  {/* Right: Live Aurora Theme Picker + Initial Media Folder */}
                  <div className="col-span-5 flex flex-col gap-3">
                    <div className="setup-glass flex-1 rounded-2xl p-3.5">
                      <div className="mb-2.5 flex items-center gap-1.5 text-[11px] font-semibold text-slate-200">
                        <Palette size={13} className="text-[rgb(var(--aurora-1))]" />
                        {t.themePickerLabel}
                      </div>
                      <div className="grid grid-cols-2 gap-2">
                        {SETUP_THEMES.map((th) => {
                          const active = selectedTheme === th.id;
                          return (
                            <button
                              key={th.id}
                              onClick={() => setSelectedTheme(th.id)}
                              className={`flex items-center gap-2 rounded-xl border p-2 text-left transition ${
                                active
                                  ? 'setup-active text-white'
                                  : 'border-white/10 bg-white/[0.03] text-slate-300 hover:bg-white/[0.07]'
                              }`}
                            >
                              <span
                                className="h-6 w-6 shrink-0 rounded-lg ring-1 ring-white/25"
                                style={{ background: th.gradient }}
                              />
                              <span className="truncate text-[11px] font-medium">
                                {lang === 'vi' ? th.nameVi : th.nameEn}
                              </span>
                            </button>
                          );
                        })}
                      </div>
                    </div>

                    <div className="setup-glass rounded-2xl p-3.5">
                      <div className="mb-1.5 flex items-center gap-1.5 text-[11px] font-semibold text-slate-200">
                        <FolderOpen size={13} className="text-[rgb(var(--aurora-2))]" />
                        {t.mediaFolderLabel}
                      </div>
                      <button
                        onClick={() => void handleBrowseMediaDir()}
                        className="setup-pill flex w-full items-center justify-between gap-2 rounded-xl px-3 py-2 text-left text-[11px] text-slate-300"
                      >
                        <span className="truncate">
                          {initialFolder || t.mediaFolderPlaceholder}
                        </span>
                        <span className="shrink-0 font-semibold text-cyan-300">{t.browse}</span>
                      </button>
                    </div>
                  </div>
                </div>
              </div>

              <div className="flex items-center justify-between border-t border-white/10 pt-4">
                <button
                  onClick={() => setStep('welcome')}
                  className="setup-pill flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs text-slate-200"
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
                <div className="setup-glass w-full max-w-lg rounded-3xl border-rose-400/35 p-6 text-center">
                  <AlertTriangle size={34} className="mx-auto text-rose-400" />
                  <h3 className="font-display mt-3 text-lg font-bold text-white">
                    {t.installErrorTitle}
                  </h3>
                  <p className="mt-2 break-words text-xs text-rose-200/90">{installError}</p>
                  <div className="mt-5 flex justify-center gap-2.5">
                    <button
                      onClick={() => setStep('customize')}
                      className="setup-pill rounded-xl px-4 py-2 text-xs text-slate-200"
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
                    <div className="mx-auto mb-3 flex h-14 w-14 items-center justify-center rounded-2xl bg-white/8 text-[rgb(var(--aurora-1))] ring-1 ring-white/15">
                      <Loader2 size={28} className="animate-spin" />
                    </div>
                    <h2 className="font-display text-2xl font-bold text-white">
                      {t.installingTitle}
                    </h2>
                    <p className="mt-1 text-xs text-slate-300">{progress.message || t.installingSub}</p>
                  </div>

                  {/* Luminous Progress Bar */}
                  <div className="space-y-1.5">
                    <div className="flex justify-between text-xs">
                      <span className="text-slate-400">{installDir}</span>
                      <span className="font-mono-num font-bold text-[rgb(var(--aurora-1))]">
                        {progress.percent}%
                      </span>
                    </div>
                    <div className="h-3 w-full overflow-hidden rounded-full bg-white/10">
                      <div
                        className="h-full rounded-full transition-[width] duration-300"
                        style={{
                          width: `${Math.max(5, progress.percent)}%`,
                          background:
                            'linear-gradient(90deg, rgb(var(--aurora-1)), rgb(var(--aurora-2)), rgb(var(--aurora-3)))',
                          boxShadow: '0 0 20px rgba(var(--aurora-1) / 0.75)',
                        }}
                      />
                    </div>
                  </div>

                  {/* 4 Stage Checklist */}
                  <div className="setup-glass grid grid-cols-2 gap-2.5 rounded-2xl p-4 text-xs">
                    {[
                      t.stagePrepare,
                      t.stageInstall,
                      t.stagePersonalize,
                      t.stageDone,
                    ].map((label, idx) => {
                      const done = idx < currentStageIdx || progress.stage === 'done';
                      const active = idx === currentStageIdx && progress.stage !== 'done';
                      return (
                        <div
                          key={idx}
                          className={`flex items-center gap-2 rounded-xl px-3 py-2 ${
                            done
                              ? 'bg-emerald-500/12 text-emerald-200'
                              : active
                                ? 'setup-active text-white'
                                : 'bg-white/[0.03] text-slate-500'
                          }`}
                        >
                          {done ? (
                            <CheckCircle2 size={14} className="shrink-0 text-emerald-400" />
                          ) : active ? (
                            <Loader2 size={14} className="shrink-0 animate-spin text-cyan-300" />
                          ) : (
                            <span className="h-3.5 w-3.5 shrink-0 rounded-full border border-white/20" />
                          )}
                          <span className="truncate">{label}</span>
                        </div>
                      );
                    })}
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
                  className="mb-4 flex h-18 w-18 items-center justify-center rounded-full text-slate-950 shadow-[0_0_55px_rgba(var(--aurora-1)/0.65)]"
                  style={{
                    background:
                      'linear-gradient(135deg, rgb(var(--aurora-1)), rgb(var(--aurora-2)))',
                  }}
                >
                  <Check size={34} strokeWidth={3} />
                </div>

                <h2 className="font-display text-3xl font-extrabold text-white">{t.finishTitle}</h2>
                <p className="mt-1.5 max-w-md text-xs text-slate-300">
                  {launchAfter && !launchError ? t.autoLaunching : t.finishSub}
                </p>
                {launchError && (
                  <p className="mt-2 max-w-md rounded-xl border border-rose-400/35 bg-rose-500/12 px-3 py-1.5 text-xs text-rose-200">
                    {launchError}
                  </p>
                )}

                <div className="setup-glass mt-5 grid w-full max-w-lg grid-cols-2 gap-2.5 rounded-2xl p-4 text-left text-xs">
                  <div>
                    <div className="text-[10px] text-slate-400 uppercase">{t.installDirLabel}</div>
                    <div className="font-mono-num mt-0.5 truncate text-slate-100">{installDir}</div>
                  </div>
                  <div>
                    <div className="text-[10px] text-slate-400 uppercase">Aurora Theme</div>
                    <div className="mt-0.5 font-semibold text-cyan-200 capitalize">
                      {selectedTheme}
                    </div>
                  </div>
                  <div className="col-span-2 flex flex-wrap gap-1.5 pt-1 text-[10px]">
                    {desktopShortcut && (
                      <span className="rounded-full bg-white/10 px-2.5 py-0.5 text-slate-200">
                        ✓ Desktop Shortcut
                      </span>
                    )}
                    {startWithWindows && (
                      <span className="rounded-full bg-white/10 px-2.5 py-0.5 text-slate-200">
                        ✓ Start with Windows
                      </span>
                    )}
                    {registerOpenWith && (
                      <span className="rounded-full bg-white/10 px-2.5 py-0.5 text-cyan-200">
                        ✓ Windows Open With (.mp3/.flac/.mp4/.mkv)
                      </span>
                    )}
                  </div>
                </div>
              </div>

              <div className="flex items-center justify-between border-t border-white/10 pt-4">
                <button
                  onClick={() =>
                    void setupApi.openExternal(ctx?.repoUrl || 'https://github.com/pqminh-4/MinPlayer')
                  }
                  className="flex items-center gap-1.5 text-xs text-slate-400 hover:text-cyan-200"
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
                    className="setup-pill rounded-xl px-4 py-2.5 text-xs text-slate-200"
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
