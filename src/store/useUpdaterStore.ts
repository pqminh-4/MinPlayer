import { create } from 'zustand';
import { check, type Update } from '@tauri-apps/plugin-updater';
import { relaunch } from '@tauri-apps/plugin-process';
import { isTauriEnv, tauriApi } from '@/lib/tauri';
import { audioEngine } from '@/lib/audioEngine';
import { shouldNotifyUpdate } from '@/lib/updaterUtils';
import { getTranslations } from '@/i18n/translations';
import { usePlayerStore, isVideoLikeItem } from './usePlayerStore';
import { useUIStore } from './useUIStore';

export type UpdaterStatus =
  | 'idle'
  | 'checking'
  | 'available'
  | 'up_to_date'
  | 'downloading'
  | 'verifying'
  | 'installing'
  | 'restarting'
  | 'error';

export interface AvailableUpdateInfo {
  version: string;
  date?: string;
  body?: string;
  isSimulated?: boolean;
}

export interface UpdateDownloadProgress {
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number;
  speedBytesPerSec: number;
}

interface UpdaterState {
  status: UpdaterStatus;
  currentVersion: string;
  availableUpdate: AvailableUpdateInfo | null;
  progress: UpdateDownloadProgress;
  errorMessage: string | null;

  autoCheckEnabled: boolean;
  skippedVersion: string | null;
  lastCheckedAt: number | null;
  modalOpen: boolean;
  bannerDismissed: boolean;

  initVersion: () => Promise<void>;
  hydrateUpdaterSettings: (raw: Record<string, string>) => void;
  setAutoCheckEnabled: (enabled: boolean, persist?: boolean) => void;
  setModalOpen: (open: boolean) => void;
  dismissBanner: () => void;

  checkForUpdates: (opts?: { silent?: boolean }) => Promise<void>;
  startUpdateInstall: () => Promise<void>;
  skipCurrentUpdate: () => void;
  clearSkippedVersion: () => void;
  triggerSimulatedUpdate: () => void;
}

let activeNativeUpdate: Update | null = null;
let simulationCancelFlag = false;

const EMPTY_PROGRESS: UpdateDownloadProgress = {
  downloadedBytes: 0,
  totalBytes: null,
  percent: 0,
  speedBytesPerSec: 0,
};

function isUpdaterBusy(status: UpdaterStatus): boolean {
  return (
    status === 'checking' ||
    status === 'downloading' ||
    status === 'verifying' ||
    status === 'installing' ||
    status === 'restarting'
  );
}

