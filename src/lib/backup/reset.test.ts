import { describe, expect, it } from 'vitest';
import type { MacroAction } from '$lib/macros/types';
import { findLost, fingerprint, looksReset, type Contents, type Defaults } from './reset';

const MACRO: MacroAction[][] = [[{ type: 'text', text: 'Hi' }], []];
const NO_MACROS: MacroAction[][] = [[], []];

/** One layer of one row. */
const keyboard = (keys: number[], macros = NO_MACROS, layoutOptions: number | null = null) =>
  ({ layers: [[keys]], macros, layoutOptions }) satisfies Contents;
const defaults = (...keys: (number | undefined)[]): Defaults => [[keys]];

const FIRMWARE = [1, 2, 3, 4, 5, 6];

describe('looksReset', () => {
  const before = defaults(...FIRMWARE);
  const reset = keyboard(FIRMWARE);

  it('finds most keys back at what they were, and no macros left', () => {
    expect(looksReset(keyboard([9, 9, 9, 4, 5, 6]), reset, before)).toBe(true);
    // One of them is enough when the macros are gone, too.
    expect(looksReset(keyboard([9, 2, 3, 4, 5, 6], MACRO), reset, before)).toBe(true);
    // New firmware may come with other keys.
    const updated = keyboard([1, 2, 7, 4, 5, 8]);
    expect(looksReset(keyboard([9, 9, 9, 4, 5, 6]), updated, before)).toBe(false);
    expect(looksReset(keyboard([9, 9, 9, 9, 5, 6]), updated, before)).toBe(true);
  });

  it('takes nothing else for a reset', () => {
    const mine = keyboard([9, 9, 9, 9, 5, 6], MACRO);
    // Another program changed keys, or half of them, or only cleared the macros.
    expect(looksReset(mine, keyboard([8, 8, 8, 8, 8, 8]), before)).toBe(false);
    expect(looksReset(mine, keyboard([1, 2, 9, 9, 5, 6]), before)).toBe(false);
    expect(looksReset(mine, keyboard([9, 9, 9, 9, 5, 6]), before)).toBe(false);
    // A reset leaves no macros.
    expect(looksReset(mine, keyboard(FIRMWARE, MACRO), before)).toBe(false);
    // It also ends whatever was being written, so nobody has to wonder.
    expect(looksReset(mine, { ...reset, macros: null }, before)).toBe(false);
    // Two keys may as well have been changed by hand.
    expect(looksReset(keyboard([9, 9, 3, 4, 5, 6]), reset, before)).toBe(false);
    expect(looksReset(reset, reset, before)).toBe(false);
  });

  it('goes by the macros when it does not know what the keys were', () => {
    const mine = [9, 9, 9, 9, 5, 6];
    for (const before of [defaults(...mine), []]) {
      expect(looksReset(keyboard(mine, MACRO), reset, before)).toBe(true);
      expect(looksReset(keyboard(mine), reset, before)).toBe(false);
      expect(looksReset(keyboard(mine, MACRO), keyboard(mine), before)).toBe(false);
    }
  });
});

describe('findLost', () => {
  it('lists what the user had changed, and leaves new defaults alone', () => {
    const copy = keyboard([9, 2, 8, 4], MACRO);
    const now = keyboard([1, 7, 3, 4]);
    const lost = findLost(copy, now, defaults(1, 2, undefined, 4));
    expect(lost?.keys).toEqual([
      { layer: 0, row: 0, col: 0, keycode: 9 },
      { layer: 0, row: 0, col: 2, keycode: 8 },
    ]);
    expect(lost?.macros).toBe(MACRO);
    // Better one key too many when nobody knows.
    expect(findLost(copy, now, [])?.keys).toHaveLength(3);
  });

  it('is nothing when all is there, and spares new macros', () => {
    expect(findLost(keyboard([9], MACRO), keyboard([9], MACRO), [])).toBeNull();
    const newer: MacroAction[][] = [[{ type: 'text', text: 'New' }]];
    expect(findLost(keyboard([9], MACRO), keyboard([9], newer), [])).toBeNull();
  });

  it('doubts macros when putting them back was cut off', () => {
    const lost = (macros: MacroAction[][] | null, cutOff: boolean) =>
      findLost(keyboard([9], MACRO), { ...keyboard([9]), macros }, [], cutOff)?.macros ?? null;
    const half: MacroAction[][] = [[{ type: 'text', text: 'H' }]];
    expect([lost(half, false), lost(half, true)]).toEqual([null, MACRO]);
    // Nobody knows what is there.
    expect([lost(null, false), lost(null, true)]).toEqual([MACRO, MACRO]);
    expect(lost([MACRO[0]!], true), 'only the empty ones are left out').toBeNull();
  });

  it('knows the layout options, and keyboards of another size', () => {
    expect(findLost(keyboard([9], NO_MACROS, 2), keyboard([9], NO_MACROS, 0), [])).toEqual({
      keys: [],
      macros: null,
      layoutOptions: 2,
    });
    expect(findLost(keyboard([9], NO_MACROS, 2), keyboard([9]), [])).toBeNull();
    // The new firmware has fewer keys.
    expect(findLost(keyboard([9, 9]), keyboard([1]), [])?.keys).toHaveLength(1);
  });
});

it('tells contents apart by their fingerprint', () => {
  const prints = [
    keyboard([1, 2]),
    keyboard([2, 1]),
    keyboard([1, 2], MACRO),
    { ...keyboard([1, 2]), layers: [[[1], [2]]] },
  ].map(fingerprint);
  expect(new Set(prints).size).toBe(4);
  expect(fingerprint(keyboard([1, 2], NO_MACROS, 3))).toBe(prints[0]);
});
