import { BASIC_KEYCODES } from '$lib/keycodes/basic';
import type { AppList } from './apps';
import type { Action, Binding, Macro, Profile, Scene, When } from './model';

/** Something to choose from a list. */
export interface Choice {
  readonly value: string;
  readonly label: string;
  /** What it is listed under, where there are many. */
  readonly group?: string;
}

/** What the values of hotkeys can refer to. */
export interface References {
  readonly macros: readonly Macro[];
  readonly profiles: readonly Profile[];
  readonly scenes: readonly Scene[];
  /** The names of devices that play sound. */
  readonly outputs: readonly string[];
  /** What the computer's keyboard layouts are called. */
  readonly layouts: readonly string[];
  readonly plugins: readonly {
    readonly id: string;
    readonly name: string;
    /** What a plugin that is not built in runs. */
    readonly program?: string | null;
  }[];
  /** The apps to choose from. Without them, one can be typed. */
  readonly apps?: AppList;
}

/** What a hotkey can do. The placeholder is for what is typed. */
export const ACTIONS: readonly {
  readonly value: Action;
  readonly label: string;
  readonly placeholder?: string;
}[] = [
  { value: 'remap', label: 'Act as key', placeholder: 'Key name, e.g. ESC' },
  { value: 'macro', label: 'Type macro', placeholder: 'Text and keys, e.g. Hi{KC_ENT}' },
  { value: 'play', label: 'Play computer macro' },
  { value: 'open', label: 'Open or focus app', placeholder: 'App, path or link, e.g. Firefox' },
  { value: 'run', label: 'Run command', placeholder: 'Command line, e.g. calc' },
  { value: 'volume', label: 'Set the volume' },
  { value: 'brightness', label: 'Set the screen brightness' },
  { value: 'output', label: 'Switch sound output' },
  { value: 'language', label: 'Switch keyboard layout' },
  { value: 'window', label: 'Move the window, or keep it on top' },
  { value: 'system', label: 'Lock, sleep, screen off' },
  { value: 'text', label: 'Change the selected text' },
  { value: 'toggle', label: 'Turn on or off' },
  { value: 'talk', label: 'Microphone while held' },
  { value: 'profile', label: 'Stay with a profile' },
  { value: 'scene', label: 'Show a lighting scene' },
  { value: 'overlay', label: 'Show my hotkeys' },
  { value: 'nothing', label: 'Do nothing' },
];

/** Whether an action has a value at all. */
export const takesValue = (action: Action): boolean => !['overlay', 'nothing'].includes(action);

const without = (...left: Action[]) => ACTIONS.filter(({ value }) => !left.includes(value));

/** What can happen by itself: some actions follow a key, or change what the user selected. */
export const RULE_ACTIONS = without('remap', 'overlay', 'talk', 'text', 'nothing');

/** What a macro can do besides typing. It cannot play another one. */
export const MACRO_ACTIONS = without('remap', 'overlay', 'talk', 'macro', 'play', 'nothing');

/** The end of a value that says which way to turn something, as in `rgb on`. */
export type Turn = '' | ' on' | ' off';

export const TURNS: readonly { readonly value: Turn; readonly label: string }[] = [
  { value: '', label: 'Switch' },
  { value: ' on', label: 'On' },
  { value: ' off', label: 'Off' },
];

/** Tells what to turn from the way to turn it. Something may be called `Lights off`. */
export function splitTurn(value: string, names: readonly string[]): [name: string, turn: Turn] {
  const turn = names.includes(value) ? '' : (/ (on|off)$/.exec(value)?.[0] ?? '');
  return [value.slice(0, value.length - turn.length), turn as Turn];
}

/** Whether a value of this action can say which way to turn it. */
export const turns = (action: Action, value: string): boolean =>
  action === 'toggle' ||
  (action === 'scene' && value !== 'next' && value !== 'none') ||
  (action === 'profile' && value !== 'none');

/** Tells whether a volume is that of the app in front, as in `app +5`, and how loud. */
export function splitVolume(value: string): [ofApp: boolean, level: string] {
  const level = value.replace(/^app /, '');
  return [level !== value, level];
}

