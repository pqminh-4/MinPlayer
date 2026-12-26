import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { MediaItem } from '@/types/media';
import { usePlayerStore } from '../usePlayerStore';

function makeTrack(id: string, title = id): MediaItem {
  return {
    id,
    mediaType: 'audio',
    title,
    durationMs: 180_000,
    fileSize: 4_000_000,
    audioTracks: [],
    subtitleTracks: [],
    resumePositionMs: 0,
    completed: false,
    playCount: 0,
    isFavorite: false,
    addedAt: 0,
  };
}

describe('usePlayerStore regressions', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    usePlayerStore.setState({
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
      activeSubtitleTrack: null,
      customSubtitles: [],
      customSubtitleLabel: null,
      nightMode: false,
      stereoBalance: 0,
    });
  });

  it('preserves custom subtitles when toggling subtitles off and back to -1', () => {
    const store = usePlayerStore.getState();
    const cues = [{ id: 1, startSec: 1, endSec: 3, text: 'Xin chào' }];
    store.setCustomSubtitles(cues, 'movie.vi.srt');

    expect(usePlayerStore.getState().activeSubtitleTrack).toBe(-1);
    expect(usePlayerStore.getState().customSubtitles).toHaveLength(1);
    expect(usePlayerStore.getState().customSubtitleLabel).toBe('movie.vi.srt');

    // Turning subtitles off must NOT erase the loaded custom subtitle cues
    usePlayerStore.getState().setActiveSubtitleTrack(null);
    expect(usePlayerStore.getState().activeSubtitleTrack).toBeNull();
    expect(usePlayerStore.getState().customSubtitles).toHaveLength(1);
    expect(usePlayerStore.getState().customSubtitleLabel).toBe('movie.vi.srt');

    // Switching back to custom track (-1) restores it immediately
    usePlayerStore.getState().setActiveSubtitleTrack(-1);
    expect(usePlayerStore.getState().activeSubtitleTrack).toBe(-1);
    expect(usePlayerStore.getState().customSubtitles[0].text).toBe('Xin chào');
  });

  it('moves an earlier item right after current queueIndex without off-by-one shift', () => {
    const a = makeTrack('a');
    const b = makeTrack('b');
    const c = makeTrack('c');
    const d = makeTrack('d');

    usePlayerStore.setState({
      currentItem: c,
      queue: [a, b, c, d],
      queueIndex: 2,
    });

    // Moving 'a' (index 0, before queueIndex 2) to play next should place 'a' immediately after 'c'
    usePlayerStore.getState().playNextInQueue(a);

    const state = usePlayerStore.getState();
    expect(state.queue.map((t) => t.id)).toEqual(['b', 'c', 'a', 'd']);
    expect(state.queueIndex).toBe(1);
    expect(state.queue[state.queueIndex].id).toBe('c');
    expect(state.queue[state.queueIndex + 1].id).toBe('a');
  });

  it('replays current track on playNext(true) when repeat mode is one', async () => {
    const a = makeTrack('a');
    const b = makeTrack('b');
    const playMediaSpy = vi.fn().mockResolvedValue(undefined);

    usePlayerStore.setState({
      currentItem: a,
      queue: [a, b],
      queueIndex: 0,
      repeat: 'one',
      playMedia: playMediaSpy,
    });

    await usePlayerStore.getState().playNext(true);

    expect(playMediaSpy).toHaveBeenCalledTimes(1);
    expect(playMediaSpy).toHaveBeenCalledWith(a, [a, b], {
      useCrossfade: true,
      startSec: 0,
    });
  });

  it('syncs favorite state across currentItem and queue and hydrates persisted playback prefs', () => {
    const a = makeTrack('a');
    usePlayerStore.setState({ currentItem: a, queue: [a], queueIndex: 0 });

    usePlayerStore.getState().syncItemFavorite('a', true);
    expect(usePlayerStore.getState().currentItem?.isFavorite).toBe(true);
    expect(usePlayerStore.getState().queue[0].isFavorite).toBe(true);

    usePlayerStore.getState().hydratePlayerSettings({
      volume: '1.25',
      muted: 'true',
      playbackRate: '1.5',
      shuffle: 'true',
      repeat: '"all"',
      nightMode: 'true',
      stereoBalance: '-0.25',
    });

    const s = usePlayerStore.getState();
    expect(s.volume).toBeCloseTo(1.25);
    expect(s.muted).toBe(true);
    expect(s.playbackRate).toBeCloseTo(1.5);
    expect(s.shuffle).toBe(true);
    expect(s.repeat).toBe('all');
    expect(s.nightMode).toBe(true);
    expect(s.stereoBalance).toBeCloseTo(-0.25);
  });

  it('migrates legacy visualizerMode and hydrates clamped visualizerSettings', () => {
    usePlayerStore.getState().hydratePlayerSettings({
      visualizerMode: '"orb"',
      visualizerSettings: JSON.stringify({
        colorScheme: 'neon',
        sensitivity: 3.4,
        smoothing: 0.1,
        stageLayout: 'stage',
      }),
    });

    let s = usePlayerStore.getState();
    expect(s.visualizerMode).toBe('solar_halo');
    expect(s.visualizerSettings).toEqual({
      colorScheme: 'neon',
      sensitivity: 2.0,
      smoothing: 0.2,
      stageLayout: 'stage',
    });

    s.updateVisualizerSettings({ colorScheme: 'rainbow', sensitivity: 1.35 });
    s = usePlayerStore.getState();
    expect(s.visualizerSettings.colorScheme).toBe('rainbow');
    expect(s.visualizerSettings.sensitivity).toBeCloseTo(1.35);

    s.cycleVisualizerMode();
    expect(usePlayerStore.getState().visualizerMode).toBe('liquid_wave');

    usePlayerStore.getState().resetVisualizerSettings();
    expect(usePlayerStore.getState().visualizerSettings).toEqual({
      colorScheme: 'theme',
      sensitivity: 1.0,
      smoothing: 0.68,
      stageLayout: 'split',
    });
  });

  it('reorders queue items while keeping queueIndex anchored to current track', () => {
    const a = makeTrack('a');
    const b = makeTrack('b');
    const c = makeTrack('c');
    const d = makeTrack('d');

    usePlayerStore.setState({
      currentItem: b,
      queue: [a, b, c, d],
      queueIndex: 1,
    });

    // Move 'd' (3) before 'b' (0) -> queue becomes [d, a, b, c], queueIndex shifts 1 -> 2
    usePlayerStore.getState().reorderQueue(3, 0);
    expect(usePlayerStore.getState().queue.map((t) => t.id)).toEqual(['d', 'a', 'b', 'c']);
    expect(usePlayerStore.getState().queueIndex).toBe(2);

    // Move currently playing 'b' (2) to index 0 -> queue becomes [b, d, a, c], queueIndex becomes 0
    usePlayerStore.getState().reorderQueue(2, 0);
    expect(usePlayerStore.getState().queue.map((t) => t.id)).toEqual(['b', 'd', 'a', 'c']);
    expect(usePlayerStore.getState().queueIndex).toBe(0);

    // Out-of-bounds reorder is safely ignored
    usePlayerStore.getState().reorderQueue(-1, 2);
    expect(usePlayerStore.getState().queue.map((t) => t.id)).toEqual(['b', 'd', 'a', 'c']);
  });
});
