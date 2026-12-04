import { describe, expect, it } from 'vitest';
import { getActiveSubtitleCues, parseSubtitleAuto } from '../subtitleParser';

describe('subtitleParser', () => {
  it('parses SRT with Vietnamese diacritics and millisecond commas', () => {
    const srt = `1
00:00:01,500 --> 00:00:04,200
Xin chào thế giới cực quang!

2
00:00:05,000 --> 00:00:08,500
<i>Dòng một</i>
Dòng hai
`;
    const cues = parseSubtitleAuto(srt, 'srt');
    expect(cues).toHaveLength(2);
    expect(cues[0].startSec).toBeCloseTo(1.5);
    expect(cues[0].endSec).toBeCloseTo(4.2);
    expect(cues[0].text).toBe('Xin chào thế giới cực quang!');
    expect(cues[1].text).toBe('Dòng một\nDòng hai');
  });

  it('parses ASS/SSA stripping override tags and converting linebreaks', () => {
    const ass = `[Script Info]
Title: Test

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
Dialogue: 0,0:00:10.25,0:00:14.75,Default,,0,0,0,,{\\an8}Cảnh mở đầu\\NRạp phim Aurora
`;
    const cues = parseSubtitleAuto(ass, 'ass');
    expect(cues).toHaveLength(1);
    expect(cues[0].startSec).toBeCloseTo(10.25);
    expect(cues[0].endSec).toBeCloseTo(14.75);
    expect(cues[0].text).toBe('Cảnh mở đầu\nRạp phim Aurora');
  });

  it('applies subtitle sync delay offset accurately', () => {
    const cues = parseSubtitleAuto(`WEBVTT\n\n00:00:10.000 --> 00:00:15.000\nHello`, 'vtt');
    expect(getActiveSubtitleCues(cues, 11.0, 0)).toHaveLength(1);
    // Delayed by +2000ms means cue appears at 12..17s
    expect(getActiveSubtitleCues(cues, 11.0, 2000)).toHaveLength(0);
    expect(getActiveSubtitleCues(cues, 13.0, 2000)).toHaveLength(1);
  });
});
