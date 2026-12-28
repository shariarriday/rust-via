import type { ResolvedLayout } from '$lib/definition/layout';
import type { LayoutKey } from '$lib/definition/types';
import type { Effects, Point } from '$lib/lighting/qmk/effects';
import type { Rgb } from '$lib/utils/color';
import type { LightBar } from './light-bar';

/** An action the keyboard performs when the assigned key is pressed. */
export interface Shortcut {
  readonly shortName: string;
  readonly action: string;
}

/** A strip of LEDs that the firmware can light apart from the keys. */
export interface LightBarModel {
  readonly shortcuts: readonly Shortcut[];
  /** Matrix effects that light the bar too, in place of its own animation. */
  readonly sharedEffects: readonly number[];
  /** The bar's LEDs from left to right, as the firmware numbers them. */
  readonly leds: readonly number[];
  /** Where matrix effects place each LED of the bar, from left to right. */
  readonly points: readonly Point[];
  /** The LED colours of the bar's own animation, from left to right. */
  colors(bar: LightBar, ms: number): Rgb[];
}

/**
 * What a VIA definition cannot tell about a keyboard. To support a keyboard
 * better than `GenericKeyboard` does, extend this class and list it in `models.ts`.
 */
export abstract class KeyboardModel {
  /** The brightness that VIA's 255 stands for (`RGB_MATRIX_MAXIMUM_BRIGHTNESS`). */
  readonly maxBrightness: number = 255;
  readonly lightBar: LightBarModel | null = null;
  /** All LEDs the firmware has; 0 when unknown. */
  readonly ledCount: number = 0;
  /** Effects that this firmware shows its own way. */
  readonly effects: Effects = {};
  /** What the maker made each layer for, from layer 0 on. */
  readonly layerNames: readonly string[] = [];
  /** Layers that are typed on while no layer key is held: one for each system, on some. */
  readonly baseLayers: readonly number[] = [0];
  /** What the firmware puts on the keys of each layer, row by row; `-` where it is unknown. */
  readonly defaultKeymap: readonly (readonly string[])[] = [];

  /** Where matrix effects place a key's LED. */
  abstract point(key: LayoutKey, layout: ResolvedLayout): Point;

  /** What to call a layer, such as `Layer 1 · Windows Fn`. */
  layerTitle(layer: number): string {
    const name = this.layerNames[layer];
    return name ? `Layer ${layer} · ${name}` : `Layer ${layer}`;
  }

  /** The number of a key's LED, or null when it is unknown. */
  led(_key: LayoutKey): number | null {
    return null;
  }
}

/** Any VIA keyboard: assumes that its LEDs are spread like its keys. */
export class GenericKeyboard extends KeyboardModel {
  point(key: LayoutKey, layout: ResolvedLayout): Point {
    const place = (center: number, size: number, range: number) =>
      Math.round((center / Math.max(size, 1)) * range);
    return {
      x: place(key.x + key.w / 2, layout.width, 224),
      y: place(key.y + key.h / 2, layout.height, 64),
    };
  }
}
