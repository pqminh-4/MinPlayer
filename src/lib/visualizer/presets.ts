import type {
  VisualizerColorScheme,
  VisualizerMode,
  VisualizerSettings,
  VisualizerStageLayout,
} from '@/types/media';

export type ActiveVisualizerMode = Exclude<VisualizerMode, 'off'>;

export interface VisualizerStyleMeta {
  id: ActiveVisualizerMode;
  layout: 'linear' | 'radial' | 'ambient';
  nameVi: string;
  nameEn: string;
  tagVi: string;
  tagEn: string;
  descVi: string;
  descEn: string;
}

export interface VisualizerPaletteMeta {
  id: VisualizerColorScheme;
  nameVi: string;
  nameEn: string;
  previewGradient: string;
  fixedColors?: [string, string, string];
}

export interface ResolvedVisualizerPalette {
  scheme: VisualizerColorScheme;
  c1: string;
  c2: string;
  c3: string;
  rgb1: [number, number, number];
  rgb2: [number, number, number];
  rgb3: [number, number, number];
  isRainbow: boolean;
  isMono: boolean;
  isLightMode: boolean;
}

export const DEFAULT_VISUALIZER_SETTINGS: VisualizerSettings = {
  colorScheme: 'theme',
  sensitivity: 1.0,
  smoothing: 0.68,
  stageLayout: 'split',
};

export const VISUALIZER_STYLES: VisualizerStyleMeta[] = [
  {
    id: 'prism_bars',
    layout: 'linear',
    nameVi: 'Cột Phổ Gương',
    nameEn: 'Prism Spectrum',
    tagVi: 'Audiophile',
    tagEn: 'Audiophile',
    descVi: 'Phổ tần số logarit kính mờ, đỉnh giữ trọng lực & phản chiếu gương',
    descEn: 'Logarithmic frosted glass bars with gravity peaks & mirror floor',
  },
  {
    id: 'mirror_pulse',
    layout: 'linear',
    nameVi: 'Sóng Đối Xứng',
    nameEn: 'Mirror Pulse',
    tagVi: 'Sôi động',
    tagEn: 'Dynamic',
    descVi: 'Tần số toả từ tâm đối xứng trên dưới kèm tia sáng theo nhịp bass',
    descEn: 'Center-outward mirrored frequency capsules with beat micro-sparks',
  },
  {
    id: 'aurora_silk',
    layout: 'linear',
    nameVi: 'Dải Lụa Cực Quang',
    nameEn: 'Aurora Silk',
    tagVi: 'Mượt mà',
    tagEn: 'Aurora',
    descVi: 'Nhiều lớp dải lụa Bézier uốn lượn phát sáng như cực quang phương Bắc',
    descEn: 'Multi-layered glowing Bézier silk curtains inspired by northern lights',
  },
  {
    id: 'solar_halo',
    layout: 'radial',
    nameVi: 'Vòng Hào Quang',
    nameEn: 'Solar Halo',
    tagVi: 'Đĩa tròn',
    tagEn: 'Radial',
    descVi: 'Tia hào quang & sóng xung kích bass bao quanh đĩa nhạc xoay nhẹ',
    descEn: 'Radiant frequency petals & bass shockwaves around a spinning disc',
  },
  {
    id: 'liquid_wave',
    layout: 'linear',
    nameVi: 'Sóng Thực Studio',
    nameEn: 'Liquid Scope',
    tagVi: 'Phòng thu',
    tagEn: 'Studio',
    descVi: 'Sóng âm thời gian thực khoá pha zero-crossing tách sắc 3 lớp',
    descEn: 'Zero-crossing locked real-time oscilloscope with chromatic threads',
  },
  {
    id: 'orbital_rings',
    layout: 'radial',
    nameVi: 'Vòng Năng Lượng',
    nameEn: 'Orbital Plasma',
    tagVi: 'Nghệ thuật',
    tagEn: 'Plasma',
    descVi: 'Các vòng ánh sáng plasma hữu cơ uốn lượn cộng hưởng quanh trung tâm',
    descEn: 'Organic audio-deformed plasma rings orbiting in harmonic synergy',
  },
  {
    id: 'nebula_particles',
    layout: 'ambient',
    nameVi: 'Hạt Vũ Trụ',
    nameEn: 'Nebula Field',
    tagVi: 'Không gian',
    tagEn: 'Cosmic',
    descVi: 'Bầu trời hạt sao 3D & chòm sao bùng sáng tăng tốc theo nhịp trầm',
    descEn: '3D-depth cosmic starfield with constellation links & bass warp',
  },
  {
    id: 'led_matrix',
    layout: 'linear',
    nameVi: 'Đèn LED Hi-Fi',
    nameEn: 'Hi-Fi LED',
    tagVi: 'Cổ điển',
    tagEn: 'Retro Hi-Fi',
    descVi: 'Cột đèn LED phân đoạn sắc nét phong cách dàn âm thanh phòng thu',
    descEn: 'Segmented glowing studio LED blocks with illuminated peak bricks',
  },
];

