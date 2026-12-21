/** QMK uses 8-bit HSV: hue, saturation and value are all 0-255. */
export interface Hsv {
  readonly h: number;
  readonly s: number;
  readonly v: number;
}

export interface Rgb {
  readonly r: number;
  readonly g: number;
  readonly b: number;
}

const clampByte = (value: number) => Math.min(255, Math.max(0, Math.round(value)));

export function hsvToRgb({ h, s, v }: Hsv): Rgb {
  const hue = ((h % 256) / 256) * 6;
  const sat = s / 255;
  const val = v / 255;
  const sector = Math.floor(hue);
  const fraction = hue - sector;
  const p = val * (1 - sat);
  const q = val * (1 - sat * fraction);
  const t = val * (1 - sat * (1 - fraction));
  const [r, g, b] = [
    [val, t, p],
    [q, val, p],
    [p, val, t],
    [p, q, val],
    [t, p, val],
    [val, p, q],
  ][sector % 6] as [number, number, number];
  return { r: clampByte(r * 255), g: clampByte(g * 255), b: clampByte(b * 255) };
}

export function rgbToHsv({ r, g, b }: Rgb): Hsv {
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const delta = max - min;
  let hue = 0;
  if (delta > 0) {
    if (max === r) hue = ((g - b) / delta + 6) % 6;
    else if (max === g) hue = (b - r) / delta + 2;
    else hue = (r - g) / delta + 4;
  }
  return {
    h: clampByte((hue / 6) * 256) % 256,
    s: max === 0 ? 0 : clampByte((delta / max) * 255),
    v: clampByte(max),
  };
}

export function rgbToHex({ r, g, b }: Rgb): string {
  return `#${[r, g, b].map((c) => clampByte(c).toString(16).padStart(2, '0')).join('')}`;
}

export function hexToRgb(hex: string): Rgb | null {
  const match = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!match?.[1]) return null;
  const value = Number.parseInt(match[1], 16);
  return { r: (value >> 16) & 0xff, g: (value >> 8) & 0xff, b: value & 0xff };
}
