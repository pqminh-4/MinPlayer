import { create } from 'zustand';
import type { AuroraThemeId, LanguageCode, NavSection } from '@/types/media';
import { applyAuroraThemeToDocument, hexToRgbTriplet } from '@/styles/themes';
import { tauriApi } from '@/lib/tauri';

interface ToastMessage {
  id: number;
  message: string;
  tone: 'info' | 'success' | 'error';
}

interface UIState {
  activeNav: NavSection;
  selectedPlaylistId: string;
  sidebarCollapsed: boolean;
  theme: AuroraThemeId;
  language: LanguageCode;
  glassBlur: number;
  auroraIntensity: number;
  audioReactiveAurora: boolean;
  windowVibrancy: boolean;
  minimizeToTray: boolean;
  tmdbApiKey: string;
  ffmpegPath: string;
  adaptiveColors: [string, string, string] | null;
  ambilightColors: [string, string, string] | null;
  alwaysOnTop: boolean;
  miniPlayerOpen: boolean;

  nowPlayingOpen: boolean;
  cinemaOpen: boolean;
  eqOpen: boolean;
  queueOpen: boolean;
  lyricsOpen: boolean;
  commandPaletteOpen: boolean;
  sleepTimerOpen: boolean;
  dragActive: boolean;
  toast: ToastMessage | null;

  setActiveNav: (nav: NavSection) => void;
  setSelectedPlaylistId: (id: string) => void;
  openPlaylistInPage: (playlistId: string) => void;
  toggleSidebar: () => void;
  setTheme: (theme: AuroraThemeId, persist?: boolean) => void;
  setLanguage: (lang: LanguageCode, persist?: boolean) => void;
  setGlassBlur: (blur: number, persist?: boolean) => void;
  setAuroraIntensity: (intensity: number, persist?: boolean) => void;
  setAudioReactiveAurora: (enabled: boolean, persist?: boolean) => void;
  setWindowVibrancy: (enabled: boolean, persist?: boolean) => void;
  setMinimizeToTray: (enabled: boolean, persist?: boolean) => void;
  setTmdbApiKey: (key: string, persist?: boolean) => void;
  setFfmpegPath: (path: string) => void;
  setAdaptiveFromHex: (primary?: string | null, accent?: string | null) => void;
  setAmbilightColors: (colors: [string, string, string] | null) => void;
  toggleAlwaysOnTop: () => void;
  setMiniPlayerOpen: (open: boolean) => void;

  setNowPlayingOpen: (open: boolean) => void;
  setCinemaOpen: (open: boolean) => void;
  setEqOpen: (open: boolean) => void;
  setQueueOpen: (open: boolean) => void;
  setLyricsOpen: (open: boolean) => void;
  setCommandPaletteOpen: (open: boolean) => void;
  setSleepTimerOpen: (open: boolean) => void;
  setDragActive: (active: boolean) => void;
  showToast: (message: string, tone?: 'info' | 'success' | 'error') => void;
  hydrateSettings: (rawSettings: Record<string, string>) => void;
}

let toastSeq = 0;