export const VISUALIZER_CYCLE_ORDER: VisualizerMode[] = [
  ...VISUALIZER_STYLES.map((s) => s.id),
  'off',
];

export const VISUALIZER_PALETTES: VisualizerPaletteMeta[] = [
  {
    id: 'theme',
    nameVi: 'Theme Aurora',
    nameEn: 'Aurora Theme',
    previewGradient:
      'linear-gradient(135deg, rgb(var(--aurora-1)) 0%, rgb(var(--aurora-2)) 52%, rgb(var(--aurora-3)) 100%)',
  },
  {
    id: 'adaptive',
    nameVi: 'Bìa nhạc',
    nameEn: 'Album Art',
    previewGradient: 'conic-gradient(from 135deg, #2dd4bf, #38bdf8, #a855f7, #fb7185, #2dd4bf)',
  },
  {
    id: 'rainbow',
    nameVi: 'Cầu vồng',
    nameEn: 'Spectrum',
    previewGradient:
      'linear-gradient(135deg, #22d3ee 0%, #34d399 25%, #facc15 50%, #fb7185 75%, #a855f7 100%)',
    fixedColors: ['34 211 238', '250 204 21', '192 132 252'],
  },
  {
    id: 'neon',
    nameVi: 'Cyber Neon',
    nameEn: 'Cyber Neon',
    previewGradient: 'linear-gradient(135deg, #00f5d4 0%, #ff2a85 52%, #8b5cf6 100%)',
    fixedColors: ['0 245 212', '255 42 133', '139 92 246'],
  },
  {
    id: 'sunset',
    nameVi: 'Hoàng hôn',
    nameEn: 'Warm Sunset',
    previewGradient: 'linear-gradient(135deg, #fbbf24 0%, #fb7185 50%, #a855f7 100%)',
    fixedColors: ['251 191 36', '251 113 133', '168 85 247'],
  },
  {
    id: 'mono',
    nameVi: 'Kính đơn sắc',
    nameEn: 'Crystal Mono',
    previewGradient: 'linear-gradient(135deg, #f8fafc 0%, #cbd5e1 55%, #64748b 100%)',
    fixedColors: ['248 250 252', '203 213 225', '148 163 184'],
  },
];

const VALID_MODES = new Set<string>(VISUALIZER_CYCLE_ORDER);
const VALID_SCHEMES = new Set<string>(VISUALIZER_PALETTES.map((p) => p.id));

/**
 * Normalizes persisted VisualizerMode values, transparently migrating legacy v1 names
 * ('ribbon' -> 'aurora_silk', 'bars' -> 'prism_bars', 'orb' -> 'solar_halo').
 */
export function normalizeVisualizerMode(raw: unknown): VisualizerMode {
  if (typeof raw !== 'string') return 'aurora_silk';
  if (raw === 'ribbon') return 'aurora_silk';
  if (raw === 'bars') return 'prism_bars';
  if (raw === 'orb') return 'solar_halo';
  if (VALID_MODES.has(raw)) return raw as VisualizerMode;
  return 'aurora_silk';
}

export function isRadialVisualizerMode(mode: VisualizerMode): boolean {
  return mode === 'solar_halo' || mode === 'orbital_rings';
}

export function getVisualizerStyleMeta(mode: VisualizerMode): VisualizerStyleMeta | null {
  if (mode === 'off') return null;
  return VISUALIZER_STYLES.find((s) => s.id === mode) ?? VISUALIZER_STYLES[0];
}

export function clampVisualizerSettings(
  patch?: Partial<VisualizerSettings> | null,
  base: VisualizerSettings = DEFAULT_VISUALIZER_SETTINGS,
): VisualizerSettings {
  const merged = { ...base, ...(patch ?? {}) };
  const colorScheme: VisualizerColorScheme = VALID_SCHEMES.has(merged.colorScheme)
    ? merged.colorScheme
    : base.colorScheme;
  const sensitivity = Number.isFinite(merged.sensitivity)
    ? Math.max(0.5, Math.min(2.0, Math.round(merged.sensitivity * 100) / 100))
    : base.sensitivity;
  const smoothing = Number.isFinite(merged.smoothing)
    ? Math.max(0.2, Math.min(0.92, Math.round(merged.smoothing * 100) / 100))
    : base.smoothing;
  const stageLayout: VisualizerStageLayout =
    merged.stageLayout === 'stage' ? 'stage' : 'split';
  return { colorScheme, sensitivity, smoothing, stageLayout };
}

