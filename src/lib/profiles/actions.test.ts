import { describe, expect, it } from 'vitest';
import {
  ACTIONS,
  choicesOf,
  describeBinding,
  firstValue,
  inGroups,
  keyInWords,
  MACRO_ACTIONS,
  RULE_ACTIONS,
  splitTurn,
  turns,
  type References,
} from './actions';
import type { Action, Binding } from './model';
import { newProfile } from '../../test/fake-native';

const to: References = {
  macros: [{ name: 'Greeting', text: 'Hi' }],
  plugins: [{ id: 'timer', name: 'Focus timer' }],
  profiles: [],
  scenes: [{ name: 'Film night', lighting: [] }],
  outputs: ['Headset'],
  layouts: ['English (US)', 'Russian'],
};

const binding = (action: Action, value: string): Binding => ({
  trigger: 'F1',
  action,
  value,
  when: 'press',
  enabled: true,
});

describe('hotkey actions', () => {
  it('offers what an action can refer to', () => {
    expect(choicesOf('toggle', to)?.map(({ value }) => value)).toEqual([
      'rgb',
      'microphone',
      'awake',
      'plugin:timer',
    ]);
    expect(choicesOf('scene', to)?.map(({ value }) => value)).toEqual([
      'next',
      'Film night',
      'none',
    ]);
    expect(choicesOf('output', to)?.map(({ value }) => value)).toEqual(['next', 'Headset']);
    expect(choicesOf('language', to)?.map(({ value }) => value)).toEqual([
      'next',
      'English (US)',
      'Russian',
    ]);
    expect(choicesOf('talk', to)?.map(({ value }) => value)).toEqual(['push', 'mute']);
    expect(choicesOf('run', to)).toBeNull();
    expect(ACTIONS.map(({ value }) => firstValue(value, to)).filter(Boolean)).toEqual([
      'Greeting',
      '+5',
      '+10',
      'next',
      'next',
      'left',
      'lock',
      'plain',
      'rgb',
      'push',
      'none',
      'next',
    ]);
  });

  it('says which way to turn things when nobody looks', () => {
    const first = RULE_ACTIONS.map(({ value }) => firstValue(value, to, true)).filter(Boolean);
    expect(first).toEqual([
      'Greeting',
      '+5',
      '+10',
      'next',
      'English (US)',
      'left',
      'lock',
      'rgb on',
      'none',
      'next',
    ]);
    const values = (action: Action) => choicesOf(action, to, true)?.map(({ value }) => value);
    expect(values('language')).toEqual(['English (US)', 'Russian']);
    expect(values('window')).not.toContain('maximize');
    expect(values('window')).toContain('maximize on');
    expect(values('window')).not.toContain('on-top');
    expect(values('window')).toContain('on-top off');
    expect(values('window')).not.toContain('left-cycle');
    expect(values('window')).toContain('left-two-thirds');
    const profiles = [{ ...newProfile('Games') }];
    expect(firstValue('profile', { ...to, profiles }, true)).toBe('Games on');
    expect(turns('scene', 'Film night')).toBe(true);
    expect([turns('scene', 'next'), turns('scene', 'none'), turns('window', 'left')]).toEqual([
      false,
      false,
      false,
    ]);
  });

  it('lists places for a window in groups, and everything else in none', () => {
    const names = (explicit: boolean) =>
      inGroups(choicesOf('window', to, explicit)!).map(([name]) => name);
    const several = 'One key for several, press by press';
    const all = ['Halves and quarters', 'Thirds', several, 'The whole window', 'On top'];
    expect(names(false)).toEqual(all);
    expect(names(true)).toEqual(all.filter((name) => name !== several));
    const listed = inGroups(choicesOf('window', to)!).flatMap(([, some]) => some);
    expect(listed).toEqual(choicesOf('window', to));
    const toggles = choicesOf('toggle', to)!;
    expect(inGroups(toggles)).toEqual([['', toggles]]);
  });

  it('tells names from the way to turn them', () => {
    const names = ['Lights', 'Lights off'];
    expect(splitTurn('Lights', names)).toEqual(['Lights', '']);
    expect(splitTurn('Lights on', names)).toEqual(['Lights', ' on']);
    expect(splitTurn('Lights off', names)).toEqual(['Lights off', '']);
    expect(splitTurn('Lights off off', names)).toEqual(['Lights off', ' off']);
    expect(splitTurn('Gone on', names)).toEqual(['Gone', ' on']);
  });

  it('offers "none" once, also when something is called so', () => {
    const profiles = [newProfile('none')];
    expect(choicesOf('profile', { ...to, profiles })).toEqual([{ value: 'none', label: 'none' }]);
  });

  it('leaves out what needs a key or a selection, and macros in macros', () => {
    const left = (some: typeof ACTIONS) =>
      ACTIONS.filter((action) => !some.includes(action)).map(({ value }) => value);
    expect(left(RULE_ACTIONS)).toEqual(['remap', 'text', 'talk', 'overlay', 'nothing']);
    expect(left(MACRO_ACTIONS)).toEqual(['remap', 'macro', 'play', 'talk', 'overlay', 'nothing']);
  });

  it.each([
    ['remap', 'KC_ESC', 'Escape'],
    ['macro', 'Hi', 'Type Hi'],
    ['play', 'Greeting', 'Greeting'],
    ['open', 'C:\\Apps\\Code.exe', 'Open Code'],
    ['run', 'calc', 'Run calc'],
    ['volume', 'mute', 'Mute'],
    ['volume', 'mute on', 'Mute'],
    ['volume', 'mute off', 'Unmute'],
    ['volume', '+5', 'Volume +5%'],
    ['volume', 'app +5', 'App volume +5%'],
    ['volume', 'app mute', 'Mute the app in front'],
    ['volume', 'app mute off', 'Unmute the app in front'],
    ['brightness', '-10', 'Screen brightness -10%'],
    ['brightness', '40', 'Screen brightness 40%'],
    ['talk', 'push', 'Push to talk'],
    ['talk', 'mute', 'Mute while held'],
    ['output', 'next', 'Next sound output'],
    ['output', 'Headset', 'Sound to Headset'],
    ['language', 'next', 'Next keyboard layout'],
    ['language', 'German', 'Keyboard layout German'],
    ['window', 'left', 'Left half'],
    ['window', 'middle-third', 'Middle third'],
    ['window', 'right-cycle', 'Right: half, third, two thirds'],
    ['window', 'middle', 'Middle, at its own size'],
    ['window', 'maximize on', 'Maximise'],
    ['window', 'on-top', 'Keep on top, or not'],
    ['window', 'on-top off', 'No longer on top'],
    ['system', 'lock', 'Lock the computer'],
    ['text', 'plain', 'Paste without formatting'],
    ['text', 'words', 'Capitalise Words'],
    ['text', 'retype', 'Retype in the next layout'],
    ['toggle', 'plugin:timer', 'Focus timer on or off'],
    ['profile', 'Games', 'Stay with Games'],
    ['toggle', 'plugin:timer on', 'Focus timer on'],
    ['toggle', 'rgb off', 'All lights off'],
    ['profile', 'Games on', 'Stay with Games'],
    ['profile', 'Games off', 'Leave Games'],
    ['profile', 'none', 'Follow apps again'],
    ['scene', 'Film night on', 'Scene Film night'],
    ['scene', 'Film night off', 'End scene Film night'],
    ['scene', 'none', 'End the scene'],
    ['scene', 'next', 'Next lighting scene'],
    ['scene', 'Film night', 'Scene Film night'],
    ['overlay', '', 'Show my hotkeys'],
    ['nothing', '', 'Nothing'],
  ] as const)('describes %s %s', (action, value, text) => {
    expect(describeBinding(binding(action, value), to)).toBe(text);
  });

  it.each([
    ['LCTL', 'Left Ctrl'],
    ['kc_right_shift', 'Right Shift'],
    ['ALGR', 'Right Alt'],
    ['LGUI', 'Left Win'],
    ['BSPC', 'Backspace'],
    ['pgup', 'Page Up'],
    ['APP', 'Menu'],
    ['MPLY', 'Play / pause'],
    ['F13', 'F13'],
    ['a', 'A'],
    // Nobody knows that one, so it is said as it was typed.
    ['KC_nope', 'nope'],
  ])('says %s in words', (name, words) => expect(keyInWords(name)).toBe(words));
});
