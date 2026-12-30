import { describe, expect, it } from 'vitest';
import { SETUP_I18N, SETUP_THEMES } from '../i18n';

const MIN_REQUIRED_BYTES = 95 * 1024 * 1024;

function evaluateDiskStatus(freeBytes: number | null): 'invalid' | 'insufficient' | 'ok' {
  if (freeBytes === null) return 'invalid';
  if (freeBytes < MIN_REQUIRED_BYTES) return 'insufficient';
  return 'ok';
}

describe('Aurora Setup i18n & disk validation', () => {
  it('maintains strict key parity between Vietnamese and English translations', () => {
    const viKeys = Object.keys(SETUP_I18N.vi).sort();
    const enKeys = Object.keys(SETUP_I18N.en).sort();
    expect(viKeys).toEqual(enKeys);

    for (const key of viKeys as (keyof typeof SETUP_I18N.vi)[]) {
      expect(SETUP_I18N.vi[key].trim().length).toBeGreaterThan(0);
      expect(SETUP_I18N.en[key].trim().length).toBeGreaterThan(0);
    }
  });

  it('defines all three theme modes with localized labels', () => {
    expect(SETUP_THEMES.map((t) => t.id)).toEqual(['dark', 'light', 'system']);
    for (const theme of SETUP_THEMES) {
      expect(theme.nameVi.length).toBeGreaterThan(0);
      expect(theme.nameEn.length).toBeGreaterThan(0);
    }
  });

  it('distinguishes invalid drive paths from low disk space', () => {
    expect(evaluateDiskStatus(null)).toBe('invalid');
    expect(evaluateDiskStatus(0)).toBe('insufficient');
    expect(evaluateDiskStatus(MIN_REQUIRED_BYTES - 1)).toBe('insufficient');
    expect(evaluateDiskStatus(MIN_REQUIRED_BYTES)).toBe('ok');
    expect(evaluateDiskStatus(20 * 1024 * 1024 * 1024)).toBe('ok');
  });
});
