import { useMemo, useState } from 'react';
import { FileUp, Globe, Play, Plus, Radio, Trash2, Tv } from 'lucide-react';
import { useLibraryStore } from '@/store/useLibraryStore';
import { usePlayerStore } from '@/store/usePlayerStore';
import { useUIStore } from '@/store/useUIStore';
import { tauriApi } from '@/lib/tauri';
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
  const [genre, setGenre] = useState('Radio / HLS');
  const [importing, setImporting] = useState(false);

  const streams = useMemo(() => items.filter((i) => i.mediaType === 'stream'), [items]);

  const handleAddAndPlay = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!url.trim()) return;
    try {
      const saved = await addStream(title.trim() || 'Live Stream', url.trim(), genre.trim());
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
      const batch = entries.slice(0, 200).map((e) => ({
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
        <button
          onClick={() => void handleImportM3u()}
          disabled={importing}
          className="studio-btn-secondary flex h-8 items-center gap-1.5 rounded-lg px-3.5 text-xs"
        >
          <FileUp size={14} />
          {t.streams.importM3u}
        </button>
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
          <h2 className="text-xs font-medium text-[var(--text-muted)]">
            {t.streams.savedStreams} (<span className="font-mono-num">{streams.length}</span>)
          </h2>
          <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2 xl:grid-cols-3">
            {streams.map((s) => {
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
                    onClick={() => void playMedia(s, streams)}
                    className="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-subtle)] text-[var(--accent)]"
                  >
                    {isHls ? <Tv size={17} /> : <Radio size={17} />}
                  </button>
                  <button
                    onClick={() => void playMedia(s, streams)}
                    className="min-w-0 flex-1 text-left"
                  >
                    <div className="truncate text-[13px] font-medium text-[var(--text-primary)]">
                      {s.title}
                    </div>
                    <div className="truncate text-[11px] text-[var(--text-muted)]">
                      {s.genre || 'Online'} · {s.streamUrl}
                    </div>
                  </button>
                  <button
                    onClick={() => void deleteMediaItem(s.id)}
                    title={t.streams.delete}
                    className="rounded-md p-1.5 text-[var(--text-muted)] opacity-0 transition group-hover:opacity-100 hover:bg-[var(--bg-subtle-hover)] hover:text-[var(--danger)]"
                  >
                    <Trash2 size={13} />
                  </button>
                </div>
              );
            })}
          </div>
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
    </div>
  );
}
