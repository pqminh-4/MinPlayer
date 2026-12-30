import type { MediaItem, MediaServerInfo } from '@/types/media';

export function formatTime(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) return '0:00';
  const total = Math.floor(seconds);
  const hrs = Math.floor(total / 3600);
  const mins = Math.floor((total % 3600) / 60);
  const secs = total % 60;
  const pad = (n: number) => String(n).padStart(2, '0');
  return hrs > 0 ? `${hrs}:${pad(mins)}:${pad(secs)}` : `${mins}:${pad(secs)}`;
}

export function formatMs(ms: number): string {
  return formatTime(ms / 1000);
}

export function formatLongDuration(ms: number, lang: 'vi' | 'en' = 'vi'): string {
  const totalMin = Math.floor(ms / 60000);
  const hrs = Math.floor(totalMin / 60);
  const mins = totalMin % 60;
  if (lang === 'vi') {
    if (hrs > 0) return `${hrs} giờ ${mins} phút`;
    return `${mins} phút`;
  }
  if (hrs > 0) return `${hrs}h ${mins}m`;
  return `${mins}m`;
}

export function formatFileSize(bytes: number): string {
  if (!bytes || bytes <= 0) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let val = bytes;
  let i = 0;
  while (val >= 1024 && i < units.length - 1) {
    val /= 1024;
    i++;
  }
  return `${val.toFixed(i >= 2 ? 1 : 0)} ${units[i]}`;
}

export function formatResolution(w?: number | null, h?: number | null): string | null {
  if (!w || !h) return null;
  if (h >= 2100 || w >= 3800) return '4K UHD';
  if (h >= 1400) return '2K QHD';
  if (h >= 1000) return '1080p HD';
  if (h >= 700) return '720p HD';
  return `${w}×${h}`;
}

export function isLosslessTrack(item: MediaItem): boolean {
  const c = (item.audioCodec || item.container || '').toLowerCase();
  return ['flac', 'wav', 'alac', 'aiff', 'pcm_s16le', 'pcm_s24le', 'pcm_f32le'].includes(c);
}

