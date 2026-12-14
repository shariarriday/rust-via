import { describe, expect, it } from 'vitest';
import { NUT65_DEFINITION } from '$lib/definition/builtin';
import { collectControls } from '$lib/definition/menus';
import { Command } from '$lib/via/constants';
import { createKeymap } from '$lib/via/keymap';
import { connectClient, nut65Keyboard } from '../../test/fixtures';
import { KeyboardService } from './keyboard-service';

async function service(options: Parameters<typeof nut65Keyboard>[0] = {}) {
  const { client, device } = await connectClient(nut65Keyboard(options));
  return { device, service: new KeyboardService(client, NUT65_DEFINITION) };
}

describe('KeyboardService', () => {
  it('reads device information', async () => {
    const { service: s } = await service({ firmwareVersion: 7 });
    expect(await s.readInfo()).toEqual({
      protocolVersion: 12,
      layerCount: 4,
      macroCount: 16,
      macroBufferSize: 512,
      firmwareVersion: 7,
      layoutOptions: null,
    });
  });

  it('copes with firmware that lacks macros', async () => {
    const { service: s } = await service({
      unsupportedCommands: [Command.MacroGetCount, Command.GetKeyboardValue],
    });
    const info = await s.readInfo();
    expect(info.macroCount).toBe(0);
    expect(info.macroBufferSize).toBe(0);
    expect(info.firmwareVersion).toBeNull();
    expect(await s.readMacros(info)).toEqual([]);
  });

  it('reads the keymap and writes whole layers', async () => {
    const { service: s, device } = await service();
    const current = await s.readKeymap(4);
    expect(current).toHaveLength(4);
    const layer = createKeymap(1, 6, 15, 0x04)[0]!;
    await s.writeLayers([layer], current);
    expect(device.keymap[0]).toEqual(layer);
    expect(device.keymap[1]).toEqual(current[1]);
  });

  it('writes macros, padding unused slots, and refuses oversized macros', async () => {
    const { service: s } = await service();
    const info = await s.readInfo();
    await s.writeMacros([[{ type: 'text', text: 'hello' }]], info);
    const macros = await s.readMacros(info);
    expect(macros).toHaveLength(16);
    expect(macros[0]).toEqual([{ type: 'text', text: 'hello' }]);
    expect(s.macroSize([[{ type: 'text', text: 'hello' }]])).toBe(6);
    await expect(s.writeMacros([[{ type: 'text', text: 'x'.repeat(600) }]], info)).rejects.toThrow(
      /only has room/,
    );
  });

  it('reads menu values and reports unsupported ones', async () => {
    const { service: s } = await service({ customValues: { '3,1': [50], '3,2': [3] } });
    const { values, unsupported } = await s.readMenuValues();
    expect(values).toEqual({ id_qmk_rgb_matrix_brightness: [50], id_qmk_rgb_matrix_effect: [3] });
    expect(unsupported).toEqual(['id_qmk_rgb_matrix_effect_speed', 'id_qmk_rgb_matrix_color']);
  });

  it('sets and saves menu values', async () => {
    const { service: s, device } = await service();
    const [brightness] = collectControls(NUT65_DEFINITION.menus);
    await s.setMenuValue(brightness!, [9]);
    await s.saveMenuValues(brightness!);
    expect(device.customValue('3,1')).toEqual([9]);
    expect(device.savedChannels).toEqual([3]);
  });

  it('reads the matrix and blinks the lighting to identify the keyboard', async () => {
    const { service: s, device } = await service();
    device.setSwitch(2, 3, true);
    expect((await s.readMatrix())[2]?.[3]).toBe(true);
    await s.identify(0);
    expect(device.indications).toEqual([0, 1, 2, 3, 4, 5]);
  });
});
