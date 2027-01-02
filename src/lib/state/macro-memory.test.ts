import { describe, expect, it, vi } from 'vitest';
import { NUT65_DEFINITION } from '$lib/definition/builtin';
import { DefinitionRegistry } from '$lib/definition/registry';
import { createDemoKeyboard } from '$lib/device/demo';
import type { SimulatedKeyboard } from '$lib/device/simulated-keyboard';
import { NativeKeyboard } from '$lib/native/keyboard';
import { Command } from '$lib/via/constants';
import { played, pullCable } from '../../test/cable';
import { FakeNative } from '../../test/fake-native';
import { MemoryStorage, nut65Keyboard } from '../../test/fixtures';
import { KeyboardController } from './keyboard-controller.svelte';

const bytesOf = (...texts: string[]) => [...new TextEncoder().encode(`${texts.join('\0')}\0`)];
const OLD = ['Hello', 'Second', 'Third'];
/** It goes over two blocks, and moves the others. */
const LONG = 'Hello from a much longer macro than before';

const withMacros = (...texts: string[]) => nut65Keyboard({ macroData: bytesOf(...texts) });
/** All of the memory as one byte, and the last one. */
const blank = (byte: number, mark: number) => [...new Array<number>(511).fill(byte), mark];
const isWrite = ([command]: Uint8Array) =>
  command === Command.MacroSetBuffer || command === Command.MacroReset;
const writes = ({ receivedReports }: SimulatedKeyboard) => receivedReports.filter(isWrite).length;

/** The app, with the same storage again after a restart. */
function start(storage: MemoryStorage | null = new MemoryStorage()) {
  const notify = vi.fn();
  const registry = new DefinitionRegistry(new MemoryStorage(), [NUT65_DEFINITION]);
  const controller = new KeyboardController({ registry, notify, storage });
  const macros = controller.macroMemory;
  /** Types something and leaves the entry. */
  const write = (index: number, text: string) => {
    macros.type(index, text);
    return macros.done();
  };
  const told = () => notify.mock.calls.map(([, message]) => message as string);
  return { controller, macros, write, told, notify };
}

type App = ReturnType<typeof start>;

async function connected(device = withMacros(...OLD)) {
  const app = start();
  await app.controller.connect(device);
  return { ...app, device };
}

