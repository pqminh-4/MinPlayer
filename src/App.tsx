import { Suspense, lazy, useEffect } from 'react';
import { AnimatePresence, motion } from 'framer-motion';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { Upload } from 'lucide-react';

import { AuroraBackdrop } from '@/components/aurora/AuroraBackdrop';
import { Titlebar } from '@/components/layout/Titlebar';
import { Sidebar } from '@/components/layout/Sidebar';
import { FloatingDock } from '@/components/player/FloatingDock';
import { CommandPalette } from '@/components/common/CommandPalette';
import { SleepTimerModal } from '@/components/common/SleepTimerModal';
import { ToastBanner } from '@/components/common/ToastBanner';
import { UpdateBanner } from '@/components/updater/UpdateBanner';
import { UpdateModal } from '@/components/updater/UpdateModal';

import { HomePage } from '@/pages/HomePage';

const EqualizerDrawer = lazy(() =>
  import('@/components/player/EqualizerDrawer').then((m) => ({ default: m.EqualizerDrawer })),
);
const QueueDrawer = lazy(() =>
  import('@/components/player/QueueDrawer').then((m) => ({ default: m.QueueDrawer })),
);
const NowPlayingOverlay = lazy(() =>
  import('@/components/player/NowPlayingOverlay').then((m) => ({ default: m.NowPlayingOverlay })),
);
const CinemaStage = lazy(() =>
  import('@/components/cinema/CinemaStage').then((m) => ({ default: m.CinemaStage })),
);
const MusicPage = lazy(() =>
  import('@/pages/MusicPage').then((m) => ({ default: m.MusicPage })),
);
const CinemaPage = lazy(() =>
  import('@/pages/CinemaPage').then((m) => ({ default: m.CinemaPage })),
);
const StreamsPage = lazy(() =>
  import('@/pages/StreamsPage').then((m) => ({ default: m.StreamsPage })),
);
const PlaylistsPage = lazy(() =>
  import('@/pages/PlaylistsPage').then((m) => ({ default: m.PlaylistsPage })),
);
const InsightsPage = lazy(() =>
  import('@/pages/InsightsPage').then((m) => ({ default: m.InsightsPage })),
);
const SettingsPage = lazy(() =>
  import('@/pages/SettingsPage').then((m) => ({ default: m.SettingsPage })),
);

import { useUIStore } from '@/store/useUIStore';
import { useLibraryStore } from '@/store/useLibraryStore';
import { usePlayerStore, isVideoLikeItem } from '@/store/usePlayerStore';
import { useUpdaterStore } from '@/store/useUpdaterStore';
import { audioEngine } from '@/lib/audioEngine';
import { bindMediaSessionHandlers } from '@/lib/mediaSession';
import { parseSubtitleAuto } from '@/lib/subtitleParser';
import { isTauriEnv, tauriApi } from '@/lib/tauri';
import { getTranslations } from '@/i18n/translations';

