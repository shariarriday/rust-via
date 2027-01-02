import { describe, expect, it } from 'vitest';
import { newProfile } from '../../test/fake-native';
import { tellAmiss } from './amiss';
import type { Binding, Rule } from './model';

const hotkey: Binding = { trigger: '', action: 'open', value: '', when: 'press', enabled: true };
const rule: Rule = { trigger: { on: 'locked' }, action: 'open', value: '', enabled: true };
const macro = { name: '', text: '' };
const snippet = { typed: '', text: '', enabled: true };

describe('what is not active', () => {
  it('is counted by kind, and says where it is when that is elsewhere', () => {
    const told = (hotkeys: (typeof macro | Binding | Rule | typeof snippet)[], profiles = 0) => {
      const amiss = { hotkeys, profiles: Array.from({ length: profiles }, () => newProfile('A')) };
      return (['hotkeys', 'profiles'] as const).map((tab) => tellAmiss({ amiss }, tab));
    };
    expect(told([])).toEqual(['', '']);
    expect(told([hotkey])).toEqual([
      'Not active: 1 hotkey.',
      'Not active: 1 hotkey in the Hotkeys tab.',
    ]);
    expect(told([hotkey, rule, hotkey, macro, snippet], 2)).toEqual([
      'Not active: 2 hotkeys, 1 text shortcut, 1 automation and 1 macro, and 2 profiles in the Profiles tab.',
      'Not active: 2 hotkeys, 1 text shortcut, 1 automation and 1 macro in the Hotkeys tab, and 2 profiles.',
    ]);
  });
});
