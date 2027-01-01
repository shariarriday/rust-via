import { BASIC_KEYCODES } from '$lib/keycodes/basic';
import type { Legends } from '$lib/keycodes/legends';
import { sameKeys } from './hotkeys';
import type { Binding, Profile, Snippet } from './model';

/** Something most people want, to begin with. */
export interface Starter {
  readonly title: string;
  /** What it does, and what is left to fill in. */
  readonly hint: string;
  readonly bindings?: readonly Binding[];
  readonly snippet?: Snippet;
}

const hotkey = (trigger: string, change: Partial<Binding>): Binding => ({
  trigger,
  action: 'remap',
  value: '',
  when: 'press',
  enabled: true,
  ...change,
});

/**
 * What to type for the address. The core reads keys as on a US keyboard, so it has to be on the
 * same keys in both: two commas and "mail" are on most keyboards, and the other on a French one.
 */
const TYPED = [
  { typed: ',,mail', hint: 'two commas and “mail”' },
  { typed: '==post', hint: 'two equals signs and “post”' },
];

/** Whether the keys that write this on a US keyboard write it here, too. */
const isSameHere = (typed: string, legends: Legends) =>
  [...typed].every((letter) => {
    const key = BASIC_KEYCODES.find(({ label }) => label.toLowerCase() === letter);
    return key && legends[key.code]?.[0] === letter;
  });

function addressFor(legends: Legends | null): Starter[] {
  // Where nobody can tell the layout, it is most likely one of the many.
  const found = legends ? TYPED.find(({ typed }) => isSameHere(typed, legends)) : TYPED[0];
  if (!found) return [];
  const { typed, hint } = found;
  return [
    {
      title: 'Your address in a few letters',
      hint: `Type ${typed} in any app, ${hint}, and your address takes its place. You fill it in.`,
      snippet: { typed, text: '', enabled: true },
    },
  ];
}

const HOTKEYS: readonly Starter[] = [
  {
    title: 'Caps Lock as Esc and Ctrl',
    hint: 'Esc when you tap it, Ctrl while you hold it. Nothing to fill in.',
    bindings: [
      hotkey('CAPS', { value: 'ESC', when: 'tap' }),
      hotkey('CAPS', { value: 'LCTL', when: 'hold' }),
    ],
  },
  {
    title: 'A key for an app',
    hint: 'Brings the app to the front, or starts it. You choose the key and the app.',
    bindings: [hotkey('', { action: 'open' })],
  },
  {
    title: 'A key for the microphone',
    hint: 'Mutes you in every program, and lets you be heard again. You choose the key.',
    bindings: [hotkey('', { action: 'toggle', value: 'microphone' })],
  },
];

/** Everything there is to begin with, for a keyboard that writes these. */
export const startersFor = (legends: Legends | null): readonly Starter[] => [
  ...HOTKEYS,
  ...addressFor(legends),
];

/**
 * Those that are not there yet, whatever became of their keys and values, and that would not
 * get in the way of what is there.
 */
export function startersLeft(
  profiles: readonly Profile[],
  snippets: readonly Snippet[],
  legends: Legends | null,
): readonly Starter[] {
  const known = profiles.flatMap(({ bindings }) => bindings);
  const isThere = (wanted: Binding) =>
    known.some(({ action, when }) => action === wanted.action && when === wanted.when);
  const isTaken = ({ trigger }: Binding) =>
    trigger !== '' && known.some((other) => sameKeys(other.trigger) === sameKeys(trigger));
  return startersFor(legends).filter(({ bindings = [], snippet }) =>
    snippet ? !snippets.length : !bindings.every(isThere) && !bindings.some(isTaken),
  );
}
