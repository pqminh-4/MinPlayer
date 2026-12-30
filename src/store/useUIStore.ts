import { create } from 'zustand';
import type { AuroraThemeId, LanguageCode, NavSection, StudioThemeMode } from '@/types/media';
import {
  applyStudioThemeToDocument,
  hexToRgbTriplet,
  normalizeStudioTheme,
  resolveEffectiveMode,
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
  audioReactiveAurora: boolean;
  windowVibrancy: boolean;
  micaActive: boolean;
  lowSpec: boolean;
  minimizeToTray: boolean;
  onlineLyricsEnabled: boolean;
  tmdbApiKey: string;
  ffmpegPath: string;
  adaptiveColors: [string, string, string] | null;
  alwaysOnTop: boolean;
  miniPlayerOpen: boolean;

  nowPlayingOpen: boolean;
  cinemaOpen: boolean;
  eqOpen: boolean;
  queueOpen: boolean;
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
  setAudioReactiveAurora: (enabled: boolean, persist?: boolean) => void;
  setWindowVibrancy: (enabled: boolean, persist?: boolean) => void;
  setLowSpec: (enabled: boolean, persist?: boolean) => void;
  setMinimizeToTray: (enabled: boolean, persist?: boolean) => void;
  setOnlineLyricsEnabled: (enabled: boolean, persist?: boolean) => void;
  setTmdbApiKey: (key: string, persist?: boolean) => void;
  setFfmpegPath: (path: string) => void;
  setAdaptiveFromHex: (primary?: string | null, accent?: string | null) => void;
  toggleAlwaysOnTop: () => void;
  setMiniPlayerOpen: (open: boolean) => void;

  setNowPlayingOpen: (open: boolean) => void;
  setCinemaOpen: (open: boolean) => void;
  setEqOpen: (open: boolean) => void;
  setQueueOpen: (open: boolean) => void;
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
  micaActive: boolean;
}) {
  applyStudioThemeToDocument(state.theme, {
    adaptiveTriplets: state.adaptiveColors,
    lowSpec: state.lowSpec,
    micaEnabled: state.windowVibrancy && state.micaActive,
  });
}

function cacheThemeForStartup(theme: StudioThemeMode) {
  try {
    if (typeof localStorage !== 'undefined' && typeof localStorage.setItem === 'function') {
      localStorage.setItem('minplayer_theme_cache', theme);
    }
  } catch {
    // Ignore restricted storage contexts
  }
}

