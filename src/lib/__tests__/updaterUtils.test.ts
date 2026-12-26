import { describe, expect, it } from 'vitest';
import {
  compareSemver,
  formatBytes,
  formatDownloadSpeed,
  normalizeVersion,
  parseReleaseNotes,
  shouldNotifyUpdate,
} from '../updaterUtils';

describe('updaterUtils', () => {
  it('normalizes and compares semver versions accurately', () => {
    expect(normalizeVersion('v1.2.3')).toBe('1.2.3');
    expect(compareSemver('1.0.0', '1.1.0')).toBeGreaterThan(0);
    expect(compareSemver('v1.9.9', 'v2.0.0')).toBeGreaterThan(0);
    expect(compareSemver('1.2.0', '1.2.0')).toBe(0);
    expect(compareSemver('1.2.0', '1.1.9')).toBeLessThan(0);
    expect(compareSemver('1.1.0-beta.1', '1.1.0')).toBeGreaterThan(0);
  });

  it('respects skipped version on silent checks while allowing manual checks', () => {
    expect(shouldNotifyUpdate('1.1.0', '1.1.0', true)).toBe(false);
    expect(shouldNotifyUpdate('v1.1.0', '1.1.0', true)).toBe(false);
    expect(shouldNotifyUpdate('1.2.0', '1.1.0', true)).toBe(true);
    expect(shouldNotifyUpdate('1.1.0', '1.1.0', false)).toBe(true);
    expect(shouldNotifyUpdate('1.1.0', null, true)).toBe(true);
  });

  it('formats download bytes and speeds cleanly', () => {
    expect(formatBytes(0)).toBe('0 B');
    expect(formatBytes(42_800_000)).toBe('40.8 MB');
    expect(formatDownloadSpeed(6 * 1024 * 1024)).toBe('6.0 MB/s');
  });

  it('parses GitHub Release markdown notes into clean sections', () => {
    const md = `
### Tính Năng Mới
- Tự động cập nhật 1 chạm
* Hỗ trợ ký số Ed25519

### Sửa Lỗi
- Sửa lỗi phụ đề ASS
`;
    const sections = parseReleaseNotes(md);
    expect(sections).toHaveLength(2);
    expect(sections[0].heading).toBe('Tính Năng Mới');
    expect(sections[0].items).toEqual([
      'Tự động cập nhật 1 chạm',
      'Hỗ trợ ký số Ed25519',
    ]);
    expect(sections[1].heading).toBe('Sửa Lỗi');
    expect(sections[1].items).toEqual(['Sửa lỗi phụ đề ASS']);
  });
});
