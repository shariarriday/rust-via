/**
 * Hardware facts a VIA definition cannot describe, such as lighting that the
 * firmware only controls from the keyboard itself.
 */

/** A key combination pressed on the keyboard, e.g. `['Fn', 'Backspace']`. */
export interface Shortcut {
  readonly keys: readonly string[];
  readonly action: string;
}

/** A light bar that the firmware does not expose over VIA. */
export interface LightBarInfo {
  /** Shortcuts on the keyboard's stock keymap. */
  readonly shortcuts: readonly Shortcut[];
  /** Picker names of the custom keycodes that control it. */
  readonly keycodes: readonly string[];
}

export interface DeviceExtras {
  readonly lightBar?: LightBarInfo;
}

const NUT65: DeviceExtras = {
  lightBar: {
    // From Weikav's NUT65 shortcut chart.
    shortcuts: [
      { keys: ['Fn', 'Backspace'], action: 'Next light bar mode' },
      { keys: ['Fn', 'Delete'], action: 'Light bar rhythm (music) mode' },
    ],
    keycodes: ['Side light mode switch', 'Music mode switch'],
  },
};

const EXTRAS: ReadonlyMap<string, DeviceExtras> = new Map([['342d:e51a', NUT65]]);

/** Extra hardware facts for a keyboard; empty when there are none. */
export function deviceExtras(vendorId: number, productId: number): DeviceExtras {
  const key = `${vendorId.toString(16).padStart(4, '0')}:${productId.toString(16).padStart(4, '0')}`;
  return EXTRAS.get(key) ?? {};
}
