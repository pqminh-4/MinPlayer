import type { AuroraThemeId, StudioThemeMode } from '@/types/media';

export interface StudioThemeOption {
  id: StudioThemeMode;
  nameVi: string;
  nameEn: string;
  descriptionVi: string;
  descriptionEn: string;
  swatchBg: string;
  swatchSurface: string;
  swatchAccent: string;
}

export const STUDIO_THEMES: StudioThemeOption[] = [
  {
    id: 'dark',
    nameVi: 'Than Chì Tối (Dark Studio)',
    nameEn: 'Neutral Graphite',
    descriptionVi: 'Bề mặt than chì trung tính, tối ưu cho nghe nhạc & xem phim',
    descriptionEn: 'Neutral graphite darkroom tuned for music & cinema',
    swatchBg: '#111214',
    swatchSurface: '#1A1B1E',
    swatchAccent: '#34D399',
  },
  {
    id: 'light',
    nameVi: 'Sứ Ấm Sáng (Warm Porcelain)',
    nameEn: 'Warm Porcelain',
    descriptionVi: 'Nền sứ ấm thanh sạch, viền mảnh tự nhiên cho không gian ban ngày',
    descriptionEn: 'Clean warm alabaster canvas with crisp ink contrast for daytime',
    swatchBg: '#FAF9F6',
    swatchSurface: '#FFFFFF',
    swatchAccent: '#15803D',
  },
  {
    id: 'system',
    nameVi: 'Theo Hệ Thống (System)',
    nameEn: 'Match Windows',
    descriptionVi: 'Tự động đồng bộ chế độ Sáng / Tối theo cài đặt Windows 11',
    descriptionEn: 'Automatically follows your Windows 11 appearance preference',
    swatchBg: 'linear-gradient(135deg, #FAF9F6 50%, #111214 50%)',
    swatchSurface: '#27292E',
    swatchAccent: '#10B981',
  },
];

// Backward-compatible export for command palette / legacy callers
export const AURORA_THEMES = STUDIO_THEMES;

export function normalizeStudioTheme(raw?: string | null): StudioThemeMode {
  if (raw === 'light' || raw === 'dark' || raw === 'system') return raw;
  return 'dark';
}

export function resolveEffectiveMode(mode: StudioThemeMode): 'dark' | 'light' {
  if (mode === 'light' || mode === 'dark') return mode;
  if (typeof window !== 'undefined' && window.matchMedia) {
    return window.matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark';
  }
  return 'dark';
}

export function hexToRgbTriplet(hex?: string | null): string | null {
  if (!hex) return null;
  const cleaned = hex.replace('#', '').trim();
  if (cleaned.length !== 6) return null;
  const r = parseInt(cleaned.slice(0, 2), 16);
  const g = parseInt(cleaned.slice(2, 4), 16);
  const b = parseInt(cleaned.slice(4, 6), 16);
  if ([r, g, b].some((n) => Number.isNaN(n))) return null;
  return `${r} ${g} ${b}`;
}

export function applyStudioThemeToDocument(
  themeId: AuroraThemeId,
  options?: {
    adaptiveTriplets?: [string, string, string] | null;
    lowSpec?: boolean;
    micaEnabled?: boolean;
  },
) {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  const mode = normalizeStudioTheme(themeId);
  const resolved = resolveEffectiveMode(mode);

  root.setAttribute('data-theme', mode);
  root.setAttribute('data-mode', resolved);
  root.setAttribute('data-low-spec', options?.lowSpec ? 'true' : 'false');
  root.setAttribute('data-mica', options?.micaEnabled && !options?.lowSpec ? 'true' : 'false');
  root.classList.toggle('dark', resolved === 'dark');

  // Keep subtle Forest Emerald triplets for visualizer 'theme' palette
  if (resolved === 'light') {
    root.style.setProperty('--aurora-1', '21 128 61');
    root.style.setProperty('--aurora-2', '16 185 129');
    root.style.setProperty('--aurora-3', '100 116 139');
  } else {
    root.style.setProperty('--aurora-1', '52 211 153');
    root.style.setProperty('--aurora-2', '16 185 129');
    root.style.setProperty('--aurora-3', '148 163 184');
  }

  if (options?.adaptiveTriplets) {
    root.style.setProperty('--album-tint', options.adaptiveTriplets[0]);
  }
}

export function applyAuroraThemeToDocument(
  themeId: AuroraThemeId,
  adaptiveTriplets?: [string, string, string] | null,
  _blurPx = 0,
  _intensity = 1.0,
  lowSpec = false,
  micaEnabled = true,
) {
  applyStudioThemeToDocument(themeId, { adaptiveTriplets, lowSpec, micaEnabled });
}
