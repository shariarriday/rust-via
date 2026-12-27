import { describe, expect, it } from 'vitest';
import { NUT65_DEFINITION } from '$lib/definition/builtin';
import { createDemoKeyboard } from '$lib/device/demo';
import { modelOf } from '$lib/device/models';
import type { Keymap } from '$lib/via/keymap';
import { checkKeymap, type KeymapToCheck } from './check';
import { KeycodeCodec } from './codec';

const codec = new KeycodeCodec({ protocolVersion: 12 });
const legacy = new KeycodeCodec({ protocolVersion: 10 });

/** One row of keys on each layer. */
const keymapOf = (layers: readonly string[], as = codec): Keymap =>
  layers.map((keys) => [keys.split(' ').map((name) => as.parse(name))]);

function check(layers: readonly string[], change: Partial<KeymapToCheck> = {}) {
  const keymap = keymapOf(layers, change.codec);
  const keys = keymap[0]![0]!.map((_, col) => ({ row: 0, col }));
  return checkKeymap({ keymap, codec, keys, baseLayers: [0], macros: [], ...change });
}
const texts = (...args: Parameters<typeof check>) => check(...args).map(({ text }) => text);

/** What every keyboard needs, so that only the other keys matter. */
const TYPING = 'KC_ENT KC_BSPC';
const NOTHING = 'KC_TRNS KC_TRNS';

describe('checkKeymap', () => {
  const demo = createDemoKeyboard().keymap;
  const { baseLayers } = modelOf(NUT65_DEFINITION.vendorId, NUT65_DEFINITION.productId);
  const nut65 = { codec, keys: NUT65_DEFINITION.keys, baseLayers, macros: [[1], [1]] };

  it('has nothing to say about the demo', () => {
    expect(checkKeymap({ ...nut65, keymap: demo })).toEqual([]);
  });

  it('has nothing to say about the NUT65 as it comes', () => {
    const change = (keys: number[][], row: number, col: number, name: string) =>
      keys.map((line, r) =>
        line.map((code, c) => (r === row && c === col ? codec.parse(name) : code)),
      );
    // Windows and Mac have an Fn layer each, and one more layer lies behind both.
    const fn = change(demo[1]!, 3, 12, 'MO(4)');
    const service = change(demo[3]!, 0, 0, 'QK_BOOT');
    const keymap = [demo[0]!, fn, change(demo[0]!, 4, 11, 'MO(3)'), fn, service];
    expect(checkKeymap({ ...nut65, keymap })).toEqual([]);
    // Another keyboard would not switch to the Mac layers by itself.
    const told = checkKeymap({ ...nut65, baseLayers: [0], keymap }).map(({ text }) => text);
    expect(told).toEqual([
      'Layer 2 has keys, but no key leads to it.',
      'Layer 3 has keys, but no key leads to it.',
    ]);
  });

  it('finds switches to a layer without a way back', () => {
    const stuck = ['TO(1)', 'TG(1)', 'TT(1)', 'DF(1)', 'PDF(1)'];
    for (const name of stuck) {
      const advice = check([`${TYPING} ${name}`, `${TYPING} KC_A`]);
      expect(advice).toEqual([
        {
          text: `${name} on layer 0 stays on layer 1, where no key leads back.`,
          layer: 0,
          key: { row: 0, col: 2 },
        },
      ]);
    }
    for (const name of ['MO(1)', 'LT(1,KC_SPC)', 'LM(1,MOD_LSFT)', 'OSL(1)', 'TL_LOWR']) {
      expect(texts([`${TYPING} ${name}`, `${TYPING} KC_A`]), name).toEqual([]);
    }
    expect(texts([`${TYPING} TG(1)`, `${TYPING} KC_A`], { codec: legacy })).toHaveLength(1);
  });

  it('knows the ways back', () => {
    // The same key shows through, and toggles the layer off again.
    expect(texts([`${TYPING} TG(1)`, `KC_A ${NOTHING}`])).toEqual([]);
    // But it only goes to that layer once more.
    expect(texts([`${TYPING} TO(1)`, `KC_A ${NOTHING}`])).toHaveLength(1);
    expect(texts([`${TYPING} TO(1)`, `TO(0) ${NOTHING}`])).toEqual([]);
    expect(texts([`${TYPING} DF(1)`, `${TYPING} DF(0)`])).toEqual([]);
    expect(texts([`${TYPING} DF(1)`, `${TYPING} TO(0)`]), 'not for a default').toHaveLength(1);
    // Behind one more layer.
    expect(texts([`${TYPING} TO(1)`, `${TYPING} MO(2)`, `TO(0) ${NOTHING}`])).toEqual([]);
    // Nothing changes on an empty layer, or on one that does not exist.
    expect(texts([`${TYPING} TO(1)`, `KC_TRNS ${NOTHING}`])).toEqual([]);
    expect(texts([`${TYPING} TO(7)`])).toEqual([]);
  });

  it('finds layers that nothing leads to', () => {
    const layers = [
      `${TYPING} MO(1)`,
      `KC_A KC_B KC_TRNS`,
      `KC_NO KC_C KC_TRNS`,
      `KC_NO ${NOTHING}`,
    ];
    expect(check(layers)).toEqual([
      { text: 'Layer 2 has keys, but no key leads to it.', layer: 2, key: { row: 0, col: 1 } },
    ]);
  });

  it('misses Enter and Backspace on the layers one types on', () => {
    expect(texts(['KC_A KC_B'])).toEqual([
      'Layer 0 has no Enter key.',
      'Layer 0 has no Backspace key.',
    ]);
    expect(texts(['KC_PENT LT(1,KC_BSPC)', 'KC_TRNS KC_TRNS'])).toEqual([]);
    expect(texts(['SC_SENT LSFT_T(KC_BSPC)'])).toEqual([]);
    // An empty base layer has what the first one has.
    expect(texts([TYPING, NOTHING], { baseLayers: [0, 1] })).toEqual([]);
    expect(texts([TYPING, 'KC_A KC_TRNS'], { baseLayers: [0, 1] })).toEqual([
      'Layer 1 has no Enter key.',
    ]);
  });

  it('finds keys that play an empty macro', () => {
    const macros = [['x'], []];
    expect(check([`${TYPING} MC_0 MC_1 MC_2`], { macros })).toEqual([
      { text: 'M1 on layer 0 plays an empty macro.', layer: 0, key: { row: 0, col: 3 } },
      { text: 'M2 on layer 0 plays an empty macro.', layer: 0, key: { row: 0, col: 4 } },
    ]);
  });
});
