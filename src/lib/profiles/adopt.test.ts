import { describe, expect, it } from 'vitest';
import { newProfile } from '../../test/fake-native';
import { adopt, chooseApps, outranked, ownersOf, type Here } from './adopt';
import type { Action, Binding } from './model';

const hotkey = (trigger: string, action: Action, value: string): Binding => ({
  trigger,
  action,
  value,
  when: 'press',
  enabled: true,
});
const scene = (name: string) => ({ name, lighting: [] });
const here = (change: Partial<Here> = {}): Here => ({
  profiles: [newProfile('Default'), newProfile('Code', { apps: ['Code.exe', 'codium'] })],
  macros: [{ name: 'Greeting', text: 'Mine' }],
  scenes: [scene('Red')],
  called: { play: [], scene: [], profile: [] },
  ...change,
});

describe("somebody's profile", () => {
  it('gets names that are free, wherever they are called', () => {
    const file = {
      profile: newProfile('Code', {
        bindings: [
          hotkey('F1', 'play', 'Greeting'),
          hotkey('F2', 'profile', 'Code on'),
          hotkey('F3', 'macro', '{do scene Red off}{do profile Code}'),
          hotkey('F4', 'profile', 'Default'),
        ],
      }),
      macros: [{ name: 'Greeting', text: 'Theirs{do scene Red}' }],
      scenes: [scene('Red')],
    };
    const adopted = adopt(file, here());
    expect(adopted.profile.name).toBe('Code (2)');
    expect(adopted.macros).toEqual([{ name: 'Greeting (2)', text: 'Theirs{do scene Red (2)}' }]);
    expect(adopted.scenes).toEqual([scene('Red (2)')]);
    expect(adopted.profile.bindings.map(({ value }) => value)).toEqual([
      'Greeting (2)',
      'Code (2) on',
      '{do scene Red (2) off}{do profile Code (2)}',
      'Default',
    ]);
    expect(adopted.leftOut).toEqual([]);
    // The file itself stays as it was.
    expect(file.profile.name).toBe('Code');
  });

  it('cannot take over what a hotkey of the user means', () => {
    const named = (name: string) =>
      adopt({ profile: newProfile(name), macros: [], scenes: [] }, here()).profile.name;
    expect(named('Games')).toBe('Games');
    for (const name of ['none', 'Code on', 'Default off']) expect(named(name)).toBe(`${name} (2)`);
    const lightsOn = here({ profiles: [newProfile('Lights on')] });
    const file = { profile: newProfile('Lights'), macros: [], scenes: [] };
    expect(adopt(file, lightsOn).profile.name).toBe('Lights (2)');
  });

  it('cannot become what a hotkey of the user still calls, although it is gone', () => {
    const called = { play: ['Greet'], scene: ['Blue on'], profile: ['Games off', 'none'] };
    const file = {
      profile: newProfile('Games', {
        bindings: [hotkey('F1', 'play', 'Greet'), hotkey('F2', 'scene', 'Blue')],
      }),
      macros: [{ name: 'Greet', text: 'Theirs' }],
      scenes: [scene('Blue')],
    };
    const { profile, macros, scenes, leftOut } = adopt(file, here({ called }));
    const names = [profile, ...macros, ...scenes].map(({ name }) => name);
    expect(names).toEqual(['Games (2)', 'Greet (2)', 'Blue (2)']);
    expect(profile.bindings.map(({ value }) => value)).toEqual(['Greet (2)', 'Blue (2)']);
    expect(leftOut).toEqual([]);
    // What is called is not there for that.
    const calls = { ...file, scenes: [], macros: [] };
    expect(adopt(calls, here({ called })).leftOut).toHaveLength(2);
  });

  it('leaves out hotkeys that refer to what is not there, and their macros', () => {
    const file = {
      profile: newProfile('Film', {
        bindings: [
          hotkey('F1', 'play', 'Away'),
          hotkey('F2', 'scene', 'Blue on'),
          hotkey('F3', 'play', 'Gone'),
          hotkey('F4', 'scene', 'next'),
          hotkey('F5', 'scene', 'Red'),
        ],
      }),
      macros: [{ name: 'Away', text: '{do profile Work on}' }],
      scenes: [],
    };
    const { profile, macros, leftOut } = adopt(file, here());
    expect(profile.bindings.map(({ trigger }) => trigger)).toEqual(['F4', 'F5']);
    expect(macros).toEqual([]);
    expect(leftOut).toEqual([
      'F1: there is no profile called “Work”',
      'F2: there is no lighting scene called “Blue”',
      'F3: there is no macro called “Gone”',
    ]);
  });
});

