import type { Action, Binding, Macro, Profile, Scene, When } from './model';

/** Something to choose from a list. */
export interface Choice {
  readonly value: string;
  readonly label: string;
}

/** What the values of hotkeys can refer to. */
export interface References {
  readonly macros: readonly Macro[];
  readonly profiles: readonly Profile[];
  readonly scenes: readonly Scene[];
  /** The names of devices that play sound. */
  readonly outputs: readonly string[];
  readonly plugins: readonly { readonly id: string; readonly name: string }[];
}

/** What a hotkey can do. The placeholder is for what is typed. */
export const ACTIONS: readonly {
  readonly value: Action;
  readonly label: string;
  readonly placeholder?: string;
}[] = [
  { value: 'remap', label: 'Act as key', placeholder: 'Key name, e.g. ESC' },
  { value: 'macro', label: 'Type macro', placeholder: 'Text and keys, e.g. Hi{KC_ENT}' },
  { value: 'play', label: 'Play saved macro' },
  { value: 'open', label: 'Open or focus app', placeholder: 'Program or link, e.g. firefox' },
  { value: 'run', label: 'Run command', placeholder: 'Command line, e.g. calc' },
  { value: 'volume', label: 'Set the volume' },
  { value: 'output', label: 'Switch sound output' },
  { value: 'window', label: 'Move the window' },
  { value: 'system', label: 'Lock, sleep, screen off' },
  { value: 'toggle', label: 'Turn on or off' },
  { value: 'profile', label: 'Stay with a profile' },
  { value: 'scene', label: 'Show a lighting scene' },
  { value: 'overlay', label: 'Show my hotkeys' },
];

/** How a hotkey is pressed. */
export const WHENS: readonly { readonly value: When; readonly label: string }[] = [
  { value: 'press', label: 'Pressed' },
  { value: 'tap', label: 'Tapped' },
  { value: 'hold', label: 'Held' },
  { value: 'double', label: 'Double-tapped' },
];

/** Where a window can go, as in src-tauri/src/actions.rs. */
const PLACES: readonly Choice[] = [
  { value: 'left', label: 'Left half' },
  { value: 'right', label: 'Right half' },
  { value: 'top', label: 'Top half' },
  { value: 'bottom', label: 'Bottom half' },
  { value: 'top-left', label: 'Top left quarter' },
  { value: 'top-right', label: 'Top right quarter' },
  { value: 'bottom-left', label: 'Bottom left quarter' },
  { value: 'bottom-right', label: 'Bottom right quarter' },
  { value: 'maximize', label: 'Maximise, or back' },
  { value: 'minimize', label: 'Minimise' },
  { value: 'next-display', label: 'Next display' },
];

const SYSTEM: readonly Choice[] = [
  { value: 'lock', label: 'Lock the computer' },
  { value: 'sleep', label: 'Send the computer to sleep' },
  { value: 'screen-off', label: 'Turn the screen off' },
];

const NEXT: Choice = { value: 'next', label: 'The next one' };

const byName = ({ name }: { readonly name: string }): Choice => ({ value: name, label: name });

/** The values to choose from for an action, or null when any text will do. */
export function choicesOf(action: Action, to: References): readonly Choice[] | null {
  switch (action) {
    case 'play':
      return to.macros.map(byName);
    case 'profile':
      return to.profiles.map(byName);
    case 'scene':
      return [NEXT, ...to.scenes.map(byName)];
    case 'output':
      return [NEXT, ...to.outputs.map((name) => byName({ name }))];
    case 'window':
      return PLACES;
    case 'system':
      return SYSTEM;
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

/** The value a new action begins with. */
export const firstValue = (action: Action, to: References): string =>
  action === 'volume' ? '+5' : (choicesOf(action, to)?.[0]?.value ?? '');

/** What a hotkey does, in a few words. */
export function describeBinding({ action, value }: Binding, to: References): string {
  const chosen = choicesOf(action, to)?.find((choice) => choice.value === value)?.label ?? value;
  switch (action) {
    case 'remap':
      return value.replace(/^KC_/i, '');
    case 'macro':
      return `Type ${value}`;
    case 'open':
      return `Open ${value
        .split(/[\\/]/)
        .at(-1)
        ?.replace(/\.exe$/i, '')}`;
    case 'run':
      return `Run ${value}`;
    case 'volume':
      return value === 'mute' ? 'Mute' : `Volume ${value}%`;
    case 'output':
      return value === 'next' ? 'Next sound output' : `Sound to ${value}`;
    case 'toggle':
      return `${chosen} on or off`;
    case 'profile':
      return `Stay with ${value}`;
    case 'scene':
      return value === 'next' ? 'Next lighting scene' : `Scene ${value}`;
    case 'overlay':
      return 'Show my hotkeys';
    case 'play':
    case 'window':
    case 'system':
      return chosen;
  }
}
