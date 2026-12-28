import type { LayoutKey } from '$lib/definition/types';
import { typing, type Point } from '$lib/lighting/qmk/effects';
import { hsvToLed, scale16by8 } from '$lib/lighting/qmk/math';
import type { Rgb } from '$lib/utils/color';
import type { LightBar } from './light-bar';
import { KeyboardModel, type LightBarModel } from './model';

/*
 * The Weikav (LEKU) NUT65, from its firmware source:
 * https://github.com/hangshengkeji/qmk_firmware/tree/3164abd395cd9396c54d6a7df4a03af3db45b8e2/keyboards/leku/nut65
 */

const range = (from: number, to: number) => {
  const step = to < from ? -1 : 1;
  return Array.from({ length: Math.abs(to - from) + 1 }, (_, i) => from + i * step);
};

/** Each key's LED, by row and column. */
const KEY_LEDS: readonly (readonly (number | null)[])[] = [
  range(56, 70),
  [...range(5, 0), ...range(55, 47)],
  [6, ...range(34, 44), null, 45, 46],
  [33, null, ...range(32, 20)],
  [7, 8, 9, null, null, 12, null, null, null, null, ...range(15, 19)],
];
const ROW_Y = [0, 13, 26, 38, 51, 64];

const keymapOf = (...rows: string[]) => rows.join(' ').split(' ');

const MAIN_ROWS = [
  'KC_ESC KC_1 KC_2 KC_3 KC_4 KC_5 KC_6 KC_7 KC_8 KC_9 KC_0 KC_MINS KC_EQL KC_BSPC KC_INS',
  'KC_TAB KC_Q KC_W KC_E KC_R KC_T KC_Y KC_U KC_I KC_O KC_P KC_LBRC KC_RBRC KC_BSLS KC_DEL',
  'KC_CAPS KC_A KC_S KC_D KC_F KC_G KC_H KC_J KC_K KC_L KC_SCLN KC_QUOT - KC_ENT KC_PGUP',
  'KC_LSFT - KC_Z KC_X KC_C KC_V KC_B KC_N KC_M KC_COMM KC_DOT KC_SLSH KC_RSFT KC_UP KC_PGDN',
];
const FN_ROWS = [
  '- KC_F1 KC_F2 KC_F3 KC_F4 KC_F5 KC_F6 KC_F7 KC_F8 KC_F9 KC_F10 KC_F11 KC_F12 - -',
  'KC_GRV - - - - - KC_TRNS KC_TRNS KC_TRNS KC_TRNS KC_TRNS KC_TRNS KC_TRNS RGB_MOD -',
  'KC_TRNS KC_TRNS KC_TRNS - KC_TRNS KC_TRNS KC_SCRL KC_PAUS KC_HOME KC_END KC_TRNS KC_TRNS - RGB_HUI -',
  'KC_TRNS - KC_TRNS KC_TRNS KC_TRNS KC_TRNS KC_TRNS - - KC_TRNS KC_TRNS KC_TRNS MO(4) RGB_VAI -',
];
const FN_END = '- - - - - - - - KC_TRNS RGB_SPD RGB_VAD RGB_SPI';

/** Leaves the gaps in the matrix open, and the keys with the maker's own keycodes. */
const DEFAULT_KEYMAP = [
  keymapOf(
    ...MAIN_ROWS,
    'KC_LCTL KC_LGUI KC_LALT - - KC_SPC - - - - KC_RALT MO(1) KC_LEFT KC_DOWN KC_RGHT',
  ),
  keymapOf(...FN_ROWS, `- - - ${FN_END}`),
  keymapOf(
    ...MAIN_ROWS,
    'KC_LCTL KC_LALT KC_LGUI - - KC_SPC - - - - KC_RGUI MO(3) KC_LEFT KC_DOWN KC_RGHT',
  ),
  keymapOf(...FN_ROWS, `- KC_TRNS - ${FN_END}`),
];

const BAR_FIRST = 71;
const BAR_LENGTH = 80;
/** Shared effects light the bar in 15 groups: five of 6 LEDs, then ten of 5. */
const BAR_GROUPS = range(0, 14).flatMap((group) => Array<number>(group < 5 ? 6 : 5).fill(group));

/** What the bar's five brightness levels stand for. */
const BAR_LEVELS = [8, 17, 30, 42, 55];
/** Milliseconds between two steps of the breathing mode, by brightness level. */
const BREATH_STEPS = [45, 20, 29, 20, 15];

