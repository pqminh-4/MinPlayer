import { useEffect, useMemo } from 'react';
import { AnimatePresence, motion } from 'framer-motion';
import {
  AlertTriangle,
  ArrowDownToLine,
  ArrowRight,
  CheckCircle2,
  ExternalLink,
  Loader2,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  X,
} from 'lucide-react';
import { useUpdaterStore } from '@/store/useUpdaterStore';
import { useUIStore } from '@/store/useUIStore';
import { tauriApi } from '@/lib/tauri';
import {
  formatBytes,
  formatDownloadSpeed,
  formatReleaseDate,
  GITHUB_RELEASES_URL,
  normalizeVersion,
  parseReleaseNotes,
} from '@/lib/updaterUtils';
import { getTranslations } from '@/i18n/translations';

export function UpdateModal() {
  const {
    status,
    currentVersion,
    availableUpdate,
    progress,
    errorMessage,
    modalOpen,
    setModalOpen,
    startUpdateInstall,
    skipCurrentUpdate,
    dismissBanner,
    checkForUpdates,
  } = useUpdaterStore();

  const { language } = useUIStore();
  const t = getTranslations(language);

  const isBusy =
    status === 'downloading' ||
    status === 'verifying' ||
    status === 'installing' ||
    status === 'restarting';

  useEffect(() => {
    if (!modalOpen || isBusy) return;
    const onEsc = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        setModalOpen(false);
      }
    };
    window.addEventListener('keydown', onEsc);
    return () => window.removeEventListener('keydown', onEsc);
  }, [modalOpen, isBusy, setModalOpen]);

  const sections = useMemo(
    () => parseReleaseNotes(availableUpdate?.body),
    [availableUpdate?.body],
  );

  const stageLabel =
    status === 'downloading'
      ? t.updater.downloading
      : status === 'verifying'
        ? t.updater.verifying
        : status === 'installing'
          ? t.updater.installing
          : status === 'restarting'
            ? t.updater.restarting
            : '';

  return (
    <AnimatePresence>
      {modalOpen && (availableUpdate || status === 'error') && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          onClick={() => {
            if (!isBusy) setModalOpen(false);
          }}
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 px-4 backdrop-blur-md"
        >
          <motion.div
            initial={{ opacity: 0, scale: 0.94, y: 14 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.94, y: 12 }}
            transition={{ type: 'spring', stiffness: 300, damping: 26 }}
            onClick={(e) => e.stopPropagation()}
            className="aurora-floating relative w-full max-w-lg overflow-hidden rounded-3xl p-6"
          >
            {/* Ambient Aurora Header Glow */}
            <div
              className="pointer-events-none absolute -top-20 -right-20 h-56 w-56 rounded-full blur-[75px]"
              style={{
                background:
                  'radial-gradient(circle, rgba(var(--aurora-1) / 0.42), rgba(var(--aurora-2) / 0.25), transparent 72%)',
              }}
            />

            {/* Header */}
            <div className="relative z-10 flex items-start justify-between gap-3">
              <div className="flex items-center gap-3">
                <div
                  className="flex h-11 w-11 shrink-0 items-center justify-center rounded-2xl text-slate-950 shadow-lg"
                  style={{
                    background:
                      'linear-gradient(135deg, rgb(var(--aurora-1)), rgb(var(--aurora-2)), rgb(var(--aurora-3)))',
                  }}
                >
                  <Sparkles size={20} strokeWidth={2.4} />
                </div>
                <div>
                  <div className="flex flex-wrap items-center gap-2">
                    <h2 className="font-display text-lg font-bold text-white">
                      {t.updater.availableTitle}
                    </h2>
                    {availableUpdate?.isSimulated && (
                      <span className="rounded-full border border-amber-400/35 bg-amber-500/15 px-2 py-0.5 text-[10px] font-semibold text-amber-200">
                        Dev Preview
                      </span>
                    )}
                  </div>
                  {availableUpdate && (
                    <div className="mt-1 flex flex-wrap items-center gap-2 text-xs">
                      <span className="font-mono-num rounded-md bg-white/8 px-2 py-0.5 text-slate-300">
                        v{normalizeVersion(currentVersion)}
                      </span>
                      <ArrowRight size={13} className="text-slate-400" />
                      <span className="font-mono-num rounded-md border border-cyan-400/35 bg-cyan-400/15 px-2 py-0.5 font-semibold text-cyan-200">
                        v{normalizeVersion(availableUpdate.version)}
                      </span>
                      {availableUpdate.date && (
                        <span className="text-[11px] text-slate-400">
                          • {formatReleaseDate(availableUpdate.date, language)}
                        </span>
                      )}
                    </div>
                  )}
                </div>
              </div>

              {!isBusy && (
                <button
                  onClick={() => setModalOpen(false)}
                  className="rounded-xl p-1.5 text-slate-400 transition hover:bg-white/10 hover:text-white"
                  aria-label="Close modal"
                >
                  <X size={16} />
                </button>
              )}
            </div>

            {/* Security Trust Pill */}
            <div className="relative z-10 mt-4 inline-flex items-center gap-1.5 rounded-full border border-emerald-400/30 bg-emerald-500/10 px-3 py-1 text-[11px] font-medium text-emerald-200">
              <ShieldCheck size={13} />
              {t.updater.verifiedBadge}
            </div>

            {/* Body: Error / Active Download Progress / Release Notes */}
            <div className="relative z-10 mt-4">
              {status === 'error' ? (
                <div className="rounded-2xl border border-rose-400/30 bg-rose-500/10 p-4 text-xs text-rose-100">
                  <div className="flex items-center gap-2 font-semibold text-rose-200">
                    <AlertTriangle size={16} />
                    {t.updater.errorHeading}
                  </div>
                  <p className="mt-1.5 break-words text-rose-200/85">
                    {errorMessage || t.updater.errorFallback}
                  </p>
                  <div className="mt-4 flex flex-wrap gap-2">
                    <button
                      onClick={() => void checkForUpdates({ silent: false })}
                      className="aurora-btn-primary flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs"
                    >
                      <RefreshCw size={13} />
                      {t.updater.retry}
                    </button>
                    <button
                      onClick={() => void tauriApi.openExternalUrl(GITHUB_RELEASES_URL)}
                      className="aurora-pill flex items-center gap-1.5 rounded-xl px-3.5 py-2 text-xs text-slate-200"
                    >
                      <ExternalLink size={13} />
                      {t.updater.openGithub}
                    </button>
                  </div>
                </div>
              ) : isBusy ? (
                <div className="space-y-4 rounded-2xl border border-white/10 bg-white/[0.04] p-5">
                  <div className="flex items-center justify-between text-xs">
                    <span className="flex items-center gap-2 font-medium text-white">
                      {status === 'restarting' ? (
                        <CheckCircle2 size={15} className="text-emerald-400" />
                      ) : (
                        <Loader2 size={15} className="animate-spin text-[rgb(var(--aurora-1))]" />
                      )}
                      {stageLabel}
                    </span>
                    <span className="font-mono-num font-bold text-[rgb(var(--aurora-1))]">
                      {progress.percent}%
                    </span>
                  </div>

                  {/* Luminous Aurora Progress Bar */}
                  <div className="h-2.5 w-full overflow-hidden rounded-full bg-white/10">
                    <div
                      className="h-full rounded-full transition-[width] duration-200"
                      style={{
                        width: `${Math.max(4, progress.percent)}%`,
                        background:
                          'linear-gradient(90deg, rgb(var(--aurora-1)), rgb(var(--aurora-2)), rgb(var(--aurora-3)))',
                        boxShadow: '0 0 18px rgba(var(--aurora-1) / 0.7)',
                      }}
                    />
                  </div>

                  <div className="font-mono-num flex items-center justify-between text-[11px] text-slate-300">
                    <span>
                      {formatBytes(progress.downloadedBytes)}
                      {progress.totalBytes ? ` / ${formatBytes(progress.totalBytes)}` : ''}
                    </span>
                    <span className="text-cyan-200">
                      {progress.speedBytesPerSec > 0
                        ? formatDownloadSpeed(progress.speedBytesPerSec)
                        : ''}
                    </span>
                  </div>
                </div>
              ) : (
                <div className="max-h-60 space-y-3 overflow-y-auto rounded-2xl border border-white/10 bg-slate-950/45 p-4 text-xs">
                  <div className="text-[11px] font-semibold tracking-wider text-slate-400 uppercase">
                    {t.updater.releaseNotes}
                  </div>
                  {sections.length > 0 ? (
                    sections.map((sec, idx) => (
                      <div key={idx} className="space-y-1.5">
                        {sec.heading && (
                          <div className="font-semibold text-cyan-200">{sec.heading}</div>
                        )}
                        <ul className="space-y-1.5 pl-4 text-slate-200/90">
                          {sec.items.map((line, li) => (
                            <li key={li} className="list-disc leading-relaxed">
                              {line}
                            </li>
                          ))}
                        </ul>
                      </div>
                    ))
                  ) : (
                    <p className="text-slate-300">
                      {t.updater.defaultNotes}
                    </p>
                  )}
                </div>
              )}
            </div>

            {/* Footer Action Buttons */}
            {!isBusy && status !== 'error' && availableUpdate && (
              <div className="relative z-10 mt-5 flex flex-wrap items-center justify-between gap-2">
                <button
                  onClick={skipCurrentUpdate}
                  className="rounded-xl px-3 py-2 text-xs text-slate-400 transition hover:bg-white/[0.06] hover:text-slate-200"
                >
                  {t.updater.skipVersion}
                </button>
                <div className="flex items-center gap-2">
                  <button
                    onClick={() => {
                      dismissBanner();
                      setModalOpen(false);
                    }}
                    className="aurora-pill rounded-xl px-4 py-2 text-xs font-medium text-slate-200 hover:text-white"
                  >
                    {t.updater.remindLater}
                  </button>
                  <button
                    onClick={() => void startUpdateInstall()}
                    className="aurora-btn-primary flex items-center gap-1.5 rounded-xl px-5 py-2 text-xs"
                  >
                    <ArrowDownToLine size={14} />
                    {t.updater.updateNow}
                  </button>
                </div>
              </div>
            )}
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
