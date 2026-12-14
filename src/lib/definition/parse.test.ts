import { describe, expect, it } from 'vitest';
import nut65 from './builtin/nut65.json';
import { NUT65_DEFINITION } from './builtin';
import { DefinitionError } from './errors';
import { alignLabels, parseKle } from './kle';
import { parseDefinition } from './parse';
import { vendorProductId } from './types';

const minimal = (overrides: Record<string, unknown> = {}) => ({
  name: 'Test',
  vendorId: '0x1234',
  productId: '0x5678',
  matrix: { rows: 2, cols: 2 },
  layouts: {
    keymap: [
      ['0,0', '0,1'],
      ['1,0', '1,1'],
    ],
  },
  menus: [],
  ...overrides,
});

describe('parseDefinition', () => {
  it('parses the bundled NUT65 definition', () => {
    const definition = parseDefinition(nut65);
    expect(definition.name).toBe('NUT65');
    expect(definition.vendorId).toBe(0x342d);
    // The file spells the product id "0Xe51a"; it must still be accepted.
    expect(definition.productId).toBe(0xe51a);
    expect(definition.matrix).toEqual({ rows: 6, cols: 15 });
    expect(definition.customKeycodes).toHaveLength(15);
    expect(definition.customKeycodes[0]).toEqual({ name: 'BT1', title: 'BT1', shortName: 'BT1' });
    expect(definition.keycodeGroups).toContain('qmk_lighting');
    expect(definition.menus[0]?.label).toBe('Lighting');
    expect(definition.keys.every((key) => key.row < 6 && key.col < 15)).toBe(true);
    expect(NUT65_DEFINITION.name).toBe('NUT65');
  });

  it('covers every matrix position of the NUT65 row 5', () => {
    const row5 = parseDefinition(nut65).keys.filter((key) => key.row === 5);
    expect(row5.map((key) => key.col).sort((a, b) => a - b)).toEqual(
      Array.from({ length: 15 }, (_, i) => i),
    );
  });

  it('computes the VIA vendor/product id', () => {
    expect(vendorProductId(0x342d, 0xe51a)).toBe(0x342de51a);
  });

  it.each([
    [null, 'JSON object'],
    [minimal({ name: '' }), '"name"'],
    [minimal({ vendorId: 'abc' }), 'vendorId'],
    [minimal({ productId: 'xyz' }), 'productId'],
    [minimal({ matrix: { rows: 0, cols: 2 } }), 'matrix.rows'],
    [minimal({ matrix: undefined }), '"matrix"'],
    [minimal({ layouts: {} }), 'layouts.keymap'],
    [minimal({ layouts: { keymap: [['0,0', '2,0']] } }), 'outside'],
    [minimal({ layouts: { keymap: [['x']] } }), 'any keys'],
    [minimal({ layouts: { keymap: [['0,0\n\n\n0,1']] } }), 'layout option'],
    [(({ menus: _menus, ...rest }) => ({ ...rest, lighting: 'qmk_rgblight' }))(minimal()), 'v2'],
    [minimal({ customKeycodes: [{ title: 'no name' }] }), 'customKeycodes[0]'],
    [minimal({ menus: {} }), 'menus must be an array'],
  ])('rejects invalid definitions (%#)', (json, message) => {
    expect(() => parseDefinition(json)).toThrow(DefinitionError);
    expect(() => parseDefinition(json)).toThrow(message);
  });

  it('fills in custom keycode titles and keeps warnings', () => {
    const definition = parseDefinition(
      minimal({
        customKeycodes: [{ name: 'FOO' }],
        menus: ['qmk_rgblight'],
        layouts: { keymap: [['0,0', 'decor', '0,1']] },
      }),
    );
    expect(definition.customKeycodes[0]).toEqual({ name: 'FOO', title: 'FOO', shortName: 'FOO' });
    expect(definition.warnings.join(' ')).toMatch(/qmk_rgblight/);
    expect(definition.warnings.join(' ')).toMatch(/Skipped key/);
  });
});

describe('parseKle', () => {
  it('tracks position, size, secondary rectangles and rotation', () => {
    const { keys } = parseKle([
      { name: 'meta' },
      ['0,0', { w: 2 }, '0,1'],
      [{ x: 0.5, w: 1.25, h: 2, w2: 1.5, h2: 1, x2: -0.25 }, '1,0'],
      [{ r: 15, rx: 3, ry: 1 }, '2,0'],
    ]);
    expect(keys.map(({ row, col, x, y, w }) => ({ row, col, x, y, w }))).toEqual([
      { row: 0, col: 0, x: 0, y: 0, w: 1 },
      { row: 0, col: 1, x: 1, y: 0, w: 2 },
      { row: 1, col: 0, x: 0.5, y: 1, w: 1.25 },
      { row: 2, col: 0, x: 3, y: 1, w: 1 },
    ]);
    expect(keys[2]).toMatchObject({ h: 2, w2: 1.5, h2: 1, x2: -0.25 });
    expect(keys[3]).toMatchObject({ r: 15, rx: 3, ry: 1 });
  });

  it('reads layout options from the bottom-right legend and skips decals', () => {
    const { keys } = parseKle([['0,0\n\n\n1,2', { d: true }, 'decal', '0,1']]);
    expect(keys[0]?.option).toEqual({ group: 1, choice: 2 });
    expect(keys).toHaveLength(2);
    expect(keys[1]?.x).toBe(2);
  });

  it('rejects malformed rows', () => {
    expect(() => parseKle([['0,0'], 'oops'])).toThrow(DefinitionError);
    expect(() => parseKle([[42]])).toThrow(DefinitionError);
    expect(() => parseKle([['0,0', { r: 10 }, '0,1']])).toThrow(/first key of a row/);
  });

  it('aligns labels according to the alignment flags', () => {
    expect(alignLabels(['a', 'b'], 4)).toEqual([
      'a',
      undefined,
      undefined,
      undefined,
      undefined,
      undefined,
      'b',
    ]);
    expect(alignLabels(['a'], 7)[4]).toBe('a');
    expect(alignLabels(['a'], 99)[0]).toBe('a');
  });
});