describe('macros in the keyboard', () => {
  it('are saved once the user is done with one, and only what differs', async () => {
    const { device, macros, controller, write } = await connected();
    for (const text of ['Hell', 'Hel', 'Help']) macros.type(0, text);
    expect([macros.waits, macros.dirty, macros.textOf(0)]).toEqual([true, false, 'Help']);
    await controller.flushPendingWrites();
    expect(writes(device), 'never while typing').toBe(0);
    await write(0, 'Hullo');
    expect([played(device), played(device, 1)]).toEqual(['Hullo', 'Second']);
    expect(device.macroWear).toBe(3);
    const before = writes(device);
    await macros.done();
    await write(0, 'Hullo');
    expect(writes(device), 'nothing changed').toBe(before);
    expect([macros.dirty, macros.unsaved, macros.loss]).toEqual([false, false, '']);
  });

  it('go back and forth with the keys of the keymap', async () => {
    const { device, macros, controller, write } = await connected();
    const key = () => device.keymap[0]?.[0]?.[0];
    await write(0, 'One');
    await controller.setKeycode(0, 0, 0, 4);
    await write(1, 'Two');
    const now = async () => {
      await controller.flushPendingWrites();
      await controller.readKeys();
      return [played(device), played(device, 1), key()];
    };
    expect(await now()).toEqual(['One', 'Two', 4]);
    expect(controller.undo()).toEqual([1]);
    expect(await now()).toEqual(['One', 'Second', 4]);
    expect(controller.undo()).toEqual([]);
    expect(await now()).toEqual(['One', 'Second', 0]);
    controller.undo();
    expect(await now()).toEqual(['Hello', 'Second', 0]);
    expect(controller.canUndo).toBe(false);
    for (let step = 0; step < 3; step++) controller.redo();
    expect(await now()).toEqual(['One', 'Two', 4]);

    // What is being typed is the first to go.
    macros.type(2, 'Not this');
    expect([controller.canUndo, controller.canRedo]).toEqual([true, false]);
    controller.undo();
    await now();
    expect([macros.textOf(2), played(device, 2)]).toEqual(['Third', 'Third']);
    macros.remove([0, 1]);
    expect(await now()).toEqual(['', '', 4]);
    controller.undo();
    expect(await now()).toEqual(['One', 'Two', 4]);
  });

  it('keep what cannot be saved by its reason, and hold nothing else up', async () => {
    const { device, macros, controller, write } = await connected();
    await write(0, '{KC_NOPE}');
    await write(1, 'Saved');
    await write(2, 'é');
    await write(3, 'x'.repeat(600));
    expect([0, 1, 2].map((index) => played(device, index))).toEqual(['Hello', 'Saved', 'Third']);
    expect(macros.amiss).toEqual([0, 2, 3]);
    expect(macros.matterOf(0)).toBe('Unknown key "KC_NOPE".');
    expect(macros.matterOf(2)).toMatch(/ASCII/);
    expect(macros.matterOf(3)).toMatch(/only has room for 512/);
    expect(macros.textOf(0)).toBe('{KC_NOPE}');
    expect(macros.unsaved).toBe(true);
    expect(macros.loss).toBe('These keyboard macros are not saved: M0, M2, M3.');

    // Each of them was a step.
    controller.undo();
    expect(macros.amiss).toEqual([0, 2]);
    controller.redo();
    expect(macros.matterOf(3)).toMatch(/only has room/);
    for (let step = 0; step < 4; step++) controller.undo();
    await controller.flushPendingWrites();
    expect([macros.amiss, macros.textOf(0), played(device, 1)]).toEqual([[], 'Hello', 'Second']);

    await write(0, '{KC_NOPE}');
    expect(macros.loss).toBe('The keyboard macro M0 is not saved: Unknown key "KC_NOPE".');
    await write(0, '{KC_ENT}');
    expect([played(device), macros.loss]).toEqual(['\x01\x01\x28', '']);
  });

  it('save one that had no room as soon as there is some', async () => {
    const { device, macros, write, controller } = await connected(withMacros('x'.repeat(480)));
    await write(1, 'y'.repeat(100));
    expect(macros.amiss).toEqual([1]);
    await write(0, 'short');
    expect([macros.amiss, played(device, 1)]).toEqual([[], 'y'.repeat(100)]);
    // That was one step.
    controller.undo();
    await controller.flushPendingWrites();
    expect([macros.amiss, played(device)]).toEqual([[1], 'x'.repeat(480)]);
  });

  it('say how much room is left while one is typed', async () => {
    const { macros } = await connected();
    expect([macros.used, macros.size]).toEqual([6 + 7 + 6, 512]);
    macros.type(0, 'Hello!');
    expect(macros.used).toBe(20);
    macros.type(0, '{');
    expect(macros.used).toBe(19);
  });

  it('leave what another program has changed, and what the app cannot read', async () => {
    const device = nut65Keyboard({ macroData: [0x61, 0, 0x62, 0xe9, 0x01, 0x09, 0, 0x63, 0] });
    const { macros, write } = await connected(device);
    const other = await connected(device);
    await other.write(2, 'theirs');
    await write(0, 'ours');
    expect(played(device)).toBe('ours');
    expect(played(device, 1)).toBe('b\xe9\x01\x09');
    expect(played(device, 2)).toBe('theirs');
    expect(macros.textOf(2)).toBe('theirs');
  });

  it.each([
    ['goes back at once', 'Hello', ({ controller }: App) => controller.undo()],
    ['deletes another', 'ours', ({ macros }: App) => macros.remove([1])],
    ['leaves two at once', 'ours', ({ write }: App) => write(1, 'quick')],
  ])('leave what another program has changed to somebody who %s', async (_, first, act) => {
    const device = withMacros(...OLD);
    const app = await connected(device);
    await (await connected(device)).write(2, 'theirs');
    const before = writes(device);
    const written = app.write(0, 'ours');
    // The keyboard is being read.
    void act(app);
    await written;
    await app.controller.flushPendingWrites();
    expect([played(device), played(device, 2)]).toEqual([first, 'theirs']);
    expect(app.macros.textOf(2)).toBe('theirs');
    if (first === 'Hello') expect(writes(device), 'there was nothing to write').toBe(before);
  });

  it('are all as in a backup, whatever another program has put there', async () => {
    const device = withMacros(...OLD);
    const { controller } = await connected(device);
    const backup = JSON.parse(JSON.stringify(controller.exportBackup())) as unknown;
    await (await connected(device)).write(2, 'theirs');
    await controller.importBackup(backup);
    expect(played(device, 2)).toBe('Third');
  });

  it('tell of codes that the app cannot read', async () => {
    const odd = [0x62, 0xe9, 0, 0x61, 0x01, 0x04, 0x35, 0x7c, 0, 0xe9, 0];
    const { macros, device, write } = await connected(nut65Keyboard({ macroData: odd }));
    expect([0, 1, 2, 3].map((index) => macros.hasMore(index))).toEqual([true, false, true, false]);
    await write(0, 'c');
    expect([macros.hasMore(0), played(device)]).toEqual([false, 'c']);
  });

  it('say why the keyboard did not take them, and try again', async () => {
    const { device, macros, write, told, controller } = await connected();
    const send = device.sendReport.bind(device);
    device.sendReport = (report) =>
      isWrite(report) ? Promise.reject(new Error('busy')) : send(report);
    await write(0, 'New');
    await macros.done();
    expect(macros.problem).toBe('busy');
    expect(told()).toEqual(["Could not save the keyboard's macros: busy"]);
    expect(macros.loss).toMatch(/could not be saved: busy$/);
    expect(controller.exportBackup().macros, 'nobody knows').toBeUndefined();
    expect(macros.textOf(0)).toBe('New');
    device.sendReport = send;
    await macros.done();
    expect([played(device), macros.problem, macros.loss]).toEqual(['New', '', '']);

    // Once is not worth a word.
    let fails = 1;
    device.sendReport = (report) =>
      isWrite(report) && fails-- > 0 ? Promise.reject(new Error('busy')) : send(report);
    await write(0, 'Newer');
    expect([played(device), told().length]).toEqual(['Newer', 1]);
  });

  it('are left alone by firmware that has none, or takes none', async () => {
    const none = await connected(nut65Keyboard({ unsupportedCommands: [Command.MacroGetCount] }));
    expect([none.macros.count, none.controller.macros]).toEqual([0, []]);
    await none.controller.saveMacros([]);
    const { macros, write } = await connected(
      nut65Keyboard({ unsupportedCommands: [Command.MacroSetBuffer] }),
    );
    await write(0, 'New');
    expect(macros.problem).toMatch(/does not support command/);
  });
});

