import { describe, expect, it } from 'vitest';
import { nextSize, sizeFrom, zoomKey } from './zoom';

const press = (key: string, code: string, more = {}) =>
  zoomKey({ key, code, ctrlKey: true, altKey: false, ...more });

describe('zoom', () => {
  it('knows the keys on every kind of keyboard', () => {
    expect(press('=', 'Equal')).toBe('larger');
    expect(press('+', 'Equal')).toBe('larger');
    expect(press('+', 'BracketRight')).toBe('larger');
    expect(press('+', 'NumpadAdd')).toBe('larger');
    expect(press('-', 'Minus')).toBe('smaller');
    expect(press('-', 'NumpadSubtract')).toBe('smaller');
    expect(press('0', 'Digit0')).toBe('usual');
    expect(press('0', 'Numpad0')).toBe('usual');
    // French
    expect(press('à', 'Digit0')).toBe('usual');
  });

  it('leaves other keys alone', () => {
    expect(press('+', 'Equal', { ctrlKey: false })).toBeNull();
    expect(press('0', 'Digit0', { altKey: true })).toBeNull();
    // Copies, while Num Lock is off.
    expect(press('Insert', 'Numpad0')).toBeNull();
    expect(press('c', 'KeyC')).toBeNull();
  });

  it('goes in steps from 50% to 200%', () => {
    expect(nextSize(100, 'larger')).toBe(110);
    expect(nextSize(100, 'smaller')).toBe(90);
    expect(nextSize(200, 'larger')).toBe(200);
    expect(nextSize(50, 'smaller')).toBe(50);
    expect(nextSize(175, 'usual')).toBe(100);
  });

  it('remembers only a size that there is', () => {
    expect(sizeFrom('150')).toBe(150);
    for (const odd of [null, '', '0', '1000', 'large']) expect(sizeFrom(odd)).toBe(100);
  });
});
