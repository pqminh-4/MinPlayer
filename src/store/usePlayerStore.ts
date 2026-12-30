import { create } from 'zustand';
import type {
  AspectRatioMode,
  LyricsResult,
  MediaItem,
  MiniPlayerSyncPayload,
  RepeatMode,
  SleepTimerState,
  SubtitleCue,
  SubtitleStyle,
  VisualizerMode,
  VisualizerSettings,
} from '@/types/media';
import {
  clampVisualizerSettings,
  DEFAULT_VISUALIZER_SETTINGS,
  normalizeVisualizerMode,
  VISUALIZER_CYCLE_ORDER,
} from '@/lib/visualizer/presets';
import { audioEngine, EQ_PRESETS } from '@/lib/audioEngine';
import { buildArtworkUrl, buildPlaybackUrl } from '@/lib/format';
import { parseLrc } from '@/lib/lyricsParser';
import { tauriApi } from '@/lib/tauri';
import {
  updateMediaSessionMetadata,
  updateMediaSessionPlaybackState,
} from '@/lib/mediaSession';
import { getTranslations } from '@/i18n/translations';
import { useLibraryStore } from './useLibraryStore';
import { useUIStore } from './useUIStore';

const DEFAULT_SUBTITLE_STYLE: SubtitleStyle = {
  fontFamily: '"Be Vietnam Pro", system-ui, sans-serif',
  fontSize: 26,
  color: '#ffffff',
  bgOpacity: 0.56,
  edgeStyle: 'shadow',
  bottomOffset: 54,
  delayMs: 0,
};

export function isVideoLikeItem(item: MediaItem): boolean {
  if (item.mediaType === 'video') return true;
  if (item.mediaType === 'stream' && item.streamUrl) {
    const low = item.streamUrl.toLowerCase();
    return (
      low.includes('.m3u8') ||
      low.includes('.mp4') ||
      low.includes('.webm') ||
      low.includes('.mkv') ||
      (item.genre || '').toLowerCase().includes('tv') ||
      (item.genre || '').toLowerCase().includes('cinema') ||
      (item.genre || '').toLowerCase().includes('movie')
    );
  }
  return false;
}

interface PlaySession {
  mediaId: string;
  startedAtMs: number;
  maxDurationMs: number;
  recorded: boolean;
}

let activePlaySession: PlaySession | null = null;
let sleepFadeStarted = false;
let pendingSessionSnapshot: {
  itemId: string;
  currentTime: number;
  queueIds: string[];
} | null = null;
let lastSessionSaveMs = 0;

const debouncedSettingTimers = new Map<string, ReturnType<typeof setTimeout>>();

function saveSettingDebounced(key: string, value: unknown, delayMs = 260) {
  const prev = debouncedSettingTimers.get(key);
  if (prev !== undefined) clearTimeout(prev);
  const timer = setTimeout(() => {
    debouncedSettingTimers.delete(key);
    void tauriApi.saveSetting(key, value);
  }, delayMs);
  debouncedSettingTimers.set(key, timer);
}

function persistPlaybackSessionSnapshot(
  currentItem: MediaItem | null,
  currentTime: number,
  queue: MediaItem[],
  forceImmediate = false,
) {
  if (!currentItem || currentItem.mediaType === 'stream') return;
  const now = Date.now();
  if (!forceImmediate && now - lastSessionSaveMs < 5000) return;
  lastSessionSaveMs = now;
  const payload = {
    itemId: currentItem.id,
    currentTime: Math.max(0, Math.floor(currentTime)),
    queueIds: queue.slice(0, 200).map((q) => q.id),
  };
  if (forceImmediate) {
    void tauriApi.saveSetting('playbackSession', payload);
  } else {
    saveSettingDebounced('playbackSession', payload, 400);
  }
}

function flushActivePlaySession(minThresholdMs = 3000) {
  if (!activePlaySession || activePlaySession.recorded) return;
  const elapsed = Date.now() - activePlaySession.startedAtMs;
  if (elapsed < minThresholdMs) return;
  activePlaySession.recorded = true;
  const listenedMs =
    activePlaySession.maxDurationMs > 0
      ? Math.min(elapsed, activePlaySession.maxDurationMs)
      : elapsed;
  void tauriApi.recordPlay(activePlaySession.mediaId, Math.max(1000, Math.round(listenedMs)));
  useLibraryStore.getState().incrementItemPlayLocally(activePlaySession.mediaId);
}

interface PlayerState {
  currentItem: MediaItem | null;
  queue: MediaItem[];
  queueIndex: number;
  isPlaying: boolean;
  currentTime: number;
  duration: number;
  volume: number; // 0 .. 2.0 (200%)
  muted: boolean;
  shuffle: boolean;
  repeat: RepeatMode;
  playbackRate: number;

