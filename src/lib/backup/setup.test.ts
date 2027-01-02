import { describe, expect, it } from 'vitest';
import { createDemoKeyboard } from '$lib/device/demo';
import { NativeKeyboard } from '$lib/native/keyboard';
import { connectedDemo } from '../../test/controller';
import { FakeNative } from '../../test/fake-native';
import { nut65Keyboard } from '../../test/fixtures';
import { collectDesktop } from './desktop';
import { collectSetup, planRestore, restoreSetup } from './setup';

/** The desktop app, with a keyboard that is not the demo's when wanted. */
async function setup({ keyboard = true } = {}) {
  const native = new FakeNative();
  const { controller, device } = await connectedDemo();
  await controller.disconnect();
  if (keyboard) await controller.connect(new NativeKeyboard(native, native.plug(device)));
  return { native, controller, device };
}

describe('collectSetup', () => {
  it('reads the lighting again, which the keys of the keyboard may have changed', async () => {
    const { device, ...places } = await setup();
    device.setCustomValue('3,1', [77]);
    const { customValues, desktop } = await collectSetup(places);
    expect(customValues?.id_qmk_rgb_matrix_brightness).toEqual([77]);
    expect(desktop).toEqual(await collectDesktop(places.native));
  });

  it('reads the keys and macros again, which another program may have changed', async () => {
    const places = await setup();
    const text = [{ type: 'text', text: 'Hi' } as const];
    const { controller: other } = await connectedDemo(places.device);
    await other.setKeycode(0, 0, 0, 0x04);
    await other.saveMacros([text]);
    const { layers, macros } = await collectSetup(places);
    expect(layers?.[0]?.[0]).toBe('KC_A');
    expect(macros?.[0]).toBe('Hi');
  });

  it('leaves out macros that are half written, and then does not promise them', async () => {
    const { native, controller } = await setup({ keyboard: false });
    const half = nut65Keyboard({ macroData: [0x61, ...new Array<number>(510).fill(0), 0xff] });
    await controller.connect(new NativeKeyboard(native, native.plug(half)));
    const places = { native, controller };
    const copy = await collectSetup(places);
    expect(copy.layers).toHaveLength(4);
    expect('macros' in copy).toBe(false);
    const { message } = planRestore({ ...copy, desktop: undefined }, 'the copy', places);
    expect(message).toMatch(/^The keymap and lighting on the keyboard will/);
  });

  it("leaves out lighting that is not the keyboard's own", async () => {
    const { native, controller } = await setup();
    native.ownLighting = false;
    const shown = await collectSetup({ controller, native });
    expect(shown.customValues).toBeUndefined();
    expect(shown.layers).toHaveLength(4);

    // Something starts to show while it is read.
    native.ownLighting = true;
    const { viaRequest } = native;
    native.viaRequest = (command) => {
      native.ownLighting = false;
      return viaRequest.call(native, command);
    };
    expect((await collectSetup({ controller, native })).customValues).toBeUndefined();
  });

  it('holds what is on this computer when there is no keyboard', async () => {
    const places = await setup({ keyboard: false });
    expect(Object.keys(await collectSetup(places))).toEqual(['desktop']);
  });

  it('holds the keyboard alone in a browser', async () => {
    const { controller } = await connectedDemo(createDemoKeyboard());
    const backup = await collectSetup({ controller, native: null });
    expect(backup).toMatchObject({ name: 'NUT65' });
    expect(backup.customValues).toBeDefined();
    expect(backup.desktop).toBeUndefined();
  });
});

