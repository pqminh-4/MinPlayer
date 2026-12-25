import { useCallback, useEffect, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { Music2, Pause, Play, SkipBack, SkipForward, X } from 'lucide-react';
import { isTauriEnv, tauriApi } from '@/lib/tauri';
import { applyStudioThemeToDocument } from '@/styles/themes';
import { formatTime } from '@/lib/format';
import { getTranslations } from '@/i18n/translations';
import type { MiniPlayerSyncPayload } from '@/types/media';

export function MiniPlayerApp() {
  const [state, setState] = useState<MiniPlayerSyncPayload>({
    currentItem: null,
    isPlaying: false,
    currentTime: 0,
    duration: 0,
    volume: 0.85,
    theme: 'dark',
    language: 'vi',
    lowSpec: false,
    adaptiveColors: null,
    artworkUrl: null,
    bassEnergy: 0,
  });
  const [scrubSec, setScrubSec] = useState<number | null>(null);

  const handleClose = useCallback(async () => {
    if (!isTauriEnv()) return;
    try {
      await getCurrentWindow().close();
    } catch {
      await tauriApi.toggleMiniPlayer().catch(() => {});
    }
  }, []);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;

    if (isTauriEnv()) {
      const win = getCurrentWindow();
      void win.show().then(() => win.setFocus()).catch(() => {});
    }

    void tauriApi
      .listenEvent<MiniPlayerSyncPayload>('mini-sync', (payload) => {
        if (!active) return;
        setState(payload);
        applyStudioThemeToDocument(payload.theme, {
          adaptiveTriplets: payload.adaptiveColors,
          lowSpec: payload.lowSpec,
          micaEnabled: true,
        });
      })
      .then((fn) => {
        if (!active) {
          fn();
          return;
        }
        unlisten = fn;
        void tauriApi.emitEvent('mini-control', { action: 'request_sync' });
      });

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        void handleClose();
      } else if (e.code === 'Space') {
        e.preventDefault();
        void tauriApi.emitEvent('mini-control', { action: 'toggle' });
      }
    };
    window.addEventListener('keydown', onKeyDown);

    return () => {
      active = false;
      window.removeEventListener('keydown', onKeyDown);
      unlisten?.();
    };
  }, [handleClose]);

  const sendAction = (action: string, value?: number) => {
    void tauriApi.emitEvent('mini-control', { action, value });
  };

  const t = getTranslations(state.language ?? 'vi');
  const shownTime = scrubSec !== null ? scrubSec : state.currentTime;
  const pct = state.duration > 0 ? Math.min(100, (shownTime / state.duration) * 100) : 0;

  const commitScrub = () => {
    if (scrubSec !== null) {
      const target = scrubSec;
      setScrubSec(null);
      sendAction('seek', target);
    }
  };

  return (
    <div
      data-tauri-drag-region
      className="studio-window-frame relative flex h-screen w-screen flex-col justify-between overflow-hidden rounded-xl p-3"
    >
      <div className="flex items-center gap-3" data-tauri-drag-region>
        <div className="relative h-13 w-13 shrink-0 overflow-hidden rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-subtle)]">
          {state.artworkUrl ? (
            <img
              src={state.artworkUrl}
              alt={state.currentItem?.title || 'Art'}
              className="h-full w-full object-cover"
            />
          ) : (
            <div className="flex h-full w-full items-center justify-center text-[var(--text-muted)]">
              <Music2 size={20} />
            </div>
          )}
        </div>

        <div className="min-w-0 flex-1" data-tauri-drag-region>
          <div className="truncate text-[13px] font-semibold text-[var(--text-primary)]">
            {state.currentItem?.title || 'MinPlayer Mini'}
          </div>
          <div className="truncate text-xs text-[var(--text-secondary)]">
            {state.currentItem?.artist || state.currentItem?.seriesName || t.common.waitingPlayback}
          </div>

          <div
            className="no-drag mt-1.5 flex items-center gap-1.5"
            onMouseDown={(e) => e.stopPropagation()}
          >
            <button
              onClick={() => sendAction('prev')}
              aria-label={t.player.prevTooltip}
              title={t.player.prevTooltip}
              className="studio-btn-ghost rounded-md p-1"
            >
              <SkipBack size={14} fill="currentColor" />
            </button>
            <button
              onClick={() => sendAction('toggle')}
              aria-label={t.player.playPauseTooltip}
              title={t.player.playPauseTooltip}
              className="studio-btn-primary flex h-7 w-7 items-center justify-center rounded-full"
            >
              {state.isPlaying ? (
                <Pause size={13} fill="currentColor" />
              ) : (
                <Play size={13} fill="currentColor" className="ml-0.5" />
              )}
            </button>
            <button
              onClick={() => sendAction('next')}
              aria-label={t.player.nextTooltip}
              title={t.player.nextTooltip}
              className="studio-btn-ghost rounded-md p-1"
            >
              <SkipForward size={14} fill="currentColor" />
            </button>
          </div>
        </div>

        <button
          onMouseDown={(e) => e.stopPropagation()}
          onClick={() => void handleClose()}
          aria-label="Close Mini-Player"
          className="no-drag self-start rounded-md p-1 text-[var(--text-muted)] transition hover:bg-red-500/90 hover:text-white"
        >
          <X size={13} />
        </button>
      </div>

      <div
        className="no-drag mt-2 flex items-center gap-2"
        onMouseDown={(e) => e.stopPropagation()}
      >
        <span className="font-mono-num text-[10px] text-[var(--text-muted)]">
          {formatTime(shownTime)}
        </span>
        <div className="relative flex flex-1 items-center">
          <div className="pointer-events-none absolute inset-x-0 h-[3.5px] overflow-hidden rounded-full bg-[var(--border-strong)]">
            <div
              className="h-full rounded-full bg-[var(--accent-solid)]"
              style={{ width: `${pct}%` }}
            />
          </div>
          <input
            type="range"
            min={0}
            max={state.duration || 1}
            step={0.5}
            value={Math.min(state.duration || 1, shownTime)}
            onChange={(e) => setScrubSec(parseFloat(e.target.value))}
            onPointerUp={commitScrub}
            onMouseUp={commitScrub}
            onKeyUp={commitScrub}
            className="studio-slider relative z-10 w-full"
          />
        </div>
        <span className="font-mono-num text-[10px] text-[var(--text-muted)]">
          {state.duration > 0 ? formatTime(state.duration) : 'LIVE'}
        </span>
      </div>
    </div>
  );
}
