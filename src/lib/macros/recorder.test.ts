import { describe, expect, it } from 'vitest';
import { macroText } from './recorder';

const press = (key: string, code: string, held: Partial<KeyboardEvent> = {}) =>
  macroText({
    key,
    code,
    ctrlKey: false,
    shiftKey: false,
    altKey: false,
    metaKey: false,
    ...held,
  });

describe('recording macros', () => {
  it('writes characters as they are typed', () => {
    expect(press('a', 'KeyA')).toBe('a');
    expect(press('A', 'KeyA', { shiftKey: true })).toBe('A');
    expect(press('{', 'BracketLeft', { shiftKey: true })).toBe('\\{');
    expect(press('\\', 'Backslash')).toBe('\\\\');
  });

  it('names other keys and what is held with them', () => {
    expect(press('Enter', 'Enter')).toBe('{KC_ENT}');
    expect(press('c', 'KeyC', { ctrlKey: true })).toBe('{KC_LCTL,KC_C}');
    expect(press('Tab', 'Tab', { altKey: true, shiftKey: true })).toBe('{KC_LSFT,KC_LALT,KC_TAB}');
  });

  it('leaves out lone modifiers and keys it does not know', () => {
    expect(press('Shift', 'ShiftLeft', { shiftKey: true })).toBe('');
    expect(press('Unidentified', 'Mystery')).toBe('');
  });
});
