import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type Hls from 'hls.js';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { AnimatePresence, motion } from 'framer-motion';
import {
  ArrowLeft,
  Camera,
  Captions,
  Check,
  FastForward,
  Gauge,
  Languages,
  Maximize,
  Minimize,
  Pause,
  PictureInPicture2,
  Play,
  Ratio,
  RefreshCw,
  Repeat,
  Rewind,
  Sliders,
  Sparkles,
  Subtitles,
  Upload,
  Volume2,
  VolumeX,
} from 'lucide-react';
import { usePlayerStore, isVideoLikeItem } from '@/store/usePlayerStore';
import { useLibraryStore } from '@/store/useLibraryStore';
import { useUIStore } from '@/store/useUIStore';
import { audioEngine } from '@/lib/audioEngine';
import {
  buildPlaybackUrl,
  buildSeekAnchorUrl,
  buildStoryboardMetaUrl,
  buildSubtitleUrl,
  formatAudioTrackLabel,
  formatChannelLayout,
  formatResolution,
  formatTime,
} from '@/lib/format';
import { getActiveSubtitleCues, parseSubtitleAuto } from '@/lib/subtitleParser';
import { isTauriEnv, tauriApi } from '@/lib/tauri';
import { getTranslations } from '@/i18n/translations';
import type { AspectRatioMode, StoryboardInfo, SubtitleCue } from '@/types/media';

const SPEEDS = [0.25, 0.5, 0.75, 1, 1.25, 1.5, 2, 2.5, 3];
const ASPECTS: { id: AspectRatioMode; labelKey?: 'aspectFit' | 'aspectFill'; fixed?: string }[] = [
  { id: 'contain', labelKey: 'aspectFit' },
  { id: 'cover', labelKey: 'aspectFill' },
  { id: '16:9', fixed: '16:9' },
  { id: '21:9', fixed: '21:9' },
  { id: '4:3', fixed: '4:3' },
];

