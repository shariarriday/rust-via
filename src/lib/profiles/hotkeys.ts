import type { Binding, Profile } from './model';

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
    if (rivals.some((other) => other.profile === profile)) {
      return { ...hotkey, note: { text: 'Used twice in this profile', clash: true } };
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
