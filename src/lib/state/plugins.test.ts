import { describe, expect, it } from 'vitest';
import { DemoPlugins } from '$lib/plugins/demo';
import type { LightsStatus } from '$lib/plugins/model';
import { PluginsStore } from './plugins.svelte';

/** Answers status questions only when told to. */
class SlowPlugins extends DemoPlugins {
  answer = () => {};

  override async lightsStatus(): Promise<LightsStatus> {
    const status = await super.lightsStatus();
    await new Promise<void>((resolve) => (this.answer = resolve));
    return status;
  }
}

describe('PluginsStore', () => {
  it('does not let an older status undo turning the lights off', async () => {
    const backend = new SlowPlugins();
    const store = new PluginsStore(backend);
    const refresh = store.refresh();
    await Promise.resolve();
    await store.turnOff(true);
    backend.answer();
    await refresh;
    expect(store.lights.off).toBe(true);
  });

  it('moves plugins past the others that are on', async () => {
    const store = new PluginsStore(new DemoPlugins());
    for (const id of ['volume', 'music', 'ambient']) await store.enable(id, true);
    const ids = () => store.plugins.map(({ id }) => id);
    const on = () => store.plugins.filter(({ enabled }) => enabled).map(({ id }) => id);
    const before = ids();
    await store.move('ambient', -1);
    expect(on()).toEqual(['volume', 'ambient', 'music']);
    await store.move('volume', 1);
    expect(on()).toEqual(['ambient', 'volume', 'music']);
    // Those that are off keep their places among each other.
    const off = (all: string[]) => all.filter((id) => !on().includes(id));
    expect(off(ids())).toEqual(off(before));

    // At the ends there is nowhere to go.
    const moved = ids();
    expect(store.beside('ambient', -1)).toBeUndefined();
    await store.move('ambient', -1);
    await store.move('music', 1);
    expect(ids()).toEqual(moved);
  });

  it('gives one that has just begun a moment to show something', async () => {
    const backend = new DemoPlugins();
    const asked: boolean[] = [false, false, true, true];
    backend.showPlugin = async () => asked.shift() ?? false;
    const store = new PluginsStore(backend);
    expect(await store.show('music', true)).toBe(true);
    expect(asked).toEqual([true]);
    asked.unshift(false);
    expect(await store.show('music')).toBe(false);
    expect(asked).toEqual([true]);
  });

  it('does not let an older look at the plugins undo a newer one', async () => {
    const backend = new DemoPlugins();
    const { plugins } = backend;
    const answers: (() => void)[] = [];
    backend.plugins = async () => {
      const seen = await plugins.call(backend);
      await new Promise<void>((resolve) => answers.push(resolve));
      return seen;
    };
    const store = new PluginsStore(backend);
    const older = store.refresh();
    await Promise.resolve();
    await backend.turnOnPlugin('music');
    const newer = store.refresh();
    while (answers.length < 2) await Promise.resolve();
    answers[1]!();
    await newer;
    answers[0]!();
    await older;
    expect(store.plugins.find(({ id }) => id === 'music')?.enabled).toBe(true);
  });

  it('knows which plugin has the light bar', async () => {
    const store = new PluginsStore(new DemoPlugins());
    await store.refresh();
    expect(store.owner).toBeUndefined();
    await store.enable('ambient', true);
    expect(store.owner?.name).toBe('Screen light');
  });
});
