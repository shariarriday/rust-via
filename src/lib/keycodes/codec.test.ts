import { describe, expect, it } from 'vitest';
import { NUT65_DEFINITION } from '$lib/definition/builtin';
import { keycodeNameForCode } from './browser';
import { KeycodeCodec, KeycodeParseError } from './codec';
import {
  combineMods,
  formatModMask,
  MOD_CTRL,
  MOD_RIGHT,
  MOD_SHIFT,
  ModifierError,
  modifierLabel,
  modifierNames,
  parseModMask,
} from './modifiers';
import { LEGACY_SCHEME, V12_SCHEME } from './scheme';
import { searchPickerItems } from './search';

const v12 = new KeycodeCodec({
  protocolVersion: 12,
  customKeycodes: NUT65_DEFINITION.customKeycodes,
  layerCount: 4,
  macroCount: 16,
  lighting: true,
  keyboardName: 'NUT65',
});
const legacy = new KeycodeCodec({ protocolVersion: 10, layerCount: 4, macroCount: 16 });

describe('modifiers', () => {
  it('names and labels masks', () => {
    expect(modifierNames(MOD_CTRL | MOD_SHIFT)).toEqual(['LCTL', 'LSFT']);
    expect(modifierNames(MOD_RIGHT | MOD_SHIFT)).toEqual(['RSFT']);
    expect(modifierLabel(MOD_CTRL | MOD_SHIFT)).toBe('Ctrl+Shift');
    expect(modifierLabel(MOD_RIGHT | MOD_CTRL)).toBe('RCtrl');
    expect(formatModMask(MOD_CTRL | MOD_SHIFT)).toBe('MOD_LCTL|MOD_LSFT');
  });

  it('parses masks and refuses to mix hands', () => {
    expect(parseModMask('MOD_LCTL|MOD_LSFT')).toBe(0x03);
    expect(parseModMask('MOD_MEH')).toBe(0x07);
    expect(parseModMask('0x12')).toBe(0x12);
    expect(parseModMask('5')).toBe(5);
    expect(() => parseModMask('MOD_NOPE')).toThrow(ModifierError);
    expect(() => parseModMask('MOD_LCTL|MOD_RSFT')).toThrow(ModifierError);
    expect(() => parseModMask('0x40')).toThrow(ModifierError);
    expect(() => combineMods(MOD_CTRL, MOD_RIGHT | MOD_SHIFT)).toThrow(ModifierError);
  });
});

