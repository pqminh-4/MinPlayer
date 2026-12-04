import { describe, expect, it } from 'vitest';
import { findActiveLyricIndex, parseLrc } from '../lyricsParser';

describe('lyricsParser', () => {
  it('parses standard LRC with multiple timestamps per line and sorts chronologically', () => {
    const raw = `
[ti:Aurora Dreams]
[00:10.50][01:02.00]Ánh sáng cực quang tỏa khắp không gian
[00:04.25]Dòng đầu tiên
`;
    const lines = parseLrc(raw);
    expect(lines).toHaveLength(3);
    expect(lines[0]).toMatchObject({ timeSec: 4.25, text: 'Dòng đầu tiên' });
    expect(lines[1]).toMatchObject({
      timeSec: 10.5,
      text: 'Ánh sáng cực quang tỏa khắp không gian',
    });
    expect(lines[2].timeSec).toBeCloseTo(62.0, 2);
  });

  it('parses enhanced karaoke word-level timestamps', () => {
    const raw = `[00:15.00]<00:15.00>Glowing <00:15.80>Aurora <00:16.40>Glass`;
    const lines = parseLrc(raw);
    expect(lines).toHaveLength(1);
    expect(lines[0].text).toBe('Glowing Aurora Glass');
    expect(lines[0].words).toHaveLength(3);
    expect(lines[0].words?.[1]).toEqual({ timeSec: 15.8, text: 'Aurora ' });
  });

  it('finds active line index accurately with offset', () => {
    const lines = parseLrc(`[00:05.00]Line 1\n[00:12.00]Line 2\n[00:20.00]Line 3`);
    expect(findActiveLyricIndex(lines, 2.0)).toBe(-1);
    expect(findActiveLyricIndex(lines, 5.1)).toBe(0);
    expect(findActiveLyricIndex(lines, 19.8)).toBe(1);
    expect(findActiveLyricIndex(lines, 19.8, 500)).toBe(2);
  });
});