  // Music Pro
  visualizerMode: VisualizerMode;
  visualizerSettings: VisualizerSettings;
  crossfadeSeconds: number;
  eqPresetId: string;
  eqGains: number[];
  bassBoost: number;
  stereoBalance: number;
  nightMode: boolean;
  lyrics: LyricsResult | null;
  lyricsLoading: boolean;
  lyricOffsetMs: number;

  // Cinema Pro
  ambilightEnabled: boolean;
  aspectRatio: AspectRatioMode;
  abLoop: { a: number | null; b: number | null };
  activeAudioTrack: number;
  videoAudioDelayMs: number;
  cinemaDspEnabled: boolean;
  activeSubtitleTrack: number | null;
  customSubtitles: SubtitleCue[];
  customSubtitleLabel: string | null;
  subtitleStyle: SubtitleStyle;
  pendingVideoSeek: number | null;

  // Sleep Timer
  sleepTimer: SleepTimerState;

  // Actions
  playMedia: (
    item: MediaItem,
    queueList?: MediaItem[],
    opts?: { useCrossfade?: boolean; startSec?: number },
  ) => Promise<void>;
  togglePlay: () => Promise<void>;
  setIsPlayingExternal: (playing: boolean) => void;
  setProgressExternal: (currentTime: number, duration: number) => void;
  seek: (seconds: number) => void;
  clearPendingVideoSeek: () => void;
  playNext: (fromCrossfade?: boolean) => Promise<void>;
  playPrev: () => Promise<void>;
  canCrossfadeToNext: () => boolean;
  restorePlaybackSession: (libraryItems: MediaItem[]) => void;
  stopPlaybackForDeletedItem: (mediaId: string) => void;

  addToQueue: (items: MediaItem[]) => void;
  playNextInQueue: (item: MediaItem) => void;
  reorderQueue: (fromIndex: number, toIndex: number) => void;
  removeFromQueue: (index: number) => void;
  clearQueue: () => void;

  setVolume: (vol: number) => void;
  toggleMute: () => void;
  toggleShuffle: () => void;
  cycleRepeat: () => void;
  setPlaybackRate: (rate: number) => void;

  setVisualizerMode: (mode: VisualizerMode) => void;
  cycleVisualizerMode: () => void;
  updateVisualizerSettings: (patch: Partial<VisualizerSettings>) => void;
  resetVisualizerSettings: () => void;
  setCrossfadeSeconds: (sec: number, persist?: boolean) => void;
  applyEqPreset: (presetId: string) => void;
  setEqBand: (idx: number, db: number) => void;
  setBassBoost: (db: number) => void;
  setStereoBalance: (pan: number) => void;
  setNightMode: (enabled: boolean) => void;

  loadLyricsForItem: (item: MediaItem, forceOnline?: boolean) => Promise<void>;
  loadCustomLrcText: (raw: string) => void;
  setLyricOffsetMs: (ms: number) => void;

  setAmbilightEnabled: (enabled: boolean, persist?: boolean) => void;
  setAspectRatio: (mode: AspectRatioMode) => void;
  setAbLoopPoint: (point: 'a' | 'b' | 'clear') => void;
  setActiveAudioTrack: (idx: number) => void;
  setVideoAudioDelayMs: (ms: number) => void;
  setCinemaDspEnabled: (enabled: boolean) => void;
  updateCurrentItem: (updated: MediaItem) => void;
  syncItemFavorite: (mediaId: string, isFavorite: boolean) => void;
  syncItemResume: (mediaId: string, positionMs: number, completed: boolean) => void;
  setActiveSubtitleTrack: (idx: number | null) => void;
  setCustomSubtitles: (cues: SubtitleCue[], label: string) => void;
  updateSubtitleStyle: (patch: Partial<SubtitleStyle>, persist?: boolean) => void;

  setSleepTimerMinutes: (minutes: number) => void;
  setSleepTimerEndOfTrack: () => void;
  cancelSleepTimer: () => void;
  tickSleepTimer: () => void;

  broadcastMiniSync: () => void;
  hydratePlayerSettings: (raw: Record<string, string>) => void;
}

