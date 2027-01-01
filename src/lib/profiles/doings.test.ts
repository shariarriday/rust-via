import { describe, expect, it } from 'vitest';
import core from '../../../src-tauri/src/actions.rs?raw';
import { ACTIONS } from './actions';
import { canRun, doingsOf, listens, RISKS } from './doings';
import type { Action, Binding } from './model';

const hotkey = (action: Action, value: string): Binding => ({
  trigger: 'F1',
  action,
  value,
  when: 'press',
  enabled: true,
});
const macros = [
  { name: 'Hidden', text: `Hello${' '.repeat(200)}{do  run evil \\} & more}{KC_ENT}` },
  { name: 'Kind', text: 'Kind regards{KC_ENT}' },
];
const plugins = [
  { id: 'timer', name: 'Focus timer', program: null },
  { id: 'clock', name: 'Clock', program: 'clock.exe' },
];
const apps = {
  all: [
    { name: 'Outlook (olk.exe)', program: 'olk.exe', switches: true },
    { name: 'Visual Studio Code', program: 'Code.exe', switches: true },
    { name: 'Zoom', program: null, switches: false },
  ],
  refresh: async () => {},
};
const to = { macros, plugins, profiles: [], scenes: [], outputs: [], layouts: [], apps };

describe('what a hotkey does to the computer', () => {
  it('is named in full, also from inside a macro', () => {
    const path = 'C:\\a\\very\\long\\way\\tool.exe';
    expect(doingsOf(hotkey('run', 'shutdown /s'), to)).toEqual([
      { verb: 'Runs', what: 'shutdown /s' },
    ]);
    expect(doingsOf(hotkey('open', path), to)).toEqual([{ verb: 'Opens', what: path }]);
    expect(doingsOf(hotkey('play', 'Hidden'), to)).toEqual([
      { verb: 'Runs', what: 'evil } & more' },
      { verb: 'Types', what: `Hello${' '.repeat(200)}{KC_ENT}` },
    ]);
    expect(doingsOf(hotkey('macro', '{do open zoom}{800}{do window left}'), to)).toEqual([
      { verb: 'Opens', what: 'zoom' },
      { verb: '', what: 'Left half' },
    ]);
    expect(doingsOf(hotkey('macro', '{do language German}{do text retype}'), to)).toEqual([
      { verb: '', what: 'Keyboard layout German' },
      { verb: '', what: 'Retype in the next layout' },
    ]);
    expect(doingsOf(hotkey('macro', '{do window on-top on}{do brightness 40}'), to)).toEqual([
      { verb: '', what: 'Keep on top' },
      { verb: '', what: 'Screen brightness 40%' },
    ]);
    expect(doingsOf(hotkey('remap', 'KC_ESC'), to)).toEqual([{ verb: '', what: 'Acts as Escape' }]);
    expect(doingsOf(hotkey('play', 'Gone'), to)).toEqual([{ verb: '', what: 'Nothing' }]);
    // Which may be a key that the user needs.
    expect(doingsOf(hotkey('nothing', ''), to)).toEqual([
      { verb: '', what: 'Does nothing, and no app gets the key' },
    ]);
  });

  it.each([
    ['run', 'calc'],
    ['play', 'Hidden'],
    ['macro', '{do run calc}'],
    // From another computer, or by a program that takes such links.
    ['open', '\\\\server\\share\\tool.exe'],
    ['open', '//server/share/tool.exe'],
    ['open', 'C:\\tool.exe'],
    ['open', 'file://server/tool.exe'],
    ['open', 'ms-msdt:/id'],
    ['open', '%COMSPEC%'],
    // Programs that no menu shows.
    ['open', 'logoff'],
    ['open', 'Uninstall Node.js'],
    ['macro', '{do open logoff}'],
    ['macro', '{do open \\\\server\\tool.exe}'],
    // Win+R or the Start menu, and a name.
    ['macro', '{KC_LGUI,KC_R}{500}calc{KC_ENT}'],
    ['macro', '{LWIN}calc{ENT}'],
    ['macro', '{+KC_LEFT_GUI}{R}{-KC_LEFT_GUI}{C}{M}{D}{ENT}'],
    ['macro', '{LCTL,ESC}{500}{ENT}'],
    ['macro', '{do open cmd}{500}del *{KC_ENT}'],
    ['macro', '{do open cmd}{800}{C,A,L,C,ENT}'],
    ['macro', '{do open cmd}{800}{KC_LCTL,KC_V}'],
    // It pastes what is on the clipboard.
    ['macro', '{KC_LGUI,KC_R}{500}{do text plain}'],
    ['macro', '{do open cmd}{800}{do text plain}'],
    // A program of its own, which starts.
    ['toggle', 'plugin:clock'],
    ['toggle', ' plugin:clock on '],
    ['macro', '{do toggle plugin:clock on}'],
    // The first letter is not a Latin one.
    ['open', 'https://\u0430pple.com'],
  ] as const)('could be a command: %s %s', (action, value) => {
    expect(canRun(hotkey(action, value), to)).toBe(true);
  });

  it.each([
    ['play', 'Kind'],
    ['macro', 'Hi \\{there}{KC_TAB}{date}{200}!{ENT}'],
    ['macro', '{KC_LCTL,KC_C}'],
    ['macro', '{do open zoom}{800}{do window left}'],
    ['open', 'Visual Studio Code'],
    ['open', 'code'],
    ['open', 'outlook (olk.exe)'],
    ['open', 'https://example.com/a?b=c'],
    ['remap', 'KC_ESC'],
    ['volume', '+5'],
    ['brightness', '40'],
    ['window', 'on-top'],
    ['language', 'German'],
    ['text', 'retype'],
    ['text', 'plain'],
    ['macro', '{do text upper}!'],
    ['toggle', 'plugin:timer on'],
    ['toggle', 'rgb'],
  ] as const)('is no command: %s %s', (action, value) => {
    expect(canRun(hotkey(action, value), to)).toBe(false);
  });

  it('has been thought about for every action of the core', () => {
    const [, list = ''] = /pub enum Action \{(.*?)\n\}/s.exec(core) ?? [];
    const names = [...list.matchAll(/^ {4}(\w+),$/gm)].map(([, name = '']) => name.toLowerCase());
    expect(names).toContain('run');
    expect(Object.keys(RISKS).sort()).toEqual(names.sort());
    expect(ACTIONS.map(({ value }) => value).sort()).toEqual(names);
  });

  it('could be a command when nobody knows what it is', () => {
    expect(canRun(hotkey('explode' as Action, ''), to)).toBe(true);
    expect(canRun(hotkey('macro', '{do explode now}'), to)).toBe(true);
    expect(canRun(hotkey('macro', '{do constructor}'), to)).toBe(true);
  });

  it('could be anything while nobody knows the apps there are', () => {
    const { apps: _, ...others } = to;
    expect(canRun(hotkey('open', 'zoom'), others)).toBe(true);
    expect(canRun(hotkey('open', 'https://example.com'), others)).toBe(false);
  });

  it('is told as the desktop app reads it, without blanks around', () => {
    expect(doingsOf(hotkey('volume', 'mute off '), to)).toEqual(
      doingsOf(hotkey('volume', 'mute off'), to),
    );
    expect(doingsOf(hotkey('volume', 'mute off '), to)).not.toEqual(
      doingsOf(hotkey('volume', 'mute'), to),
    );
  });

  it('tells what turns the microphone on', () => {
    for (const [action, value] of [
      ['talk', 'push'],
      ['toggle', 'microphone'],
      ['macro', 'Hi{do toggle microphone on }'],
    ] as const) {
      expect(listens(hotkey(action, value), to), value).toBe(true);
    }
    for (const [action, value] of [
      ['talk', 'mute'],
      ['toggle', 'microphone off'],
      ['toggle', 'rgb'],
    ] as const) {
      expect(listens(hotkey(action, value), to), value).toBe(false);
    }
  });

  it('is found out at once, however the file is made', () => {
    const start = performance.now();
    for (const text of [
      '{do '.repeat(50_000),
      '{'.repeat(200_000),
      '{do volume +5}'.repeat(14_000),
    ])
      canRun(hotkey('macro', text), to);
    expect(performance.now() - start).toBeLessThan(2000);
  });
});
