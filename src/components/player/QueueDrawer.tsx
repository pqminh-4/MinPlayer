import { AnimatePresence, motion } from 'framer-motion';
import { ListMusic, Play, Trash2, X } from 'lucide-react';
import { useUIStore } from '@/store/useUIStore';
import { usePlayerStore } from '@/store/usePlayerStore';
import { ArtworkThumb } from '@/components/common/ArtworkThumb';
import { formatMs } from '@/lib/format';
import { getTranslations } from '@/i18n/translations';

export function QueueDrawer() {
  const { queueOpen, setQueueOpen, language } = useUIStore();
  const { queue, queueIndex, currentItem, playMedia, removeFromQueue, clearQueue } =
    usePlayerStore();
  const t = getTranslations(language);

  return (
    <AnimatePresence>
      {queueOpen && (
        <motion.aside
          initial={{ x: 400, opacity: 0 }}
          animate={{ x: 0, opacity: 1 }}
          exit={{ x: 400, opacity: 0 }}
          transition={{ type: 'spring', damping: 28, stiffness: 280 }}
          className="aurora-floating fixed top-14 right-3 bottom-24 z-45 flex w-[360px] max-w-[calc(100vw-24px)] flex-col overflow-hidden rounded-2xl"
        >
          <div className="flex items-center justify-between border-b border-white/10 px-4 py-3.5">
            <div className="flex items-center gap-2">
              <ListMusic size={16} className="text-[rgb(var(--aurora-1))]" />
              <h3 className="text-sm font-semibold text-white">
                {t.player.queue} ({queue.length})
              </h3>
            </div>
            <div className="flex items-center gap-1">
              {queue.length > 1 && (
                <button
                  onClick={clearQueue}
                  className="aurora-pill rounded-lg px-2 py-1 text-[11px] text-slate-300 hover:text-rose-300"
                >
                  {t.player.clearQueue}
                </button>
              )}
              <button
                onClick={() => setQueueOpen(false)}
                className="rounded-lg p-1.5 text-slate-400 hover:bg-white/10 hover:text-white"
              >
                <X size={16} />
              </button>
            </div>
          </div>

          <div className="flex-1 overflow-y-auto p-3">
            {queue.length === 0 ? (
              <div className="flex h-full flex-col items-center justify-center text-center text-xs text-slate-400">
                <ListMusic size={28} className="mb-2 opacity-40" />
                {t.player.queueEmpty}
              </div>
            ) : (
              <div className="space-y-1">
                {queue.map((item, idx) => {
                  const isCurrent = idx === queueIndex || item.id === currentItem?.id;
                  return (
                    <div
                      key={`${item.id}-${idx}`}
                      className={`group flex items-center gap-2.5 rounded-xl p-2 transition ${
                        isCurrent
                          ? 'aurora-active-nav'
                          : 'hover:bg-white/[0.06]'
                      }`}
                    >
                      <button
                        onClick={() => void playMedia(item, queue)}
                        className="relative shrink-0"
                      >
                        <ArtworkThumb item={item} className="h-10 w-10" iconSize={16} rounded="rounded-lg" />
                        {!isCurrent && (
                          <div className="absolute inset-0 flex items-center justify-center rounded-lg bg-black/50 opacity-0 transition group-hover:opacity-100">
                            <Play size={13} fill="currentColor" />
                          </div>
                        )}
                      </button>

                      <button
                        onClick={() => void playMedia(item, queue)}
                        className="min-w-0 flex-1 text-left"
                      >
                        <div
                          className={`truncate text-xs font-medium ${
                            isCurrent ? 'text-[rgb(var(--aurora-1))]' : 'text-slate-100'
                          }`}
                        >
                          {item.title}
                        </div>
                        <div className="truncate text-[11px] text-slate-400">
                          {item.artist || item.seriesName || 'MinPlayer'}
                        </div>
                      </button>

                      <span className="font-mono-num text-[11px] text-slate-400">
                        {formatMs(item.durationMs)}
                      </span>

                      {!isCurrent && (
                        <button
                          onClick={() => removeFromQueue(idx)}
                          className="rounded-md p-1 text-slate-500 opacity-0 transition group-hover:opacity-100 hover:bg-white/10 hover:text-rose-300"
                          title={t.player.removeFromQueue}
                        >
                          <Trash2 size={13} />
                        </button>
                      )}
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        </motion.aside>
      )}
    </AnimatePresence>
  );
}
