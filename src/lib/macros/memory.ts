import { MacroError } from './types';

/*
 * The macro memory of a keyboard, as QMK keeps it (dynamic_keymap.c): macros back to back, each
 * ended by a 0. While the very last byte is not 0, the keyboard plays none of them: somebody is
 * writing, or was cut off.
 */
export type Bytes = readonly number[];

/** What the last byte is while the rest is being written. */
export const BUSY = 0xff;

/** Whether writing it was begun and has not come to its end. */
export const isCutOff = (memory: Bytes): boolean => (memory.at(-1) ?? 0) !== 0;

/** Whether there is nothing in it: so does VIA leave it between clearing it and writing. */
export const isBlank = (memory: Bytes): boolean => memory.slice(0, -1).every((byte) => byte === 0);

export const sameBytes = (a: Bytes, b: Bytes): boolean =>
  a.length === b.length && a.every((byte, i) => byte === b[i]);

/**
 * Each macro as it is there, without the 0 at its end. One that runs into the mark has no end, and
 * is none: memory that was never written may be 0xff throughout.
 */
export function splitMacros(memory: Bytes, count: number): Bytes[] {
  // The last byte ends the last macro, or belongs to none.
  const body = memory.slice(0, -1);
  let from = 0;
  return Array.from({ length: count }, () => {
    const end = body.indexOf(0, from);
    const macro = body.slice(from, end < 0 ? undefined : end);
    from += macro.length + 1;
    return end < 0 && isCutOff(memory) ? [] : macro;
  });
}

/** These macros back to back. Empty ones after the last need no room. */
export const packMacros = (macros: readonly Bytes[]): number[] =>
  macros.slice(0, macros.findLastIndex(({ length }) => length) + 1).flatMap((one) => [...one, 0]);

/**
 * The whole memory with these macros. What is left is emptied, as somebody may have had a macro
 * removed because of what it types.
 * @throws {MacroError} when there is no room for them.
 */
export function joinMacros(macros: readonly Bytes[], size: number): Bytes {
  const bytes = packMacros(macros);
  if (bytes.length > size) {
    throw new MacroError(
      `The macros need ${bytes.length} bytes but the keyboard only has room for ${size}.`,
    );
  }
  return [...bytes, ...new Array<number>(size - bytes.length).fill(0)];
}
