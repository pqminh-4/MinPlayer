import { describe, expect, it } from 'vitest';
import type { MediaItem } from '@/types/media';
import {
  evaluateSmartPlaylist,
  formatSmartRuleSummary,
  normalizeSmartRule,
} from '../smartPlaylist';

function mkItem(overrides: Partial<MediaItem> & { id: string; title: string }): MediaItem {
  return {
    mediaType: 'audio',
    durationMs: 200_000,
    fileSize: 10_000_000,
    audioTracks: [],
    subtitleTracks: [],
    resumePositionMs: 0,
    completed: false,
    playCount: 0,
    isFavorite: false,
    addedAt: 1_700_000_000_000,
    ...overrides,
  };
}

describe('smartPlaylist evaluator', () => {
  const now = 1_700_000_000_000;
  const items: MediaItem[] = [
    mkItem({
      id: 'a1',
      title: 'Alpha Ambient',
      artist: 'Brian Eno',
      genre: 'Ambient',
      audioCodec: 'flac',
      container: 'flac',
      playCount: 12,
      isFavorite: true,
      addedAt: now - 2 * 86_400_000,
    }),
    mkItem({
      id: 'a2',
      title: 'Beta Synth',
      artist: 'Tycho',
      genre: 'Synthwave',
      audioCodec: 'mp3',
      container: 'mp3',
      playCount: 25,
      isFavorite: false,
      addedAt: now - 5 * 86_400_000,
    }),
    mkItem({
      id: 'a3',
      title: 'Gamma Old',
      artist: 'Brian Eno',
      genre: 'Ambient',
      audioCodec: 'flac',
      container: 'flac',
      playCount: 6,
      isFavorite: true,
      addedAt: now - 45 * 86_400_000,
    }),
    mkItem({
      id: 'v1',
      mediaType: 'video',
      title: 'Dune Part Two',
      genre: 'Sci-Fi',
      durationMs: 9_960_000,
      playCount: 1,
      completed: false,
      resumePositionMs: 1_200_000,
      lastPlayedAt: now - 3600_000,
      addedAt: now - 86_400_000,
    }),
  ];

  it('filters by mediaType, favorites, lossless, genre, artist, days and sorts', () => {
    const hits = evaluateSmartPlaylist(
      {
        mediaType: 'audio',
        favoritesOnly: true,
        losslessOnly: true,
        genreContains: 'amb',
        artistContains: 'eno',
        addedWithinDays: 30,
        sortBy: 'titleAsc',
        limit: 10,
      },
      items,
      now,
    );
    expect(hits.map((i) => i.id)).toEqual(['a1']);
  });

  it('evaluates mostPlayed and limit accurately', () => {
    const hits = evaluateSmartPlaylist(
      { mediaType: 'audio', minPlayCount: 1, sortBy: 'mostPlayed', limit: 2 },
      items,
      now,
    );
    expect(hits.map((i) => i.id)).toEqual(['a2', 'a1']);
  });

  it('evaluates unfinished cinema sorted by longest or recentlyPlayed', () => {
    const hits = evaluateSmartPlaylist(
      { mediaType: 'video', unfinishedOnly: true, sortBy: 'recentlyPlayed' },
      items,
      now,
    );
    expect(hits.map((i) => i.id)).toEqual(['v1']);
  });

  it('normalizes invalid fields and produces bilingual summary', () => {
    const norm = normalizeSmartRule({ minPlayCount: -4, limit: 9999, genreContains: '  Lo-Fi ' });
    expect(norm.minPlayCount).toBeNull();
    expect(norm.limit).toBe(500);
    expect(norm.genreContains).toBe('Lo-Fi');

    const summaryVi = formatSmartRuleSummary(
      { mediaType: 'audio', favoritesOnly: true, genreContains: 'Ambient', sortBy: 'mostPlayed' },
      'vi',
    );
    expect(summaryVi).toContain('Âm nhạc');
    expect(summaryVi).toContain('Yêu thích');
    expect(summaryVi).toContain('Ambient');
  });
});
