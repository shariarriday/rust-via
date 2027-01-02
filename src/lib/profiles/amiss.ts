import type { Binding, Macro, Profile, Rule, Snippet } from './model';

/** What is not at work, as `ProfilesStore` has it. */
interface Lists {
  readonly amiss: {
    readonly hotkeys: readonly (Binding | Macro | Snippet | Rule)[];
    readonly profiles: readonly Profile[];
  };
}

const KINDS: readonly { readonly name: string; readonly is: (entry: object) => boolean }[] = [
  { name: 'hotkey', is: (entry) => 'when' in entry },
  { name: 'text shortcut', is: (entry) => 'typed' in entry },
  { name: 'automation', is: (entry) => 'trigger' in entry && !('when' in entry) },
  { name: 'macro', is: (entry) => 'name' in entry },
];

const count = (number: number, name: string) => `${number} ${name}${number === 1 ? '' : 's'}`;
const join = (parts: readonly string[]) =>
  [parts.slice(0, -1).join(', '), ...parts.slice(-1)].filter(Boolean).join(' and ');

/**
 * What is not at work, such as `Not active: 2 hotkeys and 1 macro.` Says where that is when it
 * is not on this tab.
 */
export function tellAmiss({ amiss }: Lists, tab: 'hotkeys' | 'profiles'): string {
  const kinds = KINDS.map(({ name, is }) => ({ name, all: amiss.hotkeys.filter(is) }));
  const listed = kinds
    .filter(({ all }) => all.length)
    .map(({ name, all }) => count(all.length, name));
  const profiles = amiss.profiles.length ? [count(amiss.profiles.length, 'profile')] : [];
  const where = (parts: readonly string[], own: boolean, other: string) =>
    parts.length ? [join(parts) + (own ? '' : ` in the ${other} tab`)] : [];
  const all = [
    ...where(listed, tab === 'hotkeys', 'Hotkeys'),
    ...where(profiles, tab === 'profiles', 'Profiles'),
  ];
  return all.length ? `Not active: ${all.join(', and ')}.` : '';
}
