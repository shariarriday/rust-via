import { controlNumber } from '$lib/definition/menu-values';
import type { MenuControl } from '$lib/definition/menus';
import type { ResolvedLayout } from '$lib/definition/layout';
import type { LightBar } from '$lib/device/light-bar';
import { GenericKeyboard, type KeyboardModel, type LightBarModel } from '$lib/device/model';
import type { Rgb } from '$lib/utils/color';
import { effectNamed, type Effect, type Point, type Settings } from './qmk/effects';
import { hsvToLed } from './qmk/math';

/** The standard QMK lighting controls a definition's menus may contain. */
export interface LightingControls {
  readonly brightness?: MenuControl;
  readonly effect?: MenuControl;
  readonly speed?: MenuControl;
  readonly color?: MenuControl;
}

/** What the backlight is set to. */
export interface LightingState {
  readonly effectName: string;
  /** Null when the lights are off. */
  readonly effect: Effect | null;
  readonly settings: Settings;
}

const CONTROL_ID =
  /^id_qmk_(?:rgb_matrix|rgblight|led_matrix)_(brightness|effect_speed|effect|color)$/;

/** Picks the brightness, effect, speed and colour controls out of a menu. */
export function findLightingControls(controls: readonly MenuControl[]): LightingControls {
  const found: { -readonly [K in keyof LightingControls]: MenuControl } = {};
  for (const control of controls) {
    const match = CONTROL_ID.exec(control.id);
    if (!match) continue;
    const role = match[1] === 'effect_speed' ? 'speed' : (match[1] as keyof LightingControls);
    found[role] ??= control;
  }
  return found;
}

/** Describes the current lighting, or null when the menu has no lighting controls. */
export function describeLighting(
  { brightness, effect, speed, color }: LightingControls,
  values: Readonly<Record<string, readonly number[]>>,
  model: KeyboardModel = new GenericKeyboard(),
): LightingState | null {
  if (!brightness && !effect && !color) return null;
  const number = (control: MenuControl | undefined, fallback: number) =>
    control ? controlNumber(control, values[control.id]) : fallback;
  /** VIA's 0-255, whatever range the menu gives it. */
  const byte = (control: MenuControl | undefined, fallback: number) =>
    (number(control, fallback) / (control?.max || 255)) * 255;

  const choice = number(effect, 1);
  const effectName = effect
    ? (effect.choices.find(({ value }) => value === choice)?.label ?? `Effect ${choice}`)
    : 'Solid Color';
  const [h = 0, s = 0] = color ? (values[color.id] ?? []) : [];
  const v = Math.round((byte(brightness, 255) * model.maxBrightness) / 255);
  return {
    effectName,
    effect: choice === 0 || v === 0 ? null : effectNamed(effectName, model.effects),
    settings: { h, s, v, speed: Math.round(byte(speed, 128)) },
  };
}

/** The gamma of screens, which show the middle of the scale darker than LEDs do. */
const GAMMA = 2.2;

/** How a LED looks, as a CSS colour; null when it is dark. */
export function toScreen({ r, g, b }: Rgb): string | null {
  if (!(r || g || b)) return null;
  const channel = (value: number) => Math.round(255 * (value / 255) ** (1 / GAMMA));
  return `rgb(${channel(r)} ${channel(g)} ${channel(b)})`;
}

function ledAt({ effect, settings }: LightingState, point: Point, ms: number): Rgb {
  return effect ? hsvToLed(effect.color(settings, point, ms)) : { r: 0, g: 0, b: 0 };
}

/** The colour of every key in a layout, `ms` on the keyboard's clock. */
export function keyColors(
  state: LightingState,
  layout: ResolvedLayout,
  model: KeyboardModel,
  ms: number,
): (string | null)[] {
  return layout.keys.map((key) => toScreen(ledAt(state, model.point(key, layout), ms)));
}

/** The light bar's colours from left to right; null when the app cannot know them. */
export function barColors(
  state: LightingState,
  model: LightBarModel,
  { bar, shared, ms }: { bar: LightBar | null; shared: boolean; ms: number },
): (string | null)[] | null {
  if (bar?.music) return null;
  // The firmware draws the bar on top of the backlight, so it goes out with it.
  if (!state.effect || shared)
    return model.points.map((point) => toScreen(ledAt(state, point, ms)));
  return bar && model.colors(bar, ms).map(toScreen);
}
