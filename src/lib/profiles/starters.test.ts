import { describe, expect, it } from 'vitest';
import { BASIC_KEYCODES } from '$lib/keycodes/basic';
import type { Legends } from '$lib/keycodes/legends';
import { newProfile } from '../../test/fake-native';
import type { Binding } from './model';
import { startersFor, startersLeft, type Starter } from './starters';

const titles = (starters: readonly Starter[]) => starters.map(({ title }) => title);
const STARTERS = startersFor(null);
const [caps] = STARTERS;

/** A layout that differs from the US one in these keys, given by what they write there. */
function layout(change: Readonly<Record<string, string>> = {}): Legends {
  const keys = BASIC_KEYCODES.filter(({ code }) => code <= 0x38).map(({ code, label }) => {
    const us = label.toLowerCase();
    return [code, [change[us] ?? us, label]] as const;
  });
  return Object.fromEntries(keys);
}

describe('ready-made hotkeys', () => {
  it('offers those that are not there yet', () => {
    const profile = newProfile('Default');
    expect(startersLeft([profile], [], null)).toEqual(STARTERS);
    for (const { bindings = [] } of STARTERS)
      profile.bindings.push(...structuredClone([...bindings]));
    // Somebody has begun to fill it in, and it is still the same one.
    profile.bindings.at(-1)!.trigger = 'F1';
    expect(titles(startersLeft([profile], [], null))).toEqual(['Your address in a few letters']);
    const snippet = { typed: ';m', text: '', enabled: true };
    expect(startersLeft([profile], [snippet], null)).toEqual([]);
  });

  it('offers none for keys that are in use', () => {
    const offered = (trigger: string) => {
      const mine: Binding = { ...caps!.bindings![0]!, trigger, action: 'open', value: 'Word' };
      return startersLeft([newProfile('Default', { bindings: [mine] })], [], null);
    };
    expect(offered('kc_caps_lock')).not.toContain(caps);
    // It can be held for another key as well.
    expect(offered('CAPS+T')).toContain(caps);
  });

  it('has an address that is typed the same on the layout in use', () => {
    const typed = (legends: Legends | null) => {
      const found = startersFor(legends).find(({ snippet }) => snippet);
      if (found) expect(found.hint).toContain(`Type ${found.snippet!.typed} in any app, two `);
      return found?.snippet?.typed;
    };
    const german = { ';': 'ö', "'": 'ä', '[': 'ü', y: 'z', z: 'y', '=': '´', '/': '-' };
    const french = { a: 'q', q: 'a', z: 'w', w: 'z', ';': 'm', m: ',', ',': ';', '.': ':' };
    expect(typed(null)).toBe(',,mail');
    expect(typed(layout())).toBe(',,mail');
    expect(typed(layout(german))).toBe(',,mail');
    expect(typed(layout(french))).toBe('==post');
    // There is none for everybody, and a wrong one is worse than none.
    expect(typed(layout({ ',': 'б', '=': '=', p: 'з' }))).toBeUndefined();
  });
});
