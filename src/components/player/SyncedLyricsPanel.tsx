import { useEffect, useRef } from 'react';
import { FileText, Loader2, Mic2, RefreshCw } from 'lucide-react';
import { usePlayerStore } from '@/store/usePlayerStore';
import { useUIStore } from '@/store/useUIStore';
import { findActiveLyricIndex } from '@/lib/lyricsParser';
import { tauriApi } from '@/lib/tauri';
import { getTranslations } from '@/i18n/translations';

export function SyncedLyricsPanel() {
  const {
    currentItem,
    currentTime,
    lyrics,
    lyricsLoading,
    lyricOffsetMs,
    seek,
    setLyricOffsetMs,
    loadLyricsForItem,
    loadCustomLrcText,
  } = usePlayerStore();
  const { language, showToast } = useUIStore();
  const t = getTranslations(language);

  const activeLineRef = useRef<HTMLButtonElement>(null);

  const activeIdx =
    lyrics?.synced && lyrics.lines.length > 0
      ? findActiveLyricIndex(lyrics.lines, currentTime, lyricOffsetMs)
      : -1;

  useEffect(() => {
    if (activeIdx >= 0 && activeLineRef.current) {
      activeLineRef.current.scrollIntoView({ behavior: 'smooth', block: 'center' });
    }
  }, [activeIdx]);

  const handleLoadLrcFile = async () => {
    const file = await tauriApi.pickLyricsFile();
    if (!file) return;
    try {
      const content = await tauriApi.readTextFile(file);
      loadCustomLrcText(content);
      showToast(t.player.lrcLoadedToast, 'success');
    } catch (e) {
      showToast(String(e), 'error');
    }
  };

  return (
    <div className="flex h-full flex-col overflow-hidden">
      {/* Control Bar */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-3">
        <div className="flex items-center gap-2">
          <Mic2 size={14} className="text-[var(--accent)]" />
          <span className="text-xs font-semibold text-[var(--text-primary)]">{t.player.lyrics}</span>
          {lyrics && lyrics.source !== 'none' && (
            <span className="font-mono-num rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 text-[10px] text-[var(--text-muted)] uppercase">
              {lyrics.source}
            </span>
          )}
        </div>

        <div className="flex items-center gap-1.5 text-xs">
          {lyrics?.synced && (
            <div className="flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-1.5 py-0.5 text-[11px]">
              <button
                onClick={() => setLyricOffsetMs(lyricOffsetMs - 250)}
                className="px-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              >
                -0.25s
              </button>
              <span className="font-mono-num min-w-[44px] text-center text-[var(--accent)]">
                {lyricOffsetMs >= 0
                  ? `+${(lyricOffsetMs / 1000).toFixed(2)}s`
                  : `${(lyricOffsetMs / 1000).toFixed(2)}s`}
              </span>
              <button
                onClick={() => setLyricOffsetMs(lyricOffsetMs + 250)}
                className="px-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              >
                +0.25s
              </button>
            </div>
          )}

          <button
            onClick={handleLoadLrcFile}
            className="studio-btn-secondary flex h-7 items-center gap-1 rounded-md px-2.5 text-[11px]"
          >
            <FileText size={12} />
            {t.player.loadLrcFile}
          </button>

          {currentItem && (
            <button
              onClick={() => void loadLyricsForItem(currentItem)}
              className="studio-btn-secondary flex h-7 w-7 items-center justify-center rounded-md"
              title={t.player.refetchLyrics}
            >
              <RefreshCw size={12} className={lyricsLoading ? 'animate-spin' : ''} />
            </button>
          )}
        </div>
      </div>

      {/* Body */}
      <div className="relative flex-1 overflow-y-auto px-2 py-8">
        {lyricsLoading ? (
          <div className="flex h-full flex-col items-center justify-center gap-2 text-xs text-[var(--text-secondary)]">
            <Loader2 size={20} className="animate-spin text-[var(--accent)]" />
            <span>{t.player.searchingLyrics}</span>
          </div>
        ) : lyrics?.synced && lyrics.lines.length > 0 ? (
          <div className="space-y-4 pt-10 pb-24">
            {lyrics.lines.map((line, idx) => {
              const isActive = idx === activeIdx;
              const isPast = idx < activeIdx;
              return (
                <button
                  key={`${line.timeSec}-${idx}`}
                  ref={isActive ? activeLineRef : undefined}
                  onClick={() => seek(Math.max(0, line.timeSec - lyricOffsetMs / 1000))}
                  className={`block w-full rounded-lg px-3.5 py-1.5 text-left transition-all duration-200 hover:bg-[var(--bg-subtle)] ${
                    isActive
                      ? 'font-display text-2xl font-semibold text-[var(--text-primary)]'
                      : isPast
                        ? 'text-lg font-medium text-[var(--text-muted)] opacity-55'
                        : 'text-lg font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                  }`}
                >
                  {line.words && line.words.length > 0 && isActive ? (
                    <span>
                      {line.words.map((w, wi) => {
                        const lit = currentTime + lyricOffsetMs / 1000 >= w.timeSec;
                        return (
                          <span
                            key={wi}
                            className={lit ? 'text-[var(--accent)]' : 'opacity-45'}
                          >
                            {w.text}
                          </span>
                        );
                      })}
                    </span>
                  ) : (
                    line.text
                  )}
                </button>
              );
            })}
          </div>
        ) : lyrics?.plainLyrics ? (
          <pre className="whitespace-pre-wrap font-sans text-[15px] leading-relaxed text-[var(--text-primary)]">
            {lyrics.plainLyrics}
          </pre>
        ) : (
          <div className="flex h-full flex-col items-center justify-center gap-3 text-center text-xs text-[var(--text-muted)]">
            <Mic2 size={28} className="opacity-35" />
            <p className="max-w-xs">{t.player.noLyricsFound}</p>
            <button
              onClick={handleLoadLrcFile}
              className="studio-btn-secondary rounded-lg px-3.5 py-2 text-xs"
            >
              {t.player.loadLrcFile}
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
