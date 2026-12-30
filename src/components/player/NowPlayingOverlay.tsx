import { useCallback, useEffect, useRef, useState } from 'react';
import { AnimatePresence, motion } from 'framer-motion';
import {
  AudioWaveform,
  ChevronDown,
  Columns2,
  Heart,
  Maximize2,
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
import { VisualizerModeIcon, VisualizerPicker } from './VisualizerPicker';
import { SyncedLyricsPanel } from './SyncedLyricsPanel';
import {
  getVisualizerStyleMeta,
  isRadialVisualizerMode,
} from '@/lib/visualizer/presets';
import { formatTime, isLosslessTrack } from '@/lib/format';
import { getTranslations } from '@/i18n/translations';

export function NowPlayingOverlay() {
  const { nowPlayingOpen, setNowPlayingOpen, setEqOpen, commandPaletteOpen, language, lowSpec } =
    useUIStore();
  const t = getTranslations(language);
  const {
    currentItem,
    isPlaying,
    currentTime,
    duration,
    shuffle,
    repeat,
    visualizerMode,
    visualizerSettings,
    togglePlay,
    playNext,
    playPrev,
    seek,
    toggleShuffle,
    cycleRepeat,
    cycleVisualizerMode,
    updateVisualizerSettings,
  } = usePlayerStore();
  const { items, toggleFavorite } = useLibraryStore();

  const [pickerOpen, setPickerOpen] = useState(false);
  const [scrubSec, setScrubSec] = useState<number | null>(null);
  const isScrubbingRef = useRef(false);
  const scrubValRef = useRef(0);
  const pickerBtnRef = useRef<HTMLButtonElement>(null);
  const artworkPulseRef = useRef<HTMLDivElement>(null);

  const liveItem = currentItem
    ? items.find((i) => i.id === currentItem.id) ?? currentItem
    : null;

  const isRadial = isRadialVisualizerMode(visualizerMode);
  const isAmbient = visualizerMode === 'nebula_particles';
  const isStage = visualizerSettings.stageLayout === 'stage';
  const activeStyleMeta = getVisualizerStyleMeta(visualizerMode);
  const activeStyleLabel = activeStyleMeta
    ? language === 'vi'
      ? activeStyleMeta.nameVi
      : activeStyleMeta.nameEn
    : t.player.visualizerTurnOff;

  useEffect(() => {
    if (!nowPlayingOpen) setPickerOpen(false);
  }, [nowPlayingOpen]);

  useEffect(() => {
    if (!nowPlayingOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey || commandPaletteOpen) return;
      const target = e.target as HTMLElement | null;
      if (
        target instanceof HTMLInputElement ||
        target instanceof HTMLTextAreaElement ||
        target instanceof HTMLSelectElement ||
        target?.isContentEditable
      ) {
        return;
      }
      if (e.key === 'v' || e.key === 'V') {
        e.preventDefault();
        const cur = usePlayerStore.getState().visualizerSettings.stageLayout;
        updateVisualizerSettings({ stageLayout: cur === 'stage' ? 'split' : 'stage' });
      } else if (e.key === 'b' || e.key === 'B') {
        e.preventDefault();
        cycleVisualizerMode();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [nowPlayingOpen, commandPaletteOpen, updateVisualizerSettings, cycleVisualizerMode]);

  const handleEnergyFrame = useCallback(
    (bass: number, beat: number) => {
      const el = artworkPulseRef.current;
      if (!el) return;
      if (lowSpec || (bass < 0.005 && beat < 0.005)) {
        el.style.transform = 'scale(1)';
        return;
      }
      const scale = 1 + bass * 0.018 + beat * 0.016;
      el.style.transform = `scale(${scale.toFixed(4)})`;
    },
    [lowSpec],
  );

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

  const renderTransport = (compactWidth = false) => (
    <div className={`w-full space-y-3 ${compactWidth ? 'max-w-md' : 'max-w-2xl'}`}>
      <div className="flex items-center gap-3">
        <span className="font-mono-num w-11 text-right text-xs text-[var(--text-muted)]">
          {formatTime(displayTime)}
        </span>
        <div className="relative flex flex-1 items-center">
          <div className="pointer-events-none absolute inset-x-0 h-[4px] overflow-hidden rounded-full bg-[var(--border-strong)]">
            <div
              className="h-full rounded-full bg-[var(--accent-solid)] transition-[width] duration-100"
              style={{ width: `${progressPct}%` }}
            />
          </div>
          <input
            type="range"
            min={0}
            max={duration || 1}
            step={0.1}
            value={Math.min(duration || 1, displayTime)}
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
        <span className="font-mono-num w-11 text-xs text-[var(--text-muted)]">
          {duration > 0 ? formatTime(duration) : 'LIVE'}
        </span>
      </div>

      <div className="flex items-center justify-center gap-5">
        <button
          onClick={toggleShuffle}
          className={
            shuffle
              ? 'text-[var(--accent)]'
              : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
          }
          title={t.player.shuffleTooltip}
        >
          <Shuffle size={17} />
        </button>
        <button
          onClick={() => void playPrev()}
          className="studio-btn-ghost rounded-full p-2"
          title={t.player.prevTooltip}
        >
          <SkipBack size={20} fill="currentColor" />
        </button>
        <button
          onClick={() => void togglePlay()}
          className="studio-btn-primary flex h-12 w-12 items-center justify-center rounded-full"
          title={t.player.playPauseTooltip}
        >
          {isPlaying ? (
            <Pause size={21} fill="currentColor" />
          ) : (
            <Play size={21} fill="currentColor" className="ml-0.5" />
          )}
        </button>
        <button
          onClick={() => void playNext(false)}
          className="studio-btn-ghost rounded-full p-2"
          title={t.player.nextTooltip}
        >
          <SkipForward size={20} fill="currentColor" />
        </button>
        <button
          onClick={cycleRepeat}
          className={
            repeat !== 'off'
              ? 'text-[var(--accent)]'
              : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
          }
          title={`${t.player.repeatTooltip}: ${repeat}`}
        >
          {repeat === 'one' ? <Repeat1 size={17} /> : <Repeat size={17} />}
        </button>
      </div>
    </div>
  );

  const renderSpecs = (item: NonNullable<typeof liveItem>) => (
    <div className="mt-2.5 flex flex-wrap items-center justify-center gap-1.5 text-[11px]">
      {item.audioCodec && (
        <span className="font-mono-num rounded border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-2 py-0.5 text-[var(--text-secondary)] uppercase">
          {item.audioCodec}
        </span>
      )}
      {isLosslessTrack(item) && (
        <span className="rounded border border-[var(--accent-border)] bg-[var(--accent-soft)] px-2 py-0.5 font-medium text-[var(--accent)]">
          Lossless Hi-Res
        </span>
      )}
      {item.sampleRate && (
        <span className="font-mono-num rounded border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-2 py-0.5 text-[var(--text-muted)]">
          {(item.sampleRate / 1000).toFixed(1)} kHz
        </span>
      )}
      {item.bitrate && (
        <span className="font-mono-num rounded border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-2 py-0.5 text-[var(--text-muted)]">
          {item.bitrate} kbps
        </span>
      )}
    </div>
  );

  return (
    <AnimatePresence>
      {nowPlayingOpen && liveItem && (
        <motion.div
          initial={{ opacity: 0, y: 24 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: 24 }}
          transition={{ duration: 0.22, ease: [0.2, 0, 0, 1] }}
          className="fixed inset-x-0 top-11 bottom-0 z-35 flex flex-col overflow-hidden bg-[var(--bg-canvas)]"
        >
          {isAmbient && !lowSpec && (
            <div className="pointer-events-none absolute inset-0 z-0 opacity-65">
              <AudioVisualizer
                mode="nebula_particles"
                isPlaying={isPlaying}
                colorScheme={visualizerSettings.colorScheme}
                sensitivity={visualizerSettings.sensitivity}
                smoothing={visualizerSettings.smoothing}
                variant={isStage ? 'stage' : 'split'}
                onEnergyFrame={handleEnergyFrame}
                className="h-full w-full"
              />
            </div>
          )}

          {/* Top Bar */}
          <div className="relative z-20 flex items-center justify-between gap-3 border-b border-[var(--border-subtle)] px-6 py-3 sm:px-8">
            <button
              onClick={() => setNowPlayingOpen(false)}
              className="studio-btn-secondary flex h-8 items-center gap-1.5 rounded-lg px-3 text-xs"
            >
              <ChevronDown size={15} />
              {t.common.collapse}
            </button>

            <div className="flex flex-wrap items-center justify-end gap-2">
              <div className="inline-flex items-center gap-0.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-0.5 text-xs">
                <button
                  onClick={() => updateVisualizerSettings({ stageLayout: 'split' })}
                  className={`flex h-7 items-center gap-1.5 rounded-md px-2.5 transition ${
                    !isStage
                      ? 'bg-[var(--bg-surface)] font-medium text-[var(--text-primary)] shadow-[var(--shadow-sm)]'
                      : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                  }`}
                  title={t.player.visualizerSplit}
                >
                  <Columns2 size={13} />
                  <span className="hidden sm:inline">{t.player.visualizerSplit}</span>
                </button>
                <button
                  onClick={() => updateVisualizerSettings({ stageLayout: 'stage' })}
                  className={`flex h-7 items-center gap-1.5 rounded-md px-2.5 transition ${
                    isStage
                      ? 'bg-[var(--bg-surface)] font-medium text-[var(--text-primary)] shadow-[var(--shadow-sm)]'
                      : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                  }`}
                  title={t.player.visualizerStageTooltip}
                >
                  <Maximize2 size={13} />
                  <span className="hidden sm:inline">{t.player.visualizerStage}</span>
                </button>
              </div>

              <div className="relative">
                <button
                  ref={pickerBtnRef}
                  onClick={() => setPickerOpen((v) => !v)}
                  className={`flex h-8 items-center gap-2 rounded-lg border px-2.5 text-xs font-medium transition ${
                    pickerOpen || visualizerMode !== 'off'
                      ? 'border-[var(--accent-border)] bg-[var(--accent-soft)] text-[var(--text-primary)]'
                      : 'studio-btn-secondary'
                  }`}
                  title={t.player.visualizerModeTooltip}
                >
                  <VisualizerModeIcon mode={visualizerMode} className="h-4 w-5 text-[var(--accent)]" />
                  <span className="max-w-[125px] truncate">{activeStyleLabel}</span>
                  <ChevronDown
                    size={12}
                    className={`opacity-70 transition-transform ${pickerOpen ? 'rotate-180' : ''}`}
                  />
                </button>

                <VisualizerPicker
                  open={pickerOpen}
                  onClose={() => setPickerOpen(false)}
                  triggerRef={pickerBtnRef}
                  anchor="bottom"
                  align="right"
                />
              </div>

              <button
                onClick={() => setEqOpen(true)}
                className="studio-btn-secondary flex h-8 items-center gap-1.5 rounded-lg px-3 text-xs"
              >
                <Sliders size={13} />
                EQ
              </button>
            </div>
          </div>

          {/* Main Stage */}
          {isStage ? (
            <div className="relative z-10 flex min-h-0 flex-1 flex-col items-center justify-between overflow-y-auto px-5 py-5 sm:px-10 sm:py-6">
              {isRadial ? (
                <>
                  <div className="flex min-h-0 flex-1 flex-col items-center justify-center">
                    <div className="relative flex h-[min(50vh,440px)] w-[min(50vh,440px)] items-center justify-center">
                      <AudioVisualizer
                        mode={visualizerMode}
                        isPlaying={isPlaying}
                        colorScheme={visualizerSettings.colorScheme}
                        sensitivity={visualizerSettings.sensitivity}
                        smoothing={visualizerSettings.smoothing}
                        variant="stage"
                        innerDiscRatio={0.245}
                        onEnergyFrame={handleEnergyFrame}
                        className="pointer-events-none absolute inset-0 h-full w-full"
                      />
                      <div
                        ref={artworkPulseRef}
                        className="relative z-10 will-change-transform"
                        style={{ width: '47%', height: '47%' }}
                      >
                        <div
                          className="vinyl-disc-spin relative h-full w-full overflow-hidden rounded-full border border-[var(--border-strong)] shadow-[var(--shadow-lg)]"
                          style={{ animationPlayState: isPlaying ? 'running' : 'paused' }}
                        >
                          <ArtworkThumb
                            item={liveItem}
                            className="h-full w-full"
                            iconSize={52}
                            rounded="rounded-full"
                          />
                          {liveItem.artworkPath && (
                            <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
                              <div className="h-6 w-6 rounded-full border border-white/25 bg-[var(--bg-canvas)]/80" />
                            </div>
                          )}
                        </div>
                      </div>
                    </div>

                    <div className="mt-2 max-w-xl text-center">
                      <div className="flex items-center justify-center gap-2">
                        <h2 className="font-display truncate text-2xl font-semibold text-[var(--text-primary)]">
                          {liveItem.title}
                        </h2>
                        <button
                          onClick={() => void toggleFavorite(liveItem.id)}
                          className={
                            liveItem.isFavorite
                              ? 'text-rose-500'
                              : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                          }
                        >
                          <Heart size={18} fill={liveItem.isFavorite ? 'currentColor' : 'none'} />
                        </button>
                      </div>
                      <p className="mt-1 text-sm text-[var(--text-secondary)]">
                        {liveItem.artist || t.music.unknownArtist}
                        {liveItem.album ? ` · ${liveItem.album}` : ''}
                      </p>
                      {renderSpecs(liveItem)}
                    </div>
                  </div>
                  <div className="mt-3 flex w-full justify-center">{renderTransport(false)}</div>
                </>
              ) : (
                <>
                  <div className="studio-card flex w-full max-w-3xl items-center gap-5 rounded-2xl px-5 py-4">
                    <div
                      ref={artworkPulseRef}
                      className="h-20 w-20 shrink-0 overflow-hidden rounded-xl shadow-[var(--shadow-md)] will-change-transform"
                    >
                      <ArtworkThumb item={liveItem} className="h-full w-full" iconSize={32} rounded="rounded-xl" />
                    </div>
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2">
                        <h2 className="font-display truncate text-xl font-semibold text-[var(--text-primary)]">
                          {liveItem.title}
                        </h2>
                        <button
                          onClick={() => void toggleFavorite(liveItem.id)}
                          className={
                            liveItem.isFavorite
                              ? 'shrink-0 text-rose-500'
                              : 'shrink-0 text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                          }
                        >
                          <Heart size={17} fill={liveItem.isFavorite ? 'currentColor' : 'none'} />
                        </button>
                      </div>
                      <p className="mt-0.5 truncate text-sm text-[var(--text-secondary)]">
                        {liveItem.artist || t.music.unknownArtist}
                        {liveItem.album ? ` · ${liveItem.album}` : ''}
                      </p>
                      <div className="mt-2 flex flex-wrap items-center gap-1.5 text-[11px]">
                        {liveItem.audioCodec && (
                          <span className="font-mono-num rounded bg-[var(--bg-subtle)] px-2 py-0.5 text-[var(--text-secondary)] uppercase">
                            {liveItem.audioCodec}
                          </span>
                        )}
                        {isLosslessTrack(liveItem) && (
                          <span className="rounded bg-[var(--accent-soft)] px-2 py-0.5 font-medium text-[var(--accent)]">
                            Lossless Hi-Res
                          </span>
                        )}
                      </div>
                    </div>
                  </div>

                  <div className="my-4 flex min-h-0 w-full max-w-5xl flex-1 items-center justify-center">
                    {visualizerMode === 'off' ? (
                      <button
                        onClick={() => setPickerOpen(true)}
                        className="studio-btn-secondary flex items-center gap-2 rounded-lg px-4 py-2.5 text-xs"
                      >
                        <AudioWaveform size={15} className="text-[var(--accent)]" />
                        {t.player.visualizerOff} — {t.player.visualizerStyles}
                      </button>
                    ) : isAmbient ? (
                      <div className="pointer-events-none flex-1" />
                    ) : (
                      <div className="visualizer-edge-fade h-full max-h-[360px] min-h-[200px] w-full">
                        <AudioVisualizer
                          mode={visualizerMode}
                          isPlaying={isPlaying}
                          colorScheme={visualizerSettings.colorScheme}
                          sensitivity={visualizerSettings.sensitivity}
                          smoothing={visualizerSettings.smoothing}
                          variant="stage"
                          onEnergyFrame={handleEnergyFrame}
                          className="h-full w-full"
                        />
                      </div>
                    )}
                  </div>

                  <div className="studio-card flex w-full justify-center rounded-xl px-6 py-4 sm:max-w-2xl">
                    {renderTransport(false)}
                  </div>
                </>
              )}
            </div>
          ) : (
            <div className="relative z-10 grid min-h-0 flex-1 grid-cols-1 gap-6 overflow-y-auto px-6 py-5 md:grid-cols-2 md:overflow-hidden lg:gap-8 lg:px-10 lg:py-6">
              <div className="flex min-h-0 flex-col items-center justify-center">
                {isRadial ? (
                  <div className="relative flex h-[280px] w-[280px] shrink-0 items-center justify-center lg:h-[360px] lg:w-[360px]">
                    <AudioVisualizer
                      mode={visualizerMode}
                      isPlaying={isPlaying}
                      colorScheme={visualizerSettings.colorScheme}
                      sensitivity={visualizerSettings.sensitivity}
                      smoothing={visualizerSettings.smoothing}
                      variant="split"
                      innerDiscRatio={0.26}
                      onEnergyFrame={handleEnergyFrame}
                      className="pointer-events-none absolute inset-0 h-full w-full"
                    />
                    <div
                      ref={artworkPulseRef}
                      className="relative z-10 h-[145px] w-[145px] will-change-transform lg:h-[188px] lg:w-[188px]"
                    >
                      <div
                        className="vinyl-disc-spin relative h-full w-full overflow-hidden rounded-full border border-[var(--border-strong)] shadow-[var(--shadow-lg)]"
                        style={{ animationPlayState: isPlaying ? 'running' : 'paused' }}
                      >
                        <ArtworkThumb item={liveItem} className="h-full w-full" iconSize={48} rounded="rounded-full" />
                      </div>
                    </div>
                  </div>
                ) : (
                  <div
                    ref={artworkPulseRef}
                    className="relative z-10 h-44 w-44 overflow-hidden rounded-2xl shadow-[var(--shadow-lg)] will-change-transform lg:h-60 lg:w-60"
                  >
                    <ArtworkThumb item={liveItem} className="h-full w-full" iconSize={52} rounded="rounded-2xl" />
                  </div>
                )}

                <div className="mt-4 max-w-md text-center">
                  <div className="flex items-center justify-center gap-2">
                    <h2 className="font-display truncate text-2xl font-semibold text-[var(--text-primary)]">
                      {liveItem.title}
                    </h2>
                    <button
                      onClick={() => void toggleFavorite(liveItem.id)}
                      className={
                        liveItem.isFavorite
                          ? 'text-rose-500'
                          : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                      }
                    >
                      <Heart size={18} fill={liveItem.isFavorite ? 'currentColor' : 'none'} />
                    </button>
                  </div>
                  <p className="mt-1 text-sm text-[var(--text-secondary)]">
                    {liveItem.artist || t.music.unknownArtist}
                    {liveItem.album ? ` · ${liveItem.album}` : ''}
                  </p>
                  {renderSpecs(liveItem)}
                </div>

                {!isRadial && !isAmbient && visualizerMode !== 'off' && (
                  <div className="visualizer-edge-fade mt-4 h-24 w-full max-w-lg sm:h-28">
                    <AudioVisualizer
                      mode={visualizerMode}
                      isPlaying={isPlaying}
                      colorScheme={visualizerSettings.colorScheme}
                      sensitivity={visualizerSettings.sensitivity}
                      smoothing={visualizerSettings.smoothing}
                      variant="split"
                      onEnergyFrame={handleEnergyFrame}
                      className="h-full w-full"
                    />
                  </div>
                )}

                <div className="mt-5 flex w-full justify-center">{renderTransport(true)}</div>
              </div>

              <div className="studio-card flex h-full min-h-0 flex-col overflow-hidden rounded-2xl p-6">
                <SyncedLyricsPanel />
              </div>
            </div>
          )}

          {visualizerMode === 'off' && !isStage && (
            <div className="pointer-events-none absolute right-8 bottom-4 z-20 flex items-center gap-1.5 text-[11px] text-[var(--text-muted)]">
              <AudioWaveform size={12} /> {t.player.visualizerOff}
            </div>
          )}
        </motion.div>
      )}
    </AnimatePresence>
  );
}
