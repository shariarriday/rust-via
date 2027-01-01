import { takesValue } from '$lib/profiles/actions';
import type { Binding, Matter, ProfilesConfig, Rule } from '$lib/profiles/model';

/**
 * What the Rust core says about entries, as far as tests need it. What really counts as
 * unfinished is in src-tauri/src/profiles/unfinished.rs, and tested there.
 */
export function roughMatters(config: ProfilesConfig): Matter[] {
  // As in the core, a file may leave them out.
  const { profiles, macros = [], snippets = [], rules = [] }: Partial<ProfilesConfig> = config;
  type About = [lacks: string | false, wrong?: string | false];
  const value = ({ action, value }: Binding | Rule): string | false => {
    if (takesValue(action) && !value.trim()) return 'say what it does';
    const isGone = action === 'play' && !macros.some(({ name }) => name === value);
    return isGone && `there is no macro called "${value}"`;
  };
  const tell = <T>(
    all: readonly T[],
    place: Pick<Matter, 'list' | 'profile'>,
    about: (one: T) => About,
  ) =>
    all.flatMap((one, at): Matter[] => {
      const [lacks, wrong] = about(one);
      const text = lacks || wrong;
      return text ? [{ ...place, at, unfinished: Boolean(lacks), text }] : [];
    });
  return [
    ...tell(macros, { list: 'macros' }, ({ name }) => [!name.trim() && 'it has no name yet']),
    ...(profiles ?? []).flatMap(({ bindings }, profile) =>
      tell(bindings, { list: 'bindings', profile }, (binding) => [
        !binding.trigger ? 'it has no keys yet' : value(binding),
        binding.trigger.includes('nope') && `unknown key "nope" in "${binding.trigger}"`,
      ]),
    ),
    ...tell(snippets, { list: 'snippets' }, ({ typed, text }) => [
      (!typed && 'say what you type for it') || (!text && 'say what takes its place'),
    ]),
    ...tell(rules, { list: 'rules' }, (rule) => [
      'app' in rule.trigger && !rule.trigger.app ? 'choose the app' : value(rule),
    ]),
  ];
}
