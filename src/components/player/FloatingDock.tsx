import { useRef, useState } from 'react';
import {
  AudioWaveform,
  Film,
  Heart,
  ListMusic,
  Maximize2,
  Mic2,
  Pause,
  Play,
  Repeat,
  Repeat1,
  Shuffle,
  SkipBack,
  SkipForward,
  Sliders,
  Volume2,
  VolumeX,
} from 'lucide-react';
import { usePlayerStore, isVideoLikeItem } from '@/store/usePlayerStore';
import { useUIStore } from '@/store/useUIStore';
import { useLibraryStore } from '@/store/useLibraryStore';
import { ArtworkThumb } from '@/components/common/ArtworkThumb';
import { AudioVisualizer } from './AudioVisualizer';
import { VisualizerPicker } from './VisualizerPicker';
import { getVisualizerStyleMeta } from '@/lib/visualizer/presets';
import { formatTime, isLosslessTrack } from '@/lib/format';
import { getTranslations } from '@/i18n/translations';

export function FloatingDock() {
  const [visPickerOpen, setVisPickerOpen] = useState(false);
  const visBtnRef = useRef<HTMLButtonElement>(null);

  const {
    currentItem,
    isPlaying,
    currentTime,
    duration,
    volume,
    muted,
    shuffle,
    repeat,
    visualizerMode,
    visualizerSettings,
    abLoop,
    togglePlay,
    playNext,
    playPrev,
    seek,
    setVolume,
    toggleMute,
    toggleShuffle,
    cycleRepeat,
  } = usePlayerStore();

  const {
    language,
    eqOpen,
    setEqOpen,
    queueOpen,
    setQueueOpen,
    nowPlayingOpen,
    setNowPlayingOpen,
    cinemaOpen,
    setCinemaOpen,
  } = useUIStore();
  const t = getTranslations(language);

  const { toggleFavorite, items } = useLibraryStore();

  const liveItem = currentItem
    ? items.find((i) => i.id === currentItem.id) ?? currentItem
    : null;
  const isVideo = liveItem ? isVideoLikeItem(liveItem) : false;
  const progressPct = duration > 0 ? Math.min(100, (currentTime / duration) * 100) : 0;

  const activeStyleMeta = getVisualizerStyleMeta(visualizerMode);
  const activeStyleLabel = activeStyleMeta
    ? language === 'vi'
      ? activeStyleMeta.nameVi
      : activeStyleMeta.nameEn
    : t.player.visualizerTurnOff;

  const openImmersiveStage = () => {
    if (!liveItem) return;
    if (isVideo) setCinemaOpen(true);
    else setNowPlayingOpen(!nowPlayingOpen);
  };

  return (
    <div className="pointer-events-none fixed inset-x-0 bottom-0 z-30 px-4 pb-3.5">
      <div className="aurora-floating pointer-events-auto relative mx-auto flex h-[78px] max-w-[1440px] items-center justify-between gap-4 rounded-2xl px-4">
        {/* Subtle edge-faded ambient visualizer strip behind dock — suspended when obscured by fullscreen overlay */}
        {liveItem && visualizerMode !== 'off' && (
          <div className="pointer-events-none absolute inset-0 overflow-hidden rounded-2xl">
            <div className="visualizer-edge-fade absolute inset-x-0 bottom-0 h-12 opacity-38">
              <AudioVisualizer
                mode={visualizerMode}
                isPlaying={isPlaying}
                colorScheme={visualizerSettings.colorScheme}
                sensitivity={visualizerSettings.sensitivity}
                smoothing={visualizerSettings.smoothing}
                hidden={cinemaOpen || nowPlayingOpen}
                variant="compact"
                className="h-full w-full"
              />
            </div>
          </div>
        )}

        {/* Left: Current Media Info */}
        <div className="relative z-10 flex w-[28%] min-w-[200px] items-center gap-3">
          {liveItem ? (
            <>
              <button
                onClick={openImmersiveStage}
                className="group relative shrink-0 overflow-hidden rounded-xl transition hover:scale-105"
                title={t.player.openFullscreen}
              >
                <ArtworkThumb item={liveItem} className="h-12 w-12" />
                <div className="absolute inset-0 flex items-center justify-center bg-black/45 opacity-0 transition group-hover:opacity-100">
                  {isVideo ? <Film size={16} /> : <Maximize2 size={15} />}
                </div>
              </button>
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-1.5">
                  <button
                    onClick={openImmersiveStage}
                    className="truncate text-left text-sm font-semibold text-white hover:underline"
                  >
                    {liveItem.title}
                  </button>
                  {isLosslessTrack(liveItem) && (
                    <span className="shrink-0 rounded bg-cyan-400/20 px-1.5 py-0.5 text-[9px] font-bold tracking-wider text-cyan-200 uppercase">
                      Hi-Res
                    </span>
                  )}
                </div>
                <p className="truncate text-xs text-slate-300/80">
                  {liveItem.artist ||
                    liveItem.seriesName ||
                    (liveItem.mediaType === 'stream' ? 'Online Stream' : 'MinPlayer')}
                </p>
              </div>
              <button
                onClick={() => void toggleFavorite(liveItem.id)}
                className={`shrink-0 rounded-lg p-1.5 transition hover:bg-white/10 ${
                  liveItem.isFavorite ? 'text-rose-400' : 'text-slate-400 hover:text-white'
                }`}
                title={t.player.favorite}
              >
                <Heart size={16} fill={liveItem.isFavorite ? 'currentColor' : 'none'} />
              </button>
            </>
          ) : (
            <div className="flex items-center gap-3 text-slate-400">
              <div className="flex h-11 w-11 items-center justify-center rounded-xl border border-white/10 bg-white/5">
                <AudioWaveform size={18} className="text-slate-500" />
              </div>
              <div className="text-xs">
                <div className="font-medium text-slate-300">{t.player.notPlaying}</div>
                <div className="text-[11px] text-slate-500">{t.player.notPlayingHint}</div>
              </div>
            </div>
          )}
        </div>

        {/* Center: Transport & Luminous Scrub Bar */}
        <div className="relative z-10 flex flex-1 flex-col items-center gap-1.5">
          <div className="flex items-center gap-2.5">
            <button
              onClick={toggleShuffle}
              className={`rounded-lg p-1.5 transition hover:bg-white/10 ${
                shuffle ? 'text-[rgb(var(--aurora-1))]' : 'text-slate-400 hover:text-white'
              }`}
              title={t.player.shuffleTooltip}
            >
              <Shuffle size={15} />
            </button>
            <button
              onClick={() => void playPrev()}
              disabled={!liveItem}
              className="rounded-lg p-1.5 text-slate-200 transition hover:bg-white/10 hover:text-white disabled:opacity-40"
              title={t.player.prevTooltip}
            >
              <SkipBack size={18} fill="currentColor" />
            </button>

            <button
              onClick={() => void togglePlay()}
              disabled={!liveItem}
              className="aurora-btn-primary flex h-10 w-10 items-center justify-center rounded-full disabled:opacity-40"
              title={t.player.playPauseTooltip}
            >
              {isPlaying ? (
                <Pause size={18} fill="currentColor" />
              ) : (
                <Play size={18} fill="currentColor" className="ml-0.5" />
              )}
            </button>

            <button
              onClick={() => void playNext(false)}
              disabled={!liveItem}
              className="rounded-lg p-1.5 text-slate-200 transition hover:bg-white/10 hover:text-white disabled:opacity-40"
              title={t.player.nextTooltip}
            >
              <SkipForward size={18} fill="currentColor" />
            </button>
            <button
              onClick={cycleRepeat}
              className={`rounded-lg p-1.5 transition hover:bg-white/10 ${
                repeat !== 'off' ? 'text-[rgb(var(--aurora-1))]' : 'text-slate-400 hover:text-white'
              }`}
              title={`${t.player.repeatTooltip}: ${repeat}`}
            >
              {repeat === 'one' ? <Repeat1 size={15} /> : <Repeat size={15} />}
            </button>
          </div>

          <div className="flex w-full max-w-xl items-center gap-2.5">
            <span className="font-mono-num w-11 text-right text-[11px] text-slate-300/90">
              {formatTime(currentTime)}
            </span>
            <div className="relative flex flex-1 items-center">
              <div className="pointer-events-none absolute inset-x-0 h-[5px] overflow-hidden rounded-full bg-white/12">
                <div
                  className="h-full rounded-full transition-[width] duration-100"
                  style={{
                    width: `${progressPct}%`,
                    background:
                      'linear-gradient(90deg, rgb(var(--aurora-1)), rgb(var(--aurora-2)), rgb(var(--aurora-3)))',
                  }}
                />
                {abLoop.a !== null && duration > 0 && (
                  <div
                    className="absolute top-0 bottom-0 bg-amber-400/70"
                    style={{
                      left: `${(abLoop.a / duration) * 100}%`,
                      width:
                        abLoop.b !== null
                          ? `${((abLoop.b - abLoop.a) / duration) * 100}%`
                          : '3px',
                    }}
                  />
                )}
              </div>
              <input
                type="range"
                min={0}
                max={duration || 1}
                step={0.1}
                value={Math.min(duration || 1, currentTime)}
                disabled={!liveItem || duration <= 0}
                onChange={(e) => seek(parseFloat(e.target.value))}
                className="aurora-slider relative z-10 w-full"
              />
            </div>
            <span className="font-mono-num w-11 text-[11px] text-slate-400">
              {duration > 0 ? formatTime(duration) : 'LIVE'}
            </span>
          </div>
        </div>

        {/* Right: Lyrics, EQ, Visualizer, Queue & 200% Volume */}
        <div className="relative z-10 flex w-[28%] min-w-[210px] items-center justify-end gap-1.5">
          {liveItem && !isVideo && (
            <button
              onClick={() => setNowPlayingOpen(!nowPlayingOpen)}
              title={t.player.lyricsOverlayTooltip}
              className={`rounded-lg p-2 transition hover:bg-white/10 ${
                nowPlayingOpen ? 'bg-white/12 text-[rgb(var(--aurora-1))]' : 'text-slate-300'
              }`}
            >
              <Mic2 size={15} />
            </button>
          )}

          <div className="relative">
            <button
              ref={visBtnRef}
              onClick={() => setVisPickerOpen((v) => !v)}
              title={`${t.player.visualizerModeTooltip}: ${activeStyleLabel}`}
              className={`relative rounded-lg p-2 transition hover:bg-white/10 ${
                visPickerOpen
                  ? 'bg-white/12 text-[rgb(var(--aurora-1))]'
                  : visualizerMode !== 'off'
                    ? 'text-[rgb(var(--aurora-2))]'
                    : 'text-slate-400'
              }`}
            >
              <AudioWaveform size={15} />
              {visualizerMode !== 'off' && (
                <span className="absolute right-1.5 bottom-1.5 h-1.5 w-1.5 rounded-full bg-[rgb(var(--aurora-1))] shadow-[0_0_6px_rgb(var(--aurora-1))]" />
              )}
            </button>
            <VisualizerPicker
              open={visPickerOpen}
              onClose={() => setVisPickerOpen(false)}
              triggerRef={visBtnRef}
              anchor="top"
              align="right"
            />
          </div>

          <button
            onClick={() => setEqOpen(!eqOpen)}
            title={t.player.eqTooltip}
            className={`rounded-lg p-2 transition hover:bg-white/10 ${
              eqOpen ? 'bg-white/12 text-[rgb(var(--aurora-1))]' : 'text-slate-300'
            }`}
          >
            <Sliders size={15} />
          </button>

          <button
            onClick={() => setQueueOpen(!queueOpen)}
            title={t.player.queueTooltip}
            className={`rounded-lg p-2 transition hover:bg-white/10 ${
              queueOpen ? 'bg-white/12 text-[rgb(var(--aurora-1))]' : 'text-slate-300'
            }`}
          >
            <ListMusic size={15} />
          </button>

          {/* Volume with 200% Boost */}
          <div className="ml-1 flex items-center gap-1.5">
            <button
              onClick={toggleMute}
              className="rounded-lg p-1.5 text-slate-300 transition hover:bg-white/10 hover:text-white"
              title={t.player.muteTooltip}
            >
              {muted || volume === 0 ? <VolumeX size={16} /> : <Volume2 size={16} />}
            </button>
            <input
              type="range"
              min={0}
              max={2}
              step={0.02}
              value={muted ? 0 : volume}
              onChange={(e) => setVolume(parseFloat(e.target.value))}
              className="aurora-slider w-20"
              title={`${t.player.volumeTooltip}: ${Math.round((muted ? 0 : volume) * 100)}%`}
            />
            <span
              className={`font-mono-num w-9 text-right text-[10px] ${
                volume > 1.05 ? 'font-semibold text-amber-300' : 'text-slate-400'
              }`}
            >
              {Math.round((muted ? 0 : volume) * 100)}%
            </span>
          </div>
        </div>
      </div>
    </div>
  );
}
