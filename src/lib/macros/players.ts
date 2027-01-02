import type { Position } from '$lib/keycodes/check';
import type { KeycodeCodec } from '$lib/keycodes/codec';
import type { Keymap } from '$lib/via/keymap';

/** A key that plays a macro of the keyboard. */
export interface Player extends Position {
  readonly layer: number;
  /** Such as `F5 on layer 1`. */
  readonly name: string;
}

interface Keys {
  readonly keymap: Keymap;
  readonly codec: KeycodeCodec;
  /** Where the keyboard has keys. */
  readonly keys: readonly Position[];
  /** The names of the keycodes the firmware comes with on layer 0, row by row. */
  readonly printed: readonly string[];
}

/** Which macro a keycode plays; null for any other. */
export function macroOn(code: number | null, codec: KeycodeCodec): number | null {
  const parts = code === null ? null : codec.decode(code);
  return parts?.type === 'macro' ? parts.index : null;
}

/** The keys that play each macro, by its number. */
export function playersOf({ keymap, codec, keys, printed }: Keys): Map<number, Player[]> {
  const cols = keymap[0]?.[0]?.length ?? 0;
  /** What somebody calls a key: what it does without any layer, or what the maker put there. */
  const nameOf = ({ row, col }: Position) => {
    const parsed = (name = '-') => (name === '-' ? 0 : codec.parse(name));
    const codes = [keymap[0]?.[row]?.[col] ?? 0, parsed(printed[row * cols + col])];
    const legends = codes.map((code) => codec.describe(code));
    const own = legends.find(
      ({ kind }) => !['macro', 'empty', 'transparent', 'unknown'].includes(kind),
    );
    return own?.main ?? `Row ${row}, column ${col}`;
  };
  const players = new Map<number, Player[]>();
  keymap.forEach((rows, layer) => {
    for (const { row, col } of keys) {
      const index = macroOn(rows[row]?.[col] ?? null, codec);
      if (index === null) continue;
      const name = `${nameOf({ row, col })} on layer ${layer}`;
      players.set(index, [...(players.get(index) ?? []), { layer, row, col, name }]);
    }
  });
  return players;
}
