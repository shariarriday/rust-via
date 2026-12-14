import { describe, expect, it } from 'vitest';
import { NUT65_DEFINITION } from '$lib/definition/builtin';
import { parseDefinition } from '$lib/definition/parse';
import { KeycodeCodec } from '$lib/keycodes/codec';
import { createKeymap } from '$lib/via/keymap';
import { BACKUP_APP_NAME, BackupError, createBackup, parseBackup } from './backup';

const definition = NUT65_DEFINITION;
const codec = new KeycodeCodec({
  protocolVersion: 12,
  customKeycodes: definition.customKeycodes,
});
const context = { definition, codec, layerCount: 4, macroCount: 2 };
const { rows, cols } = definition.matrix;

function sampleBackup() {
  const keymap = createKeymap(4, rows, cols, 0x04);
  keymap[1]![0]![0] = 0x7e00;
  keymap[2]![5]![14] = 0x412c;
  return createBackup({
    definition,
    codec,
    keymap,
    macros: [[{ type: 'text', text: 'hi' }], []],
    layoutOptions: 3,
    customValues: { id_qmk_rgb_matrix_brightness: [100] },
    now: new Date('2026-01-02T03:04:05Z'),
  });
}

describe('backups', () => {
  it('stores keycodes by name in VIA layout order', () => {
    const backup = sampleBackup();
    expect(backup.name).toBe('NUT65');
    expect(backup.vendorProductId).toBe(0x342de51a);
    expect(backup.layers).toHaveLength(4);
    expect(backup.layers[0]).toHaveLength(rows * cols);
    expect(backup.layers[1]?.[0]).toBe('QK_KB_0');
    expect(backup.layers[2]?.[5 * cols + 14]).toBe('LT(1,KC_SPC)');
    expect(backup.macros).toEqual(['hi', '']);
    // The NUT65 has no layout options, so none are stored.
    expect(backup.layoutOptions).toBeUndefined();
    expect(backup.app).toEqual({
      name: BACKUP_APP_NAME,
      version: 1,
      protocolVersion: 12,
      exportedAt: '2026-01-02T03:04:05.000Z',
    });
  });

  it('round-trips through JSON', () => {
    const json = JSON.parse(JSON.stringify(sampleBackup())) as unknown;
    const { contents, warnings } = parseBackup(json, context);
    expect(warnings).toEqual([]);
    expect(contents.layers[1]?.[0]?.[0]).toBe(0x7e00);
    expect(contents.layers[2]?.[5]?.[14]).toBe(0x412c);
    expect(contents.macros).toEqual([[{ type: 'text', text: 'hi' }], []]);
    expect(contents.customValues).toEqual({ id_qmk_rgb_matrix_brightness: [100] });
    expect(contents.layoutOptions).toBeNull();
  });

  it('accepts numeric keycodes and warns about extra layers and macros', () => {
    const backup = sampleBackup();
    backup.layers[0]![0] = 0x29 as unknown as string;
    const { contents, warnings } = parseBackup(
      {
        ...backup,
        layers: [...backup.layers, backup.layers[0]],
        macros: ['a', 'b', 'c'],
        customValues: { ok: [1], bad: [300] },
        layoutOptions: 5,
      },
      context,
    );
    expect(contents.layers).toHaveLength(4);
    expect(contents.layers[0]?.[0]?.[0]).toBe(0x29);
    expect(contents.macros).toHaveLength(2);
    expect(contents.customValues).toEqual({ ok: [1] });
    expect(contents.layoutOptions).toBe(5);
    expect(warnings).toHaveLength(3);
  });

  it('stores layout options for keyboards that have them', () => {
    const withOptions = parseDefinition({
      name: 'Opt',
      vendorId: '0x1',
      productId: '0x2',
      matrix: { rows: 1, cols: 2 },
      layouts: { labels: ['Split'], keymap: [['0,0', '0,1\n\n\n0,0']] },
      menus: [],
    });
    const backup = createBackup({
      definition: withOptions,
      codec,
      keymap: createKeymap(1, 1, 2),
      macros: [],
      layoutOptions: 1,
      customValues: {},
    });
    expect(backup.layoutOptions).toBe(1);
  });

  it.each([
    ['not an object', 'not a keyboard backup'],
    [{ vendorProductId: 1, layers: [[]] }, 'different keyboard'],
    [{ vendorProductId: 0x342de51a, layers: [] }, 'any layers'],
    [{ vendorProductId: 0x342de51a, layers: [['KC_A']] }, 'must contain 90 keys'],
    [{ vendorProductId: 0x342de51a, layers: [new Array(90).fill('KC_NOPE')] }, 'invalid entries'],
    [
      { vendorProductId: 0x342de51a, layers: [new Array(90).fill('KC_A')], macros: 'x' },
      'list of macro texts',
    ],
    [
      { vendorProductId: 0x342de51a, layers: [new Array(90).fill('KC_A')], macros: ['{KC_'] },
      'macro M0',
    ],
  ])('rejects invalid backups (%#)', (json, message) => {
    expect(() => parseBackup(json, context)).toThrow(BackupError);
    expect(() => parseBackup(json, context)).toThrow(message);
  });
});
