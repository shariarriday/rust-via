import { describe, expect, it, vi } from 'vitest';
import { NUT65_DEFINITION } from '$lib/definition/builtin';
import { collectControls } from '$lib/definition/menus';
import { DefinitionRegistry } from '$lib/definition/registry';
import { createDemoKeyboard } from '$lib/device/demo';
import { SimulatedKeyboard } from '$lib/device/simulated-keyboard';
import { ViaClient } from '$lib/via/client';
import { Command } from '$lib/via/constants';
import { MemoryStorage, nut65Keyboard, TEST_PID, TEST_VID } from '../../test/fixtures';
import { ConfirmStore } from './confirm.svelte';
import { KeyboardController } from './keyboard-controller.svelte';
import { ToastStore } from './toasts.svelte';

function setup() {
  const notify = vi.fn();
  const registry = new DefinitionRegistry(new MemoryStorage(), [NUT65_DEFINITION]);
  const controller = new KeyboardController({ registry, notify, saveDelayMs: 5 });
  return { controller, notify, registry };
}

const optionKeyboard = {
  name: 'Options',
  vendorId: `0x${TEST_VID.toString(16)}`,
  productId: `0x${TEST_PID.toString(16)}`,
  matrix: { rows: 1, cols: 3 },
  layouts: {
    labels: ['Split', ['Bottom', 'A', 'B', 'C']],
    keymap: [['0,0', '0,1\n\n\n0,0', '0,2\n\n\n1,1']],
  },
  menus: [],
};

