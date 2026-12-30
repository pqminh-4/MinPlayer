import { create } from 'zustand';
import type {
  InsightsData,
  LibraryFolder,
  MediaItem,
  MediaServerInfo,
  PlayHistoryItem,
  Playlist,
  ScanProgressEvent,
  SmartPlaylistRule,
} from '@/types/media';
import { isTauriEnv, tauriApi } from '@/lib/tauri';

interface LibraryState {
  serverInfo: MediaServerInfo | null;
  items: MediaItem[];
  folders: LibraryFolder[];
  playlists: Playlist[];
  history: PlayHistoryItem[];
  insights: InsightsData | null;
  scanProgress: ScanProgressEvent | null;
  isLoading: boolean;

  bootstrap: () => Promise<Record<string, string>>;
  refreshLibrary: () => Promise<void>;
  refreshFolders: () => Promise<void>;
  refreshPlaylists: () => Promise<void>;
  refreshInsights: () => Promise<void>;
  setServerInfo: (info: MediaServerInfo) => void;
  setScanProgress: (ev: ScanProgressEvent | null) => void;

  addFolder: (path: string, kind: 'music' | 'video' | 'mixed') => Promise<void>;
  removeFolder: (id: string) => Promise<void>;
  rescanAll: (force?: boolean) => Promise<number>;
  importFiles: (paths: string[]) => Promise<MediaItem[]>;
  addStream: (title: string, url: string, genre?: string) => Promise<MediaItem>;
  batchAddStreams: (
    entries: { title: string; url: string; genre?: string | null }[],
  ) => Promise<number>;
  deleteMediaItem: (id: string) => Promise<void>;
  toggleFavorite: (mediaId: string) => Promise<boolean>;
  updateItemResumeLocally: (mediaId: string, positionMs: number, completed: boolean) => void;
  incrementItemPlayLocally: (mediaId: string) => void;
  replaceItemLocally: (item: MediaItem) => void;

  createPlaylist: (name: string, description?: string) => Promise<Playlist>;
  createPlaylistFromItems: (
    name: string,
    mediaIds: string[],
    description?: string,
  ) => Promise<Playlist>;
  createSmartPlaylist: (
    name: string,
    rule: SmartPlaylistRule,
    description?: string,
  ) => Promise<Playlist>;
  updateSmartPlaylist: (
    id: string,
    name: string,
    rule: SmartPlaylistRule,
    description?: string,
  ) => Promise<Playlist>;
  deletePlaylist: (id: string) => Promise<void>;
  addToPlaylist: (playlistId: string, mediaId: string) => Promise<void>;
  removeFromPlaylist: (playlistId: string, mediaId: string) => Promise<void>;
}