export const useUpdaterStore = create<UpdaterState>((set, get) => ({
  status: 'idle',
  currentVersion: '1.2.1',
  availableUpdate: null,
  progress: EMPTY_PROGRESS,
  errorMessage: null,

  autoCheckEnabled: true,
  skippedVersion: null,
  lastCheckedAt: null,
  modalOpen: false,
  bannerDismissed: false,

  initVersion: async () => {
    const v = await tauriApi.getAppVersion();
    set({ currentVersion: v });
  },

  hydrateUpdaterSettings: (raw) => {
    const parse = <T,>(key: string, fb: T): T => {
      if (!(key in raw)) return fb;
      try {
        return JSON.parse(raw[key]) as T;
      } catch {
        return fb;
      }
    };
    set({
      autoCheckEnabled: parse<boolean>('autoCheckUpdates', true),
      skippedVersion: parse<string | null>('skippedUpdateVersion', null),
      lastCheckedAt: parse<number | null>('lastUpdateCheckAt', null),
    });
  },

  setAutoCheckEnabled: (autoCheckEnabled, persist = true) => {
    set({ autoCheckEnabled });
    if (persist) void tauriApi.saveSetting('autoCheckUpdates', autoCheckEnabled);
  },

  setModalOpen: (modalOpen) => set({ modalOpen }),
  dismissBanner: () => set({ bannerDismissed: true }),

  checkForUpdates: async (opts) => {
    const silent = Boolean(opts?.silent);
    if (isUpdaterBusy(get().status)) {
      return;
    }

    const t = getTranslations(useUIStore.getState().language);
    set({ status: 'checking', errorMessage: null });
    const now = Date.now();

    if (!isTauriEnv()) {
      set({ status: 'up_to_date', lastCheckedAt: now });
      void tauriApi.saveSetting('lastUpdateCheckAt', now);
      if (!silent) {
        useUIStore.getState().showToast(t.updater.webPreviewToast, 'info');
      }
      return;
    }

    try {
      const update = await check();
      set({ lastCheckedAt: now });
      void tauriApi.saveSetting('lastUpdateCheckAt', now);

      if (!update) {
        activeNativeUpdate = null;
        set({ status: 'up_to_date', availableUpdate: null });
        if (!silent) {
          useUIStore.getState().showToast(t.updater.upToDateToast, 'success');
        }
        return;
      }

      activeNativeUpdate = update;
      const info: AvailableUpdateInfo = {
        version: update.version,
        date: update.date,
        body: update.body,
        isSimulated: false,
      };

      const notify = shouldNotifyUpdate(update.version, get().skippedVersion, silent);
      set({
        status: 'available',
        availableUpdate: info,
        bannerDismissed: !notify,
        modalOpen: !silent,
      });
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      if (silent) {
        set({ status: 'idle', errorMessage: null });
      } else {
        set({ status: 'error', errorMessage: msg });
        useUIStore.getState().showToast(`${t.updater.checkFailedPrefix}: ${msg}`, 'error');
      }
    }
  },

  startUpdateInstall: async () => {
    const { availableUpdate, status } = get();
    if (!availableUpdate || isUpdaterBusy(status)) return;

    const ui = useUIStore.getState();
    const t = getTranslations(ui.language);
    const prevMinimizeToTray = ui.minimizeToTray;

    // 1. Pre-update safety hook
    const player = usePlayerStore.getState();
    if (player.currentItem && isVideoLikeItem(player.currentItem) && player.currentTime > 2) {
      const posMs = Math.floor(player.currentTime * 1000);
      const completed = player.duration > 0 && player.currentTime / player.duration >= 0.94;
      await tauriApi.updateResumeProgress(player.currentItem.id, posMs, completed).catch(() => {});
    }
    audioEngine.pauseAudio();
    player.setIsPlayingExternal(false);
    await tauriApi.prepareForUpdate().catch(() => {});

    // 2. Simulated Dev Preview Update Flow
    if (availableUpdate.isSimulated) {
      simulationCancelFlag = false;
      const totalBytes = 42_800_000;
      set({
        status: 'downloading',
        errorMessage: null,
        progress: { downloadedBytes: 0, totalBytes, percent: 0, speedBytesPerSec: 0 },
      });

      const steps = 22;
      for (let i = 1; i <= steps; i++) {
        if (simulationCancelFlag) {
          void tauriApi.setMinimizeToTray(prevMinimizeToTray);
          return;
        }
        await new Promise((r) => setTimeout(r, 140));
        const ratio = i / steps;
        const downloaded = Math.round(totalBytes * ratio);
        const speed = 11_500_000 + Math.sin(i * 0.9) * 2_400_000;
        set({
          progress: {
            downloadedBytes: downloaded,
            totalBytes,
            percent: Math.round(ratio * 100),
            speedBytesPerSec: speed,
          },
        });
      }

      set({ status: 'verifying' });
      await new Promise((r) => setTimeout(r, 650));
      set({ status: 'installing' });
      await new Promise((r) => setTimeout(r, 850));
      set({ status: 'restarting' });
      await new Promise((r) => setTimeout(r, 900));

      void tauriApi.setMinimizeToTray(prevMinimizeToTray);
      set({
        status: 'up_to_date',
        currentVersion: availableUpdate.version,
        availableUpdate: null,
        modalOpen: false,
        bannerDismissed: true,
        progress: EMPTY_PROGRESS,
      });
      useUIStore
        .getState()
        .showToast(`${t.updater.simSuccessToast} v${availableUpdate.version} (Ed25519 Verified)!`, 'success');
      return;
    }

    // 3. Real Signed Tauri v2 Updater Download + Verify + NSIS Passive Install
    if (!activeNativeUpdate) {
      void tauriApi.setMinimizeToTray(prevMinimizeToTray);
      set({ status: 'error', errorMessage: t.updater.sessionExpired });
      return;
    }

    set({
      status: 'downloading',
      errorMessage: null,
      progress: EMPTY_PROGRESS,
    });

    let downloaded = 0;
    let total: number | null = null;
    let lastTickMs = performance.now();
    let bytesSinceTick = 0;
    let smoothedSpeed = 0;

    try {
      await activeNativeUpdate.downloadAndInstall((event) => {
        if (event.event === 'Started') {
          total = event.data.contentLength ?? null;
          downloaded = 0;
          lastTickMs = performance.now();
          bytesSinceTick = 0;
          set({
            status: 'downloading',
            progress: {
              downloadedBytes: 0,
              totalBytes: total,
              percent: 0,
              speedBytesPerSec: 0,
            },
          });
        } else if (event.event === 'Progress') {
          const chunk = event.data.chunkLength;
          downloaded += chunk;
          bytesSinceTick += chunk;
          const now = performance.now();
          const dt = (now - lastTickMs) / 1000;
          if (dt >= 0.25) {
            const instSpeed = bytesSinceTick / dt;
            smoothedSpeed = smoothedSpeed === 0 ? instSpeed : smoothedSpeed * 0.65 + instSpeed * 0.35;
            lastTickMs = now;
            bytesSinceTick = 0;
          }
          const percent = total && total > 0 ? Math.min(100, Math.round((downloaded / total) * 100)) : 0;
          set({
            status: 'downloading',
            progress: {
              downloadedBytes: downloaded,
              totalBytes: total,
              percent,
              speedBytesPerSec: smoothedSpeed,
            },
          });
        } else if (event.event === 'Finished') {
          set({
            status: 'installing',
            progress: {
              downloadedBytes: total ?? downloaded,
              totalBytes: total ?? downloaded,
              percent: 100,
              speedBytesPerSec: 0,
            },
          });
        }
      });

      set({ status: 'restarting' });
      await relaunch();
    } catch (err) {
      // Restore minimizeToTray so tray behavior isn't silently broken after a failed update
      void tauriApi.setMinimizeToTray(prevMinimizeToTray);
      const msg = err instanceof Error ? err.message : String(err);
      set({ status: 'error', errorMessage: msg });
      useUIStore.getState().showToast(`${t.updater.updateFailedPrefix}: ${msg}`, 'error');
    }
  },

  skipCurrentUpdate: () => {
    const v = get().availableUpdate?.version ?? null;
    if (!v) return;
    simulationCancelFlag = true;
    const t = getTranslations(useUIStore.getState().language);
    set({
      skippedVersion: v,
      modalOpen: false,
      bannerDismissed: true,
      status: 'idle',
    });
    void tauriApi.saveSetting('skippedUpdateVersion', v);
    useUIStore.getState().showToast(`${t.updater.skippedToast} v${v}`, 'info');
  },

  clearSkippedVersion: () => {
    const t = getTranslations(useUIStore.getState().language);
    set({ skippedVersion: null });
    void tauriApi.saveSetting('skippedUpdateVersion', null);
    useUIStore.getState().showToast(t.updater.restoredSkippedToast, 'info');
  },

  triggerSimulatedUpdate: () => {
    activeNativeUpdate = null;
    const parts = get()
      .currentVersion.replace(/^v/i, '')
      .split('.')
      .map((n) => parseInt(n, 10) || 0);
    const nextSimVersion = `${parts[0] || 1}.${(parts[1] || 0) + 1}.0`;
    set({
      status: 'available',
      errorMessage: null,
      progress: EMPTY_PROGRESS,
      bannerDismissed: false,
      modalOpen: false,
      lastCheckedAt: Date.now(),
      availableUpdate: {
        version: nextSimVersion,
        date: new Date().toISOString(),
        isSimulated: true,
        body: `### What's New
- Ed25519 cryptographically signed 1-click Auto-Updater (NSIS Passive, no UAC).
- Verified GPU Hardware Encoder support (NVENC / QSV / AMF) with automatic software fallback.
- Enhanced Cinema Pro subtitle & keyframe-accurate MKV seeking.`,
      },
    });
  },
}));
