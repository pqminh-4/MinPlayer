import type { AuroraThemeId } from '@/types/media';

export interface AuroraThemeDef {
  id: AuroraThemeId;
  nameVi: string;
  nameEn: string;
  descriptionVi: string;
  descriptionEn: string;
  c1: string; // space-separated RGB "45 212 191"
  c2: string;
  c3: string;
  accentHex: string;
  previewGradient: string;
}

export const AURORA_THEMES: AuroraThemeDef[] = [
  {
    id: 'borealis',
    nameVi: 'Cực Quang Lam (Borealis)',
    nameEn: 'Borealis Cyan',
    descriptionVi: 'Xanh cực quang, băng lam và chàm sâu tương lai',
    descriptionEn: 'Signature aurora teal, glacial cyan, and deep indigo',
    c1: '45 212 191',
    c2: '56 189 248',
    c3: '129 140 248',
    accentHex: '#2dd4bf',
    previewGradient: 'linear-gradient(135deg, #2dd4bf 0%, #38bdf8 50%, #6366f1 100%)',
  },
  {
    id: 'nebula',
    nameVi: 'Tinh Vân Tím (Nebula)',
    nameEn: 'Nebula Violet',
    descriptionVi: 'Tím vũ trụ, hồng magenta và điện quang cyan',
    descriptionEn: 'Cosmic violet, luminous magenta, and electric cyan',
    c1: '168 85 247',
    c2: '236 72 153',
    c3: '34 211 238',
    accentHex: '#c084fc',
    previewGradient: 'linear-gradient(135deg, #a855f7 0%, #ec4899 52%, #22d3ee 100%)',
  },
  {
    id: 'solar',
    nameVi: 'Nhật Thực Hồng (Solar Rose)',
    nameEn: 'Solar Rose',
    descriptionVi: 'Hồng san hô, hổ phách ấm và mận điện ảnh',
    descriptionEn: 'Warm rose quartz, amber glow, and cinematic plum',
    c1: '251 113 133',
    c2: '245 158 11',
    c3: '147 51 234',
    accentHex: '#fb7185',
    previewGradient: 'linear-gradient(135deg, #fb7185 0%, #f59e0b 50%, #9333ea 100%)',
  },
  {
    id: 'emerald',
    nameVi: 'Ngọc Lục Bảo (Emerald Prism)',
    nameEn: 'Emerald Prism',
    descriptionVi: 'Lục bảo sâu lắng, bạc hà và đại dương đêm',
    descriptionEn: 'Deep jade, luminous mint, and midnight ocean',
    c1: '16 185 129',
    c2: '52 211 153',
    c3: '2 132 199',
    accentHex: '#34d399',
    previewGradient: 'linear-gradient(135deg, #10b981 0%, #34d399 48%, #0284c7 100%)',
  },
  {
    id: 'obsidian',
    nameVi: 'Vàng Hắc Diện (Obsidian Gold)',
    nameEn: 'Obsidian Gold',
    descriptionVi: 'Vàng champagne, bạch kim và than chì sang trọng',
    descriptionEn: 'Champagne gold, brushed platinum, and hi-fi obsidian',
    c1: '234 179 8',
    c2: '245 158 11',
    c3: '148 163 184',
    accentHex: '#facc15',
    previewGradient: 'linear-gradient(135deg, #eab308 0%, #f59e0b 45%, #94a3b8 100%)',
  },
  {
    id: 'adaptive',
    nameVi: 'Thích Ứng Thông Minh (Adaptive)',
    nameEn: 'Adaptive Aurora',
    descriptionVi: 'Tự đổi sắc cực quang theo bìa nhạc và khung hình phim',
    descriptionEn: 'Dynamically adapts aurora light to current album art or cinema frame',
    c1: '56 189 248',
    c2: '168 85 247',
    c3: '45 212 191',
    accentHex: '#38bdf8',
    previewGradient: 'conic-gradient(from 120deg, #2dd4bf, #38bdf8, #a855f7, #fb7185, #2dd4bf)',
  },
];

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

export function applyAuroraThemeToDocument(
  themeId: AuroraThemeId,
  adaptiveTriplets?: [string, string, string] | null,
  blurPx = 28,
  intensity = 1.0,
) {
  const root = document.documentElement;
  root.setAttribute('data-theme', themeId);
  root.style.setProperty('--glass-blur', `${blurPx}px`);
  root.style.setProperty('--aurora-intensity', String(intensity));

  const theme = AURORA_THEMES.find((t) => t.id === themeId) ?? AURORA_THEMES[0];
  if (themeId === 'adaptive' && adaptiveTriplets) {
    root.style.setProperty('--aurora-1', adaptiveTriplets[0]);
    root.style.setProperty('--aurora-2', adaptiveTriplets[1]);
    root.style.setProperty('--aurora-3', adaptiveTriplets[2]);
  } else {
    root.style.setProperty('--aurora-1', theme.c1);
    root.style.setProperty('--aurora-2', theme.c2);
    root.style.setProperty('--aurora-3', theme.c3);
  }
}