describe('KeyboardController', () => {
  it('connects to the demo keyboard and loads everything', async () => {
    const { controller } = setup();
    await controller.connect(createDemoKeyboard(), { demo: true });
    expect(controller.connection.status).toBe('ready');
    expect(controller.ready).toBe(true);
    expect(controller.isDemo).toBe(true);
    expect(controller.definition?.name).toBe('NUT65');
    expect(controller.definitionSource).toBe('builtin');
    expect(controller.keymap).toHaveLength(4);
    expect(controller.macros).toHaveLength(16);
    expect(controller.menuValues.id_qmk_rgb_matrix_brightness).toEqual([200]);
    expect(controller.unsupportedMenuIds).toEqual([]);
    expect(controller.codec?.format(0x7e00)).toBe('QK_KB_0');
  });

  it('asks for a definition for unknown keyboards', async () => {
    const { controller, registry } = setup();
    const device = new SimulatedKeyboard({
      vendorId: TEST_VID,
      productId: TEST_PID,
      rows: 1,
      cols: 3,
    });
    await controller.connect(device);
    expect(controller.connection).toMatchObject({
      status: 'needs-definition',
      vendorId: TEST_VID,
      productId: TEST_PID,
    });
    await expect(
      controller.provideDefinition({ ...optionKeyboard, productId: '0x9999' }),
    ).rejects.toThrow(/not for the connected keyboard/);
    expect(registry.find(TEST_VID, 0x9999)).toBeNull();
    await controller.provideDefinition(optionKeyboard);
    expect(controller.connection.status).toBe('ready');
    expect(controller.definitionSource).toBe('user');
    expect(controller.layoutOptions).toEqual([0, 0]);
  });

  it('does not let a definition for another keyboard take the place of a built-in one', async () => {
    const { controller, registry } = setup();
    await controller.connect(
      new SimulatedKeyboard({ vendorId: TEST_VID, productId: TEST_PID, rows: 1, cols: 3 }),
    );
    const nut65 = { ...optionKeyboard, vendorId: '0x342D', productId: '0xE51A' };
    await expect(controller.provideDefinition(nut65)).rejects.toThrow(/not for the connected/);
    expect(registry.find(0x342d, 0xe51a)?.source).toBe('builtin');
  });

  it('reports connection errors with advice', async () => {
    const { controller } = setup();
    const device = nut65Keyboard();
    vi.spyOn(device, 'open').mockRejectedValue(new DOMException('Failed to open the device.'));
    await controller.connect(device);
    expect(controller.connection.status).toBe('error');
    if (controller.connection.status === 'error') {
      expect(controller.connection.message).toMatch(/Close other apps/);
    }
  });

  it('rejects devices without a VIA protocol version', async () => {
    const { controller } = setup();
    await controller.connect(nut65Keyboard({ protocolVersion: 0 }));
    expect(controller.connection.status).toBe('error');
  });

  it('changes keys and reverts when the keyboard refuses', async () => {
    const { controller, notify } = setup();
    const device = nut65Keyboard();
    await controller.connect(device);
    await controller.setKeycode(1, 0, 0, 0x29);
    expect(device.keymap[1]?.[0]?.[0]).toBe(0x29);
    expect(controller.keymap[1]?.[0]?.[0]).toBe(0x29);
    await expect(controller.setKeycode(9, 0, 0, 1)).rejects.toThrow(RangeError);

    const refusing = nut65Keyboard({ unsupportedCommands: [Command.DynamicKeymapSetKeycode] });
    await controller.connect(refusing);
    await controller.setKeycode(0, 0, 0, 0x29);
    expect(controller.keymap[0]?.[0]?.[0]).toBe(0);
    expect(notify).toHaveBeenCalledWith('error', expect.stringMatching(/Could not change the key/));
  });

  it('resets the keymap', async () => {
    const { controller } = setup();
    const device = createDemoKeyboard();
    await controller.connect(device, { demo: true });
    const original = controller.keymap[0]?.[0]?.[0];
    await controller.setKeycode(0, 0, 0, 0x04);
    await controller.resetKeymap();
    expect(controller.keymap[0]?.[0]?.[0]).toBe(original);
  });

  it('says so when the keyboard does not come back after a factory reset', async () => {
    const { controller } = setup();
    await controller.connect(createDemoKeyboard());
    vi.spyOn(ViaClient, 'connect').mockRejectedValueOnce(new Error('no answer'));
    await controller.resetEeprom();
    expect(controller.connection).toEqual({ status: 'error', message: 'no answer' });
    expect(controller.definition).toBeNull();
  });

  it('applies lighting changes immediately and saves them after a pause', async () => {
    const { controller } = setup();
    const device = nut65Keyboard();
    await controller.connect(device);
    const [brightness, effect] = collectControls(NUT65_DEFINITION.menus);
    controller.setMenuValue(brightness!, [10]);
    controller.setMenuValue(brightness!, [20]);
    controller.setMenuValue(effect!, [4]);
    expect(controller.menuValues.id_qmk_rgb_matrix_brightness).toEqual([20]);
    await controller.flushPendingWrites();
    expect(device.customValue('3,1')).toEqual([20]);
    expect(device.customValue('3,2')).toEqual([4]);
    expect(device.savedChannels).toEqual([3]);
  });

  it('notifies when saving lighting fails', async () => {
    const { controller, notify } = setup();
    await controller.connect(nut65Keyboard({ unsupportedCommands: [Command.CustomSave] }));
    const [brightness] = collectControls(NUT65_DEFINITION.menus);
    controller.setMenuValue(brightness!, [10]);
    await controller.flushPendingWrites();
    expect(notify).toHaveBeenCalledWith('error', expect.stringMatching(/Could not save lighting/));
  });

  it('says so when the keyboard is gone before an edit is saved', async () => {
    const { controller, notify } = setup();
    const device = nut65Keyboard();
    await controller.connect(device);
    const [brightness] = collectControls(NUT65_DEFINITION.menus);
    controller.setMenuValue(brightness!, [10]);
    await controller.handleDeviceRemoved(device);
    expect(device.savedChannels).toEqual([]);
    expect(notify).toHaveBeenCalledWith('error', expect.stringMatching(/is not saved/));
  });

  it('saves an edit before it disconnects on purpose', async () => {
    const { controller, notify } = setup();
    const device = nut65Keyboard();
    await controller.connect(device);
    const [brightness] = collectControls(NUT65_DEFINITION.menus);
    controller.setMenuValue(brightness!, [20]);
    await controller.disconnect();
    expect(device.savedChannels).toEqual([3]);
    expect(notify).not.toHaveBeenCalled();
  });

  it('requires a valid light bar response on each connection and debounces saves separately', async () => {
    const { controller } = setup();
    const demo = createDemoKeyboard();
    await controller.connect(demo);
    expect(demo.receivedReports.filter((r) => r[0] === Command.CustomSetValue)).toHaveLength(0);
    controller.setLightBar({ mode: 5 });
    controller.setLightBar({ brightness: 3 });
    controller.setLightBar({ brightness: 1 });
    await controller.flushPendingWrites();
    expect(demo.customValue('76,66')).toEqual([82, 86, 1, 5, 1, 0]);
    expect(demo.savedChannels).toEqual([76]);
    await controller.refreshMenuValues();
    expect(controller.lightBar).toEqual({ mode: 5, brightness: 1, music: false });

    for (const reply of [
      [],
      [82, 86, 2, 5, 1, 0],
      [82, 86, 1, 13, 0, 0],
      [82, 86, 1, 0, 5, 0],
      [82, 86, 1, 0, 0, 2],
    ]) {
      const stock = nut65Keyboard({ customValues: { '76,66': reply } });
      await controller.connect(stock);
      expect(controller.ready).toBe(true);
      expect(controller.lightBar).toBeNull();
      controller.setLightBar({ mode: 2 });
      await controller.flushPendingWrites();
      expect(stock.receivedReports.some((r) => r[0] === Command.CustomSetValue)).toBe(false);
      expect(stock.savedChannels).toEqual([]);
    }
  });

  it('stops sending bar commands if the firmware refuses a write', async () => {
    const { controller, notify } = setup();
    const device = nut65Keyboard({
      customValues: { '76,66': [82, 86, 1, 0, 3, 0] },
      unsupportedCommands: [Command.CustomSetValue],
    });
    await controller.connect(device);
    controller.setLightBar({ mode: 1 });
    controller.setLightBar({ mode: 2 });
    await controller.flushPendingWrites();
    expect(device.receivedReports.filter((r) => r[0] === Command.CustomSetValue)).toHaveLength(1);
    expect(controller.lightBar).toBeNull();
    expect(device.savedChannels).toEqual([]);
    expect(notify).toHaveBeenCalledWith(
      'error',
      expect.stringMatching(/Could not apply light bar/),
    );
  });

  it('puts macros in the place of all there are', async () => {
    const { controller } = setup();
    const device = nut65Keyboard();
    await controller.connect(device);
    await controller.saveMacros([[{ type: 'text', text: 'abc' }]]);
    expect(controller.macros).toHaveLength(16);
    expect(controller.macros[0]).toEqual([{ type: 'text', text: 'abc' }]);
    await controller.saveMacros([]);
    expect(controller.macros.every((macro) => macro.length === 0)).toBe(true);
    expect(device.macroBytes.every((byte) => byte === 0)).toBe(true);
    controller.undo();
    await controller.flushPendingWrites();
    expect(String.fromCharCode(...device.macroBytes.slice(0, 3))).toBe('abc');
    const long = [{ type: 'text', text: 'x'.repeat(600) } as const];
    await expect(controller.saveMacros([long])).rejects.toThrow(/only has room for 512/);
    expect(controller.macros[0]).toEqual([{ type: 'text', text: 'abc' }]);
  });

  it('changes layout options', async () => {
    const { controller, registry } = setup();
    registry.add(optionKeyboard);
    const device = new SimulatedKeyboard({
      vendorId: TEST_VID,
      productId: TEST_PID,
      rows: 1,
      cols: 3,
    });
    await controller.connect(device);
    await controller.setLayoutOptions([1, 2]);
    expect(controller.layoutOptions).toEqual([1, 2]);
    expect(device.layoutOptions).toBe(0b110);
  });

  it('exports and imports backups', async () => {
    const { controller } = setup();
    const device = nut65Keyboard();
    await controller.connect(device);
    await controller.setKeycode(2, 1, 1, 0x7e03);
    await controller.saveMacros([[{ type: 'text', text: 'm0' }]]);
    const backup = JSON.parse(JSON.stringify(controller.exportBackup())) as unknown;

    const target = nut65Keyboard();
    await controller.connect(target);
    const warnings = await controller.importBackup(backup);
    expect(warnings).toEqual([]);
    expect(target.keymap[2]?.[1]?.[1]).toBe(0x7e03);
    expect(controller.macros[0]).toEqual([{ type: 'text', text: 'm0' }]);
    expect(target.customValue('3,4')).toEqual([10, 200]);
  });

  it('restores lighting that is off, and lighting onto keys that are off', async () => {
    const { controller } = setup();
    for (const [saved, now] of [
      [0, 1],
      [5, 0],
      [0, 0],
    ] as const) {
      const device = nut65Keyboard();
      device.setCustomValue('3,2', [saved]);
      await controller.connect(device);
      const backup = JSON.parse(JSON.stringify(controller.exportBackup())) as unknown;

      const target = nut65Keyboard();
      target.setCustomValue('3,1', [7]);
      target.setCustomValue('3,4', [8, 9]);
      target.setCustomValue('3,2', [now]);
      await controller.connect(target);
      await controller.importBackup(backup);
      expect(['3,1', '3,2', '3,4'].map((id) => target.customValue(id))).toEqual([
        [128],
        [saved],
        [10, 200],
      ]);
      expect(target.savedChannels).toEqual([3]);
    }
  });

  it('mirrors key presses onto the demo keyboard', async () => {
    const { controller } = setup();
    const device = createDemoKeyboard();
    await controller.connect(device, { demo: true });
    expect(controller.simulateKeyEvent('KeyQ', true)).toBe(true);
    expect((await controller.readMatrix()).flat().filter(Boolean)).toHaveLength(1);
    controller.simulateKeyEvent('KeyQ', false);
    expect((await controller.readMatrix()).flat().some(Boolean)).toBe(false);
    expect(controller.simulateKeyEvent('BrowserBack', true)).toBe(false);
  });

  it('identifies the keyboard and performs a factory reset', async () => {
    const { controller } = setup();
    const device = createDemoKeyboard();
    await controller.connect(device, { demo: true });
    vi.useFakeTimers();
    const identify = controller.identify();
    await vi.runAllTimersAsync();
    await identify;
    vi.useRealTimers();
    expect(device.indications).toHaveLength(6);
    await controller.saveMacros([]);
    await controller.resetEeprom();
    expect(controller.connection.status).toBe('ready');
  });

  it('cleans up when the keyboard is unplugged or disconnected', async () => {
    const { controller, notify } = setup();
    const device = nut65Keyboard();
    await controller.connect(device);
    expect(controller.isConnectedTo(device)).toBe(true);
    await controller.handleDeviceRemoved({});
    expect(controller.ready).toBe(true);
    await controller.handleDeviceRemoved(device);
    expect(controller.connection.status).toBe('disconnected');
    expect(device.opened).toBe(false);
    expect(notify).toHaveBeenCalledWith('info', expect.stringMatching(/disconnected/));

    await controller.connect(device);
    await controller.disconnect();
    expect(controller.keymap).toEqual([]);
    expect(() => controller.readMatrix()).toThrow(/No keyboard/);
  });
});

