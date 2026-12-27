import { describe, expect, it } from 'vitest';
import { ACTIONS, choicesOf, describeBinding, firstValue, type References } from './actions';
import type { Action, Binding } from './model';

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
    expect(choicesOf('scene', to)?.map(({ value }) => value)).toEqual(['next', 'Film night']);
    expect(choicesOf('output', to)?.map(({ value }) => value)).toEqual(['next', 'Headset']);
    expect(choicesOf('run', to)).toBeNull();
    expect(ACTIONS.map(({ value }) => firstValue(value, to)).filter(Boolean)).toEqual([
      'Greeting',
      '+5',
      'next',
      'left',
      'lock',
      'rgb',
      'next',
    ]);
  });

  it.each([
    ['remap', 'KC_ESC', 'ESC'],
    ['macro', 'Hi', 'Type Hi'],
    ['play', 'Greeting', 'Greeting'],
    ['open', 'C:\\Apps\\Code.exe', 'Open Code'],
    ['run', 'calc', 'Run calc'],
    ['volume', 'mute', 'Mute'],
    ['volume', '+5', 'Volume +5%'],
    ['output', 'next', 'Next sound output'],
    ['output', 'Headset', 'Sound to Headset'],
    ['window', 'left', 'Left half'],
    ['system', 'lock', 'Lock the computer'],
    ['toggle', 'plugin:timer', 'Focus timer on or off'],
    ['profile', 'Games', 'Stay with Games'],
    ['scene', 'next', 'Next lighting scene'],
    ['scene', 'Film night', 'Scene Film night'],
    ['overlay', '', 'Show my hotkeys'],
  ] as const)('describes %s %s', (action, value, text) => {
    expect(describeBinding(binding(action, value), to)).toBe(text);
  });
});
