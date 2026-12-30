import { useRef, useState } from 'react';
import { useVirtualizer } from '@tanstack/react-virtual';
import { AnimatePresence, motion } from 'framer-motion';
import { BookmarkPlus, Check, GripVertical, ListMusic, Play, Trash2, X } from 'lucide-react';
import { useUIStore } from '@/store/useUIStore';
import { usePlayerStore } from '@/store/usePlayerStore';
import { useLibraryStore } from '@/store/useLibraryStore';
import { ArtworkThumb } from '@/components/common/ArtworkThumb';
import { formatMs } from '@/lib/format';
import { getTranslations } from '@/i18n/translations';

export function QueueDrawer() {
  const { queueOpen, setQueueOpen, language, showToast, openPlaylistInPage } = useUIStore();
  const { queue, queueIndex, currentItem, playMedia, reorderQueue, removeFromQueue, clearQueue } =
    usePlayerStore();
  const createPlaylistFromItems = useLibraryStore((s) => s.createPlaylistFromItems);
  const t = getTranslations(language);

  const [dragIdx, setDragIdx] = useState<number | null>(null);
  const [overIdx, setOverIdx] = useState<number | null>(null);
  const [savingOpen, setSavingOpen] = useState(false);
  const [playlistName, setPlaylistName] = useState('');
  const [saving, setSaving] = useState(false);
  const listScrollRef = useRef<HTMLDivElement>(null);

  const rowVirtualizer = useVirtualizer({
    count: queue.length,
    getScrollElement: () => listScrollRef.current,
    estimateSize: () => 56,
    overscan: 8,
  });

  const openSaveForm = () => {
    const now = new Date();
    const dateStamp = `${String(now.getDate()).padStart(2, '0')}/${String(now.getMonth() + 1).padStart(2, '0')}`;
    setPlaylistName(`Queue ${dateStamp}`);
    setSavingOpen(true);
  };

  const handleSaveAsPlaylist = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = playlistName.trim();
    if (!trimmed || queue.length === 0) return;
    setSaving(true);
    try {
      const pl = await createPlaylistFromItems(
        trimmed,
        queue.map((item) => item.id),
      );
      setSavingOpen(false);
      setPlaylistName('');
      showToast(`${t.player.queueSavedToast} "${pl.name}"`, 'success');
      openPlaylistInPage(pl.id);
    } catch (err) {
      showToast(String(err), 'error');
    } finally {
      setSaving(false);
    }
  };

  const handleDrop = (targetIdx: number) => {
    if (dragIdx !== null && dragIdx !== targetIdx) {
      reorderQueue(dragIdx, targetIdx);
    }
    setDragIdx(null);
    setOverIdx(null);
  };

  return (
    <AnimatePresence>
      {queueOpen && (
        <motion.aside
          initial={{ x: 380, opacity: 0 }}
          animate={{ x: 0, opacity: 1 }}
          exit={{ x: 380, opacity: 0 }}
          transition={{ duration: 0.2, ease: [0.2, 0, 0, 1] }}
          className="studio-floating fixed top-14 right-3.5 bottom-22 z-45 flex w-[364px] max-w-[calc(100vw-24px)] flex-col overflow-hidden rounded-xl"
        >
          <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-4 py-3">
            <div className="flex items-center gap-2">
              <ListMusic size={15} className="text-[var(--accent)]" />
              <h3 className="text-[13px] font-semibold text-[var(--text-primary)]">
                {t.player.queue} (<span className="font-mono-num">{queue.length}</span>)
              </h3>
            </div>
            <div className="flex items-center gap-1">
              {queue.length > 0 && (
                <button
                  onClick={() => (savingOpen ? setSavingOpen(false) : openSaveForm())}
                  className={`flex h-7 items-center gap-1 rounded-md px-2 text-[11px] font-medium transition-[color,border-color] ${
                    savingOpen
                      ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
                      : 'studio-btn-ghost'
                  }`}
                  title={t.player.saveQueueAsPlaylist}
                >
                  <BookmarkPlus size={13} />
                  <span className="hidden sm:inline">{t.player.saveQueueAsPlaylist}</span>
                </button>
              )}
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
                aria-label="Close Queue"
                className="studio-btn-ghost flex h-7 w-7 items-center justify-center rounded-md"
              >
                <X size={15} />
              </button>
            </div>
          </div>

          {savingOpen && queue.length > 0 && (
            <form
              onSubmit={(e) => void handleSaveAsPlaylist(e)}
              className="flex items-center gap-1.5 border-b border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-3 py-2.5"
            >
              <input
                value={playlistName}
                onChange={(e) => setPlaylistName(e.target.value)}
                placeholder={t.player.saveQueuePlaceholder}
                autoFocus
                className="studio-input h-7.5 min-w-0 flex-1 rounded-lg px-2.5 text-xs"
              />
              <button
                type="submit"
                disabled={saving || !playlistName.trim()}
                className="studio-btn-primary flex h-7.5 items-center gap-1 rounded-lg px-2.5 text-xs disabled:opacity-45"
              >
                <Check size={12} />
                {t.common.save}
              </button>
            </form>
          )}

          {queue.length > 1 && (
            <div className="border-b border-[var(--border-subtle)] px-4 py-1.5 text-[10.5px] text-[var(--text-muted)]">
              {t.player.dragToReorder}
            </div>
          )}

          <div ref={listScrollRef} className="flex-1 overflow-y-auto p-2.5">
            {queue.length === 0 ? (
              <div className="flex h-full flex-col items-center justify-center text-center text-xs text-[var(--text-muted)]">
                <ListMusic size={24} className="mb-2 opacity-40" />
                {t.player.queueEmpty}
              </div>
            ) : (
              <div
                className="relative w-full"
                style={{ height: `${rowVirtualizer.getTotalSize()}px` }}
              >
                {rowVirtualizer.getVirtualItems().map((vRow) => {
                  const idx = vRow.index;
                  const item = queue[idx];
                  if (!item) return null;
                  const isCurrent = idx === queueIndex || item.id === currentItem?.id;
                  const isDragging = dragIdx === idx;
                  const isDropTarget = overIdx === idx && dragIdx !== null && dragIdx !== idx;
                  return (
                    <div
                      key={`${item.id}-${idx}`}
                      draggable
                      onDragStart={(e) => {
                        setDragIdx(idx);
                        e.dataTransfer.effectAllowed = 'move';
                        e.dataTransfer.setData('text/plain', String(idx));
                      }}
                      onDragOver={(e) => {
                        e.preventDefault();
                        e.dataTransfer.dropEffect = 'move';
                        if (overIdx !== idx) setOverIdx(idx);
                      }}
                      onDragLeave={() => {
                        if (overIdx === idx) setOverIdx(null);
                      }}
                      onDrop={(e) => {
                        e.preventDefault();
                        handleDrop(idx);
                      }}
                      onDragEnd={() => {
                        setDragIdx(null);
                        setOverIdx(null);
                      }}
                      style={{
                        position: 'absolute',
                        top: 0,
                        left: 0,
                        width: '100%',
                        height: `${vRow.size}px`,
                        transform: `translateY(${vRow.start}px)`,
                      }}
                      className={`group flex items-center gap-2 rounded-lg px-2 py-1.5 transition-[border-color,opacity] ${
                        isCurrent ? 'bg-[var(--accent-soft)]' : 'hover:bg-[var(--bg-subtle)]'
                      } ${isDragging ? 'opacity-45' : ''} ${
                        isDropTarget
                          ? dragIdx !== null && dragIdx < idx
                            ? 'border-b-2 border-[var(--accent)]'
                            : 'border-t-2 border-[var(--accent)]'
                          : 'border border-transparent'
                      }`}
                    >
                      <span
                        title={t.player.dragToReorder}
                        className="cursor-grab text-[var(--text-muted)] opacity-45 transition-opacity group-hover:opacity-100 active:cursor-grabbing"
                      >
                        <GripVertical size={13} />
                      </span>

                      <button
                        onClick={() => void playMedia(item, queue)}
                        className="relative shrink-0"
                      >
                        <ArtworkThumb
                          item={item}
                          className="h-9 w-9"
                          iconSize={15}
                          rounded="rounded-md"
                        />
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
                          className="rounded-md p-1 text-[var(--text-muted)] opacity-0 transition group-hover:opacity-100 focus-visible:opacity-100 hover:bg-[var(--bg-subtle-hover)] hover:text-[var(--danger)]"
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
