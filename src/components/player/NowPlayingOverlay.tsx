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
  Sparkles,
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
  const { nowPlayingOpen, setNowPlayingOpen, setEqOpen, commandPaletteOpen, language } =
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

  // Close picker whenever overlay closes
  useEffect(() => {
    if (!nowPlayingOpen) setPickerOpen(false);
  }, [nowPlayingOpen]);

  // Now Playing keyboard shortcuts: V = toggle Stage layout, B = cycle visualizer style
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

  // Zero-rerender bass-reactive breathing pulse on the album artwork / vinyl disc
  const handleEnergyFrame = useCallback((bass: number, beat: number) => {
    const el = artworkPulseRef.current;
    if (!el) return;
    if (bass < 0.005 && beat < 0.005) {
      el.style.transform = 'scale(1)';
      return;
    }
    const scale = 1 + bass * 0.028 + beat * 0.026;
    el.style.transform = `scale(${scale.toFixed(4)})`;
  }, []);

  const progressPct = duration > 0 ? Math.min(100, (currentTime / duration) * 100) : 0;

  const renderTransport = (compactWidth = false) => (
    <div className={`w-full space-y-3 ${compactWidth ? 'max-w-md' : 'max-w-2xl'}`}>
      <div className="flex items-center gap-3">
        <span className="font-mono-num w-11 text-right text-xs text-slate-300">
          {formatTime(currentTime)}
        </span>
        <div className="relative flex flex-1 items-center">
          <div className="pointer-events-none absolute inset-x-0 h-[5px] overflow-hidden rounded-full bg-white/14">
            <div
              className="h-full rounded-full transition-[width] duration-100"
              style={{
                width: `${progressPct}%`,
                background:
                  'linear-gradient(90deg, rgb(var(--aurora-1)), rgb(var(--aurora-2)), rgb(var(--aurora-3)))',
              }}
            />
          </div>
          <input
            type="range"
            min={0}
            max={duration || 1}
            step={0.1}
            value={Math.min(duration || 1, currentTime)}
            onChange={(e) => seek(parseFloat(e.target.value))}
            className="aurora-slider relative z-10 w-full"
          />
        </div>
        <span className="font-mono-num w-11 text-xs text-slate-400">
          {duration > 0 ? formatTime(duration) : 'LIVE'}
        </span>
      </div>

      <div className="flex items-center justify-center gap-5">
        <button
          onClick={toggleShuffle}
          className={shuffle ? 'text-[rgb(var(--aurora-1))]' : 'text-slate-400 hover:text-white'}
          title={t.player.shuffleTooltip}
        >
          <Shuffle size={18} />
        </button>
        <button
          onClick={() => void playPrev()}
          className="rounded-full p-2 text-white transition hover:bg-white/10"
          title={t.player.prevTooltip}
        >
          <SkipBack size={22} fill="currentColor" />
        </button>
        <button
          onClick={() => void togglePlay()}
          className="aurora-btn-primary flex h-13 w-13 items-center justify-center rounded-full"
          title={t.player.playPauseTooltip}
        >
          {isPlaying ? (
            <Pause size={24} fill="currentColor" />
          ) : (
            <Play size={24} fill="currentColor" className="ml-0.5" />
          )}
        </button>
        <button
          onClick={() => void playNext(false)}
          className="rounded-full p-2 text-white transition hover:bg-white/10"
          title={t.player.nextTooltip}
        >
          <SkipForward size={22} fill="currentColor" />
        </button>
        <button
          onClick={cycleRepeat}
          className={repeat !== 'off' ? 'text-[rgb(var(--aurora-1))]' : 'text-slate-400 hover:text-white'}
          title={`${t.player.repeatTooltip}: ${repeat}`}
        >
          {repeat === 'one' ? <Repeat1 size={18} /> : <Repeat size={18} />}
        </button>
      </div>
    </div>
  );

  const renderSpecsPills = (item: NonNullable<typeof liveItem>) => (
    <div className="mt-2.5 flex flex-wrap items-center justify-center gap-1.5 text-[11px]">
      {item.audioCodec && (
        <span className="aurora-pill font-mono-num rounded-full px-2.5 py-0.5 text-cyan-200 uppercase">
          {item.audioCodec}
        </span>
      )}
      {isLosslessTrack(item) && (
        <span className="rounded-full border border-cyan-400/40 bg-cyan-400/15 px-2.5 py-0.5 font-semibold text-cyan-200">
          Lossless Hi-Res
        </span>
      )}
      {item.sampleRate && (
        <span className="aurora-pill font-mono-num rounded-full px-2.5 py-0.5 text-slate-300">
          {(item.sampleRate / 1000).toFixed(1)} kHz
        </span>
      )}
      {item.bitrate && (
        <span className="aurora-pill font-mono-num rounded-full px-2.5 py-0.5 text-slate-300">
          {item.bitrate} kbps
        </span>
      )}
    </div>
  );

  return (
    <AnimatePresence>
      {nowPlayingOpen && liveItem && (
        <motion.div
          initial={{ opacity: 0, y: 40 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: 40 }}
          transition={{ duration: 0.3, ease: [0.22, 1, 0.36, 1] }}
          className="fixed inset-x-0 top-12 bottom-0 z-35 flex flex-col overflow-hidden bg-[#050814]/84 backdrop-blur-3xl"
        >
          {/* Full-bleed Ambient Cosmic Visualizer layer when Nebula Field is selected */}
          {isAmbient && (
            <div className="pointer-events-none absolute inset-0 z-0">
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
          <div className="relative z-20 flex items-center justify-between gap-3 px-6 py-3.5 sm:px-8">
            <button
              onClick={() => setNowPlayingOpen(false)}
              className="aurora-pill flex items-center gap-2 rounded-xl px-3.5 py-2 text-xs font-medium text-slate-200 hover:text-white"
            >
              <ChevronDown size={16} />
              {t.common.collapse}
            </button>

            <div className="flex flex-wrap items-center justify-end gap-2">
              {/* Split Lyrics vs Full Visualizer Stage Toggle */}
              <div className="aurora-pill flex items-center rounded-xl p-0.5 text-xs">
                <button
                  onClick={() => updateVisualizerSettings({ stageLayout: 'split' })}
                  className={`flex items-center gap-1.5 rounded-lg px-2.5 py-1.5 transition ${
                    !isStage
                      ? 'aurora-active-nav font-semibold text-white'
                      : 'text-slate-400 hover:text-white'
                  }`}
                  title={t.player.visualizerSplit}
                >
                  <Columns2 size={13} />
                  <span className="hidden sm:inline">{t.player.visualizerSplit}</span>
                </button>
                <button
                  onClick={() => updateVisualizerSettings({ stageLayout: 'stage' })}
                  className={`flex items-center gap-1.5 rounded-lg px-2.5 py-1.5 transition ${
                    isStage
                      ? 'aurora-active-nav font-semibold text-white'
                      : 'text-slate-400 hover:text-white'
                  }`}
                  title={t.player.visualizerStageTooltip}
                >
                  <Maximize2 size={13} />
                  <span className="hidden sm:inline">{t.player.visualizerStage}</span>
                </button>
              </div>

              {/* Visualizer Style Picker Trigger */}
              <div className="relative">
                <button
                  ref={pickerBtnRef}
                  onClick={() => setPickerOpen((v) => !v)}
                  className={`flex items-center gap-2 rounded-xl border px-3 py-1.5 text-xs font-medium transition ${
                    pickerOpen || visualizerMode !== 'off'
                      ? 'aurora-active-nav text-white'
                      : 'border-white/12 bg-white/5 text-slate-300 hover:bg-white/10 hover:text-white'
                  }`}
                  title={t.player.visualizerModeTooltip}
                >
                  <VisualizerModeIcon
                    mode={visualizerMode}
                    className="h-4 w-6 text-[rgb(var(--aurora-1))]"
                  />
                  <span className="max-w-[130px] truncate">{activeStyleLabel}</span>
                  <ChevronDown
                    size={13}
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

              {/* EQ Drawer Trigger */}
              <button
                onClick={() => setEqOpen(true)}
                className="aurora-pill flex items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs text-slate-200 hover:text-white"
              >
                <Sliders size={14} />
                EQ
              </button>
            </div>
          </div>

          {/* Main Stage Body */}
          {isStage ? (
            /* =========================================================
               FULL VISUALIZER STAGE MODE
               ========================================================= */
            <div className="relative z-10 flex min-h-0 flex-1 flex-col items-center justify-between px-6 pb-6 sm:px-12">
              {isRadial ? (
                /* Full Stage: Radial Disc Showcase */
                <>
                  <div className="flex min-h-0 flex-1 flex-col items-center justify-center">
                    <div className="relative flex h-[min(52vh,460px)] w-[min(52vh,460px)] items-center justify-center">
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
                        style={{
                          width: '47%',
                          height: '47%',
                        }}
                      >
                        <div
                          className="vinyl-disc-spin relative h-full w-full overflow-hidden rounded-full shadow-[0_24px_80px_rgba(0,0,0,0.8)] ring-2 ring-white/25"
                          style={{
                            animationPlayState: isPlaying ? 'running' : 'paused',
                          }}
                        >
                          <ArtworkThumb
                            item={liveItem}
                            className="h-full w-full"
                            iconSize={56}
                            rounded="rounded-full"
                          />
                          {/* Subtle frosted vinyl center hub (only over real cover art so fallback icon stays unobstructed) */}
                          {liveItem.artworkPath && (
                            <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
                              <div className="h-7 w-7 rounded-full border border-white/35 bg-slate-950/70 shadow-inner backdrop-blur-md" />
                            </div>
                          )}
                        </div>
                      </div>
                    </div>

                    <div className="mt-1 max-w-xl text-center">
                      <div className="flex items-center justify-center gap-2.5">
                        <h2 className="font-display truncate text-2xl font-bold text-white sm:text-3xl">
                          {liveItem.title}
                        </h2>
                        <button
                          onClick={() => void toggleFavorite(liveItem.id)}
                          className={
                            liveItem.isFavorite
                              ? 'text-rose-400'
                              : 'text-slate-400 hover:text-white'
                          }
                        >
                          <Heart
                            size={20}
                            fill={liveItem.isFavorite ? 'currentColor' : 'none'}
                          />
                        </button>
                      </div>
                      <p className="mt-1 text-sm text-slate-300/85">
                        {liveItem.artist || t.music.unknownArtist}
                        {liveItem.album ? ` • ${liveItem.album}` : ''}
                      </p>
                      {renderSpecsPills(liveItem)}
                    </div>
                  </div>

                  <div className="mt-3 flex w-full justify-center">
                    {renderTransport(false)}
                  </div>
                </>
              ) : (
                /* Full Stage: Widescreen Linear or Ambient Cosmic Showcase */
                <>
                  {/* Upper Frosted Track Showcase Card */}
                  <div className="mt-2 flex w-full max-w-3xl items-center justify-center gap-5 rounded-3xl border border-white/10 bg-slate-950/42 px-6 py-4 backdrop-blur-2xl">
                    <div
                      ref={artworkPulseRef}
                      className="h-20 w-20 shrink-0 overflow-hidden rounded-2xl shadow-[0_14px_40px_rgba(0,0,0,0.65)] ring-1 ring-white/20 will-change-transform sm:h-24 sm:w-24"
                    >
                      <ArtworkThumb
                        item={liveItem}
                        className="h-full w-full"
                        iconSize={36}
                        rounded="rounded-2xl"
                      />
                    </div>
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2.5">
                        <h2 className="font-display truncate text-xl font-bold text-white sm:text-2xl">
                          {liveItem.title}
                        </h2>
                        <button
                          onClick={() => void toggleFavorite(liveItem.id)}
                          className={
                            liveItem.isFavorite
                              ? 'shrink-0 text-rose-400'
                              : 'shrink-0 text-slate-400 hover:text-white'
                          }
                        >
                          <Heart
                            size={19}
                            fill={liveItem.isFavorite ? 'currentColor' : 'none'}
                          />
                        </button>
                      </div>
                      <p className="mt-0.5 truncate text-sm text-slate-300/85">
                        {liveItem.artist || t.music.unknownArtist}
                        {liveItem.album ? ` • ${liveItem.album}` : ''}
                      </p>
                      <div className="mt-2 flex flex-wrap items-center gap-1.5 text-[11px]">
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
                  </div>

                  {/* Center Full-Width Visualizer Canvas */}
                  <div className="my-4 flex min-h-0 w-full max-w-6xl flex-1 items-center justify-center">
                    {visualizerMode === 'off' ? (
                      <button
                        onClick={() => setPickerOpen(true)}
                        className="aurora-pill flex items-center gap-2.5 rounded-2xl px-5 py-3 text-sm font-medium text-slate-200 hover:text-white"
                      >
                        <Sparkles size={16} className="text-[rgb(var(--aurora-1))]" />
                        {t.player.visualizerOff} — {t.player.visualizerStyles}
                      </button>
                    ) : isAmbient ? (
                      /* Nebula Field renders full-bleed across the backdrop; keep stage open & unobstructed */
                      <div className="pointer-events-none flex-1" />
                    ) : (
                      <div className="visualizer-edge-fade h-full max-h-[380px] min-h-[210px] w-full">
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

                  {/* Bottom Floating Transport */}
                  <div className="flex w-full justify-center rounded-2xl border border-white/10 bg-slate-950/45 px-6 py-4 backdrop-blur-2xl sm:max-w-2xl">
                    {renderTransport(false)}
                  </div>
                </>
              )}
            </div>
          ) : (
            /* =========================================================
               SPLIT VIEW (ARTWORK + VISUALIZER | SYNCED LYRICS)
               ========================================================= */
            <div className="relative z-10 grid min-h-0 flex-1 grid-cols-1 gap-8 overflow-hidden px-8 pb-6 lg:grid-cols-2 lg:px-10">
              {/* Left Column: Floating Cover / Spinning Disc & Visualizer */}
              <div className="flex min-h-0 flex-col items-center justify-center">
                {isRadial ? (
                  /* Properly proportioned circular disc + outside halo (zero occlusion!) */
                  <div className="relative flex h-[340px] w-[340px] shrink-0 items-center justify-center sm:h-[390px] sm:w-[390px]">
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
                      className="relative z-10 h-[176px] w-[176px] will-change-transform sm:h-[198px] sm:w-[198px]"
                    >
                      <div
                        className="vinyl-disc-spin relative h-full w-full overflow-hidden rounded-full shadow-[0_24px_75px_rgba(0,0,0,0.78)] ring-2 ring-white/25"
                        style={{
                          animationPlayState: isPlaying ? 'running' : 'paused',
                        }}
                      >
                        <ArtworkThumb
                          item={liveItem}
                          className="h-full w-full"
                          iconSize={52}
                          rounded="rounded-full"
                        />
                        {liveItem.artworkPath && (
                          <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
                            <div className="h-6 w-6 rounded-full border border-white/35 bg-slate-950/70 shadow-inner backdrop-blur-md" />
                          </div>
                        )}
                      </div>
                    </div>
                  </div>
                ) : (
                  /* Crisp Aurora rounded cover for linear / cosmic / off modes */
                  <div className="relative flex items-center justify-center py-2">
                    <motion.div
                      animate={{ scale: isPlaying ? 1 : 0.95 }}
                      transition={{ type: 'spring', stiffness: 200, damping: 20 }}
                    >
                      <div
                        ref={artworkPulseRef}
                        className="relative z-10 h-52 w-52 overflow-hidden rounded-3xl shadow-[0_24px_80px_rgba(0,0,0,0.75)] ring-1 ring-white/20 will-change-transform sm:h-60 sm:w-60"
                      >
                        <ArtworkThumb
                          item={liveItem}
                          className="h-full w-full"
                          iconSize={56}
                          rounded="rounded-3xl"
                        />
                      </div>
                    </motion.div>
                  </div>
                )}

                <div className="mt-2 max-w-md text-center">
                  <div className="flex items-center justify-center gap-2">
                    <h2 className="font-display truncate text-2xl font-bold text-white">
                      {liveItem.title}
                    </h2>
                    <button
                      onClick={() => void toggleFavorite(liveItem.id)}
                      className={
                        liveItem.isFavorite
                          ? 'text-rose-400'
                          : 'text-slate-400 hover:text-white'
                      }
                    >
                      <Heart size={20} fill={liveItem.isFavorite ? 'currentColor' : 'none'} />
                    </button>
                  </div>
                  <p className="mt-1 text-sm text-slate-300/85">
                    {liveItem.artist || t.music.unknownArtist}
                    {liveItem.album ? ` • ${liveItem.album}` : ''}
                  </p>
                  {renderSpecsPills(liveItem)}
                </div>

                {/* Spacious Frosted Linear Visualizer Stage */}
                {!isRadial && !isAmbient && visualizerMode !== 'off' && (
                  <div className="visualizer-edge-fade mt-4 h-30 w-full max-w-lg sm:h-34">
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

                {/* Immersive Transport */}
                <div className="mt-4 flex w-full justify-center">{renderTransport(true)}</div>
              </div>

              {/* Right Column: Frosted Glass Synced Lyrics Stage */}
              <div className="aurora-card flex h-full min-h-0 flex-col overflow-hidden rounded-3xl p-6">
                <SyncedLyricsPanel />
              </div>
            </div>
          )}

          {visualizerMode === 'off' && !isStage && (
            <div className="pointer-events-none absolute right-8 bottom-4 z-20 flex items-center gap-1.5 text-[11px] text-slate-500">
              <AudioWaveform size={12} /> {t.player.visualizerOff}
            </div>
          )}
        </motion.div>
      )}
    </AnimatePresence>
  );
}
