import { describe, expect, it } from 'vitest';
import type { MenuControl } from '$lib/definition/menus';
import {
  DEFAULT_SCREEN,
  currentLighting,
  describeSettings,
  displayLabel,
  describeFollowing,
  hasOwnWay,
  screenCommands,
  triggerFromEvent,
} from './model';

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
    choices: [
      { label: 'Solid Color', value: 1 },
      { label: 'Breathing', value: 2 },
    ],
  }),
  color: control('c', [3, 4], { type: 'color', width: 2 }),
};

describe('triggerFromEvent', () => {
  const press = (code: string, mods: KeyboardEventInit = {}, held?: string) =>
    triggerFromEvent(new KeyboardEvent('keydown', { code, ...mods }), held);

  it('names keys and shortcuts', () => {
    expect(press('KeyA')).toBe('A');
    expect(press('F1', { ctrlKey: true, shiftKey: true })).toBe('Ctrl+Shift+F1');
    expect(press('Enter', { altKey: true, metaKey: true })).toBe('Alt+Win+ENT');
    expect(press('KeyT', { ctrlKey: true }, 'CAPS')).toBe('Ctrl+CAPS+T');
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

describe('screen colour', () => {
  it("takes the keyboard's colour settings from its lighting controls", () => {
    expect(screenCommands(controls)).toEqual({
      color: [3, 4],
      brightness: [3, 1],
      solid: { command: [3, 2], value: [1] },
    });
    expect(screenCommands({ color: controls.color })).toEqual({
      color: [3, 4],
      brightness: DEFAULT_SCREEN.brightness,
      solid: null,
    });
    expect(screenCommands({ brightness: controls.brightness })).toBeNull();
  });

  it('puts into words how the screen is followed', () => {
    const how = {
      display: 0,
      mode: 'vivid',
      rate: 10,
      smoothing: 60,
      saturation: 150,
      followBrightness: false,
    } as const;
    expect(describeFollowing(how)).toBe(
      'display 1, vivid colours, 10 times a second, smoothing 60%, saturation 150%',
    );
    const other = { ...how, display: 1, mode: 'edge', rate: 1, followBrightness: true } as const;
    expect(describeFollowing(other)).toBe(
      'display 2, the colour along the bottom, once a second, smoothing 60%, saturation 150%, as bright as the screen',
    );
    expect(hasOwnWay({ ...DEFAULT_SCREEN, ...how })).toBe(true);
    expect(hasOwnWay({ ...DEFAULT_SCREEN, ...how, shared: true })).toBe(false);
    expect(hasOwnWay(DEFAULT_SCREEN)).toBe(false);
  });

  it('names displays', () => {
    const display = { name: 'DP-1', width: 2560, height: 1440, primary: true };
    expect(displayLabel(display, 0)).toBe('Display 1: DP-1, 2560×1440 (primary)');
    expect(displayLabel({ ...display, primary: false }, 1)).toBe('Display 2: DP-1, 2560×1440');
  });
});
