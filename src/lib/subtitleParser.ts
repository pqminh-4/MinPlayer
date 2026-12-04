import type { SubtitleCue } from '@/types/media';

function parseTimestamp(ts: string): number {
  const clean = ts.trim().replace(',', '.');
  const parts = clean.split(':');
  if (parts.length === 3) {
    const h = parseFloat(parts[0]) || 0;
    const m = parseFloat(parts[1]) || 0;
    const s = parseFloat(parts[2]) || 0;
    return h * 3600 + m * 60 + s;
  }
  if (parts.length === 2) {
    const m = parseFloat(parts[0]) || 0;
    const s = parseFloat(parts[1]) || 0;
    return m * 60 + s;
  }
  return parseFloat(clean) || 0;
}

function stripTags(text: string): string {
  return text
    .replace(/\{\\[^}]*\}/g, '') // ASS override tags {\an8} {\pos(...)}
    .replace(/<[^>]+>/g, '') // HTML/VTT tags <i>, <font>, <c>
    .replace(/\\N|\\n/g, '\n')
    .replace(/\\h/g, ' ')
    .trim();
}

export function parseAss(raw: string): SubtitleCue[] {
  const cleaned = raw.replace(/^\uFEFF/, '').replace(/\r\n/g, '\n');
  const cues: SubtitleCue[] = [];
  let inEvents = false;
  let formatFields: string[] = [];
  let idCounter = 1;

  for (const line of cleaned.split('\n')) {
    const trimmed = line.trim();
    if (trimmed.toLowerCase() === '[events]') {
      inEvents = true;
      continue;
    }
    if (inEvents && trimmed.startsWith('[')) {
      break;
    }
    if (!inEvents) continue;

    if (trimmed.toLowerCase().startsWith('format:')) {
      formatFields = trimmed
        .slice(7)
        .split(',')
        .map((f) => f.trim().toLowerCase());
      continue;
    }
    if (trimmed.toLowerCase().startsWith('dialogue:')) {
      const payload = trimmed.slice(9).trim();
      const fieldCount = formatFields.length || 10;
      const startIdx = formatFields.indexOf('start') >= 0 ? formatFields.indexOf('start') : 1;
      const endIdx = formatFields.indexOf('end') >= 0 ? formatFields.indexOf('end') : 2;
      const textIdx = formatFields.indexOf('text') >= 0 ? formatFields.indexOf('text') : fieldCount - 1;

      const cols: string[] = [];
      let remainder = payload;
      for (let i = 0; i < textIdx; i++) {
        const comma = remainder.indexOf(',');
        if (comma === -1) break;
        cols.push(remainder.slice(0, comma).trim());
        remainder = remainder.slice(comma + 1);
      }
      cols.push(remainder);

      if (cols.length > Math.max(startIdx, endIdx)) {
        const startSec = parseTimestamp(cols[startIdx]);
        const endSec = parseTimestamp(cols[endIdx]);
        const text = stripTags(cols[textIdx] || '');
        if (text && endSec > startSec) {
          cues.push({ id: idCounter++, startSec, endSec, text });
        }
      }
    }
  }
  return cues.sort((a, b) => a.startSec - b.startSec);
}

export function parseSrtOrVtt(raw: string): SubtitleCue[] {
  const cleaned = raw.replace(/^\uFEFF/, '').replace(/\r\n/g, '\n').replace(/\r/g, '\n');
  const blocks = cleaned.split(/\n{2,}/);
  const cues: SubtitleCue[] = [];
  let idCounter = 1;

  for (const block of blocks) {
    const lines = block
      .split('\n')
      .map((l) => l.trim())
      .filter(Boolean);
    if (lines.length === 0) continue;
    if (lines[0].startsWith('WEBVTT') || lines[0].startsWith('NOTE') || lines[0].startsWith('STYLE')) {
      continue;
    }

    const tsLineIdx = lines.findIndex((l) => l.includes('-->'));
    if (tsLineIdx === -1) continue;

    const [startRaw, endAndSettings] = lines[tsLineIdx].split('-->');
    if (!startRaw || !endAndSettings) continue;
    const endRaw = endAndSettings.trim().split(/\s+/)[0];

    const startSec = parseTimestamp(startRaw);
    const endSec = parseTimestamp(endRaw);
    const text = stripTags(lines.slice(tsLineIdx + 1).join('\n'));
    if (text && endSec >= startSec) {
      cues.push({ id: idCounter++, startSec, endSec, text });
    }
  }
  return cues.sort((a, b) => a.startSec - b.startSec);
}

export function parseSubtitleAuto(raw: string, hintExt?: string): SubtitleCue[] {
  const ext = (hintExt || '').toLowerCase();
  if (ext === 'ass' || ext === 'ssa' || raw.includes('[Events]') || raw.includes('Dialogue:')) {
    return parseAss(raw);
  }
  return parseSrtOrVtt(raw);
}

export function getActiveSubtitleCues(
  cues: SubtitleCue[],
  currentTimeSec: number,
  delayMs = 0,
): SubtitleCue[] {
  if (cues.length === 0) return [];
  const t = currentTimeSec - delayMs / 1000;
  const active: SubtitleCue[] = [];
  for (let i = 0; i < cues.length; i++) {
    const c = cues[i];
    if (c.startSec <= t && t <= c.endSec) {
      active.push(c);
    } else if (c.startSec > t) {
      break;
    }
  }
  return active;
}
