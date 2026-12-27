import type { Color, Frame } from '$lib/lighting/strip';
import { hexToRgb, hsvToRgb, rgbToHsv } from '$lib/utils/color';

/** Settings of the system monitor (src-tauri/src/plugins/system.rs). */
export interface SystemSettings {
  measure: 'temperature' | 'load';
  chips: 'both' | 'cpu' | 'gpu';
  style: 'color' | 'fill';
  /** Degrees Celsius that show the cool and the hot colour. */
  cool: number;
  hot: number;
  coolColor: string;
  hotColor: string;
  keys: boolean;
}

/** Null for what the computer does not tell. */
export interface Chip {
  /** Degrees Celsius. */
  readonly temperature: number | null;
  /** Percent. */
  readonly load: number | null;
}

export interface Vitals {
  readonly cpu: Chip;
  readonly gpu: Chip;
}

export const DEFAULT_SYSTEM: SystemSettings = {
  measure: 'temperature',
  chips: 'both',
  style: 'color',
  cool: 40,
  hot: 85,
  coolColor: '#0090ff',
  hotColor: '#ff1800',
  keys: true,
};

/** Such as `52 °C · 14% busy`. */
export function describeChip({ temperature, load }: Chip): string {
  const parts = [
    temperature === null ? 'temperature unknown' : `${Math.round(temperature)} °C`,
    ...(load === null ? [] : [`${Math.round(load)}% busy`]),
  ];
  return parts.join(' · ');
}

/** 0 when cool or idle, 1 when hot or busy. */
function heat(chip: Chip, { measure, cool, hot }: SystemSettings): number | null {
  const value =
    measure === 'load'
      ? chip.load && chip.load / 100
      : chip.temperature && (chip.temperature - cool) / (hot - cool);
  return value === null ? null : Math.min(1, Math.max(0, value));
}

/** The colour `part` of the way between two, through the hues that lie between them. */
function between(from: string, to: string, part: number): Color {
  const [a, b] = [from, to].map((hex) => rgbToHsv(hexToRgb(hex) ?? { r: 0, g: 0, b: 0 }));
  const mix = (x: number, y: number) => x + (y - x) * part;
  const {
    r,
    g,
    b: blue,
  } = hsvToRgb({ h: mix(a!.h, b!.h), s: mix(a!.s, b!.s), v: mix(a!.v, b!.v) });
  return [r, g, blue];
}

/** What the plugin draws on the light bar, or null without any reading. */
export function systemFrame(settings: SystemSettings, vitals: Vitals): Frame | null {
  const chips = {
    both: [vitals.cpu, vitals.gpu],
    cpu: [vitals.cpu],
    gpu: [vitals.gpu],
  }[settings.chips];
  const shown = chips.map((chip) => heat(chip, settings)).filter((value) => value !== null);
  if (!shown.length) return null;
  return {
    meters: shown.map((value) => ({
      fill: settings.style === 'color' ? 100 : Math.round(Math.max(value, 0.05) * 100),
      color: between(settings.coolColor, settings.hotColor, value),
    })),
  };
}
