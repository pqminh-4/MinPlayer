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
  X,
} from 'lucide-react';
import { BrandLogo } from '@/components/common/BrandLogo';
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
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 px-4 backdrop-blur-[2px]"
        >
          <motion.div
            initial={{ opacity: 0, scale: 0.97, y: 8 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.97, y: 8 }}
            transition={{ duration: 0.16 }}
            onClick={(e) => e.stopPropagation()}
            className="studio-floating relative w-full max-w-lg overflow-hidden rounded-2xl p-6"
          >
            {/* Header */}
            <div className="flex items-start justify-between gap-3">
              <div className="flex items-center gap-3">
                <BrandLogo size={40} />
                <div>
                  <div className="flex flex-wrap items-center gap-2">
                    <h2 className="font-display text-base font-semibold text-[var(--text-primary)]">
                      {t.updater.availableTitle}
                    </h2>
                    {availableUpdate?.isSimulated && (
                      <span className="rounded border border-[var(--border-subtle)] bg-[var(--warning-soft)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--warning)]">
                        Dev Preview
                      </span>
                    )}
                  </div>
                  {availableUpdate && (
                    <div className="mt-1 flex flex-wrap items-center gap-1.5 text-xs">
                      <span className="font-mono-num rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 text-[var(--text-secondary)]">
                        v{normalizeVersion(currentVersion)}
                      </span>
                      <ArrowRight size={12} className="text-[var(--text-muted)]" />
                      <span className="font-mono-num rounded border border-[var(--accent-border)] bg-[var(--accent-soft)] px-1.5 py-0.5 font-semibold text-[var(--accent)]">
                        v{normalizeVersion(availableUpdate.version)}
                      </span>
                      {availableUpdate.date && (
                        <span className="text-[11px] text-[var(--text-muted)]">
                          · {formatReleaseDate(availableUpdate.date, language)}
                        </span>
                      )}
                    </div>
                  )}
                </div>
              </div>

              {!isBusy && (
                <button
                  onClick={() => setModalOpen(false)}
                  className="studio-btn-ghost flex h-7 w-7 items-center justify-center rounded-md"
                  aria-label="Close modal"
                >
                  <X size={15} />
                </button>
              )}
            </div>

            <div className="mt-4 inline-flex items-center gap-1.5 rounded-md border border-[var(--accent-border)] bg-[var(--accent-soft)] px-2.5 py-1 text-[11px] font-medium text-[var(--accent)]">
              <ShieldCheck size={12} />
              {t.updater.verifiedBadge}
            </div>

            <div className="mt-4">
              {status === 'error' ? (
                <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--danger-soft)] p-4 text-xs">
                  <div className="flex items-center gap-2 font-semibold text-[var(--danger)]">
                    <AlertTriangle size={15} />
                    {t.updater.errorHeading}
                  </div>
                  <p className="mt-1.5 break-words text-[var(--text-secondary)]">
                    {errorMessage || t.updater.errorFallback}
                  </p>
                  <div className="mt-4 flex flex-wrap gap-2">
                    <button
                      onClick={() => void checkForUpdates({ silent: false })}
                      className="studio-btn-primary flex h-8 items-center gap-1.5 rounded-lg px-3.5 text-xs"
                    >
                      <RefreshCw size={12} />
                      {t.updater.retry}
                    </button>
                    <button
                      onClick={() => void tauriApi.openExternalUrl(GITHUB_RELEASES_URL)}
                      className="studio-btn-secondary flex h-8 items-center gap-1.5 rounded-lg px-3 text-xs"
                    >
                      <ExternalLink size={12} />
                      {t.updater.openGithub}
                    </button>
                  </div>
                </div>
              ) : isBusy ? (
                <div className="space-y-3.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-4">
                  <div className="flex items-center justify-between text-xs">
                    <span className="flex items-center gap-2 font-medium text-[var(--text-primary)]">
                      {status === 'restarting' ? (
                        <CheckCircle2 size={14} className="text-[var(--accent)]" />
                      ) : (
                        <Loader2 size={14} className="animate-spin text-[var(--accent)]" />
                      )}
                      {stageLabel}
                    </span>
                    <span className="font-mono-num font-semibold text-[var(--accent)]">
                      {progress.percent}%
                    </span>
                  </div>

                  <div className="h-2 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                    <div
                      className="h-full rounded-full bg-[var(--accent-solid)] transition-[width] duration-200"
                      style={{ width: `${Math.max(4, progress.percent)}%` }}
                    />
                  </div>

                  <div className="font-mono-num flex items-center justify-between text-[11px] text-[var(--text-muted)]">
                    <span>
                      {formatBytes(progress.downloadedBytes)}
                      {progress.totalBytes ? ` / ${formatBytes(progress.totalBytes)}` : ''}
                    </span>
                    <span className="text-[var(--text-secondary)]">
                      {progress.speedBytesPerSec > 0
                        ? formatDownloadSpeed(progress.speedBytesPerSec)
                        : ''}
                    </span>
                  </div>
                </div>
              ) : (
                <div className="max-h-60 space-y-3 overflow-y-auto rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-4 text-xs">
                  <div className="text-[11px] font-medium text-[var(--text-muted)]">
                    {t.updater.releaseNotes}
                  </div>
                  {sections.length > 0 ? (
                    sections.map((sec, idx) => (
                      <div key={idx} className="space-y-1">
                        {sec.heading && (
                          <div className="font-semibold text-[var(--text-primary)]">{sec.heading}</div>
                        )}
                        <ul className="space-y-1 pl-4 text-[var(--text-secondary)]">
                          {sec.items.map((line, li) => (
                            <li key={li} className="list-disc leading-relaxed">
                              {line}
                            </li>
                          ))}
                        </ul>
                      </div>
                    ))
                  ) : (
                    <p className="text-[var(--text-secondary)]">{t.updater.defaultNotes}</p>
                  )}
                </div>
              )}
            </div>

            {!isBusy && status !== 'error' && availableUpdate && (
              <div className="mt-5 flex flex-wrap items-center justify-between gap-2">
                <button
                  onClick={skipCurrentUpdate}
                  className="studio-btn-ghost rounded-lg px-2.5 py-1.5 text-xs"
                >
                  {t.updater.skipVersion}
                </button>
                <div className="flex items-center gap-2">
                  <button
                    onClick={() => {
                      dismissBanner();
                      setModalOpen(false);
                    }}
                    className="studio-btn-secondary h-8 rounded-lg px-3.5 text-xs"
                  >
                    {t.updater.remindLater}
                  </button>
                  <button
                    onClick={() => void startUpdateInstall()}
                    className="studio-btn-primary flex h-8 items-center gap-1.5 rounded-lg px-4 text-xs"
                  >
                    <ArrowDownToLine size={13} />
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
