import { describe, expect, it } from 'vitest';
import { DAYS, describeTrigger, newTrigger, toggleDay, TRIGGERS } from './rules';

describe('automations', () => {
  it('keeps the app when it is to leave instead', () => {
    const front = { on: 'appFront', app: 'zoom' } as const;
    expect(newTrigger('appLeft', front)).toEqual({ on: 'appLeft', app: 'zoom' });
    expect(newTrigger('appLeft', newTrigger('time'))).toEqual({ on: 'appLeft', app: '' });
    expect(newTrigger('locked', front)).toEqual({ on: 'locked' });
    for (const { value } of TRIGGERS) expect(newTrigger(value).on).toBe(value);
  });

  it('says in a few words what sets one off', () => {
    const everyDay = DAYS.map(({ value }) => value);
    expect(describeTrigger({ on: 'time', at: '09:00', days: ['fri', 'mon'] })).toBe(
      'At 09:00, Mon, Fri',
    );
    expect(describeTrigger({ on: 'time', at: '09:00', days: everyDay })).toBe(
      'At 09:00, every day',
    );
    expect(describeTrigger({ on: 'time', at: '', days: [] })).toBe('At a time, on no day');
    expect(describeTrigger({ on: 'appFront', app: 'zoom' })).toBe('When zoom comes to the front');
    expect(describeTrigger({ on: 'appLeft', app: '' })).toBe('When an app leaves the front');
    expect(describeTrigger({ on: 'callBegan' })).toBe('When a call begins');
    expect(describeTrigger({ on: 'locked' })).toBe('When the computer is locked');
  });

  it('turns days on and off in the order of the week', () => {
    expect(toggleDay(['mon', 'fri'], 'wed')).toEqual(['mon', 'wed', 'fri']);
    expect(toggleDay(['mon', 'fri'], 'mon')).toEqual(['fri']);
  });
});
