import { describe, expect, it } from 'vitest';
import { DemoPlugins } from './demo';
import { NO_LIGHTS, type PluginStatus } from './model';
import { unseen } from './visible';

const stock = { ...NO_LIGHTS, strip: 'unsupported' } as const;
const music: PluginStatus = {
  id: 'music',
  name: 'Music light',
  description: '',
  program: null,
  fields: [],
  enabled: true,
  settings: { keys: false },
  readings: null,
  problem: null,
  onlyOnStrip: true,
};

describe('unseen', () => {
  it('tells what a plugin lacks on a keyboard without a light bar', () => {
    expect(unseen(music, stock)).toBe('keys');
    expect(unseen({ ...music, settings: { keys: true } }, stock)).toBeNull();
    expect(unseen({ ...music, settings: {} }, stock)).toBe('bar');
  });

  it('believes what programs show, as their settings may not tell', () => {
    const external = { ...music, program: 'python clock.py', settings: {} };
    expect(unseen(external, stock)).toBe('bar');
    expect(unseen({ ...external, onlyOnStrip: false }, stock)).toBeNull();
    expect(unseen({ ...external, settings: { keys: false } }, stock)).toBe('keys');
  });

  it('says nothing while a plugin is off, or something else is in the way', () => {
    expect(unseen({ ...music, enabled: false }, stock)).toBeNull();
    expect(unseen(music, { ...stock, singleKeys: true })).toBeNull();
    for (const strip of ['idle', 'ready', 'showing', 'error'] as const) {
      expect(unseen(music, { ...stock, strip })).toBeNull();
    }
  });
});

describe('DemoPlugins', () => {
  it('lets a plugin that is tried out go first', async () => {
    const demo = new DemoPlugins();
    for (const id of ['music', 'ambient']) await demo.enablePlugin(id, true);
    expect((await demo.lightsStatus()).owner).toBe('music');
    expect(await demo.showPlugin('ambient')).toBe(true);
    expect((await demo.lightsStatus()).owner).toBe('ambient');
    expect(await demo.showPlugin('volume')).toBe(false);
  });
});