/** How a hotkey is pressed. */
export const WHENS: readonly { readonly value: When; readonly label: string }[] = [
  { value: 'press', label: 'Pressed' },
  { value: 'tap', label: 'Tapped' },
  { value: 'hold', label: 'Held' },
  { value: 'double', label: 'Double-tapped' },
];

const under = (group: string, choices: readonly Choice[]): readonly Choice[] =>
  choices.map((choice) => ({ ...choice, group }));

/** Where a window can go, as in src-tauri/src/actions.rs. */
const PLACES: readonly Choice[] = [
  ...under('Halves and quarters', [
    { value: 'left', label: 'Left half' },
    { value: 'right', label: 'Right half' },
    { value: 'top', label: 'Top half' },
    { value: 'bottom', label: 'Bottom half' },
    { value: 'top-left', label: 'Top left quarter' },
    { value: 'top-right', label: 'Top right quarter' },
    { value: 'bottom-left', label: 'Bottom left quarter' },
    { value: 'bottom-right', label: 'Bottom right quarter' },
  ]),
  ...under('Thirds', [
    { value: 'left-third', label: 'Left third' },
    { value: 'middle-third', label: 'Middle third' },
    { value: 'right-third', label: 'Right third' },
    { value: 'left-two-thirds', label: 'Left two thirds' },
    { value: 'right-two-thirds', label: 'Right two thirds' },
  ]),
  ...under('One key for several, press by press', [
    { value: 'left-cycle', label: 'Left: half, third, two thirds' },
    { value: 'right-cycle', label: 'Right: half, third, two thirds' },
  ]),
  ...under('The whole window', [
    { value: 'middle', label: 'Middle, at its own size' },
    { value: 'next-display', label: 'Next display' },
    { value: 'maximize', label: 'Maximise, or back' },
    { value: 'maximize on', label: 'Maximise' },
    { value: 'maximize off', label: 'Back from maximised' },
    { value: 'minimize', label: 'Minimise' },
  ]),
  ...under('On top', [
    { value: 'on-top', label: 'Keep on top, or not' },
    { value: 'on-top on', label: 'Keep on top' },
    { value: 'on-top off', label: 'No longer on top' },
  ]),
];

/** Choices by what they are listed under, in their order; '' for those under nothing. */
export function inGroups(choices: readonly Choice[]): [string, readonly Choice[]][] {
  const groups = new Set(choices.map(({ group = '' }) => group));
  return [...groups].map((name) => [name, choices.filter(({ group = '' }) => group === name)]);
}

/** Those that do something else when done again. */
const TAKE_TURNS = ['left-cycle', 'right-cycle', 'maximize', 'on-top'];

const SYSTEM: readonly Choice[] = [
  { value: 'lock', label: 'Lock the computer' },
  { value: 'sleep', label: 'Send the computer to sleep' },
  { value: 'screen-off', label: 'Turn the screen off' },
];

/** As in src-tauri/src/text.rs. */
const TEXTS: readonly Choice[] = [
  { value: 'plain', label: 'Paste without formatting' },
  { value: 'upper', label: 'UPPER CASE' },
  { value: 'lower', label: 'lower case' },
  { value: 'words', label: 'Capitalise Words' },
  { value: 'sentence', label: 'Sentence case' },
  { value: 'join', label: 'Trim and join lines' },
  { value: 'retype', label: 'Retype in the next layout' },
];

const TALK: readonly Choice[] = [
  { value: 'push', label: 'On: push to talk' },
  { value: 'mute', label: 'Muted, as for a cough' },
];

const NEXT: Choice = { value: 'next', label: 'The next one' };

const byName = ({ name }: { readonly name: string }): Choice => ({ value: name, label: name });

/** Names to choose from, and a way to end what was chosen, unless something is called so. */
const withNone = (names: readonly Choice[], label: string): readonly Choice[] =>
  names.some(({ value }) => value === 'none') ? names : [...names, { value: 'none', label }];

/**
 * The values to choose from for an action, or null when any text will do. What can be
 * turned on and off is listed once: see `turns`. With `explicit`, those are left out that
 * depend on how things are.
 */
