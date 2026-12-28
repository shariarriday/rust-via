import { describe, expect, it } from 'vitest';
import { GERMAN } from '../../test/fixtures';
import { KeycodeCodec } from './codec';
import type { Legends } from './legends';
import { searchPickerItems } from './search';

const codecFor = (legends: Legends | null) =>
  new KeycodeCodec({ protocolVersion: 12, legends: () => legends });
const drawn = (codec: KeycodeCodec, name: string) => {
  const { main, top, title } = codec.describe(codec.parse(name));
  return [main, top, title];
};

describe('legends', () => {
  const german = codecFor(GERMAN);

  it('are what the keys write in the layout in use', () => {
    expect(drawn(german, 'KC_Y')).toEqual(['Z', '', 'KC_Y: Z (Y on a US keyboard)']);
    expect(drawn(german, 'KC_SCLN')).toEqual(['Ö', '', 'KC_SCLN: Ö (Semicolon on a US keyboard)']);
    expect(drawn(german, 'KC_MINS')).toEqual([
      'ß',
      '?',
      'KC_MINS: ß and ? (Minus on a US keyboard)',
    ]);
    // An accent for the next letter.
    expect(drawn(german, 'KC_EQL').slice(0, 2)).toEqual(['´', '`']);
    expect(drawn(german, 'LCTL(KC_Y)')).toEqual([
      'Z',
      'Ctrl',
      'LCTL(KC_Y): Ctrl + Z (Y on a US keyboard)',
    ]);
    expect(drawn(german, 'LT(1,KC_SCLN)')[0]).toBe('Ö');
    expect(drawn(german, 'LSFT(KC_MINS)')[2]).toBe(
      'LSFT(KC_MINS): Shift + ß (Minus on a US keyboard)',
    );
    // Both send the same, but are two keys.
    expect(drawn(german, 'KC_BSLS')[0]).toBe('#');
    const us = codecFor({ 0x31: ['\\', '|'] });
    expect(drawn(us, 'KC_BSLS')).toEqual(drawn(codecFor(null), 'KC_BSLS'));
    expect(drawn(us, 'KC_NUHS')).toEqual([
      'ISO \\',
      '|',
      'KC_NUHS: \\ and | (Non-US # and ~ (ISO))',
    ]);
  });

  it('stay as they are where the layout writes the same, or nothing', () => {
    const us = codecFor(null);
    for (const name of ['KC_A', 'KC_1', 'KC_ENT', 'KC_PDOT', 'KC_F1', 'KC_INT1', 'MO(1)']) {
      expect(drawn(german, name), name).toEqual(drawn(us, name));
    }
    const british = codecFor({ 0x31: ['#', '~'], 0x64: ['\\', '|'] });
    for (const name of ['KC_NUHS', 'KC_NUBS'])
      expect(drawn(british, name)).toEqual(drawn(us, name));
  });

  it('tell whether shortcuts are named after other keys than are drawn', () => {
    expect(german.isForeign).toBe(true);
    for (const legends of [null, { 0x04: ['a', 'A'], 0x31: ['\\', '|'] } as Legends])
      expect(codecFor(legends).isForeign).toBe(false);
  });

  it('change no keycode and no name', () => {
    const code = german.parse('LSFT_T(KC_Y)');
    expect(code).toBe(codecFor(null).parse('LSFT_T(KC_Y)'));
    expect(german.format(code)).toBe('LSFT_T(KC_Y)');
    expect(german.info(german.parse('KC_Y'))?.label).toBe('Y');
  });

  it('are found by what is on the key here and on a US keyboard, with and without Shift', () => {
    const find = (query: string) =>
      searchPickerItems(german.categories(), query).map(({ name }) => name);
    for (const query of ['ö', ';', ':', 'semicolon']) expect(find(query)).toContain('KC_SCLN');
    for (const query of ['ß', '?', '_']) expect(find(query)).toContain('KC_MINS');
  });

  it('follow another layout', () => {
    let legends: Legends | null = GERMAN;
    const codec = new KeycodeCodec({ protocolVersion: 12, legends: () => legends });
    expect(drawn(codec, 'KC_Y')[0]).toBe('Z');
    legends = null;
    expect(drawn(codec, 'KC_Y')[0]).toBe('Y');
  });
});
