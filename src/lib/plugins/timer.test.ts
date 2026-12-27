import { describe, expect, it } from 'vitest';
import { DEFAULT_TIMER, describeTimer, timerFrame } from './timer';

describe('focus timer', () => {
  it('says what is left', () => {
    expect(describeTimer({ resting: false, left: 1499 })).toBe('Work · 24:59 left');
    expect(describeTimer({ resting: true, left: 61 })).toBe('Rest · 1:01 left');
  });

  it('drains the light bar', () => {
    expect(timerFrame(DEFAULT_TIMER, { resting: false, left: 750 })).toEqual({
      meters: [{ fill: 50, color: [255, 90, 0] }],
    });
    expect(timerFrame(DEFAULT_TIMER, { resting: true, left: 300 })).toEqual({
      meters: [{ fill: 100, color: [0, 200, 255] }],
    });
  });
});
