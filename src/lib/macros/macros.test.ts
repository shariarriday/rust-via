import { describe, expect, it } from 'vitest';
import { KeycodeCodec } from '$lib/keycodes/codec';
import { decodeMacroBuffer, encodeMacro, encodeMacroBuffer, supportsMacroDelays } from './buffer';
import { formatMacroText, parseMacroText } from './text';
import { isMacroCharacter, isMacroKeycode, MacroError, type MacroAction } from './types';

const codec = new KeycodeCodec({ protocolVersion: 12 });
const parse = (text: string) => parseMacroText(text, (name) => codec.parse(name));
const format = (actions: readonly MacroAction[]) =>
  formatMacroText(actions, (code) => codec.format(code));

const KC_A = 0x04;
const KC_C = 0x06;
const KC_LCTL = 0xe0;
const KC_LSFT = 0xe1;

describe('macro text', () => {
  it('parses text, taps, chords, holds and delays', () => {
    expect(parse('Hi{KC_ENT}{KC_LCTL,KC_C}{+KC_LSFT}a{-KC_LSFT}{250}')).toEqual([
      { type: 'text', text: 'Hi' },
      { type: 'tap', keycode: 0x28 },
      { type: 'down', keycode: KC_LCTL },
      { type: 'down', keycode: KC_C },
      { type: 'up', keycode: KC_C },
      { type: 'up', keycode: KC_LCTL },
      { type: 'down', keycode: KC_LSFT },
      { type: 'text', text: 'a' },
      { type: 'up', keycode: KC_LSFT },
      { type: 'delay', ms: 250 },
    ]);
  });

  it('handles escapes and line breaks', () => {
    expect(parse('a\\{b\\\\c\r\nd')).toEqual([{ type: 'text', text: 'a{b\\c\nd' }]);
  });

  it.each([
    ['{KC_A', /never closed/],
    ['{}', /Empty/],
    ['{KC_A,}', /Missing key/],
    ['{KC_NOPE}', /Unknown key/],
    ['{MO(1)}', /basic keys/],
    ['{0}', /between 1 and 9999/],
    ['{10000}', /between 1 and 9999/],
    ['héllo', /ASCII/],
  ])('rejects %j', (text, message) => {
    expect(() => parse(text)).toThrow(MacroError);
    expect(() => parse(text)).toThrow(message);
  });

  it('formats actions back to the same text', () => {
    for (const text of [
      'Hello {KC_ENT}',
      '{KC_LCTL,KC_C}',
      '{+KC_LSFT}abc{-KC_LSFT}',
      '{100}x',
      'literal \\{ brace',
      '{+KC_LCTL}{+KC_A}',
    ]) {
      expect(format(parse(text))).toBe(text);
    }
  });
});

describe('macro buffer', () => {
  const actions: MacroAction[] = [
    { type: 'text', text: 'ab' },
    { type: 'tap', keycode: KC_A },
    { type: 'down', keycode: KC_LCTL },
    { type: 'up', keycode: KC_LCTL },
    { type: 'delay', ms: 25 },
  ];

  it('encodes the protocol 11+ format', () => {
    expect(encodeMacro(actions, 12)).toEqual([
      0x61,
      0x62,
      1,
      1,
      KC_A,
      1,
      2,
      KC_LCTL,
      1,
      3,
      KC_LCTL,
      1,
      4,
      0x32,
      0x35,
      0x7c,
    ]);
  });

  it('encodes the legacy format and refuses delays there', () => {
    expect(encodeMacro(actions.slice(0, 4), 10)).toEqual([
      0x61,
      0x62,
      1,
      KC_A,
      2,
      KC_LCTL,
      3,
      KC_LCTL,
    ]);
    expect(() => encodeMacro(actions, 10)).toThrow(/does not support delays/);
    expect(supportsMacroDelays(10)).toBe(false);
    expect(supportsMacroDelays(11)).toBe(true);
  });

  it('validates actions', () => {
    expect(() => encodeMacro([{ type: 'tap', keycode: 0x5220 }], 12)).toThrow(MacroError);
    expect(() => encodeMacro([{ type: 'text', text: 'ü' }], 12)).toThrow(MacroError);
    expect(() => encodeMacro([{ type: 'delay', ms: 0 }], 12)).toThrow(MacroError);
  });

  it.each([10, 12])('round-trips several macros (protocol %i)', (protocol) => {
    const macros: MacroAction[][] = [
      protocol >= 11 ? actions : actions.slice(0, 4),
      [],
      [{ type: 'text', text: 'x' }],
    ];
    const bytes = encodeMacroBuffer(macros, protocol);
    expect(decodeMacroBuffer([...bytes, 0, 0, 0], 4, protocol)).toEqual([...macros, []]);
  });

  it('tolerates garbage and truncated buffers', () => {
    expect(decodeMacroBuffer([0x61, 0xff, 0x01, 0x09, 0x62, 0x01], 2, 12)).toEqual([
      [{ type: 'text', text: 'ab' }],
      [],
    ]);
    expect(decodeMacroBuffer([0x01, 0x04, 0x31, 0x00], 1, 12)).toEqual([
      [{ type: 'delay', ms: 1 }],
    ]);
    expect(decodeMacroBuffer([], 2, 12)).toEqual([[], []]);
  });

  it('classifies characters and keycodes', () => {
    expect(isMacroCharacter('a')).toBe(true);
    expect(isMacroCharacter('\n')).toBe(true);
    expect(isMacroCharacter('é')).toBe(false);
    expect(isMacroKeycode(0x04)).toBe(true);
    expect(isMacroKeycode(0x01)).toBe(false);
    expect(isMacroKeycode(0x100)).toBe(false);
  });
});
