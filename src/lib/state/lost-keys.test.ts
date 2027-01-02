import { describe, expect, it, vi } from 'vitest';
import type { SimulatedKeyboard } from '$lib/device/simulated-keyboard';
import { KeycodeCodec } from '$lib/keycodes/codec';
import { NativeKeyboard } from '$lib/native/keyboard';
import { played } from '../../test/cable';
import { connectedDemo } from '../../test/controller';
import { FakeNative } from '../../test/fake-native';
import { freshNut65 as firmware, MemoryStorage } from '../../test/fixtures';
import { LostKeysStore, type Offer } from './lost-keys.svelte';
import { RestorePointsStore } from './restore-points.svelte';

const codec = new KeycodeCodec({ protocolVersion: 12 });
const F13 = codec.parse('KC_F13');
const MINE = [1, 2, 3, 4].map((col) => ({ layer: 0, row: 0, col, keycode: F13 + col }));
const HELLO = [[{ type: 'text', text: 'Hello' } as const]];
const DAY = 24 * 60 * 60_000;

async function setup() {
  const native = new FakeNative();
  const { controller, toasts } = await connectedDemo();
  await controller.disconnect();
  const storage = new MemoryStorage();
  const start = () => {
    const restorePoints = new RestorePointsStore(
      { controller, native },
      async () => true,
      () => lostKeys,
    );
    const deps = { controller, native, restorePoints, toasts, storage };
    const lostKeys: LostKeysStore = new LostKeysStore(deps);
    return { restorePoints, lostKeys };
  };
  let app = start();
  /** Plugs a keyboard in, in place of the one that was there. */
  const plug = async (device: SimulatedKeyboard, serial?: string) => {
    native.unplug();
    await controller.disconnect();
    await app.lostKeys.follow();
    await controller.connect(new NativeKeyboard(native, native.plug(device, 'NUT65', serial)));
    await app.lostKeys.follow();
    return app.lostKeys.offer;
  };
  /** The user sets the keyboard up, and the app keeps its copy, unless it has one of that day. */
  const personalise = async (day = 0) => {
    await controller.setKeys(MINE);
    await controller.saveMacros(HELLO);
    await app.lostKeys.follow();
    await app.restorePoints.daily(Date.now() + day * DAY);
  };
  return {
    native,
    controller,
    toasts,
    storage,
    plug,
    personalise,
    app: () => app,
    restart: () => (app = start()),
  };
}