function shortHash(input: string): string {
  let h = 2166136261;
  for (let i = 0; i < input.length; i++) {
    h ^= input.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return (h >>> 0).toString(36);
}

export function buildArtworkUrl(
  item: MediaItem | null | undefined,
  server: MediaServerInfo | null,
): string | null {
  if (!item) return null;
  if (item.artworkPath && server?.baseUrl) {
    if (item.artworkPath.startsWith('http://') || item.artworkPath.startsWith('https://')) {
      return item.artworkPath;
    }
    const ver = shortHash(item.artworkPath);
    return `${server.baseUrl}/api/media/artwork/${item.id}?token=${encodeURIComponent(server.token)}&v=${ver}`;
  }
  return null;
}

export function formatAudioTrackLabel(
  track: { index: number; language?: string | null; title?: string | null; channels?: number | null; codec?: string },
  lang: 'vi' | 'en' = 'vi',
): string {
  const langMapVi: Record<string, string> = {
    vi: 'Tiếng Việt',
    vie: 'Tiếng Việt',
    en: 'Tiếng Anh',
    eng: 'Tiếng Anh',
    ja: 'Tiếng Nhật',
    jpn: 'Tiếng Nhật',
    ko: 'Tiếng Hàn',
    kor: 'Tiếng Hàn',
    zh: 'Tiếng Trung',
    zho: 'Tiếng Trung',
    chi: 'Tiếng Trung',
    cmn: 'Tiếng Trung (Phổ thông)',
    yue: 'Tiếng Quảng Đông',
    fr: 'Tiếng Pháp',
    fra: 'Tiếng Pháp',
    fre: 'Tiếng Pháp',
    es: 'Tiếng Tây Ban Nha',
    spa: 'Tiếng Tây Ban Nha',
    de: 'Tiếng Đức',
    deu: 'Tiếng Đức',
    ger: 'Tiếng Đức',
    ru: 'Tiếng Nga',
    rus: 'Tiếng Nga',
    th: 'Tiếng Thái',
    tha: 'Tiếng Thái',
    hi: 'Tiếng Hindi',
    hin: 'Tiếng Hindi',
  };
  const langMapEn: Record<string, string> = {
    vi: 'Vietnamese',
    vie: 'Vietnamese',
    en: 'English',
    eng: 'English',
    ja: 'Japanese',
    jpn: 'Japanese',
    ko: 'Korean',
    kor: 'Korean',
    zh: 'Chinese',
    zho: 'Chinese',
    chi: 'Chinese',
    fr: 'French',
    fra: 'French',
    es: 'Spanish',
    spa: 'Spanish',
    de: 'German',
    deu: 'German',
    ru: 'Russian',
    rus: 'Russian',
    th: 'Thai',
    tha: 'Thai',
  };

  const map = lang === 'vi' ? langMapVi : langMapEn;
  const code = (track.language || '').trim().toLowerCase();
  const langName = code && map[code] ? map[code] : code ? code.toUpperCase() : '';
  const title = (track.title || '').trim();

  if (title && langName && !title.toLowerCase().includes(langName.toLowerCase())) {
    return `${langName} — ${title}`;
  }
  if (title) return title;
  if (langName) return langName;
  return lang === 'vi' ? `Luồng âm thanh #${track.index + 1}` : `Audio Track #${track.index + 1}`;
}

export function formatChannelLayout(channels?: number | null): string {
  if (!channels) return '';
  if (channels >= 8) return '7.1';
  if (channels === 6) return '5.1';
  if (channels === 2) return '2.0';
  if (channels === 1) return 'Mono';
  return `${channels}ch`;
}

export function canNativeDirectPlayVideo(
  item: MediaItem,
  audioTrackIndex?: number,
): boolean {
  if (item.mediaType !== 'video' || !item.filePath) return false;
  // Secondary dubbing tracks require FFmpeg stream selection because Chromium <video> lacks JS track switching
  if (audioTrackIndex !== undefined && audioTrackIndex > 0) return false;

  const ext = item.filePath.split('.').pop()?.toLowerCase() ?? '';
  if (!['mp4', 'm4v', 'webm', 'mkv'].includes(ext)) return false;

  const vc = (item.videoCodec || '').trim().toLowerCase();
  const pixFmt = (item.videoPixFmt || '').trim().toLowerCase();
  // Optimistic Direct Play when FFprobe was unavailable (`vc === ''`) so clean Windows machines
  // without FFmpeg still play standard MP4/M4V/WebM/MKV directly via Edge WebView2 HTTP 206.
  const nativeVideo =
    vc === ''
      ? true
      : vc === 'h264'
        ? pixFmt === '' || ['yuv420p', 'yuvj420p', 'nv12'].includes(pixFmt)
        : ['vp8', 'vp9', 'av1'].includes(vc);
  if (!nativeVideo) return false;

  const selectedAudio =
    audioTrackIndex !== undefined
      ? item.audioTracks.find((t) => t.index === audioTrackIndex)
      : item.audioTracks[0];
  const ac = (selectedAudio?.codec || item.audioCodec || '').trim().toLowerCase();
  return ac === '' || ['aac', 'mp3', 'opus', 'vorbis', 'flac'].includes(ac);
}

export function canFastRemuxVideo(
  item: MediaItem,
  audioTrackIndex?: number,
): boolean {
  if (item.mediaType !== 'video') return false;
  const vc = (item.videoCodec || '').trim().toLowerCase();
  const pixFmt = (item.videoPixFmt || '').trim().toLowerCase();
  const canCopyV =
    vc === 'h264' && (pixFmt === '' || ['yuv420p', 'yuvj420p', 'nv12'].includes(pixFmt));
  if (!canCopyV) return false;

  const selectedAudio =
    audioTrackIndex !== undefined
      ? item.audioTracks.find((t) => t.index === audioTrackIndex)
      : item.audioTracks[0];
  const ac = (selectedAudio?.codec || item.audioCodec || '').trim().toLowerCase();
  const ch = selectedAudio?.channels ?? item.channels ?? null;
  const container = (item.container || '').toLowerCase();
  const rawTs = container.includes('mpegts') || container === 'ts' || container === 'flv';
  return (ac === 'aac' || ac === 'mp3') && (ch === null || (ch > 0 && ch <= 2)) && !rawTs;
}

export function buildPlaybackUrl(
  item: MediaItem,
  server: MediaServerInfo | null,
  options?: {
    forceTranscode?: boolean;
    startSec?: number;
    audioTrackIndex?: number;
    keyframeAligned?: boolean;
  },
): { url: string; isTranscoded: boolean; isHls: boolean; isFastRemux: boolean } {
  if (item.mediaType === 'stream' && item.streamUrl) {
    const isHls = item.streamUrl.toLowerCase().includes('.m3u8');
    // For non-HLS online audio/radio streams, use local CORS proxy so Web Audio Visualizer works!
    if (!isHls && server?.baseUrl) {
      return {
        url: `${server.baseUrl}/api/proxy?token=${encodeURIComponent(server.token)}&url=${encodeURIComponent(item.streamUrl)}`,
        isTranscoded: false,
        isHls: false,
        isFastRemux: false,
      };
    }
    return { url: item.streamUrl, isTranscoded: false, isHls, isFastRemux: false };
  }

  if (!server?.baseUrl) {
    return { url: '', isTranscoded: false, isHls: false, isFastRemux: false };
  }

  const selectedAudio =
    options?.audioTrackIndex !== undefined
      ? item.audioTracks.find((t) => t.index === options.audioTrackIndex)
      : item.audioTracks[0];
  const selectedCodec = (selectedAudio?.codec || '').toLowerCase();
  const selectedAudioNeedsTranscode =
    selectedCodec !== '' &&
    !['aac', 'mp3', 'opus', 'vorbis', 'flac'].includes(selectedCodec);

  // Dynamically allow WebView2 native Direct Play for browser-safe MP4/WebM/MKV Track 0
  // (also upgrades legacy SQLite rows that still have needsTranscode=true without requiring rescan).
  const canDirectPlay =
    !options?.forceTranscode && canNativeDirectPlayVideo(item, options?.audioTrackIndex);

  const wantsTranscode = Boolean(
    options?.forceTranscode ||
      (!canDirectPlay && item.needsTranscode) ||
      selectedAudioNeedsTranscode ||
      (options?.audioTrackIndex !== undefined && options.audioTrackIndex > 0),
  );

  // Never route to `/api/media/transcode/` (HTTP 503) when FFmpeg is unavailable on the host;
  // fall back optimistically to Direct Play so WebView2 attempts native decoding first.
  const useTranscode = Boolean(server.ffmpegAvailable && wantsTranscode);

  if (useTranscode) {
    const params = new URLSearchParams({ token: server.token });
    if (options?.startSec && options.startSec > 0.1) {
      params.set('t', options.startSec.toFixed(3));
      if (options.keyframeAligned) {
        params.set('kf', '1');
      }
    }
    if (options?.audioTrackIndex !== undefined) {
      params.set('audio', String(options.audioTrackIndex));
    }
    return {
      url: `${server.baseUrl}/api/media/transcode/${item.id}?${params.toString()}`,
      isTranscoded: true,
      isHls: false,
      isFastRemux: canFastRemuxVideo(item, options?.audioTrackIndex),
    };
  }

  return {
    url: `${server.baseUrl}/api/media/stream/${item.id}?token=${encodeURIComponent(server.token)}`,
    isTranscoded: false,
    isHls: false,
    isFastRemux: false,
  };
}

export function buildSubtitleUrl(
  mediaId: string,
  trackIndex: number,
  server: MediaServerInfo | null,
): string | null {
  if (!server?.baseUrl) return null;
  return `${server.baseUrl}/api/media/subtitle/${mediaId}/${trackIndex}?token=${encodeURIComponent(server.token)}`;
}

export function buildStoryboardMetaUrl(
  mediaId: string,
  server: MediaServerInfo | null,
): string | null {
  if (!server?.baseUrl) return null;
  return `${server.baseUrl}/api/media/storyboard/${mediaId}?token=${encodeURIComponent(server.token)}`;
}

export function buildSeekAnchorUrl(
  mediaId: string,
  targetSec: number,
  server: MediaServerInfo | null,
): string | null {
  if (!server?.baseUrl) return null;
  const params = new URLSearchParams({
    token: server.token,
    t: Math.max(0, targetSec).toFixed(3),
  });
  return `${server.baseUrl}/api/media/seek-anchor/${mediaId}?${params.toString()}`;
}
