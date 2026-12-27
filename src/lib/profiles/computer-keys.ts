import type { KeycodeCodec, KeyLegend } from '$lib/keycodes/codec';
import type { MacroAction } from '$lib/macros/types';
import type { Keymap } from '$lib/via/keymap';
import type { References } from './actions';
import { describeHotkeys, ordinaryKeys, sameKeys } from './hotkeys';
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
  const played = macros.flat().flatMap((step) => ('keycode' in step ? step.keycode : []));
  const sent = new Set(
    [...keymap.flat(2), ...played].map((code) => {
      const parts = codec.decode(code);
      return parts && 'key' in parts ? parts.key : code;
    }),
  );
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
