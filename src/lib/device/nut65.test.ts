import { describe, expect, it } from 'vitest';
import { readDefaults } from '$lib/backup/reset';
import { NUT65_DEFINITION } from '$lib/definition/builtin';
import { resolveLayout } from '$lib/definition/layout';
import { collectControls } from '$lib/definition/menus';
import { KeycodeCodec } from '$lib/keycodes/codec';
import { connectClient, nut65Keyboard, smallKeyboard } from '../../test/fixtures';
import { musicKeys, readBar, readLeds } from './light-bar';
import { GenericKeyboard } from './model';
import { modelOf } from './models';

const model = modelOf(NUT65_DEFINITION.vendorId, NUT65_DEFINITION.productId);
const bar = model.lightBar!;
const layout = resolveLayout(NUT65_DEFINITION.keys);
const keyAt = (row: number, col: number) =>
  layout.keys.find((key) => key.row === row && key.col === col)!;

describe('NUT65', () => {
  it('gives every key its own LED', () => {
    const leds = layout.keys.map((key) => model.led(key));
    expect(leds).not.toContain(null);
    expect(new Set(leds).size).toBe(layout.keys.length);
    expect(model.led(keyAt(0, 0))).toBe(56);
    expect(model.led(keyAt(2, 0))).toBe(6);
    expect(model.led(keyAt(3, 2))).toBe(32);
    expect(model.led(keyAt(4, 14))).toBe(19);
    expect(model.point(keyAt(4, 14), layout)).toEqual({ x: 224, y: 51 });
  });

  it('knows what the firmware puts on its keys', () => {
    const { rows, cols } = NUT65_DEFINITION.matrix;
    const codec = new KeycodeCodec({ protocolVersion: 12 });
    const keymap = readDefaults(model.defaultKeymap, codec, cols);
    const names = model.defaultKeymap.flat().filter((name) => name !== '-');
    expect(names.filter((name) => codec.format(codec.parse(name)) !== name)).toEqual([]);
    expect(keymap.map((layer) => layer.map((row) => row.length))).toEqual(
      Array(4).fill(Array(rows - 1).fill(cols)),
    );
    // Only where there is a key.
    const known = keymap[0]!.flatMap((row, r) =>
      row.flatMap((code, c) => (code === undefined ? [] : [`${r},${c}`])),
    );
    expect(known.sort()).toEqual(layout.keys.map(({ row, col }) => `${row},${col}`).sort());
    expect(keymap[2]?.[4]?.[1]).toBe(codec.parse('KC_LALT'));
  });

  it('has a bar of 80 LEDs, which shared effects light in 15 groups', () => {
    expect(bar.leds).toHaveLength(80);
    expect(bar.leds.at(-1)).toBe(model.ledCount - 1);
    expect(bar.points).toHaveLength(80);
    expect(bar.points.filter(({ x }) => x === 0)).toHaveLength(6);
    expect(bar.points.filter(({ x }) => x === 224)).toHaveLength(5);
    const effect = collectControls(NUT65_DEFINITION.menus).find((c) => /matrix_effect$/.test(c.id));
    const shared = effect?.choices.filter((c) => bar.sharedEffects.includes(c.value));
    expect(shared?.map((c) => c.label)).toEqual([
      'Typing Heatmap',
      'Solid Reactive Multiwide',
      'Solid Reactive Cross',
      'Solid Reactive Multicross',
      'Solid Reactive Nexus',
      'Solid Reactive Multinexus',
      'Splash',
      'Multisplash',
      'Solid Splash',
      'Solid Multisplash',
    ]);
  });

  it('shows the colours of each bar mode', () => {
    const first = (mode: number, brightness = 4, ms = 0) =>
      Object.values(bar.colors({ mode, brightness, music: false }, ms)[0]!);
    expect(first(4)).toEqual([55, 0, 0]);
    expect(first(5, 0)).toEqual([8, 1, 0]);
    expect(first(6)).toEqual([39, 39, 0]);
    expect(first(8)).toEqual([0, 55, 55]);
    expect(first(12)).toEqual([0, 0, 0]);
    // A rainbow that starts with red and moves on.
    expect(first(1)).toEqual([75, 0, 0]);
    expect(first(1, 4, 160)).not.toEqual(first(1));
    // Breathing is dark, then its first colour, which the firmware shows as green.
    expect(first(3)).toEqual([0, 0, 0]);
    expect(first(3, 4, 55 * 15)).toEqual([0, 55, 0]);
  });

  it('has a base layer each for Windows and Mac', () => {
    expect(model.baseLayers.map((layer) => model.layerTitle(layer))).toEqual([
      'Layer 0 · Windows',
      'Layer 2 · Mac',
    ]);
    expect(model.layerTitle(9)).toBe('Layer 9');
  });

  it('names the keys for the music mode of its bar', () => {
    const codec = new KeycodeCodec({ protocolVersion: 12 });
    const { matrix, customKeycodes } = NUT65_DEFINITION;
    const defaults = readDefaults(model.defaultKeymap, codec, matrix.cols);
    const music = codec.encode({
      type: 'custom',
      index: customKeycodes.findIndex(({ shortName }) => shortName === 'MUS_CUT'),
    });
    const keys = (changed: [layer: number, row: number, col: number, code: number][]) => {
      const keymap = defaults.map((layer) => layer.map((row) => row.map((code) => code ?? 0)));
      for (const [layer, row, col, code] of changed) keymap[layer]![row]![col] = code;
      return musicKeys(model, customKeycodes, codec, keymap);
    };
    type Change = [layer: number, row: number, col: number, code: number];
    const windows: Change = [1, 1, 14, music];
    const mac: Change = [3, 1, 14, music];
    // As the maker ships it.
    expect(keys([windows, mac])).toBe('Fn + Delete');
    // Changed for one system only: nobody tells which one the keyboard is set to.
    expect(keys([mac])).toBe('Fn + Delete on Mac');
    expect(keys([windows])).toBe('Fn + Delete on Windows');
    expect(keys([[0, 0, 14, music], mac])).toBe('Insert on Windows, or Fn + Delete on Mac');
    // Another key for the layer, and none.
    const fn: Change = [0, 4, 11, 0];
    const caps: Change = [0, 2, 0, codec.parse('MO(1)')];
    expect(keys([windows, fn, caps])).toBe('Caps Lock + Delete on Windows');
    expect(keys([windows, fn])).toBeNull();
    expect(keys([])).toBeNull();
    expect(musicKeys(modelOf(1, 2), customKeycodes, codec, [])).toBeUndefined();
    expect(musicKeys(model, [], codec, [])).toBeUndefined();
  });

  it('runs through the colours in Solid Reactive', () => {
    const effect = model.effects['solid reactive']!;
    const settings = { h: 10, s: 255, v: 160, speed: 255 };
    expect(effect.color(settings, { x: 0, y: 0 }, 1000).h).toBe(58);
  });
});

