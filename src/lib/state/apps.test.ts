import { afterEach, expect, it, vi } from 'vitest';
import { FakeNative } from '../../test/fake-native';
import { InstalledApps } from './apps.svelte';

afterEach(() => vi.useRealTimers());

it('reads the apps when they are needed, and again only after a while', async () => {
  vi.useFakeTimers();
  const native = new FakeNative();
  const apps = new InstalledApps(native);
  expect(native.appsRead).toBe(0);
  void apps.refresh();
  // Whoever asks meanwhile waits for the same answer.
  await apps.refresh();
  expect(apps.all).toEqual(native.apps);
  expect(native.appsRead).toBe(1);

  // A failure leaves those that are known.
  vi.advanceTimersByTime(61_000);
  native.rejectSave = 'the shell does not answer';
  await apps.refresh();
  expect(native.appsRead).toBe(2);
  expect(apps.all).toEqual(native.apps);
});
