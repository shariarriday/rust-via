import { describe, expect, it } from 'vitest';
import { NUT65_DEFINITION } from './builtin';
import { gridLayout, layoutBounds, resolveLayout } from './layout';
import {
  layoutOptionBitWidths,
  packLayoutOptions,
  parseLayoutLabels,
  unpackLayoutOptions,
} from './layout-options';
import { DefinitionError } from './errors';
import type { LayoutKey } from './types';

let nextIndex = 0;
function key(partial: Partial<LayoutKey>): LayoutKey {
  return {
    index: nextIndex++,
    row: 0,
    col: 0,
    x: 0,
    y: 0,
    w: 1,
    h: 1,
    x2: 0,
    y2: 0,
    w2: 1,
    h2: 1,
    r: 0,
    rx: 0,
    ry: 0,
    option: null,
    ...partial,
  };
}

describe('layoutBounds', () => {
  it('includes secondary rectangles and rotation', () => {
    expect(layoutBounds([])).toEqual({ minX: 0, minY: 0, maxX: 0, maxY: 0 });
    expect(layoutBounds([key({ x: 1, y: 1, x2: -0.5, w2: 2 })])).toEqual({
      minX: 0.5,
      minY: 1,
      maxX: 2.5,
      maxY: 2,
    });
    const rotated = layoutBounds([key({ r: 90, rx: 0, ry: 0 })]);
    expect(rotated.minX).toBeCloseTo(-1);
    expect(rotated.maxY).toBeCloseTo(1);
  });
});

describe('resolveLayout', () => {
  it('shows the selected layout option and aligns it with the default choice', () => {
    const keys = [
      key({ col: 0, x: 0 }),
      key({ col: 1, x: 1, w: 2, option: { group: 0, choice: 0 } }),
      key({ col: 2, x: 5, option: { group: 0, choice: 1 } }),
      key({ col: 3, x: 6, option: { group: 0, choice: 1 } }),
    ];
    expect(resolveLayout(keys, [0]).keys.map((k) => k.col)).toEqual([0, 1]);
    const split = resolveLayout(keys, [1]);
    expect(split.keys.map((k) => [k.col, k.x])).toEqual([
      [0, 0],
      [2, 1],
      [3, 2],
    ]);
    expect(split.width).toBe(3);
  });

  it('moves keys to the origin and separates stacked keys', () => {
    const keys = [
      key({ col: 0, x: 2, y: 1 }),
      key({ col: 1, x: 3, y: 1 }),
      key({ row: 1, col: 0, x: -10, y: 5, w: 16, h: 0.5 }),
      key({ row: 1, col: 1, x: -10, y: 5, w: 16, h: 0.5 }),
    ];
    const layout = resolveLayout(keys);
    expect(layout.keys.map((k) => [k.x, k.y])).toEqual([
      [0, 0],
      [1, 0],
    ]);
    expect(layout.stackedKeys).toHaveLength(2);
    expect(layout.width).toBe(2);
    expect(layout.height).toBe(1);
  });

  it('gives the NUT65 a 65% shape with the hidden row separated', () => {
    const layout = resolveLayout(NUT65_DEFINITION.keys);
    expect(layout.stackedKeys).toHaveLength(15);
    expect(layout.keys.length).toBeGreaterThan(60);
    expect(layout.width).toBeCloseTo(16);
    expect(layout.height).toBeCloseTo(5);
  });
});

describe('gridLayout', () => {
  it('arranges keys in rows of 1u keys', () => {
    const layout = gridLayout([key({}), key({}), key({ w: 3, r: 10 })], 2);
    expect(layout.keys.map((k) => [k.x, k.y, k.w, k.r])).toEqual([
      [0, 0, 1, 0],
      [1, 0, 1, 0],
      [0, 1, 1, 0],
    ]);
    expect([layout.width, layout.height]).toEqual([2, 2]);
  });
});

describe('layout options', () => {
  const options = parseLayoutLabels(['Split Backspace', ['Bottom row', 'ANSI', '7u', 'WKL']]);

  it('parses toggles and selects', () => {
    expect(options).toEqual([
      { label: 'Split Backspace', toggle: true, choices: ['Off', 'On'] },
      { label: 'Bottom row', toggle: false, choices: ['ANSI', '7u', 'WKL'] },
    ]);
    expect(parseLayoutLabels(undefined)).toEqual([]);
    expect(() => parseLayoutLabels({})).toThrow(DefinitionError);
    expect(() => parseLayoutLabels([['only label']])).toThrow(DefinitionError);
  });

  it('packs the last option into the lowest bits, like VIA', () => {
    expect(layoutOptionBitWidths(options)).toEqual([1, 2]);
    expect(packLayoutOptions([1, 2], options)).toBe(0b110);
    expect(unpackLayoutOptions(0b110, options)).toEqual([1, 2]);
    expect(unpackLayoutOptions(0, options)).toEqual([0, 0]);
    expect(packLayoutOptions([5, 9], options)).toBe(0b111);
  });
});
