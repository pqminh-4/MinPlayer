import { AnimatePresence, motion } from 'framer-motion';
import { ArrowDownToLine, Sparkles, X } from 'lucide-react';
import { useUpdaterStore } from '@/store/useUpdaterStore';
import { useUIStore } from '@/store/useUIStore';
import { getTranslations } from '@/i18n/translations';
import { normalizeVersion } from '@/lib/updaterUtils';

export function UpdateBanner() {
  const { status, availableUpdate, bannerDismissed, modalOpen, setModalOpen, dismissBanner } =
    useUpdaterStore();
  const { cinemaOpen, language } = useUIStore();
  const t = getTranslations(language);

  // Never interrupt fullscreen Cinema Stage; reappear cleanly when user exits Cinema
  const visible =
    status === 'available' &&
    Boolean(availableUpdate) &&
    !bannerDismissed &&
    !modalOpen &&
    !cinemaOpen;

  return (
    <AnimatePresence>
      {visible && availableUpdate && (
        <motion.div
          initial={{ opacity: 0, y: 24, scale: 0.95 }}
          animate={{ opacity: 1, y: 0, scale: 1 }}
          exit={{ opacity: 0, y: 20, scale: 0.95 }}
          transition={{ type: 'spring', stiffness: 320, damping: 26 }}
          className="aurora-floating fixed right-4 bottom-24 z-40 w-[360px] max-w-[calc(100vw-32px)] overflow-hidden rounded-2xl p-4"
        >
          <div
            className="pointer-events-none absolute -top-10 -right-10 h-28 w-28 rounded-full blur-[45px]"
            style={{
              background:
                'radial-gradient(circle, rgba(var(--aurora-1) / 0.5), rgba(var(--aurora-3) / 0.25), transparent 72%)',
            }}
          />

          <div className="relative z-10 flex items-start gap-3">
            <div
              className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl text-slate-950 shadow-lg"
              style={{
                background:
                  'linear-gradient(135deg, rgb(var(--aurora-1)), rgb(var(--aurora-2)))',
              }}
            >
              <Sparkles size={18} strokeWidth={2.3} />
            </div>

            <div className="min-w-0 flex-1">
              <div className="flex items-center justify-between gap-2">
                <span className="text-xs font-bold text-white">
                  {t.updater.availableTitle}
                </span>
                <button
                  onClick={dismissBanner}
                  className="rounded-lg p-1 text-slate-400 hover:bg-white/10 hover:text-white"
                  aria-label="Close update banner"
                >
                  <X size={13} />
                </button>
              </div>
              <p className="mt-0.5 text-[11px] text-slate-300">
                MinPlayer{' '}
                <span className="font-mono-num font-semibold text-[rgb(var(--aurora-1))]">
                  v{normalizeVersion(availableUpdate.version)}
                </span>{' '}
                đã sẵn sàng tải xuống và cài đặt tự động.
              </p>

              <div className="mt-3 flex items-center gap-2">
                <button
                  onClick={() => setModalOpen(true)}
                  className="aurora-btn-primary flex items-center gap-1.5 rounded-xl px-3.5 py-1.5 text-xs"
                >
                  <ArrowDownToLine size={13} />
                  {t.updater.bannerCta}
                </button>
                <button
                  onClick={dismissBanner}
                  className="aurora-pill rounded-xl px-3 py-1.5 text-xs text-slate-300 hover:text-white"
                >
                  {t.updater.remindLater}
                </button>
              </div>
            </div>
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
