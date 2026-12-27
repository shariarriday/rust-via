import { splitTurn } from './actions';
import { actsOf } from './doings';
import { appId, type Binding, type Macro, type Profile, type Scene } from './model';
import { renameEverywhere } from './rename';
import { withWhatItUses, type SharedProfile } from './share';

/* How somebody's profile fits in with what is here already. */

export interface Here {
  readonly profiles: readonly Profile[];
  readonly macros: readonly Macro[];
  readonly scenes: readonly Scene[];
}

export interface Adopted extends SharedProfile {
  /** The hotkeys that cannot work here, and why. */
  readonly leftOut: readonly string[];
}

const namesOf = (all: readonly { readonly name: string }[]) => all.map(({ name }) => name);

/** A name that means nothing yet: `Red on` does when there is a `Red`, and `none` always. */
function freeName(name: string, taken: readonly string[]): string {
  const alone = (text: string) => splitTurn(text, [])[0];
  const isFree = (wanted: string) =>
    !['none', 'next'].includes(wanted) &&
    !taken.some((other) => [other, alone(other)].includes(wanted) || other === alone(wanted));
  if (isFree(name)) return name;
  let number = 2;
  while (!isFree(`${name} (${number})`)) number++;
  return `${name} (${number})`;
}

/** Gives everything in a file a name that is free here, and leaves out what cannot work. */
export function adopt(file: SharedProfile, here: Here): Adopted {
  const { profile, macros, scenes } = structuredClone(file) as {
    profile: Profile;
    macros: Macro[];
    scenes: Scene[];
  };
  const texts = { profiles: [profile], macros, snippets: [], rules: [] };
  const rename = (
    all: { name: string }[],
    known: readonly { readonly name: string }[],
    follow: (names: readonly string[], from: string, to: string) => void,
  ) => {
    for (const one of all) {
      const names = namesOf(all);
      const others = names.filter((name) => name !== one.name);
      const name = freeName(one.name, [...namesOf(known), ...others]);
      if (name !== one.name) follow(names, one.name, name);
      one.name = name;
    }
  };
  rename(macros, here.macros, (_, from, to) => {
    for (const binding of profile.bindings)
      if (binding.action === 'play' && binding.value === from) binding.value = to;
  });
  rename(scenes, here.scenes, (...change) => renameEverywhere(texts, 'scene', ...change));
  rename([profile], here.profiles, (...change) => renameEverywhere(texts, 'profile', ...change));

  const known = {
    scene: namesOf([...scenes, ...here.scenes]),
    profile: namesOf([profile, ...here.profiles]),
  };
  /** What a hotkey refers to that is neither in the file nor here. The core would refuse it. */
  const missing = (binding: Binding): string | null => {
    if (binding.action === 'play' && !namesOf(macros).includes(binding.value))
      return `there is no macro called “${binding.value}”`;
    for (const { action, value } of actsOf(binding, macros)) {
      if (action !== 'scene' && action !== 'profile') continue;
      const [name] = splitTurn(value.trim(), known[action]);
      if (name === 'none' || (action === 'scene' && name === 'next')) continue;
      if (!known[action].includes(name))
        return `there is no ${action === 'scene' ? 'lighting scene' : 'profile'} called “${name}”`;
    }
    return null;
  };
  const bindings = profile.bindings.filter((binding) => !missing(binding));
  const leftOut = profile.bindings.flatMap((binding) => {
    const why = missing(binding);
    return why ? [`${binding.trigger}: ${why}`] : [];
  });
  return { ...withWhatItUses({ profile: { ...profile, bindings }, macros, scenes }), leftOut };
}

/** The profile an app belongs to. */
export const ownerOf = (app: string, profiles: readonly Profile[]): Profile | undefined =>
  profiles.find(({ apps }) => apps.some((other) => appId(other) === appId(app)));

/** The apps a new profile gets. */
export interface AppChoice {
  readonly apps: readonly string[];
  /** None is left for it, so the user has to name one: it would be for every app. */
  readonly needsApp: boolean;
  /** Why it cannot be added like that. */
  readonly problem: string | null;
}

/** Those nobody has and those `taken` from other profiles, or else the one that is `named`. */
export function chooseApps(
  wanted: readonly string[],
  profiles: readonly Profile[],
  taken: readonly string[],
  named: string,
): AppChoice {
  const free = wanted.filter((app) => taken.includes(app) || !ownerOf(app, profiles));
  const isGeneral = !wanted.length && profiles.every(({ apps }) => apps.length > 0);
  const needsApp = !free.length && !isGeneral;
  const extra = needsApp ? named.trim() : '';
  const problem = (): string | null => {
    const ids = taken.map(appId);
    const isTaken = (app: string) => ids.includes(appId(app));
    const emptied = profiles.find(({ apps }) => apps.length > 0 && apps.every(isTaken));
    if (emptied)
      return `“${emptied.name}” would have no app left. Leave it one, or delete that profile first.`;
    if (needsApp && !extra) return 'Say which app it is for.';
    const owner = extra ? ownerOf(extra, profiles) : undefined;
    return owner ? `${extra} belongs to “${owner.name}”.` : null;
  };
  return { apps: extra ? [extra] : free, needsApp, problem: problem() };
}