describe('a cable that is pulled', () => {
  const NEW = [LONG, 'Second', 'Third'];
  // The mark, two blocks, and the mark again.
  const cases = [1, 2, 3, 4].flatMap((at) => [0, 1, 28].map((arrived) => [at, arrived] as const));

  /** Types a macro and has the cable pulled while it is written. */
  async function cutOff(at: number, arrived: number, storage = new MemoryStorage()) {
    const device = withMacros(...OLD);
    const app = start(storage);
    await app.controller.connect(device);
    pullCable(device, at, arrived, () => void app.controller.handleDeviceRemoved(device));
    await app.write(0, LONG);
    await vi.waitFor(() => expect(app.controller.connection.status).toBe('disconnected'));
    return { ...app, device, storage };
  }

  const all = (device: SimulatedKeyboard) => [0, 1, 2].map((index) => played(device, index));

  it('at any moment has the keyboard play all of the old ones, all of the new ones or none', async () => {
    const plain = await connected();
    await plain.write(0, LONG);
    expect(writes(plain.device)).toBe(4);
    const seen = new Set<string>();
    for (const [at, arrived] of cases) {
      const macros = all((await cutOff(at, arrived)).device);
      expect([OLD, NEW, [null, null, null]]).toContainEqual(macros);
      seen.add(String(macros[0]));
    }
    expect([...seen]).toEqual(['Hello', 'null', LONG]);
  });

  it.each(cases)('at write %i after %i bytes is put right the next time', async (at, arrived) => {
    const { controller, device, macros, told } = await cutOff(at, arrived);
    expect(told().at(-1)).toMatch(/^What you typed for its macros is not saved yet/);
    expect(macros.unsaved).toBe(true);
    const state = played(device);
    await controller.connect(device);
    expect(macros.cutOff).toBe(false);
    expect(macros.textOf(0)).toBe(LONG);
    if (state === 'Hello') {
      // It may be another keyboard, as nothing of this is on it.
      expect(all(device)).toEqual(OLD);
      expect(macros.matterOf(0)).toBe('the keyboard was unplugged first.');
      await macros.done();
      expect(all(device)).toEqual(OLD);
      await macros.saveAfterAll(0);
    } else if (state === null)
      expect(told().at(-1)).toMatch(/^Your macros are on the keyboard now/);
    expect(all(device)).toEqual(NEW);
    expect([macros.amiss, macros.unsaved, macros.loss]).toEqual([[], false, '']);
  });

  it.each(cases)('at write %i after %i bytes is put right after a restart', async (at, arrived) => {
    const { device, storage } = await cutOff(at, arrived);
    const state = played(device);
    const { controller, macros } = start(storage);
    await controller.connect(device);
    expect(all(device)).toEqual(state === 'Hello' ? OLD : NEW);
    expect(macros.cutOff).toBe(false);
  });

  it('and pulled again while that is put right', async () => {
    const { controller, device, macros } = await cutOff(2, 5);
    for (const [at, arrived] of [
      [1, 9],
      [2, 1],
      [2, 0],
    ] as const) {
      pullCable(device, at, arrived, () => void controller.handleDeviceRemoved(device));
      await controller.connect(device);
      expect(controller.ready).toBe(false);
      expect(played(device)).toBeNull();
    }
    await controller.connect(device);
    expect(all(device)).toEqual(NEW);
    expect(macros.loss).toBe('');
  });

  it('by somebody else leaves macros that nobody takes for the truth', async () => {
    const { device } = await cutOff(3, 28);
    const { controller, macros, told, write } = start(new MemoryStorage());
    await controller.connect(device);
    expect(macros.cutOff).toBe(true);
    expect(told()).toEqual([expect.stringMatching(/was cut off, so it plays none/)]);
    const before = writes(device);
    await macros.done();
    await controller.setKeycode(0, 0, 0, 4);
    expect(writes(device), 'nothing by itself').toBe(before);
    expect((await controller.readKeys()).macros).toBeNull();
    expect(controller.exportBackup().macros).toBeUndefined();

    await macros.useAsTheyAre();
    expect([macros.cutOff, played(device)]).toEqual([false, LONG]);
    expect(controller.exportBackup().macros?.[0]).toBe(LONG);

    // Or once the user has changed one of them.
    const again = await cutOff(3, 28);
    await controller.connect(again.device);
    await write(5, '{');
    expect(macros.cutOff).toBe(true);
    await write(5, 'Mine');
    expect([macros.cutOff, played(again.device, 5)]).toEqual([false, 'Mine']);
  });

  it('leaves nothing behind once it is over', async () => {
    const jobs = (storage: MemoryStorage) => storage.data.get('rust-via.macros');
    // Before the mark was there.
    const { controller, device, macros, storage } = await cutOff(1, 0);
    await controller.connect(device);
    await macros.saveAfterAll(0);
    expect([played(device), jobs(storage)]).toEqual([LONG, '[]']);

    // The first write fails, and then another one, until the user has another idea.
    const send = device.sendReport.bind(device);
    let fails = 1;
    device.sendReport = (report) =>
      isWrite(report) && fails-- > 0 ? Promise.reject(new Error('busy')) : send(report);
    macros.type(0, 'Once');
    await macros.done();
    expect([played(device), jobs(storage)]).toEqual(['Once', '[]']);
    fails = 2;
    macros.type(0, 'Twice');
    await macros.done();
    expect(macros.problem).toBe('busy');
    macros.type(0, 'Something else');
    await macros.done();
    expect([played(device), jobs(storage)]).toEqual(['Something else', '[]']);
    fails = 2;
    macros.type(0, 'And back');
    await macros.done();
    controller.undo();
    await controller.flushPendingWrites();
    expect([macros.problem, jobs(storage)]).toEqual(['', '[]']);
  });

  it.each(['another one', 'this one'])('asks when VIA may have cleared %s', async (which) => {
    const storage = new MemoryStorage();
    const mine = nut65Keyboard();
    const app = start(storage);
    await app.controller.connect(mine);
    pullCable(mine, 2, 0, () => void app.controller.handleDeviceRemoved(mine));
    await app.write(0, LONG);

    const found = nut65Keyboard({ macroData: blank(0, 0xff) });
    for (const { controller, macros } of [app, start(storage)]) {
      await controller.connect(found);
      expect([macros.cutOff, macros.canFinish, writes(found)]).toEqual([true, true, 0]);
      await controller.disconnect();
    }
    const { controller: later, macros } = start(storage);
    await later.connect(found);
    await (which === 'this one' ? macros.finish() : macros.useAsTheyAre());
    expect(played(found)).toBe(which === 'this one' ? LONG : '');
    expect([macros.cutOff, macros.canFinish]).toEqual([false, false]);
    expect(storage.data.get('rust-via.macros')).toBe('[]');
  });

  it('has what was typed back when the user says that it was this one', async () => {
    const { controller, macros, write } = start();
    const device = nut65Keyboard();
    await controller.connect(device);
    pullCable(device, 2, 0, () => void controller.handleDeviceRemoved(device));
    await write(0, LONG);
    await controller.connect(device);
    expect([macros.textOf(0), macros.rests(0), macros.canFinish]).toEqual([LONG, true, true]);
    await macros.finish();
    expect([played(device), macros.amiss, macros.loss]).toEqual([LONG, [], '']);
  });

  it('can begin in memory that was never written', async () => {
    for (const write of [true, false]) {
      const device = nut65Keyboard({ macroData: blank(0xff, 0xff) });
      const app = await connected(device);
      expect([app.macros.cutOff, app.macros.has(0), app.macros.used]).toEqual([true, false, 0]);
      await (write ? app.write(1, 'Hi') : app.macros.useAsTheyAre());
      expect([played(device), played(device, 1)]).toEqual(['', write ? 'Hi' : '']);
      expect([app.macros.cutOff, app.macros.problem]).toEqual([false, '']);
    }
  });

  it('while somebody types keeps the text for that keyboard', async () => {
    const { controller, device, macros, told } = await connected();
    macros.type(1, 'Half a sen');
    await controller.handleDeviceRemoved(device);
    expect(told().at(-1)).toMatch(/^What you typed for its macros/);
    expect(macros.loss).toBe(
      'The keyboard macro M1 is not saved: the keyboard was unplugged first.',
    );
    // Neither another keyboard nor the demo gets it.
    const other = withMacros('Other');
    await controller.connect(other);
    expect([macros.amiss, macros.textOf(1)]).toEqual([[], '']);
    await controller.connect(createDemoKeyboard(), { demo: true });
    await macros.done();
    expect(macros.amiss).toEqual([]);
    expect(macros.unsaved, 'it is still there').toBe(true);

    await controller.connect(device);
    expect([macros.textOf(1), macros.rests(1)]).toEqual(['Half a sen', true]);
    macros.type(1, 'Half a sentence');
    await macros.done();
    expect([played(device, 1), macros.loss]).toEqual(['Half a sentence', '']);
    expect(writes(other)).toBe(0);
  });

  it('has nothing to say when all is saved', async () => {
    const { controller, device, write, told } = await connected();
    await write(0, 'Saved');
    await controller.handleDeviceRemoved(device);
    expect(told()).toEqual(['The keyboard was disconnected.']);
  });
});

