import { create } from 'zustand';
import type { AuroraThemeId, LanguageCode, NavSection, StudioThemeMode } from '@/types/media';
import {
  applyStudioThemeToDocument,
  hexToRgbTriplet,
  normalizeStudioTheme,
} from '@/styles/themes';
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
  theme: StudioThemeMode;
  language: LanguageCode;
  glassBlur: number;
  auroraIntensity: number;
  audioReactiveAurora: boolean;
  windowVibrancy: boolean;
  lowSpec: boolean;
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
  setLowSpec: (enabled: boolean, persist?: boolean) => void;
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

function syncDocumentAppearance(state: {
  theme: StudioThemeMode;
  adaptiveColors: [string, string, string] | null;
  lowSpec: boolean;
  windowVibrancy: boolean;
}) {
  applyStudioThemeToDocument(state.theme, {
    adaptiveTriplets: state.adaptiveColors,
    lowSpec: state.lowSpec,
    micaEnabled: state.windowVibrancy,
  });
}

export const useUIStore = create<UIState>((set, get) => ({
  activeNav: 'home',
  selectedPlaylistId: 'smart:favorites',
  sidebarCollapsed: false,
  theme: 'dark',
  language: 'vi',
  glassBlur: 0,
  auroraIntensity: 0.4,
  audioReactiveAurora: false,
  windowVibrancy: true,
  lowSpec: false,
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

  setTheme: (rawTheme, persist = true) => {
    const theme = normalizeStudioTheme(rawTheme);
    set({ theme });
    syncDocumentAppearance({ ...get(), theme });
    if (persist) void tauriApi.saveSetting('theme', theme);
  },

  setLanguage: (language, persist = true) => {
    set({ language });
    document.documentElement.lang = language;
    void tauriApi.updateTrayLanguage(language);
    if (persist) void tauriApi.saveSetting('language', language);
  },

  setGlassBlur: (glassBlur, persist = true) => {
    set({ glassBlur });
    if (persist) void tauriApi.saveSetting('glassBlur', glassBlur);
  },

  setAuroraIntensity: (auroraIntensity, persist = true) => {
    set({ auroraIntensity });
    if (persist) void tauriApi.saveSetting('auroraIntensity', auroraIntensity);
  },

  setAudioReactiveAurora: (audioReactiveAurora, persist = true) => {
    set({ audioReactiveAurora });
    if (persist) void tauriApi.saveSetting('audioReactiveAurora', audioReactiveAurora);
  },

  setWindowVibrancy: (windowVibrancy, persist = true) => {
    set({ windowVibrancy });
    const effective = windowVibrancy && !get().lowSpec;
    void tauriApi.setWindowVibrancy(effective);
    syncDocumentAppearance({ ...get(), windowVibrancy });
    if (persist) void tauriApi.saveSetting('windowVibrancy', windowVibrancy);
  },

  setLowSpec: (lowSpec, persist = true) => {
    set({ lowSpec });
    void tauriApi.setWindowVibrancy(get().windowVibrancy && !lowSpec);
    syncDocumentAppearance({ ...get(), lowSpec });
    if (persist) void tauriApi.saveSetting('lowSpec', lowSpec);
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
    const c1 = hexToRgbTriplet(primary) || '52 211 153';
    const c2 = hexToRgbTriplet(accent) || '16 185 129';
    const c3 = '148 163 184';
    const adaptiveColors: [string, string, string] = [c1, c2, c3];
    set({ adaptiveColors });
    syncDocumentAppearance({ ...get(), adaptiveColors });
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
    const theme = normalizeStudioTheme(parse<string>('theme', 'dark'));
    const language = parse<LanguageCode>('language', 'vi');
    const glassBlur = parse<number>('glassBlur', 0);
    const auroraIntensity = parse<number>('auroraIntensity', 0.4);
    const audioReactiveAurora = parse<boolean>('audioReactiveAurora', false);
    const windowVibrancy = parse<boolean>('windowVibrancy', true);
    const lowSpec = parse<boolean>('lowSpec', false);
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
      lowSpec,
      minimizeToTray,
      tmdbApiKey,
      ffmpegPath,
    });
    document.documentElement.lang = language;
    syncDocumentAppearance({
      theme,
      adaptiveColors: get().adaptiveColors,
      lowSpec,
      windowVibrancy,
    });
    void tauriApi.setWindowVibrancy(windowVibrancy && !lowSpec);
    void tauriApi.setMinimizeToTray(minimizeToTray);
    void tauriApi.updateTrayLanguage(language);
  },
}));

// Automatically react to Windows Light/Dark changes when mode is 'system'
if (typeof window !== 'undefined' && window.matchMedia) {
  const media = window.matchMedia('(prefers-color-scheme: light)');
  media.addEventListener('change', () => {
    const state = useUIStore.getState();
    if (state.theme === 'system') {
      syncDocumentAppearance(state);
    }
  });
}
