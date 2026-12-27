import type { Hsv } from '$lib/utils/color';
import { abs8, atan2, cos8, scale16by8, scale8, sin8, sqrt16, u8 } from './math';

/** A place on QMK's lighting grid: x from 0 to 224, y from 0 to 64. */
export interface Point {
  readonly x: number;
  readonly y: number;
}

/** The lighting settings, with the brightness the firmware works with. */
export interface Settings extends Hsv {
  readonly speed: number;
}

/** How closely an effect can be drawn without asking the keyboard for its LEDs. */
export type Kind =
  /** Follows from the settings and the keyboard's clock. */
  | 'exact'
  /** Dark, or in one colour, until keys are pressed. */
  | 'typing'
  /** Uses the firmware's random numbers. */
  | 'random';

export interface Effect {
  readonly kind: Kind;
  /** The colour at a point, `ms` on the keyboard's clock. */
  color(settings: Settings, point: Point, ms: number): Hsv;
}

const CENTER: Point = { x: 112, y: 32 };

type Change = Partial<Hsv>;

/** Effects work on bytes, so whatever they calculate wraps around. */
function apply({ h, s, v }: Settings, change: Change): Hsv {
  return { h: u8(change.h ?? h), s: u8(change.s ?? s), v: u8(change.v ?? v) };
}

const exact = (color: (settings: Settings, point: Point, ms: number) => Change): Effect => ({
  kind: 'exact',
  color: (settings, point, ms) => apply(settings, color(settings, point, ms)),
});

// QMK's effect runners: what they work out for each LED before calling an effect.

/** `effect_runner_i` */
const byPlace = (color: (settings: Settings, point: Point, time: number) => Change) =>
  exact((settings, point, ms) =>
    color(settings, point, u8(scale16by8(ms, (settings.speed >> 2) + 1))),
  );

/** `effect_runner_dx_dy` and `effect_runner_dx_dy_dist` */
const byOffset = (
  color: (settings: Settings, dx: number, dy: number, time: number, distance: number) => Change,
) =>
  exact((settings, { x, y }, ms) => {
    const dx = x - CENTER.x;
    const dy = y - CENTER.y;
    const time = u8(scale16by8(ms, settings.speed >> 1));
    return color(settings, dx, dy, time, sqrt16(dx * dx + dy * dy));
  });

/** `effect_runner_sin_cos_i`, for beams that turn around the centre. */
const byBeam = (offset: (dx: number, dy: number, cos: number, sin: number) => number) =>
  exact((settings, { x, y }, ms) => {
    const time = scale16by8(ms, settings.speed >> 2);
    const turn = offset(x - CENTER.x, y - CENTER.y, cos8(time) - 128, sin8(time) - 128);
    return { h: settings.h + Math.trunc(turn / 128) };
  });

const breath = (speed: number, ms: number) => abs8(sin8(scale16by8(ms, speed >> 3)) - 128) * 2;

const band = (level: number, x: number, time: number) =>
  scale8(Math.max(0, level - Math.abs(scale8(x, 228) + 28 - time) * 8), level);

/** Light that follows key presses: `rest` is how it looks before any. */
export const typing = (
  rest: (settings: Settings, point: Point, ms: number) => Change = () => ({ v: 0 }),
): Effect => ({ ...exact(rest), kind: 'typing' });

/** A steady scatter of colours, in place of ones that change at random. */
const random: Effect = {
  kind: 'random',
  color: (settings, { x, y }) =>
    apply(settings, { h: Math.imul(x * 7 + y + 1, 2654435761) >>> 24 }),
};

/** Effects by their name in lower case. */
export type Effects = Readonly<Record<string, Effect>>;

