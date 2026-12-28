import type { CheckLine, CheckState } from './model';

/** What each state is called in the list. */
export const WORDS: Readonly<Record<CheckState, string>> = {
  works: 'Works',
  fails: 'Does not work',
  unchecked: 'Not checked',
  unused: 'Not used',
  checking: 'Checking…',
};

/** The list in one sentence. */
export function summary(lines: readonly CheckLine[]): string {
  const count = (state: CheckState) => lines.filter((line) => line.state === state).length;
  if (count('checking')) return 'Checking…';
  const [fails, unchecked] = [count('fails'), count('unchecked')];
  if (fails) return fails === 1 ? 'One part does not work.' : `${fails} parts do not work.`;
  if (unchecked)
    return `Nothing is wrong so far. ${unchecked === 1 ? 'One line says' : `${unchecked} lines say`} what to do to be sure.`;
  return 'Everything you use works.';
}
