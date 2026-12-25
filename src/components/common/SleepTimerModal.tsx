import { useEffect, useState } from 'react';
import { AnimatePresence, motion } from 'framer-motion';
import { Clock, Moon, X } from 'lucide-react';
import { useUIStore } from '@/store/useUIStore';
import { usePlayerStore } from '@/store/usePlayerStore';
import { getTranslations } from '@/i18n/translations';

const PRESET_MINUTES = [15, 30, 45, 60, 90, 120];

export function SleepTimerModal() {
  const { sleepTimerOpen, setSleepTimerOpen, language, showToast } = useUIStore();
  const { sleepTimer, setSleepTimerMinutes, setSleepTimerEndOfTrack, cancelSleepTimer } =
    usePlayerStore();
  const t = getTranslations(language);
  const [customMin, setCustomMin] = useState('25');

  useEffect(() => {
    if (!sleepTimerOpen) return;
    const onEsc = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        setSleepTimerOpen(false);
      }
    };
    window.addEventListener('keydown', onEsc);
    return () => window.removeEventListener('keydown', onEsc);
  }, [sleepTimerOpen, setSleepTimerOpen]);

  return (
    <AnimatePresence>
      {sleepTimerOpen && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          onClick={() => setSleepTimerOpen(false)}
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 px-4 backdrop-blur-[2px]"
        >
          <motion.div
            initial={{ opacity: 0, scale: 0.97 }}
            animate={{ opacity: 1, scale: 1 }}
            exit={{ opacity: 0, scale: 0.97 }}
            transition={{ duration: 0.14 }}
            onClick={(e) => e.stopPropagation()}
            className="studio-floating w-full max-w-md rounded-2xl p-5"
          >
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2.5">
                <div className="flex h-8 w-8 items-center justify-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-subtle)] text-[var(--warning)]">
                  <Moon size={16} />
                </div>
                <div>
                  <h3 className="font-display text-sm font-semibold text-[var(--text-primary)]">
                    {t.sleep.title}
                  </h3>
                  <p className="text-[11px] text-[var(--text-muted)]">{t.sleep.subtitle}</p>
                </div>
              </div>
              <button
                onClick={() => setSleepTimerOpen(false)}
                className="studio-btn-ghost flex h-7 w-7 items-center justify-center rounded-md"
              >
                <X size={15} />
              </button>
            </div>

            <div className="mt-4 grid grid-cols-3 gap-2">
              {PRESET_MINUTES.map((m) => (
                <button
                  key={m}
                  onClick={() => {
                    setSleepTimerMinutes(m);
                    setSleepTimerOpen(false);
                    showToast(`${t.sleep.setMinutesToast} ${m} ${t.sleep.minutes}`, 'success');
                  }}
                  className="studio-btn-secondary flex items-center justify-center gap-1.5 rounded-lg py-2 text-xs"
                >
                  <Clock size={12} className="text-[var(--text-muted)]" />
                  <span className="font-mono-num">{m}</span> {t.sleep.minutes}
                </button>
              ))}
            </div>

            <button
              onClick={() => {
                setSleepTimerEndOfTrack();
                setSleepTimerOpen(false);
                showToast(t.sleep.setEndOfTrackToast, 'success');
              }}
              className="studio-btn-secondary mt-2.5 w-full rounded-lg py-2 text-xs"
            >
              {t.sleep.endOfTrack}
            </button>

            <form
              onSubmit={(e) => {
                e.preventDefault();
                const val = parseInt(customMin, 10);
                if (val > 0 && val <= 600) {
                  setSleepTimerMinutes(val);
                  setSleepTimerOpen(false);
                  showToast(`${t.sleep.setMinutesToast} ${val} ${t.sleep.minutes}`, 'success');
                }
              }}
              className="mt-2.5 flex gap-2"
            >
              <input
                type="number"
                min={1}
                max={600}
                value={customMin}
                onChange={(e) => setCustomMin(e.target.value)}
                className="studio-input h-8 flex-1 rounded-lg px-3 text-xs"
                placeholder={t.sleep.customPlaceholder}
              />
              <button type="submit" className="studio-btn-primary h-8 rounded-lg px-4 text-xs">
                {t.common.set}
              </button>
            </form>

            {sleepTimer.active && (
              <button
                onClick={() => {
                  cancelSleepTimer();
                  setSleepTimerOpen(false);
                  showToast(t.sleep.cancelledToast, 'info');
                }}
                className="mt-3 w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--danger-soft)] py-2 text-xs font-medium text-[var(--danger)] transition hover:opacity-90"
              >
                {t.sleep.cancelTimer}
              </button>
            )}
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
