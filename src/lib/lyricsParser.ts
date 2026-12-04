import type { SyncLyricLine, SyncLyricWord } from '@/types/media';

const LINE_TS_RE = /\[(\d{1,3}):(\d{2})(?:[.:](\d{1,3}))?\]/g;
const WORD_TS_RE = /<(\d{1,3}):(\d{2})(?:[.:](\d{1,3}))?>([^<]*)/g;

function toSeconds(minStr: string, secStr: string, fracStr?: string): number {
  const mins = parseInt(minStr, 10);
  const secs = parseInt(secStr, 10);
  let frac = 0;
  if (fracStr) {
    if (fracStr.length === 1) frac = parseInt(fracStr, 10) / 10;
    else if (fracStr.length === 2) frac = parseInt(fracStr, 10) / 100;
    else frac = parseInt(fracStr.slice(0, 3), 10) / 1000;
  }
  return mins * 60 + secs + frac;
}

export function parseLrc(raw: string): SyncLyricLine[] {
  if (!raw || !raw.trim()) return [];
  const cleaned = raw.replace(/^\uFEFF/, '').replace(/\r\n/g, '\n');
  const lines: SyncLyricLine[] = [];

  for (const rawLine of cleaned.split('\n')) {
    const trimmed = rawLine.trim();
    if (!trimmed) continue;

    // Collect all leading/inline timestamps on this line
    const timestamps: number[] = [];
    LINE_TS_RE.lastIndex = 0;
    let m: RegExpExecArray | null;
    while ((m = LINE_TS_RE.exec(trimmed)) !== null) {
      timestamps.push(toSeconds(m[1], m[2], m[3]));
    }
    if (timestamps.length === 0) continue;

    const textWithWordTags = trimmed.replace(LINE_TS_RE, '').trim();

    // Parse optional enhanced karaoke word timestamps <mm:ss.xx>
    const words: SyncLyricWord[] = [];
    WORD_TS_RE.lastIndex = 0;
    let wm: RegExpExecArray | null;
    while ((wm = WORD_TS_RE.exec(textWithWordTags)) !== null) {
      const wText = wm[4];
      if (wText) {
        words.push({
          timeSec: toSeconds(wm[1], wm[2], wm[3]),
          text: wText,
        });
      }
    }

    const plainText =
      words.length > 0
        ? words.map((w) => w.text).join('').trim()
        : textWithWordTags.replace(/<\d{1,3}:\d{2}(?:[.:]\d{1,3})?>/g, '').trim();

    for (const ts of timestamps) {
      lines.push({
        timeSec: ts,
        text: plainText || '♪',
        words: words.length > 0 ? words : undefined,
      });
    }
  }

  lines.sort((a, b) => a.timeSec - b.timeSec);
  return lines;
}

export function findActiveLyricIndex(
  lines: SyncLyricLine[],
  currentTimeSec: number,
  offsetMs = 0,
): number {
  if (lines.length === 0) return -1;
  const target = currentTimeSec + offsetMs / 1000;
  let lo = 0;
  let hi = lines.length - 1;
  let ans = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (lines[mid].timeSec <= target) {
      ans = mid;
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  return ans;
}
