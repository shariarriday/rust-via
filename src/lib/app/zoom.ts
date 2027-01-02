/** What a key asks for: everything larger, smaller, or as it was. */
export type ZoomKey = 'larger' | 'smaller' | 'usual';

export const USUAL_SIZE = 100;
/** In percent, as in a browser. */
const SIZES = [50, 67, 80, 90, USUAL_SIZE, 110, 125, 150, 175, 200];

/** The keys that change the size in every browser: Ctrl with plus, minus or 0. */
export function zoomKey(event: {
  ctrlKey: boolean;
  altKey: boolean;
  key: string;
  code: string;
}): ZoomKey | null {
  const { ctrlKey, altKey, key, code } = event;
  // AltGr counts as both, and types something.
  if (!ctrlKey || altKey) return null;
  // By its place, too, as French keyboards need Shift for digits.
  if (key === '0' || code === 'Digit0') return 'usual';
  // Where plus needs Shift, it is on the key of the equals sign.
  if (key === '+' || key === '=') return 'larger';
  return key === '-' ? 'smaller' : null;
}

export function nextSize(now: number, key: ZoomKey): number {
  if (key === 'usual') return USUAL_SIZE;
  return SIZES[SIZES.indexOf(now) + (key === 'larger' ? 1 : -1)] ?? now;
}

/** The size that was remembered, if it makes sense. */
export const sizeFrom = (saved: string | null | undefined): number =>
  SIZES.find((size) => String(size) === saved) ?? USUAL_SIZE;