export const useLibraryStore = create<LibraryState>((set, get) => ({
  serverInfo: null,
  items: [],
  folders: [],
  playlists: [],
  history: [],
  insights: null,
  scanProgress: null,
  isLoading: false,

  bootstrap: async () => {
    set({ isLoading: true });
    try {
      const [serverInfo, items, folders, playlists, settings] = await Promise.all([
        tauriApi.getServerInfo(),
        tauriApi.getLibrary(),
        tauriApi.listFolders(),
        tauriApi.listPlaylists(),
        tauriApi.getAllSettings(),
      ]);
      set({ serverInfo, items, folders, playlists, isLoading: false });
      return settings;
    } catch {
      set({ isLoading: false });
      return {};
    }
  },

  refreshLibrary: async () => {
    const items = await tauriApi.getLibrary();
    set({ items });
  },

  refreshFolders: async () => {
    const folders = await tauriApi.listFolders();
    set({ folders });
  },

  refreshPlaylists: async () => {
    const playlists = await tauriApi.listPlaylists();
    set({ playlists });
  },

  refreshInsights: async () => {
    const [insights, rawHistory] = await Promise.all([
      tauriApi.getInsights(),
      tauriApi.getPlayHistory(80),
    ]);
    const map = new Map(get().items.map((i) => [i.id, i]));
    const history = rawHistory.map((h) => ({ ...h, item: map.get(h.mediaId) }));
    set({ insights, history });
  },

  setServerInfo: (serverInfo) => set({ serverInfo }),
  setScanProgress: (scanProgress) => set({ scanProgress }),

  addFolder: async (path, kind) => {
    await tauriApi.addFolder(path, kind);
    await get().refreshFolders();
  },

  removeFolder: async (id) => {
    await tauriApi.removeFolder(id);
    await Promise.all([get().refreshFolders(), get().refreshLibrary()]);
  },

  rescanAll: async (force = true) => {
    const count = await tauriApi.rescanAllFolders(force);
    await Promise.all([get().refreshFolders(), get().refreshLibrary()]);
    return count;
  },

  importFiles: async (paths) => {
    const imported = await tauriApi.importLocalFiles(paths);
    await Promise.all([get().refreshLibrary(), get().refreshFolders()]);
    return imported;
  },

  addStream: async (title, url, genre) => {
    const item = await tauriApi.addStream(title, url, genre);
    if (isTauriEnv()) {
      await get().refreshLibrary();
    } else {
      set((s) => ({ items: [item, ...s.items] }));
    }
    return item;
  },

  batchAddStreams: async (entries) => {
    const added = await tauriApi.batchAddStreams(entries);
    if (added > 0) {
      if (isTauriEnv()) {
        await get().refreshLibrary();
      } else {
        const now = Date.now();
        const existing = new Set(get().items.map((i) => i.streamUrl).filter(Boolean));
        const previewItems: MediaItem[] = [];
        entries.forEach((e, idx) => {
          const u = e.url.trim();
          if (!/^https?:\/\//i.test(u) || existing.has(u)) return;
          existing.add(u);
          previewItems.push({
            id: `preview-stream-${now}-${idx}`,
            streamUrl: u,
            mediaType: 'stream',
            title: e.title.trim() || 'Live Stream',
            genre: e.genre ?? 'IPTV / M3U',
            durationMs: 0,
            fileSize: 0,
            audioTracks: [],
            subtitleTracks: [],
            resumePositionMs: 0,
            completed: false,
            playCount: 0,
            isFavorite: false,
            addedAt: now,
          });
        });
        if (previewItems.length > 0) {
          set((s) => ({ items: [...previewItems, ...s.items] }));
        }
      }
    }
    return added;
  },

  deleteMediaItem: async (id) => {
    await tauriApi.deleteMediaItem(id);
    set((s) => ({ items: s.items.filter((i) => i.id !== id) }));
  },

  toggleFavorite: async (mediaId) => {
    const isFav = await tauriApi.toggleFavorite(mediaId);
    set((s) => ({
      items: s.items.map((i) => (i.id === mediaId ? { ...i, isFavorite: isFav } : i)),
    }));
    return isFav;
  },

  updateItemResumeLocally: (mediaId, positionMs, completed) => {
    set((s) => ({
      items: s.items.map((i) =>
        i.id === mediaId
          ? { ...i, resumePositionMs: positionMs, completed, lastPlayedAt: Date.now() }
          : i,
      ),
    }));
  },

  incrementItemPlayLocally: (mediaId) => {
    set((s) => ({
      items: s.items.map((i) =>
        i.id === mediaId
          ? { ...i, playCount: i.playCount + 1, lastPlayedAt: Date.now() }
          : i,
      ),
    }));
  },

  replaceItemLocally: (updated) => {
    set((s) => ({
      items: s.items.map((i) => (i.id === updated.id ? updated : i)),
    }));
  },

  createPlaylist: async (name, description) => {
    const pl = await tauriApi.createPlaylist(name, description);
    set((s) => ({ playlists: [pl, ...s.playlists] }));
    return pl;
  },

  createPlaylistFromItems: async (name, mediaIds, description) => {
    const pl = await tauriApi.createPlaylistFromItems(name, mediaIds, description);
    set((s) => ({ playlists: [pl, ...s.playlists] }));
    return pl;
  },

  createSmartPlaylist: async (name, rule, description) => {
    const pl = await tauriApi.createSmartPlaylist(name, rule, description);
    set((s) => ({ playlists: [pl, ...s.playlists] }));
    return pl;
  },

  updateSmartPlaylist: async (id, name, rule, description) => {
    const updated = await tauriApi.updateSmartPlaylist(id, name, rule, description);
    set((s) => ({
      playlists: s.playlists.map((p) => (p.id === id ? updated : p)),
    }));
    return updated;
  },

  deletePlaylist: async (id) => {
    await tauriApi.deletePlaylist(id);
    set((s) => ({ playlists: s.playlists.filter((p) => p.id !== id) }));
  },

  addToPlaylist: async (playlistId, mediaId) => {
    await tauriApi.addToPlaylist(playlistId, mediaId);
    await get().refreshPlaylists();
  },

  removeFromPlaylist: async (playlistId, mediaId) => {
    await tauriApi.removeFromPlaylist(playlistId, mediaId);
    await get().refreshPlaylists();
  },
}));
