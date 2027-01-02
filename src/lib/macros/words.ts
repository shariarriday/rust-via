import { chordAt } from './text';
import type { MacroAction } from './types';

/** What a macro does, in words, such as `Type “Hello”, press Enter`; empty for an empty one. */
export function tellMacro(
  actions: readonly MacroAction[],
  nameOf: (keycode: number) => string,
): string {
  const steps: string[] = [];
  for (let i = 0; i < actions.length; i++) {
    const action = actions[i]!;
    const chord = chordAt(actions, i);
    if (chord) {
      steps.push(`press ${chord.map(nameOf).join(' + ')}`);
      i += chord.length * 2 - 1;
    } else if (action.type === 'text') {
      steps.push(`type “${action.text.replace(/\n/g, '↵').replace(/\t/g, '⇥')}”`);
    } else if (action.type === 'delay') {
      steps.push(`wait ${action.ms} ms`);
    } else {
      const verb = { tap: 'press', down: 'hold', up: 'let go of' }[action.type];
      steps.push(`${verb} ${nameOf(action.keycode)}`);
    }
  }
  const all = steps.join(', ');
  return all.charAt(0).toUpperCase() + all.slice(1);
}
