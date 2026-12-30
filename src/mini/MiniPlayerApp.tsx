import { useCallback, useEffect, useRef, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  Music2,
  Pause,
  Play,
  SkipBack,
  SkipForward,
  Volume2,
  VolumeX,
  X,
} from 'lucide-react';
import { isTauriEnv, tauriApi } from '@/lib/tauri';
import { applyStudioThemeToDocument, normalizeStudioTheme } from '@/styles/themes';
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
    muted: false,
    theme: 'dark',
    language: 'vi',
    windowVibrancy: true,
    lowSpec: false,
    adaptiveColors: null,
    artworkUrl: null,
    bassEnergy: 0,
  });
  const [scrubSec, setScrubSec] = useState<number | null>(null);
  const shownRef = useRef(false);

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

    const revealOnce = () => {
      if (shownRef.current || !isTauriEnv()) return;
      shownRef.current = true;
      const win = getCurrentWindow();
      window.requestAnimationFrame(() => {
        void win.show().then(() => win.setFocus()).catch(() => {});
      });
    };

    if (!isTauriEnv()) {
      const paramMode = new URLSearchParams(window.location.search).get('mode');
      const initialTheme =
        paramMode === 'light' || paramMode === 'dark' || paramMode === 'system'
          ? paramMode
          : 'system';
      setState((prev) => ({ ...prev, theme: initialTheme }));
      applyStudioThemeToDocument(initialTheme, {
        lowSpec: false,
        micaEnabled: true,
      });
    }

    const fallbackRevealTimer = isTauriEnv()
      ? window.setTimeout(() => {
          if (!active || shownRef.current) return;
          applyStudioThemeToDocument('system', { lowSpec: false, micaEnabled: true });
          revealOnce();
        }, 350)
      : null;

    void tauriApi
      .listenEvent<MiniPlayerSyncPayload>('mini-sync', (payload) => {
        if (!active) return;
        setState(payload);
        applyStudioThemeToDocument(payload.theme, {
          adaptiveTriplets: payload.adaptiveColors,
          lowSpec: payload.lowSpec,
          micaEnabled: payload.windowVibrancy ?? true,
        });
        revealOnce();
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
      const target = e.target as HTMLElement | null;
      const isInteractive = Boolean(
        target instanceof HTMLInputElement ||
          target instanceof HTMLTextAreaElement ||
          target instanceof HTMLSelectElement ||
          target?.closest('button, a, [role="button"]'),
      );
      if (e.key === 'Escape') {
        e.preventDefault();
        void handleClose();
      } else if (e.code === 'Space' && !isInteractive) {
        e.preventDefault();
        void tauriApi.emitEvent('mini-control', { action: 'toggle' });
      } else if ((e.key === 'm' || e.key === 'M') && !(target instanceof HTMLInputElement)) {
        e.preventDefault();
        setState((prev) => ({ ...prev, muted: !prev.muted }));
        void tauriApi.emitEvent('mini-control', { action: 'toggle_mute' });
      }
    };
    window.addEventListener('keydown', onKeyDown);

    return () => {
      active = false;
      if (fallbackRevealTimer !== null) window.clearTimeout(fallbackRevealTimer);
      window.removeEventListener('keydown', onKeyDown);
      unlisten?.();
    };
  }, [handleClose]);

  useEffect(() => {
    if (normalizeStudioTheme(state.theme) !== 'system' || !window.matchMedia) return;
    const media = window.matchMedia('(prefers-color-scheme: light)');
    const onChange = () => {
      applyStudioThemeToDocument('system', {
        adaptiveTriplets: state.adaptiveColors,
        lowSpec: state.lowSpec,
        micaEnabled: state.windowVibrancy ?? true,
      });
    };
    media.addEventListener('change', onChange);
    return () => media.removeEventListener('change', onChange);
  }, [state.theme, state.adaptiveColors, state.lowSpec, state.windowVibrancy]);

  const sendAction = (action: string, value?: number) => {
    void tauriApi.emitEvent('mini-control', { action, value });
  };

  const handleToggleMute = () => {
    setState((prev) => ({ ...prev, muted: !prev.muted }));
    sendAction('toggle_mute');
  };

  const handleVolumeChange = (val: number) => {
    const clamped = Math.max(0, Math.min(2, val));
    setState((prev) => ({ ...prev, volume: clamped, muted: clamped === 0 }));
    sendAction('volume', clamped);
  };

  const t = getTranslations(state.language ?? 'vi');
  const hasItem = Boolean(state.currentItem);
  const shownTime = scrubSec !== null ? scrubSec : state.currentTime;
  const pct = state.duration > 0 ? Math.min(100, (shownTime / state.duration) * 100) : 0;
  const effectiveVolume = state.muted ? 0 : state.volume;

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
      className="studio-window-frame studio-backdrop-canvas relative flex h-screen w-screen flex-col justify-between overflow-hidden rounded-xl px-3 py-2.5"
    >
      {/* Compact Brand Header */}
      <div className="flex items-center justify-between gap-2" data-tauri-drag-region>
        <div className="flex items-center gap-1.5" data-tauri-drag-region>
          <img
            src="/app-icon.png"
            alt="MinPlayer"
            width={15}
            height={15}
            draggable={false}
            className="h-[15px] w-[15px] shrink-0 rounded-[22%] object-contain"
          />
          <span className="font-display text-[11px] font-semibold tracking-tight text-[var(--text-secondary)]">
            MinPlayer Mini
          </span>
        </div>

        <button
          onMouseDown={(e) => e.stopPropagation()}
          onClick={() => void handleClose()}
          aria-label="Close Mini-Player"
          className="no-drag rounded-md p-1 text-[var(--text-muted)] transition-colors hover:bg-red-500/90 hover:text-white"
        >
          <X size={13} />
        </button>
      </div>

      {/* Artwork + Metadata + Transport & Volume */}
      <div className="flex items-center gap-3" data-tauri-drag-region>
        <div className="relative h-12 w-12 shrink-0 overflow-hidden rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-subtle)]">
          {state.artworkUrl ? (
            <img
              src={state.artworkUrl}
              alt={state.currentItem?.title || 'Art'}
              className="h-full w-full object-cover"
            />
          ) : (
            <div className="flex h-full w-full items-center justify-center text-[var(--text-muted)]">
              <Music2 size={18} />
            </div>
          )}
        </div>

        <div className="min-w-0 flex-1" data-tauri-drag-region>
          <div className="truncate text-[13px] font-semibold text-[var(--text-primary)]">
            {state.currentItem?.title || 'MinPlayer Mini'}
          </div>
          <div className="truncate text-[11.5px] text-[var(--text-secondary)]">
            {state.currentItem?.artist || state.currentItem?.seriesName || t.common.waitingPlayback}
          </div>

          <div
            className="no-drag mt-1.5 flex items-center justify-between gap-2"
            onMouseDown={(e) => e.stopPropagation()}
          >
            <div className="flex items-center gap-1">
              <button
                onClick={() => sendAction('prev')}
                disabled={!hasItem}
                aria-label={t.player.prevTooltip}
                title={t.player.prevTooltip}
                className="studio-btn-ghost rounded-md p-1 disabled:opacity-35"
              >
                <SkipBack size={13} fill="currentColor" />
              </button>
              <button
                onClick={() => sendAction('toggle')}
                disabled={!hasItem}
                aria-label={t.player.playPauseTooltip}
                title={t.player.playPauseTooltip}
                className="studio-btn-primary flex h-7 w-7 items-center justify-center rounded-full disabled:opacity-35"
              >
                {state.isPlaying ? (
                  <Pause size={12} fill="currentColor" />
                ) : (
                  <Play size={12} fill="currentColor" className="ml-0.5" />
                )}
              </button>
              <button
                onClick={() => sendAction('next')}
                disabled={!hasItem}
                aria-label={t.player.nextTooltip}
                title={t.player.nextTooltip}
                className="studio-btn-ghost rounded-md p-1 disabled:opacity-35"
              >
                <SkipForward size={13} fill="currentColor" />
              </button>
            </div>

            {/* Compact Mute + Volume Slider */}
            <div className="flex items-center gap-1">
              <button
                onClick={handleToggleMute}
                aria-label={t.player.muteTooltip}
                title={t.player.muteTooltip}
                className="studio-btn-ghost rounded-md p-1"
              >
                {effectiveVolume === 0 ? <VolumeX size={13} /> : <Volume2 size={13} />}
              </button>
              <input
                type="range"
                min={0}
                max={2}
                step={0.05}
                value={effectiveVolume}
                onChange={(e) => handleVolumeChange(parseFloat(e.target.value))}
                aria-label={t.player.volumeTooltip}
                title={`${t.player.volumeTooltip}: ${Math.round(effectiveVolume * 100)}%`}
                className="studio-slider w-16"
              />
              <span
                className={`font-mono-num w-7 text-right text-[10px] ${
                  effectiveVolume > 1.05
                    ? 'font-semibold text-[var(--warning)]'
                    : 'text-[var(--text-muted)]'
                }`}
              >
                {Math.round(effectiveVolume * 100)}%
              </span>
            </div>
          </div>
        </div>
      </div>

      {/* Seekbar */}
      <div
        className="no-drag flex items-center gap-2"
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
            disabled={!hasItem || state.duration <= 0}
            value={Math.min(state.duration || 1, shownTime)}
            onChange={(e) => setScrubSec(parseFloat(e.target.value))}
            onPointerUp={commitScrub}
            onMouseUp={commitScrub}
            onKeyUp={commitScrub}
            className="studio-slider relative z-10 w-full disabled:cursor-default disabled:opacity-60"
          />
        </div>
        <span className="font-mono-num text-[10px] text-[var(--text-muted)]">
          {!hasItem ? '--:--' : state.duration > 0 ? formatTime(state.duration) : 'LIVE'}
        </span>
      </div>
    </div>
  );
}
