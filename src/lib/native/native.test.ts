import { beforeEach, describe, expect, it, vi } from 'vitest';
import { CommandChannel } from '$lib/hid/command-channel';
import { nut65Keyboard } from '../../test/fixtures';
import { FakeNative } from '../../test/fake-native';
import { tauriNative } from './index';
import { NativeKeyboard } from './keyboard';

const tauri = vi.hoisted(() => ({
  isTauri: vi.fn(() => true),
  invoke: vi.fn(),
  listen: vi.fn(),
}));
vi.mock('@tauri-apps/api/core', () => ({ isTauri: tauri.isTauri, invoke: tauri.invoke }));
vi.mock('@tauri-apps/api/event', () => ({ listen: tauri.listen }));

const info = { path: '/dev/hidraw3', vendorId: 0x342d, productId: 0xe51a, name: 'NUT65' };

describe('tauriNative', () => {
  beforeEach(() => tauri.isTauri.mockReturnValue(true));

  it('is absent in a plain browser', () => {
    tauri.isTauri.mockReturnValue(false);
    expect(tauriNative()).toBeNull();
  });

  it('calls the Rust commands', async () => {
    const native = tauriNative()!;
    tauri.invoke.mockResolvedValueOnce(info);
    expect(await native.keyboard()).toEqual(info);
    expect(tauri.invoke).toHaveBeenLastCalledWith('keyboard');

    tauri.invoke.mockResolvedValueOnce([1, 0, 12]);
    expect(await native.viaRequest(Uint8Array.of(1), info)).toEqual(Uint8Array.of(1, 0, 12));
    expect(tauri.invoke).toHaveBeenLastCalledWith('via_request', {
      path: info.path,
      model: { vendorId: info.vendorId, productId: info.productId },
      command: [1],
    });

    const displays = [{ name: 'DP-1', width: 2560, height: 1440, primary: true }];
    tauri.invoke.mockResolvedValueOnce(displays);
    expect(await native.screenDisplays()).toEqual(displays);
    expect(tauri.invoke).toHaveBeenLastCalledWith('screen_displays');
  });

  it('keeps restore points in the core', async () => {
    const native = tauriNative()!;
    await native.keepRestorePoint('daily', { layers: [] }, [7]);
    expect(tauri.invoke).toHaveBeenLastCalledWith('keep_restore_point', {
      cause: 'daily',
      setup: { layers: [] },
      spare: [7],
    });
    await native.restorePoints();
    expect(tauri.invoke).toHaveBeenLastCalledWith('restore_points');
    await native.readRestorePoint(12);
    expect(tauri.invoke).toHaveBeenLastCalledWith('read_restore_point', { id: 12 });
    await native.refusedKeyboard();
    expect(tauri.invoke).toHaveBeenLastCalledWith('refused_keyboard');
  });

  it('says whether what it saves has to be finished', async () => {
    const native = tauriNative()!;
    const config = new FakeNative().profiles;
    await native.saveProfiles(config);
    expect(tauri.invoke).toHaveBeenLastCalledWith('save_profiles', { config, finished: false });
    await native.saveProfiles(config, true);
    expect(tauri.invoke).toHaveBeenLastCalledWith('save_profiles', { config, finished: true });
    await native.checkProfiles(config);
    expect(tauri.invoke).toHaveBeenLastCalledWith('check_profiles', { config });
  });

  it('has the core quit and open pages', async () => {
    const native = tauriNative()!;
    await native.startAtLogin(true);
    expect(tauri.invoke).toHaveBeenLastCalledWith('start_at_login', { on: true });
    await native.noteUnsaved(true);
    expect(tauri.invoke).toHaveBeenLastCalledWith('note_unsaved', { unsaved: true });
    await native.turnLabels(false);
    expect(tauri.invoke).toHaveBeenLastCalledWith('turn_labels', { on: false });
    await native.openPage('definitions');
    expect(tauri.invoke).toHaveBeenLastCalledWith('open_page', { page: 'definitions' });
    await native.quitHeard();
    expect(tauri.invoke).toHaveBeenLastCalledWith('quit_heard');
    await native.quit();
    expect(tauri.invoke).toHaveBeenLastCalledWith('quit');
  });

  it('passes keyboard changes on', async () => {
    const stop = () => {};
    tauri.listen.mockImplementation(async (_event, handler) => {
      handler({ payload: info });
      return stop;
    });
    const listener = vi.fn();
    expect(await tauriNative()!.onKeyboardChanged(listener)).toBe(stop);
    expect(tauri.listen).toHaveBeenCalledWith('keyboard-changed', expect.any(Function));
    expect(listener).toHaveBeenCalledWith(info);
  });
});

describe('NativeKeyboard', () => {
  it('answers VIA commands through the Rust core', async () => {
    const native = new FakeNative();
    const plugged = native.plug(nut65Keyboard(), 'NUT65');
    const keyboard = new NativeKeyboard(native, plugged);
    expect(keyboard).toMatchObject({ productName: 'NUT65', vendorId: 0x342d, productId: 0xe51a });

    await keyboard.open();
    expect(keyboard.opened).toBe(true);
    const reply = await new CommandChannel(keyboard).send([0x01]);
    expect(reply[0]).toBe(0x01);
    await keyboard.close();
    expect(keyboard.opened).toBe(false);
  });

  it('recognises its own keyboard', () => {
    const keyboard = new NativeKeyboard(new FakeNative(), info);
    expect(keyboard.matches({ ...info })).toBe(true);
    expect(keyboard.matches({ ...info, path: '/dev/hidraw4' })).toBe(false);
    // Linux has given its path to another one.
    expect(keyboard.matches({ ...info, productId: info.productId + 1 })).toBe(false);
    expect(keyboard.matches(null)).toBe(false);
  });

  it('stops delivering replies to removed listeners', async () => {
    const native = { viaRequest: vi.fn(async () => Uint8Array.of(7)) } as never;
    const keyboard = new NativeKeyboard(native, info);
    const listener = vi.fn();
    keyboard.onInputReport(listener)();
    await keyboard.sendReport(Uint8Array.of(7));
    expect(listener).not.toHaveBeenCalled();
  });
});
