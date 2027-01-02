import type { Binding, Matter, Place, ProfilesConfig, Rule } from '../lib/profiles/model';

/**
 * Stands in for the core's judge (src-tauri/src/profiles/aside.rs, and tested there): says what
 * keeps entries from working, as far as tests need it. Of two that clash, the one that was active
 * `before` goes on, as there, or the one that is not among the `inactive` ones of `config`.
 *
 * A browser gets it as text, so it has all it needs inside.
 */
export function judge(
  config: Partial<ProfilesConfig>,
  before: Partial<ProfilesConfig> = {},
): Matter[] {
  const { profiles = [], macros = [], snippets = [], rules = [], inactive = [] } = config;
  const text = (value: unknown) => JSON.stringify(value);
  const has = (places: readonly Place[], { list, profile, at }: Place) =>
    places.some((one) => one.list === list && one.profile === profile && one.at === at);

  /** The entries of a list with their places, in the order in which they get what they want. */
  function inTurn<T>(all: readonly T[], place: Omit<Place, 'at'>, old: readonly T[], was = place) {
    const rank = (one: T, at: number) => {
      if (inactive.length) return has(inactive, { ...place, at }) ? 2 : 0;
      const same = old.flatMap((other, index) => (text(other) === text(one) ? [index] : []));
      if (!same.length) return 1;
      const waited = same.every((index) => has(before.inactive ?? [], { ...was, at: index }));
      return waited ? 2 : 0;
    };
    return all
      .map((one, at) => ({ one, at, rank: rank(one, at) }))
      .sort((a, b) => a.rank - b.rank || a.at - b.at);
  }

  const found: Matter[] = [];
  const note = (place: Omit<Place, 'at'>, at: number, lacks?: string | false, wrong?: unknown) => {
    const why = lacks || wrong;
    if (why) found.push({ ...place, at, unfinished: Boolean(lacks), text: String(why) });
    return !why;
  };

  const appId = (app: string) => app.toLowerCase().replace(/\.exe$/, '');
  const windows = new Map<string, string>();
  /** Profiles are the same for this when their windows are, whatever hotkeys they have. */
  const outline = (all: ProfilesConfig['profiles']) =>
    all.map(({ name, apps, titleWords }) => ({ name, apps, titleWords }));
  const place = { list: 'profiles' } as const;
  for (const { one, at } of inTurn(outline(profiles), place, outline(before.profiles ?? []))) {
    const words = one.titleWords?.length ? one.titleWords : [''];
    const all = (one.apps.length ? one.apps.map(appId) : ['']).flatMap((app) =>
      words.map((word) => `${app}\n${word.toLowerCase()}`),
    );
    const taken = all.find((window) => windows.has(window));
    const app = taken?.split('\n')[0];
    const lacks = app === '' && 'add the apps it is for, as only one profile can have none';
    const wrong = app && `"${app}" is in both "${windows.get(taken!)}" and "${one.name}"`;
    if (note(place, at, lacks, wrong)) all.forEach((window) => windows.set(window, one.name));
  }

  const names = new Set<string>();
  for (const { one, at } of inTurn(macros, { list: 'macros' }, before.macros ?? [])) {
    const isTwice = names.has(one.name) && `two macros are called "${one.name}"`;
    note({ list: 'macros' }, at, !one.name.trim() && 'it has no name yet', isTwice);
    names.add(one.name);
  }

  const lacking = ({ action, value }: Binding | Rule) => {
    if (!['overlay', 'nothing'].includes(action) && !value.trim()) return 'say what it does';
    return action === 'play' && !names.has(value) && `there is no macro called "${value}"`;
  };
  const keysOf = (trigger: string) =>
    trigger.toLowerCase().split('+').sort().join('+').replace('kc_', '');
  profiles.forEach(({ name, bindings }, profile) => {
    const last = (before.profiles ?? []).findIndex((one) => one.name === name);
    const old = before.profiles?.[last]?.bindings ?? [];
    const place = { list: 'bindings', profile } as const;
    const taken: Binding[] = [];
    for (const { one, at } of inTurn(bindings, place, old, { ...place, profile: last })) {
      const { trigger, when, enabled } = one;
      const same = taken.filter((other) => keysOf(other.trigger) === keysOf(trigger));
      const clash = same.some((other) => other.when === when)
        ? `"${trigger}" is bound twice`
        : same.some((other) => [other.when, when].includes('press')) &&
          `"${trigger}" cannot act at once and also wait for a tap`;
      const isUnknown = trigger.includes('nope') && `unknown key "nope" in "${trigger}"`;
      const lacks = trigger ? lacking(one) : 'it has no keys yet';
      if (note(place, at, lacks, isUnknown || (enabled && clash)) && enabled) taken.push(one);
    }
  });

  const typed = new Set<string>();
  for (const { one, at } of inTurn(snippets, { list: 'snippets' }, before.snippets ?? [])) {
    const lacks =
      (!one.typed && 'say what you type for it') || (!one.text && 'say what takes its place');
    const isTwice = typed.has(one.typed) && `text shortcut "${one.typed}" is there twice`;
    if (note({ list: 'snippets' }, at, lacks, isTwice)) typed.add(one.typed);
  }
  rules.forEach((rule, at) => {
    const isOpen = 'app' in rule.trigger && !rule.trigger.app && 'choose the app';
    note({ list: 'rules' }, at, isOpen || lacking(rule));
  });

  const lists = ['macros', 'bindings', 'snippets', 'rules', 'profiles'];
  const order = ({ list, profile = 0, at }: Matter) =>
    lists.indexOf(list) * 1e6 + profile * 1e3 + at;
  return found.sort((a, b) => order(a) - order(b));
}
