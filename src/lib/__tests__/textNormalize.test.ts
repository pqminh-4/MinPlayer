import { describe, expect, it } from 'vitest';
import { matchesVietnameseQuery, normalizeVietnamese } from '../textNormalize';

describe('Vietnamese accent-insensitive search normalization', () => {
  it('folds đ/Đ and strips all Vietnamese tone and vowel diacritics', () => {
    expect(normalizeVietnamese('Đường Về Nhà')).toBe('duong ve nha');
    expect(normalizeVietnamese('Giao Hưởng Cực Quang')).toBe('giao huong cuc quang');
    expect(normalizeVietnamese('Sơn Tùng M-TP')).toBe('son tung m-tp');
    expect(normalizeVietnamese('Đêm Đông Lạnh Lẽo')).toBe('dem dong lanh leo');
  });

  it('matches accented Vietnamese text with unaccented or mixed queries', () => {
    expect(matchesVietnameseQuery('Giao Hưởng Cực Quang (Hi-Res)', 'giao huong cuc quang')).toBe(
      true,
    );
    expect(matchesVietnameseQuery('Đường Về Nhà', 'duong ve')).toBe(true);
    expect(matchesVietnameseQuery('Đường Về Nhà', 'ĐƯỜNG')).toBe(true);
    expect(matchesVietnameseQuery('Sơn Tùng M-TP', 'son tung')).toBe(true);
    expect(matchesVietnameseQuery('Sơn Tùng M-TP', 'den vau')).toBe(false);
    expect(matchesVietnameseQuery('Anything', '   ')).toBe(true);
  });
});
