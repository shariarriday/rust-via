import { splitTurn } from './actions';
import { actsOf } from './doings';
import {
  appId,
  sameWindows,
  wordsId,
  type Binding,
  type Macro,
  type Profile,
  type Scene,
} from './model';
import { renameEverywhere } from './rename';
import { withWhatItUses, type SharedProfile } from './share';

/* How somebody's profile fits in with what is here already. */

export interface Here {
  readonly profiles: readonly Profile[];
  readonly macros: readonly Macro[];
  readonly scenes: readonly Scene[];
  /** The names that something here calls, also those of what is gone. */
  readonly called: Readonly<Record<'play' | 'scene' | 'profile', readonly string[]>>;
}

export interface Adopted extends SharedProfile {
  /** The hotkeys that cannot work here, and why. */
  readonly leftOut: readonly string[];
}

const namesOf = (all: readonly { readonly name: string }[]) => all.map(({ name }) => name);

/** A name that means nothing yet: `Red on` does when there is a `Red`, and `none` always. */
export function freeName(name: string, taken: readonly string[]): string {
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
    known: readonly string[],
    follow: (names: readonly string[], from: string, to: string) => void,
  ) => {
    for (const one of all) {
      const names = namesOf(all);
      const others = names.filter((name) => name !== one.name);
      const name = freeName(one.name, [...known, ...others]);
      if (name !== one.name) follow(names, one.name, name);
      one.name = name;
    }
  };
  const { called } = here;
  const taken = {
    play: [...namesOf(here.macros), ...called.play],
    scene: [...namesOf(here.scenes), ...called.scene],
    profile: [...namesOf(here.profiles), ...called.profile],
  };
  rename(macros, taken.play, (...change) => renameEverywhere(texts, 'play', ...change));
  rename(scenes, taken.scene, (...change) => renameEverywhere(texts, 'scene', ...change));
  rename([profile], taken.profile, (...change) => renameEverywhere(texts, 'profile', ...change));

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

/** The windows a profile is for. */
export interface Use {
  readonly apps: readonly string[];
  readonly titleWords: readonly string[];
}

const has = ({ apps }: Use, app: string) => apps.some((other) => appId(other) === appId(app));

/**
 * The profiles an app belongs to, as far as windows with these words in the title go. With
 * several words there can be several.
 */
export const ownersOf = (
  app: string,
  words: readonly string[],
  profiles: readonly Profile[],
): readonly Profile[] =>
  profiles.filter((profile) => sameWindows(profile.titleWords, words) && has(profile, app));

const longest = (words: readonly string[]) =>
  Math.max(...words.map((text) => [...wordsId(text)].length));

/**
 * The profiles that a new one takes the place of in its windows, although they keep their
 * apps: those for the whole app, and those with shorter words.
 */
export const outranked = (
  { apps, titleWords }: Use,
  profiles: readonly Profile[],
): readonly Profile[] =>
  profiles.filter(
    (other) =>
      !sameWindows(other.titleWords, titleWords) &&
      apps.some((app) => has(other, app)) &&
      longest(other.titleWords) < longest(titleWords),
  );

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
  { apps: wanted, titleWords }: Use,
  profiles: readonly Profile[],
  taken: readonly string[],
  named: string,
): AppChoice {
  const isOwned = (app: string) => ownersOf(app, titleWords, profiles).length > 0;
  const free = wanted.filter((app) => taken.includes(app) || !isOwned(app));
  const isGeneral =
    !wanted.length && !titleWords.length && profiles.every(({ apps }) => apps.length > 0);
  const needsApp = !free.length && !isGeneral;
  const extra = needsApp ? named.trim() : '';
  const problem = (): string | null => {
    const ids = taken.map(appId);
    const isTaken = (app: string) => ids.includes(appId(app));
    const emptied = profiles.find(
      (other) =>
        other.apps.length > 0 &&
        sameWindows(other.titleWords, titleWords) &&
        other.apps.every(isTaken),
    );
    if (emptied)
      return `“${emptied.name}” would have no app left. Leave it one, or delete that profile first.`;
    if (needsApp && !extra) return 'Say which app it is for.';
    const [owner] = extra ? ownersOf(extra, titleWords, profiles) : [];
    return owner ? `${extra} belongs to “${owner.name}”.` : null;
  };
  return { apps: extra ? [extra] : free, needsApp, problem: problem() };
}
