import { changeActs } from '$lib/macros/routine';
import { splitTurn } from './actions';
import type { ProfilesConfig } from './model';

type Texts = Pick<ProfilesConfig, 'profiles' | 'macros' | 'snippets' | 'rules'>;

/**
 * Follows a scene or a profile to its new name wherever something calls it: in hotkeys,
 * automations and the text of macros. `names` are those there were until now.
 */
export function renameEverywhere(
  { profiles, macros, snippets, rules }: Texts,
  what: 'scene' | 'profile',
  names: readonly string[],
  from: string,
  to: string,
): void {
  const change = (action: string, value: string) => {
    if (action !== what) return value;
    // The app leaves out spaces around it, but a name being typed may end with one.
    for (const text of [value, value.trim()]) {
      const [name, turn] = splitTurn(text, names);
      if (name === from) return to + turn;
    }
    return value;
  };
  for (const asked of [...profiles.flatMap(({ bindings }) => bindings), ...rules]) {
    asked.value =
      asked.action === 'macro'
        ? changeActs(asked.value, change)
        : change(asked.action, asked.value);
  }
  for (const macro of [...macros, ...snippets]) macro.text = changeActs(macro.text, change);
}
