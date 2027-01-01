import { describe, expect, it } from 'vitest';
import {
  aloneIn,
  countHotkeys,
  hotkeysNow,
  keyOf,
  listHotkeys,
  ordinaryKeys,
  readHotkey,
  remarkOn,
  sameKeys,
  unsavedKeys,
  withoutUnfinished,
} from './hotkeys';
import type { Binding, Matter, Profile } from './model';
import { newProfile } from '../../test/fake-native';

const profile = (name: string, apps: string[], ...triggers: string[]): Profile => {
  const bindings = triggers.map((trigger): Binding => {
    return { trigger, action: 'run', value: 'x', when: 'press', enabled: true };
  });
  return newProfile(name, { apps, bindings });
};

describe('hotkeys', () => {
  it('compares keys however they are written', () => {
    expect(sameKeys('shift+CTRL+KC_A')).toBe(sameKeys('Control + Shift + a'));
    expect(sameKeys('Super+A')).toBe(sameKeys('Win+A'));
    expect(sameKeys('F1')).not.toBe(sameKeys('Ctrl+F1'));
    expect(keyOf('Ctrl+Shift+KC_F1')).toBe('f1');
    expect(sameKeys('KC_SPACE + ctrl + ENTER')).toBe(sameKeys('Ctrl+SPC+ENT'));
    expect(ordinaryKeys('Ctrl+CAPS+T')).toEqual(['caps', 't']);
    expect(ordinaryKeys('Ctrl+T')).toEqual(['t']);
  });

  it('knows keys that are held for others', () => {
    const general = profile('Default', [], 'CAPS+T', 'Ctrl+CAPS+T', 'SPACE+J');
    const game = profile('Game', ['game'], 'CAPS', 'spc');
    const triggers = () => hotkeysNow([general, game], 'Game').map(({ trigger }) => trigger);
    // In the game Caps Lock and Space act at once, unless Ctrl comes first.
    expect(triggers()).toEqual(['CAPS', 'spc', 'Ctrl+CAPS+T']);
    game.bindings[1]!.when = 'hold';
    expect(triggers()).toEqual(['CAPS', 'spc', 'Ctrl+CAPS+T', 'SPACE+J']);
  });

  it('points out a key that cannot act at once and be held for others', () => {
    const caps = profile('Default', [], 'CAPS+T', 'kc_caps', 'Ctrl+CAPS', 'T', 'caps + t');
    const notes = () => listHotkeys([caps]).map(({ note }) => note?.text ?? null);
    expect(notes()).toEqual([
      'Used twice in this profile',
      'Also held for other keys in this profile, so "Pressed" cannot be told apart',
      null,
      null,
      'Used twice in this profile',
    ]);
    caps.bindings.pop();
    expect(notes()[0]).toBe(
      'CAPS is "Pressed" in this profile, so it cannot be held for another key',
    );
    caps.bindings[1]!.when = 'tap';
    expect(notes()).toEqual([null, null, null, null]);
  });

  it('names the ones that are not as they were saved', () => {
    const saved = [profile('Default', [], 'F1', 'F2', 'F3'), profile('Code', ['code'], 'F4')];
    const now = structuredClone(saved);
    expect(unsavedKeys(now, saved)).toEqual([]);
    now[0]!.name = 'Everywhere';
    now[0]!.bindings[0]!.value = 'y';
    now[0]!.bindings.splice(1, 1);
    now[0]!.bindings.push(...profile('', [], 'F5', '').bindings);
    expect(unsavedKeys(now, saved)).toEqual(['F1', 'F5', 'one without keys', 'F2']);
    // The same keys do something else in another app.
    now[1]!.apps = ['vim'];
    expect(unsavedKeys(now, saved)).toContain('F4');
  });

  it('counts the ones of a profile', () => {
    const { bindings } = profile('Code', [], 'F1', 'F2', 'F3');
    expect(countHotkeys([])).toBe('No hotkeys of its own.');
    expect(countHotkeys(bindings.slice(1))).toBe('2 hotkeys.');
    bindings[0]!.enabled = false;
    expect(countHotkeys(bindings)).toBe('3 hotkeys, 1 of them turned off.');
    expect(countHotkeys(bindings.slice(0, 1))).toBe('One hotkey, turned off.');
  });

  it('knows which ones work in a profile', () => {
    const profiles = [profile('Default', [], 'F1', 'F2'), profile('Code', ['code'], 'kc_f1', 'F3')];
    profiles[1]!.bindings[1]!.enabled = false;
    const triggers = (name: string | null) =>
      hotkeysNow(profiles, name).map(({ trigger }) => trigger);
    expect(triggers('Code')).toEqual(['kc_f1', 'F2']);
    expect(triggers('Default')).toEqual(['F1', 'F2']);
    expect(triggers(null)).toEqual(['F1', 'F2']);
  });

  it('leaves out the default ones where a profile wants to be alone', () => {
    const general = profile('Default', [], 'F1', 'F2');
    const game = { ...profile('Game', ['game'], 'F1'), onlyOwnHotkeys: true };
    // Without apps it means nothing.
    general.onlyOwnHotkeys = true;
    const triggers = (name: string) =>
      hotkeysNow([general, game], name).map(({ trigger }) => trigger);
    expect(triggers('Game')).toEqual(['F1']);
    expect(triggers('Default')).toEqual(['F1', 'F2']);
    expect(aloneIn([general, game])).toEqual([game]);
    // It stands in for nothing, as nothing else works there.
    expect(listHotkeys([general, game]).every(({ note }) => note === null)).toBe(true);
  });

  it('reads one as a line', () => {
    const nothing = { macros: [], plugins: [], profiles: [], scenes: [] };
    const references = { ...nothing, outputs: [], layouts: [] };
    const line = (change: Partial<Binding>) => {
      const [binding] = profile('Default', [], ' CAPS+T ').bindings;
      const { keys, how, what } = readHotkey({ ...binding!, ...change }, references);
      return [keys, how, what].filter(Boolean).join(' ');
    };
    expect(line({ action: 'open', value: 'Word' })).toBe('CAPS+T Open Word');
    expect(line({ action: 'remap', value: 'ESC', when: 'tap' })).toBe(
      'CAPS+T tapped Act as Escape',
    );
    expect(line({ action: 'play', value: 'Hi', when: 'double' })).toBe(
      'CAPS+T double-tapped Play Hi',
    );
    // Before there is a value, it is the kind of action that is known.
    expect(line({ trigger: '', action: 'open', value: ' ' })).toBe('Open or focus app');
  });

  it('leaves out what is unfinished, by its place', () => {
    const profiles = [profile('Default', [], 'F1', '', 'F3'), profile('Code', ['code'], '', 'F5')];
    const about = (change: Partial<Matter>): Matter => {
      return { list: 'bindings', profile: 0, at: 1, unfinished: true, text: '', ...change };
    };
    const matters = [
      about({}),
      about({ at: 2, unfinished: false }),
      about({ profile: 1, at: 0 }),
      { list: 'macros', at: 0, unfinished: true, text: '' } as const,
    ];
    const left = withoutUnfinished(profiles, matters);
    expect(left.map(({ bindings }) => bindings.map(({ trigger }) => trigger))).toEqual([
      ['F1', 'F3'],
      ['F5'],
    ]);
  });

  it('tells only the unfinished one that its keys are taken', () => {
    const nothing = { macros: [], plugins: [], profiles: [], scenes: [], outputs: [], layouts: [] };
    const first = profile('Default', [], 'F1', 'kc_f1', 'CAPS+T', 'CAPS', 'F2');
    const second = profile('Code', ['x'], 'F1', 'F2');
    const [, again, , caps] = first.bindings;
    const list = (...begun: Binding[]) =>
      listHotkeys([first, second], (binding) => begun.includes(binding));
    const remarks = (...begun: Binding[]) =>
      list(...begun).map((hotkey) => remarkOn(hotkey, nothing));
    const held = 'Also held for other keys in this profile, so "Pressed" cannot be told apart';
    const replaces = 'Replaces the one in Default';
    const begun = [again!, caps!, second.bindings[1]!];
    const used = 'kc_f1 is already used: Run x';
    expect(remarks(...begun)).toEqual([null, used, null, held, null, replaces, replaces]);
    expect(list(...begun).some(({ note }) => note?.clash)).toBe(false);

    again!.when = 'hold';
    first.bindings[0]!.when = 'hold';
    expect(remarks(...begun)[1]).toBe('kc_f1 is already used, held: Run x');
    again!.when = 'tap';
    expect(remarks(...begun)[1]).toBeNull();

    // Once they are finished, both are marked, and neither can be saved.
    again!.when = 'hold';
    const notes = list().slice(0, 2);
    expect(notes.map(({ note }) => note)).toEqual(
      Array(2).fill({ text: 'Used twice in this profile', clash: true }),
    );
  });

  it('lets one key be tapped, held and double-tapped', () => {
    const caps = profile('Default', [], 'CAPS', 'CAPS', 'CAPS');
    const [first, second, third] = caps.bindings;
    first!.when = 'tap';
    second!.when = 'hold';
    third!.when = 'double';
    const clashes = () => listHotkeys([caps]).map(({ note }) => note?.clash ?? false);
    expect(clashes()).toEqual([false, false, false]);
    third!.when = 'press';
    expect(clashes()).toEqual([true, true, true]);
    third!.when = 'tap';
    expect(listHotkeys([caps])[0]?.note?.text).toBe('Used twice in this profile');
  });

  it('points out keys used twice and keys that stand in for the default ones', () => {
    const general = profile('Default', [], 'F1', 'F2');
    const code = profile('Code', ['code'], 'f1', 'F3', 'F3');
    const notes = () => listHotkeys([general, code]).map(({ note }) => note?.text ?? null);
    expect(notes()).toEqual([
      null,
      null,
      'Replaces the one in Default',
      'Used twice in this profile',
      'Used twice in this profile',
    ]);
    code.bindings[2]!.enabled = false;
    general.bindings[0]!.enabled = false;
    expect(notes()).toEqual([null, null, null, null, null]);
  });
});
