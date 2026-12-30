import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { open } from '@tauri-apps/plugin-dialog';
import { openUrl } from '@tauri-apps/plugin-opener';

export interface SetupContext {
  version: string;
  author: string;
  repoUrl: string;
  defaultInstallDir: string;
  existingVersion?: string | null;
  existingInstallDir?: string | null;
  hasEmbeddedPayload: boolean;
  freeDiskBytes: number | null;
  requiredBytes: number;
}

export interface InstallOptions {
  installDir: string;
  createDesktopShortcut: boolean;
  startWithWindows: boolean;
  registerOpenWith: boolean;
  launchAfterInstall: boolean;
  theme: string;
  language: string;
  initialFolder: string | null;
}

export interface InstallProgressEvent {
  stage: 'prepare' | 'install' | 'personalize' | 'done' | 'error';
  percent: number;
  message: string;
}

export function isTauriEnv(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export const setupApi = {
  async getContext(): Promise<SetupContext> {
    if (!isTauriEnv()) {
      return {
        version: '4.4.1',
        author: 'Phan Quốc Minh',
        repoUrl: 'https://github.com/pqminh-4/MinPlayer',
        defaultInstallDir: 'C:\\Users\\User\\AppData\\Local\\MinPlayer',
        existingVersion: null,
        existingInstallDir: null,
        hasEmbeddedPayload: true,
        freeDiskBytes: 128 * 1024 * 1024 * 1024,
        requiredBytes: 95 * 1024 * 1024,
      };
    }
    return invoke<SetupContext>('get_setup_context');
  },

  async checkDiskSpace(path: string): Promise<number | null> {
    if (!isTauriEnv()) return 128 * 1024 * 1024 * 1024;
    return invoke<number | null>('check_disk_space', { path });
  },

  async pickFolder(): Promise<string | null> {
    if (!isTauriEnv()) return 'D:\\Media';
    const picked = await open({ directory: true, multiple: false });
    return typeof picked === 'string' ? picked : null;
  },

  async startInstall(opts: InstallOptions, onSimProgress?: (ev: InstallProgressEvent) => void) {
    if (!isTauriEnv()) {
      const stages: InstallProgressEvent[] = [
        { stage: 'prepare', percent: 22, message: 'Đang giải nén & xác thực chữ ký Ed25519...' },
        { stage: 'install', percent: 58, message: `Đang cài đặt MinPlayer vào ${opts.installDir}...` },
        {
          stage: 'personalize',
          percent: 88,
          message: 'Đang tạo Shortcut, đăng ký Windows Open With & lưu chủ đề Aurora...',
        },
        { stage: 'done', percent: 100, message: 'Cài đặt MinPlayer hoàn tất!' },
      ];
      for (const s of stages) {
        onSimProgress?.(s);
        await new Promise((r) => setTimeout(r, 520));
      }
      return;
    }
    return invoke<void>('start_install', { opts });
  },

  async launchMinPlayer(installDir: string): Promise<void> {
    if (!isTauriEnv()) return;
    return invoke<void>('launch_minplayer', { installDir });
  },

  async setThemeMode(isDark: boolean): Promise<boolean> {
    if (!isTauriEnv()) return false;
    return invoke<boolean>('set_setup_theme_mode', { isDark }).catch(() => false);
  },

  async openExternal(url: string): Promise<void> {
    if (isTauriEnv()) await openUrl(url);
    else window.open(url, '_blank', 'noopener,noreferrer');
  },

  onProgress(cb: (ev: InstallProgressEvent) => void): Promise<UnlistenFn> {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen<InstallProgressEvent>('setup-progress', (e) => cb(e.payload));
  },

  minimize: () => isTauriEnv() && getCurrentWindow().minimize(),
  close: () => isTauriEnv() && getCurrentWindow().close(),
};
