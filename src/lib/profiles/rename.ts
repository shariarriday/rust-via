import { actsIn, changeActs } from '$lib/macros/routine';
import { splitTurn } from './actions';
import type { ProfilesConfig } from './model';

export type Texts = Pick<ProfilesConfig, 'profiles' | 'macros' | 'snippets' | 'rules'>;

/** What calls something by its name: an action that plays a macro, shows a scene, and so on. */
type Calls = 'play' | 'scene' | 'profile';

const hotkeysAndRules = ({ profiles, rules }: Texts) => [
  ...profiles.flatMap(({ bindings }) => bindings),
  ...rules,
];

/**
 * The names that hotkeys, automations and macros call, whether there is something of that name
 * or not. Something new must not get one: it would be taken for what the user meant.
 */
export function calledIn(texts: Texts, what: Calls): string[] {
  const asked = hotkeysAndRules(texts);
  const written = [
    ...asked.filter(({ action }) => action === 'macro').map(({ value }) => value),
    ...[...texts.macros, ...texts.snippets].map(({ text }) => text),
  ];
  const acts: { action: string; value: string }[] = [...asked, ...written.flatMap(actsIn)];
  return acts.filter(({ action }) => action === what).map(({ value }) => value.trim());
}

/**
 * Finds what calls a scene, a profile or a macro, and returns a function that has all of it call
 * another name instead. That may be called for each letter typed: nothing joins on the way,
 * although the name may be one for a moment that something else calls. Nothing follows to a
 * blank name, which would be none to call. `names` are those there are.
 */
export function callersOf(
  texts: Texts,
  what: Calls,
  names: readonly string[],
  from: string,
): (to: string) => void {
  const renamed = (action: string, value: string, to: string) => {
    if (action !== what) return value;
    if (what === 'play') return value === from ? to : value;
    // The app leaves out spaces around it, but a name being typed may end with one.
    for (const text of [value, value.trim()]) {
      const [name, turn] = splitTurn(text, names);
      if (name === from) return to + turn;
    }
    return value;
  };
  const inText = (text: string, to: string) =>
    changeActs(text, (action, value) => renamed(action, value, to));
  const asked = hotkeysAndRules(texts).map((one) => {
    const { action, value } = one;
    const call = (to: string) =>
      action === 'macro' ? inText(value, to) : renamed(action, value, to);
    return { now: value, call, write: (next: string) => (one.value = next) };
  });
  const written = [...texts.macros, ...texts.snippets].map((one) => {
    const { text } = one;
    const call = (to: string) => inText(text, to);
    return { now: text, call, write: (next: string) => (one.text = next) };
  });
  const callers = [...asked, ...written].filter(({ now, call }) => call(`${from}?`) !== now);
  return (to) => callers.forEach(({ call, write }) => write(call(to.trim() ? to : from)));
}

/** Follows a scene or a profile to its new name wherever something calls it. */
export const renameEverywhere = (
  texts: Texts,
  what: Calls,
  names: readonly string[],
  from: string,
  to: string,
): void => callersOf(texts, what, names, from)(to);