export function CinemaStage() {
  const {
    currentItem,
    isPlaying,
    currentTime,
    duration,
    volume,
    muted,
    playbackRate,
    ambilightEnabled,
    aspectRatio,
    abLoop,
    activeAudioTrack,
    videoAudioDelayMs,
    cinemaDspEnabled,
    nightMode,
    activeSubtitleTrack,
    customSubtitles,
    customSubtitleLabel,
    subtitleStyle,
    pendingVideoSeek,
    setIsPlayingExternal,
    setProgressExternal,
    clearPendingVideoSeek,
    setVolume,
    toggleMute,
    setPlaybackRate,
    setAmbilightEnabled,
    setAspectRatio,
    setAbLoopPoint,
    setActiveAudioTrack,
    setVideoAudioDelayMs,
    setCinemaDspEnabled,
    setNightMode,
    updateCurrentItem,
    syncItemResume,
    setActiveSubtitleTrack,
    setCustomSubtitles,
    updateSubtitleStyle,
    playMedia,
    playNext,
  } = usePlayerStore();

  const { serverInfo, items, updateItemResumeLocally, replaceItemLocally } = useLibraryStore();
  const {
    cinemaOpen,
    setCinemaOpen,
    setEqOpen,
    showToast,
    language,
  } = useUIStore();
  const t = getTranslations(language);

  const videoRef = useRef<HTMLVideoElement>(null);
  const ambilightCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const hlsRef = useRef<Hls | null>(null);
  const hudTimerRef = useRef<number | null>(null);
  const clickTimerRef = useRef<number | null>(null);
  const loadSeqRef = useRef(0);
  const pendingLoadedCleanupRef = useRef<(() => void) | null>(null);
  const pendingNativeReloadRef = useRef<{ sec: number; audioTrack: number } | null>(null);
  const openMenuRef = useRef<'none' | 'sub' | 'audio' | 'speed' | 'aspect'>('none');
  const transcodeOffsetRef = useRef(0);
  const switchingSourceRef = useRef(false);
  const directFallbackTriedRef = useRef(false);
  const forceTranscodeRef = useRef(false);
  const refreshedTrackIdsRef = useRef<Set<string>>(new Set());

  const [hudVisible, setHudVisible] = useState(true);
  const [isFullscreen, setIsFullscreen] = useState(false);
  const [isTranscoded, setIsTranscoded] = useState(false);
  const [isFastRemux, setIsFastRemux] = useState(false);
  const [scrubSec, setScrubSec] = useState<number | null>(null);
  const [loadedCues, setLoadedCues] = useState<SubtitleCue[]>([]);
  const [storyboard, setStoryboard] = useState<StoryboardInfo | null>(null);
  const [hoverInfo, setHoverInfo] = useState<{ sec: number; xPct: number } | null>(null);
  const [openMenu, setOpenMenu] = useState<'none' | 'sub' | 'audio' | 'speed' | 'aspect'>('none');
  const [nextEpDismissed, setNextEpDismissed] = useState(false);
  const [localAmbilightRgb, setLocalAmbilightRgb] = useState<[string, string, string] | null>(null);
  const [refreshingTracks, setRefreshingTracks] = useState(false);
  const [videoElKey, setVideoElKey] = useState(0);

  openMenuRef.current = openMenu;

  const needsWebAudioDsp =
    cinemaDspEnabled || volume > 1.01 || nightMode || videoAudioDelayMs > 0;

  const isVideo = currentItem ? isVideoLikeItem(currentItem) : false;
  const active = Boolean(cinemaOpen && currentItem && isVideo);

  const nextEpisode = useMemo(() => {
    if (!currentItem?.seriesName) return null;
    const sameSeries = items
      .filter(
        (i) =>
          i.mediaType === 'video' &&
          i.seriesName?.toLowerCase() === currentItem.seriesName?.toLowerCase(),
      )
      .sort((a, b) => {
        const sA = a.seasonNumber ?? 0;
        const sB = b.seasonNumber ?? 0;
        if (sA !== sB) return sA - sB;
        return (a.episodeNumber ?? 0) - (b.episodeNumber ?? 0);
      });
    const idx = sameSeries.findIndex((i) => i.id === currentItem.id);
    return idx >= 0 && idx + 1 < sameSeries.length ? sameSeries[idx + 1] : null;
  }, [currentItem, items]);

  const clearHudTimer = useCallback(() => {
    if (hudTimerRef.current !== null) {
      window.clearTimeout(hudTimerRef.current);
      hudTimerRef.current = null;
    }
  }, []);

  const wakeHud = useCallback(() => {
    setHudVisible(true);
    clearHudTimer();
    hudTimerRef.current = window.setTimeout(() => {
      // Never auto-hide HUD while a settings popover is open or playback is paused
      if (usePlayerStore.getState().isPlaying && openMenuRef.current === 'none') {
        setHudVisible(false);
      }
    }, 2800);
  }, [clearHudTimer]);

  useEffect(() => {
    return () => {
      clearHudTimer();
      if (clickTimerRef.current !== null) {
        window.clearTimeout(clickTimerRef.current);
      }
    };
  }, [clearHudTimer]);

  // Load media source (Direct Play / HLS.js / Keyframe-Aligned Smart Remux & Transcode)
  const loadVideoSource = useCallback(
    (startSec: number, audioTrackIdx: number, opts?: { forceTranscode?: boolean }) => {
      const video = videoRef.current;
      if (!video || !currentItem) return;

      const mySeq = ++loadSeqRef.current;
      const useForceTranscode = Boolean(opts?.forceTranscode || forceTranscodeRef.current);

      if (pendingLoadedCleanupRef.current) {
        pendingLoadedCleanupRef.current();
        pendingLoadedCleanupRef.current = null;
      }
      if (hlsRef.current) {
        hlsRef.current.destroy();
        hlsRef.current = null;
      }

      const initialPlan = buildPlaybackUrl(currentItem, serverInfo, {
        startSec,
        audioTrackIndex: audioTrackIdx,
        forceTranscode: useForceTranscode,
      });
      if (!initialPlan.url) return;

      const { isTranscoded: transcoded, isHls, isFastRemux: fastRemux } = initialPlan;
      setIsTranscoded(transcoded);
      setIsFastRemux(fastRemux);
      switchingSourceRef.current = true;

      const applySourceToVideo = (resolvedOffset: number, keyframeAligned: boolean) => {
        if (loadSeqRef.current !== mySeq) return;
        const vid = videoRef.current;
        if (!vid) return;

        // Rebuild URL with the exact probed keyframe timestamp (`kf=1`) so FFmpeg starts video & audio
        // on the exact same keyframe boundary (eliminates +1.4s..+2.8s seek audio-ahead jumps!).
        const { url: resolvedUrl } = buildPlaybackUrl(currentItem, serverInfo, {
          startSec: resolvedOffset,
          audioTrackIndex: audioTrackIdx,
          forceTranscode: useForceTranscode,
          keyframeAligned,
        });
        if (!resolvedUrl) return;

        transcodeOffsetRef.current = transcoded ? resolvedOffset : 0;

        const pState = usePlayerStore.getState();
        const useDsp =
          pState.cinemaDspEnabled ||
          pState.volume > 1.01 ||
          pState.nightMode ||
          pState.videoAudioDelayMs > 0 ||
          audioEngine.isVideoAttached(vid);

        if (useDsp) {
          audioEngine.attachVideoElement(vid);
          vid.volume = 1;
          vid.muted = false;
          audioEngine.setVolume(pState.volume);
          audioEngine.setMuted(pState.muted);
          audioEngine.setVideoAudioDelay(pState.videoAudioDelayMs);
        } else {
          vid.volume = Math.max(0, Math.min(1, pState.volume));
          vid.muted = pState.muted;
        }
        vid.playbackRate = pState.playbackRate;

        if (isHls) {
          void import('hls.js').then(({ default: HlsCtor }) => {
            if (loadSeqRef.current !== mySeq) return;
            const targetVid = videoRef.current;
            if (!targetVid) return;
            if (HlsCtor.isSupported()) {
              const hls = new HlsCtor({ enableWorker: true, lowLatencyMode: true });
              hls.loadSource(resolvedUrl);
              hls.attachMedia(targetVid);
              hls.on(HlsCtor.Events.MANIFEST_PARSED, () => {
                if (loadSeqRef.current !== mySeq) return;
                switchingSourceRef.current = false;
                if (usePlayerStore.getState().isPlaying) {
                  void targetVid.play().catch(() => {});
                }
              });
              hls.on(HlsCtor.Events.ERROR, (_ev, data) => {
                if (data.fatal && loadSeqRef.current === mySeq) {
                  if (data.type === HlsCtor.ErrorTypes.NETWORK_ERROR) {
                    hls.startLoad();
                  } else if (data.type === HlsCtor.ErrorTypes.MEDIA_ERROR) {
                    hls.recoverMediaError();
                  } else {
                    const tr = getTranslations(useUIStore.getState().language);
                    showToast(tr.cinema.videoLoadError, 'error');
                    setIsPlayingExternal(false);
                  }
                }
              });
              hlsRef.current = hls;
            } else {
              targetVid.src = resolvedUrl;
              targetVid.load();
            }
          });
        } else {
          vid.src = resolvedUrl;
          vid.load();
          const onLoaded = () => {
            if (loadSeqRef.current !== mySeq) return;
            if (!transcoded && startSec > 0.5 && Number.isFinite(vid.duration)) {
              vid.currentTime = Math.min(vid.duration - 1, startSec);
            }
            switchingSourceRef.current = false;
            if (usePlayerStore.getState().isPlaying) {
              void vid.play().catch(() => {});
            }
          };
          vid.addEventListener('loadedmetadata', onLoaded, { once: true });
          pendingLoadedCleanupRef.current = () => {
            vid.removeEventListener('loadedmetadata', onLoaded);
          };
        }
      };

      // Probe exact prior keyframe timestamp BEFORE opening transcode stream so video, audio & subtitles
      // all lock onto the identical keyframe timestamp (0ms seek jump & 0ms subtitle drift).
      if (transcoded && startSec > 0.1 && currentItem.mediaType === 'video') {
        const anchorUrl = buildSeekAnchorUrl(currentItem.id, startSec, serverInfo);
        if (anchorUrl) {
          fetch(anchorUrl)
            .then((r) => (r.ok ? r.json() : null))
            .then((data: { actualStartSec?: number } | null) => {
              const hasValid =
                Boolean(data) &&
                typeof data?.actualStartSec === 'number' &&
                Number.isFinite(data.actualStartSec);
              const actual = hasValid ? data!.actualStartSec! : startSec;
              applySourceToVideo(actual, hasValid);
            })
            .catch(() => applySourceToVideo(startSec, false));
          return;
        }
      }

      applySourceToVideo(startSec, false);
    },
    [currentItem, serverInfo, setIsPlayingExternal, showToast],
  );

  // Cleanly reload video right after remounting <video key={videoElKey}> when resetting to Native Sync
  useEffect(() => {
    if (!active || !pendingNativeReloadRef.current) return;
    const { sec, audioTrack } = pendingNativeReloadRef.current;
    pendingNativeReloadRef.current = null;
    loadVideoSource(sec, audioTrack);
  }, [videoElKey, active, loadVideoSource]);

  // Sync native <video> volume/mute & lazily engage Web Audio DSP only when needed
  useEffect(() => {
    const video = videoRef.current;
    if (!active || !video) return;

    if (needsWebAudioDsp) {
      if (!audioEngine.isVideoAttached(video)) {
        audioEngine.attachVideoElement(video);
      }
      video.volume = 1;
      video.muted = false;
      audioEngine.setVolume(volume);
      audioEngine.setMuted(muted);
      audioEngine.setVideoAudioDelay(videoAudioDelayMs);
    } else if (audioEngine.isVideoAttached(video)) {
      audioEngine.setVolume(volume);
      audioEngine.setMuted(muted);
      audioEngine.setVideoAudioDelay(0);
    } else {
      video.volume = Math.max(0, Math.min(1, volume));
      video.muted = muted;
    }
  }, [active, needsWebAudioDsp, volume, muted, videoAudioDelayMs]);

  const handleRefreshTracks = useCallback(
    async (silent = false) => {
      if (!currentItem || currentItem.mediaType !== 'video') return;
      setRefreshingTracks(true);
      try {
        const refreshed = await tauriApi.refreshMediaTracks(currentItem.id);
        if (refreshed) {
          replaceItemLocally(refreshed);
          updateCurrentItem(refreshed);
          if (!silent) {
            const tr = getTranslations(useUIStore.getState().language);
            showToast(
              `${tr.cinema.detectedTracksToast} ${refreshed.audioTracks.length} ${tr.cinema.audioStreamsUnit} & ${refreshed.subtitleTracks.length} ${tr.cinema.subtitlesUnit}`,
              'success',
            );
          }
        }
      } catch (e) {
        if (!silent) showToast(String(e), 'error');
      } finally {
        setRefreshingTracks(false);
      }
    },
    [currentItem, replaceItemLocally, updateCurrentItem, showToast],
  );

  const handleSwitchAudioTrack = useCallback(
    (trackIdx: number) => {
      if (!currentItem) return;
      setActiveAudioTrack(trackIdx);
      setOpenMenu('none');
      const resumeAt = usePlayerStore.getState().currentTime;
      loadVideoSource(resumeAt, trackIdx);
      const track = currentItem.audioTracks.find((tr) => tr.index === trackIdx);
      if (track) {
        const tr = getTranslations(useUIStore.getState().language);
        showToast(
          `${tr.cinema.switchedAudioToast}: ${formatAudioTrackLabel(track, language)}`,
          'success',
        );
      }
    },
    [currentItem, language, loadVideoSource, setActiveAudioTrack, showToast],
  );

  // Reset back to pure Native Hardware A/V Sync cleanly (including turning off nightMode)
  const handleResetToNativeSync = useCallback(() => {
    const pState = usePlayerStore.getState();
    const resumeAt = pState.currentTime;
    const audioTrack = pState.activeAudioTrack;
    setCinemaDspEnabled(false);
    setNightMode(false);
    setVideoAudioDelayMs(0);
    if (pState.volume > 1) setVolume(1);
    audioEngine.detachVideoTracking();
    pendingNativeReloadRef.current = { sec: resumeAt, audioTrack };
    setVideoElKey((k) => k + 1);
    const tr = getTranslations(useUIStore.getState().language);
    showToast(tr.cinema.resetToNativeToast, 'success');
  }, [setCinemaDspEnabled, setNightMode, setVideoAudioDelayMs, setVolume, showToast]);

  // Trigger initial load ONLY when opening Cinema or switching to a different movie
  useEffect(() => {
    if (!active || !currentItem) return;
    setNextEpDismissed(false);
    setStoryboard(null);
    setScrubSec(null);
    directFallbackTriedRef.current = false;
    forceTranscodeRef.current = false;
    transcodeOffsetRef.current = 0;

    const liveItem =
      useLibraryStore.getState().items.find((i) => i.id === currentItem.id) ?? currentItem;
    const pState = usePlayerStore.getState();
    const liveResumeMs = Math.max(
      liveItem.resumePositionMs || 0,
      pState.currentItem?.id === currentItem.id ? Math.floor(pState.currentTime * 1000) : 0,
    );
    const resumeSec = !liveItem.completed && liveResumeMs > 3000 ? liveResumeMs / 1000 : 0;
    loadVideoSource(resumeSec, pState.activeAudioTrack);

    if (
      currentItem.mediaType === 'video' &&
      currentItem.filePath &&
      currentItem.audioTracks.length === 0 &&
      serverInfo?.ffmpegAvailable &&
      !refreshedTrackIdsRef.current.has(currentItem.id)
    ) {
      refreshedTrackIdsRef.current.add(currentItem.id);
      void handleRefreshTracks(true);
    }

    const sbAbort = new AbortController();
    if (currentItem.mediaType === 'video' && currentItem.filePath) {
      const sbUrl = buildStoryboardMetaUrl(currentItem.id, serverInfo);
      if (sbUrl) {
        fetch(sbUrl, { signal: sbAbort.signal })
          .then((r) => (r.status === 200 ? r.json() : null))
          .then((data: StoryboardInfo | null) => {
            if (data && !sbAbort.signal.aborted) setStoryboard(data);
          })
          .catch(() => {});
      }
    }

    const videoEl = videoRef.current;
    return () => {
      sbAbort.abort();
      if (pendingLoadedCleanupRef.current) {
        pendingLoadedCleanupRef.current();
        pendingLoadedCleanupRef.current = null;
      }
      if (hlsRef.current) {
        hlsRef.current.destroy();
        hlsRef.current = null;
      }
      // Explicitly terminate active HTTP transcode stream when closing Cinema or switching movies
      if (videoEl) {
        videoEl.pause();
        videoEl.removeAttribute('src');
        videoEl.load();
      }
    };
  }, [active, currentItem?.id]); // eslint-disable-line react-hooks/exhaustive-deps

  // Sync play/pause state to HTMLVideoElement without spinning up unused AudioContext in Native Sync mode
  useEffect(() => {
    const video = videoRef.current;
    if (!active || !video) return;
    if (isPlaying && video.paused) {
      if (needsWebAudioDsp || audioEngine.isVideoAttached(video)) {
        audioEngine.ensureGraph();
      }
      void video.play().catch(() => {});
    } else if (!isPlaying && !video.paused) {
      video.pause();
    }
  }, [active, isPlaying, needsWebAudioDsp]);

  useEffect(() => {
    if (videoRef.current) {
      videoRef.current.playbackRate = playbackRate;
    }
  }, [playbackRate]);

  const performVideoSeek = useCallback(
    (targetSec: number) => {
      const video = videoRef.current;
      if (!video || !currentItem) return;
      const clamped = Math.max(0, Math.min(duration || targetSec, targetSec));
      if (isTranscoded) {
        loadVideoSource(clamped, activeAudioTrack);
      } else {
        video.currentTime = clamped;
      }
      setProgressExternal(clamped, duration);
    },
    [activeAudioTrack, currentItem, duration, isTranscoded, loadVideoSource, setProgressExternal],
  );

  useEffect(() => {
    if (pendingVideoSeek !== null && active) {
      performVideoSeek(pendingVideoSeek);
      clearPendingVideoSeek();
    }
  }, [pendingVideoSeek, active, performVideoSeek, clearPendingVideoSeek]);

  // Load selected subtitle track with AbortController so slow FFmpeg extractions never overwrite newer selections
  useEffect(() => {
    if (!active || !currentItem) {
      setLoadedCues([]);
      return;
    }
    if (activeSubtitleTrack === -1) {
      setLoadedCues(customSubtitles);
      return;
    }
    if (activeSubtitleTrack === null) {
      setLoadedCues([]);
      return;
    }
    const trackMeta = currentItem.subtitleTracks.find((s) => s.index === activeSubtitleTrack);
    const subUrl = buildSubtitleUrl(currentItem.id, activeSubtitleTrack, serverInfo);
    if (!subUrl) return;

    const controller = new AbortController();
    fetch(subUrl, { signal: controller.signal })
      .then((r) => (r.ok ? r.text() : ''))
      .then((text) => {
        if (controller.signal.aborted) return;
        setLoadedCues(text ? parseSubtitleAuto(text, trackMeta?.codec) : []);
      })
      .catch(() => {
        if (!controller.signal.aborted) setLoadedCues([]);
      });
    return () => controller.abort();
  }, [active, currentItem, activeSubtitleTrack, customSubtitles, serverInfo]);

  // Real-Time Ambient Glow (Ambilight) sampler (local-only state, zero global store writes)
  useEffect(() => {
    if (!active || !ambilightEnabled || !isPlaying) {
      if (!ambilightEnabled) {
        setLocalAmbilightRgb(null);
      }
      return;
    }

    if (!ambilightCanvasRef.current) {
      const c = document.createElement('canvas');
      c.width = 16;
      c.height = 9;
      ambilightCanvasRef.current = c;
    }
    const canvas = ambilightCanvasRef.current;
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    if (!ctx) return;

    let ema1 = [34, 160, 107];
    let ema2 = [26, 127, 142];
    let ema3 = [91, 147, 214];

    const timer = window.setInterval(() => {
      if (document.hidden) return;
      const video = videoRef.current;
      if (!video || video.readyState < 2 || video.paused) return;
      try {
        ctx.drawImage(video, 0, 0, 16, 9);
        const data = ctx.getImageData(0, 0, 16, 9).data;

        const avgRegion = (x0: number, x1: number, y0: number, y1: number) => {
          let r = 0, g = 0, b = 0, n = 0;
          for (let y = y0; y < y1; y++) {
            for (let x = x0; x < x1; x++) {
              const i = (y * 16 + x) * 4;
              r += data[i];
              g += data[i + 1];
              b += data[i + 2];
              n++;
            }
          }
          return n > 0 ? [r / n, g / n, b / n] : [34, 160, 107];
        };

        const left = avgRegion(0, 4, 0, 9);
        const top = avgRegion(4, 12, 0, 3);
        const right = avgRegion(12, 16, 0, 9);

        const blend = (prev: number[], next: number[]) =>
          prev.map((v, i) => v * 0.78 + Math.min(255, next[i] * 1.18) * 0.22);

        ema1 = blend(ema1, left);
        ema2 = blend(ema2, top);
        ema3 = blend(ema3, right);

        const toStr = (arr: number[]) =>
          `${Math.round(arr[0])} ${Math.round(arr[1])} ${Math.round(arr[2])}`;
        const triple: [string, string, string] = [toStr(ema1), toStr(ema2), toStr(ema3)];
        setLocalAmbilightRgb(triple);
      } catch {
        // Remote non-CORS stream may taint canvas
      }
    }, 320);

    return () => {
      window.clearInterval(timer);
    };
  }, [active, ambilightEnabled, isPlaying]);

  // Persist watch progress every 5s
  useEffect(() => {
    if (!active || !currentItem || currentItem.mediaType !== 'video') return;
    const persistNow = () => {
      const s = usePlayerStore.getState();
      if (s.currentItem?.id === currentItem.id && s.currentTime > 2) {
        const posMs = Math.floor(s.currentTime * 1000);
        const completed = s.duration > 0 && s.currentTime / s.duration >= 0.94;
        void tauriApi.updateResumeProgress(currentItem.id, posMs, completed);
        updateItemResumeLocally(currentItem.id, posMs, completed);
        syncItemResume(currentItem.id, posMs, completed);
      }
    };
    const id = window.setInterval(persistNow, 5000);
    return () => {
      window.clearInterval(id);
      persistNow();
    };
  }, [active, currentItem, updateItemResumeLocally, syncItemResume]);

  // Keep React `isFullscreen` in sync when OS/window exits fullscreen externally
  useEffect(() => {
    if (!active || !isTauriEnv()) return;
    let cancelled = false;
    const win = getCurrentWindow();
    const unlistenPromise = win.onResized(() => {
      void win.isFullscreen().then((fs) => {
        if (!cancelled) setIsFullscreen(fs);
      });
    });
    return () => {
      cancelled = true;
      void unlistenPromise.then((fn) => fn());
    };
  }, [active]);

  const toggleFullscreen = useCallback(() => {
    setIsFullscreen((prev) => {
      const next = !prev;
      tauriApi.windowControls.setFullscreen(next);
      return next;
    });
  }, []);

  const handleCloseCinema = useCallback(() => {
    setIsFullscreen((prev) => {
      if (prev) tauriApi.windowControls.setFullscreen(false);
      return false;
    });
    if (videoRef.current) {
      videoRef.current.pause();
    }
    setIsPlayingExternal(false);
    setLocalAmbilightRgb(null);
    setOpenMenu('none');
    setCinemaOpen(false);
  }, [setCinemaOpen, setIsPlayingExternal]);

  const handleCaptureScreenshot = useCallback(async () => {
    const video = videoRef.current;
    const item = usePlayerStore.getState().currentItem;
    if (!video || !item || video.videoWidth === 0) return;
    const tr = getTranslations(useUIStore.getState().language);
    try {
      const canvas = document.createElement('canvas');
      canvas.width = video.videoWidth;
      canvas.height = video.videoHeight;
      const ctx = canvas.getContext('2d');
      if (!ctx) return;
      ctx.drawImage(video, 0, 0, canvas.width, canvas.height);
      const dataUrl = canvas.toDataURL('image/png');
      const savedPath = await tauriApi.saveVideoScreenshot(dataUrl, item.title);
      showToast(`${tr.cinema.screenshotSaved}: ${savedPath}`, 'success');
    } catch (err) {
      showToast(`${tr.cinema.screenshotFailed}: ${String(err)}`, 'error');
    }
  }, [showToast]);

  // Cinema keyboard shortcuts — properly scoped dependencies + modifier key guards
  useEffect(() => {
    if (!active) return;
    const onKey = (e: KeyboardEvent) => {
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
      // Do not intercept Escape when a modal is open above Cinema
      const ui = useUIStore.getState();
      if (ui.commandPaletteOpen || ui.sleepTimerOpen) return;

      const p = usePlayerStore.getState();
      const tr = getTranslations(ui.language);

      if (e.key === 'f' || e.key === 'F') {
        e.preventDefault();
        toggleFullscreen();
      } else if (e.key === 'Escape') {
        e.preventDefault();
        if (openMenuRef.current !== 'none') {
          setOpenMenu('none');
        } else if (isFullscreen) {
          toggleFullscreen();
        } else {
          handleCloseCinema();
        }
      } else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
        e.preventDefault();
        const step = e.key === 'ArrowUp' ? 0.05 : -0.05;
        const base = p.muted ? 0 : p.volume;
        const nextVol = Math.round(Math.max(0, Math.min(2, base + step)) * 100) / 100;
        setVolume(nextVol);
        wakeHud();
        showToast(`${tr.player.volumeTooltip}: ${Math.round(nextVol * 100)}%`, 'info');
      } else if (e.key === 'g' || e.key === 'G') {
        const nextDelay = p.subtitleStyle.delayMs - 100;
        updateSubtitleStyle({ delayMs: nextDelay });
        showToast(`${tr.cinema.subtitles}: ${nextDelay >= 0 ? `+${nextDelay}` : nextDelay} ms`, 'info');
      } else if (e.key === 'h' || e.key === 'H') {
        const nextDelay = p.subtitleStyle.delayMs + 100;
        updateSubtitleStyle({ delayMs: nextDelay });
        showToast(`${tr.cinema.subtitles}: ${nextDelay >= 0 ? `+${nextDelay}` : nextDelay} ms`, 'info');
      } else if (e.key === 'j' || e.key === 'J') {
        const nextDelay = Math.max(0, p.videoAudioDelayMs - 100);
        setVideoAudioDelayMs(nextDelay);
        showToast(`${tr.cinema.audioDelayToast}: +${nextDelay} ms`, 'info');
      } else if (e.key === 'k' || e.key === 'K') {
        const nextDelay = Math.min(3000, p.videoAudioDelayMs + 100);
        setVideoAudioDelayMs(nextDelay);
        showToast(`${tr.cinema.audioDelayToast}: +${nextDelay} ms`, 'info');
      } else if ((e.key === 'a' || e.key === 'A') && p.currentItem && p.currentItem.audioTracks.length > 1) {
        const nextIdx = (p.activeAudioTrack + 1) % p.currentItem.audioTracks.length;
        handleSwitchAudioTrack(nextIdx);
      } else if (e.key === 's' || e.key === 'S') {
        void handleCaptureScreenshot();
      } else if ((e.key === '.' || e.key === ',') && videoRef.current) {
        if (isTranscoded) {
          showToast(tr.cinema.frameStepTranscodeHint, 'info');
          return;
        }
        videoRef.current.pause();
        setIsPlayingExternal(false);
        const delta = e.key === '.' ? 1 / 24 : -1 / 24;
        performVideoSeek(Math.max(0, p.currentTime + delta));
      } else if (e.key === 'ArrowRight') {
        e.preventDefault();
        performVideoSeek(p.currentTime + (e.shiftKey ? 30 : 10));
      } else if (e.key === 'ArrowLeft') {
        e.preventDefault();
        performVideoSeek(Math.max(0, p.currentTime - (e.shiftKey ? 30 : 10)));
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [
    active,
    isFullscreen,
    isTranscoded,
    toggleFullscreen,
    handleCloseCinema,
    updateSubtitleStyle,
    setVideoAudioDelayMs,
    handleSwitchAudioTrack,
    handleCaptureScreenshot,
    setIsPlayingExternal,
    setVolume,
    wakeHud,
    performVideoSeek,
    showToast,
  ]);

  const handleLoadExternalSubtitle = async () => {
    const file = await tauriApi.pickSubtitleFile();
    if (!file) return;
    try {
      const raw = await tauriApi.readTextFile(file);
      const ext = file.split('.').pop();
      const cues = parseSubtitleAuto(raw, ext);
      const label = file.split(/[\\/]/).pop() || 'External Sub';
      setCustomSubtitles(cues, label);
      setOpenMenu('none');
      showToast(`${t.cinema.subtitleLoaded} "${label}" (${cues.length} ${t.cinema.subtitleLines})`, 'success');
    } catch (e) {
      showToast(String(e), 'error');
    }
  };

  const handleTogglePiP = async () => {
    const video = videoRef.current;
    if (!video) return;
    try {
      if (document.pictureInPictureElement) {
        await document.exitPictureInPicture();
      } else if (document.pictureInPictureEnabled) {
        await video.requestPictureInPicture();
      }
    } catch {
      void tauriApi.toggleMiniPlayer();
    }
  };

  const handleVideoSurfaceClick = () => {
    setOpenMenu('none');
    if (clickTimerRef.current !== null) {
      window.clearTimeout(clickTimerRef.current);
      clickTimerRef.current = null;
      return;
    }
    clickTimerRef.current = window.setTimeout(() => {
      clickTimerRef.current = null;
      setIsPlayingExternal(!usePlayerStore.getState().isPlaying);
    }, 210);
  };

  const handleVideoSurfaceDoubleClick = () => {
    if (clickTimerRef.current !== null) {
      window.clearTimeout(clickTimerRef.current);
      clickTimerRef.current = null;
    }
    toggleFullscreen();
  };

  const handleVideoEnded = () => {
    const p = usePlayerStore.getState();
    // Explicitly mark finished episode/movie completed BEFORE advancing to next episode/queue item
    if (currentItem && currentItem.mediaType === 'video') {
      const doneMs = Math.max(currentItem.durationMs || 0, Math.floor(p.duration * 1000));
      void tauriApi.updateResumeProgress(currentItem.id, doneMs, true);
      updateItemResumeLocally(currentItem.id, doneMs, true);
      syncItemResume(currentItem.id, doneMs, true);
    }
    if (p.sleepTimer.active && p.sleepTimer.mode === 'end_of_track') {
      void playNext(false);
      return;
    }
    if (p.repeat === 'one' && currentItem) {
      performVideoSeek(0);
      setIsPlayingExternal(true);
      return;
    }
    if (nextEpisode && !nextEpDismissed) {
      void playMedia(nextEpisode);
      return;
    }
    if (p.queue.length > 1) {
      void playNext(false);
    } else {
      setIsPlayingExternal(false);
    }
  };

  const displayedTime = scrubSec !== null ? scrubSec : currentTime;

  const activeCues = useMemo(
    () => getActiveSubtitleCues(loadedCues, displayedTime, subtitleStyle.delayMs),
    [loadedCues, displayedTime, subtitleStyle.delayMs],
  );

  const remainingSec = duration > 0 ? Math.max(0, Math.ceil(duration - currentTime)) : 999;
  const showNextEpisodeCard =
    Boolean(nextEpisode) && !nextEpDismissed && duration > 30 && remainingSec <= 15 && remainingSec > 0;

  const videoAspectClass =
    aspectRatio === 'cover'
      ? 'h-full w-full object-cover'
      : aspectRatio === '16:9'
        ? 'aspect-video max-h-full max-w-full object-fill'
        : aspectRatio === '21:9'
          ? 'aspect-[21/9] max-h-full max-w-full object-fill'
          : aspectRatio === '4:3'
            ? 'aspect-[4/3] max-h-full max-w-full object-fill'
            : 'h-full w-full object-contain';

  const resBadge = formatResolution(currentItem?.videoWidth, currentItem?.videoHeight);

  const hoverThumbStyle = useMemo(() => {
    if (!hoverInfo || !storyboard) return null;
    const frameIdx = Math.min(
      storyboard.totalFrames - 1,
      Math.max(0, Math.floor(hoverInfo.sec / storyboard.intervalSec)),
    );
    const col = frameIdx % storyboard.columns;
    const row = Math.floor(frameIdx / storyboard.columns);
    return {
      width: `${storyboard.frameWidth}px`,
      height: `${storyboard.frameHeight}px`,
      backgroundImage: `url(${storyboard.spriteUrl})`,
      backgroundPosition: `-${col * storyboard.frameWidth}px -${row * storyboard.frameHeight}px`,
      backgroundSize: `${storyboard.columns * storyboard.frameWidth}px ${storyboard.rows * storyboard.frameHeight}px`,
    };
  }, [hoverInfo, storyboard]);

  const commitScrub = () => {
    if (scrubSec !== null) {
      const target = scrubSec;
      setScrubSec(null);
      performVideoSeek(target);
    }
  };

  return (
    <AnimatePresence>
      {active && currentItem && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          onMouseMove={wakeHud}
          onWheel={(e) => {
            if (openMenuRef.current !== 'none') return;
            const step = e.deltaY < 0 ? 0.05 : -0.05;
            const p = usePlayerStore.getState();
            const base = p.muted ? 0 : p.volume;
            const nextVol = Math.round(Math.max(0, Math.min(2, base + step)) * 100) / 100;
            setVolume(nextVol);
            wakeHud();
          }}
          className={`fixed inset-x-0 bottom-0 z-40 flex flex-col items-center justify-center overflow-hidden bg-[#09090b] ${
            isFullscreen ? 'top-0' : 'top-11'
          } ${hudVisible ? 'cursor-default' : 'cursor-none'}`}
        >
          {/* Subtle Ambient Glow Cinema Halo */}
          {ambilightEnabled && (
            <div
              className="pointer-events-none absolute inset-6 rounded-[36px] opacity-40 blur-[95px] transition-all duration-500"
              style={{
                background: localAmbilightRgb
                  ? `radial-gradient(circle at 20% 50%, rgb(${localAmbilightRgb[0]} / 0.55), transparent 55%),
                     radial-gradient(circle at 50% 18%, rgb(${localAmbilightRgb[1]} / 0.45), transparent 55%),
                     radial-gradient(circle at 82% 50%, rgb(${localAmbilightRgb[2]} / 0.55), transparent 55%)`
                  : 'none',
              }}
            />
          )}

          {/* Video Surface */}
          <div
            onClick={handleVideoSurfaceClick}
            onDoubleClick={handleVideoSurfaceDoubleClick}
            className="relative z-10 flex h-full w-full items-center justify-center p-2 sm:p-5"
          >
            <video
              key={videoElKey}
              ref={videoRef}
              crossOrigin="anonymous"
              playsInline
              onTimeUpdate={(e) => {
                if (scrubSec !== null || switchingSourceRef.current) return;
                const v = e.currentTarget;
                const realTime = transcodeOffsetRef.current + (v.currentTime || 0);
                const realDur =
                  currentItem.durationMs > 0
                    ? currentItem.durationMs / 1000
                    : Number.isFinite(v.duration)
                      ? v.duration
                      : 0;
                setProgressExternal(realTime, realDur);
              }}
              onError={() => {
                // Ignore empty-src reset errors during cleanup
                if (!videoRef.current?.getAttribute('src')) return;
                // Seamless one-shot fallback: if native Direct Play fails on an exotic container/profile,
                // transparently retry once using Keyframe-Exact FFmpeg Smart Remux/Transcode when available.
                if (
                  !isTranscoded &&
                  !directFallbackTriedRef.current &&
                  currentItem.mediaType === 'video' &&
                  currentItem.filePath &&
                  serverInfo?.ffmpegAvailable
                ) {
                  directFallbackTriedRef.current = true;
                  forceTranscodeRef.current = true;
                  const resumeAt = usePlayerStore.getState().currentTime;
                  loadVideoSource(resumeAt, activeAudioTrack, { forceTranscode: true });
                  return;
                }
                switchingSourceRef.current = false;
                const msg =
                  !serverInfo?.ffmpegAvailable && currentItem.mediaType === 'video'
                    ? t.cinema.ffmpegNeededForCodec
                    : t.cinema.videoLoadError;
                showToast(msg, 'error');
                setIsPlayingExternal(false);
              }}
              onEnded={handleVideoEnded}
              className={`${videoAspectClass} rounded-2xl shadow-[0_24px_90px_rgba(0,0,0,0.85)]`}
            />

            {/* Pro Custom Frosted Glass Subtitle Overlay */}
            {activeCues.length > 0 && (
              <div
                className="pointer-events-none absolute inset-x-8 z-20 flex flex-col items-center gap-1 text-center"
                style={{ bottom: `${subtitleStyle.bottomOffset + (hudVisible ? 90 : 0)}px` }}
              >
                {activeCues.map((cue) => (
                  <div
                    key={cue.id}
                    className="max-w-4xl whitespace-pre-line rounded-xl px-4 py-1.5 leading-snug backdrop-blur-md transition-all"
                    style={{
                      fontFamily: subtitleStyle.fontFamily,
                      fontSize: `${subtitleStyle.fontSize}px`,
                      color: subtitleStyle.color,
                      backgroundColor: `rgba(14, 17, 17, ${subtitleStyle.bgOpacity})`,
                      textShadow:
                        subtitleStyle.edgeStyle === 'outline'
                          ? '-1.5px -1.5px 0 #000, 1.5px -1.5px 0 #000, -1.5px 1.5px 0 #000, 1.5px 1.5px 0 #000'
                          : subtitleStyle.edgeStyle === 'shadow'
                            ? '0 2px 10px rgba(0,0,0,0.95)'
                            : 'none',
                    }}
                  >
                    {cue.text}
                  </div>
                ))}
              </div>
            )}

            {/* Next Episode Auto-Countdown Overlay */}
            {showNextEpisodeCard && nextEpisode && (
              <div
                onClick={(e) => e.stopPropagation()}
                className="cinema-panel absolute right-8 bottom-28 z-30 w-80 rounded-2xl p-4"
              >
                <div className="text-[11px] font-semibold tracking-wider text-emerald-300 uppercase">
                  {t.cinema.nextEpisodeIn} {remainingSec}s
                </div>
                <div className="mt-1 truncate text-sm font-bold text-white">
                  {nextEpisode.title}
                </div>
                <div className="mt-3 flex items-center gap-2">
                  <button
                    onClick={() => void playMedia(nextEpisode)}
                    className="cinema-btn-primary flex-1 rounded-xl py-2 text-xs"
                  >
                    {t.cinema.playNextNow}
                  </button>
                  <button
                    onClick={() => setNextEpDismissed(true)}
                    className="cinema-pill rounded-xl px-3 py-2 text-xs text-slate-300"
                  >
                    {t.cinema.cancel}
                  </button>
                </div>
              </div>
            )}
          </div>

          {/* TOP CINEMA HUD */}
          <div
            onClick={(e) => e.stopPropagation()}
            className={`absolute inset-x-0 top-0 z-30 flex items-center justify-between bg-gradient-to-b from-black/80 via-black/40 to-transparent px-6 py-4 transition-opacity duration-300 ${
              hudVisible ? 'opacity-100' : 'pointer-events-none opacity-0'
            }`}
          >
            <div className="flex min-w-0 items-center gap-3">
              <button
                onClick={handleCloseCinema}
                className="cinema-pill flex h-9 w-9 items-center justify-center rounded-xl text-white"
              >
                <ArrowLeft size={17} />
              </button>
              <div className="min-w-0">
                <h2 className="font-display truncate text-base font-bold text-white">
                  {currentItem.title}
                </h2>
                <div className="mt-0.5 flex flex-wrap items-center gap-1.5 text-[11px] text-slate-300">
                  {resBadge && (
                    <span className="rounded bg-white/12 px-1.5 py-0.5 font-mono-num text-[10px] font-semibold text-white">
                      {resBadge}
                    </span>
                  )}
                  {currentItem.videoCodec && (
                    <span className="font-mono-num uppercase text-slate-300">
                      {currentItem.videoCodec}
                    </span>
                  )}
                  <span
                    className={`rounded-full px-2 py-0.5 text-[10px] font-medium ${
                      !isTranscoded
                        ? 'bg-emerald-500/20 text-emerald-200'
                        : isFastRemux
                          ? 'bg-teal-500/20 text-teal-200'
                          : 'bg-amber-400/20 text-amber-200'
                    }`}
                  >
                    {!isTranscoded
                      ? t.cinema.directPlayBadge
                      : isFastRemux
                        ? t.cinema.fastRemuxBadge
                        : t.cinema.transcodingBadge}
                  </span>
                </div>
              </div>
            </div>

            <div className="flex items-center gap-1.5">
              <button
                onClick={() => setAmbilightEnabled(!ambilightEnabled)}
                title={t.cinema.ambilight}
                className={`cinema-pill flex items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs ${
                  ambilightEnabled ? 'border-emerald-400/45 text-emerald-200' : 'text-slate-300'
                }`}
              >
                <Sparkles size={14} />
                <span className="hidden md:inline">{t.cinema.ambilightShort}</span>
              </button>
              <button
                onClick={() => void handleCaptureScreenshot()}
                title={t.cinema.screenshot}
                className="cinema-pill flex h-9 w-9 items-center justify-center rounded-xl text-slate-200 hover:text-white"
              >
                <Camera size={15} />
              </button>
              <button
                onClick={() => setEqOpen(true)}
                title={t.player.equalizer}
                className="cinema-pill flex h-9 w-9 items-center justify-center rounded-xl text-slate-200 hover:text-white"
              >
                <Sliders size={15} />
              </button>
              <button
                onClick={() => void handleTogglePiP()}
                title="Picture-in-Picture"
                className="cinema-pill flex h-9 w-9 items-center justify-center rounded-xl text-slate-200 hover:text-white"
              >
                <PictureInPicture2 size={15} />
              </button>
              <button
                onClick={toggleFullscreen}
                title={t.cinema.fullscreenTitle}
                className="cinema-pill flex h-9 w-9 items-center justify-center rounded-xl text-slate-200 hover:text-white"
              >
                {isFullscreen ? <Minimize size={15} /> : <Maximize size={15} />}
              </button>
            </div>
          </div>

          {/* BOTTOM CINEMA HUD */}
          <div
            onClick={(e) => e.stopPropagation()}
            className={`absolute inset-x-0 bottom-0 z-30 px-5 pb-4 pt-12 transition-opacity duration-300 ${
              hudVisible ? 'opacity-100' : 'pointer-events-none opacity-0'
            }`}
            style={{
              background:
                'linear-gradient(0deg, rgba(9,9,11,0.92) 0%, rgba(9,9,11,0.5) 65%, transparent 100%)',
            }}
          >
            <div className="cinema-panel relative mx-auto max-w-6xl rounded-2xl px-4 py-3">
              {/* Timeline with Hover Storyboard Preview & Commit-on-Release Scrubbing */}
              <div
                className="relative mb-2.5 flex items-center gap-3"
                onMouseMove={(e) => {
                  const rect = e.currentTarget.getBoundingClientRect();
                  const barStart = 52;
                  const barEnd = rect.width - 52;
                  const rel = Math.max(0, Math.min(1, (e.clientX - rect.left - barStart) / Math.max(1, barEnd - barStart)));
                  if (duration > 0) {
                    setHoverInfo({ sec: rel * duration, xPct: rel * 100 });
                  }
                }}
                onMouseLeave={() => setHoverInfo(null)}
              >
                {hoverInfo && duration > 0 && (
                  <div
                    className="cinema-panel pointer-events-none absolute -top-[126px] z-40 -translate-x-1/2 overflow-hidden rounded-xl p-1 text-center"
                    style={{ left: `calc(52px + (100% - 104px) * ${hoverInfo.xPct / 100})` }}
                  >
                    {hoverThumbStyle ? (
                      <div className="rounded-lg bg-black" style={hoverThumbStyle} />
                    ) : (
                      <div className="flex h-[56px] w-[110px] items-center justify-center rounded-lg bg-slate-900/90 text-xs text-slate-400">
                        {t.cinema.preview}
                      </div>
                    )}
                    <div className="font-mono-num mt-1 text-[11px] font-semibold text-white">
                      {formatTime(hoverInfo.sec)}
                    </div>
                  </div>
                )}

                <span className="font-mono-num w-11 text-right text-xs text-slate-200">
                  {formatTime(displayedTime)}
                </span>
                <div className="relative flex flex-1 items-center">
                  <div className="pointer-events-none absolute inset-x-0 h-[5px] overflow-hidden rounded-full bg-white/15">
                    <div
                      className="h-full rounded-full bg-emerald-400"
                      style={{
                        width: `${duration > 0 ? Math.min(100, (displayedTime / duration) * 100) : 0}%`,
                      }}
                    />
                    {abLoop.a !== null && duration > 0 && (
                      <div
                        className="absolute top-0 bottom-0 bg-amber-400/80"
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
                    step={0.25}
                    value={Math.min(duration || 1, displayedTime)}
                    onChange={(e) => {
                      const val = parseFloat(e.target.value);
                      if (isTranscoded) {
                        setScrubSec(val);
                      } else {
                        performVideoSeek(val);
                      }
                    }}
                    onPointerUp={commitScrub}
                    onMouseUp={commitScrub}
                    onKeyUp={commitScrub}
                    className="studio-slider relative z-10 w-full"
                  />
                </div>
                <span className="font-mono-num w-11 text-xs text-slate-400">
                  {duration > 0 ? formatTime(duration) : 'LIVE'}
                </span>
              </div>

              {/* Cinema Controls Row */}
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div className="flex items-center gap-2">
                  <button
                    onClick={() => performVideoSeek(Math.max(0, currentTime - 10))}
                    className="rounded-lg p-1.5 text-slate-300 hover:bg-white/10 hover:text-white"
                    title="-10s"
                  >
                    <Rewind size={17} />
                  </button>
                  <button
                    onClick={() => setIsPlayingExternal(!isPlaying)}
                    className="cinema-btn-primary flex h-9 w-9 items-center justify-center rounded-full"
                    title={t.player.playPauseTooltip}
                  >
                    {isPlaying ? (
                      <Pause size={17} fill="currentColor" />
                    ) : (
                      <Play size={17} fill="currentColor" className="ml-0.5" />
                    )}
                  </button>
                  <button
                    onClick={() => performVideoSeek(currentTime + 10)}
                    className="rounded-lg p-1.5 text-slate-300 hover:bg-white/10 hover:text-white"
                    title="+10s"
                  >
                    <FastForward size={17} />
                  </button>

                  <div className="ml-2 flex items-center gap-1.5">
                    <button
                      onClick={toggleMute}
                      title={t.player.muteTooltip}
                      className="rounded-lg p-1.5 text-slate-300 hover:bg-white/10 hover:text-white"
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
                      className="studio-slider w-20"
                    />
                    <span
                      className={`font-mono-num text-[11px] ${
                        volume > 1.05 ? 'font-semibold text-amber-300' : 'text-slate-400'
                      }`}
                    >
                      {Math.round((muted ? 0 : volume) * 100)}%
                    </span>
                  </div>
                </div>

                {/* Right Cinema Pro Popovers */}
                <div className="relative flex flex-wrap items-center gap-1.5 text-xs">
                  {/* A-B Loop */}
                  <div className="cinema-pill flex items-center gap-1 rounded-xl px-2 py-1">
                    <Repeat size={13} className={abLoop.b ? 'text-amber-300' : 'text-slate-400'} />
                    <button
                      onClick={() => setAbLoopPoint('a')}
                      title={t.cinema.setA}
                      className={`rounded px-1.5 py-0.5 text-[11px] ${
                        abLoop.a !== null ? 'bg-amber-400/25 text-amber-200' : 'text-slate-300 hover:text-white'
                      }`}
                    >
                      A
                    </button>
                    <button
                      onClick={() => setAbLoopPoint('b')}
                      title={t.cinema.setB}
                      className={`rounded px-1.5 py-0.5 text-[11px] ${
                        abLoop.b !== null ? 'bg-amber-400/25 text-amber-200' : 'text-slate-300 hover:text-white'
                      }`}
                    >
                      B
                    </button>
                    {(abLoop.a !== null || abLoop.b !== null) && (
                      <button
                        onClick={() => setAbLoopPoint('clear')}
                        title={t.cinema.clearAB}
                        className="px-1 text-[10px] text-rose-300 hover:text-rose-200"
                      >
                        ✕
                      </button>
                    )}
                  </div>

                  {/* Speed */}
                  <button
                    onClick={() => setOpenMenu(openMenu === 'speed' ? 'none' : 'speed')}
                    title={t.cinema.speed}
                    className="cinema-pill font-mono-num flex items-center gap-1 rounded-xl px-2.5 py-1.5 text-slate-200"
                  >
                    <Gauge size={13} />
                    {playbackRate}x
                  </button>

                  {/* Aspect */}
                  <button
                    onClick={() => setOpenMenu(openMenu === 'aspect' ? 'none' : 'aspect')}
                    title={t.cinema.aspect}
                    className="cinema-pill flex items-center gap-1 rounded-xl px-2.5 py-1.5 text-slate-200"
                  >
                    <Ratio size={13} />
                    {aspectRatio}
                  </button>

                  {/* Audio & Dubbing Track Switcher + A/V Sync */}
                  <button
                    onClick={() => setOpenMenu(openMenu === 'audio' ? 'none' : 'audio')}
                    className={`cinema-pill flex items-center gap-1.5 rounded-xl px-2.5 py-1.5 ${
                      currentItem.audioTracks.length > 1 || videoAudioDelayMs > 0
                        ? 'border-emerald-400/45 text-emerald-200'
                        : 'text-slate-200'
                    }`}
                    title={t.cinema.audioTrackHint}
                  >
                    <Languages size={13} />
                    <span className="max-w-[130px] truncate">
                      {currentItem.audioTracks.length > 0
                        ? formatAudioTrackLabel(
                            currentItem.audioTracks.find((tr) => tr.index === activeAudioTrack) ??
                              currentItem.audioTracks[0],
                            language,
                          )
                        : t.cinema.audioTrack}
                    </span>
                    {currentItem.audioTracks.length > 1 && (
                      <span className="font-mono-num rounded bg-emerald-500/20 px-1.5 py-0.5 text-[10px] font-bold text-emerald-200">
                        {activeAudioTrack + 1}/{currentItem.audioTracks.length}
                      </span>
                    )}
                  </button>

                  {/* Subtitle Menu */}
                  <button
                    onClick={() => setOpenMenu(openMenu === 'sub' ? 'none' : 'sub')}
                    className={`cinema-pill flex items-center gap-1.5 rounded-xl px-2.5 py-1.5 ${
                      activeSubtitleTrack !== null ? 'border-emerald-400/45 text-emerald-200' : 'text-slate-200'
                    }`}
                  >
                    <Subtitles size={14} />
                    {t.cinema.subtitles}
                  </button>

                  {/* POPOVER: Speed */}
                  {openMenu === 'speed' && (
                    <div className="cinema-panel absolute right-24 bottom-12 z-40 grid w-44 grid-cols-3 gap-1 rounded-2xl p-2">
                      {SPEEDS.map((sp) => (
                        <button
                          key={sp}
                          onClick={() => {
                            setPlaybackRate(sp);
                            setOpenMenu('none');
                          }}
                          className={`font-mono-num rounded-lg py-1.5 text-xs ${
                            playbackRate === sp
                              ? 'cinema-active text-white'
                              : 'text-slate-300 hover:bg-white/10'
                          }`}
                        >
                          {sp}x
                        </button>
                      ))}
                    </div>
                  )}

                  {/* POPOVER: Aspect Ratio */}
                  {openMenu === 'aspect' && (
                    <div className="cinema-panel absolute right-16 bottom-12 z-40 w-36 space-y-1 rounded-2xl p-2">
                      {ASPECTS.map((a) => (
                        <button
                          key={a.id}
                          onClick={() => {
                            setAspectRatio(a.id);
                            setOpenMenu('none');
                          }}
                          className={`block w-full rounded-lg px-3 py-1.5 text-left text-xs ${
                            aspectRatio === a.id
                              ? 'cinema-active text-white'
                              : 'text-slate-300 hover:bg-white/10'
                          }`}
                        >
                          {a.labelKey ? t.cinema[a.labelKey] : a.fixed}
                        </button>
                      ))}
                    </div>
                  )}

                  {/* POPOVER: Audio / Dubbing Tracks & A/V Sync Controls */}
                  {openMenu === 'audio' && (
                    <div className="cinema-panel absolute right-10 bottom-12 z-40 w-80 space-y-3 rounded-2xl p-4">
                      <div className="flex items-center justify-between gap-2">
                        <span className="flex items-center gap-1.5 text-xs font-semibold text-white">
                          <Languages size={14} className="text-[rgb(var(--aurora-1))]" />
                          {t.cinema.audioTrackTitle}
                        </span>
                        {currentItem.mediaType === 'video' && (
                          <button
                            onClick={() => void handleRefreshTracks(false)}
                            disabled={refreshingTracks}
                            className="cinema-pill flex items-center gap-1 rounded-lg px-2 py-1 text-[10px] text-emerald-200 disabled:opacity-50"
                            title={t.cinema.rescanTracksTooltip}
                          >
                            <RefreshCw size={11} className={refreshingTracks ? 'animate-spin' : ''} />
                            {t.cinema.rescanTracks}
                          </button>
                        )}
                      </div>

                      <div className="max-h-44 space-y-1 overflow-y-auto">
                        {currentItem.audioTracks.length > 0 ? (
                          currentItem.audioTracks.map((tr) => {
                            const selected = activeAudioTrack === tr.index;
                            const chLabel = formatChannelLayout(tr.channels);
                            return (
                              <button
                                key={tr.index}
                                onClick={() => handleSwitchAudioTrack(tr.index)}
                                className={`flex w-full items-center justify-between gap-2 rounded-xl px-3 py-2 text-left text-xs transition ${
                                  selected
                                    ? 'cinema-active text-white'
                                    : 'bg-white/[0.03] text-slate-200 hover:bg-white/10'
                                }`}
                              >
                                <span className="flex min-w-0 items-center gap-2">
                                  {selected ? (
                                    <Check size={13} className="shrink-0 text-[rgb(var(--aurora-1))]" />
                                  ) : (
                                    <span className="font-mono-num w-3.5 shrink-0 text-[10px] text-slate-500">
                                      {tr.index + 1}
                                    </span>
                                  )}
                                  <span className="truncate font-medium">
                                    {formatAudioTrackLabel(tr, language)}
                                  </span>
                                </span>
                                <span className="font-mono-num shrink-0 rounded bg-white/8 px-1.5 py-0.5 text-[10px] text-slate-300 uppercase">
                                  {tr.codec}
                                  {chLabel ? ` ${chLabel}` : ''}
                                </span>
                              </button>
                            );
                          })
                        ) : (
                          <div className="rounded-xl border border-white/8 bg-white/[0.03] px-3 py-2.5 text-[11px] text-slate-400">
                            {t.cinema.noAudioTracks}
                          </div>
                        )}
                      </div>

                      <div className="space-y-2 border-t border-white/10 pt-3">
                        <div className="flex items-center justify-between text-[11px]">
                          <span className="font-medium text-slate-200">
                            {t.cinema.audioDelayLabel}
                          </span>
                          <span className="font-mono-num font-semibold text-emerald-200">
                            +{videoAudioDelayMs} ms
                          </span>
                        </div>
                        <input
                          type="range"
                          min={0}
                          max={3000}
                          step={50}
                          value={videoAudioDelayMs}
                          onChange={(e) => setVideoAudioDelayMs(parseInt(e.target.value, 10))}
                          className="studio-slider w-full"
                        />
                        <div className="flex items-center justify-between gap-1.5 text-[10px]">
                          <button
                            onClick={() => setVideoAudioDelayMs(Math.max(0, videoAudioDelayMs - 100))}
                            className="cinema-pill flex-1 rounded-lg py-1 text-slate-200"
                          >
                            -100ms
                          </button>
                          <button
                            onClick={() => setVideoAudioDelayMs(0)}
                            className="cinema-pill flex-1 rounded-lg py-1 text-slate-300"
                          >
                            0ms
                          </button>
                          <button
                            onClick={() => setVideoAudioDelayMs(Math.min(3000, videoAudioDelayMs + 100))}
                            className="cinema-pill flex-1 rounded-lg py-1 text-slate-200"
                          >
                            +100ms
                          </button>
                        </div>
                      </div>

                      <div className="flex items-center justify-between gap-2 border-t border-white/10 pt-2.5 text-[11px]">
                        <span className="text-slate-300">
                          {needsWebAudioDsp ? (
                            <span className="text-amber-200">{t.cinema.cinemaDspActive}</span>
                          ) : (
                            <span className="text-emerald-300">{t.cinema.nativeSyncActive}</span>
                          )}
                        </span>
                        {needsWebAudioDsp ? (
                          <button
                            onClick={handleResetToNativeSync}
                            className="cinema-pill rounded-lg px-2 py-1 text-[10px] text-emerald-200"
                          >
                            {t.cinema.resetToNative}
                          </button>
                        ) : (
                          <button
                            onClick={() => setCinemaDspEnabled(true)}
                            className="cinema-pill rounded-lg px-2 py-1 text-[10px] text-slate-300"
                          >
                            {t.cinema.enableCinemaEq}
                          </button>
                        )}
                      </div>
                    </div>
                  )}

                  {/* POPOVER: Pro Subtitles Track + Style Customizer */}
                  {openMenu === 'sub' && (
                    <div className="cinema-panel absolute right-0 bottom-12 z-40 w-80 space-y-3 rounded-2xl p-4">
                      <div className="flex items-center justify-between">
                        <span className="flex items-center gap-1.5 text-xs font-semibold text-white">
                          <Captions size={14} className="text-[rgb(var(--aurora-1))]" />
                          {t.cinema.subtitles}
                        </span>
                        <button
                          onClick={() => void handleLoadExternalSubtitle()}
                          className="cinema-pill flex items-center gap-1 rounded-lg px-2.5 py-1 text-[11px] text-emerald-200"
                        >
                          <Upload size={11} />
                          {t.cinema.loadSubFile}
                        </button>
                      </div>

                      <div className="max-h-32 space-y-1 overflow-y-auto">
                        <button
                          onClick={() => setActiveSubtitleTrack(null)}
                          className={`block w-full rounded-lg px-2.5 py-1.5 text-left text-xs ${
                            activeSubtitleTrack === null
                              ? 'cinema-active text-white'
                              : 'text-slate-300 hover:bg-white/10'
                          }`}
                        >
                          {t.cinema.subOff}
                        </button>
                        {customSubtitleLabel && (
                          <button
                            onClick={() => setActiveSubtitleTrack(-1)}
                            className={`block w-full truncate rounded-lg px-2.5 py-1.5 text-left text-xs ${
                              activeSubtitleTrack === -1
                                ? 'cinema-active text-white'
                                : 'text-slate-300 hover:bg-white/10'
                            }`}
                          >
                            ★ {customSubtitleLabel}
                          </button>
                        )}
                        {currentItem.subtitleTracks.map((sub) => (
                          <button
                            key={sub.index}
                            onClick={() => setActiveSubtitleTrack(sub.index)}
                            className={`flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-xs ${
                              activeSubtitleTrack === sub.index
                                ? 'cinema-active text-white'
                                : 'text-slate-300 hover:bg-white/10'
                            }`}
                          >
                            <span className="truncate">
                              {sub.title ||
                                sub.language?.toUpperCase() ||
                                `${t.cinema.subtitleTrackFallback} #${sub.index + 1}`}
                            </span>
                            <span className="font-mono-num text-[10px] text-slate-400 uppercase">
                              {sub.codec}
                            </span>
                          </button>
                        ))}
                      </div>

                      <div className="space-y-2.5 border-t border-white/10 pt-3">
                        <div className="flex items-center justify-between text-[11px]">
                          <span className="text-slate-300">{t.cinema.subSize}</span>
                          <span className="font-mono-num text-emerald-200">{subtitleStyle.fontSize}px</span>
                        </div>
                        <input
                          type="range"
                          min={16}
                          max={48}
                          value={subtitleStyle.fontSize}
                          onChange={(e) =>
                            updateSubtitleStyle({ fontSize: parseInt(e.target.value, 10) })
                          }
                          className="studio-slider w-full"
                        />

                        <div className="flex items-center justify-between text-[11px]">
                          <span className="text-slate-300">{t.cinema.subDelay}</span>
                          <span className="font-mono-num text-emerald-200">
                            {subtitleStyle.delayMs >= 0 ? `+${subtitleStyle.delayMs}ms` : `${subtitleStyle.delayMs}ms`}
                          </span>
                        </div>
                        <input
                          type="range"
                          min={-5000}
                          max={5000}
                          step={100}
                          value={subtitleStyle.delayMs}
                          onChange={(e) =>
                            updateSubtitleStyle({ delayMs: parseInt(e.target.value, 10) })
                          }
                          className="studio-slider w-full"
                        />

                        <div className="flex items-center justify-between text-[11px]">
                          <span className="text-slate-300">{t.cinema.subBg}</span>
                          <span className="font-mono-num text-emerald-200">
                            {Math.round(subtitleStyle.bgOpacity * 100)}%
                          </span>
                        </div>
                        <input
                          type="range"
                          min={0}
                          max={0.9}
                          step={0.05}
                          value={subtitleStyle.bgOpacity}
                          onChange={(e) =>
                            updateSubtitleStyle({ bgOpacity: parseFloat(e.target.value) })
                          }
                          className="studio-slider w-full"
                        />

                        <div className="flex items-center justify-between text-[11px]">
                          <span className="text-slate-300">{t.cinema.subPos}</span>
                          <span className="font-mono-num text-emerald-200">
                            {subtitleStyle.bottomOffset}px
                          </span>
                        </div>
                        <input
                          type="range"
                          min={20}
                          max={220}
                          step={4}
                          value={subtitleStyle.bottomOffset}
                          onChange={(e) =>
                            updateSubtitleStyle({ bottomOffset: parseInt(e.target.value, 10) })
                          }
                          className="studio-slider w-full"
                        />

                        <div className="flex items-center justify-between pt-0.5 text-[11px]">
                          <span className="text-slate-300">{t.cinema.subEdge}</span>
                          <div className="flex items-center gap-1">
                            {(
                              [
                                ['shadow', t.cinema.subEdgeShadow],
                                ['outline', t.cinema.subEdgeOutline],
                                ['none', t.cinema.subEdgeNone],
                              ] as const
                            ).map(([edge, label]) => (
                              <button
                                key={edge}
                                onClick={() => updateSubtitleStyle({ edgeStyle: edge })}
                                className={`rounded-md px-2 py-0.5 text-[10px] ${
                                  subtitleStyle.edgeStyle === edge
                                    ? 'cinema-active text-white'
                                    : 'bg-white/5 text-slate-300 hover:bg-white/10'
                                }`}
                              >
                                {label}
                              </button>
                            ))}
                          </div>
                        </div>

                        <div className="flex items-center justify-between pt-1">
                          <span className="text-[11px] text-slate-300">{t.cinema.subColor}</span>
                          <div className="flex items-center gap-1.5">
                            {['#ffffff', '#fde047', '#6ee7b7', '#fda4af'].map((col) => (
                              <button
                                key={col}
                                onClick={() => updateSubtitleStyle({ color: col })}
                                className={`h-5 w-5 rounded-full border ${
                                  subtitleStyle.color === col ? 'scale-110 border-white ring-2 ring-emerald-400' : 'border-white/25'
                                }`}
                                style={{ backgroundColor: col }}
                              />
                            ))}
                          </div>
                        </div>
                      </div>
                    </div>
                  )}
                </div>
              </div>
            </div>
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
