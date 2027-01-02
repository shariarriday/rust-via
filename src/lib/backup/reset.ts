import type { KeyChange } from '$lib/state/keyboard-controller.svelte';
import type { KeycodeCodec } from '$lib/keycodes/codec';
import type { MacroAction } from '$lib/macros/types';
import { hashOf } from '$lib/utils/hash';
import type { BackupContents } from './backup';

/*
 * QMK puts its default keymap back and clears the macros when the firmware was built on
 * another day than the last one, so after an update. Nothing says that it happened: it can
 * only be told from a copy of how the keyboard was.
 */

/** What such a reset takes, and what a copy has of it. */
export type Contents = Pick<BackupContents, 'layers' | 'macros' | 'layoutOptions'>;

/** The firmware's own keymap, as `[layer][row][col]`, with gaps where it is not known. */
export type Defaults = readonly (readonly (readonly (number | undefined)[])[])[];

/** What is in a copy and no longer on the keyboard. */
export interface Lost {
  readonly keys: readonly KeyChange[];
  readonly macros: MacroAction[][] | null;
  readonly layoutOptions: number | null;
}

/** Fewer keys than this may have been changed with another program. */
const MANY = 3;

const hasMacros = ({ macros }: Contents) => macros?.some((macro) => macro.length > 0) ?? false;

/** Whether both are known to be the same. Some files leave out the empty ones at the end. */
function sameMacros({ macros: a }: Contents, { macros: b }: Contents): boolean {
  if (!a || !b) return false;
  const longer = a.length > b.length ? a : b;
  return longer.every((_, i) => JSON.stringify(a[i] ?? []) === JSON.stringify(b[i] ?? []));
}

/** Reads a keymap of names, listed like in a backup file. */
export function readDefaults(
  layers: readonly (readonly string[])[],
  codec: KeycodeCodec,
  cols: number,
): Defaults {
  const read = (name: string) => {
    try {
      return codec.parse(name);
    } catch {
      return undefined;
    }
  };
  return layers.map((names) =>
    Array.from({ length: Math.ceil(names.length / cols) }, (_, row) =>
      names.slice(row * cols, (row + 1) * cols).map(read),
    ),
  );
}

/** Where both have a key: what was on it, and what is now. */
function compare(copy: Contents, now: Contents) {
  return copy.layers.flatMap((rows, layer) =>
    rows.flatMap((codes, row) =>
      codes.flatMap((keycode, col) => {
        const present = now.layers[layer]?.[row]?.[col];
        return present === undefined ? [] : [{ layer, row, col, keycode, present }];
      }),
    ),
  );
}

/**
 * Whether the keyboard looks as if its firmware had started afresh since the copy: no macros
 * are left, and most of the user's own keys are what they were before the user changed them.
 * `before` is that, as far as it is known.
 */
export function looksReset(copy: Contents, now: Contents, before: Defaults): boolean {
  // A reset also ends what was being written, so that nobody has to wonder about the macros.
  if (!now.macros || hasMacros(now)) return false;
  const lostMacros = hasMacros(copy);
  const keys = compare(copy, now).map((key) => ({
    ...key,
    before: before[key.layer]?.[key.row]?.[key.col],
  }));
  const own = keys.filter((key) => key.before !== undefined && key.keycode !== key.before);
  // The keyboard may have been set up before the app knew it.
  if (!own.length) return lostMacros && keys.some(({ keycode, present }) => keycode !== present);
  const back = own.filter((key) => key.present === key.before).length;
  return back > own.length / 2 && (lostMacros || back >= MANY);
}

/**
 * What there is to put back; null for nothing. Keys that had the firmware's own keycode are
 * left alone, as new firmware may have another one there: `known` is what that was for sure.
 * Macros made since the copy are left alone, too, unless it is they that were being put back
 * when it was `cutOff`: then they may be half of what they should be.
 */
export function findLost(
  copy: Contents,
  now: Contents,
  known: Defaults,
  cutOff = false,
): Lost | null {
  const keys = compare(copy, now)
    .filter(({ keycode, present }) => keycode !== present)
    .filter(({ layer, row, col, keycode }) => known[layer]?.[row]?.[col] !== keycode)
    .map(({ layer, row, col, keycode }) => ({ layer, row, col, keycode }));
  const areGone = cutOff ? !sameMacros(copy, now) : !hasMacros(now);
  const macros = hasMacros(copy) && areGone ? copy.macros : null;
  const layoutOptions =
    now.layoutOptions !== null && copy.layoutOptions !== now.layoutOptions
      ? copy.layoutOptions
      : null;
  return keys.length || macros || layoutOptions !== null ? { keys, macros, layoutOptions } : null;
}

/** Tells whether keys and macros are still the same, without keeping them. */
export function fingerprint({ layers, macros }: Contents): string {
  return hashOf(JSON.stringify([layers, macros ?? []]));
}
