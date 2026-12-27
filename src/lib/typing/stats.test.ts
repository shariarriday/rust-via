import { describe, expect, it } from 'vitest';
import { chattering, heat, total, type TypingCounts } from './stats';

const counts: TypingCounts = {
  enabled: true,
  fix: false,
  since: 1,
  presses: { 4: 100, 5: 25, 6: 400 },
  chatter: { 4: 2, 5: 5, 6: 8 },
};

describe('typing statistics', () => {
  it('shows how much each key is used', () => {
    expect(total(counts)).toBe(525);
    expect([6, 4, 5, 7].map((code) => heat(counts, code))).toEqual([1, 0.5, 0.25, 0]);
    expect(heat({ ...counts, presses: {} }, 4)).toBe(0);
  });

  it('lists the keys that fire twice, the worst first', () => {
    expect(chattering(counts)).toEqual([
      { code: 5, count: 5, presses: 25 },
      { code: 6, count: 8, presses: 400 },
    ]);
  });
});
