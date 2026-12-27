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

  it('moves plugins within the list', async () => {
    const store = new PluginsStore(new DemoPlugins());
    await store.refresh();
    const ids = () => store.plugins.map(({ id }) => id);
    expect(ids()).toEqual(['progress', 'usage', 'music', 'system', 'ambient']);
    await store.move('usage', -1);
    await store.move('ambient', -1);
    expect(ids()).toEqual(['usage', 'progress', 'music', 'ambient', 'system']);
    // At the ends there is nowhere to go.
    await store.move('usage', -1);
    await store.move('system', 1);
    expect(ids()).toEqual(['usage', 'progress', 'music', 'ambient', 'system']);
  });

  it('knows which plugin has the light bar', async () => {
    const store = new PluginsStore(new DemoPlugins());
    await store.refresh();
    expect(store.owner).toBeUndefined();
    await store.enable('ambient', true);
    expect(store.owner?.name).toBe('Ambient screen light');
  });
});