describe('KeycodeCodec (protocol 12)', () => {
  it.each([
    ['KC_A', 0x0004],
    ['KC_NO', 0x0000],
    ['KC_TRNS', 0x0001],
    ['LCTL(KC_C)', 0x0106],
    ['LCTL(LSFT(KC_ESC))', 0x0329],
    ['RALT(KC_E)', 0x1408],
    ['LSFT_T(KC_A)', 0x2204],
    ['MT(MOD_LCTL|MOD_LALT,KC_DEL)', 0x254c],
    ['LT(1,KC_SPC)', 0x412c],
    ['LM(2,MOD_LSFT)', 0x5042],
    ['TO(1)', 0x5201],
    ['MO(1)', 0x5221],
    ['DF(2)', 0x5242],
    ['TG(3)', 0x5263],
    ['OSL(1)', 0x5281],
    ['OSM(MOD_LSFT)', 0x52a2],
    ['TT(2)', 0x52c2],
    ['TD(5)', 0x5705],
    ['MC_3', 0x7703],
    ['QK_KB_0', 0x7e00],
    ['QK_USER_2', 0x7e42],
    ['QK_BOOT', 0x7c00],
  ])('round-trips %s', (name, code) => {
    expect(v12.parse(name)).toBe(code);
    expect(v12.format(code)).toBe(name);
  });

  it('accepts aliases, lowercase, hex and keyboard keycode names', () => {
    expect(v12.parse('kc_escape')).toBe(0x29);
    expect(v12.parse('0x7C00')).toBe(0x7c00);
    expect(v12.parse('BT1')).toBe(0x7e00);
    expect(v12.parse('usb')).toBe(0x7e04);
    expect(v12.parse('MACRO(2)')).toBe(0x7702);
    expect(v12.parse('CUSTOM(1)')).toBe(0x7e01);
    expect(v12.parse('LCTL_T(KC_A)')).toBe(0x2104);
  });

  it.each([
    ['', /Enter a keycode/],
    ['KC_NOPE', /Unknown keycode/],
    ['FOO(1)', /Unknown function/],
    ['MO()', /takes 1 argument/],
    ['MO(x)', /Layer must be a number/],
    ['MO(1,2)', /takes 1 argument/],
    ['LT(1,MO(1))', /not a basic key/],
    ['LCTL(MO(1))', /only wrap/],
    ['LCTL(RSFT(KC_A))', /Left and right/],
    ['MO(99)', /between/],
    ['MT(MOD_NOPE,KC_A)', /Unknown modifier/],
  ])('rejects %j', (input, message) => {
    expect(() => v12.parse(input)).toThrow(KeycodeParseError);
    expect(() => v12.parse(input)).toThrow(message);
  });

  it('describes keys for keycaps', () => {
    expect(v12.describe(0x04)).toMatchObject({ main: 'A', kind: 'basic' });
    expect(v12.describe(0x00).kind).toBe('empty');
    expect(v12.describe(0x01)).toMatchObject({ main: '▽', kind: 'transparent' });
    expect(v12.describe(0xe1).kind).toBe('modifier');
    expect(v12.describe(0x0106)).toMatchObject({ top: 'Ctrl', kind: 'modifier' });
    expect(v12.describe(0x2204).top).toBe('Shift hold');
    expect(v12.describe(0x412c)).toMatchObject({ top: 'Layer 1 hold', kind: 'layer' });
    expect(v12.describe(0x5042).main).toBe('LM 2');
    expect(v12.describe(0x5221)).toMatchObject({ main: 'MO 1', kind: 'layer' });
    expect(v12.describe(0x52a2).main).toBe('OSM');
    expect(v12.describe(0x5705).main).toBe('TD 5');
    expect(v12.describe(0x7703)).toMatchObject({ main: 'M3', kind: 'macro' });
    expect(v12.describe(0x7e00)).toMatchObject({ main: 'BT1', kind: 'custom' });
    expect(v12.describe(0x7e20)).toMatchObject({ main: 'KB 32', kind: 'custom' });
    expect(v12.describe(0x7e42).main).toBe('USER 2');
    expect(v12.describe(0xffff).kind).toBe('unknown');
  });

  it('offers picker categories for the keyboard', () => {
    const categories = v12.categories();
    expect(categories.map((c) => c.id)).toEqual([
      'basic',
      'media',
      'layers',
      'custom',
      'lighting',
      'macros',
      'special',
      'extended',
    ]);
    expect(categories.find((c) => c.id === 'custom')?.label).toBe('NUT65');
    expect(categories.find((c) => c.id === 'custom')?.items).toHaveLength(15);
    expect(categories.find((c) => c.id === 'macros')?.items).toHaveLength(16);
    const layers = categories.find((c) => c.id === 'layers')!.items.map((i) => i.name);
    expect(layers).toContain('MO(3)');
    expect(layers).toContain('PDF(0)');
  });

  it('searches picker items without duplicates', () => {
    const results = searchPickerItems(v12.categories(), 'mute');
    expect(results.map((r) => r.name)).toContain('KC_MUTE');
    expect(new Set(results.map((r) => r.code)).size).toBe(results.length);
    expect(searchPickerItems(v12.categories(), '  ')).toEqual([]);
  });

  it('omits lighting and keyboard categories when not declared', () => {
    const plain = new KeycodeCodec({ protocolVersion: 12 });
    const ids = plain.categories().map((c) => c.id);
    expect(ids).not.toContain('lighting');
    expect(ids).not.toContain('custom');
    expect(ids).not.toContain('macros');
  });
});

describe('KeycodeCodec (legacy protocol)', () => {
  it.each([
    ['MO(1)', 0x5101],
    ['TO(2)', 0x5012],
    ['TG(1)', 0x5301],
    ['OSM(MOD_LSFT)', 0x5502],
    ['LSFT_T(KC_A)', 0x6204],
    ['LT(1,KC_SPC)', 0x412c],
    ['LM(1,MOD_LSFT)', 0x5912],
    ['MC_0', 0x5f12],
    ['USER00', 0x5f80],
    ['QK_BOOT', 0x5c00],
  ])('round-trips %s', (name, code) => {
    expect(legacy.parse(name)).toBe(code);
    expect(legacy.format(code)).toBe(name);
  });

  it('uses the right scheme', () => {
    expect(legacy.scheme).toBe(LEGACY_SCHEME);
    expect(v12.scheme).toBe(V12_SCHEME);
    expect(() => legacy.encode({ type: 'macro', index: 16 })).toThrow(KeycodeParseError);
  });
});

describe('keycodeNameForCode', () => {
  it.each([
    ['KeyA', 'KC_A'],
    ['Digit5', 'KC_5'],
    ['Numpad7', 'KC_P7'],
    ['F12', 'KC_F12'],
    ['F24', 'KC_F24'],
    ['Space', 'KC_SPC'],
    ['AudioVolumeMute', 'KC_MUTE'],
    ['F25', null],
    ['Unknown', null],
  ])('%s → %s', (code, name) => {
    expect(keycodeNameForCode(code)).toBe(name);
  });

  it('only produces names the codec knows', () => {
    for (const code of ['Escape', 'Backquote', 'ShiftLeft', 'MetaRight', 'ArrowUp', 'Enter']) {
      const name = keycodeNameForCode(code);
      expect(name, code).not.toBeNull();
      expect(() => v12.parse(name!)).not.toThrow();
    }
  });
});
