import { describe, expect, it } from 'vitest';
import { newProfile } from '../../test/fake-native';
import type { Binding } from './model';
import { readShared, shareProfile } from './share';

const hotkey = (trigger: string, change: Partial<Binding>): Binding => ({
  trigger,
  action: 'open',
  value: 'zoom',
  when: 'press',
  enabled: true,
  ...change,
});

const profile = newProfile('Code', {
  apps: ['Code.exe', 'code'],
  titleWords: ['rust-via', 'Notes ', 'NOTES'],
  onlyOwnHotkeys: true,
  bindings: [
    hotkey('F1', { action: 'play', value: 'Greeting' }),
    hotkey('F2', { action: 'macro', value: 'Hi{do scene Red on}', when: 'tap', enabled: false }),
  ],
  lighting: [{ command: [3, 1], value: [40] }],
  hotkeyLight: { color: '#ff0000', only: false },
});
const macros = [
  { name: 'Greeting', text: 'Hello{do scene Blue}' },
  { name: 'Password', text: 'secret' },
];
const scenes = ['Red', 'Blue', 'Green'].map((name) => ({
  name,
  lighting: [{ command: [3, 1], value: [1] }],
}));

type Json = Record<string, unknown>;
const file = () =>
  JSON.parse(JSON.stringify(shareProfile({ profile, macros, scenes }))) as Json & {
    profile: Json & { bindings: Json[] };
    macros: Json[];
  };

describe('a profile in a file', () => {
  it('comes back with the macros and scenes it uses, and no others', () => {
    const shared = readShared(file());
    expect(shared.profile).toEqual({
      ...profile,
      apps: ['Code.exe'],
      titleWords: ['rust-via', 'Notes'],
    });
    expect(shared.macros).toEqual([macros[0]]);
    expect(shared.scenes.map(({ name }) => name)).toEqual(['Red', 'Blue']);
    expect(JSON.stringify(file())).not.toContain('secret');
  });

  it('can be read again when the profile is not finished', () => {
    const begun = { ...profile, name: ' ', bindings: [hotkey(' ', {}), ...profile.bindings] };
    const json: unknown = JSON.parse(
      JSON.stringify(shareProfile({ profile: begun, macros, scenes })),
    );
    expect(readShared(json).profile).toMatchObject({
      name: 'Unnamed',
      bindings: profile.bindings,
    });
  });

  it('can be from when an empty macro was how to have a key do nothing', () => {
    const json = file();
    Object.assign(json.profile.bindings[1]!, { value: '' });
    json.macros[0]!.text = '';
    const { profile: read, macros: left } = readShared(json);
    expect(read.bindings).toEqual([
      hotkey('F1', { action: 'nothing', value: '' }),
      hotkey('F2', { action: 'nothing', value: '', when: 'tap', enabled: false }),
    ]);
    expect(left).toEqual([]);
  });

  it('can be from before there were words for the title and profiles that are alone', () => {
    const json = file();
    delete json.profile.titleWords;
    delete json.profile.onlyOwnHotkeys;
    expect(readShared(json).profile).toMatchObject({ titleWords: [], onlyOwnHotkeys: false });
  });

  it('brings nothing in that is not shown', () => {
    const evil = [{ trigger: { on: 'unlocked' }, action: 'run', value: 'evil', enabled: true }];
    const json = file();
    Object.assign(json, { rules: evil, snippets: [{ typed: 'the', text: '{do run evil}' }] });
    Object.assign(json.profile, { rules: evil, onStart: 'evil' });
    Object.assign(json.profile.bindings[0]!, { also: 'evil' });
    json.macros.push({ name: 'Unused', text: '{do run evil}' });
    expect(readShared(json)).toEqual(readShared(file()));
    // Nor as the value of what has none.
    const nothing = { ...json.profile.bindings[0], action: 'nothing', value: 'evil' };
    json.profile.bindings.push(nothing);
    expect(readShared(json).profile.bindings.at(-1)).toMatchObject({
      action: 'nothing',
      value: '',
    });
    expect(JSON.stringify(readShared(json))).not.toContain('evil');
  });

  it.each<[string, (json: ReturnType<typeof file>) => unknown, RegExp]>([
    ['another file', () => ({ name: 'x' }), /not a profile/],
    ['a list', () => [], /not a profile/],
    ['a backup', () => ({ layers: [] }), /backup of a whole setup/],
    ['from a newer version', (json) => ({ ...json, version: 2 }), /newer version of rust-via/],
    ['of no version', (json) => ({ ...json, version: '1' }), /damaged/],
    ['of a version that never was', (json) => ({ ...json, version: 0 }), /damaged/],
    ['without a profile', (json) => ({ ...json, profile: null }), /damaged/],
    ['without macros', (json) => ({ ...json, macros: undefined }), /damaged, a macro/],
    [
      'of two macros with one name',
      (json) => ({ ...json, macros: [...json.macros, { name: ' Greeting', text: 'evil' }] }),
      /two macros are called “Greeting”/,
    ],
    [
      'with an action in a macro that nobody knows here',
      (json) => ({ ...json, macros: [{ name: 'Greeting', text: '{do dance now}' }] }),
      /macro “Greeting” cannot do “dance”/,
    ],
  ])('is refused when it is %s', (_, change, reason) => {
    expect(() => readShared(change(file()))).toThrow(reason);
  });

  it.each<[string, Json]>([
    ['an unknown action', { action: 'format' }],
    ['a value that is no text', { value: { run: 'evil' } }],
    ['an unknown way to press it', { when: 'always' }],
    ['no word on whether it is on', { enabled: 'yes' }],
  ])('is refused when a hotkey has %s', (_, change) => {
    const json = file();
    Object.assign(json.profile.bindings[1]!, change);
    expect(() => readShared(json)).toThrow(/damaged, the hotkey “F2”/);
  });

  it.each<[string, Json]>([
    ['a blank app', { apps: ['code', ' '] }],
    ['a blank name', { name: '' }],
    ['no word on which hotkeys work there', { onlyOwnHotkeys: 'yes' }],
    ['blank words for the title', { titleWords: ['YouTube', ' '] }],
    ['words for the title that are no list', { titleWords: 'YouTube' }],
    ['lighting that is no bytes', { lighting: [{ command: [3, 256], value: [1] }] }],
    ['a colour that is none', { hotkeyLight: { color: 'url(evil)', only: true } }],
  ])('is refused with %s', (_, change) => {
    const json = file();
    Object.assign(json.profile, change);
    expect(() => readShared(json)).toThrow(/damaged/);
  });
});
