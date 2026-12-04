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
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 px-4 backdrop-blur-sm"
        >
          <motion.div
            initial={{ opacity: 0, scale: 0.94 }}
            animate={{ opacity: 1, scale: 1 }}
            exit={{ opacity: 0, scale: 0.94 }}
            onClick={(e) => e.stopPropagation()}
            className="aurora-floating w-full max-w-md rounded-3xl p-6"
          >
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2.5">
                <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-amber-400/15 text-amber-300">
                  <Moon size={18} />
                </div>
                <div>
                  <h3 className="font-display text-base font-bold text-white">{t.sleep.title}</h3>
                  <p className="text-[11px] text-slate-400">
                    {t.sleep.subtitle}
                  </p>
                </div>
              </div>
              <button
                onClick={() => setSleepTimerOpen(false)}
                className="rounded-lg p-1.5 text-slate-400 hover:bg-white/10 hover:text-white"
              >
                <X size={16} />
              </button>
            </div>

            <div className="mt-5 grid grid-cols-3 gap-2">
              {PRESET_MINUTES.map((m) => (
                <button
                  key={m}
                  onClick={() => {
                    setSleepTimerMinutes(m);
                    setSleepTimerOpen(false);
                    showToast(`${t.sleep.setMinutesToast} ${m} ${t.sleep.minutes}`, 'success');
                  }}
                  className="aurora-pill flex items-center justify-center gap-1.5 rounded-xl py-2.5 text-xs font-medium text-white"
                >
                  <Clock size={13} className="text-[rgb(var(--aurora-1))]" />
                  {m} {t.sleep.minutes}
                </button>
              ))}
            </div>

            <button
              onClick={() => {
                setSleepTimerEndOfTrack();
                setSleepTimerOpen(false);
                showToast(t.sleep.setEndOfTrackToast, 'success');
              }}
              className="aurora-pill mt-3 w-full rounded-xl py-2.5 text-xs font-medium text-cyan-200"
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
              className="mt-3 flex gap-2"
            >
              <input
                type="number"
                min={1}
                max={600}
                value={customMin}
                onChange={(e) => setCustomMin(e.target.value)}
                className="flex-1 rounded-xl border border-white/12 bg-white/[0.05] px-3 py-2 text-xs text-white outline-none focus:border-cyan-400/50"
                placeholder={t.sleep.customPlaceholder}
              />
              <button type="submit" className="aurora-btn-primary rounded-xl px-4 py-2 text-xs">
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
                className="mt-4 w-full rounded-xl border border-rose-400/35 bg-rose-500/15 py-2 text-xs font-medium text-rose-200 hover:bg-rose-500/25"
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