describe('the apps of an added profile', () => {
  const { profiles } = here();
  const of = (apps: string[], ...titleWords: string[]) => ({ apps, titleWords });

  it('stay with the profile that has them, unless the user takes them', () => {
    const wanted = ['code', 'vim'];
    expect(chooseApps(of(wanted), profiles, [], '')).toMatchObject({
      apps: ['vim'],
      problem: null,
    });
    expect(chooseApps(of(wanted), profiles, ['code'], '')).toMatchObject({
      apps: ['code', 'vim'],
      problem: null,
    });
    // Without apps it would be for every app.
    const both = ['code', 'codium.exe'];
    expect(chooseApps(of(both), profiles, both, '').problem).toContain(
      '“Code” would have no app left',
    );
  });

  it('are free when other windows of them have a profile', () => {
    const video = newProfile('Video', { apps: ['code'], titleWords: ['YouTube', 'Film'] });
    const all = [...profiles, video];
    expect(chooseApps(of(['code'], 'Mail'), all, [], '')).toMatchObject({
      apps: ['code'],
      problem: null,
    });
    const same = of(['code.exe'], 'Mail', ' youtube');
    expect(ownersOf('code.exe', same.titleWords, all)).toEqual([video]);
    const mail = newProfile('Mail', { apps: ['Code'], titleWords: ['Mail'] });
    expect(ownersOf('code.exe', same.titleWords, [...all, mail])).toEqual([video, mail]);
    expect(chooseApps(same, all, [], '').needsApp).toBe(true);
    expect(chooseApps(same, all, [], 'Code').problem).toBe('Code belongs to “Video”.');
    expect(chooseApps(same, all, ['code.exe'], '').problem).toContain('“Video” would have no app');
    // Nor is it for every app when the file only forgot which.
    expect(chooseApps(of([], 'Mail'), profiles.slice(1), [], '').needsApp).toBe(true);
  });

  it('have windows where the new one goes first', () => {
    const video = newProfile('Video', { apps: ['code'], titleWords: ['YouTube'] });
    const all = [...profiles, video];
    const names = (...words: string[]) =>
      outranked(of(['CODE.exe'], ...words), all).map(({ name }) => name);
    expect(names('e')).toEqual(['Code']);
    expect(names('YouTube Music')).toEqual(['Code', 'Video']);
    // One for the whole app comes after any with words, and the same windows are a clash.
    expect(names()).toEqual([]);
    expect(names('youtube', 'YouTube Music')).toEqual(['Code']);
    expect(outranked(of(['vim'], 'e'), all)).toEqual([]);
  });

  it('have to be named when none is left', () => {
    const none = chooseApps(of(['code']), profiles, [], ' ');
    expect(none).toEqual({ apps: [], needsApp: true, problem: 'Say which app it is for.' });
    expect(chooseApps(of(['code']), profiles, [], ' vim ')).toMatchObject({
      apps: ['vim'],
      problem: null,
    });
    expect(chooseApps(of(['code']), profiles, [], 'Codium').problem).toBe(
      'Codium belongs to “Code”.',
    );
    expect(chooseApps(of([]), profiles, [], '').needsApp).toBe(true);
    // Only the file can say that it is for every app.
    expect(chooseApps(of([]), profiles.slice(1), [], '')).toMatchObject({
      apps: [],
      problem: null,
    });
    expect(chooseApps(of(['code']), profiles.slice(1), [], '').needsApp).toBe(true);
  });
});