export const usePlayerStore = create<PlayerState>((set, get) => ({
  currentItem: null,
  queue: [],
  queueIndex: -1,
  isPlaying: false,
  currentTime: 0,
  duration: 0,
  volume: 0.85,
  muted: false,
  shuffle: false,
  repeat: 'off',
  playbackRate: 1.0,

  visualizerMode: 'aurora_silk',
  visualizerSettings: { ...DEFAULT_VISUALIZER_SETTINGS },
  crossfadeSeconds: 0,
  eqPresetId: 'aurora',
  eqGains: [...EQ_PRESETS[1].gains],
  bassBoost: EQ_PRESETS[1].bassBoost ?? 0,
  stereoBalance: 0,
  nightMode: false,
  lyrics: null,
  lyricsLoading: false,
  lyricOffsetMs: 0,

  ambilightEnabled: true,
  aspectRatio: 'contain',
  abLoop: { a: null, b: null },
  activeAudioTrack: 0,
  videoAudioDelayMs: 0,
  cinemaDspEnabled: false,
  activeSubtitleTrack: null,
  customSubtitles: [],
  customSubtitleLabel: null,
  subtitleStyle: DEFAULT_SUBTITLE_STYLE,
  pendingVideoSeek: null,

  sleepTimer: {
    active: false,
    mode: 'minutes',
    endsAtMs: null,
    fadeOutSeconds: 10,
  },

  playMedia: async (item, queueList, opts) => {
    // Flush previous listening/watch session with real elapsed time before switching
    flushActivePlaySession(3000);

    const prevQueue = get().queue;
    let nextQueue = queueList && queueList.length > 0 ? queueList : prevQueue;
    let idx = nextQueue.findIndex((x) => x.id === item.id);
    if (idx === -1) {
      nextQueue = [...nextQueue, item];
      idx = nextQueue.length - 1;
    }

    const serverInfo = useLibraryStore.getState().serverInfo;
    const isVideo = isVideoLikeItem(item);
    const startSec =
      opts?.startSec !== undefined
        ? opts.startSec
        : isVideo && !item.completed && item.resumePositionMs > 3000
          ? item.resumePositionMs / 1000
          : 0;

    const defaultSubIdx =
      isVideo && item.subtitleTracks.length > 0 ? item.subtitleTracks[0].index : null;

    activePlaySession = {
      mediaId: item.id,
      startedAtMs: Date.now(),
      maxDurationMs: Math.max(0, item.durationMs),
      recorded: false,
    };

    set({
      currentItem: item,
      queue: nextQueue,
      queueIndex: idx,
      isPlaying: true,
      currentTime: startSec,
      duration: item.durationMs / 1000,
      abLoop: { a: null, b: null },
      activeAudioTrack: 0,
      videoAudioDelayMs: 0,
      activeSubtitleTrack: defaultSubIdx,
      customSubtitles: [],
      customSubtitleLabel: null,
      lyrics: null,
      lyricOffsetMs: 0,
    });

    useUIStore.getState().setAdaptiveFromHex(item.dominantColor, item.accentColor);

    const artUrl = buildArtworkUrl(item, serverInfo);
    updateMediaSessionMetadata(item, artUrl);

    if (isVideo) {
      audioEngine.stopAudio();
      useUIStore.getState().setNowPlayingOpen(false);
      useUIStore.getState().setCinemaOpen(true);
    } else {
      useUIStore.getState().setCinemaOpen(false);
      const { url, isTranscoded } = buildPlaybackUrl(item, serverInfo, { startSec });
      if (url) {
        try {
          audioEngine.setAllEqBands(get().eqGains);
          audioEngine.setBassBoost(get().bassBoost);
          audioEngine.setBalance(get().stereoBalance);
          audioEngine.setNightMode(get().nightMode);
          audioEngine.setVolume(get().volume);
          audioEngine.setMuted(get().muted);
          audioEngine.setPlaybackRate(get().playbackRate);
          audioEngine.setCrossfadeSeconds(get().crossfadeSeconds);
          const result = await audioEngine.playAudioUrl(url, startSec, Boolean(opts?.useCrossfade), {
            isTranscoded,
            knownDurationSec: item.durationMs > 0 ? item.durationMs / 1000 : 0,
          });
          if (result.stale) return;
        } catch (err) {
          if (get().currentItem?.id !== item.id) return;
          const t = getTranslations(useUIStore.getState().language);
          useUIStore.getState().showToast(`${t.player.cannotPlay}: ${String(err)}`, 'error');
          set({ isPlaying: false });
        }
      }
      if (item.mediaType === 'audio') {
        void get().loadLyricsForItem(item);
      }
    }

    persistPlaybackSessionSnapshot(item, startSec, nextQueue, true);
    get().broadcastMiniSync();
  },

  togglePlay: async () => {
    const { currentItem, isPlaying } = get();
    if (!currentItem) return;

    if (isVideoLikeItem(currentItem)) {
      const nextPlaying = !isPlaying;
      if (nextPlaying && !useUIStore.getState().cinemaOpen) {
        useUIStore.getState().setCinemaOpen(true);
      }
      set({ isPlaying: nextPlaying });
      get().broadcastMiniSync();
      return;
    }

    if (isPlaying) {
      audioEngine.pauseAudio();
      set({ isPlaying: false });
      persistPlaybackSessionSnapshot(currentItem, get().currentTime, get().queue, true);
    } else {
      try {
        if (!audioEngine.hasActiveSource()) {
          await get().playMedia(currentItem, get().queue, { startSec: get().currentTime });
          return;
        }
        await audioEngine.resumeAudio();
        set({ isPlaying: true });
      } catch {
        set({ isPlaying: false });
      }
    }
    get().broadcastMiniSync();
  },

  setIsPlayingExternal: (isPlaying) => {
    set({ isPlaying });
    const { currentTime, duration, playbackRate } = get();
    updateMediaSessionPlaybackState(isPlaying, currentTime, duration, playbackRate);
    get().broadcastMiniSync();
  },

  setProgressExternal: (currentTime, duration) => {
    const { abLoop, currentItem, isPlaying, playbackRate } = get();
    // Record real play once user has genuinely listened/watched at least 12 seconds
    if (
      activePlaySession &&
      !activePlaySession.recorded &&
      currentItem?.id === activePlaySession.mediaId &&
      Date.now() - activePlaySession.startedAtMs >= 12_000
    ) {
      flushActivePlaySession(12_000);
    }

    if (abLoop.a !== null && abLoop.b !== null && abLoop.b > abLoop.a + 0.3 && currentTime >= abLoop.b) {
      get().seek(abLoop.a);
      return;
    }
    set({ currentTime, duration: duration > 0 ? duration : get().duration });
    if (currentItem) {
      updateMediaSessionPlaybackState(isPlaying, currentTime, duration || get().duration, playbackRate);
      if (isPlaying) {
        persistPlaybackSessionSnapshot(currentItem, currentTime, get().queue, false);
      }
    }
  },

  seek: (seconds) => {
    const { currentItem, duration } = get();
    if (!currentItem) return;
    const target = Math.max(0, Math.min(duration || seconds, seconds));
    set({ currentTime: target });
    if (isVideoLikeItem(currentItem)) {
      set({ pendingVideoSeek: target });
    } else if (currentItem.needsTranscode) {
      // Server-side FFmpeg seek for transcoded audio formats (WMA/AIFF/ALAC)
      const serverInfo = useLibraryStore.getState().serverInfo;
      const { url } = buildPlaybackUrl(currentItem, serverInfo, {
        forceTranscode: true,
        startSec: target,
      });
      if (url) {
        void audioEngine
          .playAudioUrl(url, target, false, {
            isTranscoded: true,
            knownDurationSec: duration || currentItem.durationMs / 1000,
          })
          .then((res) => {
            if (!res.stale && !get().isPlaying) {
              audioEngine.pauseAudio();
            }
          })
          .catch(() => {});
      }
    } else {
      audioEngine.seekAudio(target);
    }
    get().broadcastMiniSync();
  },

  clearPendingVideoSeek: () => set({ pendingVideoSeek: null }),

  canCrossfadeToNext: () => {
    const { queue, queueIndex, repeat, shuffle, currentItem, sleepTimer } = get();
    if (!currentItem || queue.length === 0) return false;
    // Never truncate the final crossfadeSeconds when Sleep Timer "End of current track" is active
    if (sleepTimer.active && sleepTimer.mode === 'end_of_track') return false;
    if (repeat === 'one') return !isVideoLikeItem(currentItem);
    if (shuffle && queue.length > 1) return true;
    const nextIndex = queueIndex + 1;
    if (nextIndex >= queue.length) {
      if (repeat === 'all') {
        return !isVideoLikeItem(queue[0]);
      }
      return false;
    }
    return !isVideoLikeItem(queue[nextIndex]);
  },

  restorePlaybackSession: (libraryItems) => {
    if (!pendingSessionSnapshot || get().currentItem || libraryItems.length === 0) return;
    const snap = pendingSessionSnapshot;
    pendingSessionSnapshot = null;
    const map = new Map(libraryItems.map((i) => [i.id, i]));
    const restoredItem = map.get(snap.itemId);
    if (!restoredItem) return;
    const restoredQueue = snap.queueIds
      .map((id) => map.get(id))
      .filter((x): x is MediaItem => Boolean(x));
    const finalQueue =
      restoredQueue.length > 0 && restoredQueue.some((x) => x.id === restoredItem.id)
        ? restoredQueue
        : [restoredItem];
    const idx = finalQueue.findIndex((x) => x.id === restoredItem.id);
    const durSec = restoredItem.durationMs > 0 ? restoredItem.durationMs / 1000 : 0;
    const clampedTime = durSec > 0 ? Math.min(durSec - 1, Math.max(0, snap.currentTime)) : 0;
    set({
      currentItem: restoredItem,
      queue: finalQueue,
      queueIndex: idx,
      isPlaying: false,
      currentTime: clampedTime,
      duration: durSec,
    });
    useUIStore.getState().setAdaptiveFromHex(restoredItem.dominantColor, restoredItem.accentColor);
  },

  playNext: async (fromCrossfade = false) => {
    const { queue, queueIndex, repeat, shuffle, currentItem, sleepTimer } = get();

    // Flush active play session on track completion/skip
    flushActivePlaySession(1500);

    // Respect Sleep Timer "End of current track"
    if (sleepTimer.active && sleepTimer.mode === 'end_of_track') {
      if (fromCrossfade) return;
      audioEngine.pauseAudio();
      const t = getTranslations(useUIStore.getState().language);
      set({
        isPlaying: false,
        sleepTimer: { active: false, mode: 'minutes', endsAtMs: null, fadeOutSeconds: 10 },
      });
      useUIStore.getState().showToast(t.player.sleepStoppedEndOfTrack, 'info');
      get().broadcastMiniSync();
      return;
    }

    if (!currentItem || queue.length === 0) return;

    // Honor repeat === 'one' even when triggered by Crossfade!
    if (repeat === 'one') {
      await get().playMedia(currentItem, queue, {
        startSec: 0,
        useCrossfade: fromCrossfade,
      });
      return;
    }

    let nextIndex = queueIndex + 1;
    if (shuffle && queue.length > 1) {
      let rand = queueIndex;
      while (rand === queueIndex) {
        rand = Math.floor(Math.random() * queue.length);
      }
      nextIndex = rand;
    } else if (nextIndex >= queue.length) {
      if (repeat === 'all') {
        nextIndex = 0;
      } else {
        if (!fromCrossfade) {
          audioEngine.pauseAudio();
          set({ isPlaying: false });
          get().broadcastMiniSync();
        }
        return;
      }
    }

    const nextItem = queue[nextIndex];
    if (fromCrossfade && isVideoLikeItem(nextItem)) {
      return;
    }
    await get().playMedia(nextItem, queue, { useCrossfade: fromCrossfade });
  },

  playPrev: async () => {
    const { queue, queueIndex, currentTime, currentItem } = get();
    if (!currentItem) return;
    if (currentTime > 3.5) {
      get().seek(0);
      return;
    }
    if (queue.length === 0) return;
    const prevIndex = queueIndex > 0 ? queueIndex - 1 : queue.length - 1;
    await get().playMedia(queue[prevIndex], queue);
  },

  stopPlaybackForDeletedItem: (mediaId) => {
    const s = get();
    const nextQueue = s.queue.filter((i) => i.id !== mediaId);
    if (s.currentItem?.id === mediaId) {
      audioEngine.stopAudio();
      activePlaySession = null;
      useUIStore.getState().setCinemaOpen(false);
      useUIStore.getState().setNowPlayingOpen(false);
      set({
        currentItem: null,
        queue: nextQueue,
        queueIndex: -1,
        isPlaying: false,
        currentTime: 0,
        duration: 0,
      });
      get().broadcastMiniSync();
    } else if (nextQueue.length !== s.queue.length) {
      const newIdx = s.currentItem ? nextQueue.findIndex((i) => i.id === s.currentItem!.id) : -1;
      set({ queue: nextQueue, queueIndex: newIdx });
    }
  },

  addToQueue: (items) => {
    set((s) => {
      const existing = new Set(s.queue.map((i) => i.id));
      const fresh = items.filter((i) => !existing.has(i.id));
      return { queue: [...s.queue, ...fresh] };
    });
  },

  playNextInQueue: (item) => {
    set((s) => {
      const filtered = s.queue.filter((i) => i.id !== item.id);
      const curIdx = s.currentItem ? filtered.findIndex((i) => i.id === s.currentItem!.id) : -1;
      const insertAt = curIdx >= 0 ? Math.min(filtered.length, curIdx + 1) : 0;
      filtered.splice(insertAt, 0, item);
      const newIdx = s.currentItem ? filtered.findIndex((i) => i.id === s.currentItem!.id) : -1;
      return { queue: filtered, queueIndex: newIdx };
    });
  },

  reorderQueue: (fromIndex, toIndex) => {
    set((s) => {
      const len = s.queue.length;
      if (
        fromIndex === toIndex ||
        fromIndex < 0 ||
        fromIndex >= len ||
        toIndex < 0 ||
        toIndex >= len
      ) {
        return s;
      }
      const next = [...s.queue];
      const [moved] = next.splice(fromIndex, 1);
      next.splice(toIndex, 0, moved);

      let nextIndex = s.queueIndex;
      if (s.queueIndex === fromIndex) {
        nextIndex = toIndex;
      } else if (fromIndex < s.queueIndex && toIndex >= s.queueIndex) {
        nextIndex = s.queueIndex - 1;
      } else if (fromIndex > s.queueIndex && toIndex <= s.queueIndex) {
        nextIndex = s.queueIndex + 1;
      }
      return { queue: next, queueIndex: nextIndex };
    });
  },

  removeFromQueue: (index) => {
    set((s) => {
      const copy = [...s.queue];
      copy.splice(index, 1);
      const newIdx = s.currentItem ? copy.findIndex((i) => i.id === s.currentItem!.id) : -1;
      return { queue: copy, queueIndex: newIdx };
    });
  },

  clearQueue: () => {
    const cur = get().currentItem;
    set({ queue: cur ? [cur] : [], queueIndex: cur ? 0 : -1 });
  },

  setVolume: (vol) => {
    const clamped = Math.max(0, Math.min(2.0, vol));
    const muted = clamped === 0;
    audioEngine.setVolume(clamped);
    audioEngine.setMuted(muted);
    set({ volume: clamped, muted });
    saveSettingDebounced('volume', clamped);
    saveSettingDebounced('muted', muted);
    get().broadcastMiniSync();
  },

  toggleMute: () => {
    const next = !get().muted;
    audioEngine.setMuted(next);
    set({ muted: next });
    void tauriApi.saveSetting('muted', next);
    get().broadcastMiniSync();
  },

  toggleShuffle: () =>
    set((s) => {
      const next = !s.shuffle;
      void tauriApi.saveSetting('shuffle', next);
      return { shuffle: next };
    }),

  cycleRepeat: () =>
    set((s) => {
      const next: RepeatMode = s.repeat === 'off' ? 'all' : s.repeat === 'all' ? 'one' : 'off';
      void tauriApi.saveSetting('repeat', next);
      return { repeat: next };
    }),

  setPlaybackRate: (rate) => {
    const clamped = Math.max(0.25, Math.min(3.0, rate));
    audioEngine.setPlaybackRate(clamped);
    set({ playbackRate: clamped });
    void tauriApi.saveSetting('playbackRate', clamped);
  },

  setVisualizerMode: (visualizerMode) => {
    const normalized = normalizeVisualizerMode(visualizerMode);
    set({ visualizerMode: normalized });
    void tauriApi.saveSetting('visualizerMode', normalized);
  },

  cycleVisualizerMode: () => {
    const current = get().visualizerMode;
    const idx = VISUALIZER_CYCLE_ORDER.indexOf(current);
    const next = VISUALIZER_CYCLE_ORDER[(idx + 1) % VISUALIZER_CYCLE_ORDER.length];
    get().setVisualizerMode(next);
  },

  updateVisualizerSettings: (patch) => {
    const next = clampVisualizerSettings(patch, get().visualizerSettings);
    set({ visualizerSettings: next });
    saveSettingDebounced('visualizerSettings', next);
  },

  resetVisualizerSettings: () => {
    const next = { ...DEFAULT_VISUALIZER_SETTINGS };
    set({ visualizerSettings: next });
    void tauriApi.saveSetting('visualizerSettings', next);
  },

  setCrossfadeSeconds: (sec, persist = true) => {
    const clamped = Math.max(0, Math.min(12, sec));
    audioEngine.setCrossfadeSeconds(clamped);
    set({ crossfadeSeconds: clamped });
    if (persist) saveSettingDebounced('crossfadeSeconds', clamped);
  },

  applyEqPreset: (presetId) => {
    const preset = EQ_PRESETS.find((p) => p.id === presetId) ?? EQ_PRESETS[0];
    const gains = [...preset.gains];
    const bass = preset.bassBoost ?? 0;
    audioEngine.setAllEqBands(gains);
    audioEngine.setBassBoost(bass);
    const shouldEngageCinemaDsp = useUIStore.getState().cinemaOpen && preset.id !== 'flat';
    set((s) => ({
      eqPresetId: preset.id,
      eqGains: gains,
      bassBoost: bass,
      cinemaDspEnabled: shouldEngageCinemaDsp ? true : s.cinemaDspEnabled,
    }));
    saveSettingDebounced('eqGains', gains);
    saveSettingDebounced('eqPresetId', preset.id);
    saveSettingDebounced('bassBoost', bass);
  },

  setEqBand: (idx, db) => {
    const next = [...get().eqGains];
    next[idx] = Math.max(-12, Math.min(12, db));
    audioEngine.setEqBand(idx, next[idx]);
    const shouldEngageCinemaDsp = useUIStore.getState().cinemaOpen;
    set((s) => ({
      eqGains: next,
      eqPresetId: 'custom',
      cinemaDspEnabled: shouldEngageCinemaDsp ? true : s.cinemaDspEnabled,
    }));
    saveSettingDebounced('eqGains', next);
    saveSettingDebounced('eqPresetId', 'custom');
  },

  setBassBoost: (db) => {
    const clamped = Math.max(0, Math.min(12, db));
    audioEngine.setBassBoost(clamped);
    const shouldEngageCinemaDsp = useUIStore.getState().cinemaOpen && clamped > 0;
    set((s) => ({
      bassBoost: clamped,
      cinemaDspEnabled: shouldEngageCinemaDsp ? true : s.cinemaDspEnabled,
    }));
    saveSettingDebounced('bassBoost', clamped);
  },

  setStereoBalance: (pan) => {
    const clamped = Math.max(-1, Math.min(1, pan));
    audioEngine.setBalance(clamped);
    const shouldEngageCinemaDsp = useUIStore.getState().cinemaOpen && Math.abs(clamped) > 0.01;
    set((s) => ({
      stereoBalance: clamped,
      cinemaDspEnabled: shouldEngageCinemaDsp ? true : s.cinemaDspEnabled,
    }));
    saveSettingDebounced('stereoBalance', clamped);
  },

  setNightMode: (enabled) => {
    audioEngine.setNightMode(enabled);
    set({ nightMode: enabled });
    void tauriApi.saveSetting('nightMode', enabled);
  },

  loadLyricsForItem: async (item, forceOnline = false) => {
    set({ lyricsLoading: true, lyrics: null });
    try {
      const allowOnline = forceOnline || useUIStore.getState().onlineLyricsEnabled;
      const resp = await tauriApi.lookupLyrics(item.id, allowOnline);
      if (get().currentItem?.id !== item.id) return;
      if (resp.syncedLyrics) {
        const lines = parseLrc(resp.syncedLyrics);
        set({
          lyrics: {
            source: resp.source,
            synced: lines.length > 0,
            lines,
            plainLyrics: resp.plainLyrics ?? null,
          },
          lyricsLoading: false,
        });
      } else if (resp.plainLyrics) {
        set({
          lyrics: {
            source: resp.source,
            synced: false,
            lines: [],
            plainLyrics: resp.plainLyrics,
          },
          lyricsLoading: false,
        });
      } else {
        set({
          lyrics: { source: 'none', synced: false, lines: [], plainLyrics: null },
          lyricsLoading: false,
        });
      }
    } catch {
      if (get().currentItem?.id !== item.id) return;
      set({
        lyrics: { source: 'none', synced: false, lines: [], plainLyrics: null },
        lyricsLoading: false,
      });
    }
  },

  loadCustomLrcText: (raw) => {
    const lines = parseLrc(raw);
    set({
      lyrics: {
        source: 'local',
        synced: lines.length > 0,
        lines,
        plainLyrics: lines.length === 0 ? raw : null,
      },
    });
  },

  setLyricOffsetMs: (lyricOffsetMs) => set({ lyricOffsetMs }),

  setAmbilightEnabled: (ambilightEnabled, persist = true) => {
    set({ ambilightEnabled });
    if (persist) void tauriApi.saveSetting('ambilightEnabled', ambilightEnabled);
  },

  setAspectRatio: (aspectRatio) => set({ aspectRatio }),

  setAbLoopPoint: (point) => {
    const { currentTime, abLoop } = get();
    if (point === 'clear') {
      set({ abLoop: { a: null, b: null } });
    } else if (point === 'a') {
      set({ abLoop: { a: currentTime, b: abLoop.b && abLoop.b > currentTime ? abLoop.b : null } });
    } else {
      const start = abLoop.a ?? 0;
      if (currentTime > start + 0.3) {
        set({ abLoop: { a: start, b: currentTime } });
      }
    }
  },

  setActiveAudioTrack: (activeAudioTrack) => set({ activeAudioTrack }),
  setVideoAudioDelayMs: (ms) => {
    const clamped = Math.max(0, Math.min(3000, Math.round(ms)));
    audioEngine.setVideoAudioDelay(clamped);
    set({ videoAudioDelayMs: clamped });
  },
  setCinemaDspEnabled: (cinemaDspEnabled) => set({ cinemaDspEnabled }),
  updateCurrentItem: (updated) => {
    set((s) => ({
      currentItem: s.currentItem?.id === updated.id ? updated : s.currentItem,
      queue: s.queue.map((q) => (q.id === updated.id ? updated : q)),
    }));
  },
  syncItemFavorite: (mediaId, isFavorite) => {
    set((s) => ({
      currentItem:
        s.currentItem?.id === mediaId ? { ...s.currentItem, isFavorite } : s.currentItem,
      queue: s.queue.map((q) => (q.id === mediaId ? { ...q, isFavorite } : q)),
    }));
  },
  syncItemResume: (mediaId, positionMs, completed) => {
    set((s) => ({
      currentItem:
        s.currentItem?.id === mediaId
          ? { ...s.currentItem, resumePositionMs: positionMs, completed }
          : s.currentItem,
      queue: s.queue.map((q) =>
        q.id === mediaId ? { ...q, resumePositionMs: positionMs, completed } : q,
      ),
    }));
  },
  // Preserve loaded external customSubtitles so toggling subtitles Off or clicking the ★ custom track never deletes them!
  setActiveSubtitleTrack: (activeSubtitleTrack) => set({ activeSubtitleTrack }),
  setCustomSubtitles: (customSubtitles, customSubtitleLabel) =>
    set({ customSubtitles, customSubtitleLabel, activeSubtitleTrack: -1 }),

  updateSubtitleStyle: (patch, persist = true) => {
    const next = { ...get().subtitleStyle, ...patch };
    set({ subtitleStyle: next });
    if (persist) saveSettingDebounced('subtitleStyle', next);
  },

  setSleepTimerMinutes: (minutes) => {
    sleepFadeStarted = false;
    set({
      sleepTimer: {
        active: true,
        mode: 'minutes',
        endsAtMs: Date.now() + minutes * 60_000,
        fadeOutSeconds: 10,
      },
    });
  },

  setSleepTimerEndOfTrack: () => {
    sleepFadeStarted = false;
    set({
      sleepTimer: {
        active: true,
        mode: 'end_of_track',
        endsAtMs: null,
        fadeOutSeconds: 0,
      },
    });
  },

  cancelSleepTimer: () => {
    sleepFadeStarted = false;
    audioEngine.setVolume(get().volume);
    audioEngine.setMuted(get().muted);
    set({
      sleepTimer: { active: false, mode: 'minutes', endsAtMs: null, fadeOutSeconds: 10 },
    });
  },

  tickSleepTimer: () => {
    const { sleepTimer, isPlaying } = get();
    if (!sleepTimer.active || sleepTimer.mode !== 'minutes' || !sleepTimer.endsAtMs) return;
    const remMs = sleepTimer.endsAtMs - Date.now();
    if (remMs <= sleepTimer.fadeOutSeconds * 1000 && remMs > 0 && !sleepFadeStarted && isPlaying) {
      sleepFadeStarted = true;
      audioEngine.fadeOutForSleep(remMs / 1000);
    }
    if (remMs <= 0) {
      sleepFadeStarted = false;
      audioEngine.pauseAudio();
      const t = getTranslations(useUIStore.getState().language);
      set({
        isPlaying: false,
        sleepTimer: { active: false, mode: 'minutes', endsAtMs: null, fadeOutSeconds: 10 },
      });
      useUIStore.getState().showToast(t.player.sleepStoppedTimer, 'info');
      get().broadcastMiniSync();
    }
  },

  broadcastMiniSync: () => {
    const ui = useUIStore.getState();
    if (!ui.miniPlayerOpen) return;
    const s = get();
    const server = useLibraryStore.getState().serverInfo;
    const payload: MiniPlayerSyncPayload = {
      currentItem: s.currentItem,
      isPlaying: s.isPlaying,
      currentTime: s.currentTime,
      duration: s.duration,
      volume: s.volume,
      muted: s.muted,
      theme: ui.theme,
      language: ui.language,
      windowVibrancy: ui.windowVibrancy,
      lowSpec: ui.lowSpec,
      adaptiveColors: ui.adaptiveColors,
      artworkUrl: buildArtworkUrl(s.currentItem, server),
      bassEnergy: s.isPlaying ? audioEngine.getBassEnergy() : 0,
    };
    void tauriApi.emitEvent('mini-sync', payload);
  },

  hydratePlayerSettings: (raw) => {
    const parse = <T,>(k: string, fb: T): T => {
      if (!(k in raw)) return fb;
      try {
        return JSON.parse(raw[k]) as T;
      } catch {
        return fb;
      }
    };
    const eqGains = parse<number[]>('eqGains', [...EQ_PRESETS[1].gains]);
    const eqPresetId = parse<string>('eqPresetId', 'aurora');
    const bassBoost = parse<number>('bassBoost', EQ_PRESETS[1].bassBoost ?? 0);
    const stereoBalance = parse<number>('stereoBalance', 0);
    const nightMode = parse<boolean>('nightMode', false);
    const volume = Math.max(0, Math.min(2.0, parse<number>('volume', 0.85)));
    const muted = parse<boolean>('muted', false);
    const shuffle = parse<boolean>('shuffle', false);
    const repeat = parse<RepeatMode>('repeat', 'off');
    const playbackRate = Math.max(0.25, Math.min(3.0, parse<number>('playbackRate', 1.0)));
    const crossfadeSeconds = parse<number>('crossfadeSeconds', 0);
    const ambilightEnabled = parse<boolean>('ambilightEnabled', true);
    const visualizerMode = normalizeVisualizerMode(parse<unknown>('visualizerMode', 'aurora_silk'));
    const visualizerSettings = clampVisualizerSettings(
      parse<Partial<VisualizerSettings>>('visualizerSettings', {}),
    );
    const subtitleStyle = {
      ...DEFAULT_SUBTITLE_STYLE,
      ...parse<Partial<SubtitleStyle>>('subtitleStyle', {}),
    };
    const session = parse<{
      itemId?: string;
      currentTime?: number;
      queueIds?: string[];
    } | null>('playbackSession', null);
    if (session && typeof session.itemId === 'string' && session.itemId.length > 0) {
      pendingSessionSnapshot = {
        itemId: session.itemId,
        currentTime: Number.isFinite(session.currentTime) ? Number(session.currentTime) : 0,
        queueIds: Array.isArray(session.queueIds) ? session.queueIds : [],
      };
    }

    audioEngine.setAllEqBands(eqGains);
    audioEngine.setBassBoost(bassBoost);
    audioEngine.setBalance(stereoBalance);
    audioEngine.setNightMode(nightMode);
    audioEngine.setVolume(volume);
    audioEngine.setMuted(muted);
    audioEngine.setPlaybackRate(playbackRate);
    audioEngine.setCrossfadeSeconds(crossfadeSeconds);

    set({
      eqGains,
      eqPresetId,
      bassBoost,
      stereoBalance,
      nightMode,
      volume,
      muted,
      shuffle,
      repeat,
      playbackRate,
      crossfadeSeconds,
      ambilightEnabled,
      visualizerMode,
      visualizerSettings,
      subtitleStyle,
    });
  },
}));
