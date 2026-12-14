import { describe, expect, it } from 'vitest';
import type { MenuControl } from '$lib/definition/menus';
import { currentLighting, describeSettings, triggerFromEvent } from './model';

const control = (id: string, command: number[], extra: Partial<MenuControl> = {}): MenuControl => ({
  kind: 'control',
  id,
  label: id,
  type: 'range',
  command,
  width: 1,
  min: 0,
  max: 255,
  choices: [],
  showIf: null,
  ...extra,
});

const controls = {
  brightness: control('b', [3, 1]),
  effect: control('e', [3, 2], {
    type: 'dropdown',
    choices: [{ label: 'Breathing', value: 2 }],
  }),
  color: control('c', [3, 4], { type: 'color', width: 2 }),
};

describe('triggerFromEvent', () => {
  const press = (code: string, mods: KeyboardEventInit = {}) =>
    triggerFromEvent(new KeyboardEvent('keydown', { code, ...mods }));

  it('names keys and shortcuts', () => {
    expect(press('KeyA')).toBe('A');
    expect(press('F1', { ctrlKey: true, shiftKey: true })).toBe('Ctrl+Shift+F1');
    expect(press('Enter', { altKey: true, metaKey: true })).toBe('Alt+Win+ENT');
  });

  it('waits for a key that is not a modifier', () => {
    expect(press('ControlLeft', { ctrlKey: true })).toBeNull();
    expect(press('MetaRight')).toBeNull();
    expect(press('Unidentified')).toBeNull();
  });
});

describe('profile lighting', () => {
  const values = { b: [128], e: [2], c: [85, 255] };

  it('captures the current lighting', () => {
    expect(currentLighting(controls, values)).toEqual([
      { command: [3, 1], value: [128] },
      { command: [3, 2], value: [2] },
      { command: [3, 4], value: [85, 255] },
    ]);
    expect(currentLighting(controls, {})).toEqual([]);
  });

  it('describes settings', () => {
    expect(describeSettings(currentLighting(controls, values), controls)).toBe(
      'brightness 50% · Breathing · hue 85',
    );
    expect(
      describeSettings(
        [
          { command: [3, 2], value: [9] },
          { command: [9, 9], value: [1] },
        ],
        controls,
      ),
    ).toBe('effect 9 · setting 9/9');
  });
});