export default function App() {
  const {
    activeNav,
    language,
    dragActive,
    setDragActive,
    setCommandPaletteOpen,
    hydrateSettings,
    showToast,
  } = useUIStore();

  const { bootstrap, refreshLibrary, setScanProgress, importFiles } = useLibraryStore();
  const hydratePlayerSettings = usePlayerStore((s) => s.hydratePlayerSettings);
  const { initVersion, hydrateUpdaterSettings } = useUpdaterStore();
  const t = getTranslations(language);

  // 1. Initial Bootstrap + Rust Event Wiring (StrictMode-safe with cancellation flag)
  useEffect(() => {
    let cancelled = false;
    void initVersion();
    let updateInitialTimer: number | null = null;
    let updatePeriodicTimer: number | null = null;
    let scanClearTimer: number | null = null;
    let libraryRefreshTimer: number | null = null;

    const handleOpenPaths = async (paths: string[]) => {
      if (paths.length === 0) return;
      const imported = await useLibraryStore.getState().importFiles(paths);
      if (!cancelled && imported.length > 0) {
        await usePlayerStore.getState().playMedia(imported[0], imported);
        const tr = getTranslations(useUIStore.getState().language);
        useUIStore.getState().showToast(`${tr.player.playingNow} "${imported[0].title}"`, 'success');
      }
    };

    void bootstrap().then(async (rawSettings) => {
      if (cancelled) return;
      hydrateSettings(rawSettings);
      hydratePlayerSettings(rawSettings);
      hydrateUpdaterSettings(rawSettings);
      void tauriApi.revealMainWindow();

      const seed = await tauriApi.consumeSetupSeed();
      if (cancelled) return;
      if (seed) {
        const ui = useUIStore.getState();
        if (seed.theme) {
          ui.setTheme(seed.theme as Parameters<typeof ui.setTheme>[0], true);
        }
        if (seed.language === 'vi' || seed.language === 'en') {
          ui.setLanguage(seed.language, true);
        }
        if (seed.initialFolder) {
          void useLibraryStore
            .getState()
            .addFolder(seed.initialFolder, 'mixed')
            .catch((e) => ui.showToast(String(e), 'error'));
        }
        const tr = getTranslations(useUIStore.getState().language);
        ui.showToast(tr.player.welcomeSeedApplied, 'success');
      }

      const cliFiles = await tauriApi.takeStartupFiles();
      if (!cancelled && cliFiles.length > 0) {
        await handleOpenPaths(cliFiles);
      } else if (!cancelled) {
        usePlayerStore.getState().restorePlaybackSession(useLibraryStore.getState().items);
      }

      if (!cancelled && useUpdaterStore.getState().autoCheckEnabled) {
        updateInitialTimer = window.setTimeout(() => {
          if (!cancelled) void useUpdaterStore.getState().checkForUpdates({ silent: true });
        }, 4000);
        updatePeriodicTimer = window.setInterval(
          () => {
            if (!cancelled && useUpdaterStore.getState().autoCheckEnabled) {
              void useUpdaterStore.getState().checkForUpdates({ silent: true });
            }
          },
          6 * 60 * 60 * 1000,
        );
      }
    });

    // Wire Dual-Deck Web Audio Engine callbacks
    audioEngine.setCallbacks({
      onTimeUpdate: (cur, dur) => {
        usePlayerStore.getState().setProgressExternal(cur, dur);
      },
      onEnded: () => {
        void usePlayerStore.getState().playNext(false);
      },
      onCrossfadeTrigger: () => {
        void usePlayerStore.getState().playNext(true);
      },
      shouldTriggerCrossfade: () => usePlayerStore.getState().canCrossfadeToNext(),
    });

    // Wire Windows SMTC MediaSession hardware keys
    bindMediaSessionHandlers({
      onPlay: () => {
        if (!usePlayerStore.getState().isPlaying) void usePlayerStore.getState().togglePlay();
      },
      onPause: () => {
        if (usePlayerStore.getState().isPlaying) void usePlayerStore.getState().togglePlay();
      },
      onNext: () => void usePlayerStore.getState().playNext(false),
      onPrev: () => void usePlayerStore.getState().playPrev(),
      onSeekTo: (sec) => usePlayerStore.getState().seek(sec),
    });

    // Keep player state in sync whenever library items change (favorite toggle, deletion, watcher prune)
    const unsubLibrary = useLibraryStore.subscribe((state, prevState) => {
      if (state.items === prevState.items) return;
      const p = usePlayerStore.getState();
      if (!p.currentItem) return;
      const live = state.items.find((i) => i.id === p.currentItem!.id);
      if (!live) {
        p.stopPlaybackForDeletedItem(p.currentItem.id);
      } else if (live.isFavorite !== p.currentItem.isFavorite) {
        p.syncItemFavorite(live.id, live.isFavorite);
      }
    });

    // Push theme/language/vibrancy/lowSpec changes immediately to Mini-Player when open
    const unsubUi = useUIStore.subscribe((state, prevState) => {
      if (
        state.miniPlayerOpen &&
        (state.theme !== prevState.theme ||
          state.language !== prevState.language ||
          state.windowVibrancy !== prevState.windowVibrancy ||
          state.lowSpec !== prevState.lowSpec ||
          state.adaptiveColors !== prevState.adaptiveColors)
      ) {
        usePlayerStore.getState().broadcastMiniSync();
      }
    });

    const unlisteners: Promise<() => void>[] = [
      tauriApi.onScanProgress((ev) => {
        if (scanClearTimer !== null) {
          window.clearTimeout(scanClearTimer);
          scanClearTimer = null;
        }
        setScanProgress(ev);
        if (ev.done) {
          scanClearTimer = window.setTimeout(() => {
            scanClearTimer = null;
            setScanProgress(null);
          }, 2500);
        }
      }),
      tauriApi.onServerInfoUpdated((info) => {
        useLibraryStore.getState().setServerInfo(info);
      }),
      tauriApi.onLibraryUpdated(() => {
        // Debounce bursty watcher / batch updates into a single SQLite fetch
        if (libraryRefreshTimer !== null) {
          window.clearTimeout(libraryRefreshTimer);
        }
        libraryRefreshTimer = window.setTimeout(() => {
          libraryRefreshTimer = null;
          void refreshLibrary();
        }, 250);
      }),
      tauriApi.onOpenFiles((paths) => {
        void handleOpenPaths(paths);
      }),
      tauriApi.onMiniVisibility((visible) => {
        useUIStore.getState().setMiniPlayerOpen(visible);
        if (visible) {
          usePlayerStore.getState().broadcastMiniSync();
        }
      }),
      tauriApi.onTrayAction((action) => {
        const p = usePlayerStore.getState();
        if (action === 'play_pause') void p.togglePlay();
        else if (action === 'next') void p.playNext(false);
        else if (action === 'prev') void p.playPrev();
        else if (action === 'toggle_mini') void tauriApi.toggleMiniPlayer();
      }),
      tauriApi.listenEvent<{ action: string; value?: number }>('mini-control', (cmd) => {
        const p = usePlayerStore.getState();
        if (cmd.action === 'toggle') void p.togglePlay();
        else if (cmd.action === 'next') void p.playNext(false);
        else if (cmd.action === 'prev') void p.playPrev();
        else if (cmd.action === 'seek' && cmd.value !== undefined) p.seek(cmd.value);
        else if (cmd.action === 'toggle_mute') p.toggleMute();
        else if (cmd.action === 'volume' && cmd.value !== undefined) p.setVolume(cmd.value);
        else if (cmd.action === 'request_sync') {
          useUIStore.getState().setMiniPlayerOpen(true);
          p.broadcastMiniSync();
        }
      }),
    ];

    // Native Tauri OS Drag-and-Drop anywhere on window
    if (isTauriEnv()) {
      const dropPromise = getCurrentWindow().onDragDropEvent(async (ev) => {
        if (ev.payload.type === 'enter' || ev.payload.type === 'over') {
          setDragActive(true);
        } else if (ev.payload.type === 'leave') {
          setDragActive(false);
        } else if (ev.payload.type === 'drop') {
          setDragActive(false);
          const paths = ev.payload.paths || [];
          if (paths.length === 0) return;

          const tr = getTranslations(useUIStore.getState().language);
          const subFiles = paths.filter((p) => /\.(srt|vtt|ass|ssa)$/i.test(p));
          const lrcFiles = paths.filter((p) => /\.lrc$/i.test(p));
          const mediaPaths = paths.filter(
            (p) => !/\.(srt|vtt|ass|ssa|lrc)$/i.test(p),
          );

          if (subFiles.length > 0) {
            try {
              const raw = await tauriApi.readTextFile(subFiles[0]);
              const ext = subFiles[0].split('.').pop();
              const cues = parseSubtitleAuto(raw, ext);
              const label = subFiles[0].split(/[\\/]/).pop() || 'Dropped Subtitle';
              usePlayerStore.getState().setCustomSubtitles(cues, label);
              showToast(`${tr.cinema.subtitleLoaded} "${label}" (${cues.length} ${tr.cinema.subtitleLines})`, 'success');
            } catch (e) {
              showToast(String(e), 'error');
            }
          }

          if (lrcFiles.length > 0) {
            try {
              const raw = await tauriApi.readTextFile(lrcFiles[0]);
              usePlayerStore.getState().loadCustomLrcText(raw);
              showToast(tr.player.lrcLoadedToast, 'success');
            } catch (e) {
              showToast(String(e), 'error');
            }
          }

          if (mediaPaths.length > 0) {
            try {
              const imported = await importFiles(mediaPaths);
              if (imported.length > 0) {
                await usePlayerStore.getState().playMedia(imported[0], imported);
                showToast(`${tr.player.playingNow} "${imported[0].title}"`, 'success');
              }
            } catch (e) {
              showToast(String(e), 'error');
            }
          }
        }
      });
      unlisteners.push(dropPromise);
    }

    return () => {
      cancelled = true;
      unsubLibrary();
      unsubUi();
      if (updateInitialTimer !== null) window.clearTimeout(updateInitialTimer);
      if (updatePeriodicTimer !== null) window.clearInterval(updatePeriodicTimer);
      if (scanClearTimer !== null) window.clearTimeout(scanClearTimer);
      if (libraryRefreshTimer !== null) window.clearTimeout(libraryRefreshTimer);
      for (const p of unlisteners) {
        void p.then((fn) => fn());
      }
    };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  // 2. Sleep Timer + Conditional Mini-Player Sync Ticker (1s)
  useEffect(() => {
    const id = window.setInterval(() => {
      const p = usePlayerStore.getState();
      p.tickSleepTimer();
      if (p.isPlaying && useUIStore.getState().miniPlayerOpen) {
        p.broadcastMiniSync();
      }
    }, 1000);
    return () => window.clearInterval(id);
  }, []);

  // 3. Global App Keyboard Shortcuts (Ctrl+K, Space, M, ArrowLeft/ArrowRight for Music)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setCommandPaletteOpen(!useUIStore.getState().commandPaletteOpen);
        return;
      }
      if (e.ctrlKey || e.metaKey || e.altKey) return;

      const target = e.target as HTMLElement | null;
      if (
        target instanceof HTMLInputElement ||
        target instanceof HTMLTextAreaElement ||
        target instanceof HTMLSelectElement ||
        target?.isContentEditable
      ) {
        return;
      }
      if (useUIStore.getState().commandPaletteOpen) return;

      if (e.key === 'Escape') {
        const ui = useUIStore.getState();
        if (ui.cinemaOpen) return;
        if (ui.sleepTimerOpen) {
          e.preventDefault();
          ui.setSleepTimerOpen(false);
        } else if (ui.eqOpen) {
          e.preventDefault();
          ui.setEqOpen(false);
        } else if (ui.queueOpen) {
          e.preventDefault();
          ui.setQueueOpen(false);
        } else if (ui.nowPlayingOpen) {
          e.preventDefault();
          ui.setNowPlayingOpen(false);
        }
        return;
      }

      if (e.code === 'Space') {
        if (target?.closest('button, a, [role="button"], summary')) return;
        e.preventDefault();
        void usePlayerStore.getState().togglePlay();
      } else if (e.key === 'm' || e.key === 'M') {
        usePlayerStore.getState().toggleMute();
      } else if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
        // CinemaStage handles video arrows; handle audio arrows globally as documented in Settings
        const p = usePlayerStore.getState();
        const cinemaOpen = useUIStore.getState().cinemaOpen;
        if (p.currentItem && !cinemaOpen && !isVideoLikeItem(p.currentItem)) {
          e.preventDefault();
          const delta = (e.shiftKey ? 30 : 10) * (e.key === 'ArrowRight' ? 1 : -1);
          p.seek(Math.max(0, p.currentTime + delta));
        }
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [setCommandPaletteOpen]);

  const renderPage = () => {
    switch (activeNav) {
      case 'home':
        return <HomePage />;
      case 'music':
        return <MusicPage />;
      case 'cinema':
        return <CinemaPage />;
      case 'streams':
        return <StreamsPage />;
      case 'playlists':
        return <PlaylistsPage />;
      case 'insights':
        return <InsightsPage />;
      case 'settings':
        return <SettingsPage />;
    }
  };

  return (
    <div className="studio-window-frame relative flex h-screen w-screen flex-col overflow-hidden rounded-xl">
      <AuroraBackdrop />
      <Titlebar />

      <div className="relative flex min-h-0 flex-1 overflow-hidden">
        <Sidebar />
        <main className="relative min-w-0 flex-1 overflow-hidden">
          <Suspense fallback={null}>
            <AnimatePresence mode="wait">
              <motion.div
                key={activeNav}
                initial={{ opacity: 0, y: 6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -4 }}
                transition={{ duration: 0.14, ease: [0.2, 0, 0, 1] }}
                className="h-full w-full"
              >
                {renderPage()}
              </motion.div>
            </AnimatePresence>
          </Suspense>
        </main>
      </div>

      {/* Floating Player Dock & Immersive Overlays */}
      <FloatingDock />
      <Suspense fallback={null}>
        <NowPlayingOverlay />
        <CinemaStage />
        <EqualizerDrawer />
        <QueueDrawer />
      </Suspense>
      <CommandPalette />
      <SleepTimerModal />
      <UpdateBanner />
      <UpdateModal />
      <ToastBanner />

      {/* Drag & Drop Overlay */}
      <AnimatePresence>
        {dragActive && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="pointer-events-none fixed inset-3 z-50 flex flex-col items-center justify-center rounded-2xl border-2 border-dashed border-[var(--accent)] bg-[var(--bg-canvas)]/90 backdrop-blur-md"
          >
            <div className="studio-btn-primary mb-3 flex h-14 w-14 items-center justify-center rounded-xl">
              <Upload size={26} />
            </div>
            <p className="font-display text-base font-semibold text-[var(--text-primary)]">
              {t.player.dropFilesHint}
            </p>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
