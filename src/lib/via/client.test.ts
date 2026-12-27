import { describe, expect, it } from 'vitest';
import { UnsupportedCommandError } from '$lib/hid/errors';
import { connectClient, smallKeyboard } from '../../test/fixtures';
import { Command } from './constants';
import { createKeymap } from './keymap';

describe('ViaClient', () => {
  it('reads the protocol version on connect', async () => {
    const { client } = await connectClient(smallKeyboard({ protocolVersion: 12 }));
    expect(client.protocolVersion).toBe(12);
  });

  it('reads and writes single keycodes', async () => {
    const { client, device } = await connectClient(smallKeyboard());
    await client.setKeycode(1, 1, 2, 0x7c00);
    expect(await client.getKeycode(1, 1, 2)).toBe(0x7c00);
    expect(device.keymap[1]?.[1]?.[2]).toBe(0x7c00);
  });

  it('reads the whole keymap with the buffer command', async () => {
    const keymap = createKeymap(2, 2, 3);
    keymap[0]![0]![0] = 0x29;
    keymap[1]![1]![2] = 0x5220;
    const { client, device } = await connectClient(smallKeyboard({ defaultKeymap: keymap }));
    expect(await client.readKeymap(2, 2, 3)).toEqual(keymap);
    expect(device.receivedReports.some((r) => r[0] === Command.DynamicKeymapGetBuffer)).toBe(true);
  });

  it('falls back to per-key reads when the buffer command is missing', async () => {
    const keymap = createKeymap(2, 2, 3, 0x04);
    const { client } = await connectClient(
      smallKeyboard({
        defaultKeymap: keymap,
        unsupportedCommands: [Command.DynamicKeymapGetBuffer],
      }),
    );
    expect(await client.readKeymap(2, 2, 3)).toEqual(keymap);
  });

  it('reads one layer', async () => {
    const keymap = [createKeymap(1, 2, 3, 0x04)[0]!, createKeymap(1, 2, 3, 0x05)[0]!];
    for (const unsupportedCommands of [[], [Command.DynamicKeymapGetBuffer]]) {
      const keyboard = smallKeyboard({ defaultKeymap: keymap, unsupportedCommands });
      const { client } = await connectClient(keyboard);
      expect(await client.readKeymap(1, 2, 3, 1)).toEqual([keymap[1]]);
    }
  });

  it('writes and resets the keymap', async () => {
    const { client, device } = await connectClient(smallKeyboard());
    const keymap = createKeymap(2, 2, 3, 0x05);
    await client.writeKeymap(keymap);
    expect(device.keymap).toEqual(keymap);
    await client.resetKeymap();
    expect(device.keymap).toEqual(createKeymap(2, 2, 3));
  });

  it('reads layer and macro information', async () => {
    const { client } = await connectClient(smallKeyboard());
    expect(await client.getLayerCount()).toBe(2);
    expect(await client.getMacroCount()).toBe(4);
    expect(await client.getMacroBufferSize()).toBe(64);
  });

  it('writes macros like VIA: reset, busy marker, data, clear marker', async () => {
    const { client, device } = await connectClient(smallKeyboard());
    const data = Array.from({ length: 40 }, (_, i) => (i % 2 === 0 ? 0x61 : 0));
    const before = device.receivedReports.length;
    await client.writeMacroBuffer(data, 64);
    const sent = device.receivedReports.slice(before);
    expect(sent[0]?.[0]).toBe(Command.MacroReset);
    expect(Array.from(sent[1]!.slice(0, 5))).toEqual([Command.MacroSetBuffer, 0, 63, 1, 0xff]);
    expect(Array.from(sent.at(-1)!.slice(0, 5))).toEqual([Command.MacroSetBuffer, 0, 63, 1, 0x00]);
    expect(Array.from((await client.readMacroBuffer(64)).slice(0, 40))).toEqual(data);
    expect(device.macroBytes[63]).toBe(0);
  });

  it('refuses macro data larger than the buffer', async () => {
    const { client } = await connectClient(smallKeyboard());
    await expect(client.writeMacroBuffer(new Array<number>(65).fill(1), 64)).rejects.toThrow(
      RangeError,
    );
  });

  it('reads, writes and saves custom values on protocol 11+', async () => {
    const { client, device } = await connectClient(
      smallKeyboard({ customValues: { '3,1': [10], '3,4': [1, 2] } }),
    );
    expect(await client.getCustomValue([3, 1], 1)).toEqual([10]);
    await client.setCustomValue([3, 4], [200, 100]);
    expect(device.customValue('3,4')).toEqual([200, 100]);
    await client.saveCustomValues([3, 4]);
    expect(device.savedChannels).toEqual([3]);
    await expect(client.getCustomValue([2, 1], 1)).rejects.toBeInstanceOf(UnsupportedCommandError);
  });

  it('translates lighting values to legacy ids before protocol 11', async () => {
    const { client, device } = await connectClient(
      smallKeyboard({ protocolVersion: 10, customValues: { '128': [77] } }),
    );
    expect(await client.getCustomValue([3, 1], 1)).toEqual([77]);
    await client.setCustomValue([3, 1], [5]);
    expect(device.customValue('128')).toEqual([5]);
    await client.saveCustomValues([3, 1]);
    expect(device.savedChannels).toEqual([-1]);
    await expect(client.getCustomValue([0, 1], 1)).rejects.toBeInstanceOf(UnsupportedCommandError);
  });

  it('reads the switch matrix with row offsets on protocol 12+', async () => {
    const device = smallKeyboard({ rows: 6, cols: 15, protocolVersion: 12 });
    const { client } = await connectClient(device);
    device.setSwitch(0, 0, true);
    device.setSwitch(5, 14, true);
    const matrix = await client.getSwitchMatrixState(6, 15);
    expect(matrix[0]?.[0]).toBe(true);
    expect(matrix[5]?.[14]).toBe(true);
    expect(matrix.flat().filter(Boolean)).toHaveLength(2);
  });

  it('reports a simulated tap released before the next read exactly once', async () => {
    const device = smallKeyboard();
    const { client } = await connectClient(device);
    device.setSwitch(1, 2, true);
    device.setSwitch(1, 2, false);
    expect((await client.getSwitchMatrixState(2, 3))[1]?.[2]).toBe(true);
    expect((await client.getSwitchMatrixState(2, 3))[1]?.[2]).toBe(false);
  });

  it('reads the switch matrix without offsets on older firmware', async () => {
    const device = smallKeyboard({ rows: 6, cols: 15, protocolVersion: 10 });
    const { client } = await connectClient(device);
    device.setSwitch(3, 7, true);
    const matrix = await client.getSwitchMatrixState(6, 15);
    expect(matrix[3]?.[7]).toBe(true);
    expect(matrix.flat().filter(Boolean)).toHaveLength(1);
    await expect(client.getSwitchMatrixState(20, 15)).rejects.toBeInstanceOf(
      UnsupportedCommandError,
    );
  });

  it('handles keyboard values', async () => {
    const device = smallKeyboard({ firmwareVersion: 0x01020304 });
    const { client } = await connectClient(device);
    expect(await client.getFirmwareVersion()).toBe(0x01020304);
    expect(await client.getUptime()).toBeGreaterThanOrEqual(0);
    await client.setLayoutOptions(0b101);
    expect(await client.getLayoutOptions()).toBe(0b101);
    await client.setDeviceIndication(3);
    expect(device.indications).toEqual([3]);
  });

  it('resets EEPROM only when the firmware allows it', async () => {
    const locked = await connectClient(smallKeyboard());
    await expect(locked.client.resetEeprom()).rejects.toBeInstanceOf(UnsupportedCommandError);
    const open = await connectClient(smallKeyboard({ allowEepromReset: true }));
    await expect(open.client.resetEeprom()).resolves.toBeUndefined();
  });
});
