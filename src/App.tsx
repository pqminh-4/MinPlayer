import { useEffect } from 'react';
import { AnimatePresence, motion } from 'framer-motion';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { Upload } from 'lucide-react';

import { AuroraBackdrop } from '@/components/aurora/AuroraBackdrop';
import { Titlebar } from '@/components/layout/Titlebar';
import { Sidebar } from '@/components/layout/Sidebar';
import { FloatingDock } from '@/components/player/FloatingDock';
import { EqualizerDrawer } from '@/components/player/EqualizerDrawer';
import { QueueDrawer } from '@/components/player/QueueDrawer';
import { NowPlayingOverlay } from '@/components/player/NowPlayingOverlay';
import { CinemaStage } from '@/components/cinema/CinemaStage';
import { CommandPalette } from '@/components/common/CommandPalette';
import { SleepTimerModal } from '@/components/common/SleepTimerModal';
import { ToastBanner } from '@/components/common/ToastBanner';
import { UpdateBanner } from '@/components/updater/UpdateBanner';
import { UpdateModal } from '@/components/updater/UpdateModal';

import { HomePage } from '@/pages/HomePage';
import { MusicPage } from '@/pages/MusicPage';
import { CinemaPage } from '@/pages/CinemaPage';
import { StreamsPage } from '@/pages/StreamsPage';
import { PlaylistsPage } from '@/pages/PlaylistsPage';
import { InsightsPage } from '@/pages/InsightsPage';
import { SettingsPage } from '@/pages/SettingsPage';

import { useUIStore } from '@/store/useUIStore';
import { useLibraryStore } from '@/store/useLibraryStore';
import { usePlayerStore } from '@/store/usePlayerStore';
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

  // 1. Initial Bootstrap + Rust Event Wiring
  useEffect(() => {
    void initVersion();
    let updateInitialTimer: number | null = null;
    let updatePeriodicTimer: number | null = null;

    void bootstrap().then(async (rawSettings) => {
      hydrateSettings(rawSettings);
      hydratePlayerSettings(rawSettings);
      hydrateUpdaterSettings(rawSettings);

      // Apply first-run personalization written by MinPlayer Aurora Setup Bootstrapper
      const seed = await tauriApi.consumeSetupSeed();
      if (seed) {
        const ui = useUIStore.getState();
        if (seed.theme) {
          ui.setTheme(seed.theme as Parameters<typeof ui.setTheme>[0], true);
        }
        if (seed.language === 'vi' || seed.language === 'en') {
          ui.setLanguage(seed.language, true);
        }
        if (seed.initialFolder) {
          void useLibraryStore.getState().addFolder(seed.initialFolder, 'mixed');
        }
        ui.showToast('Chào mừng đến với MinPlayer! Đã áp dụng thiết lập cá nhân hoá của bạn.', 'success');
      }

      // Auto-open files launched from Windows Explorer ("Open With -> MinPlayer")
      const cliFiles = await tauriApi.takeStartupFiles();
      if (cliFiles.length > 0) {
        const imported = await useLibraryStore.getState().importFiles(cliFiles);
        if (imported.length > 0) {
          await usePlayerStore.getState().playMedia(imported[0], imported);
        }
      }

      if (useUpdaterStore.getState().autoCheckEnabled) {
        // Gentle 4s delay after startup so app launch stays instant
        updateInitialTimer = window.setTimeout(() => {
          void useUpdaterStore.getState().checkForUpdates({ silent: true });
        }, 4000);
        // Periodic background check every 6 hours
        updatePeriodicTimer = window.setInterval(
          () => {
            if (useUpdaterStore.getState().autoCheckEnabled) {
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

    const unlisteners: Promise<() => void>[] = [
      tauriApi.onScanProgress((ev) => {
        setScanProgress(ev);
        if (ev.done) {
          setTimeout(() => setScanProgress(null), 2500);
        }
      }),
      tauriApi.onLibraryUpdated(() => {
        void refreshLibrary();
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
        else if (cmd.action === 'request_sync') p.broadcastMiniSync();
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
              showToast(`Đã gắn phụ đề "${label}" (${cues.length} dòng)`, 'success');
            } catch (e) {
              showToast(String(e), 'error');
            }
          }

          if (lrcFiles.length > 0) {
            try {
              const raw = await tauriApi.readTextFile(lrcFiles[0]);
              usePlayerStore.getState().loadCustomLrcText(raw);
              showToast('Đã nạp lời bài hát .lrc', 'success');
            } catch (e) {
              showToast(String(e), 'error');
            }
          }

          if (mediaPaths.length > 0) {
            const imported = await importFiles(mediaPaths);
            if (imported.length > 0) {
              await usePlayerStore.getState().playMedia(imported[0], imported);
              showToast(`Đang phát "${imported[0].title}"`, 'success');
            }
          }
        }
      });
      unlisteners.push(dropPromise);
    }

    return () => {
      if (updateInitialTimer) window.clearTimeout(updateInitialTimer);
      if (updatePeriodicTimer) window.clearInterval(updatePeriodicTimer);
      for (const p of unlisteners) {
        void p.then((fn) => fn());
      }
    };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  // 2. Sleep Timer + Periodic Mini-Player Sync Ticker (1s)
  useEffect(() => {
    const id = window.setInterval(() => {
      const p = usePlayerStore.getState();
      p.tickSleepTimer();
      if (p.isPlaying) {
        p.broadcastMiniSync();
      }
    }, 1000);
    return () => window.clearInterval(id);
  }, []);

  // 3. Global App Keyboard Shortcuts (Ctrl+K, Space, M)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setCommandPaletteOpen(!useUIStore.getState().commandPaletteOpen);
        return;
      }
      if (
        e.target instanceof HTMLInputElement ||
        e.target instanceof HTMLTextAreaElement ||
        e.target instanceof HTMLSelectElement
      ) {
        return;
      }
      if (e.code === 'Space') {
        e.preventDefault();
        void usePlayerStore.getState().togglePlay();
      } else if (e.key === 'm' || e.key === 'M') {
        usePlayerStore.getState().toggleMute();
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
    <div className="aurora-window-frame relative flex h-screen w-screen flex-col overflow-hidden rounded-xl">
      <AuroraBackdrop />
      <Titlebar />

      <div className="relative flex min-h-0 flex-1 overflow-hidden">
        <Sidebar />
        <main className="relative min-w-0 flex-1 overflow-hidden">
          <AnimatePresence mode="wait">
            <motion.div
              key={activeNav}
              initial={{ opacity: 0, y: 10 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -8 }}
              transition={{ duration: 0.18, ease: 'easeOut' }}
              className="h-full w-full"
            >
              {renderPage()}
            </motion.div>
          </AnimatePresence>
        </main>
      </div>

      {/* Floating Player Dock & Immersive Overlays */}
      <FloatingDock />
      <NowPlayingOverlay />
      <CinemaStage />
      <EqualizerDrawer />
      <QueueDrawer />
      <CommandPalette />
      <SleepTimerModal />
      <UpdateBanner />
      <UpdateModal />
      <ToastBanner />

      {/* Drag & Drop Frosted Glass Overlay */}
      <AnimatePresence>
        {dragActive && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="pointer-events-none fixed inset-3 z-50 flex flex-col items-center justify-center rounded-3xl border-2 border-dashed border-[rgb(var(--aurora-1))] bg-slate-950/75 backdrop-blur-2xl"
          >
            <div className="aurora-btn-primary mb-4 flex h-16 w-16 items-center justify-center rounded-2xl">
              <Upload size={30} />
            </div>
            <p className="font-display text-lg font-bold text-white">{t.player.dropFilesHint}</p>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
