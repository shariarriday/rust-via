import type { CustomKeycodeDef } from '$lib/definition/types';
import type { KeycodeCodec } from '$lib/keycodes/codec';
import type { ViaClient } from '$lib/via/client';
import { ProtocolVersion } from '$lib/via/constants';
import type { Keymap } from '$lib/via/keymap';
import { deviceExtras, type LightBarInfo } from './extras';

// The optional firmware extension uses a separate channel so saving the bar
// never persists the matrix colour of a running profile.
export const BAR_COMMAND = [0x4c, 0x42] as const;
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
    !deviceExtras(vendorId, productId).lightBar ||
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
  info: LightBarInfo,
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

const RAINBOW_BAR = 'linear-gradient(90deg, #ff5f7e, #ffb457, #3fe0b0, #6f8cff, #ff5f7e)';

export function barBackground(bar: LightBar | null): string {
  if (!bar || bar.music) return RAINBOW_BAR;
  if (bar.mode === 12) return 'transparent';
  const colours = ['#f33', '#ff7c22', '#ffdf33', '#3f6', '#3ff', '#47f', '#d4f', '#fff'];
  const colour = colours[bar.mode - 4] ?? RAINBOW_BAR;
  const shade = `rgb(0 0 0 / ${(4 - bar.brightness) * 0.18})`;
  return `linear-gradient(${shade}, ${shade}), ${colour}`;
}
