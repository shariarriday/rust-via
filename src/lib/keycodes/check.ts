import type { Keymap } from '$lib/via/keymap';
import { TRANSPARENT, type KeycodeCodec } from './codec';
import type { LayerFunction } from './scheme';

/** Something in a keymap that may be a mistake. */
export interface Advice {
  readonly text: string;
  readonly layer: number;
  /** The key it is about, if it is about one. */
  readonly key: Position | null;
}

export interface Position {
  readonly row: number;
  readonly col: number;
}

export interface KeymapToCheck {
  readonly keymap: Keymap;
  readonly codec: KeycodeCodec;
  /** Where the keyboard has keys. */
  readonly keys: readonly Position[];
  /** Layers the keyboard goes to without a key of the keymap. */
  readonly baseLayers: readonly number[];
  /** The keyboard's own macros. */
  readonly macros: readonly (readonly unknown[])[];
}

/** Layers that a key leads to, and how when it stays there. */
interface Switch {
  readonly layers: readonly number[];
  readonly fn: LayerFunction | null;
}

const NONE = 0x0000;
/** Keys for a third layer reached with two others, by QMK's names. */
const TRI_LAYER: Readonly<Record<string, readonly number[]>> = {
  TL_LOWR: [1, 3],
  TL_UPPR: [2, 3],
  FN_MO13: [1, 3],
  FN_MO23: [2, 3],
};
type Functions = readonly (LayerFunction | null)[];
/** Layer keys whose layer stays on after they are let go. */
const TOGGLES: Functions = ['TG', 'TT'];
const DEFAULTS: Functions = ['DF', 'PDF'];
const STAYS: Functions = ['TO', ...TOGGLES, ...DEFAULTS];
/** Keys that nobody can type for long without, with the keycodes that send them. */
const NEEDED = [
  { name: 'Enter', codes: [0x28, 0x58] },
  { name: 'Backspace', codes: [0x2a] },
];

/** Finds likely mistakes in a keymap. It only advises: any of them may be meant. */
export function checkKeymap({ keymap, codec, keys, baseLayers, macros }: KeymapToCheck): Advice[] {
  const bases = [...new Set([0, ...baseLayers])].filter((layer) => layer < keymap.length);
  const codeAt = (layer: number, { row, col }: Position) => keymap[layer]?.[row]?.[col] ?? NONE;
  const isOwn = (code: number) => code !== NONE && code !== TRANSPARENT;
  const firstKey = (layer: number) => keys.find((key) => isOwn(codeAt(layer, key))) ?? null;

  /** The keycodes in one place of a layer: its own, or those that show through from below. */
  const through = (layer: number, key: Position): number[] => {
    const code = codeAt(layer, key);
    if (code !== TRANSPARENT || layer === 0) return [code];
    const below = bases.includes(layer) ? [0] : bases;
    return below.flatMap((base) => through(base, key));
  };
  const switchesOn = (layer: number): Switch[] =>
    keys.flatMap((key) => through(layer, key).flatMap((code) => switchOf(code, codec) ?? []));

  /** Every layer that keys lead to from here on, and the switches on the way. */
  const explore = (from: readonly number[]) => {
    const seen = new Set(from);
    const switches: Switch[] = [];
    // The set grows on the way, and those that are added have their turn too.
    for (const layer of seen) {
      for (const found of switchesOn(layer)) {
        switches.push(found);
        for (const next of found.layers) if (next < keymap.length) seen.add(next);
      }
    }
    return { seen, switches };
  };

  const reached = explore(bases).seen;
  const placed = [...reached].flatMap((layer) =>
    keys.map((key) => ({ layer, key, code: codeAt(layer, key) })),
  );

  const oneWay = placed.flatMap(({ layer, key, code }) => {
    const { layers: [to] = [], fn = null } = switchOf(code, codec) ?? {};
    if (to === undefined || !fn || !STAYS.includes(fn)) return [];
    // An empty layer changes nothing, and the keyboard leaves its base layers by itself.
    if (!firstKey(to) || bases.includes(to)) return [];
    if (explore([to]).switches.some((back) => leaves(back, to, fn))) return [];
    const text = `${codec.format(code)} on layer ${layer} stays on layer ${to}, where no key leads back.`;
    return [{ text, layer, key }];
  });

  const unreached = keymap.flatMap((_, layer) => {
    const key = reached.has(layer) ? null : firstKey(layer);
    return key ? [{ text: `Layer ${layer} has keys, but no key leads to it.`, layer, key }] : [];
  });

  const unusable = bases.flatMap((layer) => {
    const sent = new Set(
      keys.flatMap((key) => through(layer, key)).map((code) => tapped(code, codec)),
    );
    return NEEDED.filter(({ codes }) => !codes.some((code) => sent.has(code))).map(({ name }) => ({
      text: `Layer ${layer} has no ${name} key.`,
      layer,
      key: null,
    }));
  });

  const silent = keymap.flatMap((_, layer) =>
    keys.flatMap((key) => {
      const parts = codec.decode(codeAt(layer, key));
      if (parts?.type !== 'macro' || macros[parts.index]?.length) return [];
      return [{ text: `M${parts.index} on layer ${layer} plays an empty macro.`, layer, key }];
    }),
  );

  return [...oneWay, ...unreached, ...unusable, ...silent];
}

function switchOf(code: number, codec: KeycodeCodec): Switch | null {
  const parts = codec.decode(code);
  if (parts?.type === 'layer') return { layers: [parts.layer], fn: parts.fn };
  if (parts?.type === 'layerTap' || parts?.type === 'layerMod') {
    return { layers: [parts.layer], fn: null };
  }
  const layers = TRI_LAYER[codec.info(code)?.name ?? ''];
  return layers ? { layers, fn: null } : null;
}

/** Whether a switch ends what `fn` did to go to a layer. */
function leaves({ layers: [to], fn: back }: Switch, layer: number, fn: LayerFunction): boolean {
  if (DEFAULTS.includes(fn)) return DEFAULTS.includes(back) && to !== layer;
  return to === layer ? TOGGLES.includes(back) : back === 'TO';
}

/** What a key types when it is tapped, for keys that do something else when held. */
function tapped(code: number, codec: KeycodeCodec): number {
  const parts = codec.decode(code);
  if (parts?.type === 'layerTap' || parts?.type === 'modTap') return parts.key;
  return codec.info(code)?.name === 'SC_SENT' ? 0x28 : code;
}
