import { NUT65_DEFINITION } from '$lib/definition/builtin';
import { modelOf } from '$lib/device/models';
import { SimulatedKeyboard, type SimulatedKeyboardOptions } from '$lib/device/simulated-keyboard';
import { CommandChannel } from '$lib/hid/command-channel';
import { KeycodeCodec } from '$lib/keycodes/codec';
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

/**
 * A NUT65 as its firmware leaves it: with the maker's keymap and no macros. Newer firmware may
 * have `changed` some keys of the first layer, counted row by row.
 */
export function freshNut65(changed: Record<number, string> = {}): SimulatedKeyboard {
  const { vendorId, productId, matrix } = NUT65_DEFINITION;
  const codec = new KeycodeCodec({ protocolVersion: 12 });
  const code = (name = '-') => (name === '-' ? 0 : codec.parse(name));
  const defaultKeymap = modelOf(vendorId, productId).defaultKeymap.map((names, layer) =>
    Array.from({ length: matrix.rows }, (_, row) =>
      Array.from({ length: matrix.cols }, (_, col) => {
        const at = row * matrix.cols + col;
        return code((layer === 0 && changed[at]) || names[at]);
      }),
    ),
  );
  return nut65Keyboard({ defaultKeymap, allowEepromReset: true });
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
