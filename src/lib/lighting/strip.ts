import { rgbToHex } from '$lib/utils/color';

/** A colour as the desktop app reports it: red, green and blue. */
export type Color = readonly [number, number, number];

export interface Meter {
  /** Percent, or null for a light that moves while something is busy. */
  readonly fill: number | null;
  readonly color: Color;
}

/** Something a plugin draws on a light bar, as in src-tauri/src/lighting. */
export type Frame = { readonly meters: readonly Meter[] } | { readonly colors: readonly Color[] };

const DARK: Color = [0, 0, 0];
const BUSY_WIDTH = 5;

const hex = ([r, g, b]: Color) => rgbToHex({ r, g, b });

/**
 * The colours along a bar of `length` LEDs that shows a frame, from left to
 * right: the same drawing as in firmware/nut65/light_bar.h.
 */
export function drawFrame(frame: Frame, length: number, ms = 0): string[] {
  const places = Array.from({ length }, (_, place) => place);
  if ('meters' in frame) {
    const width = Math.floor(length / Math.max(frame.meters.length, 1));
    const head = Math.floor(ms / 40) % width;
    return places.map((place) => {
      const meter = frame.meters[Math.floor(place / width)];
      if (!meter) return hex(DARK);
      const at = place % width;
      const on =
        meter.fill === null
          ? (at + width - head) % width < BUSY_WIDTH
          : at < Math.floor((meter.fill * width + 50) / 100);
      return hex(on ? meter.color : DARK);
    });
  }
  const last = frame.colors.length - 1;
  return places.map((place) => {
    const at = (place * last) / Math.max(length - 1, 1);
    const left = frame.colors[Math.floor(at)] ?? DARK;
    const right = frame.colors[Math.ceil(at)] ?? left;
    const mix = (i: 0 | 1 | 2) => left[i] + (right[i] - left[i]) * (at % 1);
    return hex([mix(0), mix(1), mix(2)]);
  });
}
