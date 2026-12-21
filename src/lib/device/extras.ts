/**
 * Hardware facts a VIA definition cannot describe, such as lighting that the
 * firmware only controls from the keyboard itself.
 */

/** An action the keyboard performs when the assigned key is pressed. */
export interface Shortcut {
  readonly shortName: string;
  readonly action: string;
}

/** NUT65 firmware features outside the standard lighting menu. */
export interface LightBarInfo {
  readonly shortcuts: readonly Shortcut[];
  /** Matrix effects for which the OEM firmware skips its separate bar animation. */
  readonly sharedEffects: readonly number[];
}

export interface DeviceExtras {
  readonly lightBar?: LightBarInfo;
}

const NUT65: DeviceExtras = {
  lightBar: {
    shortcuts: [
      { shortName: 'RL_MOD', action: 'Next light bar mode' },
      { shortName: 'MUS_CUT', action: 'Music mode' },
      { shortName: 'RL_VAI', action: 'Brighter' },
      { shortName: 'RL_VAD', action: 'Dimmer' },
    ],
    sharedEffects: [31, 36, 37, 38, 39, 40, 41, 42, 43, 44],
  },
};

const EXTRAS: ReadonlyMap<string, DeviceExtras> = new Map([['342d:e51a', NUT65]]);

/** Extra hardware facts for a keyboard; empty when there are none. */
export function deviceExtras(vendorId: number, productId: number): DeviceExtras {
  const key = `${vendorId.toString(16).padStart(4, '0')}:${productId.toString(16).padStart(4, '0')}`;
  return EXTRAS.get(key) ?? {};
}
