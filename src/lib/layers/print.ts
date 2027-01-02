import type { LayoutKey } from '$lib/definition/types';
import { TRANSPARENT } from '$lib/keycodes/codec';
import type { Keymap } from '$lib/via/keymap';

/** The layers worth printing: those with something on a key that is drawn. */
export function layersToPrint(keymap: Keymap, keys: readonly LayoutKey[]): number[] {
  const isUsed = (layer: number[][]) =>
    keys.some(({ row, col }) => (layer[row]?.[col] ?? 0) > TRANSPARENT);
  return keymap.flatMap((layer, index) => (isUsed(layer) ? [index] : []));
}
