import { describe, expect, it } from 'vitest';
import { TRANSLATIONS } from '../translations';

function collectKeys(obj: Record<string, unknown>, prefix = ''): string[] {
  const keys: string[] = [];
  for (const [k, v] of Object.entries(obj)) {
    const path = prefix ? `${prefix}.${k}` : k;
    if (v && typeof v === 'object' && !Array.isArray(v)) {
      keys.push(...collectKeys(v as Record<string, unknown>, path));
    } else {
      keys.push(path);
    }
  }
  return keys.sort();
}

describe('TRANSLATIONS parity', () => {
  it('has identical keys between Vietnamese and English dictionaries', () => {
    const viKeys = collectKeys(TRANSLATIONS.vi as unknown as Record<string, unknown>);
    const enKeys = collectKeys(TRANSLATIONS.en as unknown as Record<string, unknown>);
    expect(viKeys).toEqual(enKeys);
  });
});
