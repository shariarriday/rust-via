import { expect, it } from 'vitest';
import { NUT65_DEFINITION } from '$lib/definition/builtin';
import { resolveLayout } from '$lib/definition/layout';
import { TRANSPARENT } from '$lib/keycodes/codec';
import { createKeymap } from '$lib/via/keymap';
import { layersToPrint } from './print';

it('prints layers with something on a key that is drawn', () => {
  const { keys, stackedKeys } = resolveLayout(NUT65_DEFINITION.keys);
  const keymap = createKeymap(5, 6, 15, TRANSPARENT);
  const put = (layer: number, { row, col }: (typeof keys)[number], code: number) => {
    keymap[layer]![row]![col] = code;
  };
  put(0, keys[3]!, 0x04);
  put(1, keys[3]!, 0);
  // Nobody sees what is there.
  put(2, stackedKeys[0]!, 0x04);
  put(4, keys.at(-1)!, 0x5221);
  expect(layersToPrint(keymap, keys)).toEqual([0, 4]);
  expect(layersToPrint([], keys)).toEqual([]);
});