describe('LostKeysStore', () => {
  it('offers what a firmware update has taken, and puts back only that', async () => {
    const { native, controller, toasts, plug, personalise, app } = await setup();
    const first = firmware();
    expect(await plug(first)).toBeNull();
    await personalise();
    expect(await plug(first), 'nothing happened').toBeNull();

    // The new firmware has another key next to Backspace.
    const updated = firmware({ 14: 'KC_PSCR' });
    const offer = await plug(updated);
    expect(offer?.point.cause).toBe('daily');
    expect(offer?.lost.keys).toEqual(MINE);
    expect(offer?.lost.macros?.[0]).toEqual(HELLO[0]);
    const writes = () =>
      updated.receivedReports.filter(([command = 0]) => [0x05, 0x0f, 0x13].includes(command));
    expect(writes(), 'never without asking').toEqual([]);

    await app().lostKeys.putBack();
    await app().lostKeys.follow();
    expect(app().lostKeys.offer).toBeNull();
    expect(toasts.items.at(-1)?.message).toBe('Your keymap is back.');
    expect(updated.keymap[0]?.[0]?.slice(0, 5)).toEqual([
      codec.parse('KC_ESC'),
      ...MINE.map(({ keycode }) => keycode),
    ]);
    expect(updated.keymap[0]?.[0]?.[14]).toBe(codec.parse('KC_PSCR'));
    expect(writes().filter(([command]) => command === 0x05)).toHaveLength(MINE.length);
    expect(native.history[0]?.cause).toBe('restore');
    expect(controller.canUndo).toBe(true);
    expect(await plug(updated)).toBeNull();
  });

  describe('when putting back is cut off', () => {
    const LONG = [[{ type: 'text', text: 'Hello from my own macro, which is long.' } as const]];
    const WRITES = [0x05, 0x0f];

    /** Puts the keymap back on a keyboard that is unplugged at one of the writes. */
    async function cutOff(at: number) {
      const all = await setup();
      const { native, controller, plug, app } = all;
      await plug(firmware());
      await controller.setKeys(MINE);
      await controller.saveMacros(LONG);
      await app().lostKeys.follow();
      await app().restorePoints.daily();
      const reset = firmware();
      await plug(reset);
      const info = await native.keyboard();
      const send = native.viaRequest.bind(native);
      let writes = 0;
      native.viaRequest = async (data) => {
        if (WRITES.includes(data[0]!)) writes += 1;
        if (writes === at) void controller.handleDeviceRemoved(info);
        if (writes >= at) throw new Error('no answer');
        return send(data);
      };
      await app().lostKeys.putBack();
      expect(all.toasts.items.map(({ message }) => message)).not.toContain('Your keymap is back.');
      native.viaRequest = send;
      return { ...all, reset };
    }

    const asked = (offer: Offer | null) => [offer?.cutOff, offer?.lost.macros?.[0]];

    // Four keys, then the mark. With nothing but that, VIA may have cleared the macros.
    it.each([1, 3, 5, 6])('goes on after a restart, from write %i', async (at) => {
      const { controller, reset, toasts, plug, app, restart } = await cutOff(at);
      expect(played(reset)).toBe(at === 6 ? null : '');
      restart();
      expect(asked(await plug(reset))).toEqual([true, LONG[0]]);
      await app().lostKeys.putBack();
      expect(toasts.items.at(-1)?.message).toBe('Your keymap is back.');
      expect(played(reset)).toBe(LONG[0]![0]!.text);
      expect(controller.keymap[0]?.[0]?.slice(1, 5)).toEqual(MINE.map(({ keycode }) => keycode));
      expect(app().lostKeys.offer).toBeNull();
      expect(await plug(reset)).toBeNull();
    });

    // The text in two parts, and the mark again.
    it.each([7, 8])('has nothing left to ask, from write %i', async (at) => {
      const { reset, plug, restart } = await cutOff(at);
      expect(played(reset), 'the mark is there').toBeNull();
      restart();
      // The macros finish themselves.
      expect(await plug(reset)).toBeNull();
      expect(played(reset)).toBe(LONG[0]![0]!.text);
      expect(await plug(reset)).toBeNull();
    });

    it('asks again when nobody knows what was being written', async () => {
      const { native, reset, app, storage } = await cutOff(7);
      // As when the app was ended before it could take that down.
      const { controller, toasts } = await connectedDemo(reset, { demo: false });
      const lostKeys = new LostKeysStore({
        controller,
        native,
        restorePoints: app().restorePoints,
        toasts,
        storage,
      });
      await lostKeys.follow();
      expect(asked(lostKeys.offer)).toEqual([true, LONG[0]]);
      await controller.setKeycode(0, 2, 0, F13);
      await lostKeys.follow();
      expect(asked(lostKeys.offer)).toEqual([true, LONG[0]]);
      await lostKeys.putBack();
      expect(played(reset)).toBe(LONG[0]![0]!.text);
      expect(lostKeys.offer).toBeNull();
    });

    it('goes on after an error half way, with the keyboard still there', async () => {
      const { native, controller, reset, plug, app } = await cutOff(1);
      await plug(reset);
      const send = native.viaRequest.bind(native);
      native.viaRequest = async (data) => {
        if (data[0] === 0x0f && data[3] !== 1) throw new Error('no answer');
        return send(data);
      };
      await app().lostKeys.putBack();
      await app().lostKeys.follow();
      expect(asked(app().lostKeys.offer)).toEqual([true, LONG[0]]);
      native.viaRequest = send;
      await controller.macroMemory.done();
      await app().lostKeys.follow();
      expect([app().lostKeys.offer, played(reset)]).toEqual([null, LONG[0]![0]!.text]);
    });

    it('spares macros that were not being written', async () => {
      const { controller, reset, plug, app } = await cutOff(1);
      await plug(reset);
      await controller.saveMacros(HELLO);
      await app().lostKeys.follow();
      const offer = await plug(reset);
      expect(asked(offer)).toEqual([true, undefined]);
      expect(offer?.lost.keys).toEqual(MINE);
    });
  });

  it('asks once, and again only after another reset', async () => {
    const { controller, plug, personalise, app, restart } = await setup();
    const keyboard = firmware();
    await plug(keyboard);
    await personalise();
    const reset = firmware();
    expect(await plug(reset)).not.toBeNull();

    // Nobody has answered yet, not even after a restart and with a newer copy.
    await controller.setKeycode(0, 2, 0, F13);
    await app().lostKeys.follow();
    await app().restorePoints.daily(Date.now() + DAY);
    restart();
    expect((await plug(reset))?.lost.keys).toEqual(MINE);

    app().lostKeys.keep();
    expect(app().lostKeys.offer).toBeNull();
    expect(await plug(reset)).toBeNull();
    restart();
    expect(await plug(reset)).toBeNull();
    await personalise(2);
    expect(await plug(firmware())).not.toBeNull();
  });

  it('still works after the user kept a keymap and then went back by hand', async () => {
    const { controller, plug, personalise, app } = await setup();
    await plug(firmware());
    await personalise();
    const reset = firmware();
    await plug(reset);
    app().lostKeys.keep();
    await controller.setKeys(MINE);
    await controller.saveMacros(HELLO);
    await app().lostKeys.follow();
    expect(await plug(reset)).toBeNull();
    expect((await plug(firmware()))?.lost.keys).toEqual(MINE);
  });

  it('does not offer again what was turned down', async () => {
    const { plug, personalise, app } = await setup();
    await plug(firmware());
    await personalise();
    await plug(firmware());
    await new Promise((resolve) => setTimeout(resolve, 2));
    app().lostKeys.keep();
    expect(await plug(firmware({ 14: 'KC_PSCR' }))).toBeNull();
  });

  it('asks later when the copies could not be read', async () => {
    const { native, controller, plug, personalise, app } = await setup();
    await plug(firmware());
    await personalise();
    const reset = firmware();
    const list = vi.spyOn(native, 'restorePoints').mockRejectedValue(new Error('busy'));
    expect(await plug(reset)).toBeNull();
    await app().lostKeys.follow();
    await app().lostKeys.follow();
    expect(list, 'not over and over').toHaveBeenCalledTimes(1);
    list.mockRestore();
    // With the next change, or the next time.
    await controller.setKeycode(0, 2, 0, F13);
    await app().lostKeys.follow();
    expect(app().lostKeys.offer?.lost.keys).toEqual(MINE);
    vi.spyOn(native, 'restorePoints').mockRejectedValueOnce(new Error('busy'));
    expect(await plug(reset)).toBeNull();
    await app().lostKeys.follow();
    expect((await plug(reset))?.lost.keys).toEqual(MINE);
  });

  it('has the copy kept that it asks about, also without the keyboard', async () => {
    const { controller, plug, personalise, app } = await setup();
    await plug(firmware());
    await personalise();
    expect(app().lostKeys.needed).toEqual([]);
    const offer = await plug(firmware());
    expect(app().lostKeys.needed).toEqual([offer?.point.id]);
    await controller.disconnect();
    await app().lostKeys.follow();
    expect(app().lostKeys.needed).toEqual([offer?.point.id]);
  });

  it('closes the question when the user puts everything back by hand', async () => {
    const { controller, plug, personalise, app } = await setup();
    await plug(firmware());
    await personalise();
    expect((await plug(firmware()))?.lost.keys).toHaveLength(MINE.length);
    await controller.setKeys(MINE.slice(1));
    await app().lostKeys.follow();
    expect(app().lostKeys.offer?.lost.keys).toEqual(MINE.slice(0, 1));
    await controller.setKeys(MINE);
    await controller.saveMacros(HELLO);
    await app().lostKeys.follow();
    expect(app().lostKeys.offer).toBeNull();
  });

  it('says nothing after a reset in the app', async () => {
    const { controller, plug, personalise, app } = await setup();
    const keyboard = firmware();
    await plug(keyboard);
    await personalise();
    const { lostKeys, restorePoints } = app();
    await restorePoints.before('keymap-reset', () => controller.resetKeymap());
    await lostKeys.follow();
    expect(lostKeys.offer).toBeNull();
    await personalise();
    await restorePoints.before('factory-reset', () => controller.resetEeprom());
    await lostKeys.follow();
    expect(lostKeys.offer).toBeNull();
    expect(await plug(keyboard)).toBeNull();
    // Nor does an update offer what the user got rid of.
    expect(await plug(firmware({ 14: 'KC_PSCR' }))).toBeNull();
  });

  it('knows its own reset when the keyboard went away for it', async () => {
    const { controller, plug, personalise, app } = await setup();
    await plug(firmware());
    await personalise();
    await app().restorePoints.before('factory-reset', () => controller.disconnect());
    expect(await plug(firmware())).toBeNull();

    // But a reset that failed is none.
    await personalise();
    const refused = () => Promise.reject(new Error('not supported'));
    await expect(app().restorePoints.before('factory-reset', refused)).rejects.toThrow();
    expect(await plug(firmware())).not.toBeNull();
  });

  it('learns from a reset here what the firmware comes with', async () => {
    const { controller, plug, personalise, app } = await setup();
    const keyboard = firmware({ 14: 'KC_PSCR' });
    await plug(keyboard);
    await app().restorePoints.before('keymap-reset', () => controller.resetKeymap());
    await personalise();
    // This one differs from what the app knows about the model.
    expect((await plug(firmware({ 14: 'KC_DEL' })))?.lost.keys).toEqual(MINE);
  });

  it('does not confuse two keyboards of the same model', async () => {
    const { controller, plug, personalise, app } = await setup();
    const mine = firmware();
    await plug(mine, 'one');
    await personalise();
    expect(await plug(firmware(), 'two')).toBeNull();
    // It is careful with both from then on.
    expect(await plug(firmware(), 'one')).toBeNull();

    // Without serial numbers, it learns that from the answer.
    const { plug: swap, personalise: change, app: other } = await setup();
    const [here, there] = [firmware(), firmware()];
    await swap(here);
    await change();
    expect(await swap(there)).not.toBeNull();
    other().lostKeys.keep();
    expect(await swap(here)).toBeNull();
    expect(await swap(there)).toBeNull();
    expect(app().lostKeys.offer ?? controller.isDemo).toBe(false);
  });

  it('starts afresh when an update brings another serial number', async () => {
    const { plug, personalise } = await setup();
    await plug(firmware(), 'one');
    await personalise();
    await new Promise((resolve) => setTimeout(resolve, 2));
    // It may as well be another keyboard.
    expect(await plug(firmware({ 14: 'KC_PSCR' }), 'two')).toBeNull();
    expect(await plug(firmware(), 'two'), 'nor what is from before').toBeNull();
    await personalise(1);
    expect((await plug(firmware(), 'two'))?.lost.keys).toEqual(MINE);
  });

  it('says nothing while two of them are plugged in', async () => {
    const { native, plug, personalise } = await setup();
    await plug(firmware());
    await personalise();
    const all = vi.spyOn(native, 'keyboards');
    all.mockImplementation(async () => {
      const info = (await native.keyboard())!;
      return [info, { ...info, path: 'other' }];
    });
    expect(await plug(firmware())).toBeNull();
    all.mockRestore();
    expect(await plug(firmware())).toBeNull();
  });

  it('has nothing to say about other changes, the demo and copies it cannot read', async () => {
    const { native, controller, storage, plug, personalise, app } = await setup();
    await plug(firmware());
    await personalise();
    // Another program was used.
    const other = firmware();
    await other.open();
    await other.sendReport(Uint8Array.from([0x05, 0, 0, 1, 0, 4, ...new Array(26).fill(0)]));
    const kept = [...native.history];
    native.history.length = 0;
    expect(await plug(other), 'there is no copy').toBeNull();
    native.history.push({ ...kept[0]!, setup: { name: 'NUT65' } });
    expect(await plug(firmware({ 14: 'KC_PSCR' }))).toBeNull();

    const before = storage.data.get('rust-via.keyboards');
    native.unplug();
    await controller.connect(firmware(), { demo: true });
    await app().lostKeys.follow();
    expect(app().lostKeys.offer).toBeNull();
    expect(storage.data.get('rust-via.keyboards')).toBe(before);
    // Nor does it trip over what it remembers.
    storage.setItem('rust-via.keyboards', '{');
    expect(await plug(firmware())).toBeNull();
  });

  it('keeps asking about keys that the keyboard refused', async () => {
    const { native, toasts, plug, personalise, app } = await setup();
    await plug(firmware());
    await personalise();
    await plug(firmware());
    const send = native.viaRequest.bind(native);
    native.viaRequest = async (data) => {
      if (data[0] === 0x05 && data[3] === 1) throw new Error('no answer');
      return send(data);
    };
    await app().lostKeys.putBack();
    await app().lostKeys.follow();
    expect(app().lostKeys.offer?.lost).toMatchObject({ keys: [{ col: 1 }], macros: null });
    expect(toasts.items.map(({ message }) => message)).not.toContain('Your keymap is back.');
  });

  it('writes nothing when no copy of the present could be kept, or the keyboard is another', async () => {
    const { native, controller, toasts, plug, personalise, app } = await setup();
    await plug(firmware());
    await personalise();
    const reset = firmware();
    await plug(reset);
    const { restorePoints, lostKeys } = app();
    const started = lostKeys.putBack();
    const real = controller.info;
    controller.info = { ...real! };
    await started;
    expect(toasts.items.at(-1)?.message).toBe(
      'Could not put it back: the keyboard was unplugged or replaced.',
    );
    controller.info = real;
    const ask = vi.spyOn(restorePoints, 'before').mockResolvedValueOnce();
    await lostKeys.putBack();
    expect(ask).toHaveBeenCalled();
    expect(lostKeys.offer).not.toBeNull();
    expect(reset.keymap).toEqual(firmware().keymap);
    expect(native.history.at(0)?.cause).toBe('restore');
  });
});
