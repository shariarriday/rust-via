import { describe, expect, it } from 'vitest';
import { summary } from './check';
import type { CheckState } from './model';

const sum = (...states: CheckState[]) =>
  summary(states.map((state, index) => ({ name: `${index}`, state, text: '', help: null })));

describe('the list of parts in one sentence', () => {
  it.each<[CheckState[], string]>([
    [['works', 'fails', 'checking'], 'Checking…'],
    [['works', 'fails', 'unchecked'], 'One part does not work.'],
    [['fails', 'fails'], '2 parts do not work.'],
    [['works', 'unchecked'], 'Nothing is wrong so far. One line says what to do to be sure.'],
    [['unchecked', 'unchecked'], 'Nothing is wrong so far. 2 lines say what to do to be sure.'],
    [['works', 'unused'], 'Everything you use works.'],
  ])('%j', (states, text) => expect(sum(...states)).toBe(text));
});