export const useUIStore = create<UIState>((set, get) => ({
  activeNav: 'home',
  selectedPlaylistId: 'smart:favorites',
  sidebarCollapsed: false,
  theme: 'borealis',
  language: 'vi',
  glassBlur: 28,
  auroraIntensity: 1.0,
  audioReactiveAurora: true,
  windowVibrancy: true,
  minimizeToTray: false,
  tmdbApiKey: '',
  ffmpegPath: '',
  adaptiveColors: null,
  ambilightColors: null,
  alwaysOnTop: false,
  miniPlayerOpen: false,

  nowPlayingOpen: false,
  cinemaOpen: false,
  eqOpen: false,
  queueOpen: false,
  lyricsOpen: false,
  commandPaletteOpen: false,
  sleepTimerOpen: false,
  dragActive: false,
  toast: null,

  setActiveNav: (activeNav) => set({ activeNav, nowPlayingOpen: false }),
  setSelectedPlaylistId: (selectedPlaylistId) => set({ selectedPlaylistId }),
  openPlaylistInPage: (playlistId) =>
    set({ selectedPlaylistId: playlistId, activeNav: 'playlists', nowPlayingOpen: false }),
  toggleSidebar: () => set((s) => ({ sidebarCollapsed: !s.sidebarCollapsed })),

  setTheme: (theme, persist = true) => {
    const { adaptiveColors, glassBlur, auroraIntensity } = get();
    set({ theme });
    applyAuroraThemeToDocument(theme, adaptiveColors, glassBlur, auroraIntensity);
    if (persist) void tauriApi.saveSetting('theme', theme);
  },

  setLanguage: (language, persist = true) => {
    set({ language });
    document.documentElement.lang = language;
    void tauriApi.updateTrayLanguage(language);
    if (persist) void tauriApi.saveSetting('language', language);
  },

  setGlassBlur: (glassBlur, persist = true) => {
    const { theme, adaptiveColors, auroraIntensity } = get();
    set({ glassBlur });
    applyAuroraThemeToDocument(theme, adaptiveColors, glassBlur, auroraIntensity);
    if (persist) void tauriApi.saveSetting('glassBlur', glassBlur);
  },

  setAuroraIntensity: (auroraIntensity, persist = true) => {
    const { theme, adaptiveColors, glassBlur } = get();
    set({ auroraIntensity });
    applyAuroraThemeToDocument(theme, adaptiveColors, glassBlur, auroraIntensity);
    if (persist) void tauriApi.saveSetting('auroraIntensity', auroraIntensity);
  },

  setAudioReactiveAurora: (audioReactiveAurora, persist = true) => {
    set({ audioReactiveAurora });
    if (persist) void tauriApi.saveSetting('audioReactiveAurora', audioReactiveAurora);
  },

  setWindowVibrancy: (windowVibrancy, persist = true) => {
    set({ windowVibrancy });
    void tauriApi.setWindowVibrancy(windowVibrancy);
    if (persist) void tauriApi.saveSetting('windowVibrancy', windowVibrancy);
  },

  setMinimizeToTray: (minimizeToTray, persist = true) => {
    set({ minimizeToTray });
    void tauriApi.setMinimizeToTray(minimizeToTray);
    if (persist) void tauriApi.saveSetting('minimizeToTray', minimizeToTray);
  },

  setTmdbApiKey: (tmdbApiKey, persist = true) => {
    set({ tmdbApiKey });
    if (persist) void tauriApi.saveSetting('tmdbApiKey', tmdbApiKey);
  },

  setFfmpegPath: (ffmpegPath) => set({ ffmpegPath }),

  setAdaptiveFromHex: (primary, accent) => {
    const c1 = hexToRgbTriplet(primary) || '45 212 191';
    const c2 = hexToRgbTriplet(accent) || '56 189 248';
    const c3 = '129 140 248';
    const adaptiveColors: [string, string, string] = [c1, c2, c3];
    set({ adaptiveColors });
    const { theme, glassBlur, auroraIntensity } = get();
    if (theme === 'adaptive') {
      applyAuroraThemeToDocument('adaptive', adaptiveColors, glassBlur, auroraIntensity);
    }
  },

  setAmbilightColors: (ambilightColors) => set({ ambilightColors }),

  toggleAlwaysOnTop: () => {
    const next = !get().alwaysOnTop;
    set({ alwaysOnTop: next });
    tauriApi.windowControls.setAlwaysOnTop(next);
  },

  setMiniPlayerOpen: (miniPlayerOpen) => set({ miniPlayerOpen }),

  setNowPlayingOpen: (nowPlayingOpen) => set({ nowPlayingOpen }),
  setCinemaOpen: (cinemaOpen) => set({ cinemaOpen }),
  setEqOpen: (eqOpen) => set((s) => ({ eqOpen, queueOpen: eqOpen ? false : s.queueOpen })),
  setQueueOpen: (queueOpen) => set((s) => ({ queueOpen, eqOpen: queueOpen ? false : s.eqOpen })),
  setLyricsOpen: (lyricsOpen) => set({ lyricsOpen }),
  setCommandPaletteOpen: (commandPaletteOpen) => set({ commandPaletteOpen }),
  setSleepTimerOpen: (sleepTimerOpen) => set({ sleepTimerOpen }),
  setDragActive: (dragActive) => set({ dragActive }),

  showToast: (message, tone = 'info') => {
    const id = ++toastSeq;
    set({ toast: { id, message, tone } });
    setTimeout(() => {
      if (get().toast?.id === id) {
        set({ toast: null });
      }
    }, 3400);
  },

  hydrateSettings: (raw) => {
    const parse = <T,>(key: string, fallback: T): T => {
      if (!(key in raw)) return fallback;
      try {
        return JSON.parse(raw[key]) as T;
      } catch {
        return fallback;
      }
    };
    const theme = parse<AuroraThemeId>('theme', 'borealis');
    const language = parse<LanguageCode>('language', 'vi');
    const glassBlur = parse<number>('glassBlur', 28);
    const auroraIntensity = parse<number>('auroraIntensity', 1.0);
    const audioReactiveAurora = parse<boolean>('audioReactiveAurora', true);
    const windowVibrancy = parse<boolean>('windowVibrancy', true);
    const minimizeToTray = parse<boolean>('minimizeToTray', false);
    const tmdbApiKey = parse<string>('tmdbApiKey', '');
    const ffmpegPath = parse<string>('ffmpegPath', '');

    set({
      theme,
      language,
      glassBlur,
      auroraIntensity,
      audioReactiveAurora,
      windowVibrancy,
      minimizeToTray,
      tmdbApiKey,
      ffmpegPath,
    });
    document.documentElement.lang = language;
    applyAuroraThemeToDocument(theme, get().adaptiveColors, glassBlur, auroraIntensity);
    void tauriApi.setWindowVibrancy(windowVibrancy);
    void tauriApi.setMinimizeToTray(minimizeToTray);
    void tauriApi.updateTrayLanguage(language);
  },
}));