describe('keyboards without a model', () => {
  it('spread the lights like the keys', () => {
    const generic = modelOf(0x1234, 0x5678);
    expect(generic).toBeInstanceOf(GenericKeyboard);
    expect(generic.lightBar).toBeNull();
    expect(generic.baseLayers).toEqual([0]);
    expect(generic.layerTitle(1)).toBe('Layer 1');
    expect(generic.led(keyAt(0, 0))).toBeNull();
    const left = generic.point(keyAt(0, 0), layout);
    const right = generic.point(keyAt(4, 14), layout);
    expect(left.x).toBeLessThan(10);
    expect(right.x).toBeGreaterThan(214);
    expect(right.y).toBeGreaterThan(left.y);
  });
});

describe('light bar reports', () => {
  it('are not asked of other models and legacy VIA', async () => {
    for (const protocolVersion of [10, 12]) {
      const { client, device } = await connectClient(smallKeyboard({ protocolVersion }));
      expect(await readBar(client, device.vendorId, device.productId)).toBeNull();
      if (protocolVersion === 10) expect(await readBar(client, 0x342d, 0xe51a)).toBeNull();
      expect(device.receivedReports).toHaveLength(1);
    }
  });

  it('read all LEDs, eight at a time', async () => {
    const leds = Array.from({ length: 11 }, (_, i) => ({ r: i, g: i * 2, b: 255 - i }));
    const { client, device } = await connectClient(nut65Keyboard({ leds }));
    expect(await readLeds(client, 11)).toEqual(leds);
    expect(device.receivedReports).toHaveLength(3);
  });
});
