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

export function buildArtworkUrl(
  item: MediaItem | null | undefined,
  server: MediaServerInfo | null,
): string | null {
  if (!item) return null;
  if (item.artworkPath && server?.baseUrl) {
    if (item.artworkPath.startsWith('http://') || item.artworkPath.startsWith('https://')) {
      return item.artworkPath;
    }
    return `${server.baseUrl}/api/media/artwork/${item.id}?token=${encodeURIComponent(server.token)}`;
  }
  return null;
}

export function buildPlaybackUrl(
  item: MediaItem,
  server: MediaServerInfo | null,
  options?: { forceTranscode?: boolean; startSec?: number; audioTrackIndex?: number },
): { url: string; isTranscoded: boolean; isHls: boolean } {
  if (item.mediaType === 'stream' && item.streamUrl) {
    const isHls = item.streamUrl.toLowerCase().includes('.m3u8');
    // For non-HLS online audio/radio streams, use local CORS proxy so Web Audio Visualizer works!
    if (!isHls && server?.baseUrl) {
      return {
        url: `${server.baseUrl}/api/proxy?token=${encodeURIComponent(server.token)}&url=${encodeURIComponent(item.streamUrl)}`,
        isTranscoded: false,
        isHls: false,
      };
    }
    return { url: item.streamUrl, isTranscoded: false, isHls };
  }

  if (!server?.baseUrl) {
    return { url: '', isTranscoded: false, isHls: false };
  }

  const useTranscode = Boolean(
    options?.forceTranscode ||
      item.needsTranscode ||
      (options?.audioTrackIndex !== undefined && options.audioTrackIndex > 0),
  );

  if (useTranscode) {
    const params = new URLSearchParams({ token: server.token });
    if (options?.startSec && options.startSec > 0.1) {
      params.set('t', options.startSec.toFixed(2));
    }
    if (options?.audioTrackIndex !== undefined) {
      params.set('audio', String(options.audioTrackIndex));
    }
    return {
      url: `${server.baseUrl}/api/media/transcode/${item.id}?${params.toString()}`,
      isTranscoded: true,
      isHls: false,
    };
  }

  return {
    url: `${server.baseUrl}/api/media/stream/${item.id}?token=${encodeURIComponent(server.token)}`,
    isTranscoded: false,
    isHls: false,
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
