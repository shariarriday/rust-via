import type { Hsv, Rgb } from '$lib/utils/color';

/*
 * The 8-bit arithmetic of QMK (lib8tion and quantum/color.c), wrap-around and
 * rounding included, so effects come out in the very colours the firmware shows.
 */

export const u8 = (value: number) => value & 0xff;
const i8 = (value: number) => (value << 24) >> 24;

/** `value * scale / 256` for bytes. */
export const scale8 = (value: number, scale: number) => (u8(value) * u8(scale)) >> 8;

/** `scale8` for the 16-bit timer. */
export const scale16by8 = (value: number, scale: number) => ((value & 0xffff) * u8(scale)) >> 8;

export const abs8 = (value: number) => i8(Math.abs(i8(value)));

export const sqrt16 = (value: number) => Math.floor(Math.sqrt(value & 0xffff));

const SINE = [0, 49, 49, 41, 90, 27, 117, 10] as const;

/** A sine wave over 0-255, as a byte around 128. */
export function sin8(angle: number): number {
  const theta = u8(angle);
  const falling = (theta & 0x40) !== 0;
  const offset = (falling ? 255 - theta : theta) & 0x3f;
  const step = (offset & 0x0f) + (falling ? 1 : 0);
  const section = (offset >> 4) * 2;
  const y = SINE[section]! + ((SINE[section + 1]! * step) >> 4);
  return u8((theta & 0x80 ? -y : y) + 128);
}

export const cos8 = (angle: number) => sin8(angle + 64);

/** The direction of (dx, dy) as a byte: 64 is a quarter turn. */
export function atan2(dy: number, dx: number): number {
  if (dy === 0) return dx >= 0 ? 0 : 128;
  const y = Math.abs(dy);
  const angle =
    dx >= 0
      ? 32 - Math.trunc((32 * (dx - y)) / (dx + y))
      : 96 - Math.trunc((32 * (dx + y)) / (y - dx));
  return u8(dy < 0 ? -angle : angle);
}

export function hsvToLed({ h, s, v }: Hsv): Rgb {
  if (s === 0) return { r: v, g: v, b: v };
  const region = Math.floor((h * 6) / 255);
  const rest = u8((h * 2 - region * 85) * 3);
  const p = (v * (255 - s)) >> 8;
  const q = (v * (255 - ((s * rest) >> 8))) >> 8;
  const t = (v * (255 - ((s * (255 - rest)) >> 8))) >> 8;
  const [r, g, b] = [
    [v, t, p],
    [q, v, p],
    [p, v, t],
    [p, q, v],
    [t, p, v],
    [v, p, q],
    [v, t, p],
  ][region] as [number, number, number];
  return { r, g, b };
}