export const useUIStore = create<UIState>((set, get) => ({
  activeNav: 'home',
  selectedPlaylistId: 'smart:favorites',
  sidebarCollapsed: false,
  theme: 'dark',
  language: 'vi',
  audioReactiveAurora: true,
  windowVibrancy: true,
  micaActive: false,
  lowSpec: false,
  minimizeToTray: false,
  onlineLyricsEnabled: true,
  tmdbApiKey: '',
  ffmpegPath: '',
  adaptiveColors: null,
  alwaysOnTop: false,
  miniPlayerOpen: false,

  nowPlayingOpen: false,
  cinemaOpen: false,
  eqOpen: false,
  queueOpen: false,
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
    cacheThemeForStartup(theme);
    syncDocumentAppearance({ ...get(), theme });
    const isDark = resolveEffectiveMode(theme) === 'dark';
    void tauriApi.setWindowThemeMode(isDark).then((micaActive) => {
      set({ micaActive });
      syncDocumentAppearance({ ...get(), micaActive });
    });
    if (persist) void tauriApi.saveSetting('theme', theme);
  },

  setLanguage: (language, persist = true) => {
    set({ language });
    document.documentElement.lang = language;
    void tauriApi.updateTrayLanguage(language);
    if (persist) void tauriApi.saveSetting('language', language);
  },

  setAudioReactiveAurora: (audioReactiveAurora, persist = true) => {
    set({ audioReactiveAurora });
    if (persist) void tauriApi.saveSetting('audioReactiveAurora', audioReactiveAurora);
  },

  setWindowVibrancy: (windowVibrancy, persist = true) => {
    set({ windowVibrancy });
    const state = get();
    const effective = windowVibrancy && !state.lowSpec;
    const isDark = resolveEffectiveMode(state.theme) === 'dark';
    if (!effective) {
      set({ micaActive: false });
      syncDocumentAppearance({ ...get(), windowVibrancy, micaActive: false });
    }
    void tauriApi.setWindowVibrancy(effective, isDark).then((micaActive) => {
      set({ micaActive: effective && micaActive });
      syncDocumentAppearance({ ...get(), windowVibrancy, micaActive: effective && micaActive });
    });
    if (persist) void tauriApi.saveSetting('windowVibrancy', windowVibrancy);
  },

  setLowSpec: (lowSpec, persist = true) => {
    set({ lowSpec });
    const state = get();
    const effective = state.windowVibrancy && !lowSpec;
    const isDark = resolveEffectiveMode(state.theme) === 'dark';
    if (!effective) {
      set({ micaActive: false });
    }
    syncDocumentAppearance({ ...get(), lowSpec, micaActive: effective && state.micaActive });
    void tauriApi.setWindowVibrancy(effective, isDark).then((micaActive) => {
      set({ micaActive: effective && micaActive });
      syncDocumentAppearance({ ...get(), lowSpec, micaActive: effective && micaActive });
    });
    if (persist) void tauriApi.saveSetting('lowSpec', lowSpec);
  },

  setMinimizeToTray: (minimizeToTray, persist = true) => {
    set({ minimizeToTray });
    void tauriApi.setMinimizeToTray(minimizeToTray);
    if (persist) void tauriApi.saveSetting('minimizeToTray', minimizeToTray);
  },

  setOnlineLyricsEnabled: (onlineLyricsEnabled, persist = true) => {
    set({ onlineLyricsEnabled });
    if (persist) void tauriApi.saveSetting('onlineLyricsEnabled', onlineLyricsEnabled);
  },

  setTmdbApiKey: (tmdbApiKey, persist = true) => {
    set({ tmdbApiKey });
    if (persist) void tauriApi.saveSetting('tmdbApiKey', tmdbApiKey);
  },

  setFfmpegPath: (ffmpegPath) => set({ ffmpegPath }),

  setAdaptiveFromHex: (primary, accent) => {
    const c1 = hexToRgbTriplet(primary) || '34 160 107';
    const c2 = hexToRgbTriplet(accent) || '26 127 142';
    const c3 = '91 147 214';
    const adaptiveColors: [string, string, string] = [c1, c2, c3];
    set({ adaptiveColors });
    syncDocumentAppearance({ ...get(), adaptiveColors });
  },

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
    const audioReactiveAurora = parse<boolean>('audioReactiveAurora', true);
    const windowVibrancy = parse<boolean>('windowVibrancy', true);
    const lowSpec = parse<boolean>('lowSpec', false);
    const minimizeToTray = parse<boolean>('minimizeToTray', false);
    const onlineLyricsEnabled = parse<boolean>('onlineLyricsEnabled', true);
    const tmdbApiKey = parse<string>('tmdbApiKey', '');
    const ffmpegPath = parse<string>('ffmpegPath', '');

    set({
      theme,
      language,
      audioReactiveAurora,
      windowVibrancy,
      lowSpec,
      minimizeToTray,
      onlineLyricsEnabled,
      tmdbApiKey,
      ffmpegPath,
    });
    cacheThemeForStartup(theme);
    document.documentElement.lang = language;
    syncDocumentAppearance({
      theme,
      adaptiveColors: get().adaptiveColors,
      lowSpec,
      windowVibrancy,
      micaActive: get().micaActive,
    });
    const isDark = resolveEffectiveMode(theme) === 'dark';
    const effectiveVibrancy = windowVibrancy && !lowSpec;
    void tauriApi.setWindowThemeMode(isDark);
    void tauriApi.setWindowVibrancy(effectiveVibrancy, isDark).then((micaActive) => {
      const active = effectiveVibrancy && micaActive;
      set({ micaActive: active });
      syncDocumentAppearance({ ...get(), micaActive: active });
    });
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
      void tauriApi.setWindowThemeMode(resolveEffectiveMode('system') === 'dark');
    }
  });
}
