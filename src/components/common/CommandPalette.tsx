import { useEffect, useMemo, useRef, useState } from 'react';
import { AnimatePresence, motion } from 'framer-motion';
import {
  ArrowDownToLine,
  AudioWaveform,
  Clock,
  FolderPlus,
  Maximize2,
  Palette,
  PictureInPicture2,
  Play,
  Search,
  Sliders,
  Sparkles,
} from 'lucide-react';
import { useUIStore } from '@/store/useUIStore';
import { useLibraryStore } from '@/store/useLibraryStore';
import { usePlayerStore } from '@/store/usePlayerStore';
import { useUpdaterStore } from '@/store/useUpdaterStore';
import { ArtworkThumb } from './ArtworkThumb';
import { tauriApi } from '@/lib/tauri';
import { AURORA_THEMES } from '@/styles/themes';
import { VISUALIZER_STYLES } from '@/lib/visualizer/presets';
import { formatMs } from '@/lib/format';
import { getTranslations } from '@/i18n/translations';
import type { MediaItem } from '@/types/media';

interface QuickCmd {
  id: string;
  label: string;
  hint: string;
  icon: typeof Sparkles;
  run: () => void;
}

export function CommandPalette() {
  const {
    commandPaletteOpen,
    setCommandPaletteOpen,
    setEqOpen,
    setSleepTimerOpen,
    setTheme,
    setActiveNav,
    language,
    showToast,
  } = useUIStore();
  const { items, addFolder } = useLibraryStore();
  const { playMedia, setSleepTimerMinutes, setVisualizerMode, updateVisualizerSettings } =
    usePlayerStore();
  const checkForUpdates = useUpdaterStore((s) => s.checkForUpdates);
  const t = getTranslations(language);

  const [query, setQuery] = useState('');
  const [ftsResults, setFtsResults] = useState<MediaItem[]>([]);
  const [selectedIdx, setSelectedIdx] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!commandPaletteOpen) return;
    setQuery('');
    setFtsResults([]);
    setSelectedIdx(0);
    const focusId = window.setTimeout(() => inputRef.current?.focus(), 40);
    const onEsc = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        setCommandPaletteOpen(false);
      }
    };
    window.addEventListener('keydown', onEsc);
    return () => {
      window.clearTimeout(focusId);
      window.removeEventListener('keydown', onEsc);
    };
  }, [commandPaletteOpen, setCommandPaletteOpen]);

  useEffect(() => {
    if (!commandPaletteOpen) return;
    const trimmed = query.trim();
    if (!trimmed) {
      setFtsResults(items.slice(0, 8));
      return;
    }
    let cancelled = false;
    const id = window.setTimeout(async () => {
      const hits = await tauriApi.searchLibrary(trimmed, 16);
      if (cancelled) return;
      if (hits.length > 0) {
        setFtsResults(hits);
      } else {
        const low = trimmed.toLowerCase();
        setFtsResults(
          items
            .filter(
              (i) =>
                i.title.toLowerCase().includes(low) ||
                (i.artist || '').toLowerCase().includes(low) ||
                (i.album || '').toLowerCase().includes(low),
            )
            .slice(0, 12),
        );
      }
      setSelectedIdx(0);
    }, 90);
    return () => {
      cancelled = true;
      window.clearTimeout(id);
    };
  }, [query, commandPaletteOpen, items]);

  const quickCommands = useMemo<QuickCmd[]>(() => {
    const base: QuickCmd[] = [
      {
        id: 'cmd-eq',
        label: t.commandPalette.cmdEq,
        hint: 'Audio DSP',
        icon: Sliders,
        run: () => setEqOpen(true),
      },
      {
        id: 'cmd-mini',
        label: t.commandPalette.cmdMini,
        hint: 'Alt+Shift+M',
        icon: PictureInPicture2,
        run: () => void tauriApi.toggleMiniPlayer(),
      },
      {
        id: 'cmd-sleep-30',
        label: t.commandPalette.cmdSleep30,
        hint: 'Fade-out',
        icon: Clock,
        run: () => {
          setSleepTimerMinutes(30);
          showToast(`${t.sleep.setMinutesToast} 30 ${t.sleep.minutes}`, 'success');
        },
      },
      {
        id: 'cmd-sleep-modal',
        label: t.commandPalette.cmdSleepModal,
        hint: 'Sleep Timer',
        icon: Clock,
        run: () => setSleepTimerOpen(true),
      },
      {
        id: 'cmd-folder',
        label: t.commandPalette.cmdFolder,
        hint: 'Library',
        icon: FolderPlus,
        run: async () => {
          const picked = await tauriApi.pickFolder();
          if (picked) {
            try {
              await addFolder(picked, 'mixed');
            } catch (e) {
              showToast(String(e), 'error');
            }
          }
        },
      },
      {
        id: 'cmd-streams',
        label: t.commandPalette.cmdStreams,
        hint: 'Streams',
        icon: Sparkles,
        run: () => setActiveNav('streams'),
      },
      {
        id: 'cmd-check-update',
        label: t.commandPalette.cmdCheckUpdate,
        hint: 'Updater',
        icon: ArrowDownToLine,
        run: () => void checkForUpdates({ silent: false }),
      },
      {
        id: 'cmd-vis-stage',
        label: t.commandPalette.cmdVisualizerStage,
        hint: 'V • Visualizer',
        icon: Maximize2,
        run: () => {
          const p = usePlayerStore.getState();
          const next = p.visualizerSettings.stageLayout === 'stage' ? 'split' : 'stage';
          updateVisualizerSettings({ stageLayout: next });
          if (p.currentItem) {
            useUIStore.getState().setNowPlayingOpen(true);
          }
        },
      },
      ...VISUALIZER_STYLES.map((style) => {
        const name = language === 'vi' ? style.nameVi : style.nameEn;
        return {
          id: `vis-${style.id}`,
          label: `${t.commandPalette.cmdVisualizerPrefix}: ${name}`,
          hint: 'Visualizer',
          icon: AudioWaveform,
          run: () => {
            setVisualizerMode(style.id);
            showToast(`${t.commandPalette.cmdVisualizerPrefix}: ${name}`, 'info');
          },
        };
      }),
      ...AURORA_THEMES.map((th) => {
        const themeName = language === 'vi' ? th.nameVi : th.nameEn;
        return {
          id: `theme-${th.id}`,
          label: `${t.commandPalette.cmdThemePrefix}: ${themeName}`,
          hint: 'Theme',
          icon: Palette,
          run: () => {
            setTheme(th.id);
            showToast(`Aurora Theme: ${themeName}`, 'info');
          },
        };
      }),
    ];

    const q = query.trim().toLowerCase();
    if (!q) return base.slice(0, 6);
    return base.filter(
      (c) => c.label.toLowerCase().includes(q) || c.hint.toLowerCase().includes(q),
    );
  }, [
    query,
    language,
    t,
    setEqOpen,
    setSleepTimerMinutes,
    setSleepTimerOpen,
    setActiveNav,
    setTheme,
    setVisualizerMode,
    updateVisualizerSettings,
    addFolder,
    showToast,
    checkForUpdates,
  ]);

  const combinedCount = ftsResults.length + quickCommands.length;

  const executeSelected = (idx: number) => {
    if (idx < ftsResults.length) {
      const target = ftsResults[idx];
      void playMedia(target, ftsResults);
      setCommandPaletteOpen(false);
    } else {
      const cmd = quickCommands[idx - ftsResults.length];
      if (cmd) {
        cmd.run();
        setCommandPaletteOpen(false);
      }
    }
  };

  return (
    <AnimatePresence>
      {commandPaletteOpen && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          onClick={() => setCommandPaletteOpen(false)}
          className="fixed inset-0 z-50 flex items-start justify-center bg-black/55 px-4 pt-20 backdrop-blur-sm"
        >
          <motion.div
            initial={{ opacity: 0, scale: 0.96, y: -12 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.96, y: -12 }}
            transition={{ duration: 0.18 }}
            onClick={(e) => e.stopPropagation()}
            className="aurora-floating w-full max-w-2xl overflow-hidden rounded-2xl"
          >
            {/* Input */}
            <div className="flex items-center gap-3 border-b border-white/10 px-4 py-3.5">
              <Search size={18} className="text-[rgb(var(--aurora-1))]" />
              <input
                ref={inputRef}
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Escape') setCommandPaletteOpen(false);
                  else if (e.key === 'ArrowDown') {
                    e.preventDefault();
                    setSelectedIdx((i) => (combinedCount > 0 ? (i + 1) % combinedCount : 0));
                  } else if (e.key === 'ArrowUp') {
                    e.preventDefault();
                    setSelectedIdx((i) =>
                      combinedCount > 0 ? (i - 1 + combinedCount) % combinedCount : 0,
                    );
                  } else if (e.key === 'Enter' && combinedCount > 0) {
                    e.preventDefault();
                    executeSelected(selectedIdx);
                  }
                }}
                placeholder={t.commandPalette.placeholder}
                className="flex-1 bg-transparent text-sm text-white placeholder-slate-400 outline-none"
              />
              <kbd className="font-mono-num rounded-md border border-white/15 bg-white/5 px-1.5 py-0.5 text-[10px] text-slate-400">
                ESC
              </kbd>
            </div>

            {/* Results */}
            <div className="max-h-[430px] overflow-y-auto p-2.5">
              {ftsResults.length > 0 && (
                <div className="mb-3">
                  <div className="px-2.5 py-1 text-[10px] font-semibold tracking-wider text-slate-400 uppercase">
                    {t.commandPalette.mediaResults}
                  </div>
                  {ftsResults.map((item, idx) => (
                    <button
                      key={item.id}
                      onClick={() => executeSelected(idx)}
                      onMouseEnter={() => setSelectedIdx(idx)}
                      className={`flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-left transition ${
                        selectedIdx === idx ? 'aurora-active-nav' : 'hover:bg-white/[0.06]'
                      }`}
                    >
                      <ArtworkThumb item={item} className="h-9 w-9 shrink-0" iconSize={15} rounded="rounded-lg" />
                      <div className="min-w-0 flex-1">
                        <div className="truncate text-xs font-semibold text-white">{item.title}</div>
                        <div className="truncate text-[11px] text-slate-400">
                          {item.artist || item.seriesName || item.mediaType.toUpperCase()}
                        </div>
                      </div>
                      <span className="font-mono-num text-[11px] text-slate-400">
                        {item.durationMs > 0 ? formatMs(item.durationMs) : 'LIVE'}
                      </span>
                      <Play size={13} className="text-[rgb(var(--aurora-1))]" />
                    </button>
                  ))}
                </div>
              )}

              {quickCommands.length > 0 && (
                <div>
                  <div className="px-2.5 py-1 text-[10px] font-semibold tracking-wider text-slate-400 uppercase">
                    {t.commandPalette.quickCommands}
                  </div>
                  {quickCommands.map((cmd, idx) => {
                    const globalIdx = ftsResults.length + idx;
                    return (
                      <button
                        key={cmd.id}
                        onClick={() => executeSelected(globalIdx)}
                        onMouseEnter={() => setSelectedIdx(globalIdx)}
                        className={`flex w-full items-center justify-between gap-3 rounded-xl px-3 py-2 text-left text-xs transition ${
                          selectedIdx === globalIdx
                            ? 'aurora-active-nav text-white'
                            : 'text-slate-200 hover:bg-white/[0.06]'
                        }`}
                      >
                        <span className="flex items-center gap-2.5 truncate">
                          <cmd.icon size={15} className="shrink-0 text-[rgb(var(--aurora-2))]" />
                          <span className="truncate">{cmd.label}</span>
                        </span>
                        <span className="font-mono-num shrink-0 rounded bg-white/8 px-1.5 py-0.5 text-[10px] text-slate-400">
                          {cmd.hint}
                        </span>
                      </button>
                    );
                  })}
                </div>
              )}

              {combinedCount === 0 && (
                <div className="py-10 text-center text-xs text-slate-400">
                  {t.commandPalette.noResults}
                </div>
              )}
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
