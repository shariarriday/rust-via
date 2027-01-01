import { describe, expect, it } from 'vitest';
import { DemoPlugins } from './demo';
import { NO_LIGHTS, type PluginStatus } from './model';
import { doing, unseen } from './visible';

const stock = { ...NO_LIGHTS, strip: 'unsupported' } as const;
const music: PluginStatus = {
  id: 'music',
  name: 'Music light',
  description: '',
  program: null,
  fields: [],
  enabled: true,
  begun: true,
  settings: { keys: false },
  readings: null,
  problem: null,
  showing: false,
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

describe('doing', () => {
  const on = { ...music, settings: { keys: true }, showing: true };
  const timer = { ...on, id: 'timer', name: 'Focus timer' };
  const all = [timer, on];
  const bar = { ...NO_LIGHTS, strip: 'showing', owner: 'music' } as const;
  const text = (plugin: PluginStatus, lights = {}) => doing(plugin, all, { ...bar, ...lights });

  it('names the lights a plugin has', () => {
    expect(text(on)).toEqual({ text: 'On the light bar', shows: true });
    const keys = { keysOwner: 'music', keys: '#ff0000' };
    expect(text(on, keys)?.text).toBe('On the light bar and the keys');
    expect(text(on, { ...keys, owner: null })?.text).toBe('On the keys');
    const single = { marksOwner: 'music', singleKeys: true };
    expect(text(on, single)?.text).toBe('On the light bar and single keys');
    // The keyboard cannot light those by themselves.
    expect(text(on, { ...single, singleKeys: false })?.text).toBe('On the light bar');
  });

  it('says that the keys follow once another window is in front', () => {
    const later = { keysOwner: 'music' };
    const both = 'On the light bar, and on the keys once you leave this window';
    expect(text(on, later)).toEqual({ text: both, shows: true });
    expect(text(on, { ...later, strip: 'unsupported' })?.text).toBe(
      'On the keys once you leave this window',
    );
  });

  it('says what goes first, or that there is nothing to show', () => {
    const first = { text: 'Waits: Focus timer goes first', shows: false };
    expect(text(on, { owner: 'timer' })).toEqual(first);
    const stockKeys = { strip: 'unsupported', owner: 'music', keysOwner: 'timer' };
    expect(text(on, stockKeys)).toEqual(first);
    expect(text({ ...on, showing: false }, { owner: null })).toEqual({
      text: 'Nothing to show now',
      shows: false,
    });
  });

  it('says that everything is paused, and not that there is nothing to show', () => {
    const paused = (plugin: PluginStatus, lights = {}) =>
      doing(plugin, all, { ...bar, ...lights }, true);
    expect(paused({ ...on, showing: false }, { owner: null })).toEqual({
      text: 'Paused',
      shows: false,
    });
    expect(paused({ ...on, enabled: false })).toBeNull();
    expect(paused(on, { off: true })).toBeNull();
  });

  it('says nothing while nothing can show', () => {
    expect(text({ ...on, enabled: false })).toBeNull();
    expect(text(on, { off: true })).toBeNull();
    expect(text(on, { strip: 'idle' })).toBeNull();
    expect(text(music, { strip: 'unsupported' })).toBeNull();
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
