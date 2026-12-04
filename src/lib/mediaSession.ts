import type { MediaItem } from '@/types/media';

export function updateMediaSessionMetadata(
  item: MediaItem | null,
  artworkUrl: string | null,
) {
  if (typeof navigator === 'undefined' || !('mediaSession' in navigator)) return;
  if (!item) {
    navigator.mediaSession.metadata = null;
    return;
  }

  navigator.mediaSession.metadata = new MediaMetadata({
    title: item.title,
    artist: item.artist || item.seriesName || 'MinPlayer',
    album: item.album || (item.mediaType === 'video' ? 'Cinema Pro' : 'Aurora Library'),
    artwork: artworkUrl
      ? [{ src: artworkUrl, sizes: '512x512', type: 'image/jpeg' }]
      : [],
  });
}

export function updateMediaSessionPlaybackState(
  isPlaying: boolean,
  positionSec: number,
  durationSec: number,
  playbackRate = 1,
) {
  if (typeof navigator === 'undefined' || !('mediaSession' in navigator)) return;
  navigator.mediaSession.playbackState = isPlaying ? 'playing' : 'paused';
  if (
    typeof navigator.mediaSession.setPositionState === 'function' &&
    Number.isFinite(durationSec) &&
    durationSec > 0
  ) {
    try {
      navigator.mediaSession.setPositionState({
        duration: durationSec,
        playbackRate,
        position: Math.min(durationSec, Math.max(0, positionSec)),
      });
    } catch {
      // Ignore transient seek state mismatches
    }
  }
}

export function bindMediaSessionHandlers(handlers: {
  onPlay: () => void;
  onPause: () => void;
  onNext: () => void;
  onPrev: () => void;
  onSeekTo: (timeSec: number) => void;
}) {
  if (typeof navigator === 'undefined' || !('mediaSession' in navigator)) return;
  const ms = navigator.mediaSession;
  try {
    ms.setActionHandler('play', handlers.onPlay);
    ms.setActionHandler('pause', handlers.onPause);
    ms.setActionHandler('nexttrack', handlers.onNext);
    ms.setActionHandler('previoustrack', handlers.onPrev);
    ms.setActionHandler('seekto', (details) => {
      if (details.seekTime !== undefined) handlers.onSeekTo(details.seekTime);
    });
  } catch {
    // Some WebViews restrict certain handlers
  }
}
