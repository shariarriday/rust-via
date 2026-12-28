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
