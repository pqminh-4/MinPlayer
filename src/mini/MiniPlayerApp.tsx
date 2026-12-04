import { useEffect, useState } from 'react';
import { Music2, Pause, Play, SkipBack, SkipForward, X } from 'lucide-react';
import { tauriApi } from '@/lib/tauri';
import { applyAuroraThemeToDocument } from '@/styles/themes';
import { formatTime } from '@/lib/format';
import type { MiniPlayerSyncPayload } from '@/types/media';

export function MiniPlayerApp() {
  const [state, setState] = useState<MiniPlayerSyncPayload>({
    currentItem: null,
    isPlaying: false,
    currentTime: 0,
    duration: 0,
    volume: 0.85,
    theme: 'borealis',
    adaptiveColors: null,
    artworkUrl: null,
    bassEnergy: 0,
  });

  useEffect(() => {
    const unlistenPromise = tauriApi.listenEvent<MiniPlayerSyncPayload>('mini-sync', (payload) => {
      setState(payload);
      applyAuroraThemeToDocument(payload.theme, payload.adaptiveColors, 26, 1.0);
    });
    // Ask main window for immediate sync upon launch
    void tauriApi.emitEvent('mini-control', { action: 'request_sync' });
    return () => {
      void unlistenPromise.then((fn) => fn());
    };
  }, []);

  const sendAction = (action: string, value?: number) => {
    void tauriApi.emitEvent('mini-control', { action, value });
  };

  const pct = state.duration > 0 ? Math.min(100, (state.currentTime / state.duration) * 100) : 0;

  return (
    <div
      data-tauri-drag-region
      className="aurora-window-frame relative flex h-screen w-screen flex-col justify-between overflow-hidden rounded-2xl p-3.5"
    >
      {/* Ambient aurora glow reacting to bass energy */}
      <div
        className="pointer-events-none absolute -top-10 -left-10 h-40 w-56 rounded-full blur-[55px] transition-opacity duration-200"
        style={{
          opacity: 0.45 + state.bassEnergy * 0.45,
          background:
            'radial-gradient(circle, rgba(var(--aurora-1) / 0.7), rgba(var(--aurora-3) / 0.4), transparent 72%)',
        }}
      />

      <div className="relative z-10 flex items-center gap-3" data-tauri-drag-region>
        <div className="relative h-14 w-14 shrink-0 overflow-hidden rounded-xl bg-slate-900/80 ring-1 ring-white/20">
          {state.artworkUrl ? (
            <img
              src={state.artworkUrl}
              alt={state.currentItem?.title || 'Art'}
              className="h-full w-full object-cover"
            />
          ) : (
            <div className="flex h-full w-full items-center justify-center text-[rgb(var(--aurora-1))]">
              <Music2 size={22} />
            </div>
          )}
        </div>

        <div className="min-w-0 flex-1" data-tauri-drag-region>
          <div className="truncate text-sm font-bold text-white">
            {state.currentItem?.title || 'MinPlayer Mini'}
          </div>
          <div className="truncate text-xs text-slate-300/85">
            {state.currentItem?.artist || state.currentItem?.seriesName || 'Đang chờ phát...'}
          </div>

          <div className="no-drag mt-2 flex items-center gap-2">
            <button
              onClick={() => sendAction('prev')}
              className="rounded-lg p-1 text-slate-300 hover:bg-white/10 hover:text-white"
            >
              <SkipBack size={15} fill="currentColor" />
            </button>
            <button
              onClick={() => sendAction('toggle')}
              className="aurora-btn-primary flex h-8 w-8 items-center justify-center rounded-full"
            >
              {state.isPlaying ? (
                <Pause size={15} fill="currentColor" />
              ) : (
                <Play size={15} fill="currentColor" className="ml-0.5" />
              )}
            </button>
            <button
              onClick={() => sendAction('next')}
              className="rounded-lg p-1 text-slate-300 hover:bg-white/10 hover:text-white"
            >
              <SkipForward size={15} fill="currentColor" />
            </button>
          </div>
        </div>

        <button
          onClick={() => tauriApi.windowControls.close()}
          className="no-drag self-start rounded-lg p-1 text-slate-400 hover:bg-white/10 hover:text-white"
        >
          <X size={14} />
        </button>
      </div>

      {/* Scrub Bar */}
      <div className="no-drag relative z-10 mt-2 flex items-center gap-2">
        <span className="font-mono-num text-[10px] text-slate-300">
          {formatTime(state.currentTime)}
        </span>
        <div className="relative flex flex-1 items-center">
          <div className="pointer-events-none absolute inset-x-0 h-[4px] overflow-hidden rounded-full bg-white/15">
            <div
              className="h-full rounded-full"
              style={{
                width: `${pct}%`,
                background: 'linear-gradient(90deg, rgb(var(--aurora-1)), rgb(var(--aurora-2)))',
              }}
            />
          </div>
          <input
            type="range"
            min={0}
            max={state.duration || 1}
            step={0.5}
            value={Math.min(state.duration || 1, state.currentTime)}
            onChange={(e) => sendAction('seek', parseFloat(e.target.value))}
            className="aurora-slider relative z-10 w-full"
          />
        </div>
        <span className="font-mono-num text-[10px] text-slate-400">
          {state.duration > 0 ? formatTime(state.duration) : 'LIVE'}
        </span>
      </div>
    </div>
  );
}
