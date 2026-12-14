import { controlNumber } from '$lib/definition/menu-values';
import type { MenuControl } from '$lib/definition/menus';
import { hsvToRgb } from '$lib/utils/color';

/** The standard QMK lighting controls a definition's menus may contain. */
export interface LightingControls {
  readonly brightness?: MenuControl;
  readonly effect?: MenuControl;
  readonly speed?: MenuControl;
  readonly color?: MenuControl;
}

/** How the keys are coloured in the preview. */
export type PreviewPattern = 'off' | 'solid' | 'dim' | 'rainbow' | 'sparkle';

/** How the preview moves. */
export type PreviewAnimation = 'none' | 'breathing' | 'rainbow' | 'sparkle';

/** An approximation of what the backlight looks like, for drawing a preview. */
export interface LightingPreview {
  readonly effectName: string;
  readonly pattern: PreviewPattern;
  readonly animation: PreviewAnimation;
  /** QMK hue and saturation, 0-255. */
  readonly hue: number;
  readonly saturation: number;
  /** Brightness, 0-1. */
  readonly intensity: number;
  /** Seconds per animation cycle; faster effect speeds give shorter periods. */
  readonly period: number;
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

/** Sorts a QMK effect into a preview pattern by its name. */
export function classifyEffect(name: string): {
  pattern: PreviewPattern;
  animation: PreviewAnimation;
} {
  const n = name.toLowerCase();
  if (/\b(off|none|disabled?)\b|^close all$/.test(n)) return { pattern: 'off', animation: 'none' };
  if (/breath/.test(n)) return { pattern: 'solid', animation: 'breathing' };
  if (/reactive|splash|nexus|cross|heatmap/.test(n)) return { pattern: 'dim', animation: 'none' };
  if (/\brain(drops?)?\b|pixel|jellybean|fractal|sparkle|twinkle|starlight/.test(n)) {
    return { pattern: 'sparkle', animation: 'sparkle' };
  }
  if (/gradient/.test(n)) return { pattern: 'rainbow', animation: 'none' };
  if (/cycle|rainbow|band|pinwheel|spiral|beacon|wave|pendulum|chevron|swirl|flow/.test(n)) {
    return { pattern: 'rainbow', animation: 'rainbow' };
  }
  return { pattern: 'solid', animation: 'none' };
}

/** Describes the current lighting, or null when the menu has no lighting controls. */
export function describeLighting(
  controls: LightingControls,
  values: Readonly<Record<string, readonly number[]>>,
): LightingPreview | null {
  const { brightness, effect, speed, color } = controls;
  if (!brightness && !effect && !color) return null;

  const fraction = (control: MenuControl | undefined, fallback: number) =>
    control ? controlNumber(control, values[control.id]) / (control.max || 255) : fallback;

  const effectValue = effect ? controlNumber(effect, values[effect.id]) : null;
  const effectName = effect
    ? (effect.choices.find((choice) => choice.value === effectValue)?.label ??
      `Effect ${effectValue}`)
    : 'Solid colour';
  const intensity = fraction(brightness, 1);
  const colorBytes = color ? (values[color.id] ?? []) : [];
  const classified = effectValue === 0 ? null : classifyEffect(effectName);
  const lit = classified !== null && classified.pattern !== 'off' && intensity > 0;

  return {
    effectName,
    pattern: lit ? classified.pattern : 'off',
    animation: lit ? classified.animation : 'none',
    hue: colorBytes[0] ?? 0,
    saturation: color ? (colorBytes[1] ?? 0) : 0,
    intensity,
    period: Math.round((12 - fraction(speed, 0.5) * 10.5) * 10) / 10,
  };
}

/** A stable pseudo-random number in [0, 1) for a key. */
export function keyNoise(index: number): number {
  return (Math.imul(index + 1, 2654435761) >>> 0) / 4294967296;
}

/** The CSS colour one key glows in the preview, or null when it is unlit. */
export function previewKeyColor(
  preview: LightingPreview,
  key: { readonly index: number; readonly x: number; readonly w: number },
  layoutWidth: number,
): string | null {
  if (preview.pattern === 'off') return null;
  let hue = preview.hue;
  if (preview.pattern === 'rainbow') {
    const position = (key.x + key.w / 2) / Math.max(layoutWidth, 1);
    hue = (preview.hue + position * 256) % 256;
  } else if (preview.pattern === 'sparkle') {
    hue = Math.floor(keyNoise(key.index) * 256);
  }
  const alpha = (0.3 + 0.7 * preview.intensity) * (preview.pattern === 'dim' ? 0.35 : 1);
  const { r, g, b } = hsvToRgb({ h: Math.round(hue), s: preview.saturation, v: 255 });
  return `rgb(${r} ${g} ${b} / ${alpha.toFixed(2)})`;
}