export function choicesOf(
  action: Action,
  to: References,
  explicit = false,
): readonly Choice[] | null {
  switch (action) {
    case 'play':
      return to.macros.map(byName);
    case 'profile':
      return withNone(to.profiles.map(byName), 'None, follow the app in front');
    case 'scene':
      return withNone([NEXT, ...to.scenes.map(byName)], 'None, end the scene');
    case 'output':
      return [NEXT, ...to.outputs.map((name) => byName({ name }))];
    case 'language':
      return [...(explicit ? [] : [NEXT]), ...to.layouts.map((name) => byName({ name }))];
    case 'window':
      return explicit ? PLACES.filter(({ value }) => !TAKE_TURNS.includes(value)) : PLACES;
    case 'system':
      return SYSTEM;
    case 'text':
      return TEXTS;
    case 'talk':
      return TALK;
    case 'toggle':
      return [
        { value: 'rgb', label: 'All lights' },
        { value: 'microphone', label: 'Microphone' },
        { value: 'awake', label: 'Stay awake' },
        ...to.plugins.map(({ id, name }) => ({ value: `plugin:${id}`, label: name })),
      ];
    default:
      return null;
  }
}

/**
 * The value a new action begins with. Without a key, nobody sees how things are, so it
 * says which way to turn them.
 */
export function firstValue(action: Action, to: References, explicit = false): string {
  if (action === 'volume') return '+5';
  if (action === 'brightness') return '+10';
  const first = choicesOf(action, to, explicit)?.[0]?.value ?? '';
  return first && explicit && turns(action, first) ? `${first} on` : first;
}

const KEYS = new Map(
  BASIC_KEYCODES.flatMap((info) =>
    [info.name, ...info.aliases].map((name) => [name.toUpperCase(), info] as const),
  ),
);

/** A key in words people know: `LCTL` is `Left Ctrl`. One that is not known stays as it is. */
export function keyInWords(name: string): string {
  const bare = name.trim().replace(/^KC_/i, '');
  const info = KEYS.get(`KC_${bare.toUpperCase()}`);
  if (!info) return bare;
  const { label, title } = info;
  const held = /^([LR])(Ctrl|Shift|Alt|Win)$/.exec(label);
  if (held) return `${held[1] === 'L' ? 'Left' : 'Right'} ${held[2]}`;
  // Where the title has to explain itself, what is on the key is shorter.
  return title.includes('(') && label ? label : title;
}

/** What a hotkey does, in a few words. */
export function describeBinding({ action, value }: Binding, to: References): string {
  const choices = choicesOf(action, to) ?? [];
  const names = choices.map((choice) => choice.value);
  const [name, turn] = turns(action, value) ? splitTurn(value, names) : [value, ''];
  const chosen = choices.find((choice) => choice.value === name)?.label ?? name;
  switch (action) {
    case 'remap':
      return keyInWords(value);
    case 'macro':
      return `Type ${value}`;
    case 'open':
      return `Open ${value
        .split(/[\\/]/)
        .at(-1)
        ?.replace(/\.exe$/i, '')}`;
    case 'run':
      return `Run ${value}`;
    case 'volume': {
      const [ofApp, level] = splitVolume(value);
      if (!level.startsWith('mute')) return `${ofApp ? 'App volume' : 'Volume'} ${level}%`;
      return (level === 'mute off' ? 'Unmute' : 'Mute') + (ofApp ? ' the app in front' : '');
    }
    case 'brightness':
      return `Screen brightness ${value}%`;
    case 'output':
      return value === 'next' ? 'Next sound output' : `Sound to ${value}`;
    case 'language':
      return value === 'next' ? 'Next keyboard layout' : `Keyboard layout ${value}`;
    case 'toggle':
      return chosen + (turn || ' on or off');
    case 'profile':
      if (value === 'none') return 'Follow apps again';
      return `${turn === ' off' ? 'Leave' : 'Stay with'} ${name}`;
    case 'scene':
      if (value === 'next') return 'Next lighting scene';
      if (value === 'none') return 'End the scene';
      return `${turn === ' off' ? 'End scene' : 'Scene'} ${name}`;
    case 'overlay':
      return 'Show my hotkeys';
    case 'nothing':
      return 'Nothing';
    case 'talk':
      return value === 'mute' ? 'Mute while held' : 'Push to talk';
    case 'play':
    case 'window':
    case 'system':
    case 'text':
      return chosen;
  }
}
