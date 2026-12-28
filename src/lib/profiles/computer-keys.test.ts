import { describe, expect, it } from 'vitest';
import { KeycodeCodec } from '$lib/keycodes/codec';
import { newProfile } from '../../test/fake-native';
import {
  COMPUTER_KEYS,
  computerKey,
  computerLegend,
  freeKey,
  hotkeysOn,
  keysOf,
} from './computer-keys';
import type { Binding } from './model';

const binding = (trigger: string, change: Partial<Binding> = {}): Binding => ({
  trigger,
  action: 'open',
  value: 'calc.exe',
  when: 'press',
  enabled: true,
  ...change,
});
const references = { macros: [], plugins: [], profiles: [], scenes: [], outputs: [], layouts: [] };

describe.each([10, 12])('keys for the computer, on VIA protocol %i', (protocolVersion) => {
  const codec = new KeycodeCodec({ protocolVersion });
  const keymap = (...names: string[]) => [[names.map((name) => codec.parse(name))]];

  it('are F13 to F24', () => {
    expect(COMPUTER_KEYS).toHaveLength(12);
    expect(computerKey(codec.parse('KC_F13'), codec)).toBe('F13');
    expect(computerKey(codec.parse('KC_F24'), codec)).toBe('F24');
    for (const other of ['KC_F12', 'KC_A', 'LCTL(KC_F13)', 'KC_NO']) {
      expect(computerKey(codec.parse(other), codec), other).toBeNull();
    }
  });

  it('are among those a keyboard has, unless only its firmware knows', () => {
    const macro = [{ type: 'tap', keycode: codec.parse('KC_F13') } as const];
    const has = keysOf(keymap('KC_A', 'LSFT_T(KC_ENTER)', 'MO(1)', 'QK_GESC'), [macro], codec);
    expect([...has!].sort()).toEqual(['a', 'ent', 'esc', 'f13', 'grv']);
    expect(keysOf(keymap('KC_NUHS'), [], codec)).toContain('bsls');
    expect(keysOf(keymap('KC_A', 'TD(0)'), [], codec)).toBeNull();
  });

  it('are free when nothing sends them and no hotkey has them', () => {
    expect(freeKey(keymap('KC_A'), [], codec, [])).toBe('F13');
    const taken = keymap('KC_F13', 'LCTL(KC_F14)', 'LT(1,KC_F15)', 'LSFT_T(KC_F16)');
    expect(freeKey(taken, [], codec, [])).toBe('F17');
    expect(freeKey(taken, [], codec, ['f17', 'Ctrl+KC_F18', 'F1'])).toBe('F19');
    expect(freeKey(taken, [], codec, ['F17+A', 'CAPS+F18'])).toBe('F19');
    const macro = [
      { type: 'text', text: 'Hi' } as const,
      { type: 'tap', keycode: codec.parse('KC_F13') } as const,
    ];
    expect(freeKey(keymap('KC_A'), [[], macro], codec, [])).toBe('F14');
    expect(freeKey(keymap('KC_A'), [], codec, COMPUTER_KEYS)).toBeNull();
    expect(freeKey(keymap(...COMPUTER_KEYS.map((name) => `KC_${name}`)), [], codec, [])).toBeNull();
  });

  it('say what they do', () => {
    const profiles = [
      newProfile('Code', { apps: ['code'], bindings: [binding('F14')] }),
      newProfile('Default', {
        bindings: [
          binding('kc_f13'),
          binding('Ctrl+F13', { value: 'other' }),
          binding('F15', { enabled: false }),
          binding('F16', { when: 'tap' }),
          binding('F16', { when: 'hold', action: 'volume', value: 'mute' }),
          binding('A'),
        ],
      }),
    ];
    const legend = (name: string) =>
      computerLegend(codec.parse(name), codec, profiles, references)?.main;
    expect(legend('KC_F13')).toBe('Open calc');
    expect(legend('KC_F16')).toBe('Open calc Hold: Mute');
    // For one app only, turned off, or not one of these keys.
    for (const other of ['KC_F14', 'KC_F15', 'KC_A', 'LCTL(KC_F13)']) {
      expect(legend(other), other).toBeUndefined();
    }
    expect(hotkeysOn('F15', profiles)).toHaveLength(1);
    expect(hotkeysOn('F13', [])).toEqual([]);
  });
});
