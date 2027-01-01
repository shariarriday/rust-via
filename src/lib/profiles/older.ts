import type { Binding, Macro } from './model';

/**
 * Before there was `nothing`, a macro without text was how to have a key do nothing. So that is
 * what one means in a file from then; from now on, it is one the user has not filled in yet.
 * The core does the same with its settings file (src-tauri/src/profiles/unfinished.rs).
 */
export function emptyMacrosDoNothing(
  bindings: readonly Binding[],
  macros: readonly Macro[],
): Binding[] {
  const isEmpty = ({ action, value }: Binding) =>
    action === 'macro'
      ? !value
      : action === 'play' && macros.some(({ name, text }) => name === value && !text);
  return bindings.map((binding) =>
    isEmpty(binding) ? { ...binding, action: 'nothing', value: '' } : binding,
  );
}
