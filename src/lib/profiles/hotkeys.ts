import { BASIC_KEYCODES } from '$lib/keycodes/basic';
import { describeBinding, type References } from './actions';
import type { Binding, Profile, When } from './model';

/** A hotkey with the profile it belongs to. */
export interface Hotkey {
  readonly profile: Profile;
  readonly binding: Binding;
  /** Its place in the profile. */
  readonly index: number;
  /** Another hotkey with the same keys that it clashes with or stands in for. */
  readonly note: { readonly text: string; readonly clash: boolean } | null;
}

const MODIFIERS: Readonly<Record<string, string>> = {
  control: 'ctrl',
  meta: 'win',
  gui: 'win',
  super: 'win',
  cmd: 'win',
};

const bare = (name: string) => name.trim().toLowerCase().replace(/^kc_/, '');

/** Long names of keys and their short one, such as `space` and `spc`. */
const SHORT = new Map(
  BASIC_KEYCODES.flatMap(({ name, aliases }) => aliases.map((alias) => [bare(alias), bare(name)])),
);

/** The keys of a trigger, however they are written: `shift+CTRL+KC_A` is `ctrl`, `shift`, `a`. */
function parts(trigger: string): string[] {
  const names = trigger.split('+').map(bare);
  const key = names.pop() ?? '';
  const held = names.map((name) => MODIFIERS[name] ?? SHORT.get(name) ?? name).sort();
  return [...held, SHORT.get(key) ?? key];
}

/** The same keys written differently come out the same. */
export const sameKeys = (trigger: string): string => parts(trigger).join('+');

/** The key of a shortcut without those held for it, such as `f1`. */
export const keyOf = (trigger: string): string => parts(trigger).at(-1) ?? '';

/** The keys of a shortcut but Ctrl, Shift, Alt and Win: `caps` and `t` for `Ctrl+CAPS+T`. */
export const ordinaryKeys = (trigger: string): string[] =>
  parts(trigger).filter((name) => !['ctrl', 'shift', 'alt', 'win'].includes(name));

/** What is held for `Ctrl+CAPS+T` is `Ctrl+CAPS`; null without such an ordinary key. */
export function heldFor(trigger: string): string | null {
  const held = parts(trigger).slice(0, -1);
  return ordinaryKeys(held.join('+')).some(Boolean) ? sameKeys(held.join('+')) : null;
}

/** Whether a hotkey is on these keys, or has them held for another one. */
export const isOn = (trigger: string, keys: string): boolean =>
  [sameKeys(trigger), heldFor(trigger)].includes(sameKeys(keys));

/** Short enough for a keycap. */
const HOW: Readonly<Record<When, string>> = { press: '', tap: '', hold: 'Hold: ', double: '2×: ' };

/** What a key does, in a few words: all its hotkeys, and how each is pressed. */
export const describeHotkeys = (bindings: readonly Binding[], to: References, between = ' ') =>
  bindings.map((binding) => HOW[binding.when] + describeBinding(binding, to)).join(between);

/** The profiles where no hotkeys but their own work, nor text shortcuts. */
export const aloneIn = (profiles: readonly Profile[]): readonly Profile[] =>
  profiles.filter(({ onlyOwnHotkeys, apps }) => onlyOwnHotkeys && apps.length > 0);

/** The hotkeys that work in a profile: its own, and the default ones it does not replace. */
export function hotkeysNow(profiles: readonly Profile[], name: string | null): Binding[] {
  const used = (profile?: Profile) => profile?.bindings.filter(({ enabled }) => enabled) ?? [];
  const own = profiles.find((profile) => profile.name === name && profile.apps.length > 0);
  if (own?.onlyOwnHotkeys) return used(own);
  const general = profiles.find((profile) => profile.apps.length === 0);
  const taken = new Set(used(own).map(({ trigger }) => sameKeys(trigger)));
  const atOnce = new Set(
    used(own)
      .filter(actsAtOnce)
      .map(({ trigger }) => sameKeys(trigger)),
  );
  const works = ({ trigger }: Binding) =>
    !taken.has(sameKeys(trigger)) && !atOnce.has(heldFor(trigger) ?? '');
  return [...used(own), ...used(general).filter(works)];
}

const actsAtOnce = ({ when }: Binding) => when === 'press';

/** Whether one key can tell the two apart, by how it is pressed. */
const apart = (a: Binding, b: Binding) =>
  a.when !== b.when && a.when !== 'press' && b.when !== 'press';

/** Why a hotkey cannot work together with the others of its profile, if so. */
function clash(binding: Binding, others: readonly Binding[]): string | null {
  const keys = sameKeys(binding.trigger);
  const same = others.filter((other) => sameKeys(other.trigger) === keys && !apart(other, binding));
  if (same.some(({ when }) => when === binding.when)) return 'Used twice in this profile';
  if (same.length)
    return 'Also tapped, held or double-tapped in this profile, so "Pressed" cannot be told apart';
  if (actsAtOnce(binding) && others.some(({ trigger }) => heldFor(trigger) === keys))
    return 'Also held for other keys in this profile, so "Pressed" cannot be told apart';
  const held = heldFor(binding.trigger);
  if (held && others.some((other) => actsAtOnce(other) && sameKeys(other.trigger) === held))
    return `${held.toUpperCase()} is "Pressed" in this profile, so it cannot be held for another key`;
  return null;
}

/** Every hotkey of every profile, and which of them get in each other's way. */
export function listHotkeys(profiles: readonly Profile[]): Hotkey[] {
  const all = profiles.flatMap((profile) =>
    profile.bindings.map((binding, index) => ({ profile, binding, index })),
  );
  return all.map((hotkey) => {
    const { profile, binding } = hotkey;
    const keys = sameKeys(binding.trigger);
    if (!keys || !binding.enabled) return { ...hotkey, note: null };
    const rivals = all.filter((other) => other.binding !== binding && other.binding.enabled);
    const text = clash(
      binding,
      rivals.filter((other) => other.profile === profile).map((other) => other.binding),
    );
    if (text) return { ...hotkey, note: { text, clash: true } };
    const general = rivals.find(
      (other) => other.profile.apps.length === 0 && sameKeys(other.binding.trigger) === keys,
    );
    return {
      ...hotkey,
      note:
        general && profile.apps.length > 0 && !profile.onlyOwnHotkeys
          ? { text: `Replaces the one in ${general.profile.name}`, clash: false }
          : null,
    };
  });
}