/** The colours of modes 4 to 11. */
function barPalette(level: number): Rgb[] {
  const v = BAR_LEVELS[level] ?? 0;
  const mixed = v - level * 4;
  const half = v >> 1;
  return [
    { r: v, g: 0, b: 0 },
    { r: v, g: Math.floor(v / 5), b: 0 },
    { r: mixed, g: mixed, b: 0 },
    { r: 0, g: v, b: 0 },
    { r: 0, g: v, b: v },
    { r: 0, g: 0, b: v },
    { r: mixed, g: 0, b: mixed },
    { r: half, g: half, b: half },
  ];
}

/** The same colours for breathing, which dims the mixed ones differently. */
function breathingPalette(level: number): Rgb[] {
  const mixed = (BAR_LEVELS[level] ?? 0) - level * 2;
  return barPalette(level).map((color, i) =>
    [2, 4, 6].includes(i)
      ? { r: color.r && mixed, g: color.g && mixed, b: color.b && mixed }
      : color,
  );
}

/** Fades each colour in and out in turn. The firmware swaps red and green here. */
function breathing(level: number, ms: number): Rgb {
  const top = BAR_LEVELS[level] ?? 1;
  const step = Math.floor(ms / (BREATH_STEPS[level] ?? 15));
  // Up, down again, and one more step in the dark.
  const cycle = top * 2 + 1;
  const place = step % cycle;
  const glow = place <= top ? place : top * 2 - place;
  const { r, g, b } = breathingPalette(level)[Math.floor(step / cycle) % 8]!;
  const dim = (value: number) => Math.floor((value * glow) / top);
  return { r: dim(g), g: dim(r), b: dim(b) };
}

/** How far each LED of the three rainbow modes is into the rainbow. */
const RAINBOWS: readonly ((place: number) => number)[] = [
  (place) => (BAR_LENGTH - 1 - place) * 8,
  (place) => place * 8,
  (place) => Math.abs(place - BAR_LENGTH / 2) * 12,
];

const LIGHT_BAR: LightBarModel = {
  shortcuts: [
    { shortName: 'RL_MOD', action: 'Next light bar mode' },
    { shortName: 'MUS_CUT', action: 'Music mode' },
    { shortName: 'RL_VAI', action: 'Brighter' },
    { shortName: 'RL_VAD', action: 'Dimmer' },
  ],
  sharedEffects: [31, 36, 37, 38, 39, 40, 41, 42, 43, 44],
  leds: range(BAR_FIRST, BAR_FIRST + BAR_LENGTH - 1),
  points: BAR_GROUPS.map((group) => ({ x: group * 16, y: 64 })),

  colors({ mode, brightness }: LightBar, ms: number): Rgb[] {
    const all = (color: Rgb) => Array<Rgb>(BAR_LENGTH).fill(color);
    const rainbow = RAINBOWS[mode];
    if (rainbow) {
      // The hue moves on by 3 with every frame, 16 ms apart.
      const moved = Math.floor(ms / 16) * 3;
      const v = (BAR_LEVELS[brightness] ?? 0) + brightness * 5;
      return range(0, BAR_LENGTH - 1).map((place) =>
        hsvToLed({ h: (moved + rainbow(place)) % 255, s: 255, v }),
      );
    }
    if (mode === 3) return all(breathing(brightness, ms));
    return all(barPalette(brightness)[mode - 4] ?? { r: 0, g: 0, b: 0 });
  },
};

export class Nut65 extends KeyboardModel {
  override readonly maxBrightness = 160;
  override readonly lightBar = LIGHT_BAR;
  override readonly ledCount = BAR_FIRST + BAR_LENGTH;
  // From the default keymap. Holding the key for the system mode changes the base.
  override readonly layerNames = ['Windows', 'Windows Fn', 'Mac', 'Mac Fn', 'Service'];
  override readonly baseLayers = [0, 2];
  override readonly defaultKeymap = DEFAULT_KEYMAP;
  override readonly effects = {
    // Runs through the colours at rest, where QMK's own keeps the chosen one.
    'solid reactive': typing(({ speed }, _, ms) => ({
      h: scale16by8(ms, Math.min(speed + 8, 255) >> 4),
    })),
  };

  point({ row, col }: LayoutKey): Point {
    return { x: col * 16, y: ROW_Y[row] ?? 64 };
  }

  override led({ row, col }: LayoutKey): number | null {
    return KEY_LEDS[row]?.[col] ?? null;
  }
}