describe('keymap edits', () => {
  it('puts keys back that the keyboard refuses, and says so once', async () => {
    const { controller, notify } = setup();
    await controller.connect(
      nut65Keyboard({ unsupportedCommands: [Command.DynamicKeymapSetKeycode] }),
    );
    const before = JSON.parse(JSON.stringify(controller.keymap)) as unknown;
    const key = { layer: 0, row: 0, keycode: 4 };
    await controller.setKeys([
      { ...key, col: 0 },
      { ...key, col: 1 },
    ]);
    expect(controller.keymap).toEqual(before);
    expect(notify).toHaveBeenCalledOnce();
    expect(notify.mock.calls[0]?.[1]).toMatch(/^Could not change 2 keys: /);
  });

  it('forgets edits when the keymap is reset', async () => {
    const { controller } = setup();
    await controller.connect(createDemoKeyboard());
    await controller.setKeycode(0, 0, 1, 4);
    expect(controller.canUndo).toBe(true);
    await controller.undo();
    expect([controller.canUndo, controller.canRedo]).toEqual([false, true]);
    await controller.setKeycode(0, 0, 1, 5);
    expect(controller.canRedo).toBe(false);
    await controller.resetKeymap();
    expect(controller.canUndo).toBe(false);
    await controller.undo();
    await controller.redo();
    await expect(controller.setKeycode(9, 0, 0, 4)).rejects.toThrow('does not exist');
  });
});

describe('ToastStore and ConfirmStore', () => {
  it('shows and dismisses toasts', () => {
    vi.useFakeTimers();
    const toasts = new ToastStore();
    const id = toasts.push('info', 'hello');
    toasts.push('error', 'stays', 0);
    expect(toasts.items.map((t) => t.message)).toEqual(['hello', 'stays']);
    vi.advanceTimersByTime(4000);
    expect(toasts.items.map((t) => t.id)).not.toContain(id);
    for (let i = 0; i < 10; i++) toasts.push('success', `n${i}`, 0);
    expect(toasts.items).toHaveLength(5);
    vi.useRealTimers();
  });

  it('resolves confirmations and cancels superseded ones', async () => {
    const confirm = new ConfirmStore();
    const first = confirm.ask({ title: 'A', message: 'a' });
    const second = confirm.ask({ title: 'B', message: 'b' });
    await expect(first).resolves.toBe(false);
    expect(confirm.current?.title).toBe('B');
    confirm.answer(true);
    await expect(second).resolves.toBe(true);
    expect(confirm.current).toBeNull();
  });
});
