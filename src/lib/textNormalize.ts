/**
 * Folds Vietnamese diacritics (including đ/Đ and double-accented vowels) and standard
 * Latin accents into lowercase ASCII for accent- and case-insensitive search across the UI.
 */
export function normalizeVietnamese(input: string): string {
  if (!input) return '';
  return input
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .replace(/[đĐ]/g, 'd')
    .toLowerCase();
}

export function matchesVietnameseQuery(
  haystack: string | null | undefined,
  query: string,
): boolean {
  const normalizedQuery = normalizeVietnamese(query).trim();
  if (!normalizedQuery) return true;
  if (!haystack) return false;
  return normalizeVietnamese(haystack).includes(normalizedQuery);
}