describe('planRestore', () => {
  it('replaces both parts when the keyboard fits', async () => {
    const places = await setup();
    const { message, ...plan } = planRestore(await collectSetup(places), 'the copy', places);
    expect(message).toBe(
      'The keymap, macros and lighting on the keyboard, and the profiles, hotkeys and live lights on this computer, will be replaced with the copy.',
    );
    expect(plan).toMatchObject({ keyboard: true, leftOut: null });
  });

  it('does not promise lighting that is not there', async () => {
    const places = await setup();
    const { customValues: _, ...backup } = await collectSetup(places);
    expect(planRestore(backup, 'the copy', places).message).toMatch(
      /^The keymap and macros on the keyboard, and/,
    );
  });

  it('restores only this computer when another keyboard is connected, and says so', async () => {
    const places = await setup();
    const other = { ...(await collectSetup(places)), vendorProductId: 1, name: 'Other' };
    const plan = planRestore(other, 'the copy', places);
    expect(plan.keyboard).toBe(false);
    expect(plan.message).toMatch(/^The profiles, hotkeys and live lights on this computer/);
    expect(plan.message).toContain('they are for Other, not for the connected keyboard.');

    const before = places.device.keymap;
    const layers = other.layers!.map((layer) => layer.map(() => 'KC_A'));
    expect(await restoreSetup({ ...other, layers }, plan, places)).toEqual([plan.leftOut]);
    expect(places.device.keymap).toEqual(before);
  });

  it('restores only this computer without a keyboard', async () => {
    const backup = await collectSetup(await setup());
    const places = await setup({ keyboard: false });
    const plan = planRestore(backup, 'the copy', places);
    expect(plan.keyboard).toBe(false);
    expect(plan.message).toContain('no keyboard is connected: they are for NUT65.');

    const { desktop: _, ...keyboardOnly } = backup;
    expect(() => planRestore(keyboardOnly, 'it', places)).toThrow('Connect the keyboard first');
    expect(() => planRestore({}, 'it', places)).toThrow('not a backup file');
  });

  it('leaves the keyboard alone when the backup has none', async () => {
    const places = await setup();
    const plan = planRestore({ desktop: await collectDesktop(places.native) }, 'it', places);
    expect(plan).toMatchObject({ keyboard: false, leftOut: null });
  });

  it('refuses macros that the keyboard has no room for', async () => {
    const places = await setup();
    const backup = { ...(await collectSetup(places)), macros: ['x'.repeat(2000)] };
    expect(() => planRestore(backup, 'it', places)).toThrow(/only has room for 896/);
  });

  it('leaves the keyboard alone when the profiles are refused', async () => {
    const places = await setup();
    const backup = await collectSetup(places);
    const layers = backup.layers!.map((layer) => layer.map(() => 'KC_A'));
    const plan = planRestore({ ...backup, layers }, 'it', places);
    const before = places.device.keymap;
    places.native.rejectSave = 'profile "Code" is listed twice';
    await expect(restoreSetup({ ...backup, layers }, plan, places)).rejects.toBe(
      'profile "Code" is listed twice',
    );
    expect(places.device.keymap).toEqual(before);
  });

  it('tells that automations act by themselves', async () => {
    const places = await setup({ keyboard: false });
    const { profiles, ...desktop } = await collectDesktop(places.native);
    const rule = { trigger: { on: 'unlocked' }, action: 'macro', value: 'cmd{KC_ENT}' };
    const question = (...rules: object[]) =>
      planRestore({ desktop: { ...desktop, profiles: { ...profiles, rules } } }, 'it', places)
        .message;
    const off = { ...rule, enabled: false };
    expect(question(off)).not.toContain('automation');
    expect(question(off, { ...rule, enabled: true })).toMatch(
      / It has 1 automation, which acts by itself\.$/,
    );
    expect(question(rule, off, rule)).toMatch(/ 2 automations, which act by themselves\.$/);
  });

  it('finds what is wrong before anything is replaced', async () => {
    const places = await setup();
    const backup = await collectSetup(places);
    const broken = { ...backup, layers: [['KC_NOPE']] };
    expect(() => planRestore(broken, 'it', places)).toThrow('Layer 0 must contain');
    const { desktop: _, ...other } = { ...backup, vendorProductId: 1, name: 'Other' };
    expect(() => planRestore(other, 'it', places)).toThrow('different keyboard "Other"');
  });
});