/** QMK's RGB matrix effects by the names VIA definitions give them. */
const EFFECTS: Effects = {
  'solid color': exact(() => ({})),
  // Keys count as letters unless the firmware marks them as modifiers.
  'alphas mods': exact(() => ({})),
  'gradient up down': exact(({ h, speed }, { y }) => ({ h: h + scale8(64, speed) * (y >> 4) })),
  'gradient left right': exact(({ h, speed }, { x }) => ({
    h: h + ((scale8(64, speed) * x) >> 5),
  })),
  breathing: exact(({ v, speed }, _, ms) => ({ v: scale8(breath(speed, ms), v) })),
  'band sat': byPlace(({ s }, { x }, time) => ({ s: band(s, x, time) })),
  'band val': byPlace(({ v }, { x }, time) => ({ v: band(v, x, time) })),
  'band pinwheel sat': byOffset(({ s }, dx, dy, time) => ({
    s: scale8(s - time - atan2(dy, dx) * 3, s),
  })),
  'band pinwheel val': byOffset(({ v }, dx, dy, time) => ({
    v: scale8(v - time - atan2(dy, dx) * 3, v),
  })),
  'band spiral sat': byOffset(({ s }, dx, dy, time, distance) => ({
    s: scale8(s + distance - time - atan2(dy, dx), s),
  })),
  'band spiral val': byOffset(({ v }, dx, dy, time, distance) => ({
    v: scale8(v + distance - time - atan2(dy, dx), v),
  })),
  'cycle all': byPlace((_, __, time) => ({ h: time })),
  'cycle left right': byPlace((_, { x }, time) => ({ h: x - time })),
  'cycle up down': byPlace((_, { y }, time) => ({ h: y - time })),
  'rainbow moving chevron': byPlace(({ h }, { x, y }, time) => ({
    h: h + abs8(y - CENTER.y) + x - time,
  })),
  'cycle out in': byOffset((_, __, ___, time, distance) => ({
    h: Math.trunc((3 * distance) / 2) + time,
  })),
  'cycle out in dual': byOffset((_, dx, dy, time) => {
    const side = CENTER.x / 2 - abs8(dx);
    return { h: 3 * sqrt16(side * side + dy * dy) + time };
  }),
  'cycle pinwheel': byOffset((_, dx, dy, time) => ({ h: atan2(dy, dx) + time })),
  'cycle spiral': byOffset((_, dx, dy, time, distance) => ({ h: distance - time - atan2(dy, dx) })),
  // QMK's runner passes cosine and sine the other way round than these effects name them.
  'dual beacon': byBeam((dx, dy, cos, sin) => dy * sin + dx * cos),
  'rainbow beacon': byBeam((dx, dy, cos, sin) => dy * 2 * sin + dx * 2 * cos),
  'rainbow pinwheels': byBeam((dx, dy, cos, sin) => dy * 3 * sin + (56 - abs8(dx)) * 3 * cos),
  raindrops: random,
  'jellybean raindrops': random,
  'hue breathing': exact(({ h, speed }, _, ms) => ({ h: h + scale8(breath(speed, ms), 12) })),
  'hue pendulum': byPlace(({ h }, { x }, time) => ({
    h: h + scale8(abs8(sin8(time) + x - 128) * 2, 12),
  })),
  'hue wave': byPlace(({ h }, { x }, time) => ({ h: h + scale8(abs8(x - time), 24) })),
  'pixel rain': random,
  'pixel flow': random,
  'pixel fractal': random,
  'typing heatmap': typing(),
  'digital rain': random,
  'solid reactive simple': typing(),
  'solid reactive': typing(() => ({})),
  'solid reactive wide': typing(),
  'solid reactive multiwide': typing(),
  'solid reactive cross': typing(),
  'solid reactive multicross': typing(),
  'solid reactive nexus': typing(),
  'solid reactive multinexus': typing(),
  splash: typing(),
  multisplash: typing(),
  'solid splash': typing(),
  'solid multisplash': typing(),
};

/** Shown for effects that are not QMK's own: the chosen colour. */
const UNKNOWN: Effect = { kind: 'random', color: (settings) => apply(settings, {}) };

/** The effect a menu calls `name`, or null when that name means "off". */
export function effectNamed(name: string, own: Effects = {}): Effect | null {
  const key = name.toLowerCase().trim();
  if (/\b(off|none|disabled?)\b|^close all$/.test(key)) return null;
  return own[key] ?? EFFECTS[key] ?? UNKNOWN;
}
