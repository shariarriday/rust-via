import type { PickerCategory, PickerItem } from './codec';

/**
 * Finds picker items whose QMK name, legends or description contain the query
 * (case-insensitive): the legends shown, and those of a US keyboard. Each keycode appears once, in category order.
 */
export function searchPickerItems(
  categories: readonly PickerCategory[],
  query: string,
): PickerItem[] {
  const needle = query.trim().toLowerCase();
  if (!needle) return [];
  const seen = new Set<number>();
  const results: PickerItem[] = [];
  for (const item of categories.flatMap((category) => category.items)) {
    if (seen.has(item.code)) continue;
    const haystack = `${item.name} ${item.label} ${item.sublabel} ${item.us} ${item.title}`;
    if (haystack.toLowerCase().includes(needle)) {
      seen.add(item.code);
      results.push(item);
    }
  }
  return results;
}
