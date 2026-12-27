import type { CustomKeycodeDef } from '$lib/definition/types';
import type { KeycodeCodec } from '$lib/keycodes/codec';
import type { ViaClient } from '$lib/via/client';
import type { Rgb } from '$lib/utils/color';
import { ProtocolVersion } from '$lib/via/constants';
import type { Keymap } from '$lib/via/keymap';
import type { LightBarModel } from './model';
import { modelOf } from './models';

// The optional firmware extension uses a separate channel so saving the bar
// never persists the matrix colour of a running profile.
export const BAR_COMMAND = [0x4c, 0x42] as const;
export const LEDS_COMMAND = [0x4c, 0x4c] as const;
/** LED colours that fit in one report. */
export const LEDS_PER_REPORT = 8;
const SIGNATURE = [0x52, 0x56, 1];
export const BAR_MODES = [
  'Rainbow wave',
  'Reverse rainbow',
  'Centre wave',
  'Breathing',
  'Red',
  'Orange',
  'Yellow',
  'Green',
  'Cyan',
  'Blue',
  'Purple',
  'White',
  'Off',
];

export interface LightBar {
  readonly mode: number;
  readonly brightness: number;
  readonly music: boolean;
}

export function encodeBar({ mode, brightness, music }: LightBar): number[] {
  if (
    !Number.isInteger(mode) ||
    mode < 0 ||
    mode >= BAR_MODES.length ||
    !Number.isInteger(brightness) ||
    brightness < 0 ||
    brightness > 4
  ) {
    throw new RangeError('Invalid light bar setting.');
  }
  return [...SIGNATURE, mode, brightness, Number(music)];
}

export async function readBar(
  client: ViaClient,
  vendorId: number,
  productId: number,
): Promise<LightBar | null> {
  if (
    !modelOf(vendorId, productId).lightBar ||
    client.protocolVersion < ProtocolVersion.CustomChannels
  )
    return null;
  try {
    const bytes = await client.getCustomValue(BAR_COMMAND, 6);
    const [, , , mode = -1, brightness = -1, music] = bytes;
    const state = { mode, brightness, music: music === 1 };
    return encodeBar(state).every((byte, i) => bytes[i] === byte) ? state : null;
  } catch {
    // Some stock firmware ignores unknown commands instead of reporting 0xff.
    return null;
  }
}

export function barActions(
  info: LightBarModel,
  custom: readonly CustomKeycodeDef[],
  codec: KeycodeCodec,
  keymap: Keymap,
) {
  // Older definitions stop at index 14. Infer brightness only when both
  // keycodes occupy their stock positions on the newer OEM Fn layer.
  const fn = keymap[1];
  const brightness =
    custom.length <= 15 &&
    fn?.[2]?.[14] === codec.parse('QK_KB_16') &&
    fn?.[3]?.[14] === codec.parse('QK_KB_17');
  const actions = [];
  for (const { shortName, action } of info.shortcuts) {
    let index = custom.findIndex((k) => k.shortName === shortName);
    if (brightness && index < 0) {
      if (shortName === 'RL_VAI') index = 16;
      if (shortName === 'RL_VAD') index = 17;
    }
    if (index < 0 || index > 63) continue;
    actions.push({
      action,
      name: custom[index]?.name ?? action,
      code: codec.encode({ type: 'custom', index }),
    });
  }
  return actions;
}

/**
 * What `count` LEDs show at this moment, whoever lit them, or null on firmware
 * that cannot tell. Values are brightnesses, not screen colours: see `toScreen`.
 */
export async function readLeds(client: ViaClient, count: number): Promise<Rgb[] | null> {
  const leds: Rgb[] = [];
  while (leds.length < count) {
    const bytes = await client.getCustomValue(
      [...LEDS_COMMAND, leds.length],
      SIGNATURE.length + 1 + LEDS_PER_REPORT * 3,
    );
    const [found = 0, ...colors] = bytes.slice(SIGNATURE.length);
    if (!SIGNATURE.every((byte, i) => bytes[i] === byte) || found < 1) return null;
    for (let i = 0; i < Math.min(found, LEDS_PER_REPORT) * 3; i += 3) {
      leds.push({ r: colors[i] ?? 0, g: colors[i + 1] ?? 0, b: colors[i + 2] ?? 0 });
    }
  }
  return leds;
}
