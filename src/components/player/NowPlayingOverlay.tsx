import { AnimatePresence, motion } from 'framer-motion';
import {
  AudioWaveform,
  ChevronDown,
  Heart,
  Pause,
  Play,
  Repeat,
  Repeat1,
  Shuffle,
  SkipBack,
  SkipForward,
  Sliders,
} from 'lucide-react';
import { useUIStore } from '@/store/useUIStore';
import { usePlayerStore } from '@/store/usePlayerStore';
import { useLibraryStore } from '@/store/useLibraryStore';
import { ArtworkThumb } from '@/components/common/ArtworkThumb';
import { AudioVisualizer } from './AudioVisualizer';
import { SyncedLyricsPanel } from './SyncedLyricsPanel';
import { formatTime, isLosslessTrack } from '@/lib/format';
import { getTranslations } from '@/i18n/translations';
import type { VisualizerMode } from '@/types/media';

const VIS_MODES: VisualizerMode[] = ['orb', 'ribbon', 'bars', 'off'];

export function NowPlayingOverlay() {
  const { nowPlayingOpen, setNowPlayingOpen, setEqOpen, language } = useUIStore();
  const t = getTranslations(language);
  const {
    currentItem,
    isPlaying,
    currentTime,
    duration,
    shuffle,
    repeat,
    visualizerMode,
    togglePlay,
    playNext,
    playPrev,
    seek,
    toggleShuffle,
    cycleRepeat,
    setVisualizerMode,
  } = usePlayerStore();
  const { items, toggleFavorite } = useLibraryStore();

  const liveItem = currentItem
    ? items.find((i) => i.id === currentItem.id) ?? currentItem
    : null;

  return (
    <AnimatePresence>
      {nowPlayingOpen && liveItem && (
        <motion.div
          initial={{ opacity: 0, y: 40 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: 40 }}
          transition={{ duration: 0.3, ease: [0.22, 1, 0.36, 1] }}
          className="fixed inset-x-0 top-12 bottom-0 z-35 flex flex-col overflow-hidden bg-[#050814]/82 backdrop-blur-3xl"
        >
          {/* Top Bar */}
          <div className="flex items-center justify-between px-8 py-4">
            <button
              onClick={() => setNowPlayingOpen(false)}
              className="aurora-pill flex items-center gap-2 rounded-xl px-3.5 py-2 text-xs font-medium text-slate-200 hover:text-white"
            >
              <ChevronDown size={16} />
              {t.common.collapse}
            </button>

            <div className="flex items-center gap-2">
              {VIS_MODES.map((m) => (
                <button
                  key={m}
                  onClick={() => setVisualizerMode(m)}
                  className={`rounded-xl px-3 py-1.5 text-xs capitalize transition ${
                    visualizerMode === m
                      ? 'aurora-active-nav text-white'
                      : 'bg-white/5 text-slate-400 hover:text-white'
                  }`}
                >
                  {m}
                </button>
              ))}
              <button
                onClick={() => setEqOpen(true)}
                className="aurora-pill ml-1 flex items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs text-slate-200"
              >
                <Sliders size={14} />
                EQ
              </button>
            </div>
          </div>

          {/* Main 2-Column Spatial Showcase */}
          <div className="grid flex-1 grid-cols-1 gap-8 overflow-hidden px-10 pb-6 lg:grid-cols-2">
            {/* Left: Floating Aurora Cover & Cosmic Orb */}
            <div className="flex flex-col items-center justify-center">
              <div className="relative flex h-[340px] w-[340px] items-center justify-center sm:h-[390px] sm:w-[390px]">
                {visualizerMode === 'orb' && (
                  <AudioVisualizer
                    mode="orb"
                    isPlaying={isPlaying}
                    className="pointer-events-none absolute inset-0 h-full w-full"
                  />
                )}
                <motion.div
                  animate={{ scale: isPlaying ? 1 : 0.94 }}
                  transition={{ type: 'spring', stiffness: 200, damping: 20 }}
                  className="relative z-10 h-60 w-60 overflow-hidden rounded-3xl shadow-[0_24px_80px_rgba(0,0,0,0.75)] ring-1 ring-white/20 sm:h-68 sm:w-68"
                >
                  <ArtworkThumb
                    item={liveItem}
                    className="h-full w-full"
                    iconSize={56}
                    rounded="rounded-3xl"
                  />
                </motion.div>
              </div>

              <div className="mt-2 max-w-md text-center">
                <div className="flex items-center justify-center gap-2">
                  <h2 className="font-display truncate text-2xl font-bold text-white">
                    {liveItem.title}
                  </h2>
                  <button
                    onClick={() => void toggleFavorite(liveItem.id)}
                    className={liveItem.isFavorite ? 'text-rose-400' : 'text-slate-400 hover:text-white'}
                  >
                    <Heart size={20} fill={liveItem.isFavorite ? 'currentColor' : 'none'} />
                  </button>
                </div>
                <p className="mt-1 text-sm text-slate-300/85">
                  {liveItem.artist || t.music.unknownArtist}
                  {liveItem.album ? ` • ${liveItem.album}` : ''}
                </p>

                {/* Audiophile Specs Pills */}
                <div className="mt-3 flex flex-wrap items-center justify-center gap-2 text-[11px]">
                  {liveItem.audioCodec && (
                    <span className="aurora-pill font-mono-num rounded-full px-2.5 py-0.5 text-cyan-200 uppercase">
                      {liveItem.audioCodec}
                    </span>
                  )}
                  {isLosslessTrack(liveItem) && (
                    <span className="rounded-full border border-cyan-400/40 bg-cyan-400/15 px-2.5 py-0.5 font-semibold text-cyan-200">
                      Lossless Hi-Res
                    </span>
                  )}
                  {liveItem.sampleRate && (
                    <span className="aurora-pill font-mono-num rounded-full px-2.5 py-0.5 text-slate-300">
                      {(liveItem.sampleRate / 1000).toFixed(1)} kHz
                    </span>
                  )}
                  {liveItem.bitrate && (
                    <span className="aurora-pill font-mono-num rounded-full px-2.5 py-0.5 text-slate-300">
                      {liveItem.bitrate} kbps
                    </span>
                  )}
                </div>
              </div>

              {/* Lower ribbon/bars visualizer if not in orb mode */}
              {visualizerMode !== 'orb' && visualizerMode !== 'off' && (
                <div className="mt-4 h-20 w-full max-w-md">
                  <AudioVisualizer
                    mode={visualizerMode}
                    isPlaying={isPlaying}
                    className="h-full w-full"
                  />
                </div>
              )}

              {/* Immersive Transport */}
              <div className="mt-5 w-full max-w-md space-y-3">
                <div className="flex items-center gap-3">
                  <span className="font-mono-num w-11 text-right text-xs text-slate-300">
                    {formatTime(currentTime)}
                  </span>
                  <input
                    type="range"
                    min={0}
                    max={duration || 1}
                    step={0.1}
                    value={Math.min(duration || 1, currentTime)}
                    onChange={(e) => seek(parseFloat(e.target.value))}
                    className="aurora-slider flex-1"
                  />
                  <span className="font-mono-num w-11 text-xs text-slate-400">
                    {formatTime(duration)}
                  </span>
                </div>
                <div className="flex items-center justify-center gap-5">
                  <button
                    onClick={toggleShuffle}
                    className={shuffle ? 'text-[rgb(var(--aurora-1))]' : 'text-slate-400 hover:text-white'}
                  >
                    <Shuffle size={18} />
                  </button>
                  <button
                    onClick={() => void playPrev()}
                    className="rounded-full p-2 text-white hover:bg-white/10"
                  >
                    <SkipBack size={22} fill="currentColor" />
                  </button>
                  <button
                    onClick={() => void togglePlay()}
                    className="aurora-btn-primary flex h-13 w-13 items-center justify-center rounded-full"
                  >
                    {isPlaying ? (
                      <Pause size={24} fill="currentColor" />
                    ) : (
                      <Play size={24} fill="currentColor" className="ml-0.5" />
                    )}
                  </button>
                  <button
                    onClick={() => void playNext(false)}
                    className="rounded-full p-2 text-white hover:bg-white/10"
                  >
                    <SkipForward size={22} fill="currentColor" />
                  </button>
                  <button
                    onClick={cycleRepeat}
                    className={repeat !== 'off' ? 'text-[rgb(var(--aurora-1))]' : 'text-slate-400 hover:text-white'}
                  >
                    {repeat === 'one' ? <Repeat1 size={18} /> : <Repeat size={18} />}
                  </button>
                </div>
              </div>
            </div>

            {/* Right: Frosted Glass Synced Lyrics Stage */}
            <div className="aurora-card flex h-full flex-col overflow-hidden rounded-3xl p-6">
              <SyncedLyricsPanel />
            </div>
          </div>

          {visualizerMode === 'off' && (
            <div className="pointer-events-none absolute right-8 bottom-4 flex items-center gap-1.5 text-[11px] text-slate-500">
              <AudioWaveform size={12} /> {t.player.visualizerOff}
            </div>
          )}
        </motion.div>
      )}
    </AnimatePresence>
  );
}
