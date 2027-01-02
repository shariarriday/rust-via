import { describe, expect, it, vi } from 'vitest';
import type { Cause } from '$lib/backup/history';
import { NativeKeyboard } from '$lib/native/keyboard';
import { connectedDemo } from '../../test/controller';
import { FakeNative } from '../../test/fake-native';
import { ProfilesStore } from './profiles.svelte';
import { RestorePointsStore } from './restore-points.svelte';

const DAY = 24 * 60 * 60 * 1000;

async function setup({ keyboard = true, demo = false } = {}) {
  const native = new FakeNative();
  const { controller, device } = await connectedDemo();
  const plug = () => controller.connect(new NativeKeyboard(native, native.plug(device)));
  if (!demo) await controller.disconnect();
  if (keyboard && !demo) await plug();
  const ask = vi.fn(async () => true);
  const store = new RestorePointsStore({ controller, native }, ask);
  const causes = () => native.history.map(({ cause }): Cause => cause);
  return { native, controller, store, ask, causes, plug };
}

describe('RestorePointsStore', () => {
  it('keeps one copy a day, when something changed', async () => {
    const { native, controller, store, causes } = await setup();
    const now = Date.now();
    await store.daily(now);
    expect(store.points).toMatchObject([{ cause: 'daily', keyboard: 'NUT65' }]);
    expect(native.history[0]?.setup).toMatchObject({ desktop: {}, app: { protocolVersion: 12 } });

    await controller.setKeycode(0, 0, 0, 0x04);
    await store.daily(now);
    expect(causes()).toEqual(['daily']);
    await store.daily(now + DAY);
    expect(causes()).toEqual(['daily', 'daily']);
    await store.daily(now + 2 * DAY);
    expect(causes(), 'nothing changed').toHaveLength(2);
  });

  it('makes no more copies when edits are saved again and again', async () => {
    const { native, store, causes } = await setup();
    const profiles = new ProfilesStore(native);
    await profiles.load();
    const now = Date.now();
    for (let edit = 1; edit <= 30; edit++) {
      profiles.addMacro();
      await profiles.done();
      await store.daily(now);
    }
    expect(native.saves).toBe(30);
    expect(causes()).toEqual(['daily']);
    await store.daily(now + DAY);
    expect(causes()).toEqual(['daily', 'daily']);
  });

  it('remembers across restarts that today is done', async () => {
    const { native, controller, store, causes, ask } = await setup();
    await store.daily();
    await controller.setKeycode(0, 0, 0, 0x04);
    await new RestorePointsStore({ controller, native }, ask).daily();
    expect(causes()).toHaveLength(1);
  });

  it('waits until the keyboard shows its own lighting', async () => {
    const { native, store, causes } = await setup();
    native.ownLighting = false;
    await store.daily();
    expect(causes()).toEqual([]);
    native.ownLighting = true;
    await store.daily();
    expect(causes()).toEqual(['daily']);
  });

  it('does without the lighting when it never shows', async () => {
    const { native, store, causes } = await setup();
    native.ownLighting = false;
    const listed = vi.spyOn(native, 'restorePoints');
    const now = Date.now();
    await store.daily(now);
    await store.daily(now + 29 * 60_000);
    expect(causes()).toEqual([]);
    expect(listed, 'not read for nothing').not.toHaveBeenCalled();
    await store.daily(now + 30 * 60_000);
    expect(causes()).toEqual(['daily']);
    expect(native.history[0]?.setup).toMatchObject({ name: 'NUT65' });
    expect(native.history[0]?.setup).not.toHaveProperty('customValues');
  });

  it('keeps a copy for each keyboard', async () => {
    const { native, store } = await setup();
    const now = Date.now();
    native.history.push({ id: now, cause: 'daily', keyboard: 'Other', setup: { name: 'Other' } });
    await store.daily(now);
    expect(store.points.map(({ keyboard }) => keyboard)).toEqual(['NUT65', 'Other']);
  });

  it('spares the copy that a change still needs', async () => {
    const { native, store } = await setup();
    const keep = vi.spyOn(native, 'keepRestorePoint');
    await store.before('restore', async () => {}, 7);
    expect(keep).toHaveBeenCalledWith('restore', expect.anything(), [7]);
  });

  it('spares the copies that somebody may still put back', async () => {
    const { native, controller, ask } = await setup();
    const watcher = { needed: [3, 4], around: (_: Cause, change: () => Promise<void>) => change() };
    const store = new RestorePointsStore({ controller, native }, ask, () => watcher);
    const keep = vi.spyOn(native, 'keepRestorePoint');
    await store.daily();
    expect(keep).toHaveBeenLastCalledWith('daily', expect.anything(), [3, 4]);
    await store.before('restore', async () => {}, 7);
    expect(keep).toHaveBeenLastCalledWith('restore', expect.anything(), [7, 3, 4]);
  });

  it('keeps a copy without a keyboard, and another once there is one', async () => {
    const { store, plug } = await setup({ keyboard: false });
    await store.daily();
    expect(store.points).toMatchObject([{ keyboard: null }]);
    await plug();
    await store.daily();
    expect(store.points).toMatchObject([{ keyboard: 'NUT65' }, { keyboard: null }]);
  });

  it('keeps a copy of how it was before a change', async () => {
    const { native, controller, store } = await setup();
    await store.before('keymap-reset', () => controller.setKeycode(0, 0, 0, 0x04));
    expect(store.points[0]?.cause).toBe('keymap-reset');
    const { layers } = (await store.read(store.points[0]!)) as { layers: string[][] };
    expect(layers[0]?.[0]).toBe('KC_ESC');
    // Better without its lighting than not at all.
    native.ownLighting = false;
    await store.before('factory-reset', async () => {});
    expect(native.history[0]?.cause).toBe('factory-reset');
    expect(native.history[0]?.setup).not.toHaveProperty('customValues');
  });

  it('tells who has to know what is about to change', async () => {
    const { native, controller, ask } = await setup();
    const steps: string[] = [];
    const around = async (cause: Cause, change: () => Promise<void>) => {
      steps.push(`${cause} after ${native.history.length} copy`);
      await change();
    };
    const watcher = { needed: [], around };
    const store = new RestorePointsStore({ controller, native }, ask, () => watcher);
    await store.before('keymap-reset', async () => void steps.push('change'));
    expect(steps).toEqual(['keymap-reset after 1 copy', 'change']);
  });

  it('asks before going on without a copy', async () => {
    const { native, store, ask } = await setup();
    const change = vi.fn(async () => {});
    native.rejectSave = 'the disk is full';
    ask.mockResolvedValueOnce(false);
    await store.before('restore', change);
    expect(ask).toHaveBeenCalledWith(
      expect.objectContaining({ message: expect.stringContaining('the disk is full') }),
    );
    expect(change).not.toHaveBeenCalled();

    native.rejectSave = 'the disk is full';
    await store.before('restore', change);
    expect(change).toHaveBeenCalledOnce();
  });

  it('goes on after a change that failed, and says why a copy is missing', async () => {
    const { native, store, causes } = await setup();
    const change = () => Promise.reject(new Error('no answer'));
    await expect(store.before('restore', change)).rejects.toThrow('no answer');
    native.history.length = 0;
    native.rejectSave = 'the disk is full';
    await store.daily();
    expect(store.problem).toBe('the disk is full');
    await store.daily();
    expect(store.problem).toBe('');
    expect(causes()).toEqual(['daily']);
  });

  it('never takes the keyboard of the demo for the real one', async () => {
    const { store, causes } = await setup({ demo: true });
    await store.before('keymap-reset', async () => {});
    expect(causes()).toEqual([]);
    await store.before('restore', async () => {});
    expect(store.points).toMatchObject([{ cause: 'restore', keyboard: null }]);
  });

  it('looks again and again until it is stopped', async () => {
    const { store, causes } = await setup({ keyboard: false });
    vi.useFakeTimers();
    try {
      const daily = vi.spyOn(store, 'daily');
      const stop = store.watch();
      await vi.advanceTimersByTimeAsync(15_000);
      expect(causes()).toEqual(['daily']);
      await vi.advanceTimersByTimeAsync(15_000);
      expect(daily).toHaveBeenCalledTimes(2);
      stop();
      await vi.advanceTimersByTimeAsync(60_000);
      expect(daily).toHaveBeenCalledTimes(2);
    } finally {
      vi.useRealTimers();
    }
  });
});
