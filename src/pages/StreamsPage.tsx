import { useEffect, useMemo, useState } from 'react';
import { AnimatePresence, motion } from 'framer-motion';
import {
  ClipboardPaste,
  FileUp,
  Globe,
  Play,
  Plus,
  Radio,
  Search,
  Trash2,
  Tv,
  X,
} from 'lucide-react';
import { useLibraryStore } from '@/store/useLibraryStore';
import { usePlayerStore } from '@/store/usePlayerStore';
import { useUIStore } from '@/store/useUIStore';
import { matchesVietnameseQuery } from '@/lib/textNormalize';
import { tauriApi, type ParsedM3uEntry } from '@/lib/tauri';
import { getTranslations } from '@/i18n/translations';

const FEATURED_FREE_STREAMS = [
  {
    title: 'SomaFM — Groove Salad (Ambient / Chill)',
    url: 'https://ice1.somafm.com/groovesalad-128-mp3',
    genre: 'Radio · Ambient',
  },
  {
    title: 'SomaFM — Space Station Soma (Electronic)',
    url: 'https://ice1.somafm.com/spacestation-128-mp3',
    genre: 'Radio · Electronic',
  },
  {
    title: 'SomaFM — Deep Space One (Focus)',
    url: 'https://ice1.somafm.com/deepspaceone-128-mp3',
    genre: 'Radio · Deep Ambient',
  },
  {
    title: 'Big Buck Bunny — HLS Adaptive Cinema Demo',
    url: 'https://test-streams.mux.dev/x36xhzz/x36xhzz.m3u8',
    genre: 'Cinema · HLS Stream',
  },
];

