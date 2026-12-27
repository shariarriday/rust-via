import type { KeycodeCodec, KeyLegend } from '$lib/keycodes/codec';
import type { MacroAction } from '$lib/macros/types';
import type { Keymap } from '$lib/via/keymap';
import type { References } from './actions';
import { describeHotkeys, keyOf, ordinaryKeys, sameKeys } from './hotkeys';
import type { Binding, Profile } from './model';

/*
 * A keyboard cannot start an app. It can send a key that no app uses, for which the
 * desktop app has a hotkey: F13 to F24, which few keyboards have.
 */

/** Those keys, as triggers name them. */
export const COMPUTER_KEYS: readonly string[] = Array.from({ length: 12 }, (_, i) => `F${i + 13}`);

const codeOf = (name: string, codec: KeycodeCodec) => codec.parse(`KC_${name}`);

/** Which of those keys a keycode is, such as `F13`. */
export function computerKey(code: number, codec: KeycodeCodec): string | null {
  return COMPUTER_KEYS.find((name) => codeOf(name, codec) === code) ?? null;
}

/** The keycodes a keyboard sends from its layers and macros, those of `Ctrl+F13` without Ctrl. */
function codesSent(
  keymap: Keymap,
  macros: readonly (readonly MacroAction[])[],
  codec: KeycodeCodec,
): Set<number> {
  const played = macros.flat().flatMap((step) => ('keycode' in step ? step.keycode : []));
  return new Set(
    [...keymap.flat(2), ...played].map((code) => {
      const parts = codec.decode(code);
      return parts && 'key' in parts ? parts.key : code;
    }),
  );
}

/** Keycodes that send other keys than their name says. */
const SENDS: readonly (readonly [RegExp, readonly string[]])[] = [
  [/^QK_GESC$/, ['esc', 'grv']],
  [/^SC_.*PO$/, ['9']],
  [/^SC_.*PC$/, ['0']],
  [/^SC_SENT$/, ['ent']],
  // The same key for the computer.
  [/^KC_(NUHS|BSLS)$/, ['nuhs', 'bsls']],
];

/**
 * The keys a keyboard can send, named as `ordinaryKeys` does; null when some of its keys
 * do what only the firmware knows, such as a tap dance.
 */
export function keysOf(
  keymap: Keymap,
  macros: readonly (readonly MacroAction[])[],
  codec: KeycodeCodec,
): ReadonlySet<string> | null {
  const keys = new Set<string>();
  for (const code of codesSent(keymap, macros, codec)) {
    const name = codec.info(code)?.name;
    const type = codec.decode(code)?.type;
    if (!name && (!type || type === 'tapDance' || type === 'user')) return null;
    if (!name) continue;
    const sent = SENDS.find(([pattern]) => pattern.test(name))?.[1] ?? [keyOf(name)];
    for (const key of sent) keys.add(key);
  }
  return keys;
}

/**
 * The first of those keys that is on no layer, not even as `Ctrl+F13`, in none of the
 * keyboard's macros and in no hotkey, not even held for another key.
 */
export function freeKey(
  keymap: Keymap,
  macros: readonly (readonly MacroAction[])[],
  codec: KeycodeCodec,
  triggers: readonly string[],
): string | null {
  const sent = codesSent(keymap, macros, codec);
  const bound = new Set(triggers.flatMap(ordinaryKeys));
  const isFree = (name: string) => !bound.has(name.toLowerCase()) && !sent.has(codeOf(name, codec));
  return COMPUTER_KEYS.find(isFree) ?? null;
}

/** The hotkeys on a key by itself, in the profile for every app. */
export function hotkeysOn(name: string, profiles: readonly Profile[]): Binding[] {
  const general = profiles.find(({ apps }) => apps.length === 0);
  return general?.bindings.filter(({ trigger }) => sameKeys(trigger) === name.toLowerCase()) ?? [];
}

/** What to draw on a key that makes the computer do something; null for any other key. */
export function computerLegend(
  code: number,
  codec: KeycodeCodec,
  profiles: readonly Profile[],
  references: References,
): KeyLegend | null {
  const name = computerKey(code, codec);
  if (!name) return null;
  const what = describeHotkeys(
    hotkeysOn(name, profiles).filter(({ enabled }) => enabled),
    references,
  );
  return what
    ? { main: what, top: '', title: `${what} (${name}, on the computer)`, kind: 'macro' }
    : null;
}
