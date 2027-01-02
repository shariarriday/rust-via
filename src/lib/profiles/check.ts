import { BASIC_KEYCODES } from '$lib/keycodes/basic';
import { splitTurn, type References } from './actions';
import { actsOf } from './doings';
import {
  aloneIn,
  describeHotkeys,
  heldFor,
  isOn,
  keyOf,
  ordinaryKeys,
  sameKeys,
  type Hotkey,
} from './hotkeys';
import { appId, type Binding, type Matter, type Profile } from './model';
import { isKept, usualUse } from './system-shortcuts';

/** A hotkey that never works, or may surprise. */
export interface Finding {
  readonly text: string;
  readonly hotkey: Hotkey;
}

export interface World {
  readonly windows: boolean;
  readonly references: References;
  /** Why a hotkey is not at work, as the core sees it; null for one that is. */
  readonly matter: (binding: Binding) => Matter | null;
  /** The connected keyboard and the keys it can send, if that is known. */
  readonly keyboard: { readonly name: string; readonly keys: ReadonlySet<string> } | null;
}

const LONGEST = 60;
export const short = (text: string): string =>
  text.length > LONGEST ? `${text.slice(0, LONGEST)}…` : text;

const nameOf = ({ profile }: Pick<Hotkey, 'profile'>) => profile.name || 'Unnamed';
const sameDeed = (a: Binding, b: Binding) =>
  a.when === b.when && a.action === b.action && a.value === b.value;

/** Media keys are left out: a knob sends them too, and is on no layer. */
const TOLD_BY_LAYERS = new Set(
  BASIC_KEYCODES.filter(({ group }) => group !== 'media').map(({ name }) => keyOf(name)),
);

