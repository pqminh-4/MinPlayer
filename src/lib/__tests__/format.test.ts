import { describe, expect, it } from 'vitest';
import {
  buildArtworkUrl,
  buildPlaybackUrl,
  buildSeekAnchorUrl,
  formatAudioTrackLabel,
  formatChannelLayout,
  formatFileSize,
  formatResolution,
  formatTime,
  isLosslessTrack,
} from '../format';
import type { MediaItem, MediaServerInfo } from '@/types/media';

const SERVER: MediaServerInfo = {
  baseUrl: 'http://127.0.0.1:45555',
  token: 'secret-token',
  ffmpegAvailable: true,
};

function makeMedia(partial: Partial<MediaItem>): MediaItem {
  return {
    id: 'm1',
    mediaType: 'video',
    title: 'Sample',
    durationMs: 120000,
    fileSize: 50_000_000,
    audioTracks: [],
    subtitleTracks: [],
    resumePositionMs: 0,
    completed: false,
    playCount: 0,
    isFavorite: false,
    addedAt: 0,
    ...partial,
  };
}

describe('format & playback URL helpers', () => {
  it('formats durations, file sizes, and resolutions cleanly', () => {
    expect(formatTime(65)).toBe('1:05');
    expect(formatTime(3661)).toBe('1:01:01');
    expect(formatFileSize(1536 * 1024)).toBe('1.5 MB');
    expect(formatResolution(3840, 2160)).toBe('4K UHD');
    expect(formatResolution(1920, 1080)).toBe('1080p HD');
  });

  it('detects lossless tracks and builds direct vs FFmpeg transcode URLs', () => {
    expect(isLosslessTrack(makeMedia({ mediaType: 'audio', audioCodec: 'flac' }))).toBe(true);
    expect(isLosslessTrack(makeMedia({ mediaType: 'audio', audioCodec: 'mp3' }))).toBe(false);

    const direct = buildPlaybackUrl(makeMedia({ needsTranscode: false }), SERVER);
    expect(direct.isTranscoded).toBe(false);
    expect(direct.url).toContain('/api/media/stream/m1');

    // Browser-native MKV (8-bit H.264 + AAC) dynamically Direct Plays on Track 0 even on legacy DB rows
    const nativeMkv = buildPlaybackUrl(
      makeMedia({
        filePath: 'D:/Movies/long_3h.mkv',
        videoCodec: 'h264',
        videoPixFmt: 'yuv420p',
        audioCodec: 'aac',
        channels: 1,
        needsTranscode: true,
      }),
      SERVER,
    );
    expect(nativeMkv.isTranscoded).toBe(false);
    expect(nativeMkv.url).toContain('/api/media/stream/m1');

    // Switching to Track 1+ (dubbing track) uses Keyframe-Aligned Fast Remux with millisecond precision
    const dubMkv = buildPlaybackUrl(
      makeMedia({
        filePath: 'D:/Movies/long_3h.mkv',
        videoCodec: 'h264',
        videoPixFmt: 'yuv420p',
        audioCodec: 'aac',
        channels: 1,
        needsTranscode: false,
      }),
      SERVER,
      {
        startSec: 3597.533,
        audioTrackIndex: 1,
        keyframeAligned: true,
      },
    );
    expect(dubMkv.isTranscoded).toBe(true);
    expect(dubMkv.isFastRemux).toBe(true);
    expect(dubMkv.url).toContain('/api/media/transcode/m1');
    expect(dubMkv.url).toContain('t=3597.533');
    expect(dubMkv.url).toContain('kf=1');
    expect(dubMkv.url).toContain('audio=1');

    // AC3 / Hi10P MKV still routes through FFmpeg transcode when FFmpeg is available
    const ac3Mkv = buildPlaybackUrl(
      makeMedia({
        filePath: 'D:/Movies/surround.mkv',
        videoCodec: 'h264',
        videoPixFmt: 'yuv420p',
        audioCodec: 'ac3',
        channels: 6,
        needsTranscode: true,
      }),
      SERVER,
    );
    expect(ac3Mkv.isTranscoded).toBe(true);
    expect(ac3Mkv.isFastRemux).toBe(false);

    // P0-01: When FFmpeg is unavailable, Optimistic Direct Play serves MP4/MKV directly
    // and never routes to dead /api/media/transcode/ endpoints
    const noFfmpegServer: MediaServerInfo = { ...SERVER, ffmpegAvailable: false };
    const unprobedMp4 = buildPlaybackUrl(
      makeMedia({
        filePath: 'D:/Movies/clip.mp4',
        container: 'mp4',
        videoCodec: undefined,
        needsTranscode: false,
      }),
      noFfmpegServer,
    );
    expect(unprobedMp4.isTranscoded).toBe(false);
    expect(unprobedMp4.url).toContain('/api/media/stream/m1');

    const unprobedMkv = buildPlaybackUrl(
      makeMedia({
        filePath: 'D:/Movies/clip.mkv',
        container: 'mkv',
        videoCodec: undefined,
        needsTranscode: true,
      }),
      noFfmpegServer,
    );
    expect(unprobedMkv.isTranscoded).toBe(false);
    expect(unprobedMkv.url).toContain('/api/media/stream/m1');
  });

  it('formats Vietnamese dubbing/commentary audio track labels and channel layouts', () => {
    expect(
      formatAudioTrackLabel({ index: 0, language: 'vie', title: 'Thuyết minh' }, 'vi'),
    ).toBe('Tiếng Việt — Thuyết minh');
    expect(
      formatAudioTrackLabel({ index: 1, language: 'eng', title: null }, 'vi'),
    ).toBe('Tiếng Anh');
    expect(
      formatAudioTrackLabel({ index: 2, language: null, title: 'Lồng tiếng Nam' }, 'vi'),
    ).toBe('Lồng tiếng Nam');
    expect(formatChannelLayout(6)).toBe('5.1');
    expect(formatChannelLayout(2)).toBe('2.0');
  });

  it('adds artwork cache-buster hash that updates when artworkPath changes and builds seek-anchor URLs', () => {
    const url1 = buildArtworkUrl(
      makeMedia({ artworkPath: 'C:/cache/m1.jpg' }),
      SERVER,
    );
    const url2 = buildArtworkUrl(
      makeMedia({ artworkPath: 'C:/cache/m1_tmdb_1700000000.jpg' }),
      SERVER,
    );
    expect(url1).toContain('/api/media/artwork/m1?');
    expect(url1).toContain('v=');
    expect(url2).toContain('v=');
    expect(url1).not.toBe(url2);

    const anchorUrl = buildSeekAnchorUrl('m1', 125.5, SERVER);
    expect(anchorUrl).toBe(
      'http://127.0.0.1:45555/api/media/seek-anchor/m1?token=secret-token&t=125.500',
    );
  });
});
