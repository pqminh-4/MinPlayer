import { invoke } from '@tauri-apps/api/core';
import { getVersion } from '@tauri-apps/api/app';
import { listen, emit, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { open } from '@tauri-apps/plugin-dialog';
import { openUrl } from '@tauri-apps/plugin-opener';
import type {
  GlobalShortcutsConfig,
  InsightsData,
  LibraryFolder,
  MediaItem,
  MediaServerInfo,
  PlayHistoryItem,
  Playlist,
  ScanProgressEvent,
  SmartPlaylistRule,
} from '@/types/media';

export const DEFAULT_GLOBAL_SHORTCUTS: GlobalShortcutsConfig = {
  playPause: 'MediaPlayPause',
  next: 'MediaTrackNext',
  prev: 'MediaTrackPrevious',
  toggleMini: 'Alt+Shift+M',
};

function parseM3uTextLocal(content: string): ParsedM3uEntry[] {
  const entries: ParsedM3uEntry[] = [];
  let pendingTitle: string | null = null;
  let pendingGroup: string | null = null;
  let pendingLogo: string | null = null;

  for (const rawLine of content.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line) continue;
    if (line.startsWith('#EXTINF:')) {
      const commaIdx = line.indexOf(',');
      if (commaIdx >= 0) {
        const title = line.slice(commaIdx + 1).trim();
        if (title) pendingTitle = title;
      }
      const grpMatch = line.match(/group-title="([^"]+)"/i);
      pendingGroup = grpMatch ? grpMatch[1] : null;
      const logoMatch = line.match(/tvg-logo="([^"]+)"/i);
      pendingLogo = logoMatch ? logoMatch[1] : null;
    } else if (!line.startsWith('#') && /^https?:\/\//i.test(line)) {
      entries.push({
        title: pendingTitle || line.split('/').pop() || 'Live Stream',
        url: line,
        group: pendingGroup,
        logo: pendingLogo,
      });
      pendingTitle = null;
      pendingGroup = null;
      pendingLogo = null;
    }
  }
  return entries;
}

