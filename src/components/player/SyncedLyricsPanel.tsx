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
      showToast('Đã nạp tệp lời bài hát .lrc', 'success');
    } catch (e) {
      showToast(String(e), 'error');
    }
  };

  return (
    <div className="flex h-full flex-col overflow-hidden">
      {/* Lyrics Control Bar */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-white/10 pb-3">
        <div className="flex items-center gap-2">
          <Mic2 size={15} className="text-[rgb(var(--aurora-1))]" />
          <span className="text-xs font-semibold tracking-wide text-slate-200 uppercase">
            {t.player.lyrics}
          </span>
          {lyrics && lyrics.source !== 'none' && (
            <span className="rounded-full bg-white/10 px-2 py-0.5 text-[10px] text-cyan-200 uppercase">
              {lyrics.source}
            </span>
          )}
        </div>

        <div className="flex items-center gap-1.5 text-xs">
          {lyrics?.synced && (
            <div className="aurora-pill flex items-center gap-1 rounded-lg px-2 py-1 text-[11px]">
              <button
                onClick={() => setLyricOffsetMs(lyricOffsetMs - 250)}
                className="px-1 text-slate-300 hover:text-white"
              >
                -0.25s
              </button>
              <span className="font-mono-num min-w-[44px] text-center text-cyan-200">
                {lyricOffsetMs >= 0 ? `+${(lyricOffsetMs / 1000).toFixed(2)}s` : `${(lyricOffsetMs / 1000).toFixed(2)}s`}
              </span>
              <button
                onClick={() => setLyricOffsetMs(lyricOffsetMs + 250)}
                className="px-1 text-slate-300 hover:text-white"
              >
                +0.25s
              </button>
            </div>
          )}

          <button
            onClick={handleLoadLrcFile}
            className="aurora-pill flex items-center gap-1 rounded-lg px-2.5 py-1 text-[11px] text-slate-200"
          >
            <FileText size={12} />
            {t.player.loadLrcFile}
          </button>

          {currentItem && (
            <button
              onClick={() => void loadLyricsForItem(currentItem)}
              className="aurora-pill flex items-center gap-1 rounded-lg px-2 py-1 text-[11px] text-slate-200"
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
          <div className="flex h-full flex-col items-center justify-center gap-2 text-sm text-slate-300">
            <Loader2 size={24} className="animate-spin text-[rgb(var(--aurora-1))]" />
            <span>{t.player.searchingLyrics}</span>
          </div>
        ) : lyrics?.synced && lyrics.lines.length > 0 ? (
          <div className="space-y-4 pb-24 pt-12">
            {lyrics.lines.map((line, idx) => {
              const isActive = idx === activeIdx;
              const isPast = idx < activeIdx;
              return (
                <button
                  key={`${line.timeSec}-${idx}`}
                  ref={isActive ? activeLineRef : undefined}
                  onClick={() => seek(Math.max(0, line.timeSec - lyricOffsetMs / 1000))}
                  className={`block w-full rounded-xl px-4 py-1.5 text-left transition-all duration-300 hover:bg-white/[0.05] ${
                    isActive
                      ? 'scale-[1.02] text-2xl font-bold text-white drop-shadow-[0_0_24px_rgba(var(--aurora-1)/0.65)]'
                      : isPast
                        ? 'text-lg font-medium text-slate-400/55'
                        : 'text-lg font-medium text-slate-300/75 hover:text-white'
                  }`}
                >
                  {line.words && line.words.length > 0 && isActive ? (
                    <span>
                      {line.words.map((w, wi) => {
                        const lit = currentTime + lyricOffsetMs / 1000 >= w.timeSec;
                        return (
                          <span
                            key={wi}
                            className={lit ? 'aurora-accent-text' : 'text-white/55'}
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
          <pre className="whitespace-pre-wrap font-sans text-base leading-relaxed text-slate-200/90">
            {lyrics.plainLyrics}
          </pre>
        ) : (
          <div className="flex h-full flex-col items-center justify-center gap-3 text-center text-sm text-slate-400">
            <Mic2 size={32} className="opacity-35" />
            <p className="max-w-xs">{t.player.noLyricsFound}</p>
            <button
              onClick={handleLoadLrcFile}
              className="aurora-pill rounded-xl px-4 py-2 text-xs font-medium text-white"
            >
              {t.player.loadLrcFile}
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
