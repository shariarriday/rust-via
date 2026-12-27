import { describe, expect, it } from 'vitest';
import { newTrigger, toggleDay, TRIGGERS } from './rules';

describe('automations', () => {
  it('keeps the app when it is to leave instead', () => {
    const front = { on: 'appFront', app: 'zoom' } as const;
    expect(newTrigger('appLeft', front)).toEqual({ on: 'appLeft', app: 'zoom' });
    expect(newTrigger('appLeft', newTrigger('time'))).toEqual({ on: 'appLeft', app: '' });
    expect(newTrigger('locked', front)).toEqual({ on: 'locked' });
    for (const { value } of TRIGGERS) expect(newTrigger(value).on).toBe(value);
  });

  it('turns days on and off in the order of the week', () => {
    expect(toggleDay(['mon', 'fri'], 'wed')).toEqual(['mon', 'wed', 'fri']);
    expect(toggleDay(['mon', 'fri'], 'mon')).toEqual(['fri']);
  });
});
