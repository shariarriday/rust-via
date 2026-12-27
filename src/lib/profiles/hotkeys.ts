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

/** The same keys written differently, such as `shift+CTRL+KC_A`, come out the same. */
export function sameKeys(trigger: string): string {
  const parts = trigger
    .toLowerCase()
    .split('+')
    .map((part) => part.trim().replace(/^kc_/, ''));
  const key = parts.pop() ?? '';
  return [...parts.map((part) => MODIFIERS[part] ?? part).sort(), key].join('+');
}

/** The key of a shortcut without its modifiers, such as `f1`. */
export const keyOf = (trigger: string): string => sameKeys(trigger).split('+').at(-1) ?? '';

/** Short enough for a keycap. */
const HOW: Readonly<Record<When, string>> = { press: '', tap: '', hold: 'Hold: ', double: '2×: ' };

/** What a key does, in a few words: all its hotkeys, and how each is pressed. */
export const describeHotkeys = (bindings: readonly Binding[], to: References, between = ' ') =>
  bindings.map((binding) => HOW[binding.when] + describeBinding(binding, to)).join(between);

/** The hotkeys that work in a profile: its own, and the default ones it does not replace. */
export function hotkeysNow(profiles: readonly Profile[], name: string | null): Binding[] {
  const used = (profile?: Profile) => profile?.bindings.filter(({ enabled }) => enabled) ?? [];
  const own = profiles.find((profile) => profile.name === name && profile.apps.length > 0);
  const general = profiles.find((profile) => profile.apps.length === 0);
  const taken = new Set(used(own).map(({ trigger }) => sameKeys(trigger)));
  return [...used(own), ...used(general).filter(({ trigger }) => !taken.has(sameKeys(trigger)))];
}

/** Whether one key can tell the two apart, by how it is pressed. */
const apart = (a: Binding, b: Binding) =>
  a.when !== b.when && a.when !== 'press' && b.when !== 'press';

/** Every hotkey of every profile, and which of them get in each other's way. */
export function listHotkeys(profiles: readonly Profile[]): Hotkey[] {
  const all = profiles.flatMap((profile) =>
    profile.bindings.map((binding, index) => ({ profile, binding, index })),
  );
  return all.map((hotkey) => {
    const { profile, binding } = hotkey;
    const keys = sameKeys(binding.trigger);
    const rivals = all.filter(
      (other) =>
        other.binding !== binding &&
        other.binding.enabled &&
        sameKeys(other.binding.trigger) === keys,
    );
    if (!keys || !binding.enabled) return { ...hotkey, note: null };
    const clashes = rivals.filter(
      (other) => other.profile === profile && !apart(other.binding, binding),
    );
    if (clashes.length) {
      const text = clashes.some((other) => other.binding.when === binding.when)
        ? 'Used twice in this profile'
        : 'Also tapped, held or double-tapped in this profile, so "Pressed" cannot be told apart';
      return { ...hotkey, note: { text, clash: true } };
    }
    const general = rivals.find((other) => other.profile.apps.length === 0);
    return {
      ...hotkey,
      note:
        general && profile.apps.length > 0
          ? { text: `Replaces the one in ${general.profile.name}`, clash: false }
          : null,
    };
  });
}
