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
  const [scrubSec, setScrubSec] = useState<number | null>(null);
  const isScrubbingRef = useRef(false);
  const scrubValRef = useRef(0);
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
    lowSpec,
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
  const displayTime = scrubSec ?? currentTime;
  const progressPct = duration > 0 ? Math.min(100, (displayTime / duration) * 100) : 0;

  const startScrub = () => {
    isScrubbingRef.current = true;
    scrubValRef.current = currentTime;
    const commit = () => {
      if (!isScrubbingRef.current) return;
      isScrubbingRef.current = false;
      seek(scrubValRef.current);
      setScrubSec(null);
      window.removeEventListener('pointerup', commit);
      window.removeEventListener('pointercancel', commit);
    };
    window.addEventListener('pointerup', commit, { once: true });
    window.addEventListener('pointercancel', commit, { once: true });
  };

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
    <div className="pointer-events-none fixed inset-x-0 bottom-0 z-30 px-3.5 pb-3">
      <div className="studio-floating pointer-events-auto relative mx-auto flex h-[70px] max-w-[1440px] items-center justify-between gap-2.5 rounded-xl px-3 lg:gap-4 lg:px-3.5">
        {/* Whisper-subtle compact visualizer strip when playing */}
        {liveItem && visualizerMode !== 'off' && !lowSpec && (
          <div className="pointer-events-none absolute inset-0 overflow-hidden rounded-xl">
            <div className="visualizer-edge-fade absolute inset-x-0 bottom-0 h-9 opacity-[0.2]">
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

        {/* Left: Track Artwork & Metadata */}
        <div className="relative z-10 flex w-[26%] min-w-[165px] items-center gap-2.5 lg:w-[28%] lg:min-w-[200px] lg:gap-3">
          {liveItem ? (
            <>
              <button
                onClick={openImmersiveStage}
                className="group relative shrink-0 overflow-hidden rounded-lg transition hover:opacity-90"
                title={t.player.openFullscreen}
              >
                <ArtworkThumb item={liveItem} className="h-11 w-11" rounded="rounded-lg" />
                <div className="absolute inset-0 flex items-center justify-center bg-black/50 text-white opacity-0 transition group-hover:opacity-100">
                  {isVideo ? <Film size={15} /> : <Maximize2 size={14} />}
                </div>
              </button>
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-1.5">
                  <button
                    onClick={openImmersiveStage}
                    className="truncate text-left text-[13px] font-semibold text-[var(--text-primary)] hover:underline"
                  >
                    {liveItem.title}
                  </button>
                  {isLosslessTrack(liveItem) && (
                    <span className="font-mono-num shrink-0 rounded border border-[var(--accent-border)] bg-[var(--accent-soft)] px-1 py-0.5 text-[9px] font-semibold tracking-wider text-[var(--accent)] uppercase">
                      Hi-Res
                    </span>
                  )}
                </div>
                <p className="truncate text-xs text-[var(--text-secondary)]">
                  {liveItem.artist ||
                    liveItem.seriesName ||
                    (liveItem.mediaType === 'stream' ? t.player.onlineStream : 'MinPlayer')}
                </p>
              </div>
              <button
                onClick={() => void toggleFavorite(liveItem.id)}
                className={`shrink-0 rounded-md p-1.5 transition hover:bg-[var(--bg-subtle-hover)] ${
                  liveItem.isFavorite
                    ? 'text-rose-500'
                    : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                }`}
                title={t.player.favorite}
              >
                <Heart size={15} fill={liveItem.isFavorite ? 'currentColor' : 'none'} />
              </button>
            </>
          ) : (
            <div className="flex items-center gap-3">
              <div className="flex h-10 w-10 items-center justify-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-subtle)] text-[var(--text-muted)]">
                <AudioWaveform size={16} />
              </div>
              <div className="text-xs">
                <div className="font-medium text-[var(--text-secondary)]">{t.player.notPlaying}</div>
                <div className="text-[11px] text-[var(--text-muted)]">{t.player.notPlayingHint}</div>
              </div>
            </div>
          )}
        </div>

        {/* Center: Clean Transport & Scrub Bar */}
        <div className="relative z-10 flex flex-1 flex-col items-center gap-1">
          <div className="flex items-center gap-2">
            <button
              onClick={toggleShuffle}
              className={`rounded-md p-1.5 transition hover:bg-[var(--bg-subtle-hover)] ${
                shuffle ? 'text-[var(--accent)]' : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
              }`}
              title={t.player.shuffleTooltip}
            >
              <Shuffle size={14} />
            </button>
            <button
              onClick={() => void playPrev()}
              disabled={!liveItem}
              className="studio-btn-ghost rounded-md p-1.5 disabled:opacity-35"
              title={t.player.prevTooltip}
            >
              <SkipBack size={16} fill="currentColor" />
            </button>

            <button
              onClick={() => void togglePlay()}
              disabled={!liveItem}
              className="studio-btn-primary flex h-9 w-9 items-center justify-center rounded-full disabled:opacity-35"
              title={t.player.playPauseTooltip}
            >
              {isPlaying ? (
                <Pause size={16} fill="currentColor" />
              ) : (
                <Play size={16} fill="currentColor" className="ml-0.5" />
              )}
            </button>

            <button
              onClick={() => void playNext(false)}
              disabled={!liveItem}
              className="studio-btn-ghost rounded-md p-1.5 disabled:opacity-35"
              title={t.player.nextTooltip}
            >
              <SkipForward size={16} fill="currentColor" />
            </button>
            <button
              onClick={cycleRepeat}
              className={`rounded-md p-1.5 transition hover:bg-[var(--bg-subtle-hover)] ${
                repeat !== 'off'
                  ? 'text-[var(--accent)]'
                  : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
              }`}
              title={`${t.player.repeatTooltip}: ${repeat}`}
            >
              {repeat === 'one' ? <Repeat1 size={14} /> : <Repeat size={14} />}
            </button>
          </div>

          <div className="flex w-full max-w-xl items-center gap-2.5">
            <span className="font-mono-num w-10 text-right text-[11px] text-[var(--text-muted)]">
              {formatTime(displayTime)}
            </span>
            <div className="relative flex flex-1 items-center">
              <div className="pointer-events-none absolute inset-x-0 h-[4px] overflow-hidden rounded-full bg-[var(--border-strong)]">
                <div
                  className="h-full rounded-full bg-[var(--accent-solid)] transition-[width] duration-100"
                  style={{ width: `${progressPct}%` }}
                />
                {abLoop.a !== null && duration > 0 && (
                  <div
                    className="absolute top-0 bottom-0 bg-amber-500/80"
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
                value={Math.min(duration || 1, displayTime)}
                disabled={!liveItem || duration <= 0}
                onPointerDown={startScrub}
                onChange={(e) => {
                  const val = parseFloat(e.target.value);
                  if (isScrubbingRef.current) {
                    scrubValRef.current = val;
                    setScrubSec(val);
                  } else {
                    seek(val);
                  }
                }}
                className="studio-slider relative z-10 w-full"
              />
            </div>
            <span className="font-mono-num w-10 text-[11px] text-[var(--text-muted)]">
              {!liveItem ? '--:--' : duration > 0 ? formatTime(duration) : 'LIVE'}
            </span>
          </div>
        </div>

        {/* Right: Lyrics, Visualizer, EQ, Queue & Volume (up to 200%) */}
        <div className="relative z-10 flex w-auto min-w-[175px] items-center justify-end gap-0.5 lg:w-[28%] lg:min-w-[210px] lg:gap-1">
          {liveItem && !isVideo && (
            <button
              onClick={() => setNowPlayingOpen(!nowPlayingOpen)}
              title={t.player.lyricsOverlayTooltip}
              className={`rounded-md p-1.5 transition ${
                nowPlayingOpen
                  ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
                  : 'studio-btn-ghost'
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
              className={`relative rounded-md p-1.5 transition ${
                visPickerOpen || visualizerMode !== 'off'
                  ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
                  : 'studio-btn-ghost'
              }`}
            >
              <AudioWaveform size={15} />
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
            className={`rounded-md p-1.5 transition ${
              eqOpen ? 'bg-[var(--accent-soft)] text-[var(--accent)]' : 'studio-btn-ghost'
            }`}
          >
            <Sliders size={15} />
          </button>

          <button
            onClick={() => setQueueOpen(!queueOpen)}
            title={t.player.queueTooltip}
            className={`rounded-md p-1.5 transition ${
              queueOpen ? 'bg-[var(--accent-soft)] text-[var(--accent)]' : 'studio-btn-ghost'
            }`}
          >
            <ListMusic size={15} />
          </button>

          <div className="ml-1 flex items-center gap-1.5">
            <button
              onClick={toggleMute}
              className="studio-btn-ghost rounded-md p-1.5"
              title={t.player.muteTooltip}
            >
              {muted || volume === 0 ? <VolumeX size={15} /> : <Volume2 size={15} />}
            </button>
            <input
              type="range"
              min={0}
              max={2}
              step={0.02}
              value={muted ? 0 : volume}
              onChange={(e) => setVolume(parseFloat(e.target.value))}
              className="studio-slider w-16 lg:w-20"
              title={`${t.player.volumeTooltip}: ${Math.round((muted ? 0 : volume) * 100)}%`}
            />
            <span
              className={`font-mono-num hidden w-8 text-right text-[10px] xl:inline ${
                volume > 1.05 ? 'font-semibold text-[var(--warning)]' : 'text-[var(--text-muted)]'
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
