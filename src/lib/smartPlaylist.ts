import type { LanguageCode, MediaItem, SmartPlaylistRule, SmartSortBy } from '@/types/media';
import { isLosslessTrack } from './format';

export const DEFAULT_SMART_RULE: SmartPlaylistRule = {
  mediaType: null,
  favoritesOnly: false,
  losslessOnly: false,
  unfinishedOnly: false,
  minPlayCount: null,
  addedWithinDays: null,
  genreContains: '',
  artistContains: '',
  sortBy: 'mostPlayed',
  limit: 50,
};

export interface SmartPlaylistPreset {
  id: string;
  nameVi: string;
  nameEn: string;
  rule: SmartPlaylistRule;
}

export const SMART_PLAYLIST_PRESETS: SmartPlaylistPreset[] = [
  {
    id: 'most_played_audio',
    nameVi: 'Nghe nhiều nhất',
    nameEn: 'Most Played Audio',
    rule: {
      mediaType: 'audio',
      minPlayCount: 1,
      sortBy: 'mostPlayed',
      limit: 50,
    },
  },
  {
    id: 'hires_favorites',
    nameVi: 'Yêu thích Hi-Res',
    nameEn: 'Hi-Res Favorites',
    rule: {
      mediaType: 'audio',
      favoritesOnly: true,
      losslessOnly: true,
      sortBy: 'recentlyAdded',
      limit: 100,
    },
  },
  {
    id: 'recent_30d',
    nameVi: 'Mới thêm 30 ngày',
    nameEn: 'Added Last 30 Days',
    rule: {
      addedWithinDays: 30,
      sortBy: 'recentlyAdded',
      limit: 60,
    },
  },
  {
    id: 'unfinished_cinema',
    nameVi: 'Phim chưa xem xong',
    nameEn: 'Unfinished Cinema',
    rule: {
      mediaType: 'video',
      unfinishedOnly: true,
      sortBy: 'recentlyPlayed',
      limit: 30,
    },
  },
];

const VALID_SORTS: SmartSortBy[] = [
  'mostPlayed',
  'recentlyAdded',
  'recentlyPlayed',
  'titleAsc',
  'longest',
];

export function normalizeSmartRule(raw?: Partial<SmartPlaylistRule> | null): SmartPlaylistRule {
  if (!raw || typeof raw !== 'object') return { ...DEFAULT_SMART_RULE };
  const sortBy = VALID_SORTS.includes(raw.sortBy as SmartSortBy)
    ? (raw.sortBy as SmartSortBy)
    : 'mostPlayed';
  const mediaType =
    raw.mediaType === 'audio' || raw.mediaType === 'video' || raw.mediaType === 'stream'
      ? raw.mediaType
      : null;
  const minPlayCount =
    typeof raw.minPlayCount === 'number' && Number.isFinite(raw.minPlayCount) && raw.minPlayCount > 0
      ? Math.floor(raw.minPlayCount)
      : null;
  const addedWithinDays =
    typeof raw.addedWithinDays === 'number' &&
    Number.isFinite(raw.addedWithinDays) &&
    raw.addedWithinDays > 0
      ? Math.floor(raw.addedWithinDays)
      : null;
  const limit =
    typeof raw.limit === 'number' && Number.isFinite(raw.limit) && raw.limit > 0
      ? Math.min(500, Math.floor(raw.limit))
      : null;

  return {
    mediaType,
    favoritesOnly: Boolean(raw.favoritesOnly),
    losslessOnly: Boolean(raw.losslessOnly),
    unfinishedOnly: Boolean(raw.unfinishedOnly),
    minPlayCount,
    addedWithinDays,
    genreContains: typeof raw.genreContains === 'string' ? raw.genreContains.trim() : '',
    artistContains: typeof raw.artistContains === 'string' ? raw.artistContains.trim() : '',
    sortBy,
    limit,
  };
}

/**
 * Reactively evaluates a SmartPlaylistRule against live library items.
 */
