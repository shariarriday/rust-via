import { describe, expect, it } from 'vitest';
import { newProfile } from '../../test/fake-native';
import { tellKeys, worthALook, type World } from './check';
import { listHotkeys } from './hotkeys';
import type { Binding, Profile } from './model';

const hotkey = (trigger: string, change: Partial<Binding> = {}): Binding => ({
  trigger,
  action: 'volume',
  value: '+5',
  when: 'press',
  enabled: true,
  ...change,
});
const world: World = {
  windows: true,
  references: {
    macros: [{ name: 'Empty', text: '' }],
    plugins: [],
    profiles: [],
    scenes: [],
    outputs: [],
    layouts: [],
  },
  keyboard: { name: 'NUT65', keys: new Set(['a', 'caps', 'l', 'c', 'f1', 'e', 'del', 'f4']) },
};
const general = (...bindings: Binding[]) => newProfile('Default', { bindings });
const code = (...bindings: Binding[]) => newProfile('Code', { apps: ['code'], bindings });
const look = (profiles: Profile[], change: Partial<World> = {}) =>
  worthALook(listHotkeys(profiles), { ...world, ...change }).map(({ text }) => text);

describe('what is worth a look', () => {
  it('is nothing when all is well', () => {
    const overlay = hotkey('CAPS+A', { action: 'overlay', value: '' });
    const fine = general(hotkey('F1'), hotkey('Ctrl+Shift+A'), overlay);
    expect(look([fine, code(hotkey('F4'))])).toEqual([]);
  });

  it('tells what Windows keeps to itself', () => {
    const profiles = [general(hotkey('win+l'), hotkey('Alt+Control+DELETE'))];
    expect(look(profiles)).toEqual([
      'win+l in Default cannot work: Windows keeps it to itself.',
      'Alt+Control+DELETE in Default cannot work: Windows keeps it to itself.',
    ]);
    expect(look(profiles, { windows: false })).toEqual([
      'win+l in Default hides what it usually does: it locks the computer.',
    ]);
  });

  it('hints at shortcuts most people use, unless they still work', () => {
    const held = hotkey('Ctrl+C', { when: 'hold' });
    expect(look([general(hotkey('Win+E'), hotkey('Alt+F4', { when: 'tap' }), held)])).toEqual([
      'Win+E in Default hides what it usually does: it opens the Explorer.',
      'Alt+F4 in Default hides what it usually does: it closes the window.',
    ]);
    expect(look([general(hotkey('Win+E'))], { windows: false })).toEqual([]);
  });

  it('knows keys that are on no layer', () => {
    const profiles = [general(hotkey('F13'), hotkey('CAPS+F14'), hotkey('VOLU'), hotkey('nope'))];
    expect(look(profiles)).toEqual([
      'F13 in Default is on no layer of your NUT65, so only another keyboard can press it.',
      'CAPS+F14 in Default needs F14, which is on no layer of your NUT65, so only another keyboard can press it.',
    ]);
    expect(look(profiles, { windows: false })[0]).toContain('so it never works.');
    expect(look(profiles, { keyboard: null })).toEqual([]);
  });

  it("tells once what an app's hotkey takes from every other app", () => {
    const tapped = hotkey('CAPS', { when: 'tap', action: 'remap', value: 'ESC' });
    const held = hotkey('CAPS', { when: 'hold', action: 'remap', value: 'LCTL' });
    const long = hotkey('F1', { action: 'macro', value: 'x'.repeat(100) });
    const profiles = [general(tapped, held, long), code(tapped, { ...held, value: 'LALT' })];
    expect(look(profiles)).toEqual([
      'CAPS in Code takes the place of CAPS (Hold: LCTL) in Default.',
    ]);
    expect(look([general(long), code(hotkey('F1'))])[0]).toMatch(
      /of F1 \(Type x{55}…\) in Default/,
    );
    // The same in both is no surprise.
    expect(look([general(tapped), code(tapped)])).toEqual([]);
    // A key that acts at once cannot be held for others in that app.
    expect(look([general(hotkey('CAPS+A')), code(hotkey('CAPS'))])).toEqual([
      'CAPS in Code takes the place of CAPS+A (Volume +5%) in Default.',
    ]);
  });

  it("tells where a profile for some windows takes the place of the whole app's", () => {
    const same = hotkey('CAPS');
    const chrome = code(same, hotkey('F1'), hotkey('F4', { value: '-5' }), hotkey('A'));
    const look = (video: Partial<Profile>) => {
      const profiles = [
        chrome,
        newProfile('Video', { apps: ['Code.exe'], titleWords: ['YouTube', 'Film'], ...video }),
      ];
      const hotkeys = listHotkeys(profiles);
      return worthALook(hotkeys, { ...world, references: { ...world.references, profiles } });
    };
    // Also when that one is only about the lights.
    const [found, ...others] = look({ bindings: [same] });
    expect(others).toEqual([]);
    expect(found?.text).toBe(
      'F1 in Code does not work in windows with “YouTube” or “Film” in the title, where Video takes its place. Nor do 2 others.',
    );
    expect(found?.hotkey.binding).toBe(chrome.bindings[1]);
    expect(look({ bindings: [...chrome.bindings] })).toEqual([]);
    expect(look({ apps: ['firefox'] })).toEqual([]);
  });

  it('ends with what does nothing, and leads to each', () => {
    const profiles = [
      general(
        hotkey('F4', { enabled: false }),
        hotkey('', { value: '' }),
        hotkey('A', { action: 'play', value: 'Empty' }),
        hotkey('F1'),
        hotkey('f1'),
      ),
    ];
    const hotkeys = listHotkeys(profiles);
    const found = worthALook(hotkeys, world);
    expect(found.map(({ text }) => text)).toEqual([
      'F1 in Default gets in the way of another hotkey of its profile.',
      'f1 in Default gets in the way of another hotkey of its profile.',
      'A hotkey in Default has no keys yet.',
      'A in Default does nothing yet.',
      'F4 in Default is turned off.',
    ]);
    expect(found.map(({ hotkey }) => hotkeys.indexOf(hotkey))).toEqual([3, 4, 1, 2, 0]);
  });
});

describe('keys that were pressed', () => {
  const hotkeys = listHotkeys([
    general(hotkey('F1'), hotkey('CAPS+A'), hotkey('F4', { enabled: false })),
    code(hotkey('kc_f1')),
  ]);
  const tell = (keys: string, windows = true) => tellKeys(keys, hotkeys, windows);

  it('are used, or free', () => {
    expect(tell('F1')).toBe('F1 does something in Default, Code.');
    expect(tell('CAPS')).toBe('CAPS does something in Default.');
    expect(tell('Ctrl+F1')).toBe('Ctrl+F1 is free.');
    expect(tell('F4')).toBe('F4 is free: what is on it is turned off.');
  });

  it('are not quite free when the system uses them', () => {
    expect(tell('Ctrl+C')).toBe('Ctrl+C is free. But it usually copies.');
    expect(tell('Win+L')).toBe('Win+L is free. But Windows keeps it to itself.');
    expect(tell('Win+L', false)).toBe('Win+L is free. But it usually locks the computer.');
  });
});
