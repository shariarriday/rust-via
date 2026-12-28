import { describe, expect, it } from 'vitest';
import {
  ACTIONS,
  choicesOf,
  describeBinding,
  firstValue,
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
    expect(choicesOf('talk', to)?.map(({ value }) => value)).toEqual(['push', 'mute']);
    expect(choicesOf('run', to)).toBeNull();
    expect(ACTIONS.map(({ value }) => firstValue(value, to)).filter(Boolean)).toEqual([
      'Greeting',
      '+5',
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
    expect(first).toEqual(['Greeting', '+5', 'next', 'left', 'lock', 'rgb on', 'none', 'next']);
    const profiles = [{ ...newProfile('Games') }];
    expect(firstValue('profile', { ...to, profiles }, true)).toBe('Games on');
    expect(turns('scene', 'Film night')).toBe(true);
    expect([turns('scene', 'next'), turns('scene', 'none'), turns('window', 'left')]).toEqual([
      false,
      false,
      false,
    ]);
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
    expect(left(RULE_ACTIONS)).toEqual(['remap', 'text', 'talk', 'overlay']);
    expect(left(MACRO_ACTIONS)).toEqual(['remap', 'macro', 'play', 'talk', 'overlay']);
  });

  it.each([
    ['remap', 'KC_ESC', 'ESC'],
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
    ['talk', 'push', 'Push to talk'],
    ['talk', 'mute', 'Mute while held'],
    ['output', 'next', 'Next sound output'],
    ['output', 'Headset', 'Sound to Headset'],
    ['window', 'left', 'Left half'],
    ['window', 'maximize on', 'Maximise'],
    ['system', 'lock', 'Lock the computer'],
    ['text', 'plain', 'Paste without formatting'],
    ['text', 'words', 'Capitalise Words'],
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
  ] as const)('describes %s %s', (action, value, text) => {
    expect(describeBinding(binding(action, value), to)).toBe(text);
  });
});
