export const GITHUB_REPO_SLUG = 'pqminh-4/MinPlayer';
export const GITHUB_RELEASES_URL = `https://github.com/${GITHUB_REPO_SLUG}/releases`;

export interface ReleaseNoteSection {
  heading?: string;
  items: string[];
}

export function normalizeVersion(v: string): string {
  return v.trim().replace(/^v/i, '');
}

/**
 * Returns:
 *  > 0 if `next` is newer than `current`
 *  < 0 if `next` is older than `current`
 *  0   if equal
 */
export function compareSemver(current: string, next: string): number {
  const parse = (raw: string) => {
    const [core, pre] = normalizeVersion(raw).split('-');
    const nums = core.split('.').map((n) => parseInt(n, 10) || 0);
    while (nums.length < 3) nums.push(0);
    return { nums, pre: pre || '' };
  };
  const a = parse(current);
  const b = parse(next);
  for (let i = 0; i < 3; i++) {
    if (b.nums[i] !== a.nums[i]) return b.nums[i] - a.nums[i];
  }
  if (a.pre === b.pre) return 0;
  // Release version is newer than pre-release of the same core version
  if (!b.pre && a.pre) return 1;
  if (b.pre && !a.pre) return -1;
  return b.pre.localeCompare(a.pre);
}

export function shouldNotifyUpdate(
  remoteVersion: string,
  skippedVersion: string | null,
  silent: boolean,
): boolean {
  if (!silent) return true;
  if (!skippedVersion) return true;
  return normalizeVersion(remoteVersion) !== normalizeVersion(skippedVersion);
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB'];
  let val = bytes;
  let i = 0;
  while (val >= 1024 && i < units.length - 1) {
    val /= 1024;
    i++;
  }
  return `${val.toFixed(i >= 2 ? 1 : 0)} ${units[i]}`;
}

export function formatDownloadSpeed(bytesPerSec: number): string {
  if (!Number.isFinite(bytesPerSec) || bytesPerSec <= 0) return '';
  return `${formatBytes(bytesPerSec)}/s`;
}

export function parseReleaseNotes(raw?: string | null): ReleaseNoteSection[] {
  if (!raw || !raw.trim()) return [];
  const lines = raw.replace(/\r\n/g, '\n').split('\n');
  const sections: ReleaseNoteSection[] = [];
  let current: ReleaseNoteSection = { items: [] };

  const pushCurrent = () => {
    if (current.heading || current.items.length > 0) {
      sections.push(current);
    }
  };

  for (const line of lines) {
    const trimmed = line.trim();
    if (!trimmed) continue;

    const headingMatch = trimmed.match(/^#{1,4}\s+(.+)$/);
    if (headingMatch) {
      pushCurrent();
      current = { heading: headingMatch[1].trim(), items: [] };
      continue;
    }

    const bulletMatch = trimmed.match(/^[-*•]\s+(.+)$/);
    if (bulletMatch) {
      current.items.push(bulletMatch[1].trim());
      continue;
    }

    current.items.push(trimmed);
  }
  pushCurrent();
  return sections;
}

export function formatReleaseDate(dateStr?: string | null, lang: 'vi' | 'en' = 'vi'): string {
  if (!dateStr) return '';
  const d = new Date(dateStr);
  if (Number.isNaN(d.getTime())) return dateStr;
  return d.toLocaleDateString(lang === 'vi' ? 'vi-VN' : 'en-US', {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
  });
}
