import { AnimatePresence, motion } from 'framer-motion';
import { ArrowDownToLine, X } from 'lucide-react';
import { BrandLogo } from '@/components/common/BrandLogo';
import { useUpdaterStore } from '@/store/useUpdaterStore';
import { useUIStore } from '@/store/useUIStore';
import { getTranslations } from '@/i18n/translations';
import { normalizeVersion } from '@/lib/updaterUtils';

export function UpdateBanner() {
  const { status, availableUpdate, bannerDismissed, modalOpen, setModalOpen, dismissBanner } =
    useUpdaterStore();
  const { cinemaOpen, language } = useUIStore();
  const t = getTranslations(language);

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
          initial={{ opacity: 0, y: 16 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: 12 }}
          transition={{ duration: 0.18 }}
          className="studio-floating fixed right-4 bottom-24 z-45 w-[348px] max-w-[calc(100vw-32px)] overflow-hidden rounded-xl p-4"
        >
          <div className="flex items-start gap-3">
            <BrandLogo size={36} />

            <div className="min-w-0 flex-1">
              <div className="flex items-center justify-between gap-2">
                <span className="text-xs font-semibold text-[var(--text-primary)]">
                  {t.updater.availableTitle}
                </span>
                <button
                  onClick={dismissBanner}
                  className="studio-btn-ghost rounded p-1"
                  aria-label="Close update banner"
                >
                  <X size={13} />
                </button>
              </div>
              <p className="mt-0.5 text-[11px] text-[var(--text-secondary)]">
                MinPlayer{' '}
                <span className="font-mono-num font-semibold text-[var(--accent)]">
                  v{normalizeVersion(availableUpdate.version)}
                </span>{' '}
                {t.updater.readyToInstallText}
              </p>

              <div className="mt-3 flex items-center gap-2">
                <button
                  onClick={() => setModalOpen(true)}
                  className="studio-btn-primary flex h-7 items-center gap-1.5 rounded-md px-3 text-xs"
                >
                  <ArrowDownToLine size={12} />
                  {t.updater.bannerCta}
                </button>
                <button
                  onClick={dismissBanner}
                  className="studio-btn-secondary h-7 rounded-md px-2.5 text-xs"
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
