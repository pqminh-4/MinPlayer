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
          initial={{ x: 380, opacity: 0 }}
          animate={{ x: 0, opacity: 1 }}
          exit={{ x: 380, opacity: 0 }}
          transition={{ duration: 0.2, ease: [0.2, 0, 0, 1] }}
          className="studio-floating fixed top-14 right-3.5 bottom-22 z-45 flex w-[350px] max-w-[calc(100vw-24px)] flex-col overflow-hidden rounded-xl"
        >
          <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-4 py-3">
            <div className="flex items-center gap-2">
              <ListMusic size={15} className="text-[var(--accent)]" />
              <h3 className="text-[13px] font-semibold text-[var(--text-primary)]">
                {t.player.queue} (<span className="font-mono-num">{queue.length}</span>)
              </h3>
            </div>
            <div className="flex items-center gap-1">
              {queue.length > 1 && (
                <button
                  onClick={clearQueue}
                  className="studio-btn-ghost rounded-md px-2 py-1 text-[11px] hover:text-[var(--danger)]"
                >
                  {t.player.clearQueue}
                </button>
              )}
              <button
                onClick={() => setQueueOpen(false)}
                className="studio-btn-ghost flex h-7 w-7 items-center justify-center rounded-md"
              >
                <X size={15} />
              </button>
            </div>
          </div>

          <div className="flex-1 overflow-y-auto p-2.5">
            {queue.length === 0 ? (
              <div className="flex h-full flex-col items-center justify-center text-center text-xs text-[var(--text-muted)]">
                <ListMusic size={24} className="mb-2 opacity-40" />
                {t.player.queueEmpty}
              </div>
            ) : (
              <div className="space-y-0.5">
                {queue.map((item, idx) => {
                  const isCurrent = idx === queueIndex || item.id === currentItem?.id;
                  return (
                    <div
                      key={`${item.id}-${idx}`}
                      className={`group flex items-center gap-2.5 rounded-lg p-2 transition ${
                        isCurrent ? 'bg-[var(--accent-soft)]' : 'hover:bg-[var(--bg-subtle)]'
                      }`}
                    >
                      <button
                        onClick={() => void playMedia(item, queue)}
                        className="relative shrink-0"
                      >
                        <ArtworkThumb item={item} className="h-9 w-9" iconSize={15} rounded="rounded-md" />
                        {!isCurrent && (
                          <div className="absolute inset-0 flex items-center justify-center rounded-md bg-black/50 text-white opacity-0 transition group-hover:opacity-100">
                            <Play size={12} fill="currentColor" />
                          </div>
                        )}
                      </button>

                      <button
                        onClick={() => void playMedia(item, queue)}
                        className="min-w-0 flex-1 text-left"
                      >
                        <div
                          className={`truncate text-xs font-medium ${
                            isCurrent ? 'text-[var(--accent)]' : 'text-[var(--text-primary)]'
                          }`}
                        >
                          {item.title}
                        </div>
                        <div className="truncate text-[11px] text-[var(--text-secondary)]">
                          {item.artist || item.seriesName || 'MinPlayer'}
                        </div>
                      </button>

                      <span className="font-mono-num text-[11px] text-[var(--text-muted)]">
                        {formatMs(item.durationMs)}
                      </span>

                      {!isCurrent && (
                        <button
                          onClick={() => removeFromQueue(idx)}
                          className="rounded-md p-1 text-[var(--text-muted)] opacity-0 transition group-hover:opacity-100 hover:bg-[var(--bg-subtle-hover)] hover:text-[var(--danger)]"
                          title={t.player.removeFromQueue}
                        >
                          <Trash2 size={12} />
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