export function isTauriEnv(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export interface LyricsLookupResponse {
  source: 'local' | 'embedded' | 'lrclib' | 'none';
  syncedLyrics?: string | null;
  plainLyrics?: string | null;
}

export interface ParsedM3uEntry {
  title: string;
  url: string;
  group?: string | null;
  logo?: string | null;
}

export interface CacheStats {
  artworkBytes: number;
  storyboardBytes: number;
  subtitleBytes: number;
  totalBytes: number;
  fileCount: number;
}

export const tauriApi = {
  async getServerInfo(): Promise<MediaServerInfo> {
    if (!isTauriEnv()) {
      return {
        baseUrl: '',
        token: 'preview',
        ffmpegAvailable: false,
        ffmpegVersion: null,
        hwEncoder: null,
      };
    }
    return invoke<MediaServerInfo>('get_server_info');
  },

  async updateFfmpegPath(customPath: string): Promise<MediaServerInfo> {
    return invoke<MediaServerInfo>('update_ffmpeg_path', { customPath });
  },

  async getLibrary(mediaType?: string): Promise<MediaItem[]> {
    if (!isTauriEnv()) return [];
    return invoke<MediaItem[]>('get_library', { mediaType: mediaType ?? null });
  },

  async refreshMediaTracks(mediaId: string): Promise<MediaItem | null> {
    if (!isTauriEnv()) return null;
    return invoke<MediaItem>('refresh_media_tracks', { mediaId });
  },

  async searchLibrary(query: string, limit = 30): Promise<MediaItem[]> {
    if (!isTauriEnv()) return [];
    return invoke<MediaItem[]>('search_library', { query, limit });
  },

  async listFolders(): Promise<LibraryFolder[]> {
    if (!isTauriEnv()) return [];
    return invoke<LibraryFolder[]>('list_folders');
  },

  async addFolder(path: string, kind: 'music' | 'video' | 'mixed'): Promise<LibraryFolder> {
    return invoke<LibraryFolder>('add_folder', { path, kind });
  },

  async removeFolder(id: string): Promise<void> {
    return invoke('remove_folder', { id });
  },

  async rescanAllFolders(force = true): Promise<number> {
    if (!isTauriEnv()) return 0;
    return invoke<number>('rescan_all_folders', { force });
  },

  async importLocalFiles(paths: string[]): Promise<MediaItem[]> {
    if (!isTauriEnv()) return [];
    return invoke<MediaItem[]>('import_local_files', { paths });
  },

  async addStream(title: string, url: string, genre?: string): Promise<MediaItem> {
    if (!isTauriEnv()) {
      return {
        id: `preview-stream-${Date.now()}`,
        streamUrl: url,
        mediaType: 'stream',
        title,
        genre: genre ?? 'Online Stream',
        durationMs: 0,
        fileSize: 0,
        audioTracks: [],
        subtitleTracks: [],
        resumePositionMs: 0,
        completed: false,
        playCount: 0,
        isFavorite: false,
        addedAt: Date.now(),
      };
    }
    return invoke<MediaItem>('add_stream', { title, url, genre: genre ?? null });
  },

  async batchAddStreams(
    entries: { title: string; url: string; genre?: string | null }[],
  ): Promise<number> {
    if (!isTauriEnv()) return entries.filter((e) => /^https?:\/\//i.test(e.url.trim())).length;
    return invoke<number>('batch_add_streams', { entries });
  },

  async deleteMediaItem(id: string): Promise<void> {
    if (!isTauriEnv()) return;
    return invoke('delete_media_item', { id });
  },

  async parseM3uFile(path: string): Promise<ParsedM3uEntry[]> {
    if (!isTauriEnv()) return [];
    return invoke<ParsedM3uEntry[]>('parse_m3u_file', { path });
  },

  async parseM3uText(content: string): Promise<ParsedM3uEntry[]> {
    if (!isTauriEnv()) return parseM3uTextLocal(content);
    return invoke<ParsedM3uEntry[]>('parse_m3u_text', { content });
  },

  async toggleFavorite(mediaId: string): Promise<boolean> {
    if (!isTauriEnv()) return true;
    return invoke<boolean>('toggle_favorite', { mediaId });
  },

  async updateResumeProgress(
    mediaId: string,
    positionMs: number,
    completed: boolean,
  ): Promise<void> {
    if (!isTauriEnv()) return;
    return invoke('update_resume_progress', { mediaId, positionMs, completed });
  },

  async recordPlay(mediaId: string, durationListenedMs: number): Promise<void> {
    if (!isTauriEnv()) return;
    return invoke('record_play', { mediaId, durationListenedMs });
  },

  async listPlaylists(): Promise<Playlist[]> {
    if (!isTauriEnv()) return [];
    return invoke<Playlist[]>('list_playlists');
  },

  async createPlaylist(name: string, description?: string): Promise<Playlist> {
    if (!isTauriEnv()) {
      const now = Date.now();
      return {
        id: `preview-pl-${now}`,
        name,
        description: description ?? null,
        isSmart: false,
        smartRule: null,
        itemIds: [],
        createdAt: now,
        updatedAt: now,
      };
    }
    return invoke<Playlist>('create_playlist', { name, description: description ?? null });
  },

  async createPlaylistFromItems(
    name: string,
    mediaIds: string[],
    description?: string,
  ): Promise<Playlist> {
    if (!isTauriEnv()) {
      const now = Date.now();
      return {
        id: `preview-pl-${now}`,
        name,
        description: description ?? null,
        isSmart: false,
        smartRule: null,
        itemIds: Array.from(new Set(mediaIds)),
        createdAt: now,
        updatedAt: now,
      };
    }
    return invoke<Playlist>('create_playlist_from_items', {
      name,
      description: description ?? null,
      mediaIds,
    });
  },

  async createSmartPlaylist(
    name: string,
    smartRule: SmartPlaylistRule,
    description?: string,
  ): Promise<Playlist> {
    if (!isTauriEnv()) {
      const now = Date.now();
      return {
        id: `preview-smart-${now}`,
        name,
        description: description ?? null,
        isSmart: true,
        smartRule,
        itemIds: [],
        createdAt: now,
        updatedAt: now,
      };
    }
    return invoke<Playlist>('create_smart_playlist', {
      name,
      description: description ?? null,
      smartRule,
    });
  },

  async updateSmartPlaylist(
    id: string,
    name: string,
    smartRule: SmartPlaylistRule,
    description?: string,
  ): Promise<Playlist> {
    if (!isTauriEnv()) {
      const now = Date.now();
      return {
        id,
        name,
        description: description ?? null,
        isSmart: true,
        smartRule,
        itemIds: [],
        createdAt: now,
        updatedAt: now,
      };
    }
    return invoke<Playlist>('update_smart_playlist', {
      id,
      name,
      description: description ?? null,
      smartRule,
    });
  },

  async deletePlaylist(id: string): Promise<void> {
    if (!isTauriEnv()) return;
    return invoke('delete_playlist', { id });
  },

  async addToPlaylist(playlistId: string, mediaId: string): Promise<void> {
    return invoke('add_to_playlist', { playlistId, mediaId });
  },

  async removeFromPlaylist(playlistId: string, mediaId: string): Promise<void> {
    return invoke('remove_from_playlist', { playlistId, mediaId });
  },

  async getPlayHistory(limit = 80): Promise<PlayHistoryItem[]> {
    if (!isTauriEnv()) return [];
    return invoke<PlayHistoryItem[]>('get_play_history', { limit });
  },

  async getInsights(): Promise<InsightsData | null> {
    if (!isTauriEnv()) return null;
    return invoke<InsightsData>('get_insights');
  },

  async getAllSettings(): Promise<Record<string, string>> {
    if (!isTauriEnv()) return {};
    return invoke<Record<string, string>>('get_all_settings');
  },

  async saveSetting(key: string, value: unknown): Promise<void> {
    if (!isTauriEnv()) {
      try {
        if (typeof localStorage !== 'undefined' && typeof localStorage.setItem === 'function') {
          localStorage.setItem(`minplayer_${key}`, JSON.stringify(value));
        }
      } catch {
        // Ignore unavailable storage in headless/test runtimes
      }
      return;
    }
    return invoke('save_setting', { key, valueJson: JSON.stringify(value) });
  },

  async readTextFile(path: string): Promise<string> {
    return invoke<string>('read_text_file', { path });
  },

  async pickAndReadLyricsFile(): Promise<string | null> {
    if (!isTauriEnv()) return null;
    return invoke<string | null>('pick_and_read_lyrics_file');
  },

  async lookupLyrics(mediaId: string, allowOnline = true): Promise<LyricsLookupResponse> {
    if (!isTauriEnv()) return { source: 'none' };
    return invoke<LyricsLookupResponse>('lookup_media_lyrics', { mediaId, allowOnline });
  },

  async enrichTmdbPoster(
    mediaId: string,
    apiKey: string,
    language?: string,
  ): Promise<MediaItem> {
    return invoke<MediaItem>('enrich_tmdb_poster', {
      mediaId,
      apiKey,
      language: language ?? null,
    });
  },

  async saveVideoScreenshot(dataUrl: string, title: string): Promise<string> {
    return invoke<string>('save_video_screenshot', { dataUrl, title });
  },

  async getCacheStats(): Promise<CacheStats> {
    if (!isTauriEnv()) {
      return { artworkBytes: 0, storyboardBytes: 0, subtitleBytes: 0, totalBytes: 0, fileCount: 0 };
    }
    return invoke<CacheStats>('get_cache_stats');
  },

  async clearMediaCache(): Promise<number> {
    if (!isTauriEnv()) return 0;
    return invoke<number>('clear_media_cache');
  },

  async setWindowVibrancy(enabled: boolean, isDark?: boolean | null): Promise<boolean> {
    if (!isTauriEnv()) return false;
    return invoke<boolean>('set_window_vibrancy', { enabled, isDark: isDark ?? null }).catch(
      () => false,
    );
  },

  async setWindowThemeMode(isDark: boolean | null): Promise<boolean> {
    if (!isTauriEnv()) return false;
    return invoke<boolean>('set_window_theme_mode', { isDark }).catch(() => false);
  },

  async revealMainWindow(): Promise<void> {
    if (!isTauriEnv()) return;
    await invoke('reveal_main_window').catch(() => {});
  },

  async setMinimizeToTray(enabled: boolean): Promise<void> {
    if (!isTauriEnv()) return;
    return invoke('set_minimize_to_tray', { enabled });
  },

  async prepareForUpdate(): Promise<void> {
    if (!isTauriEnv()) return;
    return invoke('prepare_for_update');
  },

  async consumeSetupSeed(): Promise<{
    theme?: string | null;
    language?: string | null;
    initialFolder?: string | null;
  } | null> {
    if (!isTauriEnv()) return null;
    return invoke('consume_setup_seed');
  },

  async takeStartupFiles(): Promise<string[]> {
    if (!isTauriEnv()) return [];
    return invoke<string[]>('take_startup_files');
  },

  async getAppVersion(): Promise<string> {
    if (!isTauriEnv()) return '4.4.1';
    try {
      return await getVersion();
    } catch {
      return '4.4.1';
    }
  },

  async openExternalUrl(url: string): Promise<void> {
    if (isTauriEnv()) {
      await openUrl(url);
    } else {
      window.open(url, '_blank', 'noopener,noreferrer');
    }
  },

  async toggleMiniPlayer(): Promise<boolean> {
    if (!isTauriEnv()) return false;
    return invoke<boolean>('toggle_mini_player');
  },

  async updateTrayLanguage(language: string): Promise<void> {
    if (!isTauriEnv()) return;
    await invoke('update_tray_language', { language }).catch(() => {});
  },

  async getGlobalShortcuts(): Promise<GlobalShortcutsConfig> {
    if (!isTauriEnv()) {
      try {
        const raw = localStorage.getItem('minplayer_globalShortcuts');
        if (raw) return { ...DEFAULT_GLOBAL_SHORTCUTS, ...(JSON.parse(raw) as Partial<GlobalShortcutsConfig>) };
      } catch {
        // Ignore unavailable localStorage
      }
      return { ...DEFAULT_GLOBAL_SHORTCUTS };
    }
    return invoke<GlobalShortcutsConfig>('get_global_shortcuts');
  },

  async updateGlobalShortcuts(config: GlobalShortcutsConfig): Promise<GlobalShortcutsConfig> {
    if (!isTauriEnv()) {
      try {
        localStorage.setItem('minplayer_globalShortcuts', JSON.stringify(config));
      } catch {
        // Ignore unavailable localStorage
      }
      return config;
    }
    return invoke<GlobalShortcutsConfig>('update_global_shortcuts', { config });
  },

  // Native File / Folder Dialogs
  async pickFolder(): Promise<string | null> {
    if (!isTauriEnv()) return null;
    const res = await open({ directory: true, multiple: false });
    return typeof res === 'string' ? res : null;
  },

  async pickMediaFiles(): Promise<string[]> {
    if (!isTauriEnv()) return [];
    const res = await open({
      multiple: true,
      filters: [
        {
          name: 'Media Files',
          extensions: [
            'mp3', 'flac', 'wav', 'ogg', 'opus', 'm4a', 'aac', 'wma',
            'mp4', 'mkv', 'webm', 'avi', 'mov', 'm4v', 'ts', 'wmv',
          ],
        },
      ],
    });
    if (!res) return [];
    return Array.isArray(res) ? res : [res];
  },

  async pickSubtitleFile(): Promise<string | null> {
    if (!isTauriEnv()) return null;
    const res = await open({
      multiple: false,
      filters: [{ name: 'Subtitles', extensions: ['srt', 'vtt', 'ass', 'ssa'] }],
    });
    return typeof res === 'string' ? res : null;
  },

  async pickLyricsFile(): Promise<string | null> {
    if (!isTauriEnv()) return null;
    const res = await open({
      multiple: false,
      filters: [{ name: 'Lyrics', extensions: ['lrc', 'txt'] }],
    });
    return typeof res === 'string' ? res : null;
  },

  async pickFfmpegExe(): Promise<string | null> {
    if (!isTauriEnv()) return null;
    const res = await open({
      multiple: false,
      filters: [{ name: 'FFmpeg Executable', extensions: ['exe'] }],
    });
    return typeof res === 'string' ? res : null;
  },

  async pickM3uFile(): Promise<string | null> {
    if (!isTauriEnv()) return null;
    const res = await open({
      multiple: false,
      filters: [{ name: 'M3U Playlist', extensions: ['m3u', 'm3u8'] }],
    });
    return typeof res === 'string' ? res : null;
  },

  // Window Helpers
  windowControls: {
    minimize: () => isTauriEnv() && getCurrentWindow().minimize(),
    toggleMaximize: () => isTauriEnv() && getCurrentWindow().toggleMaximize(),
    close: () => isTauriEnv() && getCurrentWindow().close(),
    setAlwaysOnTop: (flag: boolean) => isTauriEnv() && getCurrentWindow().setAlwaysOnTop(flag),
    setFullscreen: (flag: boolean) => isTauriEnv() && getCurrentWindow().setFullscreen(flag),
    startDragging: () => isTauriEnv() && getCurrentWindow().startDragging(),
  },

  // Event Helpers
  onScanProgress(cb: (ev: ScanProgressEvent) => void): Promise<UnlistenFn> {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen<ScanProgressEvent>('scan-progress', (e) => cb(e.payload));
  },

  onServerInfoUpdated(cb: (info: MediaServerInfo) => void): Promise<UnlistenFn> {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen<MediaServerInfo>('server-info-updated', (e) => cb(e.payload));
  },

  onLibraryUpdated(cb: () => void): Promise<UnlistenFn> {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen('library-updated', () => cb());
  },

  onTrayAction(cb: (action: string) => void): Promise<UnlistenFn> {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen<string>('tray-action', (e) => cb(e.payload));
  },

  onOpenFiles(cb: (paths: string[]) => void): Promise<UnlistenFn> {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen<string[]>('open-files', (e) => cb(e.payload));
  },

  onMiniVisibility(cb: (visible: boolean) => void): Promise<UnlistenFn> {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen<boolean>('mini-visibility', (e) => cb(e.payload));
  },

  emitEvent: <T,>(event: string, payload: T) => {
    if (!isTauriEnv()) return Promise.resolve();
    return emit(event, payload);
  },

  listenEvent: <T,>(event: string, cb: (payload: T) => void): Promise<UnlistenFn> => {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen<T>(event, (e) => cb(e.payload));
  },
};