export function StreamsPage() {
  const { items, addStream, batchAddStreams, deleteMediaItem } = useLibraryStore();
  const { playMedia, currentItem } = usePlayerStore();
  const { language, showToast } = useUIStore();
  const t = getTranslations(language);

  const [title, setTitle] = useState('');
  const [url, setUrl] = useState('');
  const [genre, setGenre] = useState('');
  const [importing, setImporting] = useState(false);

  const [streamQuery, setStreamQuery] = useState('');
  const [selectedGroup, setSelectedGroup] = useState<string>('__all__');
  const [visibleLimit, setVisibleLimit] = useState(120);

  const [pasteOpen, setPasteOpen] = useState(false);
  const [m3uText, setM3uText] = useState('');
  const [parsedEntries, setParsedEntries] = useState<ParsedM3uEntry[]>([]);

  const streams = useMemo(() => items.filter((i) => i.mediaType === 'stream'), [items]);

  const streamGroups = useMemo(() => {
    const set = new Set<string>();
    for (const s of streams) {
      if (s.genre && s.genre.trim()) set.add(s.genre.trim());
    }
    return Array.from(set).sort((a, b) => a.localeCompare(b));
  }, [streams]);

  const filteredStreams = useMemo(() => {
    const q = streamQuery.trim();
    return streams.filter((s) => {
      if (selectedGroup !== '__all__' && (s.genre || '').trim() !== selectedGroup) {
        return false;
      }
      if (!q) return true;
      return (
        matchesVietnameseQuery(s.title, q) ||
        matchesVietnameseQuery(s.genre || '', q) ||
        matchesVietnameseQuery(s.streamUrl || '', q)
      );
    });
  }, [streams, streamQuery, selectedGroup]);

  useEffect(() => {
    setVisibleLimit(120);
  }, [streamQuery, selectedGroup]);

  useEffect(() => {
    if (!pasteOpen) return;
    const onEsc = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        setPasteOpen(false);
      }
    };
    window.addEventListener('keydown', onEsc);
    return () => window.removeEventListener('keydown', onEsc);
  }, [pasteOpen]);

  useEffect(() => {
    if (!pasteOpen) return;
    const trimmed = m3uText.trim();
    if (!trimmed) {
      setParsedEntries([]);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      void tauriApi
        .parseM3uText(trimmed)
        .then((res) => {
          if (!cancelled) setParsedEntries(res);
        })
        .catch(() => {
          if (!cancelled) setParsedEntries([]);
        });
    }, 150);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [pasteOpen, m3uText]);

  const handleAddAndPlay = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!url.trim()) return;
    try {
      const saved = await addStream(
        title.trim() || t.player.onlineStream,
        url.trim(),
        genre.trim() || t.streams.defaultCategory,
      );
      setTitle('');
      setUrl('');
      await playMedia(saved, [saved, ...streams]);
      showToast(`${t.streams.savedAndPlaying} "${saved.title}"`, 'success');
    } catch (err) {
      showToast(String(err), 'error');
    }
  };

  const handleImportM3u = async () => {
    const file = await tauriApi.pickM3uFile();
    if (!file) return;
    setImporting(true);
    try {
      const entries = await tauriApi.parseM3uFile(file);
      const batch = entries.map((e) => ({
        title: e.title,
        url: e.url,
        genre: e.group || 'IPTV / M3U',
      }));
      const added = await batchAddStreams(batch);
      showToast(
        `${t.streams.importedM3uPrefix} ${added} ${t.streams.importedM3uSuffix}`,
        'success',
      );
    } catch (err) {
      showToast(String(err), 'error');
    } finally {
      setImporting(false);
    }
  };

  const handleImportPastedM3u = async () => {
    if (parsedEntries.length === 0) return;
    setImporting(true);
    try {
      const batch = parsedEntries.map((e) => ({
        title: e.title,
        url: e.url,
        genre: e.group || 'IPTV / M3U',
      }));
      const added = await batchAddStreams(batch);
      setPasteOpen(false);
      setM3uText('');
      setParsedEntries([]);
      showToast(
        `${t.streams.importedM3uPrefix} ${added} ${t.streams.importedM3uSuffix}`,
        'success',
      );
    } catch (err) {
      showToast(String(err), 'error');
    } finally {
      setImporting(false);
    }
  };

  const handleQuickPreset = async (preset: (typeof FEATURED_FREE_STREAMS)[number]) => {
    try {
      const existing = streams.find((s) => s.streamUrl === preset.url);
      const item = existing ?? (await addStream(preset.title, preset.url, preset.genre));
      const freshStreams = useLibraryStore
        .getState()
        .items.filter((i) => i.mediaType === 'stream');
      await playMedia(item, freshStreams.length > 0 ? freshStreams : [item]);
    } catch (err) {
      showToast(String(err), 'error');
    }
  };

  return (
    <div className="h-full space-y-7 overflow-y-auto px-7 pt-6 pb-32">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="font-display text-2xl font-semibold tracking-tight text-[var(--text-primary)]">
            {t.streams.title}
          </h1>
          <p className="mt-0.5 text-xs text-[var(--text-secondary)]">{t.streams.subtitle}</p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button
            onClick={() => setPasteOpen(true)}
            disabled={importing}
            className="studio-btn-secondary flex h-8 items-center gap-1.5 rounded-lg px-3.5 text-xs"
          >
            <ClipboardPaste size={14} />
            {t.streams.pasteM3u}
          </button>
          <button
            onClick={() => void handleImportM3u()}
            disabled={importing}
            className="studio-btn-secondary flex h-8 items-center gap-1.5 rounded-lg px-3.5 text-xs"
          >
            <FileUp size={14} />
            {t.streams.importM3u}
          </button>
        </div>
      </div>

      {/* Add URL Form */}
      <form
        onSubmit={(e) => void handleAddAndPlay(e)}
        className="studio-card grid grid-cols-1 gap-2.5 rounded-xl p-4 md:grid-cols-12"
      >
        <input
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          placeholder={t.streams.streamName}
          className="studio-input h-9 rounded-lg px-3 text-xs md:col-span-3"
        />
        <input
          value={url}
          onChange={(e) => setUrl(e.target.value)}
          required
          placeholder={t.streams.streamUrl}
          className="studio-input h-9 rounded-lg px-3 text-xs md:col-span-5"
        />
        <input
          value={genre}
          onChange={(e) => setGenre(e.target.value)}
          placeholder={t.streams.streamCategory}
          className="studio-input h-9 rounded-lg px-3 text-xs md:col-span-2"
        />
        <button
          type="submit"
          className="studio-btn-primary flex h-9 items-center justify-center gap-1.5 whitespace-nowrap rounded-lg px-3.5 text-xs md:col-span-2"
        >
          <Plus size={14} />
          {t.streams.addAndPlay}
        </button>
      </form>

      {/* Saved Streams */}
      {streams.length > 0 && (
        <section className="space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2.5">
            <h2 className="text-xs font-medium text-[var(--text-muted)]">
              {t.streams.savedStreams} (
              <span className="font-mono-num">
                {filteredStreams.length === streams.length
                  ? streams.length
                  : `${filteredStreams.length}/${streams.length}`}
              </span>
              )
            </h2>
            <div className="flex flex-wrap items-center gap-2">
              <div className="studio-input flex h-8 items-center gap-2 rounded-lg px-2.5">
                <Search size={13} className="text-[var(--text-muted)]" />
                <input
                  value={streamQuery}
                  onChange={(e) => setStreamQuery(e.target.value)}
                  placeholder={t.streams.searchPlaceholder}
                  className="w-44 bg-transparent text-xs text-[var(--text-primary)] placeholder-[var(--text-muted)] outline-none"
                />
              </div>
              {streamGroups.length > 1 && (
                <select
                  value={selectedGroup}
                  onChange={(e) => setSelectedGroup(e.target.value)}
                  aria-label={t.streams.allGroups}
                  className="studio-input h-8 max-w-[180px] rounded-lg px-2.5 text-xs"
                >
                  <option value="__all__">{t.streams.allGroups}</option>
                  {streamGroups.map((g) => (
                    <option key={g} value={g}>
                      {g}
                    </option>
                  ))}
                </select>
              )}
            </div>
          </div>

          {filteredStreams.length === 0 ? (
            <div className="studio-card flex flex-col items-center justify-center rounded-xl p-8 text-center">
              <p className="text-xs text-[var(--text-secondary)]">{t.streams.noMatchingStreams}</p>
              <button
                onClick={() => {
                  setStreamQuery('');
                  setSelectedGroup('__all__');
                }}
                className="studio-btn-secondary mt-3 h-7.5 rounded-lg px-3 text-xs"
              >
                {t.common.resetFilter}
              </button>
            </div>
          ) : (
            <>
              <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2 xl:grid-cols-3">
                {filteredStreams.slice(0, visibleLimit).map((s) => {
                  const isHls = (s.streamUrl || '').toLowerCase().includes('.m3u8');
                  const isActive = currentItem?.id === s.id;
                  return (
                    <div
                      key={s.id}
                      className={`studio-card studio-card-interactive group flex items-center gap-3 rounded-xl p-3 ${
                        isActive ? 'border-[var(--accent-border)] bg-[var(--accent-soft)]' : ''
                      }`}
                    >
                      <button
                        onClick={() => void playMedia(s, filteredStreams)}
                        className="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-subtle)] text-[var(--accent)]"
                      >
                        {isHls ? <Tv size={17} /> : <Radio size={17} />}
                      </button>
                      <button
                        onClick={() => void playMedia(s, filteredStreams)}
                        className="min-w-0 flex-1 text-left"
                      >
                        <div className="truncate text-[13px] font-medium text-[var(--text-primary)]">
                          {s.title}
                        </div>
                        <div className="truncate text-[11px] text-[var(--text-muted)]">
                          {s.genre || t.streams.onlineFallback} · {s.streamUrl}
                        </div>
                      </button>
                      <button
                        onClick={() => void deleteMediaItem(s.id)}
                        title={t.streams.delete}
                        className="rounded-md p-1.5 text-[var(--text-muted)] opacity-0 transition group-hover:opacity-100 focus-visible:opacity-100 hover:bg-[var(--bg-subtle-hover)] hover:text-[var(--danger)]"
                      >
                        <Trash2 size={13} />
                      </button>
                    </div>
                  );
                })}
              </div>
              {filteredStreams.length > visibleLimit && (
                <div className="flex justify-center pt-1">
                  <button
                    onClick={() => setVisibleLimit((n) => n + 120)}
                    className="studio-btn-secondary h-8 rounded-lg px-4 text-xs"
                  >
                    {t.streams.showMore} (
                    <span className="font-mono-num">
                      {Math.min(visibleLimit, filteredStreams.length)}/{filteredStreams.length}
                    </span>
                    )
                  </button>
                </div>
              )}
            </>
          )}
        </section>
      )}

      {/* Featured Free Streams */}
      <section className="space-y-3">
        <div className="flex items-center gap-1.5 text-xs font-medium text-[var(--text-muted)]">
          <Globe size={13} />
          <h2>{t.streams.presetsTitle}</h2>
        </div>
        <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2">
          {FEATURED_FREE_STREAMS.map((preset) => (
            <button
              key={preset.url}
              onClick={() => void handleQuickPreset(preset)}
              className="studio-card studio-card-interactive flex items-center justify-between gap-3 rounded-xl p-3.5 text-left"
            >
              <div className="min-w-0">
                <div className="truncate text-[13px] font-medium text-[var(--text-primary)]">
                  {preset.title}
                </div>
                <div className="mt-0.5 text-xs text-[var(--text-secondary)]">{preset.genre}</div>
              </div>
              <div className="studio-btn-secondary flex h-8 w-8 shrink-0 items-center justify-center rounded-full">
                <Play size={13} fill="currentColor" className="ml-0.5" />
              </div>
            </button>
          ))}
        </div>
      </section>

      {/* Paste Raw M3U Text Modal */}
      <AnimatePresence>
        {pasteOpen && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            onClick={() => setPasteOpen(false)}
            className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 px-4 backdrop-blur-[2px]"
          >
            <motion.div
              initial={{ opacity: 0, scale: 0.97, y: 8 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.97, y: 8 }}
              transition={{ duration: 0.16 }}
              onClick={(e) => e.stopPropagation()}
              className="studio-floating w-full max-w-2xl overflow-hidden rounded-2xl p-5"
            >
              <div className="flex items-center justify-between border-b border-[var(--border-subtle)] pb-3.5">
                <div className="flex items-center gap-2.5">
                  <div className="flex h-8 w-8 items-center justify-center rounded-lg border border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--accent)]">
                    <ClipboardPaste size={15} />
                  </div>
                  <div>
                    <h3 className="font-display text-sm font-semibold text-[var(--text-primary)]">
                      {t.streams.pasteM3uTitle}
                    </h3>
                    <p className="text-[11px] text-[var(--text-muted)]">{t.streams.pasteM3uHint}</p>
                  </div>
                </div>
                <button
                  onClick={() => setPasteOpen(false)}
                  className="studio-btn-ghost flex h-7 w-7 items-center justify-center rounded-md"
                >
                  <X size={15} />
                </button>
              </div>

              <div className="mt-4 space-y-3">
                <textarea
                  value={m3uText}
                  onChange={(e) => setM3uText(e.target.value)}
                  rows={7}
                  placeholder={t.streams.pasteM3uPlaceholder}
                  className="studio-input font-mono-num w-full resize-none rounded-xl p-3 text-[11.5px] leading-relaxed"
                />

                <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3">
                  <div className="mb-2 flex items-center justify-between text-[11px]">
                    <span className="font-medium text-[var(--text-secondary)]">
                      {t.streams.parsedChannels}
                    </span>
                    <span className="font-mono-num font-semibold text-[var(--accent)]">
                      {parsedEntries.length}
                    </span>
                  </div>
                  {parsedEntries.length === 0 ? (
                    <p className="text-[11px] text-[var(--text-muted)]">{t.streams.noValidM3u}</p>
                  ) : (
                    <div className="max-h-36 space-y-1 overflow-y-auto pr-1">
                      {parsedEntries.slice(0, 50).map((entry, idx) => (
                        <div
                          key={`${entry.url}-${idx}`}
                          className="flex items-center justify-between gap-2 rounded-lg bg-[var(--bg-subtle)] px-2.5 py-1.5 text-[11px]"
                        >
                          <div className="min-w-0 flex-1">
                            <div className="truncate font-medium text-[var(--text-primary)]">
                              {entry.title}
                            </div>
                            <div className="font-mono-num truncate text-[10px] text-[var(--text-muted)]">
                              {entry.url}
                            </div>
                          </div>
                          {entry.group && (
                            <span className="shrink-0 rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-1.5 py-0.5 text-[10px] text-[var(--text-secondary)]">
                              {entry.group}
                            </span>
                          )}
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              </div>

              <div className="mt-4 flex justify-end gap-2 border-t border-[var(--border-subtle)] pt-3.5">
                <button
                  onClick={() => setPasteOpen(false)}
                  className="studio-btn-secondary h-8 rounded-lg px-3.5 text-xs"
                >
                  {t.cinema.cancel}
                </button>
                <button
                  onClick={() => void handleImportPastedM3u()}
                  disabled={importing || parsedEntries.length === 0}
                  className="studio-btn-primary h-8 rounded-lg px-4 text-xs disabled:opacity-45"
                >
                  {t.streams.importChannels} ({parsedEntries.length})
                </button>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