/** What is worth a look about hotkeys, the worst first. It only advises. */
export function worthALook(hotkeys: readonly Hotkey[], world: World): Finding[] {
  const { windows, references, keyboard, matter } = world;
  const inUse = hotkeys.filter(({ binding }) => binding.enabled);
  const onKeys = inUse.filter(({ binding }) => !matter(binding));
  const general = onKeys.filter(({ profile }) => !profile.apps.length);

  const unfinished = ({ binding }: Hotkey) => {
    const about = matter(binding);
    return about?.unfinished ? `is not finished: ${about.text}.` : null;
  };

  const wrong = ({ binding }: Hotkey) => {
    const about = matter(binding);
    return about && !about.unfinished ? `does not work: ${about.text}.` : null;
  };

  const never = ({ binding }: Hotkey) =>
    isKept(binding.trigger, windows) ? 'cannot work: Windows keeps it to itself.' : null;

  const unreachable = ({ binding }: Hotkey) => {
    const missing = ordinaryKeys(binding.trigger).filter(
      (key) => TOLD_BY_LAYERS.has(key) && !keyboard?.keys.has(key),
    );
    if (!keyboard || !missing.length) return null;
    const what = missing.join(' and ').toUpperCase();
    const isAll = sameKeys(binding.trigger) === what.toLowerCase();
    const so = windows ? 'only another keyboard can press it' : 'it never works';
    return `${isAll ? 'is' : `needs ${what}, which is`} on no layer of your ${keyboard.name}, so ${so}.`;
  };

  // A hold or a double tap leaves the shortcut itself as it is, and who has it do nothing
  // knows that.
  const covers = ({ binding: { trigger, when, action } }: Hotkey) => {
    if (action === 'nothing') return null;
    const use = when === 'press' || when === 'tap' ? usualUse(trigger, windows) : null;
    return use && !isKept(trigger, windows) ? `hides what it usually does: it ${use}.` : null;
  };

  /** The profiles that a hotkey is there to leave again. */
  const leaves = ({ binding }: Hotkey) =>
    actsOf(binding, references.macros).flatMap(({ action, value }) => {
      const names = references.profiles.map(({ name }) => name);
      const [name, turn] = splitTurn(value, names);
      if (action !== 'profile' || turn === ' on') return [];
      // Following the apps again leaves whichever it is.
      return name === 'none' ? names : [name];
    });

  const oneWay = (hotkey: Hotkey) => {
    if (hotkey.profile.apps.length) return null;
    const left = leaves(hotkey);
    const stuck = aloneIn(references.profiles).filter(
      (profile) =>
        left.includes(profile.name) &&
        !onKeys.some((own) => own.profile === profile && leaves(own).length > 0),
    );
    return stuck.length ? `cannot end staying with ${tellAlone(stuck)}.` : null;
  };

  const replaces = ({ profile, binding, index }: Hotkey) => {
    // With only its own hotkeys, all of the default ones rest anyway.
    if (!profile.apps.length || profile.onlyOwnHotkeys) return null;
    const own = profile.bindings.filter(({ enabled }) => enabled);
    const keys = sameKeys(binding.trigger);
    // Told once for a key, however many ways it is pressed.
    const isFirst =
      own.find(({ trigger }) => sameKeys(trigger) === keys) === profile.bindings[index];
    const hidden = general.filter(({ binding: other }) => {
      const isHidden =
        (isFirst && sameKeys(other.trigger) === keys) ||
        (binding.when === 'press' && heldFor(other.trigger) === keys);
      const isSame = (mine: Binding) =>
        sameKeys(mine.trigger) === sameKeys(other.trigger) && sameDeed(mine, other);
      return isHidden && !own.some(isSame);
    });
    if (!hidden.length) return null;
    const what = hidden.map(
      ({ binding: other }) => `${other.trigger} (${short(describeHotkeys([other], references))})`,
    );
    return `takes the place of ${what.join(', ')} in ${nameOf(hidden[0]!)}.`;
  };

  /** Told once for each two profiles, as it can go for many hotkeys. */
  const missingIn = (special: Profile): Finding[] => {
    const isOfApp = ({ apps, titleWords }: Profile) =>
      !titleWords.length &&
      apps.some((app) => special.apps.some((own) => appId(own) === appId(app)));
    const isThereToo = ({ binding }: Hotkey) =>
      special.bindings.some(
        (own) =>
          own.enabled &&
          sameKeys(own.trigger) === sameKeys(binding.trigger) &&
          sameDeed(own, binding),
      );
    const missing = onKeys.filter((hotkey) => isOfApp(hotkey.profile) && !isThereToo(hotkey));
    const firsts = missing.filter(
      ({ profile }, at) => missing.findIndex((other) => other.profile === profile) === at,
    );
    return firsts.map((hotkey) => {
      const more = missing.filter(({ profile }) => profile === hotkey.profile).length - 1;
      const words = special.titleWords.map((text) => `“${short(text)}”`).join(' or ');
      const others = more ? ` Nor ${more === 1 ? 'does 1 other' : `do ${more} others`}.` : '';
      const where = `windows with ${words} in the title`;
      return {
        text: `${hotkey.binding.trigger} in ${nameOf(hotkey)} does not work in ${where}, where ${special.name || 'Unnamed'} takes its place.${others}`,
        hotkey,
      };
    });
  };

  const off = ({ binding }: Hotkey) => (binding.enabled ? null : 'is turned off.');

  const find = (all: readonly Hotkey[], tell: (hotkey: Hotkey) => string | null): Finding[] =>
    all.flatMap((hotkey) => {
      const what = tell(hotkey);
      const name = `${hotkey.binding.trigger.trim() || 'A hotkey'} in ${nameOf(hotkey)}`;
      return what ? [{ text: `${name} ${what}`, hotkey }] : [];
    });
  return [
    ...find(onKeys, never),
    ...find(inUse, wrong),
    ...find(onKeys, unreachable),
    ...find(inUse, unfinished),
    ...find(onKeys, covers),
    ...find(onKeys, oneWay),
    ...find(onKeys, replaces),
    ...references.profiles.filter(({ titleWords }) => titleWords.length).flatMap(missingIn),
    ...find(hotkeys, off),
  ];
}

/** Names profiles that `aloneIn` finds, and says why hotkeys rest there. */
export function tellAlone(profiles: readonly Profile[]): string {
  const names = profiles.map((profile) => nameOf({ profile })).join(', ');
  return `${names}, where only ${profiles.length > 1 ? 'their' : 'its'} own hotkeys work`;
}

/** What there is to say about keys somebody pressed: who uses them, or that they are free. */
export function tellKeys(
  keys: string,
  hotkeys: readonly Hotkey[],
  profiles: readonly Profile[],
  windows: boolean,
): string {
  const found = hotkeys.filter(({ binding }) => isOn(binding.trigger, keys));
  const used = found.filter(({ binding }) => binding.enabled);
  const users = new Set(used.map(nameOf));
  if (users.size) {
    const isGeneral = used.some(({ profile }) => !profile.apps.length);
    const without = aloneIn(profiles).filter((alone) => used.every((one) => one.profile !== alone));
    const but = isGeneral && without.length ? ` But not in ${tellAlone(without)}.` : '';
    return `${keys} does something in ${[...users].join(', ')}.${but}`;
  }
  const free = found.length ? 'is free: what is on it is turned off.' : 'is free.';
  if (isKept(keys, windows)) return `${keys} ${free} But Windows keeps it to itself.`;
  const use = usualUse(keys, windows);
  return `${keys} ${free}${use ? ` But it usually ${use}.` : ''}`;
}