export function evaluateSmartPlaylist(
  rawRule: Partial<SmartPlaylistRule> | null | undefined,
  items: MediaItem[],
  nowMs = Date.now(),
): MediaItem[] {
  const rule = normalizeSmartRule(rawRule);
  const genreQ = (rule.genreContains || '').trim().toLowerCase();
  const artistQ = (rule.artistContains || '').trim().toLowerCase();
  const cutoffMs =
    rule.addedWithinDays && rule.addedWithinDays > 0
      ? nowMs - rule.addedWithinDays * 86_400_000
      : null;

  const matched = items.filter((item) => {
    if (rule.mediaType && item.mediaType !== rule.mediaType) return false;
    if (rule.favoritesOnly && !item.isFavorite) return false;
    if (rule.losslessOnly && !(item.mediaType === 'audio' && isLosslessTrack(item))) return false;
    if (rule.unfinishedOnly && item.completed) return false;
    if (rule.minPlayCount && item.playCount < rule.minPlayCount) return false;
    if (cutoffMs !== null && item.addedAt < cutoffMs) return false;
    if (genreQ && !(item.genre || '').toLowerCase().includes(genreQ)) return false;
    if (artistQ && !(item.artist || '').toLowerCase().includes(artistQ)) return false;
    return true;
  });

  matched.sort((a, b) => {
    switch (rule.sortBy) {
      case 'mostPlayed':
        return b.playCount - a.playCount || b.addedAt - a.addedAt;
      case 'recentlyAdded':
        return b.addedAt - a.addedAt;
      case 'recentlyPlayed':
        return (
          (b.lastPlayedAt ?? 0) - (a.lastPlayedAt ?? 0) ||
          b.resumePositionMs - a.resumePositionMs
        );
      case 'titleAsc':
        return a.title.localeCompare(b.title, undefined, { sensitivity: 'base' });
      case 'longest':
        return b.durationMs - a.durationMs;
    }
  });

  return rule.limit && matched.length > rule.limit ? matched.slice(0, rule.limit) : matched;
}

export function formatSmartSortLabel(sortBy: SmartSortBy, lang: LanguageCode): string {
  const vi = lang === 'vi';
  switch (sortBy) {
    case 'mostPlayed':
      return vi ? 'Nghe nhiều nhất' : 'Most Played';
    case 'recentlyAdded':
      return vi ? 'Mới thêm gần đây' : 'Recently Added';
    case 'recentlyPlayed':
      return vi ? 'Vừa phát gần đây' : 'Recently Played';
    case 'titleAsc':
      return vi ? 'Tên A → Z' : 'Title A → Z';
    case 'longest':
      return vi ? 'Thời lượng dài nhất' : 'Longest Duration';
  }
}

export function formatSmartRuleSummary(
  rawRule: Partial<SmartPlaylistRule> | null | undefined,
  lang: LanguageCode,
): string {
  const rule = normalizeSmartRule(rawRule);
  const vi = lang === 'vi';
  const parts: string[] = [];

  if (rule.mediaType === 'audio') parts.push(vi ? 'Âm nhạc' : 'Audio');
  else if (rule.mediaType === 'video') parts.push(vi ? 'Phim & Video' : 'Video');
  else if (rule.mediaType === 'stream') parts.push(vi ? 'Trực tuyến' : 'Streams');
  else parts.push(vi ? 'Tất cả' : 'All Media');

  if (rule.favoritesOnly) parts.push(vi ? 'Yêu thích ★' : 'Favorites ★');
  if (rule.losslessOnly) parts.push('Lossless / Hi-Res');
  if (rule.unfinishedOnly) parts.push(vi ? 'Chưa xem xong' : 'Unfinished');
  if (rule.minPlayCount && rule.minPlayCount > 0) {
    parts.push(vi ? `≥ ${rule.minPlayCount} lượt` : `≥ ${rule.minPlayCount} plays`);
  }
  if (rule.addedWithinDays && rule.addedWithinDays > 0) {
    parts.push(vi ? `${rule.addedWithinDays} ngày gần đây` : `Last ${rule.addedWithinDays}d`);
  }
  if (rule.genreContains) {
    parts.push(vi ? `Thể loại: ${rule.genreContains}` : `Genre: ${rule.genreContains}`);
  }
  if (rule.artistContains) {
    parts.push(vi ? `Nghệ sĩ: ${rule.artistContains}` : `Artist: ${rule.artistContains}`);
  }
  parts.push(`${vi ? 'Xếp' : 'Sort'}: ${formatSmartSortLabel(rule.sortBy, lang)}`);
  if (rule.limit) {
    parts.push(vi ? `Tối đa ${rule.limit}` : `Max ${rule.limit}`);
  }

  return parts.join(' · ');
}