describe('two keyboards after each other', () => {
  it('each keep their own, also when one of them was cut off', async () => {
    const { controller, macros, write } = start();
    // They are the same in every way.
    const [one, two] = [withMacros(...OLD), withMacros(...OLD)];
    await controller.connect(one);
    pullCable(one, 2, 28, () => void controller.handleDeviceRemoved(one));
    await write(0, LONG);
    await controller.connect(two);
    expect([played(two), writes(two)]).toEqual(['Hello', 0]);
    await controller.disconnect();
    await controller.connect(one);
    expect(played(one)).toBe(LONG);
    expect(macros.loss).toBe('');
    await controller.connect(two);
    expect([macros.textOf(0), controller.canUndo]).toEqual(['Hello', false]);
    expect(writes(two)).toBe(0);
  });

  it('are not mixed up by going back, nor by a restored backup', async () => {
    const { controller, macros, write, device } = await connected();
    await write(0, 'One');
    await write(1, '{');
    const backup = JSON.parse(JSON.stringify(controller.exportBackup())) as unknown;
    const other = withMacros('Two', 'Two', 'Two', 'Two');
    await controller.connect(other);
    controller.undo();
    await controller.flushPendingWrites();
    expect([played(other), macros.textOf(1)]).toEqual(['Two', 'Two']);
    await write(3, '{');
    await controller.importBackup(backup);
    expect([0, 1, 2, 3].map((index) => played(other, index))).toEqual([
      'One',
      'Second',
      'Third',
      '',
    ]);
    expect([macros.amiss, controller.canUndo]).toEqual([[], false]);
    expect(played(device)).toBe('One');
  });

  it.each([false, true])(
    'never write to the one that took the place of the other',
    async (same) => {
      const native = new FakeNative();
      const { controller, write } = start();
      const [one, two] = [withMacros(...OLD), withMacros('Other')];
      Object.assign(two, { productId: one.productId + 1 });
      const info = native.plug(one);
      const next = native.plug(two);
      // As on Linux.
      if (same) Object.assign(next, { path: info.path });
      await controller.connect(new NativeKeyboard(native, info));
      pullCable(one, 2, 5, () => native.unplug());
      // The app has not heard of it, and even tries again.
      await write(0, LONG);
      expect([writes(two), played(two)]).toEqual([0, 'Other']);
      await controller.setKeycode(0, 0, 0, 4).catch(() => undefined);
      expect(two.keymap[0]?.[0]?.[0]).toBe(0);
    },
  );

  it('leave the demo out of it', async () => {
    const storage = new MemoryStorage();
    const { controller, macros, write } = start(storage);
    const demo = createDemoKeyboard();
    await controller.connect(demo, { demo: true });
    await write(0, 'Just a try');
    await write(1, '{');
    macros.type(2, 'And another');
    expect([macros.unsaved, macros.loss]).toEqual([false, '']);
    expect(played(demo)).toBe('Just a try');
    await controller.handleDeviceRemoved(demo);
    expect([macros.unsaved, macros.loss]).toEqual([false, '']);
    expect([...storage.data.keys()]).toEqual([]);
  });
});
