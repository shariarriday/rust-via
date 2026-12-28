import { NUT65_DEFINITION } from '$lib/definition/builtin';
import { SimulatedKeyboard, type SimulatedKeyboardOptions } from '$lib/device/simulated-keyboard';
import { CommandChannel } from '$lib/hid/command-channel';
import type { Legends } from '$lib/keycodes/legends';
import { ViaClient } from '$lib/via/client';

export const TEST_VID = 0x1234;
export const TEST_PID = 0x5678;

/** A small simulated keyboard (2 rows x 3 cols, 2 layers) for protocol tests. */
export function smallKeyboard(options: Partial<SimulatedKeyboardOptions> = {}): SimulatedKeyboard {
  return new SimulatedKeyboard({
    vendorId: TEST_VID,
    productId: TEST_PID,
    rows: 2,
    cols: 3,
    layers: 2,
    macroCount: 4,
    macroBufferSize: 64,
    ...options,
  });
}

/** Opens a simulated keyboard and returns a connected VIA client. */
export async function connectClient(device: SimulatedKeyboard) {
  await device.open();
  const channel = new CommandChannel(device, { timeoutMs: 200 });
  const client = await ViaClient.connect(channel);
  return { device, channel, client };
}

/** A simulated NUT65 with lighting values, matching the built-in definition. */
export function nut65Keyboard(options: Partial<SimulatedKeyboardOptions> = {}): SimulatedKeyboard {
  return new SimulatedKeyboard({
    productName: 'NUT65',
    vendorId: NUT65_DEFINITION.vendorId,
    productId: NUT65_DEFINITION.productId,
    rows: NUT65_DEFINITION.matrix.rows,
    cols: NUT65_DEFINITION.matrix.cols,
    layers: 4,
    macroCount: 16,
    macroBufferSize: 512,
    customValues: { '3,1': [128], '3,2': [1], '3,3': [100], '3,4': [10, 200] },
    ...options,
  });
}

/** In-memory `Storage` implementation. */
export class MemoryStorage implements Pick<Storage, 'getItem' | 'setItem'> {
  readonly data = new Map<string, string>();

  getItem(key: string): string | null {
    return this.data.get(key) ?? null;
  }

  setItem(key: string, value: string): void {
    this.data.set(key, value);
  }
}

/** What some keys write with the German layout, as the core tells it. */
export const GERMAN: Legends = {
  0x04: ['a', 'A'],
  0x1c: ['z', 'Z'],
  0x1d: ['y', 'Y'],
  0x1e: ['1', '!'],
  0x2d: ['ß', '?'],
  0x2e: ['´', '`'],
  0x31: ['#', "'"],
  0x33: ['ö', 'Ö'],
  0x64: ['<', '>'],
};
