import type { Choice } from './actions';
import type { Day, Rule, RuleTrigger } from './model';

/* Automations: what happens by itself, without a key (src-tauri/src/rules.rs). */

export const TRIGGERS: readonly { readonly value: RuleTrigger['on']; readonly label: string }[] = [
  { value: 'time', label: 'At a time' },
  { value: 'appFront', label: 'App comes to the front' },
  { value: 'appLeft', label: 'App leaves the front' },
  { value: 'locked', label: 'Computer is locked' },
  { value: 'unlocked', label: 'Computer is unlocked' },
  { value: 'plugged', label: 'Keyboard is plugged in' },
  { value: 'unplugged', label: 'Keyboard is unplugged' },
  { value: 'callBegan', label: 'A call begins' },
  { value: 'callEnded', label: 'A call ends' },
];

export const DAYS: readonly (Choice & { readonly value: Day })[] = [
  { value: 'mon', label: 'Mon' },
  { value: 'tue', label: 'Tue' },
  { value: 'wed', label: 'Wed' },
  { value: 'thu', label: 'Thu' },
  { value: 'fri', label: 'Fri' },
  { value: 'sat', label: 'Sat' },
  { value: 'sun', label: 'Sun' },
];

/** What sets an automation off, in a few words. */
export function describeTrigger(trigger: RuleTrigger): string {
  switch (trigger.on) {
    case 'time': {
      const days = DAYS.filter(({ value }) => trigger.days.includes(value));
      const names = days.map(({ label }) => label).join(', ');
      return `At ${trigger.at || 'a time'}, ${days.length === 7 ? 'every day' : names || 'on no day'}`;
    }
    case 'appFront':
      return `When ${trigger.app || 'an app'} comes to the front`;
    case 'appLeft':
      return `When ${trigger.app || 'an app'} leaves the front`;
    default: {
      const label = TRIGGERS.find(({ value }) => value === trigger.on)?.label ?? '';
      const what = label.startsWith('A ') ? label.replace('A', 'a') : `the ${label.toLowerCase()}`;
      return `When ${what}`;
    }
  }
}

/** What another kind of trigger begins with. The app stays, whether it comes or goes. */
export function newTrigger(on: RuleTrigger['on'], before?: RuleTrigger): RuleTrigger {
  switch (on) {
    case 'time':
      return { on, at: '09:00', days: DAYS.map(({ value }) => value) };
    case 'appFront':
    case 'appLeft':
      return { on, app: before && 'app' in before ? before.app : '' };
    default:
      return { on };
  }
}

/** Turns a day on or off, in the order of the week. */
export const toggleDay = (days: readonly Day[], day: Day): Day[] =>
  DAYS.map(({ value }) => value).filter((other) => days.includes(other) !== (other === day));

export const newRule = (): Rule => ({
  trigger: newTrigger('time'),
  action: 'open',
  value: '',
  enabled: true,
});
