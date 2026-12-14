import type { LayoutKey } from '$lib/definition/types';

/** Gap between neighbouring keycaps, in pixels. */
export const KEY_GAP = 4;

/** Width of the keyboard case around the keys, in key units. */
export const CASE_PADDING = 0.4;

/** CSS for a key's main rectangle and optional secondary rectangle. */
export interface KeyBox {
  readonly style: string;
  readonly secondary: string | null;
}

const px = (value: number) => `${Math.round(value * 100) / 100}px`;

/** Absolute-positioning styles for a key at the given unit size. */
export function keyBox(key: LayoutKey, unit: number): KeyBox {
  const rotation = key.r
    ? `transform-origin:${px((key.rx - key.x) * unit)} ${px((key.ry - key.y) * unit)};` +
      `transform:rotate(${key.r}deg);`
    : '';
  const style =
    `left:${px(key.x * unit)};top:${px(key.y * unit)};` +
    `width:${px(key.w * unit - KEY_GAP)};height:${px(key.h * unit - KEY_GAP)};${rotation}`;
  const hasSecondary = key.x2 !== 0 || key.y2 !== 0 || key.w2 !== key.w || key.h2 !== key.h;
  const secondary = hasSecondary
    ? `left:${px(key.x2 * unit)};top:${px(key.y2 * unit)};` +
      `width:${px(key.w2 * unit - KEY_GAP)};height:${px(key.h2 * unit - KEY_GAP)};`
    : null;
  return { style, secondary };
}

/** Largest whole-pixel key unit that fits `layoutWidth` units into `available` pixels. */
export function fitUnit(layoutWidth: number, available: number, maxUnit: number): number {
  if (layoutWidth <= 0 || available <= 0) return maxUnit;
  return Math.max(24, Math.min(maxUnit, Math.floor(available / layoutWidth)));
}