export function parseRgbTriplet(triplet: string, fallback: [number, number, number]): [number, number, number] {
  const parts = triplet.trim().split(/[\s,]+/);
  if (parts.length < 3) return fallback;
  const r = Number(parts[0]);
  const g = Number(parts[1]);
  const b = Number(parts[2]);
  if (!Number.isFinite(r) || !Number.isFinite(g) || !Number.isFinite(b)) return fallback;
  return [
    Math.max(0, Math.min(255, Math.round(r))),
    Math.max(0, Math.min(255, Math.round(g))),
    Math.max(0, Math.min(255, Math.round(b))),
  ];
}

function deepenForLightCanvas(rgb: [number, number, number]): [number, number, number] {
  // Keep vivid hue while lowering excessive brightness so bars/waves stay crisp on #F6F7F5
  const luma = (0.299 * rgb[0] + 0.587 * rgb[1] + 0.114 * rgb[2]) / 255;
  if (luma <= 0.56) return rgb;
  const factor = 0.52 / Math.max(0.56, luma);
  return [
    Math.round(rgb[0] * factor),
    Math.round(rgb[1] * factor),
    Math.round(rgb[2] * factor),
  ];
}

export function resolveVisualizerPalette(
  scheme: VisualizerColorScheme,
  themeColors: [string, string, string],
  adaptiveColors: [string, string, string] | null,
  isLightMode = false,
): ResolvedVisualizerPalette {
  let triplets: [string, string, string];
  if (scheme === 'mono' && isLightMode) {
    // High-contrast ink slate palette for Crystal Mono on Warm Porcelain Light canvas
    triplets = ['30 41 59', '51 65 85', '100 116 139'];
  } else if (scheme === 'adaptive' && adaptiveColors) {
    triplets = adaptiveColors;
  } else if (scheme === 'theme' || scheme === 'adaptive') {
    triplets = themeColors;
  } else {
    const def = VISUALIZER_PALETTES.find((p) => p.id === scheme);
    triplets = def?.fixedColors ?? themeColors;
  }

  let rgb1 = parseRgbTriplet(triplets[0], [45, 212, 191]);
  let rgb2 = parseRgbTriplet(triplets[1], [56, 189, 248]);
  let rgb3 = parseRgbTriplet(triplets[2], [129, 140, 248]);

  if (isLightMode && scheme !== 'mono') {
    rgb1 = deepenForLightCanvas(rgb1);
    rgb2 = deepenForLightCanvas(rgb2);
    rgb3 = deepenForLightCanvas(rgb3);
  }

  return {
    scheme,
    c1: `${rgb1[0]} ${rgb1[1]} ${rgb1[2]}`,
    c2: `${rgb2[0]} ${rgb2[1]} ${rgb2[2]}`,
    c3: `${rgb3[0]} ${rgb3[1]} ${rgb3[2]}`,
    rgb1,
    rgb2,
    rgb3,
    isRainbow: scheme === 'rainbow',
    isMono: scheme === 'mono',
    isLightMode,
  };
}

/**
 * Computes an interpolated RGB string (`rgb(r g b / alpha)`) along the active palette
 * for normalized position `t` in [0, 1]. Supports Rainbow HSL mode seamlessly in Dark & Light modes.
 */
export function samplePaletteColor(
  palette: ResolvedVisualizerPalette,
  t: number,
  alpha = 1,
  hueShift = 0,
): string {
  const clamped = Math.max(0, Math.min(1, t));
  if (palette.isRainbow) {
    const hue = (185 + clamped * 235 + hueShift) % 360;
    const sat = palette.isLightMode ? 78 : 92;
    const lit = palette.isLightMode ? 42 : 64;
    return `hsla(${hue.toFixed(1)}, ${sat}%, ${lit}%, ${alpha.toFixed(3)})`;
  }
  const [a, b, localT] =
    clamped < 0.5
      ? [palette.rgb1, palette.rgb2, clamped * 2]
      : [palette.rgb2, palette.rgb3, (clamped - 0.5) * 2];
  const r = Math.round(a[0] + (b[0] - a[0]) * localT);
  const g = Math.round(a[1] + (b[1] - a[1]) * localT);
  const bl = Math.round(a[2] + (b[2] - a[2]) * localT);
  return `rgb(${r} ${g} ${bl} / ${alpha.toFixed(3)})`;
}
