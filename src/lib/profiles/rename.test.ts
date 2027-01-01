import { describe, expect, it } from 'vitest';
import { newProfile } from '../../test/fake-native';
import type { ProfilesConfig } from './model';
import { calledIn, callersOf, renameEverywhere } from './rename';

function config(): Pick<ProfilesConfig, 'profiles' | 'macros' | 'snippets' | 'rules'> {
  const base = { trigger: 'F1', when: 'press', enabled: true } as const;
  const rule = { trigger: { on: 'locked' }, enabled: true } as const;
  return {
    profiles: [
      newProfile('Red', {
        bindings: [
          { ...base, action: 'scene', value: 'Red' },
          { ...base, action: 'scene', value: 'Red off' },
          { ...base, action: 'scene', value: 'Red on' },
          { ...base, action: 'profile', value: 'Red' },
          { ...base, action: 'macro', value: 'Red{do scene Red}{do profile Red on}' },
        ],
      }),
    ],
    macros: [{ name: 'Red', text: '{do scene Red off}{do run Red}' }],
    snippets: [{ typed: ';red', text: '{do scene Red}', enabled: false }],
    rules: [
      { ...rule, action: 'scene', value: 'Red off' },
      { ...rule, action: 'macro', value: '{do profile Red off}' },
    ],
  };
}

const values = ({ profiles, macros, snippets, rules }: ReturnType<typeof config>) => [
  ...profiles.flatMap(({ bindings }) => bindings.map(({ value }) => value)),
  ...[...macros, ...snippets].map(({ text }) => text),
  ...rules.map(({ value }) => value),
];

describe('renaming', () => {
  it('follows a scene everywhere, and nothing else of that name', () => {
    const all = config();
    // "Red on" is a scene of its own here.
    renameEverywhere(all, 'scene', ['Red', 'Red on'], 'Red', 'Blue}');
    expect(values(all)).toEqual([
      'Blue}',
      'Blue} off',
      'Red on',
      'Red',
      'Red{do scene Blue\\}}{do profile Red on}',
      '{do scene Blue\\} off}{do run Red}',
      '{do scene Blue\\}}',
      'Blue} off',
      '{do profile Red off}',
    ]);
  });

  it('leaves out the spaces that the app does not mind', () => {
    const all = config();
    all.macros[0]!.text = '{do scene  Red }{do scene Red off  }{do scene Reds }';
    all.rules[0]!.value = ' Red ';
    renameEverywhere(all, 'scene', ['Red', 'Reds'], 'Red', 'Blue');
    expect(all.macros[0]?.text).toBe('{do scene Blue}{do scene Blue off}{do scene Reds }');
    expect(all.rules[0]?.value).toBe('Blue');
  });

  it('follows a profile letter by letter', () => {
    const all = config();
    // On the way it is called like one that is gone, which an automation still calls.
    const gone = { action: 'profile', value: 'My off', enabled: true } as const;
    all.rules.unshift({ ...gone, trigger: { on: 'locked' } });
    const call = callersOf(all, 'profile', ['Red'], 'Red');
    call('');
    expect(values(all)[3], 'a blank name is none to call').toBe('Red');
    for (const next of ['M', 'My', 'My ', 'My \\', 'My', 'My ', 'My g', 'My games']) call(next);
    expect(all.rules.shift()?.value).toBe('My off');
    expect(values(all)[3]).toBe('My games');
    expect(values(all)[4]).toBe('Red{do scene Red}{do profile My games on}');
    expect(values(all).at(-1)).toBe('{do profile My games off}');
    expect(all.rules[0]?.value).toBe('Red off');
  });

  it('follows a macro, whose name says nothing about a way to turn it', () => {
    const all = config();
    const [play, other] = all.profiles[0]!.bindings;
    Object.assign(play!, { action: 'play', value: 'Red' });
    Object.assign(other!, { action: 'play', value: 'Red off' });
    renameEverywhere(all, 'play', ['Red'], 'Red', 'Blue');
    expect(values(all).slice(0, 4)).toEqual(['Blue', 'Red off', 'Red on', 'Red']);
  });

  it('finds every name that is called, wherever that is', () => {
    const all = config();
    all.profiles[0]!.bindings[0]!.action = 'play';
    expect(calledIn(all, 'play')).toEqual(['Red']);
    expect(calledIn(all, 'profile')).toEqual(['Red', 'Red on', 'Red off']);
    expect(calledIn(all, 'scene')).toEqual([
      ...['Red off', 'Red on', 'Red off'],
      // In a hotkey, a computer macro and a text shortcut.
      ...['Red', 'Red off', 'Red'],
    ]);
  });
});
